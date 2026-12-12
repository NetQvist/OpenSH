//! The player's guns (`documentation/game.md`, "Guns"): gun orders from keys, the HUD's
//! watch-officer orders and scripts become `Command::Guns` (`opensh_sim::guns`), and the
//! gun page's ammunition shows the station's state.
//!
//! A target order takes the TDC's locked contact, else the contact nearest the view
//! bearing; without either the station is left to fire at will at what it sees.

use opensh_sim::guns::{AmmoKind, FireMode, GunCommand, GunStation, StationView};
use opensh_sim::{Command, Snapshot, UnitId};

/// A gun order before it is resolved against the stations and contacts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    /// Engage the TDC's locked contact (else the contact nearest the view bearing).
    Target(GunStation),
    /// Clear the ordered target.
    ClearTarget(GunStation),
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
            | Self::Target(s)
            | Self::ClearTarget(s) => s,
        }
    }
}

/// Parses a station name (`deck`, `flak`).
pub fn parse_station(s: &str) -> Option<GunStation> {
    match s.to_ascii_lowercase().as_str() {
        "deck" | "deck-gun" | "gun" => Some(GunStation::Deck),
        "flak" | "aa" | "flak-gun" => Some(GunStation::Flak),
        _ => None,
    }
}

/// Parses an ammunition name (`ap`, `he`, `aa`, `ss`/`star`).
pub fn parse_ammo(s: &str) -> Option<AmmoKind> {
    match s.to_ascii_lowercase().as_str() {
        "ap" => Some(AmmoKind::ArmourPiercing),
        "he" => Some(AmmoKind::HighExplosive),
        "aa" => Some(AmmoKind::AntiAircraft),
        "ss" | "star" => Some(AmmoKind::Star),
        _ => None,
    }
}

/// The short name of an ammunition kind (the gun page's labels, strings 671–674).
pub fn ammo_name(kind: AmmoKind) -> &'static str {
    match kind {
        AmmoKind::ArmourPiercing => "AP",
        AmmoKind::HighExplosive => "HE",
        AmmoKind::AntiAircraft => "AA",
        AmmoKind::Star => "SS",
    }
}

/// The contact to engage: the TDC's lock, else the contact within 15° of `view_bearing`
/// nearest it (compass radians).
pub fn pick_target(snap: &Snapshot, view_bearing: f64) -> Option<UnitId> {
    let p = snap.player.as_ref()?;
    if let Some(t) = p.tdc.as_ref().and_then(|t| t.tdc.lock) {
        return Some(t);
    }
    let off = |b: f64| {
        let d = (b - view_bearing).rem_euclid(std::f64::consts::TAU);
        d.min(std::f64::consts::TAU - d)
    };
    snap.contacts
        .iter()
        .filter(|c| off(c.bearing) < 15f64.to_radians())
        .min_by(|a, b| off(a.bearing).total_cmp(&off(b.bearing)))
        .map(|c| c.target)
}

/// The simulation command of a gun order (`None` when the boat has no such station or
/// nothing would change).
pub fn command(
    action: GunAction,
    stations: &[StationView],
    snap: &Snapshot,
    view_bearing: f64,
) -> Option<Command> {
    let station = action.station();
    let view = stations.iter().find(|v| v.station == station);
    let cmd = match action {
        GunAction::Man(s, set) => GunCommand::Man {
            station: s,
            manned: set.unwrap_or_else(|| !view.is_some_and(|v| v.manned)),
        },
        GunAction::Mode(s, mode) => GunCommand::Mode { station: s, mode },
        GunAction::ToggleMode(s) => GunCommand::Mode {
            station: s,
            mode: match view.map_or(FireMode::Hold, |v| v.mode) {
                FireMode::Hold => FireMode::FireAtWill,
                FireMode::FireAtWill => FireMode::Hold,
            },
        },
        GunAction::Ammo(s, ammo) => GunCommand::Ammo { station: s, ammo },
        GunAction::NextAmmo(s) => {
            let v = view?;
            let have: Vec<AmmoKind> = v
                .rounds
                .iter()
                .filter(|(_, n)| *n > 0)
                .map(|(k, _)| *k)
                .collect();
            let at = v.ammo.and_then(|a| have.iter().position(|&k| k == a));
            let next = match at {
                Some(i) => have[(i + 1) % have.len()],
                None => *have.first()?,
            };
            GunCommand::Ammo {
                station: s,
                ammo: next,
            }
        }
        GunAction::Target(s) => GunCommand::Target {
            station: s,
            target: Some(pick_target(snap, view_bearing)?),
        },
        GunAction::ClearTarget(s) => GunCommand::Target {
            station: s,
            target: None,
        },
    };
    view?;
    Some(Command::Guns(cmd))
}

/// The gun order of a watch-officer order of the HUD (layout name, any case), if it is
/// one: "Man the deck gun", "Man the flak guns", "Clear the deck", "Fire at will",
/// "Hold fire" (both stations), "Target nearest ...".
pub fn officer_order(order: &str) -> Vec<GunAction> {
    let n = order.trim_start_matches('&').to_ascii_lowercase();
    let both = |f: fn(GunStation) -> GunAction| vec![f(GunStation::Deck), f(GunStation::Flak)];
    if n.contains("man") && n.contains("deck gun") {
        vec![GunAction::Man(GunStation::Deck, Some(true))]
    } else if n.contains("man") && n.contains("flak") {
        vec![GunAction::Man(GunStation::Flak, Some(true))]
    } else if n.contains("clear") && n.contains("deck") || n.contains("crew below") {
        both(|s| GunAction::Man(s, Some(false)))
    } else if n.contains("fire at will") || n.contains("firing at will") {
        both(|s| GunAction::Mode(s, FireMode::FireAtWill))
    } else if n.contains("hold fire") || n.contains("holding fire") {
        both(|s| GunAction::Mode(s, FireMode::Hold))
    } else {
        Vec::new()
    }
}

/// The gunner's reply to a gun order for the log (`WO: Firing at will`), from the string
/// table; manning orders are echoed by the crew model's own reports.
pub fn reply(command: &Command, m: &crate::messages::Messages) -> Option<String> {
    use crate::messages::id;
    let Command::Guns(GunCommand::Mode { station, mode }) = command else {
        return None;
    };
    let (sid, fallback) = match (station, mode) {
        (GunStation::Deck, FireMode::FireAtWill) => (id::DECK_FIRING_AT_WILL, "Firing at will"),
        (GunStation::Deck, FireMode::Hold) => (id::DECK_HOLDING_FIRE, "Holding fire"),
        (GunStation::Flak, FireMode::FireAtWill) => (id::FLAK_FIRING_AT_WILL, "Firing at will"),
        (GunStation::Flak, FireMode::Hold) => (id::FLAK_HOLDING_FIRE, "Holding fire"),
    };
    Some(format!("WO: {}", m.text(sid, fallback)))
}

/// The gun-page line of a station for the log and the text HUD: guns, manned, mode,
/// ammunition and rounds left.
pub fn station_line(v: &StationView) -> String {
    let station = match v.station {
        GunStation::Deck => "Deck gun",
        GunStation::Flak => "Flak",
    };
    let rounds: Vec<String> = v
        .rounds
        .iter()
        .map(|(k, n)| format!("{} {n}", ammo_name(*k)))
        .collect();
    format!(
        "{station}: {}{}, {}{}, {}",
        if v.manned { "manned" } else { "not manned" },
        if v.ready || !v.manned {
            ""
        } else {
            " (not ready)"
        },
        match v.mode {
            FireMode::Hold => "hold fire",
            FireMode::FireAtWill => "fire at will",
        },
        v.ammo
            .map_or(String::new(), |a| format!(", {}", ammo_name(a))),
        rounds.join(" / ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::Tick;

    fn station(manned: bool, mode: FireMode) -> StationView {
        StationView {
            station: GunStation::Deck,
            guns: vec!["88mm".into()],
            manned,
            ready: manned,
            mode,
            target: None,
            ammo: None,
            rounds: vec![
                (AmmoKind::ArmourPiercing, 120),
                (AmmoKind::AntiAircraft, 40),
            ],
            firing: false,
        }
    }

    fn snap() -> Snapshot {
        Snapshot {
            tick: Tick(0),
            units: Vec::new(),
            player: None,
            contacts: Vec::new(),
            depth_charges: Vec::new(),
        }
    }

    #[test]
    fn orders_toggle_and_cycle() {
        let s = [station(false, FireMode::Hold)];
        assert_eq!(
            command(GunAction::Man(GunStation::Deck, None), &s, &snap(), 0.0),
            Some(Command::Guns(GunCommand::Man {
                station: GunStation::Deck,
                manned: true
            }))
        );
        assert_eq!(
            command(GunAction::ToggleMode(GunStation::Deck), &s, &snap(), 0.0),
            Some(Command::Guns(GunCommand::Mode {
                station: GunStation::Deck,
                mode: FireMode::FireAtWill
            }))
        );
        assert_eq!(
            command(GunAction::NextAmmo(GunStation::Deck), &s, &snap(), 0.0),
            Some(Command::Guns(GunCommand::Ammo {
                station: GunStation::Deck,
                ammo: AmmoKind::ArmourPiercing
            }))
        );
        // No flak station, no target: nothing.
        assert_eq!(
            command(GunAction::ToggleMode(GunStation::Flak), &s, &snap(), 0.0),
            None
        );
        assert_eq!(
            command(GunAction::Target(GunStation::Deck), &s, &snap(), 0.0),
            None
        );
    }

    #[test]
    fn officer_orders() {
        assert_eq!(
            officer_order("&Man the Deck Gun"),
            vec![GunAction::Man(GunStation::Deck, Some(true))]
        );
        assert_eq!(officer_order("Hold fire").len(), 2);
        assert!(officer_order("Crash dive").is_empty());
        assert_eq!(parse_ammo("HE"), Some(AmmoKind::HighExplosive));
        assert_eq!(parse_station("flak"), Some(GunStation::Flak));
    }
}
