//! What is written at sea: the captain's log's own entries (the start of a patrol or a
//! mission, each kill, the patrol's results), the date over every entry, and the status
//! report's text (`documentation/campaign/careers/awards-and-office.md`, "Captain's log at
//! sea"; `requests-at-sea.md`). The words are the data's (`data/Menu/<lang>_menu.txt`,
//! *data*); `|` breaks a line.
//!
//! The functions take the set's text by id (`words`, empty where the set has none), so the
//! career's thread and the window share them.

use opensh_core::coords::GeoPos;

use super::{Kill, KillKind, patrol_ids};
use crate::grid::GridSquare;
use crate::time::CampaignTime;
use crate::world::{fill, text_ids};

/// Ids of the log's and the status report's lines (all sets).
pub mod ids {
    /// A patrol's start: number, boat, flotilla, date, port.
    pub const PATROL: u32 = 4150;
    /// A mission's start: boat, date, place.
    pub const MISSION: u32 = 4151;
    /// The patrol's results: crew losses, ships, aircraft, tonnage.
    pub const RESULTS: u32 = 4160;
    /// The word after the number of wounded; the dead's follows.
    pub const WOUNDED: u32 = 4161;
    /// The word after the number of dead.
    pub const DEAD: u32 = 4162;
    /// The status report's heading.
    pub const STATUS: u32 = 4170;
    /// Torpedoes aboard.
    pub const TORPEDOES: u32 = 4172;
    /// Tankers sunk.
    pub const TANKERS: u32 = 4173;
    /// Cargo ships sunk.
    pub const CARGO: u32 = 4174;
    /// Warships sunk.
    pub const WARSHIPS: u32 = 4175;
    /// Tonnage sunk.
    pub const TONNAGE: u32 = 4176;
    /// A ship sunk: place, class, tons.
    pub const SHIP_SUNK: u32 = 4180;
    /// An aircraft shot down: place, class.
    pub const AIRCRAFT_DOWN: u32 = 4181;
    /// The word before a grid square's name.
    pub const GRID: u32 = 4272;
}

/// The `UnitType` of a tanker.
const TANKER: i32 = 101;

/// The set's text of a string id (empty where it has none).
pub type Words<'a> = &'a dyn Fn(u32) -> String;

/// An entry of the captain's log at sea.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SeaEntry {
    /// When.
    pub at: CampaignTime,
    /// The words (`|` breaks a line).
    pub text: String,
    /// The date stands over the words (they do not name it themselves).
    pub dated: bool,
}

impl SeaEntry {
    /// An entry with its date over it (a kill, the captain's own words).
    pub fn dated(at: CampaignTime, text: String) -> Self {
        let dated = true;
        Self { at, text, dated }
    }

    /// An entry that names its date itself, or needs none.
    pub fn plain(at: CampaignTime, text: String) -> Self {
        let dated = false;
        Self { at, text, dated }
    }

    /// The entry as the captain's log page shows it.
    pub fn page(&self, words: Words<'_>) -> String {
        if self.dated {
            format!("{}|{}", stamp(words, self.at), self.text)
        } else {
            self.text.clone()
        }
    }
}

/// A date and time as the log writes it: `September 1, 1939, 08:00`, the month's name the
/// data's.
pub fn stamp(words: Words<'_>, t: CampaignTime) -> String {
    let (_, _, _, hour, minute) = t.ymd_hm();
    format!("{}, {hour:02}:{minute:02}", date(words, t))
}

/// `September 1, 1939`.
fn date(words: Words<'_>, t: CampaignTime) -> String {
    let (year, month, day, ..) = t.ymd_hm();
    let month = words(text_ids::MONTHS + month.clamp(1, 12) - 1);
    format!("{month} {day}, {year}")
}

/// A place as the log names it: the grid square (`Grid AN47`); off the grid (land, the far
/// south) latitude and longitude.
pub fn place(words: Words<'_>, at: GeoPos) -> String {
    match GridSquare::name_at(at, 2) {
        Some(name) => format!("{} {name}", words(ids::GRID)).trim().to_string(),
        None => {
            let part = |deg: f64, plus: char, minus: char| {
                let minutes = (deg.abs() * 60.0).floor();
                let side = if deg >= 0.0 { plus } else { minus };
                format!(
                    "{:.0}° {:02.0}' {side}",
                    (minutes / 60.0).floor(),
                    minutes % 60.0
                )
            };
            format!("{}, {}", part(at.lat, 'N', 'S'), part(at.lon, 'E', 'W'))
        }
    }
}

/// The first entry of a career patrol: its number, the boat, the flotilla, the date, the
/// port and the grid ordered. Empty where the set lacks the line.
pub fn patrol_started(
    words: Words<'_>,
    number: u32,
    [boat, flotilla, port]: [&str; 3],
    at: CampaignTime,
    grid: &str,
) -> String {
    let line = words(ids::PATROL);
    if line.is_empty() {
        return line;
    }
    let args = [
        number.to_string(),
        boat.to_string(),
        flotilla.to_string(),
        stamp(words, at),
        port.to_string(),
    ];
    let mut text = fill(&line, &args);
    if !grid.is_empty() {
        text.push_str(&fill(&words(patrol_ids::ORDERS), &[grid.to_string()]));
    }
    text
}

/// The first entry of any other mission: the boat, the date and where she is.
pub fn mission_started(words: Words<'_>, boat: &str, at: CampaignTime, pos: GeoPos) -> String {
    let args = [boat.to_string(), stamp(words, at), place(words, pos)];
    fill(&words(ids::MISSION), &args)
}

/// A ship or boat sunk by the player: where, her class by its display name, her tons.
pub fn ship_sunk(words: Words<'_>, pos: GeoPos, class: &str, tons: f64) -> String {
    let args = [place(words, pos), class.to_string(), format!("{tons:.0}")];
    fill(&words(ids::SHIP_SUNK), &args)
}

/// An aircraft shot down by the player: where and its class by its display name.
pub fn aircraft_down(words: Words<'_>, pos: GeoPos, class: &str) -> String {
    fill(
        &words(ids::AIRCRAFT_DOWN),
        &[place(words, pos), class.to_string()],
    )
}

/// The patrol's results, the log's last entry: the men wounded and dead (`0` without any),
/// the ships and boats sunk, the aircraft shot down, the tonnage ([`Kill::counted`]).
pub fn results(
    words: Words<'_>,
    (wounded, dead): (usize, usize),
    kills: &[Kill],
    aircraft: u32,
) -> String {
    let losses: Vec<String> = [(wounded, ids::WOUNDED), (dead, ids::DEAD)]
        .into_iter()
        .filter(|&(n, _)| n > 0)
        .map(|(n, id)| format!("{n} {}", words(id)))
        .collect();
    let losses = if losses.is_empty() {
        "0".to_string()
    } else {
        losses.join(", ")
    };
    let ships = kills.iter().filter(|k| k.kind != KillKind::Other).count();
    let args = [
        losses,
        ships.to_string(),
        aircraft.to_string(),
        format!("{:.0}", tonnage(kills)),
    ];
    fill(&words(ids::RESULTS), &args)
}

/// The counted tonnage (0 without a kill: a plain sum of nothing is written `-0`).
fn tonnage(kills: &[Kill]) -> f64 {
    let counted = kills.iter().filter(|k| k.counted());
    counted.fold(0.0, |sum, k| sum + k.tonnage)
}

/// The status report the radio man sends: its heading; the date, the boat and where she is;
/// the torpedoes aboard; then, only where there are any, the tankers, the cargo ships and the
/// warships sunk and the tonnage.
pub fn status_report(
    words: Words<'_>,
    at: CampaignTime,
    boat: &str,
    pos: GeoPos,
    torpedoes: usize,
    kills: &[Kill],
) -> String {
    let count = |f: &dyn Fn(&Kill) -> bool| kills.iter().filter(|k| f(k)).count();
    let tanker = |k: &Kill| k.kind == KillKind::Merchant && k.unit_type == Some(TANKER);
    let line = |id: u32, n: String| fill(&words(id), &[n]);
    let mut lines = vec![
        words(ids::STATUS).trim().to_string(),
        fill(
            &words(text_ids::POSITION),
            &[format!("{}, {boat}", date(words, at)), place(words, pos)],
        ),
        line(ids::TORPEDOES, torpedoes.to_string()),
    ];
    for (id, n) in [
        (ids::TANKERS, count(&tanker)),
        (
            ids::CARGO,
            count(&|k| k.kind == KillKind::Merchant && !tanker(k)),
        ),
        (ids::WARSHIPS, count(&|k| k.kind == KillKind::Warship)),
    ] {
        if n > 0 {
            lines.push(line(id, n.to_string()));
        }
    }
    let tons = tonnage(kills);
    if tons > 0.0 {
        lines.push(line(ids::TONNAGE, format!("{tons:.0}")));
    }
    lines.retain(|l| !l.trim().is_empty());
    lines.join("|")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(id: u32) -> String {
        match id {
            699 => "September",
            ids::PATROL => "Tour %d|%s, %s|On: %s|Out of: %s",
            patrol_ids::ORDERS => "|Go to %s",
            ids::MISSION => "Begun|%s|%s|%s",
            ids::RESULTS => "Done|Men: %s|Ships: %d|Planes: %d|%d t",
            ids::WOUNDED => "hurt",
            ids::DEAD => "lost",
            ids::STATUS => "  Status",
            text_ids::POSITION => "%s. At %s",
            ids::TORPEDOES => "Eels: %d",
            ids::TANKERS => "Tankers: %d",
            ids::CARGO => "Cargo: %d",
            ids::WARSHIPS => "Warships: %d",
            ids::TONNAGE => "Tons: %d",
            ids::SHIP_SUNK => "Sunk!|%s|%s, %d t",
            ids::AIRCRAFT_DOWN => "Down!|%s|%s",
            ids::GRID => "Square",
            _ => "",
        }
        .to_string()
    }

    fn time() -> CampaignTime {
        CampaignTime::from_ymd_hm(1939, 9, 5, 8, 4).unwrap()
    }

    fn at_sea() -> GeoPos {
        GeoPos {
            lon: 3.0,
            lat: 56.0,
            height: 0.0,
        }
    }

    fn kill(kind: KillKind, unit_type: i32, tonnage: f64) -> Kill {
        Kill {
            kind,
            tonnage,
            unit_type: Some(unit_type),
            ..Kill::default()
        }
    }

    #[test]
    fn a_patrol_and_a_mission_open_the_log() {
        let names = ["U 1", "2nd", "Kiel"];
        assert_eq!(
            patrol_started(&words, 3, names, time(), "AN47"),
            "Tour 3|U 1, 2nd|On: September 5, 1939, 08:04|Out of: Kiel|Go to AN47"
        );
        assert_eq!(
            patrol_started(&|_| String::new(), 3, names, time(), "AN47"),
            ""
        );
        let pos = at_sea();
        let grid = GridSquare::name_at(pos, 2).unwrap();
        assert_eq!(
            mission_started(&words, "U 1", time(), pos),
            format!("Begun|U 1|September 5, 1939, 08:04|Square {grid}")
        );
    }

    #[test]
    fn a_kill_stands_under_its_date() {
        let pos = at_sea();
        let grid = GridSquare::name_at(pos, 2).unwrap();
        let e = SeaEntry::dated(time(), ship_sunk(&words, pos, "Freighter", 4_999.6));
        assert_eq!(
            e.page(&words),
            format!("September 5, 1939, 08:04|Sunk!|Square {grid}|Freighter, 5000 t")
        );
        assert_eq!(SeaEntry::plain(time(), "Done".into()).page(&words), "Done");
        assert_eq!(
            aircraft_down(&words, pos, "Patrol bomber"),
            format!("Down!|Square {grid}|Patrol bomber")
        );
    }

    #[test]
    fn the_results_count_men_ships_planes_and_tons() {
        let kills = [
            kill(KillKind::Merchant, 101, 8_000.0),
            kill(KillKind::Warship, 4, 1_500.0),
        ];
        assert_eq!(
            results(&words, (2, 1), &kills, 1),
            "Done|Men: 2 hurt, 1 lost|Ships: 2|Planes: 1|9500 t"
        );
        assert_eq!(
            results(&words, (0, 0), &[], 0),
            "Done|Men: 0|Ships: 0|Planes: 0|0 t"
        );
    }

    #[test]
    fn the_status_report_says_what_is_left_and_what_was_sunk() {
        let pos = at_sea();
        let grid = GridSquare::name_at(pos, 2).unwrap();
        let first = format!("Status|September 5, 1939, U 1. At Square {grid}");
        assert_eq!(
            status_report(&words, time(), "U 1", pos, 11, &[]),
            format!("{first}|Eels: 11")
        );
        let kills = [
            kill(KillKind::Merchant, 101, 8_000.0),
            kill(KillKind::Merchant, 102, 2_000.0),
            kill(KillKind::Merchant, 102, 3_000.0),
            kill(KillKind::Warship, 4, 1_500.0),
        ];
        assert_eq!(
            status_report(&words, time(), "U 1", pos, 0, &kills),
            format!("{first}|Eels: 0|Tankers: 1|Cargo: 2|Warships: 1|Tons: 14500")
        );
    }
}
