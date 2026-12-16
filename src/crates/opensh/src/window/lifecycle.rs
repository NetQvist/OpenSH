//! A mission's life in the window: start, loading behind the loading screen, the menu
//! pausing it, its window parts of a save, its end.

use super::scene::SceneStart;
use super::*;

/// Where a mission starts with the original's HUD and no `--station` or `--view`: the
/// command room (as the original's missions do; the observer, 2026-12-13).
const START_STATION: &str = "command-room";

/// The game's parts the preload works on (`crate::preload::Parts`).
macro_rules! preload_parts {
    ($game:ident, $renderer:ident, $vfs:ident, $snap:ident) => {
        crate::preload::Parts {
            renderer: $renderer,
            vfs: $vfs,
            hud: $game.hud.ghud.as_mut(),
            interiors: &mut $game.scene.interiors,
            world: &$game.scene.world,
            crews: &mut $game.scene.crews,
            boat: $snap
                .player
                .as_ref()
                .and_then(|p| $snap.units.get(p.id.index()).filter(|u| u.id == p.id)),
            guns: &$game.scene.combat_view.stations,
        }
    };
}

/// What [`Game::new`] needs that depends only on the data, the text language and the
/// mission's place and date, made on workers from the moment the scenario is read: the
/// log's messages, the recognition manual and the map; the ground textures of the season;
/// the boat's rooms (`crate::preload`). Its parts made the loading screen's longest frame
/// (`documentation/game/load-benchmark/README.md`).
pub(super) struct Prelude {
    texts: std::thread::JoinHandle<(Messages, RecognitionBook, MapState)>,
    ground: Option<
        std::thread::JoinHandle<Result<Option<opensh_render::terrain::PreparedTerrainLook>>>,
    >,
    rooms: Option<std::thread::JoinHandle<crate::interior::PreparedRooms>>,
    strips: std::thread::JoinHandle<crate::effects::HullStrips>,
}

impl std::fmt::Debug for Prelude {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Prelude").finish_non_exhaustive()
    }
}

impl Prelude {
    /// Sets the start hour of `scenario` (`--start-hour`; before anything reads its
    /// date) and starts the workers.
    pub(super) fn start(
        vfs: &Vfs,
        args: &Args,
        scenario: &mut opensh_sim::mission::Scenario,
        land: Option<&Arc<LandData>>,
        lang: &str,
    ) -> Result<Self> {
        if let Some(h) = args.start_hour {
            crate::session::start_at_hour(scenario, h);
        }
        let info = MissionInfo::of(scenario)?;
        let texts = {
            let (vfs, lang) = (vfs.clone(), lang.to_string());
            std::thread::Builder::new()
                .name("game texts".into())
                .spawn(move || {
                    let messages = crate::memory::with_tag(crate::memory::Tag::HUD, || {
                        Messages::load(&vfs, &lang)
                    });
                    let book = crate::memory::with_tag(crate::memory::Tag::HUD, || {
                        RecognitionBook::load(&vfs, &lang)
                    });
                    let map = crate::memory::with_tag(crate::memory::Tag::MAP, || {
                        MapState::new(&info, Some(&vfs), messages.clone())
                    });
                    (messages, book, map)
                })
                .context("starting the game's texts")?
        };
        let ground = land.cloned().and_then(|data| {
            let vfs = vfs.clone();
            std::thread::Builder::new()
                .name("ground textures".into())
                .spawn(move || {
                    crate::memory::with_tag(crate::memory::Tag::LAND, || {
                        Land::look(&vfs, &data, &info)
                    })
                })
                .inspect_err(|e| tracing::warn!("ground textures: {e}"))
                .ok()
        });
        // The hull washes' strips of the units' classes (`crate::effects::hull_strips`).
        let strips = {
            let state = &scenario.state;
            let units: Vec<(String, opensh_sim::UnitKind, String)> = state
                .units
                .iter()
                .map(|u| {
                    let c = &state.classes[u.class.0 as usize];
                    (c.name.clone(), u.kind, c.model.clone())
                })
                .collect();
            let vfs = vfs.clone();
            std::thread::Builder::new()
                .name("hull strips".into())
                .spawn(move || {
                    let mut strips = crate::effects::HullStrips::default();
                    strips.read(
                        &vfs,
                        units.iter().map(|(c, k, m)| (c.as_str(), *k, m.as_str())),
                    );
                    strips
                })
                .context("starting the hull strips")?
        };
        let state = &scenario.state;
        let class = state
            .player()
            .map(|id| state.class_of(id).name.clone())
            .unwrap_or_default();
        let rooms = crate::preload::spawn_rooms(vfs.roots().to_vec(), &class);
        Ok(Self {
            texts,
            ground,
            rooms,
            strips,
        })
    }

    /// Whether [`Game::new`] can take it without waiting (the rooms come later).
    pub(super) fn is_ready(&self) -> bool {
        self.texts.is_finished()
            && self.strips.is_finished()
            && self.ground.as_ref().is_none_or(|g| g.is_finished())
    }
}

/// What [`Game::new`] makes a mission from besides the shell's own parts: the loaded
/// scenario, the land's data, the original HUD (`None`: the text HUD) and its orders
/// model, the prelude's workers and whether the simulation records or plays a replay.
pub(super) struct GameStart {
    /// The loaded scenario.
    pub(super) loaded: Loaded,
    /// The land's data (`None`: no land).
    pub(super) land: Option<Arc<LandData>>,
    /// The original HUD.
    pub(super) ghud: Option<GameHud>,
    /// The orders model of the HUD (a patrol's board gives one otherwise).
    pub(super) orders: Option<OrdersModel>,
    /// The workers started with the scenario.
    pub(super) prelude: Prelude,
    /// Recording or playing a replay.
    pub(super) replay: crate::sim_thread::ReplayMode,
}

impl std::fmt::Debug for GameStart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GameStart").finish_non_exhaustive()
    }
}

/// A mission's start conditions ([`Game::start_conditions`]).
struct Conditions {
    info: MissionInfo,
    weather: opensh_sim::mission::Weather,
    sea_type: Option<i64>,
    sea_state: SeaState,
    visibility: f64,
}

impl Game {
    /// Starts a mission: weather and sea, the simulation thread (paused until
    /// [`Game::begin`]), maps, log and an empty world; waits for the first snapshot.
    /// Models load with [`Game::load_step`]. The log's lines and the recognition manual's
    /// names are in the text language of the start's prelude ([`Prelude::start`]). The
    /// simulation records the game or plays a replay back as the start says
    /// (`crate::replay`).
    pub(super) fn new(
        renderer: &mut Renderer,
        vfs: &Vfs,
        rules: &crate::profile::SetRules,
        args: &Args,
        sound: Option<&mut GameAudio>,
        size: PhysicalSize<u32>,
        start: GameStart,
    ) -> Result<Game> {
        let mut probe = crate::bench::Probe::new("game made");
        let GameStart {
            loaded,
            land,
            ghud,
            orders,
            prelude,
            replay,
        } = start;
        // The start hour is set already (`Prelude::start`).
        let (mut scenario, own_weather) = (loaded.scenario, loaded.own_weather);
        let Prelude {
            texts,
            ground,
            rooms,
            strips,
        } = prelude;
        let Conditions {
            info,
            weather,
            sea_type,
            sea_state,
            visibility,
        } = Self::start_conditions(
            vfs,
            args,
            &mut scenario,
            own_weather,
            sound,
            replay.is_play(),
        )?;
        let mut view = start_view(args, rules)?;
        if let Some(p) = Snapshot::capture(&scenario.state).player {
            view.periscope_height = crate::session::periscope_camera_height(&p, view.mode);
        }
        let compression = level_at_least(args.compression);
        let script = match &args.script {
            Some(s) => crate::script::parse(s)?,
            None => Vec::new(),
        };
        probe.at("weather and view");
        let mut sea = SeaWorker::spawn(scenario.state.seed)?;
        sea.set_uploader(Some(renderer.ocean_uploader()));
        let board = loaded
            .patrol
            .as_ref()
            .and_then(|p| p.board())
            .map(crate::campaign::career::BoardReader::new);
        let orders = orders.or_else(|| board.as_ref().map(|b| b.orders()));
        probe.at("sea worker");
        crate::seabed::install(&mut scenario.state, land.as_ref());
        probe.at("sea floor");
        let mut effects = EffectsTracker::default();
        effects.set_torpedo_classes(crate::effects::torpedo_classes(&scenario.state));
        effects.set_sea_seed(scenario.state.seed);
        effects.set_hull_strips(
            strips
                .join()
                .map_err(|_| anyhow::anyhow!("the hull strips failed"))?,
        );
        // The career's fitted tower and guns on the player's model (before the state goes).
        probe.at("effects");
        let player_fit = crate::world::fitted::PlayerFit::of(vfs, &scenario.state);
        probe.at("player fit");
        let player_course = std::mem::take(&mut scenario.state.player_course);
        let sim = SimThread::spawn_with(scenario.state, compression, true, loaded.patrol, replay)?;
        let board = board.map(|mut b| {
            b.send_requests_to(sim.sender());
            b
        });
        probe.at("simulation thread");
        let (messages, book, mut map) = texts
            .join()
            .map_err(|_| anyhow::anyhow!("the game's texts failed"))?;
        probe.at("messages, recognition manual and map");
        map.seed_course(&player_course);
        map.goal = board.as_ref().and_then(|b| b.goal());
        let mut log = EventLog::new(messages, rules.reports.clone());
        log.set_visibility(visibility);
        let mut world = crate::memory::with_tag(crate::memory::Tag::MODELS, || {
            World::new(renderer, info.date_yyyymmdd())
        })?;
        world.set_player_fit(player_fit);
        probe.at("world");
        let land = mission_land(renderer, vfs, land, ground, &info);
        probe.at("land");
        let data_effects = opensh_app::data_effects::DataEffectSet::load(
            vfs,
            &mut opensh_assets::AssetCache::new(),
        );
        let mut scene = Scene3d::new(SceneStart {
            world,
            land,
            sky: MissionSky::new(info, mission_weather(&weather, &info, sea_type))
                .with_water(vfs, sea_type),
            effects,
            sea,
            sea_state,
            markers: args.markers,
        });
        crate::effects::use_data_effects(&data_effects, &mut scene.effects, &mut scene.combat);
        scene
            .event_cam
            .set_impact(crate::event_cam::ImpactShake::load(vfs));
        probe.at("sky and scene");
        // The shell sets the settings' table right after (`Shell::key_map`).
        let keymap = crate::keymap::KeyMap::default();
        let attack_messages = log.messages().clone();
        let mut game = Game {
            info,
            size,
            link: SimLink::new(sim, compression, script),
            scene,
            hud: HudLayer::new(ghud, orders, args.show_controls),
            input: Input::new(keymap, !args.quiet()),
            frame_stats: FrameStats::default(),
            log,
            fire: FireControl::default(),
            view,
            map,
            attack: AttackUi::new(book, attack_messages),
            crew: CrewScreen {
                open: args.crew,
                selected: None,
            },
            last_frame: None,
            last_view_mode: None,
            stations: StationTrail::default(),
            board,
            patrol_end: None,
            mission: None,
            detected: false,
            lost_seen: None,
            loss: crate::loss::LossWatch::default(),
            behind_page: false,
            spotting: crate::spotting::Spotting::default(),
            sonar: crate::sonar_watch::SonarWatch::default(),
            hydrophone: crate::hydrophone::HydrophoneStation::default(),
            gun_hand: crate::gun_hand::GunHand::default(),
            memory: crate::memory::Periodic::new(MEMORY_REPORT_INTERVAL),
            debug: crate::debug_weather::DebugPanel::new(args.debug, &info),
            gramophone: (0, None),
        };
        // A mission starts in the command room, as the original's does; `--station` or a
        // `--view` other than the default picks another start.
        let start = args.station.as_deref().or_else(|| {
            (game.hud.ghud.is_some() && args.view == crate::cli::DEFAULT_VIEW)
                .then_some(START_STATION)
        });
        if let Some(name) = start {
            match crate::game_hud::parse_station(name) {
                Some(s) => game.set_station(s),
                None => anyhow::bail!("unknown station `{name}`"),
            }
        }
        game.scene.preload.set_rooms(rooms);
        probe.at("station");
        game.wait_first_snapshot();
        probe.at("first snapshot");
        Ok(game)
    }

    /// The mission's start conditions: the weather drawn (`sound` follows it) and, unless a
    /// replay is `playing` (its start keeps the recorded weather), started in the state;
    /// the sea, the sensors' visibility and the torpedoes' date.
    fn start_conditions(
        vfs: &Vfs,
        args: &Args,
        scenario: &mut opensh_sim::mission::Scenario,
        own_weather: bool,
        sound: Option<&mut GameAudio>,
        playing: bool,
    ) -> Result<Conditions> {
        // The simulation's sea must be the one drawn (same weather, seed and wave parameters).
        let weather = sea::scenario_weather(scenario.weather, own_weather, args.wind);
        if let Some(s) = sound {
            s.begin_mission();
            s.set_weather(weather.wind_speed, weather.precip);
        }
        let sea_state = sea::sea_state(&weather);
        let info = MissionInfo::of(scenario)?;
        let sea_type = crate::sky::sea_type(vfs, &info);
        // The weather (and the sea of its wind) starts here and changes by the scenario's
        // rules (`opensh_sim::weather`); a replay's start keeps its recorded weather.
        if !playing {
            crate::sky::start_weather(&mut scenario.state, weather, &info, sea_type);
            crate::sky::force_weather_changes(&mut scenario.state, args.weather_at.as_deref())?;
        }
        scenario.state.sea.prepare();
        // The sensors see as far as the picture shows (fog, rain, spray; headless the same).
        let visibility = crate::sky::sensor_visibility(&weather, &info, sea_type);
        if !playing && !crate::sky::is_restored(&scenario.state) {
            scenario.state.sensors.environment.visibility = visibility;
        }
        // Dated torpedo failures follow the mission's (or the patrol's) date.
        scenario.state.weapons.config.date = Some(info.date_yyyymmdd());
        Ok(Conditions {
            info,
            weather,
            sea_type,
            sea_state,
            visibility,
        })
    }

    /// Waits (up to 5 s) for the simulation's first snapshot: published at once, its units
    /// are what loads.
    fn wait_first_snapshot(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.link.interp.latest().is_none() && Instant::now() < deadline {
            self.drain(None);
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Loads unit models for about `budget`; the share loaded so far, `None` when all are.
    pub(super) fn load_step(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        budget: Duration,
    ) -> Option<f32> {
        let snap = self.link.latest()?;
        let start = Instant::now();
        // Models stream around the camera: only the units near it load now.
        let frame = self.view.frame(
            &crate::headless::snapshot_poses(&snap),
            snap.player.as_ref().map(|p| p.id),
        );
        self.scene.world.set_focus(Some(frame.origin));
        // What the stations show decodes and builds on workers meanwhile.
        self.scene
            .preload
            .start(preload_parts!(self, renderer, vfs, snap));
        let total = *self
            .scene
            .load_total
            .get_or_insert_with(|| self.scene.world.models_to_load(&snap.units));
        // The models build on worker threads (`crate::world` batch) and go onto the GPU in
        // the units' order, a budget per frame.
        let building = {
            let _tag = crate::memory::scope(crate::memory::Tag::MODELS);
            crate::bench::slow("models: start", || {
                self.scene.world.start_batch(vfs, &snap.units)
            });
            crate::bench::slow("models: upload step", || {
                self.scene
                    .world
                    .step_batch(renderer, budget.saturating_sub(start.elapsed()))
            })
        };
        if !building {
            // Whatever the batch did not cover loads here (nothing, normally).
            for u in &snap.units {
                if start.elapsed() >= budget {
                    break;
                }
                if !self.scene.world.is_prepared(u) {
                    let _tag = crate::memory::scope(crate::memory::Tag::MODELS);
                    self.scene
                        .world
                        .prepare(renderer, vfs, std::slice::from_ref(u));
                }
            }
        }
        let left = self.scene.world.models_to_load(&snap.units);
        if left == 0 {
            crate::bench::load_mark("models in");
        }
        // The stations' pages and rooms from the workers (`crate::preload`) go on the GPU
        // as they finish, meanwhile; the crews on the boat need its model.
        let preloading = self.scene.preload.step(
            preload_parts!(self, renderer, vfs, snap),
            left == 0,
            budget
                .saturating_sub(start.elapsed())
                .max(crate::preload::MIN_STEP),
        );
        if left > 0 {
            return Some((1.0 - left as f32 / total.max(1) as f32) * (1.0 - LAND_SHARE));
        }
        if preloading {
            return Some(1.0 - LAND_SHARE);
        }
        crate::bench::load_mark("stations in");
        // Then the land around the start: tiles build on the workers meanwhile.
        let since = *self.scene.land_wait.get_or_insert(start);
        let land = self.scene.land.as_mut()?;
        let cap = UploadCap {
            tiles: usize::MAX,
            budget: budget.saturating_sub(start.elapsed()),
        };
        let land_tag = crate::memory::scope(crate::memory::Tag::LAND);
        let updated = crate::bench::slow("land step", || land.update(renderer, &frame, cap));
        drop(land_tag);
        if let Err(e) = updated {
            tracing::warn!("land: {e:#}");
            return None;
        }
        if land.ready() {
            tracing::info!("{} (loaded in {:.2?})", land.summary(), since.elapsed());
            return None;
        }
        if since.elapsed() > LAND_LOAD_TIMEOUT {
            tracing::warn!(
                "land: still loading after {LAND_LOAD_TIMEOUT:.0?}; {}",
                land.summary()
            );
            return None;
        }
        Some(1.0 - LAND_SHARE * 0.5)
    }

    /// True once the load reads nothing more from the data that its workers share
    /// (`opensh_assets::shared`): the unit models in view are in and the stations'
    /// preload has built everything (the land reads its own files).
    pub(super) fn load_reads_done(&self) -> bool {
        self.scene.preload.built()
            && self
                .link
                .latest()
                .is_some_and(|snap| self.scene.world.models_to_load(&snap.units) == 0)
    }

    /// Everything loaded: eyes from the boat's model, the first sea, time runs.
    pub(super) fn begin(&mut self) {
        if let Some(snap) = self.link.latest() {
            if let Some(boat) = snap
                .player
                .as_ref()
                .and_then(|p| snap.units.get(p.id.index()))
            {
                self.view.set_eyes(self.scene.world.shape(boat));
            }
            // The first frame shows the sea, not an empty horizon.
            self.scene
                .sea
                .update(self.scene.sea_state, snap.tick.seconds());
            self.scene.sea.wait_first(Duration::from_secs(5));
        }
        self.link.sim.send(SimControl::Pause(false));
        self.link.paused = false;
        self.hud.dirty = true;
        self.memory = crate::memory::Periodic::new(MEMORY_REPORT_INTERVAL);
        eprintln!("press F1 in the window for the list of controls; Esc opens the menu");
    }

    /// The menu opens over the game: time stops.
    pub(super) fn pause_for_menu(&mut self) {
        self.link.paused_before_menu = self.link.paused;
        self.input.end_drag();
        if !self.link.paused {
            self.link.sim.send(SimControl::Pause(true));
        }
    }

    /// Back from the menu: time runs again unless it was paused before.
    pub(super) fn resume(&mut self) {
        if !self.link.paused_before_menu {
            self.link.sim.send(SimControl::Pause(false));
        }
        self.last_frame = None;
        self.hud.dirty = true;
    }

    /// Ends the mission: the simulation and sea threads stop, the GPU resources go; the
    /// HUD is handed back for the next mission.
    pub(super) fn release(mut self, renderer: &mut Renderer) -> Option<GameHud> {
        let mut ghud = self.hud.ghud.take();
        if let Some(h) = ghud.as_mut() {
            h.release(renderer);
        }
        if let Err(e) = renderer.set_secondary_view(None) {
            tracing::warn!("event camera: {e}");
        }
        renderer.set_world_hidden(false);
        if let Err(e) = renderer.set_ui(None) {
            tracing::warn!("clearing the HUD layer: {e}");
        }
        self.scene.report_sea();
        self.frame_stats.report(self.size);
        self.scene.release(renderer);
        ghud
    }

    /// What the performance overlay shows of the game (`crate::perf`).
    pub(super) fn perf_context(&self) -> crate::perf::Context {
        crate::perf::Context {
            compression: self.link.compression,
            effective: self.link.effective,
            paused: self.link.paused,
            hud_texture_bytes: self.hud.ghud.as_ref().map(GameHud::texture_bytes),
        }
    }

    /// Writes the window's parts of a patrol save (`crate::saves`): the maps' drawings,
    /// the message log, radio page and captain's log, the notepad and the TDC panel's
    /// selection, the station and camera, the crew's reaction clocks.
    pub(super) fn save_parts(&self, doc: &mut opensh_save::SaveDoc) {
        use crate::saves;
        saves::save_map(&self.map, doc.section_mut(saves::MAP_SECTION));
        saves::save_log(
            &self.log,
            &self.hud.radio,
            &self.hud.captains_log,
            doc.section_mut(saves::LOG_SECTION),
        );
        let notepad = doc.section_mut(saves::NOTEPAD_SECTION);
        saves::save_notepad(&self.attack.notepad, &self.fire, notepad);
        let view = doc.section_mut(saves::VIEW_SECTION);
        saves::save_view(self.station(), &self.view, view);
        saves::save_crew(&self.scene.crews, doc.section_mut(saves::CREW_SECTION));
        self.scene.marks.save(doc.section_mut(saves::MARKS_SECTION));
    }

    /// Restores what [`Self::save_parts`] wrote into the game just made from a save (a
    /// part that does not read is logged and left as at a mission start).
    pub(super) fn load_parts(&mut self, doc: &opensh_save::SaveDoc) {
        use crate::saves;
        if let Some(s) = doc.section(saves::MAP_SECTION)
            && let Err(e) = saves::load_map(&mut self.map, s)
        {
            tracing::warn!("map drawings of the save not restored: {e}");
        }
        if let Some(s) = doc.section(saves::LOG_SECTION) {
            match saves::load_log(
                &mut self.log,
                &mut self.hud.radio,
                &mut self.hud.captains_log,
                s,
            ) {
                // The career board's radio lines are in the restored log already.
                Ok(()) => {
                    if let Some(b) = self.board.as_mut() {
                        b.mark_radio_seen();
                    }
                }
                Err(e) => tracing::warn!("message log of the save not restored: {e}"),
            }
        }
        if let Some(s) = doc.section(saves::NOTEPAD_SECTION)
            && let Err(e) = saves::load_notepad(&mut self.attack.notepad, &mut self.fire, s)
        {
            tracing::warn!("notepad of the save not restored: {e}");
        }
        // Saves from before the hull marks lack the section: the hulls start clean.
        if let Some(s) = doc.section(saves::MARKS_SECTION)
            && let Err(e) = self.scene.marks.load(s)
        {
            tracing::warn!("hull marks of the save not restored: {e}");
        }
        // Saves from before the crew's clocks lack the section: the crew starts calm.
        if let Some(s) = doc.section(saves::CREW_SECTION)
            && let Err(e) = saves::load_crew(&mut self.scene.crews, s)
        {
            tracing::warn!("crew reaction clocks of the save not restored: {e}");
        }
        if let Some(s) = doc.section(saves::VIEW_SECTION) {
            if let Some(station) = saves::saved_station(s) {
                self.set_station(station);
            }
            let mut view = self.view.clone();
            match saves::load_view(&mut view, s) {
                Ok(()) => self.view = view,
                Err(e) => tracing::warn!("view of the save not restored: {e}"),
            }
        }
        self.hud.dirty = true;
    }

    /// The debriefing page's model as the mission stands (`None` without a script).
    pub(super) fn mission_summary(&self) -> Option<opensh_ui::screens::debrief::DebriefModel> {
        self.debriefing().as_ref().map(crate::menu::debrief_model)
    }

    /// The mission's debriefing with the time played up to the shown tick (the simulation
    /// sends one only when the script changes, `crate::sim_thread::Published::mission`).
    pub(super) fn debriefing(&self) -> Option<opensh_sim::mission::debrief::Debriefing> {
        let d = self.mission.as_deref()?;
        Some(match self.link.latest() {
            Some(s) => d.at(s.tick),
            None => d.clone(),
        })
    }

    /// The debriefing to open now: the boat was lost [`LOST_DEBRIEF_DELAY`] ago (once).
    pub(super) fn lost_debrief(&mut self) -> Option<opensh_ui::screens::debrief::DebriefModel> {
        use opensh_sim::mission::script::EndReason;
        let d = self.mission.as_deref()?;
        if d.end != Some(EndReason::BoatLost) {
            return None;
        }
        let now = Instant::now();
        let (since, shown) = self.lost_seen.get_or_insert((now, false));
        if *shown || now - *since < LOST_DEBRIEF_DELAY {
            return None;
        }
        *shown = true;
        let mut model = crate::menu::debrief_model(d);
        model.lost = Some(self.loss.cause());
        Some(model)
    }

    /// The game behind the boat-lost results page: the ship camera on the wreck, circling
    /// it; the simulation goes on (the observed page lies over the live scene).
    pub(super) fn show_wreck(&mut self) {
        self.input.end_drag();
        self.view.enter_ship();
        self.view.ship_surface = true;
        self.behind_page = true;
    }
}

/// The terrain and harbours of the mission (`None` after a warning when they cannot be
/// opened).
/// The mission's land: its ground look from the prelude's worker (else read now), opened
/// on the renderer.
fn mission_land(
    renderer: &mut Renderer,
    vfs: &Vfs,
    land: Option<Arc<LandData>>,
    ground: Option<
        std::thread::JoinHandle<Result<Option<opensh_render::terrain::PreparedTerrainLook>>>,
    >,
    info: &MissionInfo,
) -> Option<Land> {
    let look = match (ground, &land) {
        (Some(job), _) => job
            .join()
            .unwrap_or_else(|_| Err(anyhow::anyhow!("the ground textures failed"))),
        (None, Some(data)) => Land::look(vfs, data, info),
        (None, None) => Ok(None),
    };
    land.and_then(|data| open_land(renderer, data, info, look))
}

fn open_land(
    renderer: &mut Renderer,
    data: Arc<LandData>,
    info: &MissionInfo,
    look: Result<Option<opensh_render::terrain::PreparedTerrainLook>>,
) -> Option<Land> {
    crate::memory::with_tag(crate::memory::Tag::LAND, || {
        Land::with_look(renderer, data, info, look)
    })
    .inspect_err(|e| tracing::warn!("land: {e:#}"))
    .ok()
}
