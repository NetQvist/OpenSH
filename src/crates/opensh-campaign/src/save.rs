//! The career save file (`documentation/saves.md`, "Career saves"; ADR 0021) on the shared
//! save framework (`opensh_save`): a UTF-8 text file in the INI style the data uses. It
//! starts with the `[save]` header (format, kind `career`, the data profile and layers, the
//! build, the write time) and ends with the `[end]` marker; between them:
//!
//! - `[career]`: captain, flotilla, dates, boat, renown, crew, torpedo load and supply,
//!   realism switches, seed, end state;
//! - `[orders]`: the next patrol's orders (absent once the career is over); a career save
//!   is always made in base, so a load resumes at the start of the next patrol;
//! - `[patrol <n>]`: one per patrol done, with `Kill<k>` lines
//!   `time|class|name|kind|side|tonnage|renown`.
//!
//! Format 1 is the base version (ADR 0021, "Development phase"): the layout may still change
//! without a new format until versioning starts. Career files from older development builds
//! (no header) are refused, not upgraded. Times are written `YYYY-MM-DDTHH:MM`. Unknown keys
//! are ignored; a newer format, a damaged or cut-off file and a save of another data profile
//! are refused.
//!
//! [`patrol`] holds the save types of a running patrol (not written yet).

pub mod patrol;

use std::path::Path;

use opensh_save::{DocSection, Kind, SaveDoc, Schema};
pub use opensh_save::{SaveError, SaveProfile};

use crate::career::{
    Career, CareerEnd, CrewCount, Kill, KillKind, KillSide, PatrolOrders, PatrolRecord,
};
use crate::time::CampaignTime;

/// The save format this build writes and the newest it reads (the base version).
pub const SAVE_FORMAT: u32 = 1;
/// File extension of career saves.
pub const SAVE_EXTENSION: &str = "career";

/// The career save's formats: only the base version so far, no upgrade steps.
pub const SCHEMA: Schema = Schema {
    kind: Kind::Career,
    oldest: SAVE_FORMAT,
    current: SAVE_FORMAT,
    steps: &[],
    legacy_format: None,
};

/// `YYYY-MM-DDTHH:MM`.
pub fn iso(t: CampaignTime) -> String {
    let (y, m, d, h, min) = t.ymd_hm();
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}")
}

/// A value safe for one line and one `|` field (no line breaks, no `|`).
fn clean(s: &str) -> String {
    s.replace(['\r', '\n', '|'], " ").trim().to_string()
}

fn pair(a: impl std::fmt::Display, b: impl std::fmt::Display) -> String {
    format!("{a},{b}")
}

/// The career's sections (without header and end marker).
pub fn to_doc(c: &Career) -> SaveDoc {
    let mut doc = SaveDoc::new();
    let s = doc.section_mut("career");
    s.set("Captain", clean(&c.captain))
        .set("Flotilla", c.flotilla)
        .set("FlotillaString", c.flotilla_string)
        .set("Started", iso(c.started))
        .set("Date", iso(c.date))
        .set("Boat", pair(c.boat.0, c.boat.1))
        .set("BoatName", clean(&c.boat_name))
        .set("Renown", c.renown)
        .set("RenownEarned", c.renown_earned)
        .set("RankLevel", c.rank)
        .set(
            "Crew",
            format!("{},{},{}", c.crew.officers, c.crew.petty, c.crew.seamen),
        )
        .set(
            "Torpedoes",
            c.torpedoes
                .iter()
                .map(|(t, n)| format!("{t}x{n}"))
                .collect::<Vec<_>>()
                .join(","),
        )
        .set(
            "Supply",
            c.supply
                .iter()
                .map(|(t, a, b)| format!("{t}:{a}-{b}"))
                .collect::<Vec<_>>()
                .join(","),
        )
        .set(
            "Realism",
            c.realism
                .iter()
                .map(|&b| if b { '1' } else { '0' })
                .collect::<String>(),
        )
        .set("Seed", c.seed)
        .set("Patrols", c.patrols.len())
        .set(
            "Ended",
            match c.ended {
                None => "",
                Some(CareerEnd::WarOver) => "war over",
                Some(CareerEnd::Dismissed) => "dismissed",
                Some(CareerEnd::BoatLost) => "boat lost",
            },
        );
    if let Some(o) = &c.orders {
        doc.section_mut("orders")
            .set("Number", o.number)
            .set("Start", iso(o.start))
            .set("Grid", clean(&o.grid))
            .set("BaseString", o.base_string)
            .set("BaseName", clean(&o.base_name))
            .set("DepartureLong", o.departure.0)
            .set("DepartureLat", o.departure.1)
            .set("Heading", o.heading)
            .set("Boat", pair(o.boat.0, o.boat.1))
            .set("BoatName", clean(&o.boat_name))
            .set("Class", o.class())
            .set("StationHours", o.station_hours);
    }
    for p in &c.patrols {
        let s = doc.section_mut(&format!("patrol {}", p.number));
        s.set("Start", iso(p.start))
            .set("End", iso(p.end))
            .set("Grid", clean(&p.grid))
            .set("Base", clean(&p.base))
            .set("Boat", clean(&p.boat))
            .set(
                "Objectives",
                pair(u8::from(p.objectives.0), u8::from(p.objectives.1)),
            )
            .set("Renown", p.renown)
            .set("Hull", p.hull);
        for (k, kill) in p.kills.iter().enumerate() {
            s.set(&format!("Kill{k}"), kill_line(kill));
        }
    }
    doc
}

fn kill_line(kill: &Kill) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}|{}",
        iso(kill.time),
        clean(&kill.class),
        clean(&kill.name),
        match kill.kind {
            KillKind::Merchant => "merchant",
            KillKind::Warship => "warship",
            KillKind::Submarine => "submarine",
            KillKind::Other => "other",
        },
        match kill.side {
            KillSide::Neutral => "neutral",
            KillSide::Allied => "allied",
            KillSide::Axis => "axis",
        },
        kill.tonnage,
        kill.renown_awarded
    )
}

/// Writes a career as save text (current format, sealed) made with `profile`.
pub fn to_text(c: &Career, profile: &SaveProfile) -> String {
    opensh_save::compose(&SCHEMA, profile, &to_doc(c))
}

/// Writes a career save file atomically (the folder is created).
pub fn write(path: &Path, c: &Career, profile: &SaveProfile) -> Result<(), SaveError> {
    opensh_save::write_atomic(path, &to_text(c, profile))
}

/// Reads a career save file made with the `running` profile.
pub fn read(path: &Path, running: &SaveProfile) -> Result<Career, SaveError> {
    from_text(&opensh_save::read_text(path)?, running)
}

fn time(s: &DocSection, k: &str) -> Result<CampaignTime, SaveError> {
    let v = s.require(k)?;
    CampaignTime::parse(v).ok_or_else(|| s.bad(k, v))
}

/// An optional value: its default when absent, empty or bad.
fn or<T: std::str::FromStr>(s: &DocSection, k: &str, default: T) -> T {
    s.parse_opt(k).ok().flatten().unwrap_or(default)
}

fn pair_of(s: &DocSection, k: &str) -> Result<(usize, usize), SaveError> {
    let v = s.require(k)?;
    let parsed = v
        .split_once(',')
        .and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)));
    parsed.ok_or_else(|| s.bad(k, v))
}

fn orders(s: &DocSection) -> Result<PatrolOrders, SaveError> {
    Ok(PatrolOrders {
        number: s.parse("Number")?,
        start: time(s, "Start")?,
        grid: s.require("Grid")?.to_string(),
        base_string: or(s, "BaseString", 0),
        base_name: s.get("BaseName").unwrap_or("").to_string(),
        departure: (s.parse("DepartureLong")?, s.parse("DepartureLat")?),
        heading: or(s, "Heading", 0.0),
        boat: pair_of(s, "Boat")?,
        boat_name: s.require("BoatName")?.to_string(),
        station_hours: or(s, "StationHours", crate::career::STATION_HOURS),
    })
}

fn kill(v: &str) -> Option<Kill> {
    let c: Vec<&str> = v.split('|').collect();
    if c.len() < 7 {
        return None;
    }
    Some(Kill {
        time: CampaignTime::parse(c[0])?,
        class: c[1].to_string(),
        name: c[2].to_string(),
        kind: match c[3] {
            "merchant" => KillKind::Merchant,
            "warship" => KillKind::Warship,
            "submarine" => KillKind::Submarine,
            _ => KillKind::Other,
        },
        side: match c[4] {
            "neutral" => KillSide::Neutral,
            "axis" => KillSide::Axis,
            _ => KillSide::Allied,
        },
        tonnage: c[5].parse().ok()?,
        renown_awarded: c[6].parse().ok()?,
    })
}

fn patrol(s: &DocSection, number: u32) -> Result<PatrolRecord, SaveError> {
    let objectives = pair_of(s, "Objectives").unwrap_or((0, 0));
    Ok(PatrolRecord {
        number,
        start: time(s, "Start")?,
        end: time(s, "End")?,
        grid: s.get("Grid").unwrap_or("").to_string(),
        base: s.get("Base").unwrap_or("").to_string(),
        boat: s.get("Boat").unwrap_or("").to_string(),
        objectives: (objectives.0 != 0, objectives.1 != 0),
        kills: (0..10_000)
            .map_while(|k| s.get(&format!("Kill{k}")))
            .filter_map(kill)
            .collect(),
        renown: or(s, "Renown", 0.0),
        hull: or(s, "Hull", 1.0),
    })
}

/// Reads a career from its sections (at the current format).
pub fn from_doc(doc: &SaveDoc) -> Result<Career, SaveError> {
    let c = doc.require("career")?;
    let crew_text = c.require("Crew")?;
    let crew: Vec<u32> = crew_text
        .split(',')
        .filter_map(|v| v.trim().parse().ok())
        .collect();
    let crew = match crew.as_slice() {
        [o, p, s] => CrewCount {
            officers: *o,
            petty: *p,
            seamen: *s,
        },
        _ => return Err(c.bad("Crew", crew_text)),
    };
    let torpedoes = c
        .get("Torpedoes")
        .unwrap_or("")
        .split(',')
        .filter_map(|v| {
            let (t, n) = v.split_once('x')?;
            Some((t.trim().parse().ok()?, n.trim().parse().ok()?))
        })
        .collect();
    let supply = c
        .get("Supply")
        .unwrap_or("")
        .split(',')
        .filter_map(|v| {
            let (t, r) = v.split_once(':')?;
            let (a, b) = r.split_once('-')?;
            Some((t.parse().ok()?, a.parse().ok()?, b.parse().ok()?))
        })
        .collect();
    let n_patrols: u32 = or(c, "Patrols", 0);
    let patrols = (1..=n_patrols)
        .map(|n| {
            doc.require(&format!("patrol {n}"))
                .and_then(|s| patrol(s, n))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Career {
        captain: c.get("Captain").unwrap_or("").to_string(),
        flotilla: c.parse("Flotilla")?,
        flotilla_string: or(c, "FlotillaString", 0),
        started: time(c, "Started")?,
        date: time(c, "Date")?,
        boat: pair_of(c, "Boat")?,
        boat_name: c.require("BoatName")?.to_string(),
        renown: c.parse("Renown")?,
        renown_earned: or(c, "RenownEarned", 0.0),
        rank: or(c, "RankLevel", 0),
        crew,
        patrols,
        orders: doc.section("orders").map(orders).transpose()?,
        torpedoes,
        supply,
        realism: c
            .get("Realism")
            .unwrap_or("")
            .chars()
            .map(|ch| ch == '1')
            .collect(),
        seed: or(c, "Seed", 0),
        ended: match c.get("Ended").unwrap_or("") {
            "war over" => Some(CareerEnd::WarOver),
            "dismissed" => Some(CareerEnd::Dismissed),
            "boat lost" => Some(CareerEnd::BoatLost),
            _ => None,
        },
    })
}

/// Reads a career from save text made with the `running` profile.
pub fn from_text(text: &str, running: &SaveProfile) -> Result<Career, SaveError> {
    let loaded = opensh_save::load(text, &SCHEMA, running)?;
    from_doc(&loaded.doc)
}

/// A file name for a career: the captain's name (letters and digits) and the start date.
pub fn file_stem(captain: &str, started: CampaignTime) -> String {
    let name: String = captain
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(24)
        .collect();
    let name = if name.is_empty() {
        "Captain".into()
    } else {
        name
    };
    format!("{name}-{}", started.date_code())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::tests::data;
    use crate::career::{PatrolTracker, STATION_HOURS};
    use crate::radio::RadioSchedule;

    fn stock() -> SaveProfile {
        SaveProfile::new("stock")
    }

    /// A career file of an older development build (no header, `Format` in `[career]`).
    const OLD_DEV: &str = "; OpenSH career save
[career]
Format=1
Captain=Otto Line
Flotilla=0
Crew=4,10,30
";

    #[test]
    fn a_career_round_trips() {
        let d = data();
        let mut c = d
            .new_career("Otto | Line\nTwo", 0, 0, vec![true, false, true], 77)
            .unwrap();
        let o = c.orders.clone().unwrap();
        let mut t = PatrolTracker::new(o.clone(), RadioSchedule::default());
        t.add_kill(Kill {
            class: "NKLC".into(),
            name: "SS A|B".into(),
            kind: KillKind::Warship,
            side: KillSide::Neutral,
            tonnage: 1234.0,
            renown_awarded: 50.0,
            time: o.start.plus_minutes(90.0),
        });
        d.finish_patrol(&mut c, &t, o.start.plus_minutes(5000.0), 0.75, false);
        let text = to_text(&c, &stock());
        assert!(
            text.starts_with(
                "; OpenSH career save\n[save]\nFormat=1\nKind=career\nProfile=stock\n"
            )
        );
        assert!(text.contains("\n[career]\nCaptain="));
        let back = from_text(&text, &stock()).unwrap();
        // The cleaned fields differ by design; the rest round-trips.
        assert_eq!(back.captain, "Otto   Line Two");
        assert_eq!(back.patrols[0].kills[0].name, "SS A B");
        let mut want = c.clone();
        want.captain = back.captain.clone();
        want.patrols[0].kills[0].name = "SS A B".into();
        assert_eq!(back, want);
        assert_eq!(back.orders.as_ref().unwrap().station_hours, STATION_HOURS);
    }

    /// A small career that has done one patrol.
    fn career() -> Career {
        let d = data();
        let mut c = d.new_career("Otto", 0, 0, vec![true], 7).unwrap();
        let o = c.orders.clone().unwrap();
        let t = PatrolTracker::new(o.clone(), RadioSchedule::default());
        d.finish_patrol(&mut c, &t, o.start.plus_minutes(5000.0), 0.9, false);
        c
    }

    #[test]
    fn bad_saves_are_refused() {
        let s = stock();
        assert!(matches!(
            from_text("x=1", &s),
            Err(SaveError::NotASave(Kind::Career))
        ));
        let e = from_text(OLD_DEV, &s).unwrap_err();
        assert!(matches!(e, SaveError::OldDevelopmentBuild(Kind::Career)));
        assert!(e.to_string().contains("older development build"), "{e}");
        let c = career();
        let full = to_text(&c, &s);
        // Newer than the build.
        let newer = opensh_save::compose_with(
            &opensh_save::Header {
                format: SAVE_FORMAT + 1,
                kind: Kind::Career,
                profile: s.clone(),
                build: String::new(),
                written: String::new(),
            },
            &to_doc(&c),
        );
        assert!(matches!(
            from_text(&newer, &s),
            Err(SaveError::TooNew { .. })
        ));
        // A required field missing.
        let mut doc = to_doc(&c);
        doc.section_mut("career").remove("Crew");
        let e = from_doc(&doc).unwrap_err();
        assert_eq!(e.to_string(), "save: missing `Crew` in [career]");
        // Another profile.
        let oae = to_text(&c, &SaveProfile::new("oae"));
        assert!(matches!(
            from_text(&oae, &s),
            Err(SaveError::ProfileMismatch { .. })
        ));
        // Cut off.
        assert!(matches!(
            from_text(&full[..full.len() / 2], &s),
            Err(SaveError::Truncated)
        ));
        let t = CampaignTime::parse("1940-02-03T08:00").unwrap();
        assert_eq!(file_stem("Herr K.-9", t), "HerrK9-19400203");
        assert_eq!(file_stem("", t), "Captain-19400203");
    }

    #[test]
    fn files_are_written_and_read() {
        let c = career();
        let dir = std::env::temp_dir().join(format!("opensh-career-save-{}", std::process::id()));
        let path = dir.join(format!(
            "{}.{SAVE_EXTENSION}",
            file_stem(&c.captain, c.started)
        ));
        write(&path, &c, &stock()).unwrap();
        assert_eq!(read(&path, &stock()).unwrap(), c);
        assert!(matches!(
            read(&path, &SaveProfile::new("oae")),
            Err(SaveError::ProfileMismatch { .. })
        ));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
