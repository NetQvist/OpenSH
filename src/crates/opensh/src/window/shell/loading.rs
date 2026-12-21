//! Loading a mission: the scenario on a worker thread, then the game and its models
//! behind the loading screen.

use super::*;

impl Shell {
    /// Starts loading a mission: a menu launch reads the mission on a worker thread, a
    /// direct start brings its scenario. The running game, if any, ends.
    pub(in crate::window) fn start_loading(
        &mut self,
        launch: Option<crate::menu::Launch>,
        ready: Option<Loaded>,
    ) -> Result<()> {
        crate::bench::load_started();
        // An ironman career left for another game keeps its state (a save loading wrote
        // it already, `load_saved`).
        if !matches!(launch, Some(crate::menu::Launch::Saved(..))) {
            self.ironman_exit_save();
        }
        self.leave_game();
        // The library tables and large scenes the load's workers share stay until it ends.
        self.load_hold = Some(opensh_assets::shared::hold());
        crate::bench::load_mark("previous game left");
        // The original HUD (once per run) decodes on a worker beside the mission's read.
        self.start_hud();
        self.pending_game = None;
        // No later saves of an earlier load wait for this one (`load_saved` sets its own).
        self.save_load = None;
        // A replay plays only in the game it was loaded for (`--replay`).
        if ready.is_none() {
            self.replay = None;
        }
        // The mission's load has the worker threads to itself.
        self.modes.cancel_museum_preload();
        self.modes.exam = match &launch {
            Some(crate::menu::Launch::Mission(l)) => l.exam,
            _ => None,
        };
        self.source = match &launch {
            Some(crate::menu::Launch::Mission(l)) => Some(crate::saves::Source::Mission(
                l.mission.path.clone(),
                l.boat.clone(),
            )),
            Some(crate::menu::Launch::Career(_)) => Some(crate::saves::Source::Career),
            Some(
                crate::menu::Launch::Saved(_, source) | crate::menu::Launch::Replay(_, source),
            ) => Some(source.clone()),
            None => match &self.replay {
                Some(p) => Some(p.replay().source.clone()),
                None => self.args_source(),
            },
        };
        let mission = match (&launch, &self.args.mission) {
            (Some(l), _) => l.mission_path().map(str::to_string),
            (None, m) => m.clone(),
        };
        let picture = match &launch {
            Some(l) => l.picture(&self.vfs),
            None => crate::loading::picture_for(&self.vfs, mission.as_deref()),
        };
        let lang = self.settings.languages.text.clone();
        self.orders = match (&launch, &mission) {
            (Some(l), _) => l.orders(&self.vfs, &lang),
            (None, Some(m)) => opensh_hud::game_hud::orders_for(&self.vfs, &lang, m),
            _ => None,
        };
        let mut view = LoadingView::new(picture);
        view.orders = self.orders.as_ref().map(|o| o.briefing.clone());
        self.front()?.loading = Some(view);
        if let Some(s) = self.sound.as_mut()
            && launch.is_some()
        {
            // The menu track plays on through the loading screen.
            s.enter_menu();
        }
        self.load = Some(match (launch, ready) {
            (_, Some(loaded)) => Load::Ready(Box::new(loaded)),
            (Some(launch), None) => {
                let roots = self.vfs.roots().to_vec();
                let seed = self.args.seed;
                let rules = self.rules.clone();
                let careers_dir = self.careers_dir.clone();
                let fidelity = crate::config::fidelity(&self.settings.fidelity);
                let (tx, rx) = mpsc::channel();
                std::thread::Builder::new()
                    .name("mission load".into())
                    .spawn(move || {
                        let _tag = crate::memory::scope(crate::memory::Tag::SIM);
                        let loaded =
                            Vfs::shared(roots)
                                .context("opening data roots")
                                .and_then(|vfs| {
                                    launch.load_with(
                                        &vfs,
                                        &rules,
                                        careers_dir.as_deref(),
                                        seed,
                                        &fidelity,
                                    )
                                });
                        let _ = tx.send(loaded);
                    })
                    .context("starting the mission loader")?;
                Load::Reading(rx, false)
            }
            (None, None) => anyhow::bail!("nothing to load"),
        });
        self.renderer.set_overlay(None);
        self.mode = Mode::Loading;
        Ok(())
    }

    /// What the next game's simulation does about replays: plays the replay being loaded
    /// back, else records the game into the replays folder when the settings ask for it
    /// (`[Replays] Record`, off by default), the game can be saved and there is a settings
    /// folder.
    fn replay_mode(&mut self) -> crate::sim_thread::ReplayMode {
        use crate::sim_thread::ReplayMode;
        // A multiplayer battle runs in lockstep with the session (`crate::net_game`).
        if let Some(l) = self.net.as_mut().and_then(|n| n.take_lockstep()) {
            return ReplayMode::Net(l);
        }
        if let Some(p) = self.replay.take() {
            return ReplayMode::Play(p);
        }
        let Some(source) = self.source.clone().filter(|_| self.settings.replays.record) else {
            return ReplayMode::Off;
        };
        let profile = crate::campaign::career::save_profile(&self.vfs, self.rules.profile);
        let data = crate::replay::data_fingerprint(&self.vfs);
        crate::replay::RecordSpec::for_game(
            self.settings.replays,
            self.config.as_deref(),
            source,
            profile,
            data,
        )
        .map_or(ReplayMode::Off, |spec| ReplayMode::Record(Box::new(spec)))
    }

    /// Starts loading the original HUD of the text language on a worker thread (its
    /// pages' bitmaps decode there, the loading screen draws on), unless it is kept from
    /// an earlier mission or loading already; never with `--overlay-hud`.
    fn start_hud(&mut self) {
        let lang = &self.settings.languages.text;
        if self.args.overlay_hud
            || self.spare_hud.as_ref().is_some_and(|h| h.lang == *lang)
            || self.hud_job.as_ref().is_some_and(|j| j.lang == *lang)
        {
            return;
        }
        let (roots, lang) = (self.vfs.roots().to_vec(), lang.clone());
        let stock_pages = self.rules.ui_stock_pages.clone();
        let stopwatch_items = self.rules.stopwatch_items.clone();
        let engine_reticle = self.rules.engine_reticle;
        let (tx, rx) = mpsc::channel();
        let job_lang = lang.clone();
        let spawned = std::thread::Builder::new()
            .name("hud load".into())
            .spawn(move || {
                let t = Instant::now();
                let hud = crate::memory::with_tag(crate::memory::Tag::HUD, || {
                    GameHud::load(&roots, &lang).map(|mut h| {
                        h.ui.tree.recentre_stock_pages(&stock_pages);
                        h.hud.bind_stopwatch_items(&h.ui, &stopwatch_items);
                        h.hud.set_engine_reticle(engine_reticle);
                        h
                    })
                })
                .inspect(|_| {
                    tracing::info!("HUD loaded in {:.2?}", t.elapsed());
                    crate::bench::time("HUD", t.elapsed());
                })
                .inspect_err(|e| tracing::warn!("{e:#}; using the text HUD instead"))
                .ok();
                let _ = tx.send(hud);
            });
        match spawned {
            Ok(_) => self.hud_job = Some(HudJob { lang: job_lang, rx }),
            Err(e) => tracing::warn!("HUD loader: {e}; using the text HUD instead"),
        }
    }

    /// True when no HUD is loading on a worker any more; a finished one becomes the
    /// spare HUD.
    fn hud_ready(&mut self) -> bool {
        let Some(job) = self.hud_job.as_ref() else {
            return true;
        };
        match job.rx.try_recv() {
            Ok(hud) => {
                if let Some(h) = hud {
                    self.spare_hud = Some(h);
                }
                self.hud_job = None;
                true
            }
            Err(mpsc::TryRecvError::Empty) => false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.hud_job = None;
                true
            }
        }
    }

    /// One loading step; the progress shown.
    pub(in crate::window) fn load_step(&mut self) -> Result<f32> {
        let progress = match self.load.take() {
            Some(Load::Reading(rx, ahead)) => match rx.try_recv() {
                Ok(loaded) => {
                    crate::bench::load_mark("scenario read");
                    self.load = Some(Load::Ready(Box::new(loaded?)));
                    SCENARIO_SHARE
                }
                Err(mpsc::TryRecvError::Empty) => {
                    // What does not need the mission is done meanwhile: the land data (the
                    // original HUD loads on its worker since the load's start).
                    let done = ahead || {
                        crate::bench::timed("land data", || self.land_data());
                        true
                    };
                    self.load = Some(Load::Reading(rx, done));
                    0.0
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    anyhow::bail!("the mission loader stopped")
                }
            },
            Some(Load::Ready(loaded)) => {
                // The data-only parts of the game start on workers; the screen draws
                // while they run.
                let mut loaded = *loaded;
                // A career patrol's orders are known now: they go on the loading paper.
                if let Some(board) = loaded.patrol.as_ref().and_then(|p| p.board())
                    && let Some(view) = self.front()?.loading.as_mut()
                    && view.orders.is_none()
                {
                    let orders = crate::campaign::career::BoardReader::new(board).orders();
                    view.orders = Some(orders.briefing).filter(|t| !t.trim().is_empty());
                }
                let land = self.land_data();
                let prelude = super::super::lifecycle::Prelude::start(
                    &self.vfs,
                    &self.args,
                    &mut loaded.scenario,
                    land.as_ref(),
                    &self.settings.languages.text,
                )?;
                self.load = Some(Load::Making(Box::new(loaded), Box::new(prelude)));
                SCENARIO_SHARE
            }
            Some(Load::Making(loaded, prelude)) if !prelude.is_ready() || !self.hud_ready() => {
                self.load = Some(Load::Making(loaded, prelude));
                std::thread::sleep(std::time::Duration::from_millis(2));
                SCENARIO_SHARE
            }
            Some(Load::Making(loaded, prelude)) => self.load_make(*loaded, *prelude)?,
            Some(Load::Models) => self.load_models()?,
            None => 1.0,
        };
        Ok(progress)
    }

    /// The mission is read and its workers done: the game is made.
    fn load_make(
        &mut self,
        loaded: crate::session::Loaded,
        prelude: super::super::lifecycle::Prelude,
    ) -> Result<f32> {
        let progress: f32 = {
            let land = self.land_data();
            // The HUD's worker has ended (`hud_ready`): its HUD is the spare one, or
            // it failed (the text HUD).
            let ghud = if self.args.overlay_hud {
                None
            } else {
                self.spare_hud
                    .take()
                    .filter(|h| h.lang == self.settings.languages.text)
                    .map(|mut h| {
                        h.set_interface(self.settings.interface);
                        h
                    })
            };
            crate::bench::load_mark("land data and HUD");
            let mut loaded = loaded;
            // The data set's tuning with the game's pack options (a loaded save's too).
            crate::profile::install_tuning(&mut loaded.scenario.state, &self.tuning);
            crate::crash::set_fidelity(&loaded.scenario.state.fidelity.describe());
            // The crew's look of life follows the game's own setting (a loaded save's too).
            let crew_life = loaded
                .scenario
                .state
                .fidelity
                .on(opensh_sim::fidelity::Switch::CrewLife);
            // The transit levels follow the game's own switch (a loaded save's too).
            let transit = loaded
                .scenario
                .state
                .fidelity
                .on(opensh_sim::fidelity::Switch::TransitCompression);
            let made = Instant::now();
            let replay = self.replay_mode();
            let start = super::super::lifecycle::GameStart {
                loaded,
                land,
                ghud,
                orders: self.orders.take(),
                prelude,
                replay,
            };
            let game = Game::new(
                &mut self.renderer,
                &self.vfs,
                &self.rules,
                &self.args,
                self.sound.as_mut(),
                self.size,
                start,
            )?;
            crate::bench::time("game made", made.elapsed());
            crate::bench::load_mark("game made");
            // The units' own files were for the scenario's readers and the prelude's
            // (the model build reads its own): they would only add to the models'
            // heap peak.
            if let Some(h) = &self.load_hold {
                h.let_units_go();
            }
            let mut game = game;
            game.link.set_limits(crate::profile::CompressionLimits {
                transit,
                ..self.limits
            });
            game.spotting = crate::spotting::Spotting::new(self.settings.spotting);
            if matches!(&self.source, Some(crate::saves::Source::Mission(path, _))
                if opensh_ui::screens::academy::is_course(path))
            {
                game.spotting = std::mem::take(&mut game.spotting).silent();
            }
            if let Some(parts) = self.pending_game.take() {
                game.load_parts(&parts, self.sound.as_mut());
            }
            game.scene.event_cam_option = self.settings.video.event_camera;
            game.scene.underwater_visibility = self.settings.video.graphics.underwater_visibility;
            game.scene
                .interiors
                .set_flood_water(self.settings.video.graphics.flood_water);
            game.map.attack_aids = self.settings.maps.attack_aids;
            game.apply_debug_options(&self.settings.debug);
            game.scene.crews.set_life(crew_life);
            game.scene
                .crews
                .set_attention(self.settings.video.crew_look);
            game.scene
                .interiors
                .set_crew_attention(self.settings.video.crew_look);
            game.view.outside_fov = crate::graphics::outside_fov(&self.settings.video.graphics);
            game.input.keymap = self.key_map();
            game.input
                .look
                .set_turn_factor(self.rules.mouse_look_factor);
            self.game = Some(game);
            self.load = Some(Load::Models);
            SCENARIO_SHARE
        };
        Ok(progress)
    }

    /// One step of the game's model loading; the last one starts the game.
    fn load_models(&mut self) -> Result<f32> {
        let progress: f32 = {
            let Some(game) = self.game.as_mut() else {
                anyhow::bail!("no game to load");
            };
            let step = game.load_step(&mut self.renderer, &self.vfs, LOAD_BUDGET);
            // The libraries and large scenes the workers shared go as soon as no
            // worker reads them (not with the land, which does not use them): the
            // stations' uploads and the land then load on a smaller heap.
            if self.load_hold.is_some() && game.load_reads_done() {
                self.load_hold = None;
                crate::bench::load_mark("shared data freed");
            }
            match step {
                Some(p) => {
                    self.load = Some(Load::Models);
                    SCENARIO_SHARE + (1.0 - SCENARIO_SHARE) * p
                }
                None => {
                    crate::bench::load_mark("land in");
                    self.load_hold = None;
                    crate::bench::load_mark("shared data freed");
                    crate::bench::timed("first sea", || game.begin());
                    game.size = self.size;
                    self.mode = Mode::Game;
                    if let Some(f) = self.front.as_mut() {
                        f.loading = None;
                    }
                    self.renderer.set_ui(None)?;
                    self.drop_menu_art();
                    crate::memory::log_report("after load", self.renderer.gpu_memory());
                    let (meshes, bytes) = self.renderer.mesh_memory();
                    let mb = bytes as f64 / 1e6;
                    let materials = self.renderer.material_count();
                    tracing::info!(
                        "meshes after load: {meshes} ({mb:.1} MB), {materials} materials"
                    );
                    if crate::bench::enabled() {
                        println!(
                            "bench-meshes after load: {meshes} meshes {mb:.1} MB, \
                         {materials} materials"
                        );
                    }
                    // The game runs: a loaded save's discarded saves go, the crash report
                    // learns the game (`menu.rs`).
                    self.game_started();
                    1.0
                }
            }
        };
        Ok(progress)
    }
}
