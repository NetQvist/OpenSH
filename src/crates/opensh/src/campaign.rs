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
pub mod outfit;
pub mod prefetch;
pub mod world;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use opensh_campaign::{Campaign, CampaignTime, GroupKey, SpawnGroup, Streamer};
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_sim::data::UnitCatalog;
use opensh_sim::mission::mis::{DEFAULT_CREW_RATING, MisFile, MisHeader, MisUnit};
use opensh_sim::mission::{self, SLICE_WEATHER, Scenario};
use opensh_sim::{SimEvent, SimState, UnitId};
use opensh_vfs::Vfs;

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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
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
    /// World messages already passed to the career run.
    world_seen: usize,
    /// World messages already taken by [`Self::take_news`].
    news_seen: usize,
    /// The other boats' sinkings already given to the career run (its aces table).
    kills_seen: usize,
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

    /// Call after every tick with the tick's `events` and the interface's `requests`
    /// given with the tick's orders (`crate::sim_thread::SimControl::Patrol`): follows the
    /// other boats' torpedoes, runs a streaming update when one is due, carries out the
    /// requests, notes the player's hits, then the career check. True when a headquarters
    /// radio message came in.
    pub fn after_tick(
        &mut self,
        state: &mut SimState,
        events: &[SimEvent],
        requests: &[career::PatrolRequest],
    ) -> bool {
        self.world.track_torpedoes(state);
        if state.tick.seconds() >= self.next_update {
            self.update(state);
        }
        for &r in requests {
            if r == career::PatrolRequest::ContactReport {
                self.contact_report(state);
            } else if r == career::PatrolRequest::NearestContact {
                self.nearest_contact(state);
            } else if let Some(run) = self.career.as_mut() {
                // A message to headquarters goes out on the surface and raises the enemy's
                // air strike probability (*data*, `AirStrike.cfg`).
                let transmits = matches!(
                    r,
                    career::PatrolRequest::StatusReport
                        | career::PatrolRequest::WeatherReport
                        | career::PatrolRequest::NewGrid
                );
                run.request(r, state, self.start.time);
                if transmits
                    && player_surfaced(state)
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
            if self.kills_seen != self.world.attacks.kills.len() {
                self.kills_seen = self.world.attacks.kills.len();
                run.set_other_boats(self.world.attacks.tally());
            }
            run.note_hits(state, events);
            run.set_port(self.world.port(), self.world.port_foreign());
            radio = run
                .after_tick(state, self.start.time, &self.vfs, &self.catalog)
                .iter()
                .any(|e| matches!(e, opensh_campaign::career::PatrolEvent::Radio(_)));
            if self.world_seen < self.world.log.len() {
                run.world_news(&self.world.log[self.world_seen..], self.world.objectives());
                self.world_seen = self.world.log.len();
            }
        }
        radio
    }

    /// The world's messages since the last call (for the message log).
    pub fn take_news(&mut self) -> Vec<String> {
        let new = self.world.log[self.news_seen.min(self.world.log.len())..]
            .iter()
            .map(|(_, s)| s.clone())
            .collect();
        self.news_seen = self.world.log.len();
        new
    }

    /// The living world (air patrols, land defences, reports, orders, resupply).
    pub fn world(&self) -> &world::WorldRun {
        &self.world
    }

    /// Attaches the career of a career patrol.
    pub fn attach_career(&mut self, run: career::CareerRun) {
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

    /// The patrol start.
    pub fn start(&self) -> &PatrolStart {
        &self.start
    }

    /// Writes the streaming state into a patrol save's section (`crate::saves`): the next
    /// update's time, the counts and the groups in play (key, name, unit ids).
    pub fn save_state(&self, s: &mut opensh_save::DocSection) {
        use opensh_save::Persist;
        use opensh_save::persist::join;
        self.next_update.save(s, "next_update");
        let st = &self.stats;
        let counts = [
            st.updates,
            st.groups_entered,
            st.groups_left,
            st.units_spawned,
            st.units_removed,
            st.units_skipped,
        ];
        counts.save(s, "stats");
        self.world.save(s, "world");
        s.set("groups.n", self.groups.len());
        for (i, (key, (name, ids))) in self.groups.iter().enumerate() {
            let k = join("groups", &i.to_string());
            s.set(&join(&k, "layer"), key.layer.suffix());
            key.index.save(s, &join(&k, "index"));
            key.instance.save(s, &join(&k, "instance"));
            name.save(s, &join(&k, "name"));
            let raw: Vec<u32> = ids.iter().map(|id| id.0).collect();
            raw.save(s, &join(&k, "units"));
        }
    }

    /// Reads what [`Self::save_state`] wrote (the streamer is the patrol's, rebuilt from
    /// the same start and seed).
    pub fn load_state(
        &mut self,
        s: &opensh_save::DocSection,
    ) -> Result<(), opensh_save::SaveError> {
        use opensh_campaign::Layer;
        use opensh_save::Persist;
        use opensh_save::persist::{join, parse_key, raw};
        self.next_update.load(s, "next_update")?;
        let mut c = [0usize; 6];
        c.load(s, "stats")?;
        self.stats = StreamStats {
            updates: c[0],
            groups_entered: c[1],
            groups_left: c[2],
            units_spawned: c[3],
            units_removed: c[4],
            units_skipped: c[5],
        };
        self.world.load(s, "world")?;
        self.world_seen = self.world.log.len();
        self.news_seen = self.world.log.len();
        self.kills_seen = 0;
        let n: usize = parse_key(s, "groups.n")?;
        self.groups.clear();
        for i in 0..n {
            let k = join("groups", &i.to_string());
            let lk = join(&k, "layer");
            let layer = raw(s, &lk)?;
            let layer = [Layer::Land, Layer::Random, Layer::Scripted]
                .into_iter()
                .find(|l| l.suffix() == layer)
                .ok_or_else(|| s.bad(&lk, layer))?;
            let key = GroupKey {
                layer,
                index: parse_key(s, &join(&k, "index"))?,
                instance: parse_key(s, &join(&k, "instance"))?,
            };
            let mut name = String::new();
            name.load(s, &join(&k, "name"))?;
            let mut raw: Vec<u32> = Vec::new();
            raw.load(s, &join(&k, "units"))?;
            self.groups
                .insert(key, (name, raw.into_iter().map(UnitId).collect()));
        }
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
        // A group in play leaves by where the sim has its units (the living, else its
        // wrecks), not by the campaign's dead reckoning (`documentation/campaign/layers.md`,
        // "Streaming").
        let groups = &self.groups;
        let in_play = |key: opensh_campaign::GroupKey| {
            let ids = &groups.get(&key)?.1;
            let mean = |alive: bool| {
                let at: Vec<glam::DVec3> = ids
                    .iter()
                    .filter(|id| {
                        let u = &state.units[id.index()];
                        !u.removed && (u.alive || !alive)
                    })
                    .map(|id| state.bodies[id.index()].position)
                    .collect();
                (!at.is_empty()).then(|| at.iter().copied().sum::<glam::DVec3>() / at.len() as f64)
            };
            let (p, alive) = match mean(true) {
                Some(p) => (p, true),
                None => (mean(false)?, false),
            };
            Some(opensh_campaign::InPlay {
                position: origin.offset(p).wrapped(),
                alive,
            })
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
                mission::remove_units(state, &ids);
                self.stats.groups_left += 1;
                self.stats.units_removed += ids.len();
                tracing::info!(t = now, "campaign group left: {name} ({} units)", ids.len());
            }
        }
        let entered: Vec<SpawnGroup> = update
            .entered
            .iter()
            .map(|g| self.world.attacks.strip(g))
            .collect();
        for g in entered.iter().filter(|g| !g.units.is_empty()) {
            let (ids, report) =
                mission::spawn_group(state, &self.vfs, &self.catalog, &g.to_mis_group(), date);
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
        let radius = self.start.radius_m;
        let in_bubble: BTreeSet<u64> = self
            .groups
            .iter()
            .filter(|(_, (_, ids))| !ids.is_empty())
            .map(|(k, _)| opensh_campaign::world::pack_key(*k))
            .collect();
        let data = world::CampaignData {
            campaign: &self.campaign,
            vfs: &self.vfs,
            catalog: &self.catalog,
        };
        self.world
            .update(state, data, t, centre, radius, &in_bubble);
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
impl PatrolStreamer {
    /// The player's contact report: the group in play nearest the boat within the data's
    /// long contact range, as headquarters would hear it from her.
    /// Stock's "Report contacts": the nearest radio contact heard, from the boat.
    fn nearest_contact(&mut self, state: &SimState) {
        let Some(player) = state.player() else {
            return;
        };
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let me = state.bodies[player.index()].position;
        let centre = origin.offset(me).wrapped().to_geo();
        let t = self.time_at(state.tick.seconds());
        self.world.nearest_contact(t, centre);
    }

    fn contact_report(&mut self, state: &SimState) {
        use opensh_campaign::world::Reporter;
        let Some(player) = state.player() else {
            return;
        };
        let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let me = state.bodies[player.index()].position;
        let centre = origin.offset(me).wrapped().to_geo();
        let t = self.time_at(state.tick.seconds());
        let reach = self.world.orders.contacts.long_range_m;
        let near = self
            .groups
            .iter()
            .filter_map(|(key, (_, ids))| {
                let mean = group_mean(state, ids)?;
                let d = (mean - me).x.hypot((mean - me).z);
                (d <= reach).then_some((*key, ids, d))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2));
        let sizes = self.world.orders.contacts.sizes;
        let report = near.and_then(|(key, ids, _)| {
            group_report(
                state,
                key,
                ids,
                t,
                Reporter::Boat("own boat".into()),
                &sizes,
            )
        });
        self.world
            .player_report(t, centre, report.as_ref(), player_surfaced(state));
    }

    /// The AI boats' shadowing reports (`opensh_sim::ai::boats`): each names the group of
    /// the ship it holds, reported by the boat (as the other boats' radio reports).
    fn shadow_reports(&mut self, state: &mut SimState, t: CampaignTime, centre: GeoPos) {
        use opensh_campaign::world::Reporter;
        for r in state.ai.boats.take_reports() {
            let Some((key, ids)) = self
                .groups
                .iter()
                .find(|(_, (_, ids))| ids.contains(&r.target))
                .map(|(k, (_, ids))| (*k, ids))
            else {
                continue;
            };
            let boat = state.units[r.boat.index()].name.clone();
            let sizes = self.world.orders.contacts.sizes;
            if let Some(report) = group_report(state, key, ids, t, Reporter::Boat(boat), &sizes) {
                self.world.boat_report(t, centre, &report);
            }
        }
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
        .is_some_and(|p| opensh_sim::physics::SubmarineParams::surfaced(&state.bodies[p.index()]))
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
        course_deg: b.heading.to_degrees().rem_euclid(360.0),
        speed_kn: b.speed * 3600.0 / 1852.0,
        kind,
        ships: alive.len(),
        size,
        reporter,
    })
}

fn coordinate(text: &str, pos: char, neg: char) -> Option<f64> {
    let t = text.trim();
    let last = t.chars().last()?.to_ascii_uppercase();
    let v = if last == pos {
        t[..t.len() - 1].trim().parse().ok()
    } else if last == neg {
        t[..t.len() - 1].trim().parse::<f64>().ok().map(|v| -v)
    } else {
        t.parse().ok()
    }?;
    v.is_finite().then_some(v)
}

/// Parses `<lat>N|S,<lon>E|W` or signed degrees `lat,lon`.
pub fn parse_position(text: &str) -> Option<GeoPos> {
    let (lat, lon) = text.split_once(',')?;
    let lat = coordinate(lat, 'N', 'S')?;
    let lon = coordinate(lon, 'E', 'W')?;
    ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon))
        .then(|| GeoPos::new(lon, lat, 0.0))
}

/// The mission header of a patrol start: its date and time, the mission editor's default
/// weather (as the built-in slice).
/// The random campaign layer's `[Mission]` header (data: the patrol's starting weather and
/// its `WeatherRndInterval`, 5 hours in all three sets); `None` (logged) without it.
fn layer_header(vfs: &Vfs) -> Option<MisHeader> {
    let path = "data/Campaigns/Campaign/Campaign_RND.mis";
    let bytes = vfs
        .read(path)
        .inspect_err(|e| tracing::warn!("{path}: {e}; the patrol's weather is the default"))
        .ok()?;
    let find = |from: usize, pat: &[u8]| {
        bytes[from..]
            .windows(pat.len())
            .position(|w| w == pat)
            .map(|i| i + from)
    };
    let start = find(0, b"[Mission]")?;
    let end = find(start + 1, b"\n[").unwrap_or(bytes.len());
    mission::mis::parse(&bytes[start..end])
        .inspect_err(|e| tracing::warn!("{path}: header: {e}"))
        .ok()
        .map(|f| f.header)
}

fn header(t: CampaignTime) -> MisHeader {
    let (year, month, day, hour, minute) = t.ymd_hm();
    MisHeader {
        title: "Campaign patrol".into(),
        year,
        month,
        day,
        hour,
        minute,
        fog: SLICE_WEATHER.fog,
        clouds: SLICE_WEATHER.clouds,
        precip: SLICE_WEATHER.precip,
        wind_heading_deg: SLICE_WEATHER.wind_heading_deg,
        wind_speed: SLICE_WEATHER.wind_speed,
        ..MisHeader::default()
    }
}

/// The player's boat as a mission unit: stopped, surfaced, on the start's heading.
fn player_unit(start: &PatrolStart) -> MisUnit {
    let [long, lat, _] = WorldPos::from_geo(start.at).to_mission();
    MisUnit {
        section: "Campaign player".into(),
        name: "Player".into(),
        class: start.boat.clone(),
        type_code: PLAYER_TYPE_CODE,
        side: PLAYER_SIDE,
        commander: true,
        long,
        lat,
        heading_deg: start.heading_deg,
        crew_rating: DEFAULT_CREW_RATING,
        ..MisUnit::default()
    }
}

/// Loads the campaign and builds the patrol: the boat alone, then the first streaming
/// update places the traffic around it; the living world under the data set's switches
/// (`crate::profile::SetRules::world`).
pub fn patrol_scenario(
    vfs: &Vfs,
    start: &PatrolStart,
    seed: u64,
    rules: opensh_campaign::world::WorldRules,
) -> Result<(Scenario, PatrolStreamer)> {
    patrol_scenario_with(vfs, start, seed, rules, None)
}

/// [`patrol_scenario`] with a career's outfit: its torpedo load replaces the year's in the
/// boat's torpedo fit, and the fit, sonar, electronics and crew are put on the boat once it
/// is built ([`outfit::equip_player`]).
pub fn patrol_scenario_with(
    vfs: &Vfs,
    start: &PatrolStart,
    seed: u64,
    rules: opensh_campaign::world::WorldRules,
    career: Option<(&opensh_campaign::career::CareerData, &outfit::Outfit)>,
) -> Result<(Scenario, PatrolStreamer)> {
    let campaign = crate::memory::with_tag(crate::memory::Tag::CAMPAIGN, || Campaign::load(vfs))
        .context("loading the campaign layers")?;
    let _tag = crate::memory::scope(crate::memory::Tag::SIM);
    // The patrol's weather: the campaign layer's starting weather, changing every weather
    // interval of the layer, freely (`opensh_sim::weather::Drift::Patrol`).
    let layer = layer_header(vfs);
    let mut patrol_header = header(start.time);
    if let Some(l) = &layer {
        patrol_header.fog = l.fog;
        patrol_header.clouds = l.clouds;
        patrol_header.precip = l.precip;
        patrol_header.wind_heading_deg = l.wind_heading_deg;
        patrol_header.wind_speed = l.wind_speed;
        patrol_header.weather_interval_h = l.weather_interval_h;
    }
    let interval_h = layer.map_or(opensh_sim::weather::PATROL_INTERVAL_H, |l| {
        l.weather_interval_h
    });
    let file = MisFile {
        header: patrol_header,
        units: vec![{
            // A career's boat carries its name (the crew page's `U-2 TypeIIA`).
            let mut u = player_unit(start);
            if let Some((_, o)) = career.filter(|(_, o)| !o.name.is_empty()) {
                u.name = o.name.clone();
            }
            u
        }],
        ..MisFile::default()
    };
    let catalog = UnitCatalog::build(vfs);
    // Read before the ticks: the ships streaming in take their deck cargo from it.
    catalog.cargo_def(vfs);
    let year = file.header.year;
    let mut scenario = mission::build_scenario(
        &file,
        seed,
        |name| catalog.load(vfs, name),
        |name| {
            let mut fit = mission::submarine_fit(vfs, name, year)?;
            if let Some((_, o)) = career
                && !o.torpedoes.is_empty()
                && let Ok(classes) = opensh_sim::weapons::load_torpedo_classes(vfs)
            {
                outfit::apply_load(&mut fit, &classes, &o.torpedoes);
            }
            Some(fit)
        },
    );
    scenario
        .state
        .sea
        .set_config(opensh_sim::sea::WaveConfig::load(vfs));
    let date = u32::try_from(file.header.date_code()).unwrap_or(0);
    mission::finish_scenario(vfs, &mut scenario.state, date, DEFAULT_CREW_RATING);
    crate::hazards::add_campaign_fields(&mut scenario.state, &campaign, start.time);
    if let Some((data, o)) = career {
        outfit::equip_player(vfs, data, &mut scenario.state, o);
    } else if let Ok(bytes) = vfs.read("data/Cfg/Basic.cfg") {
        // Without a career the class's fit of the year (tower, guns, the crew screen's
        // tower and gun places), as a single mission's chosen boat.
        let basic = opensh_formats::ini::Ini::parse(&bytes, opensh_formats::ini::Comments::Inline);
        opensh_sim::mission::fit_class_boat(&mut scenario.state, &basic, year);
    }
    scenario.state.weather = Some(
        opensh_sim::weather::DynamicWeather::new(
            scenario.weather,
            opensh_sim::weather::WeatherRules::patrol(interval_h),
        )
        .with_region(None, Some(file.header.month)),
    );
    if scenario.state.player().is_none() {
        anyhow::bail!("campaign boat class `{}` did not load", start.boat);
    }
    let campaign_arc = Arc::new(campaign);
    let prefetch = prefetch::ClassPrefetch::new(
        &Vfs::shared(vfs.roots().iter().cloned()).context("opening data roots")?,
        &catalog,
    );
    let mut streamer = PatrolStreamer {
        campaign: Arc::clone(&campaign_arc),
        streamer: Streamer::new(start.radius_m, seed),
        vfs: prefetch.vfs().clone(),
        catalog,
        ahead: ahead::PlacementsAhead::new(Arc::clone(&campaign_arc), prefetch.requests()),
        prefetch,
        start: start.clone(),
        next_update: 0.0,
        groups: BTreeMap::new(),
        stats: StreamStats::default(),
        career: None,
        world: world::WorldRun::new(vfs, &campaign_arc, seed, "en", rules),
        world_seen: 0,
        news_seen: 0,
        kills_seen: 0,
        seed,
    };
    streamer.update(&mut scenario.state);
    scenario.report.spawned += streamer.stats.units_spawned;
    tracing::info!(
        "campaign patrol at {:.2}N {:.2}E, {}: {} groups ({} units) within {:.0} km",
        start.at.lat,
        start.at.lon,
        start.time,
        streamer.stats.groups_entered,
        streamer.stats.units_spawned,
        start.radius_m / 1000.0,
    );
    crate::session::hand_over_data(vfs, &mut scenario.state);
    Ok((scenario, streamer))
}

/// The groups `campaign` places inside `radius_m` of the start (for listings and tests).
pub fn groups_near(campaign: &Campaign, start: &PatrolStart, seed: u64) -> Vec<SpawnGroup> {
    campaign.spawns_in(
        start.time,
        &opensh_campaign::Area::around(start.at, start.radius_m),
        seed,
    )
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
}
