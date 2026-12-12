//! Damage control on a boat (design: `documentation/simulation.md`, "Damage control";
//! manual: `notes/manual/crew-and-damage.md`; the damage page's data:
//! `notes/content/damage-page.md`).
//!
//! Each tick, per location (the eight pressure-hull compartments, the bridge and the two
//! gun positions): the crew present repairs minor damage on its own, the damage-control
//! team works where the player sent it or, without an order, where it is needed most.
//! Leaks are sealed first, then the compartment's structure, then its equipment (most
//! damaged first). Destroyed equipment (`Destructible` zones at zero health), destroyed
//! compartments and the hull's integrity are not repaired at sea; nothing is repaired
//! while rigged for silent running, nor outside the pressure hull while submerged. The
//! bilge pumps fight the water; their output falls with depth, while the sea comes in
//! faster the deeper the boat is.

use super::{
    BoatSystem, LEAK_REPAIR_TIME, LEAK_STOPPED, LOCAL_REPAIR, PUMP_RATE, Row, ZONE_HP_SCALE,
    equipment,
};
use crate::crew::{Compartment, System};
use crate::event::{SimEvent, SimEventKind};
use crate::state::{SimState, UnitId};
use crate::time::DT;

/// Seconds a Normal team needs to repair an item from zero health to whole, per
/// `TimeRecovery` class (1..3, *data*), without the realism switch "Realistic repair time";
/// with it (the default of every preset but Easy) × [`REALISTIC_REPAIR`], one minute per
/// class: a periscope (class 1) in 1 min, a diesel (class 3) in 3 min. Source: mod-pack
/// documentation (clean-room rewrite, `oae/hsie-patch-v16b1`, `gwx/kc-manual`): stock
/// equipment repairs take 1–3 minutes even after a direct shell hit, the packs' 60-fold
/// times turning "a one-minute repair" into an hour; matching the classes 1–3 to those
/// minutes is our reading (Likely). Observed by an agent playing the original stock game
/// (2026-12-12): the diesels, the stern torpedo tubes and the tower, damaged by gunfire at
/// the default realism, were reported repaired within one to two game minutes.
pub const REPAIR_UNIT: f64 = 20.0;
/// Repair times are this many times longer with the realism switch "Realistic repair
/// time" (the data's description: repair times "increased to more realistic values").
/// *Guess* (the switch-off time is not documented or observed); stock default of
/// `tuning::Tuning::realistic_repair_factor`.
pub const REALISTIC_REPAIR: f64 = 3.0;
/// Repair class of a compartment's structure (as an item's `TimeRecovery`). *Guess.*
pub const STRUCTURE_RECOVERY: f64 = 2.0;
/// Damage share up to which the crew present repairs on its own; beyond it only the
/// damage-control team makes progress (*data*: the damage page's per-compartment clock is
/// "damage till 30 %", `notes/content/damage-page.md`; manual: the local crew fixes minor
/// damage, heavier damage needs the team; the reading is Likely).
pub const LOCAL_LIMIT: f64 = 0.3;
/// Health at or below which an item does not work (status "Not Working"). *Guess.*
pub const NOT_WORKING: f64 = 0.3;
/// Flooding share from which a compartment cannot be worked in. *Guess.*
pub const INACCESSIBLE_FLOODING: f64 = 0.9;
/// Keel depth at which the pumps' output has halved; it falls as 1 / (1 + depth / this).
/// *Guess.* History (`notes/history/submarine-hydrodynamics.md`) has the Type VII main
/// ballast pump at 80 m³/h, 30 m³/h against 105 m head, which this curve gives at 63 m;
/// the surface output [`super::PUMP_RATE`] is already a guess well above that pump, and at
/// 63 m a silent-running boat after a near miss at 60 m (`tests/asw.rs`) cannot be saved
/// any more, so the falloff is kept milder until observed.
pub const PUMP_HALF_DEPTH: f64 = 150.0;
/// Reference keel depth of leak and breach rates (m): inflow grows with √(depth / 50 m)
/// (Torricelli).
pub const REFERENCE_DEPTH: f64 = 50.0;

/// Pressure factor of the inflow at a keel depth: √(max(depth, 1 m) / 50 m).
pub fn pressure_factor(keel: f64) -> f64 {
    (keel.max(1.0) / REFERENCE_DEPTH).sqrt()
}

/// Bilge pump output at a keel depth for pumps at `health` (m³/s).
pub fn pump_capacity(keel: f64, health: f64) -> f64 {
    PUMP_RATE * health.clamp(0.0, 1.0) / (1.0 + keel.max(0.0) / PUMP_HALF_DEPTH)
}

/// Compartment damage levels (menu strings 550–555). Cut-offs are *guesses*; the page
/// art has four tints (none, yellow, orange, red; `tint`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DamageLevel {
    /// "Normal": under 1 %.
    Normal,
    /// "Minor": under 15 %.
    Minor,
    /// "Light": under 30 %.
    Light,
    /// "Serious": under 50 %.
    Serious,
    /// "Heavy": under 75 %.
    Heavy,
    /// "Critical": 75 % and more.
    Critical,
}

impl DamageLevel {
    /// The level of a damage share 0..1.
    pub fn of(share: f64) -> Self {
        match share {
            s if s < 0.01 => Self::Normal,
            s if s < 0.15 => Self::Minor,
            s if s < LOCAL_LIMIT => Self::Light,
            s if s < 0.5 => Self::Serious,
            s if s < 0.75 => Self::Heavy,
            _ => Self::Critical,
        }
    }

    /// Its menu string (550..555).
    pub fn string(self) -> u32 {
        550 + self as u32
    }

    /// The page's tint: 0 none, 1 yellow, 2 orange, 3 red (*guess* of the grouping).
    pub fn tint(self) -> u8 {
        match self {
            Self::Normal | Self::Minor => 0,
            Self::Light => 1,
            Self::Serious | Self::Heavy => 2,
            Self::Critical => 3,
        }
    }
}

/// Flooding of a compartment (menu strings 570–574; cut-offs *guesses*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FloodLevel {
    /// "No Flooding".
    None,
    /// "Leaking": water comes in, under 5 % full.
    Leaking,
    /// "Light Flooding": under 30 %.
    Light,
    /// "Serious Flooding": under 70 %.
    Serious,
    /// "Critical Flooding": 70 % and more.
    Critical,
}

impl FloodLevel {
    /// The level of a compartment `fill` 0..1 with water coming in or not.
    pub fn of(fill: f64, inflow: bool) -> Self {
        match fill {
            f if f >= 0.7 => Self::Critical,
            f if f >= LOCAL_LIMIT => Self::Serious,
            f if f >= 0.05 => Self::Light,
            f if f > 1e-4 || inflow => Self::Leaking,
            _ => Self::None,
        }
    }

    /// Its menu string (570..574).
    pub fn string(self) -> u32 {
        570 + self as u32
    }
}

/// State of a piece of equipment (menu strings 556–559).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SystemStatus {
    /// "Functional": undamaged.
    Functional,
    /// "Damaged": works at its health.
    Damaged,
    /// "Not Working": health at or below [`NOT_WORKING`]; repairable.
    NotWorking,
    /// "Destroyed": a `Destructible` item at zero health; not repairable at sea.
    Destroyed,
}

impl SystemStatus {
    /// Status of an item with `health` 0..1.
    pub fn of(health: f64, destroyed: bool) -> Self {
        match health {
            _ if destroyed => Self::Destroyed,
            h if h >= 0.9999 => Self::Functional,
            h if h > NOT_WORKING => Self::Damaged,
            _ => Self::NotWorking,
        }
    }

    /// Its menu string (556..559).
    pub fn string(self) -> u32 {
        556 + self as u32
    }
}

/// The damage-control state of a boat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RepairState {
    /// The player's order (`None`: the team goes where it is needed most).
    pub order: Option<Compartment>,
    /// Where the team works now.
    pub at: Option<Compartment>,
    /// Flooding the crew cannot stop exceeds the pumps (reported once).
    pub uncontrolled: bool,
}

/// One location on the damage page.
#[derive(Debug, Clone, PartialEq)]
pub struct LocationView {
    /// Which (crew compartment id numbering).
    pub location: Compartment,
    /// Its boat compartment (stern first), `None` outside the pressure hull.
    pub hull_index: Option<usize>,
    /// Structure damage share 0..1 (outside: the mean of its equipment).
    pub damage: f64,
    /// Damage level.
    pub level: DamageLevel,
    /// Water share 0..1.
    pub flooding: f64,
    /// Flooding level.
    pub flood_level: FloodLevel,
    /// Water is coming in (leak, breach or open hull).
    pub leaking: bool,
    /// Destroyed (floods through the open hull).
    pub destroyed: bool,
    /// Men can work in it now.
    pub accessible: bool,
    /// Seconds until its leaks are sealed and its damage is under 30 % at the current
    /// work rate (`None`: nothing to do there, or no progress: the team is elsewhere).
    pub repair_time: Option<f64>,
    /// Seconds until it is full of water at the current inflow (`None`: not flooding).
    pub flood_time: Option<f64>,
    /// The team works here.
    pub team: bool,
}

/// One piece of equipment on the damage page.
#[derive(Debug, Clone, PartialEq)]
pub struct EquipmentView {
    /// Slot index (`[SUBMARINEn]`).
    pub slot: u16,
    /// Data name.
    pub name: String,
    /// Menu string of its name (`451 + slot`).
    pub name_string: u32,
    /// Location.
    pub location: Compartment,
    /// Health 0..1.
    pub health: f64,
    /// Status.
    pub status: SystemStatus,
    /// The aggregate system it feeds.
    pub system: Option<BoatSystem>,
    /// Seconds to repair it fully at the current work rate (`None`: whole, destroyed, or
    /// nobody can work on it now).
    pub repair_time: Option<f64>,
}

/// The damage page of a boat.
#[derive(Debug, Clone, PartialEq)]
pub struct BoatDamageView {
    /// Structural hull integrity 0..1 (not repairable at sea; the page's "HULL
    /// INTEGRITY").
    pub hull: f64,
    /// Overall integrity (`DamageState::integrity`: the lower of structure and buoyancy).
    pub integrity: f64,
    /// Flooded share of the reserve buoyancy.
    pub flooding: f64,
    /// The current crush depth (keel metres).
    pub crush_depth: Option<f64>,
    /// Locations, in id order.
    pub locations: Vec<LocationView>,
    /// Equipment, in data order.
    pub equipment: Vec<EquipmentView>,
    /// Where the team works.
    pub team_at: Option<Compartment>,
    /// The player's order.
    pub team_order: Option<Compartment>,
    /// The team's work rate (1 = a Normal team; 0 = no team or silent running).
    pub team_power: f64,
    /// The bilge pumps run.
    pub pumping: bool,
    /// Bilge pump output now (m³/s).
    pub pump_capacity: f64,
    /// Water coming in now, all compartments (m³/s).
    pub inflow: f64,
    /// Flooding the crew cannot stop exceeds the pumps.
    pub uncontrolled: bool,
}

/// Repair conditions of a boat this tick.
struct Env {
    silent: bool,
    submerged: bool,
    keel: f64,
    team: f64,
    local: [f64; crate::crew::COMPARTMENTS],
    slow: f64,
    /// Equipment repair times × this (`tuning::Tuning::equipment_repair_factor`).
    equipment: f64,
}

impl Env {
    fn of(state: &SimState, id: UnitId) -> Self {
        // Silent running stops repairs and pumps (manual), unless the boat is in trouble
        // and the crew pumps anyway (`physics`): then it works on the leaks too. *Guess.*
        let silent = state.sensors.acoustic.silent_running(id) && !state.physics.pumps_anyway(id);
        let body = state.bodies[id.index()];
        let row = &state.damage.rows[id.index()];
        let keel = super::keel_of(row, &body);
        let submerged = row.depths.is_some_and(|d| keel > d.surface + 1.0);
        let crew = state.crew.get(id);
        let mut local = [1.0; crate::crew::COMPARTMENTS];
        if let Some(c) = crew {
            for k in Compartment::ALL {
                local[k.id()] = c.factor(k);
            }
        }
        Self {
            silent,
            submerged,
            keel,
            team: crate::crew::efficiency(state, id, System::Repair).max(0.0),
            local,
            slow: if state.realism.realistic_repair_time {
                state.tuning.realistic_repair_factor
            } else {
                1.0
            },
            equipment: state.tuning.equipment_repair_factor.max(f64::MIN_POSITIVE),
        }
    }

    /// Men can work at a location.
    fn accessible(&self, row: &Row, at: Compartment) -> bool {
        if self.silent || (at.is_outside() && self.submerged) {
            return false;
        }
        match equipment::hull_index(at) {
            Some(c) => {
                !row.destroyed[c] && row.flooded[c] < INACCESSIBLE_FLOODING * row.capacity[c]
            }
            None => true,
        }
    }

    /// Work rates at a location: (local crew, team if it is there).
    fn power(&self, row: &Row, at: Compartment, team_here: bool) -> (f64, f64) {
        if !self.accessible(row, at) {
            return (0.0, 0.0);
        }
        (
            LOCAL_REPAIR * self.local[at.id()],
            if team_here { self.team } else { 0.0 },
        )
    }
}

/// Damage share of a compartment's structure.
fn structure_share(row: &Row, c: usize) -> f64 {
    let z = row.zone(c);
    (row.zone_damage[c] / (z.hit_points * ZONE_HP_SCALE)).clamp(0.0, 1.0)
}

/// Damage share of an item.
fn item_share(row: &Row, k: usize) -> f64 {
    (row.item_damage[k] / (row.equipment[k].hit_points * ZONE_HP_SCALE)).clamp(0.0, 1.0)
}

/// Locations of a boat row: its hull compartments and its equipment's locations.
fn locations(row: &Row) -> Vec<Compartment> {
    let mut v: Vec<Compartment> = (0..row.zone_damage.len())
        .filter_map(equipment::location_of_hull)
        .chain(row.equipment.iter().map(|e| e.location))
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Repair work waiting at a location, as an urgency score (0 = nothing to do). Leaks
/// first, then structure beyond the local crew's reach, then equipment that does not work
/// or is beyond it, then anything else.
fn urgency(row: &Row, at: Compartment) -> f64 {
    let hull = equipment::hull_index(at);
    if let Some(c) = hull
        && row.leak[c] > 0.0
    {
        return 3.0e6 + row.leak[c];
    }
    let structure = hull
        .filter(|&c| !row.destroyed[c])
        .map_or(0.0, |c| structure_share(row, c));
    if structure > LOCAL_LIMIT {
        return 2.0e6 + structure;
    }
    let worst = (0..row.equipment.len())
        .filter(|&k| row.equipment[k].location == at && !row.item_destroyed[k])
        .map(|k| item_share(row, k))
        .fold(0.0, f64::max);
    if worst > LOCAL_LIMIT {
        return 1.0e6 + worst;
    }
    structure.max(worst)
}

/// Assigns the damage-control team (`None`: automatic). Refused for a location the boat
/// lacks (`NotAccessible`), outside the pressure hull while submerged (`Submerged`: the
/// game's "Cannot repair this compartment while submerged!") and without a team
/// (`NoCrewAvailable`: "No repair team available").
pub fn assign(
    state: &mut SimState,
    unit: UnitId,
    target: Option<Compartment>,
) -> Result<(), crate::crew::CrewRefusal> {
    use crate::crew::CrewRefusal;
    let Some(row) = state.damage.rows.get(unit.index()) else {
        return Err(CrewRefusal::NotAccessible);
    };
    if row.equipment.is_empty() {
        return Err(CrewRefusal::NotAccessible);
    }
    if let Some(t) = target {
        if !locations(row).contains(&t) {
            return Err(CrewRefusal::NotAccessible);
        }
        if t.is_outside() && Env::of(state, unit).submerged {
            return Err(CrewRefusal::Submerged);
        }
        if let Some(crew) = state.crew.get(unit)
            && crew
                .members_in(Compartment::DamageControl)
                .iter()
                .all(|&m| !crew.members[usize::from(m)].alive())
        {
            return Err(CrewRefusal::NoCrewAvailable);
        }
    }
    state.damage.rows[unit.index()].repair.order = target;
    Ok(())
}

/// One tick of damage control for a live boat: the team's place, leak sealing, repairs,
/// pumping (returns the bilge pump output, m³/s) and their events.
pub(super) fn upkeep(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) -> f64 {
    let env = Env::of(state, id);
    let tick = state.tick;
    let pump_health = state.damage.system_health(id, BoatSystem::Pumps);
    let row = &mut state.damage.rows[id.index()];
    if row.equipment.is_empty() && row.zone_damage.is_empty() {
        return 0.0;
    }
    // Where the team goes: the player's order while work waits there, else the most
    // urgent place it can reach.
    let places = locations(row);
    if let Some(o) = row.repair.order
        && urgency(row, o) <= 0.0
    {
        row.repair.order = None;
    }
    let reachable = |row: &Row, at: Compartment| env.accessible(row, at) && env.team > 0.0;
    let at = row.repair.order.filter(|&o| reachable(row, o)).or_else(|| {
        places
            .iter()
            .copied()
            .filter(|&p| reachable(row, p))
            .map(|p| (p, urgency(row, p)))
            .filter(|(_, u)| *u > 0.0)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(p, _)| p)
    });
    if at != row.repair.at {
        row.repair.at = at;
        events.push(SimEvent {
            tick,
            kind: SimEventKind::RepairTeamMoved {
                unit: id,
                location: at,
            },
        });
    }
    let mut team_working = false;
    for &place in &places {
        let (local, team) = env.power(row, place, at == Some(place));
        if local <= 0.0 && team <= 0.0 {
            continue;
        }
        let hull = equipment::hull_index(place);
        // Leaks first.
        if let Some(c) = hull
            && row.leak[c] > 0.0
        {
            let decay = (-DT * local.max(team) / LEAK_REPAIR_TIME).exp();
            row.leak[c] *= decay;
            team_working |= team > 0.0;
            if row.leak[c] < LEAK_STOPPED {
                row.leak[c] = 0.0;
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::LeakStopped {
                        unit: id,
                        compartment: c as u8,
                    },
                });
            }
            continue;
        }
        // Then the structure, then the equipment, most damaged first: the first target
        // somebody can work on takes the tick.
        let rate = |share: f64, class: f64| {
            let p = if share <= LOCAL_LIMIT {
                local.max(team)
            } else {
                team
            };
            p / (class * REPAIR_UNIT * env.slow)
        };
        if let Some(c) = hull.filter(|&c| !row.destroyed[c]) {
            let share = structure_share(row, c);
            let r = rate(share, STRUCTURE_RECOVERY);
            if share > 0.0 && r > 0.0 {
                let cap = row.zone(c).hit_points * ZONE_HP_SCALE;
                row.zone_damage[c] = (row.zone_damage[c] - r * DT * cap).max(0.0);
                team_working |= team > 0.0;
                if row.zone_damage[c] <= 0.0 {
                    events.push(SimEvent {
                        tick,
                        kind: SimEventKind::CompartmentRepaired {
                            unit: id,
                            compartment: c as u8,
                        },
                    });
                }
                continue;
            }
        }
        let mut items: Vec<usize> = (0..row.equipment.len())
            .filter(|&k| {
                row.equipment[k].location == place
                    && !row.item_destroyed[k]
                    && row.item_damage[k] > 0.0
            })
            .collect();
        items.sort_by(|&a, &b| item_share(row, b).total_cmp(&item_share(row, a)));
        for k in items {
            let share = item_share(row, k);
            let r = rate(
                share,
                f64::from(row.equipment[k].recovery.max(1)) * env.equipment,
            );
            if r <= 0.0 {
                continue;
            }
            let cap = row.equipment[k].hit_points * ZONE_HP_SCALE;
            row.item_damage[k] = (row.item_damage[k] - r * DT * cap).max(0.0);
            team_working |= team > 0.0;
            super::report_item(row, id, k, tick, events);
            break;
        }
    }
    if let Some(crew) = state.crew.get_mut(id) {
        crew.set_repairing(team_working);
    }
    // The pumps: stopped while silent unless the boat must pump (`env.silent`).
    let row = &state.damage.rows[id.index()];
    if env.silent || row.broken {
        0.0
    } else {
        pump_capacity(env.keel, pump_health)
    }
}

/// Flooding levels and the "cannot stop the flooding" report after the water moved: the
/// water the crew cannot seal comes in faster than the pumps could remove it at this depth
/// (running or not); cleared below 90 % of their output.
pub(super) fn report_flooding(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let body = state.bodies[id.index()];
    let health = state.damage.system_health(id, BoatSystem::Pumps);
    let row = &mut state.damage.rows[id.index()];
    let keel = super::keel_of(row, &body);
    let pf = pressure_factor(keel);
    let pumps = if row.broken {
        0.0
    } else {
        pump_capacity(keel, health)
    };
    for c in 0..row.flooded.len() {
        let inflow = row.inflow[c] + (row.leak[c] + row.breach[c]) * pf > 0.0;
        let level = FloodLevel::of(row.flooded[c] / row.capacity[c], inflow);
        let last = row.flood_level.get(c).copied().unwrap_or(FloodLevel::None);
        if level != last {
            row.flood_level[c] = level;
            if level > last {
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::FloodingChanged {
                        unit: id,
                        compartment: c as u8,
                        level,
                    },
                });
            }
        }
    }
    let unstoppable: f64 = (0..row.flooded.len())
        .filter(|&c| row.flooded[c] < row.capacity[c])
        .map(|c| row.inflow[c] + row.breach[c] * pf)
        .sum();
    let uncontrolled = if row.repair.uncontrolled {
        unstoppable > 0.9 * pumps
    } else {
        unstoppable > pumps + 1e-9
    };
    if uncontrolled && !row.repair.uncontrolled {
        events.push(SimEvent {
            tick,
            kind: SimEventKind::FloodingUncontrolled { unit: id },
        });
    }
    row.repair.uncontrolled = uncontrolled;
}

/// The damage page of a boat (`None` for ships and units without a hull).
pub fn view(state: &SimState, id: UnitId) -> Option<BoatDamageView> {
    let row = state.damage.rows.get(id.index())?;
    let hull = row.hull.filter(|h| h.submarine)?;
    let env = Env::of(state, id);
    let pf = pressure_factor(env.keel);
    let at = row.repair.at;
    let leak_time = |leak: f64, p: f64| {
        (p > 0.0).then(|| (leak / LEAK_STOPPED).ln().max(0.0) * LEAK_REPAIR_TIME / p)
    };
    let locations = locations(row)
        .into_iter()
        .map(|place| {
            let hull_index = equipment::hull_index(place);
            let (local, team) = env.power(row, place, at == Some(place));
            let items: Vec<usize> = (0..row.equipment.len())
                .filter(|&k| row.equipment[k].location == place)
                .collect();
            // The page colours a location by its structure or, if worse, the mean damage
            // of its equipment.
            let items_share = if items.is_empty() {
                0.0
            } else {
                items.iter().map(|&k| item_share(row, k)).sum::<f64>() / items.len() as f64
            };
            let (damage, flooding, inflow, leak, destroyed) = match hull_index {
                Some(c) => (
                    structure_share(row, c).max(items_share),
                    (row.flooded[c] / row.capacity[c]).clamp(0.0, 1.0),
                    row.inflow[c] + (row.leak[c] + row.breach[c]) * pf,
                    row.leak[c],
                    row.destroyed[c],
                ),
                None => (items_share, 0.0, 0.0, 0.0, false),
            };
            let accessible = env.accessible(row, place);
            let repair_time = if destroyed {
                None
            } else {
                let sealing = if leak > 0.0 {
                    leak_time(leak, local.max(team))
                } else {
                    Some(0.0)
                };
                let above =
                    hull_index.map_or(0.0, |c| (structure_share(row, c) - LOCAL_LIMIT).max(0.0));
                let structure = if above > 0.0 {
                    (team > 0.0).then(|| above * STRUCTURE_RECOVERY * REPAIR_UNIT * env.slow / team)
                } else {
                    Some(0.0)
                };
                match (sealing, structure) {
                    (Some(a), Some(b)) if a + b > 0.0 => Some(a + b),
                    _ => None,
                }
            };
            let flood_time = (hull_index.is_some() && inflow > 0.0 && flooding < 1.0).then(|| {
                let c = hull_index.unwrap_or(0);
                (row.capacity[c] - row.flooded[c]).max(0.0) / inflow
            });
            LocationView {
                location: place,
                hull_index,
                damage,
                level: DamageLevel::of(damage),
                flooding,
                flood_level: FloodLevel::of(flooding, inflow > 0.0),
                leaking: inflow > 0.0,
                destroyed,
                accessible,
                repair_time,
                flood_time,
                team: at == Some(place),
            }
        })
        .collect();
    let equipment = row
        .equipment
        .iter()
        .enumerate()
        .map(|(k, e)| {
            let share = item_share(row, k);
            let health = 1.0 - share;
            let destroyed = row.item_destroyed[k];
            let (local, team) = env.power(row, e.location, at == Some(e.location));
            let p = if share <= LOCAL_LIMIT {
                local.max(team)
            } else {
                team
            };
            EquipmentView {
                slot: e.slot,
                name: e.name.clone(),
                name_string: e.name_string(),
                location: e.location,
                health,
                status: SystemStatus::of(health, destroyed),
                system: e.system,
                repair_time: (!destroyed && share > 0.0 && p > 0.0).then(|| {
                    share * f64::from(e.recovery.max(1)) * REPAIR_UNIT * env.slow * env.equipment
                        / p
                }),
            }
        })
        .collect();
    let inflow = (0..row.flooded.len())
        .filter(|&c| row.flooded[c] < row.capacity[c])
        .map(|c| row.inflow[c] + (row.leak[c] + row.breach[c]) * pf)
        .sum();
    Some(BoatDamageView {
        hull: (1.0 - row.damage / hull.hit_points).clamp(0.0, 1.0),
        integrity: row.integrity(),
        flooding: state.damage.flooding(id),
        crush_depth: state.damage.crush_depth(id),
        locations,
        equipment,
        team_at: at,
        team_order: row.repair.order,
        team_power: if env.silent { 0.0 } else { env.team },
        pumping: row.pumping,
        pump_capacity: pump_capacity(env.keel, state.damage.system_health(id, BoatSystem::Pumps)),
        inflow,
        uncontrolled: row.repair.uncontrolled,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels() {
        assert_eq!(DamageLevel::of(0.0), DamageLevel::Normal);
        assert_eq!(DamageLevel::of(0.2).tint(), 1);
        assert_eq!(DamageLevel::of(0.6).string(), 554);
        assert_eq!(DamageLevel::of(0.9).tint(), 3);
        assert_eq!(FloodLevel::of(0.0, true), FloodLevel::Leaking);
        assert_eq!(FloodLevel::of(0.0, false), FloodLevel::None);
        assert_eq!(FloodLevel::of(0.8, false).string(), 574);
        assert_eq!(SystemStatus::of(1.0, false), SystemStatus::Functional);
        assert_eq!(SystemStatus::of(0.2, false), SystemStatus::NotWorking);
        assert_eq!(SystemStatus::of(0.0, true).string(), 559);
    }

    #[test]
    fn pumps_lose_output_with_depth() {
        assert!((pump_capacity(0.0, 1.0) - PUMP_RATE).abs() < 1e-12);
        assert!((pump_capacity(PUMP_HALF_DEPTH, 1.0) - PUMP_RATE / 2.0).abs() < 1e-12);
        assert!(pump_capacity(200.0, 1.0) < pump_capacity(100.0, 1.0));
        assert!((pressure_factor(200.0) - 2.0).abs() < 1e-12);
    }
}
