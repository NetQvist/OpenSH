//! Placed figures (`#[ignore]`; group `real_placed_figures`; `notes/formats/locations.md`,
//! "Locations/*.dat — placement files"; `documentation/rendering/animation.md`, "Vertex
//! morphs"): every location file's placements are resolved to library pieces (printed per
//! location by source file stem and piece; the ones that resolve to none are printed with
//! the instance's name and its target), and every morphing or figure part of a placed
//! piece and of a playable boat is listed with the motion source our loader resolves for
//! it. Parts without one keep their stored ("rest") shape and are printed with location,
//! piece and node.
//!
//! Motion sources: the file's own morph track on the part's mesh (`PartMorph::own`), a
//! fitting's hold loop (`fittings::fitting_rigs`), a deck figure's clip body
//! (`deck_crew::deck_figures`), a tower gun crew's clip (`tower_crew::tower_crews`) and a
//! ship gun crew's clip (`morph::gun_crews`, the figures a gun's file places on its crew
//! dummies). Fittings, deck figures and tower crews exist on unit models only; a placed
//! piece has its own track or a gun crew's clip.
//!
//! Rest kinds printed: a morph node (`MeshAnimation`/`SynchroMesh`) without a track; a mesh
//! whose file carries a morph track on it while its node has no morph controller (the
//! loader builds no morph for it); a mesh named like a figure (`<P_…>`, `Body…`) with no
//! morph controller.
//!
//! `real_placed_figures_gun_crews`: every gun crew manager (`MngExtAnim`) of the model
//! folders, its gun built alone: the figures it binds, or why it binds none (no clip list,
//! no `ExtAnimCtl` of the gun names a listed clip, no figure placed under the linked
//! dummies). A manager with a list, a link and a placed figure must bind one.
//!
//! Run: `cargo test -p opensh-assets --release --test it real_placed_figures -- --ignored
//! --nocapture` with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use glam::Mat4;
use opensh_assets::anim::binding_key;
use opensh_assets::morph::{is_morph_class, own_track};
use opensh_assets::{AssetCache, Model, ModelBuilder, UnitOptions, load_unit};
use opensh_formats::container::ObjectId;
use opensh_formats::ini::{Comments, Ini};
use opensh_formats::scene::Scene;
use opensh_testkit::par_sets;
use opensh_vfs::Vfs;

/// The placement files' folder.
const LOCATIONS: &str = "data/Terrain/Locations";

/// What moves a part, as our loader resolves it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Source {
    /// The file's own morph track, looped.
    Own,
    /// A fitting's hold loop (the boat's flag).
    Fitting,
    /// A deck figure's clip body.
    Deck,
    /// A tower gun crew's clip.
    Tower,
    /// A ship gun crew's clip at its gun's elevation.
    Gun,
    /// A morph node without any source.
    Rest,
    /// The file has a morph track on the mesh, but the node has no morph controller.
    TrackIgnored,
    /// Named like a figure, no morph controller, no track.
    StaticFigure,
}

impl Source {
    fn moves(self) -> bool {
        matches!(
            self,
            Source::Own | Source::Fitting | Source::Deck | Source::Tower | Source::Gun
        )
    }

    fn label(self) -> &'static str {
        match self {
            Source::Own => "own loop",
            Source::Fitting => "fitting",
            Source::Deck => "deck clip",
            Source::Tower => "tower clip",
            Source::Gun => "gun crew clip",
            Source::Rest => "morph node without a track",
            Source::TrackIgnored => "track on the mesh, node without a morph controller",
            Source::StaticFigure => "figure-named mesh without a morph controller",
        }
    }
}

/// A library file built once: its model, scene, node ids → model nodes, and the morphing
/// parts its guns' crews drive.
struct Kit {
    model: Model,
    gun_parts: HashSet<usize>,
    scene: Arc<Scene>,
    nodes: HashMap<ObjectId, usize>,
    ids: HashMap<usize, ObjectId>,
}

fn build_kit(vfs: &Vfs, cache: &mut AssetCache, path: &str) -> Option<Kit> {
    let mut b = ModelBuilder::new(vfs, cache);
    b.set_geometry_only(true);
    b.add_file(path, Mat4::IDENTITY).ok()?;
    let scene = b.scene(path).ok()?;
    let nodes: HashMap<ObjectId, usize> = scene
        .nodes
        .iter()
        .filter_map(|n| Some((n.id, b.node_from(path, n.id)?)))
        .collect();
    let ids = nodes.iter().map(|(&id, &n)| (n, id)).collect();
    let mut model = b.finish();
    let gun_parts = gun_crew_parts(vfs, cache, &mut model);
    Some(Kit {
        model,
        gun_parts,
        scene,
        nodes,
        ids,
    })
}

/// A node name that reads as a figure: `<P_…>` / `_P_…_` (the packs' and library figures)
/// or `Body…` (the crew bodies).
fn figure_named(name: &str) -> bool {
    let n = binding_key(name)
        .trim_matches(|c| c == '_' || c == '<' || c == '>')
        .to_ascii_lowercase();
    n.starts_with("p_") || n.starts_with("body")
}

/// The morphing and figure parts below model node `piece` of a library file, with their
/// source.
fn piece_parts(kit: &Kit, piece: usize) -> Vec<(String, Source)> {
    let m = &kit.model;
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for (i, pm) in m
        .morphs
        .iter()
        .enumerate()
        .filter(|(_, pm)| m.is_descendant(pm.node, piece))
    {
        if seen.insert(pm.node) {
            let source = if kit.gun_parts.contains(&i) {
                Source::Gun
            } else if pm.own.is_some() {
                Source::Own
            } else {
                Source::Rest
            };
            out.push((m.nodes[pm.node].name.clone(), source));
        }
    }
    for part in m.parts.iter().filter(|p| m.is_descendant(p.node, piece)) {
        if !seen.insert(part.node) {
            continue;
        }
        let name = &m.nodes[part.node].name;
        let node = kit.ids.get(&part.node).and_then(|&id| kit.scene.node(id));
        let morph_class = node.is_some_and(|n| {
            kit.scene
                .controllers_of(n.id)
                .any(|c| is_morph_class(&c.class))
        });
        let track =
            node.is_some_and(|n| !n.mesh.is_none() && own_track(&kit.scene, n.mesh).is_some());
        if track && !morph_class {
            out.push((name.clone(), Source::TrackIgnored));
        } else if figure_named(name) && !morph_class {
            out.push((name.clone(), Source::StaticFigure));
        }
    }
    out
}

/// The morphing parts of `model` its guns' crews drive (`morph::gun_crews`).
fn gun_crew_parts(vfs: &Vfs, cache: &mut AssetCache, model: &mut Model) -> HashSet<usize> {
    opensh_assets::morph::gun_crews(vfs, cache, model)
        .iter()
        .flat_map(|c| c.bodies.iter().map(|b| b.0))
        .collect()
}

fn stem(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.rsplit_once('.').map_or(file, |(s, _)| s)
}

/// The playable boats' unit models: submarine folders whose `.cfg` says
/// `HumanPlayable=YES` (as `real_crew`).
fn playable_boats(vfs: &Vfs) -> Vec<String> {
    vfs.files_in("data/Submarine")
        .into_iter()
        .filter(|e| {
            let parts: Vec<&str> = e.path.split('/').collect();
            e.extension() == "dat"
                && parts.len() == 4
                && parts[3].to_lowercase() == format!("{}.dat", parts[2].to_lowercase())
        })
        .map(|e| e.path.clone())
        .filter(|p| {
            let cfg = format!("{}.cfg", p.rsplit_once('.').map_or(p.as_str(), |(s, _)| s));
            vfs.read(&cfg).is_ok_and(|b| {
                Ini::parse(&b, Comments::Inline).sections.iter().any(|s| {
                    s.get("HumanPlayable")
                        .is_some_and(|v| v.trim().eq_ignore_ascii_case("YES"))
                })
            })
        })
        .collect()
}

/// Per set: placements, the placed parts per source, the boats' parts per source.
#[derive(Debug, Default)]
struct Survey {
    locations: usize,
    placed: usize,
    unresolved: usize,
    no_node: usize,
    /// Source → (distinct library parts, placed parts).
    pieces: BTreeMap<Source, (usize, usize)>,
    /// Source → boat parts.
    boats: BTreeMap<Source, usize>,
}

#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_placed_figures_motion_sources() {
    let results = par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let mut s = Survey::default();
        let index = opensh_assets::unit::library_index(vfs, &mut cache);
        let mut kits: HashMap<String, Option<Kit>> = HashMap::new();
        let mut pieces: HashMap<(String, ObjectId), Vec<(String, Source)>> = HashMap::new();
        let mut distinct: HashSet<(String, String, String)> = HashSet::new();
        let mut files: Vec<String> = vfs
            .files_in(LOCATIONS)
            .into_iter()
            .filter(|e| e.extension() == "dat" && !e.path[LOCATIONS.len() + 1..].contains('/'))
            .map(|e| e.path.clone())
            .collect();
        files.sort();
        for path in &files {
            let loc = stem(path);
            let scene = match cache.scene(vfs, path) {
                Ok(scene) => scene,
                Err(e) => {
                    println!("{set} {loc}: does not parse: {e}");
                    continue;
                }
            };
            s.locations += 1;
            let (mut placed, mut unresolved, mut no_node) = (0, 0, 0);
            // File stem → piece name → placements.
            let mut counts: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
            // (file stem, piece, node, source) → placements, for the parts that do not move.
            let mut rest: BTreeMap<(String, String, String, Source), usize> = BTreeMap::new();
            let mut own = 0;
            // Placements that resolve to no library piece: (instance name, target, why).
            let mut missing: Vec<(String, String, String)> = Vec::new();
            let target_of = |id: ObjectId| {
                index
                    .name_of(id)
                    .map_or_else(|| format!("{:016X}", id.0), str::to_string)
            };
            for inst in &scene.instances {
                let Some(file) = index.file_of(inst.target) else {
                    unresolved += 1;
                    missing.push((
                        scene.name(inst.id).unwrap_or("-").to_string(),
                        target_of(inst.target),
                        "no library file has the target node".into(),
                    ));
                    continue;
                };
                let kit = kits
                    .entry(file.to_string())
                    .or_insert_with(|| build_kit(vfs, &mut cache, file));
                let Some((kit, node)) = kit
                    .as_ref()
                    .and_then(|k| Some((k, *k.nodes.get(&inst.target)?)))
                else {
                    no_node += 1;
                    missing.push((
                        scene.name(inst.id).unwrap_or("-").to_string(),
                        target_of(inst.target),
                        format!("{}: no model node built", stem(file)),
                    ));
                    continue;
                };
                placed += 1;
                let piece = index.name_of(inst.target).unwrap_or("?").to_string();
                let file_stem = stem(file).to_string();
                *counts
                    .entry(file_stem.clone())
                    .or_default()
                    .entry(piece.clone())
                    .or_default() += 1;
                let parts = pieces
                    .entry((file.to_string(), inst.target))
                    .or_insert_with(|| piece_parts(kit, node));
                for (name, source) in parts.iter() {
                    let e = s.pieces.entry(*source).or_default();
                    e.1 += 1;
                    if distinct.insert((file_stem.clone(), piece.clone(), name.clone())) {
                        e.0 += 1;
                    }
                    if source.moves() {
                        own += 1;
                    } else {
                        *rest
                            .entry((file_stem.clone(), piece.clone(), name.clone(), *source))
                            .or_default() += 1;
                    }
                }
            }
            s.placed += placed;
            s.unresolved += unresolved;
            s.no_node += no_node;
            let listing: Vec<String> = counts
                .iter()
                .map(|(file, by_piece)| {
                    let total: usize = by_piece.values().sum();
                    let mut top: Vec<(&String, &usize)> = by_piece.iter().collect();
                    top.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
                    let shown: Vec<String> = top
                        .iter()
                        .take(6)
                        .map(|(p, n)| format!("{p}×{n}"))
                        .collect();
                    let more = top.len().saturating_sub(6);
                    let more = if more > 0 {
                        format!(", +{more} more")
                    } else {
                        String::new()
                    };
                    format!("{file} {total} ({}{more})", shown.join(", "))
                })
                .collect();
            println!(
                "{set} {loc}: {placed} placed, {unresolved} unresolved, {no_node} without a \
                 model node; figure parts with their own loop {own}; {}",
                listing.join("; ")
            );
            for (name, target, why) in &missing {
                println!("{set}   unresolved {loc}: instance {name} -> {target} ({why})");
            }
            for ((file, piece, node, source), n) in &rest {
                println!(
                    "{set}   rest {loc}: {file}/{piece} {node} ({}) ×{n}",
                    source.label()
                );
            }
        }

        // The playable boats.
        let options = UnitOptions {
            geometry_only: true,
            ..UnitOptions::default()
        };
        for path in playable_boats(vfs) {
            let boat = stem(&path).to_string();
            let mut model = load_unit(vfs, &mut cache, &path, &options)
                .unwrap_or_else(|e| panic!("{set} {boat}: {e}"));
            let fittings = opensh_assets::fittings::fitting_rigs(vfs, &mut cache, &model);
            let deck = opensh_assets::deck_crew::deck_figures(vfs, &mut cache, &model);
            let towers = opensh_assets::tower_crew::tower_crews(vfs, &mut cache, &model);
            let guns = gun_crew_parts(vfs, &mut cache, &mut model);
            let mut seen = HashSet::new();
            let mut parts: Vec<(String, Source)> = Vec::new();
            for (i, pm) in model.morphs.iter().enumerate() {
                seen.insert(pm.node);
                let source = if deck.iter().any(|f| {
                    f.clips
                        .iter()
                        .any(|c| c.body.as_ref().is_some_and(|b| b.0 == i))
                }) {
                    Source::Deck
                } else if fittings.iter().any(|r| r.waves.iter().any(|w| w.part == i)) {
                    Source::Fitting
                } else if towers.iter().any(|t| t.part == i) {
                    Source::Tower
                } else if guns.contains(&i) {
                    Source::Gun
                } else if pm.own.is_some() {
                    Source::Own
                } else {
                    Source::Rest
                };
                parts.push((model.nodes[pm.node].name.clone(), source));
            }
            for p in &model.parts {
                let name = &model.nodes[p.node].name;
                if seen.insert(p.node) && figure_named(name) {
                    parts.push((name.clone(), Source::StaticFigure));
                }
            }
            let mut by: BTreeMap<Source, usize> = BTreeMap::new();
            for (_, source) in &parts {
                *by.entry(*source).or_default() += 1;
                *s.boats.entry(*source).or_default() += 1;
            }
            let by: Vec<String> = by
                .iter()
                .map(|(k, n)| format!("{} {n}", k.label()))
                .collect();
            let by = if by.is_empty() {
                "no morphing or figure parts".to_string()
            } else {
                by.join(", ")
            };
            println!("{set} boat {boat}: {by}");
            for (name, source) in parts.iter().filter(|(_, s)| !s.moves()) {
                println!("{set}   rest boat {boat}: {name} ({})", source.label());
            }
        }
        (set, s)
    });
    for (set, s) in results {
        let pieces: Vec<String> = s
            .pieces
            .iter()
            .map(|(k, (d, n))| format!("{} {d} parts / {n} placed", k.label()))
            .collect();
        let boats: Vec<String> = s
            .boats
            .iter()
            .map(|(k, n)| format!("{} {n}", k.label()))
            .collect();
        println!(
            "{set}: {} location files, {} placements resolved, {} unresolved, {} without a \
             model node; placed figure parts: {}; boat parts: {}",
            s.locations,
            s.placed,
            s.unresolved,
            s.no_node,
            if pieces.is_empty() {
                "none".to_string()
            } else {
                pieces.join(", ")
            },
            if boats.is_empty() {
                "none".to_string()
            } else {
                boats.join(", ")
            }
        );
        assert!(s.locations > 0 && s.placed > 0, "{set}: nothing placed");
    }
}

/// The model folders searched for gun crew managers.
const MODEL_FOLDERS: [&str; 5] = [
    "data/Library",
    "data/Sea",
    "data/Submarine",
    "data/Air",
    "data/Land",
];

/// Why a gun crew manager binds no figure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Unbound {
    /// The manager lists no clip.
    NoList,
    /// No `ExtAnimCtl` of the gun names a listed clip.
    NoLink,
    /// No crew figure is placed under the linked dummies (no placement, or its figure is in
    /// no library file).
    NoFigure,
    /// Linked and placed, yet nothing bound: a fault of ours.
    Fault,
}

impl Unbound {
    fn label(self) -> &'static str {
        match self {
            Unbound::NoList => "no clip list",
            Unbound::NoLink => "no ExtAnimCtl of the gun names a listed clip",
            Unbound::NoFigure => "no crew figure placed under the linked dummies",
            Unbound::Fault => "linked and placed, but nothing bound",
        }
    }
}

#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_placed_figures_gun_crews() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let _ = opensh_assets::unit::library_index(vfs, &mut cache);
        let mut files: Vec<String> = MODEL_FOLDERS
            .iter()
            .flat_map(|dir| vfs.files_in(dir))
            .filter(|e| e.extension() == "dat")
            .map(|e| e.path.clone())
            .collect();
        files.sort();
        files.dedup();
        let (mut managers, mut bound, mut figures, mut bodies, mut headgear) = (0, 0, 0, 0, 0);
        let mut unbound: BTreeMap<Unbound, Vec<String>> = BTreeMap::new();
        for path in &files {
            let has = vfs
                .read(path)
                .is_ok_and(|b| b.windows(10).any(|w| w == b"MngExtAnim"));
            if !has {
                continue;
            }
            let Ok(scene) = cache.scene_once(vfs, path) else {
                continue;
            };
            let guns: Vec<ObjectId> = scene
                .controllers
                .iter()
                .filter(|c| c.class == opensh_assets::anim::MANAGER_CLASS)
                .map(|c| c.target)
                .collect();
            for gun in guns {
                managers += 1;
                let name = format!("{}/{}", stem(path), scene.name(gun).unwrap_or("?"));
                let mut b = ModelBuilder::new(vfs, &mut cache);
                b.set_geometry_only(true);
                b.add_node(path, gun, Mat4::IDENTITY)
                    .unwrap_or_else(|e| panic!("{set} {name}: {e}"));
                let mut model = b.finish();
                let manager = model
                    .ext_managers
                    .iter()
                    .find(|m| m.node == 0)
                    .cloned()
                    .unwrap_or_else(|| panic!("{set} {name}: the manager is not read"));
                let crews = opensh_assets::morph::gun_crews(vfs, &mut cache, &mut model);
                if !crews.is_empty() {
                    bound += 1;
                    figures += crews.len();
                    bodies += crews.iter().map(|c| c.bodies.len()).sum::<usize>();
                    headgear += crews.iter().filter(|c| c.binding.is_some()).count();
                    // Where the gun's and the dummy's ranges agree (all of the data's), the
                    // range's ends are the clip's first and last keys.
                    for c in crews.iter().filter(|c| c.driver == c.range) {
                        let (lo, hi) = (c.time_at(c.range.min), c.time_at(c.range.max));
                        assert!(
                            lo == 0.0 && (hi - c.clip.duration()).abs() < 1e-9,
                            "{set} {name}: the range does not span the clip {}",
                            c.clip.name
                        );
                    }
                    continue;
                }
                let placed = model.morphs.iter().any(|pm| {
                    manager
                        .links
                        .iter()
                        .any(|l| model.is_descendant(pm.node, l.node))
                });
                let why = if manager.clips.is_empty() {
                    Unbound::NoList
                } else if manager.links.is_empty() {
                    Unbound::NoLink
                } else if !placed {
                    Unbound::NoFigure
                } else {
                    Unbound::Fault
                };
                unbound.entry(why).or_default().push(name);
            }
        }
        println!(
            "{set}: {managers} gun crew managers, {bound} bind {figures} figures ({bodies} \
             bodies, {headgear} with headgear)"
        );
        for (why, guns) in &unbound {
            println!(
                "{set}   {} {}: {}",
                guns.len(),
                why.label(),
                guns.join(", ")
            );
        }
        assert!(bound > 0, "{set}: no gun crew binds");
        assert!(
            !unbound.contains_key(&Unbound::Fault),
            "{set}: {:?}",
            unbound.get(&Unbound::Fault)
        );
    });
}
