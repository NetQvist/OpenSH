//! The barracks between patrols (`documentation/campaign/careers.md`, "Barracks and awards"): the
//! crew of the career by name, the men in base who can be enlisted, and what the captain
//! does with them: enlist and dismiss, move men between compartments, qualify them
//! (training ashore), promote them and award them medals, with the promotions and medals
//! the crew earned on the last patrol.
//!
//! Data: the crew rosters `crew_config_<type>_<tier>.cfg` (the men, their rank, experience,
//! qualifications and compartment), the rank table `[CREW_0..8]` (experience of each rank,
//! hit points), `[SUBMARINEn] NrMin*/NrMax*` (crew size), `[PROMOTIONS] RenownStep0..3`,
//! `[MEDALS_CREW]` and the menu strings of every refusal (`notes/content/rules/crew.md`,
//! `notes/content/rules/career.md`). Rules marked *ours* are not in the data
//! (`documentation/open-values.md`, "Career").

use opensh_formats::ini::{Ini, Section};
use opensh_sim::crew::data::{BoatLayout, CrewRules, RosterEntry};
use opensh_sim::crew::{Compartment, CrewType, Health, Qualification};

use crate::rng::{Purpose, Roll};

mod rules;
#[cfg(test)]
mod tests;

pub use rules::*;

/// The three crew groups (roster `Type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    /// Seamen (grades 0..2).
    Sailor,
    /// Petty officers (grades 3..5).
    Petty,
    /// Officers (grades 6..8).
    Officer,
}

impl Group {
    /// All groups, officers first (the barracks' button order).
    pub const ALL: [Group; 3] = [Group::Officer, Group::Petty, Group::Sailor];

    /// The group of a grade.
    pub fn of_grade(grade: u8) -> Group {
        match grade {
            0..=2 => Group::Sailor,
            3..=5 => Group::Petty,
            _ => Group::Officer,
        }
    }

    /// Roster `Type` value.
    pub fn code(self) -> u8 {
        match self {
            Group::Sailor => 0,
            Group::Petty => 1,
            Group::Officer => 2,
        }
    }

    /// From a roster `Type` value.
    pub fn from_code(code: u8) -> Group {
        match code {
            2 => Group::Officer,
            1 => Group::Petty,
            _ => Group::Sailor,
        }
    }

    /// The group's menu string (OFFICERS 82, PETTYOFFICERS 83, SAILORS 84).
    pub fn string(self) -> u32 {
        match self {
            Group::Officer => 82,
            Group::Petty => 83,
            Group::Sailor => 84,
        }
    }

    fn crew_type(self) -> CrewType {
        match self {
            Group::Sailor => CrewType::Sailor,
            Group::Petty => CrewType::PettyOfficer,
            Group::Officer => CrewType::Officer,
        }
    }
}

/// Crew medals, in the order of their menu strings 1988..1997.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Medal {
    /// U-boat war badge (renown step).
    Badge,
    /// Front clasp (tonnage in one patrol).
    FrontClasp,
    /// German Cross.
    GermanCross,
    /// Iron Cross, second class.
    IronCross2,
    /// Iron Cross, first class.
    IronCross1,
    /// Knight's Cross.
    KnightsCross,
}

impl Medal {
    /// All crew medals.
    pub const ALL: [Medal; 6] = [
        Medal::Badge,
        Medal::FrontClasp,
        Medal::GermanCross,
        Medal::IronCross2,
        Medal::IronCross1,
        Medal::KnightsCross,
    ];

    /// The medal's menu string (1988 U-Boat Badge .. 1993 Knight's Cross).
    pub fn string(self) -> u32 {
        1988 + self.code() as u32
    }

    /// Index (save files).
    pub fn code(self) -> u8 {
        self as u8
    }

    /// From an index.
    pub fn from_code(code: u8) -> Option<Medal> {
        Medal::ALL.get(usize::from(code)).copied()
    }

    /// The Iron Cross first class and the higher crosses (`HpStep1stClass`).
    pub fn first_class(self) -> bool {
        matches!(
            self,
            Medal::IronCross1 | Medal::GermanCross | Medal::KnightsCross
        )
    }

    /// The medal a man must hold first (`Need to award %s medal first!`, string 1765): the
    /// badge before the clasp; the Iron Cross second class before the first class, that
    /// before the German Cross and that before the Knight's Cross (*ours*: the order of the
    /// file's `[MEDALS_CREW]` thresholds).
    pub fn requires(self) -> Option<Medal> {
        match self {
            Medal::FrontClasp => Some(Medal::Badge),
            Medal::IronCross1 => Some(Medal::IronCross2),
            Medal::GermanCross => Some(Medal::IronCross1),
            Medal::KnightsCross => Some(Medal::GermanCross),
            Medal::Badge | Medal::IronCross2 => None,
        }
    }
}

/// One man of the career.
#[derive(Debug, Clone, PartialEq)]
pub struct Crewman {
    /// Stable id within the career.
    pub id: u32,
    /// Name (from the data's rosters).
    pub name: String,
    /// Grade: the `[CREW_n]` rank row (0..8).
    pub grade: u8,
    /// Experience points.
    pub experience: f64,
    /// Patrols made.
    pub patrols: u32,
    /// Qualifications (ids 0..8).
    pub qualifications: Vec<u8>,
    /// Medals held.
    pub medals: Vec<Medal>,
    /// Compartment id (0..11) aboard; -1 = not placed.
    pub compartment: i64,
    /// Wounded on the last patrol (heals in base).
    pub wounded: bool,
    /// Extra hit points from medals.
    pub hp_bonus: f64,
    /// Morale floor raised by medals.
    pub morale_bonus: f64,
    /// Fatigue ceiling lowered by medals.
    pub fatigue_bonus: f64,
    /// The career's patrol count when he was last qualified (one per patrol).
    pub qualified_at: Option<u32>,
    /// The roster's appearance index (`HeadIdx`), for the crew figures.
    pub head: i64,
}

impl Crewman {
    /// His group.
    pub fn group(&self) -> Group {
        Group::of_grade(self.grade)
    }

    /// The most qualifications his rank allows: officers by rank (sub-lieutenant 1,
    /// lieutenant jr 2, lieutenant sr 3: the rosters' counts), petty officers 1, seamen 0
    /// (`notes/content/rules/crew.md`).
    pub fn max_qualifications(&self) -> usize {
        match self.group() {
            Group::Officer => usize::from(self.grade.saturating_sub(5)).clamp(1, 3),
            Group::Petty => 1,
            Group::Sailor => 0,
        }
    }

    /// Every qualification his rank allows is held (at least one).
    pub fn fully_qualified(&self) -> bool {
        self.qualifications.len() >= self.max_qualifications().max(1)
    }

    /// The price to enlist him (renown): his experience (*ours*, matching the observed
    /// value 400 of first-lieutenant recruits, whose rank's `Experience` is 400;
    /// `notes/observed/career/career-menus.md`).
    pub fn value(&self) -> f64 {
        self.experience.round()
    }

    /// The rank's menu string (160 Seaman .. 168 Lieutenant Sr.).
    pub fn rank_string(&self) -> u32 {
        160 + u32::from(self.grade.min(8))
    }

    /// The man for the simulation's crew (`opensh_sim::crew`): rank values from `rules`,
    /// his experience, qualifications, patrols, medal bonuses, the career id as the roster
    /// slot.
    pub fn roster_entry(&self, rules: &CrewRules) -> RosterEntry {
        let rank = rules.rank(self.grade);
        let mut m = opensh_sim::crew::CrewMember::new(
            self.name.clone(),
            self.group().crew_type(),
            self.grade,
            &rank,
        );
        for q in &self.qualifications {
            if let Some(q) = Qualification::from_id(i64::from(*q)) {
                m.add_qualification(q);
            }
        }
        m.experience = self.experience;
        m.patrols = self.patrols;
        m.hit_points = rank.hit_points + self.hp_bonus;
        m.morale = rank.morale_max;
        m.health = if self.wounded {
            Health::Wounded
        } else {
            Health::Healthy
        };
        m.roster_slot = self.id;
        m.fatigue_ceiling_cut = self.fatigue_bonus.max(0.0);
        RosterEntry {
            member: m,
            compartment: self.compartment,
        }
    }
}

/// Why a barracks action is refused: each with the data's menu string.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CrewRefusal {
    /// No such man.
    NoMan,
    /// The group is full (`Too many officers!` 101, `Too many POs!` 106, `Too many
    /// sailors!` 108).
    GroupFull(Group),
    /// The group would fall below its minimum (1964..1966).
    GroupMinimum(Group),
    /// Renown below the price (`Not enough renown!` 105).
    NotEnoughRenown,
    /// The compartment is full (107) or the boat has none.
    CompartmentFull,
    /// Qualifications only for petty officers and officers (1773).
    QualificationRank,
    /// A petty officer holds one qualification at most (1774).
    PettyOneQualification,
    /// The rank's number of qualifications is reached (1775).
    MaxQualifications,
    /// One qualification per man and patrol (1772).
    OnePerPatrol,
    /// He must complete a patrol first (1776, medals 1763).
    NeedPatrol,
    /// No radioman qualification for officers (1962).
    RadioOfficer,
    /// He already holds it (1963 qualification, 1764 medal).
    AlreadyHas,
    /// Experience too low for the next rank (1767 `Cannot promote. Need %.1f experience`).
    NeedExperience(f64),
    /// Highest rank (1769).
    HighestRank,
    /// Promoting would leave too few men of his group (1779 petty officers, 1781 sailors).
    TooFewAfter(Group),
    /// Promoting would put too many men in the new group (1768 `Too many %s on the U-boat`).
    TooManyAfter(Group),
    /// No promotion or medal of that kind to hand out.
    NoneToAward,
    /// The medal before it is missing (1765 `Need to award %s medal first!`).
    NeedMedal(Medal),
}

impl CrewRefusal {
    /// The data's menu string of the message.
    pub fn string(&self) -> Option<u32> {
        Some(match self {
            CrewRefusal::NoMan | CrewRefusal::NoneToAward => return None,
            CrewRefusal::GroupFull(Group::Officer) => 101,
            CrewRefusal::GroupFull(Group::Petty) => 106,
            CrewRefusal::GroupFull(Group::Sailor) => 108,
            CrewRefusal::GroupMinimum(Group::Officer) => 1964,
            CrewRefusal::GroupMinimum(Group::Petty) => 1965,
            CrewRefusal::GroupMinimum(Group::Sailor) => 1966,
            CrewRefusal::NotEnoughRenown => 105,
            CrewRefusal::CompartmentFull => 107,
            CrewRefusal::QualificationRank => 1773,
            CrewRefusal::PettyOneQualification => 1774,
            CrewRefusal::MaxQualifications => 1775,
            CrewRefusal::OnePerPatrol => 1772,
            CrewRefusal::NeedPatrol => 1776,
            CrewRefusal::RadioOfficer => 1962,
            CrewRefusal::AlreadyHas => 1963,
            CrewRefusal::NeedExperience(_) => 1767,
            CrewRefusal::HighestRank => 1769,
            CrewRefusal::TooFewAfter(Group::Sailor) => 1781,
            CrewRefusal::TooFewAfter(_) => 1779,
            CrewRefusal::TooManyAfter(_) => 1768,
            CrewRefusal::NeedMedal(_) => 1765,
        })
    }
}

impl std::fmt::Display for CrewRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

/// Promotions and medals the crew earned, to hand out (`Your crew earned`, string 1955).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tokens {
    /// Promotions.
    pub promotions: u32,
    /// Medals by kind.
    pub medals: Vec<(Medal, u32)>,
}

impl Tokens {
    /// Medals of a kind left.
    pub fn medals_of(&self, m: Medal) -> u32 {
        self.medals
            .iter()
            .find(|(k, _)| *k == m)
            .map_or(0, |(_, n)| *n)
    }

    pub(crate) fn add_medals(&mut self, m: Medal, n: u32) {
        if n == 0 {
            return;
        }
        match self.medals.iter_mut().find(|(k, _)| *k == m) {
            Some((_, c)) => *c += n,
            None => {
                self.medals.push((m, n));
                self.medals.sort_unstable();
            }
        }
    }

    pub(crate) fn take_medal(&mut self, m: Medal) -> bool {
        match self.medals.iter_mut().find(|(k, n)| *k == m && *n > 0) {
            Some((_, n)) => {
                *n -= 1;
                self.medals.retain(|(_, n)| *n > 0);
                true
            }
            None => false,
        }
    }
}

/// The crew part of a career.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Barracks {
    /// The crew.
    pub men: Vec<Crewman>,
    /// Men in base who can be enlisted (`CREWMAN IN BASE`).
    pub recruits: Vec<Crewman>,
    /// Promotions and medals to hand out.
    pub tokens: Tokens,
    /// The roster tier the career's crews come from (1..3).
    pub tier: u8,
    /// The next man id.
    pub next_id: u32,
}

impl Barracks {
    /// A man of the crew.
    pub fn man(&self, id: u32) -> Option<&Crewman> {
        self.men.iter().find(|m| m.id == id)
    }

    /// Men of a group aboard.
    pub fn count(&self, g: Group) -> u32 {
        self.men.iter().filter(|m| m.group() == g).count() as u32
    }
}

/// Recruits on offer per group (*ours*: three officers were observed in base,
/// `notes/observed/career/career-menus.md`).
pub const RECRUITS_PER_GROUP: usize = 3;

/// A man from a roster entry.
pub fn from_roster(id: u32, e: &RosterEntry, head: i64) -> Crewman {
    let m = &e.member;
    Crewman {
        id,
        name: m.name.clone(),
        grade: m.grade,
        experience: m.experience,
        patrols: m.patrols,
        qualifications: m.qualifications().iter().map(|q| *q as u8).collect(),
        medals: Vec::new(),
        compartment: e.compartment,
        wounded: false,
        hp_bonus: 0.0,
        morale_bonus: 0.0,
        fatigue_bonus: 0.0,
        qualified_at: None,
        head,
    }
}

/// The rosters of a data set by (type label, tier).
#[derive(Debug, Clone, Default)]
pub struct Rosters {
    /// (label, tier, entries in slot order).
    pub files: Vec<(String, u8, Vec<RosterEntry>)>,
}

impl Rosters {
    /// Reads `crew_config_<label>_<tier>.cfg` for the four type labels and tiers 1..3.
    pub fn load(vfs: &opensh_vfs::Vfs, rules: &CrewRules) -> Rosters {
        let mut files = Vec::new();
        for label in ["II", "VII", "IX", "XXI"] {
            for tier in 1..=3u8 {
                let path = opensh_sim::crew::data::roster_path(label, tier);
                let Ok(bytes) = vfs.read(&path) else {
                    continue;
                };
                let ini = Ini::parse(&bytes, opensh_formats::ini::Comments::Inline);
                files.push((
                    label.to_string(),
                    tier,
                    opensh_sim::crew::data::parse_roster(&ini, rules),
                ));
            }
        }
        Rosters { files }
    }

    /// The roster of a boat type at a tier.
    pub fn get(&self, boat_type: usize, tier: u8) -> Option<&[RosterEntry]> {
        let label = BoatLayout::full(boat_type).label;
        self.files
            .iter()
            .find(|(l, t, _)| *l == label && *t == tier)
            .map(|(_, _, e)| e.as_slice())
    }
}

impl Barracks {
    /// The starting crew of a boat type: the men aboard in the tier's roster, in roster
    /// order, up to the boat's maximum per group (*ours*: tier 1 for a new career).
    pub fn new_crew(
        rosters: &Rosters,
        rules: &BarracksRules,
        boat_type: usize,
        tier: u8,
    ) -> Barracks {
        let mut b = Barracks {
            tier,
            ..Barracks::default()
        };
        for e in rosters.get(boat_type, tier).unwrap_or(&[]) {
            if e.compartment < 0 {
                continue;
            }
            let g = match e.member.crew_type {
                CrewType::Officer => Group::Officer,
                CrewType::PettyOfficer => Group::Petty,
                CrewType::Sailor => Group::Sailor,
            };
            if b.count(g) >= rules.size(boat_type, g).1 {
                continue;
            }
            let id = b.next_id;
            b.next_id += 1;
            b.men.push(from_roster(id, e, 0));
        }
        b
    }

    /// Fills the recruits: men of the next tier's roster (the tier above the crew's, at
    /// most 3) whose names are not in the crew, [`RECRUITS_PER_GROUP`] per group, chosen
    /// with `seed` (*ours*: observed recruits are first lieutenants, the tier-2 officers'
    /// rank, beside a tier-1 crew).
    pub fn refresh_recruits(&mut self, rosters: &Rosters, boat_type: usize, seed: u64) {
        self.recruits.clear();
        let tier = (self.tier + 1).min(3);
        let roster = rosters.get(boat_type, tier).unwrap_or(&[]);
        for g in Group::ALL {
            let mut pool: Vec<&RosterEntry> = roster
                .iter()
                .filter(|e| Group::of_grade(e.member.grade) == g)
                .filter(|e| !self.men.iter().any(|m| m.name == e.member.name))
                .collect();
            pool.sort_by_key(|e| {
                Roll::new(seed, Purpose::Recruits, &[u64::from(e.member.roster_slot)]).u64(0)
            });
            for e in pool.into_iter().take(RECRUITS_PER_GROUP) {
                let id = self.next_id;
                self.next_id += 1;
                let mut man = from_roster(id, e, 0);
                man.compartment = -1;
                self.recruits.push(man);
            }
        }
    }
}

/// A free compartment for a man of `g` on boat type `t`: the bow quarters, else the stern
/// quarters, else any with room (*ours*).
pub(crate) fn free_place(b: &Barracks, t: usize, except: Option<u32>) -> i64 {
    let layout = BoatLayout::full(t);
    let used = |c: Compartment| {
        b.men
            .iter()
            .filter(|m| Some(m.id) != except && m.compartment == c.id() as i64)
            .count() as u32
    };
    [Compartment::BowQuarters, Compartment::SternQuarters]
        .into_iter()
        .chain(Compartment::ALL)
        .find(|c| layout.has(*c) && used(*c) < layout.capacity(*c))
        .map_or(Compartment::BowQuarters.id() as i64, |c| c.id() as i64)
}
