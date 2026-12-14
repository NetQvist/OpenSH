//! Radar aerials that turn, on an assembled model (`documentation/rendering/moving-parts.md`,
//! "Radar aerials"; data: `notes/formats/dat/unit-assembly.md`, "Radar aerials").
//!
//! Two kinds in the data:
//!
//! - **A boat's revolving set** ([`AerialDrive::Beam`]): the sensor library
//!   ([`SENSORS_LIBRARY`]) puts a radar's `SensorData` (`SensorType` 1) with `Revolving`
//!   on the node that turns: in OAE and GWX the `<fmo_ant>` antenna under the FuMO 30, 61
//!   and 64 roots (sweep 15–25 s); no stock set revolves (their `SensorData` sits on the set's
//!   root with `Revolving` false), nor does the fixed forward GEMA. The aerial turns about its
//!   node's up axis to the simulation's beam bearing.
//! - **A ship's aerial on a keyframe loop** ([`AerialDrive::Loop`]): a node track of the
//!   unit's own `.dat` (no `AnimationObject` binds it) that stays in place and turns one full
//!   revolution back to its start: the packs' carriers' and cruisers' radar aerials (GWX 4
//!   ship models, OAE 3; 6 or 12 s a turn). Stock ships have none.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use glam::Mat4;
use opensh_formats::controllers::{self, Value};
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

use crate::anim::{NodeTrack, binding_key, node_tracks_from_scene};
use crate::model::{AssetCache, Model};
use crate::surfaces::{find_node, node_worlds};

/// The boats' sensor library (radar sets, warning receivers).
pub const SENSORS_LIBRARY: &str = "data/Library/Sensors.dat";

/// `SensorData`'s `SensorType` of a radar.
const RADAR_SENSOR: i32 = 1;

/// A track turns a full revolution when the angles between its keys add up to at least
/// this (radians; *our threshold*: the data's loops run a full 360°).
const FULL_TURN: f32 = 1.9 * std::f32::consts::PI;
/// … and ends within this of its start (radians), or within its largest step between keys
/// (GWX's cruiser loop stops 6° short of the full turn: the wrap reads as one more step).
const CLOSED: f32 = 0.05;
/// … and its position keys stay within this (m).
const IN_PLACE: f32 = 0.01;

/// What turns an aerial.
#[derive(Debug, Clone, PartialEq)]
pub enum AerialDrive {
    /// The unit's radar beam: a relative bearing (radians, clockwise from the bow) about
    /// the node's up axis.
    Beam,
    /// The node's own keyframe track, looped.
    Loop {
        /// The track (engine frame; time 0 = rest).
        track: Box<NodeTrack>,
        /// One revolution (s).
        period: f32,
    },
}

/// A turning aerial of a model.
#[derive(Debug, Clone, PartialEq)]
pub struct Aerial {
    /// The node that turns, its subtree with it (index into [`Model::nodes`]).
    pub node: usize,
    /// Model-space rest transform of the node's parent.
    pub parent: Mat4,
    /// Model-space rest transform of the node.
    pub rest: Mat4,
    /// What turns it.
    pub drive: AerialDrive,
}

impl Aerial {
    /// The model-space motion (applied on the left of the subtree's rest transforms) at
    /// `value`: the beam's relative bearing (radians) for [`AerialDrive::Beam`], seconds for
    /// [`AerialDrive::Loop`] (wrapped on the period).
    pub fn transform(&self, value: f64) -> Mat4 {
        match &self.drive {
            AerialDrive::Beam => {
                // Clockwise seen from above: a negative turn about the node's up axis.
                self.rest * Mat4::from_rotation_y(-value as f32) * self.rest.inverse()
            }
            AerialDrive::Loop { track, period } => {
                let t = value.rem_euclid(f64::from(period.max(1e-3)));
                let rest = track.local_at(0.0);
                self.parent * track.local_at(t) * rest.inverse() * self.parent.inverse()
            }
        }
    }
}

/// The turning aerials of the model of `dat_path` (assembled as `model`): its own looping
/// node tracks and the revolving radar sets mounted on it.
pub fn radar_aerials(
    vfs: &Vfs,
    cache: &mut AssetCache,
    dat_path: &str,
    model: &Model,
) -> Vec<Aerial> {
    let loops = match cache.scene(vfs, dat_path) {
        Ok(scene) => node_tracks_from_scene(&scene, dat_path)
            .into_iter()
            .filter_map(|t| full_turn(&t).map(|period| (t, period)))
            .collect(),
        Err(e) => {
            tracing::debug!("{dat_path}: {e}");
            Vec::new()
        }
    };
    let sets = library_sets(vfs, cache);
    aerials_of(model, loops, &sets)
}

/// The sensor library's revolving sets per data set (the roots), read once per process:
/// the library file is larger than a cache's scene cap once parsed, so every model
/// loaded parsed it again (14 MB read and parsed per ship model on the mod packs).
fn library_sets(vfs: &Vfs, cache: &mut AssetCache) -> Arc<Vec<(String, String)>> {
    /// The revolving sets (model, sensor) of one data set.
    type Sets = Arc<Vec<(String, String)>>;
    static SETS: Mutex<Option<HashMap<String, Sets>>> = Mutex::new(None);
    let key = crate::textures::data_key(vfs);
    if let Some(sets) = SETS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .get(&key)
    {
        return sets.clone();
    }
    let sets = Arc::new(match cache.scene(vfs, SENSORS_LIBRARY) {
        Ok(scene) => revolving_sets(&scene),
        Err(_) => Vec::new(),
    });
    SETS.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .entry(key)
        .or_insert(sets)
        .clone()
}

/// [`radar_aerials`] from the model's looping tracks (with their periods) and the library's
/// revolving sets (`(set root, turning node)` names).
pub fn aerials_of(
    model: &Model,
    loops: Vec<(NodeTrack, f32)>,
    sets: &[(String, String)],
) -> Vec<Aerial> {
    let worlds = node_worlds(model);
    let make = |node: usize, drive| {
        let parent = model.nodes[node]
            .parent
            .and_then(|p| worlds.get(p))
            .copied()
            .unwrap_or(Mat4::IDENTITY);
        Aerial {
            node,
            parent,
            rest: worlds[node],
            drive,
        }
    };
    let mut out: Vec<Aerial> = Vec::new();
    for (track, period) in loops {
        if let Some(node) = find_node(model, &track.node) {
            out.push(make(
                node,
                AerialDrive::Loop {
                    track: Box::new(track),
                    period,
                },
            ));
        }
    }
    let key = |n: &str| binding_key(n).to_ascii_lowercase();
    for (root, aerial) in sets {
        let (root, aerial) = (key(root), key(aerial));
        for (i, n) in model.nodes.iter().enumerate() {
            let under_set = || {
                let mut at = n.parent;
                while let Some(p) = at {
                    if key(&model.nodes[p].name) == root {
                        return true;
                    }
                    at = model.nodes[p].parent.filter(|&q| q < p);
                }
                false
            };
            // The set's root itself turns when the data puts the flag there.
            let named = key(&n.name) == aerial && (aerial == root || under_set());
            if named && !out.iter().any(|a| a.node == i) {
                out.push(make(i, AerialDrive::Beam));
            }
        }
    }
    out
}

/// The library's revolving radar sets: `(set root name, turning node name)` of every radar
/// `SensorData` with `Revolving` set, in file order.
pub fn revolving_sets(scene: &Scene) -> Vec<(String, String)> {
    scene
        .controllers
        .iter()
        .filter(|c| c.class == "SensorData")
        .filter_map(|c| {
            let body = controllers::decode(c).ok()?;
            let t = body.tree()?;
            let radar = t.get("SensorType").and_then(Value::as_i32) == Some(RADAR_SENSOR);
            let revolving = t.get("Revolving").and_then(Value::as_bool) == Some(true);
            if !(radar && revolving) {
                return None;
            }
            let node = scene.node(c.target)?;
            let mut root = node;
            while let Some(p) = scene.node(root.parent) {
                root = p;
            }
            Some((
                scene.name(root.id)?.trim().to_string(),
                scene.name(node.id)?.trim().to_string(),
            ))
        })
        .collect()
}

/// The period (s) of a track that turns its node one full revolution in place and back to
/// its start, `None` for any other track (a depth-charge drop, a door).
pub fn full_turn(track: &NodeTrack) -> Option<f32> {
    let period = track.end_time();
    if period <= 0.0 || track.rotations.len() < 2 {
        return None;
    }
    let p0 = track.positions.first().map(|k| k.value);
    if let Some(p0) = p0
        && track
            .positions
            .iter()
            .any(|k| k.value.distance(p0) > IN_PLACE)
    {
        return None;
    }
    let steps = track
        .rotations
        .windows(2)
        .map(|w| w[0].value.angle_between(w[1].value));
    let (travelled, widest) = steps.fold((0.0f32, 0.0f32), |(t, w), s| (t + s, w.max(s)));
    let (first, last) = (track.rotations[0].value, track.rotations.last()?.value);
    let gap = first.angle_between(last);
    (travelled >= FULL_TURN && gap <= CLOSED.max(widest)).then_some(period)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anim::Key;
    use crate::model::ModelNode;
    use glam::{Quat, Vec3};

    fn spin(seconds: f32, keys: usize) -> NodeTrack {
        let mut t = NodeTrack::new("RadarSK");
        t.positions = (0..keys)
            .map(|i| Key {
                time: seconds * i as f32 / (keys - 1) as f32,
                value: Vec3::new(1.0, 3.0, 2.0),
            })
            .collect();
        t.rotations = (0..keys)
            .map(|i| Key {
                time: seconds * i as f32 / (keys - 1) as f32,
                value: Quat::from_rotation_y(std::f32::consts::TAU * i as f32 / (keys - 1) as f32),
            })
            .collect();
        t
    }

    #[test]
    fn a_full_turn_in_place_loops_and_a_drop_does_not() {
        assert_eq!(full_turn(&spin(12.0, 7)), Some(12.0));
        // A turn that stops one small step short still loops.
        let mut short = spin(6.0, 7);
        short.rotations[6].value = Quat::from_rotation_y(-0.105);
        assert_eq!(full_turn(&short), Some(6.0));
        // A drop: the position moves.
        let mut drop = spin(2.0, 7);
        drop.positions[6].value.y -= 1.0;
        assert_eq!(full_turn(&drop), None);
        // A half turn that stays there (a door) is no loop.
        let mut half = NodeTrack::new("door");
        half.rotations = vec![
            Key {
                time: 0.0,
                value: Quat::IDENTITY,
            },
            Key {
                time: 5.0,
                value: Quat::from_rotation_y(1.5),
            },
        ];
        assert_eq!(full_turn(&half), None);
    }

    fn node(name: &str, parent: Option<usize>, local: Mat4) -> ModelNode {
        ModelNode {
            name: name.into(),
            parent,
            local,
        }
    }

    #[test]
    fn a_revolving_set_turns_its_aerial_clockwise_about_its_axis() {
        let model = Model {
            nodes: vec![
                node("hull", None, Mat4::IDENTITY),
                node(
                    "FuMO30",
                    Some(0),
                    Mat4::from_translation(Vec3::new(-1.2, 5.0, -1.5)),
                ),
                node("<fmo_ant>", Some(1), Mat4::IDENTITY),
                node("<fmo_ant>", Some(0), Mat4::IDENTITY),
            ],
            ..Model::default()
        };
        let sets = [("FuMO30".to_string(), "<fmo_ant>".to_string())];
        let a = aerials_of(&model, Vec::new(), &sets);
        // Only the one under the set's root.
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].node, 2);
        // Beam 90° to starboard: a point ahead of the axis swings to starboard (+x).
        let ahead = Vec3::new(-1.2, 5.0, -2.5);
        let p = a[0]
            .transform(std::f64::consts::FRAC_PI_2)
            .transform_point3(ahead);
        assert!((p - Vec3::new(-0.2, 5.0, -1.5)).length() < 1e-5, "{p}");
    }

    #[test]
    fn a_looping_aerial_returns_after_its_period() {
        let model = Model {
            nodes: vec![
                node("hull", None, Mat4::IDENTITY),
                node(
                    "RadarSK",
                    Some(0),
                    Mat4::from_translation(Vec3::new(1.0, 3.0, 2.0)),
                ),
            ],
            ..Model::default()
        };
        let mut track = spin(12.0, 7);
        track.rest_translation = Vec3::new(1.0, 3.0, 2.0);
        let a = aerials_of(&model, vec![(track, 12.0)], &[]);
        assert_eq!(a.len(), 1);
        let p = Vec3::new(1.0, 3.0, 1.0);
        let at = |t: f64| a[0].transform(t).transform_point3(p);
        assert!((at(0.0) - p).length() < 1e-4);
        assert!((at(12.0) - p).length() < 1e-3);
        assert!((at(3.0) - p).length() > 1.0, "a quarter turn moves it");
    }
}
