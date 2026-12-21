//! The simulation thread.
//!
//! It owns the [`SimState`], runs fixed 1/20 s ticks at 20 Hz × time compression, takes
//! orders, career requests and settings from a channel and hands the newest [`Snapshot`]
//! plus the events since the previous hand-over to the main thread through a [`Mailbox`].
//! The main thread never touches the state.
//!
//! Pacing: the number of ticks due is computed from the wall time since an anchor (reset on
//! every compression or pause change), so ticks never drift. One batch runs at most
//! [`MAX_TICKS_PER_BATCH`] ticks and at most [`BATCH_BUDGET`] of wall time: a batch that
//! runs out of time ends there and the next starts at once, after the orders that came in;
//! if the thread falls further behind than one batch, the backlog is dropped (the achieved
//! compression, which the HUD then shows, drops) instead of stalling. Between batches the
//! thread sleeps on the order channel, so orders apply at the next tick.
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

use opensh_hud::game_hud::PatrolRequest;

/// Selectable time compression levels: ×1 to ×1024, the data's range (its `Maximum` caps
/// them, `crate::profile::CompressionLimits::maximum`), then the transit levels ×2048,
/// ×4096 and ×8192 above it (the `transit_compression` switch,
/// `crate::profile::CompressionLimits::top`; *ours*).
pub const COMPRESSION_LEVELS: [u32; 14] = [
    1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096, 8192,
];
/// Most ticks run between two publishes.
pub const MAX_TICKS_PER_BATCH: u64 = 2048;
/// Longest one batch runs its ticks (wall time; *ours*: a frame at 60 frames a second).
/// A compression the simulation cannot keep up with then still publishes and takes orders
/// at the display rate; the ticks not run are not made up once a batch's worth is missing.
pub const BATCH_BUDGET: Duration = Duration::from_micros(16_667);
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
/// held (up to `CAPTURE_HOLD`): the main thread takes the mailbox, which then ends at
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
    /// never refused for danger. Orders and requests already received are
    /// carried out first (one tick), so none is lost to the save; everything up to the
    /// captured tick is published before the answer ([`Captured`]).
    Capture {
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
    /// The multiplayer lockstep's messages (`crate::net_game::lockstep`).
    Net(crate::net_game::NetControl),
    /// Publish the units' debug view ([`Published::debug`]) with every snapshot, or stop
    /// (the debug overlays and the map reveal, `documentation/game/debug.md`). Read only:
    /// no order, never recorded or saved.
    DebugView(bool),
    /// The debug mode's hot reload (`crate::hot_reload`): read the simulation's tables
    /// the changed files touch again (off this thread) and apply them at the next tick
    /// (`opensh_sim::debug::DebugCommand::DataChanged`). Refused while a replay is
    /// recorded or played back and in multiplayer.
    DataChanged(Box<crate::hot_reload::SimReload>),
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
    /// Every unit's state at the same tick for the debug overlays, while the game asks for
    /// it ([`SimControl::DebugView`]); `None` otherwise.
    pub debug: Option<Arc<opensh_sim::debug_view::DebugView>>,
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
        if self.debug.is_none() {
            self.debug = older.debug;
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
    /// A multiplayer battle ([`ReplayMode::Net`]).
    net: bool,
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
        let keeps_replay = matches!(replay, ReplayMode::Record(_) | ReplayMode::Play(_));
        let net = matches!(replay, ReplayMode::Net(_));
        let handle = std::thread::Builder::new()
            .name("simulation".into())
            .spawn(move || {
                let _tag = crate::memory::scope(crate::memory::Tag::SIM);
                let mut runner = Runner::new(state, compression, paused, control_rx, publish);
                runner.patrol = patrol;
                match replay {
                    ReplayMode::Off => {}
                    ReplayMode::Record(spec) => runner.record = Some(*spec),
                    ReplayMode::Play(p) => runner.playback = Some(p),
                    ReplayMode::Net(l) => {
                        // A client follows the host's clock, never its own pause.
                        runner.paused &= !l.is_follow();
                        runner.net = Some(l);
                    }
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
            net,
        })
    }

    /// A multiplayer battle (`crate::net_game`): the menu does not pause it.
    pub fn is_net(&self) -> bool {
        self.net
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

    /// A sender of control messages apart from this handle (the crash report's emergency
    /// save, `crate::crash`): sending fails once the thread has stopped, and it does not
    /// keep the thread running ([`SimControl::Quit`] on drop stops it).
    pub fn control(&self) -> Sender<SimControl> {
        self.tx.clone()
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
    /// The player's supplies running out (`crate::supply_cut`).
    supplies: crate::supply_cut::SupplyCut,
    /// The ceiling the watch holds now, the transit rule's included (`None`: none; the
    /// data's `Maximum` unless the transit levels are free,
    /// `CompressionWatch::held`): a compression asked above it is held at it.
    ceiling: Option<u32>,
    /// The last batch ended behind its pacing (the next tick was already due).
    behind: bool,
    /// A recording to start at the first tick ([`ReplayMode::Record`]).
    record: Option<crate::replay::RecordSpec>,
    /// The recording running.
    recorder: Option<crate::replay::Recorder>,
    /// The replay played back ([`ReplayMode::Play`]).
    playback: Option<Box<crate::replay::Playback>>,
    /// The multiplayer lockstep ([`ReplayMode::Net`]).
    net: Option<Box<crate::net_game::Lockstep>>,
    /// Publish the units' debug view ([`SimControl::DebugView`]).
    debug_view: bool,
    /// The career's traffic beyond the streaming radius for the debug view, and the
    /// streaming update it was read at ([`crate::campaign::PatrolStreamer::offstage`]).
    offstage: (f64, Arc<Vec<opensh_sim::debug_view::OffstageGroup>>),
}

/// The debug map reveal shows the career's traffic out to this range of the boat (metres).
/// *Ours:* the North Atlantic's width around the boat.
pub(crate) const OFFSTAGE_RANGE_M: f64 = 3_000_000.0;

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
        let limits = crate::profile::CompressionLimits::default();
        let watch = crate::compression_watch::CompressionWatch::default();
        let ceiling = watch.held(&limits);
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
            limits,
            watch,
            supplies: Default::default(),
            ceiling,
            behind: false,
            record: None,
            recorder: None,
            playback: None,
            net: None,
            debug_view: false,
            offstage: (f64::NAN, Arc::default()),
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
        let following = self.net.as_ref().is_some_and(|n| n.is_follow());
        match message {
            SimControl::Order(_) | SimControl::Patrol(_) if playing => {}
            // A client's orders go to the host, which gives them back at their tick.
            SimControl::Order(o) if self.net.as_ref().is_some_and(|n| n.forward_order(&o)) => {}
            SimControl::Order(o) => self.orders.push(o),
            SimControl::Patrol(r) => self.requests.push(r),
            SimControl::Compression(c) => self.compression_asked(c),
            // A client runs at the host's pace: the host's pause pauses all.
            SimControl::Pause(_) if following => {}
            SimControl::Pause(p) => self.paused = p || over,
            SimControl::Net(n) => self.net_control(n),
            SimControl::DebugView(on) => {
                self.debug_view = on;
                self.urgent = true;
            }
            SimControl::Limits(l) => {
                // The transit levels follow the game's own switch (saved with the state and,
                // in a battle, the lobby's agreed setting), whatever the window asks.
                let transit = self
                    .state
                    .fidelity
                    .on(opensh_sim::fidelity::Switch::TransitCompression);
                self.limits = crate::profile::CompressionLimits {
                    transit: l.transit && transit,
                    ..l
                };
                // The minimum key changes the contacts' ceiling at once.
                self.ceiling = self.watch.held(&self.limits);
            }
            SimControl::Capture { reply } => self.capture(&reply),
            SimControl::DataChanged(reload) => self.data_changed(*reload),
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
            // The host tells the clients its pause and compression at once.
            if let Some(n) = self.net.as_mut() {
                n.flush(&self.state, self.compression, self.paused);
            }
        }
    }

    /// Restarts the pacing and the rate window now.
    fn reanchor(&mut self) {
        let now = Instant::now();
        self.pacer = Pacer::new(now, self.state.tick.0, self.compression);
        self.rate_window = (now, self.state.tick.0);
    }

    /// [`SimControl::DataChanged`]: the simulation's tables read again from the changed
    /// files on a helper thread (this thread reads no data, `threads.md`), reported, and
    /// staged for their order at the next tick; refused while a replay is recorded or
    /// played back and in multiplayer.
    fn data_changed(&mut self, reload: crate::hot_reload::SimReload) {
        let replay = self.recorder.is_some() || self.record.is_some() || self.playback.is_some();
        if let Some(why) = crate::hot_reload::refusal(true, replay, self.net.is_some()) {
            crate::hot_reload::report(&format!("refused, {}", why.text()));
            return;
        }
        let state = &self.state;
        let read = std::thread::scope(|s| {
            std::thread::Builder::new()
                .name("hot reload read".into())
                .spawn_scoped(s, || {
                    opensh_sim::data::DataReload::read(&reload.vfs, state, &reload.changed)
                })
                .ok()
                .and_then(|h| h.join().ok())
        });
        let Some(mut data) = read else {
            crate::hot_reload::report("reading the changed tables failed; nothing applied");
            return;
        };
        data.tuning = reload.tuning;
        for line in data.report(&self.state) {
            crate::hot_reload::report(&line);
        }
        if data.is_empty() {
            return;
        }
        let ticket = opensh_sim::debug::stage(data);
        self.orders.push(Order {
            unit: self.state.player().unwrap_or(opensh_sim::UnitId(0)),
            command: Command::Debug(opensh_sim::debug::DebugCommand::DataChanged(ticket)),
        });
    }

    /// [`SimControl::Capture`]: pending orders first, everything published, then the
    /// capture; the thread holds still while the main thread saves its part.
    fn capture(&mut self, reply: &Sender<CaptureResult>) {
        if !self.orders.is_empty() || !self.requests.is_empty() {
            self.tick();
            if let Some(n) = self.net.as_mut() {
                n.flush(&self.state, self.compression, self.paused);
            }
        }
        self.send_snapshot();
        let (hold, held) = mpsc::channel();
        let tick = self.state.tick;
        let result = crate::saves::capture(&self.state, self.patrol.as_ref()).map(|doc| Captured {
            doc,
            tick,
            hold,
        });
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
        let (viewer, compression, paused) = self.shown();
        let published = Published {
            snapshot: Arc::new(Snapshot::capture_for(
                &self.state,
                &mut self.snapshots,
                viewer,
            )),
            combat: Arc::new(crate::combat::CombatView::capture(&self.state, &events)),
            mission,
            player_detected: opensh_sim::attention::player_detected(&self.state),
            debug: self.debug_view.then(|| Arc::new(self.debug_capture())),
            events,
            compression,
            effective: if paused { 0.0 } else { self.effective },
            paused,
        };
        self.publish.put(published);
        self.urgent = false;
        self.unpublished = false;
        crate::perf::sim_snapshot(perf);
    }

    /// The debug view now, with the career's traffic beyond the streaming radius (read
    /// again once per streaming update).
    fn debug_capture(&mut self) -> opensh_sim::debug_view::DebugView {
        let mut view = opensh_sim::debug_view::DebugView::capture(&self.state);
        if let Some(p) = &self.patrol {
            let at = p.last_update();
            if self.offstage.0.to_bits() != at.to_bits() {
                self.offstage = (at, Arc::new(p.offstage(&self.state, OFFSTAGE_RANGE_M)));
            }
            view.offstage = Arc::clone(&self.offstage.1);
        }
        view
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
        // A client's orders are the host's of this tick.
        let followed = self.net.as_mut().and_then(|n| n.orders_at(self.state.tick));
        let (orders, requests) = match (&self.playback, followed) {
            (_, Some(orders)) => (orders, Vec::new()),
            // The recording's orders, its fatigue holds among them.
            (Some(p), None) => (
                p.orders_at(self.state.tick).to_vec(),
                p.requests_at(self.state.tick).to_vec(),
            ),
            (None, None) => {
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
        if let Some(n) = self.net.as_mut() {
            n.before_step(self.state.tick, &orders);
        }
        let first = self.events.len();
        step(&mut self.state, &orders, &mut self.events);
        self.unpublished = true;
        // A client never changes the compression: the host's attention rules run it.
        if self.net_after_step() {
            return false;
        }
        let radio = self
            .patrol
            .as_mut()
            .is_some_and(|p| p.after_tick(&mut self.state, &self.events[first..], &requests));
        // A radio contact report about something near the boat cuts it once (`RadioReport`).
        let radio_report = self
            .patrol
            .as_mut()
            .is_some_and(|p| p.take_radio_cut())
            .then_some(self.limits.radio_report);
        if let Some(r) = self.recorder.as_mut() {
            r.after_tick(&self.state, self.patrol.as_ref());
        }
        if let Some(p) = self.playback.as_mut()
            && p.after_tick(&self.state, self.patrol.as_ref()).is_some()
        {
            // The recording's end: hold still (the batch ends, the pause is published).
            self.handle(SimControl::Pause(true));
            return true;
        }
        // A campaign news message drops compression where the data set says so (stock ×1,
        // the packs not at all).
        let radio_cap = radio.then(|| self.limits.news_cap()).flatten();
        // The battery, the fuel or an air running out drops it once.
        let supply_cap = self
            .supplies
            .passed(&self.state)
            .then_some(crate::supply_cut::SUPPLY_CUT);
        // The situations that hold a ceiling while they last: land close by, an enemy
        // hunting the boat, damage, a worn-out crew; above the data's maximum also a contact
        // held (reads the state only).
        self.watch.check(&self.state, &self.limits);
        self.ceiling = self.watch.held(&self.limits);
        // Something needs attention or a ceiling holds: drop to the compression it allows
        // (the change re-anchors the pacing and publishes at once).
        if let Some(m) = self
            .limits
            .limit(&self.events[first..], &self.state, self.compression)
            .into_iter()
            .chain(radio_cap)
            .chain(radio_report)
            .chain(supply_cap)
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
        let following = self.net.as_ref().is_some_and(|n| n.is_follow());
        let behind = self.net_behind(now, due.saturating_sub(self.state.tick.0));
        let n = behind.min(MAX_TICKS_PER_BATCH);
        let (perf, first_tick) = (crate::perf::sim_clock(), self.state.tick.0);
        for i in 0..n {
            if self.tick() || self.events.len() >= MAX_WAITING_EVENTS {
                break;
            }
            // Out of time: the rest is due at once (the loop takes the orders first).
            if i + 1 < n && clock().saturating_duration_since(now) >= BATCH_BUDGET {
                break;
            }
        }
        crate::perf::sim_ticks(perf, self.state.tick.0 - first_tick);
        if let Some(net) = self.net.as_mut() {
            net.flush(&self.state, self.compression, self.paused);
        }
        let dropped = behind > MAX_TICKS_PER_BATCH && !following;
        if dropped {
            // Too slow for this compression: drop the backlog (budget, not breakage).
            self.pacer = Pacer::new(clock(), self.state.tick.0, self.compression);
        }
        // Behind: a full batch that could not keep up, or the next tick already due.
        if let Some(next) = self.follow_end(clock) {
            return next;
        }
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

mod net;
mod replay_mode;
pub use replay_mode::ReplayMode;
#[cfg(test)]
mod tests;
