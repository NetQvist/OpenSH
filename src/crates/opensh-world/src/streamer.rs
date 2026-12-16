//! Terrain tile streaming (`documentation/world.md`, "Terrain tiles"; ADR 0010): worker
//! threads build [`TileMesh`]es off the render thread; the owner asks once per frame what to
//! upload, free and draw.
//!
//! [`TerrainStreamer::update`] selects the tiles for the eye ([`crate::tiles::select_tiles`]),
//! requests the missing ones (coarse levels first, so a fallback exists everywhere quickly, then fine ones
//! nearest first) and returns the finished tiles and the evicted ones. [`draw_list`] gives
//! the tiles to draw: a wanted tile when it is built, else its nearest built ancestor (never
//! both a tile and one of its ancestors), so the coast never shows holes while tiles stream
//! in. The workers share one [`CellCache`] (a decoded cell is the same whoever decodes it);
//! results do not depend on the worker count.
//!
//! [`draw_list`]: TerrainStreamer::draw_list

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use glam::DVec3;

use crate::CellId;
use crate::landcover::LandCover;
use crate::terrain::{CellCache, TerrainCell, TerrainDatabase};
use crate::tiles::{
    CellSource, LodSettings, TileKey, TileMesh, build_tile, drop_covered, select_tiles_with_margin,
};

/// Cells the workers keep decoded together (about 0.45 MB each, so about 22 MB). A tile
/// needs the few cells under it; the cache saves decoding them again for its neighbours,
/// which the other workers are building at the same time. *Our choice*
/// (`documentation/audio.md`, "Memory").
const SHARED_CELLS: usize = 48;

/// Cells from the database through the workers' shared cache. The lock is held only to look
/// up or insert; decoding runs outside it (two workers may decode the same cell at once,
/// harmlessly).
struct SharedCells<'a> {
    db: &'a TerrainDatabase,
    cache: &'a Mutex<CellCache>,
}

impl CellSource for SharedCells<'_> {
    fn cell(&mut self, id: CellId) -> Option<Arc<TerrainCell>> {
        let lock = || self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = lock().get(id) {
            return Some(c);
        }
        match self.db.load_cell(id) {
            Ok(c) => {
                let c = Arc::new(c);
                lock().insert(c.clone());
                Some(c)
            }
            Err(e) => {
                tracing::debug!("terrain cell {}: {e}", id.label());
                None
            }
        }
    }
}
/// Bytes of built tiles kept resident (their CPU copies; the GPU holds one each too).
/// Tiles not wanted now go first beyond it. *Our choice*: about 470 tiles of the default
/// 65 × 65 vertices, half again the ~300 a view wants (`documentation/game/memory.md`,
/// "Rules").
pub const RESIDENT_BYTES: usize = 48 << 20;
/// Fewest tiles kept resident whatever their size.
const MIN_RESIDENT: usize = 256;

/// CPU bytes of one built tile with `settings` (heights, coarse heights, normals,
/// attributes per vertex).
fn tile_bytes(settings: &LodSettings) -> usize {
    let side = settings.quads as usize + 1;
    side * side * (4 + 4 + 12 + 4)
}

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
    /// The eye `wanted` was selected for and how far it may move with the same selection
    /// ([`select_tiles_with_margin`]).
    selected_at: Option<(DVec3, f64)>,
    draw: Vec<TileKey>,
    /// Counts the rebuilds of `draw` ([`Self::draw_generation`]).
    draw_generation: u64,
    epoch: u64,
    /// Most tiles kept resident ([`RESIDENT_BYTES`]).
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
        let cells = Arc::new(Mutex::new(CellCache::new(SHARED_CELLS)));
        for n in 0..workers.max(1) {
            let (tx, rx) = mpsc::channel::<TileKey>();
            let (db, cover, out) = (db.clone(), cover.clone(), result_tx.clone());
            let (stop, cells) = (stop.clone(), cells.clone());
            let handle = std::thread::Builder::new()
                .name(format!("terrain-{n}"))
                .spawn(move || {
                    let _tag = opensh_memtrack::scope(opensh_memtrack::Tag::LAND);
                    while let Ok(key) = rx.recv() {
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        let t = Instant::now();
                        let mut source = SharedCells {
                            db: &db,
                            cache: &cells,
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
            selected_at: None,
            draw: Vec::new(),
            draw_generation: 0,
            epoch: 0,
            capacity: (RESIDENT_BYTES / tile_bytes(&settings)).max(MIN_RESIDENT),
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
        let mut events = StreamEvents::default();
        self.collect(&mut events, None);
        // The eye within the last selection's margin and no tile arrived: the same tiles
        // are wanted, requested and drawn (the draw list is in key order), nothing to do.
        if events.loaded.is_empty()
            && self
                .selected_at
                .is_some_and(|(at, margin)| eye.distance(at) < margin)
        {
            return events;
        }
        self.epoch += 1;
        let (wanted, margin) = select_tiles_with_margin(eye, &self.settings);
        self.wanted = wanted;
        self.selected_at = Some((eye, margin));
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
        let mut out = chosen;
        drop_covered(&mut out, &covering);
        out.sort();
        out.dedup();
        // Nested fallbacks: keep only the outermost.
        let all: HashSet<TileKey> = out.iter().copied().collect();
        drop_covered(&mut out, &all);
        if out != self.draw {
            self.draw = out;
            self.draw_generation += 1;
        }
    }

    /// A number that changes whenever [`Self::draw_list`] does.
    pub fn draw_generation(&self) -> u64 {
        self.draw_generation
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
