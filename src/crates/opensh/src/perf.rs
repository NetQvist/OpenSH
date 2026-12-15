//! Performance overlay and log (`documentation/architecture.md`, "Diagnostics";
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

/// A stage of the window frame (CPU time on the main thread).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Not in a named stage.
    Other,
    /// Taking the simulation's snapshots and events, script orders.
    Sim,
    /// Filling and drawing the HUD's draw list.
    HudBuild,
    /// Sound update.
    Audio,
    /// Unit models, ships, guns, crews and the draw list.
    World,
    /// Terrain tiles and harbours.
    Land,
    /// Wakes, smoke and other effects.
    Effects,
    /// Wave grids to the GPU.
    Sea,
    /// The HUD to the renderer (screens under it included).
    HudUpload,
    /// The map image (inside the HUD upload when a map is open).
    Map,
    /// Rendering and presenting (split further by the renderer's counters).
    Render,
}

/// Number of stages.
pub const STAGES: usize = 11;

impl Stage {
    /// All stages, in display order.
    pub const ALL: [Stage; STAGES] = [
        Stage::Sim,
        Stage::HudBuild,
        Stage::Audio,
        Stage::World,
        Stage::Land,
        Stage::Effects,
        Stage::Sea,
        Stage::HudUpload,
        Stage::Map,
        Stage::Render,
        Stage::Other,
    ];

    /// Short name (panel and CSV column).
    pub fn name(self) -> &'static str {
        match self {
            Stage::Other => "other",
            Stage::Sim => "sim",
            Stage::HudBuild => "hud_build",
            Stage::Audio => "audio",
            Stage::World => "world",
            Stage::Land => "land",
            Stage::Effects => "effects",
            Stage::Sea => "sea",
            Stage::HudUpload => "hud_upload",
            Stage::Map => "map",
            Stage::Render => "render",
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// Timing is on (overlay shown or log written).
static ON: AtomicBool = AtomicBool::new(false);

/// The stage clock of the main thread.
#[derive(Debug)]
struct Lap {
    current: Stage,
    since: Instant,
    acc: [Duration; STAGES],
    /// The thread's allocation count at `since` and the allocations per stage
    /// (`memtrack` builds; zero otherwise).
    made: u64,
    allocs: [u64; STAGES],
}

impl Lap {
    fn charge(&mut self, now: Instant) {
        self.acc[self.current.index()] += now.saturating_duration_since(self.since);
        self.since = now;
        let made = opensh_memtrack::thread_allocations().0;
        self.allocs[self.current.index()] += made.saturating_sub(self.made);
        self.made = made;
    }
}

thread_local! {
    static LAP: RefCell<Lap> = RefCell::new(Lap {
        current: Stage::Other,
        since: Instant::now(),
        acc: [Duration::ZERO; STAGES],
        made: 0,
        allocs: [0; STAGES],
    });
}

/// Guard of a [`scope`]: the stage runs until it drops.
#[derive(Debug)]
#[must_use = "the stage ends when the guard drops"]
pub struct Scope {
    previous: Option<Stage>,
}

/// Starts `stage` on this thread until the guard drops (nothing when timing is off).
pub fn scope(stage: Stage) -> Scope {
    scope_when(ON.load(Ordering::Relaxed), stage)
}

fn scope_when(on: bool, stage: Stage) -> Scope {
    if !on {
        return Scope { previous: None };
    }
    let previous = LAP.with_borrow_mut(|l| {
        l.charge(Instant::now());
        std::mem::replace(&mut l.current, stage)
    });
    Scope {
        previous: Some(previous),
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        if let Some(p) = self.previous {
            LAP.with_borrow_mut(|l| {
                l.charge(Instant::now());
                l.current = p;
            });
        }
    }
}

/// Restarts the stage clock (frame start).
fn lap_reset(now: Instant) {
    LAP.with_borrow_mut(|l| {
        l.current = Stage::Other;
        l.since = now;
        l.acc = [Duration::ZERO; STAGES];
        l.made = opensh_memtrack::thread_allocations().0;
        l.allocs = [0; STAGES];
    });
}

/// Ends the frame: the time and the allocations per stage.
fn lap_take(now: Instant) -> ([Duration; STAGES], [u64; STAGES]) {
    LAP.with_borrow_mut(|l| {
        l.charge(now);
        (l.acc, l.allocs)
    })
}

static SIM_TICKS: AtomicU64 = AtomicU64::new(0);
static SIM_TICK_NS: AtomicU64 = AtomicU64::new(0);
static SIM_SNAPSHOTS: AtomicU64 = AtomicU64::new(0);
static SIM_SNAPSHOT_NS: AtomicU64 = AtomicU64::new(0);

/// The simulation thread's clock for a batch of ticks or a snapshot (`None` when off).
pub fn sim_clock() -> Option<Instant> {
    ON.load(Ordering::Relaxed).then(Instant::now)
}

/// The simulation ran `ticks` ticks since `start` (from [`sim_clock`]).
pub fn sim_ticks(start: Option<Instant>, ticks: u64) {
    if let Some(t) = start
        && ticks > 0
    {
        SIM_TICKS.fetch_add(ticks, Ordering::Relaxed);
        SIM_TICK_NS.fetch_add(t.elapsed().as_nanos() as u64, Ordering::Relaxed);
    }
}

/// The simulation captured and sent a snapshot since `start`.
pub fn sim_snapshot(start: Option<Instant>) {
    if let Some(t) = start {
        SIM_SNAPSHOTS.fetch_add(1, Ordering::Relaxed);
        SIM_SNAPSHOT_NS.fetch_add(t.elapsed().as_nanos() as u64, Ordering::Relaxed);
    }
}

fn sim_counters() -> [u64; 4] {
    [
        SIM_TICKS.load(Ordering::Relaxed),
        SIM_TICK_NS.load(Ordering::Relaxed),
        SIM_SNAPSHOTS.load(Ordering::Relaxed),
        SIM_SNAPSHOT_NS.load(Ordering::Relaxed),
    ]
}

/// A fixed-capacity ring buffer; the oldest entry is overwritten when full.
#[derive(Debug, Clone)]
pub struct Ring<T> {
    items: Vec<T>,
    capacity: usize,
    /// Next write position once full.
    head: usize,
}

impl<T: Copy> Ring<T> {
    /// An empty ring for `capacity` (at least 1) entries.
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            items: Vec::with_capacity(capacity),
            capacity,
            head: 0,
        }
    }

    /// Adds an entry.
    pub fn push(&mut self, item: T) {
        if self.items.len() < self.capacity {
            self.items.push(item);
        } else {
            self.items[self.head] = item;
            self.head = (self.head + 1) % self.capacity;
        }
    }

    /// Entries held.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// No entries.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The entries, newest first.
    pub fn newest(&self) -> impl Iterator<Item = T> + '_ {
        // Before `head`: the newest (written since the last wrap); from it: older ones.
        let (newer, older) = self.items.split_at(self.head);
        newer.iter().rev().chain(older.iter().rev()).copied()
    }
}

/// Mean, 95th percentile and worst of some values.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Summary {
    /// Values.
    pub count: usize,
    /// Mean.
    pub mean: f32,
    /// 95th percentile (nearest rank).
    pub p95: f32,
    /// Largest.
    pub max: f32,
}

/// The [`Summary`] of `values` (all zero when empty).
pub fn summarize(values: impl IntoIterator<Item = f32>) -> Summary {
    let mut v: Vec<f32> = values.into_iter().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return Summary::default();
    }
    v.sort_by(f32::total_cmp);
    let n = v.len();
    let rank = (n * 95).div_ceil(100).clamp(1, n);
    Summary {
        count: n,
        mean: v.iter().sum::<f32>() / n as f32,
        p95: v[rank - 1],
        max: v[n - 1],
    }
}

/// One frame's measurements (times in ms).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sample {
    /// Seconds since the overlay started at the frame's start.
    pub at: f64,
    /// Start to start of the previous frame (what the player sees).
    pub interval: f32,
    /// CPU time of the frame on the main thread.
    pub cpu: f32,
    /// Per [`Stage`] (indexed by the enum's order).
    pub stages: [f32; STAGES],
    /// Waiting for the swap-chain image, recording, submitting and presenting.
    pub acquire: f32,
    /// Recording the main view (renderer's `cpu_micros`).
    pub encode: f32,
    /// Submitting and presenting.
    pub present: f32,
    /// The submission alone (part of [`Self::present`]).
    pub submit: f32,
    /// Finishing the command encoder (part of [`Self::present`], before the submission).
    pub finish: f32,
    /// Heap allocations on the main thread in the frame (`memtrack` builds; zero
    /// otherwise).
    pub allocs: u32,
    /// Their kilobytes.
    pub alloc_kb: f32,
    /// The allocations per [`Stage`].
    pub stage_allocs: [u32; STAGES],
    /// wgpu's work in the frame (`spans` builds; zero otherwise).
    pub wgpu: WgpuWork,
}

/// wgpu's work in a frame, counted from its profiling spans in `spans` builds
/// ([`spans::Totals`]; all zero in other builds).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WgpuWork {
    /// Queued writes (each a new staging buffer).
    pub writes: u32,
    /// Buffers created.
    pub buffers: u32,
    /// Textures created.
    pub textures: u32,
    /// Bind groups created.
    pub bind_groups: u32,
    /// Pipelines created.
    pub pipelines: u32,
    /// Shader modules created.
    pub shaders: u32,
    /// Time creating them, ms.
    pub create_ms: f32,
    /// The device's maintenance, ms.
    pub maintain_ms: f32,
}

impl WgpuWork {
    /// This frame's totals so far (and starts the next frame's).
    fn take() -> Self {
        #[cfg(feature = "spans")]
        {
            let t = spans::take();
            Self {
                writes: t.writes,
                buffers: t.buffers,
                textures: t.textures,
                bind_groups: t.bind_groups,
                pipelines: t.pipelines,
                shaders: t.shaders,
                create_ms: t.create_ms,
                maintain_ms: t.maintain_ms,
            }
        }
        #[cfg(not(feature = "spans"))]
        Self::default()
    }
}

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

    /// Takes the toggle key (Ctrl+Shift+F12) from a window event; true if it was it (the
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
                if event.physical_key == PhysicalKey::Code(KeyCode::F12)
                    && self.ctrl
                    && self.shift =>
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

    /// Draws the panel at font `scale`.
    pub fn draw(&self, scale: u32) -> OverlayCanvas {
        let mut lines: Vec<(String, [u8; 4])> = Vec::new();
        let mut line = |text: String, color: [u8; 4]| lines.push((text, color));
        let frames = summarize(self.recent(WINDOW_S).map(|s| s.interval));
        let fps = if frames.mean > 0.0 {
            1e3 / frames.mean
        } else {
            0.0
        };
        line("PERFORMANCE  Ctrl+Shift+F12".into(), HEAD);
        line(
            format!("FPS {fps:6.1}   frame {:6.2} ms", frames.mean),
            TEXT,
        );
        line(
            format!(
                "{:.0}s: 95th {:5.1}  worst {:5.1} ms",
                WINDOW_S, frames.p95, frames.max
            ),
            DIM,
        );
        let graph_at = lines.len();
        // The graph's place.
        let graph_lines = GRAPH_H.div_ceil(GLYPH + 2);
        for _ in 0..graph_lines {
            lines.push((String::new(), TEXT));
        }
        let mut line = |text: String, color: [u8; 4]| lines.push((text, color));
        let recent: Vec<Sample> = self.recent(STAGE_WINDOW_S).collect();
        let n = recent.len().max(1) as f32;
        let mean = |f: &dyn Fn(&Sample) -> f32| recent.iter().map(f).sum::<f32>() / n;
        let max = |f: &dyn Fn(&Sample) -> f32| recent.iter().map(f).fold(0.0f32, f32::max);
        line(
            format!(
                "CPU frame {:5.2} ms (max {:5.2})",
                mean(&|s| s.cpu),
                max(&|s| s.cpu)
            ),
            HEAD,
        );
        line("  stage          mean    max".into(), DIM);
        for stage in Stage::ALL {
            let i = stage.index();
            let (m, x) = (mean(&|s| s.stages[i]), max(&|s| s.stages[i]));
            if stage == Stage::Map && x == 0.0 {
                continue;
            }
            line(format!("  {:<12} {m:6.2} {x:6.2}", stage.name()), TEXT);
            if stage == Stage::Render {
                for (name, f) in [
                    ("gpu wait", (|s: &Sample| s.acquire) as fn(&Sample) -> f32),
                    ("encode", |s: &Sample| s.encode),
                    ("present", |s: &Sample| s.present),
                ] {
                    line(
                        format!("    {name:<10} {:6.2} {:6.2}", mean(&f), max(&f)),
                        DIM,
                    );
                }
            }
        }
        match self.gpu_timing {
            Some(true) => {
                let gpu: Vec<GpuTimes> = self.gpu.newest().take(recent.len().max(1)).collect();
                let g = gpu.len().max(1) as f32;
                let total = gpu.iter().map(|t| t.total).sum::<f32>() / g;
                line(format!("GPU frame {total:5.2} ms"), HEAD);
                let mut row = String::new();
                for (k, name) in GPU_PASSES.iter().enumerate() {
                    let t = gpu.iter().map(|t| t.passes[k]).sum::<f32>() / g;
                    let cell = format!("  {:<8}{t:5.2}", short(name));
                    row.push_str(&cell);
                    if k % 2 == 1 {
                        line(std::mem::take(&mut row), TEXT);
                    }
                }
                if !row.is_empty() {
                    line(row, TEXT);
                }
            }
            Some(false) => line("GPU: no timestamp queries".into(), DIM),
            None => {}
        }
        let c = &self.context;
        line("SIMULATION".into(), HEAD);
        line(
            format!(
                "  tick {:5.2} ms  {:6.0} ticks/s",
                self.sim.tick_ms, self.sim.ticks_per_s
            ),
            TEXT,
        );
        line(
            format!(
                "  snapshot {:5.2} ms  time x{}{}",
                self.sim.snapshot_ms,
                c.compression,
                if c.paused {
                    " paused".to_string()
                } else if c.compression > 1 {
                    format!(" ({:.0})", c.effective)
                } else {
                    String::new()
                }
            ),
            TEXT,
        );
        if let Some((_, st)) = &self.last {
            line("DRAWS".into(), HEAD);
            line(
                format!(
                    "  calls {} inst {} tri {}",
                    st.draw_calls,
                    st.instances,
                    count(st.triangles)
                ),
                TEXT,
            );
            line(
                format!(
                    "  shadow {} ui {} fx {}",
                    st.shadow_draw_calls, st.ui_draw_calls, st.effect_particles
                ),
                TEXT,
            );
        }
        let m = &self.memory;
        line("MEMORY (MB)".into(), HEAD);
        line(
            format!(
                "  private {}  HUD tex {}",
                opt_mb(m.private.map(|b| b as u64)),
                opt_mb(c.hud_texture_bytes.map(|b| b as u64))
            ),
            TEXT,
        );
        if let Some((a, r)) = m.gpu {
            line(format!("  GPU {} alloc / {} reserved", mb(a), mb(r)), TEXT);
        }
        if let Some(total) = m.heap_total {
            line(format!("  heap {}", mb(total as u64)), TEXT);
            let mut row = String::new();
            for (k, (name, bytes)) in m.heap.iter().enumerate() {
                row.push_str(&format!("  {:<9}{:>6}", short(name), mb(*bytes as u64)));
                if k % 2 == 1 {
                    line(std::mem::take(&mut row), DIM);
                }
            }
            if !row.is_empty() {
                line(row, DIM);
            }
        }

        let s = scale.max(1);
        let lh = (GLYPH + 2) * s;
        let pad = 4 * s;
        let width = COLUMNS * GLYPH * s + 2 * pad;
        let height = lines.len() as u32 * lh + 2 * pad;
        let mut c = OverlayCanvas::new(width, height);
        c.fill_rect(0, 0, width, height, BACK);
        for (i, (text, color)) in lines.iter().enumerate() {
            c.text(pad as i32, (pad + i as u32 * lh) as i32, text, *color, s);
        }
        self.draw_graph(
            &mut c,
            (pad, pad + graph_at as u32 * lh),
            (width - 2 * pad, graph_lines * lh - 2 * s),
            s,
        );
        c
    }

    /// The frame-time graph: one bar per frame, newest at the right; lines at 60 and
    /// 30 FPS.
    fn draw_graph(&self, c: &mut OverlayCanvas, (x, y): (u32, u32), (w, h): (u32, u32), s: u32) {
        c.fill_rect(x as i32, y as i32, w, h, [0, 0, 0, 120]);
        let bar = s;
        let bars = (w / bar) as usize;
        let to_y = |ms: f32| -> u32 { ((ms / GRAPH_MAX_MS).clamp(0.0, 1.0) * h as f32) as u32 };
        for (i, f) in self.frames.newest().take(bars).enumerate() {
            let bh = to_y(f.interval).max(1);
            let color = if f.interval <= 1e3 / 59.0 {
                GOOD
            } else if f.interval <= 1e3 / 29.0 {
                SLOW
            } else {
                BAD
            };
            let bx = x + w - (i as u32 + 1) * bar;
            c.fill_rect(bx as i32, (y + h - bh) as i32, bar, bh, color);
        }
        for ms in [1e3 / 60.0, 1e3 / 30.0] {
            let ly = y + h - to_y(ms);
            c.fill_rect(x as i32, ly as i32, w, s, [255, 255, 255, 90]);
        }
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

fn sample_memory(renderer: &Renderer) -> Memory {
    let (heap, heap_total) = if opensh_memtrack::installed() {
        let r = opensh_memtrack::report();
        let mut by: Vec<(&'static str, usize)> = opensh_memtrack::Tag::ALL
            .iter()
            .map(|&t| (t.name(), r.bytes(t)))
            .collect();
        let total = by.iter().map(|b| b.1).sum();
        by.sort_by_key(|b| std::cmp::Reverse(b.1));
        by.truncate(HEAP_LINES);
        (by, Some(total))
    } else {
        (Vec::new(), None)
    };
    Memory {
        private: opensh_memtrack::private_bytes(),
        gpu: renderer.gpu_memory(),
        heap,
        heap_total,
    }
}

fn mb(bytes: u64) -> String {
    format!("{:.0}", bytes as f64 / 1e6)
}

fn opt_mb(bytes: Option<u64>) -> String {
    bytes.map_or_else(|| "-".into(), mb)
}

/// A name cut to 8 characters.
fn short(name: &str) -> &str {
    name.get(..8).unwrap_or(name)
}

/// A count with a k/M suffix.
fn count(n: u64) -> String {
    match n {
        0..10_000 => n.to_string(),
        10_000..10_000_000 => format!("{}k", n / 1000),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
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
mod tests {
    use super::*;

    #[test]
    fn ring_keeps_the_newest() {
        let mut r = Ring::new(3);
        assert!(r.is_empty());
        for i in 1..=5 {
            r.push(i);
        }
        assert_eq!(r.len(), 3);
        assert_eq!(r.newest().collect::<Vec<_>>(), [5, 4, 3]);
        let mut r = Ring::new(4);
        r.push(1);
        r.push(2);
        assert_eq!(r.newest().collect::<Vec<_>>(), [2, 1]);
    }

    #[test]
    fn summary_mean_p95_max() {
        let s = summarize((1..=100).map(|i| i as f32));
        assert_eq!(s.count, 100);
        assert_eq!(s.mean, 50.5);
        assert_eq!(s.p95, 95.0);
        assert_eq!(s.max, 100.0);
        let one = summarize([7.0]);
        assert_eq!((one.mean, one.p95, one.max), (7.0, 7.0, 7.0));
        assert_eq!(summarize(std::iter::empty()), Summary::default());
        // Not-a-number samples are ignored.
        assert_eq!(summarize([f32::NAN, 2.0]).count, 1);
    }

    /// Bounds from the test's own clock readings around the scopes, not fixed budgets: holds
    /// however long the sleeps overrun on a loaded machine.
    #[test]
    fn scopes_are_exclusive_and_off_costs_nothing() {
        // `scope_when`: the global switch is shared with the other tests.
        let nap = Duration::from_millis(4);
        let t0 = Instant::now();
        lap_reset(t0);
        let outer_start = Instant::now();
        let inner;
        {
            let _a = scope_when(true, Stage::World);
            std::thread::sleep(nap);
            let inner_start = Instant::now();
            {
                let _b = scope_when(true, Stage::Land);
                std::thread::sleep(nap);
            }
            inner = inner_start.elapsed();
            std::thread::sleep(nap);
        }
        let outer = outer_start.elapsed();
        let (acc, _) = lap_take(Instant::now());
        let (world, land) = (acc[Stage::World.index()], acc[Stage::Land.index()]);
        assert!(
            land >= nap && land <= inner,
            "land {land:?}, inner {inner:?}"
        );
        assert!(world >= 2 * nap, "world {world:?}");
        // Exclusive: the outer stage is not charged for the nested one.
        assert!(
            world + land <= outer,
            "world {world:?} + land {land:?} > {outer:?}"
        );
        // Off: the guard records nothing.
        assert_eq!(scope_when(false, Stage::Sim).previous, None);
    }

    #[test]
    fn panel_fits_and_header_matches_rows() {
        let mut p = Perf::new(false, None).expect("no log");
        for i in 0..50 {
            p.frames.push(Sample {
                at: f64::from(i) * 0.016,
                interval: if i == 40 { 40.0 } else { 16.0 },
                cpu: 5.0,
                ..Sample::default()
            });
        }
        let c = p.draw(1);
        assert_eq!(c.width(), COLUMNS * GLYPH + 8);
        // Small enough for a 4:3 screen 600 lines high.
        assert!(c.height() < 600, "{}", c.height());
        let c2 = p.draw(2);
        assert_eq!(c2.width(), 2 * c.width());
        let s = summarize(p.recent(WINDOW_S).map(|s| s.interval));
        assert_eq!(s.max, 40.0);
        // The header's columns: 3 + stages + 3 + GPU passes + 1 + 16 + submit + 13 (finish,
        // draws, allocations, wgpu's work) + allocations per stage.
        let cols = csv_header().split(',').count();
        assert_eq!(
            cols,
            3 + STAGES + 3 + GPU_PASSES.len() + 1 + 16 + 1 + 13 + STAGES
        );
    }

    #[test]
    fn counts_and_scale() {
        assert_eq!(count(512), "512");
        assert_eq!(count(45_000), "45k");
        assert_eq!(count(12_300_000), "12.3M");
        assert_eq!(scale_for(720), 1);
        assert_eq!(scale_for(1080), 1);
        assert_eq!(scale_for(2160), 2);
    }
}
