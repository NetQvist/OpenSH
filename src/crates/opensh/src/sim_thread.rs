//! The simulation thread (ADR 0010, 0016).
//!
//! It owns the [`SimState`], runs fixed 1/20 s ticks at 20 Hz × time compression, takes
//! orders, career requests and settings from a channel and hands the newest [`Snapshot`]
//! plus the events since the previous hand-over to the main thread through a [`Mailbox`].
//! The main thread never touches the state.
//!
//! Pacing: the number of ticks due is computed from the wall time since an anchor (reset on
//! every compression or pause change), so ticks never drift. One batch runs at most
//! [`MAX_TICKS_PER_BATCH`] ticks; if the thread falls further behind, the backlog is dropped
//! (the effective compression shown to the player drops) instead of stalling. Between
//! batches the thread sleeps on the order channel, so orders apply at the next tick.
//!
//! Publishing: one mailbox holds at most one [`Published`]. A batch publishes only when the
//! frame took the last one (so at most at the display rate: a snapshot, the combat tables
//! and, when the mission script changed, the debriefing are built per frame, not per
//! batch); until then the batch's events wait on the thread. A pause, compression or
//! attention change publishes at once: an untaken publish is then merged into the new one
//! (events appended in order, the rest replaced), so every event reaches the frame exactly
//! once. When the frame takes nothing (a minimised window) the waiting events are capped at
//! [`MAX_WAITING_EVENTS`]: past that the thread runs no ticks (it still answers orders,
//! saves and quit) until the frame takes the mailbox, so memory stays bounded.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use opensh_sim::mission::debrief::Debriefing;
use opensh_sim::{Command, Order, SimEvent, SimState, Snapshot, TICKS_PER_SECOND, Tick, step};

use crate::campaign::career::PatrolRequest;

/// Selectable time compression levels (the original's range is ×1 to ×1024,
/// `notes/manual/player-interface.md`).
pub const COMPRESSION_LEVELS: [u32; 11] = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024];
/// Most ticks run between two publishes.
pub const MAX_TICKS_PER_BATCH: u64 = 2048;
/// Shortest pause between batches (caps the publish rate at high compression).
const MIN_BATCH_INTERVAL: Duration = Duration::from_millis(4);
/// Averaging window of the effective compression.
const RATE_WINDOW: Duration = Duration::from_millis(500);
/// Most events waiting for the frame before the thread stops running ticks (module docs).
pub const MAX_WAITING_EVENTS: usize = 1 << 16;
/// How long the thread waits for the frame between checks while the events wait.
const WAITING_POLL: Duration = Duration::from_millis(20);
/// Longest the thread holds still after a capture while the main thread saves its part.
const CAPTURE_HOLD: Duration = Duration::from_secs(5);

/// A captured save body ([`SimControl::Capture`]). The thread runs no tick while this is
/// held (up to [`CAPTURE_HOLD`]): the main thread takes the mailbox, which then ends at
/// [`Self::tick`], and adds its part of the save from the same tick; dropping it lets the
/// simulation go on.
#[derive(Debug)]
pub struct Captured {
    /// The save's simulation and patrol sections.
    pub doc: opensh_save::SaveDoc,
    /// The tick captured: the mailbox's last publish is at this tick.
    pub tick: Tick,
    /// Holds the thread; dropped when the save is composed.
    hold: Sender<()>,
}

impl Captured {
    /// Lets the simulation go on (as dropping it does).
    pub fn release(self) -> opensh_save::SaveDoc {
        drop(self.hold);
        self.doc
    }
}

/// The answer to [`SimControl::Capture`]: the save's body, or why it was refused.
pub type CaptureResult = Result<Captured, crate::saves::Refused>;

/// Messages to the simulation thread.
#[derive(Debug, Clone)]
pub enum SimControl {
    /// Give an order at the next tick.
    Order(Order),
    /// A career patrol request (radio room, dock prompt), carried out after the next tick
    /// in order with the orders (`crate::campaign::PatrolStreamer::after_tick`).
    Patrol(PatrolRequest),
    /// Set the time compression (ticks run at 20 Hz × this).
    Compression(u32),
    /// Pause (`true`) or resume.
    Pause(bool),
    /// The data set's time-compression limits for attention events (default: the
    /// simulation's own).
    Limits(crate::profile::CompressionLimits),
    /// Capture a patrol save of the state between two ticks (`crate::saves::capture`);
    /// refused in danger unless `anywhere`. Orders and requests already received are
    /// carried out first (one tick), so none is lost to the save; everything up to the
    /// captured tick is published before the answer ([`Captured`]).
    Capture {
        /// Save even in danger.
        anywhere: bool,
        /// Where the result goes.
        reply: Sender<CaptureResult>,
    },
    /// A copy of the game's replay as it stands: the recording so far (ended at the
    /// current tick, the recording going on) or the replay played back; `None` when the
    /// game is neither recorded nor a playback (the pause menu's "Save Replay").
    ReplayCopy {
        /// Where the copy goes.
        reply: Sender<Option<Box<crate::replay::Replay>>>,
    },
    /// Stop the thread.
    Quit,
}

/// One publish.
#[derive(Debug, Clone)]
pub struct Published {
    /// The state after the last tick of the batch.
    pub snapshot: Arc<Snapshot>,
    /// Events of every tick since the previous publish taken, oldest first.
    pub events: Vec<SimEvent>,
    /// The guns and aircraft tables at the same tick (`crate::combat`).
    pub combat: Arc<crate::combat::CombatView>,
    /// The mission's debriefing, when the script changed since the last one sent (`None`
    /// otherwise, and without a mission script; career patrols have their own report). Its
    /// time played may be older than the snapshot ([`Debriefing::at`]).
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

impl Published {
    /// Folds an older publish the frame has not taken into this one: its events go first,
    /// its gun reports stay, its debriefing stays unless this one has a newer one.
    fn absorb(&mut self, older: Published) {
        let mut events = older.events;
        events.append(&mut self.events);
        self.events = events;
        if !older.combat.gun_reports.is_empty() || !older.combat.calibres.is_empty() {
            let combat = Arc::make_mut(&mut self.combat);
            for r in &older.combat.gun_reports {
                if !combat.gun_reports.iter().any(|n| n.0 == r.0) {
                    combat.gun_reports.push(r.clone());
                }
            }
            for c in &older.combat.calibres {
                if !combat.calibres.iter().any(|n| n.0 == c.0) {
                    combat.calibres.push(*c);
                }
            }
        }
        if self.mission.is_none() {
            self.mission = older.mission;
        }
    }
}

/// The hand-over slot between the simulation thread and the frame: the newest publish
/// not yet taken (module docs).
#[derive(Debug, Default)]
pub struct Mailbox {
    slot: Mutex<Option<Published>>,
    /// Publishes put in so far.
    puts: AtomicU64,
}

impl Mailbox {
    /// Puts `p` in, merged with a publish still there.
    pub fn put(&self, mut p: Published) {
        self.puts.fetch_add(1, Ordering::Relaxed);
        let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(older) = slot.take() {
            p.absorb(older);
        }
        *slot = Some(p);
    }

    /// Takes the publish, if any.
    pub fn take(&self) -> Option<Published> {
        self.slot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    /// Publishes put in so far (merged ones included).
    pub fn puts(&self) -> u64 {
        self.puts.load(Ordering::Relaxed)
    }

    /// Nothing waits for the frame.
    pub fn is_empty(&self) -> bool {
        self.slot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_none()
    }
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

/// What the simulation thread does about replays (`crate::replay`).
#[derive(Debug, Default)]
pub enum ReplayMode {
    /// Neither records nor plays.
    #[default]
    Off,
    /// Records the game from its first tick; written when the thread stops.
    Record(crate::replay::RecordSpec),
    /// Plays a replay back: its orders and requests at their ticks, none of the game's;
    /// holds still at its end.
    Play(Box<crate::replay::Playback>),
}

impl ReplayMode {
    /// A playback.
    pub fn is_play(&self) -> bool {
        matches!(self, ReplayMode::Play(_))
    }
}

/// Handle of the running simulation thread. Dropping it stops the thread.
#[derive(Debug)]
pub struct SimThread {
    tx: Sender<SimControl>,
    mailbox: Arc<Mailbox>,
    handle: Option<JoinHandle<()>>,
    /// A playback's news for the game's log.
    replay_news: Option<crate::replay::NewsBox>,
    /// The game is recorded or played back ([`SimControl::ReplayCopy`] has a copy).
    keeps_replay: bool,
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
        Self::spawn_with(state, compression, paused, patrol, ReplayMode::Off)
    }

    /// [`SimThread::spawn`], recording the game or playing a replay back (`replay`).
    pub fn spawn_with(
        state: SimState,
        compression: u32,
        paused: bool,
        patrol: Option<crate::campaign::PatrolStreamer>,
        replay: ReplayMode,
    ) -> Result<Self> {
        let (tx, control_rx) = mpsc::channel();
        let mailbox = Arc::new(Mailbox::default());
        let publish = mailbox.clone();
        let replay_news = match &replay {
            ReplayMode::Play(p) => Some(p.news()),
            _ => None,
        };
        let keeps_replay = !matches!(replay, ReplayMode::Off);
        let handle = std::thread::Builder::new()
            .name("simulation".into())
            .spawn(move || {
                let _tag = crate::memory::scope(crate::memory::Tag::SIM);
                let mut runner = Runner::new(state, compression, paused, control_rx, publish);
                runner.patrol = patrol;
                match replay {
                    ReplayMode::Off => {}
                    ReplayMode::Record(spec) => runner.record = Some(spec),
                    ReplayMode::Play(p) => runner.playback = Some(p),
                }
                runner.run()
            })
            .context("starting the simulation thread")?;
        Ok(Self {
            tx,
            mailbox,
            handle: Some(handle),
            replay_news,
            keeps_replay,
        })
    }

    /// The game plays a replay back (`crate::replay::Playback`).
    pub fn is_playing(&self) -> bool {
        self.replay_news.is_some()
    }

    /// The game is recorded or played back: [`SimControl::ReplayCopy`] has a replay to
    /// keep.
    pub fn keeps_replay(&self) -> bool {
        self.keeps_replay
    }

    /// A playback's news since the last call (`crate::replay::ReplayNews`).
    pub fn replay_news(&self) -> Vec<crate::replay::ReplayNews> {
        self.replay_news
            .as_ref()
            .map(crate::replay::take_news)
            .unwrap_or_default()
    }

    /// A sender of messages to the thread (the career board posts its requests with it).
    pub fn sender(&self) -> Sender<SimControl> {
        self.tx.clone()
    }

    /// Sends a message (ignored if the thread has stopped).
    pub fn send(&self, message: SimControl) {
        if self.tx.send(message).is_err() {
            tracing::warn!("the simulation thread has stopped");
        }
    }

    /// Everything published since the last call, merged into one (`None`: nothing new).
    pub fn drain(&self) -> Option<Published> {
        self.mailbox.take()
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
    /// Career requests for the next tick, in arrival order.
    requests: Vec<PatrolRequest>,
    /// Events since the last publish.
    events: Vec<SimEvent>,
    /// The units' shared names and models between publishes.
    snapshots: opensh_sim::snapshot::SnapshotCache,
    control: Receiver<SimControl>,
    publish: Arc<Mailbox>,
    /// Publish at the next chance even if the frame has not taken the last one (pause,
    /// compression).
    urgent: bool,
    /// Ticks ran since the last publish.
    unpublished: bool,
    /// [`Debriefing::revision`] of the last debriefing sent.
    mission_revision: Option<u64>,
    /// The fatigue hold last ordered ([`Command::HoldFatigue`]).
    fatigue_ordered: bool,
    rate_window: (Instant, u64),
    effective: f64,
    quit: bool,
    patrol: Option<crate::campaign::PatrolStreamer>,
    limits: crate::profile::CompressionLimits,
    /// The game-side ceilings: land near, the boat hunted, contacts, damage, the crew.
    watch: crate::compression_watch::CompressionWatch,
    /// The ceiling the watch holds now (`None`: none): a compression asked above it is
    /// held at it.
    ceiling: Option<u32>,
    /// The last batch ended behind its pacing (the next tick was already due).
    behind: bool,
    /// A recording to start at the first tick ([`ReplayMode::Record`]).
    record: Option<crate::replay::RecordSpec>,
    /// The recording running.
    recorder: Option<crate::replay::Recorder>,
    /// The replay played back ([`ReplayMode::Play`]).
    playback: Option<Box<crate::replay::Playback>>,
}

impl Runner {
    fn new(
        state: SimState,
        compression: u32,
        paused: bool,
        control: Receiver<SimControl>,
        publish: Arc<Mailbox>,
    ) -> Self {
        let now = Instant::now();
        let tick = state.tick.0;
        let fatigue_ordered = state.crew.fatigue_held;
        Self {
            state,
            compression: compression.max(1),
            paused,
            pacer: Pacer::new(now, tick, compression),
            orders: Vec::new(),
            requests: Vec::new(),
            events: Vec::new(),
            snapshots: Default::default(),
            control,
            publish,
            urgent: false,
            unpublished: false,
            mission_revision: None,
            fatigue_ordered,
            rate_window: (now, tick),
            effective: 0.0,
            quit: false,
            patrol: None,
            limits: crate::profile::CompressionLimits::default(),
            watch: Default::default(),
            ceiling: None,
            behind: false,
            record: None,
            recorder: None,
            playback: None,
        }
    }

    fn handle(&mut self, message: SimControl) {
        let before = (self.compression, self.paused);
        // A playback gives the recorded orders only, and holds still at its end.
        let playing = self.playback.is_some();
        let over = self
            .playback
            .as_ref()
            .is_some_and(|p| p.verdict().is_some());
        match message {
            SimControl::Order(_) | SimControl::Patrol(_) if playing => {}
            SimControl::Order(o) => self.orders.push(o),
            SimControl::Patrol(r) => self.requests.push(r),
            SimControl::Compression(c) => {
                // Raising past a held ceiling does not take (`compression_watch`): the
                // compression shown is the one held.
                let asked = c.clamp(1, 1 << 20);
                self.compression = self.ceiling.map_or(asked, |m| asked.min(m.max(1)));
                if self.compression < asked {
                    self.urgent = true;
                }
            }
            SimControl::Pause(p) => self.paused = p || over,
            SimControl::Limits(l) => {
                self.limits = l;
                // The minimum key changes the contacts' ceiling at once.
                self.ceiling = self.watch.ceiling(&self.limits);
            }
            SimControl::Capture { anywhere, reply } => self.capture(anywhere, &reply),
            SimControl::ReplayCopy { reply } => {
                let copy = match (&self.recorder, &self.playback) {
                    (Some(r), _) => Some(r.so_far(&self.state, self.patrol.as_ref())),
                    (None, Some(p)) => Some(p.replay().clone()),
                    (None, None) => None,
                };
                let _ = reply.send(copy.map(Box::new));
            }
            SimControl::Quit => self.quit = true,
        }
        if before != (self.compression, self.paused) {
            self.reanchor();
            self.effective = if self.paused {
                0.0
            } else {
                f64::from(self.compression)
            };
            // Paused: publish so the HUD shows it.
            self.urgent = true;
        }
    }

    /// Restarts the pacing and the rate window now.
    fn reanchor(&mut self) {
        let now = Instant::now();
        self.pacer = Pacer::new(now, self.state.tick.0, self.compression);
        self.rate_window = (now, self.state.tick.0);
    }

    /// [`SimControl::Capture`]: pending orders first, everything published, then the
    /// capture; the thread holds still while the main thread saves its part.
    fn capture(&mut self, anywhere: bool, reply: &Sender<CaptureResult>) {
        if !self.orders.is_empty() || !self.requests.is_empty() {
            self.tick();
        }
        self.send_snapshot();
        let (hold, held) = mpsc::channel();
        let tick = self.state.tick;
        let result = crate::saves::capture(&self.state, self.patrol.as_ref(), anywhere)
            .map(|doc| Captured { doc, tick, hold });
        if reply.send(result).is_ok() {
            // Returns when the main thread drops the capture (or never had one).
            let _ = held.recv_timeout(CAPTURE_HOLD);
        }
        self.reanchor();
    }

    fn send_snapshot(&mut self) {
        let perf = crate::perf::sim_clock();
        let events = std::mem::take(&mut self.events);
        // The debriefing clones the texts: only when the script changed.
        let revision = Debriefing::revision(&self.state);
        let mission = if revision == self.mission_revision {
            None
        } else {
            self.mission_revision = revision;
            Debriefing::of(&self.state, None).map(Arc::new)
        };
        let published = Published {
            snapshot: Arc::new(Snapshot::capture_with(&self.state, &mut self.snapshots)),
            combat: Arc::new(crate::combat::CombatView::capture(&self.state, &events)),
            mission,
            player_detected: opensh_sim::attention::player_detected(&self.state),
            events,
            compression: self.compression,
            effective: self.effective,
            paused: self.paused,
        };
        self.publish.put(published);
        self.urgent = false;
        self.unpublished = false;
        crate::perf::sim_snapshot(perf);
    }

    /// Orders the fatigue hold the data set's rule asks for at this compression (GWX:
    /// none above ×32), when it changes: the simulation never reads the compression.
    fn order_fatigue(&mut self) {
        let held = self.limits.fatigue_held(self.compression);
        if held == self.fatigue_ordered {
            return;
        }
        let Some(unit) = self.state.player() else {
            return;
        };
        self.orders.push(Order {
            unit,
            command: Command::HoldFatigue(held),
        });
        self.fatigue_ordered = held;
    }

    /// Runs one tick with the orders and requests received; true when something needed
    /// attention and the compression dropped (the batch ends).
    fn tick(&mut self) -> bool {
        let (orders, requests) = match &self.playback {
            // The recording's orders, its fatigue holds among them.
            Some(p) => (
                p.orders_at(self.state.tick).to_vec(),
                p.requests_at(self.state.tick).to_vec(),
            ),
            None => {
                self.order_fatigue();
                (
                    std::mem::take(&mut self.orders),
                    std::mem::take(&mut self.requests),
                )
            }
        };
        if let Some(r) = self.recorder.as_mut() {
            r.record(self.state.tick, &orders, &requests);
        }
        let first = self.events.len();
        step(&mut self.state, &orders, &mut self.events);
        self.unpublished = true;
        let radio = self
            .patrol
            .as_mut()
            .is_some_and(|p| p.after_tick(&mut self.state, &self.events[first..], &requests));
        if let Some(r) = self.recorder.as_mut() {
            r.after_tick(&self.state);
        }
        if let Some(p) = self.playback.as_mut()
            && p.after_tick(&self.state, self.patrol.as_ref()).is_some()
        {
            // The recording's end: hold still (the batch ends, the pause is published).
            self.handle(SimControl::Pause(true));
            return true;
        }
        // A headquarters message slows time where the data set says so.
        let radio_cap = self.limits.radio_message.filter(|_| radio);
        // The situations that hold a ceiling while they last: land close by, an enemy
        // hunting the boat, contacts, damage, a worn-out crew (reads the state only).
        self.ceiling = self.watch.check(&self.state, &self.limits);
        // Something needs attention or a ceiling holds: drop to the compression it allows
        // (the change re-anchors the pacing and publishes at once).
        if let Some(m) = self
            .limits
            .limit(&self.events[first..], &self.state, self.compression)
            .into_iter()
            .chain(radio_cap)
            .chain(self.ceiling)
            .min()
            .filter(|&m| m < self.compression)
        {
            self.handle(SimControl::Compression(m));
            return true;
        }
        false
    }

    /// The frame has not taken the mailbox and too many events wait (module docs).
    fn waiting(&self) -> bool {
        self.events.len() >= MAX_WAITING_EVENTS && !self.publish.is_empty()
    }

    /// One batch: the ticks due at `clock()` (at most [`MAX_TICKS_PER_BATCH`]), the
    /// effective rate, a publish when the frame took the last one. Returns when the next
    /// tick is due. The clock is a parameter so the tests can run batches on a fake one.
    fn batch(&mut self, clock: &impl Fn() -> Instant) -> Instant {
        let now = clock();
        let due = self.pacer.due(now);
        let behind = due.saturating_sub(self.state.tick.0);
        let n = behind.min(MAX_TICKS_PER_BATCH);
        let (perf, first_tick) = (crate::perf::sim_clock(), self.state.tick.0);
        for _ in 0..n {
            if self.tick() || self.events.len() >= MAX_WAITING_EVENTS {
                break;
            }
        }
        crate::perf::sim_ticks(perf, self.state.tick.0 - first_tick);
        let dropped = behind > MAX_TICKS_PER_BATCH;
        if dropped {
            // Too slow for this compression: drop the backlog (budget, ADR 0010).
            self.pacer = Pacer::new(clock(), self.state.tick.0, self.compression);
        }
        // Behind: a full batch that could not keep up, or the next tick already due.
        self.behind = dropped || self.pacer.when(self.state.tick.0 + 1) <= clock();
        if n > 0 {
            let (t0, k0) = self.rate_window;
            let elapsed = now - t0;
            if elapsed >= RATE_WINDOW {
                self.effective = (self.state.tick.0 - k0) as f64
                    / f64::from(TICKS_PER_SECOND)
                    / elapsed.as_secs_f64();
                self.rate_window = (now, self.state.tick.0);
            }
        }
        // At most one publish per frame: only once the frame took the last one, or at
        // once after an attention drop.
        if self.urgent || (self.unpublished && self.publish.is_empty()) {
            self.send_snapshot();
        }
        self.pacer.when(self.state.tick.0 + 1)
    }

    fn run(mut self) {
        // From the mission's start the thread reads no data (`threads.md`, "Data on the
        // simulation thread"): a read is flagged.
        let watch = opensh_vfs::stats::watch_thread();
        if let Some(spec) = self.record.take() {
            self.recorder = crate::replay::Recorder::start(&self.state, self.patrol.as_ref(), spec);
        }
        self.run_loop();
        drop(watch);
        if let Some(r) = self.recorder.take() {
            r.write(&self.state, self.patrol.as_ref());
        }
    }

    /// The thread's loop until [`SimControl::Quit`] or the game's end.
    fn run_loop(&mut self) {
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
            if self.urgent {
                self.send_snapshot();
            }
            if self.paused {
                match self.control.recv() {
                    Ok(m) => self.handle(m),
                    Err(_) => return,
                }
                continue;
            }
            if self.waiting() {
                match self.control.recv_timeout(WAITING_POLL) {
                    Ok(m) => self.handle(m),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                // The time spent waiting is not made up.
                self.reanchor();
                continue;
            }
            let next = self.batch(&Instant::now);
            if self.behind {
                // Behind its pacing: no pause, the orders are taken at the loop's top
                // without waiting. The publishes still wait for the frame (`Mailbox`).
                continue;
            }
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

    fn numbered(from: u64, n: u64) -> Published {
        let state = SimState::new(1);
        Published {
            snapshot: Arc::new(Snapshot::capture(&state)),
            events: (from..from + n)
                .map(|i| SimEvent {
                    tick: Tick(i),
                    kind: opensh_sim::SimEventKind::TorpedoRanOut {
                        torpedo: opensh_sim::UnitId(i as u32),
                    },
                })
                .collect(),
            combat: Arc::default(),
            mission: None,
            player_detected: false,
            compression: 1,
            effective: 1.0,
            paused: false,
        }
    }

    #[test]
    fn mailbox_passes_every_event_once_in_order() {
        let mailbox = Arc::new(Mailbox::default());
        let total = 20_000u64;
        let producer = {
            let mailbox = mailbox.clone();
            std::thread::spawn(move || {
                let mut next = 0;
                let mut burst = 1;
                while next < total {
                    let n = burst.min(total - next);
                    mailbox.put(numbered(next, n));
                    next += n;
                    burst = burst * 7 % 97 + 1;
                    if next % 3 == 0 {
                        std::thread::yield_now();
                    }
                }
            })
        };
        let mut seen = Vec::new();
        let mut takes = 0;
        while seen.len() < total as usize {
            if let Some(p) = mailbox.take() {
                takes += 1;
                assert_eq!(p.snapshot.tick, Tick(0));
                seen.extend(p.events.iter().map(|e| e.tick.0));
            }
            std::thread::yield_now();
        }
        producer.join().unwrap();
        assert!(mailbox.take().is_none());
        assert_eq!(seen, (0..total).collect::<Vec<_>>());
        assert!(takes <= mailbox.puts());
    }

    #[test]
    fn merging_keeps_the_newest_debriefing_and_gun_reports() {
        let mut older = numbered(0, 2);
        older.mission = Some(Arc::new(Debriefing {
            title: "t".into(),
            status: Default::default(),
            end: None,
            elapsed: 0.0,
            objectives: Vec::new(),
            kills: Vec::new(),
            kill_awards: Vec::new(),
            tonnage_sunk: Default::default(),
            units_lost: Default::default(),
            crew_start: Default::default(),
            crew_end: Default::default(),
            renown: 0.0,
        }));
        let gun = (opensh_sim::UnitId(3), 1);
        Arc::make_mut(&mut older.combat)
            .gun_reports
            .push((gun, Default::default()));
        let mut newer = numbered(2, 1);
        newer.absorb(older);
        assert_eq!(newer.events.len(), 3);
        assert!(newer.mission.is_some());
        assert_eq!(newer.combat.gun_reports.len(), 1);
        assert_eq!(newer.combat.gun_reports[0].0, gun);
    }

    /// How long the thread tests wait for the thread to make progress: only a broken
    /// thread takes this long, however loaded the machine.
    const PATIENCE: Duration = Duration::from_secs(30);

    /// Batches on a fake clock (no wall time): 0.4 s at ×1024 runs thousands of ticks with
    /// the mailbox untaken and publishes nothing more; once taken, the next batch publishes.
    #[test]
    fn an_untaken_mailbox_stays_one_publish() {
        let (_tx, rx) = mpsc::channel();
        let mailbox = Arc::new(Mailbox::default());
        let mut r = Runner::new(SimState::new(1), 1024, false, rx, mailbox.clone());
        let t0 = Instant::now();
        r.pacer = Pacer::new(t0, r.state.tick.0, 1024);
        r.rate_window = (t0, r.state.tick.0);
        r.send_snapshot();
        let now = std::cell::Cell::new(t0);
        let clock = || now.get();
        for _ in 0..100 {
            now.set(now.get() + Duration::from_millis(4));
            r.batch(&clock);
        }
        assert_eq!(mailbox.puts(), 1);
        assert!(
            r.state.tick.0 > 1000,
            "ticks ran while untaken: {:?}",
            r.state.tick
        );
        assert_eq!(mailbox.take().unwrap().snapshot.tick, Tick(0));
        now.set(now.get() + Duration::from_millis(4));
        r.batch(&clock);
        assert_eq!(mailbox.puts(), 2);
        assert_eq!(mailbox.take().unwrap().snapshot.tick, r.state.tick);
    }

    #[test]
    fn waiting_events_stop_the_ticks_until_taken() {
        let (_tx, rx) = mpsc::channel();
        let mailbox = Arc::new(Mailbox::default());
        let mut r = Runner::new(SimState::new(1), 1, false, rx, mailbox.clone());
        r.send_snapshot();
        r.events = numbered(0, MAX_WAITING_EVENTS as u64).events;
        assert!(r.waiting());
        assert!(mailbox.take().is_some());
        assert!(!r.waiting());
        r.send_snapshot();
        assert_eq!(mailbox.take().unwrap().events.len(), MAX_WAITING_EVENTS);
    }

    #[test]
    fn a_capture_is_at_the_tick_the_mailbox_ends() {
        let sim = SimThread::spawn(SimState::new(1), 64, false, None).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let (tx, rx) = mpsc::channel();
        sim.send(SimControl::Capture {
            anywhere: true,
            reply: tx,
        });
        let captured = rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        assert_eq!(sim.drain().unwrap().snapshot.tick, captured.tick);
        // Held: no tick runs until released.
        std::thread::sleep(Duration::from_millis(60));
        assert!(sim.drain().is_none());
        let tick = captured.tick;
        let _doc = captured.release();
        let start = Instant::now();
        let mut later = tick;
        while later == tick && start.elapsed() < PATIENCE {
            if let Some(p) = sim.drain() {
                later = p.snapshot.tick;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(later > tick);
    }

    #[test]
    fn fatigue_hold_is_ordered_when_the_compression_crosses_the_rule() {
        let (_tx, rx) = mpsc::channel();
        let mut state = SimState::new(1);
        let class = state.add_class(opensh_sim::UnitClass {
            name: "Boat".into(),
            model: "boat.dat".into(),
            params: opensh_sim::state::ClassParams::Submarine(Default::default()),
        });
        state.spawn(
            "boat",
            opensh_sim::UnitKind::Submarine,
            opensh_sim::Side::Axis,
            class,
            true,
            Default::default(),
        );
        let mut r = Runner::new(state, 1, false, rx, Arc::default());
        r.limits.fatigue_max = Some(32);
        r.tick();
        assert!(!r.state.crew.fatigue_held);
        r.handle(SimControl::Compression(64));
        r.tick();
        assert!(r.state.crew.fatigue_held);
        r.handle(SimControl::Compression(8));
        r.tick();
        assert!(!r.state.crew.fatigue_held);
    }

    /// Land east of `x = coast`, deep water west of it.
    #[derive(Debug)]
    struct Coast(f64);

    impl opensh_sim::seabed::SeabedSource for Coast {
        fn depth_at(&self, x: f64, _z: f64) -> Option<f64> {
            Some(if x >= self.0 { -10.0 } else { 100.0 })
        }
    }

    #[test]
    fn a_held_ceiling_clamps_raising_until_the_situation_ends() {
        let (_tx, rx) = mpsc::channel();
        let mut state = SimState::new(1);
        let class = state.add_class(opensh_sim::UnitClass {
            name: "Boat".into(),
            model: "boat.dat".into(),
            params: opensh_sim::state::ClassParams::Ship(Default::default()),
        });
        state.spawn(
            "boat",
            opensh_sim::UnitKind::Ship,
            opensh_sim::Side::Axis,
            class,
            true,
            Default::default(),
        );
        state.set_seabed(Some(Arc::new(Coast(500.0))));
        let mut r = Runner::new(state, 1024, false, rx, Arc::default());
        r.handle(SimControl::Limits(crate::profile::CompressionLimits {
            land_proximity: 4,
            ..Default::default()
        }));
        assert!(r.tick(), "starting near land drops at once");
        assert_eq!(r.compression, 4);
        r.handle(SimControl::Compression(1024));
        assert_eq!(r.compression, 4, "raising past the ceiling does not take");
        assert!(r.urgent, "the held level is published");
        r.handle(SimControl::Compression(2));
        assert_eq!(r.compression, 2, "lowering does");
        // The land goes away: nothing raises by itself, the player may raise again.
        r.state.set_seabed(None);
        for _ in 0..crate::compression_watch::LAND_CHECK_SECONDS * u64::from(TICKS_PER_SECOND) {
            r.tick();
        }
        assert_eq!(r.ceiling, None);
        assert_eq!(r.compression, 2);
        r.handle(SimControl::Compression(1024));
        assert_eq!(r.compression, 1024);
    }

    #[test]
    fn a_batch_behind_its_pacing_says_so() {
        let (_tx, rx) = mpsc::channel();
        let mut r = Runner::new(SimState::new(1), 8, false, rx, Arc::default());
        let t0 = Instant::now();
        r.pacer = Pacer::new(t0, r.state.tick.0, 8);
        let now = std::cell::Cell::new(t0);
        let clock = || now.get();
        // On pace: the ticks due ran, the next is ahead.
        now.set(t0 + Duration::from_millis(100));
        r.batch(&clock);
        assert!(!r.behind);
        // A clock that moves on while the batch runs (a slow tick): behind.
        let late = || {
            now.set(now.get() + Duration::from_millis(50));
            now.get()
        };
        r.batch(&late);
        assert!(r.behind);
    }

    #[test]
    fn career_requests_go_with_the_orders() {
        let board = Arc::new(Mutex::new(crate::campaign::career::PatrolBoard::default()));
        let mut reader = crate::campaign::career::BoardReader::new(board);
        let (tx, rx) = mpsc::channel();
        reader.send_requests_to(tx);
        reader.request(PatrolRequest::WeatherReport);
        let Ok(SimControl::Patrol(r)) = rx.try_recv() else {
            panic!("no request sent");
        };
        assert_eq!(r, PatrolRequest::WeatherReport);
        let (_tx, control) = mpsc::channel();
        let mut runner = Runner::new(SimState::new(1), 1, false, control, Arc::default());
        runner.handle(SimControl::Patrol(r));
        assert_eq!(runner.requests, [r]);
        runner.tick();
        assert!(runner.requests.is_empty());
    }

    #[test]
    fn the_replay_so_far_comes_from_the_recording() {
        let copy = |r: &mut Runner| {
            let (tx, rx) = mpsc::channel();
            r.handle(SimControl::ReplayCopy { reply: tx });
            rx.try_recv().expect("an answer")
        };
        let (_tx, control) = mpsc::channel();
        let mut r = Runner::new(SimState::new(1), 1, false, control, Arc::default());
        assert!(copy(&mut r).is_none(), "not recorded");
        let spec = crate::replay::RecordSpec {
            path: std::path::PathBuf::from("unused.replay"),
            source: crate::saves::Source::Builtin("slice".into()),
            title: String::new(),
            profile: opensh_save::SaveProfile::new("stock"),
            data: 1,
        };
        r.recorder = crate::replay::Recorder::start(&r.state, None, spec);
        assert!(r.recorder.is_some(), "recording");
        r.handle(SimControl::Order(Order {
            unit: opensh_sim::UnitId(0),
            command: Command::Telegraph(opensh_sim::EngineOrder::Full),
        }));
        r.tick();
        r.tick();
        let replay = copy(&mut r).expect("the recording so far");
        assert_eq!(replay.end_tick, r.state.tick);
        assert_eq!(replay.orders.len(), 1);
        r.tick();
        assert_eq!(copy(&mut r).unwrap().end_tick, r.state.tick, "it goes on");
    }

    #[test]
    fn thread_publishes_and_stops() {
        let sim = SimThread::spawn(SimState::new(1), 1024, false, None).unwrap();
        let start = Instant::now();
        let mut last = 0;
        while start.elapsed() < PATIENCE && last < 200 {
            if let Some(p) = sim.drain() {
                last = p.snapshot.tick.0;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(last >= 200, "reached tick {last}");
        sim.send(SimControl::Pause(true));
        drop(sim);
    }
}
