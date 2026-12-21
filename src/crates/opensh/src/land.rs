//! The land around the player (`documentation/game/rendering.md`, "Land and harbours"): terrain
//! tiles streamed from the world data on worker threads ([`opensh_app::coast`]) and the
//! harbours and settlements near the eye, built on a worker thread per area
//! ([`opensh_app::harbour`]) and uploaded once, released when far.
//!
//! Frames: the mission frame's `(x, z)` are map metres from the mission origin
//! (`MissionInfo::origin_lat_lon`), so a mission-frame point `p` is at world
//! `origin + p`. Both are `f64` until the frame's origin is subtracted.
//!
//! Harbour areas: the map is cut into squares of [`AREA_SIZE`]; every location with a
//! placement file belongs to the square holding its position. Squares within
//! [`HARBOUR_LOAD`] of the eye are built (all their locations in one scene, so library
//! pieces shared by a harbour and its town upload once); squares beyond [`HARBOUR_KEEP`]
//! are released.
//!
//! The pieces' morphing parts (figures, flags, birds) loop their file's own morph on game
//! time ([`Land::pose_morphs`], `world::morphs`): one morph mesh per library part and area,
//! shared by its placements; an area is posed while its morphing placements lie within
//! [`MORPH_RANGE`] of the render origin.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use glam::{DVec3, Mat4};
use opensh_app::coast::{StreamFrame, TerrainStream, UploadCap, terrain_look};
use opensh_app::harbour::{BuildingRules, HarbourKit, TerrainGround};
use opensh_assets::AssetCache;
use opensh_render::import::SceneImporter;
use opensh_render::terrain::PreparedTerrainLook;
use opensh_render::{DrawInstance, Renderer, SceneUpload, UploadedScene};
use opensh_vfs::Vfs;
use opensh_world::tiles::LodSettings;
use opensh_world::{LandCover, Locations, TerrainDatabase};

use crate::session::MissionInfo;
use crate::view::ViewFrame;
use crate::world::morphs::{MORPH_RANGE, MorphRigs};

mod forests;
mod sites;

pub use forests::Forests;
pub use sites::{SiteModels, site_model};

/// Side of a harbour area (map metres): half a degree.
pub const AREA_SIZE: f64 = 60_000.0;
/// Areas nearer the eye than this are built (metres).
pub const HARBOUR_LOAD: f64 = 30_000.0;
/// Areas farther than this are released (metres).
pub const HARBOUR_KEEP: f64 = 45_000.0;
/// Terrain range: tiles farther than this from the eye are not selected (metres). The far
/// plane is nearer (`view::FAR`); the terrain pass clamps far vertices onto it, so distant
/// mountains still show on the horizon.
pub const TERRAIN_RANGE: f64 = 120_000.0;

/// A harbour area: column and row of its square.
pub type AreaKey = (i64, i64);

/// The area holding world `(x, z)`.
pub fn area_of(x: f64, z: f64) -> AreaKey {
    (
        (x / AREA_SIZE).floor() as i64,
        (z / AREA_SIZE).floor() as i64,
    )
}

/// Horizontal distance from world `(x, z)` to an area's square (0 inside).
pub fn area_distance(key: AreaKey, x: f64, z: f64) -> f64 {
    let (x0, z0) = (key.0 as f64 * AREA_SIZE, key.1 as f64 * AREA_SIZE);
    let dx = (x0 - x).max(0.0).max(x - (x0 + AREA_SIZE));
    let dz = (z0 - z).max(0.0).max(z - (z0 + AREA_SIZE));
    dx.hypot(dz)
}

/// Areas whose square comes within `radius` of world `(x, z)`.
pub fn areas_near(x: f64, z: f64, radius: f64) -> Vec<AreaKey> {
    let (a, b) = (
        area_of(x - radius, z - radius),
        area_of(x + radius, z + radius),
    );
    let mut out = Vec::new();
    for ax in a.0..=b.0 {
        for az in a.1..=b.1 {
            if area_distance((ax, az), x, z) <= radius {
                out.push((ax, az));
            }
        }
    }
    out
}

/// The world data of one data set, opened once: terrain database, land cover, harbour
/// locations by area.
#[derive(Debug)]
pub struct LandData {
    /// Terrain heights and land mask.
    pub db: Arc<TerrainDatabase>,
    /// Land-cover types (ground textures); `None` when the data has none.
    pub cover: Option<Arc<LandCover>>,
    /// Harbours and settlement blocks.
    pub locations: Arc<Locations>,
    /// Indices into `locations` of the locations with a placement file, by area.
    areas: HashMap<AreaKey, Vec<usize>>,
    /// The data roots (the harbour worker opens its own file system on them).
    roots: Vec<PathBuf>,
}

impl LandData {
    /// Opens the world data of `vfs`; `None` (logged) without a terrain database.
    pub fn open(vfs: &Vfs) -> Option<Arc<LandData>> {
        let start = Instant::now();
        let db = TerrainDatabase::open(vfs)
            .inspect_err(|e| tracing::warn!("land: no terrain database: {e}"))
            .ok()?;
        let cover = LandCover::open(vfs)
            .inspect_err(|e| tracing::warn!("land: no land cover: {e}"))
            .ok()
            .map(Arc::new);
        let locations = Locations::open(vfs)
            .inspect_err(|e| tracing::warn!("land: no harbour locations: {e}"))
            .unwrap_or_default();
        let mut areas: HashMap<AreaKey, Vec<usize>> = HashMap::new();
        for (i, l) in locations.locations.iter().enumerate() {
            if l.file.is_some() {
                let w = l.world().0;
                areas.entry(area_of(w.x, w.z)).or_default().push(i);
            }
        }
        tracing::info!(
            "land data: {} locations in {} areas, land cover {}, in {:.2?}",
            locations.locations.len(),
            areas.len(),
            if cover.is_some() { "yes" } else { "no" },
            start.elapsed()
        );
        Some(Arc::new(LandData {
            db: Arc::new(db),
            cover,
            locations: Arc::new(locations),
            areas,
            roots: vfs.roots().to_vec(),
        }))
    }

    /// The data roots the world data was opened from.
    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    /// Locations (indices) of an area.
    pub fn area_locations(&self, key: AreaKey) -> &[usize] {
        self.areas.get(&key).map_or(&[], Vec::as_slice)
    }
}

/// A request to the harbour worker.
struct Request {
    key: AreaKey,
    /// World position of the area scene's origin.
    origin: DVec3,
}

/// A built area.
struct Built {
    key: AreaKey,
    origin: DVec3,
    scene: Result<(SceneUpload, AreaCounts, AreaMorphs)>,
    time: Duration,
}

/// An area's morphing parts: per library file its rigs (one per morphing library part,
/// shared by its placements), and the world box of the placements that carry them.
#[derive(Debug, Default)]
struct AreaMorphs {
    rigs: Vec<MorphRigs>,
    /// (min, max), world metres.
    bounds: Option<(DVec3, DVec3)>,
}

impl AreaMorphs {
    /// Adds the area's models to `importer` and makes the rigs of their morphing parts;
    /// the placements carrying them give the box.
    fn of(h: &opensh_app::harbour::Harbours, importer: &mut SceneImporter) -> Self {
        let mut rigs = Vec::new();
        for m in &h.models {
            let placed = importer.add_model(m, Mat4::IDENTITY);
            if m.morphs.is_empty() {
                continue;
            }
            let r = MorphRigs::of(m, &[], Vec::new(), importer, &placed.parts);
            if !r.is_empty() {
                rigs.push(r);
            }
        }
        let bounds =
            h.placements
                .iter()
                .filter(|p| p.morphs)
                .fold(None, |b: Option<(DVec3, DVec3)>, p| {
                    Some(b.map_or((p.world, p.world), |(lo, hi)| {
                        (lo.min(p.world), hi.max(p.world))
                    }))
                });
        Self { rigs, bounds }
    }

    /// Whether a morphing placement lies within [`MORPH_RANGE`] of world point `at`.
    fn near(&self, at: DVec3) -> bool {
        self.bounds
            .is_some_and(|(lo, hi)| at.clamp(lo, hi).distance(at) <= f64::from(MORPH_RANGE))
    }
}

/// What an area holds.
#[derive(Debug, Clone, Default)]
pub struct AreaCounts {
    /// Location names (or placement files).
    pub used: Vec<String>,
    /// Pieces placed.
    pub pieces: usize,
    /// Settlement pieces dropped by the height and slope rule.
    pub dropped: usize,
    /// Instances whose library piece was not found.
    pub unresolved: usize,
}

/// The harbour builder thread: its own file system, asset cache and library kit.
struct HarbourWorker {
    requests: Option<Sender<Request>>,
    results: Receiver<Built>,
    handle: Option<JoinHandle<()>>,
}

impl HarbourWorker {
    fn spawn(data: Arc<LandData>) -> Result<Self> {
        let (tx, rx) = mpsc::channel::<Request>();
        let (out, results) = mpsc::channel();
        let handle = std::thread::Builder::new()
            .name("harbours".into())
            .spawn(move || {
                let _tag = crate::memory::scope(crate::memory::Tag::HARBOURS);
                let vfs = match Vfs::shared(data.roots.clone()) {
                    Ok(v) => v,
                    Err(e) => {
                        tracing::warn!("harbours: opening the data roots: {e}");
                        return;
                    }
                };
                let mut cache = AssetCache::new();
                let mut kit = HarbourKit::default();
                let mut ground = TerrainGround::new(data.db.clone());
                let rules = BuildingRules::of(&data.locations);
                while let Ok(req) = rx.recv() {
                    let start = Instant::now();
                    let near: Vec<_> = data
                        .area_locations(req.key)
                        .iter()
                        .filter_map(|&i| data.locations.locations.get(i))
                        .collect();
                    let scene = kit
                        .build(&vfs, &mut cache, &near, rules, req.origin, &mut ground)
                        .map(|h| {
                            let mut importer = SceneImporter::new();
                            let morphs = AreaMorphs::of(&h, &mut importer);
                            let counts = AreaCounts {
                                used: h.used,
                                pieces: h.placements.len(),
                                dropped: h.dropped,
                                unresolved: h.unresolved,
                            };
                            // The CPU side of the upload (mip chains, vertices) here on
                            // the worker; the render thread only copies, a slice a frame.
                            SceneUpload::prepare(importer.finish())
                                .map(|up| (up, counts, morphs))
                                .map_err(anyhow::Error::from)
                        })
                        .and_then(|r| r);
                    // Areas are built minutes apart: the pieces are not kept meanwhile.
                    kit.trim();
                    let built = Built {
                        key: req.key,
                        origin: req.origin,
                        scene,
                        time: start.elapsed(),
                    };
                    if out.send(built).is_err() {
                        break;
                    }
                }
            })
            .context("starting the harbour worker")?;
        Ok(Self {
            requests: Some(tx),
            results,
            handle: Some(handle),
        })
    }
}

impl Drop for HarbourWorker {
    fn drop(&mut self) {
        // Closing the channel ends the worker after its current build.
        self.requests = None;
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// A harbour area's state.
enum Slot {
    /// Requested from the worker.
    Pending,
    /// Built; its GPU resources are being created a slice per frame.
    Uploading(Box<Uploading>),
    /// Uploaded.
    Ready(Box<Area>),
    /// Nothing to draw (no locations, or the build failed).
    Empty,
}

/// A built harbour area on its way to the GPU.
struct Uploading {
    origin: DVec3,
    upload: SceneUpload,
    counts: AreaCounts,
    morphs: AreaMorphs,
    /// Build time on the worker.
    built: Duration,
    /// Render-thread time spent on the upload so far.
    spent: Duration,
    steps: u32,
}

/// Render-thread time per frame for a harbour area's upload while playing (the rest
/// follows on the next frames).
pub const HARBOUR_UPLOAD_BUDGET: Duration = Duration::from_micros(1500);

/// An uploaded harbour area.
struct Area {
    /// World position of the scene's origin.
    origin: DVec3,
    scene: UploadedScene,
    counts: AreaCounts,
    /// Its morphing parts, bound to `scene`.
    morphs: AreaMorphs,
}

/// Counters for the log and tests.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LandStats {
    /// Terrain tiles on the GPU.
    pub tiles_uploaded: usize,
    /// Terrain tiles in the last frame's draw list (before frustum culling).
    pub tiles_drawn: usize,
    /// Terrain tiles built and kept by the streamer.
    pub tiles_resident: usize,
    /// Terrain tiles still being built.
    pub tiles_pending: usize,
    /// Harbour areas uploaded.
    pub areas: usize,
    /// Harbour areas being built.
    pub areas_pending: usize,
    /// Harbour instances drawn per frame.
    pub harbour_instances: usize,
}

/// The land of a running mission: terrain stream and harbour areas. Call
/// [`Land::release`] when the mission ends.
pub struct Land {
    data: Arc<LandData>,
    /// World position of the mission frame's origin.
    origin: DVec3,
    terrain: TerrainStream,
    harbours: HashMap<AreaKey, Slot>,
    worker: HarbourWorker,
    /// Trees on the land near the eye; `None` if the worker did not start.
    forests: Option<Forests>,
    last: StreamFrame,
    /// Updates so far.
    frames: u64,
}

impl std::fmt::Debug for Land {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Land")
            .field("origin", &self.origin)
            .field("stats", &self.stats())
            .finish_non_exhaustive()
    }
}

impl Land {
    /// Starts the land of a mission: the ground textures of its date, the terrain
    /// workers and the harbour worker.
    pub fn new(
        renderer: &mut Renderer,
        vfs: &Vfs,
        data: Arc<LandData>,
        info: &MissionInfo,
    ) -> Result<Land> {
        let look = Self::look(vfs, &data, info);
        Self::with_look(renderer, data, info, look)
    }

    /// The ground textures of the mission's season, resampled and mipmapped (the CPU half
    /// of [`Self::new`]; any thread).
    pub fn look(
        vfs: &Vfs,
        data: &LandData,
        info: &MissionInfo,
    ) -> Result<Option<PreparedTerrainLook>> {
        let mmdd = u16::from(info.start.month) * 100 + u16::from(info.start.day);
        let Some(cover) = &data.cover else {
            return Ok(None);
        };
        Ok(Some(terrain_look(vfs, cover, mmdd).prepare()?))
    }

    /// [`Self::new`] with the ground textures made already ([`Self::look`]).
    pub fn with_look(
        renderer: &mut Renderer,
        data: Arc<LandData>,
        info: &MissionInfo,
        look: Result<Option<PreparedTerrainLook>>,
    ) -> Result<Land> {
        let start = Instant::now();
        let mmdd = u16::from(info.start.month) * 100 + u16::from(info.start.day);
        if let Some(look) = &look? {
            renderer.set_prepared_terrain_look(look);
        }
        let look = start.elapsed();
        let origin = crate::sky::world_origin(info);
        let lod = LodSettings {
            range: TERRAIN_RANGE,
            ..LodSettings::default()
        };
        let terrain = TerrainStream::spawn(
            data.db.clone(),
            data.cover.clone(),
            lod,
            TerrainStream::default_workers(),
        );
        let worker = HarbourWorker::spawn(data.clone())?;
        let forests = Forests::spawn(data.clone(), mmdd)
            .inspect_err(|e| tracing::warn!("land: no forests: {e:#}"))
            .ok();
        tracing::info!("land: ground textures for {mmdd:04} in {look:.2?}");
        Ok(Land {
            data,
            origin,
            terrain,
            harbours: HashMap::new(),
            worker,
            forests,
            last: StreamFrame::default(),
            frames: 0,
        })
    }

    /// The world data the land streams from.
    pub fn data(&self) -> &Arc<LandData> {
        &self.data
    }

    /// World position of a mission-frame point.
    pub fn world_of(&self, mission: DVec3) -> DVec3 {
        self.origin + mission
    }

    /// One frame seen from `frame`: streams terrain (uploads within `cap`), sets the
    /// renderer's terrain frame, asks for the harbour areas near the eye, uploads the
    /// built ones and releases the far ones.
    pub fn update(
        &mut self,
        renderer: &mut Renderer,
        frame: &ViewFrame,
        cap: UploadCap,
    ) -> Result<()> {
        let eye = self.eye(frame);
        self.frames += 1;
        self.last = self.terrain.update(renderer, eye, cap)?;
        self.terrain
            .set_frame(renderer, self.world_of(frame.origin));
        self.request_harbours(eye);
        self.receive_harbours(None);
        let budget = if cap.tiles == usize::MAX {
            Duration::MAX
        } else {
            HARBOUR_UPLOAD_BUDGET
        };
        self.step_harbour_upload(renderer, budget);
        self.release_far_harbours(renderer, eye);
        if let Some(f) = &mut self.forests {
            f.update(renderer, eye, budget, None);
        }
        Ok(())
    }

    /// Blocks until the terrain for `frame` is built and uploaded and the harbour areas
    /// near it are uploaded, or `timeout` passes (loading screen, headless stills).
    pub fn load(
        &mut self,
        renderer: &mut Renderer,
        frame: &ViewFrame,
        timeout: Duration,
    ) -> Result<()> {
        let deadline = Instant::now() + timeout;
        loop {
            self.update(renderer, frame, UploadCap::UNLIMITED)?;
            let left = deadline.saturating_duration_since(Instant::now());
            if self.ready() || left.is_zero() {
                break;
            }
            let step = left.min(Duration::from_millis(50));
            let eye = self.eye(frame);
            self.last = self
                .terrain
                .wait(renderer, eye, step, UploadCap::UNLIMITED)?;
            self.receive_harbours(Some(step));
            if let Some(f) = &mut self.forests {
                f.update(renderer, eye, Duration::MAX, Some(step));
            }
        }
        if !self.ready() {
            tracing::warn!("land: still loading after {timeout:.0?}");
        }
        Ok(())
    }

    /// True when, after at least one update, every wanted terrain tile is built and
    /// uploaded and no harbour area is being built.
    pub fn ready(&self) -> bool {
        self.frames > 0
            && self.terrain.settled()
            && self.forests.as_ref().is_none_or(Forests::ready)
            && !self
                .harbours
                .values()
                .any(|s| matches!(s, Slot::Pending | Slot::Uploading(_)))
    }

    /// The harbour instances for a frame whose origin is `frame_origin` (mission frame),
    /// appended to `out`.
    pub fn draw(&self, frame_origin: DVec3, out: &mut Vec<DrawInstance>) {
        let at = self.world_of(frame_origin);
        for slot in self.harbours.values() {
            if let Slot::Ready(a) = slot {
                let t = Mat4::from_translation((a.origin - at).as_vec3());
                out.extend(a.scene.instances.iter().map(|i| DrawInstance {
                    transform: t * i.transform,
                    ..*i
                }));
            }
        }
        if let Some(f) = &self.forests {
            f.draw(at, out);
        }
    }

    /// Poses the harbour pieces' morphing parts at game time `now` (s; their file's own
    /// loops) in the areas whose morphing placements lie within [`MORPH_RANGE`] of the
    /// render origin (`frame_origin`, mission frame). The cost is per library part of an
    /// area, not per placement. Call before [`crate::world::World::pose_morphs`], which
    /// blends every posed mesh on the GPU.
    pub fn pose_morphs(&self, renderer: &mut Renderer, frame_origin: DVec3, now: f64) {
        let at = self.world_of(frame_origin);
        for slot in self.harbours.values() {
            if let Slot::Ready(a) = slot
                && a.morphs.near(at)
            {
                for r in &a.morphs.rigs {
                    r.pose_loops(renderer, now);
                }
            }
        }
    }

    /// Counters.
    pub fn stats(&self) -> LandStats {
        let st = self.terrain.stats();
        let mut s = LandStats {
            tiles_uploaded: self.terrain.uploaded(),
            tiles_drawn: self.last.drawn,
            tiles_resident: st.resident,
            tiles_pending: st.pending,
            ..LandStats::default()
        };
        for slot in self.harbours.values() {
            match slot {
                Slot::Pending | Slot::Uploading(_) => s.areas_pending += 1,
                Slot::Ready(a) => {
                    s.areas += 1;
                    s.harbour_instances += a.scene.instances.len();
                }
                Slot::Empty => {}
            }
        }
        s
    }

    /// One line for the log: tiles, harbours and the upload totals.
    pub fn summary(&self) -> String {
        let s = self.stats();
        let st = self.terrain.stats();
        let (n, t) = self.terrain.upload_totals();
        let mut names: Vec<&str> = self
            .harbours
            .values()
            .filter_map(|slot| match slot {
                Slot::Ready(a) => Some(&a.counts),
                _ => None,
            })
            .flat_map(|c| c.used.iter().map(String::as_str))
            .collect();
        names.sort_unstable();
        format!(
            "land: {} tiles in the draw list, {} uploaded, {} resident, {} building ({:.2} ms per tile on the workers); {n} uploads in {:.0} ms; harbours: {} areas, {} instances ({})",
            s.tiles_drawn,
            s.tiles_uploaded,
            s.tiles_resident,
            s.tiles_pending,
            st.mean_build_ms,
            t.as_secs_f64() * 1e3,
            s.areas,
            s.harbour_instances,
            names.join(", ")
        )
    }

    /// Frees the land's GPU resources (tiles, harbour scenes) and hides the terrain.
    pub fn release(self, renderer: &mut Renderer) {
        self.terrain.release(renderer);
        if let Some(f) = self.forests {
            f.release(renderer);
        }
        for slot in self.harbours.into_values() {
            match slot {
                Slot::Ready(mut a) => {
                    for r in &mut a.morphs.rigs {
                        r.release(renderer);
                    }
                    renderer.release_scene(a.scene);
                }
                Slot::Uploading(u) => renderer.cancel_scene_upload(u.upload),
                Slot::Pending | Slot::Empty => {}
            }
        }
    }

    /// The camera's world position.
    fn eye(&self, frame: &ViewFrame) -> DVec3 {
        self.world_of(frame.origin) + frame.camera.position.as_dvec3()
    }

    fn request_harbours(&mut self, eye: DVec3) {
        let Some(tx) = &self.worker.requests else {
            return;
        };
        for key in areas_near(eye.x, eye.z, HARBOUR_LOAD) {
            if self.harbours.contains_key(&key) {
                continue;
            }
            if self.data.area_locations(key).is_empty() {
                self.harbours.insert(key, Slot::Empty);
                continue;
            }
            let origin = DVec3::new(
                (key.0 as f64 + 0.5) * AREA_SIZE,
                0.0,
                (key.1 as f64 + 0.5) * AREA_SIZE,
            );
            let slot = if tx.send(Request { key, origin }).is_ok() {
                Slot::Pending
            } else {
                Slot::Empty
            };
            self.harbours.insert(key, slot);
        }
    }

    /// Uploads the areas the worker finished; with `wait`, blocks up to that long for the
    /// first one.
    fn receive_harbours(&mut self, wait: Option<Duration>) {
        let mut first = wait;
        loop {
            let built = match first.take() {
                Some(t) if self.harbours.values().any(|s| matches!(s, Slot::Pending)) => {
                    match self.worker.results.recv_timeout(t) {
                        Ok(b) => b,
                        Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                            return;
                        }
                    }
                }
                _ => match self.worker.results.try_recv() {
                    Ok(b) => b,
                    Err(_) => return,
                },
            };
            // An area released while it was being built is dropped.
            if !matches!(self.harbours.get(&built.key), Some(Slot::Pending)) {
                continue;
            }
            let slot = match built.scene {
                Ok((upload, counts, morphs)) if upload.total_items() > 0 => {
                    Slot::Uploading(Box::new(Uploading {
                        origin: built.origin,
                        upload,
                        counts,
                        morphs,
                        built: built.time,
                        spent: Duration::ZERO,
                        steps: 0,
                    }))
                }
                Ok(_) => Slot::Empty,
                Err(e) => {
                    tracing::warn!("harbour area {:?}: {e:#}", built.key);
                    Slot::Empty
                }
            };
            self.harbours.insert(built.key, slot);
        }
    }

    /// Continues the upload of one built area for up to `budget`; a finished one becomes
    /// ready (drawn from the next frame).
    fn step_harbour_upload(&mut self, renderer: &mut Renderer, budget: Duration) {
        let Some((&key, Slot::Uploading(u))) = self
            .harbours
            .iter_mut()
            .find(|(_, s)| matches!(s, Slot::Uploading(_)))
        else {
            return;
        };
        let start = Instant::now();
        let step = renderer.step_scene_upload(&mut u.upload, budget);
        u.spent += start.elapsed();
        u.steps += 1;
        let slot = match step {
            Ok((None, _)) => return,
            Ok((Some(scene), _)) => {
                tracing::info!(
                    "harbour area {key:?}: {} ({} pieces, {} dropped, {} unresolved; {} instances); built in {:.0?} on the worker, uploaded in {:.1?} over {} frames",
                    u.counts.used.join(", "),
                    u.counts.pieces,
                    u.counts.dropped,
                    u.counts.unresolved,
                    scene.instances.len(),
                    u.built,
                    u.spent,
                    u.steps
                );
                let Some(Slot::Uploading(u)) = self.harbours.remove(&key) else {
                    return;
                };
                let mut morphs = u.morphs;
                for r in &mut morphs.rigs {
                    r.upload(renderer, &scene);
                }
                Slot::Ready(Box::new(Area {
                    origin: u.origin,
                    scene,
                    counts: u.counts,
                    morphs,
                }))
            }
            Err(e) => {
                tracing::warn!("harbour area {key:?}: upload: {e}");
                if let Some(Slot::Uploading(u)) = self.harbours.remove(&key) {
                    renderer.cancel_scene_upload(u.upload);
                }
                Slot::Empty
            }
        };
        self.harbours.insert(key, slot);
    }

    fn release_far_harbours(&mut self, renderer: &mut Renderer, eye: DVec3) {
        let far: Vec<AreaKey> = self
            .harbours
            .keys()
            .copied()
            .filter(|&k| area_distance(k, eye.x, eye.z) > HARBOUR_KEEP)
            .collect();
        for k in far {
            match self.harbours.remove(&k) {
                Some(Slot::Ready(mut a)) => {
                    tracing::info!("harbour area {k:?} released");
                    for r in &mut a.morphs.rigs {
                        r.release(renderer);
                    }
                    renderer.release_scene(a.scene);
                }
                Some(Slot::Uploading(u)) => {
                    tracing::info!("harbour area {k:?} released while uploading");
                    renderer.cancel_scene_upload(u.upload);
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn areas_tile_the_map() {
        assert_eq!(area_of(0.0, 0.0), (0, 0));
        assert_eq!(area_of(-1.0, AREA_SIZE + 1.0), (-1, 1));
        assert_eq!(area_distance((0, 0), 10.0, 10.0), 0.0);
        assert_eq!(area_distance((0, 0), AREA_SIZE + 30.0, 10.0), 30.0);
        assert!((area_distance((0, 0), -3.0, -4.0) - 5.0).abs() < 1e-9);
    }

    #[test]
    fn areas_near_a_point_are_those_the_circle_touches() {
        let c = 0.5 * AREA_SIZE;
        // A small circle in the middle of a square: that square only.
        assert_eq!(areas_near(c, c, 1_000.0), vec![(0, 0)]);
        // Near a corner: the four squares around it.
        let mut near = areas_near(AREA_SIZE - 10.0, AREA_SIZE - 10.0, 100.0);
        near.sort_unstable();
        assert_eq!(near, vec![(0, 0), (0, 1), (1, 0), (1, 1)]);
        // Every area within the load radius is also kept.
        for k in areas_near(c, c, HARBOUR_LOAD) {
            assert!(area_distance(k, c, c) <= HARBOUR_KEEP);
        }
    }
}
