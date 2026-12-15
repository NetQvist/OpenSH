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
//! - the packs' other documented rules ([`PackRules`], numbers ours): packs gather only in
//!   the open sea ([`OpenSea`]); pack boats may be sunk on the way, more from 1943; the
//!   pack needs the convoy reported at least hourly (headquarters asks the contact holder
//!   to transmit hourly, 4867..4880) and loses it without reports; heavy weather slows the
//!   boats; a pack that waits too long gives up; headquarters' pack messages may come late
//!   or be lost, and so may the player's report ("Error in transmission!", 4836).
//! - the packs' lines 4889..4892 under their authors' comment "Wolfpack cannot reach
//!   operation area due to massive enemy activity" (the packs' `en_menu.txt`, *data*): a
//!   pack that loses at least [`PackRules::enemy_activity_share`] of its boats on the way
//!   (but not all) gives up on "strong enemy activity around convoy" (4891); one whose last
//!   boat is due more than [`PackRules::reinforce_after_min`] away on a night at the
//!   contact gives up on "enemy reinforcements will join convoy tomorrow" (4889): the
//!   holder attacks that night. The triggers are ours.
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

/// The packs' documented wolfpack rules (mod-pack documentation, clean-room rewrite:
/// `oae/hsie-patch-v16b1` §16, `gwx/kc-manual` 7.13) with numbers of our own: the documents
/// give none (`open-values.md`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PackRules {
    /// Share of the pack's boats sunk on the way: before 1943, in 1943, from 1944. *Guess*;
    /// documents: "from 1943 more boats are lost on the way".
    pub loss_share: [f64; 3],
    /// Without a report of the convoy for this long (minutes) before the attack, the pack
    /// loses it ("Contact to pack lost", 4892). *Guess*: three hourly signals missed;
    /// documents: "missed reports make the pack miss".
    pub contact_lost_min: f64,
    /// A pack not assembled this long (minutes) after the order gives up (4885..4887).
    /// *Guess*: two days.
    pub wait_max_min: f64,
    /// From this wind at the boat (m/s) the pack's boats make only [`Self::storm_progress`]
    /// of their way. *Guess*: Beaufort 7; documents: "higher wind, more late arrivals".
    pub storm_wind: f64,
    /// Share of the way made in a storm. *Guess*.
    pub storm_progress: f64,
    /// Headquarters' pack messages come up to this many minutes late (rolled). *Guess*;
    /// documents: "messages may come late or be lost".
    pub late_max_min: f64,
    /// Share of headquarters' pack messages, and of the player's contact reports, that are
    /// lost. *Guess*.
    pub lost_share: f64,
    /// Packs gather only on contacts with no land this close (map metres). *Guess*;
    /// documents: "only in the open Atlantic, not near land".
    pub open_sea_m: f64,
    /// A pack that loses at least this share of its boats on the way, some still coming,
    /// gives up when the first loss is known: "strong enemy activity around convoy" (4891,
    /// the packs' comment "massive enemy activity"). *Guess*: half.
    pub enemy_activity_share: f64,
    /// On a night at the contact, a pack whose last boat is due more than this many
    /// minutes away gives up: "enemy reinforcements will join convoy tomorrow, attack
    /// tonight" (4889). *Guess*: a day ("tomorrow").
    pub reinforce_after_min: f64,
}

impl Default for PackRules {
    fn default() -> Self {
        PackRules {
            loss_share: [0.05, 0.25, 0.40],
            contact_lost_min: 180.0,
            wait_max_min: 2880.0,
            storm_wind: 13.9,
            storm_progress: 0.5,
            late_max_min: 30.0,
            lost_share: 0.05,
            open_sea_m: 150_000.0,
            enemy_activity_share: 0.5,
            reinforce_after_min: 1440.0,
        }
    }
}

impl PackRules {
    /// No losses, no late or lost messages (tests).
    pub fn reliable() -> Self {
        PackRules {
            loss_share: [0.0; 3],
            late_max_min: 0.0,
            lost_share: 0.0,
            ..PackRules::default()
        }
    }

    /// The loss share in `year`.
    pub fn loss_in(&self, year: i32) -> f64 {
        match year {
            ..1943 => self.loss_share[0],
            1943 => self.loss_share[1],
            _ => self.loss_share[2],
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

/// The weather at the player's boat that the pack's rules read.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AtBoat {
    /// Mission fog level (0 none, 1 light, 2 medium, 3 heavy).
    pub fog_level: i64,
    /// Wind speed (m/s).
    pub wind: f64,
}

/// A headquarters message on its way (the packs' late messages).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RadioLine {
    /// When it is heard.
    pub due: CampaignTime,
    /// The line.
    pub text: String,
}

/// A boat of the pack on its way.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PackBoat {
    /// Unit name.
    pub name: String,
    /// When it is at the contact.
    pub arrives: CampaignTime,
    /// Sunk on the way ([`PackRules::loss_share`]): it never arrives.
    pub lost: bool,
}

/// The pack gathering on an order's contact.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pack {
    /// The boats coming.
    pub boats: Vec<PackBoat>,
    /// Headquarters said the pack has assembled.
    pub assembled: bool,
    /// The pack gave up before the attack (the order stands: the boat attacks alone).
    pub failed: bool,
}

impl Pack {
    /// Still gathering: boats on the way, neither assembled nor given up.
    pub fn gathering(&self) -> bool {
        !self.boats.is_empty() && !self.assembled && !self.failed
    }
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
    /// Headquarters will answer the player's report in the packs' words (a pack line on
    /// its way): no plain acknowledgement.
    Answered,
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
    /// Headquarters' pack messages on their way, oldest first.
    pub pending: Vec<RadioLine>,
    /// Pack messages sent so far (the rolls' identity).
    pub sent: u64,
    /// The pack rules (not saved: constants).
    pub rules: PackRules,
    /// The open-sea mask (not saved: read with the data).
    pub sea: OpenSea,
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
            rules: PackRules::default(),
            sea: OpenSea::default(),
        }
    }

    /// Queues a headquarters pack line: lost with [`PackRules::lost_share`], else heard up
    /// to [`PackRules::late_max_min`] late (rolled from the seed and the message count).
    fn radio(&mut self, t: CampaignTime, text: String) {
        if text.is_empty() {
            return;
        }
        let roll = Roll::new(self.seed, Purpose::PackRadio, &[self.sent]);
        self.sent += 1;
        if roll.unit(0) < self.rules.lost_share {
            tracing::debug!("headquarters message lost: {text}");
            return;
        }
        let due = t.plus_minutes(roll.unit(1) * self.rules.late_max_min);
        self.pending.push(RadioLine { due, text });
    }

    /// The pack messages due by `t`, oldest first.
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

    /// The player's own contact report came in: as [`Self::on_report`], and while a pack
    /// gathers on the group she holds the contact: headquarters asks her to go on
    /// transmitting hourly (4871..4878, [`OrderEvent::Answered`]). Empty when nobody
    /// answers it in the packs' words (the game then acknowledges it, 4196).
    pub fn on_player_report(
        &mut self,
        report: &ContactReport,
        boat: GeoPos,
        friends: &[FriendlyBoat],
        texts: &WorldTexts,
    ) -> Vec<OrderEvent> {
        let open_before = self
            .orders
            .iter()
            .any(|o| o.open() && o.group == report.group);
        let out = self.report(report, boat, friends, texts, true);
        if !open_before {
            return out;
        }
        let gathering = self
            .orders
            .iter_mut()
            .find(|o| o.open() && o.group == report.group)
            .filter(|o| o.pack.gathering());
        let Some(o) = gathering else {
            return out;
        };
        o.player_holds = true;
        let reply = line(texts, text_ids::HOLD_CONTACT, self.seed, self.sent * 4 + 3);
        self.radio(report.at, reply);
        let mut out = vec![OrderEvent::Answered];
        out.extend(self.due(report.at));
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
    /// reach and no order is open, and gathers the pack from `friends`.
    pub fn on_report(
        &mut self,
        report: &ContactReport,
        boat: GeoPos,
        friends: &[FriendlyBoat],
        texts: &WorldTexts,
    ) -> Vec<OrderEvent> {
        self.report(report, boat, friends, texts, false)
    }

    fn report(
        &mut self,
        report: &ContactReport,
        boat: GeoPos,
        friends: &[FriendlyBoat],
        texts: &WorldTexts,
        by_player: bool,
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
        let n = self.orders.len() as u64;
        let year = t.ymd_hm().0;
        // No pack boats in 1939, and packs only in the open sea (the packs' documents).
        let packs = self.packs
            && year >= FIRST_PACK_YEAR
            && self.sea.is_open(report.position, self.rules.open_sea_m);
        let loss = self.rules.loss_in(year);
        let mut boats: Vec<PackBoat> = friends
            .iter()
            .filter(|_| packs)
            .filter_map(|f| {
                let d = f.position.horizontal_distance(report.position);
                (d <= JOIN_RANGE_M).then(|| PackBoat {
                    name: f.name.clone(),
                    arrives: t.plus_minutes(d / (PACK_SPEED_KN * KNOT_M_PER_MIN)),
                    lost: false,
                })
            })
            .collect();
        boats.sort_by(|a, b| a.arrives.cmp(&b.arrives).then_with(|| a.name.cmp(&b.name)));
        for (i, b) in boats.iter_mut().enumerate() {
            b.lost = Roll::new(self.seed, Purpose::PackLoss, &[n, i as u64]).unit(0) < loss;
        }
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
                failed: false,
            },
            last_report: t,
            player_holds: by_player,
            updated: t,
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
        // To the boat that reported it: hold contact, homing signals hourly; to another: the
        // pack is on the way.
        let pack = if order.pack.boats.is_empty() {
            line(texts, text_ids::ATTACK_ALONE, self.seed, n * 4)
        } else {
            let names: Vec<&str> = order.pack.boats.iter().map(|b| b.name.as_str()).collect();
            let ids = if by_player {
                text_ids::FIRST_REPORT
            } else {
                text_ids::PACK_COMING
            };
            let head = line(texts, ids, self.seed, n * 4 + 1);
            if head.is_empty() {
                head
            } else {
                format!("{head} ({})", names.join(", "))
            }
        };
        self.orders.push(order);
        self.radio(t, pack);
        out.extend(self.due(t));
        out
    }

    /// Advances the open order at `t`: `boat` is the player's position, `group_at` the
    /// reported group's position now (`None`: gone), `weather` the fog and wind at the
    /// boat (the pack's attack waits for less fog than [`ATTACK_FOG_LEVEL`] and for the
    /// dark at the contact; a storm slows the boats, [`PackRules`]). Headquarters' pack
    /// messages that are due come first.
    pub fn update(
        &mut self,
        t: CampaignTime,
        boat: WorldPos,
        group_at: impl Fn(u64) -> Option<WorldPos>,
        weather: AtBoat,
        texts: &WorldTexts,
    ) -> Vec<OrderEvent> {
        let seed = self.seed;
        let n = self.orders.len() as u64;
        let done_m = self.contacts.long_range_m;
        let rules = self.rules;
        let mut out = self.due(t);
        let mut radio: Vec<String> = Vec::new();
        let Some(order) = self.orders.iter_mut().find(|o| o.open()) else {
            return out;
        };
        let at = group_at(order.group);
        if let Some(p) = at {
            order.last_known = p.0;
        }
        // A storm at the boat: the pack's boats under way make only part of their way.
        let dt = t.minutes_since(order.updated).max(0) as f64;
        order.updated = order.updated.max(t);
        if order.pack.gathering() && weather.wind >= rules.storm_wind {
            let lag = dt * (1.0 - rules.storm_progress);
            for b in order.pack.boats.iter_mut().filter(|b| b.arrives > t) {
                b.arrives = b.arrives.plus_minutes(lag);
            }
        }
        if order.pack.gathering() {
            let live: Vec<&PackBoat> = order.pack.boats.iter().filter(|b| !b.lost).collect();
            let last_due = order.pack.boats.iter().map(|b| b.arrives).max();
            let total = order.pack.boats.len();
            let lost = total - live.len();
            // The first loss is known when that boat would have come.
            let first_loss = order
                .pack
                .boats
                .iter()
                .filter(|b| b.lost)
                .map(|b| b.arrives)
                .min();
            let last_live = live.iter().map(|b| b.arrives).max();
            let night = crate::air::is_night(t, WorldPos(order.last_known).to_geo());
            let give_up = if live.is_empty() {
                // Every boat sunk on the way: known when the last would have come.
                last_due
                    .is_some_and(|d| d <= t)
                    .then_some(text_ids::PACK_UNREACHABLE)
            } else if t.minutes_since(order.last_report) as f64 > rules.contact_lost_min {
                Some(text_ids::PACK_CONTACT_LOST)
            } else if lost as f64 >= rules.enemy_activity_share * total as f64
                && first_loss.is_some_and(|d| d <= t)
            {
                Some(text_ids::PACK_ENEMY_ACTIVITY)
            } else if night
                && last_live.is_some_and(|d| d.minutes_since(t) as f64 > rules.reinforce_after_min)
            {
                Some(text_ids::PACK_REINFORCEMENTS)
            } else if t.minutes_since(order.issued) as f64 > rules.wait_max_min {
                Some(if weather.fog_level >= ATTACK_FOG_LEVEL {
                    text_ids::PACK_FOG
                } else if weather.wind >= rules.storm_wind {
                    text_ids::PACK_WEATHER
                } else {
                    text_ids::PACK_LOW_FUEL
                })
            } else {
                None
            };
            if let Some(id) = give_up {
                order.pack.failed = true;
                radio.push(texts.get(id).unwrap_or_default());
            } else if live.iter().all(|b| b.arrives <= t)
                && weather.fog_level < ATTACK_FOG_LEVEL
                && night
            {
                order.pack.assembled = true;
                radio.push(line(texts, text_ids::PACK_ASSEMBLED, seed, n * 4 + 2));
            }
        }
        if at.is_some_and(|p| p.horizontal_distance(boat) <= done_m) {
            order.done = Some(t);
            out.push(OrderEvent::Done(order.objective(texts)));
        } else if at.is_none() || t >= order.expires {
            order.failed = true;
            if order.pack.gathering() {
                order.pack.failed = true;
                radio.push(texts.get(text_ids::PACK_DISBANDED).unwrap_or_default());
            }
            out.push(OrderEvent::Failed(order.objective(texts)));
        }
        for r in radio {
            self.radio(t, r);
        }
        out.extend(self.due(t));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::menu::StringTable;

    fn reliable() -> WorldOrders {
        let mut o = WorldOrders::new(1);
        o.rules = PackRules::reliable();
        o
    }

    fn fog(level: i64) -> AtBoat {
        AtBoat {
            fog_level: level,
            wind: 5.0,
        }
    }

    /// The pack lines in our own words (the packs' ids); other lines show their id.
    fn pack_texts() -> WorldTexts {
        WorldTexts::from_table(StringTable::parse(
            b"[STRINGS]\n4863=Alone.\n4867=Hold on.\n4871=Keep sending.\n4879=Boats coming.\n4881=Gathered.\n4885=No fuel.\n4886=Fog.\n4887=Storm.\n4888=Unreachable.\n4889=Reinforcements.\n4890=Disbanded.\n4891=Enemy activity.\n4892=Contact lost.\n",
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
        let mut o = reliable();
        // Here the convoy is held throughout (the contact rule has its own test).
        o.rules.contact_lost_min = f64::INFINITY;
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
            o.update(t0.plus_minutes(60.0), far, |_| Some(p), fog(0), &texts)
                .is_empty()
        );
        assert!(
            o.update(t0.plus_minutes(121.0), far, |_| Some(p), fog(0), &texts)
                .is_empty(),
            "no attack order by day"
        );
        assert!(super::super::attacks::pack_at(&o, t0.plus_minutes(121.0)).is_empty());
        assert!(
            o.update(t0.plus_minutes(660.0), far, |_| Some(p), fog(2), &texts)
                .is_empty(),
            "no attack order in fog"
        );
        let ev = o.update(t0.plus_minutes(661.0), far, |_| Some(p), fog(0), &texts);
        assert!(matches!(&ev[0], OrderEvent::Pack(_)), "{ev:?}");
        assert_eq!(
            super::super::attacks::pack_at(&o, t0.plus_minutes(661.0)).len(),
            1
        );
        let ev = o.update(t0.plus_minutes(700.0), p, |_| Some(p), fog(0), &texts);
        assert!(matches!(&ev[0], OrderEvent::Done(_)));
        assert!(o.open().is_none() && o.objectives(&texts)[0].1);
    }

    #[test]
    fn far_or_small_contacts_get_no_order_and_orders_lapse() {
        let t0 = CampaignTime::from_codes(19410601, 1200).unwrap();
        let boat = GeoPos::new(0.0, 50.0, 0.0);
        let texts = pack_texts();
        let mut o = reliable();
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
        let ev = o.update(
            t0.plus_minutes(49.0 * 60.0),
            far,
            |_| Some(p),
            fog(0),
            &texts,
        );
        assert!(matches!(&ev[0], OrderEvent::Failed(_)));
        assert!(o.open().is_none() && !o.objectives(&texts)[0].1);
    }

    #[test]
    fn switched_off_there_are_no_orders_or_pack_lines() {
        let t0 = CampaignTime::from_codes(19410601, 1200).unwrap();
        let boat = GeoPos::new(0.0, 50.0, 0.0);
        let r = report(t0, 100.0, ContactKind::Convoy);
        let texts = pack_texts();
        let mut o = reliable();
        o.intercept = false;
        assert!(o.on_report(&r, boat, &[], &texts).is_empty());
        assert!(o.orders.is_empty());
        let mut o = reliable();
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
        let mut o = reliable();
        let ev = o.on_report(&r, boat, &[friend], &pack_texts());
        assert!(o.orders[0].pack.boats.is_empty());
        assert!(matches!(&ev[1], OrderEvent::Pack(s) if s.contains("Alone")));
    }

    fn friend_at(r: &ContactReport, name: &str, north_m: f64) -> FriendlyBoat {
        FriendlyBoat {
            group: 7,
            name: name.into(),
            class: "SSTypeVIIC".into(),
            position: r.position.offset(glam::DVec3::new(0.0, 0.0, north_m)),
        }
    }

    fn pack_lines(ev: &[OrderEvent]) -> Vec<String> {
        ev.iter()
            .filter_map(|e| match e {
                OrderEvent::Pack(s) => Some(s.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_contact_holder_reports_hourly_or_the_pack_loses_the_convoy() {
        let t0 = CampaignTime::from_codes(19420301, 1200).unwrap();
        let boat = GeoPos::new(0.0, 50.0, 0.0);
        let texts = pack_texts();
        let r = report(t0, 10.0, ContactKind::Convoy);
        let f = friend_at(&r, "U-99", 200_000.0);
        let mut o = reliable();
        let ev = o.on_player_report(&r, boat, std::slice::from_ref(&f), &texts);
        assert_eq!(pack_lines(&ev), vec!["Hold on. (U-99)".to_string()]);
        assert!(o.orders[0].player_holds);
        // An hour later her next report: headquarters asks her to keep transmitting.
        let r2 = report(t0.plus_minutes(60.0), 12.0, ContactKind::Convoy);
        let ev = o.on_player_report(&r2, boat, &[f], &texts);
        assert_eq!(ev[0], OrderEvent::Answered);
        assert_eq!(pack_lines(&ev), vec!["Keep sending.".to_string()]);
        let p = r2.position;
        let far = WorldPos::from_geo(boat).offset(glam::DVec3::new(0.0, 0.0, -100_000.0));
        assert!(
            pack_lines(&o.update(t0.plus_minutes(200.0), far, |_| Some(p), fog(0), &texts))
                .is_empty()
        );
        // Three hours without a report: the pack loses the convoy; the order stands.
        let ev = o.update(t0.plus_minutes(241.0), far, |_| Some(p), fog(0), &texts);
        assert_eq!(pack_lines(&ev), vec!["Contact lost.".to_string()]);
        assert!(o.orders[0].pack.failed && o.orders[0].open());
        let ev = o.update(t0.plus_minutes(900.0), far, |_| Some(p), fog(0), &texts);
        assert!(
            pack_lines(&ev).is_empty(),
            "no assembly after the pack failed"
        );
        assert!(super::super::attacks::pack_at(&o, t0.plus_minutes(900.0)).is_empty());
    }

    #[test]
    fn pack_boats_lost_on_the_way_never_come() {
        let t0 = CampaignTime::from_codes(19430601, 1200).unwrap();
        let boat = GeoPos::new(0.0, 50.0, 0.0);
        let texts = pack_texts();
        let r = report(t0, 10.0, ContactKind::Convoy);
        let mut o = reliable();
        o.rules.loss_share = [0.0, 1.0, 1.0];
        o.rules.contact_lost_min = f64::INFINITY;
        o.on_report(&r, boat, &[friend_at(&r, "U-99", 44_448.0)], &texts);
        assert!(o.orders[0].pack.boats[0].lost);
        let p = r.position;
        let far = WorldPos::from_geo(boat).offset(glam::DVec3::new(0.0, 0.0, -100_000.0));
        assert!(
            pack_lines(&o.update(t0.plus_minutes(60.0), far, |_| Some(p), fog(0), &texts))
                .is_empty()
        );
        let ev = o.update(t0.plus_minutes(121.0), far, |_| Some(p), fog(0), &texts);
        assert_eq!(pack_lines(&ev), vec!["Unreachable.".to_string()]);
        // The year's shares: few before 1943, more after.
        let d = PackRules::default();
        assert!(d.loss_in(1941) < d.loss_in(1943) && d.loss_in(1943) < d.loss_in(1944));
    }

    #[test]
    fn a_pack_losing_half_its_boats_reports_enemy_activity() {
        let t0 = CampaignTime::from_codes(19430601, 1200).unwrap();
        let boat = GeoPos::new(0.0, 50.0, 0.0);
        let texts = pack_texts();
        let r = report(t0, 10.0, ContactKind::Convoy);
        let mut o = reliable();
        o.rules.contact_lost_min = f64::INFINITY;
        let friends = [
            friend_at(&r, "U-98", 22_224.0),
            friend_at(&r, "U-99", 44_448.0),
        ];
        o.on_report(&r, boat, &friends, &texts);
        // The nearer boat (one hour away) is sunk on the way, the other comes.
        o.orders[0].pack.boats[0].lost = true;
        let p = r.position;
        let far = WorldPos::from_geo(boat).offset(glam::DVec3::new(0.0, 0.0, -100_000.0));
        assert!(
            pack_lines(&o.update(t0.plus_minutes(30.0), far, |_| Some(p), fog(0), &texts))
                .is_empty()
        );
        let ev = o.update(t0.plus_minutes(61.0), far, |_| Some(p), fog(0), &texts);
        assert_eq!(pack_lines(&ev), vec!["Enemy activity.".to_string()]);
        assert!(o.orders[0].pack.failed && o.orders[0].open());
        // A smaller loss keeps the pack together.
        let mut o = reliable();
        o.rules.contact_lost_min = f64::INFINITY;
        o.rules.enemy_activity_share = 0.75;
        o.on_report(&r, boat, &friends, &texts);
        o.orders[0].pack.boats[0].lost = true;
        let ev = o.update(t0.plus_minutes(61.0), far, |_| Some(p), fog(0), &texts);
        assert!(pack_lines(&ev).is_empty());
        assert!(o.orders[0].pack.gathering());
    }

    #[test]
    fn a_pack_due_after_tomorrow_leaves_the_holder_to_attack_tonight() {
        // 22:00 in June at 50 N, 0 E: dark at the contact.
        let t0 = CampaignTime::from_codes(19420601, 2200).unwrap();
        let boat = GeoPos::new(0.0, 50.0, 0.0);
        let texts = pack_texts();
        let r = report(t0, 10.0, ContactKind::Convoy);
        let mut o = reliable();
        o.rules.contact_lost_min = f64::INFINITY;
        // 300 km at 12 kn: about 13.5 h; "tomorrow" set to 10 h for the test.
        o.rules.reinforce_after_min = 600.0;
        o.on_report(&r, boat, &[friend_at(&r, "U-99", 300_000.0)], &texts);
        let p = r.position;
        let far = WorldPos::from_geo(boat).offset(glam::DVec3::new(0.0, 0.0, -100_000.0));
        let ev = o.update(t0.plus_minutes(10.0), far, |_| Some(p), fog(0), &texts);
        assert_eq!(pack_lines(&ev), vec!["Reinforcements.".to_string()]);
        // By day the pack keeps gathering.
        let t1 = CampaignTime::from_codes(19420601, 1200).unwrap();
        let r = report(t1, 10.0, ContactKind::Convoy);
        let mut o = reliable();
        o.rules.contact_lost_min = f64::INFINITY;
        o.rules.reinforce_after_min = 600.0;
        o.on_report(&r, boat, &[friend_at(&r, "U-99", 300_000.0)], &texts);
        let ev = o.update(t1.plus_minutes(10.0), far, |_| Some(p), fog(0), &texts);
        assert!(pack_lines(&ev).is_empty());
    }

    #[test]
    fn a_storm_delays_the_pack_until_it_gives_up() {
        let t0 = CampaignTime::from_codes(19420301, 1200).unwrap();
        let boat = GeoPos::new(0.0, 50.0, 0.0);
        let texts = pack_texts();
        let r = report(t0, 10.0, ContactKind::Convoy);
        let mut o = reliable();
        o.rules.contact_lost_min = f64::INFINITY;
        // The contact stands longer than the pack waits.
        o.contacts.important_decay_min = 6000.0;
        // 24 nautical miles at 12 kn: two hours in calm weather.
        o.on_report(&r, boat, &[friend_at(&r, "U-99", 44_448.0)], &texts);
        let calm = o.orders[0].pack.boats[0].arrives;
        let storm = AtBoat {
            fog_level: 0,
            wind: 20.0,
        };
        let p = r.position;
        let far = WorldPos::from_geo(boat).offset(glam::DVec3::new(0.0, 0.0, -100_000.0));
        o.update(t0.plus_minutes(60.0), far, |_| Some(p), storm, &texts);
        assert_eq!(o.orders[0].pack.boats[0].arrives, calm.plus_minutes(30.0));
        // A storm that holds the boats still: the pack waits until it gives up.
        o.rules.storm_progress = 0.0;
        let mut t = t0.plus_minutes(60.0);
        let mut lines = Vec::new();
        while t < t0.plus_minutes(2900.0) {
            t = t.plus_minutes(60.0);
            lines.extend(pack_lines(&o.update(t, far, |_| Some(p), storm, &texts)));
        }
        assert_eq!(lines, vec!["Storm.".to_string()]);
    }

    #[test]
    fn a_lapsing_contact_disbands_the_pack() {
        let t0 = CampaignTime::from_codes(19420301, 1200).unwrap();
        let boat = GeoPos::new(0.0, 50.0, 0.0);
        let texts = pack_texts();
        let r = report(t0, 10.0, ContactKind::Convoy);
        let mut o = reliable();
        o.on_report(&r, boat, &[friend_at(&r, "U-99", 300_000.0)], &texts);
        let far = WorldPos::from_geo(boat);
        let ev = o.update(t0.plus_minutes(30.0), far, |_| None, fog(0), &texts);
        assert_eq!(pack_lines(&ev), vec!["Disbanded.".to_string()]);
        assert!(ev.iter().any(|e| matches!(e, OrderEvent::Failed(_))));
    }

    #[test]
    fn headquarters_messages_come_late_or_not_at_all_and_deterministically() {
        let t0 = CampaignTime::from_codes(19420301, 1200).unwrap();
        let boat = GeoPos::new(0.0, 50.0, 0.0);
        let texts = pack_texts();
        let r = report(t0, 10.0, ContactKind::Convoy);
        let f = friend_at(&r, "U-99", 44_448.0);
        let mut o = reliable();
        o.rules.late_max_min = 30.0;
        let ev = o.on_report(&r, boat, std::slice::from_ref(&f), &texts);
        let due = o.pending.first().map(|l| l.due);
        assert_eq!(pack_lines(&ev).len() + o.pending.len(), 1);
        if let Some(due) = due {
            assert!(due > t0 && due <= t0.plus_minutes(30.0));
            assert_eq!(
                pack_lines(&o.due(due)),
                vec!["Boats coming. (U-99)".to_string()]
            );
        }
        // All lost: no line at all.
        let mut o = reliable();
        o.rules.lost_share = 1.0;
        let ev = o.on_report(&r, boat, &[f], &texts);
        assert!(pack_lines(&ev).is_empty() && o.pending.is_empty());
        assert!(o.report_lost(t0));
        o.packs = false;
        assert!(!o.report_lost(t0), "stock loses no reports");
        let d = WorldOrders::new(3);
        let lost: Vec<bool> = (0..200)
            .map(|k| d.report_lost(t0.plus_minutes(f64::from(k))))
            .collect();
        let again: Vec<bool> = (0..200)
            .map(|k| d.report_lost(t0.plus_minutes(f64::from(k))))
            .collect();
        assert_eq!(lost, again);
        let n = lost.iter().filter(|&&l| l).count();
        assert!((1..40).contains(&n), "{n} of 200 lost");
    }

    #[test]
    fn packs_gather_only_in_the_open_sea() {
        let t0 = CampaignTime::from_codes(19420301, 1200).unwrap();
        let boat = GeoPos::new(0.0, 50.0, 0.0);
        let texts = pack_texts();
        let r = report(t0, 10.0, ContactKind::Convoy);
        // A one-degree world, sea everywhere but the squares east of 1 E at 50 N (about
        // 60 km east of the contact).
        let mut data = vec![0u8; 360 * 180];
        data[(90 - 51) * 360 + 181] = 200;
        data[(90 - 50) * 360 + 181] = 200;
        let bits = LandBits::from_raster(
            &opensh_formats::raw::Raster::new(data, 360, 180).unwrap(),
            opensh_world::relief::SEA_LEVEL,
        );
        let sea = OpenSea::from_bits(bits);
        assert!(!sea.is_open(r.position, 150_000.0));
        assert!(sea.is_open(r.position, 30_000.0));
        let mut o = reliable();
        o.sea = sea;
        let ev = o.on_report(&r, boat, &[friend_at(&r, "U-99", 44_448.0)], &texts);
        assert!(o.orders[0].pack.boats.is_empty());
        assert_eq!(pack_lines(&ev), vec!["Alone.".to_string()]);
    }
}
