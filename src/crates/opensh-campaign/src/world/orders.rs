//! Generated objectives: headquarters' order to intercept a reported convoy or task force,
//! and the pack gathering on it (the owner, 2026-12-13: "radio orders can add tasks
//! mid-patrol, e.g. intercept a reported convoy"; "AI boats sometimes join an attack").
//!
//! The data has no generated-objective records (the layers carry no objectives,
//! `notes/formats/mis/README.md`); the texts are the data's headquarters lines (the packs'
//! 4863..4889, `super::text_ids`), the rules are ours (`open-values.md`):
//! - an order is given for a reported convoy or task force within [`INTERCEPT_RANGE_M`] of
//!   the boat when no other order is open; it stands as long as the reported contact does:
//!   the data's `Decay Time For Important Radio Contacts` (`Contacts.cfg`, *data*: stock
//!   48 h, OAE and GWX 8 h; [`RadioContacts`]), counted again from each new report of the
//!   same group (our reading: an order on a contact headquarters no longer holds lapses);
//! - it is carried out when the boat comes within the data's long contact range of the
//!   group (`Contacts.cfg` `[ContactRange] Long`: stock 20 km, OAE and GWX 16 km), and
//!   fails when it runs out or the group is gone;
//! - the friendly boats within [`JOIN_RANGE_M`] of the contact join (the pack); each is
//!   there after its distance at [`PACK_SPEED_KN`]; once all are there headquarters says
//!   the pack has assembled. With no friendly boat near, headquarters says to attack alone.

use opensh_core::coords::{GeoPos, WorldPos};

use crate::rng::{Purpose, Roll};
use crate::time::CampaignTime;

use super::reports::{ContactKind, ContactReport, FriendlyBoat, RadioContacts};
use super::{WorldTexts, text_ids};

/// Reported groups within this distance of the boat get an intercept order (map metres).
/// *Guess*: about a day at a Type VII's surface speed.
pub const INTERCEPT_RANGE_M: f64 = 500_000.0;
/// Friendly boats within this distance of a contact join the pack (map metres). *Guess*.
pub const JOIN_RANGE_M: f64 = 400_000.0;
/// Speed of the pack's boats closing on the contact (knots). *Guess*: a Type VII's
/// cruising speed surfaced.
pub const PACK_SPEED_KN: f64 = 12.0;
const KNOT_M_PER_MIN: f64 = opensh_core::units::NAUTICAL_MILE / 60.0;

/// A boat of the pack on its way.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PackBoat {
    /// Unit name.
    pub name: String,
    /// When it is at the contact.
    pub arrives: CampaignTime,
}

/// The pack gathering on an order's contact.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pack {
    /// The boats coming.
    pub boats: Vec<PackBoat>,
    /// Headquarters said the pack has assembled.
    pub assembled: bool,
}

/// An order to intercept a reported group.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InterceptOrder {
    /// The group ([`super::pack_key`]).
    pub group: u64,
    /// When it was given.
    pub issued: CampaignTime,
    /// When it lapses.
    pub expires: CampaignTime,
    /// What was reported.
    pub kind: ContactKind,
    /// The grid square of the report.
    pub grid: String,
    /// The group's last known position (map metres, `WorldPos`'s vector).
    pub last_known: glam::DVec3,
    /// Carried out at.
    pub done: Option<CampaignTime>,
    /// Lapsed or the group is gone.
    pub failed: bool,
    /// The pack.
    pub pack: Pack,
}

impl InterceptOrder {
    /// The objective line.
    pub fn objective(&self) -> String {
        let what = match self.kind {
            ContactKind::Convoy => "convoy",
            ContactKind::TaskForce => "task force",
            ContactKind::Ships => "ships",
        };
        format!("Intercept the {what} reported in grid {}", self.grid)
    }

    /// Still open.
    pub fn open(&self) -> bool {
        self.done.is_none() && !self.failed
    }
}

/// What happened to the orders.
#[derive(Debug, Clone, PartialEq)]
pub enum OrderEvent {
    /// A new order (the radio line).
    Issued(String),
    /// Headquarters' line about the pack (joining, assembled, alone).
    Pack(String),
    /// The order was carried out (the objective line).
    Done(String),
    /// The order lapsed (the objective line).
    Failed(String),
}

/// The generated orders of a patrol.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WorldOrders {
    /// The campaign seed.
    pub seed: u64,
    /// Every order given, oldest first.
    pub orders: Vec<InterceptOrder>,
    /// The data's radio contact settings (not saved: read with the data).
    pub contacts: RadioContacts,
}

/// One of the data's lines in `ids`, rolled; `fallback` without them.
pub(crate) fn line(
    texts: &WorldTexts,
    ids: std::ops::RangeInclusive<u32>,
    seed: u64,
    n: u64,
    fallback: &str,
) -> String {
    let have: Vec<u32> = ids.filter(|&i| texts.has(i)).collect();
    if have.is_empty() {
        return fallback.to_string();
    }
    let k = Roll::new(seed, Purpose::Line, &[n]).u64(0) % have.len() as u64;
    texts.get(have[k as usize]).unwrap_or_default()
}

impl WorldOrders {
    /// Orders with the campaign seed.
    pub fn new(seed: u64) -> Self {
        WorldOrders {
            seed,
            orders: Vec::new(),
            contacts: RadioContacts::default(),
        }
    }

    /// The open order, if any.
    pub fn open(&self) -> Option<&InterceptOrder> {
        self.orders.iter().find(|o| o.open())
    }

    /// Objective lines and whether each is done (every order given).
    pub fn objectives(&self) -> Vec<(String, bool)> {
        self.orders
            .iter()
            .map(|o| (o.objective(), o.done.is_some()))
            .collect()
    }

    /// A report came in: gives an order for it when it is a convoy or task force within
    /// reach and no order is open, and gathers the pack from `friends`.
    pub fn on_report(
        &mut self,
        report: &ContactReport,
        boat: GeoPos,
        friends: &[FriendlyBoat],
        texts: &WorldTexts,
    ) -> Vec<OrderEvent> {
        let decay = self.contacts.important_decay_min;
        if let Some(o) = self
            .orders
            .iter_mut()
            .find(|o| o.open() && o.group == report.group)
        {
            // A new report of the ordered group: the contact stands again.
            o.expires = o.expires.max(report.at.plus_minutes(decay));
            o.last_known = report.position.0;
            o.grid = report.grid.clone();
            return Vec::new();
        }
        if self.open().is_some()
            || report.kind == ContactKind::Ships
            || WorldPos::from_geo(boat).horizontal_distance(report.position) > INTERCEPT_RANGE_M
        {
            return Vec::new();
        }
        let t = report.at;
        let n = self.orders.len() as u64;
        let mut boats: Vec<PackBoat> = friends
            .iter()
            .filter_map(|f| {
                let d = f.position.horizontal_distance(report.position);
                (d <= JOIN_RANGE_M).then(|| PackBoat {
                    name: f.name.clone(),
                    arrives: t.plus_minutes(d / (PACK_SPEED_KN * KNOT_M_PER_MIN)),
                })
            })
            .collect();
        boats.sort_by_key(|b| b.arrives);
        let order = InterceptOrder {
            group: report.group,
            issued: t,
            expires: t.plus_minutes(decay),
            kind: report.kind,
            grid: report.grid.clone(),
            last_known: report.position.0,
            done: None,
            failed: false,
            pack: Pack {
                boats,
                assembled: false,
            },
        };
        let mut out = vec![OrderEvent::Issued(format!(
            "BdU: {}. Operate against it.",
            order.objective()
        ))];
        out.push(OrderEvent::Pack(if order.pack.boats.is_empty() {
            line(
                texts,
                text_ids::ATTACK_ALONE,
                self.seed,
                n * 4,
                "Attack on your own. Good luck.",
            )
        } else {
            let names: Vec<&str> = order.pack.boats.iter().map(|b| b.name.as_str()).collect();
            format!(
                "{} ({})",
                line(
                    texts,
                    text_ids::FIRST_REPORT,
                    self.seed,
                    n * 4 + 1,
                    "Other boats are on the way."
                ),
                names.join(", ")
            )
        }));
        self.orders.push(order);
        out
    }

    /// Advances the open order at `t`: `boat` is the player's position, `group_at` the
    /// reported group's position now (`None`: gone).
    pub fn update(
        &mut self,
        t: CampaignTime,
        boat: WorldPos,
        group_at: impl Fn(u64) -> Option<WorldPos>,
        texts: &WorldTexts,
    ) -> Vec<OrderEvent> {
        let seed = self.seed;
        let n = self.orders.len() as u64;
        let done_m = self.contacts.long_range_m;
        let Some(order) = self.orders.iter_mut().find(|o| o.open()) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let at = group_at(order.group);
        if let Some(p) = at {
            order.last_known = p.0;
        }
        if !order.pack.assembled
            && !order.pack.boats.is_empty()
            && order.pack.boats.iter().all(|b| b.arrives <= t)
        {
            order.pack.assembled = true;
            out.push(OrderEvent::Pack(line(
                texts,
                text_ids::PACK_ASSEMBLED,
                seed,
                n * 4 + 2,
                "Pack has assembled. Expect joint attack tonight. Radio silence from now on.",
            )));
        }
        if at.is_some_and(|p| p.horizontal_distance(boat) <= done_m) {
            order.done = Some(t);
            out.push(OrderEvent::Done(order.objective()));
        } else if at.is_none() || t >= order.expires {
            order.failed = true;
            out.push(OrderEvent::Failed(order.objective()));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(at: CampaignTime, east_km: f64, kind: ContactKind) -> ContactReport {
        ContactReport {
            group: 42,
            at,
            position: WorldPos::from_geo(GeoPos::new(0.0, 50.0, 0.0)).offset(glam::DVec3::new(
                east_km * 1000.0,
                0.0,
                0.0,
            )),
            grid: "AN 1234".into(),
            course_deg: 90.0,
            speed_kn: 8.0,
            kind,
            ships: 12,
            reporter: super::super::Reporter::Headquarters,
        }
    }

    #[test]
    fn an_order_is_given_carried_out_and_the_pack_assembles() {
        let t0 = CampaignTime::from_codes(19410601, 1200).unwrap();
        let boat = GeoPos::new(0.0, 50.0, 0.0);
        let r = report(t0, 100.0, ContactKind::Convoy);
        let friend = FriendlyBoat {
            group: 7,
            name: "U-99".into(),
            class: "SSTypeVIIC".into(),
            position: r.position.offset(glam::DVec3::new(0.0, 0.0, 44_448.0)),
        };
        let texts = WorldTexts::default();
        let mut o = WorldOrders::new(1);
        let ev = o.on_report(&r, boat, std::slice::from_ref(&friend), &texts);
        assert!(matches!(&ev[0], OrderEvent::Issued(s) if s.contains("convoy")));
        assert!(matches!(&ev[1], OrderEvent::Pack(s) if s.contains("U-99")));
        assert_eq!(
            o.objectives(),
            vec![(
                "Intercept the convoy reported in grid AN 1234".into(),
                false
            )]
        );
        // A second report while the order is open gives no new one.
        assert!(o.on_report(&r, boat, &[], &texts).is_empty());
        // 24 nautical miles at 12 kn: there after 2 hours.
        let p = r.position;
        let far = WorldPos::from_geo(boat);
        assert!(
            o.update(t0.plus_minutes(60.0), far, |_| Some(p), &texts)
                .is_empty()
        );
        let ev = o.update(t0.plus_minutes(121.0), far, |_| Some(p), &texts);
        assert!(matches!(&ev[0], OrderEvent::Pack(_)), "{ev:?}");
        let ev = o.update(t0.plus_minutes(180.0), p, |_| Some(p), &texts);
        assert!(matches!(&ev[0], OrderEvent::Done(_)));
        assert!(o.open().is_none() && o.objectives()[0].1);
    }

    #[test]
    fn far_or_small_contacts_get_no_order_and_orders_lapse() {
        let t0 = CampaignTime::from_codes(19410601, 1200).unwrap();
        let boat = GeoPos::new(0.0, 50.0, 0.0);
        let texts = WorldTexts::default();
        let mut o = WorldOrders::new(1);
        assert!(
            o.on_report(&report(t0, 900.0, ContactKind::Convoy), boat, &[], &texts)
                .is_empty()
        );
        assert!(
            o.on_report(&report(t0, 10.0, ContactKind::Ships), boat, &[], &texts)
                .is_empty()
        );
        let ev = o.on_report(
            &report(t0, 100.0, ContactKind::TaskForce),
            boat,
            &[],
            &texts,
        );
        assert!(matches!(&ev[1], OrderEvent::Pack(s) if s.contains("own")));
        // It stands as long as the contact: stock's 48 h, again from a new report of it.
        assert_eq!(o.orders[0].expires, t0.plus_minutes(2880.0));
        let again = report(t0.plus_minutes(60.0), 120.0, ContactKind::TaskForce);
        assert!(o.on_report(&again, boat, &[], &texts).is_empty());
        assert_eq!(o.orders[0].expires, t0.plus_minutes(2940.0));
        assert_eq!(o.orders.len(), 1);
        let far = WorldPos::from_geo(boat);
        let p = far.offset(glam::DVec3::new(300_000.0, 0.0, 0.0));
        let ev = o.update(t0.plus_minutes(49.0 * 60.0), far, |_| Some(p), &texts);
        assert!(matches!(&ev[0], OrderEvent::Failed(_)));
        assert!(o.open().is_none() && !o.objectives()[0].1);
    }
}
