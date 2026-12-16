//! The torpedoes' bubbles under water from the data (`documentation/rendering/moving-parts.md`,
//! "Torpedo launches"; notes: `notes/formats/controllers/dat-effects.md`, "Torpedo bubbles"):
//!
//! - **Eject**: each boat's `wpn_SubTorpedoSys.eject_effect` (its `.sim`) links a library
//!   node carrying the generators of the cloud a tube blows out at the shot (`@torpedo_eject`
//!   in `data/Library/TorpedoEject.dat` in all three sets).
//! - **Trail**: each torpedo's model root in `data/Library/Torpedo.dat` has a mesh-less
//!   `…_trail` child carrying the generator of the bubbles its screws leave (stock: one
//!   generator for every type; the packs: a long, dense trail for the steam types and a
//!   short, faint one for the electric types).
//!
//! Read once at load with the weapons' other effects (`crate::data_effects`): the generators
//! are registered as data effects like the rest and named here by boat and torpedo class.

use opensh_assets::AssetCache;
use opensh_assets::frame::UNIT_METRES;
use opensh_formats::container::ObjectId;
use opensh_formats::controllers::{self, Value};
use opensh_formats::scene::Scene;
use opensh_render::{DataEffect, DataEffectId};
use opensh_vfs::Vfs;

/// The boats' folders (their `.sim` files carry the torpedo system).
const BOATS: &str = "data/Submarine";
/// The libraries an eject effect's node may sit in.
const LIBRARY: &str = "data/Library";
/// The torpedoes' models.
const TORPEDOES: &str = "data/Library/Torpedo.dat";

/// Which registered effect each boat's launches and each torpedo's trail play.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TorpedoBubbles {
    /// Eject effects by the boat's model path without its extension (lower case).
    pub eject: Vec<(String, DataEffectId)>,
    /// The eject effect most boats link (a boat without its own record).
    pub eject_default: Option<DataEffectId>,
    /// Trail effects by torpedo class (its designation, lower case).
    pub trails: Vec<(String, DataEffectId)>,
}

impl TorpedoBubbles {
    /// The eject effect of a boat whose model is `model` (a virtual `.dat` path).
    pub fn eject_of(&self, model: &str) -> Option<DataEffectId> {
        let stem = model_stem(model);
        self.eject
            .iter()
            .find(|(m, _)| *m == stem)
            .map(|(_, id)| *id)
            .or(self.eject_default)
    }

    /// The trail effect of torpedo class `class`.
    pub fn trail_of(&self, class: &str) -> Option<DataEffectId> {
        self.trails
            .iter()
            .find(|(c, _)| c.eq_ignore_ascii_case(class))
            .map(|(_, id)| *id)
    }
}

/// A virtual path without its extension, lower case (`.dat` and `.sim` share it).
fn model_stem(path: &str) -> String {
    let lower = path.replace('\\', "/").to_ascii_lowercase();
    match lower.rsplit_once('.') {
        Some((stem, ext)) if !ext.contains('/') => stem.to_string(),
        _ => lower,
    }
}

/// The designation part of a torpedo root's name: the text after `_Torpedo_` (the
/// simulation's class name, `opensh_sim::weapons::load`).
fn designation(root: &str) -> Option<&str> {
    let i = root.to_ascii_lowercase().find("_torpedo_")?;
    Some(&root[i + "_torpedo_".len()..])
}

/// Registers an effect: the node of a scene, as `crate::data_effects` does for the particle
/// library's.
pub(crate) type Register<'a> =
    dyn FnMut(&mut AssetCache, &Scene, ObjectId) -> Option<DataEffectId> + 'a;

/// Reads the boats' eject links and the torpedoes' trail generators, registering each
/// effect through `register`.
pub(crate) fn read(
    vfs: &Vfs,
    cache: &mut AssetCache,
    register: &mut Register<'_>,
) -> TorpedoBubbles {
    let mut out = TorpedoBubbles::default();
    // The boats' eject links.
    let mut links: Vec<(String, ObjectId)> = Vec::new();
    for e in vfs.files_in(BOATS) {
        if !e.path.to_ascii_lowercase().ends_with(".sim") {
            continue;
        }
        let Ok(sim) = cache.scene(vfs, &e.path) else {
            continue;
        };
        let id = sim
            .controllers
            .iter()
            .filter(|c| c.class == "wpn_SubTorpedoSys")
            .filter_map(|c| controllers::decode(c).ok())
            .find_map(|b| {
                b.tree()?
                    .get("eject_effect")
                    .and_then(Value::as_id)
                    .filter(|i| !i.is_none())
            });
        if let Some(id) = id {
            links.push((model_stem(&e.path), id));
        }
    }
    let mut ids: Vec<ObjectId> = links.iter().map(|l| l.1).collect();
    ids.sort_unstable_by_key(|i| i.0);
    ids.dedup();
    let mut effects: Vec<(ObjectId, DataEffectId)> = Vec::new();
    for id in ids {
        if let Some(e) = library_node(vfs, cache, id).and_then(|s| register(cache, s.as_ref(), id))
        {
            effects.push((id, e));
        }
    }
    for (boat, link) in &links {
        if let Some((_, e)) = effects.iter().find(|(n, _)| n == link) {
            out.eject.push((boat.clone(), *e));
        }
    }
    // The link most boats share.
    out.eject_default = effects
        .iter()
        .max_by_key(|(n, _)| links.iter().filter(|(_, l)| l == n).count())
        .map(|(_, e)| *e);
    // The torpedoes' trails.
    if let Ok(dat) = cache.scene(vfs, TORPEDOES) {
        let roots: Vec<(String, ObjectId)> = dat
            .roots()
            .filter_map(|r| Some((designation(dat.name(r.id)?)?.to_ascii_lowercase(), r.id)))
            .collect();
        for (class, root) in roots {
            let Some(node) = trail_node(&dat, root) else {
                continue;
            };
            if let Some(e) = register(cache, &dat, node) {
                out.trails.push((class, e));
            }
        }
    }
    tracing::info!(
        "torpedo bubbles: {} boats' eject links ({} effects), {} torpedo trails",
        out.eject.len(),
        effects.len(),
        out.trails.len()
    );
    out
}

/// The running trails' bubble speeds in metres a second as the data has them, not in its
/// length unit (*our reading*, as the propeller wash's bubbles, `crate::prop_wash`): read in
/// the unit, the trail's bubbles shot up 2.4 m/s and the trail climbed steeply behind the
/// torpedo, where the observed trail rises slowly
/// (`notes/observed/combat/torpedo-camera.md`, 2026-12-15). The eject cloud keeps the unit
/// reading: so read it stands 2–3 m across at the mouth as observed; in m/s it was a thin
/// column.
pub(crate) fn bubble_speeds(bubbles: &TorpedoBubbles, effects: &mut [(String, DataEffect)]) {
    let mut ids: Vec<DataEffectId> = bubbles.trails.iter().map(|(_, id)| *id).collect();
    ids.sort_unstable();
    ids.dedup();
    for id in ids {
        let Some((_, e)) = effects.get_mut(usize::from(id.0)) else {
            continue;
        };
        for b in e.emitters.iter_mut().flat_map(|g| g.bitmaps.iter_mut()) {
            b.speed /= UNIT_METRES;
            b.speed_variation /= UNIT_METRES;
        }
    }
}

/// The `…_trail` node under a torpedo's root (depth first).
fn trail_node(dat: &Scene, root: ObjectId) -> Option<ObjectId> {
    let mut todo = vec![root];
    while let Some(id) = todo.pop() {
        if id != root
            && dat
                .name(id)
                .is_some_and(|n| n.to_ascii_lowercase().ends_with("_trail"))
        {
            return Some(id);
        }
        todo.extend(dat.children(id).map(|n| n.id));
    }
    None
}

/// The library scene holding node `id`: the libraries named for torpedo ejection first,
/// then the others.
fn library_node(vfs: &Vfs, cache: &mut AssetCache, id: ObjectId) -> Option<std::sync::Arc<Scene>> {
    let mut files: Vec<String> = vfs
        .files_in(LIBRARY)
        .into_iter()
        .map(|e| e.path.clone())
        .filter(|p| p.to_ascii_lowercase().ends_with(".dat"))
        .collect();
    files.sort_by_key(|p| !p.to_ascii_lowercase().contains("eject"));
    files
        .into_iter()
        .find_map(|p| cache.scene(vfs, &p).ok().filter(|s| s.node(id).is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_lookups() {
        assert_eq!(
            model_stem("data/Submarine/Boat7/Boat7.DAT"),
            "data/submarine/boat7/boat7"
        );
        assert_eq!(designation("T1_Torpedo_G7a_TI"), Some("G7a_TI"));
        assert_eq!(designation("Torpedo"), None);
        let b = TorpedoBubbles {
            eject: vec![("data/submarine/a/a".into(), DataEffectId(3))],
            eject_default: Some(DataEffectId(4)),
            trails: vec![("g7a_ti".into(), DataEffectId(5))],
        };
        assert_eq!(b.eject_of("data/Submarine/A/A.dat"), Some(DataEffectId(3)));
        assert_eq!(b.eject_of("data/Submarine/B/B.dat"), Some(DataEffectId(4)));
        assert_eq!(b.trail_of("G7a_TI"), Some(DataEffectId(5)));
        assert_eq!(b.trail_of("G7e_TII"), None);
    }
}
