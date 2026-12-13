//! The office between patrols (`documentation/campaign/careers.md`, "The office"): what the
//! captain does in base on the career's data. The dockyard ([`CareerData::offers`],
//! [`CareerData::buy`]: `refit` plus the flotilla's boats), transfers between flotillas
//! ([`CareerData::request_transfer`], and the move when a flotilla is disbanded), and the
//! stay's end ([`CareerData::orders_for`]).
//!
//! The owner (2026-12-13): getting home, the orders and transfers come first; renown pays
//! for everything; boats are offered by date and flotilla, and a new boat restarts the fit.

use crate::career::{Career, CareerData, LogEvent};
use crate::flotilla::{Flotilla, year_month_of};
use crate::refit::{Item, Offer, Refusal};
use crate::time::CampaignTime;

/// Why a transfer request is refused (`Request denied`, string 92; `Request approved` 93).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferRefusal {
    /// The career is over or out of base.
    NoCareer,
    /// No such flotilla, the same one, or it has no base on the date.
    NoFlotilla,
    /// Too few patrols in the present flotilla (`[TIME] NbPatrolsInFlotilla`).
    TooFewPatrols {
        /// Patrols needed.
        need: u32,
    },
    /// Too short a time in the present flotilla (`[TIME] NbMonthsInFlotilla`).
    TooSoon {
        /// Months needed.
        need: u32,
    },
}

impl TransferRefusal {
    /// The data's menu string (`Request denied`).
    pub fn string(&self) -> u32 {
        92
    }
}

/// A flotilla is active in a month when one of its bases covers it (a flotilla whose bases
/// all ended is disbanded: `Flotilla is disbanded. You are transferred to %s.`, string 57).
pub fn active(f: &Flotilla, ym: i32) -> bool {
    f.bases.iter().any(|b| b.from <= ym && ym <= b.to) && !f.entries.is_empty()
}

impl CareerData {
    /// The boat types the career's flotilla sails up to the career's date (and the boat in
    /// use): the types of its dated entries that have started (*ours*: the owner's "boats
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

    /// The flotillas the captain may ask to join on the career's date (active, not his own).
    pub fn transfer_targets(&self, career: &Career) -> Vec<usize> {
        let ym = year_month_of(career.date);
        self.flotillas
            .flotillas
            .iter()
            .filter(|f| f.index != career.flotilla && active(f, ym))
            .map(|f| f.index)
            .collect()
    }

    /// Whether a transfer to flotilla `to` would be approved now: the captain must have
    /// served `[TIME] NbPatrolsInFlotilla` patrols and `NbMonthsInFlotilla` months in his
    /// flotilla (*ours*: the reading of those keys; the manual: approved only for a valuable
    /// commander).
    pub fn check_transfer(&self, career: &Career, to: usize) -> Result<(), TransferRefusal> {
        if career.ended.is_some() || career.orders.is_none() {
            return Err(TransferRefusal::NoCareer);
        }
        if !self.transfer_targets(career).contains(&to) {
            return Err(TransferRefusal::NoFlotilla);
        }
        let patrols = career
            .patrols
            .iter()
            .filter(|p| p.start >= career.flotilla_since)
            .count() as u32;
        if patrols < self.rules.patrols_in_flotilla {
            return Err(TransferRefusal::TooFewPatrols {
                need: self.rules.patrols_in_flotilla,
            });
        }
        let months = (year_month_of(career.date) - year_month_of(career.flotilla_since)).max(0);
        if (months as u32) < self.rules.months_in_flotilla {
            return Err(TransferRefusal::TooSoon {
                need: self.rules.months_in_flotilla,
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

    /// Moves the career to flotilla `to` (approved transfer or a disbanded flotilla).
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

    #[test]
    fn transfers_need_service_in_the_flotilla() {
        let mut d = data();
        d.rules.patrols_in_flotilla = 1;
        d.rules.months_in_flotilla = 0;
        let mut c = d.new_career("K", 0, 0, Vec::new(), 1).unwrap();
        let targets = d.transfer_targets(&c);
        let Some(&to) = targets.first() else {
            // The fixture's other flotilla is not active in 1939: nothing to ask for.
            assert_eq!(d.check_transfer(&c, 1), Err(TransferRefusal::NoFlotilla));
            return;
        };
        assert_eq!(
            d.check_transfer(&c, to),
            Err(TransferRefusal::TooFewPatrols { need: 1 })
        );
        let o = c.orders.clone().unwrap();
        let t = PatrolTracker::new(o.clone(), RadioSchedule::default());
        d.finish_patrol(&mut c, &t, o.start.plus_minutes(3000.0), 1.0, false);
        assert_eq!(d.request_transfer(&mut c, to), Ok(()));
        assert_eq!(c.flotilla, to);
        assert!(
            c.log
                .iter()
                .any(|e| matches!(e.event, LogEvent::Transferred { .. }))
        );
    }

    #[test]
    fn boats_by_flotilla() {
        let d = data();
        let c = d.new_career("K", 0, 0, Vec::new(), 1).unwrap();
        let types = d.flotilla_types(&c);
        assert!(types.contains(&c.boat.0));
        assert!(d.flotilla_check(&c, Item::Boat((7, 0))).is_err());
        assert_eq!(TransferRefusal::NoFlotilla.string(), 92);
    }
}
