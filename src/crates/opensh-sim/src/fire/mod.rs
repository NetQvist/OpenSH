//! Fires on ships and boats, cargo explosions and burning oil on the sea (owner: fire).
//! Model, numbers and what is a guess: `documentation/simulation/fires.md`, "Fires".
//!
//! Each unit has burn zones ([`data::BurnZone`]): the `.zon` boxes whose `Zones.cfg` zone
//! has a fire effect or holds fuel, ammunition or custom cargo, else zones from the hull
//! and cargo kind; submarines have their eight compartments. Hits (damage's explosions,
//! shells, depth-charge shocks) damage the zones near them (`hit`, effect units: one
//! torpedo = 150, the scale of the zones' hit points). A ship's zone with fire lines
//! (`Effect<n>=#Fire_small, 40`) starts its fire when its damage share reaches the first
//! line; the fire's size follows how far the damage is past the line it has reached (the
//! highest line reached takes over); there is no dice roll, no growth on a clock, no
//! spread to neighbours and no burn-out (twoteam/behaviour_spec_two_team.md 6.6, 6.7
//! (A)). A box that carries cargo explodes once, when its own damage reaches whole: `Ammo`
//! and `Fuel` boxes always, `Custom` ones only with the unit's mission cargo (`CargoInt`
//! 1–3); strength half its own volume × the cargo factor (the data's `AmmoForceMultiplyer`
//! for ammunition, `FuelForceMultiplyer` for fuel and other cargo) × a seeded 60–140 %
//! spread, reach `CargoExplosionRange` × the factor × √(strength ÷ 100) (`ignite`); the
//! blast strikes its own ship and her other boxes too, so blasts chain; the
//! cargo's own explosion effect is raised as an event (6.8 (A)). A boat never burns (twoteam/damage_control_spec_two_team.md 2.1
//! (A)): her compartments only play their data effects (bubbles, an oil trace) by the
//! room's damage. Fires damage the hull girder. Burning oil zones hit below the waterline,
//! or going under, spill burning oil on the sea; it is a sight only, harming no boat and no
//! man on deck (twoteam/damage_control_spec_two_team.md 2.3 (A)).

pub mod data;
mod ignite;
mod save;
mod tick;

pub(crate) use ignite::*;
pub use save::ZoneFires;
pub use tick::*;

use std::collections::BTreeMap;
use std::sync::Arc;

use glam::{DQuat, DVec3};
use opensh_vfs::Vfs;

pub use data::{BurnZone, FireSize, ZoneCargo, ZoneTable};

use crate::damage;
use crate::event::{SimEvent, SimEventKind};
use crate::rng::{Stream, unit_random};
use crate::state::{Body, SimState, UnitClass, UnitId, UnitKind};
use crate::time::{DT, TICKS_PER_SECOND, Tick};

/// Starting intensity (0..1) of a small, a big and an oil fire: the least a ship's zone
/// fire shows once lit. *Guess.*
pub const START_INTENSITY: [f64; 3] = [0.15, 0.3, 0.5];
/// Fuel seconds a fire is given when lit (kept in saves; a ship's zone fire stays while its
/// zone is above water and does not burn out). *Guess.*
pub const BURN_TIME: [f64; 3] = [1200.0, 2400.0, 3600.0];
/// Least width (share of the zone's hit points) over which a ship zone's fire grows from
/// its least to its full size, whatever the zone's start share (a line at 100 % has none
/// left). *Guess* (twoteam/behaviour_spec_two_team.md 6.7 (A) gives the rule, no number).
pub const FIRE_SPAN_MIN: f64 = 0.2;
/// A zone whose top is this far under the sea (m, negative) cannot burn.
pub const DROWNED: f64 = -0.5;
/// A fire below this intensity is out.
pub const OUT: f64 = 0.02;
/// Hull girder damage of a fire of intensity 1 (charge units per second). *Guess*: an hour
/// of one full fire costs about a fifth of a 6000 t freighter's hit points.
pub const FIRE_STRUCTURE: f64 = 0.1;
/// Most fire load (sum of intensities) that weakens a ship's girder at once: a ship
/// burning end to end loses strength no faster than this many full fires. *Guess*: burning
/// tankers stayed afloat for many hours (the T2 hit once floats for 4 h,
/// `tests/real_damage.rs`); the heat goes up, not into the keel.
pub const FIRE_STRUCTURE_CAP: f64 = 1.0;
/// Burning oil on the sea: largest radius as a share of the ship's length, and the rate
/// it spreads (m/s). *Guess.*
pub const OIL_RADIUS_SHARE: f64 = 0.4;
/// Spreading speed of burning oil (m/s). *Guess.*
pub const OIL_SPREAD: f64 = 0.3;
/// Seconds a patch of burning oil burns from the spill until it is out, for a set without
/// the value. *Data*: the particle library's `#Burnning_oil` generator runs once
/// (`RunMode` 0) for `LifeTime` 110 s in all three sets (its flame and smoke parts 90 s in
/// stock); the executable reads it at load and hands it over
/// ([`FireState::set_oil_life`]). Fits a broken C2, whose oil still burns on
/// the sea after her sections have gone.
pub const OIL_LIFE: f64 = 110.0;
/// Seconds burning oil takes to die down at the end of [`OIL_LIFE`] (flames shrink, the
/// smoke thins). *Our choice.*
pub const OIL_FADE: f64 = 30.0;
/// Seconds burning oil burns at full intensity before it dies down over [`OIL_FADE`]
/// (with [`OIL_LIFE`]; each patch carries its own, [`BurningOil::burn`]).
pub const OIL_BURN: f64 = OIL_LIFE - OIL_FADE;
/// How much a burning ship lights itself at night: this × the fire's glow
/// ([`FireState::glow`]) is added to the light on her (luminance × intensity, weighted as a
/// light on the target, `sensors::LAMP_WEIGHT`; twoteam/ai_escorts_spec_two_team.md 2.4
/// (A) for the rule). *Guess* for the value (burning ships were seen from many miles at night).
pub const FIRE_NIGHT_LIGHT: f64 = 0.9;
/// Most burning-oil patches kept at once (oldest dropped first).
pub const MAX_OIL: usize = 64;

/// What burns.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
pub enum FireKind {
    /// A small fire (`#Fire_small`; deck cargo, light structure).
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

/// Horizontal half size (m) of every fire's burning area: the zone's own fire is sized by its
/// damage level only, not by the zone's box (twoteam/behaviour_spec_two_team.md 6.8 (A)); the
/// intensity carries the damage level. *Guess* (about a cargo hold's half footprint).
pub const SPOT_SIZE: f64 = 4.0;

/// Where zone `k` of unit `id` shows its fire and smoke: a fixed random spot on the top of
/// its box (the box's size only sets how far the spot can wander; twoteam/
/// behaviour_spec_two_team.md 6.8 (A)).
fn top_spot(id: UnitId, k: usize, z: &BurnZone) -> DVec3 {
    use opensh_core::rng::{splitmix64, unit_f64};
    let h = splitmix64((u64::from(id.0) << 20) ^ k as u64 ^ 0x6669_7265);
    let (u, v) = (unit_f64(h), unit_f64(splitmix64(h)));
    DVec3::new(
        z.centre.x + (2.0 * u - 1.0) * z.half.x,
        z.centre.y + z.half.y,
        z.centre.z + (2.0 * v - 1.0) * z.half.z,
    )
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
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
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

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Fire {
    kind: FireKind,
    intensity: f64,
    fuel: f64,
    /// Least intensity of a ship zone's fire (a hull break lights it at its own size).
    floor: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Pending {
    zone: usize,
    effect: f64,
    breach: bool,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Row {
    #[serde(skip)]
    zones: Arc<Vec<BurnZone>>,
    damage: Vec<f64>,
    fires: Vec<Option<Fire>>,
    /// Zones whose cargo has exploded.
    cooked: Vec<bool>,
    /// Per zone, a bit per named effect ([`BurnZone::effects`]) already played.
    effects_done: Vec<u32>,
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
            pending: Vec::new(),
        }
    }
}

/// Fire table: one row per unit, the burning oil on the sea, the zone data.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct FireState {
    rows: Vec<Row>,
    oil: Vec<BurningOil>,
    /// `Zones.cfg` (set by [`equip`]; the stock constants without data).
    #[serde(skip)]
    pub table: Option<Arc<ZoneTable>>,
    #[serde(skip)]
    classes: BTreeMap<String, Arc<Vec<BurnZone>>>,
    /// Seconds burning oil lasts (the particle library's `#Burnning_oil` `LifeTime`,
    /// handed over by the executable; [`OIL_LIFE`] when `None`). Not saved: set at load.
    #[serde(skip)]
    oil_life: Option<f64>,
}

impl FireState {
    /// The number of per-unit rows (`crate::save` checks a load kept it).
    pub(crate) fn row_count(&self) -> usize {
        self.rows.len()
    }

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
                    position: top_spot(id, k, z),
                    size: SPOT_SIZE,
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

    /// The damage each of the unit's burn zones holds (effect units, [`Self::zones`] order).
    pub fn zone_damage(&self, id: UnitId) -> &[f64] {
        self.rows
            .get(id.index())
            .map_or(&[], |r| r.damage.as_slice())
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
    /// is no such zone, it burns already or it is a boat's compartment (a boat never burns,
    /// twoteam/damage_control_spec_two_team.md 2.1 (A)).
    pub fn ignite(&mut self, id: UnitId, zone: usize, kind: FireKind) -> bool {
        let Some(r) = self.rows.get_mut(id.index()) else {
            return false;
        };
        if zone >= r.zones.len() || r.fires[zone].is_some() || r.zones[zone].compartment.is_some() {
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
            f.floor = f.intensity;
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

/// Gives a boat the zones of her own compartments (`spans`,
/// [`crate::damage::DamageState::set_compartment_spans`]), each with its set's named effects
/// (`Zones.cfg` `Effect<n>` other than fires, by the boat's compartment zone ids,
/// [`crate::damage::DamageState::compartment_zones`]; `Zones.cfg` is read once here).
pub fn set_boat_compartments(
    vfs: &Vfs,
    state: &mut SimState,
    id: UnitId,
    spans: &[Option<[f64; 2]>],
) {
    let table = state
        .fire
        .table
        .get_or_insert_with(|| Arc::new(ZoneTable::load(vfs)))
        .clone();
    let mut zones = data::boat_zones(state.class_of(id), spans);
    if zones.is_empty() {
        return;
    }
    let rooms = state.damage.compartment_zones(id);
    for z in &mut zones {
        let Some(room) = z.compartment.and_then(|c| rooms.get(c)) else {
            continue;
        };
        z.zone = Some(u32::from(room.zone));
        if let Some(def) = table.zones.get(&u32::from(room.zone)) {
            z.effects = def
                .effects
                .iter()
                .filter(|e| !e.is_fire())
                .cloned()
                .collect();
        }
    }
    // A boat never burns; a row restored from a save keeps its zones' damage and played
    // effects when the zone count is the same (only the zone list, which is not saved, is
    // set again).
    if let Some(r) = state.fire.rows.get_mut(id.index()) {
        if r.zones.len() == zones.len() && r.damage.len() == zones.len() {
            r.zones = Arc::new(zones);
        } else if r.fires.iter().all(Option::is_none) {
            *r = Row::new(Arc::new(zones));
        }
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

/// What a zone holds on this unit: `Custom` from the mission's `CargoInt` (1 ammunition, 2
/// fuel, 3 custom cargo; twoteam/behaviour_spec_two_team.md 6.8 (A)); a unit with
/// `CargoInt` 0, −1 or none carries no cargo: its `Custom` zones hold nothing, never
/// explode and burn only by their own fire lines, which the data's `Custom` holds lack (6.8
/// (A), round 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Holds {
    Nothing,
    Ammo,
    Oil,
    Bunker,
    /// Mission cargo 3 (custom): explodes at the custom factor.
    Cargo,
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
    id: UnitId,
    k: usize,
}

/// The fire a ship zone shows at damage share `share`: the highest fire line reached
/// decides its size class, and its intensity (0..1) grows from [`START_INTENSITY`] to full
/// as the damage passes that line's start share towards the zone's hit points (the span
/// at least [`FIRE_SPAN_MIN`]); `None` below the first line.
pub fn zone_fire(z: &BurnZone, share: f64) -> Option<(FireKind, f64)> {
    let (size, start) = z
        .fire_lines
        .iter()
        .rev()
        .find(|(_, s)| share >= *s)
        .copied()?;
    let kind = match size {
        FireSize::Small => FireKind::Small,
        FireSize::Big => FireKind::Big,
    };
    let x = ((share - start) / (1.0 - start).max(FIRE_SPAN_MIN)).clamp(0.0, 1.0);
    let least = START_INTENSITY[kind.index()];
    Some((kind, least + (1.0 - least) * x))
}
