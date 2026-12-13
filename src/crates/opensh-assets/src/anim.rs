//! Keyframe animation clips and model poses (`notes/formats/anm.md`, `notes/formats/controllers/README.md`;
//! design: `documentation/rendering/animation.md`).
//!
//! A [`Clip`] is one `AnimationObject` of a `.anm` or `.dat` file: per driven node a
//! [`NodeTrack`] (position and rotation keys around a pivot) and, kept for later, vertex-morph
//! tracks ([`MorphClipTrack`], not played yet). Everything is converted to the engine frame
//! here (through [`crate::frame`]), so sampling is plain `glam` math.
//!
//! - **Time**: key times are `f32` seconds as stored (Likely seconds: the gun clips span 2 s
//!   and every track of all three data sets starts at 0). Sampling takes `f64` seconds and is
//!   a pure function of its inputs (ADR 0013); a clip runs from 0 to [`Clip::duration`].
//! - **Interpolation**: positions linear, rotations spherical-linear (shortest arc). Before the
//!   first key the first value holds, after the last key the last one. Nothing in the data
//!   implies other curves (no tangents are stored).
//! - **Local transform** of a driven node: `pre · T(position) · R(rotation) · post`, where
//!   `pre` and `post` come from the transform track's twelve leading floats (`anm.md`: post =
//!   the node's pivot, pre = the inverse of the parent's pivot). At the rest values this
//!   reproduces the node's stored transform (stock 39 of 39 tracks whose node is in the same
//!   file; Likely for the meaning of the two pivots).
//! - **Binding** to a model ([`ClipBinding`], built by [`crate::ModelBuilder`]): driven node
//!   names match model node names with the angle-bracket rule of [`binding_key`], searched in
//!   the subtree of the node whose `ExtAnimCtl` names the clip.
//! - **Pose**: [`Pose`] holds every model node's local and model-space transform; apply
//!   bindings at a time, compose, read part transforms.

use std::collections::HashMap;
use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use opensh_formats::container::ObjectId;
use opensh_formats::controllers::{
    self, ControllerBody, MorphFrames, MorphKey, Track, TrackKeys, TransformTrack,
};
use opensh_formats::scene::Scene;

use crate::frame;
use crate::model::Model;

/// Controller class that names the clip played on its target node (`notes/formats/controllers/README.md`).
pub const DRIVER_CLASS: &str = "ExtAnimCtl";

/// One key of a track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Key<T> {
    /// Time in seconds (as stored, Likely seconds).
    pub time: f32,
    /// Value in the engine frame.
    pub value: T,
}

/// The keyframed transform of one node.
#[derive(Debug, Clone, PartialEq)]
pub struct NodeTrack {
    /// Name of the driven node as the `AnimationObject` gives it (see [`binding_key`]).
    pub node: String,
    /// Flag byte of the transform track's kind word (meaning Unknown).
    pub flags: u8,
    /// Applied before the animated transform: the inverse of the parent's pivot (Likely).
    pub pre: Mat4,
    /// Applied after the animated transform: the node's pivot (Likely).
    pub post: Mat4,
    /// Translation when there are no position keys (engine metres).
    pub rest_translation: Vec3,
    /// Rotation when there are no rotation keys.
    pub rest_rotation: Quat,
    /// Position keys, sorted by time.
    pub positions: Vec<Key<Vec3>>,
    /// Rotation keys, sorted by time.
    pub rotations: Vec<Key<Quat>>,
}

impl NodeTrack {
    /// A track without pivots or keys (rest = identity).
    pub fn new(node: impl Into<String>) -> Self {
        NodeTrack {
            node: node.into(),
            flags: 0,
            pre: Mat4::IDENTITY,
            post: Mat4::IDENTITY,
            rest_translation: Vec3::ZERO,
            rest_rotation: Quat::IDENTITY,
            positions: Vec::new(),
            rotations: Vec::new(),
        }
    }

    /// Translation at `t` seconds.
    pub fn translation_at(&self, t: f64) -> Vec3 {
        sample(&self.positions, t, self.rest_translation, Vec3::lerp)
    }

    /// Rotation at `t` seconds.
    pub fn rotation_at(&self, t: f64) -> Quat {
        sample(&self.rotations, t, self.rest_rotation, Quat::slerp)
    }

    /// The node's local transform (relative to its parent node, engine frame) at `t`.
    pub fn local_at(&self, t: f64) -> Mat4 {
        self.pre
            * Mat4::from_rotation_translation(self.rotation_at(t), self.translation_at(t))
            * self.post
    }

    /// The local transform at the rest values (the transform track's own translation and
    /// angles), which equals the node's stored transform in the data checked.
    pub fn rest_local(&self) -> Mat4 {
        self.pre
            * Mat4::from_rotation_translation(self.rest_rotation, self.rest_translation)
            * self.post
    }

    /// Last key time (0 without keys).
    pub fn end_time(&self) -> f32 {
        let last = |t: Option<f32>| t.unwrap_or(0.0);
        last(self.positions.last().map(|k| k.time)).max(last(self.rotations.last().map(|k| k.time)))
    }
}

/// A vertex-morph track (kind 5). Parsed and kept; **playback is deferred**: the packed
/// per-vertex data is not decoded yet (`anm.md`, open questions).
#[derive(Debug, Clone, PartialEq)]
pub struct MorphClipTrack {
    /// Name of the driven (mesh) node.
    pub node: String,
    /// (time, frame index) keys, sorted by time.
    pub keys: Vec<MorphKey>,
    /// Number of frames (`None` when the frame block does not follow the size rule).
    pub frame_count: Option<usize>,
    /// Vertices per frame (`None` as above).
    pub vertex_count: Option<u32>,
}

/// A named animation: one `AnimationObject` with its tracks.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    /// Animation name.
    pub name: String,
    /// Virtual path of the file it comes from.
    pub source: String,
    /// Node transform tracks.
    pub tracks: Vec<NodeTrack>,
    /// Vertex-morph tracks (not played yet).
    pub morphs: Vec<MorphClipTrack>,
    /// Bindings whose track controller is missing or not a transform/morph track
    /// (node names; a few mod files).
    pub unresolved: Vec<String>,
}

impl Clip {
    /// Length in seconds: the last key time over all tracks (keys start at 0).
    pub fn duration(&self) -> f64 {
        let nodes = self.tracks.iter().map(NodeTrack::end_time);
        let morphs = self
            .morphs
            .iter()
            .filter_map(|m| m.keys.last().map(|k| k.time));
        f64::from(nodes.chain(morphs).fold(0.0, f32::max))
    }

    /// Local transforms of all tracks at `t` (same order as [`Clip::tracks`]).
    pub fn sample(&self, t: f64) -> Vec<Mat4> {
        self.tracks.iter().map(|tr| tr.local_at(t)).collect()
    }

    /// Maps a running time onto the clip: wrapped into `0..duration` for [`Wrap::Loop`],
    /// clamped for [`Wrap::Clamp`].
    pub fn time(&self, t: f64, wrap: Wrap) -> f64 {
        wrap.apply(t, self.duration())
    }
}

/// How time beyond the clip's end is treated. The data has no loop flag we can read
/// (`anm.md`: the kind-word flag bits are Unknown), so the caller chooses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Wrap {
    /// Repeat from the start.
    #[default]
    Loop,
    /// Hold the first/last pose.
    Clamp,
}

impl Wrap {
    /// Maps a running time `t` onto `0..=duration` (0 for an empty clip or a non-finite `t`).
    pub fn apply(self, t: f64, duration: f64) -> f64 {
        if duration <= 0.0 || !t.is_finite() {
            return 0.0;
        }
        match self {
            Wrap::Loop => t.rem_euclid(duration),
            Wrap::Clamp => t.clamp(0.0, duration),
        }
    }
}

/// The value range of an `ExtAnimCtl` (`MinValue`, `MaxValue`): the controlling quantity
/// (gun elevation in degrees for `…_vert` clips, bearing 0–360 for `…_oriz`) mapped linearly
/// onto the clip, `min` at time 0 and `max` at the end (Likely: the rest pose of the elevation
/// clips sits at `min` degrees and the last key at `max` degrees).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Driver {
    /// Value at time 0.
    pub min: f32,
    /// Value at the clip's end.
    pub max: f32,
}

impl Driver {
    /// Clip time for a controlling `value` (clamped to the range).
    pub fn time_for(&self, value: f32, clip: &Clip) -> f64 {
        let span = f64::from(self.max) - f64::from(self.min);
        if span == 0.0 {
            return 0.0;
        }
        let f = ((f64::from(value) - f64::from(self.min)) / span).clamp(0.0, 1.0);
        f * clip.duration()
    }
}

/// A clip bound to the nodes of a [`Model`].
#[derive(Debug, Clone, PartialEq)]
pub struct ClipBinding {
    /// The clip.
    pub clip: Arc<Clip>,
    /// Model node whose subtree was searched (the `ExtAnimCtl` target, or a file root).
    pub root: usize,
    /// Per [`Clip::tracks`] entry: the driven model node, if found.
    pub targets: Vec<Option<usize>>,
    /// Per track: correction applied on the left so the rest pose reproduces the model's
    /// stored node transform exactly (identity where the pivot rule holds).
    pub adjust: Vec<Mat4>,
    /// The `ExtAnimCtl` value range, if a controller names this clip.
    pub driver: Option<Driver>,
}

impl ClipBinding {
    /// Binds `clip` to the nodes below `root` (inclusive). `None` if no track finds its node.
    pub fn new(
        model: &Model,
        clip: Arc<Clip>,
        root: usize,
        driver: Option<Driver>,
    ) -> Option<Self> {
        let below: Vec<usize> = (root..model.nodes.len())
            .filter(|&i| model.is_descendant(i, root))
            .collect();
        let find = |name: &str| {
            let key = binding_key(name);
            below
                .iter()
                .copied()
                .find(|&i| binding_key(&model.nodes[i].name).eq_ignore_ascii_case(key))
        };
        let targets: Vec<Option<usize>> = clip.tracks.iter().map(|t| find(&t.node)).collect();
        if targets.iter().all(Option::is_none) {
            return None;
        }
        let adjust = clip
            .tracks
            .iter()
            .zip(&targets)
            .map(|(track, target)| match target {
                Some(i) => adjustment(model.nodes[*i].local, track.rest_local()),
                None => Mat4::IDENTITY,
            })
            .collect();
        Some(ClipBinding {
            clip,
            root,
            targets,
            adjust,
            driver,
        })
    }

    /// Number of tracks that found their node.
    pub fn bound_count(&self) -> usize {
        self.targets.iter().flatten().count()
    }
}

/// `stored · rest⁻¹`, snapped to the identity when the two agree (the usual case).
fn adjustment(stored: Mat4, rest: Mat4) -> Mat4 {
    if stored.abs_diff_eq(rest, 1e-4 * stored.w_axis.length().max(1.0)) {
        Mat4::IDENTITY
    } else {
        stored * rest.inverse()
    }
}

/// Local and model-space transforms of every node of a model.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pose {
    local: Vec<Mat4>,
    world: Vec<Mat4>,
}

impl Pose {
    /// The model's rest pose, composed.
    pub fn new(model: &Model) -> Self {
        let mut pose = Pose::default();
        pose.reset(model);
        pose
    }

    /// Back to the rest pose (composed).
    pub fn reset(&mut self, model: &Model) {
        self.local.clear();
        self.local.extend(model.nodes.iter().map(|n| n.local));
        self.compose(model);
    }

    /// Sets the local transforms of the nodes `binding` drives to its clip at `t` seconds
    /// (call [`Pose::compose`] afterwards).
    pub fn apply(&mut self, binding: &ClipBinding, t: f64) {
        for ((track, target), adjust) in binding
            .clip
            .tracks
            .iter()
            .zip(&binding.targets)
            .zip(&binding.adjust)
        {
            if let Some(&i) = target.as_ref()
                && let Some(local) = self.local.get_mut(i)
            {
                *local = *adjust * track.local_at(t);
            }
        }
    }

    /// Sets one node's local transform (call [`Pose::compose`] afterwards); ignored for an
    /// index outside the model.
    pub fn set_local(&mut self, node: usize, local: Mat4) {
        if let Some(l) = self.local.get_mut(node) {
            *l = local;
        }
    }

    /// The local transform of a node, if it exists.
    pub fn local(&self, node: usize) -> Option<Mat4> {
        self.local.get(node).copied()
    }

    /// Recomputes model-space transforms from the local ones (parents precede children in
    /// [`Model::nodes`]).
    pub fn compose(&mut self, model: &Model) {
        self.world.clear();
        for (i, node) in model.nodes.iter().enumerate() {
            let local = self.local.get(i).copied().unwrap_or(node.local);
            let world = match node.parent {
                Some(p) if p < i => self.world[p] * local,
                _ => local,
            };
            self.world.push(world);
        }
    }

    /// Model-space transform of every node.
    pub fn world(&self) -> &[Mat4] {
        &self.world
    }

    /// Model-space transform of each part, in [`Model::parts`] order.
    pub fn part_transforms<'a>(&'a self, model: &'a Model) -> impl Iterator<Item = Mat4> + 'a {
        model
            .parts
            .iter()
            .map(|p| self.world.get(p.node).copied().unwrap_or(p.transform))
    }
}

/// The name a node is bound by: the text inside `<…>` if the name has angle brackets
/// (animated nodes are named like `<Body>` or `<Body>105`, `anm.md`), else the name;
/// surrounding blanks trimmed. Compare case-insensitively.
pub fn binding_key(name: &str) -> &str {
    let n = name.trim();
    match (n.find('<'), n.find('>')) {
        (Some(a), Some(b)) if a < b => n[a + 1..b].trim(),
        _ => n,
    }
}

/// Every clip (`AnimationObject`) of a parsed `.anm` or `.dat` file, in file order. Bodies
/// that do not decode are logged and skipped; bindings without a usable track are listed in
/// [`Clip::unresolved`].
pub fn clips_from_scene(scene: &Scene, source: &str) -> Vec<Clip> {
    let mut objects = Vec::new();
    let mut tracks: HashMap<ObjectId, Track> = HashMap::new();
    // Transform track id → its position/rotation key tracks.
    let mut keys_of: HashMap<ObjectId, Vec<ObjectId>> = HashMap::new();
    for c in &scene.controllers {
        let is_track = c.class.is_empty() || controllers::TRACK_SUBTYPES.contains(&c.sub);
        if c.class != controllers::ANIMATION_OBJECT_CLASS && !is_track {
            continue;
        }
        match controllers::decode(c) {
            Ok(ControllerBody::AnimationObject(a)) => objects.push(a),
            Ok(ControllerBody::Track(t)) => {
                if matches!(t.keys, TrackKeys::Position(_) | TrackKeys::Rotation(_)) {
                    keys_of.entry(c.target).or_default().push(c.id);
                }
                tracks.insert(c.id, t);
            }
            Ok(_) => {}
            Err(e) => tracing::debug!("{source}: controller {:?}: {e}", c.id),
        }
    }
    objects
        .into_iter()
        .map(|a| {
            let mut clip = Clip {
                name: a.name,
                source: source.to_string(),
                tracks: Vec::new(),
                morphs: Vec::new(),
                unresolved: Vec::new(),
            };
            for b in a.bindings {
                let keys = keys_of.get(&b.track).map_or(&[][..], Vec::as_slice);
                let keys = keys.iter().filter_map(|id| tracks.get(id));
                match tracks.get(&b.track).map(|t| &t.keys) {
                    Some(TrackKeys::Transform(x)) => {
                        let flags = tracks[&b.track].flags;
                        clip.tracks.push(node_track(b.node, flags, x, keys));
                    }
                    Some(TrackKeys::Morph(m)) => {
                        let mut keys = m.keys.clone();
                        keys.sort_by(|a, b| a.time.total_cmp(&b.time));
                        let (frame_count, vertex_count) = match &m.frames {
                            MorphFrames::Frames {
                                vertex_count,
                                frames,
                            } => (Some(frames.len()), Some(*vertex_count)),
                            MorphFrames::Raw(_) => (None, None),
                        };
                        clip.morphs.push(MorphClipTrack {
                            node: b.node,
                            keys,
                            frame_count,
                            vertex_count,
                        });
                    }
                    _ => clip.unresolved.push(b.node),
                }
            }
            clip
        })
        .collect()
}

/// The node tracks of a `.dat` that no `AnimationObject` binds: a transform track whose
/// target is a node of the scene itself, with its position/rotation key tracks (the
/// torpedo-tube doors, `notes/formats/anm.md`, "Tracks on nodes"). Each is named after the
/// node it targets; in file order. Undecodable bodies are logged and skipped.
pub fn node_tracks_from_scene(scene: &Scene, source: &str) -> Vec<NodeTrack> {
    let names: HashMap<ObjectId, &str> = scene
        .nodes
        .iter()
        .filter_map(|n| scene.names.get(&n.id).map(|s| (n.id, s.as_str())))
        .collect();
    let mut transforms: Vec<(ObjectId, &str, Track)> = Vec::new();
    let mut keys: HashMap<ObjectId, Vec<Track>> = HashMap::new();
    for c in &scene.controllers {
        if !(c.class.is_empty() || controllers::TRACK_SUBTYPES.contains(&c.sub))
            || c.class == controllers::ANIMATION_OBJECT_CLASS
        {
            continue;
        }
        match controllers::decode(c) {
            Ok(ControllerBody::Track(t)) => match t.keys {
                TrackKeys::Transform(_) => {
                    if let Some(name) = names.get(&c.target) {
                        transforms.push((c.id, name, t));
                    }
                }
                TrackKeys::Position(_) | TrackKeys::Rotation(_) => {
                    keys.entry(c.target).or_default().push(t);
                }
                _ => {}
            },
            Ok(_) => {}
            Err(e) => tracing::debug!("{source}: controller {:?}: {e}", c.id),
        }
    }
    transforms
        .into_iter()
        .filter_map(|(id, name, t)| {
            let TrackKeys::Transform(x) = &t.keys else {
                return None;
            };
            let k = keys.get(&id).map_or(&[][..], Vec::as_slice);
            Some(node_track(name.to_string(), t.flags, x, k.iter()))
        })
        .collect()
}

/// Builds a node track from a transform track and its key tracks (engine frame).
fn node_track<'a>(
    node: String,
    flags: u8,
    x: &TransformTrack,
    key_tracks: impl Iterator<Item = &'a Track>,
) -> NodeTrack {
    let u = x.unknown;
    let mut track = NodeTrack {
        node,
        flags,
        pre: frame::local_transform([u[6], u[7], u[8]], [u[9], u[10], u[11]]),
        post: frame::local_transform([u[0], u[1], u[2]], [u[3], u[4], u[5]]),
        rest_translation: frame::point(x.translation),
        rest_rotation: frame::euler_rotation(x.rotation),
        positions: Vec::new(),
        rotations: Vec::new(),
    };
    for t in key_tracks {
        match &t.keys {
            TrackKeys::Position(keys) => track.positions.extend(
                keys.iter()
                    .filter(|k| k.time.is_finite() && k.position.iter().all(|v| v.is_finite()))
                    .map(|k| Key {
                        time: k.time,
                        value: frame::point(k.position),
                    }),
            ),
            TrackKeys::Rotation(keys) => {
                track
                    .rotations
                    .extend(keys.iter().filter(|k| k.time.is_finite()).map(|k| Key {
                        time: k.time,
                        value: frame::rotation_key(k.rotation),
                    }))
            }
            _ => {}
        }
    }
    // A few mod tracks have non-increasing times (`anm.md`); a stable sort keeps file order
    // for equal times.
    track.positions.sort_by(|a, b| a.time.total_cmp(&b.time));
    track.rotations.sort_by(|a, b| a.time.total_cmp(&b.time));
    track
}

/// Samples sorted keys at `t`: `rest` without keys, held before the first and after the last
/// key, interpolated with `mix` in between.
fn sample<T: Copy>(keys: &[Key<T>], t: f64, rest: T, mix: impl Fn(T, T, f32) -> T) -> T {
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return rest;
    };
    if t.is_nan() || t < f64::from(first.time) {
        return first.value;
    }
    if t >= f64::from(last.time) {
        return last.value;
    }
    // First key strictly after t; 1..len because t is inside (first, last).
    let next = keys.partition_point(|k| f64::from(k.time) <= t);
    let (a, b) = (keys[next - 1], keys[next]);
    let span = f64::from(b.time) - f64::from(a.time);
    if span <= 0.0 {
        return b.value;
    }
    mix(a.value, b.value, ((t - f64::from(a.time)) / span) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ModelNode, Part};
    use std::f32::consts::{FRAC_PI_2, PI};

    fn key<T>(time: f32, value: T) -> Key<T> {
        Key { time, value }
    }

    fn close(a: Mat4, b: Mat4) -> bool {
        a.abs_diff_eq(b, 1e-5)
    }

    #[test]
    fn linear_positions_and_holds() {
        let mut t = NodeTrack::new("n");
        t.rest_translation = Vec3::splat(9.0);
        assert_eq!(t.translation_at(0.3), Vec3::splat(9.0), "no keys: rest");
        t.positions = vec![key(1.0, Vec3::ZERO), key(3.0, Vec3::new(4.0, 0.0, -2.0))];
        assert_eq!(t.translation_at(0.0), Vec3::ZERO, "before the first key");
        assert_eq!(t.translation_at(2.0), Vec3::new(2.0, 0.0, -1.0));
        assert_eq!(
            t.translation_at(3.5),
            Vec3::new(4.0, 0.0, -2.0),
            "after the last"
        );
        assert_eq!(t.translation_at(f64::NAN), Vec3::ZERO);
        // Equal times: the later key wins from that time on.
        t.positions.insert(1, key(1.0, Vec3::X));
        assert_eq!(t.translation_at(1.0), Vec3::X);
    }

    #[test]
    fn slerp_rotations_take_the_short_arc() {
        let mut t = NodeTrack::new("n");
        t.rotations = vec![
            key(0.0, Quat::IDENTITY),
            key(1.0, Quat::from_rotation_y(FRAC_PI_2)),
            // 180° stored with the opposite sign: still the 90° arc onwards, no spin back.
            key(2.0, -Quat::from_rotation_y(PI)),
        ];
        let half = t.rotation_at(0.5);
        // Compare by |dot| (glam's angle_between uses an approximate acos).
        let near = |a: Quat, b: Quat| a.dot(b).abs() > 1.0 - 1e-6;
        assert!(near(half, Quat::from_rotation_y(FRAC_PI_2 / 2.0)), "{half}");
        let later = t.rotation_at(1.5);
        assert!(near(later, Quat::from_rotation_y(0.75 * PI)), "{later}");
    }

    #[test]
    fn pivots_wrap_the_animated_transform() {
        let mut t = NodeTrack::new("n");
        t.pre = Mat4::from_translation(Vec3::new(0.0, -1.0, 0.0));
        t.post = Mat4::from_translation(Vec3::new(2.0, 0.0, 0.0));
        t.rotations = vec![
            key(0.0, Quat::IDENTITY),
            key(1.0, Quat::from_rotation_y(PI)),
        ];
        // The pivot point (post origin) rotates about the animated frame's origin.
        let p = t.local_at(1.0).transform_point3(Vec3::ZERO);
        assert!(p.abs_diff_eq(Vec3::new(-2.0, -1.0, 0.0), 1e-5), "{p}");
        assert!(close(t.rest_local(), t.pre * t.post));
    }

    fn clip(tracks: Vec<NodeTrack>) -> Arc<Clip> {
        Arc::new(Clip {
            name: "c".into(),
            source: "test".into(),
            tracks,
            morphs: vec![],
            unresolved: vec![],
        })
    }

    #[test]
    fn duration_and_wrap() {
        let mut t = NodeTrack::new("n");
        t.positions = vec![key(0.0, Vec3::ZERO), key(2.0, Vec3::X)];
        let c = clip(vec![t]);
        assert_eq!(c.duration(), 2.0);
        assert_eq!(c.time(5.0, Wrap::Loop), 1.0);
        assert_eq!(c.time(-0.5, Wrap::Loop), 1.5);
        assert_eq!(c.time(5.0, Wrap::Clamp), 2.0);
        let d = Driver {
            min: -10.0,
            max: 60.0,
        };
        assert_eq!(d.time_for(-10.0, &c), 0.0);
        assert_eq!(d.time_for(25.0, &c), 1.0);
        assert_eq!(d.time_for(90.0, &c), 2.0);
        assert_eq!(c.sample(1.0)[0].w_axis.x, 0.5);
    }

    #[test]
    fn binding_keys() {
        assert_eq!(binding_key("<Body> "), "Body");
        assert_eq!(binding_key("<Body>105_DM"), "Body");
        assert_eq!(binding_key(" plain "), "plain");
        assert_eq!(binding_key("a>b<"), "a>b<");
    }

    /// root → arm (bracketed name, animated) → hand (part); plus an unrelated root.
    fn model() -> Model {
        let node = |name: &str, parent, local| ModelNode {
            name: name.into(),
            parent,
            local,
        };
        let arm_local = Mat4::from_translation(Vec3::new(0.0, 1.0, 0.0));
        let hand_local = Mat4::from_translation(Vec3::new(1.0, 0.0, 0.0));
        let mut m = Model {
            nodes: vec![
                node("root", None, Mat4::IDENTITY),
                node("<Arm> ", Some(0), arm_local),
                node("hand", Some(1), hand_local),
                node("<Arm>", None, Mat4::IDENTITY),
            ],
            ..Model::default()
        };
        m.parts.push(Part {
            name: "hand".into(),
            node: 2,
            transform: arm_local * hand_local,
            mesh: Arc::default(),
        });
        m
    }

    #[test]
    fn hierarchy_follows_the_animated_parent() {
        let m = model();
        let mut arm = NodeTrack::new("arm");
        arm.rest_translation = Vec3::new(0.0, 1.0, 0.0);
        arm.rotations = vec![
            key(0.0, Quat::IDENTITY),
            key(1.0, Quat::from_rotation_y(FRAC_PI_2)),
        ];
        let mut missing = NodeTrack::new("nothing");
        missing.rest_translation = Vec3::ONE;
        let b = ClipBinding::new(&m, clip(vec![arm, missing]), 0, None).unwrap();
        assert_eq!(
            b.targets,
            [Some(1), None],
            "first match below the root only"
        );
        assert_eq!(b.bound_count(), 1);
        assert!(b.adjust.iter().all(|a| *a == Mat4::IDENTITY));

        let mut pose = Pose::new(&m);
        let rest: Vec<Mat4> = pose.part_transforms(&m).collect();
        assert!(close(rest[0], m.parts[0].transform));
        pose.apply(&b, 1.0);
        pose.compose(&m);
        let hand = pose.part_transforms(&m).next().unwrap();
        // The hand (1 m along the arm's +X) swings to −Z when the arm turns +90° about Y.
        let p = hand.transform_point3(Vec3::ZERO);
        assert!(p.abs_diff_eq(Vec3::new(0.0, 1.0, -1.0), 1e-5), "{p}");
        pose.reset(&m);
        assert!(close(pose.world()[2], m.parts[0].transform));
        // A root elsewhere binds the other `<Arm>`.
        let other = ClipBinding::new(&m, clip(vec![NodeTrack::new("ARM")]), 3, None).unwrap();
        assert_eq!(other.targets, [Some(3)]);
        assert!(ClipBinding::new(&m, clip(vec![NodeTrack::new("x")]), 0, None).is_none());
    }

    #[test]
    fn adjustment_keeps_the_stored_rest_pose() {
        let m = model();
        let mut arm = NodeTrack::new("Arm");
        arm.rest_translation = Vec3::new(0.0, 2.0, 0.0); // disagrees with the stored node
        let b = ClipBinding::new(&m, clip(vec![arm]), 0, None).unwrap();
        let mut pose = Pose::new(&m);
        pose.apply(&b, 0.0);
        pose.compose(&m);
        assert!(close(pose.world()[1], m.nodes[1].local));
    }
}
