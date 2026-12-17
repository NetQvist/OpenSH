//! Fires on ships and boats, cargo explosions and burning oil on the sea (owner: fire).
//! Model, numbers and what is a guess: `documentation/simulation/fires.md`, "Fires".
//!
//! Each unit has burn zones ([`data::BurnZone`]): the `.zon` boxes whose `Zones.cfg` zone
//! has a fire effect or holds fuel, ammunition or custom cargo, else zones from the hull
//! and cargo kind; submarines have their eight compartments. Hits (damage's explosions,
//! shells, depth-charge shocks) damage the zones near them (`hit`, effect units: one
//! torpedo = 150, the scale of the zones' hit points). In [`update`] (after damage) a zone
//! past its data start share ignites; fuel and freight ignite by chance; ammunition and
//! fuel zones past their hit points explode (`AmmoForceMultiplyer`, `FuelForceMultiplyer`
//! × hit points). Fires grow, heat their neighbours (spread), burn their fuel down and go
//! out, or are fought (boats by damage control, warships slowly); they damage the hull
//! girder, and in a boat the compartment, its systems and the men in it. Burning oil zones
//! hit below the waterline, or going under, spill burning oil on the sea.

pub mod data;
mod ignite;
mod save;
mod tick;

pub(crate) use ignite::*;
pub use tick::*;

use std::collections::BTreeMap;
use std::sync::Arc;

use glam::{DQuat, DVec3};
use opensh_vfs::Vfs;

pub use data::{BurnZone, FireSize, ZoneCargo, ZoneTable};

use crate::damage::{self, CargoKind};
use crate::event::{SimEvent, SimEventKind};
use crate::rng::{Stream, unit_random};
use crate::state::{Body, ClassParams, SimState, UnitClass, UnitId, UnitKind};
use crate::time::{DT, TICKS_PER_SECOND, Tick};

/// Damage share of a fuel zone (bunker, oil cargo) from which a hit can ignite it: the
/// stock big fire's start share (`FireBig` 30 %). *Data-derived guess.*
pub const FUEL_START: f64 = 0.3;
/// Chance that the hits on a ship in one tick (one torpedo or shell burst) ignite its fuel
/// zones past [`FUEL_START`]: one roll per ship and tick, shared by all zones it reached.
/// *Guess* (many torpedoed tankers burned, many did not; crude oil is hard to light,
/// petrol easy; about a third assumed).
pub const FUEL_IGNITION: f64 = 0.3;
/// Chance that heat from a neighbouring fire lights a fuel zone (bunker, oil cargo) once it
/// passes [`FUEL_START`]: rolled once per zone (a zone that does not catch stays unlit by
/// heat, though a later hit can still light it). *Guess*, tuned so one torpedo amidships
/// sets a loaded tanker's oil alight in about a third to a half of runs
/// (`tests/real_fire.rs`; `notes/history/merchant-ships.md` has no rate: the coordinator's
/// reading of history is that many torpedoed tankers burned and many did not).
pub const HEAT_FUEL_IGNITION: f64 = 0.1;
/// Damage share of a freight hold from which a hit can ignite it. *Guess.*
pub const FREIGHT_START: f64 = 0.6;
/// Chance that the hits of one tick ignite freight holds past [`FREIGHT_START`] (one
/// roll per ship and tick, like [`FUEL_IGNITION`]). *Guess.*
pub const FREIGHT_IGNITION: f64 = 0.3;
/// Chance of a fire per hit on a boat compartment at [`BOAT_FIRE_EFFECT`] effect units or
/// more (less: proportionally), by compartment stern first (stern torpedo room, electric
/// motors, diesels, aft quarters, control room, radio room, forward quarters, bow
/// torpedo room). *Guess* (diesel oil and switchboards burned in damaged boats).
pub const BOAT_FIRE_CHANCE: [f64; 8] = [0.05, 0.2, 0.3, 0.05, 0.1, 0.1, 0.05, 0.05];
/// Effect of a hit on a boat compartment at which the full fire chance applies. *Guess.*
pub const BOAT_FIRE_EFFECT: f64 = 30.0;
/// Starting intensity (0..1) of a small, a big and an oil fire. *Guess.*
pub const START_INTENSITY: [f64; 3] = [0.15, 0.3, 0.5];
/// Logistic growth rate of a small, big and oil fire (1/s). *Guess* (a fire took a ship's
/// hold within minutes; burning oil spread at once).
pub const GROWTH: [f64; 3] = [1.0 / 180.0, 1.0 / 120.0, 1.0 / 45.0];
/// Seconds a fire burns at full intensity before its fuel is gone: small, big, oil
/// bunker, freight hold, oil cargo tank. *Guess* (merchants burned for hours; tankers
/// for a day or more).
pub const BURN_TIME: [f64; 5] = [1200.0, 2400.0, 3600.0, 5400.0, 14_400.0];
/// Time constant of a fire dying down once its fuel is gone (s). *Guess.*
pub const DIE_DOWN: f64 = 60.0;
/// A zone whose top is this far under the sea (m, negative) cannot burn.
pub const DROWNED: f64 = -0.5;
/// A fire below this intensity is out.
pub const OUT: f64 = 0.02;
/// Damage control on a boat: a normal team (efficiency 1) puts a fire out with this time
/// constant (s); the local crew alone at `damage::LOCAL_REPAIR`; none while running
/// silent (as leaks). *Guess* (shipboard fires were fought for minutes).
pub const BOAT_FIGHT_TIME: f64 = 90.0;
/// Warships fight fires with this time constant (s); merchants do not. *Guess.*
pub const SHIP_FIGHT_TIME: f64 = 900.0;
/// Heat a fire of intensity 1 passes to another zone per second at contact (effect
/// units/s), falling as (3 m / gap)² and nothing beyond [`SPREAD_RANGE`]. *Guess* (a full
/// fire lights a neighbouring small-fire zone in under a minute, a fuel bunker in about
/// two, and cooks off an ammunition bunker in a few minutes).
pub const SPREAD_RATE: f64 = 0.25;
/// Farthest gap over which a fire heats another zone (m). *Guess.*
pub const SPREAD_RANGE: f64 = 25.0;
/// Hull girder damage of a fire of intensity 1 (charge units per second). *Guess*: an hour
/// of one full fire costs about a fifth of a 6000 t freighter's hit points.
pub const FIRE_STRUCTURE: f64 = 0.1;
/// Most fire load (sum of intensities) that weakens a ship's girder at once: a ship
/// burning end to end loses strength no faster than this many full fires. *Guess*: burning
/// tankers stayed afloat for many hours (the T2 hit once floats for 4 h,
/// `tests/real_damage.rs`); the heat goes up, not into the keel.
pub const FIRE_STRUCTURE_CAP: f64 = 1.0;
/// Compartment damage of a boat fire of intensity 1 (charge units per second): a normal
/// damage-control team puts it out long before the compartment's 500. *Guess.*
pub const BOAT_FIRE_DAMAGE: f64 = 0.3;
/// Chance per 10 s that a boat fire of intensity 1 hurts a man in its compartment.
/// *Guess.*
pub const BURN_CHANCE: f64 = 0.3;
/// Hit points a burn costs a man. *Guess.*
pub const BURN_DAMAGE: f64 = 20.0;
/// Burning oil on the sea: largest radius as a share of the ship's length, and the rate
/// it spreads (m/s). *Guess.*
pub const OIL_RADIUS_SHARE: f64 = 0.4;
/// Spreading speed of burning oil (m/s). *Guess.*
pub const OIL_SPREAD: f64 = 0.3;
/// Seconds a patch of burning oil burns from the spill until it is out, for a set without
/// the value. *Data*: the particle library's `#Burnning_oil` generator runs once
/// (`RunMode` 0) for `LifeTime` 110 s in all three sets (its flame and smoke parts 90 s in
/// stock); the executable reads it at load and hands it over
/// ([`FireState::set_oil_life`]). Fits the observed broken C2, whose oil still burned on
/// the sea after her sections had gone (`notes/observed/combat/sinking.md`).
pub const OIL_LIFE: f64 = 110.0;
/// Seconds burning oil takes to die down at the end of [`OIL_LIFE`] (flames shrink, the
/// smoke thins). *Our choice.*
pub const OIL_FADE: f64 = 30.0;
/// Seconds burning oil burns at full intensity before it dies down over [`OIL_FADE`]
/// (with [`OIL_LIFE`]; each patch carries its own, [`BurningOil::burn`]).
pub const OIL_BURN: f64 = OIL_LIFE - OIL_FADE;
/// Hull damage to a surfaced boat inside burning oil of intensity 1 (charge units per
/// second; a VIIC's hull holds about 1100). *Guess*: a boat that stays in the fire is
/// lost within about 20 minutes; one that dives at once is scorched only.
pub const OIL_BOAT_DAMAGE: f64 = 1.0;
/// Chance per 10 s that burning oil of intensity 1 burns a man on the bridge or at the
/// deck gun of a surfaced boat in it (hit points [`BURN_DAMAGE`]). *Guess.*
pub const OIL_CREW_BURN: f64 = 0.5;
/// How much a burning ship lights itself at night: the visual range's darkness loss is
/// cut by this × the fire's glow ([`FireState::glow`]), so a ship fully ablaze is seen
/// almost as far as by day. *Guess* (burning ships were seen from many miles at night).
pub const FIRE_NIGHT_LIGHT: f64 = 0.9;
/// Most burning-oil patches kept at once (oldest dropped first).
pub const MAX_OIL: usize = 64;

/// What burns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FireKind {
    /// A small fire (`#Fire_small`; boats, deck cargo, light structure).
    #[default]
    Small,
    /// A big fire (`#Fire_big`; freight holds, after a cargo explosion).
    Big,
    /// Burning fuel oil (bunkers, tanker cargo).
    Oil,
}

impl FireKind {
    fn index(self) -> usize {
        self as usize
    }
}

/// A fire on a unit, for the renderer and the damage screens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FireSpot {
    /// Index of the burn zone on the unit (stable for the unit's life).
    pub zone: u16,
    /// Centre in model space (engine frame, metres: +X starboard, +Y up, −Z bow); the
    /// same frame as the unit's render model.
    pub position: DVec3,
    /// Horizontal half size of the burning area (m): the zone's footprint.
    pub size: f64,
    /// Intensity 0..1 (flame height and smoke scale with it).
    pub intensity: f64,
    /// What burns.
    pub kind: FireKind,
}

/// Burning oil on the sea.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BurningOil {
    /// The ship it came from.
    pub source: UnitId,
    /// Centre (mission frame, sea level).
    pub position: DVec3,
    /// Radius now (m).
    pub radius: f64,
    /// Intensity 0..1.
    pub intensity: f64,
    /// When it was spilled.
    pub since: Tick,
    /// Seconds it burns at full intensity before it dies down over [`OIL_FADE`] (the
    /// data's oil life less the fade, [`FireState::oil_burn`]).
    pub burn: f64,
    max_radius: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Fire {
    kind: FireKind,
    intensity: f64,
    fuel: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Pending {
    zone: usize,
    effect: f64,
    breach: bool,
}

#[derive(Debug, Clone, Default)]
struct Row {
    zones: Arc<Vec<BurnZone>>,
    damage: Vec<f64>,
    fires: Vec<Option<Fire>>,
    cooked: Vec<bool>,
    /// Per zone, a bit per named effect ([`BurnZone::effects`]) already played.
    effects_done: Vec<u32>,
    /// Whether heat lights this fuel zone (rolled the first time heat brings it past
    /// [`FUEL_START`]).
    heat_catch: Vec<Option<bool>>,
    pending: Vec<Pending>,
}

impl Row {
    fn new(zones: Arc<Vec<BurnZone>>) -> Self {
        let n = zones.len();
        Self {
            zones,
            damage: vec![0.0; n],
            fires: vec![None; n],
            cooked: vec![false; n],
            effects_done: vec![0; n],
            heat_catch: vec![None; n],
            pending: Vec::new(),
        }
    }
}

/// Fire table: one row per unit, the burning oil on the sea, the zone data.
#[derive(Debug, Clone, Default)]
pub struct FireState {
    rows: Vec<Row>,
    oil: Vec<BurningOil>,
    /// `Zones.cfg` (set by [`equip`]; the stock constants without data).
    pub table: Option<Arc<ZoneTable>>,
    classes: BTreeMap<String, Arc<Vec<BurnZone>>>,
    /// Seconds burning oil lasts (the particle library's `#Burnning_oil` `LifeTime`,
    /// handed over by the executable; [`OIL_LIFE`] when `None`). Not saved: set at load.
    oil_life: Option<f64>,
}

impl FireState {
    /// Sets how long burning oil lasts from its spill (seconds; the data's burning-oil
    /// life, read by the executable at load). Non-finite or negative values are ignored.
    pub fn set_oil_life(&mut self, seconds: f64) {
        if seconds.is_finite() && seconds >= 0.0 {
            self.oil_life = Some(seconds);
        }
    }

    /// Seconds burning oil lasts from its spill.
    pub fn oil_life(&self) -> f64 {
        self.oil_life.unwrap_or(OIL_LIFE)
    }

    /// Seconds a new patch of burning oil burns at full intensity.
    pub fn oil_burn(&self) -> f64 {
        (self.oil_life() - OIL_FADE).max(0.0)
    }

    /// Adds the row of a new unit: the fallback zones of its class until [`equip`].
    pub fn on_spawn(&mut self, _id: UnitId, class: &UnitClass) {
        let zones = self
            .classes
            .get(&class.model)
            .filter(|_| !class.model.is_empty())
            .cloned()
            .unwrap_or_else(|| Arc::new(data::fallback_zones(class)));
        self.rows.push(Row::new(zones));
    }

    /// A unit taken out of the scenario for good (`SimState::release_unit`): its zones,
    /// their damage and fires are freed (a removed unit burns no more, [`update`]).
    pub(crate) fn release(&mut self, id: UnitId) {
        if let Some(r) = self.rows.get_mut(id.index()) {
            *r = Row::default();
        }
    }

    /// Nothing burns on a unit and no ignition waits for it (`SimState::release_spent`).
    pub(crate) fn idle(&self, id: UnitId) -> bool {
        self.rows
            .get(id.index())
            .is_none_or(|r| r.fires.iter().all(Option::is_none) && r.pending.is_empty())
    }

    /// The fires burning on a unit.
    pub fn spots(&self, id: UnitId) -> Vec<FireSpot> {
        let Some(r) = self.rows.get(id.index()) else {
            return Vec::new();
        };
        r.fires
            .iter()
            .enumerate()
            .filter_map(|(k, f)| {
                let f = f.as_ref()?;
                let z = &r.zones[k];
                Some(FireSpot {
                    zone: k as u16,
                    position: z.centre,
                    size: (z.half.x * z.half.z).sqrt().clamp(1.0, 20.0),
                    intensity: f.intensity,
                    kind: f.kind,
                })
            })
            .collect()
    }

    /// Whether anything burns on a unit.
    pub fn burning(&self, id: UnitId) -> bool {
        self.rows
            .get(id.index())
            .is_some_and(|r| r.fires.iter().any(Option::is_some))
    }

    /// The unit's burn zones (model space).
    pub fn zones(&self, id: UnitId) -> &[BurnZone] {
        self.rows
            .get(id.index())
            .map_or(&[], |r| r.zones.as_slice())
    }

    /// How brightly a unit burns, 0..1: its strongest fire (small fires count half), or
    /// burning oil it spilled. Lights the unit up at night (`sensors`).
    pub fn glow(&self, id: UnitId) -> f64 {
        let fires = self.rows.get(id.index()).map_or(0.0, |r| {
            r.fires
                .iter()
                .flatten()
                .map(|f| f.intensity * if f.kind == FireKind::Small { 0.5 } else { 1.0 })
                .fold(0.0, f64::max)
        });
        let oil = self
            .oil
            .iter()
            .filter(|o| o.source == id)
            .map(|o| o.intensity)
            .fold(0.0, f64::max);
        fires.max(oil).clamp(0.0, 1.0)
    }

    /// Puts a patch of burning oil on the sea (scenario scripts, tests): at `position`
    /// (mission frame; height ignored), spreading from 5 m to `max_radius`, from `since`.
    pub fn add_burning_oil(
        &mut self,
        source: UnitId,
        position: DVec3,
        max_radius: f64,
        since: Tick,
    ) {
        if self.oil.len() >= MAX_OIL {
            self.oil.remove(0);
        }
        self.oil.push(BurningOil {
            source,
            position: DVec3::new(position.x, 0.0, position.z),
            radius: 5.0_f64.min(max_radius),
            intensity: 1.0,
            since,
            burn: self.oil_burn(),
            max_radius,
        });
    }

    /// Burning oil on the sea.
    pub fn oil(&self) -> &[BurningOil] {
        &self.oil
    }

    /// Burning oil spilled by one unit.
    pub fn oil_of(&self, id: UnitId) -> Vec<BurningOil> {
        self.oil
            .iter()
            .filter(|o| o.source == id)
            .copied()
            .collect()
    }

    /// Starts a fire in zone `zone` of a unit (scenario scripts, tests); `false` if there
    /// is no such zone or it burns already.
    pub fn ignite(&mut self, id: UnitId, zone: usize, kind: FireKind) -> bool {
        let Some(r) = self.rows.get_mut(id.index()) else {
            return false;
        };
        if zone >= r.zones.len() || r.fires[zone].is_some() {
            return false;
        }
        r.fires[zone] = Some(new_fire(kind, BURN_TIME[kind.index()]));
        true
    }

    /// [`FireState::ignite`] at `intensity` (0..1) instead of the kind's start intensity
    /// (a hull breaking: `damage::keel`).
    pub fn ignite_at(&mut self, id: UnitId, zone: usize, kind: FireKind, intensity: f64) -> bool {
        if !self.ignite(id, zone, kind) {
            return false;
        }
        if let Some(Some(f)) = self.rows[id.index()].fires.get_mut(zone) {
            f.intensity = intensity.clamp(START_INTENSITY[kind.index()], 1.0);
        }
        true
    }
}

/// Loads `Zones.cfg` once and gives every unit the burn zones of its class's `.zon`
/// (cached per model; classes without burnable boxes keep the fallback zones).
pub fn equip(vfs: &Vfs, state: &mut SimState) {
    let ids: Vec<UnitId> = state.ids().collect();
    equip_units(vfs, state, &ids);
}

/// Gives a boat the fire zones of her own compartments (`spans`,
/// [`crate::damage::DamageState::set_compartment_spans`]) while nothing burns aboard.
pub fn set_boat_compartments(state: &mut SimState, id: UnitId, spans: &[Option<[f64; 2]>]) {
    let zones = data::boat_zones(state.class_of(id), spans);
    if zones.is_empty() {
        return;
    }
    if let Some(r) = state.fire.rows.get_mut(id.index())
        && r.fires.iter().all(Option::is_none)
    {
        *r = Row::new(Arc::new(zones));
    }
}

/// [`equip`] for some units (groups added later).
pub fn equip_units(vfs: &Vfs, state: &mut SimState, ids: &[UnitId]) {
    let table = state
        .fire
        .table
        .get_or_insert_with(|| Arc::new(ZoneTable::load(vfs)))
        .clone();
    for &id in ids {
        if !matches!(state.units[id.index()].kind, UnitKind::Ship) {
            continue;
        }
        let class = state.class_of(id).clone();
        let zones = state
            .fire
            .classes
            .entry(class.model.clone())
            .or_insert_with(|| {
                let z = data::zones_of(vfs, &table, &class.model);
                Arc::new(if z.is_empty() {
                    data::fallback_zones(&class)
                } else {
                    z
                })
            })
            .clone();
        if let Some(r) = state.fire.rows.get_mut(id.index())
            && r.fires.iter().all(Option::is_none)
        {
            *r = Row::new(zones);
        }
    }
}

/// The critical zones of a unit (`Zones.cfg` `Critical=Yes` with a `Critical Chance`: keels,
/// engine rooms, fuel and ammunition bunkers): `None` if the unit's data has none, else the
/// largest chance among those within `reach` metres of the mission-frame `position`
/// (0 when none is that close).
pub fn critical_chance_near(
    state: &SimState,
    id: UnitId,
    position: DVec3,
    reach: f64,
) -> Option<f64> {
    let (body, row) = (
        state.bodies.get(id.index())?,
        state.fire.rows.get(id.index())?,
    );
    let local = model_position(body, position);
    let mut known = false;
    let mut best = 0.0f64;
    for z in row.zones.iter().filter(|z| z.critical_chance > 0.0) {
        known = true;
        if z.distance(local) <= reach {
            best = best.max(z.critical_chance);
        }
    }
    if let Some(keel) = state.damage.keel.of(id) {
        for b in &keel.boxes {
            let Some(z) = keel.zones.get(&b.zone).filter(|z| z.critical_chance > 0.0) else {
                continue;
            };
            known = true;
            if b.distance(local) <= reach {
                best = best.max(z.critical_chance);
            }
        }
    }
    known.then_some(best)
}

/// Rotation of a unit's model into the mission frame (heading, pitch bow-up, roll
/// starboard-down; model −Z is the bow).
pub fn model_rotation(body: &Body) -> DQuat {
    DQuat::from_rotation_y(-body.heading)
        * DQuat::from_rotation_x(body.pitch)
        * DQuat::from_rotation_z(-body.roll)
}

/// A model-space point of a unit in the mission frame.
pub fn world_position(body: &Body, model: DVec3) -> DVec3 {
    body.position + model_rotation(body) * model
}

/// A mission-frame point in a unit's model space.
pub fn model_position(body: &Body, world: DVec3) -> DVec3 {
    model_rotation(body).inverse() * (world - body.position)
}

/// What a zone holds on this unit: `Custom` from the mission's `CargoInt` (0 freight, 1
/// ammunition, 2 oil), without one oil on tankers and freight on other merchants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Holds {
    Nothing,
    Freight,
    Ammo,
    Oil,
    Bunker,
}

/// What one zone's ignition check works from: the zone, what it holds, how damaged it is,
/// and the draws' keys.
struct IgnitionZone<'a> {
    z: &'a BurnZone,
    what: Holds,
    /// Damage over hit points.
    share: f64,
    cooked: bool,
    hit: Option<Pending>,
    at: DVec3,
    seed: u64,
    tick: Tick,
    id: UnitId,
    k: usize,
    salt: u64,
    /// The zone's one heat roll for fuel came up lit (only without a hit).
    heat_lights: bool,
}
