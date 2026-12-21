//! The office between patrols (`documentation/campaign/careers/awards-and-office.md`, "The office"): what the
//! captain does in base on the career's data. The dockyard ([`CareerData::offers`],
//! [`CareerData::buy`]: `refit` plus the flotilla's boats), transfers between flotillas
//! ([`CareerData::request_transfer`], and the move when a flotilla is disbanded), and the
//! stay's end ([`CareerData::orders_for`]).
//!
//! The observer (2026-12-13): getting home, the orders and transfers come first; renown pays
//! for everything; boats are offered by date and flotilla, and a new boat restarts the fit.

use crate::career::{Career, CareerData, LogEvent};
use crate::flotilla::{Flotilla, year_month_of};
use crate::refit::{Item, Offer, Refusal};
use crate::time::{CampaignTime, MINUTES_PER_DAY};

/// Why a transfer request is refused (twoteam/behaviour_spec_two_team.md 4.11 (A): never for
/// renown, never for the boat type; only the war-end cut, the first patrol and the waiting
/// period, and the list of flotillas active four weeks ahead is the only filter).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferRefusal {
    /// The career is over or out of base (`Request denied`, 92).
    NoCareer,
    /// The war's end is within [`TRANSFER_WAR_END_LEAD_DAYS`] days (`The war ended!`, 1949).
    WarOver,
    /// No such flotilla or the same one, or one not active four weeks ahead (not founded yet
    /// or disbanded by then). Such a flotilla has no row on the transfer page, so the page
    /// never asks for it; a request for one anyway is answered `Request denied` (92, *ours*):
    /// the original uses `Transfer not possible!` (721) nowhere (twoteam/answers_round9_misc.md
    /// confC C 4.11 (A)). A flotilla without the captain's boat type is on the list and is
    /// refused only by the waiting rules.
    NotPossible,
    /// No patrol finished yet (`You must complete a patrol`, 1776).
    NoPatrol,
    /// Neither `[TIME] NbPatrolsInFlotilla` patrols nor `NbMonthsInFlotilla` months served
    /// in the present flotilla ([`CareerData::service`]; `Request denied`, 92).
    TooSoon {
        /// Patrols needed.
        patrols: u32,
        /// Months needed.
        months: u32,
    },
}

impl TransferRefusal {
    /// The data's menu string.
    pub fn string(&self) -> u32 {
        match self {
            TransferRefusal::NoCareer
            | TransferRefusal::TooSoon { .. }
            | TransferRefusal::NotPossible => 92,
            TransferRefusal::WarOver => 1949,
            TransferRefusal::NoPatrol => 1776,
        }
    }
}

/// A transfer is refused once the date this many days ahead lies after
/// [`TRANSFER_WAR_END`] (twoteam/behaviour_spec_two_team.md 4.11 (A); the data has no key).
pub const TRANSFER_WAR_END_LEAD_DAYS: i64 = 21;
/// The date the transfer's war-end cut counts to: 9 May 1945 (4.11 (A)).
pub const TRANSFER_WAR_END: (i32, u32, u32) = (1945, 5, 9);
/// Only flotillas active this many days ahead are offered (4.11 (A): four weeks).
pub const TRANSFER_LIST_AHEAD_DAYS: i64 = 28;

/// Days counted as one month of `NbMonthsInFlotilla` (the observer, 2026-12-14, estimate:
/// months of about 31 days from joining the flotilla, 6 months about 186 days).
pub const DAYS_PER_SERVICE_MONTH: i64 = 31;

/// The captain's service in his present flotilla: patrols started since he joined it and
/// whole days since then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Service {
    /// Patrols in the flotilla.
    pub patrols: u32,
    /// Days since joining it.
    pub days: i64,
}

/// A flotilla is active in a month when one of its bases covers it (a flotilla whose bases
/// all ended is disbanded: `Flotilla is disbanded. You are transferred to %s.`, string 57).
pub fn active(f: &Flotilla, ym: i32) -> bool {
    f.bases.iter().any(|b| b.from <= ym && ym <= b.to) && !f.entries.is_empty()
}

impl CareerData {
    /// The boat types the career's flotilla sails up to the career's date (and the boat in
    /// use): the types of its dated entries that have started (*ours*: the observer's "boats
    /// by date and flotilla", the flotilla's own boat list being the data's only link).
    pub fn flotilla_types(&self, career: &Career) -> Vec<usize> {
        let ym = year_month_of(career.date);
        let mut types: Vec<usize> = self
            .flotillas
            .get(career.flotilla)
            .map(|f| {
                f.entries
                    .iter()
                    .filter(|e| e.from <= ym)
                    .map(|e| e.boat.0)
                    .collect()
            })
            .unwrap_or_default();
        types.push(career.boat.0);
        types.sort_unstable();
        types.dedup();
        types
    }

    fn flotilla_check(&self, career: &Career, item: Item) -> Result<(), Refusal> {
        match item {
            Item::Boat(b) if !self.flotilla_types(career).contains(&b.0) => {
                Err(Refusal::NotInFlotilla)
            }
            _ => Ok(()),
        }
    }

    /// Everything the dockyard offers the career now (`refit::Catalogue::offers`, boats of
    /// types the flotilla does not sail refused).
    pub fn offers(&self, career: &Career) -> Vec<Offer> {
        let mut offers = self.catalogue.offers(career, &self.rules);
        for o in &mut offers {
            if o.status.is_ok()
                && let Err(r) = self.flotilla_check(career, o.item)
            {
                o.status = Err(r);
            }
        }
        offers
    }

    /// Buys an item (`refit::Catalogue::buy` after the flotilla check). A new boat also
    /// gets a crew trimmed to its maximum and the recruits of its type.
    pub fn buy(&self, career: &mut Career, item: Item) -> Result<f64, Refusal> {
        self.flotilla_check(career, item)?;
        let old_type = career.boat.0;
        let price = self
            .catalogue
            .buy(career, &self.rules, Some(&self.basic), item)?;
        if let Item::Boat(b) = item {
            // The crew moves with the captain; places of another boat type are cleared.
            if b.0 != old_type {
                for m in &mut career.barracks.men {
                    m.compartment = 6;
                }
                career
                    .barracks
                    .refresh_recruits(&self.rosters, b.0, career.seed ^ 0xB0A7);
            }
            if career.barracks.men.is_empty() {
                if let Some(t) = self.rules.boats.get(b.0) {
                    career.crew = t.crew_max;
                }
            } else {
                career.sync_crew_count();
            }
        }
        Ok(price)
    }

    /// The flotillas the captain may ask to join: every other flotilla active four weeks
    /// ahead ([`TRANSFER_LIST_AHEAD_DAYS`]; twoteam/behaviour_spec_two_team.md 4.11 (A)).
    /// Empty when none is (a flotilla file whose last period ends before the date): the
    /// transfer page then lists the current flotilla alone and the career stays in it.
    pub fn transfer_targets(&self, career: &Career) -> Vec<usize> {
        let ym = year_month_of(
            career
                .date
                .plus_minutes((TRANSFER_LIST_AHEAD_DAYS * MINUTES_PER_DAY) as f64),
        );
        self.flotillas
            .flotillas
            .iter()
            .filter(|f| f.index != career.flotilla && active(f, ym))
            .map(|f| f.index)
            .collect()
    }

    /// The captain's service in his present flotilla (both counts restart whenever he joins
    /// one: `Career::flotilla_since`, saved, and the patrols started since then).
    pub fn service(&self, career: &Career) -> Service {
        Service {
            patrols: career
                .patrols
                .iter()
                .filter(|p| p.start >= career.flotilla_since)
                .count() as u32,
            days: career.date.minutes_since(career.flotilla_since).max(0) / MINUTES_PER_DAY,
        }
    }

    /// Whether the captain has served long enough to ask for a transfer (the observer,
    /// 2026-12-14): `[TIME] NbPatrolsInFlotilla` patrols or `NbMonthsInFlotilla` months
    /// ([`DAYS_PER_SERVICE_MONTH`] days each) in his flotilla, whichever comes first.
    pub fn served(&self, career: &Career) -> bool {
        let s = self.service(career);
        // A patrol in the present flotilla is needed in every set (the career's tally of
        // finished patrols per flotilla has no entry for it otherwise); the months count from
        // the day the first of them set out.
        let Some(first) = career
            .patrols
            .iter()
            .find(|p| p.start >= career.flotilla_since)
            .map(|p| p.start)
        else {
            return false;
        };
        let months = career.date.minutes_since(first).max(0) / MINUTES_PER_DAY;
        s.patrols >= self.rules.patrols_in_flotilla
            || months >= i64::from(self.rules.months_in_flotilla) * DAYS_PER_SERVICE_MONTH
    }

    /// Whether a transfer to flotilla `to` would be approved now (twoteam/
    /// behaviour_spec_two_team.md 4.11 (A)), in the spec's order: the war-end cut first; the
    /// flotilla must be on the list (active four weeks ahead); a captain with the top rank
    /// (saved, imported or reached by renown) or the Swords passes the rest; else a patrol
    /// must be finished, and he must have served his time ([`CareerData::served`]). No
    /// renown test, no boat test.
    pub fn check_transfer(&self, career: &Career, to: usize) -> Result<(), TransferRefusal> {
        if career.ended.is_some() || career.orders.is_none() {
            return Err(TransferRefusal::NoCareer);
        }
        let ahead = career
            .date
            .plus_minutes((TRANSFER_WAR_END_LEAD_DAYS * MINUTES_PER_DAY) as f64);
        let (y, m, d, ..) = ahead.ymd_hm();
        if (y, m, d) > TRANSFER_WAR_END {
            return Err(TransferRefusal::WarOver);
        }
        if !self.transfer_targets(career).contains(&to) {
            return Err(TransferRefusal::NotPossible);
        }
        if career.may_always_transfer() {
            return Ok(());
        }
        if career.patrols.is_empty() {
            return Err(TransferRefusal::NoPatrol);
        }
        if !self.served(career) {
            return Err(TransferRefusal::TooSoon {
                patrols: self.rules.patrols_in_flotilla,
                months: self.rules.months_in_flotilla,
            });
        }
        Ok(())
    }

    /// Asks for a transfer to flotilla `to`; approved, the calendar moves on by `[TIME]
    /// TransferFlotilla` days (the next departure with it) and the career moves there: its
    /// base, supply and the next orders from the new flotilla (twoteam/
    /// behaviour_spec_two_team.md 4.11 (A)).
    pub fn request_transfer(&self, career: &mut Career, to: usize) -> Result<(), TransferRefusal> {
        self.check_transfer(career, to)?;
        let shift = self.rules.transfer_flotilla.max(0.0) * MINUTES_PER_DAY as f64;
        career.date = career.date.plus_minutes(shift);
        career.planned = career.planned.plus_minutes(shift);
        self.move_to(career, to);
        Ok(())
    }

    /// Moves the career to flotilla `to` (approved transfer or a disbanded flotilla, the
    /// latter at once whatever the service); the service counts restart.
    pub fn move_to(&self, career: &mut Career, to: usize) {
        let Some(f) = self.flotillas.get(to) else {
            return;
        };
        career.flotilla = to;
        career.flotilla_string = f.string;
        career.flotilla_since = career.date;
        if let Some(e) = f.entry_at(year_month_of(career.date)) {
            career.supply = e.torpedoes.clone();
        }
        career.log(LogEvent::Transferred { flotilla: f.string });
        let number = career.patrols.len() as u32 + 1;
        if let Some(o) = self.orders_for(career, number, career.date) {
            career.orders = Some(o);
        }
    }

    /// The orders of patrol `number` leaving at `start` for the career's flotilla and boat.
    pub fn orders_for(
        &self,
        career: &Career,
        number: u32,
        start: CampaignTime,
    ) -> Option<crate::career::PatrolOrders> {
        self.orders(career.flotilla, number, start, career.boat, career.seed)
    }

    /// When the career's flotilla is disbanded at its date, the flotilla it goes to: the
    /// first active one that sails its boat type, else the first active one (*ours*).
    pub fn disbanded_to(&self, career: &Career) -> Option<usize> {
        let ym = year_month_of(career.date);
        let own = self.flotillas.get(career.flotilla)?;
        if active(own, ym) {
            return None;
        }
        let candidates: Vec<&Flotilla> = self
            .flotillas
            .flotillas
            .iter()
            .filter(|f| f.index != career.flotilla && active(f, ym))
            .collect();
        candidates
            .iter()
            .find(|f| f.entry_at(ym).is_some_and(|e| e.boat.0 == career.boat.0))
            .or_else(|| candidates.first())
            .map(|f| f.index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::PatrolTracker;
    use crate::career::tests::data;
    use crate::radio::RadioSchedule;

    /// The fixture with a second flotilla like the first.
    fn two_flotillas() -> crate::career::CareerData {
        let mut d = data();
        let mut f = d.flotillas.flotillas[0].clone();
        f.index = 1;
        f.string += 1;
        d.flotillas.flotillas.push(f);
        d
    }

    /// A career of `d` that has finished one patrol (so only the other tests can refuse).
    fn with_a_patrol(d: &crate::career::CareerData) -> Career {
        let mut c = d.new_career("K", 0, 0, Vec::new(), 1).unwrap();
        let o = c.orders.clone().unwrap();
        let t = PatrolTracker::new(o.clone(), RadioSchedule::default());
        d.finish_patrol(&mut c, &t, o.start.plus_minutes(3000.0), 1.0, false);
        c
    }

    #[test]
    fn transfers_ask_for_no_renown_and_no_boat_type_only_the_list() {
        let mut d = two_flotillas();
        d.rules.patrols_in_flotilla = 1;
        let c = with_a_patrol(&d);
        assert_eq!(d.transfer_targets(&c), vec![1]);
        assert_eq!(d.check_transfer(&c, 1), Ok(()));
        assert_eq!(d.check_transfer(&c, 0), Err(TransferRefusal::NotPossible));
        // No renown test (4.11): the new flotilla's entry starts a richer captain.
        let mut rich = d.clone();
        for e in &mut rich.flotillas.flotillas[1].entries {
            e.renown = c.renown + 1.0;
        }
        assert_eq!(rich.check_transfer(&c, 1), Ok(()));
        // No boat test: a flotilla without the captain's boat type still takes him.
        let mut other = d.clone();
        for e in &mut other.flotillas.flotillas[1].entries {
            e.boat.0 = 7;
        }
        assert_eq!(other.check_transfer(&c, 1), Ok(()));
        // Not on the list: not founded four weeks ahead.
        let mut later = d;
        for b in &mut later.flotillas.flotillas[1].bases {
            b.from += 1200;
            b.to += 1200;
        }
        assert_eq!(
            later.check_transfer(&c, 1),
            Err(TransferRefusal::NotPossible)
        );
        assert!(later.transfer_targets(&c).is_empty());
    }

    #[test]
    fn a_transfer_needs_a_patrol_and_stops_three_weeks_before_the_war_ends() {
        let mut d = two_flotillas();
        d.rules.patrols_in_flotilla = 0;
        d.rules.months_in_flotilla = 0;
        let c = d.new_career("K", 0, 0, Vec::new(), 1).unwrap();
        let no_patrol = Err(TransferRefusal::NoPatrol);
        assert_eq!(d.check_transfer(&c, 1), no_patrol);
        assert_eq!(TransferRefusal::NoPatrol.string(), 1776);
        // The war-end cut: 19 April 1945 is the first refused day, 18 April the last allowed.
        let mut late = with_a_patrol(&d);
        for (day, ok) in [(18, true), (19, false)] {
            late.date = CampaignTime::from_ymd_hm(1945, 4, day, 12, 0).unwrap();
            let want = if ok {
                Ok(())
            } else {
                Err(TransferRefusal::WarOver)
            };
            // The flotillas of the fixture end earlier: widen them to the cut.
            for f in &mut d.flotillas.flotillas {
                for b in &mut f.bases {
                    b.to = year_month_of(late.date) + 3;
                }
            }
            assert_eq!(d.check_transfer(&late, 1), want, "April {day}");
        }
        assert_eq!(TransferRefusal::WarOver.string(), 1949);
    }

    #[test]
    fn the_top_rank_and_the_swords_transfer_at_once_but_not_near_the_war_end() {
        let mut d = two_flotillas();
        d.rules.patrols_in_flotilla = 9;
        d.rules.months_in_flotilla = 99;
        let mut c = with_a_patrol(&d);
        assert!(matches!(
            d.check_transfer(&c, 1),
            Err(TransferRefusal::TooSoon { .. })
        ));
        c.rank = crate::career::TOP_RANK;
        assert_eq!(d.check_transfer(&c, 1), Ok(()));
        c.rank = 0;
        c.decorations.push(crate::awards::Decoration {
            index: crate::awards::SWORDS,
            at: c.date,
        });
        assert_eq!(d.check_transfer(&c, 1), Ok(()));
        c.decorations.clear();
        // The first patrol is still asked for only in the "other tests"; with none, the
        // top rank passes.
        let mut fresh = d.new_career("K", 0, 0, Vec::new(), 1).unwrap();
        fresh.rank = crate::career::TOP_RANK;
        assert_eq!(d.check_transfer(&fresh, 1), Ok(()));
    }

    /// The top rank reached by renown is the saved top rank: the waiting period is skipped.
    #[test]
    fn the_top_rank_reached_by_renown_transfers_at_once() {
        let mut d = two_flotillas();
        d.rules.patrols_in_flotilla = 9;
        d.rules.months_in_flotilla = 99;
        let mut c = with_a_patrol(&d);
        c.renown_earned = d.rules.rank_levels[3] + 1.0;
        c.renown = 0.0;
        c.test_rank(&d.rules);
        assert_eq!(c.rank, crate::career::TOP_RANK);
        assert!(c.may_always_transfer());
        assert_eq!(d.check_transfer(&c, 1), Ok(()));
    }

    #[test]
    fn a_transfer_moves_the_calendar_by_transfer_flotilla_days() {
        let mut d = two_flotillas();
        d.rules.patrols_in_flotilla = 1;
        d.rules.transfer_flotilla = 5.0;
        let mut c = with_a_patrol(&d);
        let before = (c.date, c.planned);
        assert_eq!(d.request_transfer(&mut c, 1), Ok(()));
        assert_eq!(c.date.minutes_since(before.0), 5 * 1440);
        assert_eq!(c.planned.minutes_since(before.1), 5 * 1440);
        assert_eq!(c.orders.as_ref().map(|o| o.start), Some(c.date));
    }

    #[test]
    fn transfers_wait_for_patrols_or_months() {
        let mut d = two_flotillas();
        d.rules.patrols_in_flotilla = 2;
        d.rules.months_in_flotilla = 2;
        let mut c = with_a_patrol(&d);
        let too_soon = Err(TransferRefusal::TooSoon {
            patrols: 2,
            months: 2,
        });
        assert_eq!(d.check_transfer(&c, 1), too_soon);
        assert_eq!(
            TransferRefusal::TooSoon {
                patrols: 2,
                months: 2
            }
            .string(),
            92
        );
        // Months: 2 x 31 days from the first patrol in the flotilla.
        let first = c.patrols[0].start;
        let mut waited = c.clone();
        waited.date = first.plus_minutes(61.0 * 1440.0);
        assert_eq!(d.check_transfer(&waited, 1), too_soon);
        waited.date = first.plus_minutes(62.0 * 1440.0);
        assert_eq!(d.check_transfer(&waited, 1), Ok(()));
        // Patrols: the second one is enough.
        let o = c.orders.clone().unwrap();
        let t = PatrolTracker::new(o.clone(), RadioSchedule::default());
        d.finish_patrol(&mut c, &t, o.start.plus_minutes(3000.0), 1.0, false);
        assert_eq!(d.request_transfer(&mut c, 1), Ok(()));
        assert_eq!(c.flotilla, 1);
        assert!(
            c.log
                .iter()
                .any(|e| matches!(e.event, LogEvent::Transferred { .. }))
        );
        // Both counts restart.
        assert_eq!(
            d.service(&c),
            Service {
                patrols: 0,
                days: 0
            }
        );
        assert_eq!(d.check_transfer(&c, 0), too_soon);
        // The further awards (badge, clasp, cross) are no Swords.
        assert!(!c.decorations.is_empty() && !c.may_always_transfer());
    }

    #[test]
    fn a_flotilla_file_ending_before_the_date_keeps_the_career_where_it_is() {
        // Both flotillas' last base period ends in September 1944 (the fixture's).
        let mut d = two_flotillas();
        d.rules.patrols_in_flotilla = 1;
        let mut c = with_a_patrol(&d);
        c.date = CampaignTime::from_ymd_hm(1945, 2, 1, 6, 0).unwrap();
        // No flotilla is active: nothing to transfer to (the page lists the current one
        // alone), a request is refused, and the career is not moved.
        assert!(d.transfer_targets(&c).is_empty());
        assert_eq!(d.check_transfer(&c, 1), Err(TransferRefusal::NotPossible));
        assert_eq!(d.disbanded_to(&c), None);
        // A patrol ending after the last period: the flotilla, its nearest base and a grid
        // still give the next orders.
        let o = d
            .orders_for(&c, 2, c.date)
            .expect("orders after the last period");
        let t = PatrolTracker::new(o.clone(), RadioSchedule::default());
        d.finish_patrol(&mut c, &t, o.start.plus_minutes(3000.0), 1.0, false);
        assert_eq!((c.flotilla, c.ended.is_none()), (0, true));
        let next = c.orders.as_ref().expect("next orders");
        assert_eq!(next.base_name, "Away");
        assert!(!next.grid.is_empty());
        assert!(d.transfer_targets(&c).is_empty());
    }

    #[test]
    fn boats_by_flotilla() {
        let d = data();
        let c = d.new_career("K", 0, 0, Vec::new(), 1).unwrap();
        let types = d.flotilla_types(&c);
        assert!(types.contains(&c.boat.0));
        assert!(d.flotilla_check(&c, Item::Boat((7, 0))).is_err());
        assert_eq!(TransferRefusal::NotPossible.string(), 92);
        assert_eq!(TransferRefusal::NoCareer.string(), 92);
        let soon = TransferRefusal::TooSoon {
            patrols: 3,
            months: 6,
        };
        assert_eq!(soon.string(), 92);
    }
}
