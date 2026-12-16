//! Anti-submarine warfare (owner: asw): escort AI, depth-charge patterns and the charges
//! in the water. Model, numbers and sources: `documentation/simulation/README.md`, "Escorts and
//! depth charges".
//!
//! Per tick: [`orders`] (after the helmsmen) lets every escort decide from its contacts of
//! the previous tick and steer through normal orders; [`update`] (after weapons, before
//! damage) runs the depth-charge patterns, sinks the charges and detonates them at their
//! depth (`Explosion` + `DepthChargeDetonated`; `damage` applies the shock). Charges are
//! not units: they live in this module's table and appear in the snapshot. Hedgehog bombs
//! are contact fused: they explode only on a hull. Star shells light the sea for the
//! visual sensors ([`AswState::illumination`]).

pub mod data;
pub mod doctrine;
pub mod escort;
pub mod radar;
mod save;

use glam::DVec3;
use opensh_vfs::Vfs;

pub use data::{
    AswFit, AswLibrary, DepthChargeParams, Launcher, LauncherKind, STOCK_DEPTH_CHARGE_DAMAGE,
};
pub use doctrine::{Doctrine, Skill};
pub use escort::{EscortMode, EscortView, HEDGEHOG_BOMBS};

use crate::command::{Command, EngineOrder, Order};
use crate::event::{SimEvent, SimEventKind};
use crate::guns::data::AmmoDamage;
use crate::mission::{MissionError, Scenario};
use crate::physics::{KNOT, ShipParams, params::order_index};
use crate::rng::{Stream, unit_random};
use crate::scratch::refill;
use crate::state::{Body, ClassParams, Side, SimState, UnitClass, UnitId, UnitKind};
use crate::time::{DT, Tick};

/// Constants of the escort AI and the patterns. Defaults: data where it exists, else
/// history or guesses (marked).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AswConfig {
    /// How long an escort hunts a lost contact before it resumes its route (s). *Data*:
    /// `Sim.cfg [AI detection] Lost contact time` (15 min stock).
    pub lost_contact_time: f64,
    /// Charges per pattern. *Historical*: rails and throwers laid 9 or 10
    /// (`notes/history/asw.md`).
    pub pattern_size: u32,
    /// Speed of the attack run (m/s). *Historical*: about 15 kt; capped at 80 % of the
    /// escort's flank speed *(guess)*.
    pub attack_speed: f64,
    /// A hunting escort runs at its sprint speed (the ship's telegraph Ahead Full, *data*:
    /// stock 0.94 of flank) while its datum is farther than this, in `Investigate` beyond
    /// the hold-off and in an `Attack` approach (m). *Guess* (the hull needs about this
    /// much to come down to the listening speed). Observed: a hunting warship is heard
    /// "Moving Fast" (`Contacts.cfg [ContactSpeeds] Warship`: 19–35 kt).
    pub run_distance: f64,
    /// The listening speed (sweeping near a datum, searching, holding off) is the fastest
    /// at which both the hydrophone and the sonar keep this share of their reach under
    /// the data's own-speed terms (`Sim.cfg [Hydrophone]`/`[Sonar] Speed factor`;
    /// [`listening_speed`]). *Guess*: 0.9 (stock 5.1 kn, OAE and GWX 6.8 kn; at 0.8, 8.1 kn
    /// stock, a boat could trail a searching escort in its stern baffles, test
    /// `real_academy_pinging_escort_finds_a_closing_boat`).
    pub listening_reach: f64,
    /// Interval between two charges from the racks (s). *Guess.*
    pub drop_interval: f64,
    /// Distance past the aim point before turning for the next run (m). *Guess.*
    pub open_distance: f64,
    /// Every second charge is set this much deeper (m). *Guess.*
    pub layer: f64,
    /// Escorts within this distance of a torpedoed own-side ship investigate (m). *Guess.*
    pub alarm_range: f64,
    /// A fix older than this does not start a new attack run (s). *Guess.*
    pub attack_fix_age: f64,
    /// Investigating ends this close to the datum (m); also the search's turn radius.
    /// *Guess.*
    pub datum_radius: f64,
    /// Inside this distance of the datum the escort slows to the sweep speed, bow on, to
    /// keep the contact in the sonar's forward arc (m). *Guess.*
    pub standoff: f64,
    /// Speed of the partner's creeping attack, sonar off (m/s). *Historical*: about 5 kt
    /// ([SON]).
    pub creep_speed: f64,
    /// Search circle radius at the start (m) and its growth (m/s). *Guess.*
    pub search_radius: f64,
    /// See `search_radius`.
    pub search_growth: f64,
}

impl Default for AswConfig {
    fn default() -> Self {
        Self {
            lost_contact_time: 15.0 * 60.0,
            pattern_size: 10,
            attack_speed: 15.0 * KNOT,
            run_distance: 2000.0,
            listening_reach: 0.9,
            drop_interval: 3.0,
            open_distance: 800.0,
            layer: 15.0,
            alarm_range: 5000.0,
            attack_fix_age: 120.0,
            datum_radius: 200.0,
            standoff: 800.0,
            creep_speed: 5.0 * KNOT,
            search_radius: 800.0,
            search_growth: 1.0,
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

/// A depth charge sinking to its depth.
#[derive(Debug, Clone, PartialEq)]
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
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flare {
    /// The escort that fired it.
    pub escort: UnitId,
    /// Sea-level point under it (mission frame).
    pub position: DVec3,
    /// When it burns out.
    pub until: Tick,
}

/// How long a star shell lights the sea (s). *Observed*: "about half a minute" in the
/// original stock game (`notes/observed/combat/night-escorts.md`); the data gives no burn
/// time.
pub const FLARE_TIME: f64 = 32.0;
/// Radius it lights (m). *Guess.*
pub const FLARE_RADIUS: f64 = 1500.0;
/// Share of the night's darkness it takes away at its centre (0..1; falls to 0 at the
/// radius). *Guess.*
pub const FLARE_LIGHT: f64 = 0.7;
/// Contact bombs deeper than this are gone without effect (m). *Guess* (the data's
/// 2500 m detonation depth reads as "never").
const CONTACT_MAX_DEPTH: f64 = 400.0;

/// ASW table: one row per unit plus the charges in the water.
#[derive(Debug, Clone, Default)]
pub struct AswState {
    /// Constants.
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
    pub(crate) library: Option<std::sync::Arc<AswLibrary>>,
}

/// A charge that went off this tick: where, its rolled damage effect and its record, its
/// impulse and its range. The damage model takes its damage from `effect` and `damage`
/// alone; the impulse only jolts the boats nearby ([`JOLT_ROLL`]).
#[derive(Debug, Clone, Copy, PartialEq)]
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
#[derive(Debug, Clone, Copy, PartialEq)]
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

/// Roll a charge's lurch gives a boat at full jolt (rad; about 4°). *Guess.*
pub const JOLT_ROLL: f64 = 0.07;
/// Pitch of the lurch at full jolt (rad; about 2°). *Guess.*
pub const JOLT_PITCH: f64 = 0.035;
/// Vertical speed of the lurch at full jolt (m/s). *Guess.*
pub const JOLT_HEAVE: f64 = 0.6;
/// The kicks after the lurch: delay (s) and share of the lurch. The observer, 2026-12-12: the
/// boat lurches when a charge goes off nearby, then a couple of smaller kicks a moment
/// later. Delays and shares *guesses*.
pub const JOLT_AFTER: [(f64, f64); 2] = [(0.6, 0.4), (1.5, 0.2)];
/// Seconds over which a kick fades in [`AswState::jolt`]. *Guess.*
pub const JOLT_FADE: f64 = 1.0;
/// Speed at which a near charge's push (`Tuning::charge_push`) carries the boat off her
/// depth (m/s). *Guess.*
pub const PUSH_SPEED: f64 = 1.5;

/// Strength (0..1+) of a charge's jolt on a boat `distance` m from its hull: impulse /
/// 1000 (stock 1, OAE 0.5, GWX 0.75–1; *data*) × (1 − distance / range)², nothing beyond
/// the charge's `explosion_range` (*data*). The shape is a *guess*.
pub fn jolt_strength(impulse: f64, distance: f64, range: f64) -> f64 {
    if range <= 0.0 || distance >= range {
        return 0.0;
    }
    impulse.max(0.0) / 1000.0 * (1.0 - distance.max(0.0) / range).powi(2)
}

impl AswState {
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

    /// Light from star shells at `position` (0..[`FLARE_LIGHT`]).
    pub fn illumination(&self, position: DVec3, tick: Tick) -> f64 {
        self.flares
            .iter()
            .filter(|f| f.until > tick)
            .map(|f| {
                let d = (f.position - position).x.hypot((f.position - position).z);
                FLARE_LIGHT * (1.0 - d / FLARE_RADIUS).max(0.0)
            })
            .fold(0.0, f64::max)
    }

    /// The doctrine in force (from [`AswState::date`]).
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
    state.asw.config = AswConfig::load(vfs);
    state.asw.date = date;
    for id in state.ids() {
        let fit = lib.fit(vfs, state.class_of(id), state.fit_date(id, date));
        set_fit(state, id, fit);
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
    }
}

/// Orders the player gives that imply another: rigging for silent running slows the
/// engines to ahead slow when they run faster than it (manual: silent running and slow
/// speed); an ordered speed already at or below ahead slow is kept.
pub fn expand_orders(state: &SimState, orders: &mut Vec<Order>) {
    for k in 0..orders.len() {
        let o = orders[k];
        if !matches!(o.command, Command::SilentRunning(true))
            || o.unit.index() >= state.units.len()
            || crate::crew::posts::refusal(state, &o).is_some()
        {
            continue;
        }
        let helm = state.physics.helm(o.unit);
        let slow = slow_speed(state, o.unit);
        if helm.ordered_speed.is_some_and(|v| v > slow)
            || order_index(helm.telegraph) > order_index(EngineOrder::Slow)
        {
            orders.push(Order {
                unit: o.unit,
                command: Command::Telegraph(EngineOrder::Slow),
            });
        }
    }
}

/// Speed of ahead slow for `unit` on its present plant (diesels surfaced, electric
/// submerged; m/s). An ordered speed at or below it is left alone by silent running.
fn slow_speed(state: &SimState, unit: UnitId) -> f64 {
    let body = &state.bodies[unit.index()];
    match &state.class_of(unit).params {
        ClassParams::Submarine(p) => {
            let max = if crate::physics::SubmarineParams::surfaced(body) {
                p.ship.max_speed()
            } else {
                p.electric.max_speed
            };
            p.ship.telegraph.fraction(EngineOrder::Slow) * max
        }
        ClassParams::Ship(p) => p.telegraph.fraction(EngineOrder::Slow) * p.max_speed(),
        ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => 0.0,
    }
}

/// The escorts decide and steer (after the helmsmen, before the orders are applied).
pub fn orders(state: &mut SimState, orders: &mut Vec<Order>, events: &mut Vec<SimEvent>) {
    escort::think(state, orders, events);
}

/// Runs the patterns, sinks and detonates the charges (after weapons, before damage).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let mut scratch = std::mem::take(&mut state.scratch.asw);
    escort::alarms(state, events, &mut scratch);
    escort::run_patterns(state, &mut scratch.launches, events);
    let tick = state.tick;
    state.asw.flares.retain(|f| f.until > tick);
    refill(
        &mut scratch.boats,
        state
            .ids()
            .filter(|&t| {
                let u = &state.units[t.index()];
                u.alive && u.kind == UnitKind::Submarine
            })
            .map(|t| {
                let (l, b) = state.class_of(t).length_beam();
                (state.bodies[t.index()], l, b)
            }),
    );
    apply_kicks(state);
    let AswScratch {
        boats,
        exploded,
        jolted,
        ..
    } = &mut scratch;
    exploded.clear();
    for c in &mut state.asw.charges {
        c.position.y -= c.params.fall_speed * DT;
        if c.contact {
            if boats.iter().any(|(b, l, w)| on_hull(c.position, b, *l, *w)) {
                exploded.push((
                    (
                        c.position,
                        c.escort,
                        c.params.impulse,
                        c.params.explosion_range,
                    ),
                    c.params.damage,
                ));
                c.detonation_depth = 0.0;
            } else if -c.position.y >= c.detonation_depth.min(CONTACT_MAX_DEPTH) {
                c.detonation_depth = 0.0;
            }
        } else if -c.position.y >= c.detonation_depth {
            c.position.y = -c.detonation_depth;
            exploded.push((
                (
                    c.position,
                    c.escort,
                    c.params.impulse,
                    c.params.explosion_range,
                ),
                c.params.damage,
            ));
        }
    }
    state
        .asw
        .charges
        .retain(|c| -c.position.y < c.detonation_depth);
    state.asw.detonations.clear();
    for (k, &((position, escort, strength, range), d)) in exploded.iter().enumerate() {
        let effect = d.min_effect
            + (d.max_effect - d.min_effect)
                * roll(state, tick, escort, Stream::ChargeEffect.salt() + k as u64);
        state.asw.detonations.push(Detonation {
            position,
            effect,
            damage: d,
            impulse: strength,
            range,
        });
        jolt_boats(state, jolted, position, strength, range);
        state.sensors.acoustic.add_disturbance(position, tick);
        events.push(SimEvent {
            tick,
            kind: SimEventKind::Explosion { position, strength },
        });
        events.push(SimEvent {
            tick,
            kind: SimEventKind::DepthChargeDetonated {
                position,
                strength,
                range,
            },
        });
    }
    state.scratch.asw = scratch;
}

/// A charge going off: where, whose, its impulse and range, and its damage record.
type Blast = ((DVec3, UnitId, f64, f64), AmmoDamage);

/// The anti-submarine systems' per-tick buffers (`scratch`).
#[derive(Default)]
pub(crate) struct AswScratch {
    /// Which units are escorts, and each escort's own best fix (`escort::think`).
    escorts: Vec<bool>,
    own: Vec<Option<(UnitId, crate::sensors::acoustic::Fix, u8)>>,
    /// This tick's torpedo hits (target, position) and the star shells they bring
    /// (`escort::alarms`).
    hits: Vec<(UnitId, DVec3)>,
    flares: Vec<(UnitId, DVec3)>,
    /// One escort's charges to launch: position, depth setting, launcher
    /// (`escort::run_patterns`).
    launches: Vec<(DVec3, f64, usize)>,
    /// The live boats (body, length, beam), the charges going off, the boats a charge may
    /// jolt ([`update`]).
    boats: Vec<(Body, f64, f64)>,
    exploded: Vec<Blast>,
    jolted: Vec<UnitId>,
    /// One escort radar sweep's echoes: boat, time to hold it, position, velocity
    /// (`radar::sweep`).
    seen: Vec<(UnitId, f64, DVec3, DVec3)>,
}

/// Jolts every live boat within `range` of a charge going off at `position`: a lurch now
/// (roll and pitch away from the blast, heave away from it) and the smaller kicks of
/// [`JOLT_AFTER`] later. Physics lets the kicks die away (roll, pitch and vertical speed
/// lag back to their wanted values). No damage: that is `damage`'s, from the record.
fn jolt_boats(
    state: &mut SimState,
    boats: &mut Vec<UnitId>,
    position: DVec3,
    impulse: f64,
    range: f64,
) {
    let tick = state.tick;
    refill(
        boats,
        state.live_ids().filter(|&t| {
            let u = &state.units[t.index()];
            u.alive && u.kind == UnitKind::Submarine
        }),
    );
    for &unit in boats.iter() {
        let Some(distance) = crate::damage::distance_to_hull(state, unit, position) else {
            continue;
        };
        let s = jolt_strength(impulse, distance, range);
        if s <= 0.0 {
            continue;
        }
        let b = state.bodies[unit.index()];
        let away = b.position - position;
        let right = DVec3::new(b.heading.cos(), 0.0, b.heading.sin());
        let sign = |v: f64| if v >= 0.0 { 1.0 } else { -1.0 };
        // A blast to port heels her to starboard; one astern lifts the stern (bow down);
        // one below lifts her.
        let roll = JOLT_ROLL * s * sign(away.dot(right));
        let pitch = -JOLT_PITCH * s * sign(away.dot(b.forward()));
        let heave = JOLT_HEAVE * s * sign(away.y);
        // A data set may have the blast push her off her depth (GWX).
        let push = if crate::physics::SubmarineParams::surfaced(&b) {
            0.0
        } else {
            state.tuning.charge_push.max(0.0) * s * sign(away.y)
        };
        state.asw.kicks.push(Kick {
            at: tick,
            unit,
            roll,
            pitch,
            heave,
            push,
            strength: s,
        });
        for (delay, share) in JOLT_AFTER {
            state.asw.kicks.push(Kick {
                at: Tick(tick.0 + (delay / DT).round() as u64),
                unit,
                roll: roll * share,
                pitch: pitch * share,
                heave: heave * share,
                push: push * share,
                strength: s * share,
            });
        }
    }
    apply_kicks(state);
}

/// Applies the kicks that are due and carries on the pushes ([`PUSH_SPEED`]).
fn apply_kicks(state: &mut SimState) {
    let mut pushes = std::mem::take(&mut state.asw.pushes);
    pushes.retain_mut(|(unit, left)| {
        if !state.units[unit.index()].alive {
            return false;
        }
        let step = left.abs().min(PUSH_SPEED * DT).copysign(*left);
        state.bodies[unit.index()].position.y += step;
        *left -= step;
        left.abs() > 1e-6
    });
    state.asw.pushes = pushes;
    let tick = state.tick;
    let (due, later): (Vec<Kick>, Vec<Kick>) =
        state.asw.kicks.drain(..).partition(|k| k.at <= tick);
    state.asw.kicks = later;
    for k in due {
        if !state.units[k.unit.index()].alive {
            continue;
        }
        let b = &mut state.bodies[k.unit.index()];
        b.roll += k.roll;
        b.pitch += k.pitch;
        b.vertical_speed += k.heave;
        if k.push != 0.0 {
            state.asw.pushes.push((k.unit, k.push));
        }
        state.asw.felt.retain(|(u, ..)| *u != k.unit);
        state.asw.felt.push((k.unit, tick, k.strength));
    }
}

/// True if `p` touches the hull of a boat at `b` (length `l`, beam `w`; height from the
/// reference point −8 .. +3 m, a guess for a hull about 5 m deep plus the tower).
fn on_hull(p: DVec3, b: &Body, l: f64, w: f64) -> bool {
    let d = p - b.position;
    let fwd = b.forward();
    let right = DVec3::new(b.heading.cos(), 0.0, b.heading.sin());
    d.dot(fwd).abs() <= 0.5 * l
        && d.dot(right).abs() <= 0.5 * w + 0.5
        && (-8.0..=3.0).contains(&d.y)
}

/// Puts one contact-fused bomb (hedgehog) in the water at `position`.
pub fn launch_contact(
    state: &mut SimState,
    escort: UnitId,
    position: DVec3,
    params: &DepthChargeParams,
) {
    state.asw.charges.push(DepthCharge {
        escort,
        position: DVec3::new(position.x, 0.0, position.z),
        detonation_depth: params.default_depth.max(1.0),
        params: params.clone(),
        contact: true,
    });
}

/// An escort fires a star shell over `position` (`StarShell`; it lights the sea for
/// [`FLARE_TIME`]).
pub fn fire_star_shell(
    state: &mut SimState,
    escort: UnitId,
    position: DVec3,
    events: &mut Vec<SimEvent>,
) {
    let tick = state.tick;
    let position = DVec3::new(position.x, 0.0, position.z);
    state.asw.flares.push(Flare {
        escort,
        position,
        until: Tick(tick.0 + (FLARE_TIME / DT) as u64),
    });
    events.push(SimEvent {
        tick,
        kind: SimEventKind::StarShell { escort, position },
    });
}

/// Puts one charge in the water (used by the patterns and by tests).
pub fn launch(
    state: &mut SimState,
    escort: UnitId,
    position: DVec3,
    setting: f64,
    params: &DepthChargeParams,
    salt: u64,
    events: &mut Vec<SimEvent>,
) {
    let r = unit_random(
        state.seed,
        state.tick,
        escort,
        Stream::ChargeDepth.salt() + salt,
    );
    let depth = (setting + params.depth_precision * (2.0 * r - 1.0)).max(2.0);
    let position = DVec3::new(position.x, 0.0, position.z);
    state.asw.charges.push(DepthCharge {
        escort,
        position,
        detonation_depth: depth,
        params: params.clone(),
        contact: false,
    });
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::DepthChargeLaunched {
            escort,
            position,
            depth,
        },
    });
}

/// Class name of the slice escort (stock Flower-class corvette).
pub const SLICE_ESCORT_CLASS: &str = "COFlower";

/// A stand-in Flower-class corvette when the data cannot be loaded (unit catalogue
/// values, `notes/content/units/unit-folders.md`: 60.6 × 9.7 m, 950 t, 16 kt, `UnitType` 1).
pub fn stand_in_escort_class() -> UnitClass {
    let mut ship = ShipParams::default();
    ship.hull.length = 60.6;
    ship.hull.beam = 9.7;
    ship.hull.draught = 3.5;
    ship.mass = 950.0e3;
    ship.mast = Some(20.9);
    ship.propulsion.max_speed = 16.0 * KNOT;
    ship.unit_type = 1;
    UnitClass {
        name: SLICE_ESCORT_CLASS.into(),
        model: "data/Sea/NCO_Flower/NCO_Flower.dat".into(),
        params: ClassParams::Ship(ship),
    }
}

/// `UnitType` code of a corvette (`notes/content/units/unit-folders.md`, "Unit type codes").
const CORVETTE: i32 = 1;

/// The slice escort's class from the data: [`SLICE_ESCORT_CLASS`]; in a data set without
/// that class id (OAE has the corvette as `COFlowerV2`) a corvette whose class id starts with
/// it, else the data set's first corvette by class id. `None` when the data has no corvette.
pub fn slice_escort_class(vfs: &Vfs) -> Option<UnitClass> {
    if let Ok(class) = crate::data::load_unit_class(vfs, SLICE_ESCORT_CLASS) {
        return Some(class);
    }
    let catalog = crate::data::UnitCatalog::build(vfs);
    let ships = catalog
        .entries()
        .iter()
        .filter(|e| e.kind == UnitKind::Ship);
    let prefix = SLICE_ESCORT_CLASS.to_lowercase();
    let (named, others): (Vec<_>, Vec<_>) =
        ships.partition(|e| e.class_name.to_lowercase().starts_with(&prefix));
    named.into_iter().chain(others).find_map(|e| {
        let class = crate::data::load_entry(vfs, e).ok()?;
        let ClassParams::Ship(ship) = &class.params else {
            return None;
        };
        (ship.unit_type == CORVETTE).then_some(class)
    })
}

/// The slice scenario (`mission::slice_scenario`: its units, realism, fits and crew) plus
/// a corvette escorting the merchant: 1500 m ahead of it on the same course and speed,
/// fitted for 1941-06-01 (stock: Type 123 hydrophone and Type 128 sonar, two racks, two
/// K-guns). The corvette is [`slice_escort_class`]'s.
pub fn slice_escort_scenario(vfs: &Vfs, seed: u64) -> Result<Scenario, MissionError> {
    let mut scenario = crate::mission::slice_units(vfs, seed)?;
    let state = &mut scenario.state;
    let class = slice_escort_class(vfs).unwrap_or_else(|| {
        tracing::warn!("no corvette in the data; the slice escort is a stand-in");
        stand_in_escort_class()
    });
    let class_id = state.add_class(class);
    let merchant = state
        .ids()
        .find(|&id| state.units[id.index()].kind == UnitKind::Ship)
        .ok_or_else(|| MissionError::Invalid("slice scenario has no merchant".into()))?;
    let mb = state.bodies[merchant.index()];
    let start = mb.position + mb.forward() * 1500.0;
    let escort = state.spawn(
        "Escort",
        UnitKind::Ship,
        Side::Allies,
        class_id,
        false,
        Body {
            position: start,
            ..mb
        },
    );
    let far = start + mb.forward() * 60_000.0;
    state.ai.set_route(
        escort,
        crate::ai::Route::new(vec![crate::ai::Waypoint::new(far, mb.speed)], mb.speed),
    );
    crate::mission::finish_scenario(
        vfs,
        state,
        crate::mission::SLICE_DATE,
        crate::mission::SLICE_CREW_RATING,
    );
    scenario.report.spawned += 1;
    Ok(scenario)
}

/// Deterministic number in [0, 1) for the ASW AI (seed, tick, unit, salt).
pub(crate) fn roll(state: &SimState, tick: Tick, unit: UnitId, salt: u64) -> f64 {
    unit_random(state.seed, tick, unit, Stream::AswAi.salt() + salt)
}
