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
//! - the pack is a shadowing episode of the player's own contact reports (`pack_episode`,
//!   twoteam/behaviour_spec_two_team.md 4.14 (A)): an opening roll by sea area and date, a
//!   number of reports to draw (2 to 24) with a will-fail roll by date, a call-off roll at
//!   each report; when the number is reached up to four boats of the reserve list (the
//!   data's units parked at [`RESERVE_SPOT_M`], up to twelve listed when the world is built,
//!   the last listed first; none left: the opening roll answers "attack alone") are set
//!   straight to their places 25 km from the player's boat, with no travel, no later arrival
//!   and no loss on the way; distance to the contact plays no part (twoteam/
//!   answers_round5_misc.md B 4.14 (A)). A pack forms whole or fails whole.
//! - the packs' other documented rules ([`PackRules`], numbers ours): packs gather only in
//!   the open sea ([`OpenSea`]); headquarters' pack messages may come late or be lost, and
//!   so may the player's report ("Error in transmission!", 4836).
//!
//! Stock has neither (the observer, 2026-12-14: no intercept orders, no wolfpack gathering,
//! assembly or attack messages): the game switches them by the profile's
//! `[CAMPAIGN WORLD]` `InterceptOrders` / `Wolfpacks` ([`WorldOrders::intercept`],
//! [`WorldOrders::packs`]; `super::WorldRules`).

use std::sync::Arc;

use opensh_core::coords::{GeoPos, WorldPos};
use opensh_vfs::Vfs;
use opensh_world::LandBits;

use crate::rng::{Purpose, Roll};
use crate::time::CampaignTime;

use super::reports::{ContactKind, ContactReport, RadioContacts};
use super::{WorldTexts, fill, text_ids};

/// Reported groups within this distance of the boat get an intercept order (map metres).
/// *Guess*: about a day at a Type VII's surface speed.
pub const INTERCEPT_RANGE_M: f64 = 500_000.0;
/// The spot off the map where the reserve boats of the packs wait (map metres east and
/// north; the data's units `Wolf1`.. sit exactly there, twoteam/answers_round5_misc.md
/// B 4.14 (D)).
pub const RESERVE_SPOT_M: (f64, f64) = (-10_000_000.0, 7_000_000.0);
/// Most reserve boats listed when the patrol's world is built (twoteam/answers_round5_misc.md
/// B 4.14 (A): up to twelve; GWX has 12 units there, OAE 36).
pub const RESERVE_LISTED: usize = 12;
/// The packs' documented wolfpack rules (mod-pack documentation, clean-room rewrite:
/// `oae/hsie-patch-v16b1` §16, `gwx/kc-manual` 7.13) with numbers of our own: the documents
/// give none (`open-values.md`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PackRules {
    /// From this wind at the boat (m/s) it is a storm: no episode opens and a pack ready to
    /// be placed waits (twoteam/behaviour_spec_two_team.md 4.14 (A)). *Guess*: Beaufort 7.
    pub storm_wind: f64,
    /// Share of the player's contact reports that are lost ("messages may come late or be
    /// lost", the documents). *Guess*. Headquarters' pack lines come with its reply to the
    /// report (twoteam/behaviour_spec_two_team.md 4.15 (A), round 7), not late of their own.
    pub lost_share: f64,
    /// Packs gather only on contacts with no land this close (map metres). *Guess*;
    /// documents: "only in the open Atlantic, not near land".
    pub open_sea_m: f64,
}

impl Default for PackRules {
    fn default() -> Self {
        PackRules {
            storm_wind: 13.9,
            lost_share: 0.05,
            open_sea_m: 150_000.0,
        }
    }
}

impl PackRules {
    /// No lost reports (tests).
    pub fn reliable() -> Self {
        PackRules {
            lost_share: 0.0,
            ..PackRules::default()
        }
    }
}

/// The land-or-sea mask of the data's small world relief (`Map1`, 12 samples a degree;
/// `opensh_world::overview`) for the open-sea rule; without it every place is open sea.
#[derive(Debug, Clone, Default)]
pub struct OpenSea(Option<Arc<LandBits>>);

impl PartialEq for OpenSea {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}

impl OpenSea {
    /// The mask of the set's `Map1` (none if the set lacks it).
    pub fn load(vfs: &Vfs) -> Self {
        let bits = opensh_world::ReliefOverview::open_map1(vfs).ok().map(|o| {
            Arc::new(LandBits::from_raster(
                o.raster(),
                opensh_world::relief::SEA_LEVEL,
            ))
        });
        OpenSea(bits)
    }

    /// A mask (tests).
    pub fn from_bits(bits: LandBits) -> Self {
        OpenSea(Some(Arc::new(bits)))
    }

    /// True if no land lies within `radius_m` of `at` (the place and 16 bearings at a
    /// third, two thirds and all of the radius).
    pub fn is_open(&self, at: WorldPos, radius_m: f64) -> bool {
        let Some(bits) = &self.0 else {
            return true;
        };
        let land = |p: WorldPos| {
            let g = p.wrapped().to_geo();
            bits.is_land_at(g.lon, g.lat)
        };
        if land(at) {
            return false;
        }
        for ring in 1..=3 {
            let d = radius_m * f64::from(ring) / 3.0;
            for k in 0..16 {
                let a = f64::from(k) * std::f64::consts::TAU / 16.0;
                if land(at.offset(glam::DVec3::new(a.cos() * d, 0.0, a.sin() * d))) {
                    return false;
                }
            }
        }
        true
    }
}

/// A headquarters message on its way (the packs' late messages).
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct RadioLine {
    /// When it is heard.
    pub due: CampaignTime,
    /// The line.
    pub text: String,
}

/// A reserve boat waiting for a pack (a unit of the layers parked at [`RESERVE_SPOT_M`]).
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ReserveBoat {
    /// Unit name.
    pub name: String,
    /// Class.
    pub class: String,
}

/// A boat of the pack, set to its place when the pack formed.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PackBoat {
    /// Unit name.
    pub name: String,
    /// When it stands at its place (when the pack formed: no travel).
    pub arrives: CampaignTime,
    /// Where it appears (map metres, `WorldPos`'s vector): one of the four places 25 km from
    /// the player's boat at the report ([`super::pack_gate::places`]).
    pub place: glam::DVec3,
}

/// The pack gathering on an order's contact.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Pack {
    /// The boats placed.
    pub boats: Vec<PackBoat>,
    /// Headquarters said the pack has assembled: its boats stand at their places.
    pub assembled: bool,
    /// The pack was given up (the order lapsed; the boat attacks alone).
    pub failed: bool,
}

/// An order to intercept a reported group.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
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
    /// The last report of the group (any reporter; the pack's contact).
    pub last_report: CampaignTime,
    /// The player reported the group: she holds the contact.
    pub player_holds: bool,
    /// The last update (the storm's delays count from it).
    pub updated: CampaignTime,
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
    /// Headquarters' line about the pack (joining, assembled, alone, given up).
    Pack(String),
    /// Headquarters' answer to the player's report in the packs' words, chosen when the
    /// report was sent: the game holds it until headquarters replies to the report (twoteam/
    /// behaviour_spec_two_team.md 4.14, 4.15 (A), round 7), instead of the plain
    /// acknowledgement.
    Reply(String),
    /// The order was carried out (the objective line).
    Done(String),
    /// The order lapsed (the objective line).
    Failed(String),
}

/// The generated orders of a patrol.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WorldOrders {
    /// The campaign seed.
    pub seed: u64,
    /// Every order given, oldest first.
    pub orders: Vec<InterceptOrder>,
    /// The data's radio contact settings (not saved: read with the data).
    #[serde(skip)]
    pub contacts: RadioContacts,
    /// Headquarters gives intercept orders (not saved: the profile's; false in stock).
    #[serde(skip)]
    pub intercept: bool,
    /// A pack gathers on an order's contact, with headquarters' pack lines (not saved: the
    /// profile's; false in stock). Without it an order comes alone.
    #[serde(skip)]
    pub packs: bool,
    /// The reserve boats still waiting at [`RESERVE_SPOT_M`], in the order listed; a pack
    /// takes up to four from the end ([`WorldOrders::set_reserve`]). Not saved: made afresh
    /// when the patrol's world is built, at every start and every load (twoteam/
    /// behaviour_spec_two_team.md 4.14 (A; the reading the item recommends), round 7).
    #[serde(skip)]
    pub reserve: Vec<ReserveBoat>,
    /// Headquarters' pack messages on their way, oldest first.
    pub pending: Vec<RadioLine>,
    /// Pack messages sent so far (the rolls' identity).
    pub sent: u64,
    /// The shadowing episode running, if any (`pack_episode`).
    pub episode: Option<super::pack_episode::Episode>,
    /// When the last episode ended, a failed opening roll included: the three-day wait
    /// counts from it.
    pub episode_end: Option<CampaignTime>,
    /// Episodes opened so far (the rolls' identity).
    pub episodes: u64,
    /// The pack rules (not saved: constants).
    #[serde(skip)]
    pub rules: PackRules,
    /// The open-sea mask (not saved: read with the data).
    #[serde(skip)]
    pub sea: OpenSea,
    /// The boat's wind and speed for the pack gate (not saved: set by the game each update).
    #[serde(skip)]
    pub conditions: super::pack_gate::PackConditions,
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
            pending: Vec::new(),
            sent: 0,
            reserve: Vec::new(),
            episode: None,
            episode_end: None,
            episodes: 0,
            rules: PackRules::default(),
            sea: OpenSea::default(),
            conditions: Default::default(),
        }
    }

    /// Lists the reserve boats when the patrol's world is built: the units of `campaign`'s
    /// layers of `side` parked exactly at [`RESERVE_SPOT_M`], the first [`RESERVE_LISTED`] in
    /// file order (twoteam/answers_round5_misc.md B 4.14 (A)).
    pub fn set_reserve(&mut self, campaign: &crate::campaign::Campaign, side: i64) {
        self.reserve = campaign
            .scripted_groups()
            .flat_map(|g| g.units.iter())
            .filter(|u| {
                u.unit.side == side
                    && (u.unit.long - RESERVE_SPOT_M.0).abs() < 1.0
                    && (u.unit.lat - RESERVE_SPOT_M.1).abs() < 1.0
            })
            .take(RESERVE_LISTED)
            .map(|u| ReserveBoat {
                name: u.unit.name.clone(),
                class: u.unit.class.clone(),
            })
            .collect();
    }

    /// After a load: the boats a saved pack already took stand at their places, not on the
    /// parking spot, so the rebuilt list leaves them out (A?: whether the original puts them
    /// back on the spot at loading is open, twoteam/behaviour_spec_two_team.md 4.14).
    pub fn drop_placed_from_reserve(&mut self) {
        let placed: std::collections::HashSet<&str> = self
            .orders
            .iter()
            .flat_map(|o| o.pack.boats.iter().map(|b| b.name.as_str()))
            .collect();
        self.reserve.retain(|r| !placed.contains(r.name.as_str()));
    }

    /// The pack messages due by `t`, oldest first (lines queued by a save of an earlier
    /// version; the pack's lines now come with headquarters' reply to the report).
    pub fn due(&mut self, t: CampaignTime) -> Vec<OrderEvent> {
        let mut out = Vec::new();
        self.pending.retain(|l| {
            if l.due <= t {
                out.push((l.due, l.text.clone()));
                false
            } else {
                true
            }
        });
        out.sort_by_key(|(due, _)| *due);
        out.into_iter().map(|(_, s)| OrderEvent::Pack(s)).collect()
    }

    /// The player's contact report sent at `t` is lost on the way (the packs only:
    /// [`PackRules::lost_share`]; headquarters asks to repeat it, 4836). Rolled from the
    /// seed and the time: deterministic.
    pub fn report_lost(&self, t: CampaignTime) -> bool {
        self.packs
            && Roll::new(self.seed, Purpose::PackRadio, &[u64::MAX, t.0 as u64]).unit(0)
                < self.rules.lost_share
    }

    /// The player's own contact report came in: as [`Self::on_report`], and it takes part in
    /// the pack episode ([`Self::pack_report`]). Empty when nobody answers it in the packs'
    /// words (the game then acknowledges it, 4196).
    pub fn on_player_report(
        &mut self,
        report: &ContactReport,
        boat: GeoPos,
        texts: &WorldTexts,
    ) -> Vec<OrderEvent> {
        let mut out = self.report(report, boat, texts);
        if self.packs {
            if let Some(o) = self
                .orders
                .iter_mut()
                .find(|o| o.open() && o.group == report.group)
            {
                o.player_holds = true;
            }
            out.extend(self.pack_report(report, boat, texts));
        }
        out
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
    /// reach and no order is open. (A pack forms only on the player's own reports,
    /// [`Self::on_player_report`].)
    pub fn on_report(
        &mut self,
        report: &ContactReport,
        boat: GeoPos,
        texts: &WorldTexts,
    ) -> Vec<OrderEvent> {
        self.report(report, boat, texts)
    }

    fn report(
        &mut self,
        report: &ContactReport,
        boat: GeoPos,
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
            o.last_report = o.last_report.max(report.at);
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
        let order = InterceptOrder {
            group: report.group,
            issued: t,
            expires: t.plus_minutes(decay),
            kind: report.kind,
            grid: report.grid.clone(),
            last_known: report.position.0,
            done: None,
            failed: false,
            pack: Pack::default(),
            last_report: t,
            player_holds: false,
            updated: t,
        };
        let out = vec![OrderEvent::Issued(texts.hq_line(&fill(
            &texts.text(text_ids::OWN_OPERATE),
            &[order.objective(texts)],
        )))];
        self.orders.push(order);
        out
    }

    /// Advances the open order at `t`: `boat` is the player's position, `group_at` the
    /// reported group's position now (`None`: gone). Headquarters' pack messages that are due
    /// come first. The pack itself moves only with the player's reports
    /// ([`Self::pack_report`]).
    pub fn update(
        &mut self,
        t: CampaignTime,
        boat: WorldPos,
        group_at: impl Fn(u64) -> Option<WorldPos>,
        texts: &WorldTexts,
    ) -> Vec<OrderEvent> {
        let done_m = self.contacts.long_range_m;
        let mut out = self.due(t);
        let Some(order) = self.orders.iter_mut().find(|o| o.open()) else {
            return out;
        };
        let at = group_at(order.group);
        if let Some(p) = at {
            order.last_known = p.0;
        }
        order.updated = order.updated.max(t);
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
mod tests;
