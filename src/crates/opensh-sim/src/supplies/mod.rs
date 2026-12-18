//! A boat's consumables: diesel fuel, compressed (HP) air and the air the crew breathes
//! (`documentation/simulation/supplies.md`, "Supplies"; owner: physics).
//!
//! - **Fuel** ([`fuel`]): burnt while the diesels run (surfaced, or on the snorkel), by the
//!   boat's range table (`Ranges.Surfaced`, data) and while they charge the battery. An
//!   empty tank stops the diesels: the boat runs on its battery (physics reads
//!   [`SuppliesState::fuel`]). A damaged fuel tank (`Basic.cfg` slot `FuelTank`) leaks
//!   down to its remaining health's share of the tanks ([`FUEL_LEAK_RATE`]); only a
//!   destroyed tank empties. Realism `LimitedFuel` off: nothing is burnt or lost.
//! - **Compressed air**: the store is the physics row's (`PhysicsState::air`, a share of
//!   the capacity): physics blows the tanks with it and the compressors refill it surfaced
//!   or on the snorkel (a damaged compressor at its health's share, [`compressor_health`]);
//!   here each torpedo launch and each diesel start take their share, and a damaged
//!   compressor loses air ([`AIR_LEAK_RATE`]). Physics blows the main tanks and the dive
//!   (negative) tank with it; out of air neither can be blown. Realism
//!   `LimitedCompressedAir` off: nothing is used.
//! - **Breathing air** ([`atmosphere`]): the data set's model (`Tuning::air`: stock CO2,
//!   the packs' oxygen with bottles), foul while submerged, vented surfaced or on the
//!   snorkel; foul air tires the crew and finally costs men. Realism `LimitedO2` off: the
//!   air never fouls.
//!
//! Everything starts full ([`replenish`] fills it again, as a base or a supply ship does).

pub mod atmosphere;
pub mod fuel;

pub use atmosphere::{AirModel, Atmosphere};

mod save;

use crate::damage::BoatSystem;
use crate::damage::equipment::EquipmentDef;
use crate::event::{SimEvent, SimEventKind};
use crate::physics::{Endurance, Propulsion, SubmarineParams};
use crate::rng::{Stream, unit_random};
use crate::state::{ClassParams, SimState, UnitId, UnitKind};
use crate::time::DT;

/// HP air a torpedo launch takes (share of the capacity). *Guess* (the documents say only
/// that launching uses compressed air).
pub const TORPEDO_AIR: f64 = 0.01;
/// HP air a diesel start takes (share of the capacity). *Guess* (mod-pack documentation,
/// clean-room rewrite, `oae/oae-edition-manual`: the diesels are started with compressed
/// air; no amount).
pub const DIESEL_START_AIR: f64 = 0.005;
/// Share per second of the fuel above what a damaged tank holds (its health: share of the
/// tanks) that leaks out: most of it is gone within half a minute
/// (twoteam/behaviour_spec_two_team.md 1.8 (A), corrected; no data key holds it).
pub const FUEL_LEAK_RATE: f64 = 0.1;
/// HP air a wrecked compressor loses per hour (share of the capacity; its air lines),
/// scaled by its damage. *Guess* (no data).
pub const AIR_LEAK_RATE: f64 = 0.02;
/// The fuel tank's slot name in `Basic.cfg` `[SUBMARINEn]` (data, all three sets).
pub const FUEL_TANK_SLOT: &str = "FuelTank";
/// The compressor's slot name in `Basic.cfg` `[SUBMARINEn]` (data, all three sets).
pub const COMPRESSOR_SLOT: &str = "Compressor";

/// One boat's supplies.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Row {
    /// Fuel left, share of the tanks.
    fuel: f64,
    /// The air aboard.
    air: Atmosphere,
    /// The diesels ran last tick (a start takes air).
    diesels: bool,
    /// Updated before (the first tick's running diesels are no start).
    seen: bool,
}

impl Default for Row {
    fn default() -> Self {
        Row {
            fuel: 1.0,
            air: Atmosphere::default(),
            diesels: false,
            seen: false,
        }
    }
}

/// An equipment item supplies reads, by its `Basic.cfg` slot name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupplyItem {
    /// The fuel tank ([`FUEL_TANK_SLOT`]).
    FuelTank,
    /// The compressor ([`COMPRESSOR_SLOT`]).
    Compressor,
}

impl SupplyItem {
    /// The item's slot name in `Basic.cfg` `[SUBMARINEn]`.
    pub const fn slot_name(self) -> &'static str {
        match self {
            SupplyItem::FuelTank => FUEL_TANK_SLOT,
            SupplyItem::Compressor => COMPRESSOR_SLOT,
        }
    }
}

/// A boat's [`SupplyItem`]s as equipment slots, found by name once (not saved): valid while
/// the boat's equipment list keeps the length it was found in (a new fit re-finds them).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Items {
    /// Length of the equipment list they were found in; `None` before.
    of_len: Option<usize>,
    fuel_tank: Option<u16>,
    compressor: Option<u16>,
}

impl Items {
    fn find(equipment: &[EquipmentDef]) -> Self {
        let slot = |item: SupplyItem| {
            equipment
                .iter()
                .find(|e| e.name.eq_ignore_ascii_case(item.slot_name()))
                .map(|e| e.slot)
        };
        Items {
            of_len: Some(equipment.len()),
            fuel_tank: slot(SupplyItem::FuelTank),
            compressor: slot(SupplyItem::Compressor),
        }
    }

    fn slot(&self, item: SupplyItem) -> Option<u16> {
        match item {
            SupplyItem::FuelTank => self.fuel_tank,
            SupplyItem::Compressor => self.compressor,
        }
    }
}

/// Supplies of every unit (rows made on first use; a unit without one is full).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SuppliesState {
    rows: Vec<Row>,
    /// Each boat's [`SupplyItem`] slots (not saved).
    #[serde(skip)]
    items: ItemCache,
}

/// [`Items`] by unit index: derived from the boats' equipment, so left out of the state's
/// debug text (which save checks compare).
#[derive(Clone, Default)]
struct ItemCache(Vec<Items>);

impl std::fmt::Debug for ItemCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ItemCache")
    }
}

impl SuppliesState {
    fn row(&self, id: UnitId) -> Row {
        self.rows.get(id.index()).copied().unwrap_or_default()
    }

    fn row_mut(&mut self, id: UnitId) -> &mut Row {
        if self.rows.len() <= id.index() {
            self.rows.resize(id.index() + 1, Row::default());
        }
        &mut self.rows[id.index()]
    }

    /// Fuel left, share of the tanks (1 for a unit that burns none).
    pub fn fuel(&self, id: UnitId) -> f64 {
        self.row(id).fuel
    }

    /// Sets the fuel left (0..1; scenario scripts, saves, tests).
    pub fn set_fuel(&mut self, id: UnitId, share: f64) {
        self.row_mut(id).fuel = share.clamp(0.0, 1.0);
    }

    /// The air aboard.
    pub fn atmosphere(&self, id: UnitId) -> Atmosphere {
        self.row(id).air
    }

    /// Sets the air aboard (scenario scripts, saves, tests).
    pub fn set_atmosphere(&mut self, id: UnitId, air: Atmosphere) {
        self.row_mut(id).air = air;
    }

    /// The tanks are dry: the diesels cannot run.
    pub fn out_of_fuel(&self, id: UnitId) -> bool {
        self.row(id).fuel <= 0.0
    }
}

/// The supplies as the gauges and reports show them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SuppliesView {
    /// Fuel left, 0..1 (fuel gauge, `Dials.cfg` type 34).
    pub fuel: f64,
    /// HP air left, 0..1 of the capacity (compressed-air gauge, type 35, whose scale is in
    /// kg/cm²: stock and OAE 0–200, GWX 0–205).
    pub compressed_air: f64,
    /// The air model in effect.
    pub model: AirModel,
    /// The air aboard.
    pub atmosphere: Atmosphere,
    /// What the type-39 dial shows, 0..1 ([`Atmosphere::gauge`]: stock the CO2 level, the
    /// packs the bottled oxygen used).
    pub air_gauge: f64,
    /// How bad the air is ([`Atmosphere::distress`]: 0 none, 1 men collapse).
    pub distress: f64,
    /// Range left at the current engine output on the diesels (m), if known.
    pub range: Option<f64>,
    /// The breathing air left, 0..1, as the chief reports it ([`Atmosphere::reserve`]:
    /// stock 1 − the CO2 level, the packs the bottled oxygen left).
    pub oxygen_reserve: f64,
    /// The packs' breathing apparatus is in use: the oxygen is down to 17 % and the
    /// bottles hold it ([`Atmosphere::on_bottles`]; always false in stock).
    pub on_bottles: bool,
    /// Health of the fuel tank, 0..1 (below 1 it leaks).
    pub fuel_tank: f64,
    /// Health of the compressor, 0..1 (scales the recharge; below 1 it loses air).
    pub compressor: f64,
}

/// The view of unit `id`'s supplies (submarines; `None` for other units).
pub fn view(state: &SimState, id: UnitId) -> Option<SuppliesView> {
    let ClassParams::Submarine(p) = &state.class_of(id).params else {
        return None;
    };
    let row = state.supplies.row(id);
    let model = state.tuning.air;
    let v = state.physics.throttle(id).abs() * p.ship.max_speed();
    let range = fuel::range_at(&p.range_surfaced, p.ship.max_speed(), v).map(|r| r * row.fuel);
    Some(SuppliesView {
        fuel: row.fuel,
        compressed_air: state.physics.air(id),
        model,
        atmosphere: row.air,
        air_gauge: row.air.gauge(model),
        distress: row.air.distress(model),
        range,
        oxygen_reserve: row.air.reserve(model),
        on_bottles: row.air.on_bottles(model),
        fuel_tank: item_health(state, id, SupplyItem::FuelTank),
        compressor: compressor_health(state, id),
    })
}

/// Health 0..1 of the boat's `item`; 1 if the boat has none. Its slot comes from the
/// boat's found `Items` (filled by `update`), else is looked up by name.
pub fn item_health(state: &SimState, id: UnitId, item: SupplyItem) -> f64 {
    let equipment = state.damage.equipment(id);
    let items = state
        .supplies
        .items
        .0
        .get(id.index())
        .filter(|i| i.of_len == Some(equipment.len()))
        .copied()
        .unwrap_or_else(|| Items::find(equipment));
    items
        .slot(item)
        .map_or(1.0, |slot| state.damage.equipment_health(id, slot))
}

/// The share of the tanks the fuel tank still holds: its remaining health (0.3 keeps 30 %),
/// not cut off where the tank stops working; 0 only for a destroyed tank (twoteam/
/// behaviour_spec_two_team.md 1.8 (A)); 1 for a boat without the slot.
fn tank_holds(state: &SimState, id: UnitId) -> f64 {
    let equipment = state.damage.equipment(id);
    let items = state
        .supplies
        .items
        .0
        .get(id.index())
        .filter(|i| i.of_len == Some(equipment.len()))
        .copied()
        .unwrap_or_else(|| Items::find(equipment));
    items
        .slot(SupplyItem::FuelTank)
        .map_or(1.0, |slot| state.damage.equipment_condition(id, slot))
}

/// Health 0..1 of the compressor (physics scales the HP-air recharge by it).
pub fn compressor_health(state: &SimState, id: UnitId) -> f64 {
    item_health(state, id, SupplyItem::Compressor)
}

/// Finds the boat's [`Items`] unless they are current.
fn find_items(state: &mut SimState, id: UnitId) {
    let equipment = state.damage.equipment(id);
    let items = &mut state.supplies.items.0;
    if items.len() <= id.index() {
        items.resize(id.index() + 1, Items::default());
    }
    if items[id.index()].of_len != Some(equipment.len()) {
        items[id.index()] = Items::find(equipment);
    }
}

/// Fills fuel, HP air, the bottles and the battery and vents the boat (back in base, or a
/// supply ship alongside).
pub fn replenish(state: &mut SimState, id: UnitId) {
    let row = state.supplies.row_mut(id);
    row.fuel = 1.0;
    row.air = Atmosphere::default();
    state.physics.set_air(id, 1.0);
    state.physics.set_battery(id, 1.0);
}

/// A port's or supply ship's full refit: [`replenish`], every empty reserve place loaded and
/// the hull repaired. Returns the torpedoes taken aboard.
pub fn refit(state: &mut SimState, id: UnitId) -> usize {
    replenish(state, id);
    state.damage.repair_hull(id, 1.0);
    state.weapons.restock(id, usize::MAX)
}

/// Stock's U-tanker supply (the observer, 2026-12-14): [`replenish`] and every empty reserve
/// place loaded with the loadout's torpedoes; no repairs. Returns the torpedoes taken aboard
/// (the deck and flak ammunition: [`rearm_guns`]).
pub fn tanker_refill(state: &mut SimState, id: UnitId) -> usize {
    replenish(state, id);
    state.weapons.restock(id, usize::MAX)
}

/// The player's deck and flak guns stocked again for `date` (`YYYYMMDD`) from the data's
/// `[SUBMARINE_AMMOn]` rows, as at a patrol's start (a port's refit, a U-tanker).
pub fn rearm_guns(vfs: &opensh_vfs::Vfs, state: &mut SimState, id: UnitId, date: u32) {
    crate::guns::stock::stock_player(vfs, state, id, date);
}

/// Tops a boat up from a U-tanker alongside: fuel up to `fuel` (a share of the tanks; never
/// down), up to `torpedoes` air torpedoes into the empty places among the first four of
/// the bow room's store (`WeaponsState::restock_tanker`), and `repair` (0..1) of the hull's
/// damage made good. Returns the torpedoes taken aboard (`opensh_campaign::world`,
/// resupply; `documentation/campaign/living-world.md`, "Resupply").
pub fn top_up(state: &mut SimState, id: UnitId, fuel: f64, torpedoes: usize, repair: f64) -> usize {
    let row = state.supplies.row_mut(id);
    row.fuel = row.fuel.max(fuel.clamp(0.0, 1.0));
    state.damage.repair_hull(id, repair);
    state.weapons.restock_tanker(id, torpedoes)
}

/// The per-tick buffers of [`update`] (`crate::scratch`).
#[derive(Debug, Default)]
pub(crate) struct SupplyScratch {
    /// The men collapsing from foul air this tick: (crew index, damage).
    losses: Vec<(usize, f64)>,
}

/// What the tick needs of a boat's class (copied, so the state stays borrowable without
/// cloning the class).
#[derive(Debug, Clone, Copy)]
struct Plant {
    /// The diesels (`ShipParams::propulsion`).
    diesel: Propulsion,
    /// The electric motors.
    electric: Propulsion,
    /// The surfaced range point (`Ranges.Surfaced`).
    range: Endurance,
    /// Submerged mass (kg).
    submerged_mass: f64,
    /// The snorkel's top speed (m/s; `physics::snorkel_top_speed`).
    snorkel: f64,
}

impl Plant {
    fn of(p: &SubmarineParams) -> Self {
        Plant {
            diesel: p.ship.propulsion,
            electric: p.electric,
            range: p.range_surfaced,
            submerged_mass: p.submerged_mass,
            snorkel: crate::physics::snorkel_top_speed(p),
        }
    }
}

/// One tick for every live submarine (after the crew moved; reads the tick's events from
/// `first` on): fuel burnt and leaked, HP air for torpedo launches, diesel starts and a
/// damaged compressor, the air breathed or vented and its effects on the crew.
pub(crate) fn update(state: &mut SimState, first: usize, events: &[SimEvent]) {
    let tick_events = events.get(first..).unwrap_or(&[]);
    let mut scratch = std::mem::take(&mut state.scratch.supplies);
    for id in state.live_ids() {
        let info = &state.units[id.index()];
        if !info.alive || info.kind != UnitKind::Submarine {
            continue;
        }
        let ClassParams::Submarine(p) = &state.class_of(id).params else {
            continue;
        };
        let plant = Plant::of(p);
        find_items(state, id);
        burn_fuel(state, id, &plant);
        leak(state, id);
        use_air(state, id, tick_events);
        breathe(state, id, &plant, &mut scratch);
    }
    state.scratch.supplies = scratch;
}

/// Fuel: the diesels' propulsion by the range table, plus a charging diesel.
fn burn_fuel(state: &mut SimState, id: UnitId, p: &Plant) {
    if !state.realism.limited_fuel || !state.physics.diesels_running(id) {
        return;
    }
    // The diesels burn by the power they give: fading as she goes under, the least rate
    // while engaged without power (`physics::dive`).
    let throttle = state.physics.throttle(id).abs() * state.physics.diesel_power(id);
    let v = if state.physics.snorkelling(id) {
        let u = throttle * p.snorkel;
        fuel::snorkel_speed(&p.diesel, &p.electric, u)
    } else {
        throttle * p.diesel.max_speed
    };
    // The cube of the revolutions, less with damaged screws, plus a charging diesel's own
    // burn; never below the running diesel's tenth (twoteam/behaviour_spec_two_team.md 1.8
    // (A)).
    let screws = state
        .damage
        .system_health(id, crate::damage::BoatSystem::Propellers);
    let mut rate = fuel::propulsion_burn(&p.range, p.diesel.max_speed, v, screws);
    if state.physics.battery(id) < 1.0 && state.physics.charging(id) {
        rate += fuel::charge_rate(&p.range);
    }
    let rate = rate.max(fuel::idle_burn(&p.range, p.diesel.max_speed));
    let row = state.supplies.row_mut(id);
    row.fuel = (row.fuel - rate * DT).max(0.0);
}

/// Fuel from a damaged tank (the fuel above what it holds, [`FUEL_LEAK_RATE`]) and HP air
/// from a damaged compressor ([`AIR_LEAK_RATE`]).
fn leak(state: &mut SimState, id: UnitId) {
    if state.realism.limited_fuel {
        let holds = tank_holds(state, id);
        let row = state.supplies.row_mut(id);
        let excess = row.fuel - holds;
        if excess > 0.0 {
            row.fuel -= excess * FUEL_LEAK_RATE * DT;
        }
    }
    if state.realism.limited_compressed_air {
        let lost = (1.0 - compressor_health(state, id)) * AIR_LEAK_RATE * DT / 3600.0;
        if lost > 0.0 {
            let air = state.physics.air(id);
            state.physics.set_air(id, air - lost);
        }
    }
}

/// HP air for the tick's torpedo launches and a diesel start.
fn use_air(state: &mut SimState, id: UnitId, events: &[SimEvent]) {
    let diesels = state.physics.diesels_running(id);
    let row = state.supplies.row_mut(id);
    let started = diesels && !row.diesels && row.seen;
    row.diesels = diesels;
    row.seen = true;
    if !state.realism.limited_compressed_air {
        return;
    }
    let launches = events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::TorpedoFired { shooter, .. } if shooter == id))
        .count();
    let used = launches as f64 * TORPEDO_AIR + if started { DIESEL_START_AIR } else { 0.0 };
    if used > 0.0 {
        let air = state.physics.air(id);
        state.physics.set_air(id, air - used);
    }
}

/// The air: vented surfaced or on the snorkel, breathed submerged; distress tires the crew
/// and finally costs men.
fn breathe(state: &mut SimState, id: UnitId, p: &Plant, scratch: &mut SupplyScratch) {
    let model = state.tuning.air;
    let body = &state.bodies[id.index()];
    let fresh = SubmarineParams::surfaced(body) || state.physics.snorkelling(id);
    let mut air = state.supplies.row(id).air;
    if fresh {
        air.vent(DT);
    } else if state.realism.limited_o2 {
        air.breathe(model, atmosphere::breathing(&work(state, id, p)), DT);
    }
    state.supplies.row_mut(id).air = air;
    let distress = air.distress(model);
    if distress > 0.0 {
        crew_distress(state, id, distress, &mut scratch.losses);
    }
}

/// What the crew is doing, for the breathing rate.
fn work(state: &SimState, id: UnitId, p: &Plant) -> atmosphere::Work {
    let men = state.crew.get(id).map(|c| {
        c.members
            .iter()
            .filter(|m| m.alive() && m.compartment.is_some())
            .count() as f64
    });
    let reloading = state
        .weapons
        .tubes(id)
        .iter()
        .any(|t| t.reload_seconds > 0.0);
    let repairing = state.damage.flooding(id) > 0.0
        || BoatSystem::ALL
            .iter()
            .any(|&s| state.damage.system_health(id, s) < 1.0);
    atmosphere::Work {
        men,
        submerged_mass: p.submerged_mass,
        reloading,
        repairing,
        silent: state.sensors.acoustic.silent_running(id),
    }
}

/// Foul air: every man aboard tires faster ([`atmosphere::DISTRESS_FATIGUE`] × the
/// distress up to 1); from distress 1 men collapse ([`atmosphere::LOSS_RATE`] per hour ×
/// the distress, each collapse [`atmosphere::LOSS_DAMAGE`] of his hit points).
fn crew_distress(state: &mut SimState, id: UnitId, distress: f64, losses: &mut Vec<(usize, f64)>) {
    let (seed, tick) = (state.seed, state.tick);
    let Some(crew) = state.crew.get_mut(id) else {
        return;
    };
    let tire = atmosphere::DISTRESS_FATIGUE * distress.min(1.0) * DT / 3600.0;
    let collapse = if distress >= 1.0 {
        atmosphere::LOSS_RATE * distress * DT / 3600.0
    } else {
        0.0
    };
    losses.clear();
    for (k, m) in crew.members.iter_mut().enumerate() {
        if !m.alive() || m.compartment.is_none() {
            continue;
        }
        let rank = crew.rules.rank(m.grade);
        let span = (rank.fatigue_max - rank.fatigue_min).max(0.0);
        m.fatigue = (m.fatigue + tire * span).min(rank.fatigue_max.max(rank.fatigue_min));
        if collapse > 0.0
            && unit_random(seed, tick, id, Stream::Collapse.salt() ^ k as u64) < collapse
        {
            losses.push((k, atmosphere::LOSS_DAMAGE * rank.hit_points));
        }
    }
    for &(k, damage) in losses.iter() {
        if let Ok(k) = u16::try_from(k) {
            crew.wound(k, damage);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Body, UnitClass};

    #[test]
    fn rows_default_to_full() {
        let mut s = SuppliesState::default();
        let id = UnitId(3);
        assert_eq!(s.fuel(id), 1.0);
        assert!(!s.out_of_fuel(id));
        s.set_fuel(id, -1.0);
        assert!(s.out_of_fuel(id));
        assert_eq!(s.fuel(UnitId(1)), 1.0);
        assert_eq!(s.atmosphere(id), Atmosphere::default());
    }

    #[test]
    fn torpedo_launches_take_air_when_limited() {
        let mut s = SimState::new(1);
        let class = s.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(SubmarineParams::default()),
        });
        let id = s.spawn(
            "u",
            UnitKind::Submarine,
            crate::Side::Axis,
            class,
            true,
            Body::default(),
        );
        let fired = |tube| SimEvent {
            tick: s.tick,
            kind: SimEventKind::TorpedoFired {
                shooter: id,
                torpedo: UnitId(9),
                tube,
            },
        };
        let events = [fired(0), fired(1)];
        s.realism.limited_compressed_air = false;
        update(&mut s, 0, &events);
        assert_eq!(s.physics.air(id), 1.0);
        s.realism.limited_compressed_air = true;
        update(&mut s, 0, &events);
        assert!((s.physics.air(id) - (1.0 - 2.0 * TORPEDO_AIR)).abs() < 1e-12);
        replenish(&mut s, id);
        assert_eq!(s.physics.air(id), 1.0);
        // A wrecked fuel tank and compressor leak fuel and HP air.
        s.realism.limited_fuel = true;
        s.damage
            .set_equipment(id, crate::damage::equipment::BoatEquipment::type_vii());
        s.damage.set_equipment_health(id, 8, 0.0);
        s.damage.set_equipment_health(id, 13, 0.0);
        assert_eq!(item_health(&s, id, SupplyItem::FuelTank), 0.0);
        update(&mut s, 0, &[]);
        assert!(s.supplies.fuel(id) < 1.0 && s.physics.air(id) < 1.0);
    }

    #[test]
    fn a_damaged_fuel_tank_keeps_its_remaining_health() {
        let mut s = SimState::new(1);
        let class = s.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(SubmarineParams::default()),
        });
        let id = s.spawn(
            "u",
            UnitKind::Submarine,
            crate::Side::Axis,
            class,
            true,
            Body::default(),
        );
        s.realism.limited_fuel = true;
        s.damage
            .set_equipment(id, crate::damage::equipment::BoatEquipment::type_vii());
        // 0.25 health: below the "not working" cut-off, yet 25 % of the fuel stays.
        s.damage.set_equipment_health(id, 8, 0.25);
        assert_eq!(item_health(&s, id, SupplyItem::FuelTank), 0.0);
        for _ in 0..20_000 {
            update(&mut s, 0, &[]);
        }
        assert!(
            (s.supplies.fuel(id) - 0.25).abs() < 1e-3,
            "{}",
            s.supplies.fuel(id)
        );
    }

    #[test]
    fn a_tanker_tops_up_fuel_and_torpedoes() {
        use crate::weapons::{StoreSlots, SubmarineFit};
        let mut s = SimState::new(1);
        let torpedo = s.add_class(UnitClass {
            name: "G7e".into(),
            model: String::new(),
            params: ClassParams::Torpedo(Default::default()),
        });
        let kind = s.classes[torpedo.0 as usize].clone();
        s.weapons.register_fit(
            "boat",
            SubmarineFit {
                unit: "boat".into(),
                class_name: "boat".into(),
                fore_tubes: 1,
                aft_tubes: 0,
                kinds: vec![kind],
                tubes: vec![Some(0)],
                fore_reserve: vec![0],
                aft_reserve: vec![],
                fore_external: vec![],
                aft_external: vec![],
                fore_reload_seconds: 600.0,
                aft_reload_seconds: 600.0,
                transfer_seconds: 396.0,
                eject_seconds: crate::weapons::EJECT_SECONDS,
                salvos: Vec::new(),
                slots: StoreSlots {
                    fore_intern: 5,
                    ..Default::default()
                },
            },
        );
        let class = s.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(SubmarineParams::default()),
        });
        let id = s.spawn(
            "u",
            UnitKind::Submarine,
            crate::Side::Axis,
            class,
            true,
            Body::default(),
        );
        assert_eq!(s.weapons.reserves(id), (1, 0));
        s.supplies.set_fuel(id, 0.1);
        // The packs' tanker: fuel up to 30 %, 3 torpedoes rolled.
        assert_eq!(top_up(&mut s, id, 0.3, 3, 0.25), 3);
        assert_eq!(s.supplies.fuel(id), 0.3);
        assert_eq!(s.weapons.reserves(id), (4, 0));
        // Never down; only the empty places among the bow store's first four.
        s.supplies.set_fuel(id, 0.6);
        assert_eq!(top_up(&mut s, id, 0.3, 4, 0.25), 0);
        assert_eq!(s.supplies.fuel(id), 0.6);
        // A port: everything full (the fifth bow place too).
        s.supplies.set_fuel(id, 0.2);
        assert_eq!(refit(&mut s, id), 1);
        assert_eq!(s.supplies.fuel(id), 1.0);
    }
}
