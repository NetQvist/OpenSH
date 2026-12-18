//! The quays, piers, moles, breakwaters and pens of the harbours for the simulation
//! (`documentation/game/sea-floor-and-hazards.md`, "Quays and piers"): the walls of the
//! harbours' placed library pieces, as they are drawn, handed to the simulation as its
//! `collision::statics::StaticSource`.
//!
//! A harbour (a location with `OnLand=false` and a placement file) is placed as the
//! renderer places it (`opensh_app::harbour::HarbourKit`, geometry only) the first time a
//! hull comes within [`REACH`] of it, and kept. Only the pieces' meshes that reach below
//! the sea (their lowest point under sea level) can meet a hull: quays, piers, moles,
//! pens, piles; houses and cranes standing on the land or the quay cannot. Settlement
//! blocks (`OnLand=true`) stand on the terrain at or above `MinBuildingTerrainHeight` and
//! are left out.
//!
//! Each such mesh is cut by horizontal planes every [`LEVEL_STEP`] (from [`LOWEST`] to
//! [`HIGHEST`]): every triangle that is not lying flat gives a segment at each level it
//! spans, facing the way its face looks (the mesh's own normals decide which side is
//! outside). A face whose front lies inside another piece at the same level (two blocks
//! of a quay side by side, a pier joining a quay) faces no water and is dropped. The
//! pieces of one face at one level are joined, and a face's segments at consecutive levels
//! with the same ends make one wall from its lowest to its highest level (within the
//! mesh's own height).
//!
//! Deterministic: a harbour's walls depend on the data only, whenever they are built.

use std::collections::HashMap;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

use glam::{DVec2, DVec3, Mat4, Vec3};
use opensh_app::harbour::{BuildingRules, HarbourKit, TerrainGround};
use opensh_assets::AssetCache;
use opensh_core::coords::WorldPos;
use opensh_sim::SimState;
use opensh_sim::collision::statics::{StaticSource, Wall};
use opensh_vfs::Vfs;

use crate::land::LandData;

/// A harbour's walls are built once a hull comes within this distance of the location
/// (m). *Ours*: the largest placement file reaches about 7 km from its anchor (Alexandria,
/// `notes/formats/locations.md`).
pub const REACH: f64 = 10_000.0;
/// The levels at which the pieces are cut (m apart). *Ours*.
pub const LEVEL_STEP: f64 = 1.0;
/// The lowest level cut (m, sea level 0): below a boat at periscope depth's keel. *Ours*.
pub const LOWEST: f64 = -30.0;
/// The highest level cut: above the tallest boat's tower and a ship's freeboard. *Ours*.
pub const HIGHEST: f64 = 20.0;
/// A face whose normal is steeper than this (|y| of the unit normal) lies flat: a deck,
/// a roof. *Ours*.
const FLAT: f32 = 0.9;
/// How far in front of a face its front is tested against the other pieces (m). *Ours*.
const FRONT: f64 = 0.25;
/// The side of the cells a harbour's walls are sorted into for the queries (m).
const CELL: f64 = 50.0;

/// One face cut at one level (harbour frame: metres from the location's anchor).
#[derive(Debug, Clone, Copy)]
struct Cut {
    a: DVec2,
    b: DVec2,
    normal: DVec2,
    /// The level (m).
    level: i32,
    /// The mesh it belongs to.
    part: usize,
}

/// A harbour's walls in the mission frame, sorted into cells.
#[derive(Debug, Default)]
struct HarbourWalls {
    walls: Vec<Wall>,
    cells: HashMap<(i64, i64), Vec<u32>>,
}

impl HarbourWalls {
    fn new(walls: Vec<Wall>) -> Self {
        let mut cells: HashMap<(i64, i64), Vec<u32>> = HashMap::new();
        for (k, w) in walls.iter().enumerate() {
            let (lo, hi) = (w.a.min(w.b), w.a.max(w.b));
            for cx in cell(lo.x)..=cell(hi.x) {
                for cz in cell(lo.y)..=cell(hi.y) {
                    cells.entry((cx, cz)).or_default().push(k as u32);
                }
            }
        }
        Self { walls, cells }
    }

    fn near(&self, p: DVec2, radius: f64, found: &mut Vec<u32>) {
        for cx in cell(p.x - radius)..=cell(p.x + radius) {
            for cz in cell(p.y - radius)..=cell(p.y + radius) {
                if let Some(list) = self.cells.get(&(cx, cz)) {
                    found.extend(
                        list.iter()
                            .filter(|&&k| self.walls[k as usize].distance(p) <= radius),
                    );
                }
            }
        }
    }
}

fn cell(v: f64) -> i64 {
    (v / CELL).floor() as i64
}

/// What the builder keeps between harbours (on its own thread).
struct Builder {
    data: Arc<LandData>,
    origin: WorldPos,
    vfs: Option<Vfs>,
    cache: AssetCache,
    kit: HarbourKit,
    ground: TerrainGround,
}

impl Builder {
    /// The walls of harbour `index` in the mission frame.
    fn build(&mut self, index: usize) -> Vec<Wall> {
        let Some(vfs) = self.vfs.as_ref() else {
            return Vec::new();
        };
        let loc = &self.data.locations.locations[index];
        let anchor = loc.world();
        let origin = DVec3::new(anchor.0.x, 0.0, anchor.0.z);
        let rules = BuildingRules::of(&self.data.locations);
        let placed = match self.kit.build(
            vfs,
            &mut self.cache,
            &[loc],
            rules,
            origin,
            &mut self.ground,
        ) {
            Ok(h) => h,
            Err(e) => {
                tracing::warn!("quays: {e}");
                return Vec::new();
            }
        };
        // The pieces are not kept: the next harbour may be far off in time.
        self.kit.trim();
        let parts: Vec<(&opensh_assets::MeshAsset, Mat4)> = placed
            .models
            .iter()
            .flat_map(|m| m.parts.iter().map(|p| (&*p.mesh, p.transform)))
            .collect();
        let shift = self.origin.delta_to(WorldPos(origin));
        walls_of(&parts)
            .into_iter()
            .map(|w| Wall {
                a: w.a + DVec2::new(shift.x, shift.z),
                b: w.b + DVec2::new(shift.x, shift.z),
                ..w
            })
            .collect()
    }
}

/// The harbours built or asked for.
#[derive(Default)]
struct Shelf {
    /// Built harbours by location index.
    built: HashMap<usize, Arc<HarbourWalls>>,
    /// Harbours asked of the builder and not yet built.
    asked: Vec<usize>,
}

/// The quays and piers of the world's harbours, in the mission frame of `origin`.
///
/// A harbour is asked of a builder thread when a hull comes within [`PREPARE`] of it; one
/// within [`REACH`] waits for it, so the walls a hull meets never depend on how fast they
/// were built.
pub struct Quays {
    data: Arc<LandData>,
    origin: WorldPos,
    /// The harbours (location indices) and their anchors (world).
    harbours: Vec<(usize, WorldPos)>,
    shelf: Arc<(Mutex<Shelf>, Condvar)>,
    /// To the builder thread (`None`: it could not be started).
    requests: Mutex<Option<Sender<usize>>>,
}

impl std::fmt::Debug for Quays {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Quays")
            .field("origin", &self.origin)
            .field("harbours", &self.harbours.len())
            .finish_non_exhaustive()
    }
}

/// A harbour is asked of the builder once a hull comes within this distance of it (m):
/// built in the background before she reaches [`REACH`]. *Ours*.
pub const PREPARE: f64 = 2.0 * REACH;

impl Quays {
    /// The harbours of `data` around a mission whose frame starts at `origin`.
    pub fn new(data: Arc<LandData>, origin: WorldPos) -> Self {
        let harbours = data
            .locations
            .locations
            .iter()
            .enumerate()
            .filter(|(_, l)| !l.on_land && l.file.is_some())
            .map(|(i, l)| (i, l.world()))
            .collect();
        let shelf: Arc<(Mutex<Shelf>, Condvar)> = Arc::default();
        let (tx, rx) = mpsc::channel::<usize>();
        let mut builder = Builder {
            data: data.clone(),
            origin,
            vfs: None,
            cache: AssetCache::new(),
            kit: HarbourKit::geometry_only(),
            ground: TerrainGround::new(data.db.clone()),
        };
        let roots = data.roots().to_vec();
        let out = shelf.clone();
        let started = std::thread::Builder::new()
            .name("quays".into())
            .spawn(move || {
                builder.vfs = Vfs::shared(roots)
                    .inspect_err(|e| tracing::warn!("quays: opening the data roots: {e}"))
                    .ok();
                while let Ok(index) = rx.recv() {
                    let start = Instant::now();
                    let walls = builder.build(index);
                    tracing::info!(
                        "quays: {} walls for {} in {:.2?}",
                        walls.len(),
                        builder.data.locations.locations[index]
                            .name
                            .as_deref()
                            .unwrap_or("a harbour"),
                        start.elapsed()
                    );
                    let (lock, ready) = &*out;
                    let mut shelf = lock.lock().unwrap_or_else(|e| e.into_inner());
                    shelf
                        .built
                        .insert(index, Arc::new(HarbourWalls::new(walls)));
                    shelf.asked.retain(|&i| i != index);
                    ready.notify_all();
                }
            })
            .inspect_err(|e| tracing::warn!("quays: starting the builder: {e}"))
            .is_ok();
        Self {
            data,
            origin,
            harbours,
            shelf,
            requests: Mutex::new(started.then_some(tx)),
        }
    }

    /// The harbours (location indices) within `reach` of mission-frame `p`, in index
    /// order.
    fn harbours_near(&self, p: DVec2, reach: f64) -> impl Iterator<Item = usize> + '_ {
        let w = self.origin.offset(DVec3::new(p.x, 0.0, p.y));
        self.harbours
            .iter()
            .filter(move |(_, at)| {
                let d = w.delta_to(*at);
                d.x.hypot(d.z) <= reach
            })
            .map(|(i, _)| *i)
    }

    /// Asks the builder for the harbours within [`PREPARE`] of `p` not built or asked yet.
    fn ask(&self, shelf: &mut Shelf, p: DVec2) {
        for i in self.harbours_near(p, PREPARE) {
            if shelf.built.contains_key(&i) || shelf.asked.contains(&i) {
                continue;
            }
            let sent = self
                .requests
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .is_some_and(|tx| tx.send(i).is_ok());
            if sent {
                shelf.asked.push(i);
            } else {
                // No builder: no walls for it.
                shelf.built.insert(i, Arc::default());
            }
        }
    }

    /// The harbours within [`REACH`] of `p`, waiting for those being built.
    fn ready(&self, p: DVec2) -> Vec<Arc<HarbourWalls>> {
        let near: Vec<usize> = self.harbours_near(p, REACH).collect();
        let far = self.harbours_near(p, PREPARE).next().is_some();
        if near.is_empty() && !far {
            return Vec::new();
        }
        let (lock, built) = &*self.shelf;
        let mut shelf = lock.lock().unwrap_or_else(|e| e.into_inner());
        self.ask(&mut shelf, p);
        let mut out = Vec::with_capacity(near.len());
        for i in near {
            loop {
                if let Some(h) = shelf.built.get(&i) {
                    out.push(h.clone());
                    break;
                }
                shelf = built.wait(shelf).unwrap_or_else(|e| e.into_inner());
            }
        }
        out
    }

    /// Builds the harbours near mission-frame `p` now (the start of a mission), so the
    /// first ticks do not wait for them.
    pub fn prepare(&self, p: DVec2) {
        let _ = self.ready(p);
    }

    /// The world data.
    pub fn data(&self) -> &Arc<LandData> {
        &self.data
    }
}

impl StaticSource for Quays {
    fn walls_near(&self, x: f64, z: f64, radius: f64, out: &mut Vec<Wall>) {
        let p = DVec2::new(x, z);
        let mut found = Vec::new();
        for h in self.ready(p) {
            found.clear();
            h.near(p, radius, &mut found);
            found.sort_unstable();
            found.dedup();
            out.extend(found.iter().map(|&k| h.walls[k as usize]));
        }
    }
}

/// The walls of placed meshes (`(mesh, transform)`, the frame's y up from sea level): of
/// every mesh reaching below the sea, its faces cut at every level, those whose front lies
/// inside another mesh dropped, joined along each face and up the levels.
pub fn walls_of(parts: &[(&opensh_assets::MeshAsset, Mat4)]) -> Vec<Wall> {
    let mut cuts: Vec<Cut> = Vec::new();
    // Per mesh: its height span and its horizontal bound.
    let mut spans: Vec<(f64, f64, DVec2, DVec2)> = Vec::new();
    for (k, (mesh, t)) in parts.iter().enumerate() {
        let pos: Vec<Vec3> = mesh
            .positions
            .iter()
            .map(|p| t.transform_point3(*p))
            .collect();
        let (lo, hi) = pos.iter().fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(*p), hi.max(*p)),
        );
        spans.push((
            f64::from(lo.y),
            f64::from(hi.y),
            DVec2::new(f64::from(lo.x), f64::from(lo.z)),
            DVec2::new(f64::from(hi.x), f64::from(hi.z)),
        ));
        if pos.is_empty() || lo.y >= 0.0 {
            continue;
        }
        for tri in mesh.indices.chunks_exact(3) {
            let i = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
            if i.iter().any(|&i| i >= pos.len()) {
                continue;
            }
            let p = [pos[i[0]], pos[i[1]], pos[i[2]]];
            let mut n = (p[1] - p[0]).cross(p[2] - p[0]);
            if n.length_squared() < 1e-12 {
                continue;
            }
            n = n.normalize();
            // The mesh's own normals say which side is outside.
            let stored: Vec3 = i
                .iter()
                .filter_map(|&i| mesh.normals.get(i))
                .map(|v| t.transform_vector3(*v))
                .sum();
            if stored.dot(n) < 0.0 {
                n = -n;
            }
            if n.y.abs() > FLAT {
                continue;
            }
            let normal = DVec2::new(f64::from(n.x), f64::from(n.z)).normalize_or_zero();
            if normal == DVec2::ZERO {
                continue;
            }
            let ys = p.map(|v| f64::from(v.y));
            let (ylo, yhi) = (ys[0].min(ys[1]).min(ys[2]), ys[0].max(ys[1]).max(ys[2]));
            let first = (ylo.max(LOWEST) / LEVEL_STEP).ceil() as i32;
            let last = (yhi.min(HIGHEST) / LEVEL_STEP).floor() as i32;
            for level in first..=last {
                // A hair off the level, so a corner lying on it cuts once.
                let y = f64::from(level) * LEVEL_STEP + 1e-4;
                if let Some((a, b)) = cut(&p, y) {
                    cuts.push(Cut {
                        a,
                        b,
                        normal,
                        level,
                        part: k,
                    });
                }
            }
        }
    }
    let cuts = drop_hidden(cuts, &spans);
    let cuts = join_along(cuts);
    join_up(cuts, &spans)
}

/// The segment where triangle `p` crosses the plane at height `y`.
fn cut(p: &[Vec3; 3], y: f64) -> Option<(DVec2, DVec2)> {
    let mut hits = Vec::with_capacity(2);
    for (u, v) in [(p[0], p[1]), (p[1], p[2]), (p[2], p[0])] {
        let (yu, yv) = (f64::from(u.y), f64::from(v.y));
        if (yu < y) != (yv < y) {
            let s = (y - yu) / (yv - yu);
            let x = f64::from(u.x) + s * f64::from(v.x - u.x);
            let z = f64::from(u.z) + s * f64::from(v.z - u.z);
            hits.push(DVec2::new(x, z));
        }
    }
    (hits.len() == 2 && hits[0].distance(hits[1]) > 0.01).then(|| (hits[0], hits[1]))
}

/// Drops the cuts whose front lies inside another mesh at the same level (parity of the
/// crossings of a ray along +x with that mesh's cuts). Each mesh's cuts at a level are
/// sorted into bands [`BAND`] deep across the ray, so a ray tests only the cuts of its band.
fn drop_hidden(cuts: Vec<Cut>, spans: &[(f64, f64, DVec2, DVec2)]) -> Vec<Cut> {
    // The cuts by level and mesh, in bands of z (the ray runs along x).
    let mut by_level: HashMap<i32, HashMap<usize, Bands>> = HashMap::new();
    for (k, c) in cuts.iter().enumerate() {
        by_level
            .entry(c.level)
            .or_default()
            .entry(c.part)
            .or_insert_with(|| Bands::new(spans[c.part].2.y))
            .add(k, c);
    }
    let inside = |q: DVec2, bands: &Bands| {
        let mut odd = false;
        for &k in bands.at(q.y) {
            let (a, b) = (cuts[k as usize].a, cuts[k as usize].b);
            if (a.y > q.y) != (b.y > q.y) {
                let x = a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x);
                if x > q.x {
                    odd = !odd;
                }
            }
        }
        odd
    };
    let keep: Vec<bool> = cuts
        .iter()
        .map(|c| {
            let front = (c.a + c.b) / 2.0 + c.normal * FRONT;
            let Some(level) = by_level.get(&c.level) else {
                return true;
            };
            !level.iter().any(|(&part, bands)| {
                let (_, _, lo, hi) = spans[part];
                part != c.part
                    && front.cmpge(lo).all()
                    && front.cmple(hi).all()
                    && inside(front, bands)
            })
        })
        .collect();
    cuts.into_iter()
        .zip(keep)
        .filter_map(|(c, k)| k.then_some(c))
        .collect()
}

/// The depth of [`Bands`] (m).
const BAND: f64 = 2.0;

/// One mesh's cuts at one level, by bands of z from the mesh's least z: each cut is in
/// every band its z range touches.
#[derive(Default)]
struct Bands {
    z0: f64,
    bands: Vec<Vec<u32>>,
}

impl Bands {
    fn new(z0: f64) -> Self {
        Self {
            z0,
            bands: Vec::new(),
        }
    }

    fn band(&self, z: f64) -> usize {
        ((z - self.z0) / BAND).floor().max(0.0) as usize
    }

    fn add(&mut self, k: usize, c: &Cut) {
        let (lo, hi) = (self.band(c.a.y.min(c.b.y)), self.band(c.a.y.max(c.b.y)));
        if self.bands.len() <= hi {
            self.bands.resize_with(hi + 1, Vec::new);
        }
        for band in &mut self.bands[lo..=hi] {
            band.push(k as u32);
        }
    }

    /// The cuts that may cross the line z = `z`.
    fn at(&self, z: f64) -> &[u32] {
        self.bands.get(self.band(z)).map_or(&[], Vec::as_slice)
    }
}

/// Joins the cuts of one face at one level (same mesh and level, the same normal, end to
/// end along one line) into one. Each cut grows at both ends by the cuts whose end lies
/// within [`JOIN_TOL`] of its own (found through a grid of such cells, so a harbour of
/// millions of cuts joins in linear time; a pairwise search took minutes for Lorient).
fn join_along(mut cuts: Vec<Cut>) -> Vec<Cut> {
    cuts.sort_by_key(|c| (c.part, c.level));
    let mut out: Vec<Cut> = Vec::with_capacity(cuts.len());
    let mut start = 0;
    while start < cuts.len() {
        let key = (cuts[start].part, cuts[start].level);
        let mut end = start;
        while end < cuts.len() && (cuts[end].part, cuts[end].level) == key {
            end += 1;
        }
        join_group(&cuts[start..end], &mut out);
        start = end;
    }
    out
}

/// Two cut ends this close (m) meet.
const JOIN_TOL: f64 = 0.01;

/// The grid cell of a cut end for [`join_group`].
fn end_cell(p: DVec2) -> (i64, i64) {
    (
        (p.x / JOIN_TOL).floor() as i64,
        (p.y / JOIN_TOL).floor() as i64,
    )
}

/// [`join_along`] for one mesh at one level: every cut not yet taken grows by the free
/// cuts meeting its ends ([`join`]) until none does.
fn join_group(group: &[Cut], out: &mut Vec<Cut>) {
    let mut ends: HashMap<(i64, i64), Vec<u32>> = HashMap::new();
    for (k, c) in group.iter().enumerate() {
        for p in [c.a, c.b] {
            ends.entry(end_cell(p)).or_default().push(k as u32);
        }
    }
    let mut taken = vec![false; group.len()];
    // The free cuts with an end near `p` (its cell and the eight round it).
    let near = |p: DVec2, taken: &[bool], found: &mut Vec<u32>| {
        found.clear();
        let (x, y) = end_cell(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(list) = ends.get(&(x + dx, y + dy)) {
                    found.extend(list.iter().copied().filter(|&k| !taken[k as usize]));
                }
            }
        }
        found.sort_unstable();
        found.dedup();
    };
    let mut found = Vec::new();
    for k in 0..group.len() {
        if taken[k] {
            continue;
        }
        taken[k] = true;
        let mut cut = group[k];
        loop {
            let mut grown = false;
            for p in [cut.b, cut.a] {
                near(p, &taken, &mut found);
                if let Some((j, c)) = found
                    .iter()
                    .find_map(|&j| join(&cut, &group[j as usize]).map(|c| (j, c)))
                {
                    taken[j as usize] = true;
                    cut = c;
                    grown = true;
                    break;
                }
            }
            if !grown {
                break;
            }
        }
        out.push(cut);
    }
}

/// Two cuts of one face that meet end to end on one line, as one.
fn join(x: &Cut, y: &Cut) -> Option<Cut> {
    const TOL: f64 = JOIN_TOL;
    if x.normal.dot(y.normal) < 0.9999 {
        return None;
    }
    let ends = [(x.a, x.b, y.a, y.b), (x.a, x.b, y.b, y.a)];
    for (xa, xb, ya, yb) in ends {
        // x's end meets y's start, or x's start meets y's end.
        let (a, b) = if xb.distance(ya) < TOL {
            (xa, yb)
        } else if xa.distance(yb) < TOL {
            (ya, xb)
        } else {
            continue;
        };
        // On one line: the joined segment's normal is the faces'.
        let d = (b - a).normalize_or_zero();
        if d.dot(x.normal).abs() > 1e-3 {
            continue;
        }
        return Some(Cut { a, b, ..*x });
    }
    None
}

/// One wall per face of a mesh with the same ends at consecutive levels, from the lowest
/// level's half step under to the highest's half step over, within the mesh's height.
fn join_up(cuts: Vec<Cut>, spans: &[(f64, f64, DVec2, DVec2)]) -> Vec<Wall> {
    let key = |c: &Cut| {
        let r = |v: f64| (v * 100.0).round() as i64;
        let (a, b) = if (r(c.a.x), r(c.a.y)) <= (r(c.b.x), r(c.b.y)) {
            (c.a, c.b)
        } else {
            (c.b, c.a)
        };
        (
            c.part,
            r(a.x),
            r(a.y),
            r(b.x),
            r(b.y),
            (c.normal.x * 1000.0).round() as i64,
            (c.normal.y * 1000.0).round() as i64,
        )
    };
    let mut groups: HashMap<_, Vec<Cut>> = HashMap::new();
    for c in cuts {
        groups.entry(key(&c)).or_default().push(c);
    }
    let mut keys: Vec<_> = groups.keys().copied().collect();
    keys.sort_unstable();
    let mut walls = Vec::new();
    for k in keys {
        let mut list = groups.remove(&k).unwrap_or_default();
        list.sort_by_key(|c| c.level);
        let (ylo, yhi, ..) = spans[list[0].part];
        let mut i = 0;
        while i < list.len() {
            let mut j = i;
            while j + 1 < list.len() && list[j + 1].level == list[j].level + 1 {
                j += 1;
            }
            let c = list[i];
            let bottom = (f64::from(list[i].level) - 0.5) * LEVEL_STEP;
            let top = (f64::from(list[j].level) + 0.5) * LEVEL_STEP;
            walls.push(Wall {
                a: c.a,
                b: c.b,
                normal: c.normal,
                bottom: bottom.max(ylo),
                top: top.min(yhi),
            });
            i = j + 1;
        }
    }
    walls
}

/// Gives the simulation the quays and piers of the world's harbours (nothing without land
/// data), building those near the player's boat now.
pub fn install(state: &mut SimState, data: &Arc<LandData>) {
    let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
    let quays = Quays::new(data.clone(), origin);
    if let Some(p) = state.player() {
        let b = state.bodies[p.index()].position;
        quays.prepare(DVec2::new(b.x, b.z));
    }
    opensh_sim::collision::statics::set_source(state, Some(Arc::new(quays)));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pairwise join the grid replaced: the first pair that joins, again until none.
    fn join_pairwise(mut group: Vec<Cut>) -> Vec<Cut> {
        let mut joined = true;
        while joined {
            joined = false;
            'outer: for i in 0..group.len() {
                for j in (i + 1)..group.len() {
                    if let Some(c) = join(&group[i], &group[j]) {
                        group[i] = c;
                        group.swap_remove(j);
                        joined = true;
                        break 'outer;
                    }
                }
            }
        }
        group
    }

    fn sorted(mut v: Vec<Cut>) -> Vec<(i64, i64, i64, i64)> {
        let r = |x: f64| (x * 1000.0).round() as i64;
        let mut out: Vec<_> = v
            .drain(..)
            .map(|c| {
                let (a, b) = if (r(c.a.x), r(c.a.y)) <= (r(c.b.x), r(c.b.y)) {
                    (c.a, c.b)
                } else {
                    (c.b, c.a)
                };
                (r(a.x), r(a.y), r(b.x), r(b.y))
            })
            .collect();
        out.sort_unstable();
        out
    }

    /// The grid joins the same faces as the pairwise search: a face cut into pieces in a
    /// shuffled order (some reversed), a second face on the same line facing the other way,
    /// a corner, and a gap.
    #[test]
    fn grid_join_matches_the_pairwise_join() {
        let cut = |ax: f64, ay: f64, bx: f64, by: f64, n: DVec2| Cut {
            a: DVec2::new(ax, ay),
            b: DVec2::new(bx, by),
            normal: n,
            level: 0,
            part: 0,
        };
        let north = DVec2::new(0.0, -1.0);
        let south = DVec2::new(0.0, 1.0);
        let east = DVec2::new(1.0, 0.0);
        let mut cuts = Vec::new();
        // A 10-piece face along x, pieces in a scrambled order, every third reversed.
        for k in [3, 7, 0, 9, 5, 1, 8, 2, 6, 4] {
            let (x0, x1) = (f64::from(k), f64::from(k + 1));
            cuts.push(if k % 3 == 0 {
                cut(x1, 0.0, x0, 0.0, north)
            } else {
                cut(x0, 0.0, x1, 0.0, north)
            });
        }
        // The other side of the same line, in two pieces with a gap between.
        cuts.push(cut(0.0, 0.0, 2.0, 0.0, south));
        cuts.push(cut(2.5, 0.0, 4.0, 0.0, south));
        // A corner: a face going up from the line's end, facing east.
        cuts.push(cut(10.0, 0.0, 10.0, 3.0, east));
        cuts.push(cut(10.0, 3.0, 10.0, 5.0, east));
        // Ends a hair apart (within the tolerance) still meet.
        cuts.push(cut(20.0, 0.0, 21.0, 0.0, north));
        cuts.push(cut(21.004, 0.0, 22.0, 0.0, north));
        let reference = sorted(join_pairwise(cuts.clone()));
        let grid = sorted(join_along(cuts));
        assert_eq!(grid, reference);
        assert_eq!(grid.len(), 5, "{grid:?}");
    }
}
