//! The barracks rules of a data set: ranks, crew sizes, medals, promotions.

use super::*;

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
