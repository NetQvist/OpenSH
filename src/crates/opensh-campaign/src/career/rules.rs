//! The career rules read from `Basic.cfg`, the boat types and default loads, and the
//! constants of the patrol cycle.

use opensh_formats::ini::{Comments, Ini, Section};
use opensh_vfs::Vfs;

use crate::time::MINUTES_PER_DAY;

pub const BASIC_CFG: &str = "data/Cfg/Basic.cfg";
/// Hours on station of the patrol objective (observed "Patrol grid AN47 for 24 hours").
pub const STATION_HOURS: u32 = 24;
/// A patrol ends when the boat comes within this distance of its base's departure point,
/// surfaced, after it has been farther than twice the distance (map metres; *ours*).
pub const BASE_RADIUS_M: f64 = 8_000.0;
/// The minute of the day (0..1440) patrol `number` leaves the base: a seeded dice roll of
/// hour and minute, any time of day or night (the owner, 2026-12-12, from play; no other
/// rule). Deterministic in the career seed and the patrol number.
pub fn departure_minute(seed: u64, number: u32) -> i64 {
    use opensh_core::rng::{GOLDEN, splitmix64};
    let z = splitmix64(seed ^ u64::from(number).wrapping_mul(GOLDEN));
    (z % MINUTES_PER_DAY as u64) as i64
}
/// A new career's boat name: one of its flotilla entry's names, drawn evenly from the
/// career's seed (*ours*: the observed career got the second of three; empty without names).
pub fn hull_of(names: &[String], seed: u64) -> String {
    use opensh_core::rng::{GOLDEN, splitmix64};
    if names.is_empty() {
        return String::new();
    }
    let z = splitmix64(seed.wrapping_add(GOLDEN));
    names[(z % names.len() as u64) as usize].clone()
}
/// The war ends in May 1945 whatever the start (`notes/manual/career.md`).
pub const WAR_END: (i32, u32, u32) = (1945, 5, 8);
/// Torpedo designations by `[TORPEDO_TYPE<n>]` index (the file's section comments).
pub const TORPEDO_NAMES: [&str; 11] = [
    "T I (G7a)",
    "T I FaT I",
    "T II (G7e)",
    "T III (G7e)",
    "T III FaT II",
    "T IV (G7es)",
    "T V (G7es)",
    "T I LuT I",
    "T III LuT II",
    "T XI (G7es)",
    "type 10",
];

/// The torpedo name of a type index.
pub fn torpedo_name(t: usize) -> String {
    TORPEDO_NAMES
        .get(t)
        .map_or_else(|| format!("type {t}"), |s| (*s).to_string())
}

/// Crew counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CrewCount {
    /// Officers.
    pub officers: u32,
    /// Petty officers.
    pub petty: u32,
    /// Seamen.
    pub seamen: u32,
}

/// A boat type of `Basic.cfg` `[SUBMARINE<n>]`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoatType {
    /// Version names (`IIA`, `IID`).
    pub versions: Vec<String>,
    /// Maximum crew.
    pub crew_max: CrewCount,
    /// Days in base between patrols.
    pub days_in_base: Option<u32>,
}

/// The default torpedo load of one boat version by year (`[SUBMARINE_AMMO<n>]`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DefaultLoad {
    /// Boat type and version.
    pub boat: (usize, usize),
    /// (year, torpedo type index of every tube and internal reload).
    pub years: Vec<(i32, Vec<usize>)>,
}

/// The career rules of `Basic.cfg`.
#[derive(Debug, Clone, PartialEq)]
pub struct CareerRules {
    /// `[RENOWN] RenownReachGridObjCompleted`.
    pub reach_grid: f64,
    /// `[RENOWN] RenownPatrolGridObjCompleted`.
    pub patrol_grid: f64,
    /// `[RENOWN] CompletedPatrol`.
    pub completed_patrol: f64,
    /// Kill multipliers by side: neutral, allied (the enemy), axis (own side).
    pub side_multiplier: [f64; 3],
    /// `[RENOWN] WrongShipSunk`: flat deduction per own-side ship sunk (*ours*: the
    /// trigger; the data names no case).
    pub wrong_ship: f64,
    /// `[RENOWN] EndCampaign`: the career ends at or below this renown.
    pub end_campaign: f64,
    /// `[TIME] NbDaysInBase`.
    pub days_in_base: u32,
    /// `[TIME] NbPatrolsInFlotilla`: patrols before a transfer is approved.
    pub patrols_in_flotilla: u32,
    /// `[TIME] NbMonthsInFlotilla`: months before a transfer is approved.
    pub months_in_flotilla: u32,
    /// Whether `patrols_in_flotilla` / `months_in_flotilla` hold back a transfer (*ours*:
    /// the reading of those keys; the profile's `[CAREER] TransferService`: off in stock,
    /// where the owner (2026-12-14) knows no waiting period although its `Basic.cfg` has
    /// the keys, 3 and 6). Set from the game's profile ([`set_transfer_service`]).
    pub transfer_service: bool,
    /// `[PLAYER_RENOWN] RankLevel0..`: renown earned for each rank level.
    pub rank_levels: Vec<f64>,
    /// Boat types.
    pub boats: Vec<BoatType>,
    /// Default torpedo loads.
    pub loads: Vec<DefaultLoad>,
}

/// The running profile's `[CAREER] TransferService` ([`CareerRules::transfer_service`]);
/// true until the game sets it.
static TRANSFER_SERVICE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Sets whether the service keys hold back transfers in the running profile (the game, at
/// start-up from the profile's `[CAREER] TransferService`).
pub fn set_transfer_service(on: bool) {
    TRANSFER_SERVICE.store(on, std::sync::atomic::Ordering::Relaxed);
}

fn transfer_service() -> bool {
    TRANSFER_SERVICE.load(std::sync::atomic::Ordering::Relaxed)
}

impl Default for CareerRules {
    /// The stock values (`notes/content/rules/career.md`) for data without `Basic.cfg`.
    fn default() -> Self {
        CareerRules {
            reach_grid: 500.0,
            patrol_grid: 200.0,
            completed_patrol: 100.0,
            side_multiplier: [-1.0, 1.0, -10.0],
            wrong_ship: -5000.0,
            end_campaign: -5000.0,
            days_in_base: 28,
            patrols_in_flotilla: 3,
            months_in_flotilla: 6,
            transfer_service: transfer_service(),
            rank_levels: vec![0.0, 5000.0, 15000.0, 25000.0],
            boats: Vec::new(),
            loads: Vec::new(),
        }
    }
}

impl CareerRules {
    /// Reads `Basic.cfg` (stock defaults for what is missing).
    pub fn load(vfs: &Vfs) -> CareerRules {
        match vfs.read(BASIC_CFG) {
            Ok(b) => CareerRules::parse(&Ini::parse(&b, Comments::Inline)),
            Err(e) => {
                tracing::warn!(path = BASIC_CFG, %e, "career rules not read; stock values");
                CareerRules::default()
            }
        }
    }

    /// From the parsed `Basic.cfg`.
    pub fn parse(basic: &Ini) -> CareerRules {
        let mut r = CareerRules::default();
        if let Some(s) = basic.section("RENOWN") {
            r.reach_grid = s.num("RenownReachGridObjCompleted").unwrap_or(r.reach_grid);
            r.patrol_grid = s
                .num("RenownPatrolGridObjCompleted")
                .unwrap_or(r.patrol_grid);
            r.completed_patrol = s.num("CompletedPatrol").unwrap_or(r.completed_patrol);
            r.end_campaign = s.num("EndCampaign").unwrap_or(r.end_campaign);
            r.wrong_ship = s.num("WrongShipSunk").unwrap_or(r.wrong_ship);
            for (i, k) in ["NEUTRAL", "ALLIED", "AXIS"].iter().enumerate() {
                r.side_multiplier[i] = s.num(k).unwrap_or(r.side_multiplier[i]);
            }
        }
        if let Some(s) = basic.section("PLAYER_RENOWN") {
            let levels: Vec<f64> = (0..16)
                .map_while(|k| s.num(&format!("RankLevel{k}")))
                .collect();
            if !levels.is_empty() {
                r.rank_levels = levels;
            }
        }
        if let Some(s) = basic.section("TIME") {
            if let Some(n) = s.num("NbPatrolsInFlotilla") {
                r.patrols_in_flotilla = n.max(0.0) as u32;
            }
            if let Some(n) = s.num("NbMonthsInFlotilla") {
                r.months_in_flotilla = n.max(0.0) as u32;
            }
        }
        if let Some(d) = basic
            .section("TIME")
            .and_then(|s| s.num("NbDaysInBase"))
            .filter(|d| *d > 0.0)
        {
            r.days_in_base = d as u32;
        }
        r.boats = (0..16)
            .map_while(|t| basic.section(&format!("SUBMARINE{t}")))
            .map(|s| BoatType {
                versions: (0..16)
                    .map_while(|v| s.value(&format!("Name{v}")).map(str::to_string))
                    .collect(),
                crew_max: CrewCount {
                    officers: s.num("NrMaxOff").unwrap_or(0.0) as u32,
                    petty: s.num("NrMaxPO").unwrap_or(0.0) as u32,
                    seamen: s.num("NrMaxSeamen").unwrap_or(0.0) as u32,
                },
                days_in_base: s
                    .num("DaysSpentInBase")
                    .filter(|d| *d > 0.0)
                    .map(|d| d as u32),
            })
            .collect();
        r.loads = (0..32)
            .map_while(|n| basic.section(&format!("SUBMARINE_AMMO{n}")))
            .map(default_load)
            .collect();
        r
    }

    /// The version name of a boat (`VIIC`), `?` when unknown.
    pub fn boat_name(&self, boat: (usize, usize)) -> String {
        self.boats
            .get(boat.0)
            .and_then(|b| b.versions.get(boat.1))
            .cloned()
            .unwrap_or_else(|| "?".into())
    }

    /// Days in base between patrols for a boat: the boat's `DaysSpentInBase`, else
    /// `[TIME] NbDaysInBase`.
    pub fn base_days(&self, boat: (usize, usize)) -> u32 {
        self.boats
            .get(boat.0)
            .and_then(|b| b.days_in_base)
            .unwrap_or(self.days_in_base)
    }

    /// The rank level (0 = the first) for renown earned over the career.
    pub fn rank_level(&self, earned: f64) -> usize {
        self.rank_levels
            .iter()
            .rposition(|&l| earned >= l)
            .unwrap_or(0)
    }

    /// The default torpedo load of a boat in `year` (the latest year row at or before it,
    /// else the first): torpedo type index → count.
    pub fn default_load(&self, boat: (usize, usize), year: i32) -> Vec<(usize, u32)> {
        let Some(load) = self.loads.iter().find(|l| l.boat == boat) else {
            return Vec::new();
        };
        let row = load
            .years
            .iter()
            .filter(|(y, _)| *y <= year)
            .max_by_key(|(y, _)| *y)
            .or_else(|| load.years.first());
        let mut counts: Vec<(usize, u32)> = Vec::new();
        for &t in row.map(|(_, t)| t.as_slice()).unwrap_or(&[]) {
            match counts.iter_mut().find(|(k, _)| *k == t) {
                Some((_, n)) => *n += 1,
                None => counts.push((t, 1)),
            }
        }
        counts.sort_unstable();
        counts
    }
}

fn default_load(s: &Section) -> DefaultLoad {
    let boat = (
        s.num("Type").unwrap_or(0.0) as usize,
        s.num("Version").unwrap_or(0.0) as usize,
    );
    let years = (0..16)
        .filter_map(|y| {
            let year = s.num(&format!("Year{y}"))? as i32;
            let mut types = Vec::new();
            for key in ["ForeTube", "AftTube", "ForeResIntern", "AftResIntern"] {
                for i in 0..32 {
                    match s.num(&format!("{key}{y}{i}")) {
                        Some(t) if t >= 0.0 => types.push(t as usize),
                        Some(_) => {}
                        None => break,
                    }
                }
            }
            Some((year, types))
        })
        .collect();
    DefaultLoad { boat, years }
}

/// The unit class of a version name: `VIIC/41` → `SSTypeVIIC`.
pub fn class_of(version: &str) -> String {
    format!(
        "SSType{}",
        version.split('/').next().unwrap_or(version).trim()
    )
}
