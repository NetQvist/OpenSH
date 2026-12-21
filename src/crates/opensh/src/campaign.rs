//! Campaign patrol (`--campaign`, `documentation/game/patrols.md` "Campaign patrol"): the player's
//! boat at a place and date among the campaign's traffic (`opensh-campaign`,
//! `documentation/campaign/README.md`).
//!
//! The scenario starts with the player's boat alone (built by the sim's mission loader,
//! [`mission::build_scenario`] + [`mission::finish_scenario`], which also fixes the
//! mission frame). A [`PatrolStreamer`] then runs a [`Streamer`] once per game minute
//! ([`STREAM_INTERVAL`]) around the boat: groups coming within the radius are added with
//! [`mission::spawn_group`] (as mission groups, [`SpawnGroup::to_mis_group`]), groups
//! beyond 1.2× the radius (or gone from the campaign) are taken out with
//! [`mission::remove_units`]. Everything is deterministic for the seed.
//!
//! A career patrol also carries a [`career::CareerRun`] (objectives, headquarters radio,
//! ships sunk, the return to base, the report and the save), checked once per game second
//! after the streaming.

pub mod ahead;
pub mod career;
pub mod desk;
pub mod import;
pub mod listing;
pub mod mission_world;
pub mod outfit;
pub mod prefetch;
pub mod world;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use opensh_campaign::{Campaign, CampaignTime, GroupKey, SpawnGroup, Streamer};
use opensh_core::angle::compass_degrees;
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_sim::data::UnitCatalog;
use opensh_sim::mission::mis::{DEFAULT_CREW_RATING, MisFile, MisHeader, MisUnit};
use opensh_sim::mission::{self, SLICE_WEATHER, Scenario};
use opensh_sim::{SimEvent, SimState, UnitId};
use opensh_vfs::Vfs;

mod scenario;
mod shadow;
pub use scenario::*;

/// Simulation seconds between two streaming updates (one game minute; our choice).
pub const STREAM_INTERVAL: f64 = 60.0;
/// The read-ahead looks this much beyond the leave radius (`prefetch`; our choice: a
/// quarter more, 60 km at the usual 200 km radius, far more than a minute's way).
const READ_AHEAD_MARGIN: f64 = 1.25;

/// The report scan's reach placed ahead this much wider (`ahead`; our choice: more than the
/// boat's way in a game minute, so the scan finds its groups placed).
const REPORT_AHEAD_MARGIN_M: f64 = 5_000.0;

/// Mission `Type` code given to the player's boat (submarines are 200..299; the class
/// decides the rest).
const PLAYER_TYPE_CODE: i64 = 200;
/// Side code of the player's boat (2 = Axis).
const PLAYER_SIDE: i64 = 2;

/// Where and when a patrol starts.
#[derive(Debug, Clone, PartialEq)]
pub struct PatrolStart {
    /// Start time (UTC).
    pub time: CampaignTime,
    /// Start position.
    pub at: GeoPos,
    /// The boat's class name.
    pub boat: String,
    /// Traffic radius around the boat, map metres.
    pub radius_m: f64,
    /// Initial heading (compass degrees; a career patrol: the base's departure heading).
    pub heading_deg: f64,
}

impl PatrolStart {
    /// From the flags `--date`, `--at`, `--boat`, `--radius-km`.
    pub fn parse(date: &str, at: &str, boat: &str, radius_km: f64) -> Result<Self> {
        let time = CampaignTime::parse(date)
            .ok_or_else(|| anyhow!("bad --date `{date}` (YYYY-MM-DD or YYYY-MM-DDTHH:MM)"))?;
        let at = parse_position(at)
            .ok_or_else(|| anyhow!("bad --at `{at}` (e.g. 47.5N,5W or 47.5,-5)"))?;
        if !(radius_km.is_finite() && radius_km > 0.0) {
            anyhow::bail!("--radius-km must be positive");
        }
        Ok(Self {
            time,
            at,
            boat: boat.to_string(),
            radius_m: radius_km * 1000.0,
            heading_deg: 0.0,
        })
    }
}

/// Counts of what the streamer did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct StreamStats {
    /// Streaming updates run.
    pub updates: usize,
    /// Groups added so far.
    pub groups_entered: usize,
    /// Groups taken out so far.
    pub groups_left: usize,
    /// Units spawned so far.
    pub units_spawned: usize,
    /// Units removed so far.
    pub units_removed: usize,
    /// Units of entering groups the sim's loader skipped (aircraft, land units, missing
    /// classes).
    pub units_skipped: usize,
}

/// The campaign traffic of a patrol save (`crate::saves`, `campaign`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SavedStreamer {
    next_update: f64,
    stats: StreamStats,
    /// The world's patrol state (`world::persist`), loaded into the rebuilt world.
    world: opensh_save::Value,
    groups: Vec<SavedGroup>,
}

/// A group in play: its key, name and units.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SavedGroup {
    key: GroupKey,
    name: String,
    units: Vec<UnitId>,
}

/// Streams campaign groups into and out of a running patrol.
pub struct PatrolStreamer {
    campaign: Arc<Campaign>,
    streamer: Streamer,
    /// The data, its spawned classes' files read ahead (`prefetch`).
    vfs: Vfs,
    catalog: UnitCatalog,
    /// The next update's placements made ahead (`ahead`). Before `prefetch`: it holds a
    /// handle on the read-ahead, which ends only once this has gone.
    ahead: ahead::PlacementsAhead,
    prefetch: prefetch::ClassPrefetch,
    start: PatrolStart,
    next_update: f64,
    groups: BTreeMap<GroupKey, (String, Vec<UnitId>)>,
    stats: StreamStats,
    career: Option<career::CareerRun>,
    /// Air patrols, land defences, reports and orders, resupply (`world`).
    world: world::WorldRun,
    /// A mission's radio for the window ([`mission_world`]); `None` on a career patrol,
    /// which has its board.
    radio: Option<mission_world::SharedRadio>,
    /// World messages already passed to the career run or the mission's radio.
    world_seen: usize,
    /// The world's radio contact plot revision last posted to the career board
    /// ([`world::WorldRun::heard_revision`]).
    plot_seen: u64,
    /// World messages already taken by [`Self::take_news`].
    news_seen: usize,
    seed: u64,
}

impl std::fmt::Debug for PatrolStreamer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PatrolStreamer")
            .field("start", &self.start)
            .field("active", &self.groups.len())
            .field("stats", &self.stats)
            .field("career", &self.career.is_some())
            .finish()
    }
}

impl PatrolStreamer {
    /// The streamer of `campaign` around the boat of `start`, before its first update: its
    /// spawned classes' files read ahead, the living world under `rules`.
    fn new(
        vfs: &Vfs,
        campaign: Campaign,
        catalog: UnitCatalog,
        start: PatrolStart,
        seed: u64,
        rules: opensh_campaign::world::WorldRules,
    ) -> Result<Self> {
        let campaign = Arc::new(campaign);
        let prefetch = prefetch::ClassPrefetch::new(
            &Vfs::shared(vfs.roots().iter().cloned()).context("opening data roots")?,
            &catalog,
        );
        Ok(PatrolStreamer {
            campaign: Arc::clone(&campaign),
            streamer: Streamer::new(start.radius_m, seed),
            vfs: prefetch.vfs().clone(),
            catalog,
            ahead: ahead::PlacementsAhead::new(Arc::clone(&campaign), prefetch.requests()),
            prefetch,
            start,
            next_update: 0.0,
            groups: BTreeMap::new(),
            stats: StreamStats::default(),
            career: None,
            world: world::WorldRun::new(vfs, &campaign, seed, "en", rules),
            radio: None,
            world_seen: 0,
            plot_seen: 0,
            news_seen: 0,
            seed,
        })
    }

    /// Campaign time at simulation time `seconds`.
    pub fn time_at(&self, seconds: f64) -> CampaignTime {
        self.start.time.plus_minutes(seconds / 60.0)
    }

    /// What it did so far.
    pub fn stats(&self) -> StreamStats {
        self.stats
    }

    /// Names and unit ids of the groups in play.
    pub fn active_groups(&self) -> impl Iterator<Item = (&str, &[UnitId])> {
        self.groups
            .values()
            .map(|(n, ids)| (n.as_str(), ids.as_slice()))
    }

    /// The campaign's traffic within `radius_m` of the player's boat that is not in play,
    /// where the campaign's dead reckoning had it at the last streaming update (the debug
    /// map reveal, `documentation/game/debug.md`). Read only: the placements are the
    /// campaign's deterministic ones (the same for any area asked), and that time's are
    /// held already, so it changes nothing the patrol does.
    pub fn offstage(
        &self,
        state: &SimState,
        radius_m: f64,
    ) -> Vec<opensh_sim::debug_view::OffstageGroup> {
        let Some(player) = state.player() else {
            return Vec::new();
        };
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let centre = origin
            .offset(state.bodies[player.index()].position)
            .wrapped()
            .to_geo();
        let t = self.time_at((self.next_update - STREAM_INTERVAL).max(0.0));
        let area = opensh_campaign::Area::around(centre, radius_m);
        let at = |east: f64, north: f64, up: f64| {
            origin.delta_to(WorldPos(glam::DVec3::new(east, up, -north)))
        };
        self.campaign
            .spawns_in(t, &area, self.seed)
            .into_iter()
            .filter(|g| !self.groups.contains_key(&g.key))
            .map(|g| opensh_sim::debug_view::OffstageGroup {
                category: match g.category {
                    opensh_campaign::GroupCategory::Sea => "sea",
                    opensh_campaign::GroupCategory::Air => "air",
                    opensh_campaign::GroupCategory::Land => "land",
                    opensh_campaign::GroupCategory::Other(_) => "other",
                },
                position: origin.delta_to(g.position),
                course_deg: g.course_deg,
                speed_kn: g.speed_kn,
                units: g
                    .units
                    .iter()
                    .map(|u| (u.name.clone(), u.class.clone()))
                    .collect(),
                route: g.route.iter().map(|w| at(w.long, w.lat, 0.0)).collect(),
                side: g.units.get(g.command).map(|u| match u.side {
                    1 => opensh_sim::state::Side::Allies,
                    2 => opensh_sim::state::Side::Axis,
                    _ => opensh_sim::state::Side::Neutral,
                }),
                name: g.name,
            })
            .collect()
    }

    /// When the last streaming update ran (simulation seconds; the debug view's
    /// [`Self::offstage`] is asked again only then).
    pub fn last_update(&self) -> f64 {
        self.next_update - STREAM_INTERVAL
    }

    /// Call after every tick with the tick's `events` and the interface's `requests`
    /// given with the tick's orders (`crate::sim_thread::SimControl::Patrol`): follows the
    /// other boats' torpedoes, runs a streaming update when one is due, carries out the
    /// requests, notes the player's hits, then the career check. True when a headquarters
    /// radio message came in.
    pub fn after_tick(
        &mut self,
        state: &mut SimState,
        events: &[SimEvent],
        requests: &[opensh_hud::game_hud::PatrolRequest],
    ) -> bool {
        self.world.track_torpedoes(state, events);
        if state.tick.seconds() >= self.next_update {
            self.update(state);
        }
        for &r in requests {
            if r == opensh_hud::game_hud::PatrolRequest::ContactReport {
                self.contact_report(state);
            } else if r == opensh_hud::game_hud::PatrolRequest::NearestContact {
                self.nearest_contact(state);
            } else if r == opensh_hud::game_hud::PatrolRequest::ContinueMission {
                let t = self.time_at(state.tick.seconds());
                self.world.continue_mission(state, &self.vfs, t);
            } else if let Some(run) = self.career.as_mut() {
                // A message to headquarters that goes out by radio (a status or weather
                // report at radio depth, a grid request at the depth-gauge reading the set
                // takes it) raises the enemy's air strike probability (*data*, `AirStrike.cfg`).
                if run.request(r, state, self.start.time)
                    && let Some(player) = state.player()
                {
                    let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
                    let me = state.bodies[player.index()].position;
                    self.world.radio_sent(origin.offset(me).wrapped().to_geo());
                }
            }
        }
        let mut radio = false;
        if let Some(run) = self.career.as_mut() {
            run.note_hits(state, events);
            run.set_port(self.world.port(), self.world.port_foreign());
            run.set_reach(self.world.reach());
            // The days between two U-tanker supplies run across patrols (the career's save).
            self.world
                .resupply
                .carry_last_tanker(&mut run.career.last_tanker);
            run.set_hq_rules(self.world.rules().hq);
            run.set_grid_areas(&self.world.rules().grid_areas);
            radio = run
                .after_tick(state, self.start.time, &self.vfs, &self.catalog)
                .iter()
                .any(|e| matches!(e, opensh_campaign::career::PatrolEvent::Radio(_)));
            // The scuttling charges went off: the hull is left at `SCUTTLE_HIT_POINTS` hit
            // points (*reference*); the patrol has ended as boat lost.
            if run.take_scuttled()
                && let Some(player) = state.player()
            {
                let hp = state.damage.hull_hit_points(player);
                if hp > 0.0 {
                    let left = opensh_campaign::career::requests::SCUTTLE_HIT_POINTS.min(hp);
                    state.damage.script_damage(player, 1.0 - left / hp);
                }
            }
            if self.world_seen < self.world.log.len() {
                run.world_news(&self.world.log[self.world_seen..], self.world.objectives());
                self.world_seen = self.world.log.len();
            }
        } else if let Some(r) = &self.radio {
            mission_world::heard(r, &self.world.log[self.world_seen..]);
            self.world_seen = self.world.log.len();
        }
        if self.plot_seen != self.world.heard_revision() {
            self.plot_seen = self.world.heard_revision();
            let plot = self.radio_plot(state);
            if let Some(run) = self.career.as_ref() {
                run.set_radio_plot(plot);
            } else if let Some(r) = &self.radio {
                mission_world::plotted(r, plot);
            }
        }
        radio
    }

    /// The radio contact plot now, for the navigation map: each standing report at its
    /// reported position, heard at the simulation time of its campaign time
    /// ([`Self::time_at`] the other way round).
    fn radio_plot(&self, state: &SimState) -> Vec<opensh_map::contacts::RadioReport> {
        let t = self.time_at(state.tick.seconds());
        self.world
            .radio_plot(t)
            .into_iter()
            .map(|r| opensh_map::contacts::RadioReport {
                at: r.position.to_geo(),
                heard_at: (r.at.0 - self.start.time.0) as f64 * 60.0,
                important: r.warship,
                ships: r.ships,
                group: r.group,
                side: match r.standing {
                    opensh_campaign::world::Standing::Neutral => opensh_sim::Side::Neutral,
                    opensh_campaign::world::Standing::Friendly => opensh_sim::Side::Axis,
                    opensh_campaign::world::Standing::Enemy => opensh_sim::Side::Allies,
                },
                kind: r.kind,
                size: r.size,
                course_deg: r.course_deg,
                speed_kn: r.speed_kn,
                clock: {
                    let (.., hour, minute) = r.at.ymd_hm();
                    (hour, minute)
                },
            })
            .collect()
    }

    /// Whether a radio contact report about something within 100 km of the boat came in
    /// since the last call (it cuts the time compression once to `RadioReport`).
    pub fn take_radio_cut(&mut self) -> bool {
        self.world.take_radio_cut()
    }

    /// The world's messages since the last call (for the message log).
    pub fn take_news(&mut self) -> Vec<String> {
        let new = self.world.log[self.news_seen.min(self.world.log.len())..]
            .iter()
            .map(|(_, s)| opensh_campaign::world::plain(s).to_string())
            .collect();
        self.news_seen = self.world.log.len();
        new
    }

    /// The living world (air patrols, land defences, reports, orders, resupply).
    pub fn world(&self) -> &world::WorldRun {
        &self.world
    }

    /// Attaches the career of a career patrol.
    pub fn attach_career(&mut self, mut run: career::CareerRun) {
        self.world
            .resupply
            .carry_last_tanker(&mut run.career.last_tanker);
        self.career = Some(run);
    }

    /// The career run, if this is a career patrol.
    pub fn career(&self) -> Option<&career::CareerRun> {
        self.career.as_ref()
    }

    /// The career run, mutable.
    pub fn career_mut(&mut self) -> Option<&mut career::CareerRun> {
        self.career.as_mut()
    }

    /// The career patrol's board (objectives, radio, goal, end), if any.
    pub fn board(&self) -> Option<career::SharedBoard> {
        self.career.as_ref().map(career::CareerRun::board)
    }

    /// A mission's radio for the window, if this is a mission's world.
    pub fn radio(&self) -> Option<mission_world::SharedRadio> {
        self.radio.clone()
    }

    /// The patrol start.
    pub fn start(&self) -> &PatrolStart {
        &self.start
    }

    /// The streaming state for a patrol save (`crate::saves`): the next update's time,
    /// the counts, the world's patrol state and the groups in play (key, name, unit ids).
    pub fn save_state(&self) -> SavedStreamer {
        SavedStreamer {
            next_update: self.next_update,
            stats: self.stats,
            world: opensh_save::to_value(&self.world.saved()),
            groups: self
                .groups
                .iter()
                .map(|(key, (name, ids))| SavedGroup {
                    key: *key,
                    name: name.clone(),
                    units: ids.clone(),
                })
                .collect(),
        }
    }

    /// Reads what [`Self::save_state`] wrote (the streamer is the patrol's, rebuilt from
    /// the same start and seed).
    pub fn load_state(&mut self, s: SavedStreamer) -> Result<(), opensh_save::SaveError> {
        self.next_update = s.next_update;
        self.stats = s.stats;
        self.world.load_saved(&s.world)?;
        self.world.restore_reroutes(&self.campaign);
        self.world_seen = self.world.log.len();
        self.news_seen = self.world.log.len();
        self.groups = s
            .groups
            .into_iter()
            .map(|g| (g.key, (g.name, g.units)))
            .collect();
        self.streamer.set_active(self.groups.keys().copied());
        Ok(())
    }

    /// Asks the read-ahead worker for the classes the next streaming update may spawn
    /// around the boat (`prefetch`): after every update, and once a saved patrol is
    /// restored.
    pub fn read_ahead(&self, state: &SimState) {
        let Some(player) = state.player() else {
            return;
        };
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let centre = origin
            .offset(state.bodies[player.index()].position)
            .wrapped()
            .to_geo();
        let at = self.next_update.max(state.tick.seconds());
        let next = self.time_at(at);
        // Groups enter within the radius and stay to the leave factor; a margin for the
        // boat's and the groups' way until the next update. (The other boats' reports
        // reach farther, but read only the classes' `.cfg`s, all read ahead at the start.)
        let reach = self.start.radius_m * opensh_campaign::LEAVE_FACTOR * READ_AHEAD_MARGIN;
        let mut classes: BTreeSet<String> = self
            .world
            .spawn_classes(next.date_code())
            .into_iter()
            .map(str::to_string)
            .collect();
        classes.insert(state.class_of(player).name.clone());
        // A class the scenario has loaded is not loaded again (only its units' files are
        // read): its whole model is not needed.
        let loaded: BTreeSet<String> = state
            .classes
            .iter()
            .map(|c| c.name.to_ascii_lowercase())
            .collect();
        let reports = self.world.report_due(at).then(|| {
            opensh_campaign::Area::around(
                centre,
                self.world.reports.contacts.reach_m() + REPORT_AHEAD_MARGIN_M,
            )
        });
        // The groups' placements and the classes they need are made on a worker.
        self.ahead.send(ahead::Job {
            t: next,
            seed: self.seed,
            entering: opensh_campaign::Area::around(centre, reach),
            reports,
            classes,
            loaded,
        });
    }

    /// The read-ahead's classes held and the bytes of their held files.
    pub fn read_ahead_held(&self) -> (usize, usize) {
        self.prefetch.held()
    }

    /// One streaming update around the player's boat now.
    pub fn update(&mut self, state: &mut SimState) {
        // The placements made ahead are kept and the classes asked for after the last
        // update are in memory (`ahead`, `prefetch`).
        self.ahead.wait();
        self.prefetch.wait();
        self.update_now(state);
        self.read_ahead(state);
    }

    fn update_now(&mut self, state: &mut SimState) {
        let now = state.tick.seconds();
        self.next_update = now + STREAM_INTERVAL;
        let Some(player) = state.player() else {
            return;
        };
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let centre = origin
            .offset(state.bodies[player.index()].position)
            .wrapped()
            .to_geo();
        let t = self.time_at(now);
        self.sunk_ships(state, t);
        self.stream_groups(state, t, now, origin, centre);
        self.world_step(state, t, origin, centre);
    }

    /// Ships of the groups in play sunk in the simulation stay gone.
    fn sunk_ships(&mut self, state: &mut SimState, t: CampaignTime) {
        // Ships of the groups in play sunk in the simulation stay gone (and are another
        // boat's kill when its torpedo struck them).
        for (key, (_, ids)) in &self.groups {
            let k = opensh_campaign::world::pack_key(*key);
            for id in ids {
                let u = &state.units[id.index()];
                if !u.alive && !u.removed && !self.world.attacks.is_gone(k, &u.name) {
                    self.world
                        .ship_sunk(state, &self.vfs, &self.catalog, k, *id, t);
                }
            }
        }
    }

    /// The groups leaving and entering the simulation's bubble.
    fn stream_groups(
        &mut self,
        state: &mut SimState,
        t: CampaignTime,
        now: f64,
        origin: WorldPos,
        centre: GeoPos,
    ) {
        // Units fallen out of their groups stream on their own (`world::stragglers`).
        let data = world::CampaignData {
            campaign: &self.campaign,
            vfs: &self.vfs,
            catalog: &self.catalog,
        };
        self.world
            .split_stragglers(state, data, t, &mut self.groups);
        // A group in play leaves by where the sim has its units (the living, else its
        // wrecks), not by the campaign's dead reckoning, and never while the player holds
        // one of them (`documentation/campaign/layers.md`, "Streaming").
        let held = world::held_units(state);
        let groups = &self.groups;
        let in_play = |key: opensh_campaign::GroupKey| {
            world::in_play(state, origin, &groups.get(&key)?.1, &held)
        };
        let update = self
            .streamer
            .update_with(&self.campaign, t, centre, in_play);
        self.stats.updates += 1;
        let date = t.date_code();
        for key in &update.left {
            self.world.group_left(state, *key);
        }
        for key in &update.left {
            if let Some((name, ids)) = self.groups.remove(key).filter(|(_, ids)| !ids.is_empty()) {
                self.world.carry_out(state, *key, &ids);
                mission::remove_units(state, &ids);
                self.stats.groups_left += 1;
                self.stats.units_removed += ids.len();
                tracing::info!(t = now, "campaign group left: {name} ({} units)", ids.len());
            }
        }
        self.stats.units_removed +=
            self.world
                .stream_stragglers(state, &self.streamer, centre, &held);
        let entered: Vec<SpawnGroup> = update
            .entered
            .iter()
            .map(|g| self.world.entering(g))
            .collect();
        for g in entered.iter().filter(|g| !g.units.is_empty()) {
            let (ids, report) =
                mission::spawn_group(state, &self.vfs, &self.catalog, &g.to_mis_group(), date);
            // A unit that left play damaged comes back so.
            self.world.carry_in(state, g.key, &ids);
            self.stats.units_skipped += report.skipped();
            // Under way since it set out: the formation's zig-zag keeps the phase of its age
            // (`documentation/campaign/layers.md`, "Head start").
            if let Some(cid) = ids.iter().find_map(|&id| state.convoy.convoy_of(id)) {
                let age_s = t.minutes_since(g.started).max(0) as f64 * 60.0;
                opensh_sim::convoy::set_under_way(state, cid, age_s);
            }
            if ids.is_empty() {
                self.world.land_entered(state, &self.vfs, g, date);
                // Nothing the sim runs (land units, aircraft): kept as active without units
                // so the streamer does not offer it again while it stays near.
                self.groups.insert(g.key, (g.name.clone(), Vec::new()));
                continue;
            }
            tracing::info!(
                t = now,
                "campaign group entered: {} ({} units, {:.0} km)",
                g.name,
                ids.len(),
                WorldPos::from_geo(centre).horizontal_distance(g.position) / 1000.0
            );
            self.stats.groups_entered += 1;
            self.stats.units_spawned += ids.len();
            self.groups.insert(g.key, (g.name.clone(), ids));
        }
    }

    /// The campaign world's step: orders, reports, the packs and the other boats.
    fn world_step(
        &mut self,
        state: &mut SimState,
        t: CampaignTime,
        origin: WorldPos,
        centre: GeoPos,
    ) {
        let radius = self.start.radius_m;
        let in_bubble: BTreeSet<u64> = self
            .groups
            .iter()
            .filter(|(_, (_, ids))| !ids.is_empty())
            .map(|(k, _)| opensh_campaign::world::pack_key(*k))
            .collect();
        // The groups the boat's own sensors hold now: radio news of them is ignored for a
        // while (`WorldRun::note_held`).
        if let Some(player) = state.player() {
            // Lookouts, radar, hydrophone and sonar count; the radar warning receiver and
            // earlier radio news do not.
            let held: Vec<(u64, bool, bool)> = self
                .groups
                .iter()
                .filter_map(|(k, (_, ids))| {
                    let alive = |id: &&UnitId| state.units[id.index()].alive;
                    let sees = |id: UnitId| {
                        state.sensors.holds(player, id) || state.sensors.radar.holds(player, id)
                    };
                    let hears = |id: UnitId| {
                        state.sensors.acoustic.hears(player, id)
                            || state.sensors.acoustic.sonar_fix(player, id).is_some()
                    };
                    let precise = ids.iter().filter(alive).any(|&id| sees(id));
                    let any = precise || ids.iter().filter(alive).any(|&id| hears(id));
                    let single = ids.iter().filter(alive).count() == 1;
                    any.then_some((opensh_campaign::world::pack_key(*k), single, precise))
                })
                .collect();
            self.world.note_held(held, state.tick.seconds());
        }
        let data = world::CampaignData {
            campaign: &self.campaign,
            vfs: &self.vfs,
            catalog: &self.catalog,
        };
        self.world
            .update(state, data, t, centre, radius, &in_bubble);
        self.world
            .convoy_reroutes(state, &self.campaign, t, origin, &self.groups);
        self.shadow_reports(state, t, centre);
        let groups = &self.groups;
        let mean_of = |key: u64| -> Option<glam::DVec3> {
            let key = opensh_campaign::world::unpack_key(key)?;
            let alive: Vec<_> = groups
                .get(&key)?
                .1
                .iter()
                .filter(|id| state.units[id.index()].alive)
                .map(|id| state.bodies[id.index()].position)
                .collect();
            (!alive.is_empty())
                .then(|| alive.iter().copied().sum::<glam::DVec3>() / alive.len() as f64)
        };
        let convoys: Vec<(u64, glam::DVec3)> = in_bubble
            .iter()
            .filter_map(|k| mean_of(*k).map(|p| (*k, p)))
            .collect();
        self.world
            .spawn_pack(state, &self.vfs, &self.catalog, t, &in_bubble, |k| {
                convoys.iter().find(|(c, _)| *c == k).map(|(_, p)| *p)
            });
        let groups = &self.groups;
        let campaign = &self.campaign;
        let seed = self.seed;
        let group_at = |key: u64| -> Option<WorldPos> {
            let key = opensh_campaign::world::unpack_key(key)?;
            if let Some((_, ids)) = groups.get(&key) {
                let alive: Vec<_> = ids
                    .iter()
                    .filter(|id| state.units[id.index()].alive)
                    .map(|id| state.bodies[id.index()].position)
                    .collect();
                if alive.is_empty() {
                    return None;
                }
                let mean = alive.iter().copied().sum::<glam::DVec3>() / alive.len() as f64;
                return Some(origin.offset(mean));
            }
            campaign
                .spawns_in(t, &opensh_campaign::Area::around(centre, 700_000.0), seed)
                .into_iter()
                .find(|g| g.key == key)
                .map(|g| g.position)
        };
        // The open order's group now (the only one the orders ask for).
        let open = self.world.orders.open().map(|o| o.group);
        let open_at = open.and_then(&group_at);
        self.world.update_orders(
            t,
            centre,
            move |key| if Some(key) == open { open_at } else { None },
        );
    }
}

/// The mean position of the live ships of `ids` (mission frame).
fn group_mean(state: &SimState, ids: &[UnitId]) -> Option<glam::DVec3> {
    let alive: Vec<glam::DVec3> = ids
        .iter()
        .filter(|id| {
            let u = &state.units[id.index()];
            u.alive && u.kind == opensh_sim::state::UnitKind::Ship
        })
        .map(|id| state.bodies[id.index()].position)
        .collect();
    (!alive.is_empty()).then(|| alive.iter().copied().sum::<glam::DVec3>() / alive.len() as f64)
}

/// True when the player's boat is alive and surfaced (the radio sends on the surface).
fn player_surfaced(state: &SimState) -> bool {
    state
        .player()
        .filter(|p| state.units[p.index()].alive)
        .is_some_and(|p| state.on_surface(p))
}

/// A contact report of the group `key` in play (its live ships `ids`) at `t` by
/// `reporter`: kind and size by its ships and warships and the data's `sizes`, its mean
/// position, the first ship's course and speed (`None` when none is afloat).
fn group_report(
    state: &SimState,
    key: GroupKey,
    ids: &[UnitId],
    t: CampaignTime,
    reporter: opensh_campaign::world::Reporter,
    sizes: &opensh_campaign::world::ContactSizes,
) -> Option<opensh_campaign::world::ContactReport> {
    use opensh_campaign::world::{ContactReport, pack_key};
    use opensh_sim::state::ShipCategory;
    let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
    let alive: Vec<UnitId> = ids
        .iter()
        .copied()
        .filter(|id| {
            let u = &state.units[id.index()];
            u.alive && u.kind == opensh_sim::state::UnitKind::Ship
        })
        .collect();
    let first = *alive.first()?;
    let mean = group_mean(state, &alive)?;
    let count = |c: ShipCategory| {
        alive
            .iter()
            .filter(|id| state.class_of(**id).category() == c)
            .count()
    };
    let (kind, size) = sizes.classify(alive.len(), count(ShipCategory::Warship));
    let b = state.bodies[first.index()];
    let position = origin.offset(mean);
    Some(ContactReport {
        group: pack_key(key),
        at: t,
        position,
        grid: opensh_campaign::grid::GridSquare::name_at(position.wrapped().to_geo(), 4)
            .unwrap_or_else(|| "?".into()),
        course_deg: compass_degrees(b.heading),
        speed_kn: b.speed * 3600.0 / 1852.0,
        kind,
        ships: alive.len(),
        size,
        standing: opensh_campaign::world::Standing::of(
            world::side_code(state.units[first.index()].side),
            world::PLAYER_SIDE,
        ),
        reporter,
        warship: !alive.is_empty() && count(ShipCategory::Warship) >= alive.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_and_flags_parse() {
        let p = parse_position("47.5N,5W").unwrap();
        assert_eq!((p.lat, p.lon), (47.5, -5.0));
        let p = parse_position(" 10.25S , 30E ").unwrap();
        assert_eq!((p.lat, p.lon), (-10.25, 30.0));
        let p = parse_position("50,-20").unwrap();
        assert_eq!((p.lat, p.lon), (50.0, -20.0));
        assert!(parse_position("95N,5W").is_none());
        assert!(parse_position("47.5N").is_none());
        let s = PatrolStart::parse("1941-06-01T12:00", "47.5N,5W", "SSTypeVIIC", 200.0).unwrap();
        assert_eq!(s.time.ymd_hm(), (1941, 6, 1, 12, 0));
        assert_eq!(s.radius_m, 200_000.0);
        assert!(PatrolStart::parse("1941-13-01", "47.5N,5W", "x", 200.0).is_err());
        assert!(PatrolStart::parse("1941-06-01", "47.5N,5W", "x", 0.0).is_err());
    }

    #[test]
    fn the_player_unit_is_the_commander_at_the_start() {
        let s = PatrolStart::parse("1941-06-01T12:00", "47.5N,5W", "SSTypeVIIC", 200.0).unwrap();
        let u = player_unit(&s);
        assert!(u.commander);
        let back = WorldPos::from_mission(u.long, u.lat, 0.0).to_geo();
        assert!((back.lat - 47.5).abs() < 1e-9 && (back.lon + 5.0).abs() < 1e-9);
        let h = header(s.time);
        assert_eq!(
            (h.year, h.month, h.day, h.hour, h.minute),
            (1941, 6, 1, 12, 0)
        );
    }

    /// A radio contact report posted to the career board reaches the navigation map once,
    /// at its reported position.
    #[test]
    fn a_radio_report_on_the_board_reaches_the_map() {
        use opensh_map::contacts::RadioReport;
        let board = career::SharedBoard::default();
        let mut reader = career::BoardReader::new(std::sync::Arc::clone(&board));
        let info = opensh_sim::mission_info::MissionInfo {
            start: opensh_core::astro::UtcDateTime::new(1941, 6, 1, 12, 0, 0.0).unwrap(),
            origin_lat_lon: (50.0, -20.0),
            clock_offset_h: 0,
        };
        let mut map = opensh_map::MapState::new(
            &info,
            None,
            opensh_player::messages::Messages::showing_ids(),
        );
        // A fresh reader takes the (empty) plot once.
        assert_eq!(reader.take_radio_plot().map(|p| p.len()), Some(0));
        let at = GeoPos::new(-20.0, 50.5, 0.0);
        {
            let mut b = board.lock().unwrap();
            b.radio_plot = vec![RadioReport {
                at,
                heard_at: 30.0,
                important: false,
                ships: 9,
                group: 7,
                side: opensh_sim::Side::Neutral,
                kind: opensh_campaign::world::ContactKind::Convoy,
                size: opensh_campaign::world::ContactSize::Medium,
                course_deg: 90.0,
                speed_kn: 7.0,
                clock: (12, 0),
            }]
            .into();
            b.radio_plot_revision += 1;
        }
        let plot = reader.take_radio_plot().expect("changed");
        map.set_radio_reports(&plot);
        assert!(reader.take_radio_plot().is_none(), "taken once");
        let r = map.radio_contacts();
        assert_eq!(r.len(), 1);
        // Half a degree north of the origin: about 55 km up the plane (+y north).
        assert!(
            r[0].pos.x.abs() < 1.0 && r[0].pos.y > 50_000.0,
            "{:?}",
            r[0].pos
        );
        assert_eq!((r[0].heard_at, r[0].ships), (30.0, 9));
    }
}
