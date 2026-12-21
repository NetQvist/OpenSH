//! Damage control on a boat (design: `documentation/simulation/damage.md`, "Damage control";
//! the damage page's data: `notes/content/rules/damage-page.md`).
//!
//! Each tick, per location (the eight pressure-hull compartments, the bridge and the two
//! gun positions): the compartment's own crew repairs at a pace proportional to its bar
//! (`Crew::bar`, the crew page's; unmanned: nothing), the damage-control team adds its own
//! bar where the player sent it (without an order it stays idle; with the extra
//! `auto_repair_team` it goes where it is needed most). The men of a place do
//! all its work at once, each job at the place's full pace: leaks, the water standing in
//! the room, the
//! structure and its hole, every damaged item. Every repair follows one basic pace
//! ([`base_time`]), slowed by the realism switch "Realistic repair
//! time"; the packs' patch settings file factor stretches equipment repairs only. A place
//! needs [`MIN_MEN`] living men ([`MIN_MEN_DIESEL`] in the diesel room).
//! Destroyed equipment, items at whole damage, rooms 99 % damaged or flooded, destroyed
//! compartments and the hull's integrity are not repaired at sea (they wait for port);
//! nothing is repaired or cleared while rigged for silent running (spec 4.5 (A)), nor outside
//! the pressure hull while submerged. Repairs run on game time (the tick), so time
//! compression speeds them up in real time. The crew clears flood water from its room at the
//! repair pace ([`FLOOD_CLEAR_PACE`]); the pumps move ballast and trim water only.

use super::{
    BoatSystem, LEAK_REPAIR_TIME, LEAK_STOPPED, LOCAL_REPAIR, PUMP_RATE, Row, ZONE_HP_SCALE,
    equipment,
};
use crate::crew::{Compartment, System};
use crate::event::{SimEvent, SimEventKind};
use crate::state::{SimState, UnitId};
use crate::time::DT;

mod env;
mod view;
mod work;

use env::*;
pub use view::*;
pub use work::*;

/// The basic repair pace: seconds a full bar needs per whole item of damage (damage share
/// 1), "Realistic repair time" off: 0.4 of the bar per minute (*reference*; 0.2 with
/// realistic repair, [`REALISTIC_REPAIR`]), the same at every damage level (~15 s at 10 %,
/// ~45 s at 30 %, ~1¾ min at 70 %). Every repair (equipment, structure, water) runs at this
/// pace; see [`base_time`].
pub const BASE_PACE: f64 = 150.0;
/// Seconds a full bar needs to clear a wholly flooded room (the crew clears flood
/// water linearly in the room's share, at the basic repair pace [`BASE_PACE`]: a tenth-
/// flooded room about 15 s); the clock follows the men in the room.
pub const FLOOD_CLEAR_PACE: f64 = BASE_PACE;
/// The work is done in steps of one second's worth, taken once a whole second of game time
/// has gathered, the rest dropped (twoteam/damage_control_spec_two_team.md 5.1 (A)): every
/// this many ticks. Our tick divides the second, so nothing is dropped.
pub const WORK_STEP_TICKS: u64 = crate::time::TICKS_PER_SECOND as u64;

/// Repair times are this many times longer with the realism switch "Realistic repair
/// time" (the observer, 2026-12-12: it halves the speed; off on Easy, on in the Normal, Hard
/// and Realistic presets). Stock default of `tuning::Tuning::realistic_repair_factor`.
pub const REALISTIC_REPAIR: f64 = 2.0;

/// Fewest men not dead at a place (its own and the team's where the team works) for any
/// repair or bailing there: twoteam/damage_control_spec_two_team.md 4.2 (A). Wounded men count
/// toward it (spec 4.2, A?) though they add nothing to the crew bar.
pub const MIN_MEN: u32 = 2;
/// [`MIN_MEN`] in the diesel room (spec 4.2 (A)).
pub const MIN_MEN_DIESEL: u32 = 4;

/// The fewest men a place needs to work ([`MIN_MEN`], [`MIN_MEN_DIESEL`]).
pub fn min_men(at: Compartment) -> u32 {
    if at == Compartment::DieselEngines {
        MIN_MEN_DIESEL
    } else {
        MIN_MEN
    }
}

/// Seconds a full bar needs to repair damage share `d` (0..1) to nothing at the basic
/// pace, without the modifiers: [`BASE_PACE`] × `d` (a whole in 2½ minutes, a tenth in 15 s;
/// no slower last stretch, twoteam/damage_control_spec_two_team.md 5.1 (A)).
pub fn base_time(d: f64) -> f64 {
    BASE_PACE * d.clamp(0.0, 1.0)
}

/// The damage share left when [`base_time`] seconds of work `b` remain (its inverse).
pub fn base_share(b: f64) -> f64 {
    (b.max(0.0) / BASE_PACE).min(1.0)
}

/// Speed of the work at a location: the place's bar plus the team's bar where it works,
/// each capped at full, so a place works at most twice the full pace
/// (twoteam/damage_control_spec_two_team.md 4.3 (A), twoteam/behaviour_spec_two_team.md 6.3
/// (A)); 1 = a full bar, 0 = nobody works.
pub fn work_speed(crew: f64, team: Option<f64>) -> f64 {
    crew.clamp(0.0, 1.0) + team.map_or(0.0, |t| t.clamp(0.0, 1.0))
}

/// A repair estimate as the damage page shows it: rounded up to whole `step`s (the packs:
/// one hour, so even a short job reads one hour), else as is.
pub fn shown_estimate(seconds: f64, step: Option<f64>) -> f64 {
    match step.filter(|s| *s > 0.0) {
        Some(s) => ((seconds / s).ceil().max(1.0)) * s,
        None => seconds,
    }
}

/// The "Light" level's top and the share beyond which the team goes to a place first
/// (*guess*; the layout's name "clock damage till 30 %" is only a name: the room clock ends at
/// the room's `Critic Flotation`, twoteam/damage_control_spec_two_team.md 5.7 (A)).
pub const LOCAL_LIMIT: f64 = 0.3;
/// Health at or below which an item does not work (status "Not Working"). *Guess.*
pub const NOT_WORKING: f64 = 0.3;
/// Flooding share from which a compartment cannot be worked in and its water is never
/// cleared at sea: 99 % (twoteam/damage_control_spec_two_team.md 4.1, 5.5 (A)).
pub const INACCESSIBLE_FLOODING: f64 = 0.99;
/// Structure damage share from which a compartment's men work at nothing and it is not
/// repaired at sea: 99 % (twoteam/damage_control_spec_two_team.md 4.1, 5.4 (A)).
pub const WRECKED_ROOM: f64 = 0.99;
/// Keel depth below which the ballast pumps put nothing overboard (m): about 180 m,
/// twoteam/behaviour_spec_two_team.md 6.16 (A). No value is in any set's data (`Basic.cfg`
/// names the pump slot only). The pumps move ballast and trim water only, never flood water.
pub const PUMP_LIMIT_DEPTH: f64 = 180.0;

/// Ballast pump output at a keel depth for pumps at `health` (m³/s; shown on the damage
/// page): [`PUMP_RATE`] near the surface, falling in a straight line to nothing at
/// [`PUMP_LIMIT_DEPTH`], times the pumps' health (twoteam/diving_spec_two_team.md 2.6 (A)).
pub fn pump_capacity(keel: f64, health: f64) -> f64 {
    PUMP_RATE * health.clamp(0.0, 1.0) * (1.0 - keel.max(0.0) / PUMP_LIMIT_DEPTH).max(0.0)
}

/// The health the bilge pumps work at: the pumps' own health, none while the boat has no
/// electric power for them (a flat battery with no diesel running; the pumps are electric,
/// *guess*). No power draw or rule is in any set's data: only gated, not drained.
pub(crate) fn pump_health(state: &SimState, id: UnitId) -> f64 {
    if state.physics.battery(id) <= 0.0 && !state.physics.diesels_running(id) {
        return 0.0;
    }
    state.damage.system_health(id, BoatSystem::Pumps)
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
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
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
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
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

/// Each crew station's damage share 0..1 by compartment id, for the crew's fatigue
/// (`crew::model::FATIGUE_DAMAGE_LIMIT`): a pressure-hull room's structure, the tower's,
/// deck casing's or flak's zone; 0 for the damage-control team, which has no room of its
/// own, and for a place the boat lacks (*ours*: the structure stands for the station's
/// damage).
pub fn station_damage(state: &SimState, unit: UnitId) -> [f64; crate::crew::COMPARTMENTS] {
    let mut out = [0.0; crate::crew::COMPARTMENTS];
    let Some(row) = state.damage.rows.get(unit.index()) else {
        return out;
    };
    for c in Compartment::ALL {
        out[c.id()] = match equipment::hull_index(c) {
            Some(h) if h < row.zone_damage.len() && row.present(h) => structure_share(row, h),
            Some(_) => 0.0,
            None => equipment::outer_index(c).map_or(0.0, |o| row.outer_share(o)),
        };
    }
    out
}

/// The damage-control state of a boat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct RepairState {
    /// The player's order (`None`: the team stays idle; with the extra `auto_repair_team`
    /// it goes where it is needed most).
    pub order: Option<Compartment>,
    /// Where the team works now.
    pub at: Option<Compartment>,
    /// Flooding the crew cannot stop exceeds what the crew clears (reported once).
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
    /// Seconds until its leaks are sealed and its own damage (`structure`) is down to
    /// nothing at the current work rate (the compartment's info text; `None`: nothing to do
    /// there, or no progress; twoteam/damage_control_spec_two_team.md 5.7 (A)).
    pub repair_time: Option<f64>,
    /// `repair_time` as the page shows it: rounded up to whole
    /// `tuning::Tuning::repair_estimate_step`s (the packs: hours), else the same.
    pub estimate: Option<f64>,
    /// The room's repair clock on the page: seconds until its damage is down to the room's
    /// `Critic Flotation` (its leak stops) at the current work rate; `None` below that,
    /// outside the pressure hull, destroyed or without progress (the layout's "clock damage
    /// till 30 %" is only a name; spec 5.7 (A)).
    pub clock: Option<f64>,
    /// Seconds until it is full of water at the current inflow (`None`: not flooding).
    pub flood_time: Option<f64>,
    /// The page's "Flooding Recovery" time: seconds for its crew to clear the water in it
    /// at the current work speed ([`FLOOD_CLEAR_PACE`]; `None`: dry or nobody can work).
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
    /// The pumps run.
    pub pumping: bool,
    /// Ballast pump output now (m³/s).
    pub pump_capacity: f64,
    /// Water coming in now, all compartments (m³/s).
    pub inflow: f64,
    /// Flooding the crew cannot stop exceeds what the crew clears.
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
    /// The compartments' crew bar (`Crew::bar`; 1 without a crew model).
    strength: [f64; crate::crew::COMPARTMENTS],
    /// Men not dead in each compartment, and in the team (`None` without a crew model:
    /// enough everywhere; [`MIN_MEN`]).
    men: Option<([u32; crate::crew::COMPARTMENTS], u32)>,
    /// The team's bar (`Crew::bar` of the damage-control team; 0 without a crew model).
    team_strength: f64,
    /// The team goes to the most urgent place without an order (the extra
    /// `auto_repair_team`).
    auto_team: bool,
    /// Repair times × this ("Realistic repair time").
    slow: f64,
    /// Equipment repair times × this (`tuning::Tuning::equipment_repair_factor`).
    equipment: f64,
    /// The page's estimates rounded up to this (`tuning::Tuning::repair_estimate_step`).
    estimate_step: Option<f64>,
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

    /// The observer's table (2026-12-12): ~15 s at 10 %, ~45 s at 30 %, ~1¾ min at 70 %
    /// at a full crew bar, stock, realistic repair off; the same pace to the end
    /// (twoteam/damage_control_spec_two_team.md 5.1 (A): a whole in 2½ min).
    #[test]
    fn the_basic_pace_hits_the_owners_table() {
        for (d, t) in [(0.1, 15.0), (0.3, 45.0), (0.7, 105.0), (0.95, 142.5)] {
            assert!((base_time(d) - t).abs() < 1e-9, "{d}: {}", base_time(d));
        }
        assert!((base_time(1.0) - 150.0).abs() < 1e-9);
        for d in [0.0, 0.1, 0.7, 0.8, 1.0] {
            assert!((base_share(base_time(d)) - d).abs() < 1e-12);
        }
        assert_eq!(base_time(0.0), 0.0);
        // Realistic repair halves the speed: the packs' table, realistic off and on.
        for (d, off) in [(0.1, 15.0), (0.3, 45.0), (0.7, 105.0), (0.95, 142.5)] {
            let pack = base_time(d) * 60.0;
            assert!((pack - off * 60.0).abs() < 1e-6);
            assert!((pack * REALISTIC_REPAIR - off * 120.0).abs() < 1e-6);
        }
    }

    /// 0.4 of the bar per minute, 0.2 with realistic repair (*reference*).
    #[test]
    fn the_pace_is_two_fifths_of_the_bar_a_minute() {
        for bar in [1.0, 0.75, 0.5] {
            let per_minute = |slow: f64| 60.0 * work_speed(bar, None) / (BASE_PACE * slow);
            assert!((per_minute(1.0) - 0.4 * bar).abs() < 1e-12);
            assert!((per_minute(REALISTIC_REPAIR) - 0.2 * bar).abs() < 1e-12);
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
        // Each bar capped at full: at most twice the full pace.
        assert_eq!(work_speed(1.6, Some(1.4)), 2.0);
    }

    /// Two men at a place, four in the diesel room (twoteam/damage_control_spec_two_team.md
    /// 4.2 (A)).
    #[test]
    fn a_place_needs_its_least_men() {
        assert_eq!(min_men(Compartment::CommandRoom), 2);
        assert_eq!(min_men(Compartment::DieselEngines), 4);
        assert_eq!(min_men(Compartment::Bridge), 2);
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
        assert_eq!(PUMP_LIMIT_DEPTH, 180.0);
        assert_eq!(pump_capacity(190.0, 1.0), 0.0);
        assert!((pump_capacity(0.0, 1.0) - PUMP_RATE).abs() < 1e-12);
        assert!((pump_capacity(90.0, 1.0) - PUMP_RATE / 2.0).abs() < 1e-12);
        assert!((pump_capacity(90.0, 0.5) - PUMP_RATE / 4.0).abs() < 1e-12);
        assert!(pump_capacity(200.0, 1.0) < pump_capacity(100.0, 1.0));
        assert_eq!(pump_capacity(PUMP_LIMIT_DEPTH, 1.0), 0.0);
    }
}
