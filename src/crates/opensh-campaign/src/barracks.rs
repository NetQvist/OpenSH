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

use crate::career::{Career, LogEvent};
use crate::rng::{Purpose, Roll};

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

    fn add_medals(&mut self, m: Medal, n: u32) {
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

    fn take_medal(&mut self, m: Medal) -> bool {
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

/// The barracks rules of a data set.
#[derive(Debug, Clone, PartialEq)]
pub struct BarracksRules {
    /// Ranks (`[CREW_0..8]`), efficiency and fatigue tables.
    pub crew: CrewRules,
    /// `[PROMOTIONS] RenownStep0..3`: patrol renown for one more promotion each.
    pub promotion_steps: Vec<f64>,
    /// `[MEDALS_CREW]`.
    pub medals: MedalRules,
    /// Crew size per boat type: (min, max) of officers, petty officers, seamen.
    pub sizes: Vec<[(u32, u32); 3]>,
}

/// `[MEDALS_CREW]` (stock values by default).
#[derive(Debug, Clone, PartialEq)]
pub struct MedalRules {
    /// `RenownStep`: patrol renown per U-boat badge.
    pub badge_renown: f64,
    /// `SunkInPatrol`: tonnage in one patrol for a front clasp.
    pub clasp_tonnage: f64,
    /// `RenownStep2ndClass`: tonnage for an Iron Cross second class (file comment).
    pub cross2_tonnage: f64,
    /// `SunkInPatrol1stClass`: tonnage for an Iron Cross first class.
    pub cross1_tonnage: f64,
    /// `SunkInPatrolGerman`: tonnage for a German Cross.
    pub german_tonnage: f64,
    /// `SunkInPatrolKnights`: tonnage for a Knight's Cross.
    pub knights_tonnage: f64,
    /// `HpStep`: hit points a medal adds.
    pub hp_step: f64,
    /// `HpStep1stClass`: hit points the first-class and higher medals add.
    pub hp_step_first: f64,
    /// `Experience`: factor on the experience a decorated man gains.
    pub experience: f64,
    /// `DecreaseFatigueMax`.
    pub fatigue: f64,
    /// `IncreaseMoraleMin`.
    pub morale: f64,
}

impl Default for MedalRules {
    fn default() -> Self {
        MedalRules {
            badge_renown: 500.0,
            clasp_tonnage: 5000.0,
            cross2_tonnage: 20000.0,
            cross1_tonnage: 30000.0,
            german_tonnage: 40000.0,
            knights_tonnage: 50000.0,
            hp_step: 5.0,
            hp_step_first: 10.0,
            experience: 1.25,
            fatigue: 0.1,
            morale: 0.1,
        }
    }
}

fn num(s: &Section, k: &str) -> Option<f64> {
    s.get(k)
        .map(|v| v.split(';').next().unwrap_or(v).trim())
        .and_then(|v| v.parse().ok())
}

impl Default for BarracksRules {
    fn default() -> Self {
        BarracksRules {
            crew: CrewRules::from_ini(&Ini::default()),
            promotion_steps: vec![500.0, 1000.0, 1500.0, 2000.0],
            medals: MedalRules::default(),
            sizes: Vec::new(),
        }
    }
}

impl BarracksRules {
    /// From the parsed `Basic.cfg`.
    pub fn parse(basic: &Ini) -> BarracksRules {
        let mut r = BarracksRules {
            crew: CrewRules::from_ini(basic),
            ..BarracksRules::default()
        };
        if let Some(s) = basic.section("PROMOTIONS") {
            let steps: Vec<f64> = (0..8)
                .map_while(|k| num(s, &format!("RenownStep{k}")))
                .collect();
            if !steps.is_empty() {
                r.promotion_steps = steps;
            }
        }
        if let Some(s) = basic.section("MEDALS_CREW") {
            let m = &mut r.medals;
            let set = |k: &str, v: &mut f64| {
                if let Some(x) = num(s, k) {
                    *v = x;
                }
            };
            set("RenownStep", &mut m.badge_renown);
            set("SunkInPatrol", &mut m.clasp_tonnage);
            set("RenownStep2ndClass", &mut m.cross2_tonnage);
            set("SunkInPatrol1stClass", &mut m.cross1_tonnage);
            set("SunkInPatrolGerman", &mut m.german_tonnage);
            set("SunkInPatrolKnights", &mut m.knights_tonnage);
            set("HpStep", &mut m.hp_step);
            set("HpStep1stClass", &mut m.hp_step_first);
            set("Experience", &mut m.experience);
            set("DecreaseFatigueMax", &mut m.fatigue);
            set("IncreaseMoraleMin", &mut m.morale);
        }
        r.sizes = (0..16)
            .map_while(|t| basic.section(&format!("SUBMARINE{t}")))
            .map(|s| {
                let p = |a: &str, b: &str| {
                    (
                        num(s, a).unwrap_or(0.0).max(0.0) as u32,
                        num(s, b).unwrap_or(0.0).max(0.0) as u32,
                    )
                };
                [
                    p("NrMinOff", "NrMaxOff"),
                    p("NrMinPO", "NrMaxPO"),
                    p("NrMinSeamen", "NrMaxSeamen"),
                ]
            })
            .collect();
        r
    }

    /// (min, max) men of a group on boat type `t` (no limit when the data has none).
    pub fn size(&self, t: usize, g: Group) -> (u32, u32) {
        let i = match g {
            Group::Officer => 0,
            Group::Petty => 1,
            Group::Sailor => 2,
        };
        self.sizes
            .get(t)
            .map(|s| s[i])
            .filter(|(_, max)| *max > 0)
            .unwrap_or((0, u32::MAX))
    }

    /// Experience needed for a grade.
    pub fn experience_of(&self, grade: u8) -> f64 {
        self.crew.rank(grade).experience
    }

    /// Promotions earned by a patrol of `renown`: one per `RenownStep<k>` reached
    /// (*ours*: reading of the four rising steps).
    pub fn promotions_for(&self, renown: f64) -> u32 {
        self.promotion_steps
            .iter()
            .filter(|s| renown >= **s)
            .count() as u32
    }

    /// Medals earned by a patrol of `renown` and `tonnage` (*ours*: one badge per
    /// `RenownStep`, at most `cap`; one of each tonnage medal whose threshold is reached).
    pub fn medals_for(&self, renown: f64, tonnage: f64, cap: u32) -> Vec<(Medal, u32)> {
        let m = &self.medals;
        let badges = if m.badge_renown > 0.0 {
            ((renown.max(0.0) / m.badge_renown).floor() as u32).min(cap)
        } else {
            0
        };
        let mut out = vec![(Medal::Badge, badges)];
        for (medal, t) in [
            (Medal::FrontClasp, m.clasp_tonnage),
            (Medal::IronCross2, m.cross2_tonnage),
            (Medal::IronCross1, m.cross1_tonnage),
            (Medal::GermanCross, m.german_tonnage),
            (Medal::KnightsCross, m.knights_tonnage),
        ] {
            out.push((medal, u32::from(t > 0.0 && tonnage >= t)));
        }
        out.retain(|(_, n)| *n > 0);
        out
    }
}

/// Experience every man aboard gains on a patrol: 5 plus 1 per 100 renown the patrol
/// earned (*ours*; the data has no rule).
pub fn patrol_experience(renown: f64) -> f64 {
    5.0 + renown.max(0.0) / 100.0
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
fn free_place(b: &Barracks, t: usize, except: Option<u32>) -> i64 {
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

impl Career {
    /// Enlists a recruit for his value in renown.
    pub fn enlist(&mut self, rules: &BarracksRules, id: u32) -> Result<f64, CrewRefusal> {
        let i = self
            .barracks
            .recruits
            .iter()
            .position(|m| m.id == id)
            .ok_or(CrewRefusal::NoMan)?;
        let g = self.barracks.recruits[i].group();
        if self.barracks.count(g) >= rules.size(self.boat.0, g).1 {
            return Err(CrewRefusal::GroupFull(g));
        }
        let price = self.barracks.recruits[i].value();
        if self.renown < price {
            return Err(CrewRefusal::NotEnoughRenown);
        }
        let mut man = self.barracks.recruits.remove(i);
        man.compartment = free_place(&self.barracks, self.boat.0, None);
        self.renown -= price;
        self.log(LogEvent::Enlisted {
            name: man.name.clone(),
            price,
        });
        self.barracks.men.push(man);
        self.sync_crew_count();
        Ok(price)
    }

    /// Dismisses a man (he stays in base, among the recruits).
    pub fn dismiss(&mut self, rules: &BarracksRules, id: u32) -> Result<(), CrewRefusal> {
        let i = self
            .barracks
            .men
            .iter()
            .position(|m| m.id == id)
            .ok_or(CrewRefusal::NoMan)?;
        let g = self.barracks.men[i].group();
        if self.barracks.count(g) <= rules.size(self.boat.0, g).0 {
            return Err(CrewRefusal::GroupMinimum(g));
        }
        let mut man = self.barracks.men.remove(i);
        self.log(LogEvent::Dismissed {
            name: man.name.clone(),
        });
        man.compartment = -1;
        self.barracks.recruits.push(man);
        self.sync_crew_count();
        Ok(())
    }

    /// Moves a man to a compartment (the barracks' arrangement).
    pub fn assign(&mut self, id: u32, compartment: Compartment) -> Result<(), CrewRefusal> {
        let layout = BoatLayout::full(self.boat.0);
        let used = self
            .barracks
            .men
            .iter()
            .filter(|m| m.id != id && m.compartment == compartment.id() as i64)
            .count() as u32;
        if !layout.has(compartment) || used >= layout.capacity(compartment) {
            return Err(CrewRefusal::CompartmentFull);
        }
        let m = self
            .barracks
            .men
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or(CrewRefusal::NoMan)?;
        m.compartment = compartment.id() as i64;
        Ok(())
    }

    /// Qualifies a man (training ashore; free, one per man and patrol).
    pub fn qualify(&mut self, id: u32, q: Qualification) -> Result<(), CrewRefusal> {
        let patrols = self.patrols.len() as u32;
        let m = self
            .barracks
            .men
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or(CrewRefusal::NoMan)?;
        let q_id = q as u8;
        if m.group() == Group::Sailor {
            return Err(CrewRefusal::QualificationRank);
        }
        if m.qualifications.contains(&q_id) {
            return Err(CrewRefusal::AlreadyHas);
        }
        if m.group() == Group::Petty && !m.qualifications.is_empty() {
            return Err(CrewRefusal::PettyOneQualification);
        }
        if m.group() == Group::Officer {
            if q == Qualification::Radio {
                return Err(CrewRefusal::RadioOfficer);
            }
            // Sub-lieutenant 1, lieutenant jr 2, lieutenant sr 3 (the rosters' counts).
            let max = usize::from(m.grade.saturating_sub(5)).clamp(1, 3);
            if m.qualifications.len() >= max {
                return Err(CrewRefusal::MaxQualifications);
            }
        }
        if m.patrols == 0 {
            return Err(CrewRefusal::NeedPatrol);
        }
        if m.qualified_at == Some(patrols) {
            return Err(CrewRefusal::OnePerPatrol);
        }
        m.qualifications.push(q_id);
        m.qualifications.sort_unstable();
        m.qualified_at = Some(patrols);
        let name = m.name.clone();
        self.log(LogEvent::Qualified {
            name,
            qualification: q_id,
        });
        Ok(())
    }

    /// Promotes a man by one grade, using one earned promotion.
    pub fn promote(&mut self, rules: &BarracksRules, id: u32) -> Result<(), CrewRefusal> {
        let m = self.barracks.man(id).ok_or(CrewRefusal::NoMan)?;
        if m.grade >= 8 {
            return Err(CrewRefusal::HighestRank);
        }
        let need = rules.experience_of(m.grade + 1);
        if m.experience + 1e-9 < need {
            return Err(CrewRefusal::NeedExperience(need));
        }
        let (from, to) = (m.group(), Group::of_grade(m.grade + 1));
        if from != to {
            let t = self.boat.0;
            if self.barracks.count(to) >= rules.size(t, to).1 {
                return Err(CrewRefusal::TooManyAfter(to));
            }
            if self.barracks.count(from) <= rules.size(t, from).0 {
                return Err(CrewRefusal::TooFewAfter(from));
            }
        }
        if self.barracks.tokens.promotions == 0 {
            return Err(CrewRefusal::NoneToAward);
        }
        self.barracks.tokens.promotions -= 1;
        let m = self
            .barracks
            .men
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or(CrewRefusal::NoMan)?;
        m.grade += 1;
        if from != to {
            // A petty officer keeps one qualification at most.
            m.qualifications.truncate(1);
        }
        let (name, grade) = (m.name.clone(), m.grade);
        self.sync_crew_count();
        self.log(LogEvent::Promoted { name, grade });
        Ok(())
    }

    /// Awards an earned medal to a man.
    pub fn award(
        &mut self,
        rules: &BarracksRules,
        id: u32,
        medal: Medal,
    ) -> Result<(), CrewRefusal> {
        let m = self.barracks.man(id).ok_or(CrewRefusal::NoMan)?;
        if m.patrols == 0 {
            return Err(CrewRefusal::NeedPatrol);
        }
        if m.medals.contains(&medal) {
            return Err(CrewRefusal::AlreadyHas);
        }
        if let Some(r) = medal.requires()
            && !m.medals.contains(&r)
        {
            return Err(CrewRefusal::NeedMedal(r));
        }
        if !self.barracks.tokens.take_medal(medal) {
            return Err(CrewRefusal::NoneToAward);
        }
        let mr = &rules.medals;
        let m = self
            .barracks
            .men
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or(CrewRefusal::NoMan)?;
        m.medals.push(medal);
        m.medals.sort_unstable();
        m.hp_bonus += if medal.first_class() {
            mr.hp_step_first
        } else {
            mr.hp_step
        };
        m.morale_bonus += mr.morale;
        m.fatigue_bonus += mr.fatigue;
        let name = m.name.clone();
        self.log(LogEvent::Medal {
            name,
            medal: medal.code(),
        });
        Ok(())
    }

    /// The crew counts from the men aboard.
    pub fn sync_crew_count(&mut self) {
        self.crew = crate::career::CrewCount {
            officers: self.barracks.count(Group::Officer),
            petty: self.barracks.count(Group::Petty),
            seamen: self.barracks.count(Group::Sailor),
        };
    }

    /// Records how the men came back: `health` by man id (the simulation's roster slot);
    /// the dead leave the crew, the wounded heal in base (*ours*).
    pub fn crew_returned(&mut self, health: &[(u32, Health)]) {
        let mut lost = Vec::new();
        for m in &mut self.barracks.men {
            match health.iter().find(|(id, _)| *id == m.id).map(|(_, h)| *h) {
                Some(Health::Dead) => lost.push(m.id),
                Some(Health::Wounded) => m.wounded = true,
                _ => m.wounded = false,
            }
        }
        for id in lost {
            if let Some(i) = self.barracks.men.iter().position(|m| m.id == id) {
                let m = self.barracks.men.remove(i);
                self.log(LogEvent::Lost { name: m.name });
            }
        }
        self.sync_crew_count();
    }

    /// The crew's part of the end of a patrol: patrols and experience for the men aboard
    /// (decorated men gain `Experience` times more), the promotions and medals earned,
    /// the wounded healed for the next patrol (*ours*: the stay in base is weeks long).
    pub fn crew_after_patrol(&mut self, rules: &BarracksRules, renown: f64, tonnage: f64) {
        let gain = patrol_experience(renown);
        for m in &mut self.barracks.men {
            m.patrols += 1;
            let f = if m.medals.is_empty() {
                1.0
            } else {
                rules.medals.experience
            };
            m.experience += gain * f;
            m.wounded = false;
        }
        let promotions = rules.promotions_for(renown);
        self.barracks.tokens.promotions += promotions;
        let cap = self.barracks.men.len() as u32;
        let earned = rules.medals_for(renown, tonnage, cap);
        for &(m, n) in &earned {
            self.barracks.tokens.add_medals(m, n);
        }
        if promotions > 0 || !earned.is_empty() {
            self.log(LogEvent::CrewEarned {
                promotions,
                medals: earned.iter().map(|(_, n)| n).sum(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::tests::data;
    use opensh_formats::ini::Comments;

    const RULES: &str = "[CREW_0]\nExperience=0\nHp=10\n[CREW_1]\nExperience=20\nHp=11\n\
        [CREW_2]\nExperience=50\nHp=12\n[CREW_3]\nExperience=100\nHp=12\n[CREW_4]\nExperience=150\n\
        [CREW_5]\nExperience=200\n[CREW_6]\nExperience=300\n[CREW_7]\nExperience=400\n\
        [CREW_8]\nExperience=500\n[PROMOTIONS]\nRenownStep0=500\nRenownStep1=1000\n\
        RenownStep2=1500\nRenownStep3=2000\n[MEDALS_CREW]\nRenownStep=500\nSunkInPatrol=5000\n\
        RenownStep2ndClass=20000\nSunkInPatrol1stClass=30000\nHpStep=5\nHpStep1stClass=10\n\
        [SUBMARINE0]\nNrMinOff=2\nNrMaxOff=3\nNrMinPO=1\nNrMaxPO=2\nNrMinSeamen=1\nNrMaxSeamen=3\n";

    fn man(id: u32, grade: u8, experience: f64, compartment: i64) -> Crewman {
        Crewman {
            id,
            name: format!("Man {id}"),
            grade,
            experience,
            patrols: 1,
            qualifications: Vec::new(),
            medals: Vec::new(),
            compartment,
            wounded: false,
            hp_bonus: 0.0,
            morale_bonus: 0.0,
            fatigue_bonus: 0.0,
            qualified_at: None,
            head: 0,
        }
    }

    fn setup() -> (Career, BarracksRules) {
        let rules = BarracksRules::parse(&Ini::parse_str(RULES, Comments::Inline));
        let mut c = data().new_career("K", 0, 0, Vec::new(), 1).unwrap();
        c.barracks.men = vec![
            man(1, 6, 300.0, 2),
            man(2, 7, 400.0, 2),
            man(3, 3, 120.0, 5),
            man(4, 0, 25.0, 6),
            man(5, 2, 120.0, 6),
        ];
        c.barracks.recruits = vec![man(10, 7, 400.0, -1), man(11, 1, 20.0, -1)];
        c.barracks.next_id = 20;
        c.renown = 500.0;
        c.sync_crew_count();
        (c, rules)
    }

    #[test]
    fn rules_read_the_sections() {
        let r = BarracksRules::parse(&Ini::parse_str(RULES, Comments::Inline));
        assert_eq!(r.experience_of(7), 400.0);
        assert_eq!(r.size(0, Group::Officer), (2, 3));
        assert_eq!(r.size(5, Group::Officer), (0, u32::MAX));
        assert_eq!((r.promotions_for(499.0), r.promotions_for(1200.0)), (0, 2));
        let m = r.medals_for(1600.0, 21000.0, 2);
        assert_eq!(
            m,
            vec![
                (Medal::Badge, 2),
                (Medal::FrontClasp, 1),
                (Medal::IronCross2, 1)
            ]
        );
        assert_eq!(Medal::IronCross1.string(), 1992);
    }

    #[test]
    fn enlist_and_dismiss_keep_the_crew_size() {
        let (mut c, r) = setup();
        assert_eq!(c.enlist(&r, 10), Ok(400.0));
        assert_eq!(c.renown, 100.0);
        assert_eq!(c.crew.officers, 3);
        assert!(c.barracks.man(10).unwrap().compartment >= 0);
        assert_eq!(c.dismiss(&r, 99), Err(CrewRefusal::NoMan));
        c.renown = 10.0;
        let e = c.enlist(&r, 11).unwrap_err();
        assert_eq!(e, CrewRefusal::NotEnoughRenown);
        assert_eq!(e.string(), Some(105));
        c.renown = 1000.0;
        assert_eq!(c.enlist(&r, 11), Ok(20.0));
        // Sailors at their maximum of 3 now.
        assert_eq!(c.crew.seamen, 3);
        assert_eq!(
            c.dismiss(&r, 3),
            Err(CrewRefusal::GroupMinimum(Group::Petty))
        );
        assert_eq!(c.dismiss(&r, 1), Ok(()));
        assert_eq!(
            c.dismiss(&r, 2),
            Err(CrewRefusal::GroupMinimum(Group::Officer))
        );
        assert!(c.barracks.recruits.iter().any(|m| m.id == 1));
        assert!(
            c.log
                .iter()
                .any(|e| matches!(&e.event, LogEvent::Enlisted { .. }))
        );
    }

    #[test]
    fn qualifications_follow_the_menu_rules() {
        let (mut c, _) = setup();
        assert_eq!(
            c.qualify(4, Qualification::Watch),
            Err(CrewRefusal::QualificationRank)
        );
        assert_eq!(
            c.qualify(1, Qualification::Radio),
            Err(CrewRefusal::RadioOfficer)
        );
        assert_eq!(c.qualify(3, Qualification::Torpedoman), Ok(()));
        assert_eq!(
            c.qualify(3, Qualification::Gunner),
            Err(CrewRefusal::PettyOneQualification)
        );
        assert_eq!(c.qualify(2, Qualification::Helmsman), Ok(()));
        assert_eq!(
            c.qualify(2, Qualification::Watch),
            Err(CrewRefusal::OnePerPatrol)
        );
        assert_eq!(
            c.qualify(2, Qualification::Helmsman),
            Err(CrewRefusal::AlreadyHas)
        );
        assert_eq!(c.qualify(1, Qualification::Watch), Ok(()));
        // A sub-lieutenant holds one.
        c.barracks.men[0].qualified_at = None;
        assert_eq!(
            c.qualify(1, Qualification::Medic),
            Err(CrewRefusal::MaxQualifications)
        );
        c.barracks.men[2].patrols = 0;
        c.barracks.men[2].qualifications.clear();
        assert_eq!(
            c.qualify(3, Qualification::Gunner),
            Err(CrewRefusal::NeedPatrol)
        );
    }

    #[test]
    fn promotions_need_tokens_experience_and_room() {
        let (mut c, r) = setup();
        assert_eq!(c.promote(&r, 4), Err(CrewRefusal::NoneToAward));
        c.crew_after_patrol(&r, 1100.0, 6000.0);
        assert_eq!(c.barracks.tokens.promotions, 2);
        assert_eq!(c.barracks.tokens.medals_of(Medal::Badge), 2);
        assert_eq!(c.barracks.tokens.medals_of(Medal::FrontClasp), 1);
        // 5 + 11 experience each.
        assert_eq!(c.barracks.man(4).unwrap().experience, 41.0);
        assert_eq!(c.promote(&r, 4), Ok(()));
        assert_eq!(c.barracks.man(4).unwrap().grade, 1);
        assert_eq!(c.promote(&r, 4), Err(CrewRefusal::NeedExperience(50.0)));
        // A leading seaman to petty officer: the petty officers have room (1 of 2), the
        // sailors would fall to 1 (the minimum is 1): allowed.
        assert_eq!(c.promote(&r, 5), Ok(()));
        assert_eq!((c.crew.petty, c.crew.seamen), (2, 1));
        assert_eq!(c.barracks.tokens.promotions, 0);
        c.barracks.tokens.promotions = 1;
        c.barracks.men.iter_mut().find(|m| m.id == 2).unwrap().grade = 8;
        assert_eq!(c.promote(&r, 2), Err(CrewRefusal::HighestRank));
    }

    #[test]
    fn medals_in_order_with_their_effects() {
        let (mut c, r) = setup();
        c.crew_after_patrol(&r, 1100.0, 6000.0);
        assert_eq!(
            c.award(&r, 3, Medal::FrontClasp),
            Err(CrewRefusal::NeedMedal(Medal::Badge))
        );
        assert_eq!(c.award(&r, 3, Medal::Badge), Ok(()));
        assert_eq!(c.award(&r, 3, Medal::Badge), Err(CrewRefusal::AlreadyHas));
        assert_eq!(c.award(&r, 3, Medal::FrontClasp), Ok(()));
        assert_eq!(
            c.award(&r, 4, Medal::FrontClasp),
            Err(CrewRefusal::NeedMedal(Medal::Badge))
        );
        let m = c.barracks.man(3).unwrap();
        assert_eq!(m.hp_bonus, 10.0);
        assert_eq!(
            c.award(&r, 4, Medal::IronCross2),
            Err(CrewRefusal::NoneToAward)
        );
        // Decorated men gain more experience.
        let before = c.barracks.man(3).unwrap().experience;
        c.crew_after_patrol(&r, 0.0, 0.0);
        assert_eq!(c.barracks.man(3).unwrap().experience - before, 5.0 * 1.25);
    }

    #[test]
    fn the_dead_leave_the_wounded_heal() {
        let (mut c, _) = setup();
        c.crew_returned(&[(4, Health::Dead), (5, Health::Wounded)]);
        assert!(c.barracks.man(4).is_none());
        assert!(c.barracks.man(5).unwrap().wounded);
        assert_eq!(c.crew.seamen, 1);
        let e = c
            .barracks
            .man(5)
            .unwrap()
            .roster_entry(&CrewRules::from_ini(&Ini::default()));
        assert_eq!(e.member.health, Health::Wounded);
        assert_eq!(e.member.roster_slot, 5);
    }
}
