//! Crew data (`notes/content/rules/crew.md`): the rank table `[CREW_n]`, the efficiency
//! table `[COMPARTMENT]` and the fatigue rates `[FATIGUE_COEF]` of `data/Cfg/Basic.cfg`, the
//! boat's compartments from `[SUBMARINEn]`, and the rosters
//! `data/Cfg/crew_config_<type>_<tier>.cfg`.

use opensh_formats::ini::{Comments, Ini, Section};
use opensh_vfs::Vfs;

use super::{COMPARTMENTS, Compartment, Crew, CrewMember, CrewType, Health};
use crate::data::DataError;

/// The file with the crew rules and boat layouts.
pub use crate::weapons::load::BASIC_CFG;
use crate::weapons::load::read_basic;

/// One rank row `[CREW_n]` (n = grade 0..8: three sailor, three petty officer and three
/// officer ranks).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RankParams {
    /// `MoraleMin`: lowest morale.
    pub morale_min: f64,
    /// `MoraleMax`: highest morale (a fresh crew starts here).
    pub morale_max: f64,
    /// `MoraleStep`: morale a healthy man regains per 10 min in the quarters, up to
    /// `MoraleMax` (`documentation/simulation/crew.md`).
    pub morale_step: f64,
    /// `FatigueMin`: lowest fatigue.
    pub fatigue_min: f64,
    /// `FatigueMax`: highest fatigue.
    pub fatigue_max: f64,
    /// `FatigueStep`: fatigue a man recovers per 10 min resting in the quarters (the observer, 2026-12-12).
    pub fatigue_step: f64,
    /// `CoefMorale`: the share of his worth a man keeps at no morale (the worth's morale
    /// factor is `(1 − CoefMorale)·morale + CoefMorale`;
    /// `documentation/simulation/damage-control.md`).
    pub coef_morale: f64,
    /// `CoefFatigue`: the share of his worth a man keeps at full fatigue (the fatigue factor
    /// is `1 − (1 − CoefFatigue)·fatigue`).
    pub coef_fatigue: f64,
    /// `QualEffect`: a qualified petty officer's own worth multiplier, a qualified officer's
    /// in a leader seat the whole room's.
    pub qual_effect: f64,
    /// `Hp`: hit points when healthy.
    pub hit_points: f64,
    /// `Wounded`: morale change of the crew when a man is wounded.
    pub wounded: f64,
    /// `Dead`: morale change of the crew when a man dies.
    pub dead: f64,
    /// `SunkShips`: morale change when the boat sinks a ship.
    pub sunk_ships: f64,
    /// `TorpedoHit`: morale change when one of the boat's torpedoes hits (0.05 for every
    /// rank in every set, *data*).
    pub torpedo_hit: f64,
    /// `Experience`: experience of a man of this rank (promotion threshold).
    pub experience: f64,
}

impl Default for RankParams {
    /// A neutral rank: effect 1, morale 1, no fatigue limit below 1 (tests, missing rows).
    fn default() -> Self {
        Self {
            morale_min: 0.0,
            morale_max: 1.0,
            morale_step: 0.0,
            fatigue_min: 0.0,
            fatigue_max: 1.0,
            fatigue_step: 0.0,
            coef_morale: 0.0,
            coef_fatigue: 0.0,
            qual_effect: 1.0,
            hit_points: 10.0,
            wounded: 0.0,
            dead: 0.0,
            sunk_ships: 0.0,
            torpedo_hit: 0.0,
            experience: 0.0,
        }
    }
}

/// One `[COMPARTMENT]` row: the thresholds for a compartment with `crew` slots.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EfficiencyRow {
    /// `NumberOfCrew<i>`: the slot count this row applies to (the table's key).
    pub crew: u32,
    /// `Interval1_<i> Interval2_<i> Interval3_<i>`: effect sums where the compartment
    /// becomes Minimal, Normal and High.
    pub intervals: [f64; 3],
}

/// `[FATIGUE_COEF]` of one compartment. Index 0 = surfaced, 1 = submerged (Likely: the
/// diesel room has the high working rate at 0, the electric room at 1).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FatigueRates {
    /// `RegularFactor<c><k>`: fatigue per 10 min while in the compartment.
    pub regular: [Option<f64>; 2],
    /// `SpecificFactor<c><k>`: extra fatigue per 10 min while the compartment works (in the
    /// quarters: the recovery, negative).
    pub specific: [Option<f64>; 2],
    /// `BadWeather<c>`: extra fatigue per 10 min in rough sea (surfaced).
    pub bad_weather: f64,
}

impl FatigueRates {
    /// Regular rate for surfaced (`k = 0`) or submerged (`k = 1`); a missing `k = 1` value
    /// falls back to `k = 0` (bridge and guns give one value only).
    pub fn regular(&self, k: usize) -> f64 {
        self.regular[k.min(1)].or(self.regular[0]).unwrap_or(0.0)
    }

    /// Working (or resting) rate, as [`FatigueRates::regular`].
    pub fn specific(&self, k: usize) -> f64 {
        self.specific[k.min(1)].or(self.specific[0]).unwrap_or(0.0)
    }
}

/// Crew rules of a data set.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CrewRules {
    /// Rank rows by grade.
    pub ranks: Vec<RankParams>,
    /// Efficiency rows in file order.
    pub efficiency: Vec<EfficiencyRow>,
    /// Fatigue rates by compartment id.
    pub fatigue: [FatigueRates; COMPARTMENTS],
    /// `[DAMAGE]`: how much of a compartment's damage reaches its men.
    pub exposure: Exposure,
}

/// `[DAMAGE]` of `Basic.cfg`: the share of a compartment's structural damage that hits the
/// men in it, by how open the place is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Exposure {
    /// `OpenComp`: the deck gun and flak crews.
    pub open: f64,
    /// `PartiallyOpenComp`: the bridge.
    pub partial: f64,
    /// `EnclosedComp`: the rooms inside the pressure hull.
    pub enclosed: f64,
}

impl Default for Exposure {
    /// The values of every set's `Basic.cfg`, for rules built without the file.
    fn default() -> Self {
        Self {
            open: 1.0,
            partial: 0.5,
            enclosed: 0.1,
        }
    }
}

impl Exposure {
    /// The exposure of men in compartment `c`.
    pub fn of(&self, c: Compartment) -> f64 {
        match c {
            Compartment::DeckGun | Compartment::Flak => self.open,
            Compartment::Bridge => self.partial,
            _ => self.enclosed,
        }
    }
}

impl CrewRules {
    /// Reads the three tables from a parsed `Basic.cfg`; missing tables stay empty.
    pub fn from_ini(ini: &Ini) -> Self {
        let mut rules = CrewRules::default();
        for n in 0.. {
            let Some(s) = ini.section(&format!("CREW_{n}")) else {
                break;
            };
            let f = |k: &str, d: f64| s.get_f64(k).unwrap_or(d);
            let d = RankParams::default();
            rules.ranks.push(RankParams {
                morale_min: f("MoraleMin", d.morale_min),
                morale_max: f("MoraleMax", d.morale_max),
                morale_step: f("MoraleStep", d.morale_step),
                fatigue_min: f("FatigueMin", d.fatigue_min),
                fatigue_max: f("FatigueMax", d.fatigue_max),
                fatigue_step: f("FatigueStep", d.fatigue_step),
                coef_morale: f("CoefMorale", d.coef_morale),
                coef_fatigue: f("CoefFatigue", d.coef_fatigue),
                qual_effect: f("QualEffect", d.qual_effect),
                hit_points: f("Hp", d.hit_points),
                wounded: f("Wounded", d.wounded),
                dead: f("Dead", d.dead),
                sunk_ships: f("SunkShips", d.sunk_ships),
                torpedo_hit: f("TorpedoHit", d.torpedo_hit),
                experience: f("Experience", d.experience),
            });
        }
        if let Some(s) = ini.section("COMPARTMENT") {
            for i in 0.. {
                let Some(crew) = s.get_i64(&format!("NumberOfCrew{i}")) else {
                    break;
                };
                let iv = |j: u32| s.get_f64(&format!("Interval{j}_{i}"));
                match (iv(1), iv(2), iv(3)) {
                    (Some(a), Some(b), Some(c)) if crew > 0 => {
                        rules.efficiency.push(EfficiencyRow {
                            crew: crew as u32,
                            intervals: [a, b, c],
                        })
                    }
                    _ => tracing::warn!(i, "[COMPARTMENT] row without three intervals: skipped"),
                }
            }
        }
        if let Some(s) = ini.section("DAMAGE") {
            let d = Exposure::default();
            rules.exposure = Exposure {
                open: s.get_f64("OpenComp").unwrap_or(d.open),
                partial: s.get_f64("PartiallyOpenComp").unwrap_or(d.partial),
                enclosed: s.get_f64("EnclosedComp").unwrap_or(d.enclosed),
            };
        }
        if let Some(s) = ini.section("FATIGUE_COEF") {
            for (c, rates) in rules.fatigue.iter_mut().enumerate() {
                for k in 0..2 {
                    rates.regular[k] = s.get_f64(&format!("RegularFactor{c}{k}"));
                    rates.specific[k] = s.get_f64(&format!("SpecificFactor{c}{k}"));
                }
                rates.bad_weather = s.get_f64(&format!("BadWeather{c}")).unwrap_or(0.0);
            }
        }
        rules
    }

    /// Reads `Basic.cfg` of a data set.
    pub fn load(vfs: &Vfs) -> Result<Self, DataError> {
        Ok(Self::from_ini(&read_basic(vfs)?))
    }

    /// The rank row of a grade (clamped to the table; a neutral row if the table is empty).
    pub fn rank(&self, grade: u8) -> RankParams {
        self.ranks
            .get(usize::from(grade))
            .or(self.ranks.last())
            .copied()
            .unwrap_or_default()
    }

    /// The efficiency row of a station with `places` men's places (its leader seats not
    /// counted, [`BoatLayout::places`]): the first row whose `NumberOfCrew` equals it, else
    /// the table's last row (`documentation/simulation/crew.md`; `None` if the table is empty).
    pub fn row(&self, places: u32) -> Option<EfficiencyRow> {
        self.efficiency
            .iter()
            .find(|r| r.crew == places)
            .or(self.efficiency.last())
            .copied()
    }

    /// The row of the quarters' bar (they have no level,
    /// the bar is *ours*): the row with `capacity` slots, else the next larger one, else
    /// the largest.
    pub fn quarters_row(&self, capacity: u32) -> Option<EfficiencyRow> {
        let exact = self.efficiency.iter().find(|r| r.crew == capacity);
        let larger = || {
            self.efficiency
                .iter()
                .filter(|r| r.crew > capacity)
                .min_by_key(|r| r.crew)
        };
        let largest = || self.efficiency.iter().max_by_key(|r| r.crew);
        exact.or_else(larger).or_else(largest).copied()
    }
}

/// Crew slots per compartment and boat type (`[SUBMARINE0..3]`: II, VII, IX, XXI), indexed
/// by compartment id: tuned for a Type IIA 1939, VIIB 1939, IXC 1943 and XXI. Each
/// working compartment has one large seat for its leader (officer or petty officer) plus
/// small places; the command room has the three officers' posts (CE, NO, WP) plus three
/// places; radio/sonar has two operators; 0 = the crew page shows no box. The damage-control
/// team: 1 + 10 (11) on a Type VIIC; the
/// other types *(guess)* the same. *(guess:
/// flak follows the boat's fit (VIIB 1939: 1, IXC 1943: 2), the per-date rule is not known;
/// variants (VIIC vs VIIB, IXB vs IXC) may differ.)* The menu layout's crew page holds the
/// largest arrangement as a template (`notes/content/rules/crew.md`).
const CAPACITY: [[u32; COMPARTMENTS]; 4] = [
    // bridge, radio, command, diesel, electric, bow torp, bow qtrs, stern qtrs, stern torp,
    // deck gun, flak, damage control
    [5, 2, 6, 7, 7, 11, 15, 7, 0, 0, 0, 11],
    [5, 2, 6, 9, 9, 15, 17, 9, 7, 3, 1, 11],
    [5, 2, 6, 9, 9, 15, 17, 13, 9, 3, 2, 11],
    [5, 2, 6, 11, 11, 13, 17, 17, 0, 0, 0, 11],
];

/// Leader seats per compartment id: one on the
/// bridge (it counts for the deck gun and the flak too, which have none), one in the radio
/// room, three in the command room (CE, NO, WP), one in each other room and the
/// damage-control team. The slot counts ([`CAPACITY`]) include them; a station's
/// threshold row is chosen by the men's places without them ([`BoatLayout::places`])
/// (a stock VIIC's bridge with only its officer: 0.27 of the 4-place row's `Interval3`).
pub const SEATS: [u32; COMPARTMENTS] = [1, 1, 3, 1, 1, 1, 1, 1, 1, 0, 0, 1];

/// Roster type labels of the four `[SUBMARINEn]` sections when the data gives no version
/// name (the roster file names: `crew_config_<label>_<tier>.cfg`).
const LABELS: [&str; 4] = ["II", "VII", "IX", "XXI"];

/// Which compartments a boat type has and how many men each holds.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoatLayout {
    /// The `[SUBMARINEn]` index `n` (0 = II, 1 = VII, 2 = IX, 3 = XXI).
    pub type_index: usize,
    /// Roster label (`II`, `VII`, `IX`, `XXI`).
    pub label: String,
    /// Slots per compartment id; 0 = the boat has no such compartment.
    pub capacity: [u32; COMPARTMENTS],
    /// Compartments the boat's `[SUBMARINEn]` lists that have no places (the crew screen
    /// shows their title alone: the Type II's flak without a flak gun, observed).
    pub labels: Vec<Compartment>,
}

impl BoatLayout {
    /// A layout with every compartment of a boat type (`type_index` 0..3, else VII).
    pub fn full(type_index: usize) -> Self {
        let t = if type_index < 4 { type_index } else { 1 };
        Self {
            type_index: t,
            label: LABELS[t].to_string(),
            capacity: CAPACITY[t],
            labels: Vec::new(),
        }
    }

    /// Slots of a compartment (0 if the boat has none).
    pub fn capacity(&self, c: Compartment) -> u32 {
        self.capacity[c.id()]
    }

    /// The men's places of a compartment: its slots less its leader seats ([`SEATS`]).
    pub fn places(&self, c: Compartment) -> u32 {
        self.capacity(c).saturating_sub(SEATS[c.id()])
    }

    /// Whether the boat has the compartment.
    pub fn has(&self, c: Compartment) -> bool {
        self.capacity(c) > 0
    }

    /// The layout of a submarine class from `Basic.cfg`: the `[SUBMARINEn]` section whose
    /// version name (`Name<k>`) ends the class name (longest wins), else the one whose type
    /// label follows `Type` in the class name, else Type VII. The compartments are the
    /// section's `Comp<k>` ids, plus both quarters and the damage-control team (rooms
    /// without equipment).
    pub fn for_class(basic: &Ini, class_name: &str) -> Self {
        let sections: Vec<(usize, &Section)> = basic
            .sections
            .iter()
            .filter_map(|s| {
                let n = s.name.strip_prefix("SUBMARINE")?.parse::<usize>().ok()?;
                Some((n, s))
            })
            .collect();
        let lower = class_name.to_ascii_lowercase();
        let mut best: Option<(usize, usize)> = None;
        for &(n, s) in &sections {
            for e in &s.entries {
                if e.key.len() > 4
                    && e.key[..4].eq_ignore_ascii_case("name")
                    && e.key[4..].parse::<u32>().is_ok()
                {
                    let v = e.value.trim().to_ascii_lowercase();
                    if !v.is_empty() && lower.ends_with(&v) && best.is_none_or(|(l, _)| v.len() > l)
                    {
                        best = Some((v.len(), n));
                    }
                }
            }
        }
        let by_name = best.map(|(_, n)| n);
        let roman = roman_after_type(class_name);
        let by_type = || {
            sections
                .iter()
                .find(|(_, s)| roman.as_deref().is_some_and(|r| section_label(s) == r))
                .map(|(n, _)| *n)
        };
        let n = by_name.or_else(by_type).unwrap_or_else(|| {
            tracing::debug!(
                class_name,
                "no [SUBMARINEn] for this class: Type VII crew layout"
            );
            1
        });
        let mut layout = Self::full(n);
        if let Some((_, s)) = sections.iter().find(|(m, _)| *m == n) {
            let label = section_label(s);
            if !label.is_empty() {
                layout.label = label;
            }
            let ids: Vec<usize> = s
                .entries
                .iter()
                .filter(|e| {
                    e.key.len() > 4
                        && e.key[..4].eq_ignore_ascii_case("comp")
                        && e.key[4..].parse::<u32>().is_ok()
                })
                .filter_map(|e| e.value.trim().parse::<usize>().ok())
                .filter(|&id| id < COMPARTMENTS)
                .collect();
            if !ids.is_empty() {
                for c in Compartment::ALL {
                    let always = c.is_quarters() || c == Compartment::DamageControl;
                    if !always && !ids.contains(&c.id()) {
                        layout.capacity[c.id()] = 0;
                    }
                }
            }
            layout.labels = Compartment::ALL
                .into_iter()
                .filter(|c| ids.contains(&c.id()) && layout.capacity[c.id()] == 0)
                .collect();
        }
        layout
    }
}

/// The roman type label of a `[SUBMARINEn]` section: the leading `I V X` letters of its
/// first version name (`IIA` → `II`, `VIIC/41` → `VII`).
fn section_label(s: &Section) -> String {
    s.get("Name0")
        .map(|v| {
            v.trim()
                .chars()
                .take_while(|c| matches!(c, 'I' | 'V' | 'X'))
                .collect()
        })
        .unwrap_or_default()
}

/// The roman numeral after `Type` in a class name (`SSTypeIIB` → `II`... see the note: the
/// longest run of `I V X` letters after the last `type`, minus a trailing version letter).
fn roman_after_type(class_name: &str) -> Option<String> {
    let lower = class_name.to_ascii_lowercase();
    let at = lower.rfind("type")? + 4;
    let run: String = class_name[at..]
        .chars()
        .take_while(|c| matches!(c, 'I' | 'V' | 'X'))
        .collect();
    (!run.is_empty()).then_some(run)
}

/// Path of the roster for a type label and tier 1..3.
pub fn roster_path(label: &str, tier: u8) -> String {
    format!("data/Cfg/crew_config_{label}_{tier}.cfg")
}

/// One roster entry: the man and his `NrComp` (-1 = not aboard).
#[derive(Debug, Clone, PartialEq)]
pub struct RosterEntry {
    /// The man (not yet placed).
    pub member: CrewMember,
    /// `NrComp`: compartment id, -1 = not aboard.
    pub compartment: i64,
}

impl RosterEntry {
    /// The compartment the man starts in on a boat of `layout`, `None` = not aboard
    /// (`notes/content/rules/crew.md`, "Roster placement"; the four boats at career start):
    /// - `NrComp` 4 is the bow torpedo room: the tier-1 rosters file their bow-torpedo crew
    ///   (the slots 53-66 that tier 2/3 file under 5, torpedomen) under 4, and the game
    ///   shows them there with the electric room empty; no roster files anyone else under 4.
    /// - The gun crews (`NrComp` 9 deck gun, 10 flak) start in the bow quarters, in port and
    ///   at sea, surfaced or submerged: the damage page shows the deck casing and
    ///   the flak empty at the start of a mission at sea (surfaced VIIC) and the barracks
    ///   page shows them in the bow quarters in port; the guns are manned by order. (On the
    ///   bridge while its watch is short: [`start_compartments`].)
    /// - Another compartment the boat lacks (the stern torpedo room of the II and XXI): the
    ///   quarters of his roster slot (67-82 bow, 83-98 stern), else not aboard (the II's
    ///   stern-torpedo-slot men are not shown).
    pub fn start_compartment(&self, layout: &BoatLayout) -> Option<Compartment> {
        let c = match Compartment::from_id(self.compartment)? {
            Compartment::ElectricEngines => Compartment::BowTorpedo,
            c => c,
        };
        if c.is_gun() {
            return [Compartment::BowQuarters, Compartment::SternQuarters]
                .into_iter()
                .find(|q| layout.has(*q));
        }
        if layout.has(c) {
            return Some(c);
        }
        let fallback = match self.member.roster_slot {
            67..=82 => Compartment::BowQuarters,
            83..=98 => Compartment::SternQuarters,
            _ => return None,
        };
        layout.has(fallback).then_some(fallback)
    }
}

/// Where each man of a roster starts on a boat of `layout`: [`RosterEntry::start_compartment`],
/// but gun crews first fill the bridge's empty places, so that the watch is whole (the first
/// Type II roster has three men for its four places: its flak gunner stands on the bridge).
pub fn start_compartments(
    entries: &[RosterEntry],
    layout: &BoatLayout,
) -> Vec<Option<Compartment>> {
    let at = |e: &RosterEntry| Compartment::from_id(e.compartment);
    let watch = entries
        .iter()
        .filter(|e| at(e) == Some(Compartment::Bridge))
        .filter(|e| e.member.crew_type != CrewType::Officer)
        .count();
    let mut free = (layout.places(Compartment::Bridge) as usize).saturating_sub(watch);
    entries
        .iter()
        .map(|e| {
            if free > 0 && at(e).is_some_and(|c| c.is_gun()) {
                free -= 1;
                return Some(Compartment::Bridge);
            }
            e.start_compartment(layout)
        })
        .collect()
}

/// Reads the named `[CREW_MEMBER_n]` slots of a roster in slot order (empty `Name=` slots
/// are skipped). Morale, fatigue and hit points come from the file, clamped to the rank.
pub fn parse_roster(ini: &Ini, rules: &CrewRules) -> Vec<RosterEntry> {
    let mut slots: Vec<(u32, &Section)> = ini
        .sections
        .iter()
        .filter_map(|s| {
            let n = s.name.strip_prefix("CREW_MEMBER_")?.parse::<u32>().ok()?;
            Some((n, s))
        })
        .collect();
    slots.sort_by_key(|(n, _)| *n);
    let mut out = Vec::new();
    for (slot, s) in slots {
        let name = s.get("Name").unwrap_or("").trim();
        if name.is_empty() {
            continue;
        }
        let int = |k: &str, d: i64| s.get_i64(k).unwrap_or(d);
        let grade = int("Grad", 0).clamp(0, 255) as u8;
        let rank = rules.rank(grade);
        let crew_type = match int("Type", 0) {
            2 => CrewType::Officer,
            1 => CrewType::PettyOfficer,
            _ => CrewType::Sailor,
        };
        let mut member = CrewMember::new(name, crew_type, grade, &rank);
        member.roster_slot = slot;
        member.post = int("Index", 0).clamp(0, 255) as u8;
        member.voice = int("VoiceIdx", 0).clamp(0, 255) as u8;
        let n_qual = int("NrQual", 0).clamp(0, 3);
        for i in 0..n_qual {
            if let Some(q) = s
                .get_i64(&format!("Qualification{i}"))
                .and_then(super::Qualification::from_id)
            {
                member.add_qualification(q);
            }
        }
        member.experience = s.get_f64("Experience").unwrap_or(rank.experience);
        member.renown = s.get_f64("Renown").unwrap_or(0.0);
        member.patrols = int("Patrols", 0).max(0) as u32;
        member.morale = s
            .get_f64("Morale")
            .unwrap_or(rank.morale_max)
            .clamp(rank.morale_min, rank.morale_max.max(rank.morale_min));
        member.fatigue = s
            .get_f64("Fatigue")
            .unwrap_or(rank.fatigue_min)
            .clamp(rank.fatigue_min, rank.fatigue_max.max(rank.fatigue_min));
        member.hit_points = s
            .get_f64("HitPoints")
            .unwrap_or(rank.hit_points)
            .clamp(0.0, rank.hit_points.max(0.0));
        member.health = match int("HealthStatus", 0) {
            2 => Health::Dead,
            1 => Health::Wounded,
            _ => Health::Healthy,
        };
        out.push(RosterEntry {
            member,
            compartment: int("NrComp", -1),
        });
    }
    out
}

/// Crew tier 1..3 for a `CrewRating` (0..4): 0-1 → 1, 2 → 2, 3-4 → 3 *(guess)*. The
/// player's crew no longer uses it ([`tier_for_year`]); kept for the multiplayer seats'
/// grades (`net_game`).
pub fn tier_for_crew_rating(rating: i64) -> u8 {
    match rating {
        i64::MIN..=1 => 1,
        2 => 2,
        _ => 3,
    }
}

/// The roster tier 1..3 of a boat type's starting crew by the year
/// (`documentation/simulation/crew.md`): 1939-1940 tier 1, 1941-1942 tier 2, 1943 on tier 3; the
/// Type XXI (roster label `XXI`) 1943 and before tier 1, 1944 tier 2, 1945 on tier 3. A single
/// mission uses its own year (the mission's `CrewRating` has no effect on the player's crew).
pub fn tier_for_year(label: &str, year: i32) -> u8 {
    if label.eq_ignore_ascii_case("XXI") {
        return match year {
            ..=1943 => 1,
            1944 => 2,
            _ => 3,
        };
    }
    match year {
        ..=1940 => 1,
        1941..=1942 => 2,
        _ => 3,
    }
}

/// `Sensors.cfg` `[SensorParameters]` `<sense> uses crew efficiency` of the senses whose
/// crew factor the crew gives ([`crate::crew::efficiency`]; the radar's and the warning
/// receiver's own switches are read by `sensors`). Where a switch is false the crew factor
/// counts only when it is 0 (`documentation/simulation/sensors-periscopes-acoustic.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrewSensorSwitches {
    /// `Visual uses crew efficiency` (stock false, the packs true).
    pub visual: bool,
    /// `Hydrophone uses crew efficiency` (true in every set; the sonar's switch, also true
    /// in every set, follows it: both use the radio room's sound man).
    pub hydrophone: bool,
}

impl Default for CrewSensorSwitches {
    /// Every factor counts (rules built without the file).
    fn default() -> Self {
        Self {
            visual: true,
            hydrophone: true,
        }
    }
}

impl CrewSensorSwitches {
    /// Reads `data/Cfg/Sensors.cfg` (missing keys: true).
    pub fn load(vfs: &Vfs) -> Self {
        let d = Self::default();
        let Ok(bytes) = vfs.read("data/Cfg/Sensors.cfg") else {
            return d;
        };
        let ini = Ini::parse(&bytes, Comments::Inline);
        let get = |k: &str, d: bool| {
            ini.section("SensorParameters")
                .and_then(|s| s.get_bool(k))
                .unwrap_or(d)
        };
        Self {
            visual: get("Visual uses crew efficiency", d.visual),
            hydrophone: get("Hydrophone uses crew efficiency", d.hydrophone),
        }
    }
}

/// Loads the crew of a submarine class at a tier (1..3, clamped): the rules, the boat
/// layout and the roster `crew_config_<type>_<tier>.cfg`, placed with [`Crew::new`].
pub fn load_crew(vfs: &Vfs, class_name: &str, tier: u8) -> Result<Crew, DataError> {
    load_crew_with(vfs, class_name, |_| tier)
}

/// [`load_crew`] with the roster tier of the year ([`tier_for_year`]).
pub fn load_crew_for_year(vfs: &Vfs, class_name: &str, year: i32) -> Result<Crew, DataError> {
    load_crew_with(vfs, class_name, |label| tier_for_year(label, year))
}

fn load_crew_with(
    vfs: &Vfs,
    class_name: &str,
    tier: impl Fn(&str) -> u8,
) -> Result<Crew, DataError> {
    let basic = read_basic(vfs)?;
    let rules = CrewRules::from_ini(&basic);
    let layout = BoatLayout::for_class(&basic, class_name);
    let tier = tier(&layout.label);
    let path = roster_path(&layout.label, tier.clamp(1, 3));
    let bytes = vfs
        .read(&path)
        .map_err(|e| DataError::NotFound(format!("{path}: {e}")))?;
    let mut roster = parse_roster(&Ini::parse(&bytes, Comments::Inline), &rules);
    let places = start_compartments(&roster, &layout);
    for (e, place) in roster.iter_mut().zip(places) {
        e.compartment = place.map_or(-1, |c| c.id() as i64);
    }
    if roster.is_empty() {
        return Err(DataError::Invalid {
            path,
            message: "no crew member".into(),
        });
    }
    let mut crew = Crew::new(rules, layout, roster);
    crew.sensor_switches = CrewSensorSwitches::load(vfs);
    Ok(crew)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ini(text: &str) -> Ini {
        Ini::parse_str(text, Comments::Inline)
    }

    #[test]
    fn rules_tables() {
        let rules = CrewRules::from_ini(&ini(
            "[CREW_0]\nQualEffect=1\nFatigueMax=0.4\nTorpedoHit=0.05\n[CREW_1]\nQualEffect=2.5\n\
             [COMPARTMENT]\nNumberOfCrew0=4\nInterval1_0=2\nInterval2_0=3\nInterval3_0=5\n\
             NumberOfCrew1=8\nInterval1_1=4\nInterval2_1=6\nInterval3_1=9\n\
             [FATIGUE_COEF]\nRegularFactor30=0.5\nSpecificFactor31=0.25\nBadWeather3=0.125\n\
             RegularFactor110=0.75\n",
        ));
        assert_eq!(rules.ranks.len(), 2);
        assert_eq!(rules.rank(1).qual_effect, 2.5);
        assert_eq!(rules.rank(7).qual_effect, 2.5);
        assert_eq!(rules.rank(0).fatigue_max, 0.4);
        // The torpedo-hit morale is the data's `TorpedoHit`.
        assert_eq!(rules.rank(0).torpedo_hit, 0.05);
        assert_eq!(rules.row(4).unwrap().intervals, [2.0, 3.0, 5.0]);
        assert_eq!(rules.row(5).unwrap().crew, 8);
        assert_eq!(rules.row(20).unwrap().crew, 8);
        let f = rules.fatigue[3];
        assert_eq!((f.regular(0), f.regular(1)), (0.5, 0.5));
        // Only `k = 1` falls back to `k = 0`.
        assert_eq!((f.specific(0), f.specific(1)), (0.0, 0.25));
        assert_eq!(f.bad_weather, 0.125);
        assert_eq!(rules.fatigue[11].regular(0), 0.75);
        assert_eq!(rules.fatigue[1].regular(0), 0.0);
    }

    #[test]
    fn layout_by_version_name_and_type() {
        let basic = ini(
            "[SUBMARINE0]\nName0=IIA\nName1=IID\nComp0=0; watch\nComp1=2\nComp2=3\n\
             [SUBMARINE1]\nName0=VIIB\nName1=VIIC\nComp0=0\nComp1=8\nComp2=9\n",
        );
        let l = BoatLayout::for_class(&basic, "SSTypeVIIC");
        assert_eq!((l.type_index, l.label.as_str()), (1, "VII"));
        assert!(l.has(Compartment::SternTorpedo) && l.has(Compartment::DeckGun));
        assert!(l.has(Compartment::BowQuarters) && l.has(Compartment::DamageControl));
        assert!(!l.has(Compartment::RadioRoom));
        let l = BoatLayout::for_class(&basic, "SSTypeIIB");
        assert_eq!((l.type_index, l.label.as_str()), (0, "II"));
        assert!(!l.has(Compartment::SternTorpedo));
        let l = BoatLayout::for_class(&basic, "Strange");
        assert_eq!(l.type_index, 1);
        // The family rows: the VIIC/41
        // takes the VII's, the IXD2 the IX's; the XXIII, in no family, the VII's.
        let basic = ini("[SUBMARINE1]\nName0=VIIB\nName1=VIIC\nName2=VIIC/41\n\
             [SUBMARINE2]\nName0=IXB\nName1=IXC\nName2=IXC/40\nName3=IXD2\n\
             [SUBMARINE3]\nName0=XXI\n");
        assert_eq!(BoatLayout::for_class(&basic, "SSTypeVIIC41").type_index, 1);
        assert_eq!(BoatLayout::for_class(&basic, "SSTypeIXD2").type_index, 2);
        assert_eq!(BoatLayout::for_class(&basic, "SSTypeXXI").type_index, 3);
        assert_eq!(BoatLayout::for_class(&basic, "SSTypeXXIII").type_index, 1);
    }

    #[test]
    fn roster_entries() {
        let rules = CrewRules::from_ini(&ini("[CREW_0]\nMoraleMax=0.5\nHp=9\n"));
        let r = parse_roster(
            &ini("[CREW_MEMBER_1]\nName=\nNrComp=-1\n\
                 [CREW_MEMBER_0]\nName=A\nNrComp=3\nType=1\nGrad=0\nNrQual=1\n\
                 Qualification0=5\nQualification1=2\nMorale=0.9\nHitPoints=9\nIndex=4\n\
                 VoiceIdx=3\n"),
            &rules,
        );
        assert_eq!(r.len(), 1);
        let m = &r[0].member;
        assert_eq!(r[0].compartment, 3);
        assert_eq!(m.crew_type, CrewType::PettyOfficer);
        assert!(m.has(super::super::Qualification::Machinist));
        assert!(!m.has(super::super::Qualification::FlakGunner));
        assert_eq!((m.morale, m.hit_points, m.post, m.voice), (0.5, 9.0, 4, 3));
    }

    #[test]
    fn start_compartment_of_a_man() {
        let rules = CrewRules::from_ini(&ini(""));
        let entry = |slot: u32, comp: i64| {
            let mut member = CrewMember::new("A", CrewType::Sailor, 0, &rules.rank(0));
            member.roster_slot = slot;
            RosterEntry {
                member,
                compartment: comp,
            }
        };
        let ii = BoatLayout::full(0);
        let xxi = BoatLayout::full(3);
        let vii = BoatLayout::full(1);
        let at = |e: RosterEntry, l: &BoatLayout| e.start_compartment(l);
        assert_eq!(at(entry(53, 4), &ii), Some(Compartment::BowTorpedo));
        assert_eq!(at(entry(53, 5), &vii), Some(Compartment::BowTorpedo));
        assert_eq!(at(entry(99, 8), &ii), None);
        assert_eq!(at(entry(99, 8), &vii), Some(Compartment::SternTorpedo));
        assert_eq!(at(entry(83, 8), &xxi), Some(Compartment::SternQuarters));
        assert_eq!(at(entry(20, 10), &xxi), Some(Compartment::BowQuarters));
        // Gun crews start below, also where the boat has the guns.
        assert_eq!(at(entry(20, 10), &vii), Some(Compartment::BowQuarters));
        assert_eq!(at(entry(17, 9), &vii), Some(Compartment::BowQuarters));
        assert_eq!(at(entry(20, 0), &ii), Some(Compartment::Bridge));
        assert_eq!(at(entry(5, -1), &ii), None);
    }

    #[test]
    fn gun_crews_complete_the_watch_first() {
        let rules = CrewRules::from_ini(&ini(""));
        let entry = |crew_type, slot: u32, comp: i64| {
            let mut member = CrewMember::new("A", crew_type, 0, &rules.rank(0));
            member.roster_slot = slot;
            RosterEntry {
                member,
                compartment: comp,
            }
        };
        let boat = BoatLayout::full(1);
        assert_eq!(boat.places(Compartment::Bridge), 4);
        let starts = |watch: u32| {
            let mut men = vec![entry(CrewType::Officer, 0, 0)];
            men.extend((0..watch).map(|k| entry(CrewType::Sailor, 13 + k, 0)));
            men.extend([(17, 9), (18, 9), (20, 10)].map(|(s, c)| entry(CrewType::Sailor, s, c)));
            let places = start_compartments(&men, &boat);
            places[1 + watch as usize..].to_vec()
        };
        let (bridge, quarters) = (Some(Compartment::Bridge), Some(Compartment::BowQuarters));
        assert_eq!(starts(4), [quarters; 3]);
        assert_eq!(starts(3), [bridge, quarters, quarters]);
        assert_eq!(starts(2), [bridge, bridge, quarters]);
        assert_eq!(starts(0), [bridge; 3]);
    }

    #[test]
    fn tiers() {
        assert_eq!([0, 1, 2, 3, 4].map(tier_for_crew_rating), [1, 1, 2, 3, 3]);
        let vii = [1939, 1940, 1941, 1942, 1943, 1945].map(|y| tier_for_year("VII", y));
        assert_eq!(vii, [1, 1, 2, 2, 3, 3]);
        let xxi = [1943, 1944, 1945].map(|y| tier_for_year("XXI", y));
        assert_eq!(xxi, [1, 2, 3]);
    }
}
