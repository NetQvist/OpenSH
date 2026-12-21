//! A boat's consumables: diesel fuel, compressed (HP) air and the air the crew breathes
//! (`documentation/simulation/supplies.md`, "Supplies"; owner: physics).
//!
//! - **Fuel** ([`fuel`]): burnt while the diesels run (surfaced, or on the snorkel): what
//!   they give the screws and a charge, the rated burn set by the boat's range table
//!   (`Ranges.Surfaced`, data). An empty tank stops the diesels: the boat runs on its
//!   battery (physics reads [`SuppliesState::fuel`]). A damaged fuel tank (`Basic.cfg` slot
//!   `FuelTank`) leaks down to its remaining health's share of the tanks
//!   ([`FUEL_LEAK_RATE`]); only a destroyed tank empties. Realism `LimitedFuel` off: nothing
//!   is burnt or lost.
//! - **Compressed air**: the store is the physics row's (`PhysicsState::air`, a share of
//!   the capacity): physics blows the tanks with it and the compressors refill it surfaced
//!   or on the snorkel (a damaged compressor at its health's share, [`compressor_health`]).
//!   Physics blows the main tanks and the dive (negative) tank with it; out of air neither
//!   can be blown. Torpedo launches and diesel starts cost no air and the compressor does
//!   not leak; with the extra `air_costs` each launch and each start take their share and a
//!   damaged compressor loses air ([`AIR_LEAK_RATE`]). Realism `LimitedCompressedAir` off:
//!   nothing is used.
//! - **Breathing air** ([`atmosphere`]): the data set's model (`Tuning::air`: stock's fixed
//!   hours per boat type, the packs' renewable air and bottles), used in 10-minute steps
//!   while submerged, reset surfaced or on the snorkel; when it is spent every man aboard
//!   is lost at once (`SimEventKind::AirSpent`, again every 10 minutes while submerged).
//!   The packs' bottles opening raises `SimEventKind::BottlesOpened` once per opening.
//!   Realism `LimitedO2` off: every step is a reset.
//!
//! Everything starts full ([`replenish`] fills it again, as a base or a supply ship does).

pub mod atmosphere;
pub mod fuel;

pub use atmosphere::{AirModel, Atmosphere};

mod save;

use crate::damage::BoatSystem;
use crate::damage::equipment::EquipmentDef;
use crate::event::{SimEvent, SimEventKind};
use crate::fidelity::Switch;
use crate::physics::{Endurance, Propulsion, SubmarineParams};
use crate::state::{ClassParams, SimState, UnitId, UnitKind};
use crate::time::DT;
use crate::tunables::Tunable;

/// HP air a torpedo launch takes with the extra `air_costs` (share of the capacity; tunable
/// `supplies.torpedo_air`). *Guess* (the documents say only that launching uses compressed
/// air).
pub const TORPEDO_AIR: f64 = 0.01;
/// HP air a diesel start takes with the extra `air_costs` (share of the capacity; tunable
/// `supplies.diesel_start_air`). *Guess* (mod-pack documentation, clean-room rewrite,
/// `oae/oae-edition-manual`: the diesels are started with compressed air; no amount).
pub const DIESEL_START_AIR: f64 = 0.005;
/// Share per second of the fuel above what a damaged tank holds (its health: share of the
/// tanks) that leaks out: most of it is gone within half a minute
/// (twoteam/behaviour_spec_two_team.md 1.8 (A), corrected; no data key holds it).
pub const FUEL_LEAK_RATE: f64 = 0.1;
/// HP air a wrecked compressor loses per hour with the extra `air_costs` (share of the
/// capacity; its air lines), scaled by its damage (tunable `supplies.compressor_leak`).
/// *Guess* (no data).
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
    /// What the type-39 dial shows, 0..1 ([`Atmosphere::gauge`]: stock the air used, the
    /// packs the bottles used).
    pub air_gauge: f64,
    /// Range left at the current engine output on the diesels (m), if known.
    pub range: Option<f64>,
    /// The breathing air left, 0..1, as the chief reports it ([`Atmosphere::reserve`]:
    /// stock 1 − the air used, the packs the bottles left).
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

/// Tops a boat up from a U-tanker: `fuel` (a share of the tanks) added, capped at full; up
/// to `torpedoes` torpedoes of the kind named `kind` (else the boat's most common kind) into
/// the empty places among the first four of the bow room's store
/// (`WeaponsState::restock_tanker`); `hull` (a share of the hull's hit points) restored,
/// capped, with no equipment, flooding or crew made good
/// (`DamageState::restore_hit_points`). Returns the torpedoes taken aboard
/// (`opensh_campaign::world`, resupply; `documentation/campaign/living-world.md`,
/// "Resupply").
pub fn top_up(
    state: &mut SimState,
    id: UnitId,
    fuel: f64,
    torpedoes: usize,
    kind: Option<&str>,
    hull: f64,
) -> usize {
    let row = state.supplies.row_mut(id);
    row.fuel = (row.fuel + fuel.max(0.0)).min(1.0).max(row.fuel);
    state.damage.restore_hit_points(id, hull);
    state.weapons.restock_tanker(id, torpedoes, kind)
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
    /// The diesels' rated shaft revolutions per minute (`SubmarineParams::rated_rpm`).
    rated_rpm: f64,
}

impl Plant {
    fn of(p: &SubmarineParams) -> Self {
        Plant {
            diesel: p.ship.propulsion,
            electric: p.electric,
            range: p.range_surfaced,
            rated_rpm: p.rated_rpm(true),
        }
    }
}

/// One tick for every live submarine (after the crew moved; reads the tick's events from
/// `first` on): fuel burnt and leaked, HP air for torpedo launches, diesel starts and a
/// damaged compressor (the extra `air_costs`), and the air breathed or reset (the crew lost
/// when it is spent).
pub(crate) fn update(state: &mut SimState, first: usize, events: &mut Vec<SimEvent>) {
    let mut spent = Vec::new();
    let mut opened = Vec::new();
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
        use_air(state, id, events.get(first..).unwrap_or(&[]));
        let breath = breathe(state, id);
        if breath.opened {
            opened.push(id);
        }
        if breath.spent {
            spent.push(id);
        }
    }
    for unit in opened {
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::BottlesOpened { unit },
        });
    }
    for id in spent {
        let men = state.crew.get_mut(id).map_or(0, |c| c.lose_all());
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::AirSpent { unit: id, men },
        });
    }
}

/// The diesels count as whole at this health or more, and one of them can charge above
/// [`DIESELS_CHARGE`]: the thresholds of the physics' charge (`physics::tick`, the damage
/// model's one health for both diesels; *ours*).
const DIESELS_WHOLE: f64 = 0.999;
/// See [`DIESELS_WHOLE`].
const DIESELS_CHARGE: f64 = 0.25;
/// A charge runs while the battery is short of full by more than this (the physics' charge
/// margin; *ours*).
const CHARGE_FULL_MARGIN: f64 = 1.0e-4;

/// Fuel: the diesels burn what they give (`fuel::plant_burn`): the screws' power by the hull
/// law at the throttle's revolutions, less with damaged screws, and a charge's power; each
/// running diesel at least its floor.
fn burn_fuel(state: &mut SimState, id: UnitId, p: &Plant) {
    if !state.realism.limited_fuel || !state.physics.diesels_running(id) {
        return;
    }
    // The screws turn at the revolutions that hold the ordered speed (the throttle's share
    // of the diesels' flank, astern less) against the hull's law, surfaced and on the
    // snorkel alike; their power is r³ of the diesels' rated, × the diesels' share of their
    // power now (fading as she goes under, none while engaged without power), less in
    // proportion to the screws' damage.
    let t = state.physics.throttle(id).clamp(-1.0, 1.0);
    let astern = if t < 0.0 {
        crate::physics::handling::SUBMARINE_ASTERN_SPEED
    } else {
        1.0
    };
    let top = fuel::flank_speed(&p.range, p.diesel.max_speed);
    let screws = state
        .damage
        .system_health(id, BoatSystem::Propellers)
        .clamp(0.0, 1.0);
    let drive =
        fuel::drive_load(top, t.abs() * top * astern) * state.physics.diesel_power(id) * screws;
    let rate = fuel::plant_burn(
        &p.range,
        &p.diesel,
        &p.electric,
        drive,
        charge(state, id, p),
    );
    let row = state.supplies.row_mut(id);
    row.fuel = (row.fuel - rate * DT).max(0.0);
}

/// What the diesels do besides driving, as the physics' charge has it: in recharge mode with
/// the battery short of full and a diesel fit to charge, both whole one charges declutched,
/// else the other charges and drives at its shaft's revolutions.
fn charge(state: &SimState, id: UnitId, p: &Plant) -> fuel::Charge {
    let c = state.physics.battery(id);
    let diesels = state.damage.system_health(id, BoatSystem::Diesels);
    let has_motors = p.electric.max_speed > 0.0;
    if !has_motors
        || !state.physics.charging(id)
        || c >= 1.0 - CHARGE_FULL_MARGIN
        || diesels <= DIESELS_CHARGE
    {
        fuel::Charge::None
    } else if diesels >= DIESELS_WHOLE {
        fuel::Charge::Declutched { c }
    } else {
        let x = if p.rated_rpm > 0.0 {
            (state.physics.shaft_rpm(id).abs() / p.rated_rpm).min(1.0)
        } else {
            0.0
        };
        fuel::Charge::Shared { x, c }
    }
}

/// Fuel from a damaged tank (the fuel above what it holds, [`FUEL_LEAK_RATE`]) and, with the
/// extra `air_costs`, HP air from a damaged compressor ([`AIR_LEAK_RATE`]).
fn leak(state: &mut SimState, id: UnitId) {
    if state.realism.limited_fuel {
        let holds = tank_holds(state, id);
        let row = state.supplies.row_mut(id);
        let excess = row.fuel - holds;
        if excess > 0.0 {
            row.fuel -= excess * FUEL_LEAK_RATE * DT;
        }
    }
    if state.realism.limited_compressed_air && state.fidelity.on(Switch::AirCosts) {
        let rate = state.tunables.get(Tunable::CompressorLeak);
        let lost = (1.0 - compressor_health(state, id)) * rate * DT / 3600.0;
        if lost > 0.0 {
            let air = state.physics.air(id);
            state.physics.set_air(id, air - lost);
        }
    }
}

/// HP air for the tick's torpedo launches and a diesel start (the extra `air_costs`).
fn use_air(state: &mut SimState, id: UnitId, events: &[SimEvent]) {
    let diesels = state.physics.diesels_running(id);
    let row = state.supplies.row_mut(id);
    let started = diesels && !row.diesels && row.seen;
    row.diesels = diesels;
    row.seen = true;
    if !state.realism.limited_compressed_air || !state.fidelity.on(Switch::AirCosts) {
        return;
    }
    let launches = events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::TorpedoFired { shooter, .. } if shooter == id))
        .count();
    let start = if started {
        state.tunables.get(Tunable::DieselStartAir)
    } else {
        0.0
    };
    let used = launches as f64 * state.tunables.get(Tunable::TorpedoAir) + start;
    if used > 0.0 {
        let air = state.physics.air(id);
        state.physics.set_air(id, air - used);
    }
}

/// The boat type of unit `id` as the per-type tables count it (0..3: II, VII, IX, XXI):
/// the crew layout's (`crew::data::BoatLayout::type_index`), the VII's (1) without a crew.
pub fn boat_type(state: &SimState, id: UnitId) -> usize {
    state.crew.get(id).map_or(1, |c| c.layout.type_index)
}

/// What a tick's breathing did ([`breathe`]).
struct Breath {
    /// A step ended with the air at its end.
    spent: bool,
    /// The renewable air ran out and the bottles opened in this tick.
    opened: bool,
}

/// The air: used one step every 10 minutes submerged with `LimitedO2` on, else reset
/// (twoteam/crew_spec_two_team.md 7.7 (A)). Spent when a step this tick ended with the air
/// at its end (the step that spends it, and each one after it while submerged: 7.8 (A),
/// round 9); opened when the packs' bottles came into use in this tick. Only the healthy
/// men aboard breathe towards the packs' use (the wounded and the dead do not).
fn breathe(state: &mut SimState, id: UnitId) -> Breath {
    let model = state.tuning.air;
    let body = &state.bodies[id.index()];
    let fresh = SubmarineParams::surfaced(body) || state.physics.snorkelling(id);
    let using = !fresh && state.realism.limited_o2;
    let breathing = atmosphere::Breathing {
        type_index: boat_type(state, id),
        men: state.crew.get(id).map(|c| {
            c.members
                .iter()
                .filter(|m| m.health == crate::crew::Health::Healthy && m.compartment.is_some())
                .count() as f64
        }),
        load: atmosphere::load(&work(state, id)),
    };
    let mut air = state.supplies.row(id).air;
    let before = air.on_bottles(model);
    let spent = air.tick(model, &breathing, using, DT);
    let opened = !before && air.on_bottles(model);
    state.supplies.row_mut(id).air = air;
    Breath { spent, opened }
}

/// What the crew is doing, for the packs' load factor.
fn work(state: &SimState, id: UnitId) -> atmosphere::Work {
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
        reloading,
        repairing,
        silent: state.sensors.acoustic.silent_running(id),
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

    /// By default a torpedo launch, a diesel start and a wrecked compressor cost no HP air;
    /// with the extra `air_costs` (and limited compressed air) launches take their share and
    /// the wrecked compressor leaks.
    #[test]
    fn torpedo_launches_take_air_only_with_air_costs() {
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
        let events = vec![fired(0), fired(1)];
        s.realism.limited_compressed_air = true;
        update(&mut s, 0, &mut events.clone());
        assert_eq!(s.physics.air(id), 1.0, "no air drop at a launch by default");
        let mut costs = crate::fidelity::Fidelity::default();
        costs.set(Switch::AirCosts, true);
        s.set_fidelity(costs);
        s.realism.limited_compressed_air = false;
        update(&mut s, 0, &mut events.clone());
        assert_eq!(s.physics.air(id), 1.0);
        s.realism.limited_compressed_air = true;
        let mut events = events;
        update(&mut s, 0, &mut events);
        assert!((s.physics.air(id) - (1.0 - 2.0 * TORPEDO_AIR)).abs() < 1e-12);
        replenish(&mut s, id);
        assert_eq!(s.physics.air(id), 1.0);
        // A wrecked fuel tank leaks fuel; a wrecked compressor leaks HP air only with the
        // extra.
        s.realism.limited_fuel = true;
        s.damage
            .set_equipment(id, crate::damage::equipment::BoatEquipment::type_vii());
        s.damage.set_equipment_health(id, 8, 0.0);
        s.damage.set_equipment_health(id, 13, 0.0);
        assert_eq!(item_health(&s, id, SupplyItem::FuelTank), 0.0);
        update(&mut s, 0, &mut Vec::new());
        assert!(s.supplies.fuel(id) < 1.0 && s.physics.air(id) < 1.0);
        replenish(&mut s, id);
        s.set_fidelity(crate::fidelity::Fidelity::default());
        update(&mut s, 0, &mut Vec::new());
        assert_eq!(s.physics.air(id), 1.0, "no compressor leak by default");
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
            update(&mut s, 0, &mut Vec::new());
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
        assert!(s.damage.script_damage(id, 0.5));
        let hull = s.damage.integrity(id);
        // The packs' tanker: 30 % of the tanks added, 3 torpedoes drawn, 10 % of the hull.
        assert_eq!(top_up(&mut s, id, 0.3, 3, None, 0.1), 3);
        assert!((s.supplies.fuel(id) - 0.4).abs() < 1e-12);
        assert_eq!(s.weapons.reserves(id), (4, 0));
        assert!((s.damage.integrity(id) - (hull + 0.1)).abs() < 1e-9);
        // Capped at full; only the empty places among the bow store's first four.
        s.supplies.set_fuel(id, 0.9);
        assert_eq!(top_up(&mut s, id, 0.3, 4, None, 1.0), 0);
        assert_eq!(s.supplies.fuel(id), 1.0);
        assert_eq!(s.damage.integrity(id), 1.0);
        // A port: everything full (the fifth bow place too).
        s.supplies.set_fuel(id, 0.2);
        assert_eq!(refit(&mut s, id), 1);
        assert_eq!(s.supplies.fuel(id), 1.0);
    }
}
