//! Unit assembly: a unit's model plus the equipment its `.eqp` mounts
//! (`notes/formats/eqp.md`; `notes/formats/dat/unit-assembly.md`, "Assembling a unit"). A model stored standing above
//! its waterline (its hull's wake node above the origin: the type II, the XXI) is lowered
//! onto it ([`waterline_lift`]; `notes/formats/dat/unit-assembly.md`, "The waterline").
//!
//! Each `[Equipment N]` entry mounts `LinkName` on the mount point named
//! `cfg#<NodeName>_…`; an entry fills every still-free mount point of its name (the mod packs
//! repeat one name across a group of nodes, e.g. all main turrets). A `data/objects/<name>` link mounts all roots of that `.dat`; any other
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
//! "Periscope masts"). The `SNK` mount point is equipment like any other: by its dates the
//! VII and IX carry the casing's cover there, then the snorkel lying along the casing
//! (`crate::masts::snorkel_mast`).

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
    AssetCache, Extensible, Focusable, Funnel, Model, ModelBuilder, MountPoint, SharedIndexes,
    Turret, shared_cell,
};

/// The controller class of a gun mount (`notes/formats/sim/weapons.md`, `wpn_Cannon`).
const CANNON_CLASS: &str = "wpn_Cannon";
/// The controller that names the model left where a gun is destroyed.
const REMAINS_CLASS: &str = "ObjectRemains";

/// Which equipment variant to assemble.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnitOptions {
    /// Date `YYYYMMDD`; entries whose window excludes it are skipped. `None` = ignore dates
    /// (if several entries target one node, the last one wins).
    pub date: Option<u32>,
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
    /// Mount the wreck model of each library gun beside it ([`Turret::wreck`]; drawn only
    /// once the mount is destroyed). Off for a model drawn on its own (the viewer).
    pub wrecks: bool,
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

/// One `[Equipment N]` entry of the base set with its dates ([`dated_entries`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatedEntry {
    /// Model to mount.
    pub link: String,
    /// `StartDate` (`YYYYMMDD`), if any.
    pub start: Option<i64>,
    /// `EndDate` (`YYYYMMDD`), if any.
    pub end: Option<i64>,
}

impl DatedEntry {
    /// Whether the entry is mounted on date `date` (`YYYYMMDD`), as [`select_equipment`]
    /// decides it.
    pub fn holds(&self, date: u32) -> bool {
        let d = i64::from(date);
        self.start.is_none_or(|s| d >= s) && self.end.is_none_or(|e| d <= e)
    }
}

/// The base set's entries (no `Loadout` label) of mount point `node` in an `.eqp`, in file
/// order, with their dates.
pub fn dated_entries(eqp: &[u8], node: &str) -> Vec<DatedEntry> {
    let ini = Ini::parse(eqp, Comments::Inline);
    ini.sections
        .iter()
        .filter(|s| s.get("Loadout").is_none())
        .filter(|s| {
            s.get("NodeName")
                .is_some_and(|n| n.eq_ignore_ascii_case(node))
        })
        .filter_map(|s| {
            Some(DatedEntry {
                link: s.get("LinkName")?.to_string(),
                start: s.get("StartDate").and_then(parse_i64),
                end: s.get("EndDate").and_then(parse_i64),
            })
        })
        .collect()
}

/// The days (`YYYYMMDD` codes, ascending) from which an `.eqp` can mount something else than
/// the day before: its entries' `StartDate`s and the codes after their `EndDate`s, in every
/// loadout. Between two of them [`select_equipment`] chooses alike (it compares the codes, so
/// one after a month's end serves).
pub fn equipment_days(eqp: &[u8]) -> Vec<u32> {
    let ini = Ini::parse(eqp, Comments::Inline);
    let mut days: Vec<u32> = ini
        .sections
        .iter()
        .flat_map(|s| {
            let date = |key: &str| s.get(key).and_then(parse_i64);
            [date("StartDate"), date("EndDate").map(|d| d + 1)]
        })
        .flatten()
        .filter_map(|d| u32::try_from(d).ok())
        .collect();
    days.sort_unstable();
    days.dedup();
    days
}

fn select_pass(ini: &Ini, options: &UnitOptions, labelled: bool, chosen: &mut Vec<EquipmentEntry>) {
    for section in &ini.sections {
        let (Some(node), Some(link)) = (section.get("NodeName"), section.get("LinkName")) else {
            continue;
        };
        if node.is_empty() || node.eq_ignore_ascii_case("NULL") {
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
    /// ASCII-lower-case clip (`AnimationObject`) name → the first file (in path order)
    /// holding a clip of that name.
    clip_file: HashMap<String, u32>,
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
        let mut clip_file = HashMap::new();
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
            for c in scene
                .controllers
                .iter()
                .filter(|c| c.class == controllers::ANIMATION_OBJECT_CLASS)
            {
                if let Ok(controllers::ControllerBody::AnimationObject(a)) = controllers::decode(c)
                {
                    clip_file.entry(a.name.to_ascii_lowercase()).or_insert(file);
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
            clip_file,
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

    /// The first library file (in path order) holding a clip named `name` (ASCII case
    /// ignored): a gun crew's clip shared by several crew libraries.
    pub fn clip_file(&self, name: &str) -> Option<&str> {
        self.clip_file
            .get(&name.to_ascii_lowercase())
            .map(|&f| &*self.files[f as usize])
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
    let sim_path = vfs
        .companion(dat_path, "sim")
        .unwrap_or_else(|| opensh_vfs::sibling(dat_path, "sim"));
    add_funnels(&mut b, dat_path, &sim_path);
    add_sinking_piece(&mut b, dat_path);
    add_own_turrets(&mut b, dat_path, &sim_path);
    add_extensibles(&mut b, dat_path);
    add_focusables(&mut b, dat_path);
    add_camera_positions(&mut b, dat_path, 0);
    add_fitting_placements(&mut b, dat_path);
    let Some(eqp_path) = vfs.companion(dat_path, "eqp") else {
        return Ok(with_muzzles(b.finish()));
    };
    let mut pending = select_equipment(&vfs.read(&eqp_path)?, options);
    let mut used_mounts: Vec<usize> = Vec::new();
    loop {
        let before = pending.len();
        let mut still = Vec::new();
        for entry in pending {
            let free = free_mounts(b.mount_points(), &used_mounts, &entry.node);
            if free.is_empty() {
                still.push(entry);
                continue;
            }
            for index in free {
                used_mounts.push(index);
                if let Err(e) = mount_link(&mut b, &entry.link, index, options.wrecks) {
                    tracing::warn!("{eqp_path}: {}: {e}", entry.node);
                }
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

/// Whether a mount point called `mount` is one an entry for `node` fills: named
/// `cfg#<node>_…` or exactly `cfg#<node>` (case-insensitive).
fn mount_matches(mount: &str, node: &str) -> bool {
    let n = mount.to_lowercase();
    let node = node.to_lowercase();
    n == format!("cfg#{node}") || n.starts_with(&format!("cfg#{node}_"))
}

/// The indices of every mount point not in `used` that an entry for `node` fills
/// ([`mount_matches`]). The mod packs repeat one name across a group of nodes (all main
/// turrets), so an entry fills all of them.
fn free_mounts(mounts: &[MountPoint], used: &[usize], node: &str) -> Vec<usize> {
    mounts
        .iter()
        .enumerate()
        .filter(|(i, m)| !used.contains(i) && mount_matches(&m.name, node))
        .map(|(i, _)| i)
        .collect()
}

/// How many mount points of the unit's own model (`scene`, its `.dat`) an entry for `node`
/// fills: the nodes whose name [`mount_matches`], the same rule [`load_unit`] mounts by. A
/// repeated name makes that many mounts (GWX's four main turrets under one name), so the
/// simulation fits as many guns. 0 when the model has none (a mount a conning tower brings).
pub fn mount_count(scene: &opensh_formats::scene::Scene, node: &str) -> usize {
    scene
        .nodes
        .iter()
        .filter(|n| {
            scene
                .name(n.id)
                .is_some_and(|name| mount_matches(name, node))
        })
        .count()
}

/// The mount-point nodes of the unit's own model (`scene`, its `.dat`) an entry for `node`
/// fills ([`mount_count`] counts them), in the model's order: the n-th copy of a repeated
/// entry stands on the n-th. A unit's own `obj_Turret` controllers (`.sim`) name them as
/// their target.
pub fn mount_nodes(scene: &opensh_formats::scene::Scene, node: &str) -> Vec<ObjectId> {
    scene
        .nodes
        .iter()
        .filter(|n| {
            scene
                .name(n.id)
                .is_some_and(|name| mount_matches(name, node))
        })
        .map(|n| n.id)
        .collect()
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

/// Notes the model piece the same-stem `.zon`'s `SinkingEffects` controller sits on
/// ([`Model::sinking_piece`]).
fn add_sinking_piece(b: &mut ModelBuilder<'_>, dat_path: &str) {
    let Some(zon) = opensh_vfs::sibling_of(dat_path, "dat", "zon")
        .and_then(|_| b.vfs().companion(dat_path, "zon"))
    else {
        return;
    };
    let Ok(scene) = crate::shared::unit_scene(b.vfs(), &zon) else {
        return;
    };
    let node = scene
        .controllers
        .iter()
        .filter(|c| c.class == "SinkingEffects")
        .find_map(|c| b.node_from(dat_path, c.target));
    b.set_sinking_piece(node);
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
            Some(b) => Vec3::new(
                (b.min.x + b.max.x) * 0.5,
                b.max.y,
                (b.min.z + b.max.z) * 0.5,
            ),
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
fn mount_link(
    b: &mut ModelBuilder<'_>,
    link: &str,
    mount: usize,
    wrecks: bool,
) -> Result<(), String> {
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
            if wrecks {
                add_library_wreck(b, &path, node, mount);
            }
            add_extensibles(b, &path);
            Ok(())
        }
        None => Err(format!("link {link} not found in data/Library")),
    }
}

pub mod gun_zones;
mod parts;
#[cfg(test)]
mod tests;

pub(crate) use parts::*;
