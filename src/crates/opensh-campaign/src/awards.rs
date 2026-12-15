//! The captain's decorations and the U-boat aces (`documentation/campaign/README.md`, "Barracks
//! and awards").
//!
//! Decorations: `Basic.cfg [PLAYER_RENOWN] MedalScore0..6`, the career renown at which the
//! captain receives each of seven decorations (file comments: second class, first class,
//! knight grade, oak leaves, swords, diamonds, the top grade; `notes/content/
//! notes/content/rules/career.md`); their names are menu strings 1991, 1992 and 1740..1744.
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

/// Menu strings of the captain's seven decorations, in `MedalScore` order.
pub const DECORATION_STRINGS: [u32; 7] = [1991, 1992, 1740, 1741, 1742, 1743, 1744];

/// A decoration the captain holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
                .map_while(|k| {
                    s.get(&format!("MedalScore{k}"))
                        .and_then(|v| v.split(';').next()?.trim().parse().ok())
                })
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
        for (i, s) in scores.iter().enumerate().take(DECORATION_STRINGS.len()) {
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
}

/// Another boat of the player's side and what it sank over the career (the patrols'
/// abstract and simulated attacks, `world::BoatAttacks`): it joins the aces list.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OtherBoat {
    /// The unit's name, as the layers give it.
    pub name: String,
    /// Ships sunk.
    pub ships: u32,
    /// Tonnage sunk.
    pub tonnage: f64,
}

impl Career {
    /// Adds a patrol's tally of the other boats (`name`, ships, tonnage) to the career's.
    pub fn add_other_boats<'a>(&mut self, tally: impl IntoIterator<Item = (&'a str, u32, f64)>) {
        for (name, ships, tonnage) in tally {
            match self.other_boats.iter_mut().find(|b| b.name == name) {
                Some(b) => {
                    b.ships += ships;
                    b.tonnage += tonnage;
                }
                None => self.other_boats.push(OtherBoat {
                    name: name.to_string(),
                    ships,
                    tonnage,
                }),
            }
        }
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
    /// Tonnage up to and including `date` (a `YYYYMMDD` code).
    pub fn tonnage_at(&self, date: u32) -> f64 {
        self.entries
            .iter()
            .filter(|(d, _)| *d <= date)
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

    /// The standings at `t`, the captain (`player`, `tonnage`) among them, most tonnage
    /// first (aces with nothing yet are left out).
    pub fn standings(&self, t: CampaignTime, player: &str, tonnage: f64) -> Vec<AceLine> {
        self.standings_with(t, player, tonnage, &[])
    }

    /// [`Self::standings`] with the other boats of the career's patrols among them (their
    /// tonnage so far; *ours*: the data's list has only its aces).
    pub fn standings_with(
        &self,
        t: CampaignTime,
        player: &str,
        tonnage: f64,
        others: &[OtherBoat],
    ) -> Vec<AceLine> {
        let date = t.date_code();
        let mut lines: Vec<AceLine> = self
            .aces
            .iter()
            .map(|a| AceLine {
                name: a.name.clone(),
                tonnage: a.tonnage_at(date),
                player: false,
            })
            .chain(others.iter().map(|b| AceLine {
                name: b.name.clone(),
                tonnage: b.tonnage,
                player: false,
            }))
            .filter(|l| l.tonnage > 0.0)
            .collect();
        lines.push(AceLine {
            name: player.to_string(),
            tonnage,
            player: true,
        });
        lines.sort_by(|a, b| b.tonnage.total_cmp(&a.tonnage));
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
        // The other boats of the career's patrols join the list by their tonnage.
        let mut c = data().new_career("K", 0, 0, Vec::new(), 1).unwrap();
        c.add_other_boats([("Type VIIC#35", 2, 7000.0), ("Type IXB#2", 1, 0.0)]);
        c.add_other_boats([("Type VIIC#35", 1, 1500.0)]);
        assert_eq!(c.other_boats.len(), 2);
        assert_eq!(
            (c.other_boats[0].ships, c.other_boats[0].tonnage),
            (3, 8500.0)
        );
        let s = aces.standings_with(t, "Me", 3000.0, &c.other_boats);
        assert_eq!(
            s.iter()
                .map(|l| (l.name.as_str(), l.tonnage, l.player))
                .collect::<Vec<_>>(),
            vec![
                ("Type VIIC#35", 8500.0, false),
                ("Ace A", 6000.0, false),
                ("Me", 3000.0, true)
            ]
        );
    }
}
