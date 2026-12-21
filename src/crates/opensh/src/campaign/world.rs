//! The living world of a campaign patrol (`documentation/campaign/living-world.md`, "The living world").
//! [`WorldRun`] rides on the
//! [`super::PatrolStreamer`] and runs at each streaming update:
//!
//! - **air patrols**: the air bases' and carriers' sessions ([`AirCover`], [`AirPatrols`])
//!   send aircraft at the boat and at the units of either side near her ([`air_targets`],
//!   [`mission::spawn_group`]); aircraft beyond the leave radius are taken out;
//! - **land defences**: the land groups streamed in become the simulation's land sites
//!   ([`opensh_sim::land`]), taken out when the group leaves;
//! - **contact reports, orders and the pack** every [`REPORT_INTERVAL`]: headquarters' and
//!   friendly boats' reports, the intercept order and its pack ([`opensh_campaign::world`]);
//! - **resupply**: a U-tanker that is the end page's base (within [`END_REACH_M`], known by
//!   class and type) supplies the surfaced boat when the player picks the end page's
//!   "Continue mission" ([`WorldRun::continue_mission`]); stopped in a friendly
//!   or supply port the boat is offered the dock prompt. Docked at a home base or a foreign
//!   port, [`WorldRun::port`] names it: a career patrol may end there ("Dock at", the board's
//!   request, `super::career`); "Continue mission" goes on, refitted only with OpenSH's own
//!   extra `mid_patrol_refit` (off in Faithful), under which a supply ship alongside refits
//!   the boat too;
//! - **other U-boats attacking** ([`opensh_campaign::world::attacks`]): away from the boat
//!   abstractly at each report scan; in the tactical bubble the friendly boats of the
//!   streamed groups, and the pack boats brought in beside an ordered convoy, fire torpedoes
//!   at merchants in reach ([`opensh_sim::weapons::fire`]); a ship one of their torpedoes
//!   struck is that boat's kill, not the player's;
//! - **the groups in play unit by unit** ([`stragglers`]): what the player holds never
//!   leaves play, units fallen out of their group stream on their own, and a damaged unit
//!   keeps its damage while out of play;
//! - **OpenSH's living-world extras** (off in Faithful): an attacked convoy takes the branch
//!   of its route that leads away from the attack (`convoy_reroute`,
//!   [`WorldRun::convoy_reroutes`]), and a sighting of the boat raises the air sessions'
//!   chance in her area for some days (`reactive_air_cover`, [`air_sighting_boost`]).
//!
//! Messages go to [`WorldRun::log`] (and a career patrol's radio log).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use glam::DVec3;
use opensh_campaign::world::{
    self, BoatAttacks, ContactReports, DockKind, FriendlyBoat, ResupplyRules, ResupplyState,
    SunkShip, SupplyPoint, WorldOrders, WorldTexts, pack_key, supply_points,
};
use opensh_campaign::{
    AirCover, AirPatrols, Area, Campaign, CampaignTime, GroupCategory, GroupKey, Reroutes,
    SpawnGroup,
};
use opensh_core::angle::{heading_vector, horizontal_hypot};
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_core::units::KNOT;
use opensh_sim::data::UnitCatalog;
use opensh_sim::land::LandCatalog;
use opensh_sim::mission;
use opensh_sim::state::{ClassParams, Side, UnitKind};
use opensh_sim::{SimState, UnitId};
use opensh_vfs::Vfs;

mod combat;
mod docking;
mod orders_air;
mod persist;
mod reports;
mod stragglers;

pub use stragglers::{
    GroupsInPlay, Straggler, group_of, groups_with_units, held_units, in_play, report_units,
    straggle_rule,
};

/// Game seconds between two report scans (ours; the report slots are hours to days long).
pub const REPORT_INTERVAL: f64 = 600.0;
/// The player's side code (Axis).
pub(super) const PLAYER_SIDE: i64 = 2;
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

/// The boat must have been this far from where the patrol started before a home port
/// offers to dock (map metres; *ours*: no dock prompt at the start in port).
pub(crate) const LEFT_START_M: f64 = 5000.0;

/// How far a friendly naval base offers "Dock at" and the patrol's end, with no approach and
/// no speed limit (map metres; about 25 km).
pub const END_REACH_M: f64 = 25_000.0;

/// The mission fog level (0 none, 1 light, 2 medium, 3 heavy, the heaviest fog a U-tanker
/// refuses in) of the weather at the player's boat as it is now
/// (`opensh_sim::weather::fog_level_at`, the level the pack's eyes read too); 0 without a
/// player.
pub fn fog_level(state: &SimState) -> i64 {
    let Some(player) = state.player() else {
        return 0;
    };
    opensh_sim::weather::fog_level_at(state, state.bodies[player.index()].position)
}

/// The weather at the player's boat for the air sessions' weather option (wind, rain, the
/// cloud deck; `opensh_campaign::air::AirSessionOptions::weather`); calm and clear without
/// a dynamic weather.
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

/// OpenSH's opt-in rules of the air sessions from the fidelity setting: the weather term
/// (`campaign_air_weather`), the take-off delay (`campaign_air_takeoff_delay`) and the
/// direction-finding fix (`campaign_air_direction_finding`), each an extra (off in
/// Faithful). Strikes at reported ships have no switch and stay off.
pub fn air_options(
    fidelity: &opensh_sim::fidelity::Fidelity,
) -> opensh_campaign::air::AirSessionOptions {
    use opensh_sim::fidelity::Switch;
    opensh_campaign::air::AirSessionOptions {
        weather: fidelity.on(Switch::CampaignAirWeather),
        takeoff_delay: fidelity.on(Switch::CampaignAirTakeoffDelay),
        direction_finding: fidelity.on(Switch::CampaignAirDirectionFinding),
        report_strikes: false,
    }
}

/// OpenSH's reactive air cover from the fidelity setting and the tunables: with the extra
/// `reactive_air_cover` (off in Faithful) a sighting of the boat multiplies the air
/// sessions' chance in her area by `air.sighting_boost`, falling back to 1 over
/// `air.sighting_decay_days` (`opensh_campaign::air::SightingBoost`); `None` without it.
pub fn air_sighting_boost(state: &SimState) -> Option<opensh_campaign::air::SightingBoost> {
    use opensh_sim::fidelity::Switch;
    use opensh_sim::tunables::Tunable;
    state
        .fidelity
        .on(Switch::ReactiveAirCover)
        .then(|| opensh_campaign::air::SightingBoost {
            factor: state.tunables.get(Tunable::AirSightingBoost),
            decay_days: state.tunables.get(Tunable::AirSightingDecayDays),
        })
}

/// What OpenSH's extra `convoy_reroute` watches ([`WorldRun::convoy_reroutes`]; saved when it
/// holds anything, so a Faithful patrol's save is as without it).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct RerouteWatch {
    /// The extra is on (set at each update; not saved).
    #[serde(skip)]
    on: bool,
    /// The attacks counted on each group ([`world::pack_key`]) at the last update: its
    /// ships sunk and, while in play, the torpedo hits on its formation.
    seen: BTreeMap<u64, usize>,
    /// The player's contact reports since the last update: the group and where it was
    /// reported.
    reports: Vec<(u64, WorldPos)>,
    /// The campaign's reroutes (`Campaign::reroutes`).
    table: Reroutes,
}

impl RerouteWatch {
    /// Nothing watched or rerouted (not saved then).
    pub fn is_idle(&self) -> bool {
        self.seen.is_empty() && self.reports.is_empty() && self.table.is_empty()
    }

    /// The groups attacked since the last count: those whose count of attacks (`counts`, by
    /// group) rose. The counts are kept for the next time; a count that fell (a formation's
    /// hits gone with it out of play) counts on from there.
    fn attacked(&mut self, counts: &BTreeMap<u64, usize>) -> Vec<u64> {
        let rose = counts
            .iter()
            .filter(|&(k, &n)| n > self.seen.get(k).copied().unwrap_or(0))
            .map(|(&k, _)| k)
            .collect();
        self.seen = counts
            .iter()
            .filter(|&(_, &n)| n > 0)
            .map(|(&k, &n)| (k, n))
            .collect();
        rose
    }
}

/// The side code of a simulation side (1 Allies, 2 Axis, 0 neutral).
pub(super) fn side_code(side: Side) -> i64 {
    match side {
        Side::Allies => 1,
        Side::Axis => 2,
        Side::Neutral => 0,
    }
}

/// The air sessions' targets near the player's boat besides her: every live ship and
/// submarine within [`opensh_campaign::air::TARGET_RADIUS_M`] of her (3D), of either side,
/// that stands alone or leads its group (the convoy's guide; a group whose guide is gone is
/// led by its first live member, *ours*), with its group's size: not aircraft, torpedoes,
/// land sites or props that are no contacts (*reference*).
pub fn air_targets(state: &SimState) -> Vec<opensh_campaign::air::AirTarget> {
    use opensh_campaign::air::{AirTarget, TARGET_RADIUS_M, TargetKind};
    let Some(player) = state.player() else {
        return Vec::new();
    };
    let boat = state.bodies[player.index()].position;
    let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
    let kind_of = |i: usize| -> Option<TargetKind> {
        let u = &state.units[i];
        if !u.alive || u.removed || u.player {
            return None;
        }
        match (&state.class_of(UnitId(i as u32)).params, u.kind) {
            (ClassParams::Submarine(p), UnitKind::Submarine) if p.ship.contact => {
                Some(TargetKind::Submarine)
            }
            (ClassParams::Ship(p), UnitKind::Ship) if p.contact => {
                Some(TargetKind::Ship(p.unit_type))
            }
            _ => None,
        }
    };
    // Each group's live members and its first one.
    let mut groups: BTreeMap<u32, (u32, usize)> = BTreeMap::new();
    for i in (0..state.units.len()).filter(|&i| kind_of(i).is_some()) {
        if let Some(c) = state.convoy.convoy_of(UnitId(i as u32)) {
            groups.entry(c.0).or_insert((0, i)).0 += 1;
        }
    }
    let mut out = Vec::new();
    for i in 0..state.units.len() {
        let Some(kind) = kind_of(i) else {
            continue;
        };
        let id = UnitId(i as u32);
        let group = match state.convoy.convoy_of(id) {
            None => 1,
            Some(c) => {
                let (n, first) = groups[&c.0];
                let leader = state
                    .convoy
                    .leader(c)
                    .filter(|l| kind_of(l.index()).is_some());
                if leader.map_or(first != i, |l| l != id) {
                    continue;
                }
                n
            }
        };
        let position = state.bodies[i].position;
        if (position - boat).length() > TARGET_RADIUS_M {
            continue;
        }
        out.push(AirTarget {
            key: id.0,
            at: origin.offset(position),
            side: side_code(state.units[i].side),
            kind,
            group,
        });
    }
    out
}

/// The wind speed (m/s) of the weather at the player's boat; 0 without a dynamic weather.
pub fn wind_speed(state: &SimState) -> f64 {
    let Some(player) = state.player() else {
        return 0.0;
    };
    opensh_sim::weather::conditions_at(state, state.bodies[player.index()].position)
        .map_or(0.0, |c| c.wind_speed)
}

/// A torpedo an AI U-boat fired, followed until it ends (saved with the world's patrol
/// state, [`WorldRun::saved`]).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct AiTorpedo {
    /// The torpedo's unit.
    torpedo: UnitId,
    /// The boat that fired it.
    boat: UnitId,
    /// Where it was at the last tick (mission frame).
    last: DVec3,
}

impl Default for AiTorpedo {
    /// No unit: a saved torpedo missing its keys is dropped at the load's check
    /// ([`WorldRun::track_torpedoes`]).
    fn default() -> Self {
        AiTorpedo {
            torpedo: UnitId(u32::MAX),
            boat: UnitId(u32::MAX),
            last: DVec3::ZERO,
        }
    }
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
    /// Aircraft the air sessions launched (at the boat and at the units near her).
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
    /// The boat docks at ports and takes supplies (a patrol); off around a single mission,
    /// which ends in no port (*reference*).
    pub docks: bool,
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
    /// ([`world::HeldGroups`]; `documentation/campaign/living-world.md`).
    held: world::HeldGroups,
    /// A radio contact report about something within
    /// [`crate::compression_watch::RADIO_REPORT_RANGE_M`] of the boat came in since the
    /// last [`Self::take_radio_cut`] (it cuts the time compression once).
    radio_cut: bool,
    /// Pack boats brought into the bubble (names).
    pack_spawned: Vec<String>,
    /// AI torpedoes running (saved).
    ai_torpedoes: Vec<AiTorpedo>,
    /// Ships an AI torpedo struck, and the boat (not the player's kills; saved).
    struck: Vec<(UnitId, UnitId)>,
    /// Each AI boat's last shot (simulation seconds; saved).
    last_shot: HashMap<UnitId, f64>,
    /// AI shots waiting for their tube's door to open, (boat, tube): the torpedo is
    /// followed from its launch a few seconds later ([`Self::track_torpedoes`]; saved, as
    /// the simulation saves the waiting shot).
    waiting_shots: Vec<(UnitId, u8)>,
    /// A save was just loaded: the next [`Self::track_torpedoes`] first drops the AI
    /// torpedoes and struck ships the restored simulation no longer holds.
    check_loaded: bool,
    /// The fog level at the boat at the last update ([`fog_level`]; the U-tanker's weather
    /// rule).
    fog: i64,
    /// The wind at the boat at the last update ([`wind_speed`]; the packs' storm rule and the
    /// U-tanker's weather rule).
    wind: f64,
    /// The weather at the boat for the air sessions at the last update ([`air_weather`]).
    air_weather: opensh_campaign::air::AirWeather,
    /// An enemy had the boat detected at the last update (the air strike increase comes
    /// once per detection).
    detected: bool,
    /// When the player's last contact report went out.
    last_player_report: Option<CampaignTime>,
    /// When headquarters answers the player's contact reports sent since its last answer
    /// (counted from the latest).
    report_reply: Option<CampaignTime>,
    /// The line of that answer when no pack line is held: the acknowledgement (4196).
    reply_id: u32,
    /// The packs' line chosen when the latest report was sent, held until the
    /// answer; `None`: the acknowledgement.
    reply_text: Option<String>,
    /// Where the patrol started, and whether the boat has left it ([`LEFT_START_M`]).
    start_at: Option<WorldPos>,
    left_start: bool,
    /// The base the end page offers "Dock at" now, and whether it is a foreign port
    /// ([`WorldRun::reach`]; never a U-tanker).
    reach: Option<(String, bool)>,
    /// The U-tanker that is the end page's base now: it supplies the boat when the player
    /// continues the patrol ([`WorldRun::continue_mission`]; found again at each update).
    end_tanker: Option<SupplyPoint>,
    /// The profile's switches.
    world_rules: world::WorldRules,
    /// Class tonnage (unit cfg `Displacement`).
    tonnage: HashMap<String, f64>,
    /// The units in play split off their groups ([`stragglers`]).
    stragglers: Vec<Straggler>,
    /// The damage of the units out of play ([`world::CarriedDamage`]).
    carried: world::CarriedDamage,
    /// The extra `convoy_reroute`'s attacks and reroutes ([`Self::convoy_reroutes`]).
    reroute: RerouteWatch,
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
        if let Some(range) = rules.pack_reports {
            orders.rules.reports = range;
        }
        if rules.wolfpacks {
            // The open-sea rule of the packs' wolfpacks (`Map1`'s land mask).
            orders.sea = world::OpenSea::load(vfs);
            // The reserve boats parked off the map wait for the packs.
            orders.set_reserve(campaign, PLAYER_SIDE);
        }
        let mut patrols = AirPatrols::new(seed);
        patrols.grounding_fog_level = rules.grounding_fog_level;
        patrols.cam_one_flight = rules.cam_one_flight;
        let mut attacks = BoatAttacks::new(seed);
        attacks.rules.meet_m = contacts.long_range_m;
        attacks.rules.sizes = contacts.sizes;
        WorldRun {
            cover: AirCover::load(vfs, campaign),
            texts: WorldTexts::load(vfs, lang),
            land: LandCatalog::build(vfs),
            rules: ResupplyRules {
                pack_tanker: rules.pack_tanker,
                ..rules.tanker
            },
            patrols,
            aircraft: Vec::new(),
            reports,
            orders,
            docks: true,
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
            waiting_shots: Vec::new(),
            check_loaded: false,
            fog: 0,
            wind: 0.0,
            air_weather: Default::default(),
            detected: false,
            last_player_report: None,
            report_reply: None,
            reply_id: world::text_ids::REPORT_ACKNOWLEDGED,
            reply_text: None,
            start_at: None,
            left_start: false,
            reach: None,
            end_tanker: None,
            world_rules: rules,
            tonnage: HashMap::new(),
            stragglers: Vec::new(),
            carried: world::CarriedDamage::default(),
            reroute: RerouteWatch::default(),
            next_report: 0.0,
            seed,
        }
    }

    /// The classes the world itself may spawn beside the campaign's traffic on `date`
    /// (`YYYYMMDD`): the aircraft of the air bases' and carriers' squadrons of the day (any
    /// of them may fly a strike) and the friendly boats of the last report scan (the pack
    /// boats). A patrol reads them ahead (`super::prefetch`).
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
    /// compression once (`documentation/open-values/sensors.md`; measured from the boat).
    fn note_radio_report(&mut self, report: &world::ContactReport, boat: WorldPos) {
        // Only a report that creates a new entry of the contact plot cuts it; one that
        // refreshes an entry still standing, a stale one too, changes nothing.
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

    /// OpenSH's extra `convoy_reroute` (off in Faithful: nothing is counted or changed), at
    /// each streaming update after [`Self::update`] with the groups in play (`groups`: their
    /// keys and units) and the mission's origin: a convoy attacked since the last update (a
    /// ship of it sunk, by anyone, in play or away; a torpedo hit on its formation in play;
    /// the player's contact report of it) takes the way of its next branch that leads
    /// farther from the attack (`Campaign::reroute`): from the report's place, else from
    /// its units in play, else from where the campaign has it. A convoy in play keeps that
    /// way in the simulation too (`ConvoyState::settle_jump`). Once per attack; logged.
    pub fn convoy_reroutes(
        &mut self,
        state: &mut SimState,
        campaign: &Campaign,
        t: CampaignTime,
        origin: WorldPos,
        groups: &BTreeMap<GroupKey, (String, Vec<UnitId>)>,
    ) {
        self.reroute.on = state
            .fidelity
            .on(opensh_sim::fidelity::Switch::ConvoyReroute);
        if !self.reroute.on {
            self.reroute.reports.clear();
            return;
        }
        // Attacks so far: the ships sunk of each group, and the hits on the formations in play.
        let mut counts: BTreeMap<u64, usize> = self
            .attacks
            .gone
            .iter()
            .map(|(&k, names)| (k, names.len()))
            .collect();
        let mut formation = BTreeMap::new();
        for (key, (_, ids)) in groups {
            let k = pack_key(*key);
            if let Some(c) = ids.iter().find_map(|&id| state.convoy.convoy_of(id)) {
                formation.insert(k, c);
                *counts.entry(k).or_insert(0) += state.convoy.view(c).map_or(0, |v| v.hits);
            }
        }
        let mut attacks: Vec<(u64, Option<WorldPos>)> = self
            .reroute
            .attacked(&counts)
            .into_iter()
            .map(|k| (k, None))
            .collect();
        attacks.extend(self.reroute.reports.drain(..).map(|(k, at)| (k, Some(at))));
        for (k, reported) in attacks {
            let Some(key) = world::unpack_key(k) else {
                continue;
            };
            let in_play = || {
                let ids = &groups.get(&key)?.1;
                let live: Vec<DVec3> = ids
                    .iter()
                    .filter(|id| state.units[id.index()].alive)
                    .map(|id| state.bodies[id.index()].position)
                    .collect();
                let at = if live.is_empty() {
                    ids.iter()
                        .map(|id| state.bodies[id.index()].position)
                        .collect()
                } else {
                    live
                };
                (!at.is_empty())
                    .then(|| origin.offset(at.iter().copied().sum::<DVec3>() / at.len() as f64))
            };
            let from = reported.or_else(in_play);
            let Some(r) = campaign.reroute(key, t, self.seed, from) else {
                continue;
            };
            let settled = formation.get(&k).is_some_and(|&c| {
                state.convoy.route_progress(c).is_some_and(|(len, _)| {
                    (len + r.waypoint)
                        .checked_sub(r.route_len)
                        .is_some_and(|i| state.convoy.settle_jump(c, i, r.take))
                })
            });
            tracing::info!(
                group = k,
                waypoint = r.waypoint,
                take = r.take,
                in_play = settled,
                "campaign convoy rerouted after an attack"
            );
        }
        self.reroute.table = campaign.reroutes();
    }

    /// The player's contact report of group `group` ([`world::pack_key`]) at `at`: with the
    /// extra `convoy_reroute` the reported convoy is rerouted at the next update
    /// ([`Self::convoy_reroutes`]).
    pub(crate) fn note_reported(&mut self, group: u64, at: WorldPos) {
        if self.reroute.on {
            self.reroute.reports.push((group, at));
        }
    }

    /// Gives the campaign the reroutes of a loaded patrol (after [`Self::load_saved`], before
    /// the next streaming update).
    pub fn restore_reroutes(&self, campaign: &Campaign) {
        campaign.set_reroutes(self.reroute.table.clone());
    }

    /// A group left: its land sites go.
    pub fn group_left(&mut self, state: &mut SimState, key: opensh_campaign::GroupKey) {
        opensh_sim::land::remove_group(state, pack_key(key));
    }

    /// One update at campaign time `t` with the boat at `centre`: air sessions, reports
    /// and orders given (never of a ship sunk), the other boats' attacks (`in_bubble`: the
    /// groups the simulation runs, [`pack_key`]s; with the groups of the living stragglers
    /// in play), docking. Then call [`Self::update_orders`].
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
            fog: self.fog,
        };
        self.air_weather = air_weather(state);
        self.patrols.reactive = air_sighting_boost(state);
        // The enemy detecting the boat raises its air strike probability (*data*:
        // `AirStrike.cfg` `Enemy Air Strike Probability Increase on Player Detection`),
        // once per detection.
        let detected = opensh_sim::attention::player_detected(state);
        if detected && !self.detected {
            self.patrols.player_detected(&self.cover, PLAYER_SIDE);
        }
        // With the extra `reactive_air_cover` the area she is seen in draws more air
        // sessions for some days (kept fresh while she is seen).
        if detected && self.patrols.sighted(boat, t) && !self.detected {
            tracing::info!(
                factor = self.patrols.sighting_factor(boat, t),
                "campaign air cover grows where the boat was sighted"
            );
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
        // The sessions' targets besides the boat, the light they fly in, and OpenSH's
        // opt-in rules of the fidelity setting.
        self.patrols.options = air_options(&state.fidelity);
        self.patrols.nearby = air_targets(state);
        self.patrols.light = Some(opensh_sim::sensors::daylight::night_light(state));
        self.air(state, vfs, catalog, t, boat, radius_m);
        if now >= self.next_report {
            self.next_report = now + REPORT_INTERVAL;
            let reach = self.reports.contacts.reach_m();
            let groups = campaign.spawns_in(t, &Area::around(centre, reach), self.seed);
            let attacks = &self.attacks;
            let mut scan = self
                .reports
                .scan(&groups, t, boat, PLAYER_SIDE, |g, n| attacks.is_gone(g, n));
            // News of a contact the boat's own sensors held in the last 90 s is ignored.
            self.held.filter(&mut scan.reports, now);
            let c = self.reports.contacts;
            let before = self.heard.len();
            // A heard report stands for its own kind's decay (never the sender's): the
            // plot's entries are gone once it has run out.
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
                // Neutral and own ships are news, no order to intercept.
                if r.standing != world::Standing::Enemy {
                    continue;
                }
                for e in self.orders.on_report(r, centre, &self.texts) {
                    self.order_event(t, e);
                }
            }
            // The entries stand from now on: later reports of them only refresh them.
            self.heard.extend(scan.reports.iter().cloned());
            self.friends = scan.friends;
            // A group with a living straggler in play is the simulation's too (a wreck's
            // group is not: nothing of it is left to attack in play).
            let mut bubble = in_bubble.clone();
            bubble.extend(
                self.stragglers
                    .iter()
                    .filter(|s| state.units[s.unit.index()].alive)
                    .map(|s| pack_key(s.group)),
            );
            self.abstract_attacks(vfs, catalog, &groups, t, &bubble);
        }
        self.ai_fire(state);
        if self.docks {
            self.dock(state, campaign, vfs, t, centre);
        }
        // Lying in port (a home base or a foreign port): the boat's harbour cue (GWX's
        // flag graph raises the flag on `UboatState InHarbor`).
        if let Some(player) = state.player() {
            opensh_sim::fittings::set_harbour(state, player, self.port.is_some());
        }
    }
}

/// The carriers afloat in the simulation as air bases (their class's `[AirGroup N]` lists,
/// [`AirCover::is_carrier`]): the sessions score them as the land air bases, from where
/// they are, and they recover their aircraft.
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
                    side: side_code(u.side),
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

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_campaign::air::{PLAYER_TARGET, TargetKind};
    use opensh_sim::physics::{ShipParams, SubmarineParams};
    use opensh_sim::state::{Body, UnitClass};

    #[test]
    fn air_targets_are_the_lone_units_and_group_leaders_near_the_boat() {
        let mut state = SimState::new(1);
        let class = |state: &mut SimState, name: &str, params| {
            state.add_class(UnitClass {
                name: name.into(),
                model: String::new(),
                params,
            })
        };
        let boat_class = class(
            &mut state,
            "boat",
            ClassParams::Submarine(SubmarineParams::default()),
        );
        let ship = |unit_type, contact| {
            ClassParams::Ship(ShipParams {
                unit_type,
                contact,
                ..ShipParams::default()
            })
        };
        let cargo = class(&mut state, "cargo", ship(102, true));
        let cruiser = class(&mut state, "cruiser", ship(7, true));
        let buoy = class(&mut state, "buoy", ship(105, false));
        let at = |x: f64, z: f64| Body {
            position: DVec3::new(x, 0.0, z),
            ..Body::default()
        };
        let mut spawn =
            |kind, side, class, player, x| state.spawn("u", kind, side, class, player, at(x, 0.0));
        spawn(UnitKind::Submarine, Side::Axis, boat_class, true, 0.0);
        let leader = spawn(UnitKind::Ship, Side::Allies, cargo, false, 2000.0);
        let member = spawn(UnitKind::Ship, Side::Allies, cargo, false, 2500.0);
        let third = spawn(UnitKind::Ship, Side::Allies, cargo, false, 3000.0);
        let lone = spawn(UnitKind::Ship, Side::Axis, cruiser, false, -4000.0);
        let far = spawn(UnitKind::Ship, Side::Allies, cruiser, false, 10_500.0);
        let other_boat = spawn(UnitKind::Submarine, Side::Axis, boat_class, false, 500.0);
        spawn(UnitKind::Ship, Side::Neutral, buoy, false, 100.0);
        opensh_sim::convoy::form(&mut state, &[leader, member, third], leader, 19_430_601)
            .expect("a convoy");
        let targets = air_targets(&state);
        let got: Vec<(u32, i64, TargetKind, u32)> = targets
            .iter()
            .map(|t| (t.key, t.side, t.kind, t.group))
            .collect();
        assert_eq!(
            got,
            vec![
                (leader.0, 1, TargetKind::Ship(102), 3),
                (lone.0, 2, TargetKind::Ship(7), 1),
                (other_boat.0, 2, TargetKind::Submarine, 1),
            ]
        );
        assert!(
            targets
                .iter()
                .all(|t| t.key != PLAYER_TARGET && t.key != far.0)
        );
        // The guide sunk: the group's first live member leads it.
        state.units[leader.index()].alive = false;
        let led: Vec<(u32, u32)> = air_targets(&state)
            .iter()
            .filter(|t| t.side == 1)
            .map(|t| (t.key, t.group))
            .collect();
        assert_eq!(led, vec![(member.0, 2)]);
    }

    #[test]
    fn the_mid_patrol_refit_is_an_extra_off_in_faithful() {
        use opensh_sim::fidelity::{Fidelity, Profile, Switch};
        let mut state = SimState::new(1);
        assert!(!docking::mid_patrol_refit(&state));
        state.fidelity = Fidelity::new(Profile::OpenShPlus);
        assert!(docking::mid_patrol_refit(&state));
        let mut one = Fidelity::default();
        one.set(Switch::MidPatrolRefit, true);
        state.fidelity = one;
        assert!(docking::mid_patrol_refit(&state));
    }

    #[test]
    fn the_reactive_air_cover_is_an_extra_with_its_tunables() {
        use opensh_sim::fidelity::{Fidelity, Profile, Switch};
        use opensh_sim::tunables::Tunable;
        let mut state = SimState::new(1);
        assert_eq!(air_sighting_boost(&state), None);
        state.fidelity = Fidelity::new(Profile::OpenShPlus);
        let b = air_sighting_boost(&state).expect("on in OpenSH+");
        assert_eq!((b.factor, b.decay_days), (1.5, 3.0));
        state
            .tunables
            .set(Tunable::AirSightingBoost, 2.0)
            .expect("in bounds");
        assert_eq!(air_sighting_boost(&state).map(|b| b.factor), Some(2.0));
        let mut one = Fidelity::default();
        one.set(Switch::ReactiveAirCover, true);
        state.fidelity = one;
        assert!(air_sighting_boost(&state).is_some());
        assert!(!state.fidelity.on(Switch::ConvoyReroute));
    }

    /// A group is attacked when its count of sunk ships and hits rises; a count that fell
    /// (its formation's hits gone out of play) counts on from there.
    #[test]
    fn a_rising_count_of_sinkings_and_hits_is_an_attack() {
        let mut w = RerouteWatch::default();
        assert!(w.is_idle());
        let counts = |v: &[(u64, usize)]| v.iter().copied().collect::<BTreeMap<_, _>>();
        assert_eq!(w.attacked(&counts(&[(7, 1), (9, 0)])), vec![7]);
        assert_eq!(w.attacked(&counts(&[(7, 1)])), Vec::<u64>::new());
        assert_eq!(w.attacked(&counts(&[(7, 3), (8, 1)])), vec![7, 8]);
        // Out of play its hits are gone: one sinking is left; back in play a new hit counts.
        assert!(w.attacked(&counts(&[(7, 1), (8, 1)])).is_empty());
        assert_eq!(w.attacked(&counts(&[(7, 2), (8, 1)])), vec![7]);
        assert!(!w.is_idle());
        assert!(w.attacked(&BTreeMap::new()).is_empty());
        assert!(w.is_idle());
    }

    /// The watch and the reroutes come back from a save; a save of a patrol without them (the
    /// extra off) has no such key and loads with none.
    #[test]
    fn the_reroutes_round_trip_and_a_faithful_save_has_none() {
        use opensh_campaign::{GroupKey, Layer, Reroute};
        let vfs = opensh_vfs::Vfs::new(Vec::<std::path::PathBuf>::new()).unwrap();
        let campaign = Campaign::from_layers(Vec::new(), Default::default());
        let world = || WorldRun::new(&vfs, &campaign, 1, "en", Default::default());
        let faithful = opensh_save::to_value(&world().saved());
        assert!(faithful.as_object().unwrap().get("reroute").is_none());
        let mut a = world();
        a.reroute.seen.insert(5, 2);
        a.reroute
            .reports
            .push((6, WorldPos::from_mission(10.0, 20.0, 0.0)));
        a.reroute.table.insert(Reroute {
            key: GroupKey {
                layer: Layer::Random,
                index: 3,
                instance: 11,
            },
            waypoint: 4,
            take: true,
            route_len: 9,
            at: CampaignTime(77),
        });
        let text = opensh_save::to_value(&a.saved()).to_string();
        let mut b = world();
        b.load_saved(&text.parse().unwrap()).unwrap();
        assert_eq!(b.reroute, a.reroute);
        b.restore_reroutes(&campaign);
        assert_eq!(campaign.reroutes(), a.reroute.table);
        let mut c = world();
        c.reroute = a.reroute.clone();
        c.load_saved(&faithful).unwrap();
        assert!(c.reroute.is_idle());
    }

    #[test]
    fn the_air_sessions_take_the_campaign_air_extras() {
        use opensh_sim::fidelity::{Fidelity, Profile, Switch};
        let faithful = air_options(&Fidelity::default());
        assert_eq!(faithful, opensh_campaign::air::AirSessionOptions::default());
        let plus = air_options(&Fidelity::new(Profile::OpenShPlus));
        assert!(plus.weather && plus.takeoff_delay && plus.direction_finding);
        assert!(!plus.report_strikes);
        let mut one = Fidelity::default();
        one.set(Switch::CampaignAirTakeoffDelay, true);
        let o = air_options(&one);
        assert!(o.takeoff_delay && !o.weather && !o.direction_finding);
    }
}
