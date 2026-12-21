//! The window ([`Shell`]): one renderer, one sound output, and what it shows: the menus,
//! the loading screen or the game. Saves: `saves.rs`; loading a mission: `loading.rs`;
//! the menus' actions and input: `menu.rs`.

use super::*;
use opensh_ui::screens::Input;

mod bench;
pub(in crate::window) mod cursors;
mod display;
mod loading;
mod menu;
mod net;
mod saves;

mod events;
mod frames;
mod session;
mod settings;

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
    /// The patrol save being loaded, whose window parts (`map`, `log`, `notepad`,
    /// `view`, `crew`, `marks`) go into the game once it is made.
    pub(in crate::window) pending_game: Option<opensh_save::SaveDoc>,
    /// The patrol save being loaded with the later saves it discards once the game runs
    /// (`menu.rs`, `crate::saves::PendingLoad`).
    pub(in crate::window) save_load: Option<crate::saves::PendingLoad>,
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
    /// The multiplayer session (`crate::net_game`, `net.rs`), made at its first page.
    pub(in crate::window) net: Option<Box<crate::net_game::NetGame>>,
    /// The debug mode's hot reload of the data (`crate::hot_reload`; [`Shell::hot_reload_frame`]).
    pub(in crate::window) hot_reload: crate::hot_reload::Watcher,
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
                self.modes.museum_keys = map.key_names("museum_camera");
                f.stack.data.display = self.display_caps();
                f.stack.data.mod_options = self.mod_options.clone();
                f.stack.data.fidelity = crate::config::fidelity_page(&self.tuning);
                f.stack.data.careers_dir = self.careers_dir.clone();
                f.stack.data.saves_dir = crate::saves::saves_dir(self.config.as_deref());
                f.stack.data.save_run = Some(crate::saves::run_of);
                f.stack.data.replays_dir = crate::replay::replays_dir(self.config.as_deref());
                f
            }
        };
        Ok(self.front.insert(front))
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
        let mut cursors = cursors::CursorSet::load(&self.vfs);
        cursors.make(event_loop, (size.width, size.height));
        cursors.show(&window, cursors::Pointer::Default);
        self.running = Some(Running {
            window,
            surface,
            cursors,
        });
        if self.mode == Mode::Menu {
            self.open_menu()?;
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

impl Shell {
    /// The debug mode's hot reload of the data, once a frame (`crate::hot_reload`): the
    /// paused game's data roots are walked every `POLL_INTERVAL`, the debug panel's `R`
    /// walks them at once; changed files are applied (the simulation's tables at its next
    /// tick, the effects and the menus here) and reported. Refused while a replay is
    /// recorded or played back and in multiplayer.
    pub(in crate::window) fn hot_reload_frame(&mut self) {
        if self.hot_reload.menus_stale && self.mode != Mode::Menu {
            self.front = None;
            self.hot_reload.menus_stale = false;
        }
        let Some(game) = self.game.as_mut() else {
            self.hot_reload.stop();
            return;
        };
        let asked = game.debug.take_reload_request();
        let replay = game.link.sim.keeps_replay();
        if let Some(why) =
            crate::hot_reload::refusal(game.debug.enabled, replay, game.link.sim.is_net())
        {
            if asked {
                crate::hot_reload::report(&format!("refused, {}", why.text()));
            }
            return;
        }
        let watching = game.link.paused;
        let config = self.config.clone();
        let Some(walk) = self.hot_reload.poll(
            &self.vfs,
            Instant::now(),
            watching,
            asked,
            self.rules.profile,
            config.as_deref(),
        ) else {
            return;
        };
        self.apply_hot_reload(walk);
    }

    /// Applies one walk's changed files (`hot_reload_frame`): the data the game reads from
    /// now on (saves record its fingerprints), the simulation's tables and tuning (sent to
    /// its thread), the effects, the menus; the game's report.
    fn apply_hot_reload(&mut self, walk: crate::hot_reload::Rescanned) {
        use crate::hot_reload::{EffectsReload, Table, report};
        if walk.changed.is_empty() {
            if walk.asked {
                report("no data file changed");
            }
            return;
        }
        let groups = crate::hot_reload::group(&walk.changed);
        self.vfs = walk.vfs.clone();
        let tuning = walk.tuning.filter(|t| *t != self.tuning);
        if let Some(t) = &tuning {
            self.tuning = t.clone();
        }
        let tuned = tuning.is_some();
        let sim_files = groups.iter().any(|(t, _)| matches!(t, Table::Sim(_)));
        if let Some(game) = self.game.as_ref()
            && (sim_files || tuned)
        {
            game.link
                .sim
                .send(crate::sim_thread::SimControl::DataChanged(Box::new(
                    crate::hot_reload::SimReload {
                        vfs: walk.vfs,
                        changed: walk.changed.clone(),
                        tuning,
                    },
                )));
        }
        let effects = match walk.effects {
            Some(EffectsReload::Ready(set)) => {
                set.apply(&mut self.renderer);
                "applied"
            }
            Some(EffectsReload::Moved) => {
                "not applied: the list of effects changed (needs a restart)"
            }
            None => "",
        };
        let ui = if groups.iter().any(|(t, _)| *t == Table::UiLayouts) {
            // The menus are built again at their next opening; the running mission's HUD
            // keeps its pages, the next mission's reads the changed ones.
            self.spare_hud = None;
            if self.mode == Mode::Menu {
                self.hot_reload.menus_stale = true;
            } else {
                self.front = None;
            }
            "menus built again at their next opening; HUD pages from the next mission"
        } else {
            ""
        };
        for line in crate::hot_reload::game_report(&groups, ui, effects, tuned) {
            report(&line);
        }
    }
}

/// The menu key of a winit key event: the editing and navigation keys
/// (`super::input::ui_key`; the system's key repeat repeats them), else the typed text.
fn menu_key(event: &KeyEvent) -> Option<Input> {
    if event.state != ElementState::Pressed {
        return None;
    }
    super::input::ui_input(&event.logical_key, event.text.as_deref())
}

/// The game's cursor (`cursors.rs`): `Drag` while a HUD picture is dragged, the map tool's
/// picture while a map is open with a tool in hand, `Highlight` over a clickable object of
/// the view (`crate::bridge_pick`, `crate::room_pick`), else `Default`.
fn set_pointer(game: &mut Game, run: &mut Running) {
    if let Some(hover) = game.take_pointer_change() {
        run.cursors.hover = hover;
    }
    let dragging = game.hud.ghud.as_ref().is_some_and(|g| g.hud.dragging());
    let pointer = cursors::Pointer::of(dragging, game.map.tool_cursor(), run.cursors.hover);
    run.cursors.show(&run.window, pointer);
}

impl Shell {
    /// Makes the window's cursors at the window's scale (again after a resize) and, while
    /// the menus or the loading screen show, sets their cursor: `Drag` while a menu
    /// screen drags something (the barracks' men), else `Default`. The game sets its own
    /// ([`set_pointer`]).
    pub(in crate::window) fn refresh_cursors(&mut self, event_loop: &ActiveEventLoop) {
        let Some(run) = self.running.as_mut() else {
            return;
        };
        run.cursors
            .make(event_loop, (self.size.width, self.size.height));
        if self.mode == Mode::Game {
            return;
        }
        let dragging =
            self.mode == Mode::Menu && self.front.as_ref().is_some_and(|f| f.stack.dragging());
        let pointer = cursors::Pointer::of(dragging, None, false);
        run.cursors.show(&run.window, pointer);
    }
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
    let (ready, sound, renderer) = start_workers(args, &vfs, &rules, &settings, in_menu)?;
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
        save_load: None,
        modes: crate::modes::Modes::default(),
        key_aliases: crate::keymap::aliases(&profile.settings),
        modifiers: (false, false),
        frame_interval: None,
        next_frame: None,
        mod_options: profile.mod_options_page(),
        bench,
        replay: None,
        net: None,
        hot_reload: crate::hot_reload::Watcher::default(),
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

/// What the start waits for: the sound and the renderer, and a direct start's scenario.
type Started = (
    Option<(crate::session::Loaded, Option<Box<crate::replay::Playback>>)>,
    Option<GameAudio>,
    Renderer,
);

// Read on worker threads while the sound and the GPU start: the data's cloud map and
// foam frames, and a direct start's scenario (its errors end the run before the
// window opens).
fn start_workers(
    args: &Args,
    vfs: &Vfs,
    rules: &crate::profile::SetRules,
    settings: &Settings,
    in_menu: bool,
) -> Result<Started> {
    std::thread::scope(|s| -> Result<_> {
        let looks = s.spawn(|| {
            let _tag = crate::memory::scope(crate::memory::Tag::RENDER);
            let looks = (
                crate::bench::timed("cloud map", || opensh_app::clouds::load_map(vfs)),
                crate::bench::timed("wake foam", || opensh_app::foam::load(vfs)),
            );
            crate::bench::mark("looks read");
            looks
        });
        let ready = (!in_menu).then(|| {
            s.spawn(|| {
                let r = crate::memory::with_tag(crate::memory::Tag::SIM, || match &args.replay {
                    Some(path) => crate::replay::load(vfs, rules, path)
                        .map(|(loaded, playback)| (loaded, Some(Box::new(playback)))),
                    // A game from the flags is always new: the fidelity flags' setting,
                    // else the settings' game rules (`crate::config::fidelity`).
                    None => load_from_args(vfs, rules, args).map(|mut loaded| {
                        let fidelity = if args.fidelity_flags() {
                            args.fidelity_setting()
                        } else {
                            crate::config::fidelity(&settings.fidelity)
                        };
                        crate::menu::start_fidelity(&mut loaded.scenario.state, &fidelity);
                        (loaded, None)
                    }),
                });
                crate::bench::mark("scenario read");
                r
            })
        });
        let options = audio_options_over(args, crate::config::audio_options(settings));
        let output = audio_output(args, false)?;
        let mut sound = crate::memory::with_tag(crate::memory::Tag::SOUND, || {
            GameAudio::open(vfs.roots(), &output, options, args.seed)
        })?;
        if let Some(s) = sound.as_mut() {
            s.set_voice_language(german_voice(settings));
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
        opensh_fxdata::funnel_smoke::apply(vfs, &mut renderer);
        opensh_app::splash::apply(vfs, &mut renderer);
        opensh_fxdata::prop_wash::apply(vfs, &mut renderer);
        opensh_app::sky_banks::apply(vfs, &mut renderer);
        opensh_fxdata::data_effects::DataEffectSet::load(
            vfs,
            &mut opensh_assets::AssetCache::new(),
        )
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
    })
}

/// The settings' speech language (`[Languages] Voice`): German for `de` (or `ge`, the
/// data's file suffix), else English.
pub(in crate::window) fn german_voice(s: &Settings) -> bool {
    opensh_formats::language::code(&s.languages.voice) == Some("de")
}
