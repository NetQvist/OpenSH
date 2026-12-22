//! A mission's life in the window: start, loading behind the loading screen, the menu
//! pausing it, its window parts of a save, its end.

use super::scene::SceneStart;
use super::*;

mod autosave;
mod parts;

pub(super) use autosave::AutosaveWatch;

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
            boat: $snap.player.as_ref().and_then(|p| $snap.unit(p.id)),
            guns: &$game.scene.combat_view.stations,
        }
    };
}

/// The texts the prelude reads: the messages, the recognition manual, the map and the
/// classes' display names.
type Texts = (
    Messages,
    RecognitionBook,
    MapState,
    opensh_ui::recognition::ClassNames,
);

/// What [`Game::new`] needs that depends only on the data, the text language and the
/// mission's place and date, made on workers from the moment the scenario is read: the
/// log's messages, the recognition manual and the map; the ground textures of the season;
/// the boat's rooms (`crate::preload`). Its parts made the loading screen's longest frame
/// (`documentation/game/load-benchmark/README.md`).
pub(super) struct Prelude {
    texts: std::thread::JoinHandle<Texts>,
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
                    let names = opensh_ui::recognition::ClassNames::load(&vfs, &lang);
                    (messages, book, map, names)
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

/// What [`Game::start_simulation`] starts from.
struct SimStart<'a> {
    scenario: opensh_sim::mission::Scenario,
    land: Option<&'a Arc<LandData>>,
    strips: std::thread::JoinHandle<crate::effects::HullStrips>,
    patrol: Option<crate::campaign::PatrolStreamer>,
    orders: Option<OrdersModel>,
    compression: u32,
    replay: crate::sim_thread::ReplayMode,
}

/// What [`Game::start_simulation`] makes.
struct SimParts {
    sim: SimThread,
    board: Option<crate::campaign::career::BoardReader>,
    radio: Option<crate::campaign::mission_world::RadioReader>,
    orders: Option<OrdersModel>,
    player_course: Vec<glam::DVec3>,
    effects: EffectsTracker,
    player_fit: Option<crate::world::fitted::PlayerFit>,
    sea: SeaWorker,
}

/// What [`Game::assemble`] puts together.
struct Assembly {
    info: MissionInfo,
    size: PhysicalSize<u32>,
    link: SimLink,
    scene: Scene3d,
    ghud: Option<GameHud>,
    orders: Option<OrdersModel>,
    log: EventLog,
    mission_log: sea_log::MissionLog,
    view: View,
    map: MapState,
    book: RecognitionBook,
    board: Option<crate::campaign::career::BoardReader>,
    radio: Option<crate::campaign::mission_world::RadioReader>,
    fire: FireControl,
}

/// What the scene of a mission is built from ([`Game::build_scene`]).
struct SceneParts<'a> {
    info: MissionInfo,
    weather: &'a opensh_sim::mission::Weather,
    sea_type: Option<i64>,
    sea_state: SeaState,
    land: Option<Arc<LandData>>,
    ground: Option<
        std::thread::JoinHandle<Result<Option<opensh_render::terrain::PreparedTerrainLook>>>,
    >,
    player_fit: Option<crate::world::fitted::PlayerFit>,
    effects: EffectsTracker,
    sea: SeaWorker,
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
        let cond = Self::start_conditions(
            vfs,
            args,
            &mut scenario,
            own_weather,
            sound,
            replay.keeps_start(),
        )?;
        let info = cond.info;
        let boat = scenario.state.player().map(|p| {
            let i = p.index();
            let state = &scenario.state;
            (state.units[i].name.clone(), state.bodies[i].position)
        });
        // The torpedo settings as the boat's TDC stands (a loaded save's too).
        let fire = FireControl::of_player(&scenario.state);
        let (view, compression, script) = start_options(args, rules, &scenario)?;
        probe.at("weather and view");
        let SimParts {
            sim,
            board,
            radio,
            orders,
            player_course,
            effects,
            player_fit,
            sea,
        } = Self::start_simulation(
            renderer,
            vfs,
            &mut probe,
            SimStart {
                scenario,
                land: land.as_ref(),
                strips: prelude.strips,
                patrol: loaded.patrol,
                orders,
                compression,
                replay,
            },
        )?;
        let (log, map, book, mission_log) = Self::texts_ready(
            prelude.texts,
            rules,
            cond.visibility,
            &player_course,
            &board,
        )?;
        probe.at("messages, recognition manual and map");
        let scene = Self::build_scene(
            renderer,
            vfs,
            args,
            &mut probe,
            SceneParts {
                info,
                weather: &cond.weather,
                sea_type: cond.sea_type,
                sea_state: cond.sea_state,
                land,
                ground: prelude.ground,
                player_fit,
                effects,
                sea,
            },
        )?;
        let mut game = Self::assemble(
            args,
            Assembly {
                info,
                size,
                link: SimLink::new(sim, compression, script),
                scene,
                ghud,
                orders,
                log,
                mission_log,
                view,
                map,
                book,
                board,
                radio,
                fire,
            },
        );
        if let Some((name, position)) = boat {
            game.open_captains_log(&name, position);
        }
        game.enter_station(args, prelude.rooms, &mut probe)?;
        Ok(game)
    }

    /// The sea worker, the career's board, the sea floor, the effects, the fitted player
    /// and the simulation thread (paused until [`Game::begin`]).
    fn start_simulation(
        renderer: &mut Renderer,
        vfs: &Vfs,
        probe: &mut crate::bench::Probe,
        start: SimStart<'_>,
    ) -> Result<SimParts> {
        let SimStart {
            mut scenario,
            land,
            strips,
            patrol,
            orders,
            compression,
            replay,
        } = start;
        let mut sea = SeaWorker::spawn(scenario.state.seed)?;
        sea.set_uploader(Some(renderer.ocean_uploader()));
        let board = patrol
            .as_ref()
            .and_then(|p| p.board())
            .map(crate::campaign::career::BoardReader::new);
        let orders = orders.or_else(|| board.as_ref().map(|b| b.orders()));
        let radio = patrol.as_ref().and_then(|p| p.radio());
        probe.at("sea worker");
        crate::seabed::install(&mut scenario.state, land);
        probe.at("sea floor");
        let effects = make_effects(&scenario.state, strips)?;
        // The career's fitted tower and guns on the player's model (before the state goes).
        probe.at("effects");
        let player_fit = crate::world::fitted::PlayerFit::of(vfs, &scenario.state);
        probe.at("player fit");
        let player_course = std::mem::take(&mut scenario.state.player_course);
        let sim = SimThread::spawn_with(scenario.state, compression, true, patrol, replay)?;
        let board = board.map(|mut b| {
            b.send_requests_to(sim.sender());
            b
        });
        let radio =
            radio.map(|r| crate::campaign::mission_world::RadioReader::new(r, sim.sender()));
        probe.at("simulation thread");
        Ok(SimParts {
            sim,
            board,
            radio,
            orders,
            player_course,
            effects,
            player_fit,
            sea,
        })
    }

    /// Waits for the prelude's texts and makes the event log and the map (course and
    /// goal set); the recognition manual comes along.
    fn texts_ready(
        texts: std::thread::JoinHandle<Texts>,
        rules: &crate::profile::SetRules,
        visibility: f64,
        player_course: &[glam::DVec3],
        board: &Option<crate::campaign::career::BoardReader>,
    ) -> Result<(EventLog, MapState, RecognitionBook, sea_log::MissionLog)> {
        let (messages, book, mut map, names) = texts
            .join()
            .map_err(|_| anyhow::anyhow!("the game's texts failed"))?;
        map.tool_style = rules.map_tools;
        map.seed_course(player_course);
        map.goal = board.as_ref().and_then(|b| b.goal());
        let mut log = EventLog::new(messages, rules.reports.clone());
        log.set_visibility(visibility);
        let mission_log = sea_log::MissionLog {
            names,
            kills: Some(0),
        };
        Ok((log, map, book, mission_log))
    }

    /// The game from its made parts and the starting state of everything else.
    fn assemble(args: &Args, parts: Assembly) -> Game {
        let Assembly {
            info,
            size,
            link,
            scene,
            ghud,
            orders,
            log,
            mission_log,
            view,
            map,
            book,
            board,
            radio,
            fire,
        } = parts;
        // The shell sets the settings' table right after (`Shell::key_map`).
        let keymap = crate::keymap::KeyMap::default();
        let attack_messages = log.messages().clone();
        // A career patrol starts in port; other games at sea.
        let autosave = AutosaveWatch::new(board.is_some());
        Game {
            info,
            size,
            link,
            scene,
            hud: HudLayer::new(ghud, orders, args.show_controls),
            input: Input::new(keymap, !args.quiet()),
            frame_stats: FrameStats::default(),
            log,
            mission_log,
            fire,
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
            radio,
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
            unit_debug: crate::unit_debug::UnitDebugState::new(
                args.debug,
                &opensh_ui::settings::DebugOptions::default(),
            ),
            unit_labels: None,
            gramophone: (0, None),
            autosave,
        }
    }

    /// The 3D scene of a mission: the world's models, the land, the sky and the effects.
    fn build_scene(
        renderer: &mut Renderer,
        vfs: &Vfs,
        args: &Args,
        probe: &mut crate::bench::Probe,
        parts: SceneParts<'_>,
    ) -> Result<Scene3d> {
        let SceneParts {
            info,
            weather,
            sea_type,
            sea_state,
            land,
            ground,
            player_fit,
            effects,
            sea,
        } = parts;
        let mut world = crate::memory::with_tag(crate::memory::Tag::MODELS, || {
            World::new(renderer, info.date_yyyymmdd())
        })?;
        world.set_player_fit(player_fit);
        probe.at("world");
        let land = mission_land(renderer, vfs, land, ground, &info);
        probe.at("land");
        let data_effects = opensh_fxdata::data_effects::DataEffectSet::load(
            vfs,
            &mut opensh_assets::AssetCache::new(),
        );
        let mut scene = Scene3d::new(SceneStart {
            world,
            land,
            sky: MissionSky::new(info, mission_weather(weather, &info, sea_type))
                .with_water(vfs, sea_type),
            effects,
            sea,
            sea_state,
            markers: args.markers,
        });
        crate::effects::use_data_effects(&data_effects, &mut scene.effects, &mut scene.combat);
        scene
            .event_cam
            .set_impact(opensh_hud::event_cam::ImpactShake::load(vfs));
        scene
            .event_cam
            .set_script(opensh_hud::event_cam::EventScript::load(vfs));
        probe.at("sky and scene");
        Ok(scene)
    }

    /// A mission starts in the command room, as the original's does; `--station` or a
    /// `--view` other than the default picks another start. Then the preload's rooms and the
    /// first snapshot.
    fn enter_station(
        &mut self,
        args: &Args,
        rooms: Option<std::thread::JoinHandle<crate::interior::PreparedRooms>>,
        probe: &mut crate::bench::Probe,
    ) -> Result<()> {
        // A mission starts in the command room, as the original's does; `--station` or a
        // `--view` other than the default picks another start.
        let start = args.station.as_deref().or_else(|| {
            (self.hud.ghud.is_some() && args.view == crate::cli::DEFAULT_VIEW)
                .then_some(START_STATION)
        });
        if let Some(name) = start {
            match opensh_hud::game_hud::parse_station(name) {
                Some(s) => self.set_station(s),
                None => anyhow::bail!("unknown station `{name}`"),
            }
        }
        self.scene.preload.set_rooms(rooms);
        probe.at("station");
        self.wait_first_snapshot();
        probe.at("first snapshot");
        Ok(())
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
            s.begin_mission(scenario.state.seed);
            s.set_weather(
                weather.wind_speed,
                opensh_core::visibility::precip_level_intensity(weather.precip),
            );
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
            if let Some(boat) = snap.player.as_ref().and_then(|p| snap.unit(p.id)) {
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
        // A multiplayer battle runs on behind the menus (the host's pause would hold all).
        if !self.link.paused && !self.link.sim.is_net() {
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
}

/// The start's camera, time compression and script, from the arguments.
fn start_options(
    args: &Args,
    rules: &crate::profile::SetRules,
    scenario: &opensh_sim::mission::Scenario,
) -> Result<(View, u32, Vec<crate::script::ScriptEntry>)> {
    let mut view = start_view(args, rules)?;
    if let Some(p) = Snapshot::capture(&scenario.state).player {
        view.periscope_height = crate::session::periscope_camera_height(&p, view.mode);
    }
    let compression = level_at_least(args.compression);
    let script = match &args.script {
        Some(s) => crate::script::parse(s)?,
        None => Vec::new(),
    };
    Ok((view, compression, script))
}

/// The effects' tracker for a scenario: the torpedo classes, the sea's seed and the hull
/// strips the worker made.
fn make_effects(
    state: &opensh_sim::SimState,
    strips: std::thread::JoinHandle<crate::effects::HullStrips>,
) -> Result<EffectsTracker> {
    let mut effects = EffectsTracker::default();
    effects.set_torpedo_classes(crate::effects::torpedo_classes(state));
    effects.set_sea_seed(state.seed);
    effects.set_hull_strips(
        strips
            .join()
            .map_err(|_| anyhow::anyhow!("the hull strips failed"))?,
    );
    Ok(effects)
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
