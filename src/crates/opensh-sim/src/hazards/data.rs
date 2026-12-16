//! What the data says about lifeboats (OAE and GWX; stock has none), read from the files
//! (`notes/content/units/library.md`, "Hazard models"; `documentation/simulation/hazards.md`,
//! "Hazards and aftermath"):
//!
//! - A ship that carries lifeboats has one `Lifeboat<size>_NN` node in its `.val` with a
//!   `WaterInteraction` that, once the node is under water, creates a group of the
//!   lifeboat library `Main_dummyLB.dat` (`Small`, `Medium`, `MMedium`, `Large`, `Vlarge`
//!   `_Main_Local_Dummy`). A group has one `deep_NN` child per launch slot; each slot puts
//!   out the boats its `reference` node creates (two: rafts and a rowing boat of
//!   `LifeBoat&Debris.dat`).
//! - A raft drifts by its `LB_Mover*` node's position track: OAE and GWX 325 m over
//!   7200 s for the first raft, GWX 540 m over 7200 s for the second.

use opensh_formats::container::ObjectId;
use opensh_formats::controllers::{self, ControllerBody, TrackKeys};
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

/// The lifeboat groups' library.
pub const LIFEBOAT_GROUPS: &str = "data/Library/Main_dummyLB.dat";
/// The lifeboat models' library.
pub const LIFEBOAT_LIBRARY: &str = "data/Library/LifeBoat&Debris.dat";
/// The lifeboat models (variants 0, 1 and 2: two rafts and the rowing boat) whose movers
/// set their drift.
pub const RAFTS: [&str; 3] = ["Dmy_Raft01", "Dmy_Raft02", "Dummy_Rowboat"];

/// One raft's drift from its mover's track: distance (m) over `time` (s).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RaftDrift {
    /// Distance covered over the track (horizontal, m).
    pub distance: f64,
    /// The track's length (s).
    pub time: f64,
}

impl RaftDrift {
    /// Speed (m/s).
    pub fn speed(&self) -> f64 {
        if self.time > 0.0 {
            self.distance / self.time
        } else {
            0.0
        }
    }
}

/// The library file at `path`, parsed once for every reader (`opensh_assets::shared::scene`).
fn scene(vfs: &Vfs, path: &str) -> Option<std::sync::Arc<Scene>> {
    opensh_assets::shared::scene(vfs, path).ok()
}

/// Boats a group of [`LIFEBOAT_GROUPS`] puts out, by the group's root id: its `deep_*`
/// slots × the boats one slot creates (the `WaterInteraction`s on the `reference*`
/// nodes over the `Dummy_World_LB*` slots of the file).
pub fn group_boats(vfs: &Vfs) -> Vec<(ObjectId, u32)> {
    let Some(s) = scene(vfs, LIFEBOAT_GROUPS) else {
        return Vec::new();
    };
    let name = |id: ObjectId| s.name(id).unwrap_or("").to_ascii_lowercase();
    let slots_total = s
        .nodes
        .iter()
        .filter(|n| name(n.id).starts_with("dummy_world_lb"))
        .count();
    let refs = s
        .controllers
        .iter()
        .filter(|c| c.class == "WaterInteraction" && name(c.target).starts_with("reference"))
        .count();
    if slots_total == 0 || refs == 0 {
        return Vec::new();
    }
    let per_slot = (refs as f64 / slots_total as f64).round().max(1.0) as u32;
    s.nodes
        .iter()
        .filter(|n| name(n.id).ends_with("_main_local_dummy"))
        .map(|root| {
            let slots = s
                .nodes
                .iter()
                .filter(|n| n.parent == root.id && name(n.id).starts_with("deep_"))
                .count() as u32;
            (root.id, slots * per_slot)
        })
        .filter(|(_, n)| *n > 0)
        .collect()
}

/// The lifeboats a ship's `.val` (bytes) launches: the group its `Lifeboat*` node's
/// `WaterInteraction` creates, looked up in `groups` ([`group_boats`]).
pub fn ship_boats(val: &[u8], groups: &[(ObjectId, u32)]) -> Option<u32> {
    let s = Scene::parse(val).ok()?;
    s.controllers
        .iter()
        .filter(|c| c.class == "WaterInteraction")
        .filter(|c| {
            s.name(c.target)
                .is_some_and(|n| n.to_ascii_lowercase().starts_with("lifeboat"))
        })
        .find_map(|c| {
            let t = crate::guns::data::tree(c)?;
            let id = t.get("CreateObject")?.as_id()?;
            groups.iter().find(|g| g.0 == id).map(|g| g.1)
        })
}

/// Lifeboats per ship model: `(model path in lower case, boats)` for every ship `.val` of
/// the data that launches some (the model's `.dat` beside it), sorted.
pub fn lifeboats_by_model(vfs: &Vfs) -> Vec<(String, u32)> {
    let groups = group_boats(vfs);
    if groups.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<(String, u32)> = vfs
        .files_with_extension("val")
        .into_iter()
        .filter_map(|e| {
            let bytes = vfs.read(&e.path).ok()?;
            if !opensh_formats::search::contains_ignore_case(&bytes, b"lifeboat") {
                return None;
            }
            let n = ship_boats(&bytes, &groups)?;
            let stem = e.path.strip_suffix(".val").unwrap_or(&e.path);
            Some((format!("{stem}.dat").to_ascii_lowercase(), n))
        })
        .collect();
    out.sort();
    out
}

/// The drift of each raft of [`RAFTS`] (default where the library or a mover is missing),
/// [`LIFEBOAT_LIBRARY`] read once.
pub fn raft_drifts(vfs: &Vfs) -> [RaftDrift; 3] {
    let Some(s) = scene(vfs, LIFEBOAT_LIBRARY) else {
        return [RaftDrift::default(); 3];
    };
    RAFTS.map(|raft| raft_drift(&s, raft).unwrap_or_default())
}

/// The drift of raft `raft` ([`RAFTS`]): the position track of the `LB_Mover*` node under
/// it in the library scene `s`.
fn raft_drift(s: &Scene, raft: &str) -> Option<RaftDrift> {
    let root = s
        .nodes
        .iter()
        .find(|n| s.name(n.id).is_some_and(|m| m.eq_ignore_ascii_case(raft)))?;
    let mover = s.nodes.iter().find(|n| {
        n.parent == root.id
            && s.name(n.id)
                .is_some_and(|m| m.to_ascii_lowercase().starts_with("lb_mover"))
    })?;
    // The node's transform track, then the position track on that one.
    let transform = s
        .controllers
        .iter()
        .find(|c| c.target == mover.id && c.class.is_empty() && c.sub == 4)?;
    s.controllers
        .iter()
        .filter(|c| c.target == transform.id)
        .find_map(|c| match controllers::decode(c) {
            Ok(ControllerBody::Track(t)) => match t.keys {
                TrackKeys::Position(keys) => {
                    let (a, b) = (keys.first()?, keys.last()?);
                    let d = [b.position[0] - a.position[0], b.position[2] - a.position[2]];
                    Some(RaftDrift {
                        distance: f64::from(d[0].hypot(d[1])),
                        time: f64::from(b.time - a.time),
                    })
                }
                _ => None,
            },
            _ => None,
        })
}
