//! The career save file (`documentation/campaign.md`, "Career save file"): a versioned
//! UTF-8 text file in the INI style the data uses, so it reads with
//! `opensh_formats::ini` (whole-line `;` comments only). Sections:
//!
//! - `[career]`: `Format` (= [`SAVE_FORMAT`]), captain, flotilla, dates, boat, renown, crew,
//!   torpedo load and supply, realism switches, seed, end state;
//! - `[orders]`: the next patrol's orders (absent once the career is over); a save is
//!   always made in base, so a load resumes at the start of the next patrol;
//! - `[patrol <n>]`: one per patrol done, with `Kill<k>` lines
//!   `time|class|name|kind|side|tonnage|renown`.
//!
//! Times are written `YYYY-MM-DDTHH:MM`. Unknown keys are ignored; a newer `Format` is
//! refused.

use opensh_formats::ini::{Comments, Ini, Section};

use crate::career::{
    Career, CareerEnd, CrewCount, Kill, KillKind, KillSide, PatrolOrders, PatrolRecord,
};
use crate::time::CampaignTime;

/// The save format version this build writes and the newest it reads.
pub const SAVE_FORMAT: u32 = 1;
/// File extension of career saves.
pub const SAVE_EXTENSION: &str = "career";

/// Why a save did not load.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    /// Not a career save.
    #[error("not a career save (no [career] section)")]
    NotASave,
    /// Written by a newer OpenSH.
    #[error("career save format {0} is newer than this build reads ({SAVE_FORMAT})")]
    TooNew(u32),
    /// A required value is missing or bad.
    #[error("career save: bad or missing `{0}`")]
    Bad(&'static str),
}

/// `YYYY-MM-DDTHH:MM`.
pub fn iso(t: CampaignTime) -> String {
    let (y, m, d, h, min) = t.ymd_hm();
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}")
}

/// A value safe for one line (no line breaks, no `|`).
fn clean(s: &str) -> String {
    s.replace(['\r', '\n', '|'], " ").trim().to_string()
}

fn pair(a: impl std::fmt::Display, b: impl std::fmt::Display) -> String {
    format!("{a},{b}")
}

/// Writes a career as save text.
pub fn to_text(c: &Career) -> String {
    let mut out = String::from("; OpenSH career save\n[career]\n");
    let mut put = |k: &str, v: String| out.push_str(&format!("{k}={v}\n"));
    put("Format", SAVE_FORMAT.to_string());
    put("Captain", clean(&c.captain));
    put("Flotilla", c.flotilla.to_string());
    put("FlotillaString", c.flotilla_string.to_string());
    put("Started", iso(c.started));
    put("Date", iso(c.date));
    put("Boat", pair(c.boat.0, c.boat.1));
    put("BoatName", clean(&c.boat_name));
    put("Renown", c.renown.to_string());
    put("RenownEarned", c.renown_earned.to_string());
    put("RankLevel", c.rank.to_string());
    put(
        "Crew",
        format!("{},{},{}", c.crew.officers, c.crew.petty, c.crew.seamen),
    );
    put(
        "Torpedoes",
        c.torpedoes
            .iter()
            .map(|(t, n)| format!("{t}x{n}"))
            .collect::<Vec<_>>()
            .join(","),
    );
    put(
        "Supply",
        c.supply
            .iter()
            .map(|(t, a, b)| format!("{t}:{a}-{b}"))
            .collect::<Vec<_>>()
            .join(","),
    );
    put(
        "Realism",
        c.realism
            .iter()
            .map(|&b| if b { '1' } else { '0' })
            .collect(),
    );
    put("Seed", c.seed.to_string());
    put("Patrols", c.patrols.len().to_string());
    put(
        "Ended",
        match c.ended {
            None => String::new(),
            Some(CareerEnd::WarOver) => "war over".into(),
            Some(CareerEnd::Dismissed) => "dismissed".into(),
            Some(CareerEnd::BoatLost) => "boat lost".into(),
        },
    );
    if let Some(o) = &c.orders {
        out.push_str("\n[orders]\n");
        let mut put = |k: &str, v: String| out.push_str(&format!("{k}={v}\n"));
        put("Number", o.number.to_string());
        put("Start", iso(o.start));
        put("Grid", clean(&o.grid));
        put("BaseString", o.base_string.to_string());
        put("BaseName", clean(&o.base_name));
        put("DepartureLong", o.departure.0.to_string());
        put("DepartureLat", o.departure.1.to_string());
        put("Heading", o.heading.to_string());
        put("Boat", pair(o.boat.0, o.boat.1));
        put("BoatName", clean(&o.boat_name));
        put("Class", o.class());
        put("StationHours", o.station_hours.to_string());
    }
    for p in &c.patrols {
        out.push_str(&format!("\n[patrol {}]\n", p.number));
        let mut put = |k: &str, v: String| out.push_str(&format!("{k}={v}\n"));
        put("Start", iso(p.start));
        put("End", iso(p.end));
        put("Grid", clean(&p.grid));
        put("Base", clean(&p.base));
        put("Boat", clean(&p.boat));
        put(
            "Objectives",
            pair(u8::from(p.objectives.0), u8::from(p.objectives.1)),
        );
        put("Renown", p.renown.to_string());
        put("Hull", p.hull.to_string());
        for (k, kill) in p.kills.iter().enumerate() {
            put(
                &format!("Kill{k}"),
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
                ),
            );
        }
    }
    out
}

fn get<'a>(s: &'a Section, k: &'static str) -> Result<&'a str, SaveError> {
    s.get(k).filter(|v| !v.is_empty()).ok_or(SaveError::Bad(k))
}

fn time(s: &Section, k: &'static str) -> Result<CampaignTime, SaveError> {
    CampaignTime::parse(get(s, k)?).ok_or(SaveError::Bad(k))
}

fn num<T: std::str::FromStr>(s: &Section, k: &'static str) -> Result<T, SaveError> {
    get(s, k)?.trim().parse().map_err(|_| SaveError::Bad(k))
}

fn pair_of(s: &Section, k: &'static str) -> Result<(usize, usize), SaveError> {
    let (a, b) = get(s, k)?.split_once(',').ok_or(SaveError::Bad(k))?;
    Ok((
        a.trim().parse().map_err(|_| SaveError::Bad(k))?,
        b.trim().parse().map_err(|_| SaveError::Bad(k))?,
    ))
}

fn orders(s: &Section) -> Result<PatrolOrders, SaveError> {
    Ok(PatrolOrders {
        number: num(s, "Number")?,
        start: time(s, "Start")?,
        grid: get(s, "Grid")?.to_string(),
        base_string: num(s, "BaseString").unwrap_or(0),
        base_name: s.get("BaseName").unwrap_or("").to_string(),
        departure: (num(s, "DepartureLong")?, num(s, "DepartureLat")?),
        heading: num(s, "Heading").unwrap_or(0.0),
        boat: pair_of(s, "Boat")?,
        boat_name: get(s, "BoatName")?.to_string(),
        station_hours: num(s, "StationHours").unwrap_or(crate::career::STATION_HOURS),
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

fn patrol(s: &Section, number: u32) -> Result<PatrolRecord, SaveError> {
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
        renown: num(s, "Renown").unwrap_or(0.0),
        hull: num(s, "Hull").unwrap_or(1.0),
    })
}

/// Reads a career from save text.
pub fn from_text(text: &str) -> Result<Career, SaveError> {
    let ini = Ini::parse_str(text, Comments::LineOnly);
    let c = ini.section("career").ok_or(SaveError::NotASave)?;
    let format: u32 = num(c, "Format")?;
    if format > SAVE_FORMAT {
        return Err(SaveError::TooNew(format));
    }
    let crew: Vec<u32> = get(c, "Crew")?
        .split(',')
        .filter_map(|v| v.trim().parse().ok())
        .collect();
    let crew = match crew.as_slice() {
        [o, p, s] => CrewCount {
            officers: *o,
            petty: *p,
            seamen: *s,
        },
        _ => return Err(SaveError::Bad("Crew")),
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
    let n_patrols: u32 = num(c, "Patrols").unwrap_or(0);
    let patrols = (1..=n_patrols)
        .map(|n| {
            ini.section(&format!("patrol {n}"))
                .ok_or(SaveError::Bad("patrol"))
                .and_then(|s| patrol(s, n))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Career {
        captain: c.get("Captain").unwrap_or("").to_string(),
        flotilla: num(c, "Flotilla")?,
        flotilla_string: num(c, "FlotillaString").unwrap_or(0),
        started: time(c, "Started")?,
        date: time(c, "Date")?,
        boat: pair_of(c, "Boat")?,
        boat_name: get(c, "BoatName")?.to_string(),
        renown: num(c, "Renown")?,
        renown_earned: num(c, "RenownEarned").unwrap_or(0.0),
        rank: num(c, "RankLevel").unwrap_or(0),
        crew,
        patrols,
        orders: ini.section("orders").map(orders).transpose()?,
        torpedoes,
        supply,
        realism: c
            .get("Realism")
            .unwrap_or("")
            .chars()
            .map(|ch| ch == '1')
            .collect(),
        seed: num(c, "Seed").unwrap_or(0),
        ended: match c.get("Ended").unwrap_or("") {
            "war over" => Some(CareerEnd::WarOver),
            "dismissed" => Some(CareerEnd::Dismissed),
            "boat lost" => Some(CareerEnd::BoatLost),
            _ => None,
        },
    })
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
        let text = to_text(&c);
        assert!(text.starts_with("; OpenSH career save\n[career]\nFormat=1\n"));
        let back = from_text(&text).unwrap();
        // The cleaned fields differ by design; the rest round-trips.
        assert_eq!(back.captain, "Otto   Line Two");
        assert_eq!(back.patrols[0].kills[0].name, "SS A B");
        let mut want = c.clone();
        want.captain = back.captain.clone();
        want.patrols[0].kills[0].name = "SS A B".into();
        assert_eq!(back, want);
        assert_eq!(back.orders.as_ref().unwrap().station_hours, STATION_HOURS);
    }

    #[test]
    fn bad_saves_are_refused() {
        assert!(matches!(from_text("x=1"), Err(SaveError::NotASave)));
        assert!(matches!(
            from_text("[career]\nFormat=99\n"),
            Err(SaveError::TooNew(99))
        ));
        assert!(matches!(
            from_text("[career]\nFormat=1\n"),
            Err(SaveError::Bad(_))
        ));
        let t = CampaignTime::parse("1940-02-03T08:00").unwrap();
        assert_eq!(file_stem("Herr K.-9", t), "HerrK9-19400203");
        assert_eq!(file_stem("", t), "Captain-19400203");
    }
}
