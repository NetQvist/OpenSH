//! Window mode: winit event loop, orbit and first-person (fly) cameras, the F1 controls
//! list and the model search (all controls: [`crate::ui::CONTROLS`]).
//!
//! Redraws only on input, and continuously while a movement key is held, an animation plays
//! (`P`, [`crate::anim`]), for a few seconds after any view, light, exposure or model change
//! (the auto-exposure adapts over time) or with `--exit-after-frames`. Fly movement and animation use the
//! real frame time, so speeds are in metres per second and clips play in real time whatever
//! the frame rate. A model chosen in the search loads on a worker
//! thread ([`opensh_app::worker`]); the window stays responsive and the result arrives as a user
//! event, which uploads it and swaps it in. A newer choice supersedes an older one.
//!
//! At sea ([`crate::seascape`]) the sea and effects clock runs in real time and the window
//! redraws continuously (`T` pauses). The wave grids come from a worker thread
//! ([`opensh_app::sea::SeaWorker`]), started the first time the sea is shown; each frame
//! asks for the grids at the clock and draws the newest available, at most one behind.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use glam::Vec3;
use opensh_app::sea::SeaWorker;
use opensh_render::camera::DEFAULT_FOV_Y;
use opensh_render::{
    Camera, DrawInstance, ExposureSettings, FlyCamera, FrameDesc, Lighting, Orbit, Renderer,
    SceneDesc, UploadedScene, WindowSurface,
};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{
    DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

use crate::Args;
use crate::anim::Animator;
use crate::library::{LoadedModel, ModelIndex, ModelLibrary};
use crate::light::Sun;
use crate::light::describe_exposure;
use crate::seascape::{MAX_SPEED_KN, MAX_WIND, SeaView};
use crate::ui::{Search, Ui};
use opensh_app::worker::{Done, LoadWorker};

/// A finished background load, posted to the event loop.
type Loaded = Done<LoadedModel>;

/// Orbit: radians of rotation per pixel of mouse drag.
const DRAG_SPEED: f32 = 0.005;
/// Fly: radians of rotation per pixel of mouse movement.
const LOOK_SPEED: f32 = 0.0025;
/// Fly: arrow-key turn rate in radians per second.
const TURN_RATE: f32 = 1.5;
/// Fly: near plane (metres). Reverse-Z keeps precision with a far plane far away.
const FLY_NEAR: f32 = 0.05;
/// Longest frame time used for one movement step (avoids jumps after a stall).
const MAX_STEP: f32 = 0.1;
/// Longest wait for the first wave grids when the sea is switched on.
const FIRST_SEA_WAIT: Duration = Duration::from_secs(2);
/// Seconds between status-bar updates while an animation plays (the overlay is redrawn on
/// the CPU, so not every frame).
/// Seconds of continued redraws after a change, so the auto-exposure can finish adapting.
const SETTLE_SECONDS: f32 = 4.0;
const ANIM_STATUS_PERIOD: f32 = 0.2;

const MOVE_KEYS: [KeyCode; 14] = [
    KeyCode::KeyW,
    KeyCode::KeyA,
    KeyCode::KeyS,
    KeyCode::KeyD,
    KeyCode::KeyE,
    KeyCode::KeyQ,
    KeyCode::KeyC,
    KeyCode::Space,
    KeyCode::ArrowUp,
    KeyCode::ArrowDown,
    KeyCode::ArrowLeft,
    KeyCode::ArrowRight,
    KeyCode::PageUp,
    KeyCode::PageDown,
];

fn any_moving(keys: &HashSet<KeyCode>) -> bool {
    MOVE_KEYS.iter().any(|k| keys.contains(k))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Orbit,
    Fly,
}

/// Start view parameters from the command line.
#[derive(Debug, Clone, Copy)]
struct StartView {
    yaw: f32,
    pitch: f32,
    distance: Option<f32>,
}

struct Running {
    window: Arc<Window>,
    surface: WindowSurface,
    scene: UploadedScene,
    /// Framed start view (for `R`).
    home: Orbit,
    orbit: Orbit,
    fly: FlyCamera,
    mode: Mode,
    /// Fly base speed in metres per second.
    speed: f32,
}

impl Running {
    fn radius(&self) -> f32 {
        self.scene.bounds.radius().max(1.0)
    }

    fn aspect(&self) -> f32 {
        let size = self.window.inner_size();
        size.width.max(1) as f32 / size.height.max(1) as f32
    }

    /// Frames the current scene and resets both cameras and the fly speed.
    fn reset_view(&mut self, start: StartView) {
        let mut orbit = Orbit::frame(
            self.scene.bounds,
            start.yaw,
            start.pitch,
            DEFAULT_FOV_Y,
            self.aspect(),
        );
        if let Some(d) = start.distance {
            orbit.distance = d;
        }
        self.home = orbit;
        self.go_home();
    }

    fn go_home(&mut self) {
        self.orbit = self.home;
        self.fly = FlyCamera::from_orbit(&self.home);
        self.speed = (self.radius() * 0.5).max(1.0);
    }

    fn update_title(&self) {
        let title = match self.mode {
            Mode::Orbit => "OpenSH viewer: orbit (Tab = fly, F1 = controls)".to_string(),
            Mode::Fly => format!(
                "OpenSH viewer: fly {:.1} m/s, at {:.1} {:.1} {:.1} (Tab = orbit, F1 = controls)",
                self.speed, self.fly.position.x, self.fly.position.y, self.fly.position.z
            ),
        };
        self.window.set_title(&title);
    }

    fn toggle_mode(&mut self) {
        match self.mode {
            Mode::Orbit => {
                self.fly = FlyCamera::from_orbit(&self.orbit);
                self.mode = Mode::Fly;
            }
            Mode::Fly => {
                // Orbit around the point ahead at the old orbit distance: same view.
                self.orbit = self.fly.to_orbit(self.orbit.distance);
                self.mode = Mode::Orbit;
            }
        }
        self.update_title();
    }

    fn camera(&self) -> Camera {
        match self.mode {
            Mode::Orbit => self.orbit.camera(self.radius()),
            Mode::Fly => {
                // Far enough for the scene seen from anywhere near it, at least 20 km.
                let to_centre = (self.fly.position - self.scene.bounds.center()).length();
                let far = (to_centre + 2.0 * self.radius()).max(20_000.0);
                self.fly.camera(FLY_NEAR, far)
            }
        }
    }
}

/// Mouse and keyboard state.
#[derive(Debug, Default)]
struct Input {
    /// The orbit drag (left button) or fly look (left or right button): the cursor hidden
    /// and held at the drag's start, the view turned by raw motion.
    look: opensh_app::drag_look::DragLook,
    last_cursor: Option<PhysicalPosition<f64>>,
    keys: HashSet<KeyCode>,
    ctrl: bool,
    last_step: Option<Instant>,
}

struct App {
    renderer: Renderer,
    desc: Option<SceneDesc>,
    /// Model files for the search.
    index: Option<ModelIndex>,
    /// Loads models off the main thread.
    loader: Option<LoadWorker>,
    /// The newest load requested and not yet applied: (id, path).
    loading: Option<(u64, String)>,
    initial_size: PhysicalSize<u32>,
    start: StartView,
    start_fly: bool,
    running: Option<Running>,
    input: Input,
    ui: Ui,
    /// Sun and background (light keys).
    sun: Sun,
    /// Shadow cascades when shadows are on (`H` toggles).
    shadow_cascades: u32,
    /// Bloom strength when bloom is on (`G` toggles).
    bloom_strength: f32,
    /// Animation playback of the shown model.
    anim: Option<Animator>,
    /// Last animation step and last status-bar update while playing.
    anim_clock: Option<Instant>,
    anim_status_at: Option<Instant>,
    /// The sea, effects and the clock they run on.
    sea: SeaView,
    /// Wave grids worker (started when the sea is first shown) and its seed.
    sea_worker: Option<SeaWorker>,
    sea_seed: u64,
    /// Last step of the sea clock while it runs.
    sea_step: Option<Instant>,
    /// Compensation to restore when `X` switches back from manual to auto.
    auto_compensation: f32,
    /// Start of the previous frame (for the exposure's adaptation time step).
    last_frame: Option<Instant>,
    /// Keep redrawing until then: auto-exposure adapts over time after a change.
    settle_until: Option<Instant>,
    /// Camera, lighting and exposure of the previous frame (to detect changes).
    last_view: Option<(Camera, Lighting, ExposureSettings)>,
    frames: u32,
    exit_after: Option<u32>,
    /// Quiet mode (`opensh_core::quiet`): invisible window, no cursor grab.
    quiet: bool,
    /// Quiet mode: another frame is wanted. An invisible window gets no redraw events
    /// (Windows sends no paint message to it), so `about_to_wait` draws instead.
    quiet_more: bool,
    error: Option<anyhow::Error>,
}

impl App {
    fn fail(&mut self, event_loop: &ActiveEventLoop, e: anyhow::Error) {
        self.error = Some(e);
        event_loop.exit();
    }

    fn start(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let window = Arc::new(
            event_loop.create_window(
                Window::default_attributes()
                    .with_title("OpenSH viewer")
                    .with_inner_size(self.initial_size)
                    .with_visible(!self.quiet)
                    .with_active(!self.quiet),
            )?,
        );
        let size = window.inner_size();
        let surface = self
            .renderer
            .create_surface(window.clone(), size.width, size.height)?;
        let desc = self.desc.take().unwrap_or_default();
        let scene = self.renderer.upload_scene(&desc)?;
        let home = Orbit::frame(scene.bounds, 0.0, 0.0, DEFAULT_FOV_Y, 1.0);
        let mut run = Running {
            window,
            surface,
            scene,
            home,
            orbit: home,
            fly: FlyCamera::from_orbit(&home),
            mode: Mode::Orbit,
            speed: 1.0,
        };
        run.reset_view(self.start);
        if self.start_fly {
            run.toggle_mode();
        }
        run.update_title();
        run.window.request_redraw();
        self.running = Some(run);
        self.ui.anim = self.anim.as_ref().map(Animator::describe);
        self.ui.exposure = describe_exposure(&self.renderer.exposure_settings());
        self.ui.dirty = true;
        if self.quiet {
            eprintln!("quiet mode: the window is invisible");
        } else {
            eprintln!("press F1 in the window for the list of controls");
        }
        Ok(())
    }

    /// Starts (the cursor at its last point) or ends a mouse drag of the view
    /// (`opensh_app::drag_look`; quiet mode never touches the cursor).
    fn set_looking(&mut self, on: bool) {
        if on == self.input.look.active() {
            return;
        }
        if on {
            let at = self.input.last_cursor.map(|p| (p.x, p.y));
            self.input.look.press(at);
        } else {
            self.input.look.cancel();
        }
        if let Some(run) = self.running.as_ref() {
            self.input.look.apply(&run.window);
        }
    }

    /// A drag by pixels (+x right, +y down; never inverted) turns the orbit or fly view.
    fn look_drag(&mut self, dx: f32, dy: f32) {
        let Some(run) = self.running.as_mut() else {
            return;
        };
        match run.mode {
            Mode::Orbit => run.orbit.drag(dx, dy, DRAG_SPEED),
            Mode::Fly => run.fly.drag(dx, dy, LOOK_SPEED),
        }
        run.window.request_redraw();
    }

    /// Applies held movement keys for the time since the last step. Returns true if the
    /// view moved.
    fn step(&mut self) -> bool {
        let now = Instant::now();
        let dt = self
            .input
            .last_step
            .map_or(0.0, |t| (now - t).as_secs_f32().min(MAX_STEP));
        self.input.last_step = Some(now);
        let Some(run) = self.running.as_mut() else {
            return false;
        };
        if run.mode != Mode::Fly || dt == 0.0 {
            return false;
        }
        let keys = &self.input.keys;
        let held = |k: KeyCode| keys.contains(&k);
        let axis = |pos: bool, neg: bool| f32::from(u8::from(pos)) - f32::from(u8::from(neg));
        let forward = axis(held(KeyCode::KeyW), held(KeyCode::KeyS));
        let right = axis(held(KeyCode::KeyD), held(KeyCode::KeyA));
        let up = axis(
            held(KeyCode::KeyE) || held(KeyCode::Space) || held(KeyCode::PageUp),
            held(KeyCode::KeyQ) || held(KeyCode::KeyC) || held(KeyCode::PageDown),
        );
        let turn = axis(held(KeyCode::ArrowLeft), held(KeyCode::ArrowRight));
        let tilt = axis(held(KeyCode::ArrowUp), held(KeyCode::ArrowDown));
        let mut speed = run.speed;
        if held(KeyCode::ShiftLeft) || held(KeyCode::ShiftRight) {
            speed *= 5.0;
        }
        if held(KeyCode::AltLeft) || held(KeyCode::AltRight) {
            speed *= 0.2;
        }
        let d = speed * dt;
        run.fly.translate(forward * d, right * d, up * d);
        run.fly.look(turn * TURN_RATE * dt, tilt * TURN_RATE * dt);
        forward != 0.0 || right != 0.0 || up != 0.0 || turn != 0.0 || tilt != 0.0
    }

    fn key(&mut self, event_loop: &ActiveEventLoop, event: KeyEvent) {
        let code = match event.physical_key {
            PhysicalKey::Code(c) => Some(c),
            PhysicalKey::Unidentified(_) => None,
        };
        if event.state == ElementState::Released {
            if let Some(c) = code {
                self.input.keys.remove(&c);
            }
            return;
        }
        if self.ui.search.is_some() {
            if code == Some(KeyCode::F1) {
                // Help stays reachable; it closes the search.
                self.ui.search = None;
                self.ui.help = true;
                self.ui.dirty = true;
                if let Some(run) = &self.running {
                    run.window.request_redraw();
                }
            } else {
                self.search_key(&event, code);
            }
            return;
        }
        let Some(code) = code else {
            return;
        };
        let was_moving = any_moving(&self.input.keys);
        self.input.keys.insert(code);
        if event.repeat {
            return;
        }
        let slash = code == KeyCode::Slash || event.text.as_deref() == Some("/");
        let Some(run) = self.running.as_mut() else {
            return;
        };
        match code {
            KeyCode::F1 => {
                self.ui.help = !self.ui.help;
                self.ui.dirty = true;
                run.window.request_redraw();
            }
            KeyCode::KeyF if self.input.ctrl => {
                self.open_search();
                self.redraw();
            }
            _ if slash => {
                self.open_search();
                self.redraw();
            }
            KeyCode::Tab | KeyCode::KeyF => {
                run.toggle_mode();
                run.window.request_redraw();
                self.set_looking(false);
            }
            KeyCode::BracketLeft
            | KeyCode::BracketRight
            | KeyCode::Minus
            | KeyCode::Equal
            | KeyCode::KeyB
            | KeyCode::KeyG
            | KeyCode::KeyX
            | KeyCode::Semicolon
            | KeyCode::Quote
            | KeyCode::KeyH => self.render_key(code),
            KeyCode::KeyP | KeyCode::Comma | KeyCode::Period => self.anim_key(code),
            KeyCode::KeyO
            | KeyCode::KeyK
            | KeyCode::KeyL
            | KeyCode::KeyV
            | KeyCode::KeyY
            | KeyCode::KeyT
            | KeyCode::Digit1
            | KeyCode::Digit2
            | KeyCode::Digit3
            | KeyCode::Digit4 => self.sea_key(code),
            KeyCode::KeyR => {
                run.go_home();
                run.update_title();
                run.window.request_redraw();
            }
            KeyCode::Escape => {
                if self.input.look.active() {
                    self.set_looking(false);
                } else if self.ui.help {
                    self.ui.help = false;
                    self.ui.dirty = true;
                    run.window.request_redraw();
                } else {
                    event_loop.exit();
                }
            }
            _ if !was_moving && any_moving(&self.input.keys) => {
                // Start continuous redraws; the step clock starts now.
                self.input.last_step = Some(Instant::now());
                run.window.request_redraw();
            }
            _ => {}
        }
    }

    /// Light, sun and exposure keys: `[` `]` turn the sun, `-` `=` raise it, `B` the sky, `G`
    /// glare, `X` auto exposure, `;` `'` compensation, `H` shadows.
    fn render_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::BracketLeft | KeyCode::BracketRight => {
                let step = if code == KeyCode::BracketLeft {
                    -15.0
                } else {
                    15.0
                };
                self.sun.turn(step);
                self.ui.message = Some((self.sun.describe(), false));
                self.ui.dirty = true;
                self.redraw();
            }
            KeyCode::Minus | KeyCode::Equal => {
                let step = if code == KeyCode::Minus { -5.0 } else { 5.0 };
                self.sun.raise(step);
                self.ui.message = Some((self.sun.describe(), false));
                self.ui.dirty = true;
                self.redraw();
            }
            KeyCode::KeyB => {
                self.sun.toggle_sky();
                self.ui.message = Some((self.sun.describe(), false));
                self.ui.dirty = true;
                self.redraw();
            }
            KeyCode::KeyG => {
                let mut settings = self.renderer.bloom_settings();
                settings.strength = if settings.strength > 0.0 {
                    0.0
                } else {
                    self.bloom_strength
                };
                self.renderer.set_bloom_settings(settings);
                let text = if settings.strength > 0.0 {
                    format!("glare (bloom) on, strength {}", settings.strength)
                } else {
                    "glare (bloom) off".to_string()
                };
                self.ui.message = Some((text, false));
                self.ui.dirty = true;
                self.redraw();
            }
            KeyCode::KeyX => {
                let mut settings = self.renderer.exposure_settings();
                let compensation = settings.compensation_ev;
                settings = if settings.is_auto() {
                    ExposureSettings::MANUAL
                } else {
                    ExposureSettings {
                        compensation_ev: self.auto_compensation,
                        ..ExposureSettings::AUTO
                    }
                };
                if !settings.is_auto() {
                    self.auto_compensation = compensation;
                }
                self.set_exposure(settings);
            }
            KeyCode::Semicolon | KeyCode::Quote => {
                let step = if code == KeyCode::Semicolon {
                    -0.5
                } else {
                    0.5
                };
                let mut settings = self.renderer.exposure_settings();
                if settings.is_auto() {
                    settings.compensation_ev = (settings.compensation_ev + step).clamp(-8.0, 8.0);
                    self.set_exposure(settings);
                } else {
                    self.ui.message = Some(("compensation applies to auto exposure".into(), true));
                    self.ui.dirty = true;
                    self.redraw();
                }
            }
            KeyCode::KeyH => {
                let mut settings = self.renderer.shadow_settings();
                settings.cascades = if settings.cascades > 0 {
                    0
                } else {
                    self.shadow_cascades
                };
                self.renderer.set_shadow_settings(settings);
                let text = if settings.cascades > 0 {
                    format!("shadows on ({} cascades)", settings.cascades)
                } else {
                    "shadows off".to_string()
                };
                self.ui.message = Some((text, false));
                self.ui.dirty = true;
                self.redraw();
            }
            _ => {}
        }
    }

    fn redraw(&self) {
        if let Some(run) = &self.running {
            run.window.request_redraw();
        }
    }

    /// Uploads a finished background load and swaps it in, unless a newer load was
    /// requested since.
    fn loaded(&mut self, done: Loaded) {
        if self.loading.as_ref().map(|(id, _)| *id) != Some(done.id) {
            tracing::debug!("dropping superseded load of {}", done.key);
            return;
        }
        self.loading = None;
        let Some(run) = self.running.as_mut() else {
            return;
        };
        let path = done.key.as_str();
        let uploaded = done.result.and_then(|loaded| {
            let scene = self.renderer.upload_scene(&loaded.scene)?;
            Ok((scene, loaded.anim, loaded.hull, loaded.ground, loaded.sink))
        });
        match uploaded {
            Ok((scene, anim, hull, ground, sink)) => {
                // A sinking ship takes the new model's halves, debris and sprites.
                if let (Some(s), Some(parts)) = (self.sea.sink.as_mut(), sink) {
                    s.parts = parts;
                    s.fire_anchor = hull.fire;
                    self.sea.sprites_applied = false;
                }
                if let Some(g) = self.sea.gunfire.as_mut() {
                    g.set_hull(&hull);
                }
                self.sea.hull = hull;
                self.sea.ground = ground;
                self.sea.hits.clear();
                self.ui.anim = anim.as_ref().map(Animator::describe);
                self.anim = anim;
                self.anim_clock = None;
                self.renderer.reset_exposure();
                self.last_view = None;
                let old = std::mem::replace(&mut run.scene, scene);
                self.renderer.release_scene(old);
                run.reset_view(StartView {
                    distance: None,
                    ..self.start
                });
                run.update_title();
                self.ui.model = path.to_string();
                self.ui.message = None;
            }
            Err(e) => {
                tracing::warn!("{e:#}");
                self.ui.message = Some((format!("{e:#}"), true));
            }
        }
        self.ui.dirty = true;
        run.window.request_redraw();
    }
}

impl ApplicationHandler<Loaded> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_none()
            && let Err(e) = self.start(event_loop)
        {
            self.fail(event_loop, e);
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, done: Loaded) {
        self.loaded(done);
        self.quiet_more = true;
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if !self.quiet {
            return;
        }
        if std::mem::take(&mut self.quiet_more) {
            event_loop.set_control_flow(ControlFlow::Poll);
            self.redraw_requested(event_loop);
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        // Raw mouse motion turns the view of a held drag (not stopped by the screen edge).
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event
            && let Some((dx, dy)) = self.input.look.raw_motion(dx, dy)
        {
            self.look_drag(dx, dy);
            if let Some(run) = self.running.as_ref() {
                self.input.look.apply(&run.window);
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(run) = self.running.as_mut() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                run.surface.resize(&self.renderer, size.width, size.height);
                self.ui.dirty = true;
                run.window.request_redraw();
            }
            WindowEvent::Focused(false) => {
                self.input.keys.clear();
                self.input.ctrl = false;
                self.set_looking(false);
            }
            WindowEvent::CursorLeft { .. } => self.set_looking(false),
            WindowEvent::ModifiersChanged(m) => self.input.ctrl = m.state().control_key(),
            WindowEvent::KeyboardInput { event, .. } => self.key(event_loop, event),
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                match (run.mode, button) {
                    (Mode::Orbit, MouseButton::Left)
                    | (Mode::Fly, MouseButton::Left | MouseButton::Right) => {
                        self.set_looking(pressed)
                    }
                    _ => {}
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                // Without raw motion (quiet mode, a tablet) the cursor's own moves turn it.
                if let Some((dx, dy)) = self.input.look.cursor_moved((position.x, position.y)) {
                    self.look_drag(dx, dy);
                }
                self.input.last_cursor = Some(position);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                if let Some(search) = self.ui.search.as_mut() {
                    search.move_selection(-(lines.round() as isize) * 3);
                    self.ui.dirty = true;
                } else {
                    match run.mode {
                        Mode::Orbit => run.orbit.zoom(0.9f32.powf(lines)),
                        Mode::Fly => {
                            run.speed = (run.speed * 1.25f32.powf(lines)).clamp(0.05, 50_000.0);
                            run.update_title();
                        }
                    }
                }
                run.window.request_redraw();
            }
            WindowEvent::RedrawRequested => self.redraw_requested(event_loop),
            _ => {}
        }
    }
}

mod event_loop;
mod keys;
mod redraw;
mod sea;

pub use event_loop::run;
