//! Window mode: winit event loop, orbit camera on mouse drag / wheel. Redraws only on input
//! (or every frame with `--exit-after-frames`).

use std::sync::Arc;

use anyhow::Result;
use opensh_render::{Orbit, Renderer, SceneDesc, UploadedScene, WindowSurface};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

use crate::Args;

/// Radians of rotation per pixel of mouse drag.
const DRAG_SPEED: f32 = 0.005;

struct Running {
    window: Arc<Window>,
    surface: WindowSurface,
    scene: UploadedScene,
    orbit: Orbit,
}

struct App {
    renderer: Renderer,
    desc: SceneDesc,
    initial_size: PhysicalSize<u32>,
    yaw_pitch_distance: (f32, f32, Option<f32>),
    running: Option<Running>,
    dragging: bool,
    last_cursor: Option<PhysicalPosition<f64>>,
    frames: u32,
    exit_after: Option<u32>,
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
                    .with_inner_size(self.initial_size),
            )?,
        );
        let size = window.inner_size();
        let surface = self
            .renderer
            .create_surface(window.clone(), size.width, size.height)?;
        let scene = self.renderer.upload_scene(&self.desc)?;
        let (yaw, pitch, distance) = self.yaw_pitch_distance;
        let aspect = size.width.max(1) as f32 / size.height.max(1) as f32;
        let mut orbit = Orbit::frame(
            scene.bounds,
            yaw,
            pitch,
            opensh_render::camera::DEFAULT_FOV_Y,
            aspect,
        );
        if let Some(d) = distance {
            orbit.distance = d;
        }
        window.request_redraw();
        self.running = Some(Running {
            window,
            surface,
            scene,
            orbit,
        });
        Ok(())
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_none()
            && let Err(e) = self.start(event_loop)
        {
            self.fail(event_loop, e);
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
                run.window.request_redraw();
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                self.dragging = state == ElementState::Pressed;
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.dragging
                    && let Some(last) = self.last_cursor
                {
                    let dx = (position.x - last.x) as f32;
                    let dy = (position.y - last.y) as f32;
                    run.orbit.rotate(-dx * DRAG_SPEED, dy * DRAG_SPEED);
                    run.window.request_redraw();
                }
                self.last_cursor = Some(position);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                run.orbit.zoom(0.9f32.powf(lines));
                run.window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                let camera = run.orbit.camera(run.scene.bounds.radius());
                let frame = run.scene.frame(camera);
                if let Err(e) = self.renderer.render_to_surface(&mut run.surface, &frame) {
                    self.fail(event_loop, e.into());
                    return;
                }
                self.frames += 1;
                if let Some(n) = self.exit_after {
                    if self.frames >= n {
                        println!("presented {} frames", self.frames);
                        event_loop.exit();
                    } else {
                        run.window.request_redraw();
                    }
                }
            }
            _ => {}
        }
    }
}

/// Opens the window and runs until it is closed.
pub fn run(args: &Args, renderer: Renderer, desc: SceneDesc) -> Result<()> {
    let event_loop = EventLoop::new()?;
    let mut app = App {
        renderer,
        desc,
        initial_size: PhysicalSize::new(args.width, args.height),
        yaw_pitch_distance: (
            args.yaw.to_radians(),
            args.pitch.to_radians(),
            args.distance,
        ),
        running: None,
        dragging: false,
        last_cursor: None,
        frames: 0,
        exit_after: args.exit_after_frames,
        error: None,
    };
    event_loop.run_app(&mut app)?;
    match app.error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}
