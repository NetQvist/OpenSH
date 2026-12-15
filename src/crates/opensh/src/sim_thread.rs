//! The simulation thread (ADR 0010, 0016).
//!
//! It owns the [`SimState`], runs fixed 1/20 s ticks at 20 Hz × time compression, takes
//! orders and settings from a channel and publishes the newest [`Snapshot`] plus the
//! events since the previous one on another. The main thread never touches the state.
//!
//! Pacing: the number of ticks due is computed from the wall time since an anchor (reset on
//! every compression or pause change), so ticks never drift. One batch runs at most
//! [`MAX_TICKS_PER_BATCH`] ticks; if the thread falls further behind, the backlog is dropped
//! (the effective compression shown to the player drops) instead of stalling. Between
//! batches the thread sleeps on the order channel, so orders apply at the next tick.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use opensh_sim::mission::debrief::Debriefing;
use opensh_sim::{Order, SimEvent, SimState, Snapshot, TICKS_PER_SECOND, step};

/// Selectable time compression levels (the original's range is ×1 to ×1024,
/// `notes/manual/player-interface.md`).
pub const COMPRESSION_LEVELS: [u32; 11] = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024];
/// Most ticks run between two publishes.
pub const MAX_TICKS_PER_BATCH: u64 = 2048;
/// Shortest pause between batches (caps the publish rate at high compression).
const MIN_BATCH_INTERVAL: Duration = Duration::from_millis(4);
/// Averaging window of the effective compression.
const RATE_WINDOW: Duration = Duration::from_millis(500);

/// The answer to [`SimControl::Capture`]: the save's body, or why it was refused.
pub type CaptureResult = Result<opensh_save::SaveDoc, crate::saves::Refused>;

/// Messages to the simulation thread.
#[derive(Debug, Clone)]
pub enum SimControl {
    /// Give an order at the next tick.
    Order(Order),
    /// Set the time compression (ticks run at 20 Hz × this).
    Compression(u32),
    /// Pause (`true`) or resume.
    Pause(bool),
    /// The data set's time-compression limits for attention events (default: the
    /// simulation's own).
    Limits(crate::profile::CompressionLimits),
    /// Capture a patrol save of the state between two ticks (`crate::saves::capture`);
    /// refused in danger unless `anywhere`.
    Capture {
        /// Save even in danger.
        anywhere: bool,
        /// Where the result goes.
        reply: Sender<CaptureResult>,
    },
    /// Stop the thread.
    Quit,
}

/// One publish.
#[derive(Debug, Clone)]
pub struct Published {
    /// The state after the last tick of the batch.
    pub snapshot: Arc<Snapshot>,
    /// Events of every tick since the previous publish.
    pub events: Vec<SimEvent>,
    /// The guns and aircraft tables at the same tick (`crate::combat`).
    pub combat: Arc<crate::combat::CombatView>,
    /// The mission's debriefing at the same tick (`None` without a mission script; career
    /// patrols have their own report).
    pub mission: Option<Arc<Debriefing>>,
    /// An enemy has the player's boat detected (`opensh_sim::attention::player_detected`):
    /// leaving the mission now is a surrender.
    pub player_detected: bool,
    /// Requested compression.
    pub compression: u32,
    /// Achieved simulated seconds per wall second (0 while paused).
    pub effective: f64,
    /// Paused.
    pub paused: bool,
}

/// Ticks due by wall time.
#[derive(Debug, Clone, Copy)]
pub struct Pacer {
    anchor: Instant,
    anchor_tick: u64,
    compression: u32,
}

impl Pacer {
    /// Starts counting at `tick` now.
    pub fn new(now: Instant, tick: u64, compression: u32) -> Self {
        Self {
            anchor: now,
            anchor_tick: tick,
            compression: compression.max(1),
        }
    }

    /// Ticks per wall second.
    pub fn rate(&self) -> f64 {
        f64::from(TICKS_PER_SECOND) * f64::from(self.compression)
    }

    /// The tick that should have been reached at `now`.
    pub fn due(&self, now: Instant) -> u64 {
        self.anchor_tick + ((now - self.anchor).as_secs_f64() * self.rate()) as u64
    }

    /// The wall time when `tick` falls due.
    pub fn when(&self, tick: u64) -> Instant {
        self.anchor
            + Duration::from_secs_f64(tick.saturating_sub(self.anchor_tick) as f64 / self.rate())
    }
}

/// Handle of the running simulation thread. Dropping it stops the thread.
#[derive(Debug)]
pub struct SimThread {
    tx: Sender<SimControl>,
    rx: Receiver<Published>,
    handle: Option<JoinHandle<()>>,
}

impl SimThread {
    /// Starts the thread with `state`, at `compression`, publishing the initial snapshot.
    /// A campaign `patrol` streams traffic in and out after every tick.
    pub fn spawn(
        state: SimState,
        compression: u32,
        paused: bool,
        patrol: Option<crate::campaign::PatrolStreamer>,
    ) -> Result<Self> {
        let (tx, control_rx) = mpsc::channel();
        let (publish_tx, rx) = mpsc::channel();
        let handle = std::thread::Builder::new()
            .name("simulation".into())
            .spawn(move || {
                let _tag = crate::memory::scope(crate::memory::Tag::SIM);
                let mut runner = Runner::new(state, compression, paused, control_rx, publish_tx);
                runner.patrol = patrol;
                runner.run()
            })
            .context("starting the simulation thread")?;
        Ok(Self {
            tx,
            rx,
            handle: Some(handle),
        })
    }

    /// Sends a message (ignored if the thread has stopped).
    pub fn send(&self, message: SimControl) {
        if self.tx.send(message).is_err() {
            tracing::warn!("the simulation thread has stopped");
        }
    }

    /// Everything published since the last call, oldest first.
    pub fn drain(&self) -> Vec<Published> {
        self.rx.try_iter().collect()
    }
}

impl Drop for SimThread {
    fn drop(&mut self) {
        let _ = self.tx.send(SimControl::Quit);
        if let Some(h) = self.handle.take()
            && h.join().is_err()
        {
            tracing::error!("the simulation thread panicked");
        }
    }
}

struct Runner {
    state: SimState,
    compression: u32,
    paused: bool,
    pacer: Pacer,
    orders: Vec<Order>,
    events: Vec<SimEvent>,
    /// The units' shared names and models between publishes.
    snapshots: opensh_sim::snapshot::SnapshotCache,
    control: Receiver<SimControl>,
    publish: Sender<Published>,
    rate_window: (Instant, u64),
    effective: f64,
    quit: bool,
    patrol: Option<crate::campaign::PatrolStreamer>,
    limits: crate::profile::CompressionLimits,
    /// The game-side triggers: land near, the boat hunted.
    watch: crate::compression_watch::CompressionWatch,
}

impl Runner {
    fn new(
        state: SimState,
        compression: u32,
        paused: bool,
        control: Receiver<SimControl>,
        publish: Sender<Published>,
    ) -> Self {
        let now = Instant::now();
        let tick = state.tick.0;
        Self {
            state,
            compression: compression.max(1),
            paused,
            pacer: Pacer::new(now, tick, compression),
            orders: Vec::new(),
            events: Vec::new(),
            snapshots: Default::default(),
            control,
            publish,
            rate_window: (now, tick),
            effective: 0.0,
            quit: false,
            patrol: None,
            limits: crate::profile::CompressionLimits::default(),
            watch: Default::default(),
        }
    }

    fn handle(&mut self, message: SimControl) {
        let before = (self.compression, self.paused);
        match message {
            SimControl::Order(o) => self.orders.push(o),
            SimControl::Compression(c) => self.compression = c.clamp(1, 1 << 20),
            SimControl::Pause(p) => self.paused = p,
            SimControl::Limits(l) => self.limits = l,
            SimControl::Capture { anywhere, reply } => {
                let doc = crate::saves::capture(&self.state, self.patrol.as_ref(), anywhere);
                let _ = reply.send(doc);
            }
            SimControl::Quit => self.quit = true,
        }
        // The data set's fatigue rule follows the compression (GWX: none above ×32).
        self.state.crew.fatigue_held = self.limits.fatigue_held(self.compression);
        if before != (self.compression, self.paused) {
            let now = Instant::now();
            self.pacer = Pacer::new(now, self.state.tick.0, self.compression);
            self.rate_window = (now, self.state.tick.0);
            self.effective = if self.paused {
                0.0
            } else {
                f64::from(self.compression)
            };
            // Paused: publish once so the HUD shows it.
            self.send_snapshot();
        }
    }

    fn send_snapshot(&mut self) {
        let perf = crate::perf::sim_clock();
        let events = std::mem::take(&mut self.events);
        let published = Published {
            snapshot: Arc::new(Snapshot::capture_with(&self.state, &mut self.snapshots)),
            combat: Arc::new(crate::combat::CombatView::capture(&self.state, &events)),
            mission: Debriefing::of(&self.state, None).map(Arc::new),
            player_detected: opensh_sim::attention::player_detected(&self.state),
            events,
            compression: self.compression,
            effective: self.effective,
            paused: self.paused,
        };
        if self.publish.send(published).is_err() {
            self.quit = true;
        }
        crate::perf::sim_snapshot(perf);
    }

    fn run(mut self) {
        self.send_snapshot();
        while !self.quit {
            loop {
                match self.control.try_recv() {
                    Ok(m) => self.handle(m),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            if self.quit {
                return;
            }
            if self.paused {
                match self.control.recv() {
                    Ok(m) => self.handle(m),
                    Err(_) => return,
                }
                continue;
            }
            let now = Instant::now();
            let due = self.pacer.due(now);
            let behind = due.saturating_sub(self.state.tick.0);
            let n = behind.min(MAX_TICKS_PER_BATCH);
            let (perf, first_tick) = (crate::perf::sim_clock(), self.state.tick.0);
            for _ in 0..n {
                let orders = std::mem::take(&mut self.orders);
                let first = self.events.len();
                step(&mut self.state, &orders, &mut self.events);
                let radio = self
                    .patrol
                    .as_mut()
                    .is_some_and(|p| p.after_tick(&mut self.state, &self.events[first..]));
                // A headquarters message slows time where the data set says so.
                let radio_cap = self.limits.radio_message.filter(|_| radio);
                // Land close by, an enemy hunting the boat (reads the state only).
                let watch_cap = self.watch.check(&self.state, &self.limits);
                // Something needs attention: drop to the compression it allows and end the
                // batch (the change re-anchors the pacing and publishes at once).
                if let Some(m) = self
                    .limits
                    .limit(&self.events[first..], &self.state, self.compression)
                    .into_iter()
                    .chain(radio_cap)
                    .chain(watch_cap)
                    .min()
                    .filter(|&m| m < self.compression)
                {
                    self.handle(SimControl::Compression(m));
                    break;
                }
            }
            crate::perf::sim_ticks(perf, self.state.tick.0 - first_tick);
            if behind > MAX_TICKS_PER_BATCH {
                // Too slow for this compression: drop the backlog (budget, ADR 0010).
                self.pacer = Pacer::new(Instant::now(), self.state.tick.0, self.compression);
            }
            if n > 0 {
                let (t0, k0) = self.rate_window;
                let elapsed = now - t0;
                if elapsed >= RATE_WINDOW {
                    self.effective = (self.state.tick.0 - k0) as f64
                        / f64::from(TICKS_PER_SECOND)
                        / elapsed.as_secs_f64();
                    self.rate_window = (now, self.state.tick.0);
                }
                self.send_snapshot();
            }
            let next = self.pacer.when(self.state.tick.0 + 1);
            let wait = next
                .saturating_duration_since(Instant::now())
                .max(MIN_BATCH_INTERVAL);
            match self.control.recv_timeout(wait) {
                Ok(m) => self.handle(m),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

/// The smallest compression level at least `c` (the highest level if none).
pub fn level_at_least(c: u32) -> u32 {
    COMPRESSION_LEVELS
        .into_iter()
        .find(|&l| l >= c)
        .unwrap_or(COMPRESSION_LEVELS[COMPRESSION_LEVELS.len() - 1])
}

/// The next compression level up (`up`) or down from `current`.
pub fn step_compression(current: u32, up: bool) -> u32 {
    let i = COMPRESSION_LEVELS
        .iter()
        .position(|&c| c >= current)
        .unwrap_or(COMPRESSION_LEVELS.len() - 1);
    let j = if up {
        (i + 1).min(COMPRESSION_LEVELS.len() - 1)
    } else {
        i.saturating_sub(1)
    };
    COMPRESSION_LEVELS[j]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pacing_counts_ticks_from_the_anchor() {
        let t0 = Instant::now();
        let p = Pacer::new(t0, 100, 8);
        assert_eq!(p.due(t0), 100);
        assert_eq!(p.due(t0 + Duration::from_millis(500)), 100 + 80);
        let w = p.when(180) - t0;
        assert!((w.as_secs_f64() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn compression_steps() {
        assert_eq!(step_compression(1, true), 2);
        assert_eq!(step_compression(1, false), 1);
        assert_eq!(step_compression(1024, true), 1024);
        assert_eq!(step_compression(32, false), 16);
    }

    #[test]
    fn thread_publishes_and_stops() {
        let sim = SimThread::spawn(SimState::new(1), 1024, false, None).unwrap();
        let start = Instant::now();
        let mut last = 0;
        while start.elapsed() < Duration::from_secs(2) && last < 200 {
            for p in sim.drain() {
                last = p.snapshot.tick.0;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(last >= 200, "reached tick {last}");
        sim.send(SimControl::Pause(true));
        drop(sim);
    }
}
