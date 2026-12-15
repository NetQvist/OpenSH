//! Replays: a mission or patrol recorded as its start and its tick-stamped orders, played
//! back by feeding the same orders at the same ticks (`documentation/game/replays.md`).
//!
//! The simulation is deterministic from its state plus the orders of each tick (ADR 0016),
//! so a replay holds only
//! - the start: the patrol save body of the moment the recording began ([`crate::saves`]:
//!   the simulation, the campaign streaming, a career patrol's career) with what it is
//!   rebuilt from (`[patrol]`: the source and the seed);
//! - the orders and career requests given at each tick (`[replay orders]`,
//!   `[replay requests]`; [`opensh_sim::order_text`]);
//! - a hash of the state every [`HASH_EVERY`] ticks (`[replay hashes]`) and of the whole
//!   state at the end (`[replay] Final`), by which a playback knows it is still in step;
//! - the data it was made with: the save header's profile and layers (another profile or
//!   layer list is refused) and a fingerprint of the data's files (`[replay] Data`; a
//!   different one is warned about: the playback may part from the recording).
//!
//! The file is a save of kind `replay` (`opensh_save`: header, versioned [`SCHEMA`], end
//! marker and checksum). Playback rebuilds the start as a patrol save is loaded, then runs
//! the ticks giving the recorded orders only; the cameras and the time compression stay the
//! viewer's (they never touch the world, ADR 0010).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context, Result, anyhow};
use opensh_save::{Kind, SaveDoc, SaveError, SaveProfile, Schema};
use opensh_sim::{Order, SimState, Tick};
use opensh_vfs::Vfs;

use crate::campaign::PatrolStreamer;
use crate::campaign::career::PatrolRequest;
use crate::saves::{PatrolFile, Source};
use crate::session::Loaded;

/// The replay format this build writes and reads (the base version, ADR 0021
/// "Development phase").
pub const REPLAY_FORMAT: u32 = 1;

/// The replay's formats (one so far).
pub const SCHEMA: Schema = Schema {
    kind: Kind::Replay,
    oldest: 1,
    current: REPLAY_FORMAT,
    steps: &[],
    legacy_format: None,
};

/// File extension of replays.
pub const EXTENSION: &str = "replay";
/// Folder of the game's own recordings, next to the saves folder.
pub const REPLAYS_FOLDER: &str = "replays";
/// File stem prefix of the game's own recordings (only these are pruned).
const RECORDING_PREFIX: &str = "game-";
/// The game's own recordings kept; older ones are removed when a new one is written.
pub const KEEP_RECORDINGS: usize = 20;
/// Ticks between two state hashes (30 s of simulation: a few lines a game hour).
pub const HASH_EVERY: u64 = 600;
/// State hashes per line of `[replay hashes]`.
const HASHES_PER_LINE: usize = 32;

/// The replay's own section: the data fingerprint, the start and end ticks, the hashes'
/// interval and the end state's hash.
pub const REPLAY_SECTION: &str = "replay";
/// The orders, one line per tick that has any: `<tick>=<order>;<order>...`.
pub const ORDERS_SECTION: &str = "replay orders";
/// The career requests, one line per tick: `<tick>=<request>;<request>...`.
pub const REQUESTS_SECTION: &str = "replay requests";
/// The state hashes: `<tick>=<hash> <hash> ...`, [`HASH_EVERY`] ticks apart from `<tick>`.
pub const HASHES_SECTION: &str = "replay hashes";

/// A recorded mission or patrol (module docs).
#[derive(Debug, Clone, PartialEq)]
pub struct Replay {
    /// What the start is rebuilt from.
    pub source: Source,
    /// The seed the scenario is rebuilt with.
    pub seed: u64,
    /// The title shown (may be empty).
    pub title: String,
    /// The data's fingerprint ([`data_fingerprint`]).
    pub data: u64,
    /// The tick the recording starts at.
    pub start_tick: Tick,
    /// The last tick reached.
    pub end_tick: Tick,
    /// Ticks between two state hashes.
    pub hash_every: u64,
    /// The orders given at each tick (applied by the step from that tick).
    pub orders: BTreeMap<u64, Vec<Order>>,
    /// The career requests carried out after each tick's step.
    pub requests: BTreeMap<u64, Vec<PatrolRequest>>,
    /// [`state_hash`] after the step that reached each tick.
    pub hashes: BTreeMap<u64, u32>,
    /// [`full_hash`] at the end.
    pub final_hash: u64,
    /// The start: a patrol save's body (`[sim ...]`, `[game campaign]`, a career's
    /// `[game career]` and `[career ...]`).
    pub start: SaveDoc,
}

/// A request's name in the file.
fn request_name(r: PatrolRequest) -> &'static str {
    match r {
        PatrolRequest::NewGrid => "NewGrid",
        PatrolRequest::AbandonShip => "AbandonShip",
        PatrolRequest::EndAtPort => "EndAtPort",
        PatrolRequest::ContactReport => "ContactReport",
        PatrolRequest::StatusReport => "StatusReport",
        PatrolRequest::WeatherReport => "WeatherReport",
        PatrolRequest::NearestContact => "NearestContact",
    }
}

/// Every request ([`request_name`] reads them back).
const REQUESTS: [PatrolRequest; 7] = [
    PatrolRequest::NewGrid,
    PatrolRequest::AbandonShip,
    PatrolRequest::EndAtPort,
    PatrolRequest::ContactReport,
    PatrolRequest::StatusReport,
    PatrolRequest::WeatherReport,
    PatrolRequest::NearestContact,
];

impl Replay {
    /// The replay as file text, made with the data `profile`.
    pub fn compose(&self, profile: &SaveProfile) -> String {
        let mut doc = SaveDoc::new();
        doc.section_mut(REPLAY_SECTION)
            .set("Data", format!("{:016x}", self.data))
            .set("Start", self.start_tick.0)
            .set("End", self.end_tick.0)
            .set("HashEvery", self.hash_every)
            .set("Final", format!("{:016x}", self.final_hash));
        let p = doc.section_mut(crate::saves::PATROL_SECTION);
        self.source.write(p);
        p.set("Seed", self.seed).set("Title", &self.title);
        let orders = doc.section_mut(ORDERS_SECTION);
        for (tick, list) in &self.orders {
            let line: Vec<String> = list.iter().map(opensh_sim::order_text::write).collect();
            orders.set(&tick.to_string(), line.join(";"));
        }
        let requests = doc.section_mut(REQUESTS_SECTION);
        for (tick, list) in &self.requests {
            let line: Vec<&str> = list.iter().map(|r| request_name(*r)).collect();
            requests.set(&tick.to_string(), line.join(";"));
        }
        let hashes = doc.section_mut(HASHES_SECTION);
        let all: Vec<(u64, u32)> = self.hashes.iter().map(|(t, h)| (*t, *h)).collect();
        // A line holds a run of hashes `hash_every` apart.
        let mut i = 0;
        while i < all.len() {
            let first = all[i].0;
            let mut words = Vec::new();
            while i < all.len()
                && words.len() < HASHES_PER_LINE
                && all[i].0 == first + words.len() as u64 * self.hash_every
            {
                words.push(format!("{:08x}", all[i].1));
                i += 1;
            }
            hashes.set(&first.to_string(), words.join(" "));
        }
        for s in self.start.sections() {
            doc.push_section(s.clone());
        }
        opensh_save::compose(&SCHEMA, profile, &doc)
    }

    /// Reads replay text made with the running data `profile` (another kind, a newer or an
    /// unknown format, other data: refused).
    pub fn parse(text: &str, running: &SaveProfile) -> Result<Replay, SaveError> {
        let mut doc = opensh_save::load(text, &SCHEMA, running)?.doc;
        let r = doc
            .remove_section(REPLAY_SECTION)
            .ok_or_else(|| SaveError::Missing {
                section: REPLAY_SECTION.into(),
                key: String::new(),
            })?;
        let hex64 = |key: &str| -> Result<u64, SaveError> {
            let v = r.require(key)?;
            u64::from_str_radix(v, 16).map_err(|_| r.bad(key, v))
        };
        let p = doc
            .remove_section(crate::saves::PATROL_SECTION)
            .ok_or_else(|| SaveError::Missing {
                section: crate::saves::PATROL_SECTION.into(),
                key: String::new(),
            })?;
        let mut orders = BTreeMap::new();
        if let Some(s) = doc.remove_section(ORDERS_SECTION) {
            for (k, v) in s.entries() {
                let tick: u64 = k.parse().map_err(|_| s.bad(k, v))?;
                let list = v
                    .split(';')
                    .map(opensh_sim::order_text::read)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| SaveError::Restore(format!("[{ORDERS_SECTION}] {k}: {e}")))?;
                orders.insert(tick, list);
            }
        }
        let mut requests = BTreeMap::new();
        if let Some(s) = doc.remove_section(REQUESTS_SECTION) {
            for (k, v) in s.entries() {
                let tick: u64 = k.parse().map_err(|_| s.bad(k, v))?;
                let list = v
                    .split(';')
                    .map(|n| {
                        REQUESTS
                            .into_iter()
                            .find(|r| request_name(*r) == n.trim())
                            .ok_or_else(|| s.bad(k, v))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                requests.insert(tick, list);
            }
        }
        let hash_every: u64 = r.parse("HashEvery")?;
        if hash_every == 0 {
            return Err(r.bad("HashEvery", "0"));
        }
        let mut hashes = BTreeMap::new();
        if let Some(s) = doc.remove_section(HASHES_SECTION) {
            for (k, v) in s.entries() {
                let first: u64 = k.parse().map_err(|_| s.bad(k, v))?;
                for (j, w) in v.split_ascii_whitespace().enumerate() {
                    let h = u32::from_str_radix(w, 16).map_err(|_| s.bad(k, v))?;
                    hashes.insert(first + j as u64 * hash_every, h);
                }
            }
        }
        Ok(Replay {
            source: Source::read(&p)?,
            seed: p.parse("Seed")?,
            title: p.get("Title").unwrap_or_default().to_string(),
            data: hex64("Data")?,
            start_tick: Tick(r.parse("Start")?),
            end_tick: Tick(r.parse("End")?),
            hash_every,
            orders,
            requests,
            hashes,
            final_hash: hex64("Final")?,
            start: doc,
        })
    }

    /// Reads a replay file made with the running data `profile`.
    pub fn read(path: &Path, running: &SaveProfile) -> Result<Replay> {
        let text = opensh_save::read_text(path)?;
        Replay::parse(&text, running).with_context(|| format!("loading {}", path.display()))
    }

    /// Writes the replay atomically (creating the folder).
    pub fn write(&self, path: &Path, profile: &SaveProfile) -> Result<()> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        opensh_save::write_atomic(path, &self.compose(profile))?;
        Ok(())
    }

    /// The start as a patrol save, for [`crate::saves::rebuild`].
    fn patrol_file(&self) -> PatrolFile {
        PatrolFile {
            source: self.source.clone(),
            seed: self.seed,
            title: self.title.clone(),
            doc: self.start.clone(),
        }
    }

    /// The simulated time the replay covers, in seconds.
    pub fn seconds(&self) -> f64 {
        Tick(self.end_tick.0.saturating_sub(self.start_tick.0)).seconds()
    }
}

/// 64-bit FNV-1a over bytes fed in order.
#[derive(Debug, Clone, Copy)]
struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
    fn bytes(&mut self, b: &[u8]) {
        for &x in b {
            self.0 = (self.0 ^ u64::from(x)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    fn u64(&mut self, v: u64) {
        self.bytes(&v.to_le_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.u64(v.to_bits());
    }
}

/// The hash of the state checked every [`HASH_EVERY`] ticks: the tick, every unit's life
/// and its body (position, heading, speeds, attitude) to the bit. Cheap (no allocation); a
/// difference anywhere in the simulation soon moves some body.
pub fn state_hash(state: &SimState) -> u32 {
    let mut h = Fnv::new();
    h.u64(state.tick.0);
    h.u64(state.units.len() as u64);
    for (u, b) in state.units.iter().zip(&state.bodies) {
        h.bytes(&[u8::from(u.alive) | (u8::from(u.removed) << 1)]);
        for v in [
            b.position.x,
            b.position.y,
            b.position.z,
            b.heading,
            b.speed,
            b.vertical_speed,
            b.turn_rate,
            b.pitch,
            b.roll,
        ] {
            h.f64(v);
        }
    }
    (h.0 ^ (h.0 >> 32)) as u32
}

/// The hash of the whole state at the end of a replay: every field a patrol save holds of
/// the simulation and the campaign streaming (`crate::saves::capture`'s sections).
pub fn full_hash(state: &SimState, patrol: Option<&PatrolStreamer>) -> u64 {
    let mut doc = SaveDoc::new();
    opensh_sim::save::save(state, &mut doc);
    if let Some(p) = patrol {
        p.save_state(doc.section_mut(crate::saves::CAMPAIGN_SECTION));
    }
    opensh_save::envelope::checksum(&doc.to_text())
}

/// A fingerprint of the data: every visible file's path (lower case) and size, in path
/// order. Another data set, a mod layer or an edited file of another size changes it.
pub fn data_fingerprint(vfs: &Vfs) -> u64 {
    let mut files: Vec<(String, u64)> = vfs
        .files()
        .into_iter()
        .map(|e| (opensh_vfs::normalise(&e.path), e.size))
        .collect();
    files.sort_unstable();
    let mut h = Fnv::new();
    for (path, size) in files {
        h.bytes(path.as_bytes());
        h.bytes(&[0]);
        h.u64(size);
    }
    h.0
}

/// What a recording is made of besides the state: what the start is rebuilt from and
/// where and with which data it is written.
#[derive(Debug, Clone)]
pub struct RecordSpec {
    /// The file to write.
    pub path: PathBuf,
    /// What the start is rebuilt from.
    pub source: Source,
    /// The title (may be empty).
    pub title: String,
    /// The data profile and layers (the file's header).
    pub profile: SaveProfile,
    /// [`data_fingerprint`] of the data.
    pub data: u64,
}

impl RecordSpec {
    /// The recording of a window game: only when the settings ask for it (`[Replays]
    /// Record`, off by default), into the replays folder next to the saves of the settings
    /// file `config` (`None`: no settings folder, no recording), named by the time now.
    pub fn for_game(
        options: opensh_ui::settings::ReplayOptions,
        config: Option<&Path>,
        source: Source,
        profile: SaveProfile,
        data: u64,
    ) -> Option<RecordSpec> {
        if !options.record {
            return None;
        }
        let dir = replays_dir(config)?;
        let stamp: String = opensh_save::utc_now()
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        Some(RecordSpec {
            path: dir.join(format!("{RECORDING_PREFIX}{stamp}.{EXTENSION}")),
            source,
            title: String::new(),
            profile,
            data,
        })
    }
}

/// The folder of replays for the settings file `config`: `replays` beside the saves folder.
pub fn replays_dir(config: Option<&Path>) -> Option<PathBuf> {
    let saves = crate::saves::saves_dir(config)?;
    Some(saves.parent()?.join(REPLAYS_FOLDER))
}

/// The file of the replay the player names `name` in `dir` (the name made safe for a
/// file name, as a save's; an empty name is `Replay`).
pub fn named_path(dir: &Path, name: &str) -> PathBuf {
    let stem: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let stem = if stem.trim().is_empty() {
        "Replay".to_string()
    } else {
        stem
    };
    dir.join(format!("{stem}.{EXTENSION}"))
}

/// The unit the replay camera (the data's `Replay_camera`) shows next: of the ships and
/// boats `afloat` (in id order), the player's boat first and then the others in turn, the
/// one after `shown` (the unit the ship camera rides now; `None`: another camera), round
/// again after the last. `None` when nothing is afloat.
pub fn next_watched(
    afloat: &[opensh_sim::UnitId],
    player: Option<opensh_sim::UnitId>,
    shown: Option<opensh_sim::UnitId>,
) -> Option<opensh_sim::UnitId> {
    let order: Vec<opensh_sim::UnitId> = player
        .filter(|p| afloat.contains(p))
        .into_iter()
        .chain(afloat.iter().copied().filter(|&u| Some(u) != player))
        .collect();
    let next = shown
        .and_then(|s| order.iter().position(|&u| u == s))
        .map_or(0, |i| (i + 1) % order.len());
    order.get(next).copied()
}

/// Removes the game's own oldest recordings in `dir` beyond [`KEEP_RECORDINGS`] (files the
/// player named are never touched).
fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut own: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension().is_some_and(|x| x == EXTENSION)
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(RECORDING_PREFIX))
        })
        .collect();
    // The stamp in the name sorts by time.
    own.sort();
    let surplus = own.len().saturating_sub(KEEP_RECORDINGS);
    for p in own.into_iter().take(surplus) {
        if let Err(e) = std::fs::remove_file(&p) {
            tracing::warn!("removing the old replay {}: {e}", p.display());
        }
    }
}

/// Records a running game: started on the state about to run, told every tick's orders
/// and requests ([`Recorder::record`]) and state ([`Recorder::after_tick`]).
#[derive(Debug)]
pub struct Recorder {
    replay: Replay,
    path: PathBuf,
    profile: SaveProfile,
}

impl Recorder {
    /// Starts recording at the state's tick (the start is captured now). `None` when the
    /// game cannot be captured (a career patrol already over).
    pub fn start(
        state: &SimState,
        patrol: Option<&PatrolStreamer>,
        spec: RecordSpec,
    ) -> Option<Recorder> {
        let start = match crate::saves::capture(state, patrol, true) {
            Ok(doc) => doc,
            Err(e) => {
                tracing::warn!("no replay recorded: {e}");
                return None;
            }
        };
        Some(Recorder {
            replay: Replay {
                source: spec.source,
                seed: state.seed,
                title: spec.title,
                data: spec.data,
                start_tick: state.tick,
                end_tick: state.tick,
                hash_every: HASH_EVERY,
                orders: BTreeMap::new(),
                requests: BTreeMap::new(),
                hashes: BTreeMap::new(),
                final_hash: 0,
                start,
            },
            path: spec.path,
            profile: spec.profile,
        })
    }

    /// The orders and requests given to the step from `tick`.
    pub fn record(&mut self, tick: Tick, orders: &[Order], requests: &[PatrolRequest]) {
        if !orders.is_empty() {
            self.replay
                .orders
                .entry(tick.0)
                .or_default()
                .extend_from_slice(orders);
        }
        if !requests.is_empty() {
            self.replay
                .requests
                .entry(tick.0)
                .or_default()
                .extend_from_slice(requests);
        }
    }

    /// After a tick (and the patrol's step): the state hash when one is due.
    pub fn after_tick(&mut self, state: &SimState) {
        let t = state.tick.0;
        if t.is_multiple_of(self.replay.hash_every) {
            self.replay.hashes.insert(t, state_hash(state));
        }
        self.replay.end_tick = state.tick;
    }

    /// A copy of the recording so far, ended at `state` (the pause menu's "Save Replay";
    /// the recording goes on).
    pub fn so_far(&self, state: &SimState, patrol: Option<&PatrolStreamer>) -> Replay {
        let mut replay = self.replay.clone();
        replay.end_tick = state.tick;
        replay.final_hash = full_hash(state, patrol);
        replay
    }

    /// The recording up to `state`.
    pub fn finish(mut self, state: &SimState, patrol: Option<&PatrolStreamer>) -> Replay {
        self.replay.end_tick = state.tick;
        self.replay.final_hash = full_hash(state, patrol);
        self.replay
    }

    /// Ends the recording at `state` and writes it (a recording without a tick is not
    /// written); the game's own recordings beyond [`KEEP_RECORDINGS`] go.
    pub fn write(self, state: &SimState, patrol: Option<&PatrolStreamer>) -> Option<PathBuf> {
        if state.tick == self.replay.start_tick {
            return None;
        }
        let (path, profile) = (self.path.clone(), self.profile.clone());
        let replay = self.finish(state, patrol);
        match replay.write(&path, &profile) {
            Ok(()) => {
                tracing::info!(
                    "replay recorded: {} ({:.0} s, {} order ticks)",
                    path.display(),
                    replay.seconds(),
                    replay.orders.len()
                );
                if let Some(dir) = path.parent() {
                    prune(dir);
                }
                Some(path)
            }
            Err(e) => {
                tracing::warn!("writing the replay: {e:#}");
                None
            }
        }
    }
}

/// How a playback ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Every hash matched, the end state too.
    InStep,
    /// A state hash differed: in step up to `last_in_step` (the start or the last hash
    /// that matched), the first difference found at `at`.
    Diverged {
        /// The last tick known in step.
        last_in_step: Tick,
        /// The first tick found out of step.
        at: Tick,
    },
    /// Every periodic hash matched but the end state differs.
    EndDiffers {
        /// The last tick.
        at: Tick,
    },
}

/// What a playback tells the game (`crate::sim_thread`): shown in the message log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayNews {
    /// The playback started; `same_data`: the data's fingerprint is the recording's.
    Started {
        /// The data is the recording's.
        same_data: bool,
    },
    /// The playback is out of step (first found at this tick).
    OutOfStep(Tick),
    /// The playback reached the recording's end.
    Ended(Verdict),
}

impl ReplayNews {
    /// The line of the message log, in the language of `messages`.
    pub fn text(self, messages: &opensh_gamesound::messages::Messages) -> String {
        use crate::text_ids as tx;
        let time = |t: Tick| crate::session::format_elapsed(t.seconds());
        match self {
            ReplayNews::Started { same_data: true } => messages.text(tx::REPLAY_PLAYING).into(),
            ReplayNews::Started { same_data: false } => messages.text(tx::REPLAY_OTHER_DATA).into(),
            ReplayNews::OutOfStep(t) => messages.line(tx::REPLAY_OUT_OF_STEP, &[&time(t)]),
            ReplayNews::Ended(Verdict::InStep) => messages.text(tx::REPLAY_IN_STEP).into(),
            ReplayNews::Ended(Verdict::Diverged { at, .. }) => {
                messages.line(tx::REPLAY_ENDED_OUT_OF_STEP, &[&time(at)])
            }
            ReplayNews::Ended(Verdict::EndDiffers { .. }) => {
                messages.text(tx::REPLAY_END_DIFFERS).into()
            }
        }
    }
}

/// The news of a playback waiting for the game.
pub type NewsBox = Arc<Mutex<Vec<ReplayNews>>>;

/// Takes the waiting news.
pub fn take_news(news: &NewsBox) -> Vec<ReplayNews> {
    std::mem::take(&mut *news.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Plays a replay back: the recorded orders at their ticks, the hashes checked.
#[derive(Debug)]
pub struct Playback {
    replay: Replay,
    /// The last tick whose hash matched (or the start).
    last_in_step: Tick,
    /// The first tick found out of step.
    out_of_step: Option<Tick>,
    /// How it ended, once at the end.
    verdict: Option<Verdict>,
    /// The game's news.
    news: NewsBox,
}

impl Playback {
    /// A playback of `replay` on data whose fingerprint is `data`.
    pub fn new(replay: Replay, data: u64) -> Playback {
        let news: NewsBox = Arc::default();
        news.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(ReplayNews::Started {
                same_data: data == replay.data,
            });
        Playback {
            last_in_step: replay.start_tick,
            replay,
            out_of_step: None,
            verdict: None,
            news,
        }
    }

    /// The replay played.
    pub fn replay(&self) -> &Replay {
        &self.replay
    }

    /// Where the game takes this playback's news.
    pub fn news(&self) -> NewsBox {
        self.news.clone()
    }

    fn tell(&self, n: ReplayNews) {
        self.news
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(n);
    }

    /// The orders recorded for the step from `tick`.
    pub fn orders_at(&self, tick: Tick) -> &[Order] {
        self.replay.orders.get(&tick.0).map_or(&[], Vec::as_slice)
    }

    /// The requests recorded for the step from `tick`.
    pub fn requests_at(&self, tick: Tick) -> &[PatrolRequest] {
        self.replay.requests.get(&tick.0).map_or(&[], Vec::as_slice)
    }

    /// The recording's last tick reached: no more ticks run.
    pub fn at_end(&self, tick: Tick) -> bool {
        tick >= self.replay.end_tick
    }

    /// The verdict, once at the end.
    pub fn verdict(&self) -> Option<Verdict> {
        self.verdict
    }

    /// The first tick found out of step, if any.
    pub fn out_of_step(&self) -> Option<Tick> {
        self.out_of_step
    }

    /// After a tick (and the patrol's step): checks the hash recorded for it; at the end,
    /// the whole state. Returns the verdict when the end is reached.
    pub fn after_tick(
        &mut self,
        state: &SimState,
        patrol: Option<&PatrolStreamer>,
    ) -> Option<Verdict> {
        if let Some(&want) = self.replay.hashes.get(&state.tick.0) {
            if state_hash(state) == want {
                if self.out_of_step.is_none() {
                    self.last_in_step = state.tick;
                }
            } else if self.out_of_step.is_none() {
                self.out_of_step = Some(state.tick);
                tracing::warn!(
                    "replay out of step at tick {} (in step at {})",
                    state.tick.0,
                    self.last_in_step.0
                );
                self.tell(ReplayNews::OutOfStep(state.tick));
            }
        }
        if self.verdict.is_some() || !self.at_end(state.tick) {
            return None;
        }
        let verdict = match self.out_of_step {
            Some(at) => Verdict::Diverged {
                last_in_step: self.last_in_step,
                at,
            },
            None if full_hash(state, patrol) != self.replay.final_hash => {
                Verdict::EndDiffers { at: state.tick }
            }
            None => Verdict::InStep,
        };
        tracing::info!("replay ended: {verdict:?}");
        self.verdict = Some(verdict);
        self.tell(ReplayNews::Ended(verdict));
        Some(verdict)
    }
}

/// Rebuilds a replay's start (as a patrol save is loaded; a career's file is never
/// touched: no careers folder) with the data set's values.
pub fn rebuild_start(
    vfs: &Vfs,
    rules: &crate::profile::SetRules,
    replay: &Replay,
) -> Result<Loaded> {
    crate::saves::rebuild(vfs, rules, None, &replay.patrol_file())
        .map_err(|e| anyhow!("cannot rebuild the replay's start: {e:#}"))
}

/// Reads a replay file and rebuilds its start on the running data: the scenario to play
/// and its playback.
pub fn load(
    vfs: &Vfs,
    rules: &crate::profile::SetRules,
    path: &Path,
) -> Result<(Loaded, Playback)> {
    let profile = crate::campaign::career::save_profile(vfs, rules.profile);
    let replay = Replay::read(path, &profile)?;
    let loaded = rebuild_start(vfs, rules, &replay)?;
    let playback = Playback::new(replay, data_fingerprint(vfs));
    Ok((loaded, playback))
}

/// The game's own preparation of a rebuilt start before its first tick, as the window does
/// for a loaded save (`crate::window` `Game::new`): the sea, the date of the torpedo
/// failures, the world's sea floor, the data set's tuning. The weather and the sensors'
/// visibility stay as recorded.
pub fn prepare(
    vfs: &Vfs,
    profile: &crate::profile::GameProfile,
    loaded: &mut Loaded,
    floor: Option<&Arc<crate::land::LandData>>,
) -> Result<()> {
    let info = crate::session::MissionInfo::of(&loaded.scenario)?;
    let state = &mut loaded.scenario.state;
    state.sea.prepare();
    state.weapons.config.date = Some(info.date_yyyymmdd());
    crate::seabed::install(state, floor);
    let limits = crate::profile::CompressionLimits::load(vfs, &profile.settings);
    state.set_tuning(crate::profile::load_tuning(vfs, &profile.settings, &limits));
    Ok(())
}

/// Runs a playback on the calling thread at full speed (no window) to the recording's end,
/// or to the first tick found out of step: the verdict.
pub fn run_to_end(loaded: &mut Loaded, playback: &mut Playback) -> Verdict {
    let state = &mut loaded.scenario.state;
    let mut events = Vec::new();
    let _watch = opensh_vfs::stats::watch_thread();
    if let Some(v) = playback.after_tick(state, loaded.patrol.as_ref()) {
        return v;
    }
    loop {
        let tick = state.tick;
        events.clear();
        opensh_sim::step(state, playback.orders_at(tick), &mut events);
        if let Some(p) = loaded.patrol.as_mut() {
            p.after_tick(state, &events, playback.requests_at(tick));
        }
        if let Some(v) = playback.after_tick(state, loaded.patrol.as_ref()) {
            return v;
        }
        // Stop at the first difference: the rest is a different game.
        if let Some(at) = playback.out_of_step() {
            return Verdict::Diverged {
                last_in_step: playback.last_in_step,
                at,
            };
        }
    }
}

/// `--replay <file> --verify`: plays the replay headless at full speed and prints whether
/// it stayed in step with the recording (an error exit when it did not).
pub fn verify(args: &crate::cli::Args, path: &Path) -> Result<()> {
    let (vfs, profile) = crate::session::open_data(args)?;
    let rules = crate::profile::SetRules::of(&vfs, &profile);
    let (mut loaded, mut playback) = load(&vfs, &rules, path)?;
    let floor = if args.no_land {
        None
    } else {
        crate::land::LandData::open(&vfs)
    };
    prepare(&vfs, &profile, &mut loaded, floor.as_ref())?;
    let r = playback.replay();
    println!(
        "replay {}: {}, ticks {}..{} ({}), {} order ticks, {} hashes",
        path.display(),
        r.source.describe(),
        r.start_tick.0,
        r.end_tick.0,
        crate::session::format_elapsed(r.seconds()),
        r.orders.len(),
        r.hashes.len()
    );
    if r.data != data_fingerprint(&vfs) {
        println!("warning: the data differs from the recording's (its files' fingerprint)");
    }
    let t = std::time::Instant::now();
    let verdict = run_to_end(&mut loaded, &mut playback);
    let wall = t.elapsed();
    match verdict {
        Verdict::InStep => {
            println!(
                "match: in step to tick {} ({wall:.2?})",
                playback.replay().end_tick.0
            );
            Ok(())
        }
        Verdict::Diverged { last_in_step, at } => {
            println!(
                "divergence: first difference at tick {} (in step at tick {})",
                at.0, last_in_step.0
            );
            Err(anyhow!("the replay is out of step from tick {}", at.0))
        }
        Verdict::EndDiffers { at } => {
            println!("divergence: the end state at tick {} differs", at.0);
            Err(anyhow!("the replay's end state differs"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_sim::{Command, EngineOrder, UnitId};

    fn sample() -> Replay {
        let mut start = SaveDoc::new();
        start.section_mut("sim").set("Tick", 0).set("Seed", 7);
        let mut orders = BTreeMap::new();
        orders.insert(
            20,
            vec![
                Order {
                    unit: UnitId(0),
                    command: Command::Telegraph(EngineOrder::Full),
                },
                Order {
                    unit: UnitId(0),
                    command: Command::Course(0.1 + 0.2),
                },
            ],
        );
        let mut requests = BTreeMap::new();
        requests.insert(
            41,
            vec![PatrolRequest::WeatherReport, PatrolRequest::NewGrid],
        );
        let mut hashes = BTreeMap::new();
        // Two runs: 40 in a row, then one after a gap.
        for i in 1..=40u64 {
            hashes.insert(i * HASH_EVERY, (i * 2_654_435_761) as u32);
        }
        hashes.insert(50 * HASH_EVERY, 5);
        Replay {
            source: Source::Builtin("slice".into()),
            seed: 7,
            title: "Slice".into(),
            data: 0x0123_4567_89ab_cdef,
            start_tick: Tick(0),
            end_tick: Tick(50 * HASH_EVERY + 3),
            hash_every: HASH_EVERY,
            orders,
            requests,
            hashes,
            final_hash: u64::MAX,
            start,
        }
    }

    /// `text` with `from` replaced, its checksum marked as hand-edited.
    fn edited(text: &str, from: &str, to: &str) -> String {
        let end = text.find("[end]").unwrap();
        format!("{}[end]\nChecksum=none\n", text[..end].replace(from, to))
    }

    #[test]
    fn a_replay_file_reads_back() {
        let profile = SaveProfile::new("stock");
        let r = sample();
        let text = r.compose(&profile);
        assert_eq!(Replay::parse(&text, &profile).unwrap(), r);
    }

    #[test]
    fn other_versions_kinds_and_data_are_refused() {
        let profile = SaveProfile::new("stock");
        let text = sample().compose(&profile);
        // A newer format.
        let newer = edited(&text, "Format=1", "Format=2");
        assert!(matches!(
            Replay::parse(&newer, &profile),
            Err(SaveError::TooNew { .. })
        ));
        // An older one than this build reads.
        let older = edited(&text, "Format=1", "Format=0");
        assert!(Replay::parse(&older, &profile).is_err());
        // Another kind (a patrol save) and something else.
        let patrol = crate::saves::compose(
            &Source::Builtin("slice".into()),
            "",
            &SaveDoc::new(),
            &profile,
        );
        assert!(matches!(
            Replay::parse(&patrol, &profile),
            Err(SaveError::WrongKind { .. })
        ));
        assert!(Replay::parse("hello", &profile).is_err());
        // Other data.
        assert!(matches!(
            Replay::parse(&text, &SaveProfile::new("gwx")),
            Err(SaveError::ProfileMismatch { .. })
        ));
        // Damaged.
        let damaged = text.replace("Telegraph Full", "Telegraph Flank");
        assert!(Replay::parse(&damaged, &profile).is_err());
    }

    #[test]
    fn a_playback_gives_the_orders_at_their_ticks_and_finds_a_difference() {
        let r = sample();
        let mut p = Playback::new(r, 1);
        assert_eq!(
            take_news(&p.news()),
            [ReplayNews::Started { same_data: false }]
        );
        assert_eq!(p.orders_at(Tick(20)).len(), 2);
        assert!(p.orders_at(Tick(21)).is_empty());
        assert_eq!(p.requests_at(Tick(41)).len(), 2);
        let mut state = SimState::new(7);
        state.tick = Tick(HASH_EVERY);
        // The sample's hashes are made up: the first check is out of step.
        assert_eq!(p.after_tick(&state, None), None);
        assert_eq!(p.out_of_step(), Some(Tick(HASH_EVERY)));
        state.tick = p.replay().end_tick;
        assert_eq!(
            p.after_tick(&state, None),
            Some(Verdict::Diverged {
                last_in_step: Tick(0),
                at: Tick(HASH_EVERY)
            })
        );
        assert_eq!(
            take_news(&p.news()),
            [
                ReplayNews::OutOfStep(Tick(HASH_EVERY)),
                ReplayNews::Ended(p.verdict().unwrap())
            ]
        );
    }

    #[test]
    fn window_games_record_only_when_asked() {
        use opensh_ui::settings::ReplayOptions;
        let config = std::env::temp_dir()
            .join("opensh-replay-options")
            .join("settings.ini");
        let spec = |record| {
            RecordSpec::for_game(
                ReplayOptions { record },
                Some(&config),
                Source::Builtin("slice".into()),
                SaveProfile::new("stock"),
                1,
            )
        };
        assert!(ReplayOptions::default() == ReplayOptions { record: false });
        assert!(spec(false).is_none());
        let on = spec(true).unwrap();
        assert_eq!(on.path.parent(), replays_dir(Some(&config)).as_deref());
        assert!(on.path.extension().is_some_and(|x| x == EXTENSION));
    }

    #[test]
    fn a_recording_is_kept_so_far_under_a_safe_name() {
        let rec = Recorder {
            replay: sample(),
            path: PathBuf::from("game.replay"),
            profile: SaveProfile::new("stock"),
        };
        let mut state = SimState::new(7);
        state.tick = Tick(12_345);
        let copy = rec.so_far(&state, None);
        assert_eq!(copy.end_tick, Tick(12_345));
        assert_eq!(copy.final_hash, full_hash(&state, None));
        assert_eq!(copy.orders, rec.replay.orders, "the orders so far");
        assert_eq!(
            rec.replay.end_tick,
            sample().end_tick,
            "the recording goes on"
        );
        let dir = Path::new("replays");
        assert_eq!(
            named_path(dir, " Night / run? "),
            dir.join("Night _ run_.replay")
        );
        assert_eq!(named_path(dir, "  "), dir.join("Replay.replay"));
    }

    #[test]
    fn the_replay_camera_goes_round_the_ships_from_the_player() {
        let u = UnitId;
        let afloat = [u(1), u(3), u(5)];
        let next = |shown| next_watched(&afloat, Some(u(3)), shown);
        assert_eq!(next(None), Some(u(3)), "another camera: the player first");
        assert_eq!(next(Some(u(3))), Some(u(1)));
        assert_eq!(next(Some(u(1))), Some(u(5)));
        assert_eq!(next(Some(u(5))), Some(u(3)), "round again");
        assert_eq!(next(Some(u(9))), Some(u(3)), "a unit gone: from the start");
        // The player's boat sunk: the others only.
        assert_eq!(
            next_watched(&[u(1), u(5)], Some(u(3)), Some(u(3))),
            Some(u(1))
        );
        assert_eq!(next_watched(&[], Some(u(3)), None), None);
    }

    #[test]
    fn the_game_keeps_its_newest_recordings() {
        let dir = std::env::temp_dir().join(format!("opensh-replay-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..KEEP_RECORDINGS + 3 {
            std::fs::write(
                dir.join(format!("{RECORDING_PREFIX}{i:04}.{EXTENSION}")),
                "",
            )
            .unwrap();
        }
        std::fs::write(dir.join(format!("mine.{EXTENSION}")), "").unwrap();
        prune(&dir);
        let left = std::fs::read_dir(&dir).unwrap().count();
        assert_eq!(left, KEEP_RECORDINGS + 1);
        assert!(dir.join(format!("mine.{EXTENSION}")).exists());
        assert!(
            !dir.join(format!("{RECORDING_PREFIX}0000.{EXTENSION}"))
                .exists()
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
