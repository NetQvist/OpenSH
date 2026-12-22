//! The career state, its end, and its log.

use super::*;
use crate::awards::Decoration;
use crate::barracks::Barracks;
use crate::refit::{BoatFit, TorpedoStock, departure_after_refits};
use crate::time::CampaignTime;

/// Why a career is over.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CareerEnd {
    /// The war is over (May 1945).
    WarOver,
    /// Renown fell to `[RENOWN] EndCampaign`.
    Dismissed,
    /// The boat was lost.
    BoatLost,
    /// The crew of the abandoned boat was taken prisoner (`requests`).
    Captured,
    /// The player left a patrol at sea at 100 % realism: the career is abandoned
    /// (the end page's button reads "Abandon Career").
    Abandoned,
    /// The crew of the abandoned boat was picked up by a U-boat: this career ends and a new
    /// one starts from that date (the packs, `requests`).
    Rescued,
}

/// The career state.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Career {
    /// Captain's name.
    #[serde(default)]
    pub captain: String,
    /// Flotilla index.
    pub flotilla: usize,
    /// Menu string of the flotilla name.
    #[serde(default)]
    pub flotilla_string: u32,
    /// When the career started.
    pub started: CampaignTime,
    /// The current date (in base: the next departure).
    pub date: CampaignTime,
    /// Boat type and version.
    pub boat: (usize, usize),
    /// The boat's version name.
    pub boat_name: String,
    /// The boat's name (`U-2`; a new career's one of the flotilla entry's names, a bought
    /// boat's one of her class's, `CareerData::buy`; empty when the data has none).
    #[serde(default)]
    pub hull: String,
    /// Current renown.
    pub renown: f64,
    /// The positive items of the patrols' renown summed over the career, never lowered by
    /// spending (the decorations' score and the rank's, [`Career::rank_renown`]).
    #[serde(default)]
    pub renown_earned: f64,
    /// Player rank level (0 = the starting rank, 1 and 2 the two promotions, [`TOP_RANK`]
    /// the highest; [`CareerRules::rank_after`]). It never falls.
    #[serde(default)]
    pub rank: usize,
    /// Crew.
    pub crew: CrewCount,
    /// Patrols done.
    #[serde(default)]
    pub patrols: Vec<PatrolRecord>,
    /// The next patrol's orders (`None` once the career is over).
    #[serde(default)]
    pub orders: Option<PatrolOrders>,
    /// Torpedo load for the next patrol: (type index, count).
    #[serde(default)]
    pub torpedoes: Vec<(usize, u32)>,
    /// The torpedoes the flotilla has for sale in this stay (`CareerData::restock`; older
    /// saves: not drawn yet).
    #[serde(default)]
    pub stock: TorpedoStock,
    /// Realism switches.
    #[serde(default)]
    pub realism: Vec<bool>,
    /// Seed of the career's random draws.
    #[serde(default)]
    pub seed: u64,
    /// Set when the career is over.
    #[serde(default)]
    pub ended: Option<CareerEnd>,
    /// The boat's fit (tower, guns, equipment; `refit`), what the next patrol sails with.
    #[serde(default)]
    pub fit: BoatFit,
    /// Days in the yard of this stay's refits (`refit`).
    #[serde(default)]
    pub refit_days: u32,
    /// When the boat came into base (a new career: its start).
    #[serde(default)]
    pub arrived: CampaignTime,
    /// Since when the captain serves in his flotilla.
    #[serde(default)]
    pub flotilla_since: CampaignTime,
    /// The departure planned before this stay's refits.
    #[serde(default)]
    pub planned: CampaignTime,
    /// The crew by name, the men in base, promotions and medals to hand out (`barracks`).
    #[serde(default)]
    pub barracks: Barracks,
    /// The captain's decorations (`awards`).
    #[serde(default)]
    pub decorations: Vec<Decoration>,
    /// The captain's log: what happened, when.
    #[serde(default)]
    pub log: Vec<LogEntry>,
    /// The boat's last U-tanker supply, over the patrols (the packs' days between two
    /// supplies, `crate::world::ResupplyState::carry_last_tanker`; older saves: none).
    #[serde(default)]
    pub last_tanker: Option<CampaignTime>,
    /// An ironman career: chosen at its start and never switched off, it keeps one patrol
    /// save, and only that save, at its newest, loads (`documentation/game/saving.md`,
    /// "Ironman careers"; older saves: off).
    #[serde(default)]
    pub ironman: bool,
    /// Men killed on the patrol that is being closed ([`Career::crew_returned`]); the patrol's
    /// record takes it ([`PatrolRecord::deaths`]).
    #[serde(skip)]
    pub patrol_deaths: u32,
}

/// An entry of the captain's log.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LogEntry {
    /// When.
    pub at: CampaignTime,
    /// What.
    pub event: LogEvent,
}

/// What the captain's log records.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogEvent {
    /// The career started.
    Started,
    /// A patrol ended with this renown.
    PatrolEnded {
        /// Patrol number.
        number: u32,
        /// Renown of the patrol.
        renown: f64,
    },
    /// The captain reached a rank level.
    Rank {
        /// The level.
        level: usize,
    },
    /// The captain was decorated (`awards::DECORATION_STRINGS` index).
    Decorated {
        /// Index.
        index: u8,
    },
    /// Something bought at the yard (`refit::describe`).
    Bought {
        /// The item.
        item: String,
        /// Its price.
        price: f64,
    },
    /// A man enlisted.
    Enlisted {
        /// Name.
        name: String,
        /// Price.
        price: f64,
    },
    /// A man dismissed.
    Dismissed {
        /// Name.
        name: String,
    },
    /// A man qualified.
    Qualified {
        /// Name.
        name: String,
        /// Qualification id.
        qualification: u8,
    },
    /// A man promoted.
    Promoted {
        /// Name.
        name: String,
        /// New grade.
        grade: u8,
    },
    /// A man decorated (`barracks::Medal` code).
    Medal {
        /// Name.
        name: String,
        /// Medal code.
        medal: u8,
    },
    /// A man lost on patrol.
    Lost {
        /// Name.
        name: String,
    },
    /// The crew earned promotions and medals.
    CrewEarned {
        /// Promotions.
        promotions: u32,
        /// Medals.
        medals: u32,
    },
    /// An entry of the captain's log at sea (`super::sea_log`), kept with the career when
    /// the patrol ends.
    AtSea {
        /// The words (`|` breaks a line).
        text: String,
    },
    /// The captain moved to another flotilla (its menu string).
    Transferred {
        /// Flotilla name string.
        flotilla: u32,
    },
    /// The flotilla gave the captain a new boat (only in the log of an older save: his boat
    /// changes only when he buys one, [`LogEvent::Bought`]).
    NewBoat {
        /// Its version name.
        name: String,
    },
}

impl Career {
    /// The boat's name: her hull's (`U 48`), without one her version's.
    pub fn boat(&self) -> &str {
        if self.hull.is_empty() {
            &self.boat_name
        } else {
            &self.hull
        }
    }

    /// Adds a log entry at the career's date.
    pub fn log(&mut self, event: LogEvent) {
        let at = self.date;
        self.log_at(at, event);
    }

    /// Adds a log entry.
    pub fn log_at(&mut self, at: CampaignTime, event: LogEvent) {
        self.log.push(LogEntry { at, event });
    }

    /// Moves the next departure after this stay's refits ([`departure_after_refits`]):
    /// the orders' start and the career date.
    pub fn reschedule_departure(&mut self) {
        let next = self.departure_with(0);
        if let Some(o) = self.orders.as_mut() {
            o.start = next;
        }
        self.date = next;
    }

    /// The rank level of the captain (what the last rank test left).
    pub fn rank_level(&self) -> usize {
        self.rank
    }

    /// The renown the captain's rank goes by: the renown earned over the career
    /// ([`Career::renown_earned`], never lowered by spending), or the balance while that is
    /// higher, which it is only while the starting renown (the flotilla's, plus the academy
    /// bonus) is still unspent (*ours*: so a captain who starts above `RankLevel1` starts
    /// promoted, and one who never spends is promoted as by his balance).
    pub fn rank_renown(&self) -> f64 {
        self.renown_earned.max(self.renown)
    }

    /// The rank test ([`CareerRules::rank_after`] on [`Career::rank_renown`]): at a career's
    /// start and after each patrol's renown is added. The rank never falls. Returns the rank
    /// before it.
    pub fn test_rank(&mut self, rules: &CareerRules) -> usize {
        let before = self.rank;
        self.rank = rules.rank_after(before, self.rank_renown());
        before
    }

    /// Whether the captain may transfer whatever his waiting period
    /// (`documentation/campaign/careers/awards-and-office.md`): he holds [`TOP_RANK`] or the
    /// Knight's Cross with Oak Leaves and Swords (or a grade above it).
    pub fn may_always_transfer(&self) -> bool {
        self.rank >= TOP_RANK
            || self.decorations.iter().any(|d| {
                (crate::awards::SWORDS..crate::awards::MEDAL_COUNT as u8).contains(&d.index)
            })
    }

    /// Totals over the career: patrols, ships sunk, tonnage (merchants and warships only,
    /// [`Kill::counted`]).
    pub fn totals(&self) -> (usize, usize, f64) {
        let (ships, tons) = self
            .patrols
            .iter()
            .map(PatrolRecord::counted)
            .fold((0, 0.0), |(n, t), (pn, pt)| (n + pn, t + pt));
        (self.patrols.len(), ships, tons)
    }

    /// The departure this stay's refits plus `extra` more days in the yard would give
    /// ([`departure_after_refits`]).
    pub fn departure_with(&self, extra: u32) -> CampaignTime {
        departure_after_refits(self.planned, self.refit_days.saturating_add(extra))
    }

    /// `extra` more days in the yard would move the departure to the war's last day
    /// ([`WAR_END`]) or later: the dockyard refuses such a purchase (the career would sail
    /// no more patrol).
    pub fn refit_passes_war_end(&self, extra: u32) -> bool {
        let (y, m, d, ..) = self.departure_with(extra).ymd_hm();
        (y, m, d) >= WAR_END
    }
}
