//! Fires on ships and boats, cargo explosions and burning oil on the sea (owner: fire).
//! Model, numbers and what is a guess: `documentation/simulation/fires.md`, "Fires".
//!
//! Each unit has burn zones ([`data::BurnZone`]): the `.zon` boxes whose `Zones.cfg` zone
//! has a fire effect or holds fuel, ammunition or custom cargo, else zones from the hull
//! and cargo kind; submarines have their eight compartments. Hits (damage's explosions,
//! shells, depth-charge shocks) damage the zones near them ([`hit`], effect units: one
//! torpedo = 150, the scale of the zones' hit points). In [`update`] (after damage) a zone
//! past its data start share ignites; fuel and freight ignite by chance; ammunition and
//! fuel zones past their hit points explode (`AmmoForceMultiplyer`, `FuelForceMultiplyer`
//! × hit points). Fires grow, heat their neighbours (spread), burn their fuel down and go
//! out, or are fought (boats by damage control, warships slowly); they damage the hull
//! girder, and in a boat the compartment, its systems and the men in it. Burning oil zones
//! hit below the waterline, or going under, spill burning oil on the sea.

pub mod data;
mod save;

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

/// A ship's keel broke at model-space `at` (`damage::keel`): the burn zones within
/// [`damage::keel::BREAK_FIRE_REACH`] of the break go up at once at
/// [`damage::keel::BREAK_FIRE_INTENSITY`] (observed 2026-12-12: smoke and fire on the
/// break of a C2 within 2 s). Zones holding fuel (bunkers, oil cargo) burn as oil fires,
/// the rest big; a ship with any fuel zone spills burning oil on the sea at the break
/// (*guess*, fitted to the same observation: a fire on the water beside the sinking
/// sections that outlasted them, under a column of black smoke).
pub(crate) fn break_fires(state: &mut SimState, id: UnitId, at: DVec3) {
    let i = id.index();
    let Some(body) = state.bodies.get(i).copied() else {
        return;
    };
    let kind = match &state.class_of(id).params {
        ClassParams::Ship(p) => Some(CargoKind::of(p.unit_type, p.hull.length)),
        _ => None,
    };
    let cargo = state.units[i].cargo;
    let zones: Vec<(usize, Holds, bool)> = state
        .fire
        .zones(id)
        .iter()
        .enumerate()
        .map(|(k, z)| {
            let near = z.distance(at) <= damage::keel::BREAK_FIRE_REACH;
            (k, holds(z, cargo, kind), near)
        })
        .collect();
    let mut fuel = false;
    for (k, what, near) in zones {
        let oil = matches!(what, Holds::Oil | Holds::Bunker);
        fuel |= oil;
        if near {
            let fire = if oil { FireKind::Oil } else { FireKind::Big };
            state
                .fire
                .ignite_at(id, k, fire, damage::keel::BREAK_FIRE_INTENSITY);
        }
    }
    // The broken hull tears her fuel spaces open: oil pours out at the break and the
    // fires there light it.
    if fuel {
        spill(state, id, world_position(&body, at));
    }
}

fn new_fire(kind: FireKind, fuel: f64) -> Fire {
    Fire {
        kind,
        intensity: START_INTENSITY[kind.index()],
        fuel,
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

/// A hit of `charge` (the damage model's units, after its distance falloff) at `position`
/// (mission frame) on `unit`: damages its burn zones with the explosion falloff from the
/// point to each zone (× the zone's multiplier) and queues the ignition checks for
/// [`update`]. Called by `damage` for explosions, shells and shocks, and for the zones a
/// collision strikes (`damage::hull_collision_hit`, at each struck box's centre).
pub(crate) fn hit(state: &mut SimState, unit: UnitId, position: DVec3, charge: f64) {
    let i = unit.index();
    let Some(body) = state.bodies.get(i).copied() else {
        return;
    };
    // Effect units per charge unit (*data*: the set's torpedo record, `damage::EffectScale`).
    let scale = state.damage.scale;
    let Some(r) = state.fire.rows.get_mut(i) else {
        return;
    };
    if r.zones.is_empty() || charge <= 0.0 {
        return;
    }
    let local = model_position(&body, position);
    let breach = position.y <= 1.0;
    for (k, z) in r.zones.iter().enumerate() {
        let e = scale.effect(damage::explosion_effect(charge, z.distance(local)));
        if e <= 0.0 {
            continue;
        }
        r.damage[k] += e * z.multiplier;
        r.pending.push(Pending {
            zone: k,
            effect: e * z.multiplier,
            breach,
        });
    }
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

fn holds(z: &BurnZone, cargo: Option<i64>, kind: Option<CargoKind>) -> Holds {
    match z.cargo {
        ZoneCargo::None => Holds::Nothing,
        ZoneCargo::Ammo => Holds::Ammo,
        ZoneCargo::Fuel => Holds::Bunker,
        ZoneCargo::Custom => match cargo {
            Some(1) => Holds::Ammo,
            Some(2) => Holds::Oil,
            Some(_) => Holds::Freight,
            None if kind == Some(CargoKind::Tanker) => Holds::Oil,
            None if kind == Some(CargoKind::Warship) => Holds::Nothing,
            None => Holds::Freight,
        },
    }
}

/// Runs fires (after damage): ignitions from this tick's hits, cargo explosions, growth,
/// spread, damage, fire fighting, fires going out, burning oil on the sea.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let table = state.fire.table.clone().unwrap_or_default();
    for i in 0..state.fire.rows.len().min(state.units.len()) {
        let id = UnitId(i as u32);
        if state.fire.rows[i].zones.is_empty() {
            continue;
        }
        if state.units[i].removed {
            let r = &mut state.fire.rows[i];
            r.fires.iter_mut().for_each(|f| *f = None);
            r.pending.clear();
            continue;
        }
        let pending = std::mem::take(&mut state.fire.rows[i].pending);
        for (n, p) in pending.iter().enumerate() {
            check(state, &table, id, p.zone, Some(*p), n as u64, events);
        }
        if state.fire.rows[i].fires.iter().all(Option::is_none) {
            continue;
        }
        burn(state, id, events);
        if (state.tick.0 + i as u64).is_multiple_of(u64::from(TICKS_PER_SECOND)) {
            spread(state, &table, id, events);
        }
    }
    oil_update(state);
    oil_burns_boats(state, events);
}

/// Surfaced boats inside burning oil: hull damage and burns to the men on deck.
fn oil_burns_boats(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if state.fire.oil.is_empty() {
        return;
    }
    let every_10_s = state
        .tick
        .0
        .is_multiple_of(10 * u64::from(TICKS_PER_SECOND));
    let ids: Vec<UnitId> = state.live_ids().collect();
    for id in ids {
        let i = id.index();
        if state.units[i].kind != UnitKind::Submarine || !state.units[i].alive {
            continue;
        }
        let body = state.bodies[i];
        if !crate::physics::SubmarineParams::surfaced(&body) {
            continue;
        }
        let heat = state
            .fire
            .oil
            .iter()
            .filter(|o| {
                let d = body.position - o.position;
                d.x.hypot(d.z) <= o.radius
            })
            .map(|o| o.intensity)
            .fold(0.0, f64::max);
        if heat <= 0.0 {
            continue;
        }
        damage::fire_damage(state, id, heat * OIL_BOAT_DAMAGE * DT, 0.0, None, events);
        if every_10_s {
            oil_burn_crew(state, id, heat);
        }
    }
}

/// A man on the bridge or at the deck gun may be burnt (every 10 s in burning oil).
fn oil_burn_crew(state: &mut SimState, id: UnitId, heat: f64) {
    use crate::crew::Compartment as C;
    let (seed, tick) = (state.seed, state.tick);
    if unit_random(seed, tick, id, Stream::OilBurn.salt()) >= OIL_CREW_BURN * heat {
        return;
    }
    let Some(crew) = state.crew.get_mut(id) else {
        return;
    };
    let mut men = crew.members_in(C::Bridge);
    men.extend(crew.members_in(C::DeckGun));
    if men.is_empty() {
        return;
    }
    let pick =
        (unit_random(seed, tick, id, Stream::OilBurnPick.salt()) * men.len() as f64) as usize;
    let _ = crew.wound(men[pick.min(men.len() - 1)], BURN_DAMAGE);
}

/// Ignition check of one zone: `hit` = from a hit (rolls for fuel and freight), `None` =
/// from heat (no roll). Explodes ammunition and fuel past their hit points.
fn check(
    state: &mut SimState,
    table: &ZoneTable,
    id: UnitId,
    k: usize,
    hit: Option<Pending>,
    salt: u64,
    events: &mut Vec<SimEvent>,
) {
    let i = id.index();
    let r = &state.fire.rows[i];
    // A burning zone is checked again only to cook off (past its hit points, once).
    if r.fires[k].is_some() && (r.damage[k] < r.zones[k].hit_points || r.cooked[k]) {
        return;
    }
    let z = r.zones[k].clone();
    let dmg = r.damage[k];
    let cooked = r.cooked[k];
    let kind = match &state.class_of(id).params {
        ClassParams::Ship(p) => Some(CargoKind::of(p.unit_type, p.hull.length)),
        _ => None,
    };
    let what = holds(&z, state.units[i].cargo, kind);
    let (seed, tick) = (state.seed, state.tick);
    let share = dmg / z.hit_points.max(1e-9);
    let body = state.bodies[i];
    let at = world_position(&body, z.centre);
    // Nothing above the water to burn (the hull settled or went down).
    if z.compartment.is_none() && at.y + z.half.y < DROWNED {
        return;
    }
    // Heat (no hit) lights a fuel zone only if its one roll says so.
    let heat_lights = hit.is_none()
        && matches!(what, Holds::Oil | Holds::Bunker)
        && share >= FUEL_START
        && *state.fire.rows[i].heat_catch[k].get_or_insert_with(|| {
            unit_random(seed, tick, id, Stream::FuelHeatIgnition.salt() + k as u64)
                < HEAT_FUEL_IGNITION
        });
    let zone = IgnitionZone {
        z: &z,
        what,
        share,
        cooked,
        hit,
        at,
        seed,
        tick,
        id,
        k,
        salt,
        heat_lights,
    };
    let ignite = if z.compartment.is_some() {
        zone.boat_fire()
    } else {
        zone.cargo_fire(state, table, events)
    };
    let Some((kind, fuel)) = ignite else { return };
    let r = &mut state.fire.rows[i];
    if r.fires[k].is_some() {
        return;
    }
    r.fires[k] = Some(new_fire(kind, fuel));
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::FireStarted {
            unit: id,
            zone: k as u16,
            position: at,
            kind,
        },
    });
    let flooding = state.damage.flooding(id) > 0.0;
    if kind == FireKind::Oil && (hit.is_some_and(|p| p.breach) || flooding) {
        spill(state, id, at);
    }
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

impl IgnitionZone<'_> {
    fn roll(&self, salt2: u64) -> f64 {
        unit_random(
            self.seed,
            self.tick,
            self.id,
            Stream::FireSpread.salt() + self.salt * 97 + salt2,
        )
    }

    /// One cargo roll per ship and tick: one torpedo either lights the cargo or not.
    fn cargo_roll(&self, what: Holds) -> f64 {
        unit_random(
            self.seed,
            self.tick,
            self.id,
            Stream::CargoFire.salt() + what as u64,
        )
    }

    fn fuel_lights(&self, what: Holds) -> bool {
        match self.hit {
            Some(_) => self.cargo_roll(what) < FUEL_IGNITION,
            None => self.heat_lights,
        }
    }

    /// A boat compartment: a fire by chance on a heavy hit.
    fn boat_fire(&self) -> Option<(FireKind, f64)> {
        let c = self.z.compartment?;
        let p = self.hit?;
        let chance = BOAT_FIRE_CHANCE.get(c).copied().unwrap_or(0.05)
            * (p.effect / BOAT_FIRE_EFFECT).min(1.0);
        (self.roll(self.k as u64) < chance).then_some((FireKind::Small, BURN_TIME[0]))
    }

    /// A ship zone: cargo cooks off or catches fire, or the zone's own fire starts.
    fn cargo_fire(
        &self,
        state: &mut SimState,
        table: &ZoneTable,
        events: &mut Vec<SimEvent>,
    ) -> Option<(FireKind, f64)> {
        let (what, share, hit, at, k, id) =
            (self.what, self.share, self.hit, self.at, self.k, self.id);
        let mut ignite: Option<(FireKind, f64)> = None;
        match what {
            // Ammunition cooks off from hits or heat; fuel tanks burst only from a hit (oil
            // in a tank heated by a fire burns, it does not explode; *guess*).
            Holds::Ammo | Holds::Oil | Holds::Bunker
                if share >= 1.0 && !self.cooked && (what == Holds::Ammo || hit.is_some()) =>
            {
                let force = if what == Holds::Ammo {
                    table.ammo_force
                } else {
                    table.fuel_force
                };
                state.fire.rows[id.index()].cooked[k] = true;
                let strength = state.damage.scale.charge(self.z.hit_points * force);
                events.push(SimEvent {
                    tick: state.tick,
                    kind: SimEventKind::CargoExploded {
                        unit: id,
                        position: at,
                        strength,
                    },
                });
                damage::explode(state, id, at, strength, k as u64, events);
                // Exploding ammunition always sets the zone alight; a burst tank only by
                // the fuel's chance.
                if what == Holds::Ammo {
                    ignite = Some((FireKind::Big, BURN_TIME[1]));
                } else if self.fuel_lights(what) {
                    ignite = Some((FireKind::Oil, oil_fuel(what)));
                }
            }
            Holds::Oil | Holds::Bunker if share >= FUEL_START && self.fuel_lights(what) => {
                ignite = Some((FireKind::Oil, oil_fuel(what)));
            }
            Holds::Freight
                if share >= FREIGHT_START
                    && (hit.is_none() || self.cargo_roll(what) < FREIGHT_IGNITION) =>
            {
                ignite = Some((FireKind::Big, BURN_TIME[3]));
            }
            _ => {}
        }
        if ignite.is_none()
            && let Some((size, start)) = self.z.fire
            && share >= start
        {
            let kind = match size {
                FireSize::Small => FireKind::Small,
                FireSize::Big => FireKind::Big,
            };
            ignite = Some((kind, BURN_TIME[kind.index()]));
        }
        ignite
    }
}

fn oil_fuel(what: Holds) -> f64 {
    if what == Holds::Oil {
        BURN_TIME[4]
    } else {
        BURN_TIME[2]
    }
}

/// Burning oil spreads on the sea below `at`. Oil from a ship that already has a patch
/// burning within its reach feeds that patch (one fire on the water per wreck, its clock
/// not restarted by each bunker that goes under).
fn spill(state: &mut SimState, id: UnitId, at: DVec3) {
    let (l, _) = state.class_of(id).length_beam();
    let reach = (OIL_RADIUS_SHARE * l).clamp(15.0, 80.0);
    let here = DVec3::new(at.x, 0.0, at.z);
    if state
        .fire
        .oil
        .iter()
        .any(|o| o.source == id && o.position.distance(here) <= o.max_radius.max(reach))
    {
        return;
    }
    if state.fire.oil.len() >= MAX_OIL {
        state.fire.oil.remove(0);
    }
    state.fire.oil.push(BurningOil {
        source: id,
        position: here,
        radius: 5.0,
        intensity: 1.0,
        since: state.tick,
        burn: state.fire.oil_burn(),
        max_radius: reach,
    });
    tracing::debug!(unit = id.0, "burning oil on the sea");
}

/// Every tick: growth, fuel, fighting, fires under water or burnt out going out.
fn burn(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    let alive = state.units[i].alive;
    let fight = if !alive {
        0.0
    } else if state.units[i].kind == UnitKind::Submarine {
        let repair = if state.sensors.acoustic.silent_running(id) {
            0.0
        } else {
            crate::crew::efficiency(state, id, crate::crew::System::Repair)
                .max(damage::LOCAL_REPAIR)
        };
        repair / BOAT_FIGHT_TIME
    } else if matches!(&state.class_of(id).params, ClassParams::Ship(p) if p.is_warship()) {
        1.0 / SHIP_FIGHT_TIME
    } else {
        0.0
    };
    let body = state.bodies[i];
    let mut out: Vec<(usize, bool)> = Vec::new();
    let r = &mut state.fire.rows[i];
    for (k, slot) in r.fires.iter_mut().enumerate() {
        let Some(f) = slot else { continue };
        let z = &r.zones[k];
        let top = world_position(&body, z.centre).y + z.half.y;
        // A submarine's compartments are inside the hull: only a destroyed hull drowns
        // them (they go out when the boat is lost).
        let drowned = if z.compartment.is_some() {
            !alive
        } else {
            top < DROWNED
        };
        if drowned {
            out.push((k, f.kind == FireKind::Oil));
            *slot = None;
            continue;
        }
        let g = GROWTH[f.kind.index()];
        let mut d = g * f.intensity * (1.0 - f.intensity) - fight * f.intensity;
        f.fuel -= f.intensity * DT;
        if f.fuel <= 0.0 {
            d -= f.intensity / DIE_DOWN;
        }
        f.intensity = (f.intensity + d * DT).clamp(0.0, 1.0);
        if f.intensity < OUT {
            out.push((k, false));
            *slot = None;
        }
    }
    for (k, oil) in out {
        if oil {
            let at = world_position(&body, state.fire.rows[i].zones[k].centre);
            spill(state, id, at);
        }
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::FireOut {
                unit: id,
                zone: k as u16,
            },
        });
    }
    if alive
        && state.units[i].kind == UnitKind::Submarine
        && state.fire.burning(id)
        && let Some(crew) = state.crew.get_mut(id)
    {
        crew.set_repairing(true);
    }
}

/// Once a second: heat to the other zones (and their ignition checks), damage to the hull,
/// boat compartments and crew.
fn spread(state: &mut SimState, table: &ZoneTable, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    let r = &state.fire.rows[i];
    let n = r.zones.len();
    let mut heat = vec![0.0; n];
    let mut structure: Vec<(f64, f64, Option<usize>)> = Vec::new();
    for (a, f) in r.fires.iter().enumerate() {
        let Some(f) = f else { continue };
        let za = &r.zones[a];
        for (b, zb) in r.zones.iter().enumerate() {
            if b == a || (r.fires[b].is_some() && r.cooked[b]) {
                continue;
            }
            let gap = za.gap(zb);
            if gap > SPREAD_RANGE {
                continue;
            }
            heat[b] += f.intensity * SPREAD_RATE * (3.0 / gap.max(3.0)).powi(2);
        }
        let rate = if za.compartment.is_some() {
            BOAT_FIRE_DAMAGE
        } else {
            FIRE_STRUCTURE
        };
        structure.push((f.intensity * rate, -za.centre.z, za.compartment));
    }
    // A ship's girder: the fires' load together, capped.
    let load: f64 = structure
        .iter()
        .filter(|s| s.2.is_none())
        .map(|s| s.0 / FIRE_STRUCTURE)
        .sum();
    if load > FIRE_STRUCTURE_CAP {
        let k = FIRE_STRUCTURE_CAP / load;
        for s in structure.iter_mut().filter(|s| s.2.is_none()) {
            s.0 *= k;
        }
    }
    let mut checks = Vec::new();
    {
        let r = &mut state.fire.rows[i];
        for (b, h) in heat.iter().enumerate() {
            if *h > 0.0 && r.zones[b].compartment.is_none() {
                r.damage[b] += h;
                checks.push(b);
            }
        }
    }
    for b in checks {
        check(
            state,
            table,
            id,
            b,
            None,
            Stream::FireHeatCheck.salt(),
            events,
        );
    }
    for (amount, along, compartment) in structure {
        damage::fire_damage(state, id, amount, along, compartment, events);
        if let Some(c) = compartment {
            burn_crew(state, id, c, amount / BOAT_FIRE_DAMAGE);
        }
    }
}

/// The crew compartment of a boat compartment (stern first, `damage::BOAT_COMPARTMENTS`).
fn crew_compartment(c: usize) -> crate::crew::Compartment {
    use crate::crew::Compartment as C;
    [
        C::SternTorpedo,
        C::ElectricEngines,
        C::DieselEngines,
        C::SternQuarters,
        C::CommandRoom,
        C::RadioRoom,
        C::BowQuarters,
        C::BowTorpedo,
    ][c.min(7)]
}

/// A boat fire of `intensity` may burn a man in its compartment (checked every 10 s).
fn burn_crew(state: &mut SimState, id: UnitId, c: usize, intensity: f64) {
    if !(state.tick.0 / u64::from(TICKS_PER_SECOND)).is_multiple_of(10) {
        return;
    }
    let (seed, tick) = (state.seed, state.tick);
    let Some(crew) = state.crew.get_mut(id) else {
        return;
    };
    if unit_random(seed, tick, id, Stream::FireCrewBurn.salt() + c as u64)
        >= BURN_CHANCE * intensity
    {
        return;
    }
    let men = crew.members_in(crew_compartment(c));
    if men.is_empty() {
        return;
    }
    let pick = (unit_random(seed, tick, id, Stream::FireCrewPick.salt() + c as u64)
        * men.len() as f64) as usize;
    let _ = crew.wound(men[pick.min(men.len() - 1)], BURN_DAMAGE);
}

/// Burning oil spreads to its radius, burns, dies down and goes.
fn oil_update(state: &mut SimState) {
    let tick = state.tick;
    state.fire.oil.retain_mut(|o| {
        let age = (tick.0 - o.since.0) as f64 * DT;
        o.radius = (o.radius + OIL_SPREAD * DT).min(o.max_radius);
        o.intensity = if age <= o.burn {
            1.0
        } else {
            (1.0 - (age - o.burn) / OIL_FADE).max(0.0)
        };
        o.intensity > 0.0
    });
}
