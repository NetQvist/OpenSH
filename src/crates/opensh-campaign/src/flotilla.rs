//! The flotilla table `data/Cfg/Flotilla.cfg` (`notes/content/rules/flotillas.md`):
//! flotillas, their bases by date with departure points, dated entries with the boat, the
//! monthly patrol grid pools and the torpedo supply ranges.

use opensh_formats::ini::{Comments, Ini, Section};
use opensh_vfs::Vfs;

use crate::grid::GridSquare;
use crate::rng::{Purpose, Roll};
use crate::time::CampaignTime;

/// Virtual path of the flotilla table.
pub const FLOTILLA_CFG: &str = "data/Cfg/Flotilla.cfg";

/// Month key prefixes of the patrol pools.
pub const MONTH_KEYS: [&str; 12] = [
    "Jan", "Febr", "March", "April", "May", "June", "July", "Aug", "Sept", "Oct", "Nov", "Dec",
];

/// A year and month as one ordinal (`year * 12 + month - 1`).
pub fn year_month(year: i32, month: u32) -> i32 {
    year * 12 + month.clamp(1, 12) as i32 - 1
}

/// The year-month ordinal of a time.
pub fn year_month_of(t: CampaignTime) -> i32 {
    let (y, m, ..) = t.ymd_hm();
    year_month(y, m)
}

/// A base of a flotilla.
#[derive(Debug, Clone, PartialEq)]
pub struct Base {
    /// Menu string of the base name.
    pub string: u32,
    /// The name written in the file.
    pub name: String,
    /// First and last month in use (year-month ordinals, [`year_month`]).
    pub from: i32,
    /// Last month in use.
    pub to: i32,
    /// Departure point in mission metres (longitude, latitude axes).
    pub departure: (f64, f64),
    /// Departure heading (degrees).
    pub heading: f64,
}

/// A dated entry of a flotilla: the boat the flotilla gives from that month, the patrol
/// pools and the torpedo supply.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DateEntry {
    /// Year-month ordinal of the entry.
    pub from: i32,
    /// A career can start here.
    pub starting: bool,
    /// Boat type and version index (`Basic.cfg` `[SUBMARINE<type>]` `Name<version>`).
    pub boat: (usize, usize),
    /// Starting renown.
    pub renown: f64,
    /// Patrol pools by month (0 = January), rows of grid names by the boat's type family
    /// (empty names dropped; a row without grids stays in place as an empty one).
    pub pools: [Vec<Vec<String>>; 12],
    /// Torpedo supply: (type index, min, max).
    pub torpedoes: Vec<(usize, u32, u32)>,
    /// The boats' names of the entry (`iNbName<f><d>`, `Name<f><d><k>`: `U-1`, `U-2`, ...;
    /// a new career's boat is one of them).
    pub names: Vec<String>,
}

/// A flotilla.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Flotilla {
    /// Index in the file.
    pub index: usize,
    /// Menu string of the name.
    pub string: u32,
    /// Menu string of the theatre of operations.
    pub theatre: u32,
    /// Bases.
    pub bases: Vec<Base>,
    /// Dated entries in file order.
    pub entries: Vec<DateEntry>,
}

impl Flotilla {
    /// The base in use at `ym` (a year-month ordinal): the one whose months include it,
    /// else the nearest by date.
    pub fn base_at(&self, ym: i32) -> Option<&Base> {
        self.bases
            .iter()
            .find(|b| b.from <= ym && ym <= b.to)
            .or_else(|| {
                self.bases
                    .iter()
                    .min_by_key(|b| (b.from - ym).abs().min((b.to - ym).abs()))
            })
    }

    /// The dated entry in effect at `ym`: the latest one starting at or before it (else the
    /// first).
    pub fn entry_at(&self, ym: i32) -> Option<&DateEntry> {
        self.entries
            .iter()
            .filter(|e| e.from <= ym)
            .max_by_key(|e| e.from)
            .or_else(|| self.entries.first())
    }

    /// The year block of `t`: the calendar year counted from the flotilla's first year (the
    /// third digit of the pool keys, `Sept0010` = flotilla 0, block 0, row 1, grid 0), as an
    /// index into [`Self::entries`], at most the last one
    /// (`documentation/campaign/careers/flotilla-and-grids.md`).
    pub fn block_at(&self, t: CampaignTime) -> usize {
        let first = self.entries.first().map_or(0, |e| e.from.div_euclid(12));
        let (year, ..) = t.ymd_hm();
        let block = (year - first).max(0) as usize;
        block.min(self.entries.len().saturating_sub(1))
    }

    /// The patrol pool rows (by boat type family, empty rows kept in place) for the month
    /// of `t` from the entry of its year block ([`Self::block_at`]); when that entry has no
    /// pool for the month, the nearest earlier block's, then a later one's.
    pub fn pool_at(&self, t: CampaignTime) -> Vec<Vec<String>> {
        let month = year_month_of(t).rem_euclid(12) as usize;
        let block = self.block_at(t);
        let order = (0..=block)
            .rev()
            .chain(block + 1..self.entries.len())
            .filter_map(|i| self.entries.get(i));
        for e in order.clone() {
            if !e.pools[month].is_empty() {
                return e.pools[month].clone();
            }
        }
        // No entry has this month: any month of the entry of the block.
        order
            .clone()
            .next()
            .and_then(|e| e.pools.iter().find(|p| !p.is_empty()))
            .cloned()
            .unwrap_or_default()
    }

    /// The patrol grid of patrol number `patrol` (0 = the first) at `t` for a boat of type
    /// family `family` (0 Type II, 1 VII, 2 IX, 3 XXI: the index of `Basic.cfg`'s
    /// `[SUBMARINE<n>]`): a seeded, even pick among the grids [`GridSquare::parse`] can place
    /// in the row of that family of the pool of the year block, for every patrol, the
    /// career's start and each transfer (`documentation/campaign/careers/flotilla-and-grids.md`;
    /// one of the five grids the file lists for the flotilla, month, year block and the boat's
    /// row; observed: two new 1939 careers of the 1st Flotilla's Type IIA got `AN47` and
    /// `AN16`, the first and the last value of the September pool's row 0). When that row
    /// has no grid that can be placed, the nearest row below it stands in, then the others
    /// (*ours*). `None` when nothing can be placed.
    pub fn patrol_grid(
        &self,
        t: CampaignTime,
        patrol: u32,
        seed: u64,
        family: usize,
    ) -> Option<String> {
        let pool = self.pool_at(t);
        let placeable_in = |rows: &[Vec<String>]| -> Vec<String> {
            rows.iter()
                .flatten()
                .filter(|g| GridSquare::parse(g).is_some())
                .cloned()
                .collect()
        };
        let own = family.min(pool.len().saturating_sub(1));
        let placeable = (0..=own)
            .rev()
            .map(|r| placeable_in(&pool[r..=r]))
            .find(|g| !g.is_empty())
            .unwrap_or_else(|| placeable_in(&pool));
        if placeable.is_empty() {
            return None;
        }
        let roll = Roll::new(
            seed,
            Purpose::PatrolGrid,
            &[self.index as u64, u64::from(patrol), t.0 as u64],
        );
        Some(placeable[roll.u64(0) as usize % placeable.len()].clone())
    }
}

/// The flotilla table.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FlotillaTable {
    /// All flotillas in file order.
    pub flotillas: Vec<Flotilla>,
    /// How many of the first flotillas can be picked at career start.
    pub starting: usize,
}

impl FlotillaTable {
    /// Reads `data/Cfg/Flotilla.cfg` (empty table when missing).
    pub fn load(vfs: &Vfs) -> FlotillaTable {
        match vfs.read(FLOTILLA_CFG) {
            Ok(b) => FlotillaTable::parse(&Ini::parse(&b, Comments::LineOnly)),
            Err(e) => {
                tracing::warn!(path = FLOTILLA_CFG, %e, "flotilla table not read");
                FlotillaTable::default()
            }
        }
    }

    /// From the parsed file.
    pub fn parse(ini: &Ini) -> FlotillaTable {
        let Some(s) = ini.section("Flotilla") else {
            return FlotillaTable::default();
        };
        let n = s.num("NbFlotilla").unwrap_or(0.0).clamp(0.0, 64.0) as usize;
        let starting = s
            .num("NbStartingFlotilla")
            .map_or(n, |v| v.max(0.0) as usize);
        let flotillas = (0..n).map(|f| flotilla(s, f)).collect();
        FlotillaTable {
            flotillas,
            starting,
        }
    }

    /// Flotilla `f`.
    pub fn get(&self, f: usize) -> Option<&Flotilla> {
        self.flotillas.get(f)
    }

    /// A replacement patrol grid for flotilla `f` when its own pool has none to place at
    /// `t` (the packs' rule: a missing grid is replaced by a random one by year and
    /// flotilla; S, the register's OAE description, whose examples are the 12th Flotilla to
    /// Cape Town or the Far East, the 29th to the Mediterranean and 1945 to the North
    /// Atlantic). *Ours*, from the data: the pools at `t` of the flotillas sharing `f`'s
    /// theatre of operations (`TO<f>`), in 1945 those of the first flotilla's theatre (the
    /// North Atlantic in all three sets), else any flotilla's; a seeded pick among the
    /// grids that can be placed.
    pub fn replacement_grid(
        &self,
        f: usize,
        t: CampaignTime,
        patrol: u32,
        seed: u64,
    ) -> Option<String> {
        let (year, ..) = t.ymd_hm();
        let theatre = if year >= 1945 {
            self.flotillas.first()?.theatre
        } else {
            self.flotillas.get(f)?.theatre
        };
        let grids = |same: bool| -> Vec<String> {
            let mut out: Vec<String> = self
                .flotillas
                .iter()
                .filter(|fl| !same || fl.theatre == theatre)
                .flat_map(|fl| fl.pool_at(t).into_iter().flatten())
                .filter(|g| GridSquare::parse(g).is_some())
                .collect();
            out.sort();
            out.dedup();
            out
        };
        let mut pick = grids(true);
        if pick.is_empty() {
            pick = grids(false);
        }
        if pick.is_empty() {
            return None;
        }
        let roll = Roll::new(
            seed,
            Purpose::PatrolGrid,
            &[f as u64, u64::from(patrol), t.0 as u64, 1],
        );
        Some(pick[roll.u64(0) as usize % pick.len()].clone())
    }
}

fn flotilla(s: &Section, f: usize) -> Flotilla {
    let nb_bases = s
        .num(&format!("NbBases{f}"))
        .unwrap_or(0.0)
        .clamp(0.0, 16.0) as usize;
    let bases = (0..nb_bases)
        .filter_map(|b| {
            let raw = s.get(&format!("Base{f}_{b}"))?;
            let (id, name) = raw.split_once(';').unwrap_or(("0", raw));
            let ym = |k: usize| {
                Some(year_month(
                    s.num(&format!("Date{f}_{b}_{k}"))? as i32,
                    s.num(&format!("Month{f}_{b}_{k}"))? as u32,
                ))
            };
            Some(Base {
                string: id.trim().parse().unwrap_or(0),
                name: name.trim().to_string(),
                from: ym(0).unwrap_or(i32::MIN),
                to: ym(1).unwrap_or(i32::MAX),
                departure: (
                    s.num(&format!("DeparturePointLong{f}_{b}")).unwrap_or(0.0),
                    s.num(&format!("DeparturePointLat{f}_{b}")).unwrap_or(0.0),
                ),
                heading: s.num(&format!("Heading{f}_{b}")).unwrap_or(0.0),
            })
        })
        .collect();
    let dates = s.num(&format!("NbDate{f}")).unwrap_or(0.0).clamp(0.0, 64.0) as usize;
    let entries = (0..dates)
        .filter_map(|d| {
            let year = s.num(&format!("Date{f}{d}"))? as i32;
            let month = s.num(&format!("Month{f}{d}"))? as u32;
            let mut pools: [Vec<Vec<String>>; 12] = Default::default();
            for (m, key) in MONTH_KEYS.iter().enumerate() {
                // Rows by their place (the boat's type family), empty ones kept up to the
                // last row that has grids.
                for y in 0..8 {
                    let row: Vec<String> = (0..8)
                        .filter_map(|i| s.value(&format!("{key}{f}{d}{y}{i}")))
                        .filter(|g| *g != "0")
                        .map(str::to_string)
                        .collect();
                    pools[m].push(row);
                }
                while pools[m].last().is_some_and(Vec::is_empty) {
                    pools[m].pop();
                }
            }
            let torpedoes = (0..16)
                .filter_map(|t| {
                    let min = s.num(&format!("T{t}_{f}{d}0"))?;
                    let max = s.num(&format!("T{t}_{f}{d}1")).unwrap_or(min);
                    Some((t, min.max(0.0) as u32, max.max(min).max(0.0) as u32))
                })
                .collect();
            Some(DateEntry {
                from: year_month(year, month),
                starting: s
                    .value(&format!("Starting{f}{d}"))
                    .is_some_and(|v| v.eq_ignore_ascii_case("yes")),
                boat: (
                    s.num(&format!("TypeSub{f}{d}")).unwrap_or(0.0).max(0.0) as usize,
                    s.num(&format!("VersionSub{f}{d}")).unwrap_or(0.0).max(0.0) as usize,
                ),
                renown: s.num(&format!("PlayerStartRenown{f}{d}")).unwrap_or(0.0),
                pools,
                torpedoes,
                names: (0..s.num(&format!("iNbName{f}{d}")).unwrap_or(0.0).max(0.0) as usize)
                    .filter_map(|k| s.value(&format!("Name{f}{d}{k}")))
                    .map(|n| n.trim().to_string())
                    .filter(|n| !n.is_empty())
                    .collect(),
            })
        })
        .collect();
    Flotilla {
        index: f,
        string: s.num(&format!("Flotilla{f}")).unwrap_or(0.0) as u32,
        theatre: s.num(&format!("TO{f}")).unwrap_or(0.0) as u32,
        bases,
        entries,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A small table in the file's grammar (synthetic).
    pub(crate) const FLOTILLA: &str = "[Flotilla]\r\nNbFlotilla=1\r\nNbStartingFlotilla=1\r\n\
        Flotilla0=902\r\nTO0=940\r\nNbDate0=2\r\nNbBases0=2\r\nBase0_0=752;Home\r\n\
        Date0_0_0=1939\r\nMonth0_0_0=6\r\nDate0_0_1=1940\r\nMonth0_0_1=7\r\n\
        DeparturePointLong0_0=979726.0\r\nDeparturePointLat0_0=6426436.0\r\nHeading0_0=65.99\r\n\
        Base0_1=751;Away\r\nDate0_1_0=1940\r\nMonth0_1_0=8\r\nDate0_1_1=1944\r\nMonth0_1_1=9\r\n\
        DeparturePointLong0_1=-534234.0\r\nDeparturePointLat0_1=5805791.0\r\nHeading0_1=180\r\n\
        Date00=1939\r\nMonth00=9\r\nStarting00=Yes\r\nTypeSub00=0; IIA\r\nVersionSub00=0\r\n\
        PlayerStartRenown00=500\r\nSept0000=AN47\r\nSept0001=AN56\r\nSept0010=AM55\r\n\
        Oct0000=AN15\r\nOct0001=0\r\nOct0002=NOWHERE\r\nT0_000=60\r\nT0_001=80\r\nT2_000=15\r\n\
        T2_001=20\r\nDate01=1941\r\nMonth01=3\r\nStarting01=Yes\r\nTypeSub01=1; VIIC\r\n\
        VersionSub01=1\r\nMarch0100=BE55\r\n";

    pub(crate) fn table() -> FlotillaTable {
        FlotillaTable::parse(&Ini::parse(FLOTILLA.as_bytes(), Comments::LineOnly))
    }

    #[test]
    fn bases_entries_and_pools() {
        let t = table();
        let f = t.get(0).unwrap();
        assert_eq!((f.string, f.theatre), (902, 940));
        assert_eq!(f.base_at(year_month(1939, 9)).unwrap().name, "Home");
        assert_eq!(f.base_at(year_month(1941, 1)).unwrap().name, "Away");
        assert_eq!(
            f.base_at(year_month(1950, 1)).unwrap().name,
            "Away",
            "nearest"
        );
        let e = f.entry_at(year_month(1939, 12)).unwrap();
        assert_eq!((e.boat, e.renown), ((0, 0), 500.0));
        assert_eq!(e.pools[8], vec![vec!["AN47", "AN56"], vec!["AM55"]]);
        assert_eq!(e.pools[9], vec![vec!["AN15", "NOWHERE"]]);
        assert_eq!(e.torpedoes, vec![(0, 60, 80), (2, 15, 20)]);
        assert_eq!(f.entry_at(year_month(1942, 1)).unwrap().boat, (1, 1));
    }

    #[test]
    fn the_boats_type_family_picks_the_row() {
        let t = table();
        let f = t.get(0).unwrap();
        let sept = CampaignTime::parse("1939-09-01T08:00").unwrap();
        let firsts: std::collections::BTreeSet<String> = (0..40)
            .filter_map(|seed| f.patrol_grid(sept, 0, seed, 0))
            .collect();
        assert_eq!(
            firsts.into_iter().collect::<Vec<_>>(),
            vec!["AN47", "AN56"],
            "both values of the Type II row, never the next row's"
        );
        // Every later patrol draws from the boat's row too, not from the patrol's number
        // (4.13); a Type VII boat takes the second row.
        let laters: std::collections::BTreeSet<String> = (0..40)
            .filter_map(|seed| f.patrol_grid(sept, 3, seed, 0))
            .collect();
        assert_eq!(laters.into_iter().collect::<Vec<_>>(), vec!["AN47", "AN56"]);
        assert_eq!(f.patrol_grid(sept, 3, 5, 1).as_deref(), Some("AM55"));
        // A family with no row falls back to the nearest row below.
        assert_eq!(f.patrol_grid(sept, 0, 5, 3).as_deref(), Some("AM55"));
        // October: the unknown name cannot be placed; only AN15 is left.
        let oct = CampaignTime::parse("1939-10-20T08:00").unwrap();
        assert!(matches!(
            f.patrol_grid(oct, 2, 7, 0).as_deref(),
            Some("AN15")
        ));
        // 1941 is the third year block, past the last entry: the last entry's pools; a month
        // it lacks falls back to the earlier block.
        let m41 = CampaignTime::parse("1941-03-05T08:00").unwrap();
        assert_eq!(f.patrol_grid(m41, 1, 7, 0).as_deref(), Some("BE55"));
        let s41 = CampaignTime::parse("1941-09-05T08:00").unwrap();
        assert!(f.patrol_grid(s41, 1, 7, 1).is_some());
        assert_eq!(f.block_at(m41), 1);
        assert_eq!(f.block_at(sept), 0);
    }

    #[test]
    fn a_missing_grid_is_replaced_from_the_theatre() {
        let text = "[Flotilla]\r\nNbFlotilla=3\r\n\
            Flotilla0=902\r\nTO0=940\r\nNbDate0=1\r\nDate00=1939\r\nMonth00=9\r\nSept0000=AN47\r\n\
            Flotilla1=907\r\nTO1=944\r\nNbDate1=1\r\nDate10=1939\r\nMonth10=9\r\nSept1000=NOWHERE\r\n\
            Flotilla2=908\r\nTO2=944\r\nNbDate2=1\r\nDate20=1939\r\nMonth20=9\r\nSept2000=BE55\r\n";
        let t = FlotillaTable::parse(&Ini::parse(text.as_bytes(), Comments::LineOnly));
        let sept = CampaignTime::parse("1940-09-01T08:00").unwrap();
        assert!(t.get(1).unwrap().patrol_grid(sept, 1, 3, 0).is_none());
        assert_eq!(t.replacement_grid(1, sept, 1, 3).as_deref(), Some("BE55"));
        let late = CampaignTime::parse("1945-01-01T08:00").unwrap();
        assert_eq!(t.replacement_grid(1, late, 1, 3).as_deref(), Some("AN47"));
    }
}
