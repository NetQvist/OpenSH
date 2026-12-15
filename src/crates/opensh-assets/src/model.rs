//! Engine-ready models built from scene files (`notes/formats/dat/rendering.md`, "Rendering a model").
//!
//! A [`Model`] is a flat list of [`Part`]s (a mesh with a model-space transform) in the engine
//! frame (ADR 0011), plus the materials they use, the node hierarchy the parts hang in
//! ([`ModelNode`], so animation can move subtrees) and the animation clips bound to it
//! ([`crate::anim::ClipBinding`]). [`ModelBuilder`] assembles models from one or more scene
//! files: whole files, node subtrees mounted on a mount point, and units with their equipment
//! (`unit` module). Meshes, materials, parsed scenes and clips are shared between repeated
//! uses.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use glam::{Mat4, Vec2, Vec3, Vec4};
use opensh_formats::container::ObjectId;
use opensh_formats::controllers::{self, Value};
use opensh_formats::scene::{Mesh, Node, Scene, TextureRef};
use opensh_vfs::Vfs;

use crate::AssetError;
use crate::anim::{self, Clip, ClipBinding, Driver};
use crate::crew::CrewSocket;
use crate::crew::graph::StateGraph;
use crate::frame;
use crate::lru::ByteLru;
use crate::texanim::TextureAnimation;
use crate::textures::{TextureAsset, TextureLibrary, TextureRequest};
use crate::unit::LibraryIndex;

/// Alpha handling of a material.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AlphaMode {
    /// Alpha ignored.
    Opaque,
    /// Alpha tested against the cutoff (cut-out foliage, nets, propeller discs).
    Mask(f32),
    /// Alpha blended (glass, light glows). Model loaders that know a material is
    /// transparent set it (interiors, `interior` module); plain models never do, because
    /// the blend modes of the texture flags are not worked out (`notes/formats/dat/README.md`).
    Blend,
}

/// A material in engine terms.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialAsset {
    /// Name from the scene file (may be empty).
    pub name: String,
    /// Linear base colour factor (white when textured; the diffuse colour otherwise).
    pub base_color: Vec4,
    /// Base colour texture (sRGB).
    pub base_texture: Option<Arc<TextureAsset>>,
    /// Baked light map, multiplied onto the base colour, sampled with [`MeshAsset::uv1`].
    pub light_map: Option<Arc<TextureAsset>>,
    /// Alpha mode.
    pub alpha: AlphaMode,
    /// Clamp UVs instead of repeating.
    pub clamp: bool,
    /// Stored opacity 0..1 (transparency is not rendered yet).
    pub opacity: f32,
    /// Self-lit colour (linear, multiplied by the base colour): lamp glass and light glows
    /// of interiors; black for everything else.
    pub emissive: Vec3,
    /// The texture flags as stored (`notes/formats/dat/README.md`, material offset 20; 0 without a texture).
    pub texture_flags: u32,
    /// Flip-book over a sheet of tiles (`AnimatedTexture` on the node drawing it); `None`
    /// for the still materials (all but a few).
    pub animation: Option<TextureAnimation>,
    /// The under-water light pattern (`Caustics` on the node drawing it).
    pub caustics: Option<crate::caustics::Caustics>,
    /// Offset of the base texture's UVs (texture widths): the changed state of a
    /// `TextureChanger` (cracked gauge glass; `crate::statetex`); zero otherwise.
    pub uv_offset: Vec2,
    /// The emissive colour is the material's own (an indicator bulb's `SelfColor`), not
    /// tinted by the room's light.
    pub emissive_untinted: bool,
    /// The light map is a picture of lit windows shown when the daylight is low
    /// (`CityLights`; `crate::statetex`), not a light map multiplied onto the base colour.
    pub city_lights: Option<crate::statetex::CityLights>,
}

impl MaterialAsset {
    /// Neutral grey material for faces whose material slot is missing.
    pub fn fallback() -> Self {
        MaterialAsset {
            name: "fallback".into(),
            base_color: Vec4::new(0.5, 0.5, 0.5, 1.0),
            base_texture: None,
            light_map: None,
            alpha: AlphaMode::Opaque,
            clamp: false,
            opacity: 1.0,
            emissive: Vec3::ZERO,
            texture_flags: 0,
            animation: None,
            caustics: None,
            uv_offset: Vec2::ZERO,
            emissive_untinted: false,
            city_lights: None,
        }
    }
}

/// A range of [`MeshAsset::indices`] drawn with one material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Submesh {
    /// Index into [`Model::materials`].
    pub material: usize,
    /// First index.
    pub first_index: u32,
    /// Number of indices (multiple of 3).
    pub index_count: u32,
}

/// Indexed triangle mesh in its part's local engine frame. Front faces are counter-clockwise.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MeshAsset {
    /// Positions (metres).
    pub positions: Vec<Vec3>,
    /// Unit normals.
    pub normals: Vec<Vec3>,
    /// Base UVs, (0,0) = top-left of the texture.
    pub uv0: Vec<Vec2>,
    /// Second UV set (light maps), if the mesh has one for its materials.
    pub uv1: Option<Vec<Vec2>>,
    /// Triangle list.
    pub indices: Vec<u32>,
    /// Material ranges of `indices`.
    pub submeshes: Vec<Submesh>,
    /// Local bounding box (min, max).
    pub bounds: (Vec3, Vec3),
}

/// A node of the model's hierarchy (every node visited while building, drawn or not).
#[derive(Debug, Clone, PartialEq)]
pub struct ModelNode {
    /// Node name as stored (animated nodes carry `<…>`, see [`anim::binding_key`]).
    pub name: String,
    /// Parent node; always an earlier index. `None` for roots.
    pub parent: Option<usize>,
    /// Transform relative to the parent (engine frame); for roots, model space.
    pub local: Mat4,
}

/// A mesh placed in the model.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// Node name (diagnostics, picking).
    pub name: String,
    /// The node it hangs on (index into [`Model::nodes`]).
    pub node: usize,
    /// Model-space transform at rest (engine frame).
    pub transform: Mat4,
    /// The mesh (shared between repeated parts).
    pub mesh: Arc<MeshAsset>,
}

/// A named attachment point (`cfg#…`, `DMY…`, `@…`, …) with its model-space transform.
#[derive(Debug, Clone, PartialEq)]
pub struct MountPoint {
    /// Node name.
    pub name: String,
    /// Index into [`Model::nodes`].
    pub node: usize,
    /// Model-space transform.
    pub transform: Mat4,
}

/// A funnel of a ship: the node an `obj_Funnel` controller of the unit's `.sim` targets and
/// where its smoke comes out (`notes/formats/sim/objects.md`, `obj_Funnel`).
#[derive(Debug, Clone, PartialEq)]
pub struct Funnel {
    /// The funnel node (index into [`Model::nodes`]); follow it when a pose moves it.
    pub node: usize,
    /// Smoke outlet at rest, model space (engine frame): the top centre of the funnel's
    /// geometry, or the node's origin for a mesh-less funnel node (our choice).
    pub outlet: Vec3,
    /// Name of the smoke effect the `smoke` link points to (a root node of a
    /// `data/Library/*.dat` particle file, e.g. `#funnel_smoke`), if it resolves.
    pub smoke: Option<String>,
    /// The controller's `shaft` value (0/1; meaning Unknown).
    pub shaft: i32,
}

/// A gun mount's movable nodes and limits: the `obj_Turret` part of the `wpn_Cannon`
/// controller on a mounted gun (`notes/formats/sim/objects.md`, `obj_Turret`; `notes/formats/dat/README.md`, "Gun
/// mounts").
#[derive(Debug, Clone, PartialEq)]
pub struct Turret {
    /// The gun's library node name (`88mm_UDeck_Gun_High`), as the `.eqp` links it.
    pub name: String,
    /// The mounted gun's root node.
    pub root: usize,
    /// The node that trains (`obj_Turret.Train`; the root when the data names none,
    /// Likely): turns about its own up axis, its subtree with it.
    pub train: usize,
    /// The node that elevates (`obj_Turret.Barrel`), if found: turns about its own
    /// across (x) axis.
    pub barrel: Option<usize>,
    /// Training limits (degrees relative to the bow, clockwise; `Traverse.min`/`max`).
    pub traverse: (f32, f32),
    /// Training speed (degrees per second).
    pub traverse_speed: f32,
    /// Elevation limits (degrees above the horizontal; `Elevation.min`/`max`).
    pub elevation: (f32, f32),
    /// Elevating speed (degrees per second).
    pub elevation_speed: f32,
    /// The muzzles at rest, model space (engine frame), one per `Fire.Muzzles` entry (at
    /// least one): through the `Fire.barrel` node (else the elevating node), at the far end
    /// of the elevating geometry along the elevating node's forward (−z) axis (a flash hider
    /// may hang beside the barrel node), moved across by the entry's
    /// `position` (metres in the barrel node's frame; our reading); without geometry (an
    /// aircraft's gun dummy) at the node's origin.
    pub muzzles: Vec<Vec3>,
    /// The node the muzzles go through (`Fire.barrel`, else the elevating node).
    pub fire: usize,
    /// The `Fire.Muzzles` offsets (engine frame, metres in `fire`'s frame).
    pub muzzle_offsets: Vec<Vec3>,
}

/// A part that extends and retracts along its up axis: the `obj_Extensible` controller on
/// a tower's periscope, aerial or radar mast node, or the one an `obj_Snorkel` embeds
/// (`notes/formats/sim/objects.md`, `obj_Extensible`; `notes/formats/dat/unit-assembly.md`, "Periscope masts").
#[derive(Debug, Clone, PartialEq)]
pub struct Extensible {
    /// The node that moves, its subtree with it (index into [`Model::nodes`]).
    pub node: usize,
    /// The controller's `type` (0 attack periscope, 1 observation periscope, 3 aerial or
    /// radar mast, 5 snorkel: our reading, `notes/formats/sim/README.md`).
    pub kind: i32,
    /// Full travel (m, `max_height`); 0: does not extend.
    pub max_height: f32,
    /// Time for the full travel (s, `ext_time`).
    pub ext_time: f32,
    /// From an `obj_Snorkel` controller.
    pub snorkel: bool,
}

/// A clickable object of a model: a `Focusable3DObj` controller of the same-stem `.cam`
/// of a file in the model (`notes/formats/cam.md`), e.g. the UZO on a conning tower
/// (`Command` `UZO camera`).
#[derive(Debug, Clone, PartialEq)]
pub struct Focusable {
    /// The node clicked (index into [`Model::nodes`]); its subtree's geometry is the target.
    pub node: usize,
    /// The data's command name (`Command`; may be empty).
    pub command: String,
    /// The tooltip's string id in the menu text (`Tooltip`).
    pub tooltip: i32,
    /// The command's argument (`Param`; a tube switch's tube, 0 to 5).
    pub param: i32,
    /// The camera indices where it is active (`CamerasList`; empty: no restriction known).
    pub cameras: Vec<i32>,
}

/// An engine-ready model.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Model {
    /// Drawable parts.
    pub parts: Vec<Part>,
    /// Materials referenced by [`Submesh::material`].
    pub materials: Vec<MaterialAsset>,
    /// Mesh-less nodes (mount points, effect and sound anchors).
    pub mount_points: Vec<MountPoint>,
    /// Node hierarchy; parents precede children.
    pub nodes: Vec<ModelNode>,
    /// Animation clips bound to the nodes.
    pub animations: Vec<ClipBinding>,
    /// Funnels with their smoke outlets (units with a `.sim`; empty otherwise).
    pub funnels: Vec<Funnel>,
    /// Gun mounts that train and elevate (units with gun equipment; empty otherwise).
    pub turrets: Vec<Turret>,
    /// Crew sockets (`DMY_Soclu…` nodes with their station graph or driver clip;
    /// [`crate::crew`]).
    pub crew_sockets: Vec<CrewSocket>,
    /// Nodes with a state graph (`StateMachineCtl.GraphName`) and the graph's name, in
    /// node order: the crew sockets' and the moving fittings' (radio aerial, flag, deck
    /// crew, hatches; [`crate::fittings`]).
    pub graphs: Vec<(usize, String)>,
    /// Parts that extend: periscopes, masts, snorkel (`obj_Extensible`).
    pub extensibles: Vec<Extensible>,
    /// Clickable objects (units: from the `.cam` files of the unit and its equipment).
    pub focusables: Vec<Focusable>,
    /// Parts whose mesh morphs (`MeshAnimation` nodes; [`crate::morph`]).
    pub morphs: Vec<crate::morph::PartMorph>,
    /// Every `ExtAnimCtl` of the model: the clip it names and its value range, bound or
    /// not (the gun crews' clips live in the crew library: `crate::tower_crew`).
    pub ext_drivers: Vec<(String, Driver)>,
}

impl Model {
    /// The funnels and their smoke outlets (see [`Funnel`]).
    pub fn funnels(&self) -> &[Funnel] {
        &self.funnels
    }

    /// Model-space bounding box at rest of the parts hanging on `node` or below it.
    pub fn subtree_bounds(&self, node: usize) -> Option<(Vec3, Vec3)> {
        bounds_of(
            self.parts
                .iter()
                .filter(|p| self.is_descendant(p.node, node)),
        )
    }

    /// True if node `node` is `ancestor` or below it.
    pub fn is_descendant(&self, node: usize, ancestor: usize) -> bool {
        let mut at = Some(node);
        while let Some(i) = at {
            if i == ancestor {
                return true;
            }
            at = self.nodes.get(i).and_then(|n| n.parent).filter(|&p| p < i);
        }
        false
    }

    /// Model-space bounding box of all parts, if any.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        bounds_of(self.parts.iter())
    }

    /// Total triangle count.
    pub fn triangle_count(&self) -> usize {
        self.parts.iter().map(|p| p.mesh.indices.len() / 3).sum()
    }
}

/// Model-space bounding box of `parts` at rest, if any.
pub(crate) fn bounds_of<'p>(parts: impl Iterator<Item = &'p Part>) -> Option<(Vec3, Vec3)> {
    let mut acc: Option<(Vec3, Vec3)> = None;
    for p in parts {
        let (lo, hi) = p.mesh.bounds;
        for i in 0..8 {
            let c = Vec3::new(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            );
            let w = p.transform.transform_point3(c);
            acc = Some(match acc {
                Some((a, b)) => (a.min(w), b.max(w)),
                None => (w, w),
            });
        }
    }
    acc
}

/// Shared, reusable state for building many models: decoded textures, parsed scene files and
/// the library index. Keep one per data set and pass it to every build.
#[derive(Debug)]
pub struct AssetCache {
    /// Texture resolution and decoded images.
    pub textures: TextureLibrary,
    /// Parsed scene files, capped by their parsed size ([`SCENE_CACHE_BYTES`],
    /// `Scene::heap_bytes`).
    scenes: ByteLru<String, Arc<Scene>>,
    clips: HashMap<String, Arc<[Arc<Clip>]>>,
    /// Lower-case clip name → clip, over every `.anm` file (built on first use).
    anm_index: Option<Arc<HashMap<String, Arc<Clip>>>>,
    /// Lower-case graph name → state graph, over the library's graph files (built on first
    /// use).
    graph_index: Option<Arc<HashMap<String, Arc<StateGraph>>>>,
    pub(crate) library: Option<Arc<LibraryIndex>>,
    /// Decoded vertex morphs by source ([`crate::morph::MorphData`]; a mesh mounted by
    /// several models decodes once), capped by bytes ([`MORPH_CACHE_BYTES`]).
    morphs: ByteLru<String, Arc<crate::morph::MorphData>>,
}

/// Indexes derived from a data set's files, one per data set (the roots, keyed as
/// `textures::data_key`) for the process: built once by the first cache that needs one and
/// shared by every cache after (each cache built its own before: the world's, the model
/// loader's, every worker's, the rooms', the crews', the simulation's catalog, each
/// reading and parsing the same files again).
pub(crate) type SharedIndexes<T> = Mutex<Option<HashMap<String, Arc<OnceLock<Arc<T>>>>>>;

/// The cell of `vfs`'s data set in `indexes` (filled by the first `get_or_init`).
pub(crate) fn shared_cell<T>(indexes: &SharedIndexes<T>, vfs: &Vfs) -> Arc<OnceLock<Arc<T>>> {
    indexes
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .entry(crate::textures::data_key(vfs))
        .or_default()
        .clone()
}

/// Cap of the decoded vertex morphs kept in an [`AssetCache`] (bytes).
pub const MORPH_CACHE_BYTES: usize = 64 << 20;

impl Default for AssetCache {
    fn default() -> Self {
        Self {
            textures: TextureLibrary::default(),
            scenes: ByteLru::new(SCENE_CACHE_BYTES),
            clips: HashMap::new(),
            anm_index: None,
            graph_index: None,
            library: None,
            morphs: ByteLru::new(MORPH_CACHE_BYTES),
        }
    }
}

impl AssetCache {
    /// An empty cache with the default caps ([`SCENE_CACHE_BYTES`],
    /// [`crate::textures::TEXTURE_CACHE_BYTES`]).
    pub fn new() -> Self {
        Self::default()
    }

    /// A new cache sharing this one's indexes (the library index as built so far, the clip
    /// index, the embedded-texture index) but none of its parsed files or decoded
    /// textures: one per worker thread building models side by side, so the workers do not
    /// each scan the library ([`crate::unit::warm_library`] first).
    pub fn fork(&self) -> Self {
        Self {
            textures: self.textures.fork(),
            anm_index: self.anm_index.clone(),
            graph_index: self.graph_index.clone(),
            library: self.library.clone(),
            ..Self::default()
        }
    }

    /// Sets the caps: parsed scene files (by parsed size) and decoded textures (bytes).
    pub fn set_capacity(&mut self, scene_file_bytes: usize, texture_bytes: usize) {
        self.scenes.set_capacity(scene_file_bytes);
        self.textures.set_capacity(texture_bytes);
    }

    /// Parsed bytes of the scenes held now (`Scene::heap_bytes`).
    pub fn scene_file_bytes(&self) -> usize {
        self.scenes.bytes()
    }

    /// Whether the morph frames under `key` are cached ([`Self::morph_data`]).
    pub fn has_morph(&self, key: &str) -> bool {
        self.morphs.contains(&key.to_string())
    }

    /// The decoded morph frames under `key` (a source: file and record), decoding them with
    /// `decode` the first time (and again once evicted); `None` when they do not decode.
    pub fn morph_data(
        &mut self,
        key: String,
        decode: impl FnOnce() -> Option<crate::morph::MorphData>,
    ) -> Option<Arc<crate::morph::MorphData>> {
        if let Some(d) = self.morphs.get(&key) {
            return Some(d);
        }
        let d = Arc::new(decode()?);
        self.morphs.insert(key, d.clone(), d.bytes());
        Some(d)
    }

    /// Parses (once) and returns the scene file at `path`.
    pub fn scene(&mut self, vfs: &Vfs, path: &str) -> Result<Arc<Scene>, AssetError> {
        let key = opensh_vfs::normalise(path);
        if let Some(s) = self.scenes.get(&key) {
            return Ok(s);
        }
        // A file another reader of the load parsed (a unit's model, which the
        // simulation's readers parse at the scenario's read).
        if let Some(scene) = crate::shared::live_scene(vfs, path) {
            self.scenes.insert(key, scene.clone(), scene.heap_bytes());
            return Ok(scene);
        }
        // A file too large for this cache is shared between the caches (the workers',
        // the rooms', the crews') instead of being parsed again by each.
        let large = vfs
            .entry(path)
            .is_some_and(|e| e.size as usize > self.scenes.capacity() / LARGE_SCENE_SHARE);
        if large {
            let scene = crate::shared::scene(vfs, path)?;
            self.scenes.insert(key, scene.clone(), scene.heap_bytes());
            return Ok(scene);
        }
        let scene = Arc::new(parse_scene(vfs, path)?);
        let bytes = scene.heap_bytes();
        self.scenes.insert(key, scene.clone(), bytes);
        Ok(scene)
    }

    /// The scene file at `path` for a reader that looks at it once (the library index's
    /// scan of every library file): as [`Self::scene`], but a file too large for this
    /// cache is parsed for the caller alone, not shared: a load's hold
    /// ([`crate::shared::hold`]) kept every large library file the scan parsed, and most
    /// are never needed again.
    pub fn scene_once(&mut self, vfs: &Vfs, path: &str) -> Result<Arc<Scene>, AssetError> {
        let large = vfs
            .entry(path)
            .is_some_and(|e| e.size as usize > self.scenes.capacity() / LARGE_SCENE_SHARE);
        if large && !self.scenes.contains(&opensh_vfs::normalise(path)) {
            return Ok(Arc::new(parse_scene(vfs, path)?));
        }
        self.scene(vfs, path)
    }

    /// The animation clips of the `.anm`/`.dat` file at `path` (decoded once).
    pub fn clips(&mut self, vfs: &Vfs, path: &str) -> Result<Arc<[Arc<Clip>]>, AssetError> {
        let key = opensh_vfs::normalise(path);
        if let Some(c) = self.clips.get(&key) {
            return Ok(c.clone());
        }
        let scene = self.scene(vfs, path)?;
        let clips: Arc<[Arc<Clip>]> = anim::clips_from_scene(&scene, path)
            .into_iter()
            .map(Arc::new)
            .collect();
        self.clips.insert(key, clips.clone());
        Ok(clips)
    }

    /// The clip named `name` (case-insensitive) in any `.anm` file; the first file in path
    /// order wins. Files that fail to parse are skipped.
    pub fn anm_clip(&mut self, vfs: &Vfs, name: &str) -> Option<Arc<Clip>> {
        if self.anm_index.is_none() {
            static CLIPS: SharedIndexes<HashMap<String, Arc<Clip>>> = Mutex::new(None);
            let cell = shared_cell(&CLIPS, vfs);
            self.anm_index = Some(cell.get_or_init(|| self.build_anm_index(vfs)).clone());
        }
        self.anm_index.as_ref()?.get(&name.to_lowercase()).cloned()
    }

    /// The clip index over every `.anm` file ([`Self::anm_clip`]).
    fn build_anm_index(&mut self, vfs: &Vfs) -> Arc<HashMap<String, Arc<Clip>>> {
        {
            let _tag = opensh_memtrack::scope(opensh_memtrack::Tag::ANIM);
            let mut index = HashMap::new();
            let paths: Vec<String> = vfs
                .files_with_extension("anm")
                .into_iter()
                .map(|e| e.path.clone())
                .collect();
            for path in paths {
                match self.clips(vfs, &path) {
                    Ok(clips) => {
                        for c in clips.iter() {
                            index
                                .entry(c.name.to_lowercase())
                                .or_insert_with(|| c.clone());
                        }
                    }
                    Err(e) => tracing::debug!("{path}: {e}"),
                }
            }
            Arc::new(index)
        }
    }

    /// The state graph `name` (case-insensitive; `StateMachineClass` bodies of the small
    /// `data/Library` `.dat`/`.sim` files), if the set has it.
    pub fn state_graph(&mut self, vfs: &Vfs, name: &str) -> Option<Arc<StateGraph>> {
        if self.graph_index.is_none() {
            static GRAPHS: SharedIndexes<HashMap<String, Arc<StateGraph>>> = Mutex::new(None);
            let cell = shared_cell(&GRAPHS, vfs);
            self.graph_index = Some(cell.get_or_init(|| self.build_graph_index(vfs)).clone());
        }
        self.graph_index
            .as_ref()?
            .get(&name.to_ascii_lowercase())
            .cloned()
    }

    /// The state graph index over the small library files ([`Self::state_graph`]).
    fn build_graph_index(&mut self, vfs: &Vfs) -> Arc<HashMap<String, Arc<StateGraph>>> {
        {
            let mut index = HashMap::new();
            let paths: Vec<String> = vfs
                .files_in("data/Library")
                .into_iter()
                .filter(|e| {
                    e.size <= GRAPH_FILE_MAX_BYTES
                        && matches!(e.extension().as_str(), "dat" | "sim")
                })
                .map(|e| e.path.clone())
                .collect();
            // The library's scan, if a load has made one, tells the files without graphs.
            let scan = crate::library_scan::LibraryScan::live(vfs);
            for path in paths {
                if scan
                    .as_ref()
                    .is_some_and(|s| !s.may_hold(&path, &[crate::library_scan::Mark::StateMachine]))
                {
                    continue;
                }
                let Ok(bytes) = vfs.read(&path) else { continue };
                let class = controllers::STATE_MACHINE_CLASS.as_bytes();
                if !bytes.windows(class.len()).any(|w| w == class) {
                    continue;
                }
                let Ok(scene) = self.scene(vfs, &path) else {
                    continue;
                };
                for c in &scene.controllers {
                    if c.class != controllers::STATE_MACHINE_CLASS {
                        continue;
                    }
                    if let Ok(controllers::ControllerBody::StateMachine(body)) =
                        controllers::decode(c)
                        && let Some(g) = StateGraph::decode(&body)
                    {
                        index
                            .entry(g.name.to_ascii_lowercase())
                            .or_insert_with(|| Arc::new(g));
                    }
                }
            }
            Arc::new(index)
        }
    }

    /// Number of parsed scene files held.
    pub fn scene_count(&self) -> usize {
        self.scenes.len()
    }
}

/// Reads and parses the scene file at `path`.
pub(crate) fn parse_scene(vfs: &Vfs, path: &str) -> Result<Scene, AssetError> {
    let _tag = opensh_memtrack::scope(opensh_memtrack::Tag::SCENES);
    let data = vfs.read(path)?;
    Scene::parse(&data).map_err(|source| AssetError::Format {
        path: path.to_string(),
        source,
    })
}

/// A scene file over this share of a cache's scene cap (by file size; parsed it is about
/// twice that) is shared between caches ([`crate::shared`]): such a file soon falls out of
/// the cache, and every cache parsed it again (the materials sequence, 62 MB, 5–15 times a
/// mission load). *Our choice.*
const LARGE_SCENE_SHARE: usize = 4;

/// State graphs are small files; bigger library files are not scanned for them.
const GRAPH_FILE_MAX_BYTES: u64 = 256 << 10;

/// A `StateMachineCtl`'s `GraphName` (trimmed, non-empty).
fn graph_name(c: &opensh_formats::scene::Controller) -> Option<String> {
    let body = controllers::decode(c).ok()?;
    let s = body.tree()?.get("GraphName")?.as_str()?.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Default cap of the parsed scene files an [`AssetCache`] keeps, counted by parsed size
/// (`Scene::heap_bytes`; a file with embedded textures holds them twice over its file
/// size while parsed). *Our choice*: enough for the equipment and library files that many
/// models share; a model's own file is parsed again when it is needed after it fell out.
pub const SCENE_CACHE_BYTES: usize = 24 << 20;

/// Cap of each part (parsed scenes, decoded textures) of a cache that builds a few models
/// once (the boat's rooms, its deck crew; [`AssetCache::set_capacity`]): what a model holds
/// while it is built stays shared through the process-wide live map
/// (`crate::textures`), so the cache itself only needs room for what is reused between
/// files. *Our choice.*
pub const FEW_MODELS_CACHE_BYTES: usize = 8 << 20;

/// Node-name prefixes of meshes that are never drawn as solid geometry (`notes/formats/dat/unit-assembly.md`,
/// "Assembling a unit"): shadow volumes and reflection proxies. Some carry the visible flag.
const HIDDEN_PREFIXES: [&str; 3] = ["shd_", "reflect_", "pick_"];

/// Controller classes whose target node is an effect, not solid geometry (`notes/formats/dat/README.md`).
const EFFECT_CLASSES: [&str; 2] = ["ParticleGenerator", "SearchLightEffect"];

/// A clip to bind when the model is finished.
#[derive(Debug, Clone, PartialEq)]
struct PendingClip {
    /// File whose clips are searched first (then the `.anm` files).
    path: String,
    /// Clip name.
    name: String,
    /// Subtree roots to bind in.
    roots: Vec<usize>,
    driver: Option<Driver>,
}

/// Builds a [`Model`] from scene files.
#[derive(Debug)]
pub struct ModelBuilder<'a> {
    vfs: &'a Vfs,
    cache: &'a mut AssetCache,
    materials: HashMap<(String, ObjectId), usize>,
    meshes: HashMap<(String, ObjectId), Arc<MeshAsset>>,
    /// Morph bases of the `MeshAnimation` nodes' meshes, keyed like `meshes`.
    morph_bases: HashMap<(String, ObjectId), Arc<crate::morph::MorphBase>>,
    model: Model,
    /// Model-space rest transform per node (parallel to `model.nodes`).
    worlds: Vec<Mat4>,
    pending: Vec<PendingClip>,
    /// (normalised file, node id) → model node, for resolving controller links. A node added
    /// more than once (a library object on several mounts) maps to its last copy.
    sources: HashMap<(String, ObjectId), usize>,
    /// Paint scheme for `cfg#TXR_…` materials (1-based).
    texture_variant: u32,
    /// Resolve no textures ([`crate::UnitOptions::geometry_only`]).
    geometry_only: bool,
    /// The tower emblem's picture (virtual path) for the emblem slots ([`is_emblem_slot`]);
    /// `None`: their faces are not drawn.
    emblem: Option<String>,
    /// An emblem slot was met without an emblem: its faces are left out.
    bare_emblem_slot: bool,
    /// Take no bump maps (`_B` files) as light maps ([`Self::place_node`]).
    no_bump_light_maps: bool,
    /// The first file added (the unit's own model) and its textured materials by stored
    /// diffuse grey and name: texture-less library materials take the host's texture
    /// (`notes/formats/dat/unit-assembly.md`, "Material slots of mounted equipment").
    host: Option<String>,
    host_slots: Vec<HostSlot>,
    /// Light-mapped material → its variant for meshes without light-map UVs.
    unmapped: HashMap<usize, usize>,
    /// (material, animation) → the material's animated variant.
    animated: Vec<(usize, TextureAnimation, usize)>,
    /// (material, caustics) → the material's variant with the under-water light.
    caustic: Vec<(usize, crate::caustics::Caustics, usize)>,
    /// (material, city lights) → the material's variant with lit windows.
    city: Vec<(usize, crate::statetex::CityLights, usize)>,
}

/// A textured material of the host model, for texture-less equipment materials.
#[derive(Debug, Clone)]
struct HostSlot {
    name: String,
    diffuse: [u8; 3],
    material: usize,
}

impl<'a> ModelBuilder<'a> {
    /// A builder reading through `vfs`, sharing `cache` with other builds.
    pub fn new(vfs: &'a Vfs, cache: &'a mut AssetCache) -> Self {
        ModelBuilder {
            vfs,
            cache,
            materials: HashMap::new(),
            meshes: HashMap::new(),
            morph_bases: HashMap::new(),
            model: Model::default(),
            worlds: Vec::new(),
            pending: Vec::new(),
            sources: HashMap::new(),
            texture_variant: 1,
            geometry_only: false,
            emblem: None,
            bare_emblem_slot: false,
            no_bump_light_maps: false,
            host: None,
            host_slots: Vec::new(),
            unmapped: HashMap::new(),
            animated: Vec::new(),
            caustic: Vec::new(),
            city: Vec::new(),
        }
    }

    /// Paint scheme `n` (1-based) for `cfg#TXR_…` materials (default 1).
    pub fn set_texture_variant(&mut self, n: u32) {
        self.texture_variant = n.max(1);
    }

    /// Builds geometry only: no textures are resolved.
    pub fn set_geometry_only(&mut self, on: bool) {
        self.geometry_only = on;
    }

    /// The tower emblem (`UnitOptions::emblem`): its picture on the emblem slots' faces.
    pub fn set_emblem(&mut self, picture: Option<String>) {
        self.emblem = picture;
    }

    /// The material of an emblem slot: the emblem's picture (cut out by its alpha, the
    /// quad's UVs spanning it), or, without one, a material whose faces are left out.
    fn emblem_material(&mut self, name: &str, m: &opensh_formats::scene::Material) -> usize {
        let picture = self
            .emblem
            .clone()
            .filter(|_| !self.geometry_only)
            .and_then(|path| {
                let (dir, file) = path.rsplit_once('/').unwrap_or(("", path.as_str()));
                // Resolved as a file beside a model in the emblem's folder.
                let host = format!("{dir}/emblem.dat");
                self.cache.textures.resolve(self.vfs, file, &host, None)
            });
        let asset = MaterialAsset {
            name: name.to_string(),
            base_color: Vec4::ONE,
            alpha: AlphaMode::Mask(0.5),
            clamp: true,
            texture_flags: m.texture_flags,
            base_texture: picture,
            ..MaterialAsset::fallback()
        };
        self.bare_emblem_slot |= asset.base_texture.is_none();
        self.model.materials.push(asset);
        self.model.materials.len() - 1
    }

    /// The VFS used.
    pub fn vfs(&self) -> &'a Vfs {
        self.vfs
    }

    /// Parses (once, via the cache) and returns the scene file at `path`.
    pub fn scene(&mut self, path: &str) -> Result<Arc<Scene>, AssetError> {
        self.cache.scene(self.vfs, path)
    }

    /// The scene file at `path` for one look ([`AssetCache::scene_once`]).
    pub fn scene_once(&mut self, path: &str) -> Result<Arc<Scene>, AssetError> {
        self.cache.scene_once(self.vfs, path)
    }

    /// The shared cache.
    pub fn cache(&mut self) -> &mut AssetCache {
        self.cache
    }

    /// Reads and decodes the textures the materials of the scene file at `path` name (base
    /// textures and light maps) on up to all cores ahead of [`Self::add_file`], which then
    /// finds them decoded: for a file with many large textures (a boat's room). Hold the
    /// result until the model is built. Nothing with [`Self::set_geometry_only`].
    pub fn prefetch_textures(&mut self, path: &str) -> Result<Vec<Arc<TextureAsset>>, AssetError> {
        if self.geometry_only {
            return Ok(Vec::new());
        }
        let scene = self.scene(path)?;
        let mut ids: Vec<ObjectId> = scene
            .nodes
            .iter()
            .flat_map(|n| n.materials.iter().copied())
            .collect();
        ids.sort_unstable();
        ids.dedup();
        let request = |t| texture_request(&scene, path, t);
        let mut requests = Vec::new();
        for id in ids {
            let Some(m) = scene.material(id) else {
                continue;
            };
            if let Some(t) = m.texture.as_ref().filter(|t| !t.name.trim().is_empty()) {
                requests.push(request(t));
            }
            if let Some(map) = scene
                .texture_maps_of(id)
                .find(|t| t.kind.eq_ignore_ascii_case("selfillu"))
            {
                requests.push(request(&map.texture));
            }
        }
        Ok(self.cache.textures.prefetch(self.vfs, &requests))
    }

    /// Adds every root of a scene file, each with its own transform under `base`.
    pub fn add_file(&mut self, path: &str, base: Mat4) -> Result<(), AssetError> {
        if self.host.is_none() {
            self.host = Some(opensh_vfs::normalise(path));
        }
        self.add_roots(path, |_, local| (None, base * local))
    }

    /// Adds every root of a scene file hanging on mount point `mount` (index into
    /// [`ModelBuilder::mount_points`]), its own transform **replaced** by the mount point's
    /// (mounting a `data/objects/...` link, `notes/formats/dat/unit-assembly.md` "Assembling a unit").
    pub fn mount_file(&mut self, path: &str, mount: usize) -> Result<(), AssetError> {
        let parent = self.mount_node_index(mount);
        self.add_roots(path, |_, _| (parent, Mat4::IDENTITY))
    }

    /// Adds the subtree of node `node` of a scene file on mount point `mount`, the root's own
    /// transform replaced by the mount point's (mounting a library object).
    pub fn mount_node(
        &mut self,
        path: &str,
        node: ObjectId,
        mount: usize,
    ) -> Result<(), AssetError> {
        let scene = self.scene(path)?;
        let parent = self.mount_node_index(mount);
        self.add_subtree(&scene, path, node, parent, Some(Mat4::IDENTITY));
        Ok(())
    }

    /// Adds the subtree of node `node` of a scene file as a root with the local transform
    /// `local` (a library object on its own: a pennant).
    pub fn add_node(&mut self, path: &str, node: ObjectId, local: Mat4) -> Result<(), AssetError> {
        let scene = self.scene(path)?;
        self.add_subtree(&scene, path, node, None, Some(local));
        Ok(())
    }

    /// Adds the subtree of node `node` of a scene file under model node `parent` with the
    /// local transform `local` (a placement, record type 11, of a library node).
    pub(crate) fn place_node(
        &mut self,
        path: &str,
        node: ObjectId,
        parent: usize,
        local: Mat4,
    ) -> Result<(), AssetError> {
        let scene = self.scene(path)?;
        // Placed crew figures name their bump maps (`_B` files) as `selfillu` maps, as the
        // crew kit's do (`crew::kit`): no light maps.
        self.no_bump_light_maps = true;
        self.add_subtree(&scene, path, node, Some(parent), Some(local));
        self.no_bump_light_maps = false;
        Ok(())
    }

    /// Adds the subtree of node `node` of a scene file under model node `parent`, its root
    /// at `local` from the parent (deck cargo on its node, `unit` module).
    pub(crate) fn hang_node(
        &mut self,
        path: &str,
        node: ObjectId,
        parent: usize,
        local: Mat4,
    ) -> Result<(), AssetError> {
        let scene = self.scene(path)?;
        self.add_subtree(&scene, path, node, Some(parent), Some(local));
        Ok(())
    }

    fn mount_node_index(&self, mount: usize) -> Option<usize> {
        let node = self.model.mount_points.get(mount).map(|m| m.node);
        if node.is_none() {
            tracing::warn!("mount point {mount} does not exist; mounting at the model origin");
        }
        node
    }

    /// Adds all roots of a file; `place(node, local)` gives the root's parent and local
    /// transform. Clips of the file that no `ExtAnimCtl` names are bound over these roots.
    fn add_roots(
        &mut self,
        path: &str,
        place: impl Fn(&Node, Mat4) -> (Option<usize>, Mat4),
    ) -> Result<(), AssetError> {
        let scene = self.scene(path)?;
        let roots: Vec<ObjectId> = scene.roots().map(|n| n.id).collect();
        let mut added = Vec::new();
        for id in roots {
            let Some(node) = scene.node(id) else { continue };
            let (parent, local) = place(
                node,
                frame::local_transform(node.translation, node.rotation),
            );
            if let Some(i) = self.add_subtree(&scene, path, id, parent, Some(local)) {
                added.push(i);
            }
        }
        self.bind_free_clips(&scene, path, added)
    }

    /// Queues the clips of `scene` that no `ExtAnimCtl` of the file names, over `roots`.
    fn bind_free_clips(
        &mut self,
        scene: &Scene,
        path: &str,
        roots: Vec<usize>,
    ) -> Result<(), AssetError> {
        if roots.is_empty()
            || !scene
                .controllers
                .iter()
                .any(|c| c.class == controllers::ANIMATION_OBJECT_CLASS)
        {
            return Ok(());
        }
        let named: Vec<String> = scene
            .controllers
            .iter()
            .filter(|c| c.class == anim::DRIVER_CLASS)
            .filter_map(|c| driver_of(c).map(|(name, _)| name.to_lowercase()))
            .collect();
        let clips = self.cache.clips(self.vfs, path)?;
        for clip in clips
            .iter()
            .filter(|c| !named.contains(&c.name.to_lowercase()))
        {
            self.pending.push(PendingClip {
                path: path.to_string(),
                name: clip.name.clone(),
                roots: roots.clone(),
                driver: None,
            });
        }
        Ok(())
    }

    /// Mount points collected so far.
    pub fn mount_points(&self) -> &[MountPoint] {
        &self.model.mount_points
    }

    /// The model built so far.
    pub fn model(&self) -> &Model {
        &self.model
    }

    /// The model node made from node `id` of file `path`, if it was added.
    pub fn node_from(&self, path: &str, id: ObjectId) -> Option<usize> {
        self.sources
            .get(&(opensh_vfs::normalise(path), id))
            .copied()
    }

    /// Adds a funnel (`unit` module).
    pub(crate) fn push_funnel(&mut self, funnel: Funnel) {
        self.model.funnels.push(funnel);
    }

    /// Adds an extensible part (`unit` module); a node already listed keeps its first.
    pub(crate) fn push_extensible(&mut self, e: Extensible) {
        if !self.model.extensibles.iter().any(|x| x.node == e.node) {
            self.model.extensibles.push(e);
        }
    }

    /// Adds a clickable object (`unit` module); a node already listed keeps its first.
    pub(crate) fn push_focusable(&mut self, f: Focusable) {
        if !self.model.focusables.iter().any(|x| x.node == f.node) {
            self.model.focusables.push(f);
        }
    }

    /// Adds a gun mount (`unit` module).
    pub(crate) fn push_turret(&mut self, turret: Turret) {
        self.model.turrets.push(turret);
    }

    /// Moves node `node` to `translation` (engine frame, in its parent's frame) with its
    /// subtree: the rest transforms, mount points and parts below it follow (`unit` module,
    /// a `.cam` `EditObjPos`).
    pub(crate) fn set_translation(&mut self, node: usize, translation: Vec3) {
        let Some(n) = self.model.nodes.get_mut(node) else {
            return;
        };
        n.local.w_axis = translation.extend(1.0);
        // Pre-order: the subtree is the run of descendants after the node.
        let end = (node + 1..self.model.nodes.len())
            .find(|&i| !self.model.is_descendant(i, node))
            .unwrap_or(self.model.nodes.len());
        for i in node..end {
            let local = self.model.nodes[i].local;
            self.worlds[i] = match self.model.nodes[i].parent {
                Some(p) => self.worlds[p] * local,
                None => local,
            };
        }
        let worlds = &self.worlds;
        for m in &mut self.model.mount_points {
            if (node..end).contains(&m.node) {
                m.transform = worlds[m.node];
            }
        }
        for p in &mut self.model.parts {
            if (node..end).contains(&p.node) {
                p.transform = worlds[p.node];
            }
        }
    }

    /// The finished model, with its animation clips bound.
    pub fn finish(mut self) -> Model {
        let mut seen = std::collections::HashSet::new();
        for p in &self.pending {
            if let Some(d) = p.driver
                && !self
                    .model
                    .ext_drivers
                    .iter()
                    .any(|(n, _)| n.eq_ignore_ascii_case(&p.name))
            {
                self.model.ext_drivers.push((p.name.clone(), d));
            }
        }
        for p in std::mem::take(&mut self.pending) {
            let clip = self
                .cache
                .clips(self.vfs, &p.path)
                .ok()
                .and_then(|clips| {
                    clips
                        .iter()
                        .find(|c| c.name.eq_ignore_ascii_case(&p.name))
                        .cloned()
                })
                .or_else(|| self.cache.anm_clip(self.vfs, &p.name));
            let Some(clip) = clip else {
                tracing::debug!("{}: clip {} not found", p.path, p.name);
                continue;
            };
            for &root in &p.roots {
                if !seen.insert((Arc::as_ptr(&clip), root)) {
                    continue;
                }
                match ClipBinding::new(&self.model, clip.clone(), root, p.driver) {
                    Some(b) => self.model.animations.push(b),
                    None => {
                        tracing::debug!("{}: clip {} drives no node of the model", p.path, p.name)
                    }
                }
            }
        }
        self.model
    }

    /// Adds node `id` and its subtree. The root hangs on `parent` with `root_local` (default:
    /// its own transform). Returns the root's node index.
    fn add_subtree(
        &mut self,
        scene: &Arc<Scene>,
        path: &str,
        id: ObjectId,
        parent: Option<usize>,
        root_local: Option<Mat4>,
    ) -> Option<usize> {
        let node = scene.node(id)?;
        let local =
            root_local.unwrap_or_else(|| frame::local_transform(node.translation, node.rotation));
        let world = match parent {
            Some(p) => self.worlds[p] * local,
            None => local,
        };
        let name = scene.name(id).unwrap_or("").to_string();
        let index = self.model.nodes.len();
        self.model.nodes.push(ModelNode {
            name: name.clone(),
            parent,
            local,
        });
        self.worlds.push(world);
        self.sources
            .insert((opensh_vfs::normalise(path), id), index);
        for c in scene
            .controllers_of(id)
            .filter(|c| c.class == anim::DRIVER_CLASS)
        {
            if let Some((clip, driver)) = driver_of(c) {
                self.pending.push(PendingClip {
                    path: path.to_string(),
                    name: clip,
                    roots: vec![index],
                    driver: Some(driver),
                });
            }
        }
        if let Some(graph) = scene
            .controllers_of(id)
            .filter(|c| c.class == crate::crew::STATE_CONTROLLER_CLASS)
            .find_map(graph_name)
        {
            self.model.graphs.push((index, graph));
        }
        if let Some(socket) = CrewSocket::from_scene(index, &name, &mut scene.controllers_of(id)) {
            self.model.crew_sockets.push(socket);
        }
        // The visible flag hides the node's own mesh only, not its subtree: ships keep their
        // superstructure under hidden fore/aft hull halves (`notes/formats/dat/unit-assembly.md`, "Assembling a unit").
        let visible = node.visible;
        // Equipment slots (`cfg#…`) are mount points even when they carry a mesh: some mod
        // hulls give the slot node a placeholder mesh (`notes/formats/dat/unit-assembly.md`, "Assembling a unit").
        if node.mesh.is_none() || is_slot_name(&name) {
            self.model.mount_points.push(MountPoint {
                name: name.clone(),
                node: index,
                transform: world,
            });
        }
        if !node.mesh.is_none()
            && visible
            && is_drawable(scene, node, &name)
            && let Some(mesh) = scene.mesh(node.mesh)
        {
            let built = self.mesh_for(scene, path, node, mesh);
            if !built.indices.is_empty() {
                if let Some(base) = self
                    .morph_bases
                    .get(&(opensh_vfs::normalise(path), node.id))
                    .cloned()
                {
                    let key = format!("{}#{:?}", opensh_vfs::normalise(path), node.mesh);
                    let own = self
                        .cache
                        .morph_data(key, || {
                            let track = crate::morph::own_track(scene, node.mesh)?;
                            base.decode_data(&track)
                        })
                        .map(|data| Arc::new(base.with(&name, data)));
                    self.model.morphs.push(crate::morph::PartMorph {
                        node: index,
                        mesh: built.clone(),
                        base,
                        own,
                    });
                }
                self.model.parts.push(Part {
                    name,
                    node: index,
                    transform: world,
                    mesh: built,
                });
            }
        }
        let children: Vec<ObjectId> = scene.children(id).map(|n| n.id).collect();
        for child in children {
            self.add_subtree(scene, path, child, Some(index), None);
        }
        Some(index)
    }

    fn mesh_for(&mut self, scene: &Scene, path: &str, node: &Node, mesh: &Mesh) -> Arc<MeshAsset> {
        let key = (opensh_vfs::normalise(path), node.id);
        if let Some(m) = self.meshes.get(&key) {
            return m.clone();
        }
        let mut slots: Vec<usize> = node
            .materials
            .iter()
            .map(|&id| self.material_index(scene, path, id))
            .collect();
        // Light-map UV channel: the channel of the first light map among the node's materials.
        let mut light_channel = node.materials.iter().find_map(|&id| {
            scene
                .texture_maps_of(id)
                .find(|t| t.kind.eq_ignore_ascii_case("selfillu"))
                .map(|t| t.channel)
        });
        // A mesh without that UV channel (some mod meshes, a few stock gauge parts;
        // `interior.md`, "Materials") cannot place the light map: sampling the atlas with the
        // base UVs smears unrelated patches over it. Its light-mapped materials take the
        // material's mean baked level instead.
        if let Some(ch) = light_channel
            && !mesh.uv_channels.iter().any(|c| u32::from(c.channel) == ch)
        {
            light_channel = None;
            for (slot, &id) in slots.iter_mut().zip(&node.materials) {
                *slot = self.unmapped_material(scene, id, *slot);
            }
        }
        // Faces whose material index is past the node's list: with one material they take
        // it (mod models: OAE 745, GWX 287 such nodes, most of their faces, among them whole
        // hulls; `notes/formats/dat/unit-assembly.md`, "Face material indices out of range"); with several the slot is
        // unknown and they stay neutral grey.
        let fallback = match slots[..] {
            [only] => only,
            _ => self.fallback_material(),
        };
        // A node with an `AnimatedTexture` draws its materials as animated variants.
        let animation = scene
            .controllers_of(node.id)
            .find_map(TextureAnimation::from_controller);
        let (slots, fallback) = match animation {
            Some(a) => {
                let slots: Vec<usize> = slots
                    .iter()
                    .map(|&i| self.animated_material(i, a))
                    .collect();
                // The neutral grey of unknown slots stays still.
                let fallback = if slots.len() == 1 { slots[0] } else { fallback };
                (slots, fallback)
            }
            None => (slots, fallback),
        };
        // A node with `CityLightsR` (OAE's city blocks) lights the windows of its
        // light-mapped materials.
        let city = scene
            .controllers_of(node.id)
            .find_map(crate::statetex::CityLights::from_controller);
        let (slots, fallback) = match city {
            Some(c) => {
                let slots: Vec<usize> = slots.iter().map(|&i| self.city_material(i, c)).collect();
                let fallback = if slots.len() == 1 { slots[0] } else { fallback };
                (slots, fallback)
            }
            None => (slots, fallback),
        };
        // A node with `Caustics` shows the under-water light on its materials.
        let caustics = scene
            .controllers_of(node.id)
            .find_map(crate::caustics::Caustics::from_controller);
        let (slots, fallback) = match caustics {
            Some(c) => {
                let slots: Vec<usize> =
                    slots.iter().map(|&i| self.caustic_material(i, c)).collect();
                let fallback = if slots.len() == 1 { slots[0] } else { fallback };
                (slots, fallback)
            }
            None => (slots, fallback),
        };
        let mut built = build_mesh(mesh, &slots, fallback, light_channel);
        // An emblem slot without an emblem: its faces are not drawn (the slot's material
        // and its variants: they keep its name).
        if self.bare_emblem_slot {
            let materials = &self.model.materials;
            built.submeshes.retain(|s| {
                materials
                    .get(s.material)
                    .is_none_or(|m| !(m.base_texture.is_none() && is_emblem_slot(&m.name)))
            });
        }
        let built = Arc::new(built);
        // A morphing mesh (`MeshAnimation`, `SynchroMesh`) keeps what its tracks decode
        // against.
        if scene
            .controllers_of(node.id)
            .any(|c| crate::morph::is_morph_class(&c.class))
            && let Some(base) = crate::morph::MorphBase::new(mesh, &slots, fallback, light_channel)
        {
            self.morph_bases.insert(key.clone(), Arc::new(base));
        }
        self.meshes.insert(key, built.clone());
        built
    }

    /// The variant of material `index` (scene material `id`) for meshes without light-map
    /// UVs: no light map, the base colour scaled by the map's mean level where the file's
    /// other meshes place it. `index` itself when the material has no light map.
    fn unmapped_material(&mut self, scene: &Scene, id: ObjectId, index: usize) -> usize {
        if let Some(&i) = self.unmapped.get(&index) {
            return i;
        }
        let Some(light_map) = self.model.materials[index].light_map.clone() else {
            return index;
        };
        // Lit windows that cannot be placed are left out; they light nothing by day.
        if self.model.materials[index].city_lights.is_some() {
            let mut variant = self.model.materials[index].clone();
            variant.light_map = None;
            variant.city_lights = None;
            self.model.materials.push(variant);
            let i = self.model.materials.len() - 1;
            self.unmapped.insert(index, i);
            return i;
        }
        let placed = scene
            .texture_maps_of(id)
            .find(|t| t.kind.eq_ignore_ascii_case("selfillu"))
            .and_then(|t| placed_light_level(scene, id, t.channel, &light_map));
        let level = placed.unwrap_or_else(|| mean_light_level(&light_map));
        tracing::debug!(
            "material {:?}: meshes without light-map UVs lit at {level:.3} ({})",
            self.model.materials[index].name,
            if placed.is_some() {
                "where the map is placed"
            } else {
                "the map's mean"
            }
        );
        let mut variant = self.model.materials[index].clone();
        variant.light_map = None;
        variant.base_color = (variant.base_color.truncate() * level).extend(variant.base_color.w);
        self.model.materials.push(variant);
        let i = self.model.materials.len() - 1;
        self.unmapped.insert(index, i);
        i
    }

    /// The variant of material `index` that plays `animation`; `index` itself when the
    /// texture animated is missing or not a sheet of the animation's tiles
    /// ([`TextureAnimation::is_sheet`]).
    fn animated_material(&mut self, index: usize, animation: TextureAnimation) -> usize {
        let m = &self.model.materials[index];
        let texture = match animation.unit {
            crate::texanim::TexUnit::Base => m.base_texture.as_ref(),
            crate::texanim::TexUnit::Second => m.light_map.as_ref(),
        };
        if !texture.is_some_and(|t| animation.is_sheet(t)) {
            tracing::debug!(
                "material {:?}: AnimatedTexture {:?} not played (no sheet of its tiles)",
                m.name,
                animation.tiles
            );
            return index;
        }
        if let Some(&(_, _, i)) = self
            .animated
            .iter()
            .find(|(m, a, _)| *m == index && *a == animation)
        {
            return i;
        }
        let mut variant = self.model.materials[index].clone();
        variant.animation = Some(animation);
        self.model.materials.push(variant);
        let i = self.model.materials.len() - 1;
        self.animated.push((index, animation, i));
        i
    }

    /// The variant of material `index` whose light map shows lit windows (`city`); `index`
    /// itself without a light map or when it already does.
    fn city_material(&mut self, index: usize, city: crate::statetex::CityLights) -> usize {
        let m = &self.model.materials[index];
        if m.light_map.is_none() || m.city_lights == Some(city) {
            return index;
        }
        if let Some(&(_, _, i)) = self.city.iter().find(|(m, c, _)| *m == index && *c == city) {
            return i;
        }
        let mut variant = self.model.materials[index].clone();
        variant.city_lights = Some(city);
        self.model.materials.push(variant);
        let i = self.model.materials.len() - 1;
        self.city.push((index, city, i));
        i
    }

    /// The variant of material `index` lit by the under-water light pattern `caustics`.
    fn caustic_material(&mut self, index: usize, caustics: crate::caustics::Caustics) -> usize {
        if let Some(&(_, _, i)) = self
            .caustic
            .iter()
            .find(|(m, c, _)| *m == index && *c == caustics)
        {
            return i;
        }
        let mut variant = self.model.materials[index].clone();
        variant.caustics = Some(caustics);
        self.model.materials.push(variant);
        let i = self.model.materials.len() - 1;
        self.caustic.push((index, caustics, i));
        i
    }

    fn fallback_material(&mut self) -> usize {
        let key = (String::new(), ObjectId::NONE);
        if let Some(&i) = self.materials.get(&key) {
            return i;
        }
        self.model.materials.push(MaterialAsset::fallback());
        let i = self.model.materials.len() - 1;
        self.materials.insert(key, i);
        i
    }

    fn material_index(&mut self, scene: &Scene, path: &str, id: ObjectId) -> usize {
        let key = (opensh_vfs::normalise(path), id);
        if let Some(&i) = self.materials.get(&key) {
            return i;
        }
        let Some(m) = scene.material(id) else {
            return self.fallback_material();
        };
        let name = scene.name(id).unwrap_or("");
        let is_host = self.host.as_deref() == Some(key.0.as_str());
        // A texture record with an empty file name (mod paint-scheme slots, `notes/formats/dat/unit-assembly.md`,
        // "Paint-scheme textures") names no texture: the slot is filled from the host or the unit folder.
        let texture = m.texture.as_ref().filter(|t| !t.name.trim().is_empty());
        if texture.is_none() && is_emblem_slot(name) {
            let i = self.emblem_material(name, m);
            self.materials.insert(key, i);
            return i;
        }
        if texture.is_none()
            && !is_host
            && let Some(i) = self.host_slot(name, m.diffuse)
        {
            self.materials.insert(key, i);
            return i;
        }
        let base_texture = match texture {
            _ if self.geometry_only => None,
            Some(t) => self.cache.textures.resolve_with_file_copy(
                self.vfs,
                &t.name,
                path,
                t.embedded.as_deref(),
                embedded_in_file(scene, &t.name),
            ),
            None => paint_scheme(self.vfs, name, path, self.texture_variant)
                .and_then(|file| self.cache.textures.resolve(self.vfs, &file, path, None)),
        };
        let light_map = scene
            .texture_maps_of(id)
            .filter(|_| !self.geometry_only)
            .find(|t| t.kind.eq_ignore_ascii_case("selfillu"))
            .filter(|t| !(self.no_bump_light_maps && is_bump_map(&t.texture.name)))
            .and_then(|t| {
                self.cache.textures.resolve_with_file_copy(
                    self.vfs,
                    &t.texture.name,
                    path,
                    t.texture.embedded.as_deref(),
                    embedded_in_file(scene, &t.texture.name),
                )
            });
        // A texture the material names (or a paint-scheme slot) that does not resolve: the
        // stored diffuse is the slot's grey code, near white (`notes/formats/dat/README.md`, "Material slots of
        // mounted equipment"), not the surface's colour, so the faces would come out blank
        // white. They get a neutral mid-grey instead (the miss is logged by the library).
        let wanted = texture.is_some()
            || name.to_lowercase().starts_with(PAINT_SCHEME_PREFIX)
            || is_slot_code(name, m.diffuse);
        let base_color = if base_texture.is_some() {
            Vec4::ONE
        } else if wanted && !self.geometry_only {
            tracing::warn!(
                "material {name:?} of {path}: texture {:?} not found; drawn mid-grey",
                m.texture.as_ref().map_or(name, |t| t.name.as_str())
            );
            MISSING_TEXTURE_GREY
        } else {
            let c = |v: u8| srgb_to_linear(v as f32 / 255.0);
            Vec4::new(c(m.diffuse[0]), c(m.diffuse[1]), c(m.diffuse[2]), 1.0)
        };
        // `CityLights` on the material or on its self-illumination map: the map is a
        // picture of lit windows (`crate::statetex`).
        let city_lights = light_map.as_ref().and_then(|_| {
            std::iter::once(id)
                .chain(scene.texture_maps_of(id).map(|t| t.id))
                .find_map(|target| {
                    scene
                        .controllers_of(target)
                        .find_map(crate::statetex::CityLights::from_controller)
                })
        });
        let asset = MaterialAsset {
            name: name.to_string(),
            base_color,
            // An emblem picture (the packs' `cfg#E02` front emblems) is cut out by its
            // alpha too: GWX's shipped one is fully transparent.
            alpha: if base_texture.is_some() && (m.alpha_cutout() || is_emblem_slot(name)) {
                AlphaMode::Mask(0.5)
            } else {
                AlphaMode::Opaque
            },
            base_texture,
            light_map,
            clamp: m.uv_clamp(),
            opacity: m.opacity as f32 / 255.0,
            emissive: Vec3::ZERO,
            texture_flags: m.texture_flags,
            animation: None,
            caustics: None,
            uv_offset: Vec2::ZERO,
            emissive_untinted: false,
            city_lights,
        };
        let textured = asset.base_texture.is_some();
        self.model.materials.push(asset);
        let i = self.model.materials.len() - 1;
        if is_host && textured {
            self.host_slots.push(HostSlot {
                name: name.to_lowercase(),
                diffuse: m.diffuse,
                material: i,
            });
        }
        self.materials.insert(key, i);
        i
    }

    /// The host material for a texture-less equipment material: same name, else the same
    /// stored diffuse grey (the slot convention 255 / 245 / 235 = normal / complete /
    /// two-sided).
    fn host_slot(&self, name: &str, diffuse: [u8; 3]) -> Option<usize> {
        let lower = name.to_lowercase();
        self.host_slots
            .iter()
            .find(|h| h.name == lower)
            .or_else(|| self.host_slots.iter().find(|h| h.diffuse == diffuse))
            .map(|h| h.material)
    }
}

/// True for a tower's emblem slot: a texture-less material `cfg#E<nn>` (every tower of
/// every set has `cfg#E01` on two quads, one each side, their UVs spanning 0..1; the
/// packs' textured `cfg#E02` are fixed pictures; `notes/formats/dat/unit-assembly.md`,
/// "Emblem slots").
pub fn is_emblem_slot(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    lower
        .strip_prefix("cfg#e")
        .is_some_and(|rest| rest.len() >= 2 && rest.bytes().take(2).all(|b| b.is_ascii_digit()))
}

/// Material-name prefix of paint-scheme materials (`notes/formats/dat/unit-assembly.md`, "Paint-scheme textures").
const PAINT_SCHEME_PREFIX: &str = "cfg#txr_";

/// Linear base colour of a material whose texture does not resolve: a neutral mid-grey
/// (sRGB 128; OpenSH choice).
pub const MISSING_TEXTURE_GREY: Vec4 = Vec4::new(0.22, 0.22, 0.22, 1.0);

/// The texture file name for a texture-less paint-scheme material `name` of the `.dat` at
/// `path`: `<file stem>_T<nn>.tga` next to it, scheme `variant`, else scheme 1; `None` if
/// the material is not a paint-scheme slot or no such file exists.
fn paint_scheme(vfs: &Vfs, name: &str, path: &str, variant: u32) -> Option<String> {
    if !name.to_lowercase().starts_with(PAINT_SCHEME_PREFIX) {
        return None;
    }
    let (dir, file) = path.rsplit_once(['/', '\\']).unwrap_or(("", path));
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    [variant, 1].into_iter().find_map(|n| {
        let candidate = format!("{stem}_T{n:02}.tga");
        vfs.exists(&format!("{dir}/{candidate}"))
            .then_some(candidate)
    })
}

/// True for a texture-less equipment slot material (`normal`, `complete`, `2 sided`,
/// `shadow`) whose stored diffuse is the slot's grey code (255 / 245 / 235 / 225), not a
/// colour (`notes/formats/dat/unit-assembly.md`, "Material slots of mounted equipment").
fn is_slot_code(name: &str, diffuse: [u8; 3]) -> bool {
    let lower = name.trim().to_lowercase();
    let slot = matches!(
        lower.as_str(),
        "normal" | "complete" | "2 sided" | "2sided" | "shadow"
    );
    slot && diffuse[0] == diffuse[1]
        && diffuse[1] == diffuse[2]
        && [255, 245, 235, 225].contains(&diffuse[0])
}

/// The clip name and value range of an `ExtAnimCtl` controller (`notes/formats/controllers/dat-motion.md`).
fn driver_of(c: &opensh_formats::scene::Controller) -> Option<(String, Driver)> {
    let body = controllers::decode(c).ok()?;
    let tree = body.tree()?;
    let name = tree.get("AnimName").and_then(Value::as_str)?.trim();
    if name.is_empty() {
        return None;
    }
    let value = |key: &str| tree.get(key).and_then(Value::as_f32).unwrap_or(0.0);
    Some((
        name.to_string(),
        Driver {
            min: value("MinValue"),
            max: value("MaxValue"),
        },
    ))
}

/// True for an equipment slot's node name (`cfg#<slot>…`, `eqp.md`).
fn is_slot_name(name: &str) -> bool {
    name.get(..4)
        .is_some_and(|p| p.eq_ignore_ascii_case("cfg#"))
}

/// Mesh-bearing nodes that are not drawn: shadow/reflection proxies, click areas and
/// effect carriers.
fn is_drawable(scene: &Scene, node: &Node, name: &str) -> bool {
    let lower = name.to_lowercase();
    if HIDDEN_PREFIXES.iter().any(|p| lower.starts_with(p)) {
        return false;
    }
    !scene.controllers_of(node.id).any(|c| {
        EFFECT_CLASSES
            .iter()
            .any(|e| c.class.eq_ignore_ascii_case(e))
    })
}

/// Mean linear level of `map` at the corners of the faces of `material` in the meshes of
/// `scene` that carry UV channel `channel` (nearest texel, repeat); `None` if no mesh does.
fn placed_light_level(
    scene: &Scene,
    material: ObjectId,
    channel: u32,
    map: &TextureAsset,
) -> Option<Vec3> {
    let mut sum = Vec3::ZERO;
    let mut n = 0u32;
    for node in &scene.nodes {
        let Some(slot) = node.materials.iter().position(|&m| m == material) else {
            continue;
        };
        let Some(mesh) = scene.mesh(node.mesh) else {
            continue;
        };
        let Some(uv) = mesh
            .uv_channels
            .iter()
            .find(|c| u32::from(c.channel) == channel)
        else {
            continue;
        };
        for (face, corners) in mesh.faces.iter().zip(&uv.faces) {
            if face.material as usize != slot {
                continue;
            }
            for &t in corners {
                if let Some(&[u, v]) = mesh.uvs.get(t as usize) {
                    sum += texel_linear(map, u, v);
                    n += 1;
                }
            }
        }
    }
    (n > 0).then(|| sum / n as f32)
}

/// Mean linear level of the lit texels of `map` (black atlas gaps left out); white for an
/// empty or black map.
/// A copy of the texture `name` embedded elsewhere in the same file (another material or
/// texture map embeds it; this one only names it). The interiors embed their textures and
/// light maps at 512×512 once and name them again from other materials, while the low-res
/// texture folder has 256×256 copies under the same names
/// ([`crate::TextureLibrary::resolve_with_file_copy`]).
/// What material texture `t` of `scene` (the `.dat` at `path`) asks the library for.
fn texture_request<'a>(scene: &'a Scene, path: &'a str, t: &'a TextureRef) -> TextureRequest<'a> {
    TextureRequest {
        name: &t.name,
        dat_path: path,
        embedded: t.embedded.as_deref(),
        file_copy: embedded_in_file(scene, &t.name),
    }
}

fn embedded_in_file<'a>(scene: &'a Scene, name: &str) -> Option<&'a [u8]> {
    let materials = scene.materials.iter().filter_map(|m| m.texture.as_ref());
    let maps = scene.texture_maps.iter().map(|t| &t.texture);
    materials
        .chain(maps)
        .filter(|t| t.name.eq_ignore_ascii_case(name))
        .find_map(|t| t.embedded.as_deref().filter(|b| !b.is_empty()))
}

fn mean_light_level(map: &TextureAsset) -> Vec3 {
    let mut sum = Vec3::ZERO;
    let mut n = 0u32;
    for px in map.rgba.chunks_exact(4) {
        if px[..3].iter().any(|&c| c > 0) {
            sum += Vec3::new(px[0] as f32, px[1] as f32, px[2] as f32)
                .map(|c| srgb_to_linear(c / 255.0));
            n += 1;
        }
    }
    if n == 0 { Vec3::ONE } else { sum / n as f32 }
}

/// The texel of `map` at (`u`, `v`) (nearest, repeat), linear.
fn texel_linear(map: &TextureAsset, u: f32, v: f32) -> Vec3 {
    if map.width == 0 || map.height == 0 {
        return Vec3::ONE;
    }
    let wrap = |c: f32, size: u32| ((c.rem_euclid(1.0) * size as f32) as u32).min(size - 1);
    let (x, y) = (wrap(u, map.width), wrap(v, map.height));
    let i = ((y * map.width + x) * 4) as usize;
    match map.rgba.get(i..i + 3) {
        Some(px) => {
            Vec3::new(px[0] as f32, px[1] as f32, px[2] as f32).map(|c| srgb_to_linear(c / 255.0))
        }
        None => Vec3::ONE,
    }
}

/// sRGB transfer function to linear.
pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Converts a raw mesh to an engine mesh: one vertex per distinct (position, UV, UV1)
/// index triple, angle-weighted normals per position index (or stored `NORM`), triangles
/// grouped by material.
pub fn build_mesh(
    mesh: &Mesh,
    material_slots: &[usize],
    fallback_material: usize,
    light_channel: Option<u32>,
) -> MeshAsset {
    let positions: Vec<Vec3> = mesh.positions.iter().map(|&p| frame::point(p)).collect();
    let normals = match &mesh.normals {
        Some(stored) => stored.iter().map(|&n| frame::direction(n)).collect(),
        None => angle_weighted_normals(&positions, mesh),
    };
    let uv1_faces = light_channel.and_then(|ch| {
        mesh.uv_channels
            .iter()
            .find(|c| u32::from(c.channel) == ch)
            .map(|c| &c.faces)
    });
    let uv = |i: u16| {
        mesh.uvs
            .get(i as usize)
            .map_or(Vec2::ZERO, |&[u, v]| Vec2::new(u, v))
    };

    // Faces sorted by resolved material (stable, so file order is kept within a material).
    let mut order: Vec<(usize, usize)> = mesh
        .faces
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let m = material_slots
                .get(f.material as usize)
                .copied()
                .unwrap_or(fallback_material);
            (m, i)
        })
        .collect();
    order.sort_by_key(|&(m, _)| m);

    let mut out = MeshAsset {
        uv1: uv1_faces.map(|_| Vec::new()),
        ..MeshAsset::default()
    };
    let mut vertex_of: HashMap<(u16, u16, u16), u32> = HashMap::new();
    for (material, face_index) in order {
        let face = &mesh.faces[face_index];
        if face
            .positions
            .iter()
            .any(|&p| p as usize >= positions.len())
        {
            continue;
        }
        if out.submeshes.last().is_none_or(|s| s.material != material) {
            out.submeshes.push(Submesh {
                material,
                first_index: out.indices.len() as u32,
                index_count: 0,
            });
        }
        for corner in 0..3 {
            let p = face.positions[corner];
            let t = face.uvs[corner];
            let t1 = uv1_faces
                .and_then(|f| f.get(face_index))
                .map_or(u16::MAX, |f| f[corner]);
            let next = out.positions.len() as u32;
            let index = *vertex_of.entry((p, t, t1)).or_insert_with(|| {
                out.positions.push(positions[p as usize]);
                out.normals.push(normals[p as usize]);
                out.uv0.push(uv(t));
                if let Some(uv1) = out.uv1.as_mut() {
                    uv1.push(if t1 == u16::MAX { Vec2::ZERO } else { uv(t1) });
                }
                next
            });
            out.indices.push(index);
        }
        if let Some(s) = out.submeshes.last_mut() {
            s.index_count += 3;
        }
    }
    let lo = out
        .positions
        .iter()
        .copied()
        .reduce(Vec3::min)
        .unwrap_or(Vec3::ZERO);
    let hi = out
        .positions
        .iter()
        .copied()
        .reduce(Vec3::max)
        .unwrap_or(Vec3::ZERO);
    out.bounds = (lo, hi);
    out
}

/// Per-position normals: angle-weighted average of the outward unit face normals of all
/// faces using the position index (`notes/formats/dat/README.md`, "Smoothing"). Engine frame: the outward normal
/// of a face is `(v1 − v0) × (v2 − v0)`.
pub(crate) fn angle_weighted_normals(positions: &[Vec3], mesh: &Mesh) -> Vec<Vec3> {
    let mut acc = vec![Vec3::ZERO; positions.len()];
    for f in &mesh.faces {
        let idx = f.positions.map(|i| i as usize);
        if idx.iter().any(|&i| i >= positions.len()) {
            continue;
        }
        let [a, b, c] = idx.map(|i| positions[i]);
        let n = (b - a).cross(c - a);
        if n.length_squared() <= f32::EPSILON * f32::EPSILON {
            continue;
        }
        let n = n.normalize();
        for (k, &i) in idx.iter().enumerate() {
            let p = [a, b, c][k];
            let e1 = ([a, b, c][(k + 1) % 3] - p).normalize_or_zero();
            let e2 = ([a, b, c][(k + 2) % 3] - p).normalize_or_zero();
            let angle = e1.dot(e2).clamp(-1.0, 1.0).acos();
            acc[i] += n * angle;
        }
    }
    acc.into_iter()
        .map(|n| n.try_normalize().unwrap_or(Vec3::Y))
        .collect()
}

/// Whether a texture file name is a bump map (`<name>_B.<ext>`).
fn is_bump_map(name: &str) -> bool {
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    stem.len() > 2 && stem.to_ascii_lowercase().ends_with("_b")
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::scene::{Face, UvChannel};

    /// A unit cube in the original frame (left-handed), outward winding per notes/formats/dat/README.md.
    fn cube() -> Mesh {
        let p = |x: f32, y: f32, z: f32| [x, y, z];
        let positions = vec![
            p(0.0, 0.0, 0.0),
            p(1.0, 0.0, 0.0),
            p(1.0, 1.0, 0.0),
            p(0.0, 1.0, 0.0),
            p(0.0, 0.0, 1.0),
            p(1.0, 0.0, 1.0),
            p(1.0, 1.0, 1.0),
            p(0.0, 1.0, 1.0),
        ];
        // Quads as (a, b, c, d) counter-clockwise seen from outside in a RIGHT-handed view;
        // the original (left-handed) outward rule (v2−v0)×(v1−v0) needs the reverse order.
        let quads = [
            [0, 3, 2, 1], // z = 0
            [4, 5, 6, 7], // z = 1
            [0, 1, 5, 4], // y = 0
            [3, 7, 6, 2], // y = 1
            [0, 4, 7, 3], // x = 0
            [1, 2, 6, 5], // x = 1
        ];
        let mut faces = Vec::new();
        for q in quads {
            for tri in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                // Reverse for the left-handed outward rule.
                faces.push(Face {
                    positions: [tri[0], tri[2], tri[1]],
                    uvs: [0, 1, 2],
                    material: 0,
                });
            }
        }
        Mesh {
            id: ObjectId(1),
            unknown8: 0,
            positions,
            faces,
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
            uv_channels: vec![],
            normals: None,
        }
    }

    #[test]
    fn original_outward_rule_holds_for_fixture() {
        let m = cube();
        let centre = Vec3::splat(0.5);
        for f in &m.faces {
            let [a, b, c] = f.positions.map(|i| Vec3::from(m.positions[i as usize]));
            let n = (c - a).cross(b - a);
            assert!(
                n.dot(a - centre) > 0.0,
                "fixture face not outward in original rule"
            );
        }
    }

    #[test]
    fn emblem_slots_are_the_cfg_e_materials() {
        assert!(is_emblem_slot("cfg#E01"));
        assert!(is_emblem_slot("CFG#e02 "));
        assert!(!is_emblem_slot("cfg#E"));
        assert!(!is_emblem_slot("cfg#H01_NSS_Uboat21_High"));
        assert!(!is_emblem_slot("emblem"));
    }

    #[test]
    fn engine_faces_are_ccw_outward_and_normals_point_out() {
        let built = build_mesh(&cube(), &[0], 0, None);
        assert_eq!(built.indices.len(), 36);
        let centre = Vec3::new(5.0, 5.0, -5.0);
        for t in built.indices.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| built.positions[i as usize]);
            let n = (b - a).cross(c - a);
            assert!(
                n.dot((a + b + c) / 3.0 - centre) > 0.0,
                "face not CCW-outward"
            );
        }
        for (p, n) in built.positions.iter().zip(&built.normals) {
            assert!(n.dot(*p - centre) > 0.0, "vertex normal points inward");
            assert!((n.length() - 1.0).abs() < 1e-5);
        }
        assert_eq!(
            built.bounds,
            (Vec3::new(0.0, 0.0, -10.0), Vec3::new(10.0, 10.0, 0.0))
        );
    }

    #[test]
    fn groups_by_material_and_splits_uv1() {
        let mut m = cube();
        for (i, f) in m.faces.iter_mut().enumerate() {
            f.material = (i % 2) as u8;
        }
        m.uv_channels.push(UvChannel {
            channel: 2,
            faces: vec![[0, 1, 2]; m.faces.len()],
        });
        let built = build_mesh(&m, &[7, 3], 0, Some(2));
        assert_eq!(built.submeshes.len(), 2);
        assert_eq!(built.submeshes[0].material, 3);
        assert_eq!(built.submeshes[0].index_count, 18);
        assert!(
            built
                .uv1
                .as_ref()
                .is_some_and(|u| u.len() == built.positions.len())
        );
        // Missing slot → fallback material.
        let built = build_mesh(&m, &[], 9, None);
        assert_eq!(built.submeshes[0].material, 9);
    }

    #[test]
    fn srgb_curve() {
        assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-6);
        assert!((srgb_to_linear(0.5) - 0.214).abs() < 1e-3);
    }

    /// A 2×1 light map: black (an atlas gap) and white.
    fn two_texel_map() -> TextureAsset {
        TextureAsset {
            name: "lm".into(),
            width: 2,
            height: 1,
            rgba: vec![0, 0, 0, 255, 255, 255, 255, 255],
        }
    }

    #[test]
    fn bump_maps_are_b_files() {
        assert!(is_bump_map("01_OFF_Body01_B.tga") && is_bump_map("hat_up_b.TGA"));
        assert!(!is_bump_map("Hull_LM.tga") && !is_bump_map("b.tga"));
    }

    #[test]
    fn light_map_texels_wrap_and_mean_skips_gaps() {
        let map = two_texel_map();
        assert_eq!(texel_linear(&map, 0.25, 0.5), Vec3::ZERO);
        assert_eq!(texel_linear(&map, 0.75, 0.5), Vec3::ONE);
        assert_eq!(texel_linear(&map, -0.25, 3.5), Vec3::ONE);
        assert_eq!(mean_light_level(&map), Vec3::ONE);
        let black = TextureAsset {
            rgba: vec![0, 0, 0, 255],
            width: 1,
            ..two_texel_map()
        };
        assert_eq!(mean_light_level(&black), Vec3::ONE);
    }
}
