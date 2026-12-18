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

mod combat;
mod docking;
mod orders_air;
mod persist;
mod reports;

/// Game seconds between two report scans (ours; the report slots are hours to days long).
pub const REPORT_INTERVAL: f64 = 600.0;
/// The player's side code (Axis).
const PLAYER_SIDE: i64 = 2;
/// The player's country (the naval bases of the player's own country are home bases).
const PLAYER_ORIGIN: &str = "German";
/// Radius of the search for ports and supply ships around the boat (map metres).
const PORT_SCAN_M: f64 = 30_000.0;
/// An AI U-boat fires at a merchant this close (m). *Guess*: a close night attack.
const AI_FIRE_RANGE_M: f64 = 3000.0;
/// Seconds between two shots of one AI U-boat. *Guess*.
const AI_SHOT_INTERVAL: f64 = 600.0;
/// Running depth of an AI U-boat's torpedo (m). *Guess*: under a merchant's waterline.
const AI_TORPEDO_DEPTH: f64 = 3.0;
/// A torpedo that ends this close to a ship struck it (m). *Guess*: half a long hull.
const STRIKE_RADIUS_M: f64 = 120.0;

/// Minutes until headquarters asks for a lost contact report again ("Error in
/// transmission!", 4836; the packs' lost reports), least and most (rolled). *Ours*. The
/// answer to a report that got through follows twoteam/behaviour_spec_two_team.md 4.15 (A)
/// (`opensh_campaign::career::hq::contact_reply_delay`).
pub const REPORT_REPLY_MIN: (f64, f64) = (1.0, 5.0);
/// The boat must have been this far from where the patrol started before a home port
/// offers to dock (map metres; *ours*: no dock prompt at the start in port).
const LEFT_START_M: f64 = 5000.0;

/// How far a friendly naval base offers "Dock at" and the patrol's end, with no approach and
/// no speed limit (map metres; twoteam/behaviour_spec_two_team.md 4.4 (A): about 25 km).
pub const END_REACH_M: f64 = 25_000.0;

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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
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
    /// Counts changes of `heard` (the radio contact plot is posted when it moves).
    heard_revision: u64,
    /// The groups the boat's own sensors held lately: radio news of them is ignored
    /// ([`world::HeldGroups`], twoteam/crew_reports_spec_two_team.md 2.4 (A)).
    held: world::HeldGroups,
    /// A radio contact report about something within
    /// [`crate::compression_watch::RADIO_REPORT_RANGE_M`] of the boat came in since the
    /// last [`Self::take_radio_cut`] (it cuts the time compression once).
    radio_cut: bool,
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
    /// When headquarters answers the player's contact reports sent since its last answer
    /// (counted from the latest; twoteam/behaviour_spec_two_team.md 4.15 (A)).
    report_reply: Option<CampaignTime>,
    /// The line of that answer when no pack line is held: the acknowledgement (4196).
    reply_id: u32,
    /// The packs' line chosen when the latest report was sent (4.14 (A)), held until the
    /// answer; `None`: the acknowledgement.
    reply_text: Option<String>,
    /// When headquarters asks for a lost report again ("Error in transmission!", 4836).
    error_reply: Option<CampaignTime>,
    /// Where the patrol started, and whether the boat has left it ([`LEFT_START_M`]).
    start_at: Option<WorldPos>,
    left_start: bool,
    /// The base the end page offers "Dock at" now, and whether it is a foreign port
    /// ([`WorldRun::reach`]).
    reach: Option<(String, bool)>,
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
            // The reserve boats parked off the map wait for the packs.
            orders.set_reserve(campaign, PLAYER_SIDE);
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
            heard_revision: 0,
            held: world::HeldGroups::default(),
            radio_cut: false,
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
            reply_text: None,
            error_reply: None,
            start_at: None,
            left_start: false,
            reach: None,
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

    /// Notes the entries (`pack_key`s, with whether the group is a lone ship and whether
    /// the lookouts or radar hold it) the boat's own sensors hold at game second `now`:
    /// radio news of an entry whose sensor mark is under 90 s old is ignored
    /// ([`world::HeldGroups`]). Lookouts and radar hold an entry for the data's precise
    /// decay time, the hydrophone and the sonar alone for the imprecise one.
    pub fn note_held(&mut self, groups: impl IntoIterator<Item = (u64, bool, bool)>, now: f64) {
        let c = self.reports.contacts;
        for (group, single, precise) in groups {
            let decay = if precise {
                c.precise_decay_s
            } else {
                c.imprecise_decay_s
            };
            self.held.note(group, now, single, decay);
        }
    }

    /// The data set's switches this world runs under.
    pub fn rules(&self) -> &world::WorldRules {
        &self.world_rules
    }

    /// The home base or foreign port the boat is docked at, if any.
    pub fn port(&self) -> Option<&str> {
        self.port.as_deref()
    }

    /// The base the end page offers "Dock at" (surfaced, within [`END_REACH_M`]).
    pub fn reach(&self) -> Option<&str> {
        self.reach.as_ref().map(|r| r.0.as_str())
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

    /// A radio contact report heard with the boat at `boat`: one about something within
    /// [`crate::compression_watch::RADIO_REPORT_RANGE_M`] of the boat cuts the time
    /// compression once (twoteam/behaviour_spec_two_team.md 1.6 (A), measured from the
    /// boat: twoteam/crew_reports_spec_two_team.md 2.6 (A)).
    fn note_radio_report(&mut self, report: &world::ContactReport, boat: WorldPos) {
        // Only a report that creates a new entry of the contact plot cuts it; one that
        // refreshes an entry still standing, a stale one too, changes nothing
        // (twoteam/crew_reports_spec_two_team.md 2.6 (A)).
        let fresh =
            !world::plot_holds(&self.heard, report.group, report.at, &self.reports.contacts);
        if fresh
            && report.position.horizontal_distance(boat)
                <= crate::compression_watch::RADIO_REPORT_RANGE_M
        {
            self.radio_cut = true;
        }
    }

    /// The radio contact plot at `t`: the latest standing report of each group heard
    /// (`world::radio_plot`), for the navigation map.
    pub fn radio_plot(&self, t: CampaignTime) -> Vec<&world::ContactReport> {
        world::radio_plot(&self.heard, t, &self.reports.contacts)
    }

    /// Counts the changes of the reports heard ([`Self::radio_plot`] moves with it).
    pub fn heard_revision(&self) -> u64 {
        self.heard_revision
    }

    /// Whether a radio contact report came in near the boat since the last call (the
    /// simulation thread then cuts the compression to `RadioReport`, once).
    pub fn take_radio_cut(&mut self) -> bool {
        std::mem::take(&mut self.radio_cut)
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
        self.orders.conditions = world::PackConditions {
            wind: self.wind,
            at: centre,
        };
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
            let line = match self.reply_text.take() {
                Some(l) => l,
                None => self.texts.text(self.reply_id),
            };
            self.say(t, super::career::hq_line(&self.texts, &line));
        }
        if self.error_reply.is_some_and(|due| t >= due) {
            self.error_reply = None;
            let line = self.texts.text(world::text_ids::TRANSMISSION_ERROR);
            self.say(t, super::career::hq_line(&self.texts, &line));
        }
        self.air(state, vfs, catalog, t, boat, radius_m);
        if now >= self.next_report {
            self.next_report = now + REPORT_INTERVAL;
            let reach = self.reports.contacts.reach_m();
            let groups = campaign.spawns_in(t, &Area::around(centre, reach), self.seed);
            let mut scan = self.reports.scan(&groups, t, boat, PLAYER_SIDE);
            // News of a contact the boat's own sensors held in the last 90 s is ignored.
            self.held.filter(&mut scan.reports, now);
            let c = self.reports.contacts;
            let before = self.heard.len();
            // A heard report stands for its own kind's decay (never the sender's): the
            // plot's entries are gone once it has run out (twoteam/
            // crew_reports_spec_two_team.md 2.2 (A)).
            self.heard
                .retain(|r| ((t.0 - r.at.0) as f64) <= world::radio_decay_min(r.warship, &c));
            if self.heard.len() != before || !scan.reports.is_empty() {
                self.heard_revision += 1;
            }
            for r in &scan.reports {
                self.stats.reports += 1;
                self.note_radio_report(r, boat);
                let line = r.text(&self.texts);
                self.say(t, line);
                for e in self.orders.on_report(r, centre, &self.texts) {
                    self.order_event(t, e);
                }
            }
            // The entries stand from now on: later reports of them only refresh them.
            self.heard.extend(scan.reports.iter().cloned());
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
        if off.abs() > loaded.max_gyro {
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
