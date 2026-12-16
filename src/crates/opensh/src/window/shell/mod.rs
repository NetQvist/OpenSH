//! The window ([`Shell`]): one renderer, one sound output, and what it shows: the menus,
//! the loading screen or the game. Saves: `saves.rs`; loading a mission: `loading.rs`;
//! the menus' actions and input: `menu.rs`.

use super::*;
use opensh_ui::screens::Input;

mod bench;
mod display;
mod loading;
mod menu;
mod saves;

/// Model loading time per loading-screen frame.
const LOAD_BUDGET: Duration = Duration::from_millis(40);
/// Share of the loading bar for reading the mission (the rest is the models; ours).
const SCENARIO_SHARE: f32 = 0.2;

/// How often a minimised game takes the simulation's news.
const MINIMISED_DRAIN: Duration = Duration::from_millis(100);

/// What the window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::window) enum Mode {
    /// The menus (over a paused game when one runs).
    Menu,
    /// The loading screen.
    Loading,
    /// The game.
    Game,
}

/// A mission on its way: the scenario (read on a worker thread for a menu launch), then
/// the models (on this thread, a slice per frame).
pub(in crate::window) enum Load {
    /// The worker reads the mission; `true` once the main thread has done what does not
    /// need it (the land data, the original HUD).
    Reading(mpsc::Receiver<Result<Loaded>>, bool),
    /// The scenario is ready (direct starts).
    Ready(Box<Loaded>),
    /// What the game needs besides the scenario is made on workers
    /// (`super::lifecycle::Prelude`).
    Making(Box<Loaded>, Box<super::lifecycle::Prelude>),
    /// `Shell::game` loads its models.
    Models,
}

/// The original HUD of language `lang` loading on a worker thread (`None` sent: it failed,
/// logged; the text HUD instead).
pub(in crate::window) struct HudJob {
    pub(in crate::window) lang: String,
    pub(in crate::window) rx: mpsc::Receiver<Option<GameHud>>,
}

/// The window: menus, loading screen and the game, one renderer, one sound output.
pub(in crate::window) struct Shell {
    pub(in crate::window) args: Args,
    /// Quiet mode (`Args::quiet`): an invisible window, frames driven from `about_to_wait`.
    pub(in crate::window) quiet: bool,
    pub(in crate::window) renderer: Renderer,
    pub(in crate::window) vfs: Vfs,
    pub(in crate::window) running: Option<Running>,
    pub(in crate::window) size: PhysicalSize<u32>,
    pub(in crate::window) sound: Option<GameAudio>,
    /// The settings file (`None`: no configuration folder).
    pub(in crate::window) config: Option<PathBuf>,
    pub(in crate::window) settings: Settings,
    pub(in crate::window) realism: RealismModel,
    pub(in crate::window) front: Option<FrontEnd>,
    pub(in crate::window) gpu: GpuUi,
    pub(in crate::window) game: Option<Game>,
    pub(in crate::window) mode: Mode,
    pub(in crate::window) load: Option<Load>,
    /// Keeps the data shared between the load's workers until the load ends
    /// (`opensh_assets::shared`).
    pub(in crate::window) load_hold: Option<opensh_assets::shared::Hold>,
    pub(in crate::window) cursor: (f32, f32),
    pub(in crate::window) last_frame: Option<Instant>,
    pub(in crate::window) frames: u32,
    pub(in crate::window) exit_after: Option<u32>,
    pub(in crate::window) error: Option<anyhow::Error>,
    /// The world data, opened at the first mission start (`Some(None)`: none, or
    /// `--no-land`).
    pub(in crate::window) land: Option<Option<Arc<LandData>>>,
    /// The original HUD between missions (loaded at the first mission start).
    pub(in crate::window) spare_hud: Option<GameHud>,
    /// The original HUD loading on a worker (`loading.rs`, `start_hud`).
    pub(in crate::window) hud_job: Option<HudJob>,
    /// Mission orders of the mission being loaded.
    pub(in crate::window) orders: Option<OrdersModel>,
    /// The data set's time-compression limits.
    pub(in crate::window) limits: crate::profile::CompressionLimits,
    /// The data set's simulation tuning (`crate::profile::load_tuning`).
    pub(in crate::window) tuning: opensh_sim::tuning::Tuning,
    /// The data set's values passed down to the game (`crate::profile::SetRules`).
    pub(in crate::window) rules: crate::profile::SetRules,
    /// Where careers are kept (`careers` next to the settings file; `None`: no folder).
    pub(in crate::window) careers_dir: Option<std::path::PathBuf>,
    /// The performance overlay and log (`crate::perf`).
    pub(in crate::window) perf: crate::perf::Perf,
    /// What the running game is rebuilt from when saved (`None`: it cannot be saved).
    pub(in crate::window) source: Option<crate::saves::Source>,
    /// The patrol save being loaded, whose window parts (`[game map]`, `[game log]`,
    /// `[game notepad]`, `[game view]`) go into the game once it is made.
    pub(in crate::window) pending_game: Option<opensh_save::SaveDoc>,
    /// The academy exam running and the museum's 3D view (`crate::modes`).
    pub(in crate::window) modes: crate::modes::Modes,
    /// The data profile's key aliases and fixed keys (`crate::keymap::aliases`).
    pub(in crate::window) key_aliases: crate::keymap::PackKeys,
    /// Shift and Ctrl held (the controls page's key capture).
    pub(in crate::window) modifiers: (bool, bool),
    /// The frame cap's shortest time between frames (`None`: no cap; `display.rs`).
    pub(in crate::window) frame_interval: Option<Duration>,
    /// When the next frame is due under the frame cap.
    pub(in crate::window) next_frame: Option<Instant>,
    /// The data set's optional mods for the mod options page.
    pub(in crate::window) mod_options: opensh_ui::screens::mod_options::ModOptionsData,
    /// The load benchmark's steps (`--bench`, `bench.rs`).
    pub(in crate::window) bench: Option<bench::Bench>,
    /// The replay to play in the game being loaded (`--replay`, `crate::replay`).
    pub(in crate::window) replay: Option<Box<crate::replay::Playback>>,
}

impl Shell {
    pub(in crate::window) fn window(&self) -> Option<&Window> {
        self.running.as_ref().map(|r| r.window.as_ref())
    }

    /// The world data for the land, opened once.
    pub(in crate::window) fn land_data(&mut self) -> Option<Arc<LandData>> {
        let (vfs, no_land) = (&self.vfs, self.args.no_land);
        self.land
            .get_or_insert_with(|| {
                if no_land {
                    None
                } else {
                    crate::memory::with_tag(crate::memory::Tag::TERRAIN, || LandData::open(vfs))
                }
            })
            .clone()
    }

    /// The key table of the settings' keyboard language, the profile's aliases and the
    /// user's `keys.ini`.
    pub(in crate::window) fn key_map(&self) -> crate::keymap::KeyMap {
        crate::keymap::KeyMap::load(
            &self.vfs,
            &self.settings.languages.keyboard,
            &self.key_aliases,
            self.config.as_deref(),
        )
    }

    /// The front end, loaded on first use.
    pub(in crate::window) fn front(&mut self) -> Result<&mut FrontEnd> {
        let front = match self.front.take() {
            Some(f) => f,
            None => {
                let mut f = FrontEnd::open(
                    self.vfs.roots(),
                    self.settings.clone(),
                    self.realism.clone(),
                    self.game.is_some(),
                    self.rules.profile,
                )?;
                let map = self.key_map();
                f.stack.data.keys = map.rows();
                f.stack.data.help_keys = map.key_names("help");
                f.stack.data.display = self.display_caps();
                f.stack.data.mod_options = self.mod_options.clone();
                f.stack.data.careers_dir = self.careers_dir.clone();
                f.stack.data.saves_dir = crate::saves::saves_dir(self.config.as_deref());
                f.stack.data.replays_dir = crate::replay::replays_dir(self.config.as_deref());
                f
            }
        };
        Ok(self.front.insert(front))
    }

    /// Shows the main menu (with GO TO GAME over a running game) and plays the menu track.
    pub(in crate::window) fn open_menu(&mut self) -> Result<()> {
        // A load abandoned for the menus keeps no shared data.
        self.load_hold = None;
        let running = self.game.is_some();
        let summary = self.game.as_ref().and_then(Game::mission_summary);
        let detected = self.game.as_ref().is_some_and(|g| g.detected);
        if let Some(g) = self.game.as_mut() {
            g.pause_for_menu();
            if let Some(r) = self.running.as_ref() {
                g.input.look.apply(&r.window);
            }
        }
        if running && self.source.is_some() {
            // The original's pause page over a game that can be saved; its Exit Patrol
            // abandons the mission, or surrenders the boat the enemy has detected. Its
            // "Save Replay" keeps the game's recording, if it is recorded.
            let recorded = self
                .game
                .as_ref()
                .is_some_and(|g| g.link.sim.keeps_replay());
            let front = self.front()?;
            front.stack.data.replay_recorded = recorded;
            front.pause_menu(summary, detected);
        } else {
            self.front()?.main_menu(running, summary);
        }
        // The museum's scene loads meanwhile, so its page opens on it at once (not under
        // a paused game: its threads keep the CPU).
        if !running {
            self.modes.preload_museum(&self.vfs);
        }
        if let Some(s) = self.sound.as_mut() {
            s.enter_menu();
        }
        self.renderer.set_overlay(None);
        self.mode = Mode::Menu;
        Ok(())
    }

    /// The debriefing page over the paused game (the boat lost: no "Continue mission"; the
    /// game then runs on behind it, the camera circling the wreck, [`Game::show_wreck`]).
    pub(in crate::window) fn open_debrief(
        &mut self,
        model: opensh_ui::screens::debrief::DebriefModel,
    ) -> Result<()> {
        if let Some(g) = self.game.as_mut() {
            if !g.behind_page {
                g.pause_for_menu();
            }
            if let Some(r) = self.running.as_ref() {
                g.input.look.apply(&r.window);
            }
        }
        self.front()?.debrief(model);
        if let Some(s) = self.sound.as_mut() {
            s.enter_menu();
        }
        self.renderer.set_overlay(None);
        self.mode = Mode::Menu;
        Ok(())
    }

    /// The player left the mission (the debriefing's Exit To Menu, also after the boat's
    /// loss): the game ends; its debriefing goes to the log.
    pub(in crate::window) fn end_mission(&mut self) {
        if let Some(mut d) = self.game.as_ref().and_then(|g| g.debriefing()) {
            d.end = d.end.or(Some(opensh_sim::mission::script::EndReason::Quit));
            tracing::info!("mission ended:\n{}", d.to_text());
            // An academy exam: scored and kept on the profile's certificate.
            if let Some(course) = self.modes.exam.take() {
                let mut s = self.settings.clone();
                crate::modes::record_exam(&self.vfs, &mut s, course, &d);
                self.apply_settings(s);
            }
        }
        self.leave_game();
    }

    /// Ends the running game, if any: everything mission-scoped is in [`Game`] and goes
    /// with it (the simulation thread is stopped and joined, the sea thread too, the
    /// mission's GPU resources are freed); what outlives missions is reset: the HUD
    /// (kept loaded for the next mission, its state fresh) and the sound (every mission
    /// sound stopped, the menu track playing: [`GameAudio::stop_mission`]). Every way out
    /// of a mission comes through here (Exit To Menu, the boat lost, another mission
    /// started, the career patrol over, a failed load).
    pub(in crate::window) fn leave_game(&mut self) {
        let Some(mut g) = self.game.take() else {
            return;
        };
        // A drag held to the end gives the cursor back.
        g.input.end_drag();
        if let Some(r) = self.running.as_ref() {
            g.input.look.apply(&r.window);
        }
        self.spare_hud = g.release(&mut self.renderer).or(self.spare_hud.take());
        if let Some(s) = self.sound.as_mut() {
            s.stop_mission();
        }
    }

    /// The save source of a game started from the flags.
    pub(in crate::window) fn args_source(&self) -> Option<crate::saves::Source> {
        crate::saves::Source::of_args(&self.args)
    }

    /// A menu line of the data over OpenSH's own (`opensh_formats::lines`; rare: save and
    /// load messages).
    pub(in crate::window) fn menu_string(&self, id: u32) -> String {
        let (table, own) = self
            .front
            .as_ref()
            .map(|f| (f.ui.strings.clone(), f.ui.own.clone()))
            .unwrap_or_default();
        opensh_formats::lines::LineTable::new(table, own)
            .text(id)
            .to_string()
    }

    /// Back to the game from the menu.
    pub(in crate::window) fn resume_game(&mut self) {
        let Some(g) = self.game.as_mut() else {
            return;
        };
        g.resume();
        g.size = self.size;
        self.mode = Mode::Game;
        if let Err(e) = self.renderer.set_ui(None) {
            tracing::warn!("clearing the menu layer: {e}");
        }
        self.drop_menu_art();
    }

    /// Frees the front end's pictures and fonts (GPU and CPU) while a game runs; the menus
    /// load what they draw again when they open (`documentation/architecture.md`, "Memory").
    pub(in crate::window) fn drop_menu_art(&mut self) {
        if let Some(f) = self.front.as_mut() {
            f.ui.unload_textures();
        }
        self.gpu.release_all(&mut self.renderer);
    }

    /// New settings from the options pages: sound volumes, the display and graphics
    /// options (`display.rs`; all at once but the MSAA count), the menu texts; saved to the
    /// settings file. Realism applies at the next mission start (the launch carries it);
    /// particle density applies at once, the keyboard language too (the key table is read
    /// again).
    pub(in crate::window) fn apply_settings(&mut self, s: Settings) {
        if let Some(sound) = self.sound.as_mut() {
            let mut o = crate::config::audio_options(&s);
            if self.args.mute {
                o.master = 0.0;
            }
            sound.set_options(o);
            if s.languages.voice != self.settings.languages.voice {
                sound.set_voice_language(german_voice(&s));
            }
        }
        if let Some(g) = self.game.as_mut() {
            g.scene.event_cam_option = s.video.event_camera;
            g.map.attack_aids = s.maps.attack_aids;
            // "Reset default action" (options) reaches the running game.
            g.spotting.set_defaults(s.spotting);
        }
        self.apply_display(&s.video);
        if let Some(f) = self.front.as_mut() {
            f.apply_settings(&s);
        }
        self.apply_effects_quality(&s);
        let keys_changed = s.languages.keyboard != self.settings.languages.keyboard;
        self.settings = s;
        if keys_changed {
            self.reload_keys();
        }
        if let Some(path) = &self.config
            && let Err(e) = crate::config::save(path, &self.settings)
        {
            tracing::warn!("{e:#}");
        }
    }

    /// The running game and the controls page take the key table again (keyboard
    /// language or `keys.ini` changed).
    pub(in crate::window) fn reload_keys(&mut self) {
        let map = self.key_map();
        if let Some(f) = self.front.as_mut() {
            f.stack.data.keys = map.rows();
        }
        if let Some(g) = self.game.as_mut() {
            g.input.keymap = map;
        }
    }

    /// The controls page's new keys: `keys.ini` beside the settings file is rewritten
    /// (other lines kept) and the key table read again.
    pub(in crate::window) fn save_keys(&mut self, changed: Vec<(String, Option<Vec<String>>)>) {
        let Some(path) = crate::keymap::overrides_path(self.config.as_deref()) else {
            tracing::warn!("no settings folder: the keys are not saved");
            return;
        };
        let old = std::fs::read(&path)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        let changed: Vec<_> = changed
            .into_iter()
            .map(|(name, keys)| {
                let keys = keys.map(|k| {
                    k.iter()
                        .filter_map(|n| crate::keymap::parse_binding(n))
                        .collect()
                });
                (name, keys)
            })
            .collect();
        let text = crate::keymap::write_overrides(&old, &changed);
        match opensh_save::write_atomic(&path, &text) {
            Ok(()) => tracing::info!("keys saved to {}", path.display()),
            Err(e) => tracing::warn!("writing {}: {e:#}", path.display()),
        }
        self.reload_keys();
    }

    /// The video options that scale the effects: particle density (0-100 %, at least 10 %).
    pub(in crate::window) fn apply_effects_quality(&mut self, s: &Settings) {
        let mut fx = self.renderer.effects_settings();
        fx.particle_density = s.video.particle_density as f32 / 100.0;
        self.renderer.set_effects_settings(fx);
    }
    pub(in crate::window) fn start(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let quiet = self.quiet;
        // Quiet mode: invisible, unfocused, never full screen (`opensh_core::quiet`).
        let mut attrs = Window::default_attributes()
            .with_title("OpenSH")
            .with_inner_size(self.size)
            .with_visible(!quiet)
            .with_active(!quiet);
        if quiet {
            tracing::info!("quiet mode: the window is invisible");
        } else if self.mode == Mode::Menu && self.settings.video.full_screen {
            attrs = attrs.with_fullscreen(Self::fullscreen_for(
                &self.settings.video,
                event_loop.primary_monitor(),
            ));
        }
        let window = Arc::new(event_loop.create_window(attrs)?);
        crate::bench::mark("window open");
        let size = window.inner_size();
        let surface = self
            .renderer
            .create_surface(window.clone(), size.width, size.height)?;
        self.size = size;
        window.request_redraw();
        let mut surface = surface;
        surface.set_vsync_mode(&self.renderer, crate::graphics::vsync(&self.settings.video));
        surface.set_hdr(&self.renderer, self.settings.video.graphics.hdr);
        crate::graphics::apply(
            &mut self.renderer,
            &self.settings.video.graphics,
            !self.args.msaa_given,
        );
        self.frame_interval = crate::graphics::frame_interval(&self.settings.video.graphics);
        self.apply_effects_quality(&self.settings.clone());
        let highlight = crate::bridge_pick::highlight_cursor(&self.vfs)
            .map(|c| event_loop.create_custom_cursor(c));
        self.running = Some(Running {
            window,
            surface,
            highlight,
        });
        if self.mode == Mode::Menu {
            self.open_menu()?;
        }
        Ok(())
    }

    /// Draws the front end (menus or loading screen) over a blank frame.
    pub(in crate::window) fn draw_front(&mut self, dt: f32) -> Result<()> {
        let (w, h) = (self.size.width.max(1), self.size.height.max(1));
        self.front()?;
        let Some(front) = self.front.as_mut() else {
            return Ok(());
        };
        let _ = front.handle(Input::Tick(dt));
        let mut list = front.draw(w, h);
        // The boat-lost results page lies over the live game (`crate::loss`).
        let wreck = front.stack.current() == "debriefing"
            && front.loading.is_none()
            && self.game.as_ref().is_some_and(|g| g.behind_page);
        let shown = front.stack.data.museum_view.clone();
        // The museum's model under its page (`crate::modes`).
        let museum = (front.stack.current() == "museum" && front.loading.is_none())
            .then(|| {
                front
                    .stack
                    .item_rect(opensh_ui::screens::museum::view_item(), &front.ui)
            })
            .flatten();
        match museum {
            Some(rect) => opensh_ui::screens::museum::cut_hole(&mut list, rect),
            None if self.modes.museum.is_some() => {
                self.modes.close_museum(&mut self.renderer);
                // A game paused under the menu uploads its sea again.
                if let Some(g) = self.game.as_mut() {
                    g.scene.sea_upload.reset();
                }
                // Ready again for the next visit (the scene was freed with the page).
                if self.game.is_none() && self.mode == Mode::Menu {
                    self.modes.preload_museum(&self.vfs);
                }
            }
            None => {}
        }
        self.gpu.set_over(
            &mut self.renderer,
            &list,
            &front.ui.textures,
            w,
            h,
            (museum.is_none() && !wreck).then_some([0, 0, 0]),
        )?;
        // On the GPU now: the CPU copies go (nothing reads them again).
        let gpu = &self.gpu;
        front.ui.textures.release_pixels(|id| gpu.is_uploaded(id));
        let Some(run) = self.running.as_mut() else {
            return Ok(());
        };
        if wreck && let Some(game) = self.game.as_mut() {
            return game.redraw(&mut self.renderer, &self.vfs, Some(&mut run.surface), None);
        }
        let view = museum.and_then(|rect| {
            let aspect = rect.w / rect.h.max(1.0);
            self.modes
                .museum_view(&mut self.renderer, &self.vfs, shown, aspect, None)
                .map(|v| (v, rect))
        });
        match view {
            Some((v, rect)) => {
                let frame = v.frame(&mut self.renderer, &self.vfs, rect, (w, h), dt);
                self.renderer.render_to_surface(&mut run.surface, &frame)?;
            }
            None => self
                .renderer
                .render_to_surface(&mut run.surface, &opensh_render::ui2d::blank_frame())?,
        }
        Ok(())
    }

    /// One loading step and, with `draw`, the loading screen showing its progress.
    fn loading_frame(&mut self, dt: f32, draw: bool) -> Result<()> {
        if let Some(s) = self.sound.as_mut() {
            s.update_menu(dt);
        }
        let progress = match self.load_step() {
            Ok(p) => p,
            Err(e) => {
                // Back to the menus with the reason in the log.
                tracing::error!("loading failed: {e:#}");
                eprintln!("error: loading failed: {e:#}");
                self.load = None;
                self.leave_game();
                self.open_menu()?;
                return Ok(());
            }
        };
        if self.mode == Mode::Loading {
            if let Some(l) = self.front.as_mut().and_then(|f| f.loading.as_mut()) {
                l.progress = l.progress.max(progress);
            }
            if draw {
                self.draw_front(dt)?;
            }
        }
        Ok(())
    }

    pub(in crate::window) fn redraw(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        // Frame work not tagged by a subsystem counts as rendering.
        let _tag = crate::memory::scope(crate::memory::Tag::RENDER);
        self.perf.begin_frame();
        let now = Instant::now();
        let dt = self
            .last_frame
            .map_or(0.0, |t| (now - t).as_secs_f32().min(0.25));
        self.last_frame = Some(now);
        self.frame_drawn(now);
        if self.size.width == 0 || self.size.height == 0 {
            return Ok(());
        }
        match self.mode {
            Mode::Menu => {
                if let Some(s) = self.sound.as_mut() {
                    s.update_menu(dt);
                }
                self.draw_front(dt)?;
            }
            Mode::Loading => self.loading_frame(dt, true)?,
            Mode::Game => {
                let (Some(game), Some(run)) = (self.game.as_mut(), self.running.as_mut()) else {
                    return Ok(());
                };
                game.redraw(
                    &mut self.renderer,
                    &self.vfs,
                    Some(&mut run.surface),
                    self.sound.as_mut(),
                )?;
                set_pointer(game, run);
                // A mission whose boat was lost: its debriefing (Exit To Menu only).
                if let Some(model) = game.lost_debrief() {
                    game.show_wreck();
                    self.open_debrief(model)?;
                    return Ok(());
                }
                // Docked at a port where a career patrol may end: the dock prompt.
                if let Some(port) = game.board.as_mut().and_then(|b| b.take_dock_prompt()) {
                    let model = game.mission_summary().unwrap_or_default();
                    game.pause_for_menu();
                    game.input.look.apply(&run.window);
                    self.front()?.dock_prompt(model, &port);
                    if let Some(s) = self.sound.as_mut() {
                        s.enter_menu();
                    }
                    self.renderer.set_overlay(None);
                    self.mode = Mode::Menu;
                    return Ok(());
                }
                // A career patrol back in base: the report, then the office.
                if let Some(end) = game.patrol_end.take() {
                    self.leave_game();
                    self.front()?.after_patrol(end.save.as_deref());
                    self.renderer.set_overlay(None);
                    self.mode = Mode::Menu;
                }
            }
        }
        let perf = self
            .game
            .as_ref()
            .map(Game::perf_context)
            .unwrap_or_default();
        self.perf.end_frame(
            &mut self.renderer,
            perf,
            (self.size.width, self.size.height),
        );
        self.frames += 1;
        self.bench_tick(event_loop);
        if self.exit_after.is_some_and(|n| self.frames >= n) {
            println!("presented {} frames", self.frames);
            if let Some(game) = &self.game {
                game.log_memory(&self.renderer, "at exit");
            }
            event_loop.exit();
        }
        Ok(())
    }
}

impl Shell {
    /// A key press as the controls page's capture names it ([`Input::Chord`]).
    fn menu_chord(&self, event: &KeyEvent) -> Option<Input> {
        if event.state != ElementState::Pressed || event.repeat {
            return None;
        }
        let winit::keyboard::PhysicalKey::Code(code) = event.physical_key else {
            return None;
        };
        let (shift, ctrl) = self.modifiers;
        let b = crate::keymap::pressed(code, shift, ctrl)?;
        Some(Input::Chord(crate::keymap::binding_name(b)))
    }
}

/// The menu key of a winit key event.
fn menu_key(event: &KeyEvent) -> Option<Input> {
    if event.state != ElementState::Pressed {
        return None;
    }
    match &event.logical_key {
        WKey::Named(NamedKey::Escape) => Some(Input::Key(UiKey::Escape)),
        WKey::Named(NamedKey::Enter) => Some(Input::Key(UiKey::Enter)),
        WKey::Named(NamedKey::Backspace) => Some(Input::Key(UiKey::Backspace)),
        _ => event
            .text
            .as_ref()
            .filter(|t| !t.chars().any(char::is_control))
            .map(|t| Input::Text(t.to_string())),
    }
}

impl ApplicationHandler for Shell {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_none()
            && let Err(e) = self.start(event_loop)
        {
            self.error = Some(e);
            event_loop.exit();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // A minimized window gets no redraws (and has no size to draw at): the loading
        // goes on without its screen, else it would wait until the window is restored.
        if self.mode == Mode::Loading && (self.size.width == 0 || self.size.height == 0) {
            let now = Instant::now();
            let dt = self
                .last_frame
                .map_or(0.0, |t| (now - t).as_secs_f32().min(0.25));
            self.last_frame = Some(now);
            if let Err(e) = self.loading_frame(dt, false) {
                self.error = Some(e);
                event_loop.exit();
                return;
            }
            event_loop.set_control_flow(winit::event_loop::ControlFlow::Poll);
            return;
        }
        // Nor does a running game: its news is still taken (log, effects and sound keep in
        // step; the simulation's mailbox and waiting events stay small,
        // `crate::sim_thread`).
        if self.mode == Mode::Game && (self.size.width == 0 || self.size.height == 0) {
            if let Some(g) = self.game.as_mut() {
                g.drain(self.sound.as_mut());
            }
            event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(
                Instant::now() + MINIMISED_DRAIN,
            ));
            return;
        }
        self.pace_frames(event_loop);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if self.perf.key(&event) {
            return;
        }
        if let WindowEvent::ModifiersChanged(m) = &event {
            self.modifiers = (m.state().shift_key(), m.state().control_key());
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                self.size = size;
                if let Some(run) = self.running.as_mut() {
                    run.surface.resize(&self.renderer, size.width, size.height);
                }
                if let Some(g) = self.game.as_mut() {
                    g.size = size;
                    g.hud.dirty = true;
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.redraw(event_loop) {
                    self.error = Some(e);
                    event_loop.exit();
                }
            }
            event if self.mode == Mode::Menu => match event {
                WindowEvent::CursorMoved { position, .. } => {
                    self.cursor = (position.x as f32, position.y as f32);
                    let (x, y) = self.cursor;
                    self.menu_input(event_loop, Input::PointerMoved { x, y });
                }
                WindowEvent::MouseInput {
                    state,
                    button: MouseButton::Left,
                    ..
                } => {
                    let (x, y) = self.cursor;
                    let input = match state {
                        ElementState::Pressed => Input::PointerDown { x, y },
                        ElementState::Released => Input::PointerUp { x, y },
                    };
                    self.menu_input(event_loop, input);
                }
                WindowEvent::MouseWheel { delta, .. } => {
                    let lines = match delta {
                        MouseScrollDelta::LineDelta(_, y) => -y.round() as i32,
                        MouseScrollDelta::PixelDelta(p) => -(p.y / 40.0).round() as i32,
                    };
                    let (x, y) = self.cursor;
                    self.menu_input(event_loop, Input::Wheel { x, y, lines });
                }
                WindowEvent::KeyboardInput { event, .. } => {
                    if let Some(chord) = self.menu_chord(&event) {
                        self.menu_input(event_loop, chord);
                    }
                    if let Some(input) = menu_key(&event) {
                        self.menu_input(event_loop, input);
                    }
                }
                // Modifier state stays current for the game underneath.
                e @ (WindowEvent::ModifiersChanged(_) | WindowEvent::Focused(_)) => {
                    if let Some(g) = self.game.as_mut() {
                        g.window_event(e, None);
                        if let Some(r) = self.running.as_ref() {
                            g.input.look.apply(&r.window);
                        }
                    }
                }
                _ => {}
            },
            event if self.mode == Mode::Game => {
                let Some(game) = self.game.as_mut() else {
                    return;
                };
                let signal = game.window_event(event, self.sound.as_mut());
                // The menu, a load or the debriefing ends a drag (the cursor shown again).
                if signal != GameSignal::None {
                    game.input.end_drag();
                }
                if let Some(r) = self.running.as_ref() {
                    game.input.look.apply(&r.window);
                }
                // A map tool's picture stands in for the cursor (back for the menu).
                let cursor = if signal == GameSignal::Menu {
                    game.map.reset_cursor();
                    Some(true)
                } else {
                    game.map.take_cursor_change()
                };
                if let (Some(visible), Some(r)) = (cursor, self.running.as_ref()) {
                    r.window.set_cursor_visible(visible);
                }
                if let Some(r) = self.running.as_ref() {
                    if signal == GameSignal::Menu {
                        game.clear_hover();
                    }
                    set_pointer(game, r);
                }
                if let Some(d) = game.spotting.take_changed() {
                    let mut s = self.settings.clone();
                    s.spotting = d;
                    self.apply_settings(s);
                }
                match signal {
                    GameSignal::Menu => {
                        if let Err(e) = self.open_menu() {
                            tracing::error!("opening the menu: {e:#}");
                        }
                    }
                    GameSignal::QuickSave => {
                        let _ = self.save_game(crate::saves::QUICK_SAVE);
                    }
                    GameSignal::QuickLoad => self.quick_load(),
                    GameSignal::Debrief => {
                        let summary = self.game.as_ref().and_then(Game::mission_summary);
                        if let Some(model) = summary
                            && let Err(e) = self.open_debrief(model)
                        {
                            tracing::error!("opening the debriefing: {e:#}");
                        }
                    }
                    GameSignal::None => {}
                }
            }
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _: &ActiveEventLoop,
        _: winit::event::DeviceId,
        event: winit::event::DeviceEvent,
    ) {
        // Raw mouse motion turns the view of a held drag (`opensh_app::drag_look`).
        if let winit::event::DeviceEvent::MouseMotion { delta: (dx, dy) } = event
            && self.mode == Mode::Game
            && let (Some(game), Some(r)) = (self.game.as_mut(), self.running.as_ref())
        {
            game.raw_motion(dx, dy);
            game.input.look.apply(&r.window);
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.leave_game();
    }
}
/// The hover cursor over a clickable object of the game's view, else the normal one
/// (`crate::bridge_pick`; the system's hand without the data's picture).
fn set_pointer(game: &mut Game, run: &Running) {
    use winit::window::{Cursor, CursorIcon};
    let Some(hover) = game.take_pointer_change() else {
        return;
    };
    let cursor: Cursor = match (hover, &run.highlight) {
        (true, Some(c)) => c.clone().into(),
        (true, None) => CursorIcon::Pointer.into(),
        (false, _) => CursorIcon::Default.into(),
    };
    run.window.set_cursor(cursor);
}

/// Opens the window and plays: the main menu (no mission, scenario or campaign given, or
/// `--menu`), else the scenario the flags ask for; until the window is closed or the
/// menu's EXIT is confirmed.
pub fn run(args: &Args) -> Result<()> {
    let bench = match &args.bench {
        Some(s) => {
            crate::bench::enable();
            Some(bench::Bench::new(crate::bench::parse(s)?))
        }
        None => None,
    };
    let (vfs, profile) = crate::session::open_data(args)?;
    crate::bench::mark("data open");
    let limits = crate::profile::CompressionLimits::load(&vfs, &profile.settings);
    let tuning = crate::profile::load_tuning(&vfs, &profile.settings, &limits);
    println!("data profile: {}", profile.profile.name);
    let realism = crate::menu::realism_model(&vfs);
    let config = crate::config::path(args.config.as_deref());
    let rules = crate::profile::SetRules::of(&vfs, &profile);
    let careers_dir = config
        .as_deref()
        .and_then(|p| crate::campaign::career::careers_dir(Some(p)));
    let settings = crate::config::load_for(config.as_deref(), &realism, &profile.settings, &vfs);
    crate::bench::mark("settings read");
    let in_menu = args.starts_in_menu();
    // Read on worker threads while the sound and the GPU start: the data's cloud map and
    // foam frames, and a direct start's scenario (its errors end the run before the
    // window opens).
    let (ready, sound, renderer) = std::thread::scope(|s| -> Result<_> {
        let looks = s.spawn(|| {
            let _tag = crate::memory::scope(crate::memory::Tag::RENDER);
            let looks = (
                crate::bench::timed("cloud map", || opensh_app::clouds::load_map(&vfs)),
                crate::bench::timed("wake foam", || opensh_app::foam::load(&vfs)),
            );
            crate::bench::mark("looks read");
            looks
        });
        let ready = (!in_menu).then(|| {
            s.spawn(|| {
                let r = crate::memory::with_tag(crate::memory::Tag::SIM, || match &args.replay {
                    Some(path) => crate::replay::load(&vfs, &rules, path)
                        .map(|(loaded, playback)| (loaded, Some(Box::new(playback)))),
                    None => load_from_args(&vfs, &rules, args).map(|loaded| (loaded, None)),
                });
                crate::bench::mark("scenario read");
                r
            })
        });
        let options = audio_options_over(args, crate::config::audio_options(&settings));
        let output = audio_output(args, false)?;
        let mut sound = crate::memory::with_tag(crate::memory::Tag::SOUND, || {
            GameAudio::open(vfs.roots(), &output, options, args.seed)
        })?;
        if let Some(s) = sound.as_mut() {
            s.set_voice_language(german_voice(&settings));
        }
        crate::bench::mark("sound open");
        let render_tag = crate::memory::scope(crate::memory::Tag::RENDER);
        let mut options = renderer_options(args);
        // The Graphics page's anti-aliasing, unless `--msaa` is given (the page changes the
        // count live later, `display.rs`).
        if !args.msaa_given {
            options.msaa_samples = settings.video.graphics.anti_aliasing.samples();
        }
        options.graphics = crate::graphics::renderer_graphics(&settings.video.graphics);
        let mut renderer = Renderer::new(options)?;
        crate::bench::mark("renderer made");
        println!("adapter: {}", renderer.adapter_summary());
        let (clouds, foam) = looks
            .join()
            .map_err(|_| anyhow::anyhow!("reading the cloud and foam textures failed"))?;
        clouds.apply(&mut renderer)?;
        foam.apply(&mut renderer)?;
        opensh_app::funnel_smoke::apply(&vfs, &mut renderer);
        opensh_app::splash::apply(&vfs, &mut renderer);
        opensh_app::prop_wash::apply(&vfs, &mut renderer);
        opensh_app::sky_banks::apply(&vfs, &mut renderer);
        opensh_app::data_effects::DataEffectSet::load(&vfs, &mut opensh_assets::AssetCache::new())
            .apply(&mut renderer);
        drop(render_tag);
        crate::bench::mark("renderer ready");
        let ready = match ready {
            Some(job) => Some(
                job.join()
                    .map_err(|_| anyhow::anyhow!("reading the scenario failed"))??,
            ),
            None => None,
        };
        Ok((ready, sound, renderer))
    })?;
    crate::memory::log_report("with the renderer", renderer.gpu_memory());
    crate::bench::memory("with the renderer", renderer.gpu_memory());
    let event_loop = EventLoop::new()?;
    let (width, height) = args.window_size(settings.video.resolution);
    let mut shell = Shell {
        args: args.clone(),
        quiet: args.quiet(),
        renderer,
        vfs,
        running: None,
        size: PhysicalSize::new(width, height),
        sound,
        config,
        settings,
        realism,
        front: None,
        gpu: GpuUi::default(),
        game: None,
        mode: if in_menu { Mode::Menu } else { Mode::Loading },
        load: None,
        load_hold: None,
        cursor: (0.0, 0.0),
        last_frame: None,
        frames: 0,
        exit_after: args.exit_after_frames,
        error: None,
        land: None,
        spare_hud: None,
        hud_job: None,
        orders: None,
        limits,
        tuning,
        rules,
        careers_dir,
        perf: crate::perf::Perf::new(args.perf_overlay, args.perf_log.as_deref())?,
        source: None,
        pending_game: None,
        modes: crate::modes::Modes::default(),
        key_aliases: crate::keymap::aliases(&profile.settings),
        modifiers: (false, false),
        frame_interval: None,
        next_frame: None,
        mod_options: profile.mod_options_page(),
        bench,
        replay: None,
    };
    if let Some((loaded, playback)) = ready {
        shell.replay = playback;
        shell.start_loading(None, Some(loaded))?;
    }
    event_loop.run_app(&mut shell)?;
    if let Some(g) = shell.game.take() {
        let _ = g.release(&mut shell.renderer);
    }
    match shell.error.take() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// The settings' speech language (`[Languages] Voice`): German for `de` (or `ge`, the
/// data's file suffix), else English.
pub(in crate::window) fn german_voice(s: &Settings) -> bool {
    opensh_formats::language::code(&s.languages.voice) == Some("de")
}
