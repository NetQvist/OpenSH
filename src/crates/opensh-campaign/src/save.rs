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
//!   `time|class|name|kind|side|tonnage|renown`;
//! - `[fit]`: the boat's tower, guns and equipment (`Tower`, `M01`.., the data's slot keys
//!   `Radar`.. with string ids);
//! - `[barracks]` (tier, next id, promotions and medals to hand out), `[man <id>]` per crewman
//!   and `[recruit <id>]` per man in base;
//! - `[awards]` (`Decoration<k>=index|time`) and `[log]` (`Entry<k>=time|kind|fields`);
//! - `[other boats]` (`Boat<k>=name|ships|tonnage`): the other boats' sinkings over the
//!   career, for the aces list (absent when there are none).
//!
//! The parts after `[patrol <n>]` are optional: a career without them gets the year's
//! default fit and a starting crew from the data (`CareerData::complete`).
//!
//! Format 1 is the base version (ADR 0021, "Development phase"): the layout may still change
//! without a new format until versioning starts. Career files from older development builds
//! (no header) are refused, not upgraded. Times are written `YYYY-MM-DDTHH:MM`. Unknown keys
//! are ignored; a newer format, a damaged or cut-off file and a save of another data profile
//! are refused.

use std::path::Path;

use opensh_save::{DocSection, Kind, SaveDoc, Schema};
pub use opensh_save::{SaveError, SaveProfile};

use crate::awards::Decoration;
use crate::barracks::{Barracks, Crewman, Medal, Tokens};
use crate::career::{
    Career, CareerEnd, CrewCount, Kill, KillKind, KillSide, LogEntry, LogEvent, PatrolOrders,
    PatrolRecord,
};
use crate::refit::{BoatFit, GunPos, Slot};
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

/// The `Ended` value of a career end (empty: the career goes on).
pub fn end_name(end: Option<&CareerEnd>) -> &'static str {
    match end {
        None => "",
        Some(CareerEnd::WarOver) => "war over",
        Some(CareerEnd::Dismissed) => "dismissed",
        Some(CareerEnd::BoatLost) => "boat lost",
        Some(CareerEnd::Captured) => "captured",
        Some(CareerEnd::Rescued) => "rescued",
    }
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
        .set("Hull", clean(&c.hull))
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
        .set("RefitDays", c.refit_days)
        .set("Arrived", iso(c.arrived))
        .set("FlotillaSince", iso(c.flotilla_since))
        .set("Planned", iso(c.planned))
        .set("Patrols", c.patrols.len())
        .set("Ended", end_name(c.ended.as_ref()));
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
    fit_to_doc(&c.fit, doc.section_mut("fit"));
    barracks_to_doc(&c.barracks, &mut doc);
    let a = doc.section_mut("awards");
    for (k, d) in c.decorations.iter().enumerate() {
        a.set(
            &format!("Decoration{k}"),
            format!("{}|{}", d.index, iso(d.at)),
        );
    }
    let l = doc.section_mut("log");
    for (k, e) in c.log.iter().enumerate() {
        l.set(&format!("Entry{k}"), log_line(e));
    }
    if !c.other_boats.is_empty() {
        let o = doc.section_mut("other boats");
        for (k, b) in c.other_boats.iter().enumerate() {
            o.set(
                &format!("Boat{k}"),
                format!("{}|{}|{}", b.name, b.ships, b.tonnage),
            );
        }
    }
    doc
}

fn fit_to_doc(f: &BoatFit, s: &mut DocSection) {
    if let Some(t) = f.tower {
        s.set("Tower", t);
    }
    for (p, g) in &f.guns {
        s.set(p.key(), g);
    }
    for (slot, v) in &f.equipment {
        s.set(slot.key(), v);
    }
    if let Some(e) = &f.emblem {
        s.set("Emblem", e);
    }
}

fn fit_from_doc(s: &DocSection) -> BoatFit {
    let mut f = BoatFit {
        tower: s.parse_opt("Tower").ok().flatten(),
        emblem: s
            .get("Emblem")
            .map(|e| e.trim().to_string())
            .filter(|e| !e.is_empty()),
        ..BoatFit::default()
    };
    for (k, v) in s.entries() {
        if let Some(p) = GunPos::from_key(k)
            && let Ok(g) = v.trim().parse()
        {
            f.guns.insert(p, g);
        } else if let Some(slot) = Slot::from_key(k)
            && let Ok(i) = v.trim().parse()
        {
            f.equipment.insert(slot, i);
        }
    }
    f
}

fn list<T: std::fmt::Display>(v: &[T]) -> String {
    v.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

fn parse_list<T: std::str::FromStr>(v: Option<&str>) -> Vec<T> {
    v.unwrap_or("")
        .split(',')
        .filter_map(|x| x.trim().parse().ok())
        .collect()
}

fn man_to_doc(m: &Crewman, s: &mut DocSection) {
    s.set("Name", clean(&m.name))
        .set("Grade", m.grade)
        .set("Experience", m.experience)
        .set("Patrols", m.patrols)
        .set("Qualifications", list(&m.qualifications))
        .set(
            "Medals",
            list(&m.medals.iter().map(|x| x.code()).collect::<Vec<_>>()),
        )
        .set("Compartment", m.compartment)
        .set("Wounded", u8::from(m.wounded))
        .set(
            "WoundedAt",
            m.wounded_at.map_or(String::new(), |p| p.to_string()),
        )
        .set("HpBonus", m.hp_bonus)
        .set("MoraleBonus", m.morale_bonus)
        .set("FatigueBonus", m.fatigue_bonus)
        .set(
            "QualifiedAt",
            m.qualified_at.map_or(String::new(), |p| p.to_string()),
        )
        .set("Head", m.head);
}

fn man_from_doc(id: u32, s: &DocSection) -> Crewman {
    Crewman {
        id,
        name: s.get("Name").unwrap_or("").to_string(),
        grade: or(s, "Grade", 0),
        experience: or(s, "Experience", 0.0),
        patrols: or(s, "Patrols", 0),
        qualifications: parse_list(s.get("Qualifications")),
        medals: parse_list::<u8>(s.get("Medals"))
            .into_iter()
            .filter_map(Medal::from_code)
            .collect(),
        compartment: or(s, "Compartment", -1),
        wounded: or(s, "Wounded", 0u8) != 0,
        wounded_at: s.parse_opt("WoundedAt").ok().flatten(),
        hp_bonus: or(s, "HpBonus", 0.0),
        morale_bonus: or(s, "MoraleBonus", 0.0),
        fatigue_bonus: or(s, "FatigueBonus", 0.0),
        qualified_at: s.parse_opt("QualifiedAt").ok().flatten(),
        head: or(s, "Head", 0),
    }
}

fn barracks_to_doc(b: &Barracks, doc: &mut SaveDoc) {
    doc.section_mut("barracks")
        .set("Tier", b.tier)
        .set("NextId", b.next_id)
        .set("Promotions", b.tokens.promotions)
        .set(
            "Medals",
            b.tokens
                .medals
                .iter()
                .map(|(m, n)| format!("{}x{n}", m.code()))
                .collect::<Vec<_>>()
                .join(","),
        );
    for m in &b.men {
        man_to_doc(m, doc.section_mut(&format!("man {}", m.id)));
    }
    for m in &b.recruits {
        man_to_doc(m, doc.section_mut(&format!("recruit {}", m.id)));
    }
}

fn barracks_from_doc(doc: &SaveDoc) -> Barracks {
    let mut b = Barracks::default();
    if let Some(s) = doc.section("barracks") {
        b.tier = or(s, "Tier", 1);
        b.next_id = or(s, "NextId", 0);
        b.tokens = Tokens {
            promotions: or(s, "Promotions", 0),
            medals: s
                .get("Medals")
                .unwrap_or("")
                .split(',')
                .filter_map(|v| {
                    let (m, n) = v.split_once('x')?;
                    Some((
                        Medal::from_code(m.trim().parse().ok()?)?,
                        n.trim().parse().ok()?,
                    ))
                })
                .collect(),
        };
    }
    for s in doc.sections() {
        let name = s.name.as_str();
        if let Some(id) = name.strip_prefix("man ").and_then(|n| n.parse().ok()) {
            b.men.push(man_from_doc(id, s));
        } else if let Some(id) = name.strip_prefix("recruit ").and_then(|n| n.parse().ok()) {
            b.recruits.push(man_from_doc(id, s));
        }
    }
    let top = b
        .men
        .iter()
        .chain(&b.recruits)
        .map(|m| m.id + 1)
        .max()
        .unwrap_or(0);
    b.next_id = b.next_id.max(top);
    b
}

fn log_line(e: &LogEntry) -> String {
    let f = match &e.event {
        LogEvent::Started => "started".to_string(),
        LogEvent::PatrolEnded { number, renown } => format!("patrol|{number}|{renown}"),
        LogEvent::Rank { level } => format!("rank|{level}"),
        LogEvent::Decorated { index } => format!("decorated|{index}"),
        LogEvent::Bought { item, price } => format!("bought|{}|{price}", clean(item)),
        LogEvent::Enlisted { name, price } => format!("enlisted|{}|{price}", clean(name)),
        LogEvent::Dismissed { name } => format!("dismissed|{}", clean(name)),
        LogEvent::Qualified {
            name,
            qualification,
        } => format!("qualified|{}|{qualification}", clean(name)),
        LogEvent::Promoted { name, grade } => format!("promoted|{}|{grade}", clean(name)),
        LogEvent::Medal { name, medal } => format!("medal|{}|{medal}", clean(name)),
        LogEvent::Lost { name } => format!("lost|{}", clean(name)),
        LogEvent::CrewEarned { promotions, medals } => {
            format!("earned|{promotions}|{medals}")
        }
        LogEvent::NewBoat { name } => format!("newboat|{}", clean(name)),
        LogEvent::Transferred { flotilla } => format!("transferred|{flotilla}"),
    };
    format!("{}|{f}", iso(e.at))
}

fn log_entry(v: &str) -> Option<LogEntry> {
    let c: Vec<&str> = v.split('|').collect();
    let at = CampaignTime::parse(c.first()?)?;
    let s = |i: usize| c.get(i).map(|x| x.to_string()).unwrap_or_default();
    let n = |i: usize| c.get(i).and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0);
    let event = match *c.get(1)? {
        "started" => LogEvent::Started,
        "patrol" => LogEvent::PatrolEnded {
            number: n(2) as u32,
            renown: n(3),
        },
        "rank" => LogEvent::Rank {
            level: n(2) as usize,
        },
        "decorated" => LogEvent::Decorated { index: n(2) as u8 },
        "bought" => LogEvent::Bought {
            item: s(2),
            price: n(3),
        },
        "enlisted" => LogEvent::Enlisted {
            name: s(2),
            price: n(3),
        },
        "dismissed" => LogEvent::Dismissed { name: s(2) },
        "qualified" => LogEvent::Qualified {
            name: s(2),
            qualification: n(3) as u8,
        },
        "promoted" => LogEvent::Promoted {
            name: s(2),
            grade: n(3) as u8,
        },
        "medal" => LogEvent::Medal {
            name: s(2),
            medal: n(3) as u8,
        },
        "lost" => LogEvent::Lost { name: s(2) },
        "earned" => LogEvent::CrewEarned {
            promotions: n(2) as u32,
            medals: n(3) as u32,
        },
        "newboat" => LogEvent::NewBoat { name: s(2) },
        "transferred" => LogEvent::Transferred {
            flotilla: n(2) as u32,
        },
        _ => return None,
    };
    Some(LogEntry { at, event })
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

/// The crew counts of the `Crew` key (`crew_text`: its text).
fn crew_count(c: &DocSection, crew_text: &str) -> Result<CrewCount, SaveError> {
    let crew: Vec<u32> = crew_text
        .split(',')
        .filter_map(|v| v.trim().parse().ok())
        .collect();
    Ok(match crew.as_slice() {
        [o, p, s] => CrewCount {
            officers: *o,
            petty: *p,
            seamen: *s,
        },
        _ => return Err(c.bad("Crew", crew_text)),
    })
}

/// The torpedo stock (`TypexCount`, comma separated).
fn torpedoes_of(c: &DocSection) -> Vec<(usize, u32)> {
    c.get("Torpedoes")
        .unwrap_or("")
        .split(',')
        .filter_map(|v| {
            let (t, n) = v.split_once('x')?;
            Some((t.trim().parse().ok()?, n.trim().parse().ok()?))
        })
        .collect()
}

/// The supply ranges (`type:from-to`, comma separated).
fn supply_of(c: &DocSection) -> Vec<(usize, u32, u32)> {
    c.get("Supply")
        .unwrap_or("")
        .split(',')
        .filter_map(|v| {
            let (t, r) = v.split_once(':')?;
            let (a, b) = r.split_once('-')?;
            Some((t.parse().ok()?, a.parse().ok()?, b.parse().ok()?))
        })
        .collect()
}

/// The decorations of the `awards` section.
fn decorations_of(doc: &SaveDoc) -> Vec<Decoration> {
    doc.section("awards")
        .map(|s| {
            (0..10_000)
                .map_while(|k| s.get(&format!("Decoration{k}")))
                .filter_map(|v| {
                    let (i, t) = v.split_once('|')?;
                    Some(Decoration {
                        index: i.trim().parse().ok()?,
                        at: CampaignTime::parse(t)?,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The log entries.
fn log_of(doc: &SaveDoc) -> Vec<LogEntry> {
    doc.section("log")
        .map(|s| {
            (0..100_000)
                .map_while(|k| s.get(&format!("Entry{k}")))
                .filter_map(log_entry)
                .collect()
        })
        .unwrap_or_default()
}

/// The other boats' standings.
fn other_boats_of(doc: &SaveDoc) -> Vec<crate::awards::OtherBoat> {
    doc.section("other boats")
        .map(|s| {
            (0..10_000)
                .map_while(|k| s.get(&format!("Boat{k}")))
                .filter_map(|v| {
                    let mut p = v.rsplitn(3, '|');
                    let tonnage = p.next()?.trim().parse().ok()?;
                    let ships = p.next()?.trim().parse().ok()?;
                    Some(crate::awards::OtherBoat {
                        name: p.next()?.to_string(),
                        ships,
                        tonnage,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// How the career ended, if it did.
fn ended_of(c: &DocSection) -> Option<CareerEnd> {
    match c.get("Ended").unwrap_or("") {
        "war over" => Some(CareerEnd::WarOver),
        "dismissed" => Some(CareerEnd::Dismissed),
        "boat lost" => Some(CareerEnd::BoatLost),
        "captured" => Some(CareerEnd::Captured),
        "rescued" => Some(CareerEnd::Rescued),
        _ => None,
    }
}

/// Reads a career from its sections (at the current format).
pub fn from_doc(doc: &SaveDoc) -> Result<Career, SaveError> {
    let c = doc.require("career")?;
    let crew_text = c.require("Crew")?;
    let crew = crew_count(c, crew_text)?;
    let torpedoes = torpedoes_of(c);
    let supply = supply_of(c);
    let n_patrols: u32 = or(c, "Patrols", 0);
    let patrols = (1..=n_patrols)
        .map(|n| {
            doc.require(&format!("patrol {n}"))
                .and_then(|s| patrol(s, n))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let date = time(c, "Date")?;
    let opt_time = |k: &str| c.get(k).and_then(CampaignTime::parse).unwrap_or(date);
    Ok(Career {
        refit_days: or(c, "RefitDays", 0),
        arrived: opt_time("Arrived"),
        flotilla_since: c
            .get("FlotillaSince")
            .and_then(CampaignTime::parse)
            .or_else(|| c.get("Started").and_then(CampaignTime::parse))
            .unwrap_or(date),
        planned: opt_time("Planned"),
        fit: doc.section("fit").map(fit_from_doc).unwrap_or_default(),
        barracks: barracks_from_doc(doc),
        decorations: decorations_of(doc),
        log: log_of(doc),
        other_boats: other_boats_of(doc),
        captain: c.get("Captain").unwrap_or("").to_string(),
        flotilla: c.parse("Flotilla")?,
        flotilla_string: or(c, "FlotillaString", 0),
        started: time(c, "Started")?,
        date,
        boat: pair_of(c, "Boat")?,
        boat_name: c.require("BoatName")?.to_string(),
        hull: c.get("Hull").unwrap_or("").to_string(),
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
        ended: ended_of(c),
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
mod tests;
