//! Data roots, scenario loading and the scripted tick loop shared by headless runs and
//! tests.

use std::fmt::Write as _;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use opensh_core::angle::compass_degrees;
use opensh_sim::mission::{self, Scenario, Weather};
use opensh_sim::orders::periscope_depth;
use opensh_sim::sensors::periscope::Scope;
use opensh_sim::snapshot::PlayerView;
use opensh_sim::{Order, SimEvent, SimState, Snapshot, TICKS_PER_SECOND, Tick, UnitKind, step};
use opensh_vfs::Vfs;

use crate::campaign::mission_world;
use crate::combat::{CombatTracker, CombatView};
use crate::controls::{Action, FireControl, FireSpec, Instruments, to_commands};
use crate::effects::EffectsTracker;
use crate::script::{AimedFire, ScriptAction, ScriptEntry};
use crate::sinking::SinkTracker;
use opensh_gamesound::events::EventLog;
use opensh_hud::clock::format_utc;
use opensh_hud::tdc_panel::{AttackContext, AttackUi, TargetPick};
use opensh_sim::scenario_ops::WorldOrder;

pub use opensh_sim::mission_info::MissionInfo;

/// The periscope a view `mode` looks through (the attack periscope for any other mode).
pub fn periscope_scope(mode: crate::view::ViewMode) -> Scope {
    match mode {
        crate::view::ViewMode::ObsPeriscope => Scope::Observation,
        _ => Scope::Attack,
    }
}

/// The optic camera's height above the boat's reference point for the view `mode`: the
/// head of the periscope it looks through at its present share
/// (`PeriscopeView::head_above_reference`: the model's head, or the simulation's fallback
/// for a class without tower data).
pub fn periscope_camera_height(p: &PlayerView, mode: crate::view::ViewMode) -> f64 {
    p.periscopes[periscope_scope(mode).index()].head_above_reference
}

/// Opens the data roots: `--data` values (later overlay earlier), else `OPENSH_DATA` (with
/// `OPENSH_MODS` layered on top; `opensh_app::data::open_layers`).
pub fn open_vfs(roots: &[PathBuf]) -> Result<Vfs> {
    opensh_app::data::open_layers(roots, &[])
}

/// Opens the data the flags name: `--data` and `--mod` layers (else `OPENSH_DATA` and
/// `OPENSH_MODS`), then chooses the profile (`--profile`, else `OPENSH_PROFILE`, else
/// detected), lays the optional mods the settings file chooses on top
/// ([`crate::profile::GameProfile::apply_mod_options`]). The data set's values the game
/// passes down are [`crate::profile::SetRules::of`] these.
pub fn open_data(args: &crate::cli::Args) -> Result<(Vfs, crate::profile::GameProfile)> {
    let mut vfs = opensh_app::data::open_layers(&args.data, &args.mods)?;
    let settings_file = crate::config::path(args.config.as_deref());
    let mut profile = crate::profile::GameProfile::choose(
        &vfs,
        args.profile.as_deref(),
        settings_file.as_deref(),
    );
    profile.apply_mod_options(&mut vfs, settings_file.as_deref())?;
    Ok((vfs, profile))
}

/// The simulation's tuning the profile `profile` derives from `vfs` as the game reads it
/// at the start (`crate::profile::load_tuning`): for the debug mode's hot reload, which
/// compares it with the running game's (`crate::hot_reload`). `settings_file` is the
/// settings file the profile's user overrides sit beside.
pub fn data_tuning(
    vfs: &Vfs,
    profile: opensh_app::profile::ProfileId,
    settings_file: Option<&std::path::Path>,
) -> opensh_sim::tuning::Tuning {
    let profile = crate::profile::GameProfile::choose(vfs, Some(profile.as_str()), settings_file);
    let limits = crate::profile::CompressionLimits::load(vfs, &profile.settings);
    crate::profile::load_tuning(vfs, &profile.settings, &limits)
}

/// Built-in scenarios (`--scenario`).
pub const SCENARIOS: [&str; 3] = ["slice", "escort", "air"];

/// Where the `air` scenario's aircraft starts: north of the boat at 300 m, 8 km out,
/// flying south at 60 m/s (*our choice*, a minute or two from its attack).
const AIR_START: (f64, f64, f64) = (300.0, 8000.0, 60.0);

/// The slice plus the data's longest-ranged patrol aircraft that carries depth charges,
/// coming in on the surfaced boat (`None` if the data has no such aircraft).
pub fn air_scenario(vfs: &Vfs, seed: u64) -> Result<Scenario> {
    use opensh_sim::state::ClassParams;
    let mut scenario = mission::slice_scenario(vfs, seed)?;
    let catalog = opensh_sim::data::UnitCatalog::build(vfs);
    let plane = catalog
        .entries()
        .iter()
        .filter(|e| e.kind == UnitKind::Aircraft)
        .filter_map(|e| {
            let class = catalog.load(vfs, &e.class_name).ok()?;
            let ClassParams::Aircraft(p) = &class.params else {
                return None;
            };
            let depth = p.asw_loadout().is_some_and(|l| {
                l.stores
                    .iter()
                    .any(|s| s.to_ascii_lowercase().contains("depth"))
            });
            let radius = p.radius;
            depth.then_some((radius, class))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, c)| c)
        .context("no aircraft with depth charges in the data")?;
    let state = &mut scenario.state;
    let class = state.add_class(plane);
    let (height, out, speed) = AIR_START;
    let id = state.spawn(
        "Aircraft",
        UnitKind::Aircraft,
        opensh_sim::Side::Allies,
        class,
        false,
        opensh_sim::Body {
            position: glam::DVec3::new(0.0, height, -out),
            heading: std::f64::consts::PI,
            speed,
            ..Default::default()
        },
    );
    let date = state.air.date;
    opensh_sim::guns::equip_units(vfs, state, date, &[id]);
    opensh_sim::air::equip_units(vfs, state, date, &[id]);
    scenario.title = format!("{} with a patrol aircraft", scenario.title);
    Ok(scenario)
}

/// Hands the simulation the values it uses that live in files it does not read itself
/// (the particle library's burning-oil life, `opensh_fxdata::sinking::BURNING_OIL`). Called
/// once per loaded scenario.
pub fn hand_over_data(vfs: &Vfs, state: &mut opensh_sim::SimState) {
    let mut cache = opensh_assets::AssetCache::default();
    let effect = opensh_fxdata::sinking::BURNING_OIL;
    match opensh_fxdata::sinking::generator_life(vfs, &mut cache, effect) {
        Some(life) => state.fire.set_oil_life(life),
        None => tracing::debug!("no {effect} life in the particle library: the stock oil life"),
    }
}

/// Loads a mission by virtual path, or a built-in scenario by name ([`SCENARIOS`]).
pub fn load_scenario(
    vfs: &Vfs,
    mission: Option<&str>,
    builtin: &str,
    seed: u64,
) -> Result<Scenario> {
    load_scenario_as(vfs, mission, builtin, seed, None)
}

/// [`load_scenario`] with the player's boat chosen on the single-missions page in place of
/// the mission's (`boat`; ignored by the built-in scenarios): the mission's player unit
/// takes the boat's class and its year's fit (`opensh_sim::mission::PlayerBoat`), and the
/// fit's speed and energy factors as a career's boat.
pub fn load_scenario_as(
    vfs: &Vfs,
    mission: Option<&str>,
    builtin: &str,
    seed: u64,
    boat: Option<&opensh_ui::missions::BoatChoice>,
) -> Result<Scenario> {
    let player = boat.map(crate::campaign::outfit::player_boat);
    let scenario: Result<Scenario> = match (mission, builtin) {
        (Some(path), _) => {
            let catalog = opensh_sim::data::UnitCatalog::build(vfs);
            mission::load_mission_as(vfs, &catalog, path, seed, player.as_ref())
                .map(|mut s| {
                    if player.is_some() {
                        crate::campaign::outfit::mission_boost(vfs, &mut s.state);
                    }
                    s
                })
                .map_err(Into::into)
        }
        (None, "slice") => mission::slice_scenario(vfs, seed).map_err(Into::into),
        (None, "escort") => opensh_sim::asw::slice_escort_scenario(vfs, seed).map_err(Into::into),
        (None, "air") => air_scenario(vfs, seed),
        (None, other) => bail!("unknown scenario `{other}` (slice, escort or air)"),
    };
    let mut scenario = scenario.with_context(|| match mission {
        Some(p) => format!("loading mission {p}"),
        None => format!("building the {builtin} scenario"),
    })?;
    hand_over_data(vfs, &mut scenario.state);
    tracing::info!(
        "scenario `{}`: {} units, {:?}",
        scenario.title,
        scenario.state.units.len(),
        scenario.report
    );
    if scenario.state.player().is_none() {
        tracing::warn!("the scenario has no player boat");
    }
    Ok(scenario)
}

/// Starts `scenario` at hour `h` of its own clock (`--start-hour`, a testing aid for night
/// scenes): the clock and the simulation's daylight (its sky clock, moved as the debug
/// panel moves it) both start at that hour.
pub fn start_at_hour(scenario: &mut Scenario, h: u32) {
    let h = h.min(23);
    let shift = (i64::from(h) - i64::from(scenario.start_utc.3)) * 3600;
    scenario.start_utc.3 = h;
    if let Some(sky) = scenario.state.sensors.sky.as_mut() {
        sky.shift_s += shift;
    }
}

/// The scenario the flags ask for: a campaign patrol (`--campaign`), a mission file
/// (`--mission`) or a built-in scenario (`--scenario`), with the data set's values.
pub fn load_from_args(
    vfs: &Vfs,
    rules: &crate::profile::SetRules,
    args: &crate::cli::Args,
) -> Result<Loaded> {
    if args.campaign {
        let start =
            crate::campaign::PatrolStart::parse(&args.date, &args.at, &args.boat, args.radius_km)?;
        let (scenario, patrol) =
            crate::campaign::patrol_scenario(vfs, &start, args.seed, rules.world.clone())?;
        return Ok(Loaded {
            scenario,
            own_weather: true,
            patrol: Some(patrol),
        });
    }
    let mut scenario = load_scenario(vfs, args.mission.as_deref(), args.builtin(), args.seed)?;
    let patrol = match args.mission.as_deref() {
        Some(path) if mission_world::has_world(path) => {
            mission_world::attach(vfs, &mut scenario, args.seed, rules.world.clone())?
        }
        _ => None,
    };
    Ok(Loaded {
        scenario,
        own_weather: args.mission.is_some(),
        patrol,
    })
}

/// A scenario loaded from the flags.
#[derive(Debug)]
pub struct Loaded {
    /// The scenario.
    pub scenario: Scenario,
    /// The scenario's own weather applies (missions and patrols; the built-in ones use
    /// the slice's).
    pub own_weather: bool,
    /// The campaign traffic streamer of a patrol or a single mission.
    pub patrol: Option<crate::campaign::PatrolStreamer>,
}

/// Per-tick wall time of [`Session::run`] for measurements (the career soak,
/// `documentation/game/tests.md`, "Soak"): each tick's step and the patrol's streaming after
/// it, and each system's share (`opensh_sim::step_probed`; the streaming as `streaming`).
/// With [`Session::timing`] unset the run calls `step` as before; the results are the same.
#[derive(Debug, Default)]
pub struct TickTiming {
    /// Each tick's wall time since the caller last emptied it (µs) and its slowest system
    /// with that system's time (µs).
    pub ticks: Vec<(f32, &'static str, f32)>,
    /// Seconds per system since the caller last emptied it, in the step's order.
    pub systems: Vec<(&'static str, f64)>,
    at: Option<std::time::Instant>,
    slowest: (&'static str, f64),
}

impl opensh_sim::StepProbe for TickTiming {
    fn after(&mut self, system: &'static str) {
        let now = std::time::Instant::now();
        let s = self.at.map_or(0.0, |a| (now - a).as_secs_f64());
        match self.systems.iter_mut().find(|(n, _)| *n == system) {
            Some((_, t)) => *t += s,
            None => self.systems.push((system, s)),
        }
        if s > self.slowest.1 {
            self.slowest = (system, s);
        }
        self.at = Some(now);
    }
}

/// Called after every tick of [`Session::run_observed`] with the snapshot, the tick's
/// events and the event log.
pub type TickObserver<'a> = dyn FnMut(&Snapshot, &[SimEvent], &mut EventLog) + 'a;

/// A running simulation with its mission info, fire control and event log, stepped
/// directly (headless runs and tests; window mode uses [`crate::sim_thread`]).
#[derive(Debug)]
pub struct Session {
    /// The simulation.
    pub state: SimState,
    /// Mission info.
    pub info: MissionInfo,
    /// Torpedo settings for scripted fire orders.
    pub fire: FireControl,
    /// What happened.
    pub log: EventLog,
    /// Every event so far.
    pub events: Vec<SimEvent>,
    /// The mission's starting weather (as in the file; see `sea::scenario_weather`).
    pub weather: Weather,
    /// Attack stations: notepad and recognition manual for `tdc …` orders (the manual is
    /// empty until set, e.g. from `RecognitionBook::load`).
    pub attack: AttackUi,
    /// Trails and bursts for the effects of a screenshot.
    pub effects: EffectsTracker,
    /// Gun flashes, bursts and crashes (`crate::combat`).
    pub combat: CombatTracker,
    /// Damaged and sinking ships (`crate::sinking`).
    pub ships: SinkTracker,
    /// Hits on the hulls, for their damage marks (`crate::hull_marks`).
    pub marks: crate::hull_marks::MarkTracker,
    /// Campaign traffic streaming (a patrol, a single mission), run after every tick.
    pub patrol: Option<crate::campaign::PatrolStreamer>,
    /// The periscope a headless run's start station looks through, kept up
    /// ([`Session::raise_station_scope`]): raised at the start when the boat may have it up,
    /// raised again whenever the simulation lowered it (on a data set with a periscope speed
    /// limit, while the boat was faster) and it may stand again, until a scripted periscope
    /// order for it.
    pub station_scope: Option<Scope>,
    /// The run's recording as a replay (`--record`, `crate::replay`): every tick's orders
    /// and the state hashes.
    pub recorder: Option<crate::replay::Recorder>,
    /// Per-tick timing for measurements (`None`: off).
    pub timing: Option<TickTiming>,
    /// Takes the inspection dump every N simulated seconds (`--dump-every`, `crate::dump`).
    pub sampler: Option<crate::dump::Sampler>,
    /// The script's `expect` checks (`crate::script::Checker`), looked at after every tick.
    pub checker: Option<crate::script::Checker>,
    /// The data the script's world orders read (`spawn`), given by [`Session::set_data`]
    /// (`None`: `spawn` is refused).
    pub data: Option<Vfs>,
    /// The unit index of [`Session::data`], built at the first `spawn`.
    catalog: Option<opensh_sim::data::UnitCatalog>,
}

impl Session {
    /// A session from a scenario.
    pub fn new(scenario: Scenario) -> Result<Self> {
        let info = MissionInfo::of(&scenario)?;
        let mut effects = EffectsTracker::default();
        effects.set_torpedo_classes(crate::effects::torpedo_classes(&scenario.state));
        effects.set_sea_seed(scenario.state.seed);
        let mut state = scenario.state;
        // `OPENSH_FULL_DETAIL=1`: every unit at full detail, out of play or not
        // (`documentation/simulation/detail-levels.md`, "Detail levels"; tests and debugging).
        if opensh_core::env::flag("OPENSH_FULL_DETAIL") {
            state.detail.set_force_full(true);
        }
        Ok(Self {
            fire: FireControl::of_player(&state),
            state,
            info,
            log: EventLog::default(),
            events: Vec::new(),
            weather: scenario.weather,
            attack: AttackUi::default(),
            effects,
            combat: CombatTracker::default(),
            ships: SinkTracker::default(),
            marks: Default::default(),
            patrol: None,
            station_scope: None,
            recorder: None,
            timing: None,
            sampler: None,
            checker: None,
            data: None,
            catalog: None,
        })
    }

    /// Gives the script's world orders (`spawn`) the data set.
    pub fn set_data(&mut self, vfs: Vfs) {
        self.data = Some(vfs);
        self.catalog = None;
    }

    /// Keeps the start station's periscope ([`Session::station_scope`]) up as a player at
    /// that station would: whenever the boat may have it up (alive, not over the data set's
    /// periscope speed limit, `Tuning::periscope_max_speed`, the simulation's rule that
    /// lowers it) and it is not ordered up, it is raised: at once with `at_once` (the run's
    /// start), else by an order (the mast rises over its time). `orders` are this tick's: a
    /// periscope order for that scope ends the wish (the script takes over).
    pub fn raise_station_scope(&mut self, orders: &[Order], at_once: bool) -> Option<Order> {
        let (Some(scope), Some(boat)) = (self.station_scope, self.state.player()) else {
            return None;
        };
        if orders.iter().any(|o| {
            o.unit == boat
                && matches!(o.command, opensh_sim::Command::Periscope { scope: s, .. } if s == scope)
        }) {
            self.station_scope = None;
            return None;
        }
        let body = &self.state.bodies[boat.index()];
        let slow = self
            .state
            .tuning
            .periscope_max_speed
            .is_none_or(|v| body.speed.abs() <= v)
            || !opensh_sim::sensors::periscope::speed_rule_applies(&self.state, boat, body);
        let periscopes = &mut self.state.sensors.periscopes;
        let down = periscopes
            .mast(boat, scope)
            .is_some_and(|m| m.ordered < 1.0);
        if !(slow && down && self.state.units[boat.index()].alive) {
            return None;
        }
        if at_once {
            periscopes.set(boat, scope, 1.0);
            return None;
        }
        Some(Order {
            unit: boat,
            command: opensh_sim::Command::Periscope {
                scope,
                extension: 1.0,
            },
        })
    }

    /// Runs `ticks` ticks, giving the scripted orders at their ticks (entries before the
    /// current tick are given at once). `view_bearing` gives the default torpedo course
    /// (compass radians) for fire orders without one, from the snapshot at that moment.
    pub fn run(
        &mut self,
        script: &[ScriptEntry],
        ticks: u64,
        view_bearing: impl Fn(&Snapshot) -> f64,
    ) {
        self.run_observed(script, ticks, view_bearing, None);
    }

    /// Like [`Session::run`], calling `observer` after every tick with the snapshot, the
    /// tick's events and the event log (after the log has taken them), e.g. for sound.
    pub fn run_observed(
        &mut self,
        script: &[ScriptEntry],
        ticks: u64,
        view_bearing: impl Fn(&Snapshot) -> f64,
        mut observer: Option<&mut TickObserver<'_>>,
    ) {
        let end = self.state.tick.0 + ticks;
        let mut next = script.partition_point(|e| e.at < self.state.tick);
        // Entries already due (e.g. a script for a session that ran before) go first.
        let mut due: Vec<ScriptEntry> = script[..next].to_vec();
        let mut world_events = Vec::new();
        let mut tick_events = Vec::new();
        if self.log.needs_baseline() {
            self.log.observe(&Snapshot::capture(&self.state));
        }
        if let Some(c) = self.checker.as_mut() {
            c.observe(&self.state, &self.log, &self.events);
        }
        while self.state.tick.0 < end {
            while next < script.len() && script[next].at <= self.state.tick {
                due.push(script[next].clone());
                next += 1;
            }
            world_events.clear();
            let mut orders = if due.is_empty() {
                Vec::new()
            } else {
                self.orders(&due, &view_bearing, &mut world_events)
            };
            due.clear();
            tick_events.clear();
            tick_events.append(&mut world_events);
            let raise = self.raise_station_scope(&orders, false);
            orders.extend(raise);
            if let Some(r) = self.recorder.as_mut() {
                r.record(self.state.tick, &orders, &[]);
            }
            // The ticks read no data (`documentation/game/threads.md`).
            let watch = opensh_vfs::stats::watch_thread();
            let started = self.timing.as_mut().map(|t| {
                let now = std::time::Instant::now();
                t.at = Some(now);
                t.slowest = ("", 0.0);
                now
            });
            match self.timing.as_mut() {
                Some(t) => opensh_sim::step_probed(&mut self.state, &orders, &mut tick_events, t),
                None => step(&mut self.state, &orders, &mut tick_events),
            }
            if let Some(p) = self.patrol.as_mut() {
                p.after_tick(&mut self.state, &tick_events, &[]);
                for line in p.take_news() {
                    self.log.push(self.state.tick, line);
                }
            }
            if let (Some(t), Some(started)) = (self.timing.as_mut(), started) {
                opensh_sim::StepProbe::after(t, "streaming");
                let (system, s) = t.slowest;
                t.ticks.push((
                    started.elapsed().as_secs_f32() * 1e6,
                    system,
                    s as f32 * 1e6,
                ));
            }
            drop(watch);
            if let Some(s) = self.sampler.as_mut() {
                s.after_tick(&self.state, &self.info, &self.log);
            }
            if let Some(r) = self.recorder.as_mut() {
                r.after_tick(&self.state, self.patrol.as_ref());
            }
            // Orders are echoed and arrivals noticed from snapshots: after every order and
            // once per second.
            let look = !orders.is_empty()
                || !tick_events.is_empty()
                || self
                    .state
                    .tick
                    .0
                    .is_multiple_of(u64::from(TICKS_PER_SECOND));
            if look || observer.is_some() {
                let snap = Snapshot::capture(&self.state);
                if look {
                    self.log.observe(&snap);
                    self.log.extend(&tick_events, Some(&snap));
                    self.effects.on_events(&tick_events);
                    self.effects.set_sea(&self.state.sea);
                    self.effects.observe(&snap);
                    self.ships.on_events(&tick_events);
                    self.ships.observe(&snap);
                    self.marks.on_events(&tick_events, &snap);
                    self.marks.observe(&snap);
                    if tick_events
                        .iter()
                        .any(|e| matches!(e.kind, opensh_sim::SimEventKind::GunFired { .. }))
                    {
                        let view = CombatView::capture(&self.state, &tick_events);
                        self.combat.observe(&view, snap.tick.seconds());
                    }
                    self.combat.on_events(&tick_events, &snap);
                }
                if let Some(observe) = observer.as_mut() {
                    observe(&snap, &tick_events, &mut self.log);
                }
                self.events.append(&mut tick_events);
            }
            if let Some(c) = self.checker.as_mut() {
                c.observe(&self.state, &self.log, &self.events);
            }
        }
    }

    /// The orders for scripted actions given now. World orders are carried out at once
    /// (their log line goes to the event log, the events they make into `events`); the
    /// rest come back as the player's orders.
    fn orders(
        &mut self,
        due: &[ScriptEntry],
        view_bearing: &impl Fn(&Snapshot) -> f64,
        events: &mut Vec<SimEvent>,
    ) -> Vec<Order> {
        let mut orders = Vec::new();
        for e in due {
            // Each entry sees the world the entries before it made.
            let snap = Snapshot::capture(&self.state);
            let view_bearing = view_bearing(&snap);
            let action = match &e.action {
                ScriptAction::World(order) => {
                    let line = self.world_order(order, events);
                    self.log.push(snap.tick, line);
                    continue;
                }
                // Checks are the checker's (`Session::checker`).
                ScriptAction::Expect(_) => continue,
                ScriptAction::Player(a) => *a,
                ScriptAction::Aim(aim) => match self.aimed_fire(aim) {
                    Ok((action, line)) => {
                        self.log.push(snap.tick, line);
                        action
                    }
                    Err(why) => {
                        tracing::warn!("scripted {aim:?}: {why}");
                        self.log.push(snap.tick, format!("script: fire: {why}"));
                        continue;
                    }
                },
            };
            let Some(player) = snap.player.as_ref() else {
                tracing::warn!("scripted orders ignored: no player boat");
                continue;
            };
            let body = &self.state.bodies[player.id.index()];
            let at = Instruments {
                player,
                heading: body.heading,
                depth: player.keel_depth,
                periscope_depth: periscope_depth(player),
                view_bearing,
            };
            let commands = match action {
                Action::Attack(action) => {
                    // Scripts lock on the contact nearest the view bearing.
                    let ctx = AttackContext {
                        snap: &snap,
                        view_bearing,
                        pick: TargetPick::Crosshair(None),
                    };
                    let out = self.attack.apply(action, &ctx, &mut self.fire);
                    if let Some(text) = out.message {
                        self.log.push(snap.tick, text);
                    }
                    for text in out.more {
                        self.log.push(snap.tick, text);
                    }
                    out.commands
                }
                Action::Gun(g) => {
                    let stations = opensh_sim::guns::station_views(&self.state, player.id);
                    let c = opensh_hud::guns_ui::command(g, &stations, &snap, view_bearing);
                    match &c {
                        Some(cmd) => {
                            if let Some(r) = opensh_hud::guns_ui::reply(cmd, &stations) {
                                self.log.report(snap.tick, r);
                            }
                        }
                        None => tracing::warn!("scripted gun order {g:?} has no effect"),
                    }
                    c.into_iter().collect()
                }
                Action::Fire(spec)
                    if let Some(c) = crate::controls::fire_through_tdc(&spec, &at, &self.fire) =>
                {
                    c
                }
                action => {
                    let commands = to_commands(action, &at, &self.fire);
                    if commands.is_empty() {
                        tracing::warn!("scripted order {action:?} has no effect");
                    }
                    commands
                }
            };
            orders.extend(commands.into_iter().map(|command| Order {
                unit: player.id,
                command,
            }));
        }
        orders
    }

    /// Carries out a world order now; the line for the event log.
    fn world_order(&mut self, order: &WorldOrder, events: &mut Vec<SimEvent>) -> String {
        if matches!(order, WorldOrder::Spawn(_))
            && self.catalog.is_none()
            && let Some(vfs) = &self.data
        {
            self.catalog = Some(opensh_sim::data::UnitCatalog::build(vfs));
        }
        let data = match (&self.data, &self.catalog) {
            (Some(vfs), Some(catalog)) => Some(opensh_sim::scenario_ops::Data {
                vfs,
                catalog,
                date: self.info.date_yyyymmdd(),
            }),
            _ => None,
        };
        match opensh_sim::scenario_ops::apply(&mut self.state, data, order, events) {
            Ok(line) => format!("script: {line}"),
            Err(why) => {
                tracing::warn!("scripted {order:?}: {why}");
                format!("script: {why}")
            }
        }
    }

    /// `fire [tube] at=<unit>`: the fire order on the straight-running intercept bearing of
    /// the unit, and the log line saying what was chosen.
    fn aimed_fire(&self, aim: &AimedFire) -> Result<(Action, String), String> {
        use opensh_sim::scenario_ops::resolve;
        let boat = self.state.player().ok_or("there is no player boat")?;
        let target = resolve(&self.state, aim.target)?;
        let tube = aim.tube.unwrap_or(self.fire.tube);
        let setting = aim.speed.unwrap_or(self.fire.speed);
        let torpedo = self
            .state
            .weapons
            .torpedo_speed(boat, tube, setting)
            .ok_or_else(|| format!("tube {tube} holds no torpedo"))?;
        let (me, them) = (
            &self.state.bodies[boat.index()],
            &self.state.bodies[target.index()],
        );
        let rel = them.position - me.position;
        let velocity = them.forward() * them.speed;
        let (bearing, seconds) = crate::script::intercept(rel, velocity, torpedo)
            .ok_or_else(|| format!("a {torpedo:.1} m/s torpedo cannot catch unit {}", target.0))?;
        let degrees = compass_degrees(bearing);
        let line = format!(
            "script: fire tube {tube} at unit {}: bearing {degrees:.1}, range {:.0} m, torpedo {torpedo:.1} m/s, run {seconds:.0} s",
            target.0,
            rel.x.hypot(rel.z)
        );
        let spec = FireSpec {
            tube: Some(tube),
            bearing_deg: Some(degrees),
            depth: aim.depth,
            speed: aim.speed,
        };
        Ok((Action::Fire(spec), line))
    }

    /// A text dump of the current state (for tests and comparisons).
    pub fn dump(&self) -> String {
        dump(&Snapshot::capture(&self.state), &self.info, &self.log)
    }
}

/// A text dump of a snapshot: time, every unit, the player's instruments, contacts and the
/// event log. One item per line, stable formatting.
pub fn dump(snap: &Snapshot, info: &MissionInfo, log: &EventLog) -> String {
    let seconds = snap.tick.seconds();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "tick {} ({} s), {} {}",
        snap.tick.0,
        seconds,
        format_utc(&info.time_at(seconds)),
        info.clock_label()
    );
    for u in &snap.units {
        let kind = match u.kind {
            UnitKind::Submarine => "submarine",
            UnitKind::Ship => "ship",
            UnitKind::Torpedo => "torpedo",
            UnitKind::Aircraft => "aircraft",
        };
        let _ = writeln!(
            out,
            "unit {} {kind} {:?} \"{}\" ({}) alive={} pos=({:.1}, {:.1}, {:.1}) heading={:.1} speed={:.2}kn depth={:.1} pitch={:.2} calm_pitch={:.2} integrity={:.2}",
            u.id.0,
            u.side,
            u.name,
            u.class,
            u.alive,
            u.position.x,
            u.position.y,
            u.position.z,
            compass_degrees(u.heading),
            u.speed * MS_TO_KNOTS,
            -u.position.y,
            u.pitch.to_degrees(),
            (u.pitch - u.wave_pitch).to_degrees(),
            u.integrity
        );
    }
    let h = &snap.hazards;
    if !(h.mines.is_empty() && h.nets.is_empty() && h.survivors.is_empty()) {
        let _ = writeln!(
            out,
            "hazards mines_in_view={} net_panels_in_view={} survivors={}",
            h.mines.len(),
            h.nets.len(),
            h.survivors.len()
        );
    }
    if let Some(p) = &snap.player {
        let _ = writeln!(
            out,
            "player unit {} telegraph={:?} course={} keel_depth={:.1} depth_ordered={:.1} rudder={:.1}",
            p.id.0,
            p.telegraph,
            p.ordered_course
                .map_or("none".into(), |c| format!("{:.1}", c.to_degrees())),
            p.keel_depth,
            p.ordered_depth,
            p.rudder.to_degrees()
        );
        for (name, v) in ["attack", "observation"].iter().zip(&p.periscopes) {
            let _ = writeln!(
                out,
                "periscope {name} extension={:.2} ordered={:.2} head_above_water={:.2} sees={}",
                v.extension, v.ordered, v.head_height, v.sees
            );
        }
        for t in &p.tubes {
            let _ = writeln!(
                out,
                "tube {} loaded={} reload={:.0}s",
                t.index,
                t.loaded.as_deref().unwrap_or("-"),
                t.reload_seconds
            );
        }
    }
    for c in &snap.contacts {
        let _ = writeln!(
            out,
            "contact unit {} bearing={:.1} range={:.0}m",
            c.target.0,
            compass_degrees(c.bearing),
            c.range
        );
    }
    for (tick, line) in log.recent(usize::MAX) {
        let _ = writeln!(out, "event {:.1}s {line}", tick.seconds());
    }
    out
}

/// Metres per second to knots.
pub use opensh_core::units::MS_TO_KNOTS;

/// Seconds for `ticks` ticks.
pub fn ticks_to_seconds(ticks: u64) -> f64 {
    Tick(ticks).seconds()
}

/// Ticks for `seconds` (rounded down).
pub fn seconds_to_ticks(seconds: f64) -> u64 {
    (seconds.max(0.0) * f64::from(TICKS_PER_SECOND)) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_hud::clock::format_elapsed;

    #[test]
    fn time_formatting() {
        let info = MissionInfo {
            start: opensh_core::astro::UtcDateTime::new(1941, 6, 1, 23, 59, 0.0).unwrap(),
            origin_lat_lon: (50.0, -20.0),
            clock_offset_h: 0,
        };
        assert_eq!(format_utc(&info.time_at(90.0)), "1941-06-02 00:00:30");
        // A zone clock: the HUD shows the local time, the sky gets UTC an hour later.
        let local = MissionInfo {
            clock_offset_h: -1,
            ..info
        };
        assert_eq!(format_utc(&local.time_at(90.0)), "1941-06-02 00:00:30");
        assert_eq!(
            format_utc(&local.julian_at(90.0).to_utc()),
            "1941-06-02 01:00:30"
        );
        assert_eq!(local.clock_label(), "UTC-1");
        assert_eq!(format_elapsed(3725.9), "1:02:05");
        assert_eq!(info.date_yyyymmdd(), 19410601);
    }
}
