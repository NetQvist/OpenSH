//! Harbours and settlements on the coast (`notes/formats/locations.md`): each location's
//! placement file is a list of instances of library pieces (houses, quays, cranes, sub pens,
//! trees); this module resolves them against `data/Library/*.dat` and builds one model per
//! library file with every placement as a part, so the renderer instances the pieces.
//!
//! Morphing parts (figures, flags, birds: a `MeshAnimation` or `SynchroMesh` node whose
//! file carries its own morph track, `opensh_assets::morph`) keep the library file's built
//! mesh, shared by every placement of the piece, and the file's model lists them in
//! [`Model::morphs`] (one entry per library part, on a node of its own), so the game's morph
//! runtime loops them on game time; all placements of a part move in step, as a ship
//! class's flags do. Morph nodes without a track stay plain parts (their stored shape).
//!
//! Placement: the location's position (degrees → map metres, ADR 0014) and heading (read
//! as clockwise from north, `Location::yaw`), the instance chain of the placement file
//! converted by `opensh_assets::frame`. Heights: harbour pieces keep their stored height
//! above sea level, except that a piece standing on land is lifted onto the terrain;
//! settlement blocks (`OnLand=true`) stand on the terrain, and their pieces are dropped where
//! the terrain is lower than `MinBuildingTerrainHeight` or steeper than `MaxBuildingSlope`
//! (the keys' own comments; `locations.md`).
//!
//! Used by the viewer's coast view and by the game (areas of harbours built on a worker
//! thread as the player moves). [`HarbourKit`] keeps the library index and the built
//! library files between builds, so later areas cost only their placements.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use glam::{DVec3, Mat4, Vec3};
use opensh_assets::morph::PartMorph;
use opensh_assets::{AssetCache, MeshAsset, Model, ModelBuilder, ModelNode, Part, frame};
use opensh_formats::container::ObjectId;
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;
use opensh_world::locations::Location;
use opensh_world::tiles::{self, DbCells};
use opensh_world::{CellCache, Locations, TerrainDatabase};

/// A library piece ready to place: its parts relative to the piece's own node.
#[derive(Debug, Clone)]
struct Piece {
    /// (mesh, transform relative to the piece node, name, the part's own morph: index into
    /// the library file's [`Model::morphs`]).
    parts: Vec<(Arc<MeshAsset>, Mat4, String, Option<usize>)>,
}

/// The parts placed from one library file, and its morphing parts used so far.
#[derive(Debug)]
struct FilePlaced {
    parts: Vec<Part>,
    /// Model nodes: the placements' node, then one per morphing part.
    nodes: Vec<ModelNode>,
    morphs: Vec<PartMorph>,
    /// Library file's morph index → node in `nodes`.
    morph_nodes: HashMap<usize, usize>,
}

impl Default for FilePlaced {
    /// No parts; the placements' node.
    fn default() -> Self {
        Self {
            parts: Vec::new(),
            nodes: vec![ModelNode {
                name: "placements".into(),
                parent: None,
                local: Mat4::IDENTITY,
            }],
            morphs: Vec::new(),
            morph_nodes: HashMap::new(),
        }
    }
}

impl FilePlaced {
    /// The node of library morph `index` of `kit` (added on first use).
    fn morph_node(&mut self, kit: &Model, index: usize) -> usize {
        if let Some(&n) = self.morph_nodes.get(&index) {
            return n;
        }
        let pm = &kit.morphs[index];
        let node = self.nodes.len();
        self.nodes.push(ModelNode {
            name: kit.nodes[pm.node].name.clone(),
            parent: Some(0),
            local: Mat4::IDENTITY,
        });
        self.morphs.push(PartMorph { node, ..pm.clone() });
        self.morph_nodes.insert(index, node);
        node
    }
}

/// One library file built once, with its pieces by node id.
#[derive(Debug)]
struct KitFile {
    model: Model,
    pieces: HashMap<ObjectId, Option<Piece>>,
    path: String,
}

/// A placed piece (for the overview map and statistics).
#[derive(Debug, Clone, Copy)]
pub struct Placement {
    /// World position (map metres) of the piece's origin.
    pub world: DVec3,
    /// True for pieces of a settlement block.
    pub on_land: bool,
    /// The piece has a morphing part (in its file's [`Model::morphs`]).
    pub morphs: bool,
}

/// The harbours around a place, as models placed in a local frame.
#[derive(Debug, Default)]
pub struct Harbours {
    /// One model per library file, parts in the local frame; its morphing parts in
    /// [`Model::morphs`].
    pub models: Vec<Model>,
    /// Every placed piece.
    pub placements: Vec<Placement>,
    /// Locations used (names or file names).
    pub used: Vec<String>,
    /// Instances whose target was not found in the library.
    pub unresolved: usize,
    /// Settlement pieces dropped by the height/slope rule.
    pub dropped: usize,
}

/// Terrain queries the placement needs: the height (m) at world (x, z).
pub trait Ground {
    /// Terrain height above sea level.
    fn height(&mut self, x: f64, z: f64) -> f64;
}

/// Terrain heights from the database by the tiles' own rule (`tiles::height_at`), on a
/// private cell cache, so pieces stand where the drawn ground is.
#[derive(Debug)]
pub struct TerrainGround {
    db: Arc<TerrainDatabase>,
    cache: CellCache,
}

impl TerrainGround {
    /// Cells kept decoded.
    const CELLS: usize = 16;

    /// Heights from `db`.
    pub fn new(db: Arc<TerrainDatabase>) -> Self {
        Self {
            db,
            cache: CellCache::new(Self::CELLS),
        }
    }
}

impl Ground for TerrainGround {
    fn height(&mut self, x: f64, z: f64) -> f64 {
        let mut src = DbCells {
            db: &self.db,
            cache: &mut self.cache,
        };
        f64::from(tiles::height_at(&mut src, x, z))
    }
}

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

/// Transform of a node of a placement file relative to the location's anchor. The
/// top-level node's translation is dropped: the settlement and industry blocks (and some
/// harbours) keep their pieces around a group node 1.4–9 km from the file origin, and only
/// anchoring that group at the location puts them on the mapped coast (Likely, checked on
/// the `--map` of several harbours; `notes/formats/locations.md`). Its rotation is kept.
fn placement_node(scene: &Scene, id: ObjectId) -> Mat4 {
    let mut m = Mat4::IDENTITY;
    let mut at = scene.node(id);
    let mut guard = 0;
    while let Some(n) = at {
        let parent = scene.node(n.parent).filter(|p| p.id != n.id);
        let translation = if parent.is_some() {
            n.translation
        } else {
            [0.0; 3]
        };
        m = frame::local_transform(translation, n.rotation) * m;
        at = parent;
        guard += 1;
        if guard > 64 {
            break;
        }
    }
    m
}

impl KitFile {
    fn build(
        vfs: &Vfs,
        cache: &mut AssetCache,
        path: &str,
        geometry_only: bool,
    ) -> Result<KitFile> {
        let mut b = ModelBuilder::new(vfs, cache);
        b.set_geometry_only(geometry_only);
        b.add_file(path, Mat4::IDENTITY)?;
        let scene = b.scene(path)?;
        let ids: Vec<(ObjectId, Option<usize>)> = scene
            .nodes
            .iter()
            .map(|n| (n.id, b.node_from(path, n.id)))
            .collect();
        let model = b.finish();
        let mut kit = KitFile {
            model,
            pieces: HashMap::new(),
            path: path.to_string(),
        };
        // The parts that loop their file's own morph: part node → morph index.
        let own: HashMap<usize, usize> = kit
            .model
            .morphs
            .iter()
            .enumerate()
            .filter(|(_, m)| m.own.is_some())
            .map(|(i, m)| (m.node, i))
            .collect();
        // Resolve lazily: remember which model node each id became.
        for (id, node) in ids {
            let piece = node.map(|node| {
                let inverse = node_world(&kit.model, node).inverse();
                Piece {
                    parts: kit
                        .model
                        .parts
                        .iter()
                        .filter(|p| kit.model.is_descendant(p.node, node))
                        .map(|p| {
                            let morph = own
                                .get(&p.node)
                                .copied()
                                .filter(|&i| Arc::ptr_eq(&kit.model.morphs[i].mesh, &p.mesh));
                            (p.mesh.clone(), inverse * p.transform, p.name.clone(), morph)
                        })
                        .collect(),
                }
            });
            kit.pieces.insert(id, piece);
        }
        Ok(kit)
    }
}

/// Builds the harbours of `locations` within `radius` metres of `centre` (world), in the
/// local frame whose origin is `origin` (world). One-off: see [`HarbourKit`] for repeated
/// builds.
pub fn build(
    vfs: &Vfs,
    cache: &mut AssetCache,
    locations: &Locations,
    centre: DVec3,
    radius: f64,
    origin: DVec3,
    ground: &mut dyn Ground,
) -> Result<Harbours> {
    let near = locations.near(opensh_core::coords::WorldPos(centre), radius);
    HarbourKit::default().build(
        vfs,
        cache,
        &near,
        BuildingRules::of(locations),
        origin,
        ground,
    )
}

/// Where settlement pieces may stand (`Locations.cfg` `[Config]`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BuildingRules {
    /// Lowest terrain height (m).
    pub min_height: f64,
    /// Steepest slope (sine).
    pub max_slope: f64,
}

impl BuildingRules {
    /// The data set's rules.
    pub fn of(locations: &Locations) -> Self {
        Self {
            min_height: locations.min_building_height,
            max_slope: locations.max_building_slope,
        }
    }
}

/// The library index and the library files built so far, kept between builds (one per
/// data set; not shared between threads).
#[derive(Debug, Default)]
pub struct HarbourKit {
    /// The shared library index (node id → its library file).
    index: Option<std::sync::Arc<opensh_assets::unit::LibraryIndex>>,
    /// Built library files (`None`: failed to build).
    kits: HashMap<String, Option<KitFile>>,
    /// Build the pieces' geometry only, no textures ([`HarbourKit::geometry_only`]).
    geometry_only: bool,
}

impl HarbourKit {
    /// A kit that builds the pieces' geometry only, without textures: for the quays the
    /// simulation's hulls meet (`opensh::quays`), not for drawing.
    pub fn geometry_only() -> Self {
        Self {
            geometry_only: true,
            ..Self::default()
        }
    }

    /// Library files built so far.
    pub fn library_files(&self) -> usize {
        self.kits.len()
    }

    /// Drops the built library files (meshes and the textures they hold); the next build
    /// builds the ones it needs again. For a long-lived builder that builds now and then
    /// (`documentation/audio.md`, "Memory").
    pub fn trim(&mut self) {
        self.kits.clear();
    }

    /// Builds the harbours and settlement blocks `near` in the local frame whose origin is
    /// `origin` (world).
    pub fn build(
        &mut self,
        vfs: &Vfs,
        cache: &mut AssetCache,
        near: &[&Location],
        rules: BuildingRules,
        origin: DVec3,
        ground: &mut dyn Ground,
    ) -> Result<Harbours> {
        let mut out = Harbours::default();
        if near.is_empty() {
            return Ok(out);
        }
        let index = self
            .index
            .get_or_insert_with(|| opensh_assets::unit::library_index(vfs, cache))
            .clone();
        let kits = &mut self.kits;
        let geometry_only = self.geometry_only;
        // Placed parts per library file.
        let mut placed: HashMap<String, FilePlaced> = HashMap::new();
        for &loc in near {
            let Some(path) = loc.dat_path() else { continue };
            let scene = match cache.scene(vfs, &path) {
                Ok(s) => s,
                Err(e) => {
                    tracing::warn!("{path}: {e}");
                    continue;
                }
            };
            out.used.push(
                loc.name
                    .clone()
                    .unwrap_or_else(|| format!("{} (block)", loc.file.as_deref().unwrap_or("?"))),
            );
            let world = loc.world().0;
            let rel = world - origin;
            let place = Mat4::from_translation(Vec3::new(rel.x as f32, 0.0, rel.z as f32))
                * Mat4::from_rotation_y(loc.yaw() as f32);
            let mut parents: HashMap<ObjectId, Mat4> = HashMap::new();
            let first_placed = out.placements.len();
            for inst in &scene.instances {
                let Some(file) = index.file_of(inst.target) else {
                    out.unresolved += 1;
                    continue;
                };
                let kit = kits.entry(file.to_string()).or_insert_with(|| {
                    KitFile::build(vfs, cache, file, geometry_only)
                        .inspect_err(|e| tracing::warn!("{file}: {e}"))
                        .ok()
                });
                let Some((kit, Some(piece))) = kit
                    .as_ref()
                    .and_then(|k| Some((k, k.pieces.get(&inst.target)?)))
                else {
                    out.unresolved += 1;
                    continue;
                };
                let parent = *parents
                    .entry(inst.parent)
                    .or_insert_with(|| placement_node(&scene, inst.parent));
                let local =
                    place * parent * frame::local_transform(inst.translation, inst.rotation);
                let p = local.transform_point3(Vec3::ZERO);
                let (wx, wz) = (origin.x + f64::from(p.x), origin.z + f64::from(p.z));
                let terrain = ground.height(wx, wz);
                let lift = if loc.on_land {
                    // Settlement blocks stand on the terrain; pieces only where it is high and
                    // level enough.
                    let step = 10.0;
                    let slope = {
                        let dx = ground.height(wx + step, wz) - ground.height(wx - step, wz);
                        let dz = ground.height(wx, wz + step) - ground.height(wx, wz - step);
                        let g = (dx * dx + dz * dz).sqrt() / (2.0 * step);
                        g / (1.0 + g * g).sqrt()
                    };
                    if terrain < rules.min_height || slope > rules.max_slope {
                        out.dropped += 1;
                        continue;
                    }
                    terrain
                } else if terrain > f64::from(p.y) {
                    // A harbour piece on land: onto the terrain.
                    terrain - f64::from(p.y)
                } else {
                    0.0
                };
                let world_m =
                    Mat4::from_translation(Vec3::new(0.0, (lift - origin.y) as f32, 0.0)) * local;
                out.placements.push(Placement {
                    world: DVec3::new(wx, f64::from(p.y) + lift, wz),
                    on_land: loc.on_land,
                    morphs: piece.parts.iter().any(|p| p.3.is_some()),
                });
                let list = placed.entry(file.to_string()).or_default();
                for (mesh, t, name, morph) in &piece.parts {
                    let node = morph.map_or(0, |i| list.morph_node(&kit.model, i));
                    list.parts.push(Part {
                        name: name.clone(),
                        node,
                        transform: world_m * *t,
                        mesh: mesh.clone(),
                    });
                }
            }
            let here = &out.placements[first_placed..];
            let mean = here.iter().fold(DVec3::ZERO, |a, p| a + p.world) / here.len().max(1) as f64;
            tracing::debug!(
                "{path}: heading {}, {} pieces, mean offset east {:.0} m south {:.0} m",
                loc.heading,
                here.len(),
                mean.x - world.x,
                mean.z - world.z
            );
        }
        let mut files: Vec<_> = placed.into_iter().collect();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        for (file, placed) in files {
            let Some(Some(kit)) = kits.get(&file) else {
                continue;
            };
            tracing::debug!(
                "{}: {} parts placed, {} morphing",
                kit.path,
                placed.parts.len(),
                placed.morphs.len()
            );
            out.models.push(Model {
                parts: placed.parts,
                materials: kit.model.materials.clone(),
                nodes: placed.nodes,
                morphs: placed.morphs,
                ..Default::default()
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_assets::morph::MorphBase;
    use opensh_formats::scene::Mesh;

    /// A library file's morphing part placed twice becomes one node and one morph of the
    /// file's model (its built mesh shared by both placements).
    #[test]
    fn morphing_parts_get_one_node_shared_by_their_placements() {
        let mesh = Arc::new(MeshAsset::default());
        let base = Arc::new(MorphBase {
            raw: Mesh {
                id: ObjectId(1),
                unknown8: 0,
                positions: Vec::new(),
                faces: Vec::new(),
                uvs: Vec::new(),
                uv_channels: Vec::new(),
                normals: None,
            },
            remap: Arc::from(Vec::new()),
        });
        let node = |name: &str, parent| ModelNode {
            name: name.into(),
            parent,
            local: Mat4::IDENTITY,
        };
        let kit = Model {
            nodes: vec![
                node("root", None),
                node("other", Some(0)),
                node("figure", Some(0)),
            ],
            morphs: vec![PartMorph {
                node: 2,
                mesh: mesh.clone(),
                base,
                own: None,
            }],
            ..Default::default()
        };
        let mut placed = FilePlaced::default();
        let first = placed.morph_node(&kit, 0);
        let again = placed.morph_node(&kit, 0);
        assert_eq!((first, again), (1, 1));
        assert_eq!(placed.nodes.len(), 2);
        assert_eq!(placed.nodes[1].name, "figure");
        assert_eq!(placed.nodes[1].parent, Some(0));
        assert_eq!(placed.morphs.len(), 1);
        assert_eq!(placed.morphs[0].node, 1);
        assert!(Arc::ptr_eq(&placed.morphs[0].mesh, &mesh));
    }
}
