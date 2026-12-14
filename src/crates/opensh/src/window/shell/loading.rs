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
        self.leave_game();
        // The library tables and large scenes the load's workers share stay until it ends.
        self.load_hold = Some(opensh_assets::shared::hold());
        crate::bench::load_mark("previous game left");
        self.pending_game = None;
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
            Some(crate::menu::Launch::Saved(_, source)) => Some(source.clone()),
            None => self.args_source(),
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
            (Some(crate::menu::Launch::Mission(l)), _) => {
                crate::game_hud::orders_of_briefing(&l.mission.briefing)
            }
            (Some(crate::menu::Launch::Career(_)), _) => None,
            (None, Some(m)) => crate::game_hud::orders_for(&self.vfs, &lang, m),
            _ => None,
        };
        self.front()?.loading = Some(LoadingView::new(picture));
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
                let (tx, rx) = mpsc::channel();
                std::thread::Builder::new()
                    .name("mission load".into())
                    .spawn(move || {
                        let _tag = crate::memory::scope(crate::memory::Tag::SIM);
                        let loaded = Vfs::shared(roots)
                            .context("opening data roots")
                            .and_then(|vfs| launch.load(&vfs, seed));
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

    /// Loads the original HUD (`None`, logged: the text HUD instead).
    fn load_hud(&self) -> Option<GameHud> {
        let t = Instant::now();
        let lang = self.settings.languages.text.clone();
        crate::memory::with_tag(crate::memory::Tag::HUD, || {
            GameHud::load(self.vfs.roots(), &lang)
        })
        .inspect(|_| {
            tracing::info!("HUD loaded in {:.2?}", t.elapsed());
            crate::bench::time("HUD", t.elapsed());
        })
        .inspect_err(|e| tracing::warn!("{e:#}; using the text HUD instead"))
        .ok()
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
                    // What does not need the mission is done meanwhile: the land data and
                    // the original HUD (one per step, so the screen keeps drawing).
                    let done = if ahead {
                        true
                    } else if self.land.is_none() {
                        crate::bench::timed("land data", || self.land_data());
                        false
                    } else {
                        let lang = &self.settings.languages.text;
                        if self.spare_hud.as_ref().is_none_or(|h| h.lang != *lang)
                            && !self.args.overlay_hud
                        {
                            self.spare_hud = self.load_hud();
                        }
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
            Some(Load::Making(loaded, prelude)) if !prelude.is_ready() => {
                self.load = Some(Load::Making(loaded, prelude));
                std::thread::sleep(std::time::Duration::from_millis(2));
                SCENARIO_SHARE
            }
            Some(Load::Making(loaded, prelude)) => {
                let land = self.land_data();
                let ghud = if self.args.overlay_hud {
                    None
                } else {
                    match self.spare_hud.take() {
                        Some(h) if h.lang == self.settings.languages.text => Some(h),
                        _ => self.load_hud(),
                    }
                };
                crate::bench::load_mark("land data and HUD");
                let mut loaded = *loaded;
                loaded.scenario.state.set_tuning(self.tuning.clone());
                let made = Instant::now();
                let game = Game::new(
                    &mut self.renderer,
                    &self.vfs,
                    &self.args,
                    loaded,
                    land,
                    self.sound.as_mut(),
                    self.size,
                    ghud,
                    self.orders.take(),
                    *prelude,
                )?;
                crate::bench::time("game made", made.elapsed());
                crate::bench::load_mark("game made");
                let mut game = game;
                game.link.set_limits(self.limits);
                game.spotting = crate::spotting::Spotting::new(self.settings.spotting);
                if let Some(parts) = self.pending_game.take() {
                    game.load_parts(&parts);
                }
                game.scene.event_cam_option = self.settings.video.event_camera;
                game.map.attack_aids = self.settings.maps.attack_aids;
                game.view.outside_fov = crate::graphics::outside_fov(&self.settings.video.graphics);
                game.input.keymap = self.key_map();
                self.game = Some(game);
                self.load = Some(Load::Models);
                SCENARIO_SHARE
            }
            Some(Load::Models) => {
                let Some(game) = self.game.as_mut() else {
                    anyhow::bail!("no game to load");
                };
                match game.load_step(&mut self.renderer, &self.vfs, LOAD_BUDGET) {
                    Some(p) => {
                        self.load = Some(Load::Models);
                        SCENARIO_SHARE + (1.0 - SCENARIO_SHARE) * p
                    }
                    None => {
                        crate::bench::load_mark("land in");
                        self.load_hold = None;
                        crate::bench::timed("first sea", || game.begin());
                        game.size = self.size;
                        self.mode = Mode::Game;
                        if let Some(f) = self.front.as_mut() {
                            f.loading = None;
                        }
                        self.renderer.set_ui(None)?;
                        self.drop_menu_art();
                        crate::memory::log_report("after load", self.renderer.gpu_memory());
                        1.0
                    }
                }
            }
            None => 1.0,
        };
        Ok(progress)
    }
}
