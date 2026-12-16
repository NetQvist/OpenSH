//! The living world of a campaign patrol (`documentation/campaign/living-world.md`, "The living world";
//! the observer's description: `notes/observed/career/campaign-world.md`). [`WorldRun`] rides on the
//! [`super::PatrolStreamer`] and runs at each streaming update:
//!
//! - **air patrols**: the air bases' sessions ([`AirCover`], [`AirPatrols`]) launch patrol
//!   aircraft at the boat ([`mission::spawn_group`]); aircraft beyond the leave radius are
//!   taken out;
//! - **land defences**: the land groups streamed in become the simulation's land sites
//!   ([`opensh_sim::land`]), taken out when the group leaves;
//! - **contact reports, orders and the pack** every [`REPORT_INTERVAL`]: headquarters' and
//!   friendly boats' reports, the intercept order and its pack ([`opensh_campaign::world`]);
//! - **resupply**: stopped alongside a U-tanker or in a friendly or supply port, the boat is
//!   offered the dock prompt and takes "Continue mission" (the refit). Docked at a home base
//!   or a foreign port, [`WorldRun::port`] names it: a career patrol may end there
//!   ("Return to base", the board's request, `super::career`);
//! - **other U-boats attacking** ([`opensh_campaign::world::attacks`]): away from the boat
//!   abstractly at each report scan; in the tactical bubble the friendly boats of the
//!   streamed groups, and the pack boats brought in beside an ordered convoy, fire torpedoes
//!   at merchants in reach ([`opensh_sim::weapons::fire`]); a ship one of their torpedoes
//!   struck is that boat's kill, not the player's.
//!
//! Messages go to [`WorldRun::log`] (and a career patrol's radio log).

use std::collections::{BTreeSet, HashMap};

use glam::DVec3;
use opensh_campaign::world::{
    self, BoatAttacks, ContactReports, DockKind, FriendlyBoat, ResupplyRules, ResupplyState,
    SunkShip, SupplyPoint, WorldOrders, WorldTexts, pack_key, supply_points,
};
use opensh_campaign::{
    AirCover, AirPatrols, Area, Campaign, CampaignTime, GroupCategory, SpawnGroup,
};
use opensh_core::angle::{heading_vector, horizontal_hypot};
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_core::units::KNOT;
use opensh_sim::data::UnitCatalog;
use opensh_sim::land::LandCatalog;
use opensh_sim::mission;
use opensh_sim::state::{Side, UnitKind};
use opensh_sim::{SimState, UnitId};
use opensh_vfs::Vfs;

/// Game seconds between two report scans (ours; the report slots are hours to days long).
pub const REPORT_INTERVAL: f64 = 600.0;
/// The player's side code (Axis).
const PLAYER_SIDE: i64 = 2;
/// The player's country (the naval bases of the player's own country are home bases).
const PLAYER_ORIGIN: &str = "German";
/// Radius of the search for ports and supply ships around the boat (map metres).
const PORT_SCAN_M: f64 = 20_000.0;
/// An AI U-boat fires at a merchant this close (m). *Guess*: a close night attack.
const AI_FIRE_RANGE_M: f64 = 3000.0;
/// Seconds between two shots of one AI U-boat. *Guess*.
const AI_SHOT_INTERVAL: f64 = 600.0;
/// Running depth of an AI U-boat's torpedo (m). *Guess*: under a merchant's waterline.
const AI_TORPEDO_DEPTH: f64 = 3.0;
/// A torpedo that ends this close to a ship struck it (m). *Guess*: half a long hull.
const STRIKE_RADIUS_M: f64 = 120.0;
/// A pack boat brought into the bubble starts this far from its convoy (m). *Guess*.
const PACK_SPAWN_M: f64 = 6000.0;

/// Minutes until headquarters answers the player's contact report ("Contact report
/// received. Good work!", 4196), least and most (rolled). *Ours*, from the observer's
/// estimate (2026-12-14): "within a few minutes".
pub const REPORT_REPLY_MIN: (f64, f64) = (1.0, 5.0);
/// The boat must have been this far from where the patrol started before a home port
/// offers to dock (map metres; *ours*: no dock prompt at the start in port).
const LEFT_START_M: f64 = 5000.0;

/// The mission fog level (0 none, 1 light, 2 medium, 3 heavy) of the weather at the
/// player's boat: the level whose visibility is nearest (`opensh_sim::weather::levels_of`);
/// 0 without a dynamic weather.
pub fn fog_level(state: &SimState) -> i64 {
    let Some(player) = state.player() else {
        return 0;
    };
    opensh_sim::weather::conditions_at(state, state.bodies[player.index()].position)
        .map_or(0, |c| opensh_sim::weather::levels_of(&c).fog)
}

/// The weather at the player's boat the enemy's air sessions fly into (wind, rain, the
/// cloud deck); calm and clear without a dynamic weather.
pub fn air_weather(state: &SimState) -> opensh_campaign::air::AirWeather {
    let Some(player) = state.player() else {
        return Default::default();
    };
    opensh_sim::weather::conditions_at(state, state.bodies[player.index()].position).map_or(
        Default::default(),
        |c| opensh_campaign::air::AirWeather {
            wind: c.wind_speed,
            precip: c.precip_intensity,
            deck: c.deck,
        },
    )
}

/// The wind speed (m/s) of the weather at the player's boat; 0 without a dynamic weather.
pub fn wind_speed(state: &SimState) -> f64 {
    let Some(player) = state.player() else {
        return 0.0;
    };
    opensh_sim::weather::conditions_at(state, state.bodies[player.index()].position)
        .map_or(0.0, |c| c.wind_speed)
}

/// A torpedo an AI U-boat fired, followed until it ends.
#[derive(Debug, Clone, Copy)]
struct AiTorpedo {
    torpedo: UnitId,
    boat: UnitId,
    last: DVec3,
}

/// The campaign's data an update reads ([`WorldRun::update`]): the layers, the files and
/// the unit classes.
#[derive(Clone, Copy)]
pub struct CampaignData<'a> {
    /// The campaign's layers.
    pub campaign: &'a Campaign,
    /// The data files.
    pub vfs: &'a Vfs,
    /// The unit classes.
    pub catalog: &'a UnitCatalog,
}

impl std::fmt::Debug for CampaignData<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CampaignData").finish_non_exhaustive()
    }
}

/// Counts of what the world did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WorldStats {
    /// Patrol aircraft launched at the boat.
    pub aircraft: usize,
    /// Land sites added.
    pub land_sites: usize,
    /// Contact reports received.
    pub reports: usize,
    /// Intercept orders given.
    pub orders: usize,
    /// Supplies taken (tankers and ports).
    pub supplies: usize,
}

/// The world's part of a patrol.
pub struct WorldRun {
    cover: AirCover,
    texts: WorldTexts,
    land: LandCatalog,
    rules: ResupplyRules,
    /// Air sessions.
    pub patrols: AirPatrols,
    /// Aircraft of the air sessions in play, with their distance from the boat at the last
    /// update (map metres).
    pub aircraft: Vec<(UnitId, f64)>,
    /// Report clock.
    pub reports: ContactReports,
    /// Generated orders.
    pub orders: WorldOrders,
    /// Resupply state.
    pub resupply: ResupplyState,
    /// The other U-boats' attacks (abstract and in the simulation) and the ships gone.
    pub attacks: BoatAttacks,
    /// Messages (time, text), oldest first.
    pub log: Vec<(CampaignTime, String)>,
    /// Counts.
    pub stats: WorldStats,
    /// The home base or foreign port the boat is docked at (the patrol may end there).
    port: Option<String>,
    /// That port is a foreign one (a secret supply point), not a home base.
    port_foreign: bool,
    /// The friendly boats of the last report scan.
    friends: Vec<FriendlyBoat>,
    /// The contact reports heard while they stand (the data's decay times), for stock's
    /// "Report contacts" (not saved: a loaded patrol starts with none).
    heard: Vec<world::ContactReport>,
    /// Pack boats brought into the bubble (names).
    pack_spawned: Vec<String>,
    /// AI torpedoes running.
    ai_torpedoes: Vec<AiTorpedo>,
    /// Ships an AI torpedo struck, and the boat (not the player's kills).
    struck: Vec<(UnitId, UnitId)>,
    /// Each AI boat's last shot (simulation seconds).
    last_shot: HashMap<UnitId, f64>,
    /// The fog level at the boat at the last update ([`fog_level`]).
    fog: i64,
    /// The wind at the boat at the last update ([`wind_speed`]; the packs' storm rule).
    wind: f64,
    /// The weather at the boat for the air sessions at the last update ([`air_weather`]).
    air_weather: opensh_campaign::air::AirWeather,
    /// An enemy had the boat detected at the last update (the air strike increase comes
    /// once per detection).
    detected: bool,
    /// When the player's last contact report went out.
    last_player_report: Option<CampaignTime>,
    /// When headquarters answers the player's last contact report.
    report_reply: Option<CampaignTime>,
    /// The line of that answer: the acknowledgement (4196) or, in the packs, "Error in
    /// transmission!" for a lost report (4836).
    reply_id: u32,
    /// Where the patrol started, and whether the boat has left it ([`LEFT_START_M`]).
    start_at: Option<WorldPos>,
    left_start: bool,
    /// The profile's switches.
    world_rules: world::WorldRules,
    /// Class tonnage (unit cfg `Displacement`).
    tonnage: HashMap<String, f64>,
    next_report: f64,
    seed: u64,
}

impl std::fmt::Debug for WorldRun {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WorldRun")
            .field("stats", &self.stats)
            .field("aircraft", &self.aircraft.len())
            .finish()
    }
}

impl WorldRun {
    /// The world of a patrol with `seed`, messages in `lang`, under the data set's switches
    /// (`crate::profile::SetRules::world`): intercept orders, wolfpacks, the other boats'
    /// kill reports, the least interval between the player's contact reports, fog grounding
    /// the air bases, the U-tanker rules.
    pub fn new(
        vfs: &Vfs,
        campaign: &Campaign,
        seed: u64,
        lang: &str,
        rules: world::WorldRules,
    ) -> Self {
        let contacts = world::RadioContacts::load(vfs);
        let mut reports = ContactReports::new(seed);
        reports.contacts = contacts;
        let mut orders = WorldOrders::new(seed);
        orders.contacts = contacts;
        orders.intercept = rules.intercept_orders;
        orders.packs = rules.wolfpacks;
        if rules.wolfpacks {
            // The open-sea rule of the packs' wolfpacks (`Map1`'s land mask).
            orders.sea = world::OpenSea::load(vfs);
        }
        let mut patrols = AirPatrols::new(seed);
        patrols.grounding_fog_level = rules.grounding_fog_level;
        let mut attacks = BoatAttacks::new(seed);
        attacks.rules.meet_m = contacts.long_range_m;
        attacks.rules.sizes = contacts.sizes;
        WorldRun {
            cover: AirCover::load(vfs, campaign),
            texts: WorldTexts::load(vfs, lang),
            land: LandCatalog::build(vfs),
            rules: ResupplyRules {
                pack_tanker: rules.pack_tanker,
                ..ResupplyRules::default()
            },
            patrols,
            aircraft: Vec::new(),
            reports,
            orders,
            resupply: ResupplyState::new(seed),
            attacks,
            log: Vec::new(),
            stats: WorldStats::default(),
            port: None,
            port_foreign: false,
            friends: Vec::new(),
            heard: Vec::new(),
            pack_spawned: Vec::new(),
            ai_torpedoes: Vec::new(),
            struck: Vec::new(),
            last_shot: HashMap::new(),
            fog: 0,
            wind: 0.0,
            air_weather: Default::default(),
            detected: false,
            last_player_report: None,
            report_reply: None,
            reply_id: world::text_ids::REPORT_ACKNOWLEDGED,
            start_at: None,
            left_start: false,
            world_rules: rules,
            tonnage: HashMap::new(),
            next_report: 0.0,
            seed,
        }
    }

    /// The classes the world itself may spawn beside the campaign's traffic on `date`
    /// (`YYYYMMDD`): the anti-submarine aircraft of the air bases' and carriers' squadrons
    /// of the day (the only ones the air cover sends) and the friendly boats of the last
    /// report scan (the pack boats). A patrol reads them ahead (`super::prefetch`).
    pub fn spawn_classes(&self, date: u32) -> BTreeSet<&str> {
        let cover = &self.cover;
        let carriers = cover.carriers.values().flat_map(|lists| {
            lists
                .iter()
                .filter(|g| g.start <= date && date <= g.end)
                .map(|g| g.squadrons.as_slice())
        });
        let mut out: BTreeSet<&str> = cover
            .bases
            .iter()
            .map(|b| b.squadrons_on(date))
            .chain(carriers)
            .flatten()
            .filter_map(|s| cover.types.get(&s.class.to_ascii_lowercase()))
            .filter(|t| t.anti_submarine)
            .map(|t| t.class.as_str())
            .collect();
        out.extend(self.friends.iter().map(|f| f.class.as_str()));
        out
    }

    /// Whether headquarters' report scan runs at an update at simulation second `at`.
    pub fn report_due(&self, at: f64) -> bool {
        at >= self.next_report
    }

    /// The data set's switches this world runs under.
    pub fn rules(&self) -> &world::WorldRules {
        &self.world_rules
    }

    /// The home base or foreign port the boat is docked at, if any.
    pub fn port(&self) -> Option<&str> {
        self.port.as_deref()
    }

    /// The port the boat is docked at is a foreign one, not a home base.
    pub fn port_foreign(&self) -> bool {
        self.port_foreign
    }

    /// The friendly boats of the last report scan.
    pub fn friends(&self) -> &[FriendlyBoat] {
        &self.friends
    }

    fn class_tonnage(&mut self, vfs: &Vfs, catalog: &UnitCatalog, class: &str) -> f64 {
        if let Some(t) = self.tonnage.get(class) {
            return *t;
        }
        let t = super::career::class_figures(vfs, catalog, class).tonnage;
        self.tonnage.insert(class.to_string(), t);
        t
    }

    fn say(&mut self, t: CampaignTime, text: String) {
        tracing::info!("campaign world: {text}");
        self.log.push((t, text));
    }

    /// The generated objectives (line, done).
    pub fn objectives(&self) -> Vec<(String, bool)> {
        self.orders.objectives(&self.texts)
    }

    /// A land group entered: its defences become land sites.
    pub fn land_entered(&mut self, state: &mut SimState, vfs: &Vfs, group: &SpawnGroup, date: u32) {
        if group.category != GroupCategory::Land {
            return;
        }
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let specs = world::site_specs(group, origin);
        if specs.is_empty() {
            return;
        }
        let added = opensh_sim::land::add_sites(state, vfs, &self.land, date, &specs);
        if !added.is_empty() {
            tracing::info!(
                "campaign land group {}: {} defence sites",
                group.name,
                added.len()
            );
        }
        self.stats.land_sites += added.len();
    }

    /// A group left: its land sites go.
    pub fn group_left(&mut self, state: &mut SimState, key: opensh_campaign::GroupKey) {
        opensh_sim::land::remove_group(state, pack_key(key));
    }

    /// One update at campaign time `t` with the boat at `centre`: air sessions, reports
    /// and orders given, the other boats' attacks (`in_bubble`: the groups the simulation
    /// runs, [`pack_key`]s), docking. Then call [`Self::update_orders`].
    pub fn update(
        &mut self,
        state: &mut SimState,
        data: CampaignData,
        t: CampaignTime,
        centre: GeoPos,
        radius_m: f64,
        in_bubble: &BTreeSet<u64>,
    ) {
        let CampaignData {
            campaign,
            vfs,
            catalog,
        } = data;
        let now = state.tick.seconds();
        let boat = WorldPos::from_geo(centre);
        self.fog = fog_level(state);
        self.wind = wind_speed(state);
        self.air_weather = air_weather(state);
        // The enemy detecting the boat raises its air strike probability (*data*:
        // `AirStrike.cfg` `Enemy Air Strike Probability Increase on Player Detection`),
        // once per detection.
        let detected = opensh_sim::attention::player_detected(state);
        if detected && !self.detected {
            self.patrols.player_detected(&self.cover, PLAYER_SIDE);
        }
        self.detected = detected;
        if self.report_reply.is_some_and(|due| t >= due) {
            self.report_reply = None;
            let line = self.texts.text(self.reply_id);
            self.say(t, super::career::hq_line(&self.texts, &line));
        }
        self.air(state, vfs, catalog, t, boat, radius_m);
        if now >= self.next_report {
            self.next_report = now + REPORT_INTERVAL;
            let reach = self.reports.contacts.reach_m();
            let groups = campaign.spawns_in(t, &Area::around(centre, reach), self.seed);
            let scan = self.reports.scan(&groups, t, boat, PLAYER_SIDE);
            let c = self.reports.contacts;
            let keep = c.important_decay_min.max(c.opportunity_decay_min);
            self.heard.retain(|r| ((t.0 - r.at.0) as f64) <= keep);
            self.heard.extend(scan.reports.iter().cloned());
            for r in &scan.reports {
                self.stats.reports += 1;
                let line = r.text(&self.texts);
                self.say(t, line);
                for e in self.orders.on_report(r, centre, &scan.friends, &self.texts) {
                    self.order_event(t, e);
                }
            }
            self.friends = scan.friends;
            self.abstract_attacks(vfs, catalog, &groups, t, in_bubble);
        }
        self.ai_fire(state);
        self.dock(state, campaign, vfs, t, centre);
        // Lying in port (a home base or a foreign port): the boat's harbour cue (GWX's
        // flag graph raises the flag on `UboatState InHarbor`).
        if let Some(player) = state.player() {
            opensh_sim::fittings::set_harbour(state, player, self.port.is_some());
        }
    }

    /// An AI boat's report of the convoy it shadows in the bubble
    /// (`opensh_sim::ai::boats`): heard as the other boats' radio reports, and headquarters'
    /// order and pack follow as for any report ([`WorldOrders::on_report`]).
    pub fn boat_report(&mut self, t: CampaignTime, centre: GeoPos, report: &world::ContactReport) {
        self.stats.reports += 1;
        self.heard.push(report.clone());
        let line = report.text(&self.texts);
        self.say(t, line);
        let friends = self.friends.clone();
        for e in self.orders.on_report(report, centre, &friends, &self.texts) {
            self.order_event(t, e);
        }
    }

    /// The player sent a radio message (a status, weather or grid request on the surface)
    /// from `centre`: the enemy's air strike probability rises (*data*: `AirStrike.cfg`
    /// `Enemy Air Strike Probability Increase on Radio Messages Sent`) and his direction
    /// finding sends the aircraft to where it was sent (the stock readme, §5.6;
    /// `AirPatrols::radio_fix`).
    pub fn radio_sent(&mut self, centre: GeoPos) {
        self.patrols
            .radio_message_sent_at(&self.cover, PLAYER_SIDE, WorldPos::from_geo(centre));
    }

    /// A player's contact report of `report` (`None`: nothing in sight to report), sent
    /// only `surfaced` and, in a set with a least interval between contact reports (the
    /// profile's), not sooner after the last one. The message goes out in the data's words
    /// ("Contact Reported. ...", 4195, then "Report sent!", 4811); headquarters' order and
    /// pack follow as for any report ([`WorldOrders::on_report`]), else headquarters
    /// answers within a few minutes (its acknowledgement, 4196;
    /// [`REPORT_REPLY_MIN`]). As a radio message it raises the enemy's air strike
    /// probability, as a contact report the friendly side's, whose aircraft then search at
    /// the reported ships (*data*: `AirStrike.cfg`; the observer, 2026-12-14).
    pub fn player_report(
        &mut self,
        t: CampaignTime,
        centre: GeoPos,
        report: Option<&world::ContactReport>,
        surfaced: bool,
    ) {
        let too_soon = self
            .world_rules
            .contact_report_interval_min
            .is_some_and(|m| {
                self.last_player_report
                    .is_some_and(|last| (t.minutes_since(last) as f64) < m)
            });
        let Some(report) = report.filter(|_| surfaced && !too_soon) else {
            let line = self.texts.text(world::text_ids::REPORT_FAILED);
            self.say(t, line);
            return;
        };
        self.patrols
            .radio_message_sent_at(&self.cover, PLAYER_SIDE, WorldPos::from_geo(centre));
        let message = report.player_text(&self.texts);
        self.say(t, message);
        let sent = self.texts.text(world::text_ids::REPORT_SENT);
        self.say(t, sent);
        let (lo, hi) = REPORT_REPLY_MIN;
        let k = (t.0 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ self.seed;
        let share = (k >> 11) as f64 / (1u64 << 53) as f64;
        let reply_at = t.plus_minutes(lo + share * (hi - lo));
        // The packs: a report may be lost; headquarters asks for it again (4836), and it
        // does not count against the least interval.
        if self.orders.report_lost(t) {
            self.reply_id = world::text_ids::TRANSMISSION_ERROR;
            self.report_reply = Some(reply_at);
            return;
        }
        self.last_player_report = Some(t);
        self.patrols
            .contact_report_sent(&self.cover, PLAYER_SIDE, report.position, report.ships);
        let friends = self.friends.clone();
        let events = self
            .orders
            .on_player_report(report, centre, &friends, &self.texts);
        if events.is_empty() {
            self.reply_id = world::text_ids::REPORT_ACKNOWLEDGED;
            self.report_reply = Some(reply_at);
        }
        for e in events {
            self.order_event(t, e);
        }
    }

    /// Stock's "Report contacts" (2905): the radio man names the nearest radio contact
    /// still standing, or that none was heard (`world::nearest_contact_line`); in a set
    /// without those lines he says nothing.
    pub fn nearest_contact(&mut self, t: CampaignTime, centre: GeoPos) {
        let near = world::nearest_radio_contact(
            &self.heard,
            t,
            WorldPos::from_geo(centre),
            &self.reports.contacts,
        );
        if let Some(line) = world::nearest_contact_line(&self.texts, near) {
            self.say(t, line);
        }
    }

    /// The other boats' attacks away from the player.
    fn abstract_attacks(
        &mut self,
        vfs: &Vfs,
        catalog: &UnitCatalog,
        groups: &[SpawnGroup],
        t: CampaignTime,
        in_bubble: &BTreeSet<u64>,
    ) {
        let pack = world::attacks::pack_at(&self.orders, t);
        let mut attacks = std::mem::take(&mut self.attacks);
        let friends = std::mem::take(&mut self.friends);
        let boats = world::Attackers {
            friends: &friends,
            pack: &pack,
        };
        let done = attacks.scan(
            groups,
            t,
            boats,
            |k| in_bubble.contains(&k),
            PLAYER_SIDE,
            |c| self.class_tonnage(vfs, catalog, c),
        );
        self.attacks = attacks;
        self.friends = friends;
        if self.world_rules.boat_kill_reports {
            for a in done {
                let line = a.text(&self.texts);
                self.say(t, line);
            }
        }
    }

    /// A ship of a campaign group (`group`, a [`pack_key`]) sank in the simulation: gone
    /// for good, and another boat's kill when its torpedo struck it.
    pub fn ship_sunk(
        &mut self,
        state: &SimState,
        vfs: &Vfs,
        catalog: &UnitCatalog,
        group: u64,
        id: UnitId,
        t: CampaignTime,
    ) {
        let u = &state.units[id.index()];
        let Some(&(_, boat)) = self.struck.iter().find(|(s, _)| *s == id) else {
            self.attacks.mark_gone(group, &u.name);
            return;
        };
        let class = state.class_of(id).name.clone();
        let tonnage = self.class_tonnage(vfs, catalog, &class);
        let ship = SunkShip {
            boat: state.units[boat.index()].name.clone(),
            group,
            name: u.name.clone(),
            class,
            tonnage,
            at: t,
        };
        let line = world::fill(
            &self.texts.text(world::text_ids::OWN_BOAT_KILL),
            &[
                ship.boat.clone(),
                ship.name.clone(),
                format!("{:.0}", ship.tonnage),
            ],
        );
        self.attacks.record(ship);
        if self.world_rules.boat_kill_reports {
            self.say(t, line);
        }
    }

    /// Follows the AI boats' torpedoes (call after every tick): one that ended beside a
    /// ship struck it.
    pub fn track_torpedoes(&mut self, state: &SimState) {
        if self.ai_torpedoes.is_empty() {
            return;
        }
        let mut ended = Vec::new();
        self.ai_torpedoes.retain_mut(|r| {
            let u = &state.units[r.torpedo.index()];
            if u.alive && !u.removed {
                r.last = state.bodies[r.torpedo.index()].position;
                return true;
            }
            ended.push(*r);
            false
        });
        for r in ended {
            let hit = state
                .units
                .iter()
                .enumerate()
                .filter(|(_, u)| u.kind == UnitKind::Ship && !u.removed)
                .map(|(i, _)| (i, horizontal_hypot(state.bodies[i].position - r.last)))
                .filter(|(_, d)| *d <= STRIKE_RADIUS_M)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = hit {
                let id = UnitId(i as u32);
                self.struck.retain(|(s, _)| *s != id);
                self.struck.push((id, r.boat));
            }
        }
    }

    /// The AI U-boats in the bubble fire at merchants in reach.
    fn ai_fire(&mut self, state: &mut SimState) {
        let now = state.tick.seconds();
        let boats: Vec<UnitId> = state
            .units
            .iter()
            .enumerate()
            .filter(|(_, u)| {
                u.alive
                    && !u.removed
                    && !u.player
                    && u.kind == UnitKind::Submarine
                    && u.side == Side::Axis
            })
            .map(|(i, _)| UnitId(i as u32))
            .filter(|id| !world::is_tanker(&state.class_of(*id).name))
            .filter(|id| {
                self.last_shot
                    .get(id)
                    .is_none_or(|l| now - l >= AI_SHOT_INTERVAL)
            })
            .collect();
        let mut events = Vec::new();
        for boat in boats {
            let Some((target, shot)) = aim(state, boat) else {
                continue;
            };
            if let Some(torpedo) = opensh_sim::weapons::fire(state, boat, &shot, &mut events) {
                self.last_shot.insert(boat, now);
                self.ai_torpedoes.push(AiTorpedo {
                    torpedo,
                    boat,
                    last: state.bodies[torpedo.index()].position,
                });
                tracing::info!(
                    "campaign: {} fires at {}",
                    state.units[boat.index()].name,
                    state.units[target.index()].name
                );
            }
        }
    }

    /// The arrived pack boats of the open order whose convoy the simulation runs come into
    /// the bubble beside it (`convoy_at`: the convoy's position and course, mission frame).
    pub fn spawn_pack(
        &mut self,
        state: &mut SimState,
        vfs: &Vfs,
        catalog: &UnitCatalog,
        t: CampaignTime,
        in_bubble: &BTreeSet<u64>,
        convoy_at: impl Fn(u64) -> Option<DVec3>,
    ) {
        let pack = world::attacks::pack_at(&self.orders, t);
        for (n, p) in pack.iter().enumerate() {
            if self.pack_spawned.contains(&p.name) || !in_bubble.contains(&p.group) {
                continue;
            }
            let Some(at) = convoy_at(p.group) else {
                continue;
            };
            let Some(class) = self
                .friends
                .iter()
                .find(|f| f.name == p.name)
                .map(|f| f.class.clone())
            else {
                continue;
            };
            self.pack_spawned.push(p.name.clone());
            let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
            let a = std::f64::consts::FRAC_PI_4 + n as f64 * std::f64::consts::FRAC_PI_2;
            let start = origin.offset(at + heading_vector(a) * PACK_SPAWN_M);
            let goal = origin.offset(at);
            let [long, lat, _] = start.to_mission();
            let [glong, glat, _] = goal.to_mission();
            let heading = (a.to_degrees() + 180.0).rem_euclid(360.0);
            let unit = opensh_sim::mission::mis::MisUnit {
                section: format!("Campaign pack {}", p.name),
                name: p.name.clone(),
                class,
                type_code: 200,
                origin: PLAYER_ORIGIN.into(),
                side: PLAYER_SIDE,
                long,
                lat,
                heading_deg: heading,
                speed_kn: 8.0,
                crew_rating: opensh_sim::mission::mis::DEFAULT_CREW_RATING,
                waypoints: vec![opensh_sim::mission::mis::MisWaypoint {
                    long: glong,
                    lat: glat,
                    speed_kn: 8.0,
                    ..Default::default()
                }],
                ..Default::default()
            };
            let group = opensh_sim::mission::mis::MisGroup {
                name: format!("Pack {}", p.name),
                command_unit_name: p.name.clone(),
                units: vec![unit],
                start_radius_km: 0.0,
                category: 0,
            };
            let (ids, _) = mission::spawn_group(state, vfs, catalog, &group, t.date_code());
            if !ids.is_empty() {
                tracing::info!("campaign: pack boat {} joins at its convoy", p.name);
            }
        }
    }

    /// The open order at `t` with the boat at `centre`: `group_at` gives the ordered
    /// group's position now (`None`: gone).
    pub fn update_orders(
        &mut self,
        t: CampaignTime,
        centre: GeoPos,
        group_at: impl Fn(u64) -> Option<WorldPos>,
    ) {
        let boat = WorldPos::from_geo(centre);
        let events = self
            .orders
            .update(t, boat, &group_at, self.weather(), &self.texts);
        for e in events {
            self.order_event(t, e);
        }
    }

    /// The weather at the boat as the pack's rules read it.
    fn weather(&self) -> world::AtBoat {
        world::AtBoat {
            fog_level: self.fog,
            wind: self.wind,
        }
    }

    fn order_event(&mut self, t: CampaignTime, e: world::OrderEvent) {
        use world::OrderEvent;
        let text = match e {
            OrderEvent::Answered => return,
            OrderEvent::Issued(s) => {
                self.stats.orders += 1;
                s
            }
            OrderEvent::Pack(s) => super::career::hq_line(&self.texts, &s),
            OrderEvent::Done(s) => {
                world::fill(&self.texts.text(world::text_ids::OWN_OBJECTIVE_DONE), &[s])
            }
            OrderEvent::Failed(s) => world::fill(
                &self.texts.text(world::text_ids::OWN_OBJECTIVE_FAILED),
                &[s],
            ),
        };
        self.say(t, text);
    }

    /// Air sessions: launches at the boat; aircraft far away or gone are taken out.
    fn air(
        &mut self,
        state: &mut SimState,
        vfs: &Vfs,
        catalog: &UnitCatalog,
        t: CampaignTime,
        boat: WorldPos,
        radius_m: f64,
    ) {
        let carriers = carriers_at_sea(state, &self.cover);
        self.patrols.fog_level = self.fog;
        self.patrols.weather = self.air_weather;
        let launches =
            self.patrols
                .update_with_carriers(&self.cover, t, boat, PLAYER_SIDE, &carriers);
        for launch in launches {
            let (ids, _) =
                mission::spawn_group(state, vfs, catalog, &launch.to_mis_group(), t.date_code());
            let planes: Vec<UnitId> = ids
                .into_iter()
                .filter(|id| state.units[id.index()].kind == UnitKind::Aircraft)
                .collect();
            if planes.is_empty() {
                continue;
            }
            if let Some(c) = launch.carrier {
                for &p in &planes {
                    state.air.set_carrier(p, UnitId(c));
                }
            }
            tracing::info!(
                "campaign air patrol: {} from {} ({:.0} km)",
                launch.class,
                launch.base.name,
                launch.base.position.horizontal_distance(boat) / 1000.0
            );
            self.stats.aircraft += planes.len();
            self.aircraft
                .extend(planes.into_iter().map(|id| (id, f64::INFINITY)));
        }
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let leave = radius_m * opensh_campaign::LEAVE_FACTOR;
        // An aircraft flies in from its base far away: it goes only when it is beyond the
        // leave radius and flying away (home, or searching elsewhere).
        let mut far = Vec::new();
        self.aircraft.retain_mut(|(id, last)| {
            let u = &state.units[id.index()];
            if !u.alive || u.removed {
                return false;
            }
            let d = origin
                .offset(state.bodies[id.index()].position)
                .horizontal_distance(boat);
            let receding = d > *last;
            *last = d;
            if d > leave && receding {
                far.push(*id);
                return false;
            }
            true
        });
        mission::remove_units(state, &far);
    }

    /// Docking: the boat surfaced and stopped within reach of a supply point gets the dock
    /// prompt, then the supply runs [`world::resupply::SUPPLY_MINUTES`] and is handed over
    /// unless she moves off, dives or the enemy has her detected (the data's crew lines
    /// 4607–4611, 4615; `documentation/campaign/living-world.md`, "Resupply").
    fn dock(
        &mut self,
        state: &mut SimState,
        campaign: &Campaign,
        vfs: &Vfs,
        t: CampaignTime,
        centre: GeoPos,
    ) {
        let Some(player) = state.player() else {
            return;
        };
        let body = state.bodies[player.index()];
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let boat = origin.offset(body.position);
        let start = *self.start_at.get_or_insert(boat);
        if boat.horizontal_distance(start) > LEFT_START_M {
            self.left_start = true;
        }
        let surfaced = opensh_sim::physics::SubmarineParams::surfaced(&body);
        let points = self.supply_points_near(state, campaign, t, centre, surfaced);
        let distance = |p: &SupplyPoint| p.position.horizontal_distance(boat);
        let near = points
            .iter()
            .filter(|p| distance(p) <= p.kind.range_m())
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .cloned();
        let stopped = body.speed.abs() <= self.rules.max_speed_kn * KNOT;
        let beside = near.as_ref().filter(|_| stopped).map(|p| p.name.as_str());
        // Near a supply point at sea but not lying beside it: the crew says so, once.
        let approaching = points
            .iter()
            .filter(|p| p.kind.at_sea() && distance(p) <= world::resupply::APPROACH_M)
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .map(|p| p.name.clone());
        if self
            .resupply
            .ask_beside(approaching.as_deref(), beside.is_some())
        {
            let line = self.texts.text(world::text_ids::MOVE_BESIDE);
            self.say(t, line);
        }
        match self.resupply.operation_step(beside, self.detected, t) {
            world::OperationStep::Going => return,
            world::OperationStep::Interrupted => {
                let line = self.texts.text(world::text_ids::SUPPLY_INTERRUPTED);
                self.say(t, line);
                self.port = None;
                return;
            }
            world::OperationStep::Completed(name) => {
                if let Some(point) = points.iter().find(|p| p.name == name).cloned() {
                    self.hand_over(state, vfs, player, &point, t);
                }
                return;
            }
            world::OperationStep::Idle => {}
        }
        // The enemy near: no docking begins.
        let due = self.resupply.beside(beside.filter(|_| !self.detected), t);
        if self.resupply.docked_at.is_none() {
            self.port = None;
        }
        if !due {
            return;
        }
        if let Some(point) = near {
            self.begin_docking(state, player, &point, t);
        }
    }

    /// The supply points the boat may dock at (none while she is not `surfaced`): the
    /// ports and tenders of the campaign around `centre`, and the U-tankers of the
    /// simulation.
    fn supply_points_near(
        &self,
        state: &SimState,
        campaign: &Campaign,
        t: CampaignTime,
        centre: GeoPos,
        surfaced: bool,
    ) -> Vec<SupplyPoint> {
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let mut points: Vec<SupplyPoint> = if surfaced {
            supply_points(
                &campaign.spawns_in(t, &Area::around(centre, PORT_SCAN_M), self.seed),
                PLAYER_SIDE,
                PLAYER_ORIGIN,
            )
            .into_iter()
            .filter(|p| p.kind != DockKind::Tanker)
            // No prompt in the port the patrol starts from before the boat has left it.
            .filter(|p| self.left_start || !p.kind.ends_patrol())
            .collect()
        } else {
            Vec::new()
        };
        // U-tankers are units of the simulation.
        for (i, u) in state.units.iter().enumerate() {
            if surfaced
                && u.alive
                && !u.player
                && u.kind == UnitKind::Submarine
                && u.side == Side::Axis
                && world::is_tanker(&state.classes[u.class.0 as usize].name)
            {
                points.push(SupplyPoint {
                    name: u.name.clone(),
                    kind: DockKind::Tanker,
                    position: origin.offset(state.bodies[i].position),
                    origin: PLAYER_ORIGIN.into(),
                });
            }
        }
        points
    }

    /// Docking at `point` begins: the dock prompt, the port the patrol ends in, a
    /// tanker's refusal, else the crew's lines and the supply operation started.
    fn begin_docking(
        &mut self,
        state: &SimState,
        player: UnitId,
        point: &SupplyPoint,
        t: CampaignTime,
    ) {
        self.resupply.docked_at = Some(point.name.clone());
        if point.kind.ends_patrol() {
            self.port = Some(point.name.clone());
            self.port_foreign = point.kind == DockKind::ForeignPort;
        }
        let prompt = world::resupply::dock_prompt(&self.texts, &point.name);
        self.say(t, prompt);
        if point.kind == DockKind::Tanker {
            let boat_class = state.class_of(player).name.clone();
            let wind = opensh_sim::weather::wind_speed(state).unwrap_or(0.0);
            if let Err(why) =
                self.resupply
                    .tanker_check(&self.rules, t, wind, self.fog, &boat_class)
            {
                let text = why.text(&self.texts);
                self.say(t, text);
                return;
            }
        }
        let docking = self.texts.text(world::text_ids::DOCKING);
        self.say(t, docking);
        let transferring = self.texts.text(world::text_ids::TRANSFERRING);
        self.say(t, transferring);
        self.resupply.start_operation(&point.name, t);
    }

    /// The supply at `point` is complete: what it gives goes aboard.
    fn hand_over(
        &mut self,
        state: &mut SimState,
        vfs: &Vfs,
        player: UnitId,
        point: &SupplyPoint,
        t: CampaignTime,
    ) {
        let done = self.texts.text(world::text_ids::SUPPLY_COMPLETED);
        self.say(t, done);
        let date = t.date_code();
        if point.kind == DockKind::Tanker {
            let got = self.resupply.take_tanker(&self.rules, t);
            let text = match got.torpedoes {
                // The packs' U-tanker.
                Some(n) => {
                    let loaded = opensh_sim::supplies::top_up(
                        state, player, got.fuel, n as usize, got.repair,
                    ) as u32;
                    got.text(&self.texts, loaded)
                }
                // Stock's rule: everything back to the loadout but repairs.
                None => {
                    let loaded = opensh_sim::supplies::tanker_refill(state, player);
                    if got.ammunition {
                        opensh_sim::supplies::rearm_guns(vfs, state, player, date);
                    }
                    world::fill(
                        &self.texts.text(world::text_ids::OWN_SUPPLIED),
                        &[point.name.clone(), loaded.to_string()],
                    )
                }
            };
            self.say(t, text);
        } else {
            self.resupply.take_port();
            let loaded = opensh_sim::supplies::refit(state, player);
            opensh_sim::supplies::rearm_guns(vfs, state, player, date);
            let line = world::fill(
                &self.texts.text(world::text_ids::OWN_REFIT),
                &[point.name.clone(), loaded.to_string()],
            );
            self.say(t, line);
        }
        self.stats.supplies += 1;
    }

    /// Writes the world's patrol state under `key`.
    pub fn save(&self, s: &mut opensh_save::DocSection, key: &str) {
        use opensh_save::Persist;
        use opensh_save::persist::join;
        self.patrols.save(s, &join(key, "air"));
        self.last_player_report
            .save(s, &join(key, "last_player_report"));
        self.report_reply.save(s, &join(key, "report_reply"));
        self.reply_id.save(s, &join(key, "reply_id"));
        self.left_start.save(s, &join(key, "left_start"));
        let ids: Vec<(u32, f64)> = self.aircraft.iter().map(|(id, d)| (id.0, *d)).collect();
        ids.save(s, &join(key, "aircraft"));
        self.reports.save(s, &join(key, "reports"));
        self.orders.save(s, &join(key, "orders"));
        self.resupply.save(s, &join(key, "resupply"));
        self.attacks.save(s, &join(key, "attacks"));
        self.port.save(s, &join(key, "port"));
        self.pack_spawned.save(s, &join(key, "pack_spawned"));
        self.log.save(s, &join(key, "log"));
        let st = self.stats;
        [
            st.aircraft,
            st.land_sites,
            st.reports,
            st.orders,
            st.supplies,
        ]
        .save(s, &join(key, "stats"));
        self.next_report.save(s, &join(key, "next_report"));
    }

    /// Reads what [`Self::save`] wrote.
    pub fn load(
        &mut self,
        s: &opensh_save::DocSection,
        key: &str,
    ) -> Result<(), opensh_save::SaveError> {
        use opensh_save::Persist;
        use opensh_save::persist::join;
        self.patrols.load(s, &join(key, "air"))?;
        // Older saves have none.
        let _ = self
            .last_player_report
            .load(s, &join(key, "last_player_report"));
        let _ = self.report_reply.load(s, &join(key, "report_reply"));
        let _ = self.reply_id.load(s, &join(key, "reply_id"));
        let _ = self.left_start.load(s, &join(key, "left_start"));
        let mut ids: Vec<(u32, f64)> = Vec::new();
        ids.load(s, &join(key, "aircraft"))?;
        self.aircraft = ids.into_iter().map(|(id, d)| (UnitId(id), d)).collect();
        self.reports.load(s, &join(key, "reports"))?;
        self.orders.load(s, &join(key, "orders"))?;
        self.resupply.load(s, &join(key, "resupply"))?;
        self.attacks.load(s, &join(key, "attacks"))?;
        self.port.load(s, &join(key, "port"))?;
        self.pack_spawned.load(s, &join(key, "pack_spawned"))?;
        self.log.load(s, &join(key, "log"))?;
        let mut c = [0usize; 5];
        c.load(s, &join(key, "stats"))?;
        self.stats = WorldStats {
            aircraft: c[0],
            land_sites: c[1],
            reports: c[2],
            orders: c[3],
            supplies: c[4],
        };
        self.next_report.load(s, &join(key, "next_report"))
    }
}

/// The carriers afloat in the simulation as air bases (their class's `[AirGroup N]` lists,
/// [`AirCover::is_carrier`]): they launch patrols at the boat as the land air bases do,
/// from where they are, and recover them.
fn carriers_at_sea(state: &SimState, cover: &AirCover) -> Vec<opensh_campaign::air::CarrierAtSea> {
    if cover.carriers.is_empty() {
        return Vec::new();
    }
    let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
    state
        .units
        .iter()
        .enumerate()
        .filter(|(_, u)| u.alive && !u.removed && !u.player && u.kind == UnitKind::Ship)
        .filter_map(|(i, u)| {
            let class = &state.class_of(UnitId(i as u32)).name;
            cover
                .is_carrier(class)
                .then(|| opensh_campaign::air::CarrierAtSea {
                    unit: i as u32,
                    name: u.name.clone(),
                    class: class.clone(),
                    origin: String::new(),
                    side: match u.side {
                        Side::Allies => 1,
                        Side::Axis => 2,
                        Side::Neutral => 0,
                    },
                    position: origin.offset(state.bodies[i].position),
                    rating: opensh_sim::mission::mis::DEFAULT_CREW_RATING,
                })
        })
        .collect()
}

/// The nearest enemy merchant within [`AI_FIRE_RANGE_M`] of AI boat `boat` and a shot at
/// it from a loaded tube that can bear (lead for the target's course and speed).
fn aim(state: &SimState, boat: UnitId) -> Option<(UnitId, opensh_sim::weapons::Shot)> {
    use opensh_sim::state::ShipCategory;
    let b = state.bodies[boat.index()];
    let target = state
        .units
        .iter()
        .enumerate()
        .filter(|(i, u)| {
            u.alive
                && !u.removed
                && u.kind == UnitKind::Ship
                && u.side == Side::Allies
                && state.class_of(UnitId(*i as u32)).category() == ShipCategory::Merchant
        })
        .map(|(i, _)| {
            (
                UnitId(i as u32),
                horizontal_hypot(state.bodies[i].position - b.position),
            )
        })
        .filter(|(_, d)| *d <= AI_FIRE_RANGE_M)
        .min_by(|a, b| a.1.total_cmp(&b.1))?
        .0;
    let tb = state.bodies[target.index()];
    let tubes = state.weapons.tubes(boat);
    for t in tubes.iter().filter(|t| t.loaded.is_some()) {
        let Some(loaded) = state.weapons.loaded(boat, t.index) else {
            continue;
        };
        let Some((speed, range)) = loaded.params.setting(0) else {
            continue;
        };
        // Lead: the course that meets the target running straight on.
        let r = tb.position - b.position;
        let v = heading_vector(tb.heading) * tb.speed;
        let (rx, rz, vx, vz) = (r.x, r.z, v.x, v.z);
        let qa = vx * vx + vz * vz - speed * speed;
        let qb = 2.0 * (rx * vx + rz * vz);
        let qc = rx * rx + rz * rz;
        let disc = qb * qb - 4.0 * qa * qc;
        if qa.abs() < 1e-9 || disc < 0.0 {
            continue;
        }
        let tt = [
            (-qb - disc.sqrt()) / (2.0 * qa),
            (-qb + disc.sqrt()) / (2.0 * qa),
        ]
        .into_iter()
        .filter(|x| *x > 0.0)
        .fold(f64::INFINITY, f64::min);
        if !tt.is_finite() || tt * speed > range {
            continue;
        }
        let p = r + v * tt;
        let course = p.x.atan2(-p.z);
        let launch = if t.stern {
            b.heading + std::f64::consts::PI
        } else {
            b.heading
        };
        let off = (course - launch + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
            - std::f64::consts::PI;
        if off.abs() > loaded.params.max_gyro_angle {
            continue;
        }
        return Some((
            target,
            opensh_sim::weapons::Shot {
                tube: t.index,
                course,
                depth: AI_TORPEDO_DEPTH,
                speed_setting: 0,
                pattern: Default::default(),
                aim_run: None,
                pistol: Default::default(),
            },
        ));
    }
    None
}
