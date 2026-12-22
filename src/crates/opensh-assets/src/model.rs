//! Engine-ready models built from scene files (`notes/formats/dat/rendering.md`, "Rendering a model").
//!
//! A [`Model`] is a flat list of [`Part`]s (a mesh with a model-space transform) in the engine
//! frame, plus the materials they use, the node hierarchy the parts hang in
//! ([`ModelNode`], so animation can move subtrees) and the animation clips bound to it
//! ([`crate::anim::ClipBinding`]). [`ModelBuilder`] assembles models from one or more scene
//! files: whole files, node subtrees mounted on a mount point, and units with their equipment
//! (`unit` module). Meshes, materials, parsed scenes and clips are shared between repeated
//! uses.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use glam::{Mat4, Vec2, Vec3, Vec4};
use opensh_core::bounds::Aabb;
use opensh_core::color::srgb_to_linear;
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
    /// Both sides of the faces are drawn (a cut-out's always are).
    pub two_sided: bool,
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
            two_sided: false,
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
    /// Local bounding box.
    pub bounds: Aabb,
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
    /// Training limits (degrees relative to the bow, clockwise; `Traverse.min`/`max`, as the
    /// data has them: `min > max` is a sector through the bow, 210..150 is the forward one).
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
    /// The gun's wreck model, mounted beside the gun (root node; its subtree is drawn only
    /// once the mount is destroyed): the library model the data's `ObjectRemains` names
    /// ([`UnitOptions::wrecks`]). `None`: the gun has none.
    pub wreck: Option<usize>,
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
    /// The guns' crew managers (`MngExtAnim`; [`anim::ExtAnimManager`]), one per gun root
    /// that carries one, with the crew figures the gun's file places added below it.
    pub ext_managers: Vec<anim::ExtAnimManager>,
    /// The node of the model piece that carries the unit's sinking-effects entry (the
    /// `.zon`'s `SinkingEffects` controller; the hull piece): its bounding box sets the
    /// debris spacing and start (`documentation/rendering/sinking.md`). `None`:
    /// no entry, or its target is not in the model.
    pub sinking_piece: Option<usize>,
}

impl Model {
    /// The funnels and their smoke outlets (see [`Funnel`]).
    pub fn funnels(&self) -> &[Funnel] {
        &self.funnels
    }

    /// Model-space bounding box at rest of the parts hanging on `node` or below it.
    pub fn subtree_bounds(&self, node: usize) -> Option<Aabb> {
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
    pub fn bounds(&self) -> Option<Aabb> {
        bounds_of(self.parts.iter())
    }

    /// Total triangle count.
    pub fn triangle_count(&self) -> usize {
        self.parts.iter().map(|p| p.mesh.indices.len() / 3).sum()
    }
}

/// Model-space bounding box of `parts` at rest, if any.
pub(crate) fn bounds_of<'p>(parts: impl Iterator<Item = &'p Part>) -> Option<Aabb> {
    let mut acc: Option<Aabb> = None;
    for p in parts {
        let Aabb { min: lo, max: hi } = p.mesh.bounds;
        for i in 0..8 {
            let c = Vec3::new(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            );
            let w = p.transform.transform_point3(c);
            acc = Some(match acc {
                Some(b) => Aabb {
                    min: b.min.min(w),
                    max: b.max.max(w),
                },
                None => Aabb { min: w, max: w },
            });
        }
    }
    acc
}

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

    /// Sets the model's sinking-effects piece (`unit` module).
    pub(crate) fn set_sinking_piece(&mut self, node: Option<usize>) {
        self.model.sinking_piece = node;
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
}

/// The clip name and value range of an `ExtAnimCtl` controller (`notes/formats/controllers/dat-motion.md`).
pub(crate) fn driver_of(c: &opensh_formats::scene::Controller) -> Option<(String, Driver)> {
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

mod cache;
mod files;
mod materials;
mod mesh;
mod subtree;
#[cfg(test)]
mod tests;
mod wreck;

pub use cache::*;
pub use materials::*;
pub use mesh::*;
