//! The captain's requests to headquarters and the ends a career can take at sea: asking for
//! a new patrol grid, abandoning the boat, surrendering (`documentation/campaign/careers.md`,
//! "Requests and outcomes at sea").
//!
//! One mechanism for all sets, switched per set by [`CareerSwitches`]. The packs' `hsie.ini`
//! (`Val1`..`Val24`, `notes/formats/hsie-ini.md`) holds no switch for these (searched), so
//! the switch is the data's own text: a set offers a request or an outcome when its menu
//! strings carry the lines for it (*data*: the grid-change answers 2920–2925 and the
//! abandon lines 2905, 4809 are in OAE and GWX, not stock; "U-Boat surrenders." 568 is in
//! all three).
//!
//! Rules from the register's OAE description (ADR 0020, `notes/content/mods/oae-behaviour.md`,
//! S): a new grid is asked for surfaced, with more than half the fuel, after the first grid's
//! day on station, once a patrol; the answer comes about two hours later; about half are
//! refused; reaching the new grid counts as patrolling it. Abandoning ship: the order is
//! irreversible; at the next surfaced moment the scuttling charges are set (10 minutes); then
//! part of the crew is lost and the rest is picked up by another U-boat (the career goes
//! on) or by the enemy (the career ends); the chance of a U-boat rescue follows the hull's
//! state when the charges were set. The shares are *guesses* (`open-values.md`).

use crate::rng::{Purpose, Roll};
use crate::time::CampaignTime;
use crate::world::WorldTexts;

/// Ids of the data's strings for the requests (`data/Menu/<lang>_menu.txt`, *data*).
pub mod text_ids {
    /// Packs: "Request new Orders" (OAE) / "Request new patrol orders" (GWX).
    pub const REQUEST_GRID: u32 = 2919;
    /// Packs: refused, the first grid not patrolled yet.
    pub const GRID_FIRST: u32 = 2920;
    /// Packs: refused, asked already.
    pub const GRID_AGAIN: u32 = 2921;
    /// Packs: refused, stay in the grid.
    pub const GRID_STAY: u32 = 2922;
    /// Packs: "New patrol grid XXXX assigned. Good luck!"
    pub const GRID_NEW: u32 = 2923;
    /// Packs: refused, not enough fuel.
    pub const GRID_FUEL: u32 = 2924;
    /// Packs: the request acknowledged, wait.
    pub const GRID_WAIT: u32 = 2925;
    /// Packs: "Abandon U-boat!" (OAE) / "Abandon the boat!" (GWX); stock: "Report contacts".
    pub const ABANDON: u32 = 2905;
    /// Packs: "Prepare to abandon U-boat!"; stock: a radio-direction line.
    pub const PREPARE_ABANDON: u32 = 4809;
    /// Packs: "Scuttling charges set! 10 minutes to abandon boat! ..."; stock: "You will
    /// surrender your U-Boat."
    pub const SCUTTLE: u32 = 566;
    /// "U-Boat surrenders." (all sets).
    pub const SURRENDERS: u32 = 568;
    /// Packs: "Start return! Home base as directed!"
    pub const RETURN_HOME: u32 = 4837;
}

/// Which requests and outcomes a set offers (from its menu strings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CareerSwitches {
    /// Asking headquarters for a new patrol grid.
    pub grid_change: bool,
    /// Abandoning (scuttling) the boat.
    pub abandon_ship: bool,
    /// Surrendering the boat.
    pub surrender: bool,
    /// Headquarters' replies to sinkings graded by tonnage (`super::hq`).
    pub hq_replies: bool,
}

impl CareerSwitches {
    /// The switches of the set whose strings are `texts`.
    pub fn from_texts(texts: &WorldTexts) -> Self {
        let says = |id: u32, word: &str| {
            texts
                .get(id)
                .is_some_and(|s| s.to_ascii_lowercase().contains(word))
        };
        CareerSwitches {
            grid_change: (text_ids::GRID_FIRST..=text_ids::GRID_WAIT).all(|i| texts.has(i)),
            abandon_ship: says(text_ids::ABANDON, "abandon")
                && says(text_ids::PREPARE_ABANDON, "abandon"),
            surrender: says(text_ids::SURRENDERS, "surrender"),
            hq_replies: texts.has(super::hq::TONNAGE_LINES.start),
        }
    }
}

/// The grid-change rules (S: the register's OAE description; the shares are *guesses*).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridRules {
    /// Least fuel (share) to ask.
    pub min_fuel: f64,
    /// Minutes until headquarters answers.
    pub answer_min: i64,
    /// Chance (percent) of a refusal.
    pub refuse_percent: i64,
}

impl Default for GridRules {
    fn default() -> Self {
        GridRules {
            min_fuel: 0.5,
            answer_min: 120,
            refuse_percent: 50,
        }
    }
}

/// A request for a new patrol grid during a patrol.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GridChange {
    /// When it was asked (once a patrol).
    pub asked: Option<CampaignTime>,
    /// Headquarters has answered.
    pub answered: bool,
    /// The new grid, when granted.
    pub granted: Option<String>,
    /// When the new grid was reached (it counts as patrolled).
    pub reached: Option<CampaignTime>,
}

impl GridChange {
    /// Asks at `t`: `station_done` (the first grid's day on station), the fuel share and
    /// whether the boat is surfaced. `Ok` with the acknowledgement, `Err` with the
    /// refusal.
    pub fn request(
        &mut self,
        rules: &GridRules,
        t: CampaignTime,
        station_done: bool,
        fuel: f64,
        surfaced: bool,
        texts: &WorldTexts,
    ) -> Result<String, String> {
        if !surfaced {
            return Err("We must surface to transmit.".into());
        }
        if self.asked.is_some() {
            return Err(texts.or(
                text_ids::GRID_AGAIN,
                "Request denied. You have already requested a new patrol area.",
            ));
        }
        if !station_done {
            return Err(texts.or(
                text_ids::GRID_FIRST,
                "Request denied. You must patrol the assigned area first.",
            ));
        }
        if fuel <= rules.min_fuel {
            return Err(texts.or(
                text_ids::GRID_FUEL,
                "Request denied. Insufficient fuel for new patrol area.",
            ));
        }
        self.asked = Some(t);
        Ok(texts.or(
            text_ids::GRID_WAIT,
            "Request to change patrol area acknowledged. Wait for further orders.",
        ))
    }

    /// Headquarters' answer when due at `t`: refused, or a new grid from `draw` (given a
    /// salt; `None` when no grid can be placed: refused). The answer line.
    pub fn update(
        &mut self,
        rules: &GridRules,
        t: CampaignTime,
        seed: u64,
        draw: impl FnOnce(u64) -> Option<String>,
        texts: &WorldTexts,
    ) -> Option<String> {
        let asked = self.asked?;
        if self.answered || t.minutes_since(asked) < rules.answer_min {
            return None;
        }
        self.answered = true;
        let roll = Roll::new(seed, Purpose::GridRequest, &[asked.0 as u64]);
        let grid = (!roll.chance(rules.refuse_percent, 0))
            .then(|| draw(roll.u64(1)))
            .flatten();
        Some(match grid {
            Some(g) => {
                let line = texts.or(
                    text_ids::GRID_NEW,
                    "New patrol grid XXXX assigned. Good luck!",
                );
                self.granted = Some(g.clone());
                line.replace("XXXX", &g)
            }
            None => texts.or(
                text_ids::GRID_STAY,
                "Request denied. Follow existing patrol grid order.",
            ),
        })
    }

    /// The boat is inside the new grid at `t`: true the first time (patrolled).
    pub fn arrive(&mut self, t: CampaignTime, inside: bool) -> bool {
        if inside && self.granted.is_some() && self.reached.is_none() {
            self.reached = Some(t);
            return true;
        }
        false
    }

    /// The objective line of the new grid, and whether it is done.
    pub fn objective(&self) -> Option<(String, bool)> {
        self.granted
            .as_ref()
            .map(|g| (format!("Patrol new grid {g}"), self.reached.is_some()))
    }
}

/// The abandon-ship rules (S; shares *guesses*).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AbandonRules {
    /// Minutes from setting the charges to the end of the boat (S: 10 minutes).
    pub scuttle_min: i64,
    /// Most of the crew lost (share).
    pub max_lost: f64,
}

impl Default for AbandonRules {
    fn default() -> Self {
        AbandonRules {
            scuttle_min: 10,
            max_lost: 0.5,
        }
    }
}

/// What became of an abandoned boat's crew.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AbandonFate {
    /// Picked up by another U-boat: the career goes on; `lost` share of the men died.
    RescuedByUboat {
        /// Share of the crew lost.
        lost: f64,
    },
    /// Picked up by the enemy: the career ends; `lost` share of the men died.
    Captured {
        /// Share of the crew lost.
        lost: f64,
    },
}

/// Abandoning the boat during a patrol.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Abandon {
    /// When the order was given (irreversible).
    pub ordered: Option<CampaignTime>,
    /// When the charges were set, and the hull integrity then.
    pub charges: Option<(CampaignTime, f64)>,
    /// The fate, once the boat is gone.
    pub done: bool,
}

impl Abandon {
    /// Orders the boat abandoned at `t`; the line ("Abandon U-boat!").
    pub fn order(&mut self, t: CampaignTime, texts: &WorldTexts) -> Option<String> {
        if self.ordered.is_some() {
            return None;
        }
        self.ordered = Some(t);
        Some(texts.or(text_ids::ABANDON, "Abandon the boat!"))
    }

    /// Advances at `t`: sets the charges at the first surfaced moment (lines), and when
    /// they go off, the crew's fate (rolled from `seed`).
    pub fn update(
        &mut self,
        rules: &AbandonRules,
        t: CampaignTime,
        surfaced: bool,
        hull: f64,
        seed: u64,
        texts: &WorldTexts,
    ) -> (Vec<String>, Option<AbandonFate>) {
        let mut lines = Vec::new();
        if self.ordered.is_none() || self.done {
            return (lines, None);
        }
        let Some((set, hull_then)) = self.charges else {
            if surfaced {
                self.charges = Some((t, hull.clamp(0.0, 1.0)));
                lines.push(texts.or(text_ids::PREPARE_ABANDON, "Prepare to abandon the boat!"));
                lines.push(texts.or(
                    text_ids::SCUTTLE,
                    "Scuttling charges set! 10 minutes to abandon boat!",
                ));
            }
            return (lines, None);
        };
        if t.minutes_since(set) < rules.scuttle_min {
            return (lines, None);
        }
        self.done = true;
        let roll = Roll::new(seed, Purpose::Abandon, &[set.0 as u64]);
        let lost = roll.unit(1) * rules.max_lost;
        // The better the hull when the charges were set, the likelier a U-boat comes
        // (*ours*: the description ties the chance to the hull, not how).
        let fate = if roll.unit(0) < hull_then {
            AbandonFate::RescuedByUboat { lost }
        } else {
            AbandonFate::Captured { lost }
        };
        (lines, Some(fate))
    }
}

/// The surrender line (`568`, all sets).
pub fn surrender_line(texts: &WorldTexts) -> String {
    texts.or(text_ids::SURRENDERS, "U-Boat surrenders.")
}

/// Which of `ids` (the men aboard) are lost when `share` of the crew dies (rolled from
/// `seed`; at least none, at most all).
pub fn men_lost(ids: &[u32], share: f64, seed: u64) -> Vec<u32> {
    let n = ((ids.len() as f64) * share.clamp(0.0, 1.0)).round() as usize;
    let mut left: Vec<u32> = ids.to_vec();
    let roll = Roll::new(seed, Purpose::Abandon, &[u64::MAX]);
    (0..n.min(left.len()))
        .map(|k| left.remove((roll.u64(k as u64) % left.len() as u64) as usize))
        .collect()
}

opensh_save::persist_struct!(GridChange {
    asked,
    answered,
    granted,
    reached
});
opensh_save::persist_struct!(Abandon {
    ordered,
    charges,
    done
});

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::menu::StringTable;

    #[test]
    fn a_grid_request_follows_the_rules_and_the_switches_follow_the_strings() {
        let pack = WorldTexts::from_table(StringTable::parse(
            b"[STRINGS]\r\n2920=a\r\n2921=b\r\n2922=Stay.\r\n2923=New patrol grid XXXX assigned.\r\n\
              2924=d\r\n2925=Wait...\r\n568=U-Boat surrenders.\r\n",
        ));
        let s = CareerSwitches::from_texts(&pack);
        assert!(s.grid_change && s.surrender && !s.abandon_ship);
        assert!(!CareerSwitches::from_texts(&WorldTexts::default()).grid_change);
        let t = CampaignTime::from_codes(19420601, 1200).unwrap();
        let r = GridRules {
            refuse_percent: 0,
            ..GridRules::default()
        };
        let mut g = GridChange::default();
        assert!(g.request(&r, t, false, 0.9, true, &pack).is_err());
        assert!(g.request(&r, t, true, 0.4, true, &pack).is_err());
        assert_eq!(
            g.request(&r, t, true, 0.9, true, &pack),
            Ok("Wait...".into())
        );
        assert!(g.request(&r, t, true, 0.9, true, &pack).is_err());
        let draw = |_| Some("BE12".to_string());
        assert!(g.update(&r, t.plus_minutes(60.0), 1, draw, &pack).is_none());
        let a = g.update(&r, t.plus_minutes(120.0), 1, draw, &pack);
        assert_eq!(a.as_deref(), Some("New patrol grid BE12 assigned."));
        assert!(g.arrive(t.plus_minutes(600.0), true));
        assert_eq!(g.objective(), Some(("Patrol new grid BE12".into(), true)));
    }
}
