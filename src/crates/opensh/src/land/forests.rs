//! Forests on the land around the eye (`documentation/rendering/forests.md`): one patch of
//! `Terrain/Forests` per coastal 5 km square without buildings, of the terrain type the
//! square carries on the mission's day ([`opensh_world::forests`]), drawn as instances of
//! the kit's tree models ([`opensh_render::forest`]).
//!
//! A worker thread loads the patches and builds the tree kit's scene (uploaded on the render
//! thread a slice per frame, as a harbour area), then stamps square blocks of
//! [`FOREST_BLOCK`] near the eye. Blocks within the draw range (plus one block) are asked
//! for; those beyond it plus two blocks are dropped. Trees are CPU data only (32 bytes
//! each); the GPU holds the kit once.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use glam::{DVec3, Mat4, Quat};
use opensh_app::harbour::{Ground, TerrainGround};
use opensh_assets::{AlphaMode, AssetCache, Model, ModelBuilder, ModelNode, TextureAsset, frame};
use opensh_core::coords::WorldPos;
use opensh_formats::container::ObjectId;
use opensh_render::import::SceneImporter;
use opensh_render::{
    DrawInstance, ForestBatch, ForestSettings, ForestTree, Renderer, SceneUpload, UploadedScene,
};
use opensh_vfs::Vfs;
use opensh_world::forests::{ForestRules, ForestSet, TILE, TileSite, place_block};

use super::LandData;

/// Side of a forest block (map metres).
pub const FOREST_BLOCK: f64 = 2_000.0;

/// A forest block: column and row of its square.
type BlockKey = (i64, i64);

/// Horizontal distance from world `(x, z)` to a block's square (0 inside).
fn block_distance(key: BlockKey, x: f64, z: f64) -> f64 {
    let (x0, z0) = (key.0 as f64 * FOREST_BLOCK, key.1 as f64 * FOREST_BLOCK);
    let dx = (x0 - x).max(0.0).max(x - (x0 + FOREST_BLOCK));
    let dz = (z0 - z).max(0.0).max(z - (z0 + FOREST_BLOCK));
    dx.hypot(dz)
}

/// Samples per side of a forest square when looking for its coast: every [`COAST_STEP`]
/// over the square, both edges included (26 × 26 points; twoteam/behaviour_spec_two_team.md
/// 5.16 (A)).
const COAST_SAMPLES: usize = 26;

/// Distance between the coast samples (metres; twoteam/behaviour_spec_two_team.md 5.16 (A)).
const COAST_STEP: f64 = 200.0;

/// The world as the forest squares see it: the terrain, the land cover's types and the
/// squares that hold buildings (a harbour or settlement with a placement file).
struct Site<'a> {
    ground: TerrainGround,
    cover: &'a opensh_world::LandCover,
    built: HashSet<(i64, i64)>,
    /// Per square, whether it is coastal and unbuilt.
    squares: HashMap<(i64, i64), bool>,
    min_height: f32,
}

impl Site<'_> {
    /// True if the square is coastal: its highest sample at least `min_height` and its
    /// lowest below sea level (not a share of the square: one high and one low point do).
    fn coastal(&mut self, i: i64, j: i64) -> bool {
        let (x0, z0) = (i as f64 * TILE, j as f64 * TILE);
        let (mut high, mut low) = (f32::MIN, f32::MAX);
        for a in 0..COAST_SAMPLES {
            for b in 0..COAST_SAMPLES {
                let h = self
                    .ground
                    .height(x0 + a as f64 * COAST_STEP, z0 + b as f64 * COAST_STEP)
                    as f32;
                high = high.max(h);
                low = low.min(h);
            }
        }
        high >= self.min_height && low < 0.0
    }
}

impl TileSite for Site<'_> {
    fn forested(&mut self, i: i64, j: i64) -> bool {
        if self.built.contains(&(i, j)) {
            return false;
        }
        if let Some(known) = self.squares.get(&(i, j)) {
            return *known;
        }
        let coastal = self.coastal(i, j);
        self.squares.insert((i, j), coastal);
        coastal
    }

    fn type_at(&self, x: f64, z: f64) -> u8 {
        self.cover.type_at(WorldPos::new(x, 0.0, z).to_geo())
    }

    fn ground(&mut self, x: f64, z: f64) -> f32 {
        self.ground.height(x, z) as f32
    }
}

/// What the worker sends back.
enum Built {
    /// The tree kit's scene and, per kind, its instance ranges in the scene.
    Kit(Box<SceneUpload>, KindRanges),
    /// No forests in this data set (no patches or no kit).
    None,
    /// A stamped block.
    Block(BlockKey, Vec<ForestTree>),
}

/// Per tree model, its parts' instance ranges in the kit's scene.
type KindRanges = Vec<Vec<std::ops::Range<usize>>>;

/// The kit as the worker resolves it: per patch, per tree, its kind and rotation.
type TreeTable = Vec<Vec<Option<(u16, Quat)>>>;

/// Model-space transform of a model node (walks its parents).
fn node_world(model: &Model, mut node: usize) -> Mat4 {
    let mut m = Mat4::IDENTITY;
    loop {
        let n: &ModelNode = &model.nodes[node];
        m = n.local * m;
        match n.parent {
            Some(p) if p < node => node = p,
            _ => return m,
        }
    }
}

/// Least share of a texture's pixels its key colour covers (the kit's leaf textures: 19–76 %).
const KEY_MIN_SHARE: usize = 10;

/// The cut-out of a texture whose alpha carries nothing (the same in every pixel): the
/// pixels of its background colour (the colour at most of its corners, at least two, and
/// at least [`KEY_MIN_SHARE`] % of the picture) become transparent, the rest opaque.
/// `None` when the texture has a varying alpha or no such background.
///
/// The vegetation kit's leaf, palm and bush textures (16-bit with one alpha bit, the bit
/// clear in every pixel; one 24-bit) are drawn on a flat background colour that fills
/// their corners (`notes/formats/forests.md`, "Leaf textures"); read by their stored alpha
/// they vanish, read as opaque they are coloured cards.
fn colour_key(t: &TextureAsset) -> Option<TextureAsset> {
    let (w, n) = (t.width as usize, t.rgba.len() / 4);
    if w == 0 || n < w || n != w * t.height as usize {
        return None;
    }
    let a0 = t.rgba[3];
    if t.rgba.chunks_exact(4).any(|p| p[3] != a0) {
        return None;
    }
    let rgb = |i: usize| [t.rgba[4 * i], t.rgba[4 * i + 1], t.rgba[4 * i + 2]];
    let corners = [rgb(0), rgb(w - 1), rgb(n - w), rgb(n - 1)];
    let (key, count) = corners
        .iter()
        .map(|c| (*c, corners.iter().filter(|d| *d == c).count()))
        .max_by_key(|&(_, k)| k)?;
    if count < 2 {
        return None;
    }
    let share = t.rgba.chunks_exact(4).filter(|p| p[..3] == key).count();
    if share * 100 < n * KEY_MIN_SHARE {
        return None;
    }
    let mut rgba = t.rgba.clone();
    for p in rgba.chunks_exact_mut(4) {
        p[3] = if p[..3] == key { 0 } else { 255 };
    }
    Some(TextureAsset { rgba, ..t.clone() })
}

/// Gives the cut-out materials of `model` whose texture's alpha carries nothing the
/// texture's colour-key cut-out ([`colour_key`]).
fn key_cut_outs(model: &mut Model) {
    let mut keyed: HashMap<*const TextureAsset, Option<Arc<TextureAsset>>> = HashMap::new();
    for m in &mut model.materials {
        let (AlphaMode::Mask(_), Some(tex)) = (m.alpha, &m.base_texture) else {
            continue;
        };
        let k = keyed
            .entry(Arc::as_ptr(tex))
            .or_insert_with(|| colour_key(tex).map(Arc::new));
        if let Some(k) = k {
            m.base_texture = Some(k.clone());
        }
    }
}

/// Builds the tree models the patches use (one model per distinct target, its parts
/// relative to the target node) and the per-tree table.
fn build_kit(
    vfs: &Vfs,
    cache: &mut AssetCache,
    set: &ForestSet,
) -> Result<(SceneUpload, KindRanges, TreeTable)> {
    let index = opensh_assets::unit::library_index(vfs, cache);
    let mut targets: Vec<ObjectId> = set
        .patches
        .iter()
        .flat_map(|p| p.trees.iter().map(|t| t.target))
        .collect();
    targets.sort_unstable();
    targets.dedup();
    let mut by_file: HashMap<String, Vec<ObjectId>> = HashMap::new();
    for &t in &targets {
        match index.file_of(t) {
            Some(f) => by_file.entry(f.to_string()).or_default().push(t),
            None => tracing::warn!("forests: tree {t:?} is not in the library"),
        }
    }
    let mut files: Vec<_> = by_file.into_iter().collect();
    files.sort();
    let mut importer = SceneImporter::new();
    let mut kinds: HashMap<ObjectId, u16> = HashMap::new();
    let mut ranges = Vec::new();
    for (path, ids) in files {
        let mut b = ModelBuilder::new(vfs, cache);
        b.add_file(&path, Mat4::IDENTITY)
            .with_context(|| format!("forests: {path}"))?;
        let nodes: Vec<(ObjectId, Option<usize>)> =
            ids.iter().map(|&id| (id, b.node_from(&path, id))).collect();
        let mut model = b.finish();
        key_cut_outs(&mut model);
        for (id, node) in nodes {
            let Some(node) = node else {
                tracing::warn!("forests: tree {id:?} has no node in {path}");
                continue;
            };
            let inverse = node_world(&model, node).inverse();
            let tree = Model {
                parts: model
                    .parts
                    .iter()
                    .filter(|p| model.is_descendant(p.node, node))
                    .map(|p| opensh_assets::Part {
                        transform: inverse * p.transform,
                        node: 0,
                        ..p.clone()
                    })
                    .collect(),
                materials: model.materials.clone(),
                nodes: vec![ModelNode {
                    name: "tree".into(),
                    parent: None,
                    local: Mat4::IDENTITY,
                }],
                ..Default::default()
            };
            let Ok(kind) = u16::try_from(ranges.len()) else {
                break;
            };
            let placed = importer.add_model(&tree, Mat4::IDENTITY);
            ranges.push(placed.parts);
            kinds.insert(id, kind);
        }
    }
    let table = set
        .patches
        .iter()
        .map(|p| {
            p.trees
                .iter()
                .map(|t| {
                    let kind = *kinds.get(&t.target)?;
                    let (_, rotation, _) = frame::local_transform([0.0; 3], t.rotation)
                        .to_scale_rotation_translation();
                    Some((kind, rotation))
                })
                .collect()
        })
        .collect();
    let upload = SceneUpload::prepare(importer.finish())?;
    Ok((upload, ranges, table))
}

/// The forest builder thread.
struct Worker {
    requests: Option<Sender<BlockKey>>,
    results: Receiver<Built>,
    handle: Option<JoinHandle<()>>,
}

impl Worker {
    fn spawn(data: Arc<LandData>, mmdd: u16) -> Result<Self> {
        let (tx, rx) = mpsc::channel::<BlockKey>();
        let (out, results) = mpsc::channel();
        let handle = std::thread::Builder::new()
            .name("forests".into())
            .spawn(move || {
                let _tag = crate::memory::scope(crate::memory::Tag::LAND);
                let Some(cover) = data.cover.clone() else {
                    let _ = out.send(Built::None);
                    return;
                };
                let vfs = match Vfs::shared(data.roots.clone()) {
                    Ok(v) => v,
                    Err(e) => {
                        tracing::warn!("forests: opening the data roots: {e}");
                        let _ = out.send(Built::None);
                        return;
                    }
                };
                let start = Instant::now();
                let set = ForestSet::open(&vfs, &cover);
                let by_type = set.by_type(&cover, mmdd);
                if set.patches.is_empty() || by_type.iter().all(Option::is_none) {
                    let _ = out.send(Built::None);
                    return;
                }
                let mut cache = AssetCache::new();
                let table = match build_kit(&vfs, &mut cache, &set) {
                    Ok((upload, ranges, table)) => {
                        tracing::info!(
                            "forests: {} patches, {} tree models, kit built in {:.0?}",
                            set.patches.len(),
                            ranges.len(),
                            start.elapsed()
                        );
                        if out.send(Built::Kit(Box::new(upload), ranges)).is_err() {
                            return;
                        }
                        table
                    }
                    Err(e) => {
                        tracing::warn!("forests: {e:#}");
                        let _ = out.send(Built::None);
                        return;
                    }
                };
                drop(cache);
                let rules = ForestRules::default();
                let built = data
                    .locations
                    .locations
                    .iter()
                    .filter(|l| l.file.is_some())
                    .map(|l| {
                        let w = l.world().0;
                        ((w.x / TILE).floor() as i64, (w.z / TILE).floor() as i64)
                    })
                    .collect();
                let mut site = Site {
                    ground: TerrainGround::new(data.db.clone()),
                    cover: &cover,
                    built,
                    squares: HashMap::new(),
                    min_height: rules.min_height,
                };
                let mut placed = Vec::new();
                while let Ok(key) = rx.recv() {
                    let (x0, z0) = (key.0 as f64 * FOREST_BLOCK, key.1 as f64 * FOREST_BLOCK);
                    placed.clear();
                    place_block(
                        &set,
                        &by_type,
                        &mut site,
                        rules,
                        [x0, z0, x0 + FOREST_BLOCK, z0 + FOREST_BLOCK],
                        &mut placed,
                    );
                    let trees = placed
                        .iter()
                        .filter_map(|t| {
                            let (kind, rotation) = table
                                .get(usize::from(t.patch))?
                                .get(t.tree as usize)
                                .copied()
                                .flatten()?;
                            Some(ForestTree {
                                position: DVec3::new(t.x, f64::from(t.y), t.z),
                                rotation: Quat::from_rotation_y(t.yaw) * rotation,
                                kind,
                                rank: t.rank,
                            })
                        })
                        .collect();
                    if out.send(Built::Block(key, trees)).is_err() {
                        break;
                    }
                }
            })
            .context("starting the forest worker")?;
        Ok(Self {
            requests: Some(tx),
            results,
            handle: Some(handle),
        })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.requests = None;
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// The kit's state.
enum Kit {
    /// Being built on the worker.
    Pending,
    /// Uploading a slice per frame.
    Uploading(Box<SceneUpload>, KindRanges),
    /// On the GPU.
    Ready(Box<(UploadedScene, ForestBatch)>),
    /// No forests.
    None,
}

/// The forests of a running mission.
pub struct Forests {
    worker: Worker,
    kit: Kit,
    /// Stamped blocks (`None`: asked for).
    blocks: HashMap<BlockKey, Option<Vec<ForestTree>>>,
    /// Ready blocks within the range, nearest first (renewed by [`Self::update`]).
    order: Vec<BlockKey>,
    settings: ForestSettings,
    /// The eye of the last update (world).
    eye: DVec3,
}

impl std::fmt::Debug for Forests {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Forests")
            .field("blocks", &self.blocks.len())
            .finish_non_exhaustive()
    }
}

impl Forests {
    /// Starts the forest worker for the mission's day `mmdd`.
    pub fn spawn(data: Arc<LandData>, mmdd: u16) -> Result<Self> {
        Ok(Forests {
            worker: Worker::spawn(data, mmdd)?,
            kit: Kit::Pending,
            blocks: HashMap::new(),
            order: Vec::new(),
            settings: ForestSettings::default(),
            eye: DVec3::ZERO,
        })
    }

    /// One frame: receives the worker's results (waiting up to `wait` for one), steps the
    /// kit's upload within `budget`, asks for the blocks near `eye` and drops far ones.
    pub fn update(
        &mut self,
        renderer: &mut Renderer,
        eye: DVec3,
        budget: Duration,
        wait: Option<Duration>,
    ) {
        self.eye = eye;
        self.settings.curvature = renderer.terrain_settings().curvature;
        self.receive(wait);
        if let Kit::Uploading(upload, ranges) = &mut self.kit {
            match renderer.step_scene_upload(upload, budget) {
                Ok((None, _)) => {}
                Ok((Some(scene), _)) => {
                    let kinds = ranges
                        .iter()
                        .map(|parts| {
                            parts
                                .iter()
                                .flat_map(|r| scene.instances.get(r.clone()).unwrap_or(&[]))
                                .copied()
                                .collect()
                        })
                        .collect();
                    self.kit = Kit::Ready(Box::new((scene, ForestBatch::new(kinds))));
                }
                Err(e) => {
                    tracing::warn!("forests: kit upload: {e}");
                    if let Kit::Uploading(u, _) = std::mem::replace(&mut self.kit, Kit::None) {
                        renderer.cancel_scene_upload(*u);
                    }
                }
            }
        }
        if !self.settings.enabled || matches!(self.kit, Kit::None) {
            return;
        }
        let range = f64::from(self.settings.range);
        let (want, keep) = (range + FOREST_BLOCK, range + 2.0 * FOREST_BLOCK);
        self.blocks
            .retain(|&k, _| block_distance(k, eye.x, eye.z) <= keep);
        let lo = ((eye.x - want) / FOREST_BLOCK).floor() as i64;
        let hi = ((eye.x + want) / FOREST_BLOCK).floor() as i64;
        let (lo_z, hi_z) = (
            ((eye.z - want) / FOREST_BLOCK).floor() as i64,
            ((eye.z + want) / FOREST_BLOCK).floor() as i64,
        );
        if let Some(tx) = &self.worker.requests {
            for bx in lo..=hi {
                for bz in lo_z..=hi_z {
                    let key = (bx, bz);
                    if block_distance(key, eye.x, eye.z) <= want
                        && !self.blocks.contains_key(&key)
                        && tx.send(key).is_ok()
                    {
                        self.blocks.insert(key, None);
                    }
                }
            }
        }
        self.order.clear();
        self.order.extend(
            self.blocks
                .iter()
                .filter(|(k, b)| b.is_some() && block_distance(**k, eye.x, eye.z) < range)
                .map(|(k, _)| *k),
        );
        self.order.sort_by(|a, b| {
            block_distance(*a, eye.x, eye.z)
                .total_cmp(&block_distance(*b, eye.x, eye.z))
                .then(a.cmp(b))
        });
    }

    fn receive(&mut self, wait: Option<Duration>) {
        let mut first = wait;
        loop {
            let built = match first.take() {
                Some(t) if !self.ready() => match self.worker.results.recv_timeout(t) {
                    Ok(b) => b,
                    Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return,
                },
                _ => match self.worker.results.try_recv() {
                    Ok(b) => b,
                    Err(_) => return,
                },
            };
            match built {
                Built::Kit(upload, ranges) => self.kit = Kit::Uploading(upload, ranges),
                Built::None => self.kit = Kit::None,
                Built::Block(key, trees) => {
                    // A block dropped while it was stamped is not kept.
                    if let Some(slot @ None) = self.blocks.get_mut(&key) {
                        *slot = Some(trees);
                    }
                }
            }
        }
    }

    /// True when the kit is on the GPU (or there are no forests) and no block is pending.
    pub fn ready(&self) -> bool {
        match self.kit {
            Kit::None => true,
            Kit::Pending | Kit::Uploading(..) => false,
            Kit::Ready(_) => self.blocks.values().all(Option::is_some),
        }
    }

    /// Appends the trees drawn this frame (frame origin `at`, world) to `out`.
    pub fn draw(&self, at: DVec3, out: &mut Vec<DrawInstance>) {
        let Kit::Ready(ready) = &self.kit else {
            return;
        };
        let batch = &ready.1;
        let mut budget = self.settings.max_trees;
        for key in &self.order {
            if let Some(Some(trees)) = self.blocks.get(key) {
                batch.draw(trees, at, self.eye, &self.settings, &mut budget, out);
            }
        }
    }

    /// Trees stamped in the blocks held (for the log).
    pub fn trees(&self) -> usize {
        self.blocks.values().flatten().map(Vec::len).sum()
    }

    /// Frees the kit's GPU resources.
    pub fn release(self, renderer: &mut Renderer) {
        match self.kit {
            Kit::Ready(ready) => renderer.release_scene(ready.0),
            Kit::Uploading(u, _) => renderer.cancel_scene_upload(*u),
            Kit::Pending | Kit::None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_background_is_keyed_out() {
        // 4 x 4: background (10, 20, 30) with alpha 0 everywhere, a 2 x 2 leaf in the middle.
        let mut rgba = Vec::new();
        for i in 0..16 {
            let leaf = matches!(i, 5 | 6 | 9 | 10);
            rgba.extend_from_slice(if leaf {
                &[90, 120, 40, 0]
            } else {
                &[10, 20, 30, 0]
            });
        }
        let t = TextureAsset {
            name: "leaf.tga".into(),
            width: 4,
            height: 4,
            rgba,
        };
        let k = colour_key(&t).unwrap();
        let alpha: Vec<u8> = k.rgba.chunks(4).map(|p| p[3]).collect();
        assert_eq!(alpha.iter().filter(|&&a| a == 255).count(), 4);
        assert_eq!((alpha[0], alpha[5]), (0, 255));
        // A texture with a varying alpha keeps it.
        let mut own = t;
        own.rgba[3] = 255;
        assert!(colour_key(&own).is_none());
    }

    #[test]
    fn block_distance_is_zero_inside_and_grows_outside() {
        assert_eq!(block_distance((0, 0), 10.0, 10.0), 0.0);
        assert_eq!(block_distance((1, 0), 1_000.0, 500.0), 1_000.0);
        assert!((block_distance((-1, -1), 3.0, 4.0) - 5.0).abs() < 1e-9);
    }
}
