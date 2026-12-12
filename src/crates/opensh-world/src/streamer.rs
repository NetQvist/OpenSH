//! Terrain tile streaming (`documentation/world.md`, "Terrain tiles"; ADR 0010): worker
//! threads build [`TileMesh`]es off the render thread; the owner asks once per frame what to
//! upload, free and draw.
//!
//! [`TerrainStreamer::update`] selects the tiles for the eye ([`select_tiles`]), requests the
//! missing ones (coarse levels first, so a fallback exists everywhere quickly, then fine ones
//! nearest first) and returns the finished tiles and the evicted ones. [`draw_list`] gives
//! the tiles to draw: a wanted tile when it is built, else its nearest built ancestor (never
//! both a tile and one of its ancestors), so the coast never shows holes while tiles stream
//! in. Each worker owns its own [`CellCache`]; results do not depend on the worker count.
//!
//! [`draw_list`]: TerrainStreamer::draw_list

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use glam::DVec3;

use crate::landcover::LandCover;
use crate::terrain::{CellCache, TerrainDatabase};
use crate::tiles::{DbCells, LodSettings, TileKey, TileMesh, build_tile, select_tiles};

/// Cells each worker keeps decoded (about 0.45 MB each).
const WORKER_CELLS: usize = 48;

/// What [`TerrainStreamer::update`] reports.
#[derive(Debug, Default)]
pub struct StreamEvents {
    /// Tiles built since the last update (upload them).
    pub loaded: Vec<Arc<TileMesh>>,
    /// Tiles dropped from the cache (free their GPU copies).
    pub evicted: Vec<TileKey>,
}

/// Streaming statistics.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StreamStats {
    /// Tiles wanted for the current eye.
    pub wanted: usize,
    /// Tiles built and kept.
    pub resident: usize,
    /// Requests still being built.
    pub pending: usize,
    /// Tiles in the current draw list.
    pub drawn: usize,
    /// Mean build time per tile on a worker (ms), over all tiles so far.
    pub mean_build_ms: f64,
}

struct Built {
    tile: TileMesh,
    micros: u64,
}

/// Background tile builder and cache for one data set.
#[derive(Debug)]
pub struct TerrainStreamer {
    settings: LodSettings,
    senders: Vec<Sender<TileKey>>,
    results: Receiver<BuiltMsg>,
    workers: Vec<JoinHandle<()>>,
    /// Set on drop: workers skip queued requests.
    stop: Arc<AtomicBool>,
    next_worker: usize,
    pending: HashSet<TileKey>,
    resident: HashMap<TileKey, Arc<TileMesh>>,
    /// Last update in which each resident tile was wanted (or an ancestor of a wanted one).
    used: HashMap<TileKey, u64>,
    wanted: Vec<TileKey>,
    draw: Vec<TileKey>,
    epoch: u64,
    /// Most tiles kept resident.
    capacity: usize,
    built: u64,
    build_micros: u64,
}

/// Message from a worker (newtype so the private struct stays private).
struct BuiltMsg(Built);

impl std::fmt::Debug for BuiltMsg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "BuiltMsg({:?})", self.0.tile.key)
    }
}

impl TerrainStreamer {
    /// Starts `workers` threads (at least 1) building tiles from `db` (and `cover` for the
    /// land-cover types).
    pub fn spawn(
        db: Arc<TerrainDatabase>,
        cover: Option<Arc<LandCover>>,
        settings: LodSettings,
        workers: usize,
    ) -> Self {
        let settings = settings.sanitized();
        let (result_tx, results) = mpsc::channel();
        let mut senders = Vec::new();
        let mut handles = Vec::new();
        let stop = Arc::new(AtomicBool::new(false));
        for n in 0..workers.max(1) {
            let (tx, rx) = mpsc::channel::<TileKey>();
            let (db, cover, out) = (db.clone(), cover.clone(), result_tx.clone());
            let stop = stop.clone();
            let handle = std::thread::Builder::new()
                .name(format!("terrain-{n}"))
                .spawn(move || {
                    let mut cache = CellCache::new(WORKER_CELLS);
                    while let Ok(key) = rx.recv() {
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        let t = Instant::now();
                        let mut source = DbCells {
                            db: &db,
                            cache: &mut cache,
                        };
                        let tile = build_tile(&mut source, cover.as_deref(), key, &settings);
                        let micros = t.elapsed().as_micros() as u64;
                        if out.send(BuiltMsg(Built { tile, micros })).is_err() {
                            break;
                        }
                    }
                })
                .expect("spawning a terrain worker");
            senders.push(tx);
            handles.push(handle);
        }
        TerrainStreamer {
            settings,
            senders,
            results,
            workers: handles,
            stop,
            next_worker: 0,
            pending: HashSet::new(),
            resident: HashMap::new(),
            used: HashMap::new(),
            wanted: Vec::new(),
            draw: Vec::new(),
            epoch: 0,
            capacity: 1024,
            built: 0,
            build_micros: 0,
        }
    }

    /// The level-of-detail settings in use.
    pub fn settings(&self) -> &LodSettings {
        &self.settings
    }

    /// Selects the tiles for `eye` (world metres), requests missing ones and collects
    /// finished ones without blocking.
    pub fn update(&mut self, eye: DVec3) -> StreamEvents {
        self.epoch += 1;
        let mut events = StreamEvents::default();
        self.collect(&mut events, None);
        self.wanted = select_tiles(eye, &self.settings);
        // Every ancestor of a wanted tile serves as a fallback: request the top levels
        // first, then the wanted tiles (finest and nearest first).
        let mut requests: Vec<TileKey> = Vec::new();
        let top = self.settings.levels - 1;
        let mut ancestors = HashSet::new();
        for t in &self.wanted {
            let mut a = *t;
            while a.level < top {
                a = a.parent();
                ancestors.insert(a);
            }
        }
        let mut fallback: Vec<TileKey> = ancestors
            .iter()
            .copied()
            .filter(|a| a.level >= top.saturating_sub(1))
            .collect();
        fallback.sort_by(|a, b| b.level.cmp(&a.level).then(a.cmp(b)));
        requests.extend(fallback);
        requests.extend(self.wanted.iter().copied());
        for key in requests {
            self.used.insert(key, self.epoch);
            if !self.resident.contains_key(&key) && self.pending.insert(key) {
                let n = self.next_worker % self.senders.len();
                self.next_worker += 1;
                if self.senders[n].send(key).is_err() {
                    self.pending.remove(&key);
                }
            }
        }
        for a in &ancestors {
            self.used.insert(*a, self.epoch);
        }
        self.evict(&mut events);
        self.rebuild_draw_list();
        events
    }

    /// Blocks until every wanted tile is built or `timeout` passes (headless frames,
    /// teleports). Returns what arrived.
    pub fn wait(&mut self, timeout: Duration) -> StreamEvents {
        let mut events = StreamEvents::default();
        let deadline = Instant::now() + timeout;
        while self.wanted.iter().any(|k| !self.resident.contains_key(k)) && !self.pending.is_empty()
        {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() || !self.collect(&mut events, Some(left)) {
                break;
            }
        }
        self.rebuild_draw_list();
        events
    }

    /// Receives finished tiles; with `block`, waits up to that long for the first one.
    /// Returns false if the wait timed out or the workers are gone.
    fn collect(&mut self, events: &mut StreamEvents, block: Option<Duration>) -> bool {
        let mut first = block;
        loop {
            let msg = match first.take() {
                Some(t) => match self.results.recv_timeout(t) {
                    Ok(m) => m,
                    Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                        return false;
                    }
                },
                None => match self.results.try_recv() {
                    Ok(m) => m,
                    Err(_) => return true,
                },
            };
            let BuiltMsg(Built { tile, micros }) = msg;
            self.built += 1;
            self.build_micros += micros;
            let key = tile.key;
            self.pending.remove(&key);
            let tile = Arc::new(tile);
            self.resident.insert(key, tile.clone());
            self.used.entry(key).or_insert(self.epoch);
            events.loaded.push(tile);
        }
    }

    /// Drops the least recently wanted tiles beyond the capacity.
    fn evict(&mut self, events: &mut StreamEvents) {
        if self.resident.len() <= self.capacity {
            return;
        }
        let mut old: Vec<(u64, TileKey)> = self
            .resident
            .keys()
            .map(|k| (self.used.get(k).copied().unwrap_or(0), *k))
            .filter(|(e, _)| *e < self.epoch)
            .collect();
        old.sort();
        let excess = self.resident.len() - self.capacity;
        for (_, k) in old.into_iter().take(excess) {
            self.resident.remove(&k);
            self.used.remove(&k);
            events.evicted.push(k);
        }
    }

    /// For each wanted tile: itself if built, else its nearest built ancestor; an ancestor
    /// replaces all its wanted descendants (no overlaps).
    fn rebuild_draw_list(&mut self) {
        let mut chosen: Vec<TileKey> = Vec::new();
        let mut covering: HashSet<TileKey> = HashSet::new();
        for t in &self.wanted {
            let mut a = *t;
            let found = loop {
                if self.resident.contains_key(&a) {
                    break Some(a);
                }
                if a.level + 1 >= self.settings.levels {
                    break None;
                }
                a = a.parent();
            };
            if let Some(a) = found {
                if a != *t {
                    covering.insert(a);
                }
                chosen.push(a);
            }
        }
        // A fallback ancestor hides every tile below it.
        let mut out: Vec<TileKey> = chosen
            .into_iter()
            .filter(|k| !covering.iter().any(|c| c != k && k.within(c)))
            .collect();
        out.sort();
        out.dedup();
        // Nested fallbacks: keep only the outermost.
        let snapshot = out.clone();
        out.retain(|k| !snapshot.iter().any(|o| o != k && k.within(o)));
        self.draw = out;
    }

    /// The tiles to draw this frame (see the module docs).
    pub fn draw_list(&self) -> &[TileKey] {
        &self.draw
    }

    /// A resident tile.
    pub fn tile(&self, key: &TileKey) -> Option<&Arc<TileMesh>> {
        self.resident.get(key)
    }

    /// Counters.
    pub fn stats(&self) -> StreamStats {
        StreamStats {
            wanted: self.wanted.len(),
            resident: self.resident.len(),
            pending: self.pending.len(),
            drawn: self.draw.len(),
            mean_build_ms: if self.built == 0 {
                0.0
            } else {
                self.build_micros as f64 / self.built as f64 / 1e3
            },
        }
    }
}

impl Drop for TerrainStreamer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.senders.clear(); // closes the request channels; workers finish their job and exit
        for h in self.workers.drain(..) {
            let _ = h.join();
        }
    }
}
