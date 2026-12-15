//! The player's gun orders ([`GunAction`]) before the game resolves them against the gun
//! stations and contacts (`opensh::guns_ui::command`); what the game knows of a gun that
//! fired ([`GunReport`]).

use opensh_sim::guns::{
    AimPoint, AirPriority, AmmoKind, DECK_ENGAGE_RANGES, FLAK_ENGAGE_RANGES, FireMode, GunLay,
    GunStation,
};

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

/// The gun station of a gun menu's entry or command (lower case, `_` as ` `): `dguns …`
/// the deck gun, `aaguns …` the flak.
pub fn station_of_entry(n: &str) -> Option<GunStation> {
    if n.starts_with("dguns") {
        Some(GunStation::Deck)
    } else if n.starts_with("aaguns") {
        Some(GunStation::Flak)
    } else {
        None
    }
}

/// The range, aim and air-target orders of the watch officer's gun menus (stock layout
/// names, lower case: `dguns short range`, `dguns aim hull`, `aaguns aim fighters`,
/// `aaguns closing targets`, ...; also the data's command names, `dguns_long_range`). The
/// ranges are the manual's (`opensh_sim::guns::DECK_ENGAGE_RANGES`, `FLAK_ENGAGE_RANGES`);
/// "engage all aircrafts" and "any targets" are both [`AirPriority::Any`] (*our reading*:
/// the manual describes them alike).
pub fn crew_order(n: &str) -> Option<GunAction> {
    let n = n.replace('_', " ");
    let station = station_of_entry(&n)?;
    let rest = n.split_once(' ').map_or("", |(_, r)| r).trim();
    let ranges = match station {
        GunStation::Deck => DECK_ENGAGE_RANGES,
        GunStation::Flak => FLAK_ENGAGE_RANGES,
    };
    Some(match rest {
        "short range" => GunAction::Engage(station, Some(ranges[0])),
        "medium range" => GunAction::Engage(station, Some(ranges[1])),
        "long range" => GunAction::Engage(station, Some(ranges[2])),
        "aim hull" => GunAction::Aim(station, AimPoint::Hull),
        "aim cmd deck" | "aim command deck" => GunAction::Aim(station, AimPoint::CommandDeck),
        "aim weapons" => GunAction::Aim(station, AimPoint::Weapons),
        "aim waterline" => GunAction::Aim(station, AimPoint::Waterline),
        "aim fighters" => GunAction::AirTargets(AirPriority::Fighters),
        "aim bombers" => GunAction::AirTargets(AirPriority::Bombers),
        "aim any" | "any targets" | "engage all aircrafts" | "engage all aircraft" => {
            GunAction::AirTargets(AirPriority::Any)
        }
        "closing targets" => GunAction::AirTargets(AirPriority::Closing),
        _ => return None,
    })
}
