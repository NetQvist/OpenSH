//! The front-end menus in a window (GPU backend): click through main menu, single
//! missions, difficulty, options, video, sound, credits; the actions the game would get
//! are printed. Escape goes back (or answers the message box).
//!
//! ```text
//! cargo run --release -p opensh-ui --example frontend -- --data ../assets/stock
//! ```
//!
//! Quiet mode (`OPENSH_QUIET=1` or `--quiet`): the window is invisible and unfocused.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
use opensh_render::{BackendChoice, Renderer, WindowSurface};
use opensh_ui::Ui;
use opensh_ui::gpu::GpuUi;
use opensh_ui::placement::Viewport;
use opensh_ui::screens::frontend::MainMenu;
use opensh_ui::screens::{Action, Input, ScreenStack};
use opensh_ui::state::Key;
use opensh_ui::tree::CanvasPolicy;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key as WKey, NamedKey};
use winit::window::{Window, WindowId};

// Shared with the real-data tests: realism presets from the simulation, mission list.
#[path = "../tests/it/common/data.rs"]
#[allow(dead_code)] // the test-only helpers
mod data;

#[derive(Parser, Debug)]
struct Args {
    /// Data root(s), later ones overlay earlier ones (default: OPENSH_DATA).
    #[arg(long)]
    data: Vec<PathBuf>,
    /// Menu language (`en`, `de`, `fr`).
    #[arg(long, default_value = "en")]
    lang: String,
    /// Window width.
    #[arg(long, default_value_t = 1600)]
    width: u32,
    /// Window height.
    #[arg(long, default_value_t = 900)]
    height: u32,
    /// Quiet mode (also `OPENSH_QUIET=1`): an invisible, unfocused window.
    #[arg(long)]
    quiet: bool,
}

struct Running {
    window: Arc<Window>,
    surface: WindowSurface,
}

struct App {
    renderer: Renderer,
    ui: Ui,
    stack: ScreenStack,
    gpu: GpuUi,
    size: PhysicalSize<u32>,
    /// Quiet mode (`opensh_core::quiet`): an invisible, unfocused window.
    quiet: bool,
    running: Option<Running>,
    start: std::time::Instant,
    last: f32,
    cursor: (f32, f32),
    error: Option<anyhow::Error>,
}

impl App {
    fn input(&mut self, event_loop: &ActiveEventLoop, input: Input) {
        for action in self.stack.handle(&mut self.ui, input) {
            println!("action: {action:?}");
            if action == Action::Quit {
                event_loop.exit();
            }
        }
        if let Some(run) = &self.running {
            run.window.request_redraw();
        }
    }

    fn redraw(&mut self) -> Result<()> {
        let Some(run) = self.running.as_mut() else {
            return Ok(());
        };
        let now = self.start.elapsed().as_secs_f32();
        let dt = now - self.last;
        self.last = now;
        let _ = self.stack.handle(&mut self.ui, Input::Tick(dt));
        let (w, h) = (self.size.width.max(1), self.size.height.max(1));
        let list = self.stack.draw(&mut self.ui, Viewport::new(w, h));
        self.gpu.set_over(
            &mut self.renderer,
            &list,
            &self.ui.textures,
            w,
            h,
            Some([0, 0, 0]),
        )?;
        self.renderer
            .render_to_surface(&mut run.surface, &opensh_render::ui2d::blank_frame())?;
        // The ticker scrolls: keep drawing.
        run.window.request_redraw();
        Ok(())
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }
        let made = event_loop
            .create_window(
                Window::default_attributes()
                    .with_title("OpenSH front end")
                    .with_inner_size(self.size)
                    .with_visible(!self.quiet)
                    .with_active(!self.quiet),
            )
            .map_err(anyhow::Error::from)
            .and_then(|window| {
                let window = Arc::new(window);
                let size = window.inner_size();
                let surface =
                    self.renderer
                        .create_surface(window.clone(), size.width, size.height)?;
                self.size = size;
                Ok(Running { window, surface })
            });
        match made {
            Ok(run) => {
                run.window.request_redraw();
                self.running = Some(run);
            }
            Err(e) => {
                self.error = Some(e);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                self.size = size;
                if let Some(run) = self.running.as_mut() {
                    run.surface.resize(&self.renderer, size.width, size.height);
                    run.window.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                let (x, y) = self.cursor;
                self.input(event_loop, Input::PointerMoved { x, y });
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
                self.input(event_loop, input);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y.round() as i32,
                    MouseScrollDelta::PixelDelta(p) => -(p.y / 40.0).round() as i32,
                };
                let (x, y) = self.cursor;
                self.input(event_loop, Input::Wheel { x, y, lines });
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key,
                        state: ElementState::Pressed,
                        text,
                        ..
                    },
                ..
            } => match ui_key(&logical_key) {
                Some(k) => self.input(event_loop, Input::Key(k)),
                None => {
                    if let Some(t) = text.filter(|t| !t.chars().any(char::is_control)) {
                        self.input(event_loop, Input::Text(t.to_string()));
                    }
                }
            },
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.redraw() {
                    self.error = Some(e);
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    /// Quiet mode: an invisible window gets no redraw events (Windows sends no paint
    /// message to it), so the frames are drawn here.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if !self.quiet || self.running.is_none() {
            return;
        }
        event_loop.set_control_flow(ControlFlow::Poll);
        if let Err(e) = self.redraw() {
            self.error = Some(e);
            event_loop.exit();
        }
    }
}

/// The interface key of a key press (the game window's table: `opensh` `window/input.rs`).
fn ui_key(key: &WKey) -> Option<Key> {
    Some(match key {
        WKey::Named(NamedKey::Escape) => Key::Escape,
        WKey::Named(NamedKey::Enter) => Key::Enter,
        WKey::Named(NamedKey::Backspace) => Key::Backspace,
        WKey::Named(NamedKey::ArrowUp) => Key::Up,
        WKey::Named(NamedKey::ArrowDown) => Key::Down,
        WKey::Named(NamedKey::ArrowLeft) => Key::Left,
        WKey::Named(NamedKey::ArrowRight) => Key::Right,
        WKey::Named(NamedKey::PageUp) => Key::PageUp,
        WKey::Named(NamedKey::PageDown) => Key::PageDown,
        WKey::Named(NamedKey::Home) => Key::Home,
        WKey::Named(NamedKey::End) => Key::End,
        WKey::Named(NamedKey::Tab) => Key::Tab,
        _ => return None,
    })
}

fn main() -> Result<()> {
    opensh_app::logging::init_logging(true);
    let args = Args::parse();
    let vfs = opensh_app::data::open_vfs(&args.data)?;
    let data = data::front_end_data(&vfs, &args.lang);
    println!(
        "{} single missions, realism {} %",
        data.missions.len(),
        data.realism.percentage(&data.settings.realism)
    );
    let mut ui = Ui::load(vfs, &args.lang, CanvasPolicy::Auto)?;
    let stack = ScreenStack::new(&mut ui, data, Box::new(MainMenu));
    let renderer = Renderer::new(opensh_app::options::renderer_options(
        BackendChoice::default(),
        1,
    ))?;
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App {
        renderer,
        ui,
        stack,
        gpu: GpuUi::default(),
        size: PhysicalSize::new(args.width, args.height),
        quiet: args.quiet || opensh_core::quiet::from_env(),
        running: None,
        start: std::time::Instant::now(),
        last: 0.0,
        cursor: (0.0, 0.0),
        error: None,
    };
    event_loop.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}
