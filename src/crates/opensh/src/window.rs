//! Window mode: the winit event loop on the main thread, the simulation on its own thread
//! ([`crate::sim_thread`]), interpolated rendering every frame and keyboard/mouse input
//! turned into orders ([`crate::controls::CONTROLS`] lists every key).

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use opensh_ocean::SeaState;
use opensh_render::{DrawInstance, FrameDesc, Renderer, WindowSurface};
use opensh_sim::{EngineOrder, Order, Snapshot, TdcCommand, Tick, UnitKind};
use opensh_vfs::Vfs;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

use crate::cli::{Args, start_view};
use crate::controls::{
    Action, DEPTH_STEP, FireControl, FireSpec, HARD_RUDDER_DEG, Instruments, to_command,
};
use crate::events::EventLog;
use crate::headless::renderer_options;
use crate::hud::{self, HudInput};
use crate::interp::Interpolator;
use crate::messages::Messages;
use crate::sea::{self, SeaUpload, SeaWorker};
use crate::session::{MissionInfo, load_scenario, open_vfs};
use crate::sim_thread::{SimControl, SimThread, level_at_least, step_compression};
use crate::sky::SunClock;
use crate::view::{View, ViewMode, cycle};
use crate::world::World;

/// HUD refresh interval when nothing else changes it.
const HUD_INTERVAL: Duration = Duration::from_millis(100);
/// Speed settings cycled by `Insert` until the simulation publishes the torpedo's table.
const SPEED_SETTINGS: usize = 3;

struct Running {
    window: Arc<Window>,
    surface: WindowSurface,
    world: World,
}

struct App {
    renderer: Renderer,
    vfs: Vfs,
    info: MissionInfo,
    sim: SimThread,
    interp: Interpolator,
    sun: SunClock,
    log: EventLog,
    compression: u32,
    effective: f64,
    paused: bool,
    fire: FireControl,
    view: View,
    help: bool,
    initial_size: PhysicalSize<u32>,
    running: Option<Running>,
    dragging: bool,
    last_cursor: Option<PhysicalPosition<f64>>,
    shift: bool,
    hud_drawn: Option<Instant>,
    hud_dirty: bool,
    last_frame: Option<Instant>,
    instances: Vec<DrawInstance>,
    sea: SeaWorker,
    sea_state: SeaState,
    sea_upload: SeaUpload,
    sea_stats: SeaStats,
    /// Ticks of the two snapshots the interpolator holds (previous, newest).
    shown_ticks: (Option<Tick>, Option<Tick>),
    frames: u32,
    exit_after: Option<u32>,
    error: Option<anyhow::Error>,
}

/// Sea cost counters (wall time, summed) for the exit report.
#[derive(Debug, Default)]
struct SeaStats {
    grids: u32,
    fft: Duration,
    uploads: u32,
    upload: Duration,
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
        KeyCode::KeyS | KeyCode::KeyE => Action::Surface,
        KeyCode::KeyP => Action::PeriscopeDepth,
        KeyCode::KeyD if shift => Action::DepthStep(-DEPTH_STEP),
        KeyCode::KeyD => Action::DepthStep(DEPTH_STEP),
        KeyCode::KeyA => Action::MaintainDepth,
        KeyCode::KeyC => Action::CrashDive,
        KeyCode::Enter | KeyCode::NumpadEnter => Action::Fire(FireSpec::default()),
        _ => return None,
    })
}

impl App {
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

    fn order(&mut self, action: Action) {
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
        let at = Instruments {
            player,
            heading: boat.heading,
            depth: player.keel_depth,
            periscope_depth: crate::session::periscope_depth(player),
            view_bearing: self.view_bearing(&snap),
        };
        if action == Action::Fire(FireSpec::default()) && player.tdc.is_some() {
            for command in crate::controls::tdc_fire_commands(&at, &self.fire) {
                self.sim.send(SimControl::Order(Order {
                    unit: player.id,
                    command,
                }));
            }
            return;
        }
        match to_command(action, &at, &self.fire) {
            Some(command) => self.sim.send(SimControl::Order(Order {
                unit: player.id,
                command,
            })),
            None => self
                .log
                .push(snap.tick, format!("Cannot do that: {action:?}")),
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

    /// Points the view at the nearest contact.
    fn lock_nearest(&mut self) {
        let Some(snap) = self.latest() else {
            return;
        };
        let Some(c) = snap
            .contacts
            .iter()
            .filter(|c| {
                snap.units
                    .get(c.target.index())
                    .is_some_and(|u| u.alive && u.kind != UnitKind::Torpedo)
            })
            .min_by(|a, b| a.range.total_cmp(&b.range))
        else {
            self.log.push(snap.tick, "No contact to point at".into());
            return;
        };
        if let Some(player) = snap.player.as_ref().filter(|p| p.tdc.is_some()) {
            self.sim.send(SimControl::Order(Order {
                unit: player.id,
                command: opensh_sim::Command::Tdc(TdcCommand::Lock(Some(c.target))),
            }));
        }
        match self.view.mode {
            ViewMode::External => self.view.yaw = (-c.bearing) as f32,
            _ => {
                let heading = snap
                    .player
                    .as_ref()
                    .and_then(|p| snap.units.get(p.id.index()))
                    .map_or(0.0, |u| u.heading);
                self.view.look_towards(c.bearing, heading);
            }
        }
    }

    /// Simulation time of what is shown at `now`: between the two held snapshots by the
    /// interpolation factor.
    fn shown_time(&self, now: Instant) -> f64 {
        match self.shown_ticks {
            (Some(a), Some(b)) => {
                let t = self.interp.alpha(now);
                a.seconds() + (b.seconds() - a.seconds()) * t
            }
            (None, Some(b)) => b.seconds(),
            _ => 0.0,
        }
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

    fn set_compression(&mut self, up: bool) {
        self.compression = step_compression(self.compression, up);
        self.sim.send(SimControl::Compression(self.compression));
    }

    fn key(&mut self, event_loop: &ActiveEventLoop, event: KeyEvent) {
        let PhysicalKey::Code(code) = event.physical_key else {
            return;
        };
        if matches!(code, KeyCode::ShiftLeft | KeyCode::ShiftRight) {
            self.shift = event.state == ElementState::Pressed;
        }
        if event.state != ElementState::Pressed || event.repeat {
            return;
        }
        self.hud_dirty = true;
        if let Some(action) = key_action(code, self.shift) {
            self.order(action);
            return;
        }
        match code {
            KeyCode::F1 => self.help = !self.help,
            KeyCode::Escape => {
                if self.help {
                    self.help = false;
                } else {
                    event_loop.exit();
                }
            }
            KeyCode::F2 | KeyCode::F12 => self.view.mode = ViewMode::External,
            KeyCode::F3 => self.view.mode = ViewMode::Periscope,
            KeyCode::F4 => self.view.mode = ViewMode::Bridge,
            KeyCode::Tab => self.view.zoomed = !self.view.zoomed,
            KeyCode::Comma | KeyCode::Period => {
                if let Some(snap) = self.latest() {
                    let ids: Vec<_> = snap
                        .units
                        .iter()
                        .filter(|u| u.alive || u.kind != UnitKind::Torpedo)
                        .map(|u| u.id)
                        .collect();
                    let current = self.view.focus.or(self.player_id());
                    self.view.focus = cycle(&ids, current, code == KeyCode::Period);
                    self.view.mode = ViewMode::External;
                }
            }
            KeyCode::KeyY => {
                let count = self
                    .latest()
                    .and_then(|s| s.player.as_ref().map(|p| p.tubes.len()))
                    .unwrap_or(0);
                self.fire.next_tube(count);
                self.sync_tdc();
            }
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
            KeyCode::KeyL => self.lock_nearest(),
            KeyCode::NumpadAdd | KeyCode::Equal => self.set_compression(true),
            KeyCode::NumpadSubtract | KeyCode::Minus => self.set_compression(false),
            KeyCode::Backspace | KeyCode::Pause => {
                self.paused = !self.paused;
                self.sim.send(SimControl::Pause(self.paused));
            }
            _ => self.hud_dirty = false,
        }
    }

    fn start(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let window = Arc::new(
            event_loop.create_window(
                Window::default_attributes()
                    .with_title("OpenSH")
                    .with_inner_size(self.initial_size),
            )?,
        );
        let size = window.inner_size();
        let surface = self
            .renderer
            .create_surface(window.clone(), size.width, size.height)?;
        let mut world = World::new(&mut self.renderer, self.info.date_yyyymmdd())?;
        // The initial snapshot is published at once; load its models before the first frame.
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.interp.latest().is_none() && Instant::now() < deadline {
            self.drain();
            std::thread::sleep(Duration::from_millis(2));
        }
        if let Some(snap) = self.latest() {
            world.prepare(&mut self.renderer, &self.vfs, &snap.units);
            // The first frame shows the sea, not an empty horizon.
            self.sea.update(self.sea_state, snap.tick.seconds());
            self.sea.wait_first(Duration::from_secs(5));
        }
        window.request_redraw();
        self.running = Some(Running {
            window,
            surface,
            world,
        });
        eprintln!("press F1 in the window for the list of controls");
        Ok(())
    }

    /// Takes everything the simulation published.
    fn drain(&mut self) {
        let now = Instant::now();
        for p in self.sim.drain() {
            self.log.observe(&p.snapshot);
            if !p.events.is_empty() {
                self.log.extend(&p.events, Some(&p.snapshot));
                self.hud_dirty = true;
            }
            self.compression = p.compression;
            self.effective = p.effective;
            self.paused = p.paused;
            self.shown_ticks = (self.shown_ticks.1, Some(p.snapshot.tick));
            self.interp.push(p.snapshot, now);
        }
    }

    fn redraw(&mut self, event_loop: &ActiveEventLoop) {
        self.drain();
        let now = Instant::now();
        let dt = self.last_frame.map(|t| (now - t).as_secs_f32().min(0.25));
        self.last_frame = Some(now);
        let Some(snap) = self.latest() else {
            return;
        };
        let poses = self.interp.poses(now);
        // The sea at the interpolated time; the worker's newest grids (≤ one request old).
        if self.sea.update(self.sea_state, self.shown_time(now))
            && let Some(g) = self.sea.latest()
        {
            self.sea_stats.grids += 1;
            self.sea_stats.fft += g.cost;
        }
        let player = snap.player.as_ref().map(|p| p.id);
        let frame = self.view.frame(&poses, player);
        let Some(run) = self.running.as_mut() else {
            return;
        };
        // Models of units that appeared since (e.g. a new class) load on first sight.
        run.world
            .prepare(&mut self.renderer, &self.vfs, &snap.units);
        run.world.draw_list(
            &snap.units,
            &poses,
            &frame,
            self.sea.latest(),
            &mut self.instances,
        );
        if let Some(g) = self.sea.latest() {
            match self.sea_upload.apply(&mut self.renderer, g, frame.origin) {
                Ok(d) if !d.is_zero() => {
                    self.sea_stats.uploads += 1;
                    self.sea_stats.upload += d;
                }
                Ok(_) => {}
                Err(e) => tracing::warn!("sea upload: {e:#}"),
            }
        }
        let size = run.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        if self.hud_dirty || self.hud_drawn.is_none_or(|t| now - t >= HUD_INTERVAL) {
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
            let image = hud::draw(&hud, self.help, size.width, size.height);
            self.renderer.set_overlay(Some(&image));
            self.hud_drawn = Some(now);
            self.hud_dirty = false;
        }
        let lighting = self.sun.lighting(snap.tick.seconds());
        let desc = FrameDesc {
            camera: frame.camera,
            lighting,
            instances: &self.instances,
            delta_time: dt,
        };
        if let Err(e) = self.renderer.render_to_surface(&mut run.surface, &desc) {
            self.error = Some(e.into());
            event_loop.exit();
            return;
        }
        self.frames += 1;
        if self.exit_after.is_some_and(|n| self.frames >= n) {
            println!("presented {} frames", self.frames);
            self.report_sea();
            event_loop.exit();
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_none()
            && let Err(e) = self.start(event_loop)
        {
            self.error = Some(e);
            event_loop.exit();
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(run) = &self.running {
            run.window.request_redraw();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(run) = self.running.as_mut() {
                    run.surface.resize(&self.renderer, size.width, size.height);
                }
                self.hud_dirty = true;
            }
            WindowEvent::Focused(false) => {
                self.dragging = false;
                self.shift = false;
            }
            WindowEvent::ModifiersChanged(m) => self.shift = m.state().shift_key(),
            WindowEvent::KeyboardInput { event, .. } => self.key(event_loop, event),
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => self.dragging = state == ElementState::Pressed,
            WindowEvent::CursorMoved { position, .. } => {
                if self.dragging
                    && let Some(last) = self.last_cursor
                {
                    self.view
                        .drag((position.x - last.x) as f32, (position.y - last.y) as f32);
                    self.hud_dirty = true;
                }
                self.last_cursor = Some(position);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                self.view.wheel(lines);
                self.hud_dirty = true;
            }
            WindowEvent::RedrawRequested => self.redraw(event_loop),
            _ => {}
        }
    }
}

/// Loads the scenario, starts the simulation thread, opens the window and plays until it
/// is closed.
pub fn run(args: &Args) -> Result<()> {
    let vfs = open_vfs(&args.data)?;
    let mut scenario = load_scenario(&vfs, args.mission.as_deref(), args.seed)?;
    // The simulation's sea must be the one drawn (same weather, seed and wave parameters).
    let weather = sea::scenario_weather(scenario.weather, args.mission.is_some(), args.wind);
    let sea_state = sea::sea_state(&weather);
    scenario.state.set_sea_state(sea_state);
    scenario.state.sea.prepare();
    let info = MissionInfo::of(&scenario)?;
    let mut view = start_view(args)?;
    if let Some(p) = Snapshot::capture(&scenario.state).player {
        view.periscope_height = crate::session::periscope_eye_height(&p);
    }
    let renderer = Renderer::new(renderer_options(args))?;
    println!("adapter: {}", renderer.adapter_summary());
    let compression = level_at_least(args.compression);
    let sea = SeaWorker::spawn(scenario.state.seed)?;
    let sim = SimThread::spawn(scenario.state, compression, false)?;
    let log = EventLog::new(Messages::load(&vfs));
    let event_loop = EventLoop::new()?;
    let mut app = App {
        renderer,
        vfs,
        info,
        sim,
        interp: Interpolator::default(),
        sun: SunClock::new(info),
        log,
        compression,
        effective: f64::from(compression),
        paused: false,
        fire: FireControl::default(),
        view,
        help: args.show_controls,
        initial_size: PhysicalSize::new(args.width, args.height),
        running: None,
        dragging: false,
        last_cursor: None,
        shift: false,
        hud_drawn: None,
        hud_dirty: true,
        last_frame: None,
        instances: Vec::new(),
        sea,
        sea_state,
        sea_upload: SeaUpload::default(),
        sea_stats: SeaStats::default(),
        shown_ticks: (None, None),
        frames: 0,
        exit_after: args.exit_after_frames,
        error: None,
    };
    event_loop.run_app(&mut app)?;
    match app.error.take() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}
