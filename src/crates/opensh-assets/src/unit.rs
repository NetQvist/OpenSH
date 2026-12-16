//! Unit assembly: a unit's model plus the equipment its `.eqp` mounts
//! (`notes/formats/eqp.md`; `notes/formats/dat/unit-assembly.md`, "Assembling a unit"). A model stored standing above
//! its waterline (its hull's wake node above the origin: the type II, the XXI) is lowered
//! onto it ([`waterline_lift`]; `notes/formats/dat/unit-assembly.md`, "The waterline").
//!
//! Each `[Equipment N]` entry mounts `LinkName` on the mount point named
//! `cfg#<NodeName>_…`. A `data/objects/<name>` link mounts all roots of that `.dat`; any other
//! link names a root node of a `data/Library/*.dat`, whose subtree is mounted. The mounted
//! root's own transform is replaced by the mount point's and it hangs on the mount point's
//! node, so it follows that node when an animation moves it. Mounted objects may carry further
//! mount points (e.g. AA guns on a conning tower), so mounting repeats until nothing changes.
//!
//! Funnels come from the `obj_Funnel` controllers of the same-stem `.sim`
//! (`notes/formats/sim/README.md`): the controller targets the funnel node of the `.dat`, its
//! `smoke` link names a particle effect in `data/Library`.
//!
//! Gun mounts ([`Turret`]) come from the `wpn_Cannon` controller on a mounted library gun
//! (in the library file's same-stem `.sim`, or in the `.dat` itself when it has none) and
//! from the unit's own `.sim`: its `obj_Turret` names the training and elevating nodes and
//! gives their limits (`notes/formats/dat/unit-assembly.md`, "Gun mounts").
//!
//! Extensible parts ([`Extensible`]: periscopes, aerial and radar masts, the snorkel) come
//! from the `obj_Extensible` and `obj_Snorkel` controllers in the same-stem `.sim` of the
//! unit and of every mounted file (a conning tower's `.sim` holds its masts'; `notes/formats/dat/unit-assembly.md`,
//! "Periscope masts").

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use glam::{Mat4, Vec3};
use opensh_formats::container::ObjectId;
use opensh_formats::controllers::{self, Value};
use opensh_formats::ini::{Comments, Ini, parse_i64};
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

use crate::AssetError;
use crate::model::{
    AssetCache, Extensible, Focusable, Funnel, Model, ModelBuilder, SharedIndexes, Turret,
    shared_cell,
};

/// The controller class of a gun mount (`notes/formats/sim/weapons.md`, `wpn_Cannon`).
const CANNON_CLASS: &str = "wpn_Cannon";

/// Which equipment variant to assemble.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnitOptions {
    /// Date `YYYYMMDD`; entries whose window excludes it are skipped. `None` = ignore dates
    /// (if several entries target one node, the last one wins).
    pub date: Option<u32>,
    /// Also mount damage/sinking masks (`SNK` mount points, `eqp.md`). Off for an intact
    /// unit.
    pub damage_masks: bool,
    /// `Loadout` label to use. Entries without a label (the base set) always apply; entries
    /// of the chosen label override them per node; other labels are skipped (our reading of
    /// `eqp.md`, Likely). `None` = base set only.
    pub loadout: Option<String>,
    /// Paint scheme: `n` picks `<unit>_T<nn>.tga` for the unit's `cfg#TXR_…` materials
    /// (`notes/formats/dat/unit-assembly.md`, "Paint-scheme textures"); `None` = 1. A scheme the unit lacks falls back
    /// to 1.
    pub texture_variant: Option<u32>,
    /// Geometry only: no textures are resolved or decoded (the simulation reading mast
    /// heights; materials keep their colours).
    pub geometry_only: bool,
    /// Fitted equipment (the player's boat in a career: its bought conning tower and guns,
    /// `opensh_sim::fit::BoatFit::model_links`): each entry replaces whatever the `.eqp`
    /// chose for its node (`NULL` takes the node's link away); a node the `.eqp` lacks is
    /// added. Applied after the dates and the loadout. Empty: the `.eqp`'s choice.
    pub fitted: Vec<EquipmentEntry>,
    /// Deck cargo: the library root node (a `Sea/CargoDef.cfg` `LinkName`, [`crate::cargo`])
    /// to mount on every deck-cargo node of the model (`Cargo_Parent_…`). `None`: no cargo.
    pub deck_cargo: Option<String>,
    /// The tower emblem's picture (virtual path) on the towers' emblem slots
    /// ([`crate::model::is_emblem_slot`]); `None`: those faces are not drawn.
    pub emblem: Option<String>,
}

/// One usable `[Equipment N]` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquipmentEntry {
    /// Mount point id (`B01`, `Z01`, …).
    pub node: String,
    /// Model to mount.
    pub link: String,
}

/// Parses an `.eqp` file and selects the entries for `options`: the base set (last entry per
/// node wins), then the chosen loadout's entries overriding it per node, then the fitted
/// entries ([`UnitOptions::fitted`]).
pub fn select_equipment(eqp: &[u8], options: &UnitOptions) -> Vec<EquipmentEntry> {
    let ini = Ini::parse(eqp, Comments::Inline);
    let mut chosen: Vec<EquipmentEntry> = Vec::new();
    for labelled_pass in [false, true] {
        select_pass(&ini, options, labelled_pass, &mut chosen);
    }
    for fit in &options.fitted {
        chosen.retain(|e| !e.node.eq_ignore_ascii_case(&fit.node));
        chosen.push(fit.clone());
    }
    chosen
        .into_iter()
        .filter(|e| !e.link.is_empty() && !e.link.eq_ignore_ascii_case("NULL"))
        .collect()
}

fn select_pass(ini: &Ini, options: &UnitOptions, labelled: bool, chosen: &mut Vec<EquipmentEntry>) {
    for section in &ini.sections {
        let (Some(node), Some(link)) = (section.get("NodeName"), section.get("LinkName")) else {
            continue;
        };
        if node.is_empty()
            || node.eq_ignore_ascii_case("NULL")
            || (!options.damage_masks && node.eq_ignore_ascii_case("SNK"))
        {
            continue;
        }
        let label_ok = match (section.get("Loadout"), &options.loadout) {
            (None, _) => !labelled,
            (Some(have), Some(want)) => labelled && want.eq_ignore_ascii_case(have),
            (Some(_), None) => false,
        };
        let date_ok = options.date.is_none_or(|d| {
            let d = i64::from(d);
            let start = section.get("StartDate").and_then(parse_i64);
            let end = section.get("EndDate").and_then(parse_i64);
            start.is_none_or(|s| d >= s) && end.is_none_or(|e| d <= e)
        });
        if !(label_ok && date_ok) {
            continue;
        }
        chosen.retain(|e| !e.node.eq_ignore_ascii_case(node));
        chosen.push(EquipmentEntry {
            node: node.to_string(),
            link: link.to_string(),
        });
    }
}

/// Root-node names of all `data/Library/*.dat` files → (file, node id), and node ids →
/// names. Built once.
#[derive(Debug, Default)]
pub struct LibraryIndex {
    roots: HashMap<String, (String, ObjectId)>,
    names: HashMap<ObjectId, String>,
    /// The library files in path order (the scan's).
    files: Vec<Arc<str>>,
    /// ASCII-lower-case node name → (file index, node id, is a root) of every named node, in
    /// file and node order.
    by_name: HashMap<String, Vec<(u32, ObjectId, bool)>>,
    /// Node id → the first file (in path order) that has the node.
    file_of: HashMap<ObjectId, u32>,
    /// Material id → the first file (in path order) that has a material of that id with a
    /// texture.
    material_file: HashMap<ObjectId, u32>,
}

impl LibraryIndex {
    /// Scans the library folder (parses each `.dat` once through the builder's cache, the
    /// large ones for the scan alone: [`crate::AssetCache::scene_once`]).
    pub fn build(builder: &mut ModelBuilder<'_>) -> LibraryIndex {
        let mut roots = HashMap::new();
        let mut names = HashMap::new();
        let mut kept: Vec<Arc<str>> = Vec::new();
        let mut by_name: HashMap<String, Vec<(u32, ObjectId, bool)>> = HashMap::new();
        let mut file_of = HashMap::new();
        let mut material_file = HashMap::new();
        let files: Vec<String> = builder
            .vfs()
            .files_in("data/Library")
            .into_iter()
            .filter(|e| e.extension() == "dat")
            .map(|e| e.path.clone())
            .collect();
        for path in files {
            let Ok(scene) = builder.scene_once(&path) else {
                continue;
            };
            let file = kept.len() as u32;
            kept.push(Arc::from(path.as_str()));
            for m in scene.materials.iter().filter(|m| m.texture.is_some()) {
                material_file.entry(m.id).or_insert(file);
            }
            for node in &scene.nodes {
                file_of.entry(node.id).or_insert(file);
                if let Some(name) = scene.name(node.id) {
                    names.entry(node.id).or_insert_with(|| name.to_string());
                    let root = node.parent.is_none() || scene.node(node.parent).is_none();
                    by_name
                        .entry(name.to_ascii_lowercase())
                        .or_default()
                        .push((file, node.id, root));
                }
            }
            for root in scene.roots() {
                if let Some(name) = scene.name(root.id) {
                    roots
                        .entry(name.to_lowercase())
                        .or_insert_with(|| (path.clone(), root.id));
                }
            }
        }
        LibraryIndex {
            roots,
            names,
            files: kept,
            by_name,
            file_of,
            material_file,
        }
    }

    /// The first library file (in path order) with a textured material of id `id` (a
    /// generator may name a material another library file holds).
    pub fn material_file(&self, id: ObjectId) -> Option<&str> {
        self.material_file
            .get(&id)
            .map(|&f| &*self.files[f as usize])
    }

    /// Every library node named `name` (case-insensitive; ASCII case, as the node names
    /// are compared): its file, id and whether it is a root, in file and node order.
    pub fn nodes_named(&self, name: &str) -> impl Iterator<Item = (&str, ObjectId, bool)> {
        self.by_name
            .get(&name.to_ascii_lowercase())
            .into_iter()
            .flatten()
            .map(|&(f, id, root)| (&*self.files[f as usize], id, root))
    }

    /// The first library file (in path order) that has node `id`.
    pub fn file_of(&self, id: ObjectId) -> Option<&str> {
        self.file_of.get(&id).map(|&f| &*self.files[f as usize])
    }

    /// The name of library node `id` (controller links into the library, e.g. smoke).
    pub fn name_of(&self, id: ObjectId) -> Option<&str> {
        self.names.get(&id).map(String::as_str)
    }

    /// The library file and root node named `name` (case-insensitive).
    pub fn find(&self, name: &str) -> Option<&(String, ObjectId)> {
        self.roots.get(&name.to_lowercase())
    }
}

/// Loads the unit whose model is `dat_path` with the equipment of the same-stem `.eqp`
/// (if present). Unresolved links are logged and skipped. Reuse `cache` across units.
pub fn load_unit(
    vfs: &Vfs,
    cache: &mut AssetCache,
    dat_path: &str,
    options: &UnitOptions,
) -> Result<Model, AssetError> {
    let mut b = ModelBuilder::new(vfs, cache);
    b.set_texture_variant(options.texture_variant.unwrap_or(1));
    b.set_geometry_only(options.geometry_only);
    b.set_emblem(options.emblem.clone());
    let lift = waterline_lift(&*b.scene(dat_path)?);
    b.add_file(dat_path, Mat4::from_translation(Vec3::NEG_Y * lift))?;
    let stem = dat_path.rsplit_once('.').map_or(dat_path, |(s, _)| s);
    add_funnels(&mut b, dat_path, &format!("{stem}.sim"));
    add_own_turrets(&mut b, dat_path, &format!("{stem}.sim"));
    add_extensibles(&mut b, dat_path);
    add_focusables(&mut b, dat_path);
    add_camera_positions(&mut b, dat_path, 0);
    add_fitting_placements(&mut b, dat_path);
    let eqp_path = format!("{stem}.eqp");
    if !vfs.exists(&eqp_path) {
        return Ok(with_muzzles(b.finish()));
    }
    let mut pending = select_equipment(&vfs.read(&eqp_path)?, options);
    let mut used_mounts: Vec<usize> = Vec::new();
    loop {
        let before = pending.len();
        let mut still = Vec::new();
        for entry in pending {
            let prefix = format!("cfg#{}_", entry.node.to_lowercase());
            let exact = format!("cfg#{}", entry.node.to_lowercase());
            let mount = b.mount_points().iter().enumerate().find(|(i, m)| {
                let n = m.name.to_lowercase();
                !used_mounts.contains(i) && (n.starts_with(&prefix) || n == exact)
            });
            let Some((index, _)) = mount else {
                still.push(entry);
                continue;
            };
            used_mounts.push(index);
            if let Err(e) = mount_link(&mut b, &entry.link, index) {
                tracing::warn!("{eqp_path}: {}: {e}", entry.node);
            }
        }
        pending = still;
        if pending.is_empty() || pending.len() == before {
            break;
        }
    }
    for e in &pending {
        tracing::debug!("{eqp_path}: no mount point for {} ({})", e.node, e.link);
    }
    if let Some(cargo) = &options.deck_cargo {
        add_deck_cargo(&mut b, dat_path, cargo);
    }
    Ok(with_muzzles(b.finish()))
}

/// Mounts the library root `link` on every deck-cargo node of the model (`crate::cargo`):
/// the cargo hangs on the node, so it moves with its hull half, at the node's deck place
/// ([`crate::cargo::deck_place`]: the nodes all lie at the model's origin, inside the hull).
fn add_deck_cargo(b: &mut ModelBuilder<'_>, dat_path: &str, link: &str) {
    let nodes: Vec<usize> = b
        .model()
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| crate::cargo::is_cargo_node(&n.name))
        .map(|(i, _)| i)
        .collect();
    if nodes.is_empty() {
        return;
    }
    let Some((path, root)) = library(b).find(link).cloned() else {
        tracing::debug!("{dat_path}: deck cargo {link} not in data/Library");
        return;
    };
    let scene = b.scene(dat_path).ok();
    for node in nodes {
        let local = scene
            .as_deref()
            .and_then(|s| crate::cargo::deck_place(b.model(), s, node))
            .unwrap_or(Mat4::IDENTITY);
        if let Err(e) = b.hang_node(&path, root, node, local) {
            tracing::warn!("{dat_path}: deck cargo {link}: {e}");
        }
    }
}

/// `model` with its turrets' muzzles placed (after the equipment is in: a unit's own gun
/// controller may sit on a mount point whose gun the `.eqp` mounts).
fn with_muzzles(mut model: Model) -> Model {
    let muzzles: Vec<Vec<Vec3>> = model
        .turrets
        .iter()
        .map(|t| {
            muzzles_of(
                &model,
                t.fire,
                t.barrel.unwrap_or(t.train),
                &t.muzzle_offsets,
            )
        })
        .collect();
    for (t, m) in model.turrets.iter_mut().zip(muzzles) {
        t.muzzles = m;
    }
    model
}

/// How far (m) a unit file's model stands above its waterline: the height of its hull's
/// wake node (a `…ShipWake…` child of a root, the wake emitter at the waterline) when that
/// is above the file's origin, else 0 (`notes/formats/dat/unit-assembly.md`, "The waterline"). The type II hulls carry
/// theirs 8.1 m up, the XXI's 1.7 m (stock) / 2.4 m (OAE, GWX), an OAE/GWX liner hull's
/// 7.2 m; every other boat's and ship's lies within 0.3 m above the origin or below it.
pub fn waterline_lift(scene: &Scene) -> f32 {
    scene
        .roots()
        .find_map(|root| {
            let at = crate::frame::local_transform(root.translation, root.rotation);
            scene
                .children(root.id)
                .find(|c| {
                    scene
                        .name(c.id)
                        .is_some_and(|n| n.to_ascii_lowercase().contains("shipwake"))
                })
                .map(|c| at.transform_point3(crate::frame::point(c.translation)).y)
        })
        .map_or(0.0, |y| y.max(0.0))
}

/// Builds the library index of `cache` now if it has none (it is otherwise built on first
/// use), so caches forked from it ([`AssetCache::fork`]) share it.
pub fn warm_library(vfs: &Vfs, cache: &mut AssetCache) {
    let mut b = ModelBuilder::new(vfs, cache);
    library(&mut b);
}

/// The library index of `vfs`'s data set (built on first use, then shared by every cache):
/// the one pass over the library's `.dat` files that its users share instead of reading
/// the set again each.
pub fn library_index(vfs: &Vfs, cache: &mut AssetCache) -> Arc<LibraryIndex> {
    let mut b = ModelBuilder::new(vfs, cache);
    library(&mut b)
}

/// The library index per data set (the roots): built once per process by the first cache
/// that needs it, shared by every cache after (the world's, the loader's, the rooms', the
/// simulation's catalog). Each cache built its own before: eight scans of the library in
/// a mod pack's career load, each parsing every library file.
static LIBRARIES: SharedIndexes<LibraryIndex> = Mutex::new(None);

/// The library index, built on first use.
fn library(b: &mut ModelBuilder<'_>) -> Arc<LibraryIndex> {
    if let Some(index) = b.cache().library.clone() {
        return index;
    }
    let cell = shared_cell(&LIBRARIES, b.vfs());
    let index = cell
        .get_or_init(|| Arc::new(LibraryIndex::build(b)))
        .clone();
    b.cache().library = Some(index.clone());
    index
}

/// Adds the library nodes the unit file places (record type 11) under a fitting's node:
/// OAE's crew on deck are placements of the crew-on-deck library's figures on the deck-crew
/// node's dummies (`crate::fittings`; `notes/formats/dat/unit-assembly.md`, "Fittings").
/// Other placements of unit files are not mounted.
fn add_fitting_placements(b: &mut ModelBuilder<'_>, dat_path: &str) {
    let Ok(scene) = b.scene(dat_path) else {
        return;
    };
    if scene.instances.is_empty() {
        return;
    }
    let fitting_nodes: Vec<usize> = b
        .model()
        .graphs
        .iter()
        .filter(|(_, g)| crate::fittings::FittingPart::of_graph(g).is_some())
        .map(|(n, _)| *n)
        .collect();
    if fitting_nodes.is_empty() {
        return;
    }
    let index = library(b);
    for inst in &scene.instances {
        let Some(parent) = b.node_from(dat_path, inst.parent) else {
            continue;
        };
        if !fitting_nodes
            .iter()
            .any(|&f| b.model().is_descendant(parent, f))
        {
            continue;
        }
        let Some((path, node)) = index
            .name_of(inst.target)
            .and_then(|n| index.find(n))
            .cloned()
        else {
            tracing::debug!(
                "{dat_path}: placed node {} not in data/Library",
                inst.target
            );
            continue;
        };
        let local = crate::frame::local_transform(inst.translation, inst.rotation);
        if let Err(e) = b.place_node(&path, node, parent, local) {
            tracing::debug!("{dat_path}: placing {path}: {e}");
        }
    }
}

/// Adds the funnels of the `obj_Funnel` controllers in `sim_path` (if it exists) whose
/// target is a node of `dat_path`. The outlet is the top centre of the funnel's geometry
/// at rest (our choice; the original's emitter offset is Unknown).
fn add_funnels(b: &mut ModelBuilder<'_>, dat_path: &str, sim_path: &str) {
    if !b.vfs().exists(sim_path) {
        return;
    }
    let scene = match b.vfs().read(sim_path).map(|d| Scene::parse(&d)) {
        Ok(Ok(scene)) => scene,
        Ok(Err(e)) => return tracing::warn!("{sim_path}: {e}"),
        Err(e) => return tracing::warn!("{sim_path}: {e}"),
    };
    for c in scene
        .controllers
        .iter()
        .filter(|c| c.class.eq_ignore_ascii_case("obj_Funnel"))
    {
        let Some(node) = b.node_from(dat_path, c.target) else {
            tracing::debug!("{sim_path}: funnel target {:?} not in the model", c.target);
            continue;
        };
        let tree = controllers::decode(c).ok();
        let tree = tree.as_ref().and_then(|body| body.tree());
        let smoke_id = tree.and_then(|t| t.get("smoke")).and_then(Value::as_id);
        let shaft = tree
            .and_then(|t| t.get("shaft"))
            .and_then(Value::as_i32)
            .unwrap_or(0);
        let smoke = smoke_id
            .filter(|id| !id.is_none())
            .and_then(|id| library(b).name_of(id).map(str::to_string));
        let model = b.model();
        let outlet = match model.subtree_bounds(node) {
            Some((lo, hi)) => Vec3::new((lo.x + hi.x) * 0.5, hi.y, (lo.z + hi.z) * 0.5),
            None => model_space_origin(model, node),
        };
        b.push_funnel(Funnel {
            node,
            outlet,
            smoke,
            shaft,
        });
    }
}

/// Model-space rest position of node `node`'s origin.
fn model_space_origin(model: &Model, node: usize) -> Vec3 {
    let mut m = Mat4::IDENTITY;
    let mut at = Some(node);
    while let Some(i) = at {
        let Some(n) = model.nodes.get(i) else { break };
        m = n.local * m;
        at = n.parent.filter(|&p| p < i);
    }
    m.transform_point3(Vec3::ZERO)
}

/// Mounts one link on mount point `mount`.
fn mount_link(b: &mut ModelBuilder<'_>, link: &str, mount: usize) -> Result<(), String> {
    let lower = link.to_lowercase().replace('\\', "/");
    if lower.starts_with("data/") {
        let path = if lower.ends_with(".dat") {
            link.to_string()
        } else {
            format!("{link}.dat")
        };
        let first = b.model().nodes.len();
        b.mount_file(&path, mount).map_err(|e| e.to_string())?;
        add_extensibles(b, &path);
        add_focusables(b, &path);
        add_camera_positions(b, &path, first);
        return Ok(());
    }
    let index = library(b);
    match index.find(link).cloned() {
        Some((path, node)) => {
            let first = b.model().nodes.len();
            b.mount_node(&path, node, mount)
                .map_err(|e| e.to_string())?;
            add_camera_positions(b, &path, first);
            add_library_turret(b, &path, node);
            add_extensibles(b, &path);
            Ok(())
        }
        None => Err(format!("link {link} not found in data/Library")),
    }
}

/// Adds the gun mount of library node `node` of `path` just mounted (its subtree is the
/// last nodes of the model), if a `wpn_Cannon` controller targets it.
fn add_library_turret(b: &mut ModelBuilder<'_>, path: &str, node: ObjectId) {
    let Some(root) = b.node_from(path, node) else {
        return;
    };
    let stem = path.rsplit_once('.').map_or(path, |(s, _)| s);
    let sim = format!("{stem}.sim");
    let holder = if b.vfs().exists(&sim) {
        sim
    } else {
        path.to_string()
    };
    let Ok(scene) = b.scene(&holder) else {
        return;
    };
    let Some(c) = scene
        .controllers
        .iter()
        .find(|c| c.target == node && c.class == CANNON_CLASS)
    else {
        return;
    };
    let name = b.model().nodes[root].name.clone();
    let end = b.model().nodes.len();
    if let Some(t) = turret_of(b.model(), c, &name, root, root..end) {
        b.push_turret(t);
    }
}

/// Adds the extensible parts of the `obj_Extensible` / `obj_Snorkel` controllers in the
/// same-stem `.sim` of `path` (else in `path` itself) whose targets are nodes of the model.
fn add_extensibles(b: &mut ModelBuilder<'_>, path: &str) {
    let stem = path.rsplit_once('.').map_or(path, |(s, _)| s);
    let sim = format!("{stem}.sim");
    let holder = if b.vfs().exists(&sim) {
        sim
    } else {
        path.to_string()
    };
    let Ok(scene) = b.scene(&holder) else {
        return;
    };
    for c in &scene.controllers {
        let snorkel = c.class.eq_ignore_ascii_case("obj_Snorkel");
        if !snorkel && !c.class.eq_ignore_ascii_case("obj_Extensible") {
            continue;
        }
        let Some(node) = b.node_from(path, c.target) else {
            continue;
        };
        let Ok(body) = controllers::decode(c) else {
            tracing::debug!("{holder}: undecodable {}", c.class);
            continue;
        };
        let Some(t) = body.tree() else { continue };
        let prefix = if snorkel { "obj_Extensible." } else { "" };
        let get = |k: &str| t.get(&format!("{prefix}{k}"));
        let (Some(kind), Some(max_height), Some(ext_time)) = (
            get("type").and_then(Value::as_i32),
            get("max_height").and_then(Value::as_f32),
            get("ext_time").and_then(Value::as_f32),
        ) else {
            tracing::debug!("{holder}: {} without its values", c.class);
            continue;
        };
        b.push_extensible(Extensible {
            node,
            kind,
            max_height,
            ext_time,
            snorkel,
        });
    }
}

/// Places the camera dummies of the same-stem `.cam` of `path` (if present) whose
/// `EditObjPos` sets `UseInitialLocalPos`: the node, added from `path` as model node
/// `first` or later, stands at `InitialLocalPos` (original units, in its parent's frame)
/// instead of its modelled place (the gun stations' eyes: the stock 2 cm and 3.7 cm flak
/// cameras sit at their sights; `notes/formats/cam.md`, `EditObjPos`).
fn add_camera_positions(b: &mut ModelBuilder<'_>, path: &str, first: usize) {
    let stem = path.rsplit_once('.').map_or(path, |(s, _)| s);
    let cam = format!("{stem}.cam");
    if b.vfs().entry(&cam).is_none_or(|e| e.size == 0) {
        return;
    }
    let Ok(scene) = b.scene(&cam) else {
        return;
    };
    for c in scene.controllers.iter().filter(|c| c.class == "EditObjPos") {
        let Some(node) = b.node_from(path, c.target).filter(|&n| n >= first) else {
            continue;
        };
        let Ok(body) = controllers::decode(c) else {
            tracing::debug!("{cam}: undecodable {}", c.class);
            continue;
        };
        let Some(t) = body.tree() else { continue };
        let used = t.get("UseInitialLocalPos").and_then(Value::as_bool) == Some(true);
        let at = t.get("InitialLocalPos").and_then(Value::as_vec3);
        if let (true, Some(at)) = (used, at) {
            b.set_translation(node, crate::frame::point(at));
        }
    }
}

/// Adds the clickable objects of the same-stem `.cam` of `path` (if present): its
/// `Focusable3DObj` controllers whose targets are nodes of the model (a conning tower's
/// UZO, `notes/formats/cam.md`).
fn add_focusables(b: &mut ModelBuilder<'_>, path: &str) {
    let stem = path.rsplit_once('.').map_or(path, |(s, _)| s);
    let cam = format!("{stem}.cam");
    if b.vfs().entry(&cam).is_none_or(|e| e.size == 0) {
        return;
    }
    let Ok(scene) = b.scene(&cam) else {
        return;
    };
    for c in scene
        .controllers
        .iter()
        .filter(|c| c.class == "Focusable3DObj")
    {
        let Some(node) = b.node_from(path, c.target) else {
            continue;
        };
        let Ok(body) = controllers::decode(c) else {
            tracing::debug!("{cam}: undecodable {}", c.class);
            continue;
        };
        let Some(t) = body.tree() else { continue };
        b.push_focusable(Focusable {
            node,
            command: t
                .get("Command")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string(),
            tooltip: t.get("Tooltip").and_then(Value::as_i32).unwrap_or(0),
            param: t.get("Param").and_then(Value::as_i32).unwrap_or(0),
            cameras: t
                .get("CamerasList")
                .and_then(Value::as_array)
                .map(|v| v.iter().filter_map(Value::as_i32).collect())
                .unwrap_or_default(),
        });
    }
}

/// Adds the gun mounts of the unit's own `.sim` (`wpn_Cannon` controllers targeting nodes
/// of `dat_path`).
fn add_own_turrets(b: &mut ModelBuilder<'_>, dat_path: &str, sim_path: &str) {
    if !b.vfs().exists(sim_path) {
        return;
    }
    let Ok(scene) = b.scene(sim_path) else {
        return;
    };
    for c in scene.controllers.iter().filter(|c| c.class == CANNON_CLASS) {
        let Some(root) = b.node_from(dat_path, c.target) else {
            continue;
        };
        let model = b.model();
        let name = model.nodes[root].name.clone();
        let subtree = (root..model.nodes.len()).filter(|&i| model.is_descendant(i, root));
        if let Some(t) = turret_of(model, c, &name, root, subtree) {
            b.push_turret(t);
        }
    }
}

/// The turret of a `wpn_Cannon` controller on the gun rooted at `root`, its nodes looked
/// up by name among `subtree` (exactly, then ignoring case and surrounding spaces).
fn turret_of(
    model: &Model,
    c: &opensh_formats::scene::Controller,
    name: &str,
    root: usize,
    subtree: impl Iterator<Item = usize> + Clone,
) -> Option<Turret> {
    let body = controllers::decode(c).ok()?;
    let t = body.tree()?;
    let f = |k: &str| t.get(k).and_then(Value::as_f32);
    let find = |key: &str| -> Option<usize> {
        let want = t.get(key).and_then(Value::as_str)?;
        if want.trim().is_empty() {
            return None;
        }
        let mut nodes = subtree.clone();
        nodes
            .clone()
            .find(|&i| model.nodes[i].name == want)
            .or_else(|| {
                nodes.find(|&i| model.nodes[i].name.trim().eq_ignore_ascii_case(want.trim()))
            })
            .or_else(|| {
                tracing::debug!("{name}: turret node {want:?} not in the model");
                None
            })
    };
    let traverse = (
        f("obj_Turret.Traverse.min").unwrap_or(0.0),
        f("obj_Turret.Traverse.max").unwrap_or(360.0),
    );
    let elevation = (
        f("obj_Turret.Elevation.min").unwrap_or(-10.0),
        f("obj_Turret.Elevation.max").unwrap_or(45.0),
    );
    let train = find("obj_Turret.Train").unwrap_or(root);
    // A `Barrel` naming no node of the gun (a mod's renamed node): the node carrying the
    // `Fire.barrel` node below the training node (its cradle), else that node (our choice).
    let barrel = find("obj_Turret.Barrel").or_else(|| {
        let named = t
            .get("obj_Turret.Barrel")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        let fire = find("Fire.barrel").filter(|&f| named && f != train)?;
        let cradle = model.nodes[fire]
            .parent
            .filter(|&p| p != train && model.is_descendant(p, train));
        Some(cradle.unwrap_or(fire))
    });
    let aim = barrel.unwrap_or(train);
    let offsets: Vec<Vec3> = t
        .get("Fire.Muzzles")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|m| {
                    m.get("position")
                        .and_then(Value::as_vec3)
                        .map_or(Vec3::ZERO, |[x, y, z]| Vec3::new(x, y, -z))
                })
                .collect()
        })
        .unwrap_or_default();
    let fire = find("Fire.barrel")
        .filter(|&f| model.is_descendant(f, aim))
        .unwrap_or(aim);
    Some(Turret {
        name: name.to_string(),
        root,
        train,
        barrel,
        fire,
        muzzle_offsets: offsets,
        muzzles: Vec::new(),
        traverse: (traverse.0.min(traverse.1), traverse.0.max(traverse.1)),
        traverse_speed: f("obj_Turret.Traverse.speed")
            .filter(|v| *v > 0.0)
            .unwrap_or(10.0),
        elevation: (elevation.0.min(elevation.1), elevation.0.max(elevation.1)),
        elevation_speed: f("obj_Turret.Elevation.speed")
            .filter(|v| *v > 0.0)
            .unwrap_or(10.0),
    })
}

/// A `Fire.Muzzles` offset longer than this is not taken (m; our choice: the outer barrels
/// of the widest turrets sit about 4 m off the node, and a few mod entries hold tens of
/// metres).
const MAX_MUZZLE_OFFSET: f32 = 5.0;

/// Model-space transform of node `node` at rest.
pub(crate) fn node_world(model: &Model, node: usize) -> Mat4 {
    let mut m = model.nodes[node].local;
    let mut at = model.nodes[node].parent;
    while let Some(p) = at {
        m = model.nodes[p].local * m;
        at = model.nodes[p].parent.filter(|&q| q < p);
    }
    m
}

/// The muzzles of a gun at rest (model space; see [`Turret::muzzles`]): the farthest point
/// of the elevating geometry (under `aim`) along `aim`'s forward (−z) axis, through the
/// barrel node `fire` and each of `offsets` (barrel-node frame; none: one muzzle on the
/// node's axis). Without geometry (an
/// aircraft's gun dummy) the muzzles lie at the node's origin.
fn muzzles_of(model: &Model, fire: usize, aim: usize, offsets: &[Vec3]) -> Vec<Vec3> {
    let fire_world = node_world(model, fire);
    let to_fire = fire_world.inverse();
    let forward = to_fire
        .transform_vector3(node_world(model, aim).transform_vector3(Vec3::NEG_Z))
        .normalize_or_zero();
    if forward == Vec3::ZERO {
        return Vec::new();
    }
    let mut tip: Option<f32> = None;
    for p in model
        .parts
        .iter()
        .filter(|p| model.is_descendant(p.node, aim))
    {
        let m = to_fire * p.transform;
        let (lo, hi) = p.mesh.bounds;
        let corners = (0..8).map(|i| {
            Vec3::new(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            )
        });
        let points: Box<dyn Iterator<Item = Vec3>> = if p.mesh.positions.is_empty() {
            Box::new(corners)
        } else {
            Box::new(p.mesh.positions.iter().copied())
        };
        for v in points {
            let d = m.transform_point3(v).dot(forward);
            tip = Some(tip.map_or(d, |t| t.max(d)));
        }
    }
    let tip = tip.unwrap_or(0.0);
    let offsets = if offsets.is_empty() {
        &[Vec3::ZERO][..]
    } else {
        offsets
    };
    offsets
        .iter()
        .map(|&o| {
            let o = if o.length() <= MAX_MUZZLE_OFFSET {
                o
            } else {
                Vec3::ZERO
            };
            fire_world.transform_point3(o + forward * (tip - o.dot(forward)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn muzzles_sit_at_the_barrel_tip() {
        use crate::model::{MeshAsset, ModelNode, Part};
        // A body 0.85 m up turned to face aft; its barrel hangs 0.3 m in front of the
        // trunnions and reaches 2.5 m forward of its own origin (half a metre behind it).
        let body = Mat4::from_rotation_translation(
            glam::Quat::from_rotation_y(std::f32::consts::PI),
            Vec3::new(0.0, 0.85, -8.0),
        );
        let barrel_local = Mat4::from_translation(Vec3::new(0.0, 0.0, -0.3));
        let barrel_world = body * barrel_local;
        let mesh = Arc::new(MeshAsset {
            positions: vec![Vec3::new(0.0, 0.0, 0.5), Vec3::new(0.0, 0.0, -2.5)],
            bounds: (Vec3::new(0.0, 0.0, -2.5), Vec3::new(0.0, 0.0, 0.5)),
            ..MeshAsset::default()
        });
        let node = |name: &str, parent, local| ModelNode {
            name: String::from(name),
            parent,
            local,
        };
        let model = Model {
            nodes: vec![
                node("body", None, body),
                node("barrel", Some(0), barrel_local),
            ],
            parts: vec![Part {
                name: "barrel".into(),
                node: 1,
                transform: barrel_world,
                mesh,
            }],
            ..Model::default()
        };
        let tip = muzzles_of(&model, 1, 0, &[]);
        assert_eq!(tip.len(), 1);
        // Aft: the tip lies 2.8 m behind the trunnions (+z).
        assert!(
            tip[0].abs_diff_eq(Vec3::new(0.0, 0.85, -8.0 + 2.8), 1e-5),
            "{}",
            tip[0]
        );
        // Two barrels side by side; an offset tens of metres long is not taken.
        let two = muzzles_of(
            &model,
            1,
            0,
            &[Vec3::new(-0.1, 0.0, 0.0), Vec3::new(0.0, -23.0, 0.0)],
        );
        assert!(
            two[0].abs_diff_eq(Vec3::new(0.1, 0.85, -5.2), 1e-5),
            "{}",
            two[0]
        );
        assert!(two[1].abs_diff_eq(tip[0], 1e-5), "{}", two[1]);
        // No geometry (a gun dummy): the node's origin.
        let bare = Model {
            parts: Vec::new(),
            ..model
        };
        let origin = muzzles_of(&bare, 1, 0, &[]);
        assert!(
            origin[0].abs_diff_eq(Vec3::new(0.0, 0.85, -7.7), 1e-5),
            "{}",
            origin[0]
        );
    }

    const EQP: &str = "[Equipment 1]\r\nNodeName=B01\r\nLinkName=GunA\r\n\
        StartDate=19380101\r\nEndDate=19421231\r\n\
        [Equipment 2]\r\nNodeName=B01\r\nLinkName=GunB\r\nStartDate=19430101\r\nEndDate=19451231\r\n\
        [Equipment 3]\r\nNodeName=Z01\r\nLinkName=data/objects/Tower_1\r\n\
        [Equipment 4]\r\nNodeName=Z01\r\nLinkName=data/objects/Tower_2\r\nLoadout=Late\r\n\
        [Equipment 5]\r\nNodeName=M01\r\nLinkName=NULL\r\n";

    fn links(options: &UnitOptions) -> Vec<String> {
        select_equipment(EQP.as_bytes(), options)
            .into_iter()
            .map(|e| format!("{}={}", e.node, e.link))
            .collect()
    }

    #[test]
    fn dates_and_loadouts() {
        let early = UnitOptions {
            date: Some(19410601),
            ..UnitOptions::default()
        };
        assert_eq!(links(&early), ["B01=GunA", "Z01=data/objects/Tower_1"]);
        let late = UnitOptions {
            date: Some(19440101),
            loadout: Some("late".into()),
            ..UnitOptions::default()
        };
        assert_eq!(links(&late), ["B01=GunB", "Z01=data/objects/Tower_2"]);
        // No date: the last entry per node wins.
        assert_eq!(
            links(&UnitOptions::default()),
            ["B01=GunB", "Z01=data/objects/Tower_1"]
        );
    }

    #[test]
    fn fitted_entries_replace_the_dated_ones() {
        let entry = |node: &str, link: &str| EquipmentEntry {
            node: node.into(),
            link: link.into(),
        };
        let fitted = UnitOptions {
            date: Some(19410601),
            fitted: vec![
                entry("Z01", "data/objects/Tower_2"),
                entry("B01", "NULL"),
                entry("S02", "Quad"),
            ],
            ..UnitOptions::default()
        };
        assert_eq!(links(&fitted), ["Z01=data/objects/Tower_2", "S02=Quad"]);
    }
}
