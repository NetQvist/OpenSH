//! The men in base who can be enlisted: how many of each group, of which rank, and who they
//! are (`documentation/campaign/careers/barracks.md`, "Recruits").

use super::*;

/// The grades of the men of group `g` in base for one stay, highest first (*reference*: 4 to 7
/// officers, 10 to 19 petty officers, 10 to 19 seamen; the shares of the ranks below).
fn pool_grades(g: Group, seed: u64) -> Vec<u8> {
    let roll = Roll::new(seed, Purpose::Recruits, &[u64::from(g.code())]);
    let (least, most) = match g {
        Group::Officer => (4.0, 7.3),
        Group::Petty | Group::Sailor => (10.0, 20.0),
    };
    let men = (least + roll.unit(0) * (most - least)).floor();
    // The first officer is a lieutenant sr. in 9 of 19 pools.
    let senior = roll.unit(1) * 1.9 >= 1.0;
    (0..men as u32)
        .map(|k| {
            let first = k == 0;
            let place = f64::from(k.saturating_sub(1));
            match g {
                Group::Officer if first => 7 + u8::from(senior),
                Group::Officer => {
                    let juniors = if senior { men - 1.0 } else { men };
                    6 + u8::from(place < 0.1 * juniors + 1.0)
                }
                Group::Petty if first || place < 0.05 * men => 5,
                Group::Petty => 3 + u8::from(place < 0.25 * men + 1.0),
                Group::Sailor => u8::from(first || place < 0.25 * men),
            }
        })
        .collect()
}

/// The roster entry a recruit of grade `grade` comes from: a man of his group in the boat
/// type's rosters, one of his own grade when there is one left, not taken before (`used`;
/// all are free again when none is left).
fn pick_entry<'a>(
    rosters: &'a Rosters,
    boat_type: usize,
    grade: u8,
    seed: u64,
    used: &mut Vec<(u8, u32)>,
) -> Option<&'a RosterEntry> {
    let g = Group::of_grade(grade);
    let men: Vec<(u8, &RosterEntry)> = (1..=3u8)
        .flat_map(|tier| {
            let entries = rosters.get(boat_type, tier).unwrap_or(&[]);
            entries.iter().map(move |e| (tier, e))
        })
        .filter(|(_, e)| Group::of_grade(e.member.grade) == g)
        .collect();
    let key = |(tier, e): &(u8, &RosterEntry)| (*tier, e.member.roster_slot);
    if men.iter().all(|m| used.contains(&key(m))) {
        used.retain(|u| !men.iter().any(|m| key(m) == *u));
    }
    let man = men
        .into_iter()
        .filter(|m| !used.contains(&key(m)))
        .min_by_key(|m| {
            let (tier, slot) = key(m);
            let ids = [u64::from(tier), u64::from(slot)];
            let draw = Roll::new(seed, Purpose::Recruits, &ids).u64(0);
            (m.1.member.grade != grade, draw)
        })?;
    used.push(key(&man));
    Some(man.1)
}

impl Barracks {
    /// The men of group `g` the crew lacks for the least a boat of type `boat_type` sails with.
    fn short_of(&self, rules: &BarracksRules, boat_type: usize, g: Group) -> u32 {
        rules.size(boat_type, g).0.saturating_sub(self.count(g))
    }

    /// Whether the men in base who come for nothing ([`Crewman::value`]) can fill what the
    /// crew lacks for the least a boat of type `boat_type` sails with.
    pub fn can_be_manned(&self, rules: &BarracksRules, boat_type: usize) -> bool {
        Group::ALL.into_iter().all(|g| {
            let free = self
                .recruits
                .iter()
                .filter(|m| m.group() == g && m.value() <= 0.0)
                .count();
            self.short_of(rules, boat_type, g) as usize <= free
        })
    }

    /// Fills the recruits for one stay in base, drawn with `seed`: the pool's men by group and
    /// rank ([`pool_grades`], *reference*), and as many more of the lowest rank as the crew
    /// lacks for the least the boat sails with (*ours*: a captain without renown can always
    /// man her). Each is a man of the boat type's rosters ([`pick_entry`]) at his rank's
    /// `Experience`; an officer holds as many qualifications as his rank gives (*ours*: the
    /// added ones drawn with `seed`, never radioman). Each gets a name of the rosters' first
    /// names and surnames recombined, not borne by the crew or another recruit (observed
    /// recruits' names mix the rosters' names; *ours*: the draw).
    pub fn refresh_recruits(
        &mut self,
        rosters: &Rosters,
        rules: &BarracksRules,
        boat_type: usize,
        seed: u64,
    ) {
        self.recruits.clear();
        let names = rosters.name_parts();
        let mut used = Vec::new();
        for g in Group::ALL {
            let mut grades = pool_grades(g, seed);
            let lowest = g.lowest_grade();
            let free = grades.iter().filter(|&&grade| grade == lowest).count();
            let short = self.short_of(rules, boat_type, g) as usize;
            grades.resize(grades.len() + short.saturating_sub(free), lowest);
            for (k, grade) in (0u64..).zip(grades) {
                let Some(e) = pick_entry(rosters, boat_type, grade, seed, &mut used) else {
                    break;
                };
                let roll = Roll::new(seed, Purpose::Recruits, &[u64::from(g.code()), k, 0]);
                let mut man = from_roster(self.next_id, e, 0);
                self.next_id += 1;
                man.compartment = -1;
                man.grade = grade;
                if let Some(&x) = rosters.rank_experience.get(usize::from(grade)) {
                    man.experience = x;
                }
                if let Some(name) = self.new_name(&names, roll) {
                    man.name = name;
                }
                if g == Group::Officer {
                    fill_qualifications(&mut man, roll);
                }
                self.recruits.push(man);
            }
        }
    }

    /// A first name and a surname of the rosters (`names`) that no man of the crew or in base
    /// bears together; `None` when none was found.
    fn new_name(&self, names: &(Vec<String>, Vec<String>), roll: Roll) -> Option<String> {
        let (firsts, lasts) = names;
        if firsts.is_empty() || lasts.is_empty() {
            return None;
        }
        (0..32u64)
            .map(|n| {
                let f = &firsts[roll.u64(100 + 2 * n) as usize % firsts.len()];
                let l = &lasts[roll.u64(101 + 2 * n) as usize % lasts.len()];
                format!("{f} {l}")
            })
            .find(|name| {
                let mut men = self.men.iter().chain(&self.recruits);
                men.all(|m| m.name != *name)
            })
    }
}

/// Gives an officer exactly the qualifications his rank gives: his own first, then drawn ones,
/// never radioman.
fn fill_qualifications(man: &mut Crewman, roll: Roll) {
    let want = man.rank_qualifications();
    man.qualifications.truncate(want);
    let mut n = 1;
    while man.qualifications.len() < want {
        let mut free: Vec<u8> = (0..9u8)
            .filter(|q| *q != Qualification::Radio as u8 && !man.qualifications.contains(q))
            .collect();
        if free.is_empty() {
            break;
        }
        let i = roll.u64(n) as usize % free.len();
        man.qualifications.push(free.swap_remove(i));
        n += 1;
    }
}
