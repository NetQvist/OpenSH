//! Damage control on a boat (design: `documentation/simulation/damage.md`, "Damage control";
//! manual: `notes/manual/crew-and-damage.md`; the damage page's data:
//! `notes/content/rules/damage-page.md`).
//!
//! Each tick, per location (the eight pressure-hull compartments, the bridge and the two
//! gun positions): the compartment's own crew repairs at a pace proportional to its
//! strength (`Crew::strength`; unmanned: nothing), the damage-control team adds to it where
//! the player sent it or, without an order, where it is needed most. Leaks are sealed
//! first, then the compartment's structure, then its equipment (most damaged first). Every
//! repair follows one basic pace ([`base_time`], the observer, 2026-12-12), slowed by the
//! realism switch "Realistic repair time"; the packs' patch settings file factor stretches equipment
//! repairs only. Destroyed equipment (`Destructible` zones at zero health), destroyed
//! compartments and the hull's integrity are not repaired at sea (they wait for port);
//! nothing is repaired while rigged for silent running, nor outside the pressure hull while
//! submerged. Repairs run on game time (the tick), so time compression speeds them up in
//! real time. The bilge pumps fight the water; their output falls with depth, while the sea
//! comes in faster the deeper the boat is.

use super::{
    BoatSystem, LEAK_REPAIR_TIME, LEAK_STOPPED, LOCAL_REPAIR, PUMP_RATE, Row, ZONE_HP_SCALE,
    equipment,
};
use crate::crew::{Compartment, System};
use crate::event::{SimEvent, SimEventKind};
use crate::state::{SimState, UnitId};
use crate::time::DT;

/// The basic repair pace (the observer, 2026-12-12): seconds a full fresh compartment crew
/// needs per whole item of damage (damage share 1) up to [`HEAVY_DAMAGE`], stock data,
/// "Realistic repair time" off. Every repair (equipment and compartment structure) runs
/// at this pace; see [`base_time`].
pub const BASE_PACE: f64 = 150.0;
/// Damage share beyond which the work is slower: [`HEAVY_PACE`] seconds per whole item.
pub const HEAVY_DAMAGE: f64 = 0.7;
/// Seconds per whole item of the damage beyond [`HEAVY_DAMAGE`] (the observer's 2½ min at
/// 95 %: 105 s + 0.25 × 180 s = 150 s).
pub const HEAVY_PACE: f64 = 180.0;
/// Water one fresh, full crew clears from its own room per second at work speed 1 (m³/s;
/// *ours*: no data value and the observer's times give no volumes; a tenth-flooded room
/// reads about two minutes).
pub const RECOVERY_RATE: f64 = 0.03;

/// Repair times are this many times longer with the realism switch "Realistic repair
/// time" (the observer, 2026-12-12: it halves the speed; off on Easy, on in the Normal, Hard
/// and Realistic presets). Stock default of `tuning::Tuning::realistic_repair_factor`.
pub const REALISTIC_REPAIR: f64 = 2.0;
/// Extra pace of the damage-control team where it works, on top of the compartment's crew:
/// a full fresh team adds this many full compartment crews (`Crew::strength` of the team
/// × this). *Guess* (the observer, 2026-12-12: sending the team speeds a repair up on top of
/// the crew; how much is not known; the stock team starts empty).
pub const TEAM_BONUS: f64 = 1.0;

/// Seconds a full fresh compartment crew needs to repair damage share `d` (0..1) to whole
/// at the basic pace, without the modifiers: 150 s × d + 30 s × max(0, d − 0.7). Fitted to
/// the observer's times (2026-12-12; stock, realistic repair off): ~15 s at 10 %, ~45 s at
/// 30 %, ~1¾ min at 70 %, ~2½ min at 95 % (all four exact). Whole (d = 1): 159 s.
pub fn base_time(d: f64) -> f64 {
    let d = d.clamp(0.0, 1.0);
    BASE_PACE * d + (HEAVY_PACE - BASE_PACE) * (d - HEAVY_DAMAGE).max(0.0)
}

/// Seconds per whole item of damage at damage share `d` (the slope of [`base_time`]).
pub fn pace_at(d: f64) -> f64 {
    if d > HEAVY_DAMAGE {
        HEAVY_PACE
    } else {
        BASE_PACE
    }
}

/// Speed of the work at a location: the compartment crew's strength plus the team's bonus
/// when it works there (1 = a full fresh compartment crew; 0 = nobody works).
pub fn work_speed(crew: f64, team: Option<f64>) -> f64 {
    crew.max(0.0) + team.map_or(0.0, |t| TEAM_BONUS * t.max(0.0))
}

/// A repair estimate as the damage page shows it: rounded up to whole `step`s (the packs:
/// one hour, so even a short job reads one hour), else as is.
pub fn shown_estimate(seconds: f64, step: Option<f64>) -> f64 {
    match step.filter(|s| *s > 0.0) {
        Some(s) => ((seconds / s).ceil().max(1.0)) * s,
        None => seconds,
    }
}

/// Damage share the page's compartment clock counts down to (*data*: "clock damage till
/// 30 %", `notes/content/rules/damage-page.md`); also the "Light" level's top and the share
/// beyond which the team goes to a place first.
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

/// Keel depth below which the bilge pumps put nothing overboard (m): a flooded boat must
/// come shallower to recover (the observer, 2026-12-13: the pumps have a depth limit). No
/// value is in any set's data (searched 2026-12-13: `Basic.cfg` names the pump slot only);
/// *estimate*: twice the 105 m head the history's main pump is rated against
/// (`notes/history/submarine-hydrodynamics.md`).
pub const PUMP_LIMIT_DEPTH: f64 = 210.0;

/// Bilge pump output at a keel depth for pumps at `health` (m³/s): falling with the head
/// ([`PUMP_HALF_DEPTH`]), none below [`PUMP_LIMIT_DEPTH`].
pub fn pump_capacity(keel: f64, health: f64) -> f64 {
    if keel >= PUMP_LIMIT_DEPTH {
        return 0.0;
    }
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
    /// Shown damage share 0..1: the larger of its structure (a compartment's, or the
    /// tower's, casing's or flak's zone) and the mean of its equipment.
    pub damage: f64,
    /// Its structure's damage share 0..1 (0 for a place without structure of its own).
    pub structure: f64,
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
    /// Seconds until its leaks are sealed and its shown damage (`damage`) is down to 30 %
    /// at the current work rate (the page data's "clock damage till 30 %"; `None`: nothing
    /// to do there, or no progress).
    pub repair_time: Option<f64>,
    /// `repair_time` as the page shows it: rounded up to whole
    /// `tuning::Tuning::repair_estimate_step`s (the packs: hours), else the same.
    pub estimate: Option<f64>,
    /// Seconds until it is full of water at the current inflow (`None`: not flooding).
    pub flood_time: Option<f64>,
    /// The page's "Flooding Recovery" time: seconds for its crew to clear the water in it
    /// at the current work speed ([`RECOVERY_RATE`]; `None`: dry or nobody can work).
    pub recovery_time: Option<f64>,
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
    /// The page's repair estimates are rounded up to this many seconds (`None`: shown as
    /// they are; the packs: 3600).
    pub estimate_step: Option<f64>,
}

/// Repair conditions of a boat this tick.
struct Env {
    silent: bool,
    submerged: bool,
    keel: f64,
    /// The team's efficiency (`crew::efficiency(Repair)`): where it can go, leak sealing.
    team: f64,
    /// The compartments' efficiency factors (leak sealing).
    local: [f64; crate::crew::COMPARTMENTS],
    /// The compartments' crew strength (`Crew::strength`; 1 without a crew model).
    strength: [f64; crate::crew::COMPARTMENTS],
    /// The team's strength (`Crew::strength` of the damage-control team; 0 without a crew
    /// model).
    team_strength: f64,
    /// Repair times × this ("Realistic repair time").
    slow: f64,
    /// Equipment repair times × this (`tuning::Tuning::equipment_repair_factor`).
    equipment: f64,
    /// The page's estimates rounded up to this (`tuning::Tuning::repair_estimate_step`).
    estimate_step: Option<f64>,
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
        let mut strength = [1.0; crate::crew::COMPARTMENTS];
        let mut team_strength = 0.0;
        if let Some(c) = crew {
            for k in Compartment::ALL {
                local[k.id()] = c.factor(k);
                if c.layout.has(k) {
                    // Only men at the place repair it (manual: "crew present at a location
                    // repair any minor damage there"; observed: the deck casing nobody
                    // stood on stayed damaged for minutes, `notes/observed/crew/repair.md`):
                    // the bridge officer's share in the deck stations, which leads their
                    // guns, repairs nothing.
                    let present = c
                        .members
                        .iter()
                        .any(|m| m.compartment == Some(k) && m.alive());
                    strength[k.id()] = if present { c.strength(k) } else { 0.0 };
                }
            }
            team_strength = c.strength(Compartment::DamageControl);
        }
        Self {
            silent,
            submerged,
            keel,
            team: crate::crew::efficiency(state, id, System::Repair).max(0.0),
            local,
            strength,
            team_strength,
            slow: if state.realism.realistic_repair_time {
                state.tuning.realistic_repair_factor.max(f64::MIN_POSITIVE)
            } else {
                1.0
            },
            equipment: state.tuning.equipment_repair_factor.max(f64::MIN_POSITIVE),
            estimate_step: state.tuning.repair_estimate_step,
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

    /// Leak-sealing rates at a location: (local crew, team if it is there).
    fn power(&self, row: &Row, at: Compartment, team_here: bool) -> (f64, f64) {
        if !self.accessible(row, at) {
            return (0.0, 0.0);
        }
        (
            LOCAL_REPAIR * self.local[at.id()],
            if team_here { self.team } else { 0.0 },
        )
    }

    /// Repair speed at a location ([`work_speed`]; 0 where nobody can work).
    fn speed(&self, row: &Row, at: Compartment, team_here: bool) -> f64 {
        if !self.accessible(row, at) {
            return 0.0;
        }
        let team = (team_here && self.team > 0.0).then_some(self.team_strength);
        work_speed(self.strength[at.id()], team)
    }

    /// Seconds per whole item of damage at share `d` for structure (`equipment` false) or
    /// equipment, before the crew's speed.
    fn pace(&self, d: f64, equipment: bool) -> f64 {
        pace_at(d) * self.slow * if equipment { self.equipment } else { 1.0 }
    }

    /// Seconds to repair from share `from` to `to` at `speed` (`None`: no progress).
    fn time(&self, from: f64, to: f64, equipment: bool, speed: f64) -> Option<f64> {
        (speed > 0.0).then(|| {
            (base_time(from) - base_time(to.min(from))).max(0.0)
                * self.slow
                * if equipment { self.equipment } else { 1.0 }
                / speed
        })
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

/// Structure damage share of a location: a hull compartment's (not destroyed) or an outer
/// zone's (tower, casing, flak); 0 without structure of its own.
fn place_structure(row: &Row, at: Compartment) -> f64 {
    match equipment::hull_index(at) {
        Some(c) if c < row.zone_damage.len() && !row.destroyed[c] => structure_share(row, c),
        Some(_) => 0.0,
        None => equipment::outer_index(at).map_or(0.0, |o| row.outer_share(o)),
    }
}

/// Locations of a boat row: the hull compartments the boat has, the zones outside it she
/// has (tower, casing, flak) and its equipment's locations.
fn locations(row: &Row) -> Vec<Compartment> {
    let mut v: Vec<Compartment> = (0..row.zone_damage.len())
        .filter(|&c| row.present(c))
        .filter_map(equipment::location_of_hull)
        .chain(row.outer.iter().flatten().map(|z| z.location))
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
    // A holed compartment letting water in: its structure first (repairs close the hole).
    if let Some(c) = hull
        && row.hole_inflow(c) > 0.0
    {
        return 2.5e6 + row.hole_inflow(c);
    }
    let structure = place_structure(row, at);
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

/// Why men cannot be sent into a hull compartment of the boat (`None`: they can, or it is
/// not a hull compartment): destroyed ("Compartment destroyed!" 416, the quarters' 415) or
/// flooded to [`INACCESSIBLE_FLOODING`] ("Compartment flooded!" 381, the quarters' 380).
/// Shared by the damage-control team's orders and the crew's moves (*our reading* of the
/// data's lines: when they are given is not observed).
pub fn blocked(
    state: &SimState,
    unit: UnitId,
    at: Compartment,
) -> Option<crate::crew::CrewRefusal> {
    use crate::crew::CrewRefusal;
    let row = state.damage.rows.get(unit.index())?;
    row.hull.filter(|h| h.submarine)?;
    let c = equipment::hull_index(at).filter(|&c| c < row.capacity.len() && row.present(c))?;
    let quarters = at.is_quarters();
    if row.destroyed[c] {
        return Some(if quarters {
            CrewRefusal::QuartersDestroyed
        } else {
            CrewRefusal::CompartmentDestroyed
        });
    }
    (row.flooded[c] >= INACCESSIBLE_FLOODING * row.capacity[c]).then_some(if quarters {
        CrewRefusal::QuartersFlooded
    } else {
        CrewRefusal::CompartmentFlooded
    })
}

/// Assigns the damage-control team (`None`: automatic). Refused, in this order, for a
/// location the boat lacks (`NotAccessible`), a destroyed or flooded compartment
/// ([`blocked`]), outside the pressure hull while submerged (`Submerged`: the game's
/// refusal, string 109), nothing to repair there (`NoDamageToRepair`, 41: no damage, or
/// only destroyed items, which wait for port) and without a live man in the team
/// (`NoRepairTeam`: "No repair team available", 504).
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
        if let Some(r) = blocked(state, unit, t) {
            return Err(r);
        }
        if t.is_outside() && Env::of(state, unit).submerged {
            return Err(CrewRefusal::Submerged);
        }
        if urgency(row, t) <= 0.0 {
            return Err(CrewRefusal::NoDamageToRepair);
        }
        if let Some(crew) = state.crew.get(unit)
            && crew
                .members_in(Compartment::DamageControl)
                .iter()
                .all(|&m| !crew.members[usize::from(m)].alive())
        {
            return Err(CrewRefusal::NoRepairTeam);
        }
    }
    state.damage.rows[unit.index()].repair.order = target;
    Ok(())
}

/// One tick of damage control for a live boat: the team's place, leak sealing, repairs,
/// pumping (returns the bilge pump output, m³/s) and their events.
pub(super) fn upkeep(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) -> f64 {
    let pump_health = state.damage.system_health(id, BoatSystem::Pumps);
    let row = &state.damage.rows[id.index()];
    if row.equipment.is_empty() && row.zone_damage.is_empty() {
        return 0.0;
    }
    // Nothing to repair and the team at rest (every intact boat, most of the time): what
    // the full pass below would do, without the crew's factors and the walk over the
    // locations. An order where nothing waits is dropped, the team stays where it is (no
    // place to go), nobody works; the pumps as below.
    if row.repair.at.is_none() && row.nothing_to_repair() {
        let silent = state.sensors.acoustic.silent_running(id) && !state.physics.pumps_anyway(id);
        let keel = super::keel_of(row, &state.bodies[id.index()]);
        let broken = row.broken;
        state.damage.rows[id.index()].repair.order = None;
        if let Some(crew) = state.crew.get_mut(id) {
            crew.set_repairing(false);
        }
        return if silent || broken {
            0.0
        } else {
            pump_capacity(keel, pump_health)
        };
    }
    let env = Env::of(state, id);
    let tick = state.tick;
    let row = &mut state.damage.rows[id.index()];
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
        let team_here = at == Some(place);
        let (local, team) = env.power(row, place, team_here);
        let hull = equipment::hull_index(place);
        // Leaks first.
        if let Some(c) = hull
            && row.leak[c] > 0.0
        {
            if local <= 0.0 && team <= 0.0 {
                continue;
            }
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
        // Then the structure, then the equipment, most damaged first, at the basic pace
        // times the crew's speed (the team on top where it works).
        let speed = env.speed(row, place, team_here);
        if speed <= 0.0 {
            continue;
        }
        let team_helps = team_here && env.team > 0.0 && env.team_strength > 0.0;
        if let Some(c) = hull.filter(|&c| !row.destroyed[c]) {
            let share = structure_share(row, c);
            if share > 0.0 {
                let cap = row.zone(c).hit_points * ZONE_HP_SCALE;
                let step = speed * DT / env.pace(share, false);
                let flooding = row.hole_inflow(c) > 0.0;
                row.zone_damage[c] = (row.zone_damage[c] - step * cap).max(0.0);
                // The hole closes with the structure; below `Critic Flotation` the water
                // stops (`LeakStopped`).
                row.hole[c] = row.hole[c].min(row.zone_damage[c]);
                if flooding && row.hole_inflow(c) <= 0.0 {
                    events.push(SimEvent {
                        tick,
                        kind: SimEventKind::LeakStopped {
                            unit: id,
                            compartment: c as u8,
                        },
                    });
                }
                team_working |= team_helps;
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
        // A zone outside the pressure hull: its own structure first, as a compartment's.
        if let Some(o) = equipment::outer_index(place).filter(|&o| row.outer_damage[o] > 0.0)
            && let Some(z) = row.outer[o]
        {
            let share = row.outer_share(o);
            let cap = z.hit_points * ZONE_HP_SCALE;
            let step = speed * DT / env.pace(share, false);
            row.outer_damage[o] = (row.outer_damage[o] - step * cap).max(0.0);
            team_working |= team_helps;
            if row.outer_damage[o] <= 0.0 {
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::CompartmentRepaired {
                        unit: id,
                        compartment: (super::BOAT_COMPARTMENTS.len() + o) as u8,
                    },
                });
            }
            continue;
        }
        let worst = (0..row.equipment.len())
            .filter(|&k| {
                row.equipment[k].location == place
                    && !row.item_destroyed[k]
                    && row.item_damage[k] > 0.0
            })
            // The most damaged; the first in data order among equals.
            .min_by(|&a, &b| item_share(row, b).total_cmp(&item_share(row, a)));
        if let Some(k) = worst {
            let share = item_share(row, k);
            let cap = row.equipment[k].hit_points * ZONE_HP_SCALE;
            let step = speed * DT / env.pace(share, true);
            row.item_damage[k] = (row.item_damage[k] - step * cap).max(0.0);
            team_working |= team_helps;
            super::report_item(row, id, k, tick, events);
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
        let inflow = row.sea_inflow(c, pf) > 0.0;
        let level = FloodLevel::of(row.fill(c), inflow);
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
            let team_here = at == Some(place);
            let (local, team) = env.power(row, place, team_here);
            let speed = env.speed(row, place, team_here);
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
                    row.fill(c),
                    row.sea_inflow(c, pf),
                    row.leak[c],
                    row.destroyed[c],
                ),
                None => (
                    place_structure(row, place).max(items_share),
                    0.0,
                    0.0,
                    0.0,
                    false,
                ),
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
                let structure = place_structure(row, place);
                let shares: Vec<(f64, bool)> = items
                    .iter()
                    .map(|&k| (item_share(row, k), row.item_destroyed[k]))
                    .collect();
                match (sealing, clock_work(&env, structure, &shares, speed)) {
                    (Some(a), Some(b)) if a + b > 0.0 => Some(a + b),
                    _ => None,
                }
            };
            let flood_time = (hull_index.is_some() && inflow > 0.0 && flooding < 1.0).then(|| {
                let c = hull_index.unwrap_or(0);
                (row.capacity[c] - row.flooded[c]).max(0.0) / inflow
            });
            // The men in the room clear the water at the repairs' work speed (the
            // observer's account: no depth term, the water still coming in not allowed
            // for, realistic repair time doubling it).
            let recovery_time = hull_index.and_then(|c| {
                (row.flooded[c] > 0.0 && speed > 0.0)
                    .then(|| row.flooded[c] / (RECOVERY_RATE * speed) * env.slow)
            });
            LocationView {
                location: place,
                hull_index,
                damage,
                structure: hull_index
                    .map_or_else(|| place_structure(row, place), |c| structure_share(row, c)),
                level: DamageLevel::of(damage),
                flooding,
                flood_level: FloodLevel::of(flooding, inflow > 0.0),
                leaking: inflow > 0.0,
                destroyed,
                accessible,
                repair_time,
                estimate: repair_time.map(|t| shown_estimate(t, env.estimate_step)),
                flood_time,
                recovery_time,
                team: team_here,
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
            let speed = env.speed(row, e.location, at == Some(e.location));
            EquipmentView {
                slot: e.slot,
                name: e.name.clone(),
                name_string: e.name_string(),
                location: e.location,
                health,
                status: SystemStatus::of(health, destroyed),
                system: e.system,
                repair_time: if destroyed || share <= 0.0 {
                    None
                } else {
                    env.time(share, 0.0, true, speed)
                },
            }
        })
        .collect();
    let inflow = (0..row.flooded.len())
        .filter(|&c| row.flooded[c] < row.capacity[c])
        .map(|c| row.sea_inflow(c, pf))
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
        estimate_step: env.estimate_step,
    })
}

/// Work seconds (after the leaks) until a location's shown damage, the larger of its
/// structure share and the mean share of its equipment, is down to [`LOCAL_LIMIT`], the
/// crew working as in [`upkeep`]: the structure to whole first, then the items, most
/// damaged first (`None`: no progress, or destroyed items keep the mean above it).
fn clock_work(env: &Env, structure: f64, items: &[(f64, bool)], speed: f64) -> Option<f64> {
    let n = items.len() as f64;
    let sum: f64 = items.iter().map(|i| i.0).sum();
    let mean_ok = items.is_empty() || sum <= LOCAL_LIMIT * n;
    if structure <= LOCAL_LIMIT && mean_ok {
        return Some(0.0);
    }
    if mean_ok {
        return env.time(structure, LOCAL_LIMIT, false, speed);
    }
    let mut t = env.time(structure, 0.0, false, speed)?;
    let mut excess = sum - LOCAL_LIMIT * n;
    let mut work: Vec<f64> = items
        .iter()
        .filter(|i| !i.1 && i.0 > 0.0)
        .map(|i| i.0)
        .collect();
    work.sort_by(|a, b| b.total_cmp(a));
    for d in work {
        if d >= excess {
            return Some(t + env.time(d, d - excess, true, speed)?);
        }
        t += env.time(d, 0.0, true, speed)?;
        excess -= d;
    }
    None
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

    /// The observer's table (2026-12-12): ~15 s at 10 %, ~45 s at 30 %, ~1¾ min at 70 %,
    /// ~2½ min at 95 % for a full fresh crew, stock, realistic repair off.
    #[test]
    fn the_basic_pace_hits_the_owners_table() {
        for (d, t) in [(0.1, 15.0), (0.3, 45.0), (0.7, 105.0), (0.95, 150.0)] {
            assert!((base_time(d) - t).abs() < 1e-9, "{d}: {}", base_time(d));
        }
        assert!((base_time(1.0) - 159.0).abs() < 1e-9);
        assert_eq!(base_time(0.0), 0.0);
        // Not linear: the last stretch of a wrecked item is slower.
        assert!(pace_at(0.9) > pace_at(0.5));
        // Realistic repair halves the speed: the packs' table, realistic off and on.
        for (d, off) in [(0.1, 15.0), (0.3, 45.0), (0.7, 105.0), (0.95, 150.0)] {
            let pack = base_time(d) * 60.0;
            assert!((pack - off * 60.0).abs() < 1e-6);
            assert!((pack * REALISTIC_REPAIR - off * 120.0).abs() < 1e-6);
        }
    }

    #[test]
    fn the_crew_and_the_team_set_the_speed() {
        assert_eq!(work_speed(1.0, None), 1.0);
        assert_eq!(work_speed(0.0, None), 0.0);
        assert!((1.0 / work_speed(2.0 / 3.0, None) - 1.5).abs() < 1e-12);
        assert!((1.0 / work_speed(1.0 / 3.0, None) - 3.0).abs() < 1e-12);
        assert!(work_speed(1.0, Some(1.0)) > work_speed(1.0, None));
        assert!(work_speed(0.0, Some(1.0)) > 0.0);
    }

    #[test]
    fn pack_estimates_round_up_to_whole_hours() {
        assert_eq!(shown_estimate(1.0, Some(3600.0)), 3600.0);
        assert_eq!(shown_estimate(3600.0, Some(3600.0)), 3600.0);
        assert_eq!(shown_estimate(9000.0, Some(3600.0)), 10_800.0);
        assert_eq!(shown_estimate(75.0, None), 75.0);
    }

    #[test]
    fn pumps_lose_output_with_depth() {
        assert!((pump_capacity(0.0, 1.0) - PUMP_RATE).abs() < 1e-12);
        assert!((pump_capacity(PUMP_HALF_DEPTH, 1.0) - PUMP_RATE / 2.0).abs() < 1e-12);
        assert!(pump_capacity(200.0, 1.0) < pump_capacity(100.0, 1.0));
        assert_eq!(pump_capacity(PUMP_LIMIT_DEPTH, 1.0), 0.0);
        assert!((pressure_factor(200.0) - 2.0).abs() < 1e-12);
    }
}
