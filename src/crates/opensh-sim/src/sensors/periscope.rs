//! Periscopes (owner: damage/sensors): each submarine's attack and observation periscope,
//! raised and lowered by order, and how much of them stands above the water. Model, numbers
//! and guesses: `documentation/simulation.md`, "Sensors", "Periscopes".
//!
//! Every boat of the data has both periscopes (`Basic.cfg` equipment slots 0
//! `AttackPeriscope` and 1 `ObservationPeriscope`, `.sns` nodes `O02`/`O03` linking the
//! `Periscope` set; `notes/content/submarines.md`). A periscope moves between lowered (0)
//! and fully raised (1) at [`RAISE_RATE`]; the original raises one step or the whole way
//! (`Commands_en.cfg` `Rise_periscope`, `Rise_whole_periscope`, ...), so an order gives the
//! share of the travel to go to. The head stands [`PERISCOPE_EYE_HEIGHT`] above the water
//! when fully raised at the ordered periscope depth and [`TRAVEL`] lower when lowered.
//!
//! The boat sees through a periscope whose head is above the water ([`eye`]). The enemy
//! sees the raised heads and, while the boat moves, their feather of spray and wake
//! ([`exposure`]); the visual sensor accumulates detection over the exposure time
//! (`sensors::update`). A boat that dives with a periscope raised lowers it once the head is
//! [`AUTO_LOWER_SUBMERGENCE`] under; a damaged periscope cannot be raised.

use crate::command::{Command, Order};
use crate::physics::WaveView;
use crate::state::{Body, ClassParams, SimState, UnitClass, UnitId, UnitKind};
use crate::time::DT;

use super::{PERISCOPE_EYE_HEIGHT, PERISCOPE_MARGIN, SURFACED_MAX_DEPTH};

/// Share of the travel a periscope moves per second: full travel in 6 s. *Guess*, consistent
/// with observation (`notes/observed/stations.md`: the attack periscope's view was black on
/// opening the station and showed the scene 5 s later).
pub const RAISE_RATE: f64 = 1.0 / 6.0;
/// How far the head drops from fully raised to lowered (m): below the tower top at
/// periscope depth. *Guess.*
pub const TRAVEL: f64 = 4.0;
/// Seen area of the attack periscope per metre of head out of the water (m²/m): the visual
/// model's equivalent silhouette of the head, its standard and the swirl round it, not its
/// geometric size. *Guess*, set by the owner's rule of thumb (2026-12-12, from play; not
/// data): by day in a calm sea an alert escort spots a scope left up longer than a quick
/// look inside about 1000–1500 m; the manual: the attack head is small, hard to see
/// (`notes/manual/attack-stations.md`).
pub const ATTACK_HEAD_AREA: f64 = 6.0;
/// The same for the observation periscope (m²/m). *Guess*; the manual: a large head.
pub const OBSERVATION_HEAD_AREA: f64 = 12.0;
/// Seen area of a raised periscope's feather (spray and wake) per (m/s)² of boat speed
/// (m²). *Guess*, same rule of thumb: above 3–4 kn the feather gets the scope seen sooner.
pub const FEATHER_AREA: f64 = 2.5;
/// Sea state at which the feather is lost among the white caps (none from here up; linear
/// below). *Guess.*
pub const FEATHER_SEA_LIMIT: f64 = 6.0;
/// A raised periscope whose head is this far under the water (m) is lowered: the boat is
/// diving. *Guess.*
pub const AUTO_LOWER_SUBMERGENCE: f64 = 2.0;
/// A periscope counts as raised from this share of its travel (HUD lever, reports).
pub const RAISED: f64 = 0.5;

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

    /// Seen area per metre of head out of the water (m²/m).
    pub fn head_area(self) -> f64 {
        match self {
            Scope::Attack => ATTACK_HEAD_AREA,
            Scope::Observation => OBSERVATION_HEAD_AREA,
        }
    }
}

/// One periscope's mast.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Mast {
    /// Share of the travel raised, 0 (lowered) ..= 1 (fully raised).
    pub extension: f64,
    /// The share ordered.
    pub ordered: f64,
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
    /// The periscope works (not damaged beyond use).
    pub working: bool,
    /// The boat is faster than the data set's blur speed (`Tuning::periscope_blur_speed`):
    /// the view shakes and blurs.
    pub blurred: bool,
}

/// Every unit's periscope pair (`None` for anything but a submarine).
#[derive(Debug, Clone, Default)]
pub struct PeriscopeState {
    rows: Vec<Option<[Mast; 2]>>,
    /// Ordered periscope depth less the surface depth, plus the margin (the reference-point
    /// depth limit; `SensorState::periscope_limit`).
    limits: Vec<f64>,
}

impl PeriscopeState {
    /// Adds the row of a new unit: a submarine's periscopes start lowered.
    pub fn on_spawn(&mut self, class: &UnitClass, limit: f64) {
        self.rows.push(match class.params {
            ClassParams::Submarine(_) => Some([Mast::default(); 2]),
            _ => None,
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
            };
        }
    }

    /// Whether the unit has a periscope raised at least [`RAISED`].
    pub fn raised(&self, id: UnitId) -> bool {
        Scope::ALL
            .iter()
            .any(|&s| self.mast(id, s).is_some_and(|m| m.extension >= RAISED))
    }

    fn limit(&self, id: UnitId) -> f64 {
        self.limits.get(id.index()).copied().unwrap_or(0.0)
    }
}

/// Head height above the local water (m; negative = under) of a periscope raised
/// `extension` on a boat at `body` whose reference-point limit is `limit`, with the wave
/// motion `wave` (calm water when not sampled).
pub fn head_clearance(body: &Body, limit: f64, extension: f64, wave: &WaveView) -> f64 {
    let scope_depth = limit - PERISCOPE_MARGIN;
    let calm = PERISCOPE_EYE_HEIGHT - (1.0 - extension.clamp(0.0, 1.0)) * TRAVEL
        + (scope_depth - body.depth());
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
            let limit = p.limit(id);
            (head_clearance(body, limit, m.extension, &wave) > 0.0)
                .then(|| head_clearance(body, limit, m.extension, &calm).max(0.1))
        })
        .reduce(f64::max)
}

/// What the enemy can see of a submerged boat's periscopes: (area m², head height m above
/// the local water), or `None` with no head above the water. Area: each raised head's
/// [`Scope::head_area`] × its height out of the water, plus the feather `FEATHER_AREA × speed²` (m/s),
/// fading out towards [`FEATHER_SEA_LIMIT`].
pub fn exposure(state: &SimState, id: UnitId, sea_state: f64) -> Option<(f64, f64)> {
    let p = &state.sensors.periscopes;
    let body = &state.bodies[id.index()];
    let wave = state.physics.waves(id);
    let mut area = 0.0;
    let mut top: Option<f64> = None;
    for s in Scope::ALL {
        let m = p.mast(id, s)?;
        if m.extension <= 0.0 {
            continue;
        }
        let h = head_clearance(body, p.limit(id), m.extension, &wave);
        if h > 0.0 {
            area += s.head_area() * h;
            top = Some(top.map_or(h, |t: f64| t.max(h)));
        }
    }
    let top = top?;
    let feather = FEATHER_AREA * body.speed * body.speed * feather_visibility(sea_state);
    Some((area + feather, top))
}

/// Share of the feather that stands out against the sea: 1 in a calm sea, 0 from
/// [`FEATHER_SEA_LIMIT`].
pub fn feather_visibility(sea_state: f64) -> f64 {
    (1.0 - sea_state / FEATHER_SEA_LIMIT).clamp(0.0, 1.0)
}

/// Whether a submarine shows a periscope head above the water (radar echo).
pub fn head_exposed(state: &SimState, id: UnitId) -> bool {
    exposure(state, id, 0.0).is_some()
}

/// Takes a periscope order: `Command::Periscope { scope, extension }`.
pub fn apply_order(state: &mut SimState, order: Order) {
    let Command::Periscope { scope, extension } = order.command else {
        return;
    };
    let ok = working(state, order.unit, scope);
    if let Some(Some(r)) = state.sensors.periscopes.rows.get_mut(order.unit.index()) {
        r[scope.index()].ordered = if ok && extension.is_finite() {
            extension.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
}

/// Per tick, before detection: AI boats raise the attack periscope at periscope depth and
/// lower it deeper; masts move towards their order; a periscope is lowered when its head is
/// [`AUTO_LOWER_SUBMERGENCE`] under, above the data set's periscope speed limit
/// (`Tuning::periscope_max_speed`), when it stops working or the boat is dead.
pub fn update(state: &mut SimState) {
    let max_speed = state.tuning.periscope_max_speed;
    let calm = WaveView::default();
    for i in 0..state.sensors.periscopes.rows.len() {
        let id = UnitId(i as u32);
        let Some(mut row) = state.sensors.periscopes.rows[i] else {
            continue;
        };
        let info = &state.units[i];
        let body = state.bodies[i];
        let limit = state.sensors.periscopes.limit(id);
        if info.kind == UnitKind::Submarine && !info.player {
            let shallow =
                body.depth() > SURFACED_MAX_DEPTH && head_clearance(&body, limit, 1.0, &calm) > 0.0;
            row[0].ordered = if shallow { 1.0 } else { 0.0 };
        }
        for s in Scope::ALL {
            let m = &mut row[s.index()];
            let full_under = head_clearance(&body, limit, 1.0, &calm) < -AUTO_LOWER_SUBMERGENCE;
            let too_fast = max_speed.is_some_and(|v| body.speed.abs() > v);
            if !info.alive || full_under || too_fast || !working(state, id, s) {
                m.ordered = 0.0;
            }
            let step = RAISE_RATE * DT;
            m.extension += (m.ordered - m.extension).clamp(-step, step);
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
    let blurred = state
        .tuning
        .periscope_blur_speed
        .is_some_and(|v| body.speed.abs() > v);
    Scope::ALL.map(|s| {
        let m = p.mast(id, s).unwrap_or_default();
        let working = working(state, id, s);
        let head_height = head_clearance(body, limit, m.extension, &calm);
        PeriscopeView {
            extension: m.extension,
            ordered: m.ordered,
            head_height,
            head_above_reference: head_height + body.depth(),
            sees: working && m.extension > 0.0 && head_height > 0.0,
            working,
            blurred,
        }
    })
}
