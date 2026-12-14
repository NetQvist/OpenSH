//! The office between patrols (`documentation/campaign/careers.md`, "The office"): what the
//! captain does in base on the career's data. The dockyard ([`CareerData::offers`],
//! [`CareerData::buy`]: `refit` plus the flotilla's boats), transfers between flotillas
//! ([`CareerData::request_transfer`], and the move when a flotilla is disbanded), and the
//! stay's end ([`CareerData::orders_for`]).
//!
//! The observer (2026-12-13): getting home, the orders and transfers come first; renown pays
//! for everything; boats are offered by date and flotilla, and a new boat restarts the fit.

use crate::career::{Career, CareerData, LogEvent, WAR_END};
use crate::flotilla::{Flotilla, year_month_of};
use crate::refit::{Item, Offer, Refusal};
use crate::time::{CampaignTime, MINUTES_PER_DAY};

/// Why a transfer request is refused (the observer, 2026-12-14: no random refusal; renown is
/// checked on its own, every other refusal is `Transfer not possible!`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferRefusal {
    /// The career is over or out of base (`Request denied`, 92).
    NoCareer,
    /// The war is over ([`WAR_END`]; `Transfer not possible!`, 721).
    WarOver,
    /// No such flotilla or the same one, or it cannot take the captain on the date: not
    /// founded yet or disbanded (no base on the date), or no boat of his type
    /// (`Transfer not possible!`, 721).
    NotPossible,
    /// Neither `[TIME] NbPatrolsInFlotilla` patrols nor `NbMonthsInFlotilla` months served
    /// in the present flotilla ([`CareerData::service`]; `Transfer not possible!`, 721: the
    /// string tables have no waiting-period string).
    TooSoon {
        /// Patrols needed.
        patrols: u32,
        /// Months needed.
        months: u32,
    },
    /// Less renown than the flotilla's entry on the date starts a captain with (its
    /// `PlayerStartRenown`; *ours*: the reading of that key as the flotilla's standing)
    /// (`Not enough renown!`, 48).
    NotEnoughRenown {
        /// Renown needed.
        need: u32,
    },
}

impl TransferRefusal {
    /// The data's menu string.
    pub fn string(&self) -> u32 {
        match self {
            TransferRefusal::NoCareer => 92,
            TransferRefusal::NotEnoughRenown { .. } => 48,
            _ => 721,
        }
    }
}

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

    /// The flotillas the captain may ask to join (every other flotilla of the data; one
    /// that cannot take him on the date answers `Transfer not possible!`).
    pub fn transfer_targets(&self, career: &Career) -> Vec<usize> {
        self.flotillas
            .flotillas
            .iter()
            .filter(|f| f.index != career.flotilla && !f.entries.is_empty())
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
        s.patrols >= self.rules.patrols_in_flotilla
            || s.days >= i64::from(self.rules.months_in_flotilla) * DAYS_PER_SERVICE_MONTH
    }

    /// Whether a transfer to flotilla `to` would be approved now (the observer, 2026-12-14):
    /// before the war's end; the flotilla is active on the date and sails the captain's boat
    /// type by then; he has served his time ([`CareerData::served`]); and he has its entry's
    /// `PlayerStartRenown` (*ours*). No random refusal.
    pub fn check_transfer(&self, career: &Career, to: usize) -> Result<(), TransferRefusal> {
        if career.ended.is_some() || career.orders.is_none() {
            return Err(TransferRefusal::NoCareer);
        }
        let (y, m, d, ..) = career.date.ymd_hm();
        if (y, m, d) > WAR_END {
            return Err(TransferRefusal::WarOver);
        }
        let ym = year_month_of(career.date);
        let Some(f) = self
            .flotillas
            .get(to)
            .filter(|f| f.index != career.flotilla && active(f, ym))
        else {
            return Err(TransferRefusal::NotPossible);
        };
        if !f
            .entries
            .iter()
            .any(|e| e.from <= ym && e.boat.0 == career.boat.0)
        {
            return Err(TransferRefusal::NotPossible);
        }
        if !self.served(career) {
            return Err(TransferRefusal::TooSoon {
                patrols: self.rules.patrols_in_flotilla,
                months: self.rules.months_in_flotilla,
            });
        }
        let need = f.entry_at(ym).map_or(0.0, |e| e.renown);
        if career.renown < need {
            return Err(TransferRefusal::NotEnoughRenown {
                need: need.max(0.0) as u32,
            });
        }
        Ok(())
    }

    /// Asks for a transfer to flotilla `to`; approved, the career moves there: its base,
    /// supply and the next orders from the new flotilla.
    pub fn request_transfer(&self, career: &mut Career, to: usize) -> Result<(), TransferRefusal> {
        self.check_transfer(career, to)?;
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

    #[test]
    fn transfers_are_refused_for_renown_or_a_flotilla_that_cannot_take_him() {
        let mut d = two_flotillas();
        d.rules.patrols_in_flotilla = 0;
        let c = d.new_career("K", 0, 0, Vec::new(), 1).unwrap();
        assert_eq!(d.transfer_targets(&c), vec![1]);
        assert_eq!(d.check_transfer(&c, 1), Ok(()));
        assert_eq!(d.check_transfer(&c, 0), Err(TransferRefusal::NotPossible));
        // Not enough renown for the flotilla's entry.
        let mut rich = d.clone();
        for e in &mut rich.flotillas.flotillas[1].entries {
            e.renown = c.renown + 1.0;
        }
        assert!(matches!(
            rich.check_transfer(&c, 1),
            Err(TransferRefusal::NotEnoughRenown { .. })
        ));
        // No boat of his type.
        let mut other = d.clone();
        for e in &mut other.flotillas.flotillas[1].entries {
            e.boat.0 = 7;
        }
        assert_eq!(
            other.check_transfer(&c, 1),
            Err(TransferRefusal::NotPossible)
        );
        // Not founded yet.
        let mut later = d.clone();
        for b in &mut later.flotillas.flotillas[1].bases {
            b.from += 1200;
            b.to += 1200;
        }
        assert_eq!(
            later.check_transfer(&c, 1),
            Err(TransferRefusal::NotPossible)
        );
    }

    #[test]
    fn transfers_wait_for_patrols_or_months() {
        let mut d = two_flotillas();
        d.rules.patrols_in_flotilla = 1;
        d.rules.months_in_flotilla = 2;
        let mut c = d.new_career("K", 0, 0, Vec::new(), 1).unwrap();
        let too_soon = Err(TransferRefusal::TooSoon {
            patrols: 1,
            months: 2,
        });
        assert_eq!(d.check_transfer(&c, 1), too_soon);
        // Months: 2 x 31 days from joining, with no patrol.
        let mut waited = c.clone();
        waited.date = c.flotilla_since.plus_minutes(61.0 * 1440.0);
        assert_eq!(d.check_transfer(&waited, 1), too_soon);
        waited.date = c.flotilla_since.plus_minutes(62.0 * 1440.0);
        assert_eq!(d.check_transfer(&waited, 1), Ok(()));
        // Patrols: one is enough.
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
    }

    #[test]
    fn boats_by_flotilla() {
        let d = data();
        let c = d.new_career("K", 0, 0, Vec::new(), 1).unwrap();
        let types = d.flotilla_types(&c);
        assert!(types.contains(&c.boat.0));
        assert!(d.flotilla_check(&c, Item::Boat((7, 0))).is_err());
        assert_eq!(TransferRefusal::NotPossible.string(), 721);
        assert_eq!(TransferRefusal::NotEnoughRenown { need: 1 }.string(), 48);
        assert_eq!(TransferRefusal::NoCareer.string(), 92);
        assert_eq!(TransferRefusal::WarOver.string(), 721);
        let soon = TransferRefusal::TooSoon {
            patrols: 3,
            months: 6,
        };
        assert_eq!(soon.string(), 721);
    }
}
