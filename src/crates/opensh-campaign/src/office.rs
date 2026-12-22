//! The office between patrols (`documentation/campaign/careers/awards-and-office.md`, "The office"): what the
//! captain does in base on the career's data. The dockyard ([`CareerData::offers`],
//! [`CareerData::buy`]: `refit` plus the flotilla's boats), transfers between flotillas
//! ([`CareerData::request_transfer`], and the move when a flotilla is disbanded), and the
//! stay's end ([`CareerData::orders_for`]).
//!
//! The observer (2026-12-13): getting home, the orders and transfers come first; renown pays
//! for everything; boats are offered by date and flotilla, and a new boat restarts the fit.

use crate::career::{Career, CareerData, LogEvent, class_of};
use crate::flotilla::{Flotilla, year_month_of};
use crate::refit::{Item, Offer, Refusal, StockKey, TorpedoStock};
use crate::rng::{Purpose, Roll};
use crate::time::{CampaignTime, MINUTES_PER_DAY};

/// Why a transfer request is refused (never for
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
    /// the original uses `Transfer not possible!` (721) nowhere. A flotilla without the captain's
    /// boat type is on the list and is refused only by the waiting rules.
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
/// [`TRANSFER_WAR_END`] (the data has no key).
pub const TRANSFER_WAR_END_LEAD_DAYS: i64 = 21;
/// The date the transfer's war-end cut counts to: 9 May 1945.
pub const TRANSFER_WAR_END: (i32, u32, u32) = (1945, 5, 9);
/// Only flotillas active this many days ahead are offered
/// (`documentation/campaign/careers/awards-and-office.md`; four weeks).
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
    /// gets her own name ([`CareerData::new_hull`]) and, of another type, the recruits of that
    /// type. When the days in the yard move the departure into another month, or the boat is of
    /// another type, the orders, the base and the flotilla follow
    /// ([`CareerData::follow_date`]).
    pub fn buy(&self, career: &mut Career, item: Item) -> Result<f64, Refusal> {
        self.flotilla_check(career, item)?;
        let old_type = career.boat.0;
        let month = year_month_of(career.date);
        let price = self
            .catalogue
            .buy(career, &self.rules, Some(&self.basic), item)?;
        if let Item::Boat(b) = item {
            if let Some(name) = self.new_hull(career) {
                career.hull = name;
            }
            // The crew moves with the captain; places of another boat type are cleared.
            if b.0 != old_type {
                for m in &mut career.barracks.men {
                    m.compartment = 6;
                }
                career.barracks.refresh_recruits(
                    &self.rosters,
                    &self.crew,
                    b.0,
                    career.seed ^ 0xB0A7,
                );
            }
            if career.barracks.men.is_empty() {
                if let Some(t) = self.rules.boats.get(b.0) {
                    career.crew = t.crew_max;
                }
            } else {
                career.sync_crew_count();
            }
        }
        if career.boat.0 != old_type || year_month_of(career.date) != month {
            self.follow_date(career);
        }
        Ok(price)
    }

    /// The name of the boat the captain has just bought: one of the boats of her class in
    /// service on his date (*data*: `boat_classes`' `Name`, `DOC`, `DOD`), another than his
    /// last boat's, drawn with the career's seed; `None` when there is none (he then keeps the
    /// name; *reference*).
    fn new_hull(&self, career: &Career) -> Option<String> {
        let class = class_of(&career.boat_name);
        let (y, m, d, ..) = career.date.ymd_hm();
        let date = u32::try_from(y).ok()? * 10_000 + m * 100 + d;
        let names: Vec<&str> = self
            .boat_classes
            .iter()
            .filter(|c| c.class_name.eq_ignore_ascii_case(&class))
            .flat_map(|c| c.hulls_on(date))
            .map(|h| h.name.trim())
            .filter(|n| !n.is_empty() && *n != career.hull)
            .collect();
        let ids = [
            career.patrols.len() as u64,
            career.boat.0 as u64,
            career.boat.1 as u64,
        ];
        let roll = Roll::new(career.seed, Purpose::Hull, &ids);
        let i = roll.u64(0) as usize % names.len().max(1);
        names.get(i).map(ToString::to_string)
    }

    /// The next patrol's orders for the career's date after it moved: grid and base of the
    /// month she now leaves in, from another flotilla when the captain's own is disbanded by
    /// then (string 57), and that month's torpedoes on sale.
    fn follow_date(&self, career: &mut Career) {
        let number = career.patrols.len() as u32 + 1;
        if let Some(o) = self.orders_for(career, number, career.date) {
            career.orders = Some(o);
        }
        if let Some(to) = self.disbanded_to(career) {
            self.move_to(career, to);
        }
        self.restock(career);
    }

    /// Draws the torpedoes the flotilla has for sale ([`Career::stock`]) unless they are
    /// already drawn for this stay, flotilla and month (*reference*: when; the supply row is
    /// the year block's, `Flotilla::block_at`).
    pub fn restock(&self, career: &mut Career) {
        let Some(f) = self.flotillas.get(career.flotilla) else {
            return;
        };
        let key = StockKey {
            patrols: career.patrols.len() as u32,
            flotilla: career.flotilla,
            month: year_month_of(career.date),
        };
        if career.stock.drawn == Some(key) {
            return;
        }
        let supply = f
            .entries
            .get(f.block_at(career.date))
            .map_or(&[][..], |e| &e.torpedoes);
        career.stock = TorpedoStock::draw(key, supply, career.seed);
    }

    /// The flotillas the captain may ask to join: every other flotilla active four weeks
    /// ahead ([`TRANSFER_LIST_AHEAD_DAYS`]; `documentation/campaign/careers/awards-and-office.md`).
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

    /// Whether a transfer to flotilla `to` would be approved now
    /// (`documentation/campaign/careers/awards-and-office.md`), in this order: the war-end
    /// cut first; the flotilla must be on the list (active four weeks ahead); a captain with the
    /// top rank (saved, imported or reached by renown) or the Swords passes the rest; else a patrol
    /// must be finished, and he must have served his time ([`CareerData::served`]). No renown test,
    /// no boat test.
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
    /// base, supply and the next orders from the new flotilla
    /// (`documentation/campaign/careers/awards-and-office.md`).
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
        career.log(LogEvent::Transferred { flotilla: f.string });
        let number = career.patrols.len() as u32 + 1;
        if let Some(o) = self.orders_for(career, number, career.date) {
            career.orders = Some(o);
        }
        self.restock(career);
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
mod tests;
