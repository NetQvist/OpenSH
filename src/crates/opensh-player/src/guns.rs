//! The player's gun orders ([`GunAction`]) before the game resolves them against the gun
//! stations and contacts (`opensh::guns_ui::command`); what the game knows of a gun that
//! fired ([`GunReport`]).

use opensh_sim::guns::{AimPoint, AirPriority, AmmoKind, FireMode, GunLay, GunStation};

/// A gun order before it is resolved against the stations and contacts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GunAction {
    /// Man the station (`Some(true)`), send its crew below (`Some(false)`), or toggle.
    Man(GunStation, Option<bool>),
    /// Fire at will or hold fire.
    Mode(GunStation, FireMode),
    /// Toggle between fire at will and hold fire.
    ToggleMode(GunStation),
    /// Use this ammunition.
    Ammo(GunStation, AmmoKind),
    /// Cycle through the ammunition the station has.
    NextAmmo(GunStation),
    /// Lay the guns at this range (m, the page's range dial), or back to the crew's own
    /// estimate.
    Range(GunStation, Option<f64>),
    /// Engage the TDC's locked contact (else the contact nearest the view bearing).
    Target(GunStation),
    /// Clear the ordered target.
    ClearTarget(GunStation),
    /// Fire at will only within this range (m; the watch officer's "short / medium / long
    /// range"), or the crew's own open-fire range.
    Engage(GunStation, Option<f64>),
    /// Where the deck gun's crew aims (the watch officer's "aim for ...").
    Aim(GunStation, AimPoint),
    /// Which aircraft the flak takes first (the watch officer's flak orders).
    AirTargets(AirPriority),
    /// The player lays a mount of the station himself (`opensh::gun_hand`), or gives it back
    /// to the crew (`None`).
    Lay(GunStation, Option<GunLay>),
    /// The player pulls the trigger of the mount he lays (the data's `Fire_gun`).
    Fire(GunStation),
}

impl GunAction {
    /// The station the order is for.
    pub fn station(self) -> GunStation {
        match self {
            Self::Man(s, _)
            | Self::Mode(s, _)
            | Self::ToggleMode(s)
            | Self::Ammo(s, _)
            | Self::NextAmmo(s)
            | Self::Range(s, _)
            | Self::Target(s)
            | Self::ClearTarget(s)
            | Self::Engage(s, _)
            | Self::Aim(s, _)
            | Self::Lay(s, _)
            | Self::Fire(s) => s,
            Self::AirTargets(_) => GunStation::Flak,
        }
    }
}

/// What the game knows of a gun that fired (the game's combat view collects them per
/// publish; the sound picks its report by them, `opensh_gamesound::sound_map::report_sound`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GunReport {
    /// The gun's muzzle effect (`opensh_sim::guns::GunParams::muzzle_effect`, *data*).
    pub effect: Option<String>,
    /// Bore, metres.
    pub calibre: f32,
}
