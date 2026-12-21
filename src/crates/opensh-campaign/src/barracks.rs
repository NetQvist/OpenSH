//! The barracks between patrols (`documentation/campaign/careers/barracks.md`, "Barracks and awards"): the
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
//! (`documentation/saves.md`, "Career").

use opensh_formats::ini::Ini;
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

/// Crew medals, in the order of their menu strings 1988..1997; the wound badge last
/// (string 338, its own menu string as the awards mode's choice).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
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
    /// Wound badge: only for a man wounded on the last patrol (the data's refusal 1760
    /// `Crewman not wounded during last patrol`); one per man so wounded (*ours*).
    Wound,
}

impl Medal {
    /// All crew medals.
    pub const ALL: [Medal; 7] = [
        Medal::Badge,
        Medal::FrontClasp,
        Medal::GermanCross,
        Medal::IronCross2,
        Medal::IronCross1,
        Medal::KnightsCross,
        Medal::Wound,
    ];

    /// The medal's menu string (1988 U-Boat Badge .. 1993 Knight's Cross; 338 Wound
    /// Badge).
    pub fn string(self) -> u32 {
        match self {
            Medal::Wound => 338,
            m => 1988 + m.code() as u32,
        }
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
    /// Iron Cross second class, first class, German Cross and Knight's Cross are a ladder
    /// (each needs the one below, so all lower ones); the clasp, the badge and the wound badge
    /// can each be given once, in any order (twoteam/crew_spec_two_team.md 5.3 (A), round 5).
    pub fn requires(self) -> Option<Medal> {
        match self {
            Medal::IronCross1 => Some(Medal::IronCross2),
            Medal::GermanCross => Some(Medal::IronCross1),
            Medal::KnightsCross => Some(Medal::GermanCross),
            Medal::Badge | Medal::FrontClasp | Medal::IronCross2 | Medal::Wound => None,
        }
    }

    /// The men who could still receive this medal from a patrol's count: those who do not
    /// hold it yet, for a graded medal only those who hold the grade below ([`Self::requires`]),
    /// for the wound badge only the wounded (twoteam/behaviour_spec_two_team.md 4.9 (A)).
    pub fn eligible(self, men: &[Crewman]) -> u32 {
        men.iter()
            .filter(|m| !m.medals.contains(&self))
            .filter(|m| self.requires().is_none_or(|r| m.medals.contains(&r)))
            .filter(|m| self != Medal::Wound || m.wounded)
            .count() as u32
    }
}

/// One man of the career.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Crewman {
    /// Stable id within the career.
    pub id: u32,
    /// Name (from the data's rosters).
    #[serde(default)]
    pub name: String,
    /// Grade: the `[CREW_n]` rank row (0..8).
    #[serde(default)]
    pub grade: u8,
    /// Experience points.
    #[serde(default)]
    pub experience: f64,
    /// Patrols made.
    #[serde(default)]
    pub patrols: u32,
    /// Qualifications (ids 0..8).
    #[serde(default)]
    pub qualifications: Vec<u8>,
    /// Medals held.
    #[serde(default)]
    pub medals: Vec<Medal>,
    /// Compartment id (0..11) aboard; -1 = not placed.
    #[serde(default)]
    pub compartment: i64,
    /// Wounded on the last patrol (heals in base).
    #[serde(default)]
    pub wounded: bool,
    /// The career's patrol count after the last patrol he came back wounded from (the
    /// wound badge's condition, refusal 1760; the file's line 1766).
    #[serde(default)]
    pub wounded_at: Option<u32>,
    /// Extra hit points from medals.
    #[serde(default)]
    pub hp_bonus: f64,
    /// The U-boat war badge's share the morale floor is raised by (`IncreaseMoraleMin`).
    #[serde(default)]
    pub morale_bonus: f64,
    /// The wound badge's share the fatigue ceiling is lowered by (`DecreaseFatigueMax`).
    #[serde(default)]
    pub fatigue_bonus: f64,
    /// The career's patrol count when he was last qualified (one per patrol).
    #[serde(default)]
    pub qualified_at: Option<u32>,
    /// The roster's appearance index (`HeadIdx`), for the crew figures.
    #[serde(default)]
    pub head: i64,
}

impl Crewman {
    /// Adds what holding `medal` gives (`[MEDALS_CREW]`, `rules`): its hit points
    /// (`HpStep`, the first-class and higher `HpStep1stClass`); the U-boat war badge sets
    /// the morale floor's share (`IncreaseMoraleMin`) and the wound badge the fatigue
    /// ceiling's (`DecreaseFatigueMax`), once each: they do not add up per decoration
    /// (twoteam/crew_spec_two_team.md 5.3 (A), which decoration each is: A?).
    pub fn add_medal_bonuses(&mut self, medal: Medal, rules: &MedalRules) {
        self.hp_bonus += if medal.first_class() {
            rules.hp_step_first
        } else {
            rules.hp_step
        };
        match medal {
            Medal::Badge => self.morale_bonus = rules.morale,
            Medal::Wound => self.fatigue_bonus = rules.fatigue,
            _ => {}
        }
    }

    /// His group.
    pub fn group(&self) -> Group {
        Group::of_grade(self.grade)
    }

    /// The most qualifications he can be given: officers three in all, petty officers one,
    /// seamen none (twoteam/crew_spec_two_team.md 3.2 (A), round 5).
    pub fn max_qualifications(&self) -> usize {
        match self.group() {
            Group::Officer => 3,
            Group::Petty => 1,
            Group::Sailor => 0,
        }
    }

    /// How many qualifications the rosters give a man of his rank (observed: sub-lieutenant 1,
    /// lieutenant jr 2, lieutenant sr 3, `notes/content/rules/crew.md`): a recruit starts with
    /// them; training can add up to [`Self::max_qualifications`].
    pub fn rank_qualifications(&self) -> usize {
        match self.group() {
            Group::Officer => usize::from(self.grade.saturating_sub(5)).clamp(1, 3),
            _ => self.max_qualifications(),
        }
    }

    /// Every qualification his rank allows is held (at least one).
    pub fn fully_qualified(&self) -> bool {
        self.qualifications.len() >= self.max_qualifications().max(1)
    }

    /// The price to enlist him (renown): his experience (*ours*; 400 for first-lieutenant
    /// recruits, whose rank's `Experience` is 400).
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
        // The decorations' hit points are his own ceiling aboard (`CrewMember::hp_bonus`):
        // the bunks heal him back to it.
        m.hp_bonus = self.hp_bonus.max(0.0);
        m.hit_points = m.max_hit_points(&rank);
        m.morale = rank.morale_max;
        m.health = if self.wounded {
            Health::Wounded
        } else {
            Health::Healthy
        };
        m.roster_slot = self.id;
        m.fatigue_ceiling_cut = self.fatigue_bonus.max(0.0);
        m.morale_floor_raise = self.morale_bonus.max(0.0);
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
    /// The wound badge for a man not wounded on the last patrol (1760).
    NotWounded,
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
            CrewRefusal::NotWounded => 1760,
        })
    }
}

impl std::fmt::Display for CrewRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

/// Promotions and medals the crew earned, to hand out (`Your crew earned`, string 1955).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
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
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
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

/// Recruits on offer per group: three officers in base for each boat.
pub const RECRUITS_PER_GROUP: usize = 3;

/// The roster tier recruits come from: tier 2 (observed: officer recruits are lieutenants
/// jr., the tier-2 officers' rank, beside tier-1 and tier-3 crews; petty officers and
/// sailors *ours*, the same tier).
pub const RECRUIT_TIER: u8 = 2;

/// One recruit in this many comes from the tier-3 roster (observed: one lieutenant sr.
/// among twelve officer recruits on four boats; *ours*: the share).
pub const RECRUIT_TIER3_ONE_IN: u64 = 12;

/// The roster tier of a new career's crew by its start year: 1939-1940 tier 1, 1941-1942
/// tier 2, 1943 on tier 3 (twoteam/crew_spec_two_team.md 1.4 (A); the observed career starts
/// agree: the 1939 crews are the tier-1 rosters', the 1943 Type IXC's the tier-3 roster's).
/// A Type XXI's: [`start_tier_of`].
pub fn start_tier(year: i32) -> u8 {
    opensh_sim::crew::tier_for_year("VII", year)
}

/// [`start_tier`] of a boat type (`[SUBMARINEn]` index; 3 = the Type XXI: 1943 and before
/// tier 1, 1944 tier 2, 1945 tier 3, twoteam/crew_spec_two_team.md 1.4 (A)).
pub fn start_tier_of(boat_type: usize, year: i32) -> u8 {
    let label = if boat_type == 3 { "XXI" } else { "VII" };
    opensh_sim::crew::tier_for_year(label, year)
}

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
        wounded_at: None,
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
    /// `Experience` of the ranks `[CREW_0..8]` by grade.
    pub rank_experience: Vec<f64>,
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
        Rosters {
            files,
            rank_experience: (0..9).map(|g| rules.rank(g).experience).collect(),
        }
    }

    /// The first names and surnames of every man in the rosters (split at the last space),
    /// each list sorted and without repeats.
    pub fn name_parts(&self) -> (Vec<String>, Vec<String>) {
        let mut firsts = Vec::new();
        let mut lasts = Vec::new();
        for (_, _, entries) in &self.files {
            for e in entries {
                if let Some((f, l)) = e.member.name.trim().rsplit_once(' ') {
                    firsts.push(f.trim().to_string());
                    lasts.push(l.trim().to_string());
                }
            }
        }
        for v in [&mut firsts, &mut lasts] {
            v.retain(|s| !s.is_empty());
            v.sort_unstable();
            v.dedup();
        }
        (firsts, lasts)
    }

    /// The highest grade of `g` whose rank experience `experience` reaches (the grade a
    /// man's experience gives him; `None` without the rank table).
    pub fn grade_for(&self, g: Group, experience: f64) -> Option<u8> {
        let grades = match g {
            Group::Sailor => 0..=2u8,
            Group::Petty => 3..=5,
            Group::Officer => 6..=8,
        };
        let lowest = *grades.start();
        let reached = grades
            .filter(|&k| {
                self.rank_experience
                    .get(usize::from(k))
                    .is_some_and(|&x| x <= experience)
            })
            .max();
        (!self.rank_experience.is_empty()).then(|| reached.unwrap_or(lowest))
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
    /// order, up to the boat's maximum per group, each in his start compartment
    /// ([`RosterEntry::start_compartment`]), gun crews in the bow quarters (in port; observed
    /// on the barracks page at career start).
    pub fn new_crew(
        rosters: &Rosters,
        rules: &BarracksRules,
        boat_type: usize,
        tier: u8,
    ) -> Barracks {
        let entries = rosters.get(boat_type, tier).unwrap_or(&[]);
        Barracks::from_entries(entries, rules, boat_type, tier, |_, _| {})
    }

    /// A crew from roster entries (a data roster, or an imported career's crew file in the
    /// same form, `crate::import`): the men aboard in entry order, up to the boat's maximum
    /// per group, each in his start compartment, gun crews in the bow quarters; `extra`
    /// completes each man from his entry.
    pub fn from_entries(
        entries: &[RosterEntry],
        rules: &BarracksRules,
        boat_type: usize,
        tier: u8,
        mut extra: impl FnMut(&RosterEntry, &mut Crewman),
    ) -> Barracks {
        let mut b = Barracks {
            tier,
            ..Barracks::default()
        };
        let layout = BoatLayout::full(boat_type);
        for e in entries {
            // Gun crews start in the bow quarters (`start_compartment`).
            let Some(place) = e.start_compartment(&layout) else {
                continue;
            };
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
            let mut man = from_roster(id, e, 0);
            man.compartment = place.id() as i64;
            extra(e, &mut man);
            b.men.push(man);
        }
        b
    }

    /// Fills the recruits: [`RECRUITS_PER_GROUP`] men per group, chosen with `seed` from the
    /// [`RECRUIT_TIER`] roster of the boat type, one in [`RECRUIT_TIER3_ONE_IN`] from the
    /// tier-3 roster; officers hold exactly the qualifications their rank allows (observed:
    /// lieutenants jr. two, the lieutenant sr. three; *ours*: the added ones drawn with
    /// `seed`, never radioman). Each gets a name of the rosters' first names and surnames
    /// recombined, not borne by the crew or another recruit (observed recruits' names mix
    /// the rosters' names; *ours*: the draw).
    pub fn refresh_recruits(&mut self, rosters: &Rosters, boat_type: usize, seed: u64) {
        self.recruits.clear();
        let (firsts, lasts) = rosters.name_parts();
        let mut used: Vec<(u8, u32)> = Vec::new();
        for g in Group::ALL {
            for k in 0..RECRUITS_PER_GROUP as u64 {
                let roll = Roll::new(seed, Purpose::Recruits, &[u64::from(g.code()), k]);
                let senior = roll.u64(0).is_multiple_of(RECRUIT_TIER3_ONE_IN);
                let tiers = if senior {
                    [3, RECRUIT_TIER]
                } else {
                    [RECRUIT_TIER, 3]
                };
                let pick = tiers.into_iter().find_map(|tier| {
                    rosters
                        .get(boat_type, tier)
                        .unwrap_or(&[])
                        .iter()
                        .filter(|e| Group::of_grade(e.member.grade) == g)
                        .filter(|e| !used.contains(&(tier, e.member.roster_slot)))
                        .min_by_key(|e| {
                            Roll::new(
                                seed,
                                Purpose::Recruits,
                                &[u64::from(tier), u64::from(e.member.roster_slot)],
                            )
                            .u64(0)
                        })
                        .map(|e| (tier, e))
                });
                let Some((tier, e)) = pick else {
                    break;
                };
                used.push((tier, e.member.roster_slot));
                let id = self.next_id;
                self.next_id += 1;
                let mut man = from_roster(id, e, 0);
                man.compartment = -1;
                // The rank his experience gives (observed: the 1943 IXC's recruits, whose
                // roster rows read grade 8 with experience 400, are lieutenants jr. at 400).
                if let Some(grade) = rosters.grade_for(g, man.experience) {
                    man.grade = grade;
                }
                let taken = |name: &str| {
                    self.men
                        .iter()
                        .chain(&self.recruits)
                        .any(|m| m.name == name)
                };
                if let Some(name) = (0..32u64)
                    .filter(|_| !firsts.is_empty() && !lasts.is_empty())
                    .map(|n| {
                        let f = &firsts[roll.u64(100 + 2 * n) as usize % firsts.len()];
                        let l = &lasts[roll.u64(101 + 2 * n) as usize % lasts.len()];
                        format!("{f} {l}")
                    })
                    .find(|name| !taken(name))
                {
                    man.name = name;
                }
                if g == Group::Officer {
                    man.qualifications.truncate(man.rank_qualifications());
                    let mut n = 1;
                    while man.qualifications.len() < man.rank_qualifications() {
                        let mut free: Vec<u8> = (0..9u8)
                            .filter(|q| {
                                *q != Qualification::Radio as u8 && !man.qualifications.contains(q)
                            })
                            .collect();
                        if free.is_empty() {
                            break;
                        }
                        let i = roll.u64(n) as usize % free.len();
                        man.qualifications.push(free.swap_remove(i));
                        n += 1;
                    }
                }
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
