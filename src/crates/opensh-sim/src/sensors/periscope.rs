//! Periscopes (owner: damage/sensors): each submarine's attack and observation periscope,
//! raised and lowered by order, and how much of them stands above the water. Model, numbers
//! and guesses: `documentation/simulation/sensors.md`, "Sensors", "Periscopes".
//!
//! Every boat of the data has both periscopes (`Basic.cfg` equipment slots 0
//! `AttackPeriscope` and 1 `ObservationPeriscope`, `.sns` nodes `O02`/`O03` linking the
//! `Periscope` set; `notes/content/units/submarines.md`). A periscope moves between lowered (0)
//! and fully raised (1) over its tower's `ext_time` ÷ (1 − the mast's damage) ([`damage`],
//! [`MastSpec::full_time_at`]) and rises its `max_height` (the
//! `obj_Extensible` controllers of the conning tower's `.sim`, [`MastSpec`], [`load_masts`];
//! `notes/formats/dat/unit-assembly.md`, "Periscope masts"); the data's commands raise one
//! step or the whole way and can stop it (`Commands_en.cfg` `Rise_periscope`,
//! `Rise_whole_periscope`, `Stop_periscope`), so an order gives the share of the travel to
//! go to. The head stands at the model's housed head plus the raised travel above the
//! boat's reference point, the same head the renderer draws; for a class without tower
//! data, [`PERISCOPE_EYE_HEIGHT`] above the water when fully raised at the ordered periscope
//! depth.
//!
//! The boat sees through a periscope whose head is above the water and not washed
//! ([`eye`]): in a seaway a wave over the head, or one coming within [`WASH_RUN_UP`] × `H_s`
//! of it (run-up on the tube and spray), washes the optic, which then streams for
//! [`WASH_CLEAR_TIME`] after the water falls away. The enemy
//! sees only the raised masts above the water, each its whole model box over the height its
//! tip stands out ([`masts`]; twoteam/ai_escorts_spec_two_team.md 2.4, 2.14 (A)); the visual
//! sensor accumulates detection
//! over the exposure time (`sensors::update`). A boat that dives with a periscope raised lowers it once the head is
//! [`AUTO_LOWER_SUBMERGENCE`] under and she is still going down ([`AUTO_LOWER_SINK_RATE`]);
//! held at a depth, a periscope can be raised with its head under the water (it shows the
//! water); a periscope out of action cannot be raised, and a destroyed one drops to housed
//! at once and is not drawn ([`destroyed`], [`PeriscopeView::destroyed`]).
//!
//! A boat whose model carries a snorkel mast (`obj_Snorkel`, [`SnorkelSpec`]) raises it
//! beside the periscopes ([`SnorkelMast`]; `documentation/simulation/depth/snorkel-mast.md`):
//! its level moves toward the order ([`snorkel_wanted`]) at (1 − damage) ÷ `ext_time` per
//! second, a destroyed snorkel drops to stowed and is not drawn, and the physics' snorkel
//! line follows the mast's state ([`snorkel_line`], `SubmarineParams::snorkel_line_at`).

mod save;

use crate::command::{Command, Order};
use crate::event::{SimEvent, SimEventKind};
use crate::physics::WaveView;
use crate::state::{Body, ClassParams, SimState, UnitClass, UnitId, UnitKind};
use crate::time::DT;

use super::{PERISCOPE_EYE_HEIGHT, PERISCOPE_MARGIN, SURFACED_MAX_DEPTH};
use crate::physics::SubmarineParams;
use opensh_assets::masts::{SnorkelGeometry, SnorkelKind};

/// Travel (m) of a periscope whose class has no tower data: the stock data's value for
/// every boat (`max_height`).
pub const FALLBACK_TRAVEL: f64 = 5.0;
/// Time (s) for the full travel of a periscope whose class has no tower data: the stock
/// data's value for every boat (`ext_time`).
pub const FALLBACK_EXT_TIME: f64 = 10.0;

/// A wave coming within this share of the significant wave height of the head washes the
/// optic: the water running up the tube and the spray off the crest. *Guess*: makes the
/// scope at periscope depth hard to use in a heavy sea, the waves covering it at times.
pub const WASH_RUN_UP: f64 = 0.25;
/// Seconds a washed optic streams, blind, after the water falls below the head: the lens
/// clears in about 1 s after breaking the surface (tuned).
pub const WASH_CLEAR_TIME: f64 = 1.0;

/// One periscope's figures from the data (`obj_Extensible` of its tower; [`load_masts`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MastSpec {
    /// Full travel (m, `max_height`).
    pub travel: f64,
    /// Time for the full travel, up or down (s, `ext_time`).
    pub ext_time: f64,
    /// Height of the housed head above the boat's reference point (m): the top of the
    /// model's tube at rest. `None`: unknown (no model), the head then stands
    /// [`PERISCOPE_EYE_HEIGHT`] above the water fully raised at periscope depth.
    pub housed_head: Option<f64>,
    /// The mast's box across and along the boat (m: its breadth and length, the model's
    /// tube and head); `None` without a model ([`HEAD_WIDTH`]).
    pub section: Option<(f64, f64)>,
}

impl MastSpec {
    /// For a class without tower data.
    pub const FALLBACK: MastSpec = MastSpec {
        travel: FALLBACK_TRAVEL,
        ext_time: FALLBACK_EXT_TIME,
        housed_head: None,
        section: None,
    };

    /// Height of the head above the reference point (m) raised `extension`, at a
    /// reference-point depth limit `limit` (the fallback's anchor).
    pub fn head_above_reference(&self, limit: f64, extension: f64) -> f64 {
        let e = extension.clamp(0.0, 1.0);
        match self.housed_head {
            Some(h) => h + e * self.travel,
            None => PERISCOPE_EYE_HEIGHT + (limit - PERISCOPE_MARGIN) - (1.0 - e) * self.travel,
        }
    }

    /// Time (s) the full travel takes on an undamaged mast: the data's `ext_time` (stock
    /// 10 s, 0.5 m/s over the 5 m travel).
    pub fn full_time(&self) -> f64 {
        self.full_time_at(0.0)
    }

    /// Time (s) the full travel takes on a mast whose damage is `damage` (0 whole ..= 1 no
    /// hit points left; [`damage`]): `ext_time` ÷ (1 − damage) (*reference*), so a mast at
    /// half its hit points takes twice the time; never for a mast with no hit points left
    /// (infinite; such a mast is destroyed and housed at once, [`update`]).
    pub fn full_time_at(&self, damage: f64) -> f64 {
        let whole = 1.0 - damage.clamp(0.0, 1.0);
        if whole > 0.0 {
            self.ext_time / whole
        } else {
            f64::INFINITY
        }
    }

    /// Share of the travel moved per second on a mast whose damage is `damage`
    /// ([`MastSpec::full_time_at`]; 0 with no hit points left, infinite for a mast with no
    /// time).
    pub fn rate_at(&self, damage: f64) -> f64 {
        let t = self.full_time_at(damage);
        if t > 0.0 { 1.0 / t } else { f64::INFINITY }
    }
}

/// The attack and observation periscopes of a boat's assembled model `m` (the last conning
/// tower of its `.eqp`, geometry only; `data::load_unit_class`): travel and time from the
/// tower's `obj_Extensible` controllers, the housed head from the tube's geometry. `None`
/// for a scope the model lacks.
pub fn masts_of(m: &opensh_assets::Model) -> [Option<MastSpec>; 2] {
    let mut out = [None; 2];
    for g in opensh_assets::masts::periscope_masts(m) {
        if let Some(slot) = out.get_mut(g.scope) {
            *slot = Some(MastSpec {
                travel: f64::from(g.travel),
                ext_time: f64::from(g.ext_time),
                housed_head: Some(f64::from(g.head.y)),
                section: m.subtree_bounds(g.node).map(|b| {
                    let size = b.max - b.min;
                    (f64::from(size.x.abs()), f64::from(size.z.abs()))
                }),
            });
        }
    }
    out
}

/// [`masts_of`] the model at `model` (`[None; 2]` without one).
pub fn load_masts(vfs: &opensh_vfs::Vfs, model: &str) -> [Option<MastSpec>; 2] {
    crate::data::boat_model(vfs, model).map_or([None; 2], |m| masts_of(&m))
}

/// A snorkel mast's `ext_time` is taken no shorter than this (s), so a 0 in the data does
/// not divide by zero. *Reference.*
pub const SNORKEL_EXT_TIME_FLOOR: f64 = 0.001;

/// A snorkel mast's figures from the data (the model's `obj_Snorkel`,
/// `opensh_assets::masts::snorkel_mast`; `SubmarineParams::snorkel_mast`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnorkelSpec {
    /// How it moves: rising along its axis, or swinging up from the casing.
    pub kind: SnorkelKind,
    /// Time for the full travel or swing, up or down (s, `ext_time`; stock, OAE and GWX
    /// 10 s).
    pub ext_time: f64,
}

impl SnorkelSpec {
    /// The figures of the model's snorkel mast `g`.
    pub fn of(g: &SnorkelGeometry) -> Self {
        Self {
            kind: g.kind,
            ext_time: f64::from(g.ext_time),
        }
    }

    /// Share of the travel moved per second at `damage` (0 whole ..= 1 no hit points
    /// left): (1 − damage) ÷ `ext_time`, `ext_time` no shorter than
    /// [`SNORKEL_EXT_TIME_FLOOR`] (*reference*).
    pub fn rate_at(&self, damage: f64) -> f64 {
        let ext_time = if self.ext_time.is_finite() {
            self.ext_time.max(SNORKEL_EXT_TIME_FLOOR)
        } else {
            SNORKEL_EXT_TIME_FLOOR
        };
        (1.0 - damage.clamp(0.0, 1.0)) / ext_time
    }

    /// The level the mast moves to when `wanted` is asked at `level`: a vertical mast goes
    /// to `wanted`; a hinged one's order snaps to fully up (more than its level) or fully
    /// down (less) (*reference*).
    pub fn target(&self, wanted: f64, level: f64) -> f64 {
        let wanted = wanted.clamp(0.0, 1.0);
        match self.kind {
            SnorkelKind::Vertical => wanted,
            SnorkelKind::Hinged if wanted > level => 1.0,
            SnorkelKind::Hinged if wanted < level => 0.0,
            SnorkelKind::Hinged => level,
        }
    }
}

/// A boat's snorkel mast.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SnorkelMast {
    /// Raised share, 0 (stowed) ..= 1 (fully raised: standing upright, or its full travel).
    pub level: f64,
    /// The level it moves to ([`SnorkelSpec::target`]).
    pub ordered: f64,
    /// The snorkel is destroyed ([`snorkel_damage`] 1): stowed and not drawn. Set each tick
    /// from the damage.
    pub destroyed: bool,
}

/// Width (m) of a periscope's head seen from any side where the model gives no mast box.
/// *Guess* (a tube of about this breadth; the answers' "half a square metre" of a short
/// look).
pub const HEAD_WIDTH: f64 = 0.3;
/// A raised periscope whose head is this far under the water (m) is lowered: the boat is
/// diving. *Guess.*
pub const AUTO_LOWER_SUBMERGENCE: f64 = 2.0;
/// The boat counts as diving for the auto-lower when she sinks faster than this (m/s): a
/// boat holding a depth (small trim oscillations) keeps a periscope the player raised
/// there (observer's report, 2026-12-12: raising the periscope below periscope depth did
/// nothing). *Guess.*
pub const AUTO_LOWER_SINK_RATE: f64 = 0.15;
/// A periscope counts as raised from this share of its travel (HUD lever, reports).
pub const RAISED: f64 = 0.5;

/// The data set's periscope speed rule (`Tuning::periscope_max_speed`,
/// `Tuning::periscope_blur_speed`) acts only near periscope depth: with the depth gauge (keel
/// depth) no shallower than this, by boat type (II, VII, IX, XXI; the crew layout's type, a
/// boat without one as the VII). twoteam/diving_spec_two_team.md 7.2 (D for the values, A for
/// the rule; A? which type is which, read as the II, VII, IX and XXI).
pub const SPEED_RULE_DEPTH: [f64; 4] = [8.0, 9.0, 9.6, 12.0];

/// Whether the periscope speed rule applies to `id` at `body` ([`SPEED_RULE_DEPTH`]).
pub fn speed_rule_applies(state: &SimState, id: UnitId, body: &Body) -> bool {
    let gauge = match &state.class_of(id).params {
        ClassParams::Submarine(p) => p.keel_depth(body),
        _ => body.depth(),
    };
    let t = state.crew.get(id).map_or(1, |c| c.layout.type_index.min(3));
    gauge >= SPEED_RULE_DEPTH[t]
}

/// One of a boat's two periscopes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scope {
    /// The attack periscope (conning tower; small head; equipment slot 0).
    Attack,
    /// The observation periscope (command room; large head; equipment slot 1).
    Observation,
}

impl Scope {
    /// Both, attack first.
    pub const ALL: [Scope; 2] = [Scope::Attack, Scope::Observation];

    /// Index into the per-boat pair (and the equipment slot of the data).
    pub fn index(self) -> usize {
        match self {
            Scope::Attack => 0,
            Scope::Observation => 1,
        }
    }
}

/// Why a periscope order was cancelled ([`update`]; `SimEventKind::PeriscopeStopped`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StopReason {
    /// The boat is faster than the data set's periscope speed limit (m/s,
    /// `Tuning::periscope_max_speed`).
    TooFast {
        /// The limit (m/s).
        limit: f64,
    },
    /// The boat is diving with the fully raised head more than [`AUTO_LOWER_SUBMERGENCE`]
    /// under.
    Diving,
    /// The periscope is out of action.
    Damaged,
}

/// One periscope's mast.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Mast {
    /// Share of the travel raised, 0 (lowered) ..= 1 (fully raised).
    pub extension: f64,
    /// The share ordered.
    pub ordered: f64,
    /// Seconds the optic stays washed (0: clear): a wave over the head sets
    /// [`WASH_CLEAR_TIME`], which then runs down.
    pub wash: f64,
    /// The mast is destroyed ([`destroyed`]): housed and not drawn. Set each tick from the
    /// damage, so a mast repaired back to some hit points comes back; a save without it
    /// loads as not destroyed.
    pub destroyed: bool,
}

/// A periscope as the boat's instruments show it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PeriscopeView {
    /// Share of the travel raised (0..=1).
    pub extension: f64,
    /// The share ordered.
    pub ordered: f64,
    /// Height of the head above the mean sea level (m; negative = under water), from the
    /// boat's depth: the Papenberg meter's pointer against the water line.
    pub head_height: f64,
    /// Height of the head above the boat's reference point (m; the optic's camera).
    pub head_above_reference: f64,
    /// The head is above the water and the periscope works: it shows the world.
    pub sees: bool,
    /// The head is above the calm water but a wave washes it now or it still streams
    /// ([`Mast::wash`]; the water over the boat as drawn, `physics::waves`); the own view
    /// is blind ([`eye`]).
    pub washed: bool,
    /// The periscope works (not damaged beyond use).
    pub working: bool,
    /// The mast is destroyed ([`Mast::destroyed`]): housed, and the renderer hides it.
    pub destroyed: bool,
    /// The boat is faster than the data set's blur speed (`Tuning::periscope_blur_speed`):
    /// the view shakes and blurs.
    pub blurred: bool,
    /// The mast's full travel (m, [`MastSpec::travel`]).
    pub travel: f64,
    /// Time the full travel takes at the mast's damage (s, [`MastSpec::full_time_at`];
    /// infinite for a destroyed mast).
    pub ext_time: f64,
}

/// Every unit's periscope pair (`None` for anything but a submarine).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PeriscopeState {
    rows: Vec<Option<[Mast; 2]>>,
    /// Each unit's masts' figures.
    #[serde(skip)]
    specs: Vec<[MastSpec; 2]>,
    /// Ordered periscope depth less the surface depth, plus the margin (the reference-point
    /// depth limit; `SensorState::periscope_limit`).
    #[serde(skip)]
    limits: Vec<f64>,
    /// Each unit's snorkel mast (stowed for a unit without one); a save without them loads
    /// stowed.
    snorkels: Vec<SnorkelMast>,
}

impl PeriscopeState {
    /// Adds the row of a new unit: a submarine's periscopes start lowered.
    pub fn on_spawn(&mut self, class: &UnitClass, limit: f64) {
        self.rows.push(match class.params {
            ClassParams::Submarine(_) => Some([Mast::default(); 2]),
            _ => None,
        });
        self.specs.push(match &class.params {
            ClassParams::Submarine(p) => (*p.masts).map(|m| m.unwrap_or(MastSpec::FALLBACK)),
            _ => [MastSpec::FALLBACK; 2],
        });
        self.limits.push(limit);
        self.snorkels
            .resize(self.rows.len(), SnorkelMast::default());
    }

    /// A unit's snorkel mast (stowed for a unit without one).
    pub fn snorkel(&self, id: UnitId) -> SnorkelMast {
        self.snorkels.get(id.index()).copied().unwrap_or_default()
    }

    /// Sets a unit's snorkel mast at once (tests, scripts, scenario set-up); `level` 0..=1.
    pub fn set_snorkel(&mut self, id: UnitId, level: f64) {
        if id.index() >= self.rows.len() {
            return;
        }
        if self.snorkels.len() < self.rows.len() {
            self.snorkels
                .resize(self.rows.len(), SnorkelMast::default());
        }
        let m = &mut self.snorkels[id.index()];
        let l = level.clamp(0.0, 1.0);
        (m.level, m.ordered) = (l, l);
    }

    /// A unit's mast `scope`, if it is a submarine.
    pub fn mast(&self, id: UnitId, scope: Scope) -> Option<Mast> {
        self.rows
            .get(id.index())
            .copied()
            .flatten()
            .map(|r| r[scope.index()])
    }

    /// Sets a mast at once (tests, scripts, scenario set-up); `extension` 0..=1.
    pub fn set(&mut self, id: UnitId, scope: Scope, extension: f64) {
        if let Some(Some(r)) = self.rows.get_mut(id.index()) {
            let e = extension.clamp(0.0, 1.0);
            let m = &mut r[scope.index()];
            *m = Mast {
                extension: e,
                ordered: e,
                wash: 0.0,
                destroyed: m.destroyed,
            };
        }
    }

    /// Whether the unit has a periscope raised at least [`RAISED`].
    pub fn raised(&self, id: UnitId) -> bool {
        Scope::ALL
            .iter()
            .any(|&s| self.mast(id, s).is_some_and(|m| m.extension >= RAISED))
    }

    /// A unit's figures for mast `scope` ([`MastSpec::FALLBACK`] for an unknown unit).
    pub fn spec(&self, id: UnitId, scope: Scope) -> MastSpec {
        self.specs
            .get(id.index())
            .map_or(MastSpec::FALLBACK, |s| s[scope.index()])
    }

    fn limit(&self, id: UnitId) -> f64 {
        self.limits.get(id.index()).copied().unwrap_or(0.0)
    }
}

/// Head height above the local water (m; negative = under) of periscope `spec` raised
/// `extension` on a boat at `body` whose reference-point limit is `limit`, with the wave
/// motion `wave` (calm water when not sampled).
pub fn head_clearance(
    body: &Body,
    limit: f64,
    spec: &MastSpec,
    extension: f64,
    wave: &WaveView,
) -> f64 {
    let calm = spec.head_above_reference(limit, extension) - body.depth();
    if wave.active {
        calm + wave.pose.heave - wave.surface
    } else {
        calm
    }
}

/// Whether periscope `scope` of `id` works (its equipment slot is not out of action).
pub fn working(state: &SimState, id: UnitId, scope: Scope) -> bool {
    state.damage.equipment_health(id, scope.index() as u16) > 0.0
}

/// The damage of periscope `scope` of `id`: the share of its equipment slot's hit points
/// lost, 0 (whole) ..= 1 (none left), not cut off at "not working"
/// (`damage::DamageState::equipment_condition`). It slows the mast ([`MastSpec::full_time_at`]).
pub fn damage(state: &SimState, id: UnitId, scope: Scope) -> f64 {
    1.0 - state
        .damage
        .equipment_condition(id, scope.index() as u16)
        .clamp(0.0, 1.0)
}

/// Whether periscope `scope` of `id` is destroyed: its slot destroyed or with no hit points
/// left ([`damage`] 1). A destroyed mast drops to housed at once and is not drawn.
pub fn destroyed(state: &SimState, id: UnitId, scope: Scope) -> bool {
    damage(state, id, scope) >= 1.0
}

/// The snorkel mast's figures of `id` (`SubmarineParams::snorkel_mast`; `None` for a unit
/// without one).
pub fn snorkel_spec(state: &SimState, id: UnitId) -> Option<SnorkelSpec> {
    match &state.class_of(id).params {
        ClassParams::Submarine(p) => p.snorkel_mast,
        _ => None,
    }
}

/// The damage of `id`'s snorkel: the share of the hit points lost by its equipment slot (the
/// data's `Snorkel` item), 0 (whole) ..= 1 (none left); 0 for a boat without the item. It
/// slows the mast ([`SnorkelSpec::rate_at`]).
pub fn snorkel_damage(state: &SimState, id: UnitId) -> f64 {
    state
        .damage
        .equipment(id)
        .iter()
        .find(|e| crate::damage::equipment::fit_slot(&e.name) == Some(crate::fit::Slot::Snorkel))
        .map_or(0.0, |e| {
            1.0 - state.damage.equipment_condition(id, e.slot).clamp(0.0, 1.0)
        })
}

/// Whether `id`'s snorkel mast is ordered up: the snorkel is ordered up (the raise and
/// snorkel-depth orders, `Command::Snorkel`), the boat is alive and submerged, not in a
/// crash dive, and her ordered depth is neither the surface nor deeper than her snorkel
/// line (`SubmarineParams::snorkel_line`); otherwise down (the lower order, a deeper depth
/// order, surfacing, a crash dive). The last three also end the snorkel order
/// (`physics::orders`), so the mast stays down until the snorkel is ordered again; the
/// depth checks here guard the order's own step. *Ours*: the data's orders mapped on
/// OpenSH's own snorkel and depth orders.
pub fn snorkel_wanted(state: &SimState, id: UnitId) -> bool {
    let i = id.index();
    if !state.units.get(i).is_some_and(|u| u.alive) {
        return false;
    }
    let ClassParams::Submarine(p) = &state.class_of(id).params else {
        return false;
    };
    let ordered = state.physics.helm(id).ordered_depth;
    state.physics.snorkel_ordered(id)
        && !SubmarineParams::surfaced(&state.bodies[i])
        && !state.physics.crash_diving(id)
        && !p.depths.surfaces(ordered)
        && ordered <= p.snorkel_line()
}

/// Marks the submarines of `ids` whose `.eqp` mounts no snorkel on their fit date
/// (`date`, `YYYYMMDD`, or the unit's own, `SimState::fit_date`): the `SNK` point's snorkel
/// entry (`fit::snorkel_mount`) is dated after it or ended before it
/// (`UnitInfo::snorkel_dated_out`, read by `SimState::snorkel_fitted`). A boat whose class
/// model mounts no dated snorkel is left as it is.
pub fn equip_snorkels(vfs: &opensh_vfs::Vfs, state: &mut SimState, date: u32, ids: &[UnitId]) {
    let mut mounts: std::collections::HashMap<String, Option<crate::fit::SnorkelMount>> =
        std::collections::HashMap::new();
    for &id in ids {
        let Some(unit) = state.units.get(id.index()) else {
            continue;
        };
        if unit.kind != UnitKind::Submarine {
            continue;
        }
        let model = state.class_of(id).model.clone();
        if model.is_empty() {
            continue;
        }
        let mount = mounts.entry(model.clone()).or_insert_with(|| {
            vfs.read(&opensh_vfs::sibling(&model, "eqp"))
                .ok()
                .and_then(|b| crate::fit::snorkel_mount(&b))
        });
        let out = mount
            .as_ref()
            .is_some_and(|m| !m.snorkel.holds(state.fit_date(id, date)));
        state.units[id.index()].snorkel_dated_out = out;
    }
}

/// The physics' snorkel line of `id` (keel depth, m) at its mast's present state
/// (`SubmarineParams::snorkel_line_at`); 0 for a unit that is not a submarine.
pub fn snorkel_line(state: &SimState, id: UnitId) -> f64 {
    match &state.class_of(id).params {
        ClassParams::Submarine(p) => {
            let level = state.sensors.periscopes.snorkel(id).level;
            p.snorkel_line_at(p.snorkel_mast.map(|s| (s.kind, level)))
        }
        _ => 0.0,
    }
}

/// Moves each snorkel mast toward its order ([`snorkel_wanted`], [`SnorkelSpec::target`])
/// at [`SnorkelSpec::rate_at`] its damage; a destroyed snorkel drops to stowed at once.
fn update_snorkels(state: &mut SimState) {
    let n = state.sensors.periscopes.rows.len();
    if state.sensors.periscopes.snorkels.len() < n {
        state
            .sensors
            .periscopes
            .snorkels
            .resize(n, SnorkelMast::default());
    }
    for i in 0..n {
        let id = UnitId(i as u32);
        let Some(spec) = snorkel_spec(state, id) else {
            continue;
        };
        let damage = snorkel_damage(state, id);
        let wanted = if snorkel_wanted(state, id) { 1.0 } else { 0.0 };
        let m = &mut state.sensors.periscopes.snorkels[i];
        m.destroyed = damage >= 1.0;
        if m.destroyed {
            (m.level, m.ordered) = (0.0, 0.0);
            continue;
        }
        m.ordered = spec.target(wanted, m.level);
        let step = spec.rate_at(damage) * DT;
        m.level = (m.level + (m.ordered - m.level).clamp(-step, step)).clamp(0.0, 1.0);
    }
}

/// The eye height (m above the water) of a submerged boat looking through a raised
/// periscope whose head clears the water, the higher of the two; `None` if none does.
pub fn eye(state: &SimState, id: UnitId) -> Option<f64> {
    let p = &state.sensors.periscopes;
    let body = &state.bodies[id.index()];
    let wave = state.physics.waves(id);
    let calm = WaveView::default();
    Scope::ALL
        .iter()
        .filter_map(|&s| {
            let m = p.mast(id, s)?;
            if m.extension <= 0.0 || !working(state, id, s) {
                return None;
            }
            let (limit, spec) = (p.limit(id), p.spec(id, s));
            (m.wash <= 0.0 && head_clearance(body, limit, &spec, m.extension, &wave) > 0.0)
                .then(|| head_clearance(body, limit, &spec, m.extension, &calm).max(0.1))
        })
        .reduce(f64::max)
}

/// One raised mast whose tip stands above the water ([`masts`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RaisedMast {
    /// Its model box's fore-and-aft length and breadth (m; [`HEAD_WIDTH`] each without a
    /// model).
    pub along: f64,
    pub across: f64,
    /// The height of its tip above the local water (m, > 0).
    pub tip: f64,
}

/// A boat's raised masts whose tips stand above the local water, attack periscope first
/// (`None` for a unit without periscopes). Each counts its whole model box (the tube node's
/// subtree, no separate head) over the height its tip stands out (twoteam/
/// ai_escorts_spec_two_team.md 2.4 "The seen area", 2.14 (A); answers_round5_detect AI
/// 2.14 (A)); no wake or spray round it adds to it.
pub fn masts(state: &SimState, id: UnitId) -> Option<[Option<RaisedMast>; 2]> {
    let p = &state.sensors.periscopes;
    let body = &state.bodies[id.index()];
    let wave = state.physics.waves(id);
    let mut out = [None; 2];
    for s in Scope::ALL {
        let m = p.mast(id, s)?;
        if m.extension <= 0.0 {
            continue;
        }
        let spec = p.spec(id, s);
        let tip = head_clearance(body, p.limit(id), &spec, m.extension, &wave);
        if tip > 0.0 {
            let (across, along) = spec.section.unwrap_or((HEAD_WIDTH, HEAD_WIDTH));
            out[s.index()] = Some(RaisedMast {
                along: along.max(0.0),
                across: across.max(0.0),
                tip,
            });
        }
    }
    Some(out)
}

/// The raised masts `masts` as one silhouette for the crew's rule: their areas seen side on
/// and end on (each its height out of the water × its box's length or breadth) and the
/// highest tip (m), or `None` with no tip above the water.
pub fn exposure_of(masts: &[Option<RaisedMast>; 2]) -> Option<(f64, f64, f64)> {
    let (mut side, mut end) = (0.0, 0.0);
    let mut top: Option<f64> = None;
    for m in masts.iter().flatten() {
        side += m.along * m.tip;
        end += m.across * m.tip;
        top = Some(top.map_or(m.tip, |t: f64| t.max(m.tip)));
    }
    Some((side, end, top?))
}

/// [`exposure_of`] the masts of `id` ([`masts`]).
pub fn exposure(state: &SimState, id: UnitId) -> Option<(f64, f64, f64)> {
    masts(state, id).and_then(|m| exposure_of(&m))
}

/// Whether a submarine shows a periscope head above the water (radar echo).
pub fn head_exposed(state: &SimState, id: UnitId) -> bool {
    exposure(state, id).is_some()
}

/// Takes a periscope order: `Command::Periscope { scope, extension }`. The rules that
/// keep a periscope down (damage, speed, diving) act in [`update`] the same tick, which
/// reports a cancelled order of the player's boat.
pub fn apply_order(state: &mut SimState, order: Order) {
    let Command::Periscope { scope, extension } = order.command else {
        return;
    };
    if let Some(Some(r)) = state.sensors.periscopes.rows.get_mut(order.unit.index()) {
        r[scope.index()].ordered = if extension.is_finite() {
            extension.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
}

/// Per tick, before detection: the snorkel masts move ([`update_snorkels`]); AI boats raise
/// the attack periscope at periscope depth and
/// lower it deeper; masts move towards their order over `ext_time` ÷ (1 − damage)
/// ([`MastSpec::full_time_at`]) and a destroyed mast drops to housed at once
/// ([`destroyed`]); a periscope is lowered when its head is
/// [`AUTO_LOWER_SUBMERGENCE`] under while the boat is going down ([`AUTO_LOWER_SINK_RATE`]),
/// above the data set's periscope speed limit
/// (`Tuning::periscope_max_speed`), when it stops working or the boat is dead. A raise or
/// raised periscope of the player's boat cancelled by one of these rules (not by death) is
/// reported once (`SimEventKind::PeriscopeStopped`).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let max_speed = state.tuning.periscope_max_speed;
    let calm = WaveView::default();
    let run_up = WASH_RUN_UP * state.sea.significant_height();
    for i in 0..state.sensors.periscopes.rows.len() {
        let id = UnitId(i as u32);
        let Some(mut row) = state.sensors.periscopes.rows[i] else {
            continue;
        };
        let info = &state.units[i];
        let body = state.bodies[i];
        let limit = state.sensors.periscopes.limit(id);
        let specs = Scope::ALL.map(|s| state.sensors.periscopes.spec(id, s));
        let wave = state.physics.waves(id);
        if info.kind == UnitKind::Submarine && !info.player {
            let shallow = body.depth() > SURFACED_MAX_DEPTH
                && head_clearance(&body, limit, &specs[0], 1.0, &calm) > 0.0;
            row[0].ordered = if shallow { 1.0 } else { 0.0 };
        }
        for s in Scope::ALL {
            let m = &mut row[s.index()];
            let spec = &specs[s.index()];
            let full_under = head_clearance(&body, limit, spec, 1.0, &calm)
                < -AUTO_LOWER_SUBMERGENCE
                && body.vertical_speed < -AUTO_LOWER_SINK_RATE;
            let reason = if !working(state, id, s) {
                Some(StopReason::Damaged)
            } else if let Some(limit) =
                max_speed.filter(|&v| body.speed.abs() > v && speed_rule_applies(state, id, &body))
            {
                Some(StopReason::TooFast { limit })
            } else if full_under {
                Some(StopReason::Diving)
            } else {
                None
            };
            if let Some(reason) = reason
                && info.alive
                && info.player
                && m.ordered > 0.0
            {
                events.push(SimEvent {
                    tick: state.tick,
                    kind: SimEventKind::PeriscopeStopped {
                        unit: id,
                        scope: s,
                        reason,
                        refused: m.extension <= 0.0,
                    },
                });
            }
            if !info.alive || reason.is_some() {
                m.ordered = 0.0;
            }
            m.destroyed = destroyed(state, id, s);
            if m.destroyed {
                // Dropped to housed at once, nothing to wash.
                m.extension = 0.0;
                m.wash = 0.0;
                continue;
            }
            let step = spec.rate_at(damage(state, id, s)) * DT;
            m.extension += (m.ordered - m.extension).clamp(-step, step);
            let washes = m.extension > 0.0
                && wave.active
                && head_clearance(&body, limit, spec, m.extension, &wave) <= run_up;
            m.wash = if washes {
                WASH_CLEAR_TIME
            } else {
                (m.wash - DT).max(0.0)
            };
        }
        state.sensors.periscopes.rows[i] = Some(row);
    }
    update_snorkels(state);
}

/// The periscopes of a boat as its instruments show them (both lowered and working for a
/// unit without periscopes).
pub fn views(state: &SimState, id: UnitId) -> [PeriscopeView; 2] {
    let p = &state.sensors.periscopes;
    let body = &state.bodies[id.index()];
    let calm = WaveView::default();
    let limit = p.limit(id);
    let blurred = state
        .tuning
        .periscope_blur_speed
        .is_some_and(|v| body.speed.abs() > v)
        && speed_rule_applies(state, id, body);
    Scope::ALL.map(|s| {
        let m = p.mast(id, s).unwrap_or_default();
        let working = working(state, id, s);
        let spec = p.spec(id, s);
        let head_height = head_clearance(body, limit, &spec, m.extension, &calm);
        PeriscopeView {
            extension: m.extension,
            ordered: m.ordered,
            head_height,
            head_above_reference: head_height + body.depth(),
            sees: working && m.extension > 0.0 && head_height > 0.0,
            washed: m.extension > 0.0 && head_height > 0.0 && m.wash > 0.0,
            working,
            destroyed: m.destroyed,
            blurred,
            travel: spec.travel,
            ext_time: spec.full_time_at(damage(state, id, s)),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::SubmarineParams;
    use crate::state::Side;

    /// The player's boat (no tower data: the fallback 5 m in 10 s) held at 12 m.
    fn boat() -> (SimState, UnitId) {
        let mut state = SimState::new(5);
        let class = state.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(SubmarineParams::default()),
        });
        let body = Body {
            position: glam::DVec3::new(0.0, -12.0, 0.0),
            ..Body::default()
        };
        let id = state.spawn("boat", UnitKind::Submarine, Side::Axis, class, true, body);
        (state, id)
    }

    fn raise(state: &mut SimState, id: UnitId, seconds: f64, events: &mut Vec<SimEvent>) {
        let command = Command::Periscope {
            scope: Scope::Attack,
            extension: 1.0,
        };
        apply_order(state, Order { unit: id, command });
        for _ in 0..(seconds / DT).round() as usize {
            update(state, events);
        }
    }

    #[test]
    fn a_mast_takes_the_datas_time_over_its_remaining_hit_points() {
        let spec = MastSpec::FALLBACK;
        assert_eq!(spec.full_time(), FALLBACK_EXT_TIME);
        assert_eq!(spec.full_time_at(0.5), 2.0 * FALLBACK_EXT_TIME);
        assert_eq!(spec.rate_at(0.5), 0.5 / FALLBACK_EXT_TIME);
        assert_eq!(spec.full_time_at(1.0), f64::INFINITY);
        assert_eq!(spec.rate_at(1.0), 0.0);

        // Undamaged: half the travel in half the data's time, all of it in the whole time.
        let (mut state, id) = boat();
        let mut events = Vec::new();
        raise(&mut state, id, 0.5 * FALLBACK_EXT_TIME, &mut events);
        let m = state.sensors.periscopes.mast(id, Scope::Attack).unwrap();
        assert!((m.extension - 0.5).abs() < 1e-6, "{m:?}");
        raise(&mut state, id, 0.5 * FALLBACK_EXT_TIME, &mut events);
        let m = state.sensors.periscopes.mast(id, Scope::Attack).unwrap();
        assert!((m.extension - 1.0).abs() < 1e-6, "{m:?}");
        assert_eq!(views(&state, id)[0].ext_time, FALLBACK_EXT_TIME);

        // At half its hit points: half the travel in the whole data time.
        let (mut state, id) = boat();
        state.damage.set_equipment_health(id, 0, 0.5);
        assert!((damage(&state, id, Scope::Attack) - 0.5).abs() < 1e-9);
        raise(&mut state, id, FALLBACK_EXT_TIME, &mut events);
        let m = state.sensors.periscopes.mast(id, Scope::Attack).unwrap();
        assert!((m.extension - 0.5).abs() < 1e-6, "{m:?}");
        assert!((views(&state, id)[0].ext_time - 2.0 * FALLBACK_EXT_TIME).abs() < 1e-9);
        assert!(events.is_empty(), "{events:?}");
    }

    #[test]
    fn a_destroyed_mast_drops_to_housed_at_once_and_is_hidden() {
        let (mut state, id) = boat();
        state.sensors.periscopes.set(id, Scope::Attack, 1.0);
        state.sensors.periscopes.set(id, Scope::Observation, 1.0);
        state.damage.set_equipment_health(id, 0, 0.0);
        assert!(destroyed(&state, id, Scope::Attack));
        let mut events = Vec::new();
        update(&mut state, &mut events);
        let m = state.sensors.periscopes.mast(id, Scope::Attack).unwrap();
        assert_eq!((m.extension, m.ordered, m.destroyed), (0.0, 0.0, true));
        let v = views(&state, id);
        assert!(v[0].destroyed && !v[0].working && !v[0].sees);
        assert_eq!(v[0].ext_time, f64::INFINITY);
        // The other mast is untouched; the enemy sees only it.
        assert!(!v[1].destroyed && v[1].extension > 0.99);
        let seen = masts(&state, id).unwrap();
        assert!(seen[0].is_none());
        // The player hears once that the scope went down.
        assert!(matches!(
            events.as_slice(),
            [SimEvent {
                kind: SimEventKind::PeriscopeStopped {
                    scope: Scope::Attack,
                    reason: StopReason::Damaged,
                    refused: false,
                    ..
                },
                ..
            }]
        ));
        // An order cannot raise it.
        raise(&mut state, id, 2.0, &mut events);
        let m = state.sensors.periscopes.mast(id, Scope::Attack).unwrap();
        assert_eq!((m.extension, m.destroyed), (0.0, true));
        // Repaired to some hit points, it is a mast again.
        state.damage.set_equipment_health(id, 0, 1.0);
        update(&mut state, &mut events);
        assert!(!views(&state, id)[0].destroyed);
    }

    /// The data's snorkel equipment slot (`Snorkel`) of the default boat.
    const SNORKEL_SLOT: u16 = 25;

    /// An AI boat (orders carried out at once) with a snorkel mast of `kind` taking 10 s,
    /// its raised head 3 m above her own line, held at a keel 1.5 m below her own line
    /// (submerged, the head above the water once the mast stands), ordered to that depth.
    fn snorkel_boat(kind: SnorkelKind) -> (SimState, UnitId, SubmarineParams, f64) {
        let mut p = SubmarineParams::default();
        let own = p.engines_line();
        p.snorkel_head = Some(own + 3.0 - p.depths.datum());
        p.snorkel_mast = Some(SnorkelSpec {
            kind,
            ext_time: 10.0,
        });
        let keel = own + 1.5;
        let mut state = SimState::new(5);
        let class = state.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(p.clone()),
        });
        let body = Body {
            position: glam::DVec3::new(0.0, -p.depths.reference_depth(keel), 0.0),
            ..Body::default()
        };
        let id = state.spawn("boat", UnitKind::Submarine, Side::Axis, class, false, body);
        order(&mut state, id, Command::Depth(keel));
        (state, id, p, keel)
    }

    fn order(state: &mut SimState, id: UnitId, command: Command) {
        crate::physics::apply_order(state, Order { unit: id, command });
    }

    fn run(state: &mut SimState, seconds: f64) {
        let mut events = Vec::new();
        for _ in 0..(seconds / DT).round() as usize {
            update(state, &mut events);
        }
    }

    fn level(state: &SimState, id: UnitId) -> f64 {
        state.sensors.periscopes.snorkel(id).level
    }

    #[test]
    fn a_hinged_snorkel_swings_up_in_its_ext_time_and_lies_flat_surfaced() {
        let (mut state, id, p, keel) = snorkel_boat(SnorkelKind::Hinged);
        assert!(!snorkel_wanted(&state, id), "not ordered");
        order(&mut state, id, Command::Snorkel(true));
        assert!(snorkel_wanted(&state, id));
        run(&mut state, 5.0);
        let m = state.sensors.periscopes.snorkel(id);
        assert!((m.level - 0.5).abs() < 1e-6, "{m:?}");
        assert_eq!(m.ordered, 1.0, "the hinged order snaps to fully up");
        // Half way up the line is still her own: a hinged mast counts only fully up.
        assert_eq!(snorkel_line(&state, id), p.engines_line());
        assert!(keel > snorkel_line(&state, id));
        run(&mut state, 5.0);
        assert!((level(&state, id) - 1.0).abs() < 1e-9);
        assert_eq!(snorkel_line(&state, id), p.snorkel_line());
        assert!(keel <= snorkel_line(&state, id), "snorkelling depth");
        // Surfaced: stowed flat along the casing over the same time.
        state.bodies[id.index()].position.y = 0.0;
        assert!(!snorkel_wanted(&state, id));
        run(&mut state, 10.0);
        assert_eq!(level(&state, id), 0.0);
        assert_eq!(snorkel_line(&state, id), p.engines_line());
    }

    #[test]
    fn a_vertical_snorkel_rises_at_its_rate_and_counts_once_not_fully_down() {
        let (mut state, id, p, _) = snorkel_boat(SnorkelKind::Vertical);
        assert_eq!(snorkel_line(&state, id), p.engines_line());
        order(&mut state, id, Command::Snorkel(true));
        run(&mut state, 2.5);
        assert!((level(&state, id) - 0.25).abs() < 1e-6);
        assert_eq!(snorkel_line(&state, id), p.snorkel_line());
        run(&mut state, 7.5);
        assert!((level(&state, id) - 1.0).abs() < 1e-9);
        // Lowered: down at the same rate.
        order(&mut state, id, Command::Snorkel(false));
        run(&mut state, 5.0);
        assert!((level(&state, id) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn the_snorkel_goes_down_on_a_deeper_order_a_surfacing_or_a_crash_dive() {
        for command in [
            Command::Depth(40.0),
            Command::Depth(0.0),
            Command::BlowBallast,
            Command::CrashDive,
        ] {
            let (mut state, id, _, _) = snorkel_boat(SnorkelKind::Hinged);
            order(&mut state, id, Command::Snorkel(true));
            run(&mut state, 10.0);
            assert!((level(&state, id) - 1.0).abs() < 1e-9);
            order(&mut state, id, command);
            assert!(!snorkel_wanted(&state, id), "{command:?}");
            run(&mut state, 10.0);
            assert_eq!(level(&state, id), 0.0, "{command:?}");
        }
    }

    #[test]
    fn a_deeper_order_or_a_crash_dive_ends_the_snorkel_order() {
        for command in [
            Command::Depth(40.0),
            Command::CrashDive,
            Command::BlowBallast,
        ] {
            let (mut state, id, _, keel) = snorkel_boat(SnorkelKind::Hinged);
            order(&mut state, id, Command::Snorkel(true));
            run(&mut state, 10.0);
            order(&mut state, id, command);
            assert!(!state.physics.snorkel_ordered(id), "{command:?}");
            run(&mut state, 10.0);
            // Back at snorkel depth: the mast stays down until it is ordered again.
            order(&mut state, id, Command::Depth(keel));
            assert!(!state.physics.snorkel_ordered(id), "{command:?}");
            run(&mut state, 10.0);
            assert_eq!(level(&state, id), 0.0, "{command:?}");
            assert!(!state.physics.snorkelling(id), "{command:?}");
        }
        // A depth order at or above the snorkel line keeps it.
        let (mut state, id, _, keel) = snorkel_boat(SnorkelKind::Hinged);
        order(&mut state, id, Command::Snorkel(true));
        order(&mut state, id, Command::Depth(keel - 1.0));
        assert!(state.physics.snorkel_ordered(id));
    }

    #[test]
    fn snorkel_damage_slows_the_mast_and_a_destroyed_one_drops_and_hides() {
        // Half its hit points: half the rate, half way up in the whole data time.
        let (mut state, id, p, _) = snorkel_boat(SnorkelKind::Hinged);
        state.damage.set_equipment_health(id, SNORKEL_SLOT, 0.5);
        assert!((snorkel_damage(&state, id) - 0.5).abs() < 1e-9);
        order(&mut state, id, Command::Snorkel(true));
        run(&mut state, 10.0);
        assert!((level(&state, id) - 0.5).abs() < 1e-6);
        run(&mut state, 10.0);
        assert!((level(&state, id) - 1.0).abs() < 1e-9);
        // No hit points left: stowed at once, flagged for the renderer to hide, her own
        // line again, and no order raises it.
        state.damage.set_equipment_health(id, SNORKEL_SLOT, 0.0);
        run(&mut state, DT);
        let m = state.sensors.periscopes.snorkel(id);
        assert_eq!((m.level, m.ordered, m.destroyed), (0.0, 0.0, true));
        assert_eq!(snorkel_line(&state, id), p.engines_line());
        let view = crate::snapshot::Snapshot::capture(&state).units[id.index()].clone();
        assert!(view.snorkel_destroyed && view.snorkel == 0.0);
        run(&mut state, 5.0);
        assert_eq!(level(&state, id), 0.0);
        // Repaired, it is a mast again.
        state.damage.set_equipment_health(id, SNORKEL_SLOT, 1.0);
        run(&mut state, 1.0);
        assert!(!state.sensors.periscopes.snorkel(id).destroyed && level(&state, id) > 0.0);
    }

    #[test]
    fn the_snorkel_spec_floors_its_time_and_snaps_a_hinged_order() {
        let hinged = SnorkelSpec {
            kind: SnorkelKind::Hinged,
            ext_time: 0.0,
        };
        assert_eq!(hinged.rate_at(0.0), 1.0 / SNORKEL_EXT_TIME_FLOOR);
        assert_eq!(hinged.rate_at(1.0), 0.0);
        assert_eq!(hinged.target(0.6, 0.3), 1.0);
        assert_eq!(hinged.target(0.2, 0.3), 0.0);
        assert_eq!(hinged.target(0.3, 0.3), 0.3);
        let vertical = SnorkelSpec {
            kind: SnorkelKind::Vertical,
            ext_time: 10.0,
        };
        assert_eq!(vertical.target(0.6, 0.3), 0.6);
        assert_eq!(vertical.rate_at(0.5), 0.05);
        // A boat without a snorkel mast keeps the fixed line and never raises one.
        let (mut state, id) = boat();
        state.sensors.periscopes.set_snorkel(id, 1.0);
        let ClassParams::Submarine(p) = &state.class_of(id).params else {
            unreachable!()
        };
        assert_eq!(snorkel_line(&state, id), p.snorkel_line());
        update(&mut state, &mut Vec::new());
        assert_eq!(level(&state, id), 1.0, "untouched without a mast");
    }

    #[test]
    fn a_mast_out_of_action_but_not_destroyed_comes_down_slowly() {
        let (mut state, id) = boat();
        state.sensors.periscopes.set(id, Scope::Attack, 1.0);
        // A fifth of its hit points left: out of action, lowered over 5 × the data's time.
        state.damage.set_equipment_health(id, 0, 0.2);
        let mut events = Vec::new();
        for _ in 0..(FALLBACK_EXT_TIME / DT).round() as usize {
            update(&mut state, &mut events);
        }
        let m = state.sensors.periscopes.mast(id, Scope::Attack).unwrap();
        assert!(!m.destroyed && (m.extension - 0.8).abs() < 1e-6, "{m:?}");
    }
}
