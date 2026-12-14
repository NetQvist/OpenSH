//! Generated objectives: headquarters' order to intercept a reported convoy or task force,
//! and the pack gathering on it (the observer, 2026-12-13: "radio orders can add tasks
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
//!   there after its distance at [`PACK_SPEED_KN`]; once all are there headquarters waits
//!   for dark and no fog at the contact, then says the pack has assembled and the attack
//!   is on. With no friendly boat near, headquarters says to attack alone; before 1940
//!   there are no pack boats. The dark-and-no-fog wait and the 1939 rule are the packs'
//!   wolfpack rules (mod-pack documentation, clean-room rewrite, `oae/hsie-patch-v16b1`,
//!   `gwx/kc-manual`: "no wolfpack boats in 1939", "BdU waits for good attack conditions
//!   (dark and no fog) and orders the attack"; [`FIRST_PACK_YEAR`], [`ATTACK_FOG_LEVEL`]).
//!
//! Stock has neither (the observer, 2026-12-14: no intercept orders, no wolfpack gathering,
//! assembly or attack messages): the game switches them by the profile's
//! `[CAMPAIGN WORLD]` `InterceptOrders` / `Wolfpacks` ([`WorldOrders::intercept`],
//! [`WorldOrders::packs`]; `super::WorldRules`).

use opensh_core::coords::{GeoPos, WorldPos};

use crate::rng::{Purpose, Roll};
use crate::time::CampaignTime;

use super::reports::{ContactKind, ContactReport, FriendlyBoat, RadioContacts};
use super::{WorldTexts, fill, text_ids};

/// Reported groups within this distance of the boat get an intercept order (map metres).
/// *Guess*: about a day at a Type VII's surface speed.
pub const INTERCEPT_RANGE_M: f64 = 500_000.0;
/// Friendly boats within this distance of a contact join the pack (map metres). *Guess*.
pub const JOIN_RANGE_M: f64 = 400_000.0;
/// Speed of the pack's boats closing on the contact (knots). *Guess*: a Type VII's
/// cruising speed surfaced.
pub const PACK_SPEED_KN: f64 = 12.0;
const KNOT_M_PER_MIN: f64 = opensh_core::units::NAUTICAL_MILE / 60.0;
/// The first year with pack boats (mod-pack documentation: none in 1939).
pub const FIRST_PACK_YEAR: i32 = 1940;
/// The pack's attack is ordered only below this mission fog level at the boat (0 none,
/// 1 light, 2 medium, 3 heavy; mod-pack documentation: "no fog").
pub const ATTACK_FOG_LEVEL: i64 = 1;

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
    /// The objective line (OpenSH's own, [`text_ids::OWN_INTERCEPT`]).
    pub fn objective(&self, texts: &WorldTexts) -> String {
        let k = match self.kind {
            ContactKind::Convoy => 0,
            ContactKind::TaskForce => 1,
            ContactKind::Ships => 2,
        };
        fill(
            &texts.text(text_ids::OWN_INTERCEPT + k),
            std::slice::from_ref(&self.grid),
        )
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
    /// Headquarters gives intercept orders (not saved: the profile's; false in stock).
    pub intercept: bool,
    /// A pack gathers on an order's contact, with headquarters' pack lines (not saved: the
    /// profile's; false in stock). Without it an order comes alone.
    pub packs: bool,
}

/// One of the data's lines in `ids`, rolled; empty if the set has none (no line then).
pub(crate) fn line(
    texts: &WorldTexts,
    ids: std::ops::RangeInclusive<u32>,
    seed: u64,
    n: u64,
) -> String {
    let have: Vec<u32> = ids.filter(|&i| texts.has(i)).collect();
    if have.is_empty() {
        return String::new();
    }
    let k = Roll::new(seed, Purpose::Line, &[n]).u64(0) % have.len() as u64;
    texts.get(have[k as usize]).unwrap_or_default()
}

impl WorldOrders {
    /// Orders with the campaign seed, intercept orders and packs on (the game sets the
    /// profile's switches).
    pub fn new(seed: u64) -> Self {
        WorldOrders {
            seed,
            orders: Vec::new(),
            contacts: RadioContacts::default(),
            intercept: true,
            packs: true,
        }
    }

    /// The open order, if any.
    pub fn open(&self) -> Option<&InterceptOrder> {
        self.orders.iter().find(|o| o.open())
    }

    /// Objective lines and whether each is done (every order given).
    pub fn objectives(&self, texts: &WorldTexts) -> Vec<(String, bool)> {
        self.orders
            .iter()
            .map(|o| (o.objective(texts), o.done.is_some()))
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
        if !self.intercept
            || self.open().is_some()
            || report.kind == ContactKind::Ships
            || WorldPos::from_geo(boat).horizontal_distance(report.position) > INTERCEPT_RANGE_M
        {
            return Vec::new();
        }
        let t = report.at;
        let n = self.orders.len() as u64;
        let packs = self.packs && t.ymd_hm().0 >= FIRST_PACK_YEAR;
        let mut boats: Vec<PackBoat> = friends
            .iter()
            .filter(|_| packs)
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
            "BdU: {}",
            fill(
                &texts.text(text_ids::OWN_OPERATE),
                &[order.objective(texts)]
            )
        ))];
        if !self.packs {
            self.orders.push(order);
            return out;
        }
        let pack = if order.pack.boats.is_empty() {
            line(texts, text_ids::ATTACK_ALONE, self.seed, n * 4)
        } else {
            let names: Vec<&str> = order.pack.boats.iter().map(|b| b.name.as_str()).collect();
            let head = line(texts, text_ids::FIRST_REPORT, self.seed, n * 4 + 1);
            if head.is_empty() {
                head
            } else {
                format!("{head} ({})", names.join(", "))
            }
        };
        if !pack.is_empty() {
            out.push(OrderEvent::Pack(pack));
        }
        self.orders.push(order);
        out
    }

    /// Advances the open order at `t`: `boat` is the player's position, `group_at` the
    /// reported group's position now (`None`: gone), `fog_level` the mission fog level at
    /// the boat (0..3; the pack's attack waits for less than [`ATTACK_FOG_LEVEL`] and for
    /// the dark at the contact).
    pub fn update(
        &mut self,
        t: CampaignTime,
        boat: WorldPos,
        group_at: impl Fn(u64) -> Option<WorldPos>,
        fog_level: i64,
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
            && fog_level < ATTACK_FOG_LEVEL
            && crate::air::is_night(t, WorldPos(order.last_known).to_geo())
        {
            order.pack.assembled = true;
            let assembled = line(texts, text_ids::PACK_ASSEMBLED, seed, n * 4 + 2);
            if !assembled.is_empty() {
                out.push(OrderEvent::Pack(assembled));
            }
        }
        if at.is_some_and(|p| p.horizontal_distance(boat) <= done_m) {
            order.done = Some(t);
            out.push(OrderEvent::Done(order.objective(texts)));
        } else if at.is_none() || t >= order.expires {
            order.failed = true;
            out.push(OrderEvent::Failed(order.objective(texts)));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::menu::StringTable;

    /// The pack lines in our own words (the packs' ids); other lines show their id.
    fn pack_texts() -> WorldTexts {
        WorldTexts::from_table(StringTable::parse(
            b"[STRINGS]\n4863=Alone.\n4867=Boats coming.\n4881=Gathered.\n",
        ))
    }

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
            size: super::super::ContactSize::Medium,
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
        let texts = pack_texts();
        let mut o = WorldOrders::new(1);
        let ev = o.on_report(&r, boat, std::slice::from_ref(&friend), &texts);
        assert!(matches!(&ev[0], OrderEvent::Issued(s) if s.contains("convoy")));
        assert!(matches!(&ev[1], OrderEvent::Pack(s) if s.contains("U-99")));
        assert_eq!(
            o.objectives(&texts),
            vec![(
                "Intercept the convoy reported in grid AN 1234".into(),
                false
            )]
        );
        // A second report while the order is open gives no new one.
        assert!(o.on_report(&r, boat, &[], &texts).is_empty());
        // 24 nautical miles at 12 kn: there after 2 hours; headquarters orders the attack
        // in the dark without fog (the June night at 50 N falls after 21:30 UTC).
        let p = r.position;
        let far = WorldPos::from_geo(boat);
        assert!(
            o.update(t0.plus_minutes(60.0), far, |_| Some(p), 0, &texts)
                .is_empty()
        );
        assert!(
            o.update(t0.plus_minutes(121.0), far, |_| Some(p), 0, &texts)
                .is_empty(),
            "no attack order by day"
        );
        assert!(super::super::attacks::pack_at(&o, t0.plus_minutes(121.0)).is_empty());
        assert!(
            o.update(t0.plus_minutes(660.0), far, |_| Some(p), 2, &texts)
                .is_empty(),
            "no attack order in fog"
        );
        let ev = o.update(t0.plus_minutes(661.0), far, |_| Some(p), 0, &texts);
        assert!(matches!(&ev[0], OrderEvent::Pack(_)), "{ev:?}");
        assert_eq!(
            super::super::attacks::pack_at(&o, t0.plus_minutes(661.0)).len(),
            1
        );
        let ev = o.update(t0.plus_minutes(700.0), p, |_| Some(p), 0, &texts);
        assert!(matches!(&ev[0], OrderEvent::Done(_)));
        assert!(o.open().is_none() && o.objectives(&texts)[0].1);
    }

    #[test]
    fn far_or_small_contacts_get_no_order_and_orders_lapse() {
        let t0 = CampaignTime::from_codes(19410601, 1200).unwrap();
        let boat = GeoPos::new(0.0, 50.0, 0.0);
        let texts = pack_texts();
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
        assert!(matches!(&ev[1], OrderEvent::Pack(s) if s.contains("Alone")));
        // It stands as long as the contact: stock's 48 h, again from a new report of it.
        assert_eq!(o.orders[0].expires, t0.plus_minutes(2880.0));
        let again = report(t0.plus_minutes(60.0), 120.0, ContactKind::TaskForce);
        assert!(o.on_report(&again, boat, &[], &texts).is_empty());
        assert_eq!(o.orders[0].expires, t0.plus_minutes(2940.0));
        assert_eq!(o.orders.len(), 1);
        let far = WorldPos::from_geo(boat);
        let p = far.offset(glam::DVec3::new(300_000.0, 0.0, 0.0));
        let ev = o.update(t0.plus_minutes(49.0 * 60.0), far, |_| Some(p), 0, &texts);
        assert!(matches!(&ev[0], OrderEvent::Failed(_)));
        assert!(o.open().is_none() && !o.objectives(&texts)[0].1);
    }

    #[test]
    fn switched_off_there_are_no_orders_or_pack_lines() {
        let t0 = CampaignTime::from_codes(19410601, 1200).unwrap();
        let boat = GeoPos::new(0.0, 50.0, 0.0);
        let r = report(t0, 100.0, ContactKind::Convoy);
        let texts = pack_texts();
        let mut o = WorldOrders::new(1);
        o.intercept = false;
        assert!(o.on_report(&r, boat, &[], &texts).is_empty());
        assert!(o.orders.is_empty());
        let mut o = WorldOrders::new(1);
        o.packs = false;
        let ev = o.on_report(&r, boat, &[], &texts);
        assert_eq!(ev.len(), 1, "{ev:?}");
        assert!(o.orders[0].pack.boats.is_empty());
    }

    #[test]
    fn there_are_no_pack_boats_in_1939() {
        let t0 = CampaignTime::from_codes(19391101, 1200).unwrap();
        let boat = GeoPos::new(0.0, 50.0, 0.0);
        let r = report(t0, 100.0, ContactKind::Convoy);
        let friend = FriendlyBoat {
            group: 7,
            name: "U-99".into(),
            class: "SSTypeVIIC".into(),
            position: r.position,
        };
        let mut o = WorldOrders::new(1);
        let ev = o.on_report(&r, boat, &[friend], &pack_texts());
        assert!(o.orders[0].pack.boats.is_empty());
        assert!(matches!(&ev[1], OrderEvent::Pack(s) if s.contains("Alone")));
    }
}
