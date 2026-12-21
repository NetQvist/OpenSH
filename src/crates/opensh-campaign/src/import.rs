//! Importing a career of the original game (`documentation/campaign/career-import.md`): the
//! career folder the original writes in the player's documents (a folder per captain with
//! `Careers_<n>.cfg`, `Patrols_<n>.cfg` and `Crew_Career_<nn>.cfg`, text files in the
//! shared INI dialect; `notes/formats/career-files.md`) read into an OpenSH [`Career`].
//!
//! Carried over: the captain's name, rank, renown, flotilla, boat (type, version, name), the
//! date, the finished patrols (dates, grid, base, boat, orders carried out, hull, renown,
//! the ships sunk by count and tonnage), the fit (tower, guns, systems), the torpedo load,
//! the captain's decorations and the crew (names, grades, experience, patrols,
//! qualifications, compartments, medals, wounds). What the career cannot hold is listed in
//! the [`ImportReport`]. A patrol the original career had not finished is sailed again:
//! its departure and grid become the next orders.

use std::path::{Path, PathBuf};

use opensh_formats::ini::{Comments, Ini, Section};
use opensh_sim::crew::Health;
use opensh_sim::crew::data::parse_roster;

use crate::awards::{Decoration, MEDAL_COUNT};
use crate::barracks::{Barracks, Medal, start_tier};
use crate::career::{
    Career, CareerData, CareerEnd, CareerRules, Kill, KillKind, KillSide, LogEvent, PatrolRecord,
    TOP_RANK, WAR_END, departure_minute,
};
use crate::flotilla::year_month_of;
use crate::refit::BoatFit;
use crate::time::{CampaignTime, MINUTES_PER_DAY};
use opensh_sim::fit::{GunPos, Slot};

/// The career file of a career folder (`Careers_<n>.cfg`).
const CAREER_FILE: &str = "careers_";
/// The patrol history file (`Patrols_<n>.cfg`).
const PATROLS_FILE: &str = "patrols_";
/// The crew file (`Crew_Career_<nn>.cfg`).
const CREW_FILE: &str = "crew_career_";

/// Why a folder could not be imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    /// The folder holds no career file (`Careers_<n>.cfg` with a `[CAREER n]` section).
    NotACareer(String),
    /// A file could not be read.
    Io(String),
    /// No flotilla of the data matches the career's.
    NoFlotilla,
    /// No boat of the data matches the career's.
    NoBoat,
    /// The flotilla gives no orders on the career's date (no base, no grid).
    NoOrders,
}

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImportError::NotACareer(p) => write!(f, "{p}: no career file of the original"),
            ImportError::Io(e) => write!(f, "{e}"),
            ImportError::NoFlotilla => f.write_str("the career's flotilla is not in the data"),
            ImportError::NoBoat => f.write_str("the career's boat is not in the data"),
            ImportError::NoOrders => f.write_str("the flotilla gives no orders on that date"),
        }
    }
}

impl std::error::Error for ImportError {}

/// The files of a career folder of the original, parsed.
#[derive(Debug, Clone, Default)]
pub struct OriginalCareer {
    /// The folder's name (the captain's name).
    pub folder: String,
    /// `Careers_<n>.cfg`.
    pub career: Ini,
    /// `Patrols_<n>.cfg`, if present.
    pub patrols: Option<Ini>,
    /// `Crew_Career_<nn>.cfg`, if present.
    pub crew: Option<Ini>,
    /// Sub-folders (patrol saves of the original; not imported).
    pub subfolders: Vec<String>,
}

impl OriginalCareer {
    /// Reads a career folder.
    pub fn read(folder: &Path) -> Result<OriginalCareer, ImportError> {
        let io = |e: std::io::Error| ImportError::Io(format!("{}: {e}", folder.display()));
        let mut files: Vec<(String, PathBuf)> = Vec::new();
        let mut subfolders = Vec::new();
        for entry in std::fs::read_dir(folder).map_err(io)? {
            let entry = entry.map_err(io)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_dir() {
                subfolders.push(name);
            } else {
                files.push((name.to_ascii_lowercase(), entry.path()));
            }
        }
        files.sort();
        subfolders.sort();
        let find = |prefix: &str| {
            files
                .iter()
                .find(|(n, _)| n.starts_with(prefix) && n.ends_with(".cfg"))
                .map(|(_, p)| p.clone())
        };
        let read = |p: Option<PathBuf>| -> Result<Option<Vec<u8>>, ImportError> {
            p.map(|p| std::fs::read(&p).map_err(io)).transpose()
        };
        let not = || ImportError::NotACareer(folder.display().to_string());
        let career = read(find(CAREER_FILE))?.ok_or_else(not)?;
        let name = folder
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut c = OriginalCareer::from_bytes(
            &name,
            &career,
            read(find(PATROLS_FILE))?.as_deref(),
            read(find(CREW_FILE))?.as_deref(),
        )
        .ok_or_else(not)?;
        c.subfolders = subfolders;
        Ok(c)
    }

    /// The career of the files' bytes; `None` when the career file has no `[CAREER n]`.
    pub fn from_bytes(
        folder: &str,
        career: &[u8],
        patrols: Option<&[u8]>,
        crew: Option<&[u8]>,
    ) -> Option<OriginalCareer> {
        let parse = |b: &[u8]| Ini::parse(b, Comments::Inline);
        let c = OriginalCareer {
            folder: folder.to_string(),
            career: parse(career),
            patrols: patrols.map(parse),
            crew: crew.map(parse),
            subfolders: Vec::new(),
        };
        c.section().is_some().then_some(c)
    }

    /// The `[CAREER n]` section.
    fn section(&self) -> Option<&Section> {
        self.career
            .sections
            .iter()
            .find(|s| is_numbered(&s.name, "CAREER"))
    }

    /// The `[PATROL n]` sections by their number.
    fn patrol_sections(&self) -> Vec<&Section> {
        let mut p: Vec<&Section> = self
            .patrols
            .iter()
            .flat_map(|i| i.sections.iter())
            .filter(|s| is_numbered(&s.name, "PATROL"))
            .collect();
        p.sort_by_key(|s| s.int_or("PatrolNumber", 0));
        p
    }

    /// The captain's name (`PlayerName`, else the folder's).
    pub fn captain(&self) -> String {
        let name = self
            .section()
            .map(|s| s.text("PlayerName"))
            .unwrap_or_default();
        let name = name.trim();
        if name.is_empty() {
            self.folder.trim().to_string()
        } else {
            name.to_string()
        }
    }
}

/// `[<prefix> <number>]`.
fn is_numbered(name: &str, prefix: &str) -> bool {
    name.len() > prefix.len()
        && name[..prefix.len()].eq_ignore_ascii_case(prefix)
        && name[prefix.len()..].trim().parse::<u32>().is_ok()
}

/// What an import could not carry over, as `key=value` lines of the original's files with
/// a reason, and what it carried over on a reading of ours.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// Values not carried over.
    pub not_mapped: Vec<String>,
    /// Values carried over on an unverified reading.
    pub unverified: Vec<String>,
}

impl ImportReport {
    fn skip(&mut self, what: impl Into<String>) {
        self.not_mapped.push(what.into());
    }

    fn guess(&mut self, what: impl Into<String>) {
        self.unverified.push(what.into());
    }

    /// The report as text lines (keys and values are the files' own).
    pub fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        out.extend(
            self.not_mapped
                .iter()
                .map(|l| format!("not carried over: {l}")),
        );
        out.extend(self.unverified.iter().map(|l| format!("unverified: {l}")));
        out
    }
}

/// A patrol of the original's history.
struct OldPatrol {
    number: u32,
    start: CampaignTime,
    end: Option<CampaignTime>,
    section: Section,
}

fn time_of(s: &Section, prefix: &str) -> Option<CampaignTime> {
    let n = |k: &str| s.int_or(&format!("{prefix}{k}"), 0);
    let (y, m, d) = (n("Year"), n("Month"), n("Day"));
    if y <= 0 || m <= 0 || d <= 0 {
        return None;
    }
    CampaignTime::from_ymd_hm(
        y as i32,
        m as u32,
        d as u32,
        n("Hour").clamp(0, 23) as u32,
        n("Min").clamp(0, 59) as u32,
    )
}

/// A `Yes`/`true`/`1` value.
fn yes(s: &Section, key: &str) -> bool {
    s.get(key).is_some_and(|v| {
        v.eq_ignore_ascii_case("yes") || v.eq_ignore_ascii_case("true") || v == "1"
    })
}

/// The flotilla of a value of the files: a flotilla name string (`902`), else an index.
fn flotilla_of(data: &CareerData, v: i64) -> Option<usize> {
    let fl = &data.flotillas.flotillas;
    fl.iter()
        .position(|f| i64::from(f.string) == v)
        .or_else(|| usize::try_from(v).ok().filter(|&i| i < fl.len()))
}

/// The German name of a base by its name string (`751`).
fn base_name(data: &CareerData, string: i64) -> Option<String> {
    data.flotillas
        .flotillas
        .iter()
        .flat_map(|f| f.bases.iter())
        .find(|b| i64::from(b.string) == string)
        .map(|b| b.name.clone())
}

/// The keys of the tube and reserve places the career's torpedo load holds (as
/// `[SUBMARINE_AMMO<n>]`'s default load, without the year digit); the external and extra
/// places are reported.
const LOAD_KEYS: [&str; 3] = ["ForeTube", "ForeResIntern", "AftResIntern"];
const OTHER_LOAD_KEYS: [&str; 3] = ["ForeResExtern", "ForeResExtra", "AftResExtern"];
/// The aft tubes' places (`AftTubes<i>`): older career files leave them stale and keep the
/// aft tubes' torpedoes in bow reserve places ([`aft_tube_places`]), so they are dropped.
const AFT_TUBE_KEY: &str = "AftTubes";
/// The bow reserve key whose places hold the aft tubes' torpedoes.
const BOW_RESERVE_KEY: &str = "ForeResIntern";

/// The bow reserve places (`ForeResIntern<i>`, from 0) where older career files keep the aft
/// tubes' torpedoes, by the boat's type family (the `[SUBMARINE<n>]` index): a VII (1) its
/// third place, a IX (2) its third and fourth (*reference*); other types none.
fn aft_tube_places(family: usize) -> &'static [usize] {
    match family {
        1 => &[2],
        2 => &[2, 3],
        _ => &[],
    }
}

/// The torpedo type of place `i` of `key` (`ForeResIntern`, ...) in the default load of
/// `boat` in `year` (*data*: `Basic.cfg` `[SUBMARINE_AMMO<n>]` with that `Type` and
/// `Version`, the latest `Year<y>` row at or before `year`, else the first); `None` when the
/// data has no such place or it is empty.
fn default_place(
    data: &CareerData,
    boat: (usize, usize),
    year: i32,
    key: &str,
    i: usize,
) -> Option<usize> {
    let s = data.basic.sections.iter().find(|s| {
        s.name.to_ascii_uppercase().starts_with("SUBMARINE_AMMO")
            && s.num("Type").map(|v| v as usize) == Some(boat.0)
            && s.num("Version").map(|v| v as usize) == Some(boat.1)
    })?;
    let rows: Vec<(usize, i32)> = (0..16)
        .filter_map(|y| Some((y, s.num(&format!("Year{y}"))? as i32)))
        .collect();
    let (y, _) = rows
        .iter()
        .filter(|(_, ry)| *ry <= year)
        .max_by_key(|(_, ry)| *ry)
        .or_else(|| rows.first())?;
    let t = s.num(&format!("{key}{y}{i}"))?;
    (t >= 0.0).then_some(t as usize)
}

/// The career's torpedo load by type (type index, count): the tube and internal reserve
/// places of [`LOAD_KEYS`]. Older career files keep the aft tubes' torpedoes in the bow
/// reserve places of [`aft_tube_places`] and leave the `AftTubes<i>` places stale: those are
/// dropped (reported), the bow reserve places' own torpedoes, lost in the file, come from the
/// year's default load ([`default_place`]).
fn torpedo_load(
    data: &CareerData,
    s: &Section,
    boat: (usize, usize),
    year: i32,
    report: &mut ImportReport,
) -> Vec<(usize, u32)> {
    let mut counts: Vec<(usize, u32)> = Vec::new();
    let mut add = |t: usize| match counts.iter_mut().find(|(k, _)| *k == t) {
        Some((_, n)) => *n += 1,
        None => counts.push((t, 1)),
    };
    // Every place written, an empty one (negative) as `None`.
    let places = |key: &str| {
        (0..32)
            .map_while(|i| s.get_i64(&format!("{key}{i}")))
            .map(|t| usize::try_from(t).ok())
            .collect::<Vec<_>>()
    };
    for key in LOAD_KEYS {
        places(key).into_iter().flatten().for_each(&mut add);
    }
    let stale = places(AFT_TUBE_KEY);
    if !stale.is_empty() {
        report.skip(format!(
            "{AFT_TUBE_KEY}: {} places (older career files leave them stale; the aft tubes' \
             torpedoes are in the bow reserve places)",
            stale.len()
        ));
    }
    let written = places(BOW_RESERVE_KEY).len();
    for &i in aft_tube_places(boat.0).iter().filter(|&&i| i < written) {
        if let Some(t) = default_place(data, boat, year, BOW_RESERVE_KEY, i) {
            add(t);
            report.guess(format!(
                "{BOW_RESERVE_KEY}{i} as an aft tube's torpedo; the bow reserve place's own \
                 from the year's default load (type {t})"
            ));
        }
    }
    for key in OTHER_LOAD_KEYS {
        let p = places(key).into_iter().flatten().count();
        if p > 0 {
            report.skip(format!(
                "{key}: {p} torpedoes (no such places in the career)"
            ));
        }
    }
    counts.sort_unstable();
    counts
}

fn fit_of(s: &Section) -> BoatFit {
    let idx = |k: &str| s.get_i64(k).and_then(|v| u32::try_from(v).ok());
    BoatFit {
        tower: idx("Z01"),
        guns: GunPos::ALL
            .into_iter()
            .filter_map(|p| Some((p, idx(p.key())?)))
            .collect(),
        equipment: Slot::ALL
            .into_iter()
            .filter_map(|sl| Some((sl, idx(&format!("{}Upg", sl.key())).filter(|&v| v > 0)?)))
            .collect(),
        emblem: None,
    }
}

/// The most ships of one kind a patrol gives (merchants `MerchantShipsSunkNb`, warships
/// `WarShipsSunkNb`, the other ships `ShipsSunkNb` less those two; *ours*): a larger count,
/// as a damaged or edited file may hold, is clamped and reported, the kind's tonnage still
/// shared by the ships kept.
pub const KILL_COUNT_CAP: usize = 500;

/// The ships of a finished patrol, by count and tonnage (the files keep no names): one
/// entry per ship, the tonnage of its kind shared equally (*ours*); each count at most
/// [`KILL_COUNT_CAP`].
fn kills_of(s: &Section, at: CampaignTime, patrol: u32, report: &mut ImportReport) -> Vec<Kill> {
    let raw = |k: &str| s.int_or(k, 0).max(0);
    let mut clamp = |k: &str, v: i64, shown: i64| {
        let cap = KILL_COUNT_CAP as i64;
        if v > cap {
            report.skip(format!("patrol {patrol}: {k}={shown} (clamped to {cap})"));
        }
        v.min(cap) as usize
    };
    let t = |k: &str| s.float_or(k, 0.0).max(0.0);
    let (m, w, all) = (
        raw("MerchantShipsSunkNb"),
        raw("WarShipsSunkNb"),
        raw("ShipsSunkNb"),
    );
    let merchants = clamp("MerchantShipsSunkNb", m, m);
    let warships = clamp("WarShipsSunkNb", w, w);
    // The other ships: the total less merchants and warships as written, then clamped.
    let other = clamp(
        "ShipsSunkNb",
        all.saturating_sub(m.saturating_add(w)).max(0),
        all,
    );
    let other_tons =
        (t("TonnageSunk") - t("MerchantTonnageSunk") - t("WarshipTonnageSunk")).max(0.0);
    let mut out = Vec::new();
    for (count, tons, kind) in [
        (merchants, t("MerchantTonnageSunk"), KillKind::Merchant),
        (warships, t("WarshipTonnageSunk"), KillKind::Warship),
        (other, other_tons, KillKind::Other),
    ] {
        for _ in 0..count {
            out.push(Kill {
                class: String::new(),
                name: String::new(),
                kind,
                side: KillSide::Allied,
                tonnage: tons / count as f64,
                renown_awarded: 0.0,
                time: at,
                unit_type: None,
            });
        }
    }
    out
}

/// Patrol keys with no place in an OpenSH patrol record, reported when not zero.
const PATROL_EXTRA: [&str; 12] = [
    "PlanesDownNb",
    "OffDead",
    "PODead",
    "SeamenDead",
    "OffWounded",
    "POWounded",
    "SeamenWounded",
    "PromotionsNb",
    "NbMedalsUboat",
    "NbMedalsFront",
    "NbMedals2ndCross",
    "NbMedals1stCross",
];

/// Career keys of the boat's systems' damage, reported when not zero (the career starts
/// the next patrol repaired).
const SYSTEMS: [&str; 8] = [
    "AttackPeriscope",
    "ObservationPeriscope",
    "RadioAntenna",
    "Hydrophone",
    "Compressor",
    "MainPump",
    "FuelTank",
    "DeckGun",
];

/// A career file's `PlayerRank` as a captain's rank level: a whole number from 0 to
/// [`TOP_RANK`] (*ours*); any other value is not one (a new captain's file holds 10, whose
/// meaning is open).
pub(crate) fn rank_level(v: &str) -> Option<usize> {
    let r: f64 = v.trim().parse().ok()?;
    (r.fract() == 0.0 && (0.0..=TOP_RANK as f64).contains(&r)).then_some(r as usize)
}

/// An imported career's rank: the higher of the file's rank level (`file_rank`, none: 0) and
/// the band of the career's renown, by the rule of a rank test after a patrol (the renown
/// earned, or the balance where higher; [`Career::rank_renown`]).
pub(crate) fn imported_rank(
    rules: &CareerRules,
    file_rank: Option<usize>,
    renown_earned: f64,
    renown: f64,
) -> usize {
    rules.rank_after(file_rank.unwrap_or(0), renown_earned.max(renown))
}

/// Imports `old` into a career of `data`: `realism` and `seed` as a new career's. See the
/// module docs for what is carried over.
pub fn import(
    data: &CareerData,
    old: &OriginalCareer,
    realism: Vec<bool>,
    seed: u64,
) -> Result<(Career, ImportReport), ImportError> {
    let mut report = ImportReport::default();
    let cs = old
        .section()
        .ok_or_else(|| ImportError::NotACareer(old.folder.clone()))?;
    let patrols = old_patrols(old);
    let last = patrols.last();
    let open = last.filter(|p| p.end.is_none());
    let done: Vec<&OldPatrol> = patrols.iter().filter(|p| p.end.is_some()).collect();

    let nb_flot = cs.int_or("NbFlot", 0).max(0);
    let flotilla = current_flotilla(data, cs, last, nb_flot)?;

    // The boat: the career's, else the last patrol's.
    let boat = boat_of(data, cs)
        .or_else(|| last.and_then(|p| boat_of(data, &p.section)))
        .ok_or(ImportError::NoBoat)?;

    // The next departure: an open patrol sails again; else the career's date, else the
    // last return plus the stay in base (*ours*), at the career's hour of departure.
    let number = open.map_or(done.len() as u32 + 1, |p| p.number);
    let date = departure_date(data, cs, open, &done, number, seed)?;
    let started = patrols.first().map_or(date, |p| p.start);
    let (year, ..) = date.ymd_hm();
    let fl = data
        .flotillas
        .get(flotilla)
        .ok_or(ImportError::NoFlotilla)?;

    // The war is over for a career whose next departure falls on the war's last day or
    // later (as at a patrol's end): it ends as war over, with no orders.
    let (dy, dm, dd, ..) = date.ymd_hm();
    let after_war = (dy, dm, dd) >= WAR_END;
    let ended = (yes(cs, "WarOver") || after_war).then_some(CareerEnd::WarOver);
    if after_war && !yes(cs, "WarOver") {
        report.skip(format!(
            "the next departure {dy}-{dm:02}-{dd:02} (after the war's end: the career ends as \
             war over)"
        ));
    }
    let mut orders = data.orders(flotilla, number, date, boat, seed);
    if orders.is_none() && ended.is_none() {
        return Err(ImportError::NoOrders);
    }
    if let (Some(o), Some(grid)) = (
        orders.as_mut(),
        open.map(|p| p.section.text("PatrolArea"))
            .filter(|g| !g.trim().is_empty()),
    ) {
        o.grid = grid.trim().to_string();
    }
    if let Some(p) = open {
        report.skip(format!(
            "patrol {} (not finished in the original: it is the next patrol)",
            p.number
        ));
    }

    // Renown: the current renown; earned over the career: the finished patrols'
    // `DeltaRenown` (*ours*, unverified: the files keep no total, and the starting renown
    // may hold the academy's bonus).
    let renown = cs.float_or("Renown", 0.0);
    // The rank: the file's `PlayerRank` where it is a rank level, raised to the band of the
    // career's renown ([`imported_rank`]); any other value is reported.
    let file_rank = cs.get("PlayerRank").and_then(rank_level);
    if let Some(v) = cs.get("PlayerRank").filter(|_| file_rank.is_none()) {
        report.skip(format!(
            "PlayerRank={v} (not a rank level; the rank follows the renown)"
        ));
    }
    if let Some(v) = cs.get("Experience") {
        report.skip(format!("Experience={v} (the rank follows the renown)"));
    }

    let records = patrol_records(data, &done, boat, &mut report);
    let renown_earned = records.iter().map(|r| r.renown).sum::<f64>().max(0.0);

    let (fit, torpedoes) = fit_and_load(data, cs, boat, year, &mut report);

    let decorations = decorations_of(cs, date, &mut report);
    let flotilla_since = flotilla_since_of(cs, nb_flot, started);

    if yes(cs, "Finished") && ended.is_none() {
        report.skip("Finished=true (the career is imported as going on)");
    }

    let arrived = done.last().and_then(|p| p.end).unwrap_or(date);
    let mut c = Career {
        captain: old.captain(),
        flotilla,
        flotilla_string: fl.string,
        started,
        date,
        boat,
        boat_name: data.rules.boat_name(boat),
        hull: last
            .map(|p| p.section.text("SubName").trim().to_string())
            .unwrap_or_default(),
        renown,
        renown_earned,
        rank: imported_rank(&data.rules, file_rank, renown_earned, renown),
        crew: data
            .rules
            .boats
            .get(boat.0)
            .map(|b| b.crew_max)
            .unwrap_or_default(),
        patrols: records,
        orders: orders.filter(|_| ended.is_none()),
        torpedoes,
        supply: fl
            .entry_at(year_month_of(date))
            .map(|e| e.torpedoes.clone())
            .unwrap_or_default(),
        realism,
        seed,
        ended,
        fit,
        refit_days: 0,
        arrived,
        flotilla_since,
        planned: date,
        barracks: Barracks::default(),
        decorations,
        log: Vec::new(),
        // No career-wide state is seeded from the files (a pack's crew record 1 included).
        last_tanker: None,
        ironman: false,
        patrol_deaths: 0,
    };
    log_patrols(&mut c, started);
    import_crew(data, old, &mut c, started, &mut report);
    data.complete(&mut c);
    Ok((c, report))
}

/// The log of the imported career: the start and each finished patrol.
fn log_patrols(c: &mut Career, started: CampaignTime) {
    c.log_at(started, LogEvent::Started);
    for p in c.patrols.clone() {
        c.log_at(
            p.end,
            LogEvent::PatrolEnded {
                number: p.number,
                renown: p.renown,
            },
        );
    }
}

/// The flotilla: the career's current one, the last patrol's, the history's last.
fn current_flotilla(
    data: &CareerData,
    cs: &Section,
    last: Option<&OldPatrol>,
    nb_flot: i64,
) -> Result<usize, ImportError> {
    [
        cs.get_i64("CrtFlotilla").filter(|&v| v >= 0),
        last.and_then(|p| p.section.get_i64("Flotilla")),
        (nb_flot > 0).then(|| cs.int_or(&format!("Flotilla{}", nb_flot - 1), -1)),
    ]
    .into_iter()
    .flatten()
    .find_map(|v| flotilla_of(data, v))
    .ok_or(ImportError::NoFlotilla)
}

/// The next departure: an open patrol sails again; else the career's date, else the
/// last return plus the stay in base (*ours*), at the career's hour of departure.
fn departure_date(
    data: &CareerData,
    cs: &Section,
    open: Option<&OldPatrol>,
    done: &[&OldPatrol],
    number: u32,
    seed: u64,
) -> Result<CampaignTime, ImportError> {
    Ok(match open {
        Some(p) => p.start,
        None => {
            let day = time_of(cs, "Crt")
                .or_else(|| {
                    let end = done.last()?.end?;
                    Some(CampaignTime(
                        end.0 + i64::from(data.rules.base_days()) * MINUTES_PER_DAY,
                    ))
                })
                .ok_or(ImportError::NoOrders)?;
            let day = day.0.div_euclid(MINUTES_PER_DAY) * MINUTES_PER_DAY;
            CampaignTime(day + departure_minute(seed, number))
        }
    })
}

/// Fit and load.
fn fit_and_load(
    data: &CareerData,
    cs: &Section,
    boat: (usize, usize),
    year: i32,
    report: &mut ImportReport,
) -> (BoatFit, Vec<(usize, u32)>) {
    let mut fit = fit_of(cs);
    if fit == BoatFit::default() {
        fit = data.year_fit(boat, year);
    }
    let mut torpedoes = torpedo_load(data, cs, boat, year, report);
    if torpedoes.is_empty() {
        torpedoes = data.rules.default_load(boat, year);
    }
    for key in SYSTEMS {
        let v = cs.float_or(key, 0.0);
        if v != 0.0 {
            report.skip(format!("{key}={v} (systems are repaired in base)"));
        }
    }
    (fit, torpedoes)
}

/// The crew file's men, if the career has one, and the notes of what was left behind.
fn import_crew(
    data: &CareerData,
    old: &OriginalCareer,
    c: &mut Career,
    started: CampaignTime,
    report: &mut ImportReport,
) {
    if let Some(ini) = &old.crew {
        c.barracks = crew_of(
            data,
            ini,
            c.boat.0,
            start_tier(started.ymd_hm().0),
            c.patrols.len(),
            report,
        );
        if !c.barracks.men.is_empty() {
            c.sync_crew_count();
        }
    } else {
        report.skip("no crew file: the flotilla's starting crew");
    }
    for f in &old.subfolders {
        report.skip(format!("{f}/ (a patrol save of the original)"));
    }
}

/// The career's patrol sections that have a number and a start, in file order.
fn old_patrols(old: &OriginalCareer) -> Vec<OldPatrol> {
    old.patrol_sections()
        .into_iter()
        .filter_map(|s| {
            Some(OldPatrol {
                number: u32::try_from(s.int_or("PatrolNumber", 0)).ok()? + 1,
                start: time_of(s, "Start")?,
                end: time_of(s, "End"),
                section: s.clone(),
            })
        })
        .collect()
}

/// The boat `s` names (`SubType`, `SubVersion`) if the rules have it.
fn boat_of(data: &CareerData, s: &Section) -> Option<(usize, usize)> {
    let t = usize::try_from(s.get_i64("SubType")?).ok()?;
    let v = usize::try_from(s.get_i64("SubVersion")?).ok()?;
    data.rules.boats.get(t)?.versions.get(v)?;
    Some((t, v))
}

/// Patrol history: a record per finished patrol.
fn patrol_records(
    data: &CareerData,
    done: &[&OldPatrol],
    boat: (usize, usize),
    report: &mut ImportReport,
) -> Vec<PatrolRecord> {
    let records: Vec<PatrolRecord> = done
        .iter()
        .map(|p| {
            let s = &p.section;
            let end = p.end.unwrap_or(p.start);
            let pboat = boat_of(data, s).unwrap_or(boat);
            for key in PATROL_EXTRA {
                let v = s.float_or(key, 0.0);
                if v != 0.0 {
                    report.skip(format!("patrol {}: {key}={v}", p.number));
                }
            }
            PatrolRecord {
                number: p.number,
                start: p.start,
                end,
                grid: s.text("PatrolArea").trim().to_string(),
                base: base_name(data, s.int_or("EndLocation", -1)).unwrap_or_default(),
                boat: data.rules.boat_name(pboat),
                objectives: (
                    yes(s, "ReachGridObjCompleted"),
                    yes(s, "PatrolGridObjCompleted"),
                ),
                kills: kills_of(s, end, p.number, report),
                renown: s.float_or("DeltaRenown", 0.0),
                hull: (s.float_or("HullIntegrity", 100.0) / 100.0).clamp(0.0, 1.0),
                // The imported file does not say how many men died on a patrol.
                deaths: 0,
                completed: true,
            }
        })
        .collect();
    if !records.is_empty() {
        report.guess("DeltaRenown as each patrol's renown and the renown earned");
    }
    records
}

/// The captain's decorations (`Medal<k>`: a `MedalScore` index, *ours*).
fn decorations_of(cs: &Section, date: CampaignTime, report: &mut ImportReport) -> Vec<Decoration> {
    let mut decorations = Vec::new();
    for k in 0..10 {
        let Some(v) = cs.get_i64(&format!("Medal{k}")).filter(|&v| v >= 0) else {
            continue;
        };
        match u8::try_from(v)
            .ok()
            .filter(|&i| usize::from(i) < MEDAL_COUNT)
        {
            Some(index) => {
                decorations.push(Decoration { index, at: date });
                report.guess(format!("Medal{k}={v} as decoration {index}"));
            }
            None => report.skip(format!("Medal{k}={v}")),
        }
    }
    decorations
}

/// Since when in the flotilla: the history's last entry.
fn flotilla_since_of(cs: &Section, nb_flot: i64, started: CampaignTime) -> CampaignTime {
    (nb_flot > 0)
        .then(|| {
            let k = nb_flot - 1;
            let n = |p: &str| cs.int_or(&format!("{p}InFlotilla{k}"), 0);
            let (y, m, d) = (n("StartYear"), n("StartMonth"), n("StartDay"));
            (y > 0 && m > 0 && d > 0)
                .then(|| CampaignTime::from_ymd_hm(y as i32, m as u32, d as u32, 0, 0))
                .flatten()
        })
        .flatten()
        .unwrap_or(started)
}

/// The decoration a roster's medal number names (twoteam/crew_spec_two_team.md 5.3 (A), texts
/// D: menu strings 330-338): 0 Iron Cross second class, 1 first class, 2 German Cross in
/// Gold, 3 Knight's Cross, 4 and 5 its Oak Leaves grades (no medal of ours), 6 U-Boat Front
/// Clasp, 7 U-Boat War Badge, 8 Wound Badge.
fn medal_of_index(index: i64) -> Option<Medal> {
    Some(match index {
        0 => Medal::IronCross2,
        1 => Medal::IronCross1,
        2 => Medal::GermanCross,
        3 => Medal::KnightsCross,
        6 => Medal::FrontClasp,
        7 => Medal::Badge,
        8 => Medal::Wound,
        _ => return None,
    })
}

/// The crew of the career's crew file (the data rosters' form, `[CREW_MEMBER_n]`),
/// placed as a new career's crew; medals (`MedalsInx<k>`: place k holds the number k, the award
/// names' order, menu strings 330-338, [`medal_of_index`]) with what each gives
/// (`Crewman::add_medal_bonuses`, as an award) and the last patrol's wounds carried over.
fn crew_of(
    data: &CareerData,
    ini: &Ini,
    boat_type: usize,
    tier: u8,
    patrols: usize,
    report: &mut ImportReport,
) -> Barracks {
    let mut entries = parse_roster(ini, &data.crew.crew);
    if data.pack_careers {
        skip_pack_record(ini, &mut entries, report);
    }
    let mut pending = 0u32;
    let b = Barracks::from_entries(&entries, &data.crew, boat_type, tier, |e, man| {
        let Some(s) = ini.section(&format!("CREW_MEMBER_{}", e.member.roster_slot)) else {
            return;
        };
        man.head = s.int_or("HeadIdx", 0);
        for k in 0..9 {
            // Place k holds the number k, or -1: a number in another place counts for
            // nothing (twoteam/crew_spec_two_team.md 5.3 (A), round 5).
            let Some(v) = s.get_i64(&format!("MedalsInx{k}")).filter(|&v| v == k) else {
                continue;
            };
            if let Some(m) = medal_of_index(v) {
                man.medals.push(m);
                man.add_medal_bonuses(m, &data.crew.medals);
            }
        }
        if yes(s, "WasWounded") || e.member.health == Health::Wounded {
            man.wounded = true;
            man.wounded_at = Some(patrols as u32);
        }
        pending += u32::from(yes(s, "Prom"))
            + (0..9)
                .map(|k| {
                    u32::from(yes(s, &format!("Medal{k}"))) + u32::from(yes(s, &format!("Qual{k}")))
                })
                .sum::<u32>();
    });
    if pending > 0 {
        report.skip(format!(
            "{pending} pending crew promotions, medals and qualifications"
        ));
    }
    let named = entries.len();
    if named > b.men.len() {
        report.skip(format!(
            "{} men of the crew file not aboard (no compartment or over the boat's complement)",
            named - b.men.len()
        ));
    }
    b
}

/// The crew file's record that pack careers use for career state ([`CareerData::pack_careers`]).
const PACK_STATE_RECORD: u32 = 1;

/// A pack career's crew file: record [`PACK_STATE_RECORD`] holds the pack's career state
/// (headquarters' tonnage, the pack episode, the oxygen deficit, the tanker's day; a grid in
/// its name), not a man. It is dropped from `entries` and its values are reported; nothing
/// of it is carried over (the imported career starts with no such state).
fn skip_pack_record(
    ini: &Ini,
    entries: &mut Vec<opensh_sim::crew::data::RosterEntry>,
    report: &mut ImportReport,
) {
    entries.retain(|e| e.member.roster_slot != PACK_STATE_RECORD);
    let Some(s) = ini.section(&format!("CREW_MEMBER_{PACK_STATE_RECORD}")) else {
        return;
    };
    // The values a blank record does not hold: text, and numbers other than 0 and -1.
    let held: Vec<String> = s
        .pairs()
        .into_iter()
        .filter(|(_, v)| {
            let v = v.trim();
            !v.is_empty()
                && !v.eq_ignore_ascii_case("no")
                && v.parse::<f64>().map_or(true, |x| {
                    x.abs() > f64::EPSILON && (x + 1.0).abs() > f64::EPSILON
                })
        })
        .map(|(k, v)| format!("{k}={}", v.trim()))
        .collect();
    if !held.is_empty() {
        report.skip(format!(
            "CREW_MEMBER_{PACK_STATE_RECORD}: {} (the pack's career state, not a man)",
            held.join(", ")
        ));
    }
}

/// The career folders under `roots`: each root itself, `<root>/<name>`,
/// `<root>/Careers/<name>`, `<root>/data/cfg/Careers/<name>` and
/// `<root>/<any>/data/cfg/Careers/<name>` (the original's user-data folder in the
/// documents) holding a `Careers_<n>.cfg`; sorted, without repeats.
pub fn find_careers(roots: &[PathBuf]) -> Vec<PathBuf> {
    fn dirs(p: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(p)
            .map(|r| {
                r.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect()
            })
            .unwrap_or_default()
    }
    fn child(p: &Path, name: &str) -> Option<PathBuf> {
        dirs(p).into_iter().find(|d| {
            d.file_name()
                .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))
        })
    }
    fn careers_in(p: &Path) -> Vec<PathBuf> {
        let Some(c) = child(p, "data")
            .and_then(|d| child(&d, "cfg"))
            .and_then(|d| child(&d, "Careers"))
        else {
            return Vec::new();
        };
        dirs(&c)
    }
    let is_career = |p: &Path| {
        std::fs::read_dir(p).is_ok_and(|r| {
            r.flatten().any(|e| {
                let n = e.file_name().to_string_lossy().to_ascii_lowercase();
                n.starts_with(CAREER_FILE) && n.ends_with(".cfg") && e.path().is_file()
            })
        })
    };
    let mut out = Vec::new();
    for root in roots {
        let mut candidates = vec![root.clone()];
        candidates.extend(dirs(root));
        if let Some(c) = child(root, "Careers") {
            candidates.extend(dirs(&c));
        }
        candidates.extend(careers_in(root));
        for d in dirs(root) {
            candidates.extend(careers_in(&d));
        }
        out.extend(candidates.into_iter().filter(|p| is_career(p)));
    }
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests;
