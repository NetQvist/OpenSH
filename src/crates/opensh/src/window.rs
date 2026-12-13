//! Window mode: the winit event loop on the main thread with three screens: the original's
//! menus ([`crate::menu`]), the loading screen ([`crate::loading`]) and the game. In the
//! game the simulation runs on its own thread ([`crate::sim_thread`]), frames are rendered
//! interpolated, and keyboard/mouse input turns into orders
//! ([`crate::controls::CONTROLS`] lists every key); Escape opens the menu over the paused
//! game (`documentation/game/front-end.md`, "Front end").

use std::f64::consts::TAU;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use opensh_app::coast::UploadCap;
use opensh_ocean::SeaState;
use opensh_render::{DrawInstance, FrameDesc, Renderer, WindowSurface};
use opensh_sim::sensors::periscope::Scope;
use opensh_sim::{EngineOrder, Order, Snapshot, TdcCommand, UnitKind};
use opensh_ui::gpu::GpuUi;
use opensh_ui::hud::{HudCommand, OrdersModel, Station};
use opensh_ui::screens::frontend::MainMenu;
use opensh_ui::screens::{Action as UiAction, Input, Screen};
use opensh_ui::settings::{RealismModel, Settings};
use opensh_ui::state::Key as UiKey;
use opensh_vfs::Vfs;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key as WKey, KeyCode, NamedKey, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

use crate::audio::{AudioFrame, Ears, GameAudio, VOLUME_STEP};
use crate::cli::{Args, audio_options_over, audio_output, start_view};
use crate::controls::{
    Action, DEPTH_STEP, FireControl, FireSpec, HARD_RUDDER_DEG, Instruments, to_commands,
};
use crate::crew_ui::{CrewAction, CrewButton, CrewScreen};
use crate::effects::{EffectsInput, EffectsTracker};
use crate::events::EventLog;
use crate::game_hud::{GameHud, GameOp, HudContext, HudOp, Under};
use crate::headless::renderer_options;
use crate::hud::{self, HudInput};
use crate::interp::Interpolator;
use crate::land::{Land, LandData};
use crate::map::{MapOutput, MapScreen, MapState};
use crate::menu::{FrontEnd, LoadingView};
use crate::messages::Messages;
use crate::periscope::OpticGeometry;
use crate::recognition_ui::RecognitionBook;
use crate::sea::{self, SeaUpload, SeaWorker};
use crate::session::{Loaded, MissionInfo, load_from_args};
use crate::sim_thread::{SimControl, SimThread, level_at_least, step_compression};
use crate::sky::{MissionSky, mission_weather};
use crate::tdc_panel::{AttackAction, AttackContext, AttackUi, Button, TargetPick, hit};
use crate::view::{View, ViewMode, cycle};
use crate::world::{DrawOptions, PropellerPhases, World};

/// HUD refresh interval when nothing else changes it.
const HUD_INTERVAL: Duration = Duration::from_millis(100);
/// Speed settings cycled by `Insert` until the simulation publishes the torpedo's table.
const SPEED_SETTINGS: usize = 3;
/// Chart cell loading per map redraw (the rest loads on the next redraws).
const MAP_LOAD_BUDGET: Duration = Duration::from_millis(12);
/// Longest the loading screen waits for the land around the start (terrain tiles and
/// harbours); what is missing then streams in while playing.
const LAND_LOAD_TIMEOUT: Duration = Duration::from_secs(30);
/// Share of the loading bar for the land after the models (ours).
const LAND_SHARE: f32 = 0.1;
/// Wall time between two memory reports while a game runs (`crate::memory`).
const MEMORY_REPORT_INTERVAL: Duration = Duration::from_secs(60);
/// Wall time from the boat's loss to its debriefing page (*ours*: time to see it go).
const LOST_DEBRIEF_DELAY: Duration = Duration::from_secs(8);

struct Running {
    window: Arc<Window>,
    surface: WindowSurface,
}

/// What a key in the game asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GameSignal {
    /// Nothing for the shell.
    None,
    /// Open the menu (Escape with nothing else to close).
    Menu,
    /// Quick save (Shift+F5; `crate::saves`).
    QuickSave,
    /// Quick load (Shift+F9).
    QuickLoad,
}

/// One mission being played: the simulation thread, its view and the 3D world.
struct Game {
    info: MissionInfo,
    /// The window size (kept by the shell).
    size: PhysicalSize<u32>,
    world: World,
    /// Terrain and harbours (`None`: no world data, or `--no-land`).
    land: Option<Land>,
    /// When the loading screen started waiting for the land.
    land_wait: Option<Instant>,
    /// Frame time statistics of the game frames (CPU time of `redraw`).
    frame_stats: FrameStats,
    /// Distinct models to load when loading started (the loading screen's progress).
    load_total: Option<usize>,
    /// The simulation was paused when the menu opened.
    paused_before_menu: bool,
    sim: SimThread,
    interp: Interpolator,
    /// Sun, moon, stars and weather.
    sky: MissionSky,
    log: EventLog,
    compression: u32,
    effective: f64,
    paused: bool,
    fire: FireControl,
    view: View,
    help: bool,
    dragging: bool,
    last_cursor: Option<PhysicalPosition<f64>>,
    shift: bool,
    ctrl: bool,
    /// The data set's key bindings (and the user's overrides): `crate::keymap`.
    keymap: crate::keymap::KeyMap,
    /// A screenshot is wanted after this frame (the Print Screen key).
    screenshot: bool,
    /// Navigation and attack maps (F5, F6), the plotted course and its navigator.
    map: MapState,
    /// Attack stations: notepad, stadimeter, recognition manual.
    attack: AttackUi,
    /// Panel buttons as last drawn.
    buttons: Vec<Button>,
    /// Crew and damage screen (F7) and its buttons as last drawn.
    crew: CrewScreen,
    /// The radar page (R) open, at this range scale (`Radar_toggle_range`).
    radar_page: Option<usize>,
    crew_buttons: Vec<CrewButton>,
    /// Wakes, bursts and smoke.
    effects: EffectsTracker,
    /// Damaged and sinking ships.
    ships: crate::sinking::SinkTracker,
    /// Gunfire and aircraft effects.
    combat: crate::combat::CombatTracker,
    /// The newest guns and aircraft tables.
    combat_view: Arc<crate::combat::CombatView>,
    /// Propeller angles and the simulation time they were advanced to.
    propellers: PropellerPhases,
    propeller_time: Option<f64>,
    /// The gun mounts' lays and the simulation time they were laid at.
    gun_aims: crate::world::guns::GunAims,
    /// The player's bridge watch and gun crews.
    crews: crate::world::crew::Crews,
    gun_time: Option<f64>,
    /// Debug marker poles over submerged boats and torpedoes (Shift+F12).
    markers: bool,
    hud_drawn: Option<Instant>,
    hud_dirty: bool,
    last_frame: Option<Instant>,
    /// Keys held down (the free camera moves while they are).
    held: std::collections::HashSet<KeyCode>,
    /// Rooms whose "no interior" notice was logged (bit 1 command room, 2 radio room).
    interior_notice: u8,
    /// The boat's rooms (`crate::interior`).
    interiors: crate::interior::Interiors,
    /// What the stations show, loaded behind the loading screen ([`Game::load_step`]).
    preload: crate::preload::Preload,
    /// A room to show (`Some(None)`: leave the interior), applied at the next frame (it
    /// needs the renderer).
    want_interior: Option<Option<crate::interior::Place>>,
    /// The exposure settings outside, kept while indoors.
    outdoor_exposure: Option<opensh_render::ExposureSettings>,
    instances: Vec<DrawInstance>,
    sea: SeaWorker,
    sea_state: SeaState,
    sea_upload: SeaUpload,
    sea_stats: SeaStats,
    /// The original's HUD and station pages (`None`: the interim text HUD,
    /// `--overlay-hud`).
    ghud: Option<GameHud>,
    /// The last camera station chosen (shown while the camera is the one it set: the
    /// command room's or the free camera, the deck gun's or the binoculars').
    external_station: Station,
    /// A 2D page without a screen of its own (mission orders, captain's log, radio
    /// messages).
    page: Option<Station>,
    /// Simulation time of the player's last torpedo launch (the chronometer runs from it).
    chronometer_start: Option<f64>,
    /// Mission orders for the orders page.
    orders: Option<OrdersModel>,
    /// The sun is below the night threshold (last frame).
    night: bool,
    /// The left button went down on the HUD (its release goes there too).
    hud_pressed: bool,
    /// The captain's log entries the player wrote.
    captains_log: Vec<String>,
    /// Radio messages (the reports sent), newest last.
    radio: Vec<opensh_ui::hud::LogLine>,
    /// A career patrol's board (objectives, headquarters radio, the end of the patrol).
    board: Option<crate::campaign::career::BoardReader>,
    /// The career patrol ended (the shell then shows the report).
    patrol_end: Option<crate::campaign::career::PatrolEnd>,
    /// The mission's debriefing as last published (missions with a script).
    mission: Option<Arc<opensh_sim::mission::debrief::Debriefing>>,
    /// When the boat's loss was first seen (the debriefing opens [`LOST_DEBRIEF_DELAY`]
    /// later); `Some` also once the page has opened.
    lost_seen: Option<(Instant, bool)>,
    /// The data set's time-compression limits (`crate::profile`).
    limits: crate::profile::CompressionLimits,
    /// The contact dialog: contacts asked about, default answers (`crate::spotting`).
    spotting: crate::spotting::Spotting,
    /// The event camera following the player's torpedoes (`crate::event_cam`).
    event_cam: crate::event_cam::EventCam,
    /// The `EventCamera` video option (the realism setting can still turn it off).
    event_cam_option: bool,
    /// The event camera's view of this frame (set before the HUD, completed with the
    /// world when the main frame does not show it).
    event_cam_view: Option<opensh_render::SecondaryView>,
    /// `--script` orders, given when the simulation reaches their time.
    script: Vec<crate::script::ScriptEntry>,
    /// The first script entry not given yet.
    script_next: usize,
    /// Memory reports while the game runs (`crate::memory`).
    memory: crate::memory::Periodic,
}

/// Game frame times for the exit report.
#[derive(Debug, Default)]
struct FrameStats {
    /// CPU time of each game frame (`Game::redraw`, presentation included), ms.
    times: Vec<f32>,
}

impl FrameStats {
    fn report(&self, size: PhysicalSize<u32>) {
        if self.times.is_empty() {
            return;
        }
        let mut t = self.times.clone();
        t.sort_by(f32::total_cmp);
        let mean = t.iter().sum::<f32>() / t.len() as f32;
        let p95 = t[(t.len() * 95 / 100).min(t.len() - 1)];
        tracing::info!(
            "frames: {} at {}x{}: mean {mean:.2} ms, median {:.2} ms, 95th percentile {p95:.2} ms, worst {:.2} ms",
            t.len(),
            size.width,
            size.height,
            t[t.len() / 2],
            t[t.len() - 1]
        );
    }
}

/// Sea cost counters (wall time, summed) for the exit report.
#[derive(Debug, Default)]
struct SeaStats {
    grids: u32,
    fft: Duration,
    uploads: u32,
    upload: Duration,
}

/// The gun orders of a key at a gun station (F10 deck gun, F11 flak): Space engages the
/// locked contact (else the one in view) and fires at will, again holds fire (the
/// original's Space locks the guns' target and fires; OpenSH's crews aim and fire
/// themselves); Shift+G man the gun / crew below; V next ammunition. `holding`: the
/// station holds fire now.
fn gun_keys(
    station: Station,
    code: KeyCode,
    shift: bool,
    holding: bool,
) -> Vec<crate::guns_ui::GunAction> {
    use crate::guns_ui::GunAction as G;
    use opensh_sim::guns::{FireMode, GunStation};
    let s = match station {
        Station::DeckGun => GunStation::Deck,
        Station::FlakGun => GunStation::Flak,
        _ => return Vec::new(),
    };
    match code {
        KeyCode::Space if holding => vec![G::Target(s), G::Mode(s, FireMode::FireAtWill)],
        KeyCode::Space => vec![G::Mode(s, FireMode::Hold)],
        KeyCode::KeyG if shift => vec![G::Man(s, None)],
        KeyCode::KeyV => vec![G::NextAmmo(s)],
        _ => Vec::new(),
    }
}

/// The flak gun position a key picks (the original's `Flakgun_camera`, `A01gun_camera`,
/// `A02gun_camera`: F, T, G).
fn flak_seat_key(code: KeyCode) -> Option<crate::station_eye::FlakSeat> {
    use crate::station_eye::FlakSeat;
    Some(match code {
        KeyCode::KeyF => FlakSeat::Main,
        KeyCode::KeyT => FlakSeat::A01,
        KeyCode::KeyG => FlakSeat::A02,
        _ => return None,
    })
}

/// The gun station of a gun page (`flak`: the flak page).
fn gun_station(flak: bool) -> opensh_sim::guns::GunStation {
    if flak {
        opensh_sim::guns::GunStation::Flak
    } else {
        opensh_sim::guns::GunStation::Deck
    }
}

/// Why a gun order did nothing (for the log).
fn gun_refusal(g: crate::guns_ui::GunAction, stations: &[opensh_sim::guns::StationView]) -> String {
    use crate::guns_ui::GunAction as G;
    if !stations.iter().any(|v| v.station == g.station()) {
        return "We have no such gun, sir!".into();
    }
    match g {
        G::Target(_) => "No target in view, sir!".into(),
        G::NextAmmo(_) => "No more ammunition!".into(),
        _ => format!("Cannot do that: {g:?}"),
    }
}

/// The periscope keys' order for the station's periscope `scope`: PgUp / PgDn raise / lower
/// it a step (Ctrl: all the way; the data's `Rise_periscope`, `Rise_whole_periscope`, …),
/// Delete stops it where it is (the data's `Stop_periscope`, which no set binds to a key:
/// OpenSH's choice, free outside the crew screen).
fn periscope_key(code: KeyCode, ctrl: bool, scope: Scope) -> Option<Action> {
    let step = if ctrl {
        1.0
    } else {
        crate::controls::PERISCOPE_STEP
    };
    Some(match code {
        KeyCode::PageUp => Action::Periscope { scope, step },
        KeyCode::PageDown => Action::Periscope { scope, step: -step },
        KeyCode::Delete => Action::PeriscopeStop(scope),
        _ => return None,
    })
}

/// The order a key gives, if any.
fn key_action(code: KeyCode, shift: bool) -> Option<Action> {
    let course_step = if shift { 1.0 } else { 10.0 };
    Some(match code {
        KeyCode::Backquote => Action::Telegraph(EngineOrder::Stop),
        KeyCode::Digit1 => Action::Telegraph(EngineOrder::Slow),
        KeyCode::Digit2 => Action::Telegraph(EngineOrder::OneThird),
        KeyCode::Digit3 => Action::Telegraph(EngineOrder::Standard),
        KeyCode::Digit4 => Action::Telegraph(EngineOrder::Full),
        KeyCode::Digit5 => Action::Telegraph(EngineOrder::Flank),
        KeyCode::Digit6 => Action::Telegraph(EngineOrder::SlowAstern),
        KeyCode::Digit7 => Action::Telegraph(EngineOrder::HalfAstern),
        KeyCode::Digit8 | KeyCode::Digit9 => Action::Telegraph(EngineOrder::FullAstern),
        KeyCode::ArrowUp => Action::TelegraphStep(1),
        KeyCode::ArrowDown => Action::TelegraphStep(-1),
        KeyCode::BracketLeft => Action::Rudder(-HARD_RUDDER_DEG),
        KeyCode::BracketRight => Action::Rudder(HARD_RUDDER_DEG),
        KeyCode::Quote => Action::Rudder(0.0),
        KeyCode::ArrowLeft => Action::CourseStep(-course_step),
        KeyCode::ArrowRight => Action::CourseStep(course_step),
        KeyCode::KeyS => Action::Surface,
        // E: "Emergency Surface" in the game's key help (blow ballast).
        KeyCode::KeyE => Action::BlowBallast,
        KeyCode::KeyP => Action::PeriscopeDepth,
        KeyCode::KeyD if shift => Action::DepthStep(-DEPTH_STEP),
        KeyCode::KeyD => Action::DepthStep(DEPTH_STEP),
        KeyCode::KeyA => Action::MaintainDepth,
        KeyCode::KeyC => Action::CrashDive,
        KeyCode::Enter | KeyCode::NumpadEnter => Action::Fire(FireSpec::default()),
        _ => return None,
    })
}

/// The game's parts the preload works on (`crate::preload::Parts`).
macro_rules! preload_parts {
    ($game:ident, $renderer:ident, $vfs:ident, $snap:ident) => {
        crate::preload::Parts {
            renderer: $renderer,
            vfs: $vfs,
            hud: $game.ghud.as_mut(),
            interiors: &mut $game.interiors,
            world: &$game.world,
            crews: &mut $game.crews,
            boat: $snap
                .player
                .as_ref()
                .and_then(|p| $snap.units.get(p.id.index()).filter(|u| u.id == p.id)),
            guns: &$game.combat_view.stations,
        }
    };
}

impl Game {
    /// Starts a mission: weather and sea, the simulation thread (paused until
    /// [`Game::begin`]), maps, log and an empty world; waits for the first snapshot.
    /// Models load with [`Game::load_step`].
    #[allow(clippy::too_many_arguments)]
    fn new(
        renderer: &mut Renderer,
        vfs: &Vfs,
        args: &Args,
        loaded: Loaded,
        land: Option<Arc<LandData>>,
        sound: Option<&mut GameAudio>,
        size: PhysicalSize<u32>,
        ghud: Option<GameHud>,
        orders: Option<OrdersModel>,
    ) -> Result<Game> {
        let (mut scenario, own_weather) = (loaded.scenario, loaded.own_weather);
        // The simulation's sea must be the one drawn (same weather, seed and wave parameters).
        let weather = sea::scenario_weather(scenario.weather, own_weather, args.wind);
        if let Some(s) = sound {
            s.begin_mission();
            s.set_weather(weather.wind_speed, weather.precip);
        }
        let sea_state = sea::sea_state(&weather);
        let info = MissionInfo::of(&scenario)?;
        let sea_type = crate::sky::sea_type(vfs, &info);
        // The weather (and the sea of its wind) starts here and changes by the scenario's
        // rules (`opensh_sim::weather`).
        crate::sky::start_weather(&mut scenario.state, weather, &info, sea_type);
        crate::sky::force_weather_changes(&mut scenario.state, args.weather_at.as_deref())?;
        scenario.state.sea.prepare();
        // The sensors see as far as the picture shows (fog, rain, spray; headless the same).
        let visibility = crate::sky::sensor_visibility(&weather, &info, sea_type);
        scenario.state.sensors.environment.visibility = visibility;
        // Dated torpedo failures follow the mission's (or the patrol's) date.
        scenario.state.weapons.config.date = Some(info.date_yyyymmdd());
        let mut view = start_view(args)?;
        if let Some(p) = Snapshot::capture(&scenario.state).player {
            view.periscope_height = crate::session::periscope_camera_height(&p, view.mode);
        }
        let compression = level_at_least(args.compression);
        let script = match &args.script {
            Some(s) => crate::script::parse(s)?,
            None => Vec::new(),
        };
        let sea = SeaWorker::spawn(scenario.state.seed)?;
        let board = loaded
            .patrol
            .as_ref()
            .and_then(|p| p.board())
            .map(crate::campaign::career::BoardReader::new);
        let orders = orders.or_else(|| board.as_ref().map(|b| b.orders()));
        crate::seabed::install(&mut scenario.state, land.as_ref());
        let mut effects = EffectsTracker::default();
        effects.set_torpedo_classes(crate::effects::torpedo_classes(&scenario.state));
        let sim = SimThread::spawn(scenario.state, compression, true, loaded.patrol)?;
        let hud_tag = crate::memory::scope(crate::memory::Tag::HUD);
        let messages = Messages::load(vfs);
        let book = RecognitionBook::load(vfs);
        drop(hud_tag);
        let mut map = crate::memory::with_tag(crate::memory::Tag::MAP, || {
            MapState::new(&info, Some(vfs), messages.clone())
        });
        map.goal = board.as_ref().and_then(|b| b.goal());
        let mut log = EventLog::new(messages);
        log.set_visibility(visibility);
        let world = crate::memory::with_tag(crate::memory::Tag::MODELS, || {
            World::new(renderer, info.date_yyyymmdd())
        })?;
        let land = match land {
            Some(data) => crate::memory::with_tag(crate::memory::Tag::LAND, || {
                Land::new(renderer, vfs, data, &info)
            })
            .inspect_err(|e| tracing::warn!("land: {e:#}"))
            .ok(),
            None => None,
        };
        let mut game = Game {
            info,
            size,
            world,
            land,
            land_wait: None,
            frame_stats: FrameStats::default(),
            load_total: None,
            paused_before_menu: false,
            sim,
            interp: Interpolator::default(),
            sky: MissionSky::new(info, mission_weather(&weather, &info, sea_type))
                .with_water(vfs, sea_type),
            log,
            compression,
            effective: f64::from(compression),
            paused: false,
            fire: FireControl::default(),
            view,
            help: args.show_controls,
            dragging: false,
            last_cursor: None,
            shift: false,
            ctrl: false,
            keymap: crate::keymap::KeyMap::load(
                vfs,
                "en",
                crate::config::path(args.config.as_deref()).as_deref(),
            ),
            screenshot: false,
            map,
            attack: AttackUi::new(book),
            buttons: Vec::new(),
            radar_page: None,
            crew: CrewScreen {
                open: args.crew,
                selected: None,
            },
            crew_buttons: Vec::new(),
            effects,
            ships: crate::sinking::SinkTracker::default(),
            combat: crate::combat::CombatTracker::default(),
            combat_view: Arc::default(),
            propellers: PropellerPhases::default(),
            propeller_time: None,
            gun_aims: crate::world::guns::GunAims::default(),
            crews: crate::world::crew::Crews::default(),
            gun_time: None,
            markers: args.markers,
            hud_drawn: None,
            hud_dirty: true,
            last_frame: None,
            held: std::collections::HashSet::new(),
            interior_notice: 0,
            interiors: crate::interior::Interiors::default(),
            preload: crate::preload::Preload::default(),
            want_interior: None,
            outdoor_exposure: None,
            instances: Vec::new(),
            sea,
            sea_state,
            sea_upload: SeaUpload::default(),
            sea_stats: SeaStats::default(),
            ghud,
            external_station: Station::CommandRoom,
            page: None,
            chronometer_start: None,
            orders,
            night: false,
            hud_pressed: false,
            captains_log: Vec::new(),
            radio: Vec::new(),
            board,
            patrol_end: None,
            mission: None,
            lost_seen: None,
            limits: crate::profile::CompressionLimits::default(),
            spotting: crate::spotting::Spotting::default(),
            event_cam: crate::event_cam::EventCam::new(true),
            event_cam_option: true,
            event_cam_view: None,
            script,
            script_next: 0,
            memory: crate::memory::Periodic::new(MEMORY_REPORT_INTERVAL),
        };
        if let Some(name) = &args.station {
            match crate::game_hud::parse_station(name) {
                Some(s) => game.set_station(s),
                None => anyhow::bail!("unknown station `{name}`"),
            }
        }
        // The initial snapshot is published at once; its units are what loads.
        let deadline = Instant::now() + Duration::from_secs(5);
        while game.interp.latest().is_none() && Instant::now() < deadline {
            game.drain(None);
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(game)
    }

    /// Loads unit models for about `budget`; the share loaded so far, `None` when all are.
    fn load_step(&mut self, renderer: &mut Renderer, vfs: &Vfs, budget: Duration) -> Option<f32> {
        let snap = self.latest()?;
        let start = Instant::now();
        // Models stream around the camera: only the units near it load now.
        let frame = self.view.frame(
            &crate::headless::snapshot_poses(&snap),
            snap.player.as_ref().map(|p| p.id),
        );
        self.world.set_focus(Some(frame.origin));
        // What the stations show decodes and builds on workers meanwhile.
        self.preload
            .start(preload_parts!(self, renderer, vfs, snap));
        let total = *self
            .load_total
            .get_or_insert_with(|| self.world.models_to_load(&snap.units));
        for u in &snap.units {
            if start.elapsed() >= budget {
                break;
            }
            if !self.world.is_prepared(u) {
                let _tag = crate::memory::scope(crate::memory::Tag::MODELS);
                self.world.prepare(renderer, vfs, std::slice::from_ref(u));
            }
        }
        let left = self.world.models_to_load(&snap.units);
        if left > 0 {
            return Some((1.0 - left as f32 / total.max(1) as f32) * (1.0 - LAND_SHARE));
        }
        // Then the stations' pages and rooms from the workers (`crate::preload`).
        if self.preload.step(preload_parts!(self, renderer, vfs, snap)) {
            return Some(1.0 - LAND_SHARE);
        }
        // Then the land around the start: tiles build on the workers meanwhile.
        let since = *self.land_wait.get_or_insert(start);
        let land = self.land.as_mut()?;
        let cap = UploadCap {
            tiles: usize::MAX,
            budget: budget.saturating_sub(start.elapsed()),
        };
        let land_tag = crate::memory::scope(crate::memory::Tag::LAND);
        let updated = land.update(renderer, &frame, cap);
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

    /// Everything loaded: eyes from the boat's model, the first sea, time runs.
    fn begin(&mut self) {
        if let Some(snap) = self.latest() {
            if let Some(boat) = snap
                .player
                .as_ref()
                .and_then(|p| snap.units.get(p.id.index()))
            {
                self.view.set_eyes(&self.world.shape(boat));
            }
            // The first frame shows the sea, not an empty horizon.
            self.sea.update(self.sea_state, snap.tick.seconds());
            self.sea.wait_first(Duration::from_secs(5));
        }
        self.sim.send(SimControl::Pause(false));
        self.paused = false;
        self.hud_dirty = true;
        self.memory = crate::memory::Periodic::new(MEMORY_REPORT_INTERVAL);
        eprintln!("press F1 in the window for the list of controls; Esc opens the menu");
    }

    /// The menu opens over the game: time stops.
    fn pause_for_menu(&mut self) {
        self.paused_before_menu = self.paused;
        self.dragging = false;
        if !self.paused {
            self.sim.send(SimControl::Pause(true));
        }
    }

    /// Back from the menu: time runs again unless it was paused before.
    fn resume(&mut self) {
        if !self.paused_before_menu {
            self.sim.send(SimControl::Pause(false));
        }
        self.last_frame = None;
        self.hud_dirty = true;
    }

    /// Ends the mission: the simulation and sea threads stop, the GPU resources go; the
    /// HUD is handed back for the next mission.
    fn release(mut self, renderer: &mut Renderer) -> Option<GameHud> {
        let mut ghud = self.ghud.take();
        if let Some(h) = ghud.as_mut() {
            h.release(renderer);
        }
        if let Err(e) = renderer.set_secondary_view(None) {
            tracing::warn!("event camera: {e}");
        }
        if let Err(e) = renderer.set_ui(None) {
            tracing::warn!("clearing the HUD layer: {e}");
        }
        self.report_sea();
        self.frame_stats.report(self.size);
        if let Some(land) = self.land {
            tracing::info!("{}", land.summary());
            land.release(renderer);
        }
        self.interiors.leave(renderer);
        self.interiors.unload(renderer);
        self.crews.release(renderer);
        if let Some(e) = self.outdoor_exposure.take() {
            renderer.set_exposure_settings(e);
        }
        renderer.set_interior(None);
        renderer.set_effects(None);
        renderer.set_ships(None);
        renderer.set_combat(None);
        renderer.set_screws(None);
        renderer.set_launches(None);
        renderer.set_hull_water(None);
        renderer.set_terrain(None);
        renderer.reset_exposure();
        renderer.set_overlay(None);
        renderer.set_weather(None);
        renderer.set_night_sky(None);
        if let Err(e) = renderer.set_ocean(None) {
            tracing::warn!("clearing the sea: {e}");
        }
        self.world.release(renderer);
        ghud
    }

    fn latest(&self) -> Option<Arc<Snapshot>> {
        self.interp.latest().cloned()
    }

    fn player_id(&self) -> Option<opensh_sim::UnitId> {
        self.interp
            .latest()
            .and_then(|s| s.player.as_ref())
            .map(|p| p.id)
    }

    /// Current view bearing (from the newest snapshot, uninterpolated).
    fn view_bearing(&self, snap: &Snapshot) -> f64 {
        crate::headless::view_bearing(&self.view, snap)
    }

    /// What the performance overlay shows of the game (`crate::perf`).
    fn perf_context(&self) -> crate::perf::Context {
        crate::perf::Context {
            compression: self.compression,
            effective: self.effective,
            paused: self.paused,
            hud_texture_bytes: self.ghud.as_ref().map(GameHud::texture_bytes),
        }
    }

    fn order(&mut self, action: Action) {
        self.order_as(action, false);
    }

    /// Gives the `--script` entries whose time the newest snapshot has reached, as the
    /// headless run does ([`crate::session::Session::run`]): attack-station orders through
    /// the attack station, `fire` straight to the tube (bypassing the TDC), the rest as
    /// keys would. An order is given with the first snapshot at or after its time, so at
    /// high time compression it can come up to one snapshot late.
    fn run_script(&mut self) {
        let Some(tick) = self.latest().map(|s| s.tick) else {
            return;
        };
        while let Some(e) = self.script.get(self.script_next).copied()
            && e.at <= tick
        {
            self.script_next += 1;
            tracing::info!("script at {:.1} s: {:?}", tick.seconds(), e.action);
            match e.action {
                Action::Attack(a) => self.attack_action(a),
                action => self.order_as(action, true),
            }
        }
    }

    /// [`Game::order`]; `scripted` fires straight to the tube as the headless script does.
    fn order_as(&mut self, action: Action, scripted: bool) {
        let Some(snap) = self.latest() else {
            return;
        };
        let Some(player) = snap.player.as_ref() else {
            self.log.push(snap.tick, "No boat to command".into());
            return;
        };
        let Some(boat) = snap.units.get(player.id.index()) else {
            return;
        };
        if !boat.alive {
            return;
        }
        if matches!(
            action,
            Action::Course(_) | Action::CourseStep(_) | Action::Rudder(_)
        ) {
            // The player takes the helm: the navigator stops following the plotted course.
            self.map.course.take_helm();
        }
        let at = Instruments {
            player,
            heading: boat.heading,
            depth: player.keel_depth,
            periscope_depth: crate::session::periscope_depth(player),
            view_bearing: self.view_bearing(&snap),
        };
        if let Action::Gun(g) = action {
            match crate::guns_ui::command(g, &self.combat_view.stations, &snap, at.view_bearing) {
                Some(command) => {
                    if let Some(r) = crate::guns_ui::reply(&command, &self.combat_view.stations) {
                        self.log.report(snap.tick, r);
                    }
                    self.sim.send(SimControl::Order(Order {
                        unit: player.id,
                        command,
                    }));
                }
                None => self
                    .log
                    .push(snap.tick, gun_refusal(g, &self.combat_view.stations)),
            }
            return;
        }
        if !scripted && action == Action::Fire(FireSpec::default()) && player.tdc.is_some() {
            for command in crate::controls::tdc_fire_commands(&at, &self.fire) {
                self.sim.send(SimControl::Order(Order {
                    unit: player.id,
                    command,
                }));
            }
            return;
        }
        let commands = to_commands(action, &at, &self.fire);
        if commands.is_empty() {
            self.log
                .push(snap.tick, format!("Cannot do that: {action:?}"));
        }
        for command in commands {
            self.sim.send(SimControl::Order(Order {
                unit: player.id,
                command,
            }));
        }
    }

    /// Sends the fire control's tube, depth and speed setting to the TDC (so its solution
    /// on the HUD is for the selected tube).
    fn sync_tdc(&mut self) {
        let Some(id) = self
            .latest()
            .and_then(|s| s.player.as_ref().filter(|p| p.tdc.is_some()).map(|p| p.id))
        else {
            return;
        };
        for command in [
            TdcCommand::Tube(self.fire.tube),
            TdcCommand::Depth(self.fire.depth),
            TdcCommand::SpeedSetting(self.fire.speed),
        ] {
            self.sim.send(SimControl::Order(Order {
                unit: id,
                command: opensh_sim::Command::Tdc(command),
            }));
        }
    }

    /// Applies an attack-station action (keys, panel buttons): sends its TDC orders and
    /// logs its report. A lock in the external view also turns the camera to the target.
    fn attack_action(&mut self, action: AttackAction) {
        let Some(snap) = self.latest() else {
            return;
        };
        let Some(player) = snap.player.as_ref() else {
            return;
        };
        let ctx = AttackContext {
            snap: &snap,
            view_bearing: self.view_bearing(&snap),
            pick: TargetPick::of_view(&self.view),
        };
        let out = self.attack.apply(action, &ctx, &mut self.fire);
        for command in out.commands {
            self.sim.send(SimControl::Order(Order {
                unit: player.id,
                command,
            }));
        }
        if let Some(text) = out.message {
            self.log.push(snap.tick, text);
        }
        for text in out.more {
            self.log.push(snap.tick, text);
        }
        if let Some(target) = out.locked
            && self.view.mode == ViewMode::External
            && let Some(c) = snap.contacts.iter().find(|c| c.target == target)
        {
            self.view.yaw = (-c.bearing) as f32;
        }
        self.hud_dirty = true;
    }

    /// Attack-station keys (optic views, recognition manual, stadimeter); true if used.
    fn attack_key(&mut self, code: KeyCode) -> bool {
        if self.attack.stadimeter.is_some() {
            let step = 0.05f64.to_radians() / f64::from(self.view.magnification());
            match code {
                KeyCode::Escape => self.attack_action(AttackAction::StadimeterCancel),
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    let alpha = self.attack.stadimeter;
                    self.attack_action(AttackAction::Stadimeter(alpha));
                }
                KeyCode::ArrowUp => {
                    self.attack.stadimeter = self.attack.stadimeter.map(|a| a + step)
                }
                KeyCode::ArrowDown => {
                    self.attack.stadimeter = self.attack.stadimeter.map(|a| (a - step).max(0.0))
                }
                _ => return false,
            }
            return true;
        }
        if self.attack.book.open {
            match code {
                KeyCode::Escape | KeyCode::KeyN => {
                    self.attack_action(AttackAction::BookOpen(false))
                }
                KeyCode::ArrowLeft => self.attack_action(AttackAction::BookTurn(-1)),
                KeyCode::ArrowRight => self.attack_action(AttackAction::BookTurn(1)),
                KeyCode::Space => self.attack_action(AttackAction::Identify),
                _ => return false,
            }
            return true;
        }
        match code {
            KeyCode::KeyN => self.attack_action(AttackAction::BookToggle),
            KeyCode::KeyL => self.attack_action(AttackAction::ToggleLock),
            KeyCode::KeyO => self.view.mode = ViewMode::ObsPeriscope,
            KeyCode::KeyU => self.view.mode = ViewMode::Uzo,
            KeyCode::KeyB => {
                self.view.mode = ViewMode::Bridge;
                self.view.zoomed = true;
            }
            KeyCode::ArrowLeft | KeyCode::ArrowRight if self.view.optic().is_some() => {
                let step: f64 = if self.shift { 10.0 } else { 1.0 };
                let sign = if code == KeyCode::ArrowLeft {
                    -1.0
                } else {
                    1.0
                };
                self.view.look = (self.view.look + sign * step.to_radians()).rem_euclid(TAU);
            }
            _ => return false,
        }
        true
    }

    /// While the TDC is locked, an optic follows the target (manual: "lock view to target"),
    /// from the interpolated poses.
    fn follow_lock(&mut self, snap: &Snapshot, poses: &[crate::interp::UnitPose]) {
        if self.view.optic().is_none() {
            return;
        }
        let Some(p) = snap.player.as_ref() else {
            return;
        };
        let Some(target) = p.tdc.and_then(|t| t.tdc.lock) else {
            return;
        };
        let find = |id| poses.iter().find(|q| q.id == id);
        if let (Some(own), Some(t)) = (find(p.id), find(target)) {
            let d = t.position - own.position;
            let bearing = opensh_core::angle::bearing_of(d);
            let pitch = self.view.look_pitch;
            self.view.look_towards(bearing, own.heading);
            self.view.look_pitch = pitch;
        }
    }

    /// Whether a station can be manned now: the bridge and the guns only while the bridge
    /// is above water (`game_hud::station_available`; true without a snapshot yet).
    fn station_available(&self, s: Station) -> bool {
        let snap = self.latest();
        crate::game_hud::station_available(s, snap.as_ref().and_then(|n| n.player.as_ref()))
    }

    /// Switches to a station the player asked for (key, HUD button): a deck station while
    /// the boat is dived does nothing, as observed (the view stays; no message in the data).
    fn pick_station(&mut self, s: Station) {
        if self.station_available(s) {
            self.set_station(s);
        } else {
            tracing::info!("{s:?}: not while submerged");
        }
    }

    /// The boat dived (or a start station is on the dived boat's deck): off the bridge and
    /// the guns to the command room (`game_hud::available_station`).
    fn leave_flooded_station(&mut self) {
        let s = self.station();
        if !self.station_available(s) {
            tracing::info!("{s:?}: the bridge is under water, to the command room");
            self.set_station(Station::CommandRoom);
        }
    }

    /// Writes the window's parts of a patrol save (`crate::saves`): the maps' drawings,
    /// the message log, radio page and captain's log, the notepad, the station and camera.
    fn save_parts(&self, doc: &mut opensh_save::SaveDoc) {
        use crate::saves;
        saves::save_map(&self.map, doc.section_mut(saves::MAP_SECTION));
        saves::save_log(
            &self.log,
            &self.radio,
            &self.captains_log,
            doc.section_mut(saves::LOG_SECTION),
        );
        let notepad = doc.section_mut(saves::NOTEPAD_SECTION);
        saves::save_notepad(&self.attack.notepad, notepad);
        let view = doc.section_mut(saves::VIEW_SECTION);
        saves::save_view(self.station(), &self.view, view);
    }

    /// Restores what [`Self::save_parts`] wrote into the game just made from a save (a
    /// part that does not read is logged and left as at a mission start).
    fn load_parts(&mut self, doc: &opensh_save::SaveDoc) {
        use crate::saves;
        if let Some(s) = doc.section(saves::MAP_SECTION)
            && let Err(e) = saves::load_map(&mut self.map, s)
        {
            tracing::warn!("map drawings of the save not restored: {e}");
        }
        if let Some(s) = doc.section(saves::LOG_SECTION) {
            match saves::load_log(&mut self.log, &mut self.radio, &mut self.captains_log, s) {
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
            && let Err(e) = saves::load_notepad(&mut self.attack.notepad, s)
        {
            tracing::warn!("notepad of the save not restored: {e}");
        }
        if let Some(s) = doc.section(saves::VIEW_SECTION) {
            if let Some(station) = saves::saved_station(s) {
                self.set_station(station);
            }
            let mut view = self.view;
            match saves::load_view(&mut view, s) {
                Ok(()) => self.view = view,
                Err(e) => tracing::warn!("view of the save not restored: {e}"),
            }
        }
        self.hud_dirty = true;
    }

    /// The station shown (from the open screen or the camera).
    fn station(&self) -> Station {
        if self.crew.open {
            Station::Crew
        } else if let Some(m) = self.map.screen {
            match m {
                MapScreen::Navigation => Station::NavigationMap,
                MapScreen::Attack => Station::AttackMap,
            }
        } else if let Some(p) = self.page {
            p
        } else {
            crate::game_hud::station_of_view(&self.view, self.external_station)
        }
    }

    /// Switches to a station: its camera, map or screen.
    fn set_station(&mut self, station: Station) {
        self.page = None;
        self.attack.weapons_screen = false;
        // Any other station leaves the boat's rooms (the 3D stations below say otherwise).
        self.want_interior = Some(None);
        self.crew.open = false;
        match station {
            Station::NavigationMap => self.map.open(MapScreen::Navigation),
            Station::AttackMap => self.map.open(MapScreen::Attack),
            Station::Crew => {
                let out = self.map.close();
                self.apply_map(out);
                self.crew.open = true;
            }
            Station::MissionOrders | Station::CaptainsLog | Station::RadioMessages => {
                let out = self.map.close();
                self.apply_map(out);
                self.page = Some(station);
            }
            s => {
                let out = self.map.close();
                self.apply_map(out);

                if let Some((mode, zoomed)) = crate::game_hud::station_view(s) {
                    if mode == ViewMode::Free {
                        self.enter_free_camera();
                    } else if mode.gun() {
                        self.view.enter_gun(mode, None);
                    } else {
                        self.view.mode = mode;
                        self.view.zoomed = zoomed;
                    }
                    self.external_station = s;
                }
                self.want_interior = Some(match s {
                    Station::CommandRoom => Some(crate::interior::Place::CommandRoom),
                    Station::RadioRoom => Some(crate::interior::Place::RadioRoom),
                    _ => None,
                });
            }
        }
        self.dragging = false;
        self.limit_compression_off_map();
        self.hud_dirty = true;
    }

    /// Shows or leaves the room asked for by the last station change (needs the
    /// renderer); a boat without the room keeps the outside view and says so once.
    fn apply_interior(&mut self, renderer: &mut Renderer, vfs: &Vfs, snap: &Snapshot) {
        let Some(want) = self.want_interior.take() else {
            return;
        };
        let Some(place) = want else {
            self.interiors.leave(renderer);
            return;
        };
        let class = snap
            .player
            .as_ref()
            .and_then(|p| snap.units.get(p.id.index()))
            .map(|u| u.class.clone())
            .unwrap_or_default();
        if let Err(e) = self.interiors.enter(renderer, vfs, &class, place) {
            tracing::warn!("interior: {e:#}");
            let station = if place == crate::interior::Place::RadioRoom {
                Station::RadioRoom
            } else {
                Station::CommandRoom
            };
            self.no_interior_notice(station);
        }
        self.hud_dirty = true;
    }

    /// Switches the camera to the free camera, starting at the current view.
    fn enter_free_camera(&mut self) {
        let poses = self.interp.poses();
        let player = self.player_id();
        self.view.enter_free(&poses, player);
    }

    /// Says in the log that the boat's room cannot be shown (once per mission and room):
    /// the command room and radio room then show the external camera around the boat.
    fn no_interior_notice(&mut self, s: Station) {
        let bit = if s == Station::CommandRoom { 1 } else { 2 };
        if self.interior_notice & bit != 0 {
            return;
        }
        self.interior_notice |= bit;
        if let Some(snap) = self.latest() {
            let room = if bit == 1 {
                "command room"
            } else {
                "radio room"
            };
            self.log.push(
                snap.tick,
                format!(
                    "No {room} interior for this boat: outside view of the boat (F12: free camera)"
                ),
            );
        }
    }

    /// Raises (`Some(true)`) or lowers the current station's periscope one step, or all
    /// the way with Ctrl; `None` (`GameOp::TogglePeriscope`) raises it fully when it is
    /// down, else lowers it.
    fn move_periscope(&mut self, up: Option<bool>) {
        let scope = crate::game_hud::station_scope(self.station());
        let step = match up {
            Some(up) => {
                let code = if up {
                    KeyCode::PageUp
                } else {
                    KeyCode::PageDown
                };
                if let Some(action) = periscope_key(code, self.ctrl, scope) {
                    self.order(action);
                }
                return;
            }
            None => {
                let ordered = self
                    .latest()
                    .and_then(|s| {
                        s.player
                            .as_ref()
                            .map(|p| p.periscopes[scope.index()].ordered)
                    })
                    .unwrap_or(0.0);
                if ordered >= opensh_sim::sensors::periscope::RAISED {
                    -1.0
                } else {
                    1.0
                }
            }
        };
        self.order(Action::Periscope { scope, step });
    }

    /// Stops the station's periscope where it is (Delete).
    fn stop_periscope(&mut self) {
        let scope = crate::game_hud::station_scope(self.station());
        if let Some(action) = periscope_key(KeyCode::Delete, self.ctrl, scope) {
            self.order(action);
        }
    }

    /// The original HUD's instruments for `snap`.
    fn hud_model(&self, snap: &Snapshot, now: f64) -> opensh_ui::hud::HudModel {
        let chronometer = self
            .chronometer_start
            .map_or(0.0, |t| (now - t).clamp(0.0, 3599.0) as f32);
        crate::game_hud::model(&HudContext {
            snapshot: snap,
            info: &self.info,
            station: self.station(),
            compression: self.compression,
            effective: self.effective,
            paused: self.paused,
            view: &self.view,
            fire: &self.fire,
            attack: &self.attack,
            log: &self.log,
            night: self.night,
            chronometer,
            orders: self.orders.as_ref(),
            book: self.ghud.as_ref().map_or(&[], |g| g.book.as_slice()),
            captains_log: &self.captains_log,
            radio: &self.radio,
            guns: &self.combat_view.stations,
        })
    }

    /// The crew page of the original HUD shows the crew model (else OpenSH's screen).
    fn crew_page_bound(&self, snap: &Snapshot) -> bool {
        self.ghud.is_some() && snap.player.as_ref().is_some_and(|p| p.crew.is_some())
    }

    /// The original manual page shows the open book page (else OpenSH's manual on top).
    fn book_page_bound(&self) -> bool {
        self.attack.book.current().is_some_and(|page| {
            self.ghud.as_ref().is_some_and(|g| {
                g.book
                    .iter()
                    .any(|b| b.class.eq_ignore_ascii_case(&page.class))
            })
        })
    }

    /// Carries out the 2D pages' commands (manual, notepad, captain's log, radio).
    fn apply_pages(&mut self, commands: Vec<opensh_ui::hud::PageCommand>) {
        use opensh_ui::hud::PageCommand as P;
        for c in commands {
            match c {
                P::RecognitionPage(d) => self.attack_action(AttackAction::BookTurn(d)),
                P::RecognitionSelect => self.attack_action(AttackAction::Identify),
                P::Stadimeter => self.attack_action(AttackAction::StadimeterStart),
                P::TorpedoCard(t) => self.attack_action(AttackAction::TorpedoCard(t)),
                P::ToggleAutoLoading => {
                    let on = self
                        .latest()
                        .and_then(|s| s.player.as_ref().map(|p| p.stores.auto_loading));
                    if let Some(on) = on {
                        self.order(Action::Weapons(
                            opensh_sim::weapons::WeaponsCommand::AutoLoading(!on),
                        ));
                    }
                }
                P::MoveTorpedo { from, to } => {
                    let command = self.latest().and_then(|s| {
                        s.player
                            .as_ref()
                            .map(|p| crate::game_hud::move_command(p, from, to))
                    });
                    if let Some(opensh_sim::Command::Weapons(c)) = command {
                        self.order(Action::Weapons(c));
                    }
                }
                P::MoveCrewman { member, to } => {
                    match crate::game_hud::compartment_named(self.log.messages(), &to) {
                        Some(to) => {
                            self.order(Action::Crew(opensh_sim::crew::CrewCommand::MoveMember {
                                member,
                                to,
                            }))
                        }
                        None => tracing::debug!("crew page: no compartment {to:?}"),
                    }
                }
                P::BuryDead => {
                    self.order(Action::Crew(opensh_sim::crew::CrewCommand::BuryDead));
                }
                P::ManStation(name) => {
                    if let Some(c) = crate::game_hud::compartment_named(self.log.messages(), &name)
                    {
                        self.order(Action::Crew(opensh_sim::crew::CrewCommand::Station(c)));
                    }
                }
                P::GunShell { flak, shell } => {
                    let station = gun_station(flak);
                    if let Some(&ammo) = crate::guns_ui::PAGE_SHELLS.get(usize::from(shell)) {
                        self.order(Action::Gun(crate::guns_ui::GunAction::Ammo(station, ammo)));
                    }
                }
                P::GunRange { flak, range } => self.order(Action::Gun(
                    crate::guns_ui::GunAction::Range(gun_station(flak), Some(f64::from(range))),
                )),
                P::LogEntry(text) => self.captains_log.push(text),
                P::SendStatusReport | P::SendContactReport => {
                    let Some(snap) = self.latest() else { continue };
                    let t = self.info.time_at(snap.tick.seconds());
                    let text = if c == P::SendStatusReport {
                        "Status report sent to headquarters.".to_string()
                    } else {
                        format!("Contact report sent: {} contacts.", snap.contacts.len())
                    };
                    self.radio.push(opensh_ui::hud::LogLine {
                        time: (t.hour, t.minute),
                        role: String::new(),
                        text: text.clone(),
                    });
                    self.log.push(snap.tick, text);
                    if c == P::SendContactReport
                        && let Some(b) = self.board.as_ref()
                    {
                        b.request(crate::campaign::career::PatrolRequest::ContactReport);
                    }
                }
            }
            self.hud_dirty = true;
        }
    }

    /// Carries out the HUD's commands.
    fn apply_hud(&mut self, commands: Vec<HudCommand>) {
        for c in commands {
            tracing::debug!("hud: {c:?}");
            for op in crate::game_hud::ops(&c) {
                match op {
                    HudOp::Order(Action::Attack(a)) => self.attack_action(a),
                    HudOp::Order(a) => self.order(a),
                    HudOp::Game(g) => self.game_op(g),
                }
            }
            self.hud_dirty = true;
        }
    }

    fn game_op(&mut self, op: GameOp) {
        match op {
            GameOp::Station(s) => self.pick_station(s),
            GameOp::Compression(d) => self.set_compression(d > 0),
            GameOp::TogglePause => {
                self.paused = !self.paused;
                self.sim.send(SimControl::Pause(self.paused));
            }
            GameOp::TogglePeriscope => self.move_periscope(None),
            GameOp::PeriscopeLever(dir) => {
                let scope = crate::game_hud::station_scope(self.station());
                self.order(match dir.signum() {
                    0 => Action::PeriscopeStop(scope),
                    d => Action::Periscope {
                        scope,
                        step: f64::from(d),
                    },
                });
            }
            GameOp::ReturnToCourse => {
                let out = self.map.resume_course();
                self.apply_map(out);
            }
            GameOp::DepthUnderKeel => {
                if let Some(snap) = self.latest()
                    && let Some(d) = snap.player.as_ref().and_then(|p| p.depth_under_keel)
                {
                    let r = crate::speech::Report::DepthUnderKeel(d.max(0.0).round() as u32);
                    self.log.report(snap.tick, r);
                    self.hud_dirty = true;
                }
            }
            GameOp::WeatherReport => {
                // The radio man sends the weather here to headquarters; the log shows what
                // went out (the data's weather summary, string 4128).
                if let Some(snap) = self.latest()
                    && let Some(w) = snap.weather.as_ref()
                {
                    let l = opensh_sim::weather::levels_of(&w.conditions);
                    let lv = |v: i64| v.clamp(0, 3) as u8;
                    let r = crate::speech::Report::WeatherSummary {
                        fog: lv(l.fog),
                        clouds: lv(l.clouds),
                        precip: lv(l.precip),
                        wind: l.wind_speed.max(0.0).round() as u32,
                        heading: l.wind_heading_deg.rem_euclid(360.0).round() as u32 % 360,
                    };
                    let t = self.info.time_at(snap.tick.seconds());
                    let text = "Weather report sent to headquarters.".to_string();
                    self.radio.push(opensh_ui::hud::LogLine {
                        time: (t.hour, t.minute),
                        role: String::new(),
                        text: text.clone(),
                    });
                    self.log.push(snap.tick, text);
                    self.log.report(snap.tick, r);
                    self.hud_dirty = true;
                }
            }
            GameOp::EngineerReport(ask) => {
                if let Some(snap) = self.latest() {
                    self.log.engineer_report(&snap, ask);
                    self.hud_dirty = true;
                }
            }
            GameOp::Request { request, order } => self.patrol_request(request, &order),
            GameOp::OfficerSolution => {
                let refused = self.latest().is_some_and(|s| {
                    s.player
                        .as_ref()
                        .is_some_and(|p| p.realism.no_weapon_officer_assist)
                });
                if refused {
                    if let Some(snap) = self.latest() {
                        self.log.push(
                            snap.tick,
                            "Weapons officer: no assistance at this realism setting.".into(),
                        );
                    }
                } else {
                    self.attack_action(AttackAction::Lock);
                    self.attack_action(AttackAction::Send);
                }
            }
            GameOp::MapTool(name) => match self.map.tool_named(&name) {
                Some(out) => self.apply_map(out),
                None => self.unavailable(&name),
            },
            GameOp::SpeedSetting(i) => {
                self.fire.speed = i;
                self.sync_tdc();
            }
            GameOp::Unavailable(name) => self.unavailable(&name),
        }
    }

    /// A request from the radio man's menu: posted on the career board where the data set
    /// offers it (`CareerSwitches`), else the menu entry is done as itself.
    fn patrol_request(&mut self, request: crate::campaign::career::PatrolRequest, order: &str) {
        use crate::campaign::career::PatrolRequest as R;
        if request == R::ContactReport {
            // The radio page's line, and the board's request on a career patrol.
            self.apply_pages(vec![opensh_ui::hud::PageCommand::SendContactReport]);
            return;
        }
        // Stock's "Report contacts" button (2905) is the radio man's contact report; the packs
        // relabel it "Abandon" and offer the abandon-ship request instead.
        if request == R::AbandonShip
            && order.eq_ignore_ascii_case("report contacts")
            && !self
                .board
                .as_ref()
                .is_some_and(|b| b.switches().abandon_ship)
        {
            self.apply_pages(vec![opensh_ui::hud::PageCommand::SendContactReport]);
            return;
        }
        let offered = self.board.as_ref().is_some_and(|b| {
            let s = b.switches();
            match request {
                R::NewGrid => s.grid_change,
                R::AbandonShip => s.abandon_ship,
                R::Surrender => s.surrender,
                R::EndAtPort => b.port().is_some(),
                R::ContactReport => true,
            }
        });
        match self.board.as_ref() {
            Some(b) if offered => b.request(request),
            _ => self.unavailable(order),
        }
        self.hud_dirty = true;
    }

    /// Logs an order or button OpenSH does not carry out yet.
    fn unavailable(&mut self, name: &str) {
        if let Some(snap) = self.latest() {
            self.log
                .push(snap.tick, format!("Not available in OpenSH yet: {name}"));
        }
    }

    /// One pointer input to the original HUD; true if it used it.
    fn hud_input(&mut self, input: opensh_ui::screens::Input) -> bool {
        let Some(h) = self.ghud.as_mut() else {
            return false;
        };
        let (used, commands, pages) = h.input(&input);
        let (attack, damage) = h.take_extra();
        let answers = h.hud.take_spotting_answers();
        if !commands.is_empty() {
            self.apply_hud(commands);
        }
        if !pages.is_empty() {
            self.apply_pages(pages);
        }
        for c in attack {
            self.send_command(opensh_sim::Command::Tdc(crate::game_hud::attack_command(c)));
            self.hud_dirty = true;
        }
        for c in damage {
            self.damage_command(c);
        }
        for a in answers {
            self.spotting_answer(a);
        }
        used
    }

    /// A new contact: open the contact dialog (time compression to ×1) or give the kind's
    /// default answer; or close the dialog whose contact was lost.
    fn spotting_reaction(&mut self, r: crate::spotting::Reaction) {
        use crate::spotting::Reaction;
        match r {
            Reaction::Act { unit, kind, choice } => self.spotting_choice(unit, kind, choice),
            Reaction::Close => {
                if let Some(h) = self.ghud.as_mut() {
                    h.hud.close_spotting(&h.ui);
                }
                self.hud_dirty = true;
            }
            Reaction::Ask { kind, .. } => {
                let Some(h) = self.ghud.as_mut().filter(|h| h.hud.spotting_bound()) else {
                    self.spotting.dismiss();
                    return;
                };
                h.hud.show_spotting(&h.ui, kind);
                self.dragging = false;
                // ×1, or the data set's dialog rule and the player's minimum.
                let now = self.latest().map_or(0.0, |s| s.tick.seconds());
                let rule = self.limits.dialog;
                let mut cap = self.spotting.dialog_cap(kind, now, rule);
                if let Some(m) = self.limits.active_minimum(self.compression) {
                    cap = cap.max(m);
                }
                if self.compression > cap {
                    self.compression = cap;
                    self.sim.send(SimControl::Compression(cap));
                }
                self.hud_dirty = true;
            }
        }
    }

    /// The player answered the contact dialog.
    fn spotting_answer(&mut self, a: opensh_ui::hud::SpottingAnswer) {
        if let Some(unit) = self.spotting.answer(&a) {
            self.spotting_choice(unit, a.kind, a.choice);
        }
    }

    /// Carries out a contact-dialog answer about `unit`.
    fn spotting_choice(
        &mut self,
        unit: opensh_sim::UnitId,
        kind: opensh_ui::hud::SpottedKind,
        c: opensh_ui::hud::SpottingChoice,
    ) {
        use opensh_ui::hud::SpottingChoice;
        match c {
            SpottingChoice::Engage => {
                for g in crate::spotting::engage_commands(kind, unit) {
                    self.send_command(opensh_sim::Command::Guns(g));
                }
            }
            SpottingChoice::Maintain => {}
            SpottingChoice::Dive => self.order(Action::PeriscopeDepth),
        }
        self.hud_dirty = true;
    }

    /// Sends one command for the player's boat.
    fn send_command(&mut self, command: opensh_sim::Command) {
        if let Some(id) = self.player_id() {
            self.sim
                .send(SimControl::Order(Order { unit: id, command }));
        }
    }

    /// A damage-page order: the damage-control team to a location (or automatic), unless
    /// it cannot be done (no team: string 504; outside the hull while submerged: 109).
    fn damage_command(&mut self, c: opensh_ui::hud::DamageCommand) {
        use opensh_sim::crew::{Compartment, CrewCommand};
        let opensh_ui::hud::DamageCommand::AssignTeam(id) = c;
        let Some(snap) = self.latest() else {
            return;
        };
        let Some(p) = snap.player.as_ref() else {
            return;
        };
        let target = id.and_then(|i| Compartment::from_id(i64::from(i)));
        if let Some((sid, fallback)) = crate::game_hud::repair_refusal(p, target) {
            let text = format!("CE: {}", self.log.messages().text(sid, fallback));
            self.log.push(snap.tick, text);
        } else {
            self.send_command(opensh_sim::Command::Crew(CrewCommand::Repair(target)));
        }
        self.hud_dirty = true;
    }

    /// Left click: a panel button, the stadimeter's reading, else start dragging the view.
    fn left_press(&mut self) {
        let Some(at) = self.last_cursor else {
            self.dragging = true;
            return;
        };
        if self.crew.open {
            if let Some(action) = crate::crew_ui::hit(&self.crew_buttons, at.x, at.y) {
                self.crew_action(action);
            }
            return;
        }
        if self.attack.stadimeter.is_some() {
            let alpha = self.attack.stadimeter;
            self.attack_action(AttackAction::Stadimeter(alpha));
            return;
        }
        match hit(&self.buttons, at.x, at.y) {
            Some(action) => {
                let action = if self.shift { action.coarse() } else { action };
                self.attack_action(action);
            }
            None => self.dragging = true,
        }
    }

    /// The stadimeter line follows the mouse.
    fn stadimeter_to(&mut self, y: f64) {
        let Some(optic) = self.view.optic() else {
            return;
        };
        let size = self.size;
        let g = OpticGeometry::new(size.width, size.height, optic, self.view.magnification());
        self.attack.stadimeter = Some(g.elevation_at(y).max(0.0));
        self.hud_dirty = true;
    }

    /// Sends a crew screen action's order.
    fn crew_action(&mut self, action: CrewAction) {
        if let Some(command) = self.crew.apply(action)
            && let Some(id) = self.player_id()
        {
            self.sim
                .send(SimControl::Order(Order { unit: id, command }));
        }
        self.hud_dirty = true;
    }

    /// Keys of the crew screen (F7 toggles it; while open it takes Up/Down, Enter, Delete
    /// and Esc); true if used.
    fn crew_key(&mut self, code: KeyCode) -> bool {
        if code == KeyCode::F7 {
            self.crew.open = !self.crew.open;
            if self.crew.open {
                let out = self.map.close();
                self.apply_map(out);
                self.limit_compression_off_map();
            }
            return true;
        }
        if !self.crew.open {
            return false;
        }
        let crew = self
            .latest()
            .and_then(|s| s.player.as_ref().and_then(|p| p.crew.clone()));
        match (code, crew) {
            (KeyCode::Escape, _) => self.crew.open = false,
            (KeyCode::ArrowUp, Some(c)) => self.crew.step(&c, -1),
            (KeyCode::ArrowDown, Some(c)) => self.crew.step(&c, 1),
            (KeyCode::Enter | KeyCode::NumpadEnter, _) => {
                if let Some(c) = self.crew.selected {
                    self.crew_action(CrewAction::Man(c));
                }
            }
            (KeyCode::Delete | KeyCode::KeyR, _) => {
                if let Some(c) = self.crew.selected {
                    self.crew_action(CrewAction::ToQuarters(c));
                }
            }
            // Views and maps close the screen; everything else stays with the boat.
            (
                KeyCode::F2 | KeyCode::F3 | KeyCode::F4 | KeyCode::F5 | KeyCode::F6 | KeyCode::F12,
                _,
            ) => {
                self.crew.open = false;
                return false;
            }
            _ => return false,
        }
        true
    }

    /// Simulation time of what is shown: the interpolator's display clock (`interp.rs`).
    fn shown_time(&self) -> f64 {
        self.interp.time()
    }

    /// Logs the average sea costs.
    fn report_sea(&self) {
        let s = &self.sea_stats;
        let avg = |d: Duration, n: u32| d.as_secs_f64() * 1e3 / f64::from(n.max(1));
        tracing::info!(
            "sea: {} grid sets, FFT {:.2} ms avg (worker thread); {} uploads, set_ocean {:.2} ms avg (render thread)",
            s.grids,
            avg(s.fft, s.grids),
            s.uploads,
            avg(s.upload, s.uploads)
        );
    }

    /// Takes the data set's time-compression limits (also for the simulation thread's
    /// attention checks).
    fn set_limits(&mut self, limits: crate::profile::CompressionLimits) {
        self.limits = limits;
        self.sim.send(SimControl::Limits(limits));
        if self.compression > limits.maximum {
            self.compression = limits.maximum.max(1);
            self.sim.send(SimControl::Compression(self.compression));
        }
    }

    fn set_compression(&mut self, up: bool) {
        let next = step_compression(self.compression, up);
        if next > self.limits.maximum {
            return;
        }
        if next > self.limits.render_3d && self.map.screen != Some(MapScreen::Navigation) {
            if let Some(snap) = self.latest() {
                self.log.push(
                    snap.tick,
                    format!(
                        "Time compression above x{} only on the navigation map (F5)",
                        self.limits.render_3d
                    ),
                );
            }
            return;
        }
        self.compression = next;
        self.sim.send(SimControl::Compression(self.compression));
    }

    /// The packs' minimum key (Shift+N): contacts no longer drop compression below the
    /// data set's minimum (×128) while it runs at it or above (`CompressionLimits::minimum`).
    fn toggle_minimum(&mut self) {
        let Some(m) = self.limits.minimum else {
            return;
        };
        let mut limits = self.limits;
        limits.minimum_on = !limits.minimum_on;
        self.set_limits(limits);
        if let Some(snap) = self.latest() {
            let state = if limits.minimum_on { "on" } else { "off" };
            self.log
                .push(snap.tick, format!("Time compression minimum x{m} {state}"));
        }
    }

    /// Leaving the navigation map drops a compression above the 3D limit (×32) to it.
    fn limit_compression_off_map(&mut self) {
        let cap = self.limits.render_3d.max(1);
        if self.map.screen != Some(MapScreen::Navigation) && self.compression > cap {
            self.compression = cap;
            self.sim.send(SimControl::Compression(self.compression));
        }
    }

    /// Sends a map action's orders for the player's boat and logs its reports.
    fn apply_map(&mut self, out: MapOutput) {
        if out == MapOutput::default() {
            return;
        }
        let Some(snap) = self.latest() else {
            return;
        };
        if let Some(player) = snap.player.as_ref() {
            for command in out.commands {
                self.sim.send(SimControl::Order(Order {
                    unit: player.id,
                    command,
                }));
            }
        }
        for text in out.reports {
            self.log.push(snap.tick, text);
        }
        self.hud_dirty = true;
    }

    fn key(&mut self, event: KeyEvent, sound: Option<&mut GameAudio>) -> GameSignal {
        let PhysicalKey::Code(code) = event.physical_key else {
            return GameSignal::None;
        };
        if matches!(code, KeyCode::ShiftLeft | KeyCode::ShiftRight) {
            self.shift = event.state == ElementState::Pressed;
        }
        if event.state == ElementState::Pressed {
            self.held.insert(code);
        } else {
            self.held.remove(&code);
        }
        if event.state != ElementState::Pressed || event.repeat {
            return GameSignal::None;
        }
        // Screenshot (ours; the data has no command for it and binds Print Screen nowhere).
        if code == KeyCode::PrintScreen {
            self.screenshot = true;
            return GameSignal::None;
        }
        // The data set's own keys: the key becomes the chord the handler below knows.
        let (code, shift, ctrl) = match self.keymap.resolve(code, self.shift, self.ctrl) {
            crate::keymap::Resolved::Key(c) => (c.code, c.shift, c.ctrl),
            crate::keymap::Resolved::Orders(list) => {
                for a in list {
                    self.order(a);
                }
                return GameSignal::None;
            }
            crate::keymap::Resolved::Drop => return GameSignal::None,
        };
        let saved = (self.shift, self.ctrl);
        (self.shift, self.ctrl) = (shift, ctrl);
        let signal = self.key_pressed(code, sound);
        (self.shift, self.ctrl) = saved;
        signal
    }

    /// A key press after the key table: `code` with the modifiers in `self.shift`/`self.ctrl`.
    fn key_pressed(&mut self, code: KeyCode, sound: Option<&mut GameAudio>) -> GameSignal {
        self.hud_dirty = true;
        // The contact dialog is modal: no key works until a line is clicked (observed).
        if self
            .ghud
            .as_ref()
            .is_some_and(|h| h.hud.spotting().is_some())
        {
            return GameSignal::None;
        }
        if code == KeyCode::F12 && self.shift {
            self.markers = !self.markers;
            return GameSignal::None;
        }
        // Quick save and load (ours; Shift+F5 and Shift+F9 are free in the command tables
        // of all three data sets).
        if self.shift && !self.ctrl && code == KeyCode::F5 {
            return GameSignal::QuickSave;
        }
        if self.shift && !self.ctrl && code == KeyCode::F9 {
            return GameSignal::QuickLoad;
        }
        // Shift+F2: the command room's second spot at the periscope column.
        if self.ghud.is_some() && !self.ctrl && self.shift && code == KeyCode::F2 {
            self.set_station(Station::CommandRoom);
            self.want_interior = Some(Some(crate::interior::Place::CommandAft));
            return GameSignal::None;
        }
        if self.ghud.is_some()
            && !self.ctrl
            && let Some(s) = crate::game_hud::station_key(code)
        {
            // F11 again: the next flak gun (the original's "cycle flak cameras").
            if s == Station::FlakGun && self.station() == Station::FlakGun {
                let next = self.view.flak_index + 1;
                self.view.enter_gun(ViewMode::Flak, Some(next));
                return GameSignal::None;
            }
            // The bridge and the guns cannot be manned submerged: the view stays (observed).
            self.pick_station(s);
            return GameSignal::None;
        }
        if self.crew_key(code) {
            return GameSignal::None;
        }
        // The ship camera takes Home and End (away / closer) and ignores the keys the
        // original does nothing with there (the owner, 2026-12-13).
        if self.view.mode == ViewMode::Ship
            && !self.map.is_open()
            && !self.shift
            && matches!(
                code,
                KeyCode::Home
                    | KeyCode::End
                    | KeyCode::PageUp
                    | KeyCode::PageDown
                    | KeyCode::Insert
                    | KeyCode::Delete
            )
        {
            return GameSignal::None;
        }
        // The free camera takes its movement keys (moved every frame while held).
        if self.view.mode == ViewMode::Free
            && !self.map.is_open()
            && crate::game_hud::is_free_camera_key(code)
        {
            return GameSignal::None;
        }
        if let Some(out) = self.map.key(code, self.ctrl, self.shift) {
            self.apply_map(out);
            self.limit_compression_off_map();
            return GameSignal::None;
        }
        if self.ctrl {
            // The data's `Deploy_decoys` (Ctrl+J), on every view.
            if code == KeyCode::KeyJ {
                self.order(Action::LaunchDecoy);
            }
            // The data's `Radar_toggle_range` (no set binds a key; ours).
            if code == KeyCode::KeyR
                && let Some(scale) = self.radar_page
            {
                self.radar_page = Some(crate::radar_page::next_scale(scale));
                self.hud_dirty = true;
            }
            // Ctrl+key belongs to the maps; never fall through to the plain-key orders.
            return GameSignal::None;
        }
        if self.map.is_open()
            && matches!(code, KeyCode::F2 | KeyCode::F3 | KeyCode::F4 | KeyCode::F12)
        {
            let out = self.map.close();
            self.apply_map(out);
            self.limit_compression_off_map();
        }
        if !self.map.is_open() && self.attack_key(code) {
            return GameSignal::None;
        }
        let holding = |s: Station| {
            let gs = match s {
                Station::DeckGun => opensh_sim::guns::GunStation::Deck,
                _ => opensh_sim::guns::GunStation::Flak,
            };
            self.combat_view
                .stations
                .iter()
                .find(|v| v.station == gs)
                .is_none_or(|v| v.mode == opensh_sim::guns::FireMode::Hold)
        };
        let station = self.station();
        let guns = gun_keys(station, code, self.shift, holding(station));
        if !guns.is_empty() {
            for g in guns {
                self.order(Action::Gun(g));
            }
            return GameSignal::None;
        }
        if !self.shift
            && let Some(seat) = flak_seat_key(code)
            && let Some(i) = self.view.stations.flak_index(seat)
        {
            if self.station_available(Station::FlakGun) {
                self.set_station(Station::FlakGun);
                self.view.enter_gun(ViewMode::Flak, Some(i));
            }
            return GameSignal::None;
        }
        if let Some(action) = key_action(code, self.shift) {
            self.order(action);
            return GameSignal::None;
        }
        match code {
            KeyCode::F1 => self.help = !self.help,
            KeyCode::KeyZ => self.order(Action::SilentRunning(None)),
            KeyCode::KeyH if self.shift => self.order(Action::SonarPing),
            // Radar on/off: the data binds no key (`Radar_toggle_on_off`); ours.
            KeyCode::KeyR if self.shift => self.order(Action::Radar(None)),
            // The data's `Radar_view` / `Toggle_radar_view`: the radar page.
            KeyCode::KeyR => {
                self.radar_page = self.radar_page.is_none().then_some(0);
                self.hud_dirty = true;
            }
            KeyCode::Escape => {
                if self.help {
                    self.help = false;
                } else if self.radar_page.take().is_some() {
                    self.hud_dirty = true;
                } else if self.attack.weapons_screen {
                    self.attack.weapons_screen = false;
                } else if self.page.is_some() {
                    self.page = None;
                } else {
                    return GameSignal::Menu;
                }
            }
            KeyCode::F2 => self.view.mode = ViewMode::External,
            // Closes the event camera (`notes/manual/controls.md`).
            KeyCode::Slash => self.event_cam.close(),
            KeyCode::F12 => self.enter_free_camera(),
            KeyCode::F3 => self.view.mode = ViewMode::Periscope,
            KeyCode::F4 => self.view.mode = ViewMode::Bridge,
            KeyCode::Tab if self.view.mode.gun() => self.view.cycle_gun_zoom(),
            KeyCode::Tab => self.view.zoomed = !self.view.zoomed,
            // F12 then `,`: the ship camera, fixed on the boat (the owner, 2026-12-13).
            KeyCode::Comma if self.view.mode == ViewMode::Free => self.view.enter_ship(),
            KeyCode::Comma | KeyCode::Period => {
                if let Some(snap) = self.latest() {
                    // Own boat and ships; torpedoes are not picked (observed: `>` cycles
                    // the boat and the ships only; the event camera follows torpedoes).
                    let ids: Vec<_> = snap
                        .units
                        .iter()
                        .filter(|u| !u.removed && u.kind != UnitKind::Torpedo)
                        .map(|u| u.id)
                        .collect();
                    let current = self.view.focus.or(self.player_id());
                    self.view.focus = cycle(&ids, current, code == KeyCode::Period);
                    self.view.mode = ViewMode::External;
                }
            }
            KeyCode::KeyY => {
                let sterns: Vec<bool> = self
                    .latest()
                    .and_then(|s| {
                        s.player
                            .as_ref()
                            .map(|p| p.tubes.iter().map(|t| t.stern).collect())
                    })
                    .unwrap_or_default();
                // Y: every tube; Shift+Y: bow tubes; Ctrl+Y: stern tubes.
                let only = if self.ctrl {
                    Some(true)
                } else if self.shift {
                    Some(false)
                } else {
                    None
                };
                self.fire.cycle_tube(&sterns, only);
                self.sync_tdc();
            }
            KeyCode::KeyQ => self.attack_action(AttackAction::TubeDoor(true)),
            KeyCode::KeyW => self.attack_action(AttackAction::TubeDoor(false)),
            KeyCode::KeyI => self.attack_action(AttackAction::WeaponsScreen(None)),
            KeyCode::Home => {
                self.fire.change_depth(1.0);
                self.sync_tdc();
            }
            KeyCode::End => {
                self.fire.change_depth(-1.0);
                self.sync_tdc();
            }
            KeyCode::Insert => {
                self.fire.next_speed(SPEED_SETTINGS);
                self.sync_tdc();
            }
            KeyCode::KeyN if self.shift && self.limits.minimum.is_some() => self.toggle_minimum(),
            KeyCode::NumpadAdd | KeyCode::Equal => self.set_compression(true),
            KeyCode::NumpadSubtract | KeyCode::Minus => self.set_compression(false),
            KeyCode::Backspace | KeyCode::Pause => {
                self.paused = !self.paused;
                self.sim.send(SimControl::Pause(self.paused));
            }
            KeyCode::Backslash | KeyCode::NumpadMultiply => self.sound_key(None, sound),
            KeyCode::PageUp if self.shift => self.sound_key(Some(VOLUME_STEP), sound),
            KeyCode::PageDown if self.shift => self.sound_key(Some(-VOLUME_STEP), sound),
            KeyCode::KeyX => self.order(Action::Snorkel(None)),
            KeyCode::PageUp => self.move_periscope(Some(true)),
            KeyCode::PageDown => self.move_periscope(Some(false)),
            KeyCode::Delete => self.stop_periscope(),
            _ => self.hud_dirty = false,
        }
        GameSignal::None
    }

    /// The sound keys: mute toggle (`None`) or a master volume step; the result goes to the
    /// message log.
    fn sound_key(&mut self, step: Option<f32>, sound: Option<&mut GameAudio>) {
        let Some(sound) = sound else {
            return;
        };
        let text = match step {
            None if sound.toggle_mute() => "Sound off".to_string(),
            None => "Sound on".to_string(),
            Some(d) => format!("Volume {:.0} %", sound.step_volume(d) * 100.0),
        };
        if let Some(snap) = self.latest() {
            self.log.push(snap.tick, text);
        }
    }

    /// Takes everything the simulation published.
    fn drain(&mut self, mut sound: Option<&mut GameAudio>) {
        let now = Instant::now();
        let mut spotted = Vec::new();
        for p in self.sim.drain() {
            let gate = crate::spotting::GunGate::of(&p.snapshot, &p.combat);
            spotted.extend(self.spotting.on_events(&p.events, &p.snapshot, gate));
            self.log.observe(&p.snapshot);
            self.effects.on_events(&p.events);
            self.effects.observe(&p.snapshot);
            self.ships.on_events(&p.events);
            self.ships.observe(&p.snapshot);
            self.event_cam.on_events(&p.events, &p.snapshot);
            self.crews.on_events(&p.events, &p.snapshot);
            self.combat.observe(&p.combat, p.snapshot.tick.seconds());
            self.combat.on_events(&p.events, &p.snapshot);
            self.combat_view = p.combat.clone();
            if p.mission.is_some() {
                self.mission = p.mission.clone();
            }
            self.mission_radio(&p.events);
            if !p.events.is_empty() {
                self.log.extend(&p.events, Some(&p.snapshot));
                self.hud_dirty = true;
                let player = p.snapshot.player.as_ref().map(|q| q.id);
                if p.events.iter().any(|e| {
                    matches!(e.kind, opensh_sim::SimEventKind::TorpedoFired { shooter, .. } if Some(shooter) == player)
                }) {
                    self.chronometer_start = Some(p.snapshot.tick.seconds());
                }
            }
            if let Some(sound) = sound.as_deref_mut() {
                sound.observe_guns(&p.combat);
                sound.on_events(&p.events, &p.snapshot);
                sound.speak(&self.log.take_spoken(), &p.snapshot);
            }
            // The picture, the sea and the ambience follow the simulation's weather.
            if let Some(w) = &p.snapshot.weather {
                if let Some(sea) = w.sea {
                    self.sea_state = sea;
                }
                self.sky.set_weather(crate::sky::view_weather(w));
                if let Some(sound) = sound.as_deref_mut() {
                    let (wind, precip) = crate::sky::sound_weather(w);
                    sound.set_weather(wind, precip);
                }
            }
            self.compression = p.compression;
            self.effective = p.effective;
            self.paused = p.paused;
            let rate = if p.paused { 0.0 } else { p.effective };
            self.interp.push(p.snapshot, now, rate);
        }
        for r in spotted {
            self.spotting_reaction(r);
        }
        self.leave_flooded_station();
        if let Some(b) = self.board.as_mut() {
            let s = b.sync(&mut self.orders, &mut self.radio);
            self.hud_dirty |= s.changed;
            if let Some(snap) = self.interp.latest() {
                let tick = snap.tick;
                for text in s.new_radio {
                    self.log.push(tick, format!("Radio: {text}"));
                }
            }
            if s.ended.is_some() {
                self.patrol_end = s.ended;
            }
        }
    }

    /// Mission messages also go to the radio messages page (`F10`/`radio-messages`) with
    /// the radio man's code.
    fn mission_radio(&mut self, events: &[opensh_sim::SimEvent]) {
        for e in events {
            if let opensh_sim::SimEventKind::MissionMessage { text, .. } = &e.kind {
                let t = self.info.time_at(e.tick.seconds());
                self.radio.push(opensh_ui::hud::LogLine {
                    time: (t.hour, t.minute),
                    role: "RA".to_string(),
                    text: text.trim().to_string(),
                });
                self.hud_dirty = true;
            }
        }
    }

    /// The debriefing page's model as the mission stands (`None` without a script).
    fn mission_summary(&self) -> Option<opensh_ui::screens::debrief::DebriefModel> {
        self.mission.as_deref().map(crate::menu::debrief_model)
    }

    /// The debriefing to open now: the boat was lost [`LOST_DEBRIEF_DELAY`] ago (once).
    fn lost_debrief(&mut self) -> Option<opensh_ui::screens::debrief::DebriefModel> {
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
        Some(crate::menu::debrief_model(d))
    }

    /// Lays the guns (the one looked from follows the view) and moves the gun cameras with
    /// them (`world::guns`).
    fn lay_guns(
        &mut self,
        snap: &opensh_sim::Snapshot,
        poses: &[crate::interp::UnitPose],
        time: f64,
        wall: Option<f32>,
    ) {
        let player = snap.player.as_ref().map(|p| p.id);
        let sim = self.gun_time.map(|t0| (time - t0).max(0.0));
        self.gun_time = Some(time);
        self.gun_aims.update(
            &self.world,
            &crate::world::guns::AimInput {
                units: &snap.units,
                poses,
                targets: &self.combat_view.mount_targets,
                player: crate::world::guns::PlayerAim::of(&self.view, player),
                sim_seconds: Some(sim.unwrap_or(0.0)),
                wall_seconds: Some(f64::from(wall.unwrap_or(0.0))),
            },
        );
        if let Some(boat) = player.and_then(|p| snap.units.get(p.index())) {
            self.view.stations = self.world.posed_station_eyes(boat, &self.gun_aims);
        }
    }

    /// The event camera of this frame: whether it may show (option and realism), its
    /// camera as the renderer's secondary view, and its window and icons on the HUD.
    fn update_event_cam(
        &mut self,
        renderer: &mut Renderer,
        poses: &[crate::interp::UnitPose],
        frame: &crate::view::ViewFrame,
        time: f64,
    ) {
        let (w, h) = (self.size.width.max(1), self.size.height.max(1));
        let barred = self
            .latest()
            .and_then(|s| s.player.as_ref().map(|p| p.realism.no_event_camera))
            .unwrap_or(false);
        self.event_cam.set_enabled(self.event_cam_option && !barred);
        self.event_cam_view = None;
        let Some(g) = self.ghud.as_mut() else {
            // The text HUD has no window for it.
            let _ = renderer.set_secondary_view(None);
            return;
        };
        let sea = self.sea.latest();
        let height = |x: f64, z: f64| sea.map_or(0.0, |s| s.height(glam::DVec2::new(x, z)));
        let camera = self.event_cam.camera(time, poses, frame.origin, &height);
        let window = camera.and_then(|camera| {
            let layout = g.event_cam_window(w, h)?;
            let (pw, ph) = layout.picture_size();
            let view = opensh_render::SecondaryView {
                camera,
                width: pw,
                height: ph,
                world: None,
            };
            match renderer.set_secondary_view(Some(view.clone())) {
                Ok(Some(picture)) => {
                    self.event_cam_view = Some(view);
                    Some((layout, picture, (pw, ph)))
                }
                Ok(None) => None,
                Err(e) => {
                    tracing::warn!("event camera: {e}");
                    None
                }
            }
        });
        if window.is_none() {
            let _ = renderer.set_secondary_view(None);
        }
        let icons = g.event_cam_icons(&self.event_cam.icon_kinds(), h);
        g.set_event_cam(Some(crate::game_hud::EventCamHud { window, icons }));
    }

    /// Draws a frame of the game into `surface` (`None`: offscreen, for tests).
    fn redraw(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        surface: Option<&mut WindowSurface>,
        mut sound: Option<&mut GameAudio>,
    ) -> Result<()> {
        let perf = crate::perf::scope(crate::perf::Stage::Sim);
        self.drain(sound.as_deref_mut());
        self.run_script();
        drop(perf);
        if self.memory.tick(|| renderer.gpu_memory()) {
            crate::memory::log_gpu_allocations(renderer.gpu_allocations());
        }
        let now = Instant::now();
        let dt = self.last_frame.map(|t| (now - t).as_secs_f32().min(0.25));
        self.last_frame = Some(now);
        if self.view.mode == ViewMode::Free && !self.map.is_open() {
            let m = crate::game_hud::free_camera_move(&self.held, self.shift, self.ctrl);
            // Every frame: an idle frame resets the held-key ramps.
            self.view.fly(m, f64::from(dt.unwrap_or(0.0)).max(1e-6));
        }
        if self.view.mode == ViewMode::Ship && !self.map.is_open() {
            let m = crate::game_hud::free_camera_move(&self.held, self.shift, self.ctrl);
            self.view.ship_move(m.rise, f64::from(dt.unwrap_or(0.0)));
        }
        let Some(snap) = self.latest() else {
            return Ok(());
        };
        self.apply_interior(renderer, vfs, &snap);
        if let Some(p) = &snap.player {
            self.view.periscope_height = crate::session::periscope_camera_height(p, self.view.mode);
            // The optic looks from its scope's drawn head (`World::mast_head`).
            let scope = crate::session::periscope_scope(self.view.mode);
            self.view.periscope_eye = snap
                .units
                .get(p.id.index())
                .and_then(|u| self.world.mast_head(u, scope))
                .map(|h| h.as_dvec3());
        }
        // The display clock: smooth simulation time for poses, sea and effects.
        self.interp.advance(now);
        let mut poses = self.interp.poses();
        // Torpedoes leaving their tubes are drawn coming out of the mouth (`launch`).
        let launches = self.effects.launches();
        let at = self.shown_time();
        crate::launch::adjust_poses(launches, at, &snap.units, &mut poses, &self.world);
        // What the crew reacts to this frame, outside and in the room (`world::crew::cues`).
        let crew_cues = self.crews.frame_cues(
            vfs,
            f64::from(dt.unwrap_or(0.0)),
            &snap,
            sound.as_deref().map(GameAudio::speech_player),
        );
        self.interiors.set_crew_cues(crew_cues);
        // The crowd lines the crew's graphs said last frame (`PlayPhrase`: the cheer).
        let mut phrases = self.crews.take_phrases();
        phrases.extend(self.interiors.take_crew_phrases());
        if !phrases.is_empty()
            && let Some(s) = sound.as_deref_mut()
        {
            s.say_crowd(&phrases);
        }
        // The sea at the shown time: the worker's grids asked ahead, blended (`sea.rs`).
        if self
            .sea
            .present(self.sea_state, self.shown_time(), self.interp.rate())
            && let Some(g) = self.sea.latest()
        {
            self.sea_stats.grids += 1;
            self.sea_stats.fft += g.cost;
        }
        self.map.set_attack_plot(self.combat_view.attack.clone());
        // The navigator follows the plotted course whether or not a map is shown.
        let out = self.map.update(&snap);
        self.apply_map(out);
        self.follow_lock(&snap, &poses);
        let player = snap.player.as_ref().map(|p| p.id);
        let size = self.size;
        let time = self.shown_time();
        let (w, h) = (size.width.max(1), size.height.max(1));
        // The original HUD first: its optic opening sets the camera's field and aim.
        let hud_frame = if self.ghud.is_some() {
            let model = self.hud_model(&snap, time);
            let eyepiece =
                crate::eyepiece::EyepieceInput::of(self.station(), snap.player.as_ref(), time);
            self.ghud.as_mut().map(|g| {
                g.eyepiece.observe(eyepiece);
                g.tick(dt.unwrap_or(0.0));
                let _perf = crate::perf::scope(crate::perf::Stage::HudBuild);
                let list =
                    crate::memory::with_tag(crate::memory::Tag::HUD, || g.frame(&model, w, h));
                (list, g.view_area(), g.map_view())
            })
        } else {
            None
        };
        // The original map page brings its own tool buttons (their clicks come as
        // `MapTool` commands): the chart then drops OpenSH's strip, panel and scale bar.
        self.map
            .set_page(hud_frame.as_ref().and_then(|f| f.2.as_ref()));
        let optic_area = hud_frame
            .as_ref()
            .and_then(|f| f.1)
            .filter(|_| self.view.optic().is_some() && self.station_is_optic());
        self.view.optic_radius = match &optic_area {
            Some(a) => crate::game_hud::optic_radius_of(a, h),
            None => crate::periscope::optic_radius(size.width, size.height),
        };
        self.lay_guns(&snap, &poses, time, dt);
        let mut frame = self.view.frame(&poses, player);
        if let Some(a) = &optic_area
            && frame.mode.first_person()
        {
            crate::game_hud::aim_camera(&mut frame.camera, a.rect, w, h);
        }
        if let Some(sound) = sound {
            let _perf = crate::perf::scope(crate::perf::Stage::Audio);
            // Station screens put the listener inside the hull.
            let station = self.map.is_open() || self.crew.open || self.attack.book.open;
            let audio = AudioFrame {
                snapshot: &snap,
                poses: &poses,
                ears: Ears::at(&frame, station),
                compression: self.compression,
                paused: self.paused,
                time,
            };
            crate::memory::with_tag(crate::memory::Tag::SOUND, || {
                sound.update(&audio, dt.unwrap_or(0.0))
            });
        }
        // Models of units that appeared since (e.g. a new class) load on first sight.
        let world_perf = crate::perf::scope(crate::perf::Stage::World);
        let models_tag = crate::memory::scope(crate::memory::Tag::MODELS);
        self.world.set_focus(Some(frame.origin));
        self.world.prepare(renderer, vfs, &snap.units);
        self.world.release_far(renderer, &snap.units);
        drop(models_tag);
        if let Some(t0) = self.propeller_time {
            self.propellers.advance(&snap.units, time - t0);
        }
        self.propeller_time = Some(time);
        // Charges and stores with their models (bombs without one stay combat streaks).
        let weapons = crate::world::weapon_poses(&snap.depth_charges, &self.combat_view.stores);
        crate::memory::with_tag(crate::memory::Tag::MODELS, || {
            self.world.prepare_weapons(renderer, vfs, &weapons)
        });
        let wind = self.sea_state.wind.direction * self.sea_state.wind.speed;
        let wind3 = glam::Vec3::new(wind.x as f32, 0.0, wind.y as f32);
        let world = &self.world;
        let sink_model = |u: &opensh_sim::snapshot::UnitView| world.sink_model(u);
        let ships = self.ships.build(&crate::sinking::ShipsInput {
            time,
            units: &snap.units,
            poses: &poses,
            origin: frame.origin,
            wind: wind3,
            model: &sink_model,
        });
        let debris = ships.debris(self.world.debris_kinds());
        ships.with_frame(|f| renderer.set_ships(Some(f)));
        let screws = self.world.screws(
            &snap.units,
            &poses,
            frame.origin,
            &self.propellers,
            Some(&ships),
        );
        renderer.set_screws((!screws.is_empty()).then_some(&opensh_render::ScrewsFrame {
            time,
            screws: &screws,
        }));
        let launches = self.effects.launches();
        let launches =
            crate::launch::visuals(launches, time, &snap.units, &poses, frame.origin, world);
        renderer.set_launches(Some(&opensh_render::LaunchFrame {
            launches: &launches,
        }));
        let props = self.world.prop_discs(&snap.units, &poses, frame.origin);
        let combat = self.combat.build(&crate::combat::CombatInput {
            time,
            units: &snap.units,
            poses: &poses,
            origin: frame.origin,
            sea: self.sea.latest(),
            wind,
            view: &self.combat_view,
            props: &props,
            charges: &snap.depth_charges,
            modelled: &|name| world.weapon_modelled(name),
        });
        combat.with_frame(|f| renderer.set_combat(Some(f)));
        self.world.draw_list(
            &snap.units,
            &poses,
            &frame,
            self.sea.latest(),
            &DrawOptions {
                markers: self.markers,
                propellers: &self.propellers,
                weapons: &weapons,
                ships: Some(&ships),
                debris: &debris,
                guns: Some(&self.gun_aims),
            },
            &mut self.instances,
        );
        // Mines, nets and survivors (`hazards`).
        crate::memory::with_tag(crate::memory::Tag::MODELS, || {
            self.world.prepare_hazards(renderer, vfs, &snap.hazards)
        });
        self.world.draw_hazards(
            &snap.hazards,
            &frame,
            self.sea.latest(),
            &mut self.instances,
        );
        // The land defences (`land::SiteModels`).
        crate::memory::with_tag(crate::memory::Tag::MODELS, || {
            self.world.prepare_land_sites(renderer, vfs, &snap.land)
        });
        self.world
            .draw_land_sites(&snap.land, &frame, &mut self.instances);
        // The player's bridge watch and gun crews (`world::crew`).
        self.crews.draw_player(
            renderer,
            vfs,
            &self.world,
            &snap,
            &poses,
            &self.gun_aims,
            &frame,
            f64::from(dt.unwrap_or(0.0)),
            &mut self.instances,
        );
        if let Some(land) = self.land.as_mut() {
            let _tag = crate::memory::scope(crate::memory::Tag::LAND);
            let _perf = crate::perf::scope(crate::perf::Stage::Land);
            if let Err(e) = land.update(renderer, &frame, UploadCap::FRAME) {
                tracing::warn!("land: {e:#}");
            }
            land.draw(frame.origin, &mut self.instances);
        }
        // The event camera also sees the own boat hidden in a first-person view.
        let mut hidden_world = None;
        if frame.hidden.is_some() && self.event_cam.is_open() {
            let all = crate::view::ViewFrame {
                hidden: None,
                ..frame
            };
            let mut world = Vec::new();
            self.world.draw_list(
                &snap.units,
                &poses,
                &all,
                self.sea.latest(),
                &DrawOptions {
                    markers: self.markers,
                    propellers: &self.propellers,
                    weapons: &weapons,
                    ships: Some(&ships),
                    debris: &debris,
                    guns: Some(&self.gun_aims),
                },
                &mut world,
            );
            if let Some(land) = self.land.as_ref() {
                land.draw(frame.origin, &mut world);
            }
            hidden_world = Some(world);
        }
        let world = &self.world;
        let shape = |u: &opensh_sim::snapshot::UnitView| world.shape(u);
        drop(world_perf);
        let effects_perf = crate::perf::scope(crate::perf::Stage::Effects);
        let effects_tag = crate::memory::scope(crate::memory::Tag::EFFECTS);
        let effects = self.effects.build(&EffectsInput {
            time,
            units: &snap.units,
            poses: &poses,
            origin: frame.origin,
            sea: self.sea.latest(),
            wind,
            periscope: snap
                .player
                .as_ref()
                .map(|p| (p.id, self.view.periscope_height)),
            periscope_head: self.view.periscope_eye,
            shape: &shape,
        });
        drop(effects_tag);
        drop(effects_perf);
        effects.with_frame(|f| renderer.set_effects(Some(f)));
        renderer.set_hull_water(Some(&opensh_render::HullWaterFrame {
            hulls: &effects.hulls,
        }));
        if let Some(g) = self.sea.latest() {
            let _perf = crate::perf::scope(crate::perf::Stage::Sea);
            match self.sea_upload.apply(renderer, g, frame.origin) {
                Ok(d) if !d.is_zero() => {
                    self.sea_stats.uploads += 1;
                    self.sea_stats.upload += d;
                }
                Ok(_) => {}
                Err(e) => tracing::warn!("sea upload: {e:#}"),
            }
        }
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }
        self.update_event_cam(renderer, &poses, &frame, time);
        if let Some((list, _, _)) = hud_frame {
            let _tag = crate::memory::scope(crate::memory::Tag::HUD);
            let _perf = crate::perf::scope(crate::perf::Stage::HudUpload);
            self.present_hud(renderer, vfs, &snap, &list, optic_area, now)?;
        } else if self.hud_dirty || self.hud_drawn.is_none_or(|t| now - t >= HUD_INTERVAL) {
            let hud = HudInput {
                snapshot: Some(&snap),
                info: &self.info,
                compression: self.compression,
                effective: self.effective,
                paused: self.paused,
                fire: &self.fire,
                view: &self.view,
                view_bearing: frame.bearing,
                log: &self.log,
            };
            let mut chart_loading = false;
            let image = if self.map.is_open() {
                // The map covers the 3D view; the HUD (without the optics' reticle) on top.
                let mut view = self.view;
                view.mode = ViewMode::External;
                let (hud_w, hud_h) = crate::map::hud_size(size.width, size.height);
                let hud_image =
                    hud::draw(&HudInput { view: &view, ..hud }, self.help, hud_w, hud_h);
                let map_tag = crate::memory::scope(crate::memory::Tag::MAP);
                let map_perf = crate::perf::scope(crate::perf::Stage::Map);
                let drawn = self.map.draw(
                    &snap,
                    &self.info,
                    size.width,
                    size.height,
                    Some(MAP_LOAD_BUDGET),
                );
                drop(map_tag);
                drop(map_perf);
                match drawn {
                    Some((map, complete)) => {
                        chart_loading = !complete;
                        crate::map::compose(map, &hud_image)
                    }
                    None => hud_image,
                }
            } else {
                self.attack.book.prepare(vfs);
                let drawn = hud::draw_with(
                    &hud,
                    Some(&self.attack),
                    Some(&self.crew),
                    self.help,
                    size.width,
                    size.height,
                );
                self.buttons = drawn.buttons;
                self.crew_buttons = drawn.crew_buttons;
                drawn.image
            };
            renderer.set_overlay(Some(&image));
            self.hud_drawn = Some(now);
            // Chart cells still loading: draw again on the next frame.
            self.hud_dirty = chart_loading;
        }
        let blur = self.latest().map_or(0.0, |s| {
            crate::periscope::scene_blur(&self.view, &s, size.height as f32)
        });
        renderer.set_scene_blur(blur);
        let mut lighting = self.sky.apply(renderer, time, frame.origin);
        crate::combat::light_by_flares(&mut lighting, &self.combat_view, frame.origin);
        self.night = self.sky.sun().sun_elevation_deg() < crate::game_hud::NIGHT_SUN_ELEVATION;
        // Indoors: the room's camera, light and instances instead of the world's.
        let boat = snap
            .player
            .as_ref()
            .and_then(|p| snap.units.get(p.id.index()).filter(|u| u.id == p.id));
        let indoor = snap.player.as_ref().map(|p| {
            let t = self.info.time_at(time);
            let hours = f64::from(t.hour) + f64::from(t.minute) / 60.0 + t.second / 3600.0;
            (
                crate::interior::gauges(p, boat, hours),
                crate::interior::hull_of(boat),
            )
        });
        let room = match indoor {
            Some((gauges, hull)) => self.interiors.frame(
                renderer,
                &gauges,
                hull,
                self.night,
                dt.unwrap_or(1.0 / 60.0),
            ),
            None => None,
        };
        // The event camera sees the world even when the main frame does not (a room, or
        // the own boat hidden in a first-person view).
        if let Some(mut view) = self.event_cam_view.take()
            && (room.is_some() || frame.hidden.is_some())
        {
            let world = match hidden_world.take() {
                Some(w) => w,
                None => self.instances.clone(),
            };
            view.world = Some(opensh_render::SecondaryWorld {
                lighting,
                instances: world,
            });
            if let Err(e) = renderer.set_secondary_view(Some(view)) {
                tracing::warn!("event camera: {e}");
            }
        }
        let desc = match room {
            Some((f, instances)) => {
                let mut e = renderer.exposure_settings();
                if self.outdoor_exposure.is_none() {
                    self.outdoor_exposure = Some(e);
                }
                if e.compensation_ev != f.exposure_compensation_ev {
                    e.compensation_ev = f.exposure_compensation_ev;
                    renderer.set_exposure_settings(e);
                }
                FrameDesc {
                    camera: f.camera,
                    lighting: f.lighting,
                    instances,
                    delta_time: dt,
                }
            }
            None => {
                if let Some(e) = self.outdoor_exposure.take() {
                    renderer.set_exposure_settings(e);
                }
                FrameDesc {
                    camera: frame.camera,
                    lighting,
                    instances: &self.instances,
                    delta_time: dt,
                }
            }
        };
        let _perf = crate::perf::scope(crate::perf::Stage::Render);
        match surface {
            Some(s) => renderer.render_to_surface(s, &desc)?,
            None => drop(renderer.render_image(&desc, w, h)?),
        }
        if std::mem::take(&mut self.screenshot) {
            // The frame again, offscreen (one extra render), written as a PNG.
            match renderer.render_image(&desc, w, h) {
                Ok(img) => {
                    let path = crate::headless::screenshot_path();
                    match crate::headless::save_image(&path, &img) {
                        Ok(()) => tracing::info!("screenshot: {}", path.display()),
                        Err(e) => tracing::warn!("screenshot: {e:#}"),
                    }
                }
                Err(e) => tracing::warn!("screenshot: {e}"),
            }
        }
        self.frame_stats
            .times
            .push(now.elapsed().as_secs_f32() * 1e3);
        Ok(())
    }
}

impl Game {
    /// Mouse input to the original HUD first; true if it took the event (then the camera,
    /// map and screens do not see it).
    fn hud_pointer(&mut self, event: &WindowEvent) -> bool {
        use opensh_ui::screens::Input;
        let at =
            |p: Option<PhysicalPosition<f64>>| p.map_or((0.0, 0.0), |p| (p.x as f32, p.y as f32));
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = (position.x as f32, position.y as f32);
                let used = self.hud_input(Input::PointerMoved { x, y });
                // A camera drag that started off the HUD goes on over it.
                if used && !self.dragging {
                    self.last_cursor = Some(*position);
                    return true;
                }
                false
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let (x, y) = at(self.last_cursor);
                if let Some(r) = self.ghud.as_ref().and_then(|g| g.event_cam_close())
                    && r.contains(x, y)
                {
                    if *state == ElementState::Released {
                        self.event_cam.close();
                    }
                    return true;
                }
                match state {
                    ElementState::Pressed => {
                        self.hud_pressed = self.hud_input(Input::PointerDown { x, y });
                        self.hud_pressed
                    }
                    ElementState::Released => {
                        let used = self.hud_input(Input::PointerUp { x, y });
                        let was = std::mem::take(&mut self.hud_pressed);
                        was || (used && !self.dragging)
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (x, y) = at(self.last_cursor);
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y.round() as i32,
                    MouseScrollDelta::PixelDelta(p) => -(p.y / 40.0).round() as i32,
                };
                self.hud_input(Input::Wheel { x, y, lines })
            }
            _ => false,
        }
    }

    /// The current station looks through an optic page (periscopes, UZO, binoculars).
    fn station_is_optic(&self) -> bool {
        matches!(
            self.station(),
            Station::AttackPeriscope | Station::ObsPeriscope | Station::Uzo | Station::Binoculars
        )
    }

    /// Sets the original HUD's layer: the map or crew screen under it (redrawn at the HUD
    /// interval), the optic's opening, and the overlay for the recognition manual and the
    /// controls list.
    #[allow(clippy::too_many_arguments)]
    fn present_hud(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        snap: &Snapshot,
        list: &opensh_ui::draw::DrawList,
        optic: Option<opensh_ui::hud::ViewArea>,
        now: Instant,
    ) -> Result<()> {
        let (w, h) = (self.size.width.max(1), self.size.height.max(1));
        let crew_bound = self.crew_page_bound(snap);
        let screen = self.map.is_open() || (self.crew.open && !crew_bound);
        if self.hud_dirty || self.hud_drawn.is_none_or(|t| now - t >= HUD_INTERVAL) {
            let mut chart_loading = false;
            let under = if self.map.is_open() {
                let _perf = crate::perf::scope(crate::perf::Stage::Map);
                self.map
                    .draw(snap, &self.info, w, h, Some(MAP_LOAD_BUDGET))
                    .map(|(img, complete)| {
                        chart_loading = !complete;
                        img
                    })
            } else if self.crew.open
                && !crew_bound
                && let Some(p) = snap.player.as_ref()
            {
                let integrity = snap.units.get(p.id.index()).map_or(1.0, |u| u.integrity);
                let (img, buttons) = crate::game_hud::crew_image(
                    p,
                    integrity,
                    &self.crew,
                    self.log.messages(),
                    w,
                    h,
                );
                self.crew_buttons = buttons;
                Some(img)
            } else if let Some(scale) = self.radar_page {
                crate::radar_page::draw(snap, scale, w, h)
            } else {
                None
            };
            if let Some(g) = self.ghud.as_mut() {
                g.set_under_image(renderer, under);
            }
            // On top: the recognition manual (OpenSH's pages; the original's manual page
            // is not bound beyond its frame) and the F1 list.
            self.buttons.clear();
            let own_book = self.attack.book.open && !self.book_page_bound();
            if own_book || self.help {
                let mut c = opensh_render::overlay::OverlayCanvas::new(w, h);
                if own_book {
                    self.attack.book.prepare(vfs);
                    let bw = ((f64::from(h) * 0.8) as i32).min(w as i32 - 8);
                    let bh = (f64::from(h) * 0.42) as i32;
                    let rect = (
                        (w as i32 - bw) / 2,
                        (f64::from(h) * 0.38) as i32 - bh / 2,
                        bw,
                        bh,
                    );
                    let scale = if h >= 700 { 2 } else { 1 };
                    self.buttons = crate::recognition_ui::draw_book(
                        &mut c,
                        &self.attack.book,
                        self.attack.notepad.ship,
                        rect,
                        scale,
                    );
                }
                if self.help {
                    hud::draw_help(&mut c, 2, (f64::from(h) * 0.83) as i32);
                }
                renderer.set_overlay(Some(c.image()));
            } else {
                renderer.set_overlay(None);
            }
            self.hud_drawn = Some(now);
            self.hud_dirty = chart_loading;
        }
        let under = match optic {
            _ if screen => Under::Image,
            Some(a) => Under::Optic(a),
            None => Under::Scene,
        };
        if let Some(g) = self.ghud.as_mut() {
            g.present(renderer, list, under, w, h)?;
        }
        Ok(())
    }

    /// A window event while the game shows (the shell handles close, resize and redraw).
    fn window_event(&mut self, event: WindowEvent, sound: Option<&mut GameAudio>) -> GameSignal {
        if self.ghud.is_some() && self.hud_pointer(&event) {
            return GameSignal::None;
        }
        match event {
            WindowEvent::Focused(false) => {
                self.dragging = false;
                self.shift = false;
                self.ctrl = false;
                self.held.clear();
            }
            WindowEvent::ModifiersChanged(m) => {
                self.shift = m.state().shift_key();
                self.ctrl = m.state().control_key();
            }
            WindowEvent::KeyboardInput { event, .. } => return self.key(event, sound),
            WindowEvent::MouseInput { state, button, .. } if self.map.is_open() => {
                let at = self
                    .last_cursor
                    .map_or(glam::DVec2::ZERO, |p| glam::DVec2::new(p.x, p.y));
                let out = match state {
                    ElementState::Pressed => self.map.mouse_down(button, at),
                    ElementState::Released => self.map.mouse_up(button, at),
                };
                self.apply_map(out);
                self.limit_compression_off_map();
                self.dragging = false;
                self.hud_dirty = true;
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } if self.crew.open => {
                // Right click on a compartment: its crew to the quarters (manual p. 23).
                if let Some(at) = self.last_cursor
                    && let Some(
                        CrewAction::Select(c) | CrewAction::Man(c) | CrewAction::ToQuarters(c),
                    ) = crate::crew_ui::hit(&self.crew_buttons, at.x, at.y)
                {
                    self.crew_action(CrewAction::ToQuarters(c));
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => self.left_press(),
                ElementState::Released => self.dragging = false,
            },
            WindowEvent::CursorMoved { position, .. } if self.map.is_open() => {
                if self
                    .map
                    .mouse_move(glam::DVec2::new(position.x, position.y))
                {
                    self.hud_dirty = true;
                }
                self.last_cursor = Some(position);
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.attack.stadimeter.is_some() {
                    self.stadimeter_to(position.y);
                }
                if self.dragging
                    && let Some(last) = self.last_cursor
                {
                    let (dx, dy) = ((position.x - last.x) as f32, (position.y - last.y) as f32);
                    if self.interiors.place().is_some() {
                        self.interiors.drag(dx, dy);
                    } else {
                        self.view.drag(dx, dy);
                    }
                    self.hud_dirty = true;
                }
                self.last_cursor = Some(position);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                if self.map.is_open() {
                    self.map.wheel(f64::from(lines));
                } else if self.interiors.place().is_some() {
                    self.interiors.wheel(lines);
                } else {
                    self.view.wheel(lines);
                }
                self.hud_dirty = true;
            }
            _ => {}
        }
        GameSignal::None
    }
}

/// Model loading time per loading-screen frame.
const LOAD_BUDGET: Duration = Duration::from_millis(40);
/// Share of the loading bar for reading the mission (the rest is the models; ours).
const SCENARIO_SHARE: f32 = 0.2;

/// What the window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// The menus (over a paused game when one runs).
    Menu,
    /// The loading screen.
    Loading,
    /// The game.
    Game,
}

/// A mission on its way: the scenario (read on a worker thread for a menu launch), then
/// the models (on this thread, a slice per frame).
enum Load {
    /// The worker reads the mission.
    Reading(mpsc::Receiver<Result<Loaded>>),
    /// The scenario is ready (direct starts).
    Ready(Box<Loaded>),
    /// `Shell::game` loads its models.
    Models,
}

/// The window: menus, loading screen and the game, one renderer, one sound output.
struct Shell {
    args: Args,
    renderer: Renderer,
    vfs: Vfs,
    running: Option<Running>,
    size: PhysicalSize<u32>,
    sound: Option<GameAudio>,
    /// The settings file (`None`: no configuration folder).
    config: Option<PathBuf>,
    settings: Settings,
    realism: RealismModel,
    front: Option<FrontEnd>,
    gpu: GpuUi,
    game: Option<Game>,
    mode: Mode,
    load: Option<Load>,
    cursor: (f32, f32),
    last_frame: Option<Instant>,
    frames: u32,
    exit_after: Option<u32>,
    error: Option<anyhow::Error>,
    /// The world data, opened at the first mission start (`Some(None)`: none, or
    /// `--no-land`).
    land: Option<Option<Arc<LandData>>>,
    /// The original HUD between missions (loaded at the first mission start).
    spare_hud: Option<GameHud>,
    /// Mission orders of the mission being loaded.
    orders: Option<OrdersModel>,
    /// The data set's time-compression limits.
    limits: crate::profile::CompressionLimits,
    /// The data set's simulation tuning (`crate::profile::load_tuning`).
    tuning: opensh_sim::tuning::Tuning,
    /// The performance overlay and log (`crate::perf`).
    perf: crate::perf::Perf,
    /// What the running game is rebuilt from when saved (`None`: it cannot be saved).
    source: Option<crate::saves::Source>,
    /// The patrol save being loaded, whose window parts (`[game map]`, `[game log]`,
    /// `[game notepad]`, `[game view]`) go into the game once it is made.
    pending_game: Option<opensh_save::SaveDoc>,
    /// The academy exam running and the museum's 3D view (`crate::modes`).
    modes: crate::modes::Modes,
}

impl Shell {
    fn window(&self) -> Option<&Window> {
        self.running.as_ref().map(|r| r.window.as_ref())
    }

    /// The world data for the land, opened once.
    fn land_data(&mut self) -> Option<Arc<LandData>> {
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

    /// The front end, loaded on first use.
    fn front(&mut self) -> Result<&mut FrontEnd> {
        let front = match self.front.take() {
            Some(f) => f,
            None => FrontEnd::open(
                self.vfs.roots(),
                self.settings.clone(),
                self.realism.clone(),
                self.game.is_some(),
            )?,
        };
        Ok(self.front.insert(front))
    }

    /// Shows the main menu (with GO TO GAME over a running game) and plays the menu track.
    fn open_menu(&mut self) -> Result<()> {
        let running = self.game.is_some();
        let summary = self.game.as_ref().and_then(Game::mission_summary);
        if let Some(g) = self.game.as_mut() {
            g.pause_for_menu();
        }
        if running && self.source.is_some() {
            // The original's pause page over a game that can be saved.
            self.front()?.pause_menu();
        } else {
            self.front()?.main_menu(running, summary);
        }
        if let Some(s) = self.sound.as_mut() {
            s.enter_menu();
        }
        self.renderer.set_overlay(None);
        self.mode = Mode::Menu;
        Ok(())
    }

    /// The debriefing page over the paused game (the boat lost: no "Continue mission").
    fn open_debrief(&mut self, model: opensh_ui::screens::debrief::DebriefModel) -> Result<()> {
        if let Some(g) = self.game.as_mut() {
            g.pause_for_menu();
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
    fn end_mission(&mut self) {
        if let Some(d) = self.game.as_ref().and_then(|g| g.mission.as_deref()) {
            let mut d = d.clone();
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
    fn leave_game(&mut self) {
        let Some(g) = self.game.take() else {
            return;
        };
        self.spare_hud = g.release(&mut self.renderer).or(self.spare_hud.take());
        if let Some(s) = self.sound.as_mut() {
            s.stop_mission();
        }
    }

    /// The save source of a game started from the flags.
    fn args_source(&self) -> Option<crate::saves::Source> {
        let a = &self.args;
        if a.campaign {
            crate::campaign::PatrolStart::parse(&a.date, &a.at, &a.boat, a.radius_km)
                .ok()
                .map(crate::saves::Source::Campaign)
        } else if let Some(m) = &a.mission {
            Some(crate::saves::Source::Mission(m.clone()))
        } else {
            Some(crate::saves::Source::Builtin(a.builtin().to_string()))
        }
    }

    /// A menu string of the data (`fallback` without the front end or the string).
    fn menu_string(&self, id: u32, fallback: &str) -> String {
        self.front
            .as_ref()
            .and_then(|f| f.ui.strings.get(id))
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback)
            .to_string()
    }

    /// Saves the running game as `name` in the saves folder (`crate::saves`); the result
    /// goes to the game's message log (the data's "Game saved successfully!" / "Save
    /// failed!") and the log file. Refused in danger unless `--save-anywhere`.
    fn save_game(&mut self, name: &str) -> Result<std::path::PathBuf, String> {
        /// "Game saved successfully!", "Save failed!" (menu strings).
        const SAVED: u32 = 3022;
        const FAILED: u32 = 3023;
        let result = self.write_save(name);
        let text = match &result {
            Ok(path) => {
                tracing::info!("game saved: {}", path.display());
                self.menu_string(SAVED, "Game saved successfully!")
            }
            Err(e) => {
                tracing::warn!("save: {e}");
                format!("{} {e}", self.menu_string(FAILED, "Save failed!"))
            }
        };
        if let Some(g) = self.game.as_mut()
            && let Some(tick) = g.latest().map(|s| s.tick)
        {
            g.log.push(tick, text);
            g.hud_dirty = true;
        }
        result
    }

    fn write_save(&mut self, name: &str) -> Result<std::path::PathBuf, String> {
        let source = self
            .source
            .clone()
            .ok_or_else(|| "this game cannot be saved".to_string())?;
        let dir = crate::saves::saves_dir(self.config.as_deref())
            .ok_or_else(|| "no settings folder to keep saves in".to_string())?;
        let game = self
            .game
            .as_ref()
            .ok_or_else(|| "no game running".to_string())?;
        let (tx, rx) = mpsc::channel();
        game.sim.send(SimControl::Capture {
            anywhere: self.args.save_anywhere,
            reply: tx,
        });
        let mut body = rx
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| "the simulation did not answer".to_string())?
            .map_err(|e| e.to_string())?;
        game.save_parts(&mut body);
        let profile = crate::campaign::career::save_profile(&self.vfs);
        let text = crate::saves::compose(&source, "", &body, &profile);
        let path = crate::saves::save_path(&dir, name);
        crate::saves::write(&path, &text).map_err(|e| format!("{e:#}"))?;
        Ok(path)
    }

    /// Loads the quick save, if there is one (the running game ends).
    fn quick_load(&mut self) {
        let Some(dir) = crate::saves::saves_dir(self.config.as_deref()) else {
            return;
        };
        self.load_saved(&crate::saves::save_path(&dir, crate::saves::QUICK_SAVE));
    }

    /// Loads a patrol save: its header is read here (a broken file is reported in the
    /// game's log and the game goes on), the scenario on the loader thread.
    fn load_saved(&mut self, path: &std::path::Path) {
        /// "Error while loading the saved game!" (menu string).
        const LOAD_ERROR: u32 = 3026;
        let profile = crate::campaign::career::save_profile(&self.vfs);
        let file = match crate::saves::read(path, &profile) {
            Ok(f) => f,
            Err(e) => {
                tracing::warn!("{e:#}");
                let text = format!(
                    "{} {e:#}",
                    self.menu_string(LOAD_ERROR, "Error while loading the saved game!")
                );
                if let Some(g) = self.game.as_mut()
                    && let Some(tick) = g.latest().map(|s| s.tick)
                {
                    g.log.push(tick, text);
                    g.hud_dirty = true;
                }
                return;
            }
        };
        let mut parts = opensh_save::SaveDoc::new();
        for s in file.doc.sections() {
            if s.name.starts_with("game ") {
                parts.push_section(s.clone());
            }
        }
        let launch = crate::menu::Launch::Saved(path.to_path_buf(), file.source);
        tracing::info!("loading {}", launch.describe());
        if let Err(e) = self.start_loading(Some(launch), None) {
            tracing::error!("{e:#}");
            self.load = None;
            let _ = self.open_menu();
            return;
        }
        self.pending_game = Some(parts);
    }

    /// Back to the game from the menu.
    fn resume_game(&mut self) {
        let Some(g) = self.game.as_mut() else {
            return;
        };
        g.resume();
        g.size = self.size;
        self.mode = Mode::Game;
        if let Err(e) = self.renderer.set_ui(None) {
            tracing::warn!("clearing the menu layer: {e}");
        }
    }

    /// Starts loading a mission: a menu launch reads the mission on a worker thread, a
    /// direct start brings its scenario. The running game, if any, ends.
    fn start_loading(
        &mut self,
        launch: Option<crate::menu::Launch>,
        ready: Option<Loaded>,
    ) -> Result<()> {
        self.leave_game();
        self.pending_game = None;
        self.modes.exam = match &launch {
            Some(crate::menu::Launch::Mission(l)) => l.exam,
            _ => None,
        };
        self.source = match &launch {
            Some(crate::menu::Launch::Mission(l)) => {
                Some(crate::saves::Source::Mission(l.mission.path.clone()))
            }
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
                        let loaded = Vfs::new(roots)
                            .context("opening data roots")
                            .and_then(|vfs| launch.load(&vfs, seed));
                        let _ = tx.send(loaded);
                    })
                    .context("starting the mission loader")?;
                Load::Reading(rx)
            }
            (None, None) => anyhow::bail!("nothing to load"),
        });
        self.renderer.set_overlay(None);
        self.mode = Mode::Loading;
        Ok(())
    }

    /// One loading step; the progress shown.
    fn load_step(&mut self) -> Result<f32> {
        let progress = match self.load.take() {
            Some(Load::Reading(rx)) => match rx.try_recv() {
                Ok(loaded) => {
                    self.load = Some(Load::Ready(Box::new(loaded?)));
                    SCENARIO_SHARE
                }
                Err(mpsc::TryRecvError::Empty) => {
                    self.load = Some(Load::Reading(rx));
                    0.0
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    anyhow::bail!("the mission loader stopped")
                }
            },
            Some(Load::Ready(loaded)) => {
                let land = self.land_data();
                let ghud = if self.args.overlay_hud {
                    None
                } else {
                    match self.spare_hud.take() {
                        Some(h) => Some(h),
                        None => {
                            let t = Instant::now();
                            let lang = self.settings.languages.text.clone();
                            crate::memory::with_tag(crate::memory::Tag::HUD, || {
                                GameHud::load(self.vfs.roots(), &lang)
                            })
                            .inspect(|_| tracing::info!("HUD loaded in {:.2?}", t.elapsed()))
                            .inspect_err(|e| tracing::warn!("{e:#}; using the text HUD instead"))
                            .ok()
                        }
                    }
                };
                let mut loaded = *loaded;
                loaded.scenario.state.set_tuning(self.tuning.clone());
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
                )?;
                let mut game = game;
                game.set_limits(self.limits);
                game.spotting = crate::spotting::Spotting::new(self.settings.spotting);
                if let Some(parts) = self.pending_game.take() {
                    game.load_parts(&parts);
                }
                game.event_cam_option = self.settings.video.event_camera;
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
                        game.begin();
                        crate::memory::log_report("after load", self.renderer.gpu_memory());
                        game.size = self.size;
                        self.mode = Mode::Game;
                        if let Some(f) = self.front.as_mut() {
                            f.loading = None;
                        }
                        self.renderer.set_ui(None)?;
                        1.0
                    }
                }
            }
            None => 1.0,
        };
        Ok(progress)
    }

    /// Acts on what the menus asked for.
    fn menu_actions(&mut self, event_loop: &ActiveEventLoop, actions: Vec<UiAction>) {
        for action in actions {
            let result = match action {
                UiAction::StartMission(_) | UiAction::StartCareer(_) => {
                    match crate::menu::Launch::of(&action) {
                        Some(launch) => {
                            tracing::info!(
                                "starting {}, realism {} %",
                                launch.describe(),
                                self.realism.percentage(launch.realism())
                            );
                            self.start_loading(Some(launch), None)
                        }
                        None => Ok(()),
                    }
                }
                UiAction::ResumeGame => {
                    self.resume_game();
                    Ok(())
                }
                UiAction::EndMission => {
                    self.end_mission();
                    Ok(())
                }
                UiAction::SettingsChanged(s) => {
                    self.apply_settings(s);
                    Ok(())
                }
                UiAction::Quit => {
                    event_loop.exit();
                    Ok(())
                }
                UiAction::Entered(name) => {
                    tracing::debug!("menu: {name}");
                    Ok(())
                }
                UiAction::SaveGame { name, exit } => {
                    let saved = self.save_game(&name).is_ok();
                    if exit && saved {
                        self.end_mission();
                    } else {
                        // Back to the game, the result in its message log.
                        self.resume_game();
                    }
                    Ok(())
                }
                UiAction::LoadGame(path) => {
                    self.load_saved(&path);
                    Ok(())
                }
                UiAction::EndPatrolAtPort => {
                    if let Some(b) = self.game.as_ref().and_then(|g| g.board.as_ref()) {
                        b.request(crate::campaign::career::PatrolRequest::EndAtPort);
                    }
                    self.resume_game();
                    Ok(())
                }
                UiAction::NotAvailable(name) => {
                    tracing::info!("menu: {name} is not available in OpenSH yet");
                    Ok(())
                }
            };
            if let Err(e) = result {
                tracing::error!("{e:#}");
                eprintln!("error: {e:#}");
                self.load = None;
                let _ = self.open_menu();
            }
        }
    }

    /// New settings from the options pages: sound volumes, full screen, the menu texts;
    /// saved to the settings file. Realism applies at the next mission start (the
    /// launch carries it); vertical sync and particle density apply at once; the texture
    /// quality has no hook yet.
    fn apply_settings(&mut self, s: Settings) {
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
            g.event_cam_option = s.video.event_camera;
            // "Reset default action" (options) reaches the running game.
            g.spotting.set_defaults(s.spotting);
        }
        if s.video.full_screen != self.settings.video.full_screen
            && let Some(w) = self.window()
        {
            w.set_fullscreen(s.video.full_screen.then_some(Fullscreen::Borderless(None)));
        }
        if let Some(f) = self.front.as_mut() {
            f.apply_settings(&s);
        }
        if let Some(run) = self.running.as_mut() {
            run.surface.set_vsync(&self.renderer, s.video.vsync);
        }
        self.apply_effects_quality(&s);
        self.settings = s;
        if let Some(path) = &self.config
            && let Err(e) = crate::config::save(path, &self.settings)
        {
            tracing::warn!("{e:#}");
        }
    }

    /// The video options that scale the effects: particle density (0-100 %, at least 10 %).
    fn apply_effects_quality(&mut self, s: &Settings) {
        let mut fx = self.renderer.effects_settings();
        fx.particle_density = s.video.particle_density as f32 / 100.0;
        self.renderer.set_effects_settings(fx);
    }

    fn menu_input(&mut self, event_loop: &ActiveEventLoop, input: Input) {
        if self.mode != Mode::Menu {
            return;
        }
        let Some(front) = self.front.as_mut() else {
            return;
        };
        // Escape on the main menu over a running game goes back to it (ours; the main
        // menu itself has no back).
        if input == Input::Key(UiKey::Escape)
            && self.game.is_some()
            && front.stack.dialog().is_none()
            && front.stack.current() == MainMenu.name()
        {
            self.resume_game();
            return;
        }
        // The museum's 3D view takes drags and the wheel over its area.
        if front.stack.current() == "museum"
            && let (Some(view), Some(rect)) = (
                self.modes.museum.as_mut(),
                front
                    .stack
                    .item_rect(opensh_ui::screens::museum::view_item(), &front.ui),
            )
            && view.input(&input, rect)
        {
            return;
        }
        let actions = front.handle(input);
        self.menu_actions(event_loop, actions);
    }

    fn start(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let mut attrs = Window::default_attributes()
            .with_title("OpenSH")
            .with_inner_size(self.size);
        if self.mode == Mode::Menu && self.settings.video.full_screen {
            attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        let window = Arc::new(event_loop.create_window(attrs)?);
        let size = window.inner_size();
        let surface = self
            .renderer
            .create_surface(window.clone(), size.width, size.height)?;
        self.size = size;
        window.request_redraw();
        let mut surface = surface;
        surface.set_vsync(&self.renderer, self.settings.video.vsync);
        self.apply_effects_quality(&self.settings.clone());
        self.running = Some(Running { window, surface });
        if self.mode == Mode::Menu {
            self.open_menu()?;
        }
        Ok(())
    }

    /// Draws the front end (menus or loading screen) over a blank frame.
    fn draw_front(&mut self, dt: f32) -> Result<()> {
        let (w, h) = (self.size.width.max(1), self.size.height.max(1));
        self.front()?;
        let Some(front) = self.front.as_mut() else {
            return Ok(());
        };
        let _ = front.handle(Input::Tick(dt));
        let mut list = front.draw(w, h);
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
                    g.sea_upload.reset();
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
            museum.is_none().then_some([0, 0, 0]),
        )?;
        let Some(run) = self.running.as_mut() else {
            return Ok(());
        };
        let view = museum.and_then(|rect| {
            let aspect = rect.w / rect.h.max(1.0);
            self.modes
                .museum_view(&mut self.renderer, &self.vfs, aspect, None)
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

    fn redraw(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        // Frame work not tagged by a subsystem counts as rendering.
        let _tag = crate::memory::scope(crate::memory::Tag::RENDER);
        self.perf.begin_frame();
        let now = Instant::now();
        let dt = self
            .last_frame
            .map_or(0.0, |t| (now - t).as_secs_f32().min(0.25));
        self.last_frame = Some(now);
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
            Mode::Loading => {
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
                    self.draw_front(dt)?;
                }
            }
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
                // A mission whose boat was lost: its debriefing (Exit To Menu only).
                if let Some(model) = game.lost_debrief() {
                    self.open_debrief(model)?;
                    return Ok(());
                }
                // Docked at a port where a career patrol may end: the dock prompt.
                if let Some(port) = game.board.as_mut().and_then(|b| b.take_dock_prompt()) {
                    let model = game.mission_summary().unwrap_or_default();
                    game.pause_for_menu();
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
        if self.exit_after.is_some_and(|n| self.frames >= n) {
            println!("presented {} frames", self.frames);
            event_loop.exit();
        }
        Ok(())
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

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(w) = self.window() {
            w.request_redraw();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if self.perf.key(&event) {
            return;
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
                    g.hud_dirty = true;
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
                    if let Some(input) = menu_key(&event) {
                        self.menu_input(event_loop, input);
                    }
                }
                // Modifier state stays current for the game underneath.
                e @ (WindowEvent::ModifiersChanged(_) | WindowEvent::Focused(_)) => {
                    if let Some(g) = self.game.as_mut() {
                        g.window_event(e, None);
                    }
                }
                _ => {}
            },
            event if self.mode == Mode::Game => {
                let Some(game) = self.game.as_mut() else {
                    return;
                };
                let signal = game.window_event(event, self.sound.as_mut());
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
                    GameSignal::None => {}
                }
            }
            _ => {}
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.leave_game();
    }
}

/// Opens the window and plays: the main menu (no mission, scenario or campaign given, or
/// `--menu`), else the scenario the flags ask for; until the window is closed or the
/// menu's EXIT is confirmed.
pub fn run(args: &Args) -> Result<()> {
    let (vfs, profile) = crate::session::open_data(args)?;
    let limits = crate::profile::CompressionLimits::load(&vfs, &profile.settings);
    let tuning = crate::profile::load_tuning(&vfs, &profile.settings, &limits);
    println!("data profile: {}", profile.profile.name);
    let realism = crate::menu::realism_model(&vfs);
    let config = crate::config::path(args.config.as_deref());
    opensh_ui::screens::career::set_careers_dir(
        config
            .as_deref()
            .and_then(|p| crate::campaign::career::careers_dir(Some(p))),
    );
    opensh_ui::screens::saves::set_saves_dir(crate::saves::saves_dir(config.as_deref()));
    let settings = crate::config::load_for(config.as_deref(), &realism, &profile.settings);
    let in_menu = args.starts_in_menu();
    // Direct starts read the scenario before the window opens (errors end the run).
    let ready = if in_menu {
        None
    } else {
        Some(crate::memory::with_tag(crate::memory::Tag::SIM, || {
            load_from_args(&vfs, args)
        })?)
    };
    let options = audio_options_over(args, crate::config::audio_options(&settings));
    let output = audio_output(args, false)?;
    let mut sound = crate::memory::with_tag(crate::memory::Tag::SOUND, || {
        GameAudio::open(vfs.roots(), &output, options, args.seed)
    })?;
    if let Some(s) = sound.as_mut() {
        s.set_voice_language(german_voice(&settings));
    }
    let render_tag = crate::memory::scope(crate::memory::Tag::RENDER);
    let mut renderer = Renderer::new(renderer_options(args))?;
    println!("adapter: {}", renderer.adapter_summary());
    opensh_app::clouds::apply(&vfs, &mut renderer)?;
    opensh_app::foam::apply(&vfs, &mut renderer)?;
    drop(render_tag);
    crate::memory::log_report("with the renderer", renderer.gpu_memory());
    let event_loop = EventLoop::new()?;
    let mut shell = Shell {
        args: args.clone(),
        renderer,
        vfs,
        running: None,
        size: PhysicalSize::new(args.width, args.height),
        sound,
        config,
        settings,
        realism,
        front: None,
        gpu: GpuUi::default(),
        game: None,
        mode: if in_menu { Mode::Menu } else { Mode::Loading },
        load: None,
        cursor: (0.0, 0.0),
        last_frame: None,
        frames: 0,
        exit_after: args.exit_after_frames,
        error: None,
        land: None,
        spare_hud: None,
        orders: None,
        limits,
        tuning,
        perf: crate::perf::Perf::new(args.perf_overlay, args.perf_log.as_deref())?,
        source: None,
        pending_game: None,
        modes: crate::modes::Modes::default(),
    };
    if let Some(loaded) = ready {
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
fn german_voice(s: &Settings) -> bool {
    let v = s.languages.voice.trim().to_ascii_lowercase();
    matches!(v.as_str(), "de" | "ge" | "german" | "deutsch")
}

#[cfg(test)]
mod periscope_key_tests {
    use super::*;

    #[test]
    fn delete_stops_the_stations_periscope_and_no_other_key_does() {
        for scope in Scope::ALL {
            assert_eq!(
                periscope_key(KeyCode::Delete, false, scope),
                Some(Action::PeriscopeStop(scope))
            );
            assert_eq!(
                periscope_key(KeyCode::PageUp, true, scope),
                Some(Action::Periscope { scope, step: 1.0 })
            );
            assert_eq!(
                periscope_key(KeyCode::PageDown, false, scope),
                Some(Action::Periscope {
                    scope,
                    step: -crate::controls::PERISCOPE_STEP
                })
            );
        }
        // Delete gives no other order outside the crew screen.
        assert_eq!(key_action(KeyCode::Delete, false), None);
        assert_eq!(key_action(KeyCode::Delete, true), None);
        assert!(crate::controls::CONTROLS.iter().any(|(k, _)| *k == "Del"));
    }
}

#[cfg(test)]
mod voice_tests {
    use super::*;

    #[test]
    fn voice_language_codes() {
        let mut s = Settings::default();
        assert!(!german_voice(&s), "English is the default");
        for (code, german) in [
            ("de", true),
            (" GE ", true),
            ("german", true),
            ("en", false),
            ("fr", false),
        ] {
            s.languages.voice = code.into();
            assert_eq!(german_voice(&s), german, "{code}");
        }
    }
}

/// First and later opens of every station (`documentation/ui/gpu-backend.md`, "Preloading").
#[cfg(test)]
mod station_tests;

/// Leaving a mission for the menu and starting another (`documentation/game/README.md`, "Leaving
/// a mission"): the second mission must start as from a fresh program start.
#[cfg(test)]
mod mission_reset_tests {
    use super::*;
    use crate::audio::{AudioOptions, MissionSounds, Output};
    use clap::Parser;
    use opensh_sim::{SimEvent, SimEventKind};
    use opensh_ui::hud::{Officer, SpottedKind};

    /// The data root from `OPENSH_DATA` (relative roots against `src/`).
    pub(super) fn data_root() -> Option<String> {
        let root = PathBuf::from(std::env::var_os("OPENSH_DATA")?);
        let root = if root.is_relative() {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(root)
        } else {
            root
        };
        Some(root.to_string_lossy().into_owned())
    }

    /// The window's shell without a window: offline sound with music, a headless
    /// renderer, no land. `None` (skipped) without a GPU.
    pub(super) fn shell(root: &str) -> Option<Shell> {
        let args = Args::parse_from([
            "opensh",
            "--data",
            root,
            "--no-land",
            "--width",
            "640",
            "--height",
            "360",
            "--seed",
            "7",
        ]);
        let (vfs, profile) = crate::session::open_data(&args).unwrap();
        let limits = crate::profile::CompressionLimits::load(&vfs, &profile.settings);
        let tuning = crate::profile::load_tuning(&vfs, &profile.settings, &limits);
        let realism = crate::menu::realism_model(&vfs);
        let settings = crate::config::load_for(None, &realism, &profile.settings);
        let output = Output::Offline {
            path: None,
            sample_rate: 22_050,
        };
        let sound = GameAudio::open(vfs.roots(), &output, AudioOptions::default(), 7).unwrap();
        assert!(sound.is_some(), "the data has sound");
        let renderer = match Renderer::new(renderer_options(&args)) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("no GPU ({e}); skipped");
                return None;
            }
        };
        Some(Shell {
            size: PhysicalSize::new(args.width, args.height),
            args,
            renderer,
            vfs,
            running: None,
            sound,
            config: None,
            settings,
            realism,
            front: None,
            gpu: GpuUi::default(),
            game: None,
            mode: Mode::Menu,
            load: None,
            cursor: (0.0, 0.0),
            last_frame: None,
            frames: 0,
            exit_after: None,
            error: None,
            land: None,
            spare_hud: None,
            orders: None,
            limits,
            tuning,
            perf: crate::perf::Perf::new(false, None).unwrap(),
            source: None,
            pending_game: None,
            modes: crate::modes::Modes::default(),
        })
    }

    /// Starts a built-in scenario as the menu does and loads it to the game.
    pub(super) fn start(shell: &mut Shell, scenario: &str) {
        let mut args = shell.args.clone();
        args.scenario = Some(scenario.into());
        let loaded = load_from_args(&shell.vfs, &args).unwrap();
        shell.start_loading(None, Some(loaded)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(300);
        while shell.mode == Mode::Loading {
            shell.load_step().unwrap();
            assert!(Instant::now() < deadline, "{scenario} did not load");
        }
        assert_eq!(shell.mode, Mode::Game);
    }

    /// One sound update of the game as a frame gives it (the newest snapshot first).
    fn sound_step(shell: &mut Shell, events: &[SimEvent]) {
        let (Some(g), Some(s)) = (shell.game.as_mut(), shell.sound.as_mut()) else {
            return;
        };
        g.drain(Some(&mut *s));
        let snap = g.latest().unwrap();
        s.on_events(events, &snap);
        let poses = crate::headless::snapshot_poses(&snap);
        let frame = g.view.frame(&poses, snap.player.as_ref().map(|p| p.id));
        let audio = AudioFrame {
            snapshot: &snap,
            poses: &poses,
            ears: Ears::at(&frame, false),
            compression: g.compression,
            paused: g.paused,
            time: snap.tick.seconds(),
        };
        s.update(&audio, 0.1);
    }

    /// What a mission start leaves in every subsystem the test can see.
    #[derive(Debug, PartialEq)]
    struct Digest {
        log: usize,
        radio: usize,
        captains_log: usize,
        compression: u32,
        paused: bool,
        station: Station,
        external_station: Station,
        page: Option<Station>,
        view: View,
        help: bool,
        map_open: bool,
        drawings: usize,
        bursts: usize,
        trails: (usize, usize),
        combat: usize,
        interior: Option<crate::interior::Place>,
        event_cam_open: bool,
        chronometer: Option<f64>,
        lost: bool,
        hud_officer: Option<Officer>,
        hud_spotting: Option<SpottedKind>,
        hud_popup: bool,
        hud_pages: usize,
        hud_model: String,
        sound: Option<MissionSounds>,
    }

    fn digest(shell: &Shell) -> Digest {
        let g = shell.game.as_ref().unwrap();
        let hud = g.ghud.as_ref().map(|h| &h.hud);
        Digest {
            log: g.log.len(),
            radio: g.radio.len(),
            captains_log: g.captains_log.len(),
            compression: g.compression,
            paused: g.paused,
            station: g.station(),
            external_station: g.external_station,
            page: g.page,
            view: g.view,
            help: g.help,
            map_open: g.map.is_open(),
            drawings: g.map.drawings.len(),
            bursts: g.effects.burst_count(),
            trails: g.effects.trail_count(),
            combat: g.combat.running(),
            interior: g.interiors.place(),
            event_cam_open: g.event_cam.is_open(),
            chronometer: g.chronometer_start,
            lost: g.lost_seen.is_some(),
            hud_officer: hud.and_then(|h| h.officer()),
            hud_spotting: hud.and_then(|h| h.spotting()),
            hud_popup: hud.is_some_and(|h| h.popup().is_some()),
            hud_pages: hud.map_or(0, |h| h.pages().len()),
            hud_model: format!("{:?}", hud.map(|h| h.model())),
            sound: shell.sound.as_ref().map(GameAudio::mission_sounds),
        }
    }

    /// Plays mission A hard: compression, a station and the raised periscope, a torpedo,
    /// the map with a drawing, log and radio lines, a HUD officer and contact dialog,
    /// battle music.
    fn play_hard(shell: &mut Shell) {
        let g = shell.game.as_mut().unwrap();
        for _ in 0..3 {
            g.set_compression(true);
        }
        g.set_station(Station::AttackPeriscope);
        g.move_periscope(Some(true));
        g.order(Action::Fire(FireSpec::default()));
        g.captains_log.push("a line of mission A".into());
        g.help = true;
        if let Some(h) = g.ghud.as_mut() {
            h.hud.select_officer(Some(Officer::Navigator));
            h.hud.show_spotting(&h.ui, SpottedKind::Merchant);
        }
        let snap = g.latest().unwrap();
        g.log.push(snap.tick, "a message of mission A".to_string());
        let player = snap.player.as_ref().unwrap().id;
        let fired = SimEvent {
            tick: snap.tick,
            kind: SimEventKind::TorpedoFired {
                shooter: player,
                torpedo: player,
                tube: 0,
            },
        };
        let end = Instant::now() + Duration::from_secs(2);
        let mut first = true;
        while Instant::now() < end {
            let events = if first {
                vec![fired.clone()]
            } else {
                Vec::new()
            };
            first = false;
            sound_step(shell, &events);
            std::thread::sleep(Duration::from_millis(50));
        }
        let s = shell.sound.as_ref().unwrap().mission_sounds();
        assert_eq!(s.music_situation.as_deref(), Some("BATTLE"), "{s:?}");
        assert!(s.units > 0, "{s:?}");
    }

    /// The sound in the menu after a mission: nothing of it, the menu track.
    fn assert_menu_sound(shell: &Shell) {
        let s = shell.sound.as_ref().unwrap();
        let m = s.mission_sounds();
        assert_eq!(m.units, 0, "{m:?}");
        assert_eq!(m.beds, 0, "{m:?}");
        assert_eq!(m.sinking, 0, "{m:?}");
        assert!(m.speech_idle, "{m:?}");
        assert!(!m.alarm, "{m:?}");
        assert_eq!(m.music_situation, None, "no situation music over the menu");
        assert_eq!(m.music_track, s.menu_track(), "the menu track plays");
    }

    #[test]
    #[ignore]
    fn real_mission_reset_a_menu_b_equals_a_fresh_b() {
        let Some(root) = data_root() else {
            eprintln!("OPENSH_DATA not set; skipped");
            return;
        };
        // A fresh program: the menu, then mission B.
        let Some(mut fresh) = shell(&root) else {
            return;
        };
        fresh.open_menu().unwrap();
        start(&mut fresh, "escort");
        let want = digest(&fresh);
        sound_step(&mut fresh, &[]);
        let want_sound = fresh.sound.as_ref().unwrap().mission_sounds();
        drop(fresh);

        // Mission A played, Escape to the menu, SINGLE MISSION → B.
        let mut shell = shell(&root).unwrap();
        shell.open_menu().unwrap();
        start(&mut shell, "slice");
        play_hard(&mut shell);
        let a = digest(&shell);
        assert_ne!(a, want, "mission A was changed");
        // Escape pauses the game under the menu (its units' loops are kept, silent, for
        // GO TO GAME); the music is already the menu's.
        shell.open_menu().unwrap();
        let m = shell.sound.as_ref().unwrap().mission_sounds();
        assert!(m.paused && m.beds == 0 && m.speech_idle, "{m:?}");
        assert_eq!(m.music_situation, None, "no situation music over the menu");
        assert_eq!(m.music_track, shell.sound.as_ref().unwrap().menu_track());
        start(&mut shell, "escort");
        assert_eq!(digest(&shell), want, "B after A differs from a fresh B");
        sound_step(&mut shell, &[]);
        let got = shell.sound.as_ref().unwrap().mission_sounds();
        assert_eq!(
            got.music_situation, want_sound.music_situation,
            "B's own music"
        );
        assert_eq!(got.music_track, want_sound.music_track);
        assert_eq!(got.compression, 1);

        // Exit To Menu (the debriefing; the boat-lost page ends the same way).
        play_hard(&mut shell);
        let model = opensh_ui::screens::debrief::DebriefModel {
            ended: true,
            ..Default::default()
        };
        shell.open_debrief(model).unwrap();
        shell.end_mission();
        assert!(shell.game.is_none());
        assert_menu_sound(&shell);
        let hud = &shell.spare_hud.as_ref().expect("the HUD is kept").hud;
        assert_eq!(hud.officer(), None);
        assert_eq!(hud.spotting(), None);
        assert!(hud.popup().is_none());
        start(&mut shell, "escort");
        assert_eq!(digest(&shell), want, "B after Exit To Menu differs");
    }
}
