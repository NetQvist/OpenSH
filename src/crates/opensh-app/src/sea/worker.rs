//! The wave-grid worker thread and its pacing (window mode): [`SeaWorker`] asks for grids
//! ahead of the shown time ([`SeaPacer`]) and shows the two sets around it.

use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::JoinHandle;

use opensh_render::OceanUploader;

use super::*;

struct Request {
    time: f64,
    sea: SeaState,
    recycle: Option<FieldGrids>,
    /// Prepare the set for this renderer's GPU.
    uploader: Option<OceanUploader>,
}

/// Most grid sets held for blending: those after the shown time and the last one before
/// it (more only when time stands still).
pub(super) const SEA_SETS: usize = 8;
/// How far ahead of the shown time a request asks, in mean evaluation turnarounds (request
/// sent → grids taken by a frame). The newest set must stay ahead of the shown time until
/// the next one arrives, two turnarounds later at worst (frame quantisation makes them
/// uneven); 3 leaves a margin.
pub const LEAD_TURNAROUNDS: f64 = 3.0;
/// At least this many recent worst turnarounds ahead (uneven evaluation times under load).
pub const LEAD_PEAKS: f64 = 2.2;
/// The remembered worst turnaround decays over this time (seconds).
const PEAK_MEMORY: f64 = 30.0;
/// Weight of a new turnaround in its average.
const TURNAROUND_SMOOTHING: f64 = 0.2;
/// Longest turnaround taken into the average (seconds).
const MAX_TURNAROUND: f64 = 0.25;

/// When the window asks the sea worker for grids, on wall times in seconds (pure, so the
/// timing is testable on a fake clock).
#[derive(Debug, Clone, Default)]
pub struct SeaPacer {
    /// Wall time the running request was sent.
    sent: Option<f64>,
    /// Mean turnaround (seconds).
    turnaround: f64,
    /// Recent worst turnaround (seconds, decaying over [`PEAK_MEMORY`]) and when it was
    /// last updated.
    peak: (f64, f64),
}

impl SeaPacer {
    /// A request is running.
    pub fn busy(&self) -> bool {
        self.sent.is_some()
    }

    /// Mean turnaround of a request (seconds; 0 before the first).
    pub fn turnaround(&self) -> f64 {
        self.turnaround
    }

    /// The running request's grids were taken at wall time `wall`.
    pub fn arrived(&mut self, wall: f64) {
        if let Some(s) = self.sent.take() {
            let t = (wall - s).clamp(0.0, MAX_TURNAROUND);
            let (peak, at) = self.peak;
            self.peak = (
                (peak * (-(wall - at).max(0.0) / PEAK_MEMORY).exp()).max(t),
                wall,
            );
            self.turnaround = if self.turnaround > 0.0 {
                self.turnaround + TURNAROUND_SMOOTHING * (t - self.turnaround)
            } else {
                t
            };
        }
    }

    /// The running request is lost (the worker stopped).
    pub fn cancel(&mut self) {
        self.sent = None;
    }

    /// The time to ask for at wall time `wall` when the shown time is `time` at `rate`
    /// simulated seconds per wall second, unless a request runs or `newest` (the newest
    /// grids' time) already is that time. Marks the request sent. The lead is
    /// [`LEAD_TURNAROUNDS`] mean or [`LEAD_PEAKS`] worst recent turnarounds, the larger;
    /// the requested times are at least a fifth of the lead apart.
    #[expect(
        clippy::float_cmp,
        reason = "the very set already asked for (the same time value)"
    )]
    pub fn request(&mut self, wall: f64, time: f64, rate: f64, newest: Option<f64>) -> Option<f64> {
        if self.busy() {
            return None;
        }
        let ahead = if rate > 0.0 && rate.is_finite() {
            rate * (LEAD_TURNAROUNDS * self.turnaround).max(LEAD_PEAKS * self.peak.0)
        } else {
            0.0
        };
        let want = time + ahead;
        // Spread the sets over the lead so that those ahead fit in [`SEA_SETS`] (the
        // worker rests in between).
        let spacing = ahead / (SEA_SETS - 3) as f64;
        if newest.is_some_and(|n| n == want || (ahead > 0.0 && want - n < spacing)) {
            return None;
        }
        self.sent = Some(wall);
        Some(want)
    }
}

/// The wave-grid worker thread (window mode).
#[derive(Debug)]
pub struct SeaWorker {
    requests: Option<Sender<Request>>,
    results: Receiver<SeaGrids>,
    thread: Option<JoinHandle<()>>,
    /// Wall-clock origin of the pacer's times.
    epoch: Instant,
    pub(super) pacer: SeaPacer,
    /// Finished grids, ascending in time (at most [`SEA_SETS`]).
    sets: VecDeque<SeaGrids>,
    /// The blend shown ([`SeaWorker::present`]).
    shown: Option<SeaGrids>,
    spare: Vec<FieldGrids>,
    /// What the worker prepares the sets for the GPU with (`None`: no sets).
    uploader: Option<OceanUploader>,
    /// The height scale by position given to the grids shown ([`SeaWorker::set_scale`]).
    scale: Arc<SeaScale>,
}

impl SeaWorker {
    /// Starts the thread; the field is built on the first request.
    pub fn spawn(seed: u64) -> Result<Self> {
        let (requests, worker_requests) = mpsc::channel::<Request>();
        let (worker_results, results) = mpsc::channel();
        let threads = field_threads();
        let thread = std::thread::Builder::new()
            .name("sea".into())
            .spawn(move || {
                let _tag = opensh_memtrack::scope(opensh_memtrack::Tag::SEA);
                worker(seed, threads, &worker_requests, &worker_results)
            })
            .context("starting the sea thread")?;
        Ok(Self {
            requests: Some(requests),
            results,
            thread: Some(thread),
            epoch: Instant::now(),
            pacer: SeaPacer::default(),
            sets: VecDeque::new(),
            shown: None,
            spare: Vec::new(),
            uploader: None,
            scale: Arc::default(),
        })
    }

    /// A worker without a thread holding `grids` only (a still: the game's headless
    /// screenshot evaluates its sea synchronously with [`evaluate`] and shows it through the
    /// same scene as the window): [`SeaWorker::present`] and [`SeaWorker::latest`] give
    /// those grids, nothing is ever asked for.
    pub fn fixed(grids: SeaGrids) -> Self {
        // The sender is dropped at once: polling finds the channel closed and stops asking.
        let (_, results) = mpsc::channel();
        Self {
            requests: None,
            results,
            thread: None,
            epoch: Instant::now(),
            pacer: SeaPacer::default(),
            sets: VecDeque::from([grids]),
            shown: None,
            spare: Vec::new(),
            uploader: None,
            scale: Arc::default(),
        }
    }

    /// Prepares the following sets for the GPU with `uploader` (the renderer's
    /// [`Renderer::ocean_uploader`]; `None`: not at all, the render thread then prepares
    /// the grids it shows).
    pub fn set_uploader(&mut self, uploader: Option<OceanUploader>) {
        self.uploader = uploader;
    }

    fn wall(&self) -> f64 {
        self.epoch.elapsed().as_secs_f64()
    }

    /// Takes a finished evaluation if there is one, then asks for `sea` at `time` unless a
    /// request is running or the newest grids are already for it. Returns `true` when new
    /// grids arrived. [`SeaWorker::latest`] is then the newest grids (the viewer).
    pub fn update(&mut self, sea: SeaState, time: f64) -> bool {
        let arrived = self.poll();
        while self.sets.len() > 1 {
            self.retire_oldest();
        }
        self.shown = None;
        self.ask(sea, time, 0.0);
        arrived
    }

    /// For a smoothly running clock (the game window): takes finished evaluations, asks
    /// for `sea` ahead of `time` by [`LEAD_TURNAROUNDS`] mean turnarounds at `rate`
    /// simulated seconds per wall second, and makes [`SeaWorker::latest`] the grids at
    /// exactly `time`, blended from the two finished sets around it (the nearest set when
    /// the worker is late). Returns `true` when new grids arrived.
    pub fn present(&mut self, sea: SeaState, time: f64, rate: f64) -> bool {
        let arrived = self.poll();
        self.ask(sea, time, rate);
        self.compose(time);
        if let Some(shown) = &mut self.shown {
            shown.scale = Arc::clone(&self.scale);
        }
        arrived
    }

    /// The height scale by position for the grids shown from the next
    /// [`SeaWorker::present`] on (the snapshot's, `opensh_sim` `weather::local_sea`).
    pub fn set_scale(&mut self, scale: Arc<SeaScale>) {
        self.scale = scale;
    }

    /// Sends a request when the pacer wants one.
    fn ask(&mut self, sea: SeaState, time: f64, rate: f64) {
        let wall = self.wall();
        let newest = self.sets.back().filter(|g| g.sea == sea).map(|g| g.time);
        let Some(tx) = &self.requests else { return };
        if let Some(want) = self.pacer.request(wall, time, rate, newest) {
            let recycle = self.spare.pop();
            if tx
                .send(Request {
                    time: want,
                    sea,
                    recycle,
                    uploader: self.uploader.clone(),
                })
                .is_err()
            {
                self.pacer.cancel();
            }
        }
    }

    /// Makes `shown` the grids at `time`: the two sets around it and the weight (nothing
    /// is blended here: the GPU blends the drawn sea, samples blend per query).
    #[expect(
        clippy::float_cmp,
        reason = "the set already shown (the same time value)"
    )]
    fn compose(&mut self, time: f64) {
        // Keep one set at or before the shown time (the blend shown lets go of its sets,
        // so their buffers can be recycled).
        if self.sets.len() > 2 && self.sets[1].time <= time {
            self.shown = None;
        }
        while self.sets.len() > 2 && self.sets[1].time <= time {
            self.retire_oldest();
        }
        let times: Vec<f64> = self.sets.iter().map(|g| g.time).collect();
        let Some((i, j, w)) = bracket(&times, time) else {
            return;
        };
        let (a, b) = (&self.sets[i], &self.sets[j]);
        let at = if i == j { a.time } else { time };
        if self
            .shown
            .as_ref()
            .is_some_and(|s| s.time == at && s.sea == b.sea)
        {
            return;
        }
        let cost = self.sets.back().map_or(Duration::ZERO, |g| g.cost);
        let set = |g: &SeaGrids| g.sets.as_ref().map(|(s, _)| Arc::clone(s));
        self.shown = Some(if i == j || !same_layout(&a.grids, &b.grids) {
            // One set (or sets that cannot blend: the newer one).
            let one = if i == j { a } else { b };
            SeaGrids {
                time: at,
                ..one.clone()
            }
        } else {
            SeaGrids {
                time: at,
                sea: b.sea,
                cost,
                grids: Arc::clone(&a.grids),
                toward: Some((Arc::clone(&b.grids), w)),
                sets: set(a).zip(set(b)).map(|(x, y)| (x, Some(y))),
                scale: Arc::clone(&self.scale),
            }
        });
    }

    /// Blocks up to `timeout` for the first grids (window start).
    pub fn wait_first(&mut self, timeout: Duration) {
        if !self.sets.is_empty() || !self.pacer.busy() {
            return;
        }
        if let Ok(g) = self.results.recv_timeout(timeout) {
            self.accept(g);
        }
    }

    /// The grids to show: after [`SeaWorker::present`] the blend at its time, else the
    /// newest grids.
    pub fn latest(&self) -> Option<&SeaGrids> {
        self.shown.as_ref().or(self.sets.back())
    }

    /// Mean wall time from a request to its grids being taken (seconds).
    pub fn turnaround(&self) -> f64 {
        self.pacer.turnaround()
    }

    fn poll(&mut self) -> bool {
        let mut arrived = false;
        loop {
            match self.results.try_recv() {
                Ok(g) => {
                    self.accept(g);
                    arrived = true;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.pacer.cancel();
                    self.requests = None;
                    break;
                }
            }
        }
        arrived
    }

    fn accept(&mut self, g: SeaGrids) {
        self.pacer.arrived(self.wall());
        // Older than every set held: time went back (a new state), the others no longer
        // apply. Otherwise in time order (a shorter lead can ask for an earlier time).
        if self.sets.front().is_some_and(|f| g.time < f.time) {
            while !self.sets.is_empty() {
                self.retire_oldest();
            }
        }
        let at = self
            .sets
            .iter()
            .position(|s| s.time > g.time)
            .unwrap_or(self.sets.len());
        self.sets.insert(at, g);
        while self.sets.len() > SEA_SETS {
            self.retire_oldest();
        }
    }

    fn retire_oldest(&mut self) {
        if let Some(old) = self.sets.pop_front()
            && let Ok(grids) = Arc::try_unwrap(old.grids)
        {
            self.keep_spare(grids);
        }
    }

    fn keep_spare(&mut self, grids: FieldGrids) {
        if self.spare.len() < 2 {
            self.spare.push(grids);
        }
    }
}

impl Drop for SeaWorker {
    fn drop(&mut self) {
        self.requests = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn worker(seed: u64, threads: usize, requests: &Receiver<Request>, results: &Sender<SeaGrids>) {
    let mut field: Option<WaveField> = None;
    let mut spare: Option<FieldGrids> = None;
    // The last set prepared: the next one carries its mixed moments (exact blends).
    let mut prev: Option<Arc<OceanSet>> = None;
    while let Ok(mut request) = requests.recv() {
        // Only the newest request matters.
        while let Ok(newer) = requests.try_recv() {
            spare = request.recycle.take().or(spare);
            request = newer;
        }
        let start = Instant::now();
        if field.is_none() {
            match WaveField::new(OceanParams::new(request.sea), seed) {
                Ok(f) => field = Some(f),
                Err(e) => {
                    tracing::warn!("no sea: {e}");
                    return;
                }
            }
        }
        let Some(field) = field.as_mut() else { return };
        if field.params().sea != request.sea {
            // Keeps every cell's random numbers: the same surface as a fresh field.
            field.set_sea_state(request.sea);
        }
        let mut grids = request
            .recycle
            .or_else(|| spare.take())
            .unwrap_or_else(|| field.new_grids());
        field.evaluate_into(request.time, &mut grids, threads);
        // The set for the GPU (mips, texels, variance tables), here rather than on the
        // render thread.
        let set = request.uploader.as_ref().and_then(|u| {
            let frame = frame_of(&grids, &request.sea, DVec3::ZERO);
            OceanSet::build(&frame, u, prev.as_deref())
                .inspect_err(|e| tracing::warn!("sea set: {e}"))
                .ok()
                .map(Arc::new)
        });
        prev.clone_from(&set);
        let mut out = SeaGrids::new(request.time, request.sea, grids, start.elapsed());
        out.sets = set.map(|s| (s, None));
        if results.send(out).is_err() {
            return;
        }
    }
}
