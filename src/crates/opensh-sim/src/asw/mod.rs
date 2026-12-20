//! Anti-submarine warfare (owner: asw): escort AI, depth-charge runs and the charges in
//! the water. Model, numbers and sources: `documentation/simulation/escorts/README.md`, "Escorts and
//! depth charges".
//!
//! Per tick: [`orders`] (after the helmsmen) lets every escort decide from its contacts of
//! the previous tick and steer through normal orders; [`update`] (after weapons, before
//! damage) spreads the alarms of torpedo attacks, rolls the depth charges, sinks them and
//! detonates them at their depth (`Explosion` + `DepthChargeDetonated`; `damage` applies
//! the shock). Charges are
//! not units: they live in this module's table and appear in the snapshot. Hedgehog bombs
//! are contact fused: they explode only on a hull. Star shells light the sea for the
//! visual sensors ([`AswState::illumination`]).

pub mod data;
pub mod doctrine;
pub mod escort;
pub mod neutral;
pub mod radar;
mod save;
mod slice;
mod tick;

pub use slice::*;
pub use tick::*;

use glam::DVec3;
use opensh_vfs::Vfs;

pub use data::{
    AswFit, AswLibrary, DepthChargeParams, Launcher, LauncherKind, STOCK_DEPTH_CHARGE_DAMAGE,
};
pub use doctrine::{Doctrine, Lead, Pace, Releases, Skill, Tactics};
pub use escort::{EscortMode, EscortView, HEDGEHOG_BOMBS, tell_datum};
pub use neutral::hostile_units;

use crate::command::{Command, EngineOrder, Order};
use crate::event::{SimEvent, SimEventKind};
use crate::guns::data::AmmoDamage;
use crate::mission::{MissionError, Scenario};
use crate::physics::{KNOT, ShipParams, params::order_index};
use crate::rng::{Stream, unit_random};
use crate::scratch::refill;
use crate::state::{Body, ClassParams, Side, SimState, UnitClass, UnitId, UnitKind};
use crate::time::{DT, Tick};

/// Constants of the escort AI read from the data or ours (marked); the specification's
/// numbers are constants in `escort` (twoteam/ai_escorts_spec_two_team.md).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AswConfig {
    /// How long a lost contact is remembered (s). *Data*: `Sim.cfg [AI detection] Lost
    /// contact time` (15 min stock, 30 OAE and GWX; twoteam/ai_escorts_spec_two_team.md
    /// 2.9 (D)): a hunt ends once its contact goes this long without a detection (3.8 (A)).
    pub lost_contact_time: f64,
    /// Distance past the lead point before turning for the next run (m). *Guess* (a pure
    /// pursuit circles a point inside its turning circle).
    pub open_distance: f64,
    /// The listening speed of the hydrophone and sonar share kept (`listening_speed`);
    /// not used by the escorts' steering any more (twoteam/ai_escorts_spec_two_team.md
    /// 4.3 (A) gives their speeds), kept for the acoustic checks. *Guess*: 0.9.
    pub listening_reach: f64,
}

impl Default for AswConfig {
    fn default() -> Self {
        Self {
            lost_contact_time: 15.0 * 60.0,
            open_distance: 800.0,
            listening_reach: 0.9,
        }
    }
}

impl AswConfig {
    /// Stock defaults with `Sim.cfg [AI detection] Lost contact time` (minutes) from the
    /// data set.
    pub fn load(vfs: &Vfs) -> Self {
        let mut c = Self::default();
        let minutes = vfs.read("data/Cfg/Sim.cfg").ok().and_then(|b| {
            opensh_formats::ini::Ini::parse(&b, opensh_formats::ini::Comments::Inline)
                .section("AI detection")?
                .get_f64("Lost contact time")
        });
        match minutes {
            Some(m) => c.lost_contact_time = m * 60.0,
            None => tracing::warn!("[AI detection] Lost contact time missing; default used"),
        }
        c
    }
}

/// A ship drops out of the fight for good (engines stopped, no hunting, no steering) when
/// the `Flotability` of her typed damage boxes holding any water, however little, adds up
/// to this (twoteam/ai_escorts_spec_two_team.md 8.2 (A)): each box of the class's `.zon`
/// whose zone type has a non-zero `Flotability` (`data/Zones.cfg`) counts once with its
/// type's value, so same-type boxes count again; a ship whose boxes total under it never
/// drops out by flooding. Our flooding compartments are lengthwise splits of the hull
/// without a type: a box holds water when the compartment its centre lies in does
/// ([`FloatBox`], [`flotation_sum`]).
pub const DROP_OUT_FLOTATION: f64 = 80.0;
/// Without typed boxes (a class with no `.zon`, or none of its boxes typed): the share of
/// the compartments holding water that stands in for the sum, *ours*.
pub const DROP_OUT_FLOODED: f64 = 0.8;
/// ... or when her upright axis lies more than this off the vertical, by heel, trim or both,
/// once she counts as damaged (rad; 8.2 (A): 60°, the hull's own attitude, not its boxes).
/// Gun and rudder damage never cause a drop-out.
pub const DROP_OUT_HEEL: f64 = 60.0 * std::f64::consts::PI / 180.0;

/// A damage box of a class that carries `Flotability` (twoteam/ai_escorts_spec_two_team.md
/// 8.2 (A)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FloatBox {
    /// Metres forward of midships (the centre of the box; model −Z is the bow).
    pub along: f64,
    /// Its zone type's `Flotability`.
    pub flotability: f64,
}

/// The boxes of the class model `model` (`.dat` path) whose zone type has a `Flotability`,
/// each once (*data*: the class's `.zon`, `data/Zones.cfg`).
pub fn float_boxes(vfs: &Vfs, model: &str) -> Vec<FloatBox> {
    let table = crate::air::parts::zones_of(vfs);
    crate::fire::data::placed_boxes(vfs, model)
        .into_iter()
        .filter_map(|b| {
            let def = table.0.zones.get(&u32::try_from(b.zone).ok()?)?;
            (def.flotability > 0.0).then(|| FloatBox {
                along: -(b.lo.z + b.hi.z) / 2.0,
                flotability: def.flotability,
            })
        })
        .collect()
}

/// The summed `Flotability` of the `boxes` lying in a compartment that holds any water:
/// the hull of `length` m is split into `fill.len()` equal compartments, stern first (`fill`
/// how full each is, 0..1); a box counts by the compartment its centre lies in.
pub fn flotation_sum(boxes: &[FloatBox], length: f64, fill: &[f64]) -> f64 {
    let n = fill.len();
    if n == 0 || length <= 0.0 {
        return 0.0;
    }
    boxes
        .iter()
        .filter(|b| {
            let k = ((b.along / length + 0.5) * n as f64)
                .floor()
                .clamp(0.0, (n - 1) as f64);
            fill[k as usize] > 0.0
        })
        .map(|b| b.flotability)
        .sum()
}

/// True for a live AI ship out of the fight ([`DROP_OUT_FLOTATION`], [`DROP_OUT_HEEL`]).
pub fn dropped_out(state: &SimState, id: UnitId) -> bool {
    if !state
        .units
        .get(id.index())
        .is_some_and(|u| u.alive && !u.player && u.kind == UnitKind::Ship)
        || state.damage.hull(id).is_none()
    {
        return false;
    }
    let wet = state.damage.holds_water(id);
    // The hull's own attitude (the flooded hull's list and trim; the sea's rolling is not
    // counted): her upright axis more than 60° off the vertical by heel, trim or both, on
    // a ship that already counts as damaged (answers_round4_detect.md AI 8.2 (A)).
    let damaged = state.damage.integrity(id) < 1.0 || wet;
    if damaged
        && state
            .damage
            .posture(id)
            .is_some_and(|p| tilt(p.list, p.trim) > DROP_OUT_HEEL)
    {
        return true;
    }
    // A dry hull: the flotation sum and the flooded share below are 0, under both limits.
    if !wet {
        return false;
    }
    let fill = state.damage.compartments(id);
    match state.asw.floats.get(&state.class_of(id).model) {
        Some(boxes) if !boxes.is_empty() => {
            let length = state.damage.hull(id).map_or(0.0, |h| h.length);
            flotation_sum(boxes, length, &fill) >= DROP_OUT_FLOTATION
        }
        _ => flooded_share(&fill) >= DROP_OUT_FLOODED,
    }
}

/// The angle (rad) of a hull's upright axis from the vertical at heel `list` and trim
/// `trim` (rad): `cos θ = cos list × cos trim`.
pub fn tilt(list: f64, trim: f64) -> f64 {
    (list.cos() * trim.cos()).clamp(-1.0, 1.0).acos()
}

/// The share of compartments holding any water (`fill`: how full each is, 0..1).
pub fn flooded_share(fill: &[f64]) -> f64 {
    if fill.is_empty() {
        return 0.0;
    }
    fill.iter().filter(|&&f| f > 0.0).count() as f64 / fill.len() as f64
}

/// True while a ship is busy with contacts (twoteam/ai_escorts_spec_two_team.md 6.2 (A)):
/// it hunts (escort AI; an aircraft attacking), or its sensors hold a hostile ship,
/// submarine or aircraft.
pub fn busy_with_contacts(state: &SimState, id: UnitId) -> bool {
    if state
        .asw
        .rows
        .get(id.index())
        .is_some_and(|r| r.mode != EscortMode::Patrol)
        || state.air.attacking(id)
    {
        return true;
    }
    let Some(me) = state.units.get(id.index()) else {
        return false;
    };
    state.sensors.held_by(id).any(|t| {
        state.units.get(t.index()).is_some_and(|u| {
            u.alive
                && crate::sensors::acoustic::hostile(me.side, u.side)
                && matches!(
                    u.kind,
                    UnitKind::Ship | UnitKind::Submarine | UnitKind::Aircraft
                )
        })
    })
}

/// The fastest own speed (m/s) at which both acoustic sets keep `reach` (0..1) of their
/// range under the data's own-speed terms (`sensors::acoustic::model`): the hydrophone's
/// `1 − family speed × (v / speed factor)^1.5` and the sonar's `1 − (v / speed factor)⁴`.
/// Stock (15 / 20 kn, family 0.5) at 0.9: 5.1 kn (hydrophone; the sonar 11.2 kn); OAE and
/// GWX (20 / 15 kn): 6.8 kn.
pub fn listening_speed(cfg: &crate::sensors::acoustic::AcousticConfig, reach: f64) -> f64 {
    let loss = (1.0 - reach).clamp(0.0, 1.0);
    let h = &cfg.hydrophone;
    let hydrophone = if h.family_speed > 0.0 {
        h.speed_reference
            * (loss / h.family_speed)
                .min(2f64.powf(crate::sensors::acoustic::OWN_SPEED_EXPONENT))
                .powf(1.0 / crate::sensors::acoustic::OWN_SPEED_EXPONENT)
    } else {
        f64::INFINITY
    };
    let sonar = cfg.sonar.speed_reference * loss.powf(0.25);
    hydrophone.min(sonar)
}

/// The fastest own speed (m/s) at which the active sonar keeps `reach` (0..1) of its range
/// under the data's own-speed term `1 − (v / speed factor)⁴` (`Sim.cfg [Sonar] Speed factor`,
/// *data*): stock 11.2 kn at 0.9, OAE and GWX 8.4 kn. An escort that lost her contact after
/// a run comes back to listen and ping at this speed (*ours*), where the hydrophone too
/// keeps part of its range ([`listening_speed`]).
pub fn sonar_listening_speed(cfg: &crate::sensors::acoustic::AcousticConfig, reach: f64) -> f64 {
    cfg.sonar.speed_reference * (1.0 - reach).clamp(0.0, 1.0).powf(0.25)
}

/// A depth charge sinking to its depth.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DepthCharge {
    /// The escort that launched it.
    pub escort: UnitId,
    /// Position (mission frame).
    pub position: DVec3,
    /// Depth at which it explodes (m).
    pub detonation_depth: f64,
    /// Its kind.
    pub params: DepthChargeParams,
    /// Contact fused (hedgehog bomb): explodes only on a hull.
    pub contact: bool,
}

/// What the renderer needs of a charge in the water.
#[derive(Debug, Clone, PartialEq)]
pub struct DepthChargeView {
    /// Position (mission frame).
    pub position: DVec3,
    /// Sink rate (m/s; for interpolation).
    pub fall_speed: f64,
    /// A hedgehog bomb.
    pub contact: bool,
    /// Library node name of the charge (its model).
    pub name: String,
}

/// A star shell burning over the sea.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Flare {
    /// The escort that fired it.
    pub escort: UnitId,
    /// Sea-level point under it (mission frame).
    pub position: DVec3,
    /// When it burns out.
    pub until: Tick,
    /// How high it burns above `position` (m; [`FLARE_HEIGHT`]).
    pub height: f64,
}

/// How long a star shell lights the sea (s): about half a minute, tuned; the data gives no
/// burn time.
pub const FLARE_TIME: f64 = 32.0;
/// Radius it lights (m), from where it burns. *Guess.*
pub const FLARE_RADIUS: f64 = 1500.0;
/// The height a star shell is aimed at above the firing gun over its point (m, drawn evenly
/// per round), for the light's distance to a target ([`FLARE_LIGHT`]): no data value; the
/// round is aimed 250–350 m above the gun (twoteam/ai_escorts_spec_two_team.md 5.3 (A);
/// answers_round9_sensors gfxflood r7 AI 2.4 (A)). It bursts there: the fuse's "a little
/// short of and below" along the curved path and the gun's own height above the sea are not
/// modelled (*ours*), and whether the flare sinks is open (A?).
pub const FLARE_HEIGHT: (f64, f64) = (250.0, 350.0);
/// The light it adds to a target within [`FLARE_RADIUS`] (luminance × intensity × d ÷
/// (d + 20 m), d from where it burns ([`FLARE_HEIGHT`]) to the target's centre, none from
/// the radius on:
/// twoteam/ai_escorts_spec_two_team.md 2.4 "The light on the target" (A);
/// answers_round7_weapons_detect r5detect AI 2.4 (A); the value a *guess*).
pub const FLARE_LIGHT: f64 = 0.7;
/// A charge (a depth charge or a contact bomb) that sinks below this is removed without
/// exploding (m; twoteam/behaviour_spec_two_team.md 2.4, 2.17 (A): about 300 m), so deeper
/// settings never go off.
pub const LOST_DEPTH: f64 = 300.0;

/// ASW table: one row per unit plus the charges in the water.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AswState {
    /// Constants.
    #[serde(skip)]
    pub config: AswConfig,
    pub(crate) rows: Vec<escort::Escort>,
    charges: Vec<DepthCharge>,
    /// Scenario date `YYYYMMDD` for the doctrine (set by [`equip`]; 0 = unknown).
    pub date: u32,
    flares: Vec<Flare>,
    /// The charges that went off this tick (read by `damage`).
    detonations: Vec<Detonation>,
    /// Jolt kicks still to come (the smaller kicks after a charge's lurch).
    kicks: Vec<Kick>,
    /// The last kick each boat felt: unit, when, strength (0..1; for the view).
    felt: Vec<(UnitId, Tick, f64)>,
    /// Pushes off the depth still to come (unit, metres left; + up), a data set's
    /// `Tuning::charge_push`.
    pushes: Vec<(UnitId, f64)>,
    /// The libraries the fits come from, read by [`equip`] (or the first
    /// [`equip_units`]) and kept for the groups a campaign adds later (not saved: a
    /// restored scenario is equipped anew). Each group read them again before: 118 times
    /// in a career patrol's first load, 2 GB.
    #[serde(skip)]
    pub(crate) library: Option<std::sync::Arc<AswLibrary>>,
    /// The `Flotability` boxes of each ship class by model path ([`float_boxes`]; read by
    /// [`equip`] / [`equip_units`], not saved).
    #[serde(skip)]
    pub(crate) floats: std::collections::HashMap<String, std::sync::Arc<Vec<FloatBox>>>,
    /// The top of each ship's and boat's main model above its origin (the waterline, m) by
    /// model path, for the aircraft's aim height (`air`) and a ship's seen hull height
    /// (`sensors::sight`; read with the boxes, not saved).
    #[serde(skip)]
    pub(crate) tops: std::collections::HashMap<String, f64>,
    /// The main model's box, the `.sim` draught and a boat's tower box by model path
    /// ([`ModelBox`]; for the seen area, `sensors::sight`; read with the boxes, not saved).
    #[serde(skip)]
    pub(crate) boxes: std::collections::HashMap<String, ModelBox>,
    /// Units that hit a neutral, hostile to every neutral until the tick given
    /// ([`neutral`]; twoteam/ai_escorts_spec_two_team.md 1.3 (A)).
    pub(crate) offenders: Vec<(UnitId, Tick)>,
}

/// A charge that went off this tick: where, its rolled damage effect and its record, its
/// impulse and its range. The damage model takes its damage from `effect` and `damage`
/// alone; the impulse only jolts the boats nearby ([`JOLT_ROLL`]).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Detonation {
    /// Where (mission frame).
    pub position: DVec3,
    /// Damage effect of this charge (uniform within the record's `MinEF`..`MaxEF`).
    pub effect: f64,
    /// Its damage record (`AmmoDamageInfo`).
    pub damage: AmmoDamage,
    /// `explosion_impulse` (the push).
    pub impulse: f64,
    /// `explosion_range` (m).
    pub range: f64,
}

/// One kick of a charge's jolt on a boat: roll (rad), pitch (rad) and heave (m/s).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Kick {
    at: Tick,
    unit: UnitId,
    roll: f64,
    pitch: f64,
    heave: f64,
    /// Push off the depth (m, + up; `Tuning::charge_push`).
    push: f64,
    strength: f64,
}

/// Roll a charge's lurch gives a boat at full jolt (rad; about 4°). *Guess* (the item gives
/// the push in the data's `explosion_impulse`, not its effect in degrees).
pub const JOLT_ROLL: f64 = 0.07;
/// Pitch of the lurch at full jolt (rad; about 2°). *Guess.*
pub const JOLT_PITCH: f64 = 0.035;
/// The speed change (m/s) a charge's first push gives a hull of `mass` kg (twoteam/
/// behaviour_spec_two_team.md 2.17 (A), round 9: `explosion_impulse` × (1 − distance ÷
/// `explosion_range`) ÷ her mass in long tons; the data value counts per long ton): stock
/// 1000 at the hull of a dived VIIC (about 870 t) about 1.15 m/s.
pub fn jolt_speed(impulse: f64, distance: f64, range: f64, mass: f64) -> f64 {
    let tons = mass / crate::physics::params::LONG_TON;
    if tons <= 0.0 {
        return 0.0;
    }
    jolt_strength(impulse, distance, range) * 1000.0 / tons
}
/// The pushes after the first: the span of the delay after the blast (s) and the size as a
/// share of the first push (negative: the other way). twoteam/behaviour_spec_two_team.md
/// 2.17 (A): a second push 1.5 times as large the other way 0.3–0.5 s after the blast, a
/// third 1.5 times back the first way 0.6–0.8 s after it; the three add up to the first.
pub const JOLT_AFTER: [((f64, f64), f64); 2] = [((0.3, 0.5), -1.5), ((0.6, 0.8), 1.5)];
/// Seconds over which a kick fades in [`AswState::jolt`]. *Guess.*
pub const JOLT_FADE: f64 = 1.0;
/// Speed at which a near charge's push (`Tuning::charge_push`) carries the boat off her
/// depth (m/s). *Guess.*
pub const PUSH_SPEED: f64 = 1.5;

/// Strength (0..1+) of a charge's push on a boat `distance` m from the nearest point of her
/// hull: `explosion_impulse` × (1 − distance ÷ `explosion_range`), a straight line, nothing
/// beyond the range (twoteam/behaviour_spec_two_team.md 2.17 (A); *data* for both keys),
/// in units of 1000 of the impulse (stock 1, OAE 0.5, GWX 0.75–1; *ours*: the item leaves
/// the push's effect in degrees open).
pub fn jolt_strength(impulse: f64, distance: f64, range: f64) -> f64 {
    if range <= 0.0 || distance >= range {
        return 0.0;
    }
    impulse.max(0.0) / 1000.0 * (1.0 - distance.max(0.0) / range)
}

impl AswState {
    /// The number of per-unit rows (`crate::save` checks a load kept it).
    pub(crate) fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// Adds the row of a new unit with its class's default fit.
    pub fn on_spawn(&mut self, _id: UnitId, class: &UnitClass) {
        self.rows
            .push(escort::Escort::new(AswFit::default_for(class).launchers));
    }

    /// A unit taken out of the scenario for good (`SimState::release_unit`): its
    /// launchers, radar set and tracks and any salvo it held back are freed (only live
    /// escorts hunt; the charges it dropped carry their own records).
    pub(crate) fn release(&mut self, id: UnitId) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            r.launchers = Vec::new();
            r.radar = None;
            r.radar_tracks = Vec::new();
            r.release();
        }
    }

    /// The charges in the water.
    pub fn charges(&self) -> &[DepthCharge] {
        &self.charges
    }

    /// The charges that went off this tick.
    pub fn detonations(&self) -> &[Detonation] {
        &self.detonations
    }

    /// How hard `unit` is being shaken at `tick` by depth-charge jolts (0 = still; 1 = a
    /// stock charge's lurch at the hull), fading over [`JOLT_FADE`] s after each kick: for
    /// the camera and the interior.
    pub fn jolt(&self, unit: UnitId, tick: Tick) -> f64 {
        self.felt
            .iter()
            .filter(|(u, at, _)| *u == unit && *at <= tick)
            .map(|(_, at, s)| {
                let age = (tick.0 - at.0) as f64 * DT;
                s * (1.0 - age / JOLT_FADE).max(0.0)
            })
            .fold(0.0, f64::max)
    }

    /// The charges as the snapshot shows them.
    pub fn views(&self) -> Vec<DepthChargeView> {
        self.charges
            .iter()
            .map(|c| DepthChargeView {
                position: c.position,
                fall_speed: c.params.fall_speed,
                contact: c.contact,
                name: c.params.name.clone(),
            })
            .collect()
    }

    /// The star shells burning.
    pub fn flares(&self) -> &[Flare] {
        &self.flares
    }

    /// Light from star shells at `position`: [`FLARE_LIGHT`] × its distance term
    /// (`sensors::light_by_distance`) from each burning shell nearer than [`FLARE_RADIUS`]
    /// (each adds its own; 2.4 (A)).
    pub fn illumination(&self, position: DVec3, tick: Tick) -> f64 {
        self.flares
            .iter()
            .filter(|f| f.until > tick)
            .map(|f| (f.position + DVec3::Y * f.height - position).length())
            .filter(|&d| d < FLARE_RADIUS)
            .map(|d| FLARE_LIGHT * crate::sensors::light_by_distance(d))
            .sum()
    }

    /// The doctrine in force (the same in every year).
    pub fn doctrine(&self) -> Doctrine {
        Doctrine::for_date(self.date)
    }

    /// The launchers of a unit.
    pub fn launchers(&self, id: UnitId) -> &[Launcher] {
        self.rows.get(id.index()).map_or(&[], |r| &r.launchers)
    }

    /// Charges left in all launchers of a unit.
    pub fn ammo(&self, id: UnitId) -> u32 {
        self.launchers(id).iter().map(|l| l.ammo).sum()
    }

    /// What an escort is doing (`None` for units that are not escorts).
    pub fn escort(&self, id: UnitId) -> Option<EscortView> {
        self.rows.get(id.index()).map(escort::Escort::view)
    }

    /// An escort's plan start, last fix and sonar range (`crate::inspect`; read only).
    pub(crate) fn debug_plan(&self, id: UnitId) -> Option<(Tick, Option<Tick>, Option<f64>)> {
        self.rows.get(id.index()).map(escort::Escort::debug_plan)
    }

    /// True while unit `id`'s surface-search radar holds `target` (`radar`).
    pub fn radar_holds(&self, id: UnitId, target: UnitId) -> bool {
        self.rows
            .get(id.index())
            .is_some_and(|r| r.radar_tracks.iter().any(|k| k.target == target && k.held))
    }

    /// True while an escort has an alarm (a datum) waiting.
    pub fn alarmed(&self, id: UnitId) -> bool {
        self.rows.get(id.index()).is_some_and(|r| r.alarm.is_some())
    }

    /// True while the ASW AI, not the helmsman, steers the unit.
    pub fn controls(&self, id: UnitId) -> bool {
        self.rows
            .get(id.index())
            .is_some_and(|r| r.mode != EscortMode::Patrol)
    }
}

/// Gives a unit a fit: its acoustic sets (sensors) and launchers (this module).
pub fn set_fit(state: &mut SimState, id: UnitId, fit: AswFit) {
    state
        .sensors
        .acoustic
        .set_sets(id, fit.hydrophone, fit.sonar);
    if let Some(row) = state.asw.rows.get_mut(id.index()) {
        row.launchers = fit.launchers;
        row.radar = fit.radar;
        row.eye = fit.eye;
    }
}

/// A unit's crew skill 0.2..1 ([`Skill`]; the default rating's for a unit without a row).
pub fn crew_skill(state: &SimState, id: UnitId) -> f64 {
    state
        .asw
        .rows
        .get(id.index())
        .map_or(Skill::default().0, |r| r.skill.0)
}

/// Sets a unit's crew skill from its `CrewRating` 0..4 ([`Skill::from_rating`]).
pub fn set_crew_rating(state: &mut SimState, id: UnitId, rating: i64) {
    if let Some(row) = state.asw.rows.get_mut(id.index()) {
        row.skill = Skill::from_rating(rating);
    }
}

/// Loads every unit's fit for `date` (`YYYYMMDD`) from its `.sns`/`.eqp` and the
/// libraries, and the data set's visual, acoustic and ASW constants. Call once after building a
/// scenario.
pub fn equip(vfs: &Vfs, state: &mut SimState, date: u32) {
    let lib = AswLibrary::shared(vfs);
    state.asw.library = Some(lib.clone());
    state.sensors.acoustic.config = crate::sensors::acoustic::AcousticConfig::load(vfs);
    state.sensors.visual = crate::sensors::VisualConfig::load(vfs);
    // Which fire effects carry a light (answers_round9_sensors gfxflood r7 AI 2.4 (A)).
    state.sensors.fire_lights = crate::sensors::firelight::FireLights::load(vfs);
    // The light table of the mission's `SeaType`, for the whole mission (with the sky
    // clock; answers_round5_detect AI 2.6 (D, A)).
    state.sensors.env_light = state.sensors.sky.and_then(|_| {
        crate::sensors::daylight::envlight::EnvLight::load(vfs, state.sensors.sea_type)
    });
    state.asw.config = AswConfig::load(vfs);
    state.asw.date = date;
    for id in state.ids() {
        let fit = lib.fit(vfs, state.class_of(id), state.fit_date(id, date));
        set_fit(state, id, fit);
        load_floats(vfs, state, id);
    }
}

/// The highest point above its origin (m) of a unit's main model object (the `.dat` file,
/// the parsed scene the class's readers share, [`opensh_assets::shared::unit_scene`], which
/// the patrol's read-ahead holds): the box of the first drawn root node's own mesh (the
/// hull, named as the model), placed through its node transform. Its child objects (masts,
/// superstructure parts the file holds as separate nodes) and parts mounted from library
/// files are not part of it (twoteam/behaviour_spec_two_team.md 11.5 (A?), round 4: the box
/// of the target's main model object alone, as the model stores it). A model without such a
/// root takes every drawn node. `None` without a model or when the top is not above the
/// waterline.
fn model_top(vfs: &Vfs, model: &str) -> Option<f64> {
    let b = main_box(vfs, model)?;
    (b.max.y > 0.0).then_some(f64::from(b.max.y))
}

/// The box of a unit's main model object ([`model_top`]'s object) in the model's frame.
fn main_box(vfs: &Vfs, model: &str) -> Option<opensh_core::bounds::Aabb> {
    let scene = opensh_assets::shared::unit_scene(vfs, model).ok()?;
    let main = scene.nodes.iter().find(|n| {
        n.visible
            && n.parent == opensh_formats::container::ObjectId::NONE
            && scene.mesh(n.mesh).is_some()
    });
    let mut lo = glam::Vec3::splat(f32::INFINITY);
    let mut hi = glam::Vec3::splat(f32::NEG_INFINITY);
    for n in scene
        .nodes
        .iter()
        .filter(|n| n.visible && main.is_none_or(|m| m.id == n.id))
    {
        let (Some(mesh), Some(place)) = (
            scene.mesh(n.mesh),
            crate::fire::data::node_transform(&scene, n.id),
        ) else {
            continue;
        };
        for &p in &mesh.positions {
            let q = place.transform_point3(opensh_assets::frame::point(p));
            lo = lo.min(q);
            hi = hi.max(q);
        }
    }
    (lo.x <= hi.x).then_some(opensh_core::bounds::Aabb { min: lo, max: hi })
}

/// What the enemy's eyes and radar count of a ship's or boat's model
/// (twoteam/ai_escorts_spec_two_team.md 2.4 "The seen area", "Which model parts" (A; A? what
/// each model's box holds); answers_round7_weapons_detect r5detect AI 2.4 (A)): the main
/// model object's box (m, the origin the waterline), a ship's `.sim` surfaced `draught` (0 when
/// unset) and, for a boat, the conning tower's own box (height, breadth). A boat takes no
/// `draught`: her box's full height counts as hull and the tower stacks on its top
/// (answers_round9_sensors gfxflood r7 AI 2.4 (A): "No draught").
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ModelBox {
    /// Fore-and-aft length and breadth of the main box.
    pub length: f64,
    pub breadth: f64,
    /// Its bottom and top above the origin (m).
    pub bottom: f64,
    pub top: f64,
    /// The `.sim` `draught` (m; 0: none).
    pub draught: f64,
    /// A boat's tower box: height and breadth (m).
    pub tower: Option<(f64, f64)>,
}

impl ModelBox {
    /// The draught line above the origin: the box's bottom plus `draught`; with `draught`
    /// 0 the box's full height (*reference*: no superstructure term).
    pub fn draught_line(&self) -> f64 {
        if self.draught > 0.0 {
            self.bottom + self.draught
        } else {
            self.top
        }
    }
}

/// The conning tower's own box (height, breadth; m) of a boat's assembled model
/// (twoteam/ai_escorts_spec_two_team.md 2.4, "A boat's tower" (A); answers_round9_sensors
/// gfxflood r7 AI 2.4 (A)): the single model object of the tower, its own box only, not a
/// joint box of the parts under it (periscopes, masts and guns are separate). Which object
/// that is comes from the tower's own `.sim` (*reference*); we take the node the periscopes
/// hang on, its own meshes (*our reading*, A?: which object in each tower model). A boat whose
/// periscopes hang on a root of her model (the tower part of her own hull model, as the XXI's)
/// has no tower term.
fn tower_box(vfs: &Vfs, model: &str) -> Option<(f64, f64)> {
    let m = crate::data::boat_model(vfs, model)?;
    let masts = opensh_assets::masts::periscope_masts(&m);
    let tower = m.nodes.get(masts.first()?.node)?.parent?;
    m.nodes.get(tower)?.parent?;
    let mut lo = glam::Vec3::splat(f32::INFINITY);
    let mut hi = glam::Vec3::splat(f32::NEG_INFINITY);
    for p in m.parts.iter().filter(|p| p.node == tower) {
        let opensh_core::bounds::Aabb { min: a, max: b } = p.mesh.bounds;
        for q in [
            p.transform.transform_point3(a),
            p.transform.transform_point3(b),
        ] {
            lo = lo.min(q);
            hi = hi.max(q);
        }
    }
    let (h, w) = (f64::from(hi.y - lo.y), f64::from((hi.x - lo.x).abs()));
    (h > 0.0 && w > 0.0).then_some((h, w))
}

/// [`ModelBox`] of a unit's class (`None` without a model).
fn model_box(vfs: &Vfs, state: &SimState, id: UnitId, model: &str) -> Option<ModelBox> {
    let b = main_box(vfs, model)?;
    let size = b.max - b.min;
    let (draught, tower) = match &state.class_of(id).params {
        ClassParams::Submarine(_) => (0.0, tower_box(vfs, model)),
        _ => (
            crate::data::read_unit_tree(vfs, &opensh_vfs::sibling(model, "sim"))
                .and_then(|t| t.number("obj_Hydro.Surfaced.draught"))
                .filter(|d| d.is_finite() && *d > 0.0)
                .unwrap_or(0.0),
            None,
        ),
    };
    Some(ModelBox {
        length: f64::from(size.z.abs()),
        breadth: f64::from(size.x.abs()),
        bottom: f64::from(b.min.y),
        top: f64::from(b.max.y),
        draught,
        tower,
    })
}

/// Unit `id`'s [`ModelBox`], once read for its class (`None` without a model or before
/// [`equip`]).
pub fn model_box_of(state: &SimState, id: UnitId) -> Option<&ModelBox> {
    state.asw.boxes.get(&state.class_of(id).model)
}

/// The top of unit `id`'s main model object above its origin, the waterline (m;
/// [`model_top`]), once read for its class (`None` without a model or before [`equip`]).
pub fn model_top_of(state: &SimState, id: UnitId) -> Option<f64> {
    state.asw.tops.get(&state.class_of(id).model).copied()
}

/// Reads the `Flotability` boxes and the model top of a unit's class once.
fn load_floats(vfs: &Vfs, state: &mut SimState, id: UnitId) {
    if !matches!(
        state.units[id.index()].kind,
        UnitKind::Ship | UnitKind::Submarine
    ) {
        return;
    }
    let model = state.class_of(id).model.clone();
    if !state.asw.tops.contains_key(&model)
        && let Some(top) = model_top(vfs, &model)
    {
        state.asw.tops.insert(model.clone(), top);
    }
    if !state.asw.boxes.contains_key(&model)
        && let Some(b) = model_box(vfs, state, id, &model)
    {
        state.asw.boxes.insert(model.clone(), b);
    }
    if state.units[id.index()].kind == UnitKind::Ship && !state.asw.floats.contains_key(&model) {
        let boxes = std::sync::Arc::new(float_boxes(vfs, &model));
        state.asw.floats.insert(model, boxes);
    }
}

/// [`equip`] for some units only (units added to a running scenario): their dated fits;
/// the configuration already loaded stays.
pub fn equip_units(vfs: &Vfs, state: &mut SimState, date: u32, ids: &[UnitId]) {
    if ids.is_empty() {
        return;
    }
    let lib = state
        .asw
        .library
        .get_or_insert_with(|| AswLibrary::shared(vfs))
        .clone();
    for &id in ids {
        let fit = lib.fit(vfs, state.class_of(id), state.fit_date(id, date));
        set_fit(state, id, fit);
        load_floats(vfs, state, id);
    }
}

/// A charge going off: where, whose, its impulse and range, and its damage record.
type Blast = ((DVec3, UnitId, f64, f64), AmmoDamage);

/// The anti-submarine systems' per-tick buffers (`scratch`).
#[derive(Default)]
pub(crate) struct AswScratch {
    /// Which units are escorts, and each escort's own best fix (`escort::think`).
    escorts: Vec<bool>,
    own: Vec<Option<(UnitId, crate::sensors::acoustic::Fix, u8)>>,
    /// The rows whose mode is not patrol, kept up to date while the escorts think
    /// (`escort::think`).
    hunting: Vec<usize>,
    /// This tick's torpedo attacks (`escort::Attacked`; `escort::alarms`).
    hits: Vec<escort::Attacked>,
    /// The running torpedoes a lookout can see and one ship's sightings of them, the live
    /// submarines (`escort::alarms`).
    running: Vec<UnitId>,
    seen_wakes: Vec<crate::weapons::wake::WakeSighting>,
    subs: Vec<UnitId>,
    /// One escort's charges to launch: position, launcher, lateral offset and distance ahead
    /// of her stern (for her own safe setting; `escort::run_patterns`).
    launches: Vec<(DVec3, usize, f64, f64)>,
    /// The live hulls (unit, body, length, beam, a boat), the charges going off, the boats a
    /// charge may jolt ([`update`]).
    boats: Vec<(UnitId, Body, f64, f64, bool)>,
    exploded: Vec<Blast>,
    jolted: Vec<UnitId>,
    /// One escort radar sweep's echoes: boat, time to hold it, position, velocity
    /// (`radar::sweep`).
    seen: Vec<(UnitId, f64, bool, DVec3, DVec3)>,
}

/// Deterministic number in [0, 1) for the ASW AI (seed, tick, unit, salt).
pub(crate) fn roll(state: &SimState, tick: Tick, unit: UnitId, salt: u64) -> f64 {
    unit_random(state.seed, tick, unit, Stream::AswAi.salt() + salt)
}

#[cfg(test)]
mod flotation_tests {
    use super::*;

    #[test]
    fn flotation_counts_each_box_in_a_wet_compartment_once() {
        // A 100 m hull in four compartments, stern first: boxes at -40 (30), -10 (40),
        // 10 (40), 10 again (3) and 40 (30).
        let boxes = [
            FloatBox {
                along: -40.0,
                flotability: 30.0,
            },
            FloatBox {
                along: -10.0,
                flotability: 40.0,
            },
            FloatBox {
                along: 10.0,
                flotability: 40.0,
            },
            FloatBox {
                along: 12.0,
                flotability: 3.0,
            },
            FloatBox {
                along: 40.0,
                flotability: 30.0,
            },
        ];
        assert_eq!(flotation_sum(&boxes, 100.0, &[0.0; 4]), 0.0);
        // Water in the second compartment alone: its one box.
        assert_eq!(flotation_sum(&boxes, 100.0, &[0.0, 0.1, 0.0, 0.0]), 40.0);
        // The third holds two boxes: 43; with the second 83, past the drop-out sum.
        assert_eq!(flotation_sum(&boxes, 100.0, &[0.0, 0.0, 0.2, 0.0]), 43.0);
        assert!(flotation_sum(&boxes, 100.0, &[0.0, 0.1, 0.2, 0.0]) >= DROP_OUT_FLOTATION);
        // All wet is the ship's total, 143; a ship totalling under 80 could never reach it.
        assert_eq!(flotation_sum(&boxes, 100.0, &[1.0; 4]), 143.0);
        assert_eq!(flotation_sum(&boxes[..1], 100.0, &[1.0; 4]), 30.0);
    }
}
