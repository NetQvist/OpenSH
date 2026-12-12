//! Anti-submarine warfare (owner: asw): escort AI, depth-charge patterns and the charges
//! in the water. Model, numbers and sources: `documentation/simulation.md`, "Escorts and
//! depth charges".
//!
//! Per tick: [`orders`] (after the helmsmen) lets every escort decide from its contacts of
//! the previous tick and steer through normal orders; [`update`] (after weapons, before
//! damage) runs the depth-charge patterns, sinks the charges and detonates them at their
//! depth (`Explosion` + `DepthChargeDetonated`; `damage` applies the shock). Charges are
//! not units: they live in this module's table and appear in the snapshot.

pub mod data;
pub mod escort;

use glam::DVec3;
use opensh_vfs::Vfs;

pub use data::{AswFit, AswLibrary, DepthChargeParams, Launcher, LauncherKind};
pub use escort::{EscortMode, EscortView};

use crate::command::{Command, EngineOrder, Order};
use crate::damage::unit_random;
use crate::event::{SimEvent, SimEventKind};
use crate::mission::{MissionError, Scenario};
use crate::physics::{KNOT, ShipParams, params::order_index};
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
    /// Speed while running to a distant datum (m/s). *Guess* (below the sonar's deaf
    /// speed).
    pub search_speed: f64,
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
    /// Speed while sweeping close to a datum and searching (m/s). *Guess.*
    pub sweep_speed: f64,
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
            search_speed: 10.0 * KNOT,
            drop_interval: 3.0,
            open_distance: 800.0,
            layer: 15.0,
            alarm_range: 5000.0,
            attack_fix_age: 120.0,
            datum_radius: 200.0,
            standoff: 800.0,
            sweep_speed: 5.0 * KNOT,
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
}

/// What the renderer needs of a charge in the water.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DepthChargeView {
    /// Position (mission frame).
    pub position: DVec3,
    /// Sink rate (m/s; for interpolation).
    pub fall_speed: f64,
}

/// ASW table: one row per unit plus the charges in the water.
#[derive(Debug, Clone, Default)]
pub struct AswState {
    /// Constants.
    pub config: AswConfig,
    pub(crate) rows: Vec<escort::Escort>,
    charges: Vec<DepthCharge>,
}

impl AswState {
    /// Adds the row of a new unit with its class's default fit.
    pub fn on_spawn(&mut self, _id: UnitId, class: &UnitClass) {
        self.rows
            .push(escort::Escort::new(AswFit::default_for(class).launchers));
    }

    /// The charges in the water.
    pub fn charges(&self) -> &[DepthCharge] {
        &self.charges
    }

    /// The charges as the snapshot shows them.
    pub fn views(&self) -> Vec<DepthChargeView> {
        self.charges
            .iter()
            .map(|c| DepthChargeView {
                position: c.position,
                fall_speed: c.params.fall_speed,
            })
            .collect()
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
    }
}

/// Loads every unit's fit for `date` (`YYYYMMDD`) from its `.sns`/`.eqp` and the
/// libraries, and the data set's acoustic and ASW constants. Call once after building a
/// scenario.
pub fn equip(vfs: &Vfs, state: &mut SimState, date: u32) {
    let lib = AswLibrary::load(vfs);
    state.sensors.acoustic.config = crate::sensors::acoustic::AcousticConfig::load(vfs);
    state.asw.config = AswConfig::load(vfs);
    for id in state.ids() {
        let fit = lib.fit(vfs, state.class_of(id), date);
        set_fit(state, id, fit);
    }
}

/// [`equip`] for some units only (units added to a running scenario): their dated fits;
/// the configuration already loaded stays.
pub fn equip_units(vfs: &Vfs, state: &mut SimState, date: u32, ids: &[UnitId]) {
    if ids.is_empty() {
        return;
    }
    let lib = AswLibrary::load(vfs);
    for &id in ids {
        let fit = lib.fit(vfs, state.class_of(id), date);
        set_fit(state, id, fit);
    }
}

/// Orders the player gives that imply another: rigging for silent running slows the
/// engines to ahead slow when they run faster (manual: silent running and slow speed).
pub fn expand_orders(state: &SimState, orders: &mut Vec<Order>) {
    let extra: Vec<Order> = orders
        .iter()
        .filter(|o| matches!(o.command, Command::SilentRunning(true)))
        .filter(|o| o.unit.index() < state.units.len())
        .filter(|o| {
            let helm = state.physics.helm(o.unit);
            helm.ordered_speed.is_some_and(|v| v > 0.0)
                || order_index(helm.telegraph) > order_index(EngineOrder::Slow)
        })
        .map(|o| Order {
            unit: o.unit,
            command: Command::Telegraph(EngineOrder::Slow),
        })
        .collect();
    orders.extend(extra);
}

/// The escorts decide and steer (after the helmsmen, before the orders are applied).
pub fn orders(state: &mut SimState, orders: &mut Vec<Order>, events: &mut Vec<SimEvent>) {
    escort::think(state, orders, events);
}

/// Runs the patterns, sinks and detonates the charges (after weapons, before damage).
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    escort::alarms(state, events);
    escort::run_patterns(state, events);
    let tick = state.tick;
    let mut exploded = Vec::new();
    for c in &mut state.asw.charges {
        c.position.y -= c.params.fall_speed * DT;
        if -c.position.y >= c.detonation_depth {
            c.position.y = -c.detonation_depth;
            exploded.push((c.position, c.params.impulse, c.params.explosion_range));
        }
    }
    state
        .asw
        .charges
        .retain(|c| -c.position.y < c.detonation_depth);
    for (position, strength, range) in exploded {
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
    let r = unit_random(state.seed, state.tick, escort, 0xDC_0000 + salt);
    let depth = (setting + params.depth_precision * (2.0 * r - 1.0)).max(2.0);
    let position = DVec3::new(position.x, 0.0, position.z);
    state.asw.charges.push(DepthCharge {
        escort,
        position,
        detonation_depth: depth,
        params: params.clone(),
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
/// values, `notes/content/units.md`: 60.6 × 9.7 m, 950 t, 16 kt, `UnitType` 1).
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

/// The slice scenario (`mission::slice_scenario`: its units, realism, fits and crew) plus
/// a corvette escorting the merchant: 1500 m ahead of it on the same course and speed, fitted for 1941-06-01
/// (stock: Type 123 hydrophone and Type 128 sonar, two racks, two K-guns).
pub fn slice_escort_scenario(vfs: &Vfs, seed: u64) -> Result<Scenario, MissionError> {
    let mut scenario = crate::mission::slice_units(vfs, seed)?;
    let state = &mut scenario.state;
    let class = crate::data::load_unit_class(vfs, SLICE_ESCORT_CLASS).unwrap_or_else(|e| {
        tracing::warn!(error = %e, "slice escort class not loaded; using a stand-in");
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
    unit_random(state.seed, tick, unit, 0xA5_0000_0000 + salt)
}
