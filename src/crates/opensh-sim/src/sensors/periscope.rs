//! Periscopes (owner: damage/sensors): each submarine's attack and observation periscope,
//! raised and lowered by order, and how much of them stands above the water. Model, numbers
//! and guesses: `documentation/simulation/sensors.md`, "Sensors", "Periscopes".
//!
//! Every boat of the data has both periscopes (`Basic.cfg` equipment slots 0
//! `AttackPeriscope` and 1 `ObservationPeriscope`, `.sns` nodes `O02`/`O03` linking the
//! `Periscope` set; `notes/content/units/submarines.md`). A periscope moves between lowered (0)
//! and fully raised (1) over its tower's `ext_time` (sped up to the observed rate,
//! [`RAISE_SPEED_FACTOR`]) and rises its `max_height` (the
//! `obj_Extensible` controllers of the conning tower's `.sim`, [`MastSpec`], [`load_masts`];
//! `notes/formats/dat/unit-assembly.md`, "Periscope masts"); the original raises one step or the whole way
//! and can stop it (`Commands_en.cfg` `Rise_periscope`, `Rise_whole_periscope`,
//! `Stop_periscope`), so an order gives the share of the travel to go to. The head stands
//! at the model's housed head plus the raised travel above the boat's reference point, the
//! same head the renderer draws; for a class without tower data, [`PERISCOPE_EYE_HEIGHT`]
//! above the water when fully raised at the ordered periscope depth.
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
//! water); a damaged periscope cannot be raised.

mod save;

use crate::command::{Command, Order};
use crate::event::{SimEvent, SimEventKind};
use crate::physics::WaveView;
use crate::state::{Body, ClassParams, SimState, UnitClass, UnitId, UnitKind};
use crate::time::DT;

use super::{PERISCOPE_EYE_HEIGHT, PERISCOPE_MARGIN, SURFACED_MAX_DEPTH};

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

    /// Time (s) the full travel takes in OpenSH at the default raise factor: the data's
    /// `ext_time` over [`RAISE_SPEED_FACTOR`] (stock 10 s → 7.7 s, 0.65 m/s over the 5 m
    /// travel). The running simulation uses [`MastSpec::full_time_at`] with the tunable.
    pub fn full_time(&self) -> f64 {
        self.full_time_at(RAISE_SPEED_FACTOR)
    }

    /// Time (s) the full travel takes at raise factor `factor` (the tunable
    /// `sensors.periscope_raise_factor`, [`raise_factor`]).
    pub fn full_time_at(&self, factor: f64) -> f64 {
        self.ext_time / factor
    }

    /// Share of the travel moved per second at raise factor `factor`.
    pub fn rate_at(&self, factor: f64) -> f64 {
        let t = self.full_time_at(factor);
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

/// How much faster the masts move than the data's `ext_time` says: the
/// stock attack periscope's head rises about 0.65 m/s (the height scale's marker 2.6 m in
/// 4 s, the view breaking the surface as the marker passes the keel depth), where the
/// data's mast gives 5 m in 10 s (0.5 m/s). No reading of the data gives this rate
/// (the mast has no other time or travel key; the scale reads metres of keel depth, its
/// column the depth gauge's figure), so it is tuned; the packs' masts
/// keep their times relative to stock (GWX 16.7 s → 12.8 s). *Fitted.* The default of the
/// tunable `sensors.periscope_raise_factor` ([`raise_factor`]), which the running
/// simulation reads.
pub const RAISE_SPEED_FACTOR: f64 = 1.3;

/// The raise factor in effect: the tunable `sensors.periscope_raise_factor`
/// ([`RAISE_SPEED_FACTOR`] unless the run overrides it).
pub fn raise_factor(state: &SimState) -> f64 {
    state
        .tunables
        .get(crate::tunables::Tunable::PeriscopeRaiseFactor)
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
    /// The boat is faster than the data set's blur speed (`Tuning::periscope_blur_speed`):
    /// the view shakes and blurs.
    pub blurred: bool,
    /// The mast's full travel (m, [`MastSpec::travel`]).
    pub travel: f64,
    /// Time the full travel takes (s, [`MastSpec::full_time`]).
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
            r[scope.index()] = Mast {
                extension: e,
                ordered: e,
                wash: 0.0,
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

/// Per tick, before detection: AI boats raise the attack periscope at periscope depth and
/// lower it deeper; masts move towards their order; a periscope is lowered when its head is
/// [`AUTO_LOWER_SUBMERGENCE`] under while the boat is going down ([`AUTO_LOWER_SINK_RATE`]),
/// above the data set's periscope speed limit
/// (`Tuning::periscope_max_speed`), when it stops working or the boat is dead. A raise or
/// raised periscope of the player's boat cancelled by one of these rules (not by death) is
/// reported once (`SimEventKind::PeriscopeStopped`).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let max_speed = state.tuning.periscope_max_speed;
    let factor = raise_factor(state);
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
            let step = spec.rate_at(factor) * DT;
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
}

/// The periscopes of a boat as its instruments show them (both lowered and working for a
/// unit without periscopes).
pub fn views(state: &SimState, id: UnitId) -> [PeriscopeView; 2] {
    let p = &state.sensors.periscopes;
    let body = &state.bodies[id.index()];
    let calm = WaveView::default();
    let limit = p.limit(id);
    let factor = raise_factor(state);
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
            blurred,
            travel: spec.travel,
            ext_time: spec.full_time_at(factor),
        }
    })
}
