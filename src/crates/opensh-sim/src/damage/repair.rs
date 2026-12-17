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

mod env;
mod view;
mod work;

use env::*;
pub use view::*;
pub use work::*;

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

/// The health the bilge pumps work at: the pumps' own health, none while the boat has no
/// electric power for them (a flat battery with no diesel running; the pumps are electric).
/// No power draw or rule is in any set's data (open value): only gated, not drained.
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
