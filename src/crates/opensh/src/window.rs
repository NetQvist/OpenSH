//! Window mode: the winit event loop on the main thread, the simulation on its own thread
//! ([`crate::sim_thread`]), interpolated rendering every frame and keyboard/mouse input
//! turned into orders ([`crate::controls::CONTROLS`] lists every key).

use std::f64::consts::TAU;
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

use crate::audio::{AudioFrame, Ears, GameAudio, VOLUME_STEP};
use crate::cli::{Args, audio_options, audio_output, start_view};
use crate::controls::{
    Action, DEPTH_STEP, FireControl, FireSpec, HARD_RUDDER_DEG, Instruments, to_command,
};
use crate::crew_ui::{CrewAction, CrewButton, CrewScreen};
use crate::effects::{EffectsInput, EffectsTracker};
use crate::events::EventLog;
use crate::headless::renderer_options;
use crate::hud::{self, HudInput};
use crate::interp::Interpolator;
use crate::map::{MapOutput, MapScreen, MapState};
use crate::messages::Messages;
use crate::periscope::OpticGeometry;
use crate::recognition_ui::RecognitionBook;
use crate::sea::{self, SeaUpload, SeaWorker};
use crate::session::{MissionInfo, load_from_args, open_vfs};
use crate::sim_thread::{SimControl, SimThread, level_at_least, step_compression};
use crate::sky::SunClock;
use crate::tdc_panel::{AttackAction, AttackContext, AttackUi, Button, TargetPick, hit};
use crate::view::{View, ViewMode, cycle};
use crate::world::{DrawOptions, PropellerPhases, World};

/// HUD refresh interval when nothing else changes it.
const HUD_INTERVAL: Duration = Duration::from_millis(100);
/// Speed settings cycled by `Insert` until the simulation publishes the torpedo's table.
const SPEED_SETTINGS: usize = 3;
/// Time compression allowed outside the navigation map (`notes/manual/player-interface.md`).
const MAX_COMPRESSION_OFF_MAP: u32 = 32;
/// Chart cell loading per map redraw (the rest loads on the next redraws).
const MAP_LOAD_BUDGET: Duration = Duration::from_millis(12);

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
    ctrl: bool,
    /// Navigation and attack maps (F5, F6), the plotted course and its navigator.
    map: MapState,
    /// Attack stations: notepad, stadimeter, recognition manual.
    attack: AttackUi,
    /// Panel buttons as last drawn.
    buttons: Vec<Button>,
    /// Crew and damage screen (F7) and its buttons as last drawn.
    crew: CrewScreen,
    crew_buttons: Vec<CrewButton>,
    /// Wakes, bursts and smoke.
    effects: EffectsTracker,
    /// Sound (`None`: `--audio off` or no sound table).
    sound: Option<GameAudio>,
    /// Propeller angles and the simulation time they were advanced to.
    propellers: PropellerPhases,
    propeller_time: Option<f64>,
    /// Debug marker poles over submerged boats and torpedoes (Shift+F12).
    markers: bool,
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

    /// Applies an attack-station action (keys, panel buttons): sends its TDC orders and
    /// logs its report. A lock in the external view also turns the camera to the target.
    fn attack_action(&mut self, action: AttackAction) {
        let Some(snap) = self.latest() else {
            return;
        };
        let Some(player) = snap.player.as_ref() else {
            return;
        };
        let pick = match self.view.optic() {
            Some(o) => TargetPick::Crosshair(Some(o.field(self.view.magnification()) / 2.0)),
            None => TargetPick::Nearest,
        };
        let ctx = AttackContext {
            snap: &snap,
            view_bearing: self.view_bearing(&snap),
            pick,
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
            let bearing = d.x.atan2(-d.z).rem_euclid(TAU);
            let pitch = self.view.look_pitch;
            self.view.look_towards(bearing, own.heading);
            self.view.look_pitch = pitch;
        }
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
        let (Some(optic), Some(run)) = (self.view.optic(), self.running.as_ref()) else {
            return;
        };
        let size = run.window.inner_size();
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
                self.map.close();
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
        let next = step_compression(self.compression, up);
        if next > MAX_COMPRESSION_OFF_MAP && self.map.screen != Some(MapScreen::Navigation) {
            if let Some(snap) = self.latest() {
                self.log.push(
                    snap.tick,
                    "Time compression above x32 only on the navigation map (F5)".into(),
                );
            }
            return;
        }
        self.compression = next;
        self.sim.send(SimControl::Compression(self.compression));
    }

    /// Leaving the navigation map drops a compression above ×32 to ×32.
    fn limit_compression_off_map(&mut self) {
        if self.map.screen != Some(MapScreen::Navigation)
            && self.compression > MAX_COMPRESSION_OFF_MAP
        {
            self.compression = MAX_COMPRESSION_OFF_MAP;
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
        if code == KeyCode::F12 && self.shift {
            self.markers = !self.markers;
            return;
        }
        if self.crew_key(code) {
            return;
        }
        if let Some(out) = self.map.key(code, self.ctrl, self.shift) {
            self.apply_map(out);
            self.limit_compression_off_map();
            return;
        }
        if self.ctrl {
            // Ctrl+key belongs to the maps; never fall through to the plain-key orders.
            return;
        }
        if self.map.is_open()
            && matches!(code, KeyCode::F2 | KeyCode::F3 | KeyCode::F4 | KeyCode::F12)
        {
            self.map.close();
            self.limit_compression_off_map();
        }
        if !self.map.is_open() && self.attack_key(code) {
            return;
        }
        if let Some(action) = key_action(code, self.shift) {
            self.order(action);
            return;
        }
        match code {
            KeyCode::F1 => self.help = !self.help,
            KeyCode::KeyZ => self.order(Action::SilentRunning(None)),
            KeyCode::KeyH if self.shift => self.order(Action::SonarPing),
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
                        .filter(|u| !u.removed && (u.alive || u.kind != UnitKind::Torpedo))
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
            KeyCode::NumpadAdd | KeyCode::Equal => self.set_compression(true),
            KeyCode::NumpadSubtract | KeyCode::Minus => self.set_compression(false),
            KeyCode::Backspace | KeyCode::Pause => {
                self.paused = !self.paused;
                self.sim.send(SimControl::Pause(self.paused));
            }
            KeyCode::Backslash | KeyCode::NumpadMultiply => self.sound_key(None),
            KeyCode::PageUp if self.shift => self.sound_key(Some(VOLUME_STEP)),
            KeyCode::PageDown if self.shift => self.sound_key(Some(-VOLUME_STEP)),
            _ => self.hud_dirty = false,
        }
    }

    /// The sound keys: mute toggle (`None`) or a master volume step; the result goes to the
    /// message log.
    fn sound_key(&mut self, step: Option<f32>) {
        let Some(sound) = self.sound.as_mut() else {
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
            if let Some(boat) = snap
                .player
                .as_ref()
                .and_then(|p| snap.units.get(p.id.index()))
            {
                self.view.set_eyes(&world.shape(boat));
            }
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
            self.effects.on_events(&p.events);
            self.effects.observe(&p.snapshot);
            if !p.events.is_empty() {
                self.log.extend(&p.events, Some(&p.snapshot));
                self.hud_dirty = true;
            }
            if let Some(sound) = self.sound.as_mut() {
                sound.on_events(&p.events, &p.snapshot);
                sound.speak(&self.log.take_spoken(), &p.snapshot);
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
        // The navigator follows the plotted course whether or not a map is shown.
        let out = self.map.update(&snap);
        self.apply_map(out);
        self.follow_lock(&snap, &poses);
        let player = snap.player.as_ref().map(|p| p.id);
        if let Some(run) = self.running.as_ref() {
            let size = run.window.inner_size();
            self.view.optic_radius = crate::periscope::optic_radius(size.width, size.height);
        }
        let frame = self.view.frame(&poses, player);
        let time = self.shown_time(now);
        if let Some(sound) = self.sound.as_mut() {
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
            sound.update(&audio, dt.unwrap_or(0.0));
        }
        let Some(run) = self.running.as_mut() else {
            return;
        };
        // Models of units that appeared since (e.g. a new class) load on first sight.
        run.world
            .prepare(&mut self.renderer, &self.vfs, &snap.units);
        if let Some(t0) = self.propeller_time {
            self.propellers.advance(&snap.units, time - t0);
        }
        self.propeller_time = Some(time);
        let charges: Vec<_> = snap.depth_charges.iter().map(|c| c.position).collect();
        run.world.draw_list(
            &snap.units,
            &poses,
            &frame,
            self.sea.latest(),
            &DrawOptions {
                markers: self.markers,
                propellers: &self.propellers,
                depth_charges: &charges,
            },
            &mut self.instances,
        );
        let world = &run.world;
        let shape = |u: &opensh_sim::snapshot::UnitView| world.shape(u);
        let wind = self.sea_state.wind.direction * self.sea_state.wind.speed;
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
            shape: &shape,
        });
        effects.with_frame(|f| self.renderer.set_effects(Some(f)));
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
            let mut chart_loading = false;
            let image = if self.map.is_open() {
                // The map covers the 3D view; the HUD (without the optics' reticle) on top.
                let mut view = self.view;
                view.mode = ViewMode::External;
                let (hud_w, hud_h) = crate::map::hud_size(size.width, size.height);
                let hud_image =
                    hud::draw(&HudInput { view: &view, ..hud }, self.help, hud_w, hud_h);
                match self.map.draw(
                    &snap,
                    &self.info,
                    size.width,
                    size.height,
                    Some(MAP_LOAD_BUDGET),
                ) {
                    Some((map, complete)) => {
                        chart_loading = !complete;
                        crate::map::compose(map, &hud_image)
                    }
                    None => hud_image,
                }
            } else {
                self.attack.book.prepare(&self.vfs);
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
            self.renderer.set_overlay(Some(&image));
            self.hud_drawn = Some(now);
            // Chart cells still loading: draw again on the next frame.
            self.hud_dirty = chart_loading;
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
                self.ctrl = false;
            }
            WindowEvent::ModifiersChanged(m) => {
                self.shift = m.state().shift_key();
                self.ctrl = m.state().control_key();
            }
            WindowEvent::KeyboardInput { event, .. } => self.key(event_loop, event),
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
                if self.map.is_open() {
                    self.map.wheel(f64::from(lines));
                } else {
                    self.view.wheel(lines);
                }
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
    let loaded = load_from_args(&vfs, args)?;
    let (mut scenario, own_weather) = (loaded.scenario, loaded.own_weather);
    // The simulation's sea must be the one drawn (same weather, seed and wave parameters).
    let weather = sea::scenario_weather(scenario.weather, own_weather, args.wind);
    let mut sound = GameAudio::open(
        vfs.roots(),
        &audio_output(args, false)?,
        audio_options(args),
        args.seed,
    )?;
    if let Some(s) = sound.as_mut() {
        s.set_weather(weather.wind_speed, weather.precip);
    }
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
    let sim = SimThread::spawn(scenario.state, compression, false, loaded.patrol)?;
    let messages = Messages::load(&vfs);
    let map = MapState::new(&info, Some(&vfs), messages.clone());
    let log = EventLog::new(messages);
    let book = RecognitionBook::load(&vfs);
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
        ctrl: false,
        map,
        attack: AttackUi::new(book),
        buttons: Vec::new(),
        crew: CrewScreen {
            open: args.crew,
            selected: None,
        },
        crew_buttons: Vec::new(),
        effects: EffectsTracker::default(),
        sound,
        propellers: PropellerPhases::default(),
        propeller_time: None,
        markers: args.markers,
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
