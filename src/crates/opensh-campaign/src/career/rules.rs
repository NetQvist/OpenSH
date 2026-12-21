//! The career rules read from `Basic.cfg`, the boat types and default loads, and the
//! constants of the patrol cycle.

use opensh_formats::ini::{Comments, Ini, Section};
use opensh_vfs::Vfs;

use crate::time::MINUTES_PER_DAY;

/// Virtual path of the boat and career rules (the one constant, in the simulation).
pub use opensh_sim::weapons::load::BASIC_CFG;
/// Hours on station of the patrol objective (observed "Patrol grid AN47 for 24 hours").
pub const STATION_HOURS: u32 = 24;
/// A patrol with [`PatrolTracker::arrival_ends`] ends when the boat comes within this distance
/// of its base's departure point, surfaced, after it has been farther than twice the
/// distance (map metres; *ours*). `left_base` (twice this far once) is kept for the flotilla's
/// move at sea.
pub const BASE_RADIUS_M: f64 = 8_000.0;
/// The minute of the day (0..1440) patrol `number` leaves the base: a seeded dice roll of
/// hour and minute, any time of day or night (the observer, 2026-12-12, from play; no other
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
/// The war ends in May 1945 whatever the start.
pub const WAR_END: (i32, u32, u32) = (1945, 5, 8);
/// Menu string of the weapons page's card of torpedo type 0: type `t`'s card is this + `t`,
/// its first line the torpedo's name (`622=T I (G7a)||Propulsion: ...`).
pub const TORPEDO_CARD_STRING: u32 = 622;

/// The highest captain's rank: given when the career's renown passes `RankLevel3`
/// ([`CareerRules::rank_after`]) or carried by a saved or imported record; it lets a captain
/// transfer whatever his waiting period.
pub const TOP_RANK: usize = 3;

/// Crew counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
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
    /// `DaysSpentInBase`: days in the yard when the career takes this boat type (*ours*:
    /// the packs changed `[TIME] NbDaysInBase`, not this key, to change the stay between
    /// patrols, so this is read as the new boat's commissioning time;
    /// `documentation/campaign/careers/dockyard.md`, "Between patrols").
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

/// The base layer's copy of `Basic.cfg` when a mod replaces it.
pub fn base_basic(vfs: &Vfs) -> Option<Ini> {
    vfs.read_hidden_base(BASIC_CFG)
        .map(|b| Ini::parse(&b, Comments::Inline))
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
    /// `[RENOWN] WrongShipSunk`: read, but it has no effect
    /// (`documentation/open-values/career.md`): an own-side ship pays its renown times the `AXIS`
    /// multiplier instead.
    pub wrong_ship: f64,
    /// `[RENOWN] EndCampaign`: the career ends when one patrol scores below this renown.
    pub end_campaign: f64,
    /// `[RENOWN] FirstRankRenown` (read from the data, what it grants is unknown, so the
    /// career does not use it; 0 in OAE is kept as 0).
    pub first_rank_renown: f64,
    /// `[RENOWN] SecondRankRenown` (likewise).
    pub second_rank_renown: f64,
    /// `[TIME] TransferFlotilla`: the days a transfer adds to the calendar
    /// (`documentation/campaign/careers/awards-and-office.md`).
    pub transfer_flotilla: f64,
    /// `[TIME] NbDaysInBase`: the stay in base between patrols before repairs and refits
    /// (the stock patch readme: at least 28 days, stock's value; the packs changed this
    /// key to change the time in base: OAE 21, GWX 20).
    pub days_in_base: u32,
    /// `[TIME] NbPatrolsInFlotilla`: patrols in the flotilla after which a transfer may be
    /// asked (`office`; the observer, 2026-12-14).
    pub patrols_in_flotilla: u32,
    /// `[TIME] NbMonthsInFlotilla`: months in the flotilla after which a transfer may be
    /// asked, whichever of the two comes first (likewise).
    pub months_in_flotilla: u32,
    /// `[PLAYER_RENOWN] RankLevel0..`: the renown the rank's promotions go by
    /// ([`CareerRules::rank_after`]).
    pub rank_levels: Vec<f64>,
    /// Boat types.
    pub boats: Vec<BoatType>,
    /// Default torpedo loads.
    pub loads: Vec<DefaultLoad>,
    /// `[SUBMARINE_AMMOLIMITS1..4] MaxAmmoPerSlot`: rounds per shell slot for the 105 mm,
    /// 88 mm, 37 mm and 20 mm guns (`None`: the set has no such section).
    pub ammo_limits: [Option<u32>; 4],
    /// `GameplaySettings.cfg` `[RealismPercentage]` weights of the 17 realism switches (what
    /// [`CareerRules::realism_scale`] sums; `CareerData::load` reads them from the set).
    pub realism_weights: [u32; 17],
}

/// Renown paid at 0 % realism, as a share of the full value (`documentation/open-values/career.md`;
/// a quarter at 0 %; the full value at 100 %; the straight line between is *ours*).
pub const RENOWN_SCALE_AT_ZERO_REALISM: f64 = 0.25;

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
            first_rank_renown: 1000.0,
            second_rank_renown: 3500.0,
            transfer_flotilla: 1.0,
            days_in_base: 28,
            patrols_in_flotilla: 3,
            months_in_flotilla: 6,
            rank_levels: vec![0.0, 5000.0, 15000.0, 25000.0],
            boats: Vec::new(),
            loads: Vec::new(),
            ammo_limits: [None; 4],
            realism_weights: opensh_sim::realism::STOCK_WEIGHTS,
        }
    }
}

impl CareerRules {
    /// The share of its value a patrol's renown is paid at, from the career's realism
    /// switches (`documentation/open-values/career.md`): the realism percentage is the
    /// sum of the weights of the switches on; 0 % pays [`RENOWN_SCALE_AT_ZERO_REALISM`], 100 %
    /// pays all, a straight line between (the preset "normal", 29 %, pays about 0.47).
    pub fn realism_scale(&self, realism: &[bool]) -> f64 {
        let pct: u32 = self
            .realism_weights
            .iter()
            .zip(realism)
            .filter(|(_, on)| **on)
            .map(|(w, _)| w)
            .sum();
        let f = (f64::from(pct) / 100.0).clamp(0.0, 1.0);
        RENOWN_SCALE_AT_ZERO_REALISM + (1.0 - RENOWN_SCALE_AT_ZERO_REALISM) * f
    }

    /// Reads `Basic.cfg` of the data set: a key the set's file lacks comes from the base
    /// layer's copy of the file ([`Vfs::read_hidden_base`]), and only without one from the
    /// stock constants of [`CareerRules::default`].
    pub fn load(vfs: &Vfs) -> CareerRules {
        match vfs.read(BASIC_CFG) {
            Ok(b) => CareerRules::parse_layered(
                &Ini::parse(&b, Comments::Inline),
                base_basic(vfs).as_ref(),
            ),
            Err(e) => {
                tracing::warn!(path = BASIC_CFG, %e, "career rules not read; stock values");
                CareerRules::default()
            }
        }
    }

    /// From the parsed `Basic.cfg` (the stock constants for what is missing).
    pub fn parse(basic: &Ini) -> CareerRules {
        CareerRules::parse_layered(basic, None)
    }

    /// From the parsed `Basic.cfg` of a mod and the base layer's copy: every key is read from
    /// the mod's file, else the base's, else the stock constants. A value of 0 is a value.
    pub fn parse_layered(basic: &Ini, base: Option<&Ini>) -> CareerRules {
        let mut r = CareerRules::default();
        let num = |sec: &str, key: &str| {
            basic
                .section(sec)
                .and_then(|s| s.num(key))
                .or_else(|| base.and_then(|b| b.section(sec)).and_then(|s| s.num(key)))
        };
        let set = |v: &mut f64, sec: &str, key: &str| *v = num(sec, key).unwrap_or(*v);
        set(&mut r.reach_grid, "RENOWN", "RenownReachGridObjCompleted");
        set(&mut r.patrol_grid, "RENOWN", "RenownPatrolGridObjCompleted");
        set(&mut r.completed_patrol, "RENOWN", "CompletedPatrol");
        set(&mut r.end_campaign, "RENOWN", "EndCampaign");
        set(&mut r.wrong_ship, "RENOWN", "WrongShipSunk");
        set(&mut r.first_rank_renown, "RENOWN", "FirstRankRenown");
        set(&mut r.second_rank_renown, "RENOWN", "SecondRankRenown");
        set(&mut r.transfer_flotilla, "TIME", "TransferFlotilla");
        for (i, k) in ["NEUTRAL", "ALLIED", "AXIS"].iter().enumerate() {
            set(&mut r.side_multiplier[i], "RENOWN", k);
        }
        let levels: Vec<f64> = (0..16)
            .map_while(|k| num("PLAYER_RENOWN", &format!("RankLevel{k}")))
            .collect();
        if !levels.is_empty() {
            if levels.len() <= TOP_RANK {
                tracing::warn!(
                    levels = levels.len(),
                    "[PLAYER_RENOWN] has no RankLevel{TOP_RANK}: renown gives no top rank"
                );
            }
            r.rank_levels = levels;
        }
        if let Some(n) = num("TIME", "NbPatrolsInFlotilla") {
            r.patrols_in_flotilla = n.max(0.0) as u32;
        }
        if let Some(n) = num("TIME", "NbMonthsInFlotilla") {
            r.months_in_flotilla = n.max(0.0) as u32;
        }
        if let Some(d) = num("TIME", "NbDaysInBase") {
            r.days_in_base = d.max(0.0) as u32;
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
        for (i, l) in r.ammo_limits.iter_mut().enumerate() {
            *l = num(&format!("SUBMARINE_AMMOLIMITS{}", i + 1), "MaxAmmoPerSlot")
                .map(|n| n.max(0.0) as u32);
        }
        r.loads = (0..32)
            .map_while(|n| basic.section(&format!("SUBMARINE_AMMO{n}")))
            .map(default_load)
            .collect();
        r
    }

    /// Rounds one shell slot holds for a gun of bore `calibre` (m): `MaxAmmoPerSlot` of the
    /// calibre's `[SUBMARINE_AMMOLIMITS<n>]`; `None` without the section.
    pub fn max_ammo_per_slot(&self, calibre: f64) -> Option<u32> {
        self.ammo_limits[opensh_sim::guns::data::ammo_limit_section(calibre) - 1]
    }

    /// Shell slots `rounds` rounds of a gun of bore `calibre` (m) fill (whole slots, rounded
    /// up; 0 without a limit).
    pub fn shell_slots_for(&self, rounds: u32, calibre: f64) -> u32 {
        match self.max_ammo_per_slot(calibre) {
            Some(m) if m > 0 => rounds.div_ceil(m),
            _ => 0,
        }
    }

    /// The version name of a boat (`VIIC`), `?` when unknown.
    pub fn boat_name(&self, boat: (usize, usize)) -> String {
        self.boats
            .get(boat.0)
            .and_then(|b| b.versions.get(boat.1))
            .cloned()
            .unwrap_or_else(|| "?".into())
    }

    /// Days in base between patrols before repairs and refits: `[TIME] NbDaysInBase`.
    pub fn base_days(&self) -> u32 {
        self.days_in_base
    }

    /// Days in the yard when the career takes boat type `t`: its `DaysSpentInBase`, else
    /// `[TIME] NbDaysInBase` (*ours*, `BoatType::days_in_base`).
    pub fn new_boat_days(&self, t: usize) -> u32 {
        self.boats
            .get(t)
            .and_then(|b| b.days_in_base)
            .unwrap_or(self.days_in_base)
    }

    /// Days in the yard to repair the hull after a patrol: 100 less the whole percent of
    /// hull integrity left (*reference*; the stock patch readme: "1 day per percent of
    /// damage"), so a part-percent of damage costs a full day (79.6 % left: 21 days).
    /// `hull` is the integrity at the end, 0..1.
    pub fn repair_days(hull: f64) -> u32 {
        // The small margin keeps a whole percent whole (0.29 × 100 is 28.999… in floats).
        let left = (hull.clamp(0.0, 1.0) * 100.0 + 1e-9).floor();
        (100.0 - left).max(0.0) as u32
    }

    /// The stay in base after a patrol, before purchases: the larger of `[TIME]
    /// NbDaysInBase` (at least one day) and the repairs, the hull's
    /// [`CareerRules::repair_days`] plus `equipment_days`, the yard days of the equipment
    /// still damaged at the end (`CareerData::equipment_yard_days`).
    pub fn stay_days(&self, hull: f64, equipment_days: u32) -> u32 {
        let repairs = CareerRules::repair_days(hull).saturating_add(equipment_days);
        self.base_days().max(1).max(repairs)
    }

    /// The rank band `renown` has reached: the highest `k` (1 to [`TOP_RANK`]) whose
    /// `RankLevel1..=RankLevelk` it is above (strict lower bounds): above `RankLevel1` up to
    /// `RankLevel2` the first promotion, above `RankLevel2` up to `RankLevel3` the second,
    /// above `RankLevel3` the top rank; 0 below. A set without `RankLevel3` has no band above
    /// the second (without `RankLevel2`, none above the first).
    pub fn rank_band(&self, renown: f64) -> usize {
        (1..=TOP_RANK)
            .take_while(|&k| self.rank_levels.get(k).is_some_and(|l| renown > *l))
            .last()
            .unwrap_or(0)
    }

    /// The rank after a rank test on `renown`, the renown the rank goes by
    /// ([`Career::rank_renown`](super::Career::rank_renown), never lowered by spending): the
    /// higher of the current rank and [`CareerRules::rank_band`]. A test never lowers the rank,
    /// and a patrol that carries the renown across several bands promotes straight to the
    /// highest one reached.
    pub fn rank_after(&self, rank: usize, renown: f64) -> usize {
        rank.max(self.rank_band(renown))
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
