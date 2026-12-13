//! The player's guns (`documentation/game/README.md`, "Guns"): gun orders from keys, the HUD's
//! watch-officer orders and scripts become `Command::Guns` (`opensh_sim::guns`), and the
//! gun page's ammunition shows the station's state.
//!
//! A target order takes the TDC's locked contact, else the contact nearest the view
//! bearing, else the land site nearest the view bearing (`GunCommand::TargetSite`: aim the
//! gun view at a battery or harbour and give the order); without any the station is left to
//! fire at will at what it sees.

use opensh_sim::guns::{AmmoKind, FireMode, GunCommand, GunStation, StationView};
use opensh_sim::{Command, Snapshot, UnitId};
use opensh_ui::hud::GunPanel;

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

/// Farthest land site a target order picks (m): the simulation's longest laid range
/// (`opensh_sim::guns`, the range dial's clamp).
pub const SITE_PICK_RANGE: f64 = 20_000.0;

/// The land site to engage: not destroyed, within [`SITE_PICK_RANGE`] and 15° of
/// `view_bearing` (compass radians), the one nearest that bearing.
pub fn pick_site(snap: &Snapshot, view_bearing: f64) -> Option<u32> {
    let p = snap.player.as_ref()?;
    let own = snap.units.iter().find(|u| u.id == p.id)?.position;
    let off = |b: f64| {
        let d = (b - view_bearing).rem_euclid(std::f64::consts::TAU);
        d.min(std::f64::consts::TAU - d)
    };
    snap.land
        .iter()
        .filter(|l| !l.destroyed)
        .map(|l| {
            let d = l.position - own;
            let flat = glam::DVec3::new(d.x, 0.0, d.z);
            (l.site, off(opensh_sim::ai::bearing_of(flat)), flat.length())
        })
        .filter(|(_, o, r)| *o < 15f64.to_radians() && *r <= SITE_PICK_RANGE)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(site, _, _)| site)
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
        GunAction::Range(s, range) => GunCommand::Range { station: s, range },
        GunAction::Target(s) => match pick_target(snap, view_bearing) {
            Some(t) => GunCommand::Target {
                station: s,
                target: Some(t),
            },
            None => GunCommand::TargetSite {
                station: s,
                site: Some(pick_site(snap, view_bearing)?),
            },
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

/// The gunner's reply to a gun order (`WO: Firing at will`, from the string table, with
/// the watch officer's voice line); manning orders are echoed by the crew model's own
/// reports. No reply to fire at an uncrewed station: the crew refuses it
/// (`opensh_sim::crew::posts`, its own report).
pub fn reply(
    command: &Command,
    stations: &[StationView],
) -> Option<opensh_gamesound::speech::Report> {
    let Command::Guns(GunCommand::Mode { station, mode }) = command else {
        return None;
    };
    let crewed = stations
        .iter()
        .find(|v| v.station == *station)
        .is_none_or(|v| v.manned);
    if *mode == FireMode::FireAtWill && !crewed {
        return None;
    }
    Some(opensh_gamesound::speech::Report::GunMode {
        deck: *station == GunStation::Deck,
        fire: *mode == FireMode::FireAtWill,
    })
}

/// The shells in the gun page's order (AP, HE, AA, SS; the layout's `AP_shell` ..).
pub const PAGE_SHELLS: [AmmoKind; 4] = [
    AmmoKind::ArmourPiercing,
    AmmoKind::HighExplosive,
    AmmoKind::AntiAircraft,
    AmmoKind::Star,
];

/// The gun page of a station (`None`: the boat has no such gun: every shell dark, no
/// counts) seen from `view` (the deck gun's sight, the flak gun's calibre). A kind with
/// no rounds aboard (listed with 0 since the boat is stocked from `Basic.cfg`) is dark and
/// never chosen (observed by an agent playing the original stock game (2026-12-12): the
/// deck gun's page shows AA dark with none aboard, AP bright).
///
/// The shell shown chosen is the ordered one, else the first of AP, HE, AA, SS aboard
/// (observed: AP bright at both guns before any order; the crews still pick by target
/// while no kind is ordered, `opensh_sim::guns`).
pub fn panel(station: Option<&StationView>, view: &crate::view::View) -> GunPanel {
    let aboard = |k: AmmoKind| {
        station.map_or(0, |v| {
            v.rounds
                .iter()
                .find(|(kind, _)| *kind == k)
                .map_or(0, |(_, n)| *n)
        })
    };
    let chosen = station
        .and_then(|v| v.ammo)
        .filter(|&k| aboard(k) > 0)
        .or_else(|| PAGE_SHELLS.into_iter().find(|&k| aboard(k) > 0));
    let shells = PAGE_SHELLS.map(|k| {
        if Some(k) == chosen {
            2
        } else {
            u8::from(aboard(k) > 0)
        }
    });
    GunPanel {
        shells,
        ready: station.map_or(0, |v| v.clip),
        stock: chosen.map_or(0, aboard),
        loaded: station.map_or(0.0, |v| v.loaded),
        sight: view.deck_sight(),
        aim_mark: view.mode == crate::view::ViewMode::DeckGun,
        heavy: view.flak().is_some_and(|f| f.heavy),
        range: station.and_then(|v| v.range).map(|r| r as f32),
    }
}

/// The gun-page line of a station for the log and the text HUD: guns, manned, mode,
/// ammunition and rounds left (kinds with none aboard are left out, as the page shows them
/// dark: observed by an agent playing the original stock game (2026-12-12), the deck gun's
/// page with no AA rounds aboard).
pub fn station_line(v: &StationView) -> String {
    let station = match v.station {
        GunStation::Deck => "Deck gun",
        GunStation::Flak => "Flak",
    };
    let rounds: Vec<String> = v
        .rounds
        .iter()
        .filter(|(_, n)| *n > 0)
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
            range: None,
            rounds: vec![
                (AmmoKind::ArmourPiercing, 120),
                (AmmoKind::HighExplosive, 0),
                (AmmoKind::AntiAircraft, 40),
            ],
            firing: false,
            clip: 1,
            loaded: 1.0,
        }
    }

    #[test]
    fn gun_page_shells_and_counts() {
        let mut s = station(true, FireMode::Hold);
        let view = crate::view::View {
            mode: crate::view::ViewMode::DeckGun,
            ..crate::view::View::default()
        };
        let p = panel(Some(&s), &view);
        // AP chosen by default, AA aboard, HE and SS not.
        assert_eq!(p.shells, [2, 0, 1, 0]);
        assert_eq!((p.ready, p.stock), (1, 120));
        assert!(p.aim_mark && !p.sight);
        s.ammo = Some(AmmoKind::AntiAircraft);
        let p = panel(Some(&s), &view);
        assert_eq!(p.shells, [1, 0, 2, 0]);
        assert_eq!(p.stock, 40);
        assert_eq!(panel(None, &view).shells, [0; 4]);
        // An ordered kind with none aboard is not shown chosen.
        s.ammo = Some(AmmoKind::HighExplosive);
        assert_eq!(panel(Some(&s), &view).shells, [2, 0, 1, 0]);
        // The text line leaves the empty kind out.
        let line = station_line(&s);
        assert!(
            line.contains("AP 120 / AA 40") && !line.contains("HE 0"),
            "{line}"
        );
    }

    fn snap() -> Snapshot {
        Snapshot {
            tick: Tick(0),
            units: Vec::new(),
            player: None,
            contacts: Vec::new(),
            depth_charges: Vec::new(),
            weather: None,
            hazards: Default::default(),
            land: Vec::new(),
            clock_shift_s: 0,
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
