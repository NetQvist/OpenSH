//! The data a career needs, and the patrol cycle that runs on it.

use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::Vfs;

use super::berths::{Berth, base_key, load_berths};
use super::*;
use crate::awards::{Aces, medal_scores};
use crate::barracks::{Barracks, BarracksRules, PatrolTally, Rosters, start_tier_of};
use crate::flotilla::{Flotilla, FlotillaTable, year_month, year_month_of};
use crate::refit::{BoatFit, Catalogue};
use crate::time::{CampaignTime, MINUTES_PER_DAY};

/// The data a career needs: flotillas, rules, the bases' berths, the dockyard, the crew
/// rosters and rules, decorations and aces.
#[derive(Debug, Clone, Default)]
pub struct CareerData {
    /// `Flotilla.cfg`.
    pub flotillas: FlotillaTable,
    /// `Basic.cfg`.
    pub rules: CareerRules,
    /// The naval bases of the land layer.
    pub berths: Vec<Berth>,
    /// The parsed `Basic.cfg` (default fits by year).
    pub basic: Ini,
    /// The dockyard (`refit`).
    pub catalogue: Catalogue,
    /// Crew rules (`barracks`).
    pub crew: BarracksRules,
    /// The crew rosters.
    pub rosters: Rosters,
    /// `[PLAYER_RENOWN] MedalScore<n>`.
    pub medal_scores: Vec<f64>,
    /// The aces (`UboatAces.cfg`).
    pub aces: Aces,
    /// The set's careers are pack careers: its menu strings carry the packs' graded
    /// headquarters lines (`super::requests::CareerSwitches::hq_replies`; *data*: OAE and
    /// GWX, not stock). Older career files of such sets keep career state in the crew file's
    /// record 1, which an import skips (`crate::import`).
    pub pack_careers: bool,
}

impl CareerData {
    /// Reads the files.
    pub fn load(vfs: &Vfs) -> CareerData {
        let basic = match vfs.read(BASIC_CFG) {
            Ok(b) => Ini::parse(&b, Comments::Inline),
            Err(e) => {
                tracing::warn!(path = BASIC_CFG, %e, "career rules not read; stock values");
                Ini::default()
            }
        };
        let crew = BarracksRules::parse(&basic);
        let mut rules = CareerRules::parse_layered(&basic, base_basic(vfs).as_ref());
        match opensh_sim::realism::RealismSettings::load(vfs) {
            Ok(s) => rules.realism_weights = s.weights,
            Err(e) => tracing::warn!(%e, "realism weights not read; stock values"),
        }
        CareerData {
            flotillas: FlotillaTable::load(vfs),
            rules,
            berths: load_berths(vfs),
            catalogue: Catalogue {
                emblems: crate::emblems::load(vfs),
                ..Catalogue::parse(&basic)
            },
            rosters: Rosters::load(vfs, &crew.crew),
            crew,
            medal_scores: medal_scores(&basic),
            aces: Aces::load(vfs),
            basic,
            pack_careers: super::requests::CareerSwitches::from_texts(
                &crate::world::WorldTexts::load(vfs, "en"),
            )
            .hq_replies,
        }
    }

    /// The default fit of a boat in a year (`[SUBMARINE_AMMO<n>]`), empty when unknown.
    pub fn year_fit(&self, boat: (usize, usize), year: i32) -> BoatFit {
        BoatFit::year_default(&self.basic, boat, year).unwrap_or_default()
    }

    /// Fills what a career read from an older save lacks: the year's default fit when it
    /// has none, the starting crew and the recruits when it has no men.
    pub fn complete(&self, career: &mut Career) {
        let (year, ..) = career.date.ymd_hm();
        if career.fit == BoatFit::default() {
            career.fit = self.year_fit(career.boat, year);
        }
        if career.barracks.men.is_empty() {
            career.barracks = Barracks::new_crew(
                &self.rosters,
                &self.crew,
                career.boat.0,
                start_tier_of(career.boat.0, year),
            );
            if !career.barracks.men.is_empty() {
                career.sync_crew_count();
            }
        }
        if career.barracks.recruits.is_empty() {
            career.barracks.refresh_recruits(
                &self.rosters,
                career.boat.0,
                career.seed ^ career.patrols.len() as u64,
            );
        }
    }

    /// The berth of a base by its name in `Flotilla.cfg`: the German naval base of that
    /// name, else any of that name; `None` when the land layer has none (the patrol then
    /// starts at the departure point).
    pub fn berth(&self, base_name: &str) -> Option<&Berth> {
        let key = base_key(base_name);
        if key.is_empty() {
            return None;
        }
        let named = || self.berths.iter().filter(|b| base_key(&b.name) == key);
        named()
            .find(|b| b.origin.eq_ignore_ascii_case("German"))
            .or_else(|| named().next())
    }

    fn flotilla(&self, f: usize) -> Option<&Flotilla> {
        self.flotillas.get(f)
    }

    /// The orders of patrol `number` for flotilla `f` leaving at `start` in `boat`; a grid
    /// the flotilla's pool cannot give is replaced
    /// ([`crate::flotilla::FlotillaTable::replacement_grid`]); `None` when the flotilla has
    /// no base or no grid can be placed at all.
    pub fn orders(
        &self,
        f: usize,
        number: u32,
        start: CampaignTime,
        boat: (usize, usize),
        seed: u64,
    ) -> Option<PatrolOrders> {
        let fl = self.flotilla(f)?;
        let base = fl.base_at(year_month_of(start))?;
        let patrol = number.saturating_sub(1);
        let grid = fl.patrol_grid(start, patrol, seed, boat.0).or_else(|| {
            let g = self.flotillas.replacement_grid(f, start, patrol, seed)?;
            tracing::info!(grid = %g, "no grid in the flotilla's pool: a replacement");
            Some(g)
        })?;
        Some(PatrolOrders {
            number,
            start,
            grid,
            base_string: base.string,
            base_name: base.name.clone(),
            departure: base.departure,
            heading: base.heading,
            boat,
            boat_name: self.rules.boat_name(boat),
            station_hours: STATION_HOURS,
        })
    }

    /// The first departure of a career starting at the flotilla's dated entry `entry`.
    fn departure(year: i32, month: u32, seed: u64) -> CampaignTime {
        let day = CampaignTime::from_ymd_hm(year, month, 1, 0, 0).unwrap_or_default();
        CampaignTime(day.0 + departure_minute(seed, 1))
    }

    /// A new career at flotilla `f`'s dated entry `entry`.
    pub fn new_career(
        &self,
        captain: &str,
        f: usize,
        entry: usize,
        realism: Vec<bool>,
        seed: u64,
    ) -> Option<Career> {
        let e = self.flotilla(f)?.entries.get(entry)?;
        let ym = e.from;
        let (year, month) = (ym.div_euclid(12), ym.rem_euclid(12) as u32 + 1);
        let start = Self::departure(year, month, seed);
        self.career_at(captain, f, e, start, realism, seed)
    }

    /// A new career for the captain of `old` from `at` (the packs: the crew of an
    /// abandoned boat picked up by a U-boat starts a new career from the loss date;
    /// `requests`): the same flotilla, realism and captain, the flotilla's dated entry in
    /// effect at `at` (its boat and starting renown), the first patrol leaving the next day
    /// (*ours*). An ironman career's successor is one too.
    pub fn new_career_from(&self, old: &Career, at: CampaignTime) -> Option<Career> {
        let seed = old.seed ^ (at.0 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let e = self.flotilla(old.flotilla)?.entry_at(year_month_of(at))?;
        let day = CampaignTime(at.0.div_euclid(MINUTES_PER_DAY) * MINUTES_PER_DAY);
        let start = CampaignTime(day.0 + MINUTES_PER_DAY + departure_minute(seed, 1));
        let mut c = self.career_at(
            &old.captain,
            old.flotilla,
            e,
            start,
            old.realism.clone(),
            seed,
        )?;
        c.ironman = old.ironman;
        Some(c)
    }

    /// A career of flotilla `f` from its dated entry `e`, leaving at `start`.
    fn career_at(
        &self,
        captain: &str,
        f: usize,
        e: &crate::flotilla::DateEntry,
        start: CampaignTime,
        realism: Vec<bool>,
        seed: u64,
    ) -> Option<Career> {
        let fl = self.flotilla(f)?;
        let (year, ..) = start.ymd_hm();
        let orders = self.orders(f, 1, start, e.boat, seed)?;
        let crew = self
            .rules
            .boats
            .get(e.boat.0)
            .map(|b| b.crew_max)
            .unwrap_or_default();
        let mut c = Career {
            captain: captain.to_string(),
            flotilla: f,
            flotilla_string: fl.string,
            started: start,
            date: start,
            boat: e.boat,
            boat_name: self.rules.boat_name(e.boat),
            // One of the entry's boats (observed: U-2 of U-1..U-3 for a 1939 Type IIA).
            hull: hull_of(&e.names, seed),
            renown: e.renown,
            renown_earned: 0.0,
            rank: 0,
            crew,
            patrols: Vec::new(),
            torpedoes: self.rules.default_load(e.boat, year),
            supply: e.torpedoes.clone(),
            orders: Some(orders),
            realism,
            seed,
            ended: None,
            fit: self.year_fit(e.boat, year),
            refit_days: 0,
            arrived: start,
            flotilla_since: start,
            planned: start,
            barracks: Barracks::default(),
            decorations: Vec::new(),
            log: Vec::new(),
            last_tanker: None,
            ironman: false,
            patrol_deaths: 0,
        };
        // The career-start rank test on the flotilla's starting renown.
        c.test_rank(&self.rules);
        c.log(LogEvent::Started);
        self.complete(&mut c);
        Some(c)
    }

    /// The yard days of the equipment still damaged at a patrol's end (`damaged`: the data
    /// slot names of the boat's `[SUBMARINE<n>]` table), each item its own dockyard day cost
    /// from the refit tables (*data*: the `DaysSpent` of the section that fits it,
    /// [`CareerData::slot_yard_days`]); every damaged item counts, manned or not (*ours*).
    pub fn equipment_yard_days(&self, career: &Career, damaged: &[String]) -> u32 {
        damaged
            .iter()
            .map(|name| self.slot_yard_days(career, name))
            .fold(0u32, u32::saturating_add)
    }

    /// The dockyard day cost of one damaged item by its data slot name (*ours*: which refit
    /// section an item belongs to): the deck gun `[M01]`; flak gun `n` the `n`-th flak
    /// position the boat's tower carries (`[A01]`.. `[S03]`, else `[A01]`); a sensor, the
    /// decoy launcher or the snorkel the system section of its fit slot (`[EQUIP0]`..
    /// `[EQUIP6]`); the batteries `[EQUIP1]`; the diesel engines the engine section
    /// `[EQUIP0]`. Any other item (periscopes, pumps, rudders, ...) has no refit table and
    /// costs no day; 0 too where the set has no such section.
    pub fn slot_yard_days(&self, career: &Career, name: &str) -> u32 {
        use crate::refit::{GunPos, Slot};
        let cat = &self.catalogue;
        let n = name.trim().to_ascii_lowercase();
        if n == "deckgun" {
            return cat.days_of(GunPos::M01.key());
        }
        if let Some(k) = n.strip_prefix("flakgun") {
            let k = k.parse::<usize>().unwrap_or(1).max(1);
            let flak: Vec<GunPos> = career
                .fit
                .guns
                .keys()
                .copied()
                .filter(|p| *p != GunPos::M01)
                .collect();
            let pos = flak.get(k - 1).copied().unwrap_or(GunPos::A01);
            return cat.days_of(pos.key());
        }
        let slot = opensh_sim::damage::equipment::fit_slot(name).or_else(|| {
            if n == "forwardbatteries" {
                Some(Slot::Batteries)
            } else if n == "aftbatteries" {
                Some(Slot::AftBatteries)
            } else if n.ends_with("dieselengine") {
                Some(Slot::SuperCharger)
            } else {
                None
            }
        });
        slot.and_then(|s| cat.equipment.iter().find(|e| e.slots.contains(&s)))
            .map_or(0, |e| e.days)
    }

    /// Ends a patrol: the report and its renown, then the time in base (crew rest, refit
    /// and re-arm), the flotilla's boat and base for the new date, and the next orders.
    /// `hull` is the hull integrity at the end (0..1); `lost` ends the career.
    pub fn finish_patrol(
        &self,
        career: &mut Career,
        tracker: &PatrolTracker,
        end: CampaignTime,
        hull: f64,
        lost: bool,
    ) -> PatrolRecord {
        self.finish_patrol_as(career, tracker, end, hull, lost, !lost)
    }

    /// [`Self::finish_patrol`] with the patrol's "completed" mark given: it ended normally
    /// with the boat afloat and a friendly base within about 25 km
    /// (`documentation/campaign/careers/getting-home-and-renown.md`); a lost boat's patrol never
    /// is.
    pub fn finish_patrol_as(
        &self,
        career: &mut Career,
        tracker: &PatrolTracker,
        end: CampaignTime,
        hull: f64,
        lost: bool,
        completed: bool,
    ) -> PatrolRecord {
        let r = &self.rules;
        let done = (tracker.reached.is_some(), tracker.station_done.is_some());
        // `CompletedPatrol` is paid only for a patrol that ended docked at a friendly base
        // (4.3): one left at sea is not.
        let account = RenownAccount::of(
            r,
            &tracker.kills,
            tracker.aircraft_kills,
            done,
            lost || !completed,
        )
        .with_aircraft(r, &tracker.aircraft_awards)
        .scaled(r.realism_scale(&career.realism));
        let renown = account.total;
        let record = PatrolRecord {
            number: tracker.orders.number,
            start: tracker.orders.start,
            end,
            grid: tracker.orders.grid.clone(),
            base: tracker.orders.base_name.clone(),
            boat: tracker.orders.boat_name.clone(),
            objectives: done,
            kills: tracker.kills.clone(),
            renown,
            hull: hull.clamp(0.0, 1.0),
            deaths: std::mem::take(&mut career.patrol_deaths),
            completed: completed && !lost,
        };
        career.renown += renown;
        // The decorations' score: the positive items only (4.10); the rank goes by the
        // renown earned (or the balance while the starting renown lifts it higher), never
        // falls, and a patrol across several bands promotes to the highest one reached.
        career.renown_earned += account.positive;
        let rank = r.rank_after(career.rank, career.rank_renown());
        career.patrols.push(record.clone());
        career.log_at(
            end,
            LogEvent::PatrolEnded {
                number: record.number,
                renown,
            },
        );
        if rank > career.rank {
            career.log_at(end, LogEvent::Rank { level: rank });
        }
        career.rank = rank;
        career.decorate(&self.medal_scores, end);
        career.further_awards(end);
        if !lost {
            // Ships and tonnage: merchants and warships only (`Kill::counted`).
            let (ships, tonnage) = record.counted();
            career.crew_after_patrol(
                &self.crew,
                &PatrolTally {
                    renown,
                    tonnage,
                    ships: ships as u32,
                    aircraft: tracker.aircraft_kills,
                    completed: record.completed,
                },
            );
        }
        if lost {
            career.ended = Some(CareerEnd::BoatLost);
            career.orders = None;
            return record;
        }
        // A single patrol scoring below `EndCampaign` ends the career (4.2).
        if renown < r.end_campaign {
            career.ended = Some(CareerEnd::Dismissed);
            career.orders = None;
            return record;
        }
        // Time in base from the return day: the larger of `NbDaysInBase` and the repairs
        // (hull days and the yard days of the equipment still damaged); purchases add their
        // days after it (`Career::reschedule_departure`).
        let equipment = self.equipment_yard_days(career, &tracker.damaged);
        let days = i64::from(r.stay_days(hull, equipment));
        let day0 = end.0.div_euclid(MINUTES_PER_DAY) + days;
        let number = career.patrols.len() as u32 + 1;
        let next = CampaignTime(day0 * MINUTES_PER_DAY + departure_minute(career.seed, number));
        career.date = next;
        let (y, m, d, ..) = next.ymd_hm();
        // The war is over for a patrol that would leave on its last day or later.
        if (y, m, d) >= WAR_END {
            career.ended = Some(CareerEnd::WarOver);
            career.orders = None;
            return record;
        }
        // The flotilla's boat for the new date (a newer type or version replaces the
        // boat; minimal re-equipment, no purchase).
        if let Some(e) = self
            .flotilla(career.flotilla)
            .and_then(|f| f.entry_at(year_month(y, m)))
        {
            if e.boat > career.boat {
                tracing::info!(
                    "career: the flotilla re-equips with {}",
                    r.boat_name(e.boat)
                );
                career.boat = e.boat;
                career.boat_name = r.boat_name(e.boat);
                career.fit = self.year_fit(e.boat, y);
                if career.barracks.men.is_empty()
                    && let Some(b) = r.boats.get(e.boat.0)
                {
                    career.crew = b.crew_max;
                }
                career.log_at(
                    end,
                    LogEvent::NewBoat {
                        name: career.boat_name.clone(),
                    },
                );
            }
            career.supply = e.torpedoes.clone();
        }
        // The yard fits the year's standard kit where the boat has nothing (*ours*).
        let standard = self.year_fit(career.boat, y);
        for (slot, item) in standard.equipment {
            career.fit.equipment.entry(slot).or_insert(item);
        }
        if career.fit.tower.is_none() {
            career.fit.tower = standard.tower;
            career.fit.guns = standard.guns;
        }
        career.torpedoes = r.default_load(career.boat, y);
        career.refit_days = 0;
        career.arrived = end;
        career.planned = next;
        career.barracks.refresh_recruits(
            &self.rosters,
            career.boat.0,
            career.seed ^ u64::from(number),
        );
        career.orders = self.orders(career.flotilla, number, next, career.boat, career.seed);
        // A disbanded flotilla sends the captain to another one (string 57).
        if let Some(to) = self.disbanded_to(career) {
            self.move_to(career, to);
        }
        record
    }
}
