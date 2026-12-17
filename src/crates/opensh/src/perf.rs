//! Performance overlay and log (`documentation/game/diagnostics.md`, "Diagnostics";
//! `documentation/game/performance-overlay.md`, "Performance overlay").
//!
//! The window's frame is split into named [`Stage`]s by scope guards ([`scope`]) at the
//! stage boundaries: a guard charges the time since the last boundary to the stage that
//! was running and makes its own stage current until it drops, so nested scopes are
//! counted exclusively and the stages add up to the CPU frame. Off (no overlay, no log), a
//! guard is one relaxed atomic load. The simulation thread reports its tick and snapshot
//! times through atomics ([`sim_clock`], [`sim_ticks`], [`sim_snapshot`]).
//!
//! [`Perf`] keeps the last frames in a ring buffer ([`Ring`]), draws a small panel a few
//! times per second (FPS, frame time mean / 95th percentile / worst over the last seconds
//! with a graph, the stages, GPU time per pass from timestamp queries where the device has
//! them, the simulation's tick time and time compression, draw counts, memory) with the
//! renderer's 2D layer at the top right, and optionally writes one CSV row per frame.

use std::cell::RefCell;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use opensh_render::overlay::{GLYPH, OverlayCanvas};
use opensh_render::{
    FrameStats, GPU_PASSES, GpuTimes, Renderer, UiCommand, UiRect, UiTextureHandle,
};

#[cfg(feature = "spans")]
pub mod spans;

mod format;
mod panel;
mod stages;
mod stats;
use format::*;
pub use stages::*;
pub use stats::*;

/// What the overlay shows besides the frame times: given by the window each frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct Context {
    /// Time compression asked for.
    pub compression: u32,
    /// Time compression achieved.
    pub effective: f64,
    /// The simulation is paused.
    pub paused: bool,
    /// Bytes of the HUD's images on the GPU.
    pub hud_texture_bytes: Option<usize>,
}

/// Memory, sampled once a second.
#[derive(Debug, Clone, Default)]
struct Memory {
    private: Option<usize>,
    gpu: Option<(u64, u64)>,
    /// The largest heap categories (`memtrack` builds): name, bytes.
    heap: Vec<(&'static str, usize)>,
    heap_total: Option<usize>,
}

/// The simulation's rates over the last panel interval.
#[derive(Debug, Clone, Copy, Default)]
struct SimRates {
    tick_ms: f32,
    ticks_per_s: f32,
    snapshot_ms: f32,
}

/// Frames kept (at 240 FPS about 8 s).
const RING: usize = 2048;
/// Frame-time statistics over this many seconds.
const WINDOW_S: f64 = 5.0;
/// Stage means over this many seconds.
const STAGE_WINDOW_S: f64 = 2.0;
/// Panel redraw interval.
const PANEL_INTERVAL: Duration = Duration::from_millis(250);
/// Memory sampling interval.
const MEMORY_INTERVAL: Duration = Duration::from_secs(1);
/// Heap categories listed.
const HEAP_LINES: usize = 6;
/// Panel width in characters.
const COLUMNS: u32 = 40;
/// Frame graph: height in pixels at scale 1 and the time at its top, ms.
const GRAPH_H: u32 = 40;
const GRAPH_MAX_MS: f32 = 50.0;

const TEXT: [u8; 4] = [235, 235, 235, 255];
const DIM: [u8; 4] = [160, 170, 180, 255];
const HEAD: [u8; 4] = [140, 210, 255, 255];
const BACK: [u8; 4] = [8, 12, 18, 200];
const GOOD: [u8; 4] = [90, 210, 110, 255];
const SLOW: [u8; 4] = [235, 200, 70, 255];
const BAD: [u8; 4] = [235, 80, 70, 255];

/// The overlay and the log (see the module documentation).
#[derive(Debug)]
pub struct Perf {
    shown: bool,
    log: Option<BufWriter<File>>,
    origin: Instant,
    frame_start: Option<Instant>,
    /// The main thread's allocations at the frame's start (`memtrack` builds).
    allocs_at_start: (u64, u64),
    frames: Ring<Sample>,
    /// GPU pass times, newest per frame (when the device has timestamp queries).
    gpu: Ring<GpuTimes>,
    last: Option<(Sample, FrameStats)>,
    context: Context,
    next_panel: Instant,
    next_memory: Instant,
    memory: Memory,
    sim: SimRates,
    sim_before: ([u64; 4], Instant),
    /// GPU timing state: `None` not asked yet, else whether the device does it.
    gpu_timing: Option<bool>,
    panel: Option<UiTextureHandle>,
    /// The panel was set on the renderer (needs clearing when hidden).
    panel_set: bool,
    ctrl: bool,
    shift: bool,
}

impl Perf {
    /// The overlay (`shown` at start) and the CSV log (`log`, created here).
    pub fn new(shown: bool, log: Option<&Path>) -> Result<Self> {
        let log = match log {
            Some(p) => {
                if let Some(dir) = p.parent().filter(|d| !d.as_os_str().is_empty()) {
                    std::fs::create_dir_all(dir)
                        .with_context(|| format!("creating {}", dir.display()))?;
                }
                let mut w = BufWriter::new(
                    File::create(p).with_context(|| format!("creating {}", p.display()))?,
                );
                writeln!(w, "{}", csv_header())?;
                Some(w)
            }
            None => None,
        };
        let now = Instant::now();
        let perf = Self {
            shown,
            log,
            origin: now,
            frame_start: None,
            allocs_at_start: (0, 0),
            frames: Ring::new(RING),
            gpu: Ring::new(RING),
            last: None,
            context: Context::default(),
            next_panel: now,
            next_memory: now,
            memory: Memory::default(),
            sim: SimRates::default(),
            sim_before: (sim_counters(), now),
            gpu_timing: None,
            panel: None,
            panel_set: false,
            ctrl: false,
            shift: false,
        };
        ON.store(perf.active(), Ordering::Relaxed);
        Ok(perf)
    }

    /// The overlay shows or the log is written.
    pub fn active(&self) -> bool {
        self.shown || self.log.is_some()
    }

    /// Takes the toggle key (Ctrl+Shift+F12; Ctrl+F8, the help page's "Show current FPS") from a window event; true if it was it (the
    /// event then goes no further). Tracks the modifiers.
    pub fn key(&mut self, event: &winit::event::WindowEvent) -> bool {
        use winit::event::{ElementState, WindowEvent};
        use winit::keyboard::{KeyCode, PhysicalKey};
        match event {
            WindowEvent::ModifiersChanged(m) => {
                self.ctrl = m.state().control_key();
                self.shift = m.state().shift_key();
                false
            }
            WindowEvent::KeyboardInput { event, .. }
                if self.ctrl
                    && event.physical_key
                        == PhysicalKey::Code(if self.shift {
                            KeyCode::F12
                        } else {
                            KeyCode::F8
                        }) =>
            {
                if event.state == ElementState::Pressed && !event.repeat {
                    self.toggle();
                }
                true
            }
            _ => false,
        }
    }

    /// Shows or hides the overlay.
    pub fn toggle(&mut self) {
        self.shown = !self.shown;
        self.next_panel = Instant::now();
        ON.store(self.active(), Ordering::Relaxed);
        tracing::info!(
            "performance overlay {}",
            if self.shown { "on" } else { "off" }
        );
    }

    /// Starts a frame: the stage clock and the frame interval.
    pub fn begin_frame(&mut self) {
        if !self.active() {
            self.frame_start = None;
            return;
        }
        let now = Instant::now();
        lap_reset(now);
        self.allocs_at_start = opensh_memtrack::thread_allocations();
        // What wgpu did between frames (the event loop's own work) is not this frame's.
        let _ = WgpuWork::take();
        #[cfg(feature = "spans")]
        spans::mark_frame_thread();
        if let Some(prev) = self.frame_start.replace(now) {
            // The previous frame's interval ends here.
            if let Some((s, _)) = self.last.as_mut() {
                s.interval = (now - prev).as_secs_f32() * 1e3;
            }
        }
    }

    /// Ends a frame: records it, writes the log row, and redraws the panel when due
    /// (`width`×`height`: the output).
    pub fn end_frame(&mut self, renderer: &mut Renderer, context: Context, (w, h): (u32, u32)) {
        if !self.active() {
            self.hide(renderer, (w, h));
            return;
        }
        if self.gpu_timing.is_none() {
            let ok = renderer.set_gpu_timing(true);
            if !ok {
                tracing::info!("GPU pass timing: the device has no timestamp queries");
            }
            self.gpu_timing = Some(ok);
        }
        let Some(start) = self.frame_start else {
            return;
        };
        let now = Instant::now();
        let made = opensh_memtrack::thread_allocations();
        let wgpu = WgpuWork::take();
        // The frame before this one is complete now (its interval was set at our start).
        if let Some((s, stats)) = self.last.take()
            && s.interval > 0.0
        {
            self.frames.push(s);
            self.write_row(&s, &stats);
        }
        let (stages, stage_allocs) = lap_take(now);
        let stats = renderer.last_frame_stats();
        let mut sample = Sample {
            at: (start - self.origin).as_secs_f64(),
            cpu: (now - start).as_secs_f32() * 1e3,
            acquire: stats.acquire_micros as f32 / 1e3,
            encode: stats.cpu_micros as f32 / 1e3,
            present: stats.present_micros as f32 / 1e3,
            submit: stats.submit_micros as f32 / 1e3,
            finish: stats.finish_micros as f32 / 1e3,
            allocs: made.0.saturating_sub(self.allocs_at_start.0) as u32,
            alloc_kb: made.1.saturating_sub(self.allocs_at_start.1) as f32 / 1024.0,
            wgpu,
            ..Sample::default()
        };
        for (d, s) in sample.stages.iter_mut().zip(stages) {
            *d = s.as_secs_f32() * 1e3;
        }
        for (d, n) in sample.stage_allocs.iter_mut().zip(stage_allocs) {
            *d = n as u32;
        }
        self.last = Some((sample, stats));
        if let Some(g) = renderer.gpu_times() {
            self.gpu.push(g);
        }
        self.context = context;
        if now >= self.next_memory {
            self.next_memory = now + MEMORY_INTERVAL;
            self.memory = sample_memory(renderer);
        }
        if now >= self.next_panel {
            self.next_panel = now + PANEL_INTERVAL;
            self.update_sim(now);
            if self.shown {
                self.show(renderer, (w, h));
            } else {
                self.hide(renderer, (w, h));
            }
        }
    }

    fn update_sim(&mut self, now: Instant) {
        let c = sim_counters();
        let (b, t0) = self.sim_before;
        let dt = (now - t0).as_secs_f32().max(1e-3);
        let ticks = c[0] - b[0];
        let snaps = c[2] - b[2];
        self.sim = SimRates {
            tick_ms: if ticks > 0 {
                (c[1] - b[1]) as f32 / ticks as f32 / 1e6
            } else {
                0.0
            },
            ticks_per_s: ticks as f32 / dt,
            snapshot_ms: if snaps > 0 {
                (c[3] - b[3]) as f32 / snaps as f32 / 1e6
            } else {
                0.0
            },
        };
        self.sim_before = (c, now);
    }

    fn hide(&mut self, renderer: &mut Renderer, (w, h): (u32, u32)) {
        if let Some(t) = self.panel.take() {
            renderer.remove_ui_texture(t);
        }
        if self.panel_set {
            self.panel_set = false;
            if let Err(e) = renderer.set_ui_top(w.max(1), h.max(1), &[]) {
                tracing::warn!("performance overlay: {e}");
            }
        }
        if !self.active() && self.gpu_timing.take() == Some(true) {
            renderer.set_gpu_timing(false);
        }
    }

    fn show(&mut self, renderer: &mut Renderer, (w, h): (u32, u32)) {
        let canvas = self.draw(scale_for(h));
        let image = canvas.image();
        let level = opensh_render::mipmap::MipLevel {
            width: image.width,
            height: image.height,
            pixels: image.pixels.clone(),
        };
        let texture = match renderer.add_ui_texture(std::slice::from_ref(&level)) {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!("performance overlay: {e}");
                return;
            }
        };
        if let Some(old) = self.panel.replace(texture) {
            renderer.remove_ui_texture(old);
        }
        let (pw, ph) = (image.width as f32, image.height as f32);
        let margin = 4.0 * scale_for(h) as f32;
        let x = (w as f32 - pw - margin).max(0.0).round();
        let command = UiCommand::Image {
            texture,
            src: UiRect::new(0.0, 0.0, pw, ph),
            dst: UiRect::new(x, margin, pw, ph),
            tint: [255; 4],
            clip: None,
        };
        match renderer.set_ui_top(w.max(1), h.max(1), &[command]) {
            Ok(()) => self.panel_set = true,
            Err(e) => tracing::warn!("performance overlay: {e}"),
        }
    }

    /// The frames of the last `seconds` (newest first).
    fn recent(&self, seconds: f64) -> impl Iterator<Item = Sample> + '_ {
        let newest = self.frames.newest().next().map_or(0.0, |s| s.at);
        self.frames
            .newest()
            .take_while(move |s| newest - s.at <= seconds)
    }

    fn write_row(&mut self, s: &Sample, st: &FrameStats) {
        let Some(w) = self.log.as_mut() else {
            return;
        };
        let g = self.gpu.newest().next();
        let mut row = format!("{:.4},{:.3},{:.3}", s.at, s.interval, s.cpu);
        for stage in Stage::ALL {
            row.push_str(&format!(",{:.3}", s.stages[stage.index()]));
        }
        row.push_str(&format!(
            ",{:.3},{:.3},{:.3},{:.3}",
            s.acquire, s.encode, s.present, s.submit
        ));
        for k in 0..GPU_PASSES.len() {
            match g {
                Some(g) => row.push_str(&format!(",{:.3}", g.passes[k])),
                None => row.push(','),
            }
        }
        match g {
            Some(g) => row.push_str(&format!(",{:.3}", g.total)),
            None => row.push(','),
        }
        let c = &self.context;
        let m = &self.memory;
        row.push_str(&format!(
            ",{},{},{},{},{},{},{:.4},{:.0},{:.4},{},{:.2},{},{},{},{},{}",
            st.draw_calls,
            st.instances,
            st.triangles,
            st.shadow_draw_calls,
            st.ui_draw_calls,
            st.effect_particles,
            self.sim.tick_ms,
            self.sim.ticks_per_s,
            self.sim.snapshot_ms,
            c.compression,
            c.effective,
            u8::from(c.paused),
            opt_mb(m.private.map(|b| b as u64)).trim(),
            opt_mb(m.gpu.map(|g| g.0)).trim(),
            opt_mb(m.gpu.map(|g| g.1)).trim(),
            opt_mb(c.hud_texture_bytes.map(|b| b as u64)).trim(),
        ));
        let x = &s.wgpu;
        row.push_str(&format!(
            ",{:.3},{},{},{},{:.1},{},{},{},{},{},{},{:.3},{:.3}",
            s.finish,
            st.reflection_draw_calls,
            st.terrain_tiles,
            s.allocs,
            s.alloc_kb,
            x.writes,
            x.buffers,
            x.textures,
            x.bind_groups,
            x.pipelines,
            x.shaders,
            x.create_ms,
            x.maintain_ms,
        ));
        for stage in Stage::ALL {
            row.push_str(&format!(",{}", s.stage_allocs[stage.index()]));
        }
        if writeln!(w, "{row}").is_err() {
            tracing::warn!("performance log: write failed; logging stops");
            self.log = None;
            ON.store(self.active(), Ordering::Relaxed);
        }
    }
}

impl Drop for Perf {
    fn drop(&mut self) {
        if let Some(w) = self.log.as_mut() {
            let _ = w.flush();
        }
        ON.store(false, Ordering::Relaxed);
    }
}

/// The CSV header (columns of [`Perf`]'s rows; times in ms, memory in MB).
pub fn csv_header() -> String {
    let mut h = String::from("time_s,frame_ms,cpu_ms");
    for stage in Stage::ALL {
        h.push_str(&format!(",{}_ms", stage.name()));
    }
    h.push_str(",gpu_wait_ms,encode_ms,present_ms,submit_ms");
    for p in GPU_PASSES {
        h.push_str(&format!(",gpu_{p}_ms"));
    }
    h.push_str(
        ",gpu_total_ms,draw_calls,instances,triangles,shadow_draw_calls,ui_draw_calls,\
         particles,sim_tick_ms,sim_ticks_per_s,sim_snapshot_ms,compression,effective,paused,\
         private_mb,gpu_allocated_mb,gpu_reserved_mb,hud_textures_mb,finish_ms,\
         reflection_draw_calls,terrain_tiles,allocs,alloc_kb,wgpu_writes,wgpu_buffers,\
         wgpu_textures,wgpu_bind_groups,wgpu_pipelines,wgpu_shaders,wgpu_create_ms,\
         wgpu_maintain_ms",
    );
    for stage in Stage::ALL {
        h.push_str(&format!(",{}_allocs", stage.name()));
    }
    h
}

/// Font scale for an output `height` pixels high: 1 up to 1439 lines, then 2.
pub fn scale_for(height: u32) -> u32 {
    if height >= 1440 { 2 } else { 1 }
}

/// Headless still with the overlay (`--perf-overlay` with `--screenshot`): renders
/// `frames` frames of `desc` to measure them, then the still with the panel over it.
pub fn headless_still(
    renderer: &mut Renderer,
    desc: &opensh_render::FrameDesc<'_>,
    (width, height): (u32, u32),
    context: Context,
    frames: u32,
) -> Result<opensh_render::RgbaImage> {
    let mut perf = Perf::new(true, None)?;
    // Warm-up and measurement frames; the last ones also deliver the GPU times.
    for _ in 0..frames.max(2) {
        perf.begin_frame();
        {
            let _p = scope(Stage::Render);
            renderer.render_image(desc, width, height)?;
        }
        perf.next_panel = Instant::now() + Duration::from_secs(3600);
        perf.end_frame(renderer, context, (width, height));
    }
    perf.begin_frame();
    perf.update_sim(Instant::now());
    perf.show(renderer, (width, height));
    let image = renderer.render_image(desc, width, height)?;
    perf.hide(renderer, (width, height));
    Ok(image)
}

#[cfg(test)]
mod tests;
