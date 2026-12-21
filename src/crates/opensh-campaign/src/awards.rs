//! The captain's decorations and the U-boat aces (`documentation/campaign/careers/awards-and-office.md`, "Between
//! patrols").
//!
//! Decorations: `Basic.cfg [PLAYER_RENOWN] MedalScore0..6`, the career renown at which the
//! captain receives each of seven decorations (file comments: second class, first class,
//! knight grade, oak leaves, swords, diamonds, the top grade; `notes/content/
//! notes/content/rules/career.md`); their names are menu strings 1991, 1992 and 1740..1744.
//! Three further awards (menu strings 1988 to 1990: the U-boat badge, the front clasp and the
//! German Cross) come from the career's patrols ([`Career::further_awards`]).
//!
//! Aces: `data/Cfg/UboatAces.cfg` lists, per ace, dated tonnage entries (`[ITEMn] Name,
//! NbVal, Date<k>/Month<k>/Day<k>/Tonnage<k>`); the standings at a date are the sums of
//! the entries up to it, the captain's own tonnage among them (`notes/content/
//! notes/content/rules/misc.md`).

use opensh_formats::ini::{Comments, Ini, Section};
use opensh_vfs::Vfs;

use crate::career::{Career, LogEvent};
use crate::time::CampaignTime;

/// Virtual path of the aces file.
pub const ACES_CFG: &str = "data/Cfg/UboatAces.cfg";

/// How many decorations `MedalScore0..` pays (the Iron Cross grades and the Knight's Cross
/// grades).
pub const MEDAL_COUNT: usize = 7;

/// Index of the Knight's Cross with Oak Leaves and Swords among the decorations (menu
/// string 1742; `MedalScore4`), the one that lets a captain transfer whatever his waiting
/// period (twoteam/behaviour_spec_two_team.md 4.11 (A)).
pub const SWORDS: u8 = 4;

/// Index of the U-boat badge among the decorations: the first of the three further awards
/// (after the [`MEDAL_COUNT`] score decorations; menu string 1988).
pub const BADGE: u8 = 7;
/// Index of the U-boat front clasp (menu string 1989).
pub const CLASP: u8 = 8;
/// Index of the German Cross (menu string 1990).
pub const CROSS: u8 = 9;

/// Menu strings of the captain's decorations: the seven `MedalScore` ones in order, then the
/// badge, the front clasp and the German Cross.
pub const DECORATION_STRINGS: [u32; 10] =
    [1991, 1992, 1740, 1741, 1742, 1743, 1744, 1988, 1989, 1990];

/// The further awards' rules: completed patrols for the badge, and the logged tonnage of
/// one patrol of the career (completed or not; merchants and warships, never submarines)
/// (twoteam/behaviour_spec_two_team.md 4.10 (A); the data has no key).
pub const BADGE_PATROLS: usize = 3;
/// See [`BADGE_PATROLS`]: the tonnage of one patrol for the badge.
pub const BADGE_TONNAGE: f64 = 10_000.0;
/// Completed patrols with the hull at 100 % and, apart, with no man killed, for the front
/// clasp (twoteam/behaviour_spec_two_team.md 4.10 (A)).
pub const CLASP_PATROLS: usize = 2;
/// The same counts for the German Cross (twoteam/behaviour_spec_two_team.md 4.10 (A)).
pub const CROSS_PATROLS: usize = 4;

/// How many boats the aces list shows before the captain's own line (twoteam/
/// behaviour_spec_two_team.md 4.16 (A); the data has no key).
pub const ACES_SHOWN: usize = 15;

/// A decoration the captain holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Decoration {
    /// Index into `MedalScore0..6` (0 = the first).
    pub index: u8,
    /// When it was awarded.
    pub at: CampaignTime,
}

impl Decoration {
    /// Its menu string.
    pub fn string(&self) -> u32 {
        DECORATION_STRINGS
            .get(usize::from(self.index))
            .copied()
            .unwrap_or(1744)
    }
}

/// `[PLAYER_RENOWN] MedalScore0..` (stock values by default).
pub fn medal_scores(basic: &Ini) -> Vec<f64> {
    let s: Option<&Section> = basic.section("PLAYER_RENOWN");
    let scores: Vec<f64> = s
        .map(|s| {
            (0..16)
                .map_while(|k| s.num(&format!("MedalScore{k}")))
                .collect()
        })
        .unwrap_or_default();
    if scores.is_empty() {
        vec![3000.0, 6000.0, 10000.0, 15000.0, 20000.0, 25000.0, 30000.0]
    } else {
        scores
    }
}

impl Career {
    /// Awards the decorations whose score the career renown has reached (in order, each
    /// once) at `at`; returns the new ones. Also logs a new rank.
    pub fn decorate(&mut self, scores: &[f64], at: CampaignTime) -> Vec<Decoration> {
        let mut new = Vec::new();
        for (i, s) in scores.iter().enumerate().take(MEDAL_COUNT) {
            let i = i as u8;
            if self.renown_earned >= *s && !self.decorations.iter().any(|d| d.index == i) {
                let d = Decoration { index: i, at };
                self.decorations.push(d);
                new.push(d);
                self.log_at(at, LogEvent::Decorated { index: i });
            }
        }
        new
    }

    /// Awards the three further awards the career's patrols have earned (each once) at `at`
    /// and returns the new ones (twoteam/behaviour_spec_two_team.md 4.10 (A)). The counts
    /// run over the whole career, not in a row: the badge needs [`BADGE_PATROLS`] completed
    /// patrols and one patrol of the career (completed or not) with [`BADGE_TONNAGE`]
    /// logged; the clasp [`CLASP_PATROLS`] completed patrols with the hull at 100 % and
    /// [`CLASP_PATROLS`] with no man killed (apart: not necessarily the same patrols), the
    /// cross [`CROSS_PATROLS`] of each. Only completed patrols count ([`PatrolRecord::
    /// completed`]: a patrol that lost the boat or ended away from a base is not), but the
    /// test also runs at the end of the lost patrol and that patrol's tonnage counts for the
    /// badge's big patrol. Wounded men do not spoil "no man killed".
    pub fn further_awards(&mut self, at: CampaignTime) -> Vec<Decoration> {
        let completed = || self.patrols.iter().filter(|p| p.completed);
        let done = completed().count();
        let clean_hull = completed().filter(|p| p.hull >= 1.0).count();
        let no_deaths = completed().filter(|p| p.deaths == 0).count();
        // Merchants and warships only: a submarine's tonnage is not logged.
        let big = self.patrols.iter().any(|p| p.counted().1 >= BADGE_TONNAGE);
        let earned = [
            (BADGE, done >= BADGE_PATROLS && big),
            (
                CLASP,
                clean_hull >= CLASP_PATROLS && no_deaths >= CLASP_PATROLS,
            ),
            (
                CROSS,
                clean_hull >= CROSS_PATROLS && no_deaths >= CROSS_PATROLS,
            ),
        ];
        let mut new = Vec::new();
        for (index, ok) in earned {
            if ok && !self.decorations.iter().any(|d| d.index == index) {
                let d = Decoration { index, at };
                self.decorations.push(d);
                new.push(d);
                self.log_at(at, LogEvent::Decorated { index });
            }
        }
        new
    }
}

/// One ace's dated tonnage.
#[derive(Debug, Clone, PartialEq)]
pub struct Ace {
    /// The name, as the data gives it.
    pub name: String,
    /// (date code `YYYYMMDD`, tonnage) entries.
    pub entries: Vec<(u32, f64)>,
}

impl Ace {
    /// Tonnage of the entries dated before `date` (a `YYYYMMDD` code; twoteam/
    /// behaviour_spec_two_team.md 4.16 (A)).
    pub fn tonnage_at(&self, date: u32) -> f64 {
        self.entries
            .iter()
            .filter(|(d, _)| *d < date)
            .map(|(_, t)| t)
            .sum()
    }
}

/// A line of the aces list.
#[derive(Debug, Clone, PartialEq)]
pub struct AceLine {
    /// Name.
    pub name: String,
    /// Tonnage sunk so far.
    pub tonnage: f64,
    /// The captain's own line.
    pub player: bool,
}

/// The aces of a data set.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Aces {
    /// The aces in file order.
    pub aces: Vec<Ace>,
}

impl Aces {
    /// Reads `UboatAces.cfg` (empty when missing).
    pub fn load(vfs: &Vfs) -> Aces {
        match vfs.read(ACES_CFG) {
            Ok(b) => Aces::parse(&Ini::parse(&b, Comments::Inline)),
            Err(e) => {
                tracing::warn!(path = ACES_CFG, %e, "no aces list");
                Aces::default()
            }
        }
    }

    /// From the parsed file.
    pub fn parse(ini: &Ini) -> Aces {
        let n = ini
            .section("INIT")
            .and_then(|s| s.get_i64("Nb"))
            .unwrap_or(256)
            .clamp(0, 4096);
        let aces = (0..n)
            .filter_map(|i| {
                let s = ini.section(&format!("ITEM{i}"))?;
                let count = s.get_i64("NbVal").unwrap_or(0).clamp(0, 4096);
                let entries = (0..count)
                    .filter_map(|k| {
                        let y = s.get_i64(&format!("Date{k}"))?;
                        let m = s.get_i64(&format!("Month{k}")).unwrap_or(1);
                        let d = s.get_i64(&format!("Day{k}")).unwrap_or(1);
                        let t = s.get_f64(&format!("Tonnage{k}")).unwrap_or(0.0);
                        Some((u32::try_from(y * 10_000 + m * 100 + d).ok()?, t))
                    })
                    .collect();
                Some(Ace {
                    name: s.get("Name").unwrap_or("").trim().to_string(),
                    entries,
                })
            })
            .collect();
        Aces { aces }
    }

    /// The standings at `t`: the [`ACES_SHOWN`] historical aces with the most tonnage first
    /// (those with none yet are left out, so the list can be shorter), then the captain's
    /// own line (`player`, his career's `tonnage`, 0 without any) last, never ranked among
    /// them (twoteam/behaviour_spec_two_team.md 4.16 (A)).
    pub fn standings(&self, t: CampaignTime, player: &str, tonnage: f64) -> Vec<AceLine> {
        let date = t.date_code();
        let mut lines: Vec<AceLine> = self
            .aces
            .iter()
            .map(|a| AceLine {
                name: a.name.clone(),
                tonnage: a.tonnage_at(date),
                player: false,
            })
            .filter(|l| l.tonnage > 0.0)
            .collect();
        lines.sort_by(|a, b| b.tonnage.total_cmp(&a.tonnage));
        lines.truncate(ACES_SHOWN);
        lines.push(AceLine {
            name: player.to_string(),
            tonnage,
            player: true,
        });
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::tests::data;

    #[test]
    fn decorations_follow_the_career_renown() {
        let scores = medal_scores(&Ini::parse_str(
            "[PLAYER_RENOWN]\nMedalScore0=3000\nMedalScore1=6000\n",
            Comments::Inline,
        ));
        assert_eq!(scores, vec![3000.0, 6000.0]);
        let mut c = data().new_career("K", 0, 0, Vec::new(), 1).unwrap();
        let t = c.date;
        c.renown_earned = 2999.0;
        assert!(c.decorate(&scores, t).is_empty());
        c.renown_earned = 6500.0;
        let new = c.decorate(&scores, t);
        assert_eq!(new.len(), 2);
        assert_eq!((new[0].string(), new[1].string()), (1991, 1992));
        assert!(c.decorate(&scores, t).is_empty());
        assert_eq!(medal_scores(&Ini::default()).len(), 7);
    }

    /// Each patrol's earned renown counts once: three patrols of 1 500 make 4 500, one
    /// decoration at 3 000, not a sum of the running totals (1 500 + 3 000 + 4 500).
    #[test]
    fn decorations_count_each_patrols_renown_once() {
        use crate::career::{Kill, PatrolTracker};
        use crate::radio::RadioSchedule;
        let mut d = data();
        d.medal_scores = vec![3000.0, 6000.0];
        let mut c = d.new_career("K", 0, 0, vec![true; 17], 1).unwrap();
        for n in 1..=3 {
            let o = c.orders.clone().unwrap();
            let mut t = PatrolTracker::new(o.clone(), RadioSchedule::default());
            // 1 400 for the kill and the test data's 100 `CompletedPatrol`.
            t.add_kill(Kill {
                renown_awarded: 1400.0,
                ..Kill::default()
            });
            d.finish_patrol(&mut c, &t, o.start.plus_minutes(600.0), 1.0, false);
            assert_eq!(c.renown_earned, 1500.0 * f64::from(n));
            let held: Vec<u8> = c
                .decorations
                .iter()
                .map(|d| d.index)
                .filter(|&i| usize::from(i) < MEDAL_COUNT)
                .collect();
            assert_eq!(held, if n < 2 { vec![] } else { vec![0] }, "patrol {n}");
        }
    }

    #[test]
    fn the_three_further_awards_count_the_whole_career() {
        use crate::career::{Kill, PatrolRecord};
        let mut c = data().new_career("K", 0, 0, Vec::new(), 1).unwrap();
        let t = c.date;
        let patrol = |hull: f64, deaths: u32, tons: f64| PatrolRecord {
            hull,
            deaths,
            completed: true,
            kills: vec![Kill {
                tonnage: tons,
                ..Kill::default()
            }],
            ..PatrolRecord::default()
        };
        // Two clean patrols: the clasp, but no badge (three patrols and a big one needed).
        c.patrols.push(patrol(1.0, 0, 500.0));
        c.patrols.push(patrol(1.0, 0, 500.0));
        let new = c.further_awards(t);
        assert_eq!(new.iter().map(|d| d.string()).collect::<Vec<_>>(), [1989]);
        // A third patrol of 10 000 t that cost a man and a hull: the badge; the hull and the
        // no-deaths counts are apart, the clasp is not given twice.
        c.patrols.push(patrol(0.8, 1, 10_000.0));
        let new = c.further_awards(t);
        assert_eq!(new.iter().map(|d| d.string()).collect::<Vec<_>>(), [1988]);
        // Two more patrols with the hull whole but a man lost in one: four hulls, three
        // without deaths: no cross yet.
        c.patrols.push(patrol(1.0, 0, 0.0));
        c.patrols.push(patrol(1.0, 2, 0.0));
        assert!(c.further_awards(t).is_empty());
        // The sixth, a lost boat, is not completed and counts for nothing.
        c.patrols.push(PatrolRecord {
            completed: false,
            ..patrol(1.0, 0, 0.0)
        });
        assert!(c.further_awards(t).is_empty());
        // A completed one in its place gives the cross.
        c.patrols.pop();
        c.patrols.push(patrol(1.0, 0, 0.0));
        assert!(c.further_awards(t).iter().any(|d| d.string() == 1990));
        // The lost patrol's own tonnage counts for the badge's big patrol.
        let mut d = data().new_career("L", 0, 0, Vec::new(), 1).unwrap();
        d.patrols.push(patrol(1.0, 0, 0.0));
        d.patrols.push(patrol(1.0, 0, 0.0));
        d.patrols.push(patrol(1.0, 0, 0.0));
        // Three clean completed patrols give the clasp but no badge (no big patrol yet).
        assert_eq!(
            d.further_awards(t)
                .iter()
                .map(|x| x.string())
                .collect::<Vec<_>>(),
            [1989]
        );
        d.patrols.push(PatrolRecord {
            completed: false,
            ..patrol(0.5, 3, 12_000.0)
        });
        assert_eq!(
            d.further_awards(t)
                .iter()
                .map(|x| x.string())
                .collect::<Vec<_>>(),
            [1988]
        );
    }

    #[test]
    fn aces_sum_their_entries_to_the_date() {
        let ini = Ini::parse_str(
            "[INIT]\nNb=2\n[ITEM0]\nName=Ace A\nNbVal=2\nDate0=1939\nMonth0=10\nDay0=4\n\
             Tonnage0=1000\nDate1=1940\nMonth1=2\nDay1=1\nTonnage1=5000\n\
             [ITEM1]\nName=Ace B\nNbVal=1\nDate0=1940\nMonth0=6\nDay0=1\nTonnage0=9000\n",
            Comments::Inline,
        );
        let aces = Aces::parse(&ini);
        let t = CampaignTime::parse("1940-03-01T00:00").unwrap();
        let s = aces.standings(t, "Me", 3000.0);
        assert_eq!(
            s.iter()
                .map(|l| (l.name.as_str(), l.tonnage))
                .collect::<Vec<_>>(),
            vec![("Ace A", 6000.0), ("Me", 3000.0)]
        );
        assert!(s[1].player);
        // A captain above an ace still comes last.
        let s = aces.standings(t, "Me", 9000.0);
        assert_eq!(
            s.last().map(|l| (l.name.as_str(), l.player)),
            Some(("Me", true))
        );
        // A captain without tonnage still has his line, with 0.
        let s = aces.standings(t, "Me", 0.0);
        assert_eq!(s.last().map(|l| (l.tonnage, l.player)), Some((0.0, true)));
    }

    #[test]
    fn the_list_shows_the_top_fifteen_then_the_captain() {
        let entries: String = (0..20)
            .map(|i| {
                format!(
                    "[ITEM{i}]\nName=Ace {i}\nNbVal=1\nDate0=1939\nMonth0=10\nDay0=1\n\
                     Tonnage0={}\n",
                    1000 + i * 100
                )
            })
            .collect();
        let ini = Ini::parse_str(&format!("[INIT]\nNb=20\n{entries}"), Comments::Inline);
        let aces = Aces::parse(&ini);
        let t = CampaignTime::parse("1940-03-01T00:00").unwrap();
        let s = aces.standings(t, "Me", 50_000.0);
        assert_eq!(s.len(), ACES_SHOWN + 1);
        assert_eq!(s[0].name, "Ace 19");
        assert_eq!(s[ACES_SHOWN - 1].name, "Ace 5");
        assert!(s[ACES_SHOWN].player && s.iter().filter(|l| l.player).count() == 1);
    }
}
