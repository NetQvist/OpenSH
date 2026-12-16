use super::*;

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

    pub(super) fn index(self) -> usize {
        self as usize
    }
}

/// Timing is on (overlay shown or log written).
pub(super) static ON: AtomicBool = AtomicBool::new(false);

/// The stage clock of the main thread.
#[derive(Debug)]
pub(super) struct Lap {
    pub(super) current: Stage,
    pub(super) since: Instant,
    pub(super) acc: [Duration; STAGES],
    /// The thread's allocation count at `since` and the allocations per stage
    /// (`memtrack` builds; zero otherwise).
    pub(super) made: u64,
    pub(super) allocs: [u64; STAGES],
}

impl Lap {
    pub(super) fn charge(&mut self, now: Instant) {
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
    pub(super) previous: Option<Stage>,
}

/// Starts `stage` on this thread until the guard drops (nothing when timing is off).
pub fn scope(stage: Stage) -> Scope {
    scope_when(ON.load(Ordering::Relaxed), stage)
}

pub(super) fn scope_when(on: bool, stage: Stage) -> Scope {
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
pub(super) fn lap_reset(now: Instant) {
    LAP.with_borrow_mut(|l| {
        l.current = Stage::Other;
        l.since = now;
        l.acc = [Duration::ZERO; STAGES];
        l.made = opensh_memtrack::thread_allocations().0;
        l.allocs = [0; STAGES];
    });
}

/// Ends the frame: the time and the allocations per stage.
pub(super) fn lap_take(now: Instant) -> ([Duration; STAGES], [u64; STAGES]) {
    LAP.with_borrow_mut(|l| {
        l.charge(now);
        (l.acc, l.allocs)
    })
}

pub(super) static SIM_TICKS: AtomicU64 = AtomicU64::new(0);
pub(super) static SIM_TICK_NS: AtomicU64 = AtomicU64::new(0);
pub(super) static SIM_SNAPSHOTS: AtomicU64 = AtomicU64::new(0);
pub(super) static SIM_SNAPSHOT_NS: AtomicU64 = AtomicU64::new(0);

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

pub(super) fn sim_counters() -> [u64; 4] {
    [
        SIM_TICKS.load(Ordering::Relaxed),
        SIM_TICK_NS.load(Ordering::Relaxed),
        SIM_SNAPSHOTS.load(Ordering::Relaxed),
        SIM_SNAPSHOT_NS.load(Ordering::Relaxed),
    ]
}
