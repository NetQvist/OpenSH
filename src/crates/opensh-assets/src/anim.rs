//! Keyframe animation clips and model poses (`notes/formats/anm.md`, `notes/formats/controllers/README.md`;
//! design: `documentation/rendering/animation.md`).
//!
//! A [`Clip`] is one `AnimationObject` of a `.anm` or `.dat` file: per driven node a
//! [`NodeTrack`] (position and rotation keys around a pivot) and vertex-morph tracks
//! ([`MorphClipTrack`]; the crew bake them, `crate::crew`). Everything is converted to the
//! engine frame here (through [`crate::frame`]), so sampling is plain `glam` math.
//!
//! - **Time**: key times are `f32` seconds as stored (Likely seconds: the gun clips span 2 s
//!   and every track of all three data sets starts at 0). Sampling takes `f64` seconds and is
//!   a pure function of its inputs; a clip runs from 0 to [`Clip::duration`].
//! - **Track flags** ([`TrackFlags`], the high byte of a track's kind word; the bits are
//!   *data*, their meanings *reference*): the low
//!   bits choose the curve ([`Curve`]: 0 linear, 1 step, 2 Bezier), bit 7 (`0x80`) makes the
//!   track start from the pose its node is in when the clip starts
//!   ([`NodeTrack::local_from`], [`Pose::apply_from`]): key 0 is replaced by that pose, so
//!   the motion runs from wherever the node is to key 1 with no jump.
//! - **Interpolation**: linear = positions linear, rotations spherical-linear (shortest
//!   arc); step = the earlier key holds until the next; Bezier = a cubic Hermite curve
//!   through the keys with tangents from the neighbouring keys (*ours*: the data stores no
//!   tangents; with two keys it is the straight line), rotations on the quaternion
//!   components, renormalised. Before the first key the first value holds, after the last
//!   key the last one.
//! - **Scalar tracks** ([`ScalarTrack`], kind 0): one value over time on a light node,
//!   sampled with its curve (all of the data's are Bezier).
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

use glam::{Mat4, Quat, Vec3, Vec4};
use opensh_formats::container::ObjectId;
use opensh_formats::controllers::{
    self, ControllerBody, MorphFrames, MorphKey, Track, TrackKeys, TransformTrack,
};
use opensh_formats::scene::{Instance, Scene};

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

/// How a track's keys are joined (the low bits of its flag byte: *data*; the meaning of each
/// value: *reference*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Curve {
    /// `0`: straight between keys (rotations on the short arc).
    #[default]
    Linear,
    /// `1`: no interpolation: each key holds until the next.
    Step,
    /// `2`: a smooth curve through the keys (cubic Hermite, tangents from the neighbours).
    Bezier,
}

/// The flag byte of a track's kind word, decoded (`notes/formats/anm.md`, "Track bodies").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TrackFlags {
    /// How the keys are joined.
    pub curve: Curve,
    /// Bit 7: when the clip (re)starts, key 0 is replaced by the node's pose at that moment.
    pub from_current: bool,
}

impl TrackFlags {
    /// Bit 7 of the flag byte: start from the current pose.
    pub const FROM_CURRENT: u8 = 0x80;
    /// Mask of the curve bits.
    pub const CURVE_MASK: u8 = 0x0F;

    /// Decodes a flag byte (curve values other than 1 and 2 read as linear).
    pub fn from_byte(byte: u8) -> Self {
        TrackFlags {
            curve: match byte & Self::CURVE_MASK {
                1 => Curve::Step,
                2 => Curve::Bezier,
                _ => Curve::Linear,
            },
            from_current: byte & Self::FROM_CURRENT != 0,
        }
    }
}

/// The keyframed transform of one node.
#[derive(Debug, Clone, PartialEq)]
pub struct NodeTrack {
    /// Name of the driven node as the `AnimationObject` gives it (see [`binding_key`]).
    pub node: String,
    /// Flag byte of the transform track's kind word (as stored; the key tracks' own flags
    /// are [`NodeTrack::position_flags`] and [`NodeTrack::rotation_flags`]).
    pub flags: u8,
    /// Flags of the position key track (curve, start from the current pose).
    pub position_flags: TrackFlags,
    /// Flags of the rotation key track.
    pub rotation_flags: TrackFlags,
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
            position_flags: TrackFlags::default(),
            rotation_flags: TrackFlags::default(),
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
        sample(
            &self.positions,
            t,
            self.rest_translation,
            self.position_flags.curve,
            None,
        )
    }

    /// Rotation at `t` seconds.
    pub fn rotation_at(&self, t: f64) -> Quat {
        sample(
            &self.rotations,
            t,
            self.rest_rotation,
            self.rotation_flags.curve,
            None,
        )
    }

    /// The node's local transform (relative to its parent node, engine frame) at `t`.
    pub fn local_at(&self, t: f64) -> Mat4 {
        self.local_from(t, None)
    }

    /// True when a key track of this node starts from the node's current pose (bit 7).
    pub fn starts_from_current(&self) -> bool {
        (self.position_flags.from_current && !self.positions.is_empty())
            || (self.rotation_flags.from_current && !self.rotations.is_empty())
    }

    /// The local transform at `t` seconds of a clip that started with the node at local
    /// transform `start`: the key tracks with the start-from-current flag take `start` as
    /// their key 0. Without `start` (or without the flag) the same as [`Self::local_at`].
    pub fn local_from(&self, t: f64, start: Option<Mat4>) -> Mat4 {
        let start = start.and_then(|m| self.key_space(m));
        let pick = |flags: TrackFlags| start.filter(|_| flags.from_current);
        let translation = sample(
            &self.positions,
            t,
            self.rest_translation,
            self.position_flags.curve,
            pick(self.position_flags).map(|s| s.0),
        );
        let rotation = sample(
            &self.rotations,
            t,
            self.rest_rotation,
            self.rotation_flags.curve,
            pick(self.rotation_flags).map(|s| s.1),
        );
        self.pre * Mat4::from_rotation_translation(rotation, translation) * self.post
    }

    /// A local transform as this track's (translation, rotation): `pre⁻¹ · local · post⁻¹`.
    /// `None` when a pivot cannot be inverted.
    fn key_space(&self, local: Mat4) -> Option<(Vec3, Quat)> {
        let ok = |m: Mat4| m.determinant().abs() > 1e-12;
        if !ok(self.pre) || !ok(self.post) {
            return None;
        }
        let m = self.pre.inverse() * local * self.post.inverse();
        let (_, rotation, translation) = m.to_scale_rotation_translation();
        (translation.is_finite() && rotation.is_finite()).then_some((translation, rotation))
    }

    /// How long the start pose shapes the motion (seconds): the end of the first key
    /// interval of each key track that starts from the current pose (Bezier: of the second,
    /// whose tangent leans on key 0). 0 without the flag.
    pub fn start_span(&self) -> f64 {
        fn span<T>(keys: &[Key<T>], flags: TrackFlags) -> f64 {
            if !flags.from_current {
                return 0.0;
            }
            let n = if flags.curve == Curve::Bezier { 2 } else { 1 };
            keys.get(n.min(keys.len().saturating_sub(1)))
                .map_or(0.0, |k| f64::from(k.time))
        }
        span(&self.positions, self.position_flags).max(span(&self.rotations, self.rotation_flags))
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

/// A vertex-morph track (kind 5): which frame shows when. The frames themselves are
/// decoded where they are played (the crew body, `crate::crew`).
#[derive(Debug, Clone, PartialEq)]
pub struct MorphClipTrack {
    /// Name of the driven (mesh) node.
    pub node: String,
    /// The track's flags (bit 7: the clip starts from the mesh's current shape).
    pub flags: TrackFlags,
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
    /// Vertex-morph tracks.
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

    /// True when the clip starts from the pose the figure is in (a node or morph track
    /// carries bit 7): it plays on from there with no cross-fade.
    pub fn starts_from_current(&self) -> bool {
        self.tracks.iter().any(NodeTrack::starts_from_current)
            || self
                .morphs
                .iter()
                .any(|m| m.flags.from_current && m.keys.len() > 1)
    }

    /// How long the start pose shapes the clip (seconds; [`NodeTrack::start_span`], and the
    /// morph's [`Clip::morph_start_span`]); 0 when nothing starts from the current pose.
    pub fn start_span(&self) -> f64 {
        let nodes = self.tracks.iter().map(NodeTrack::start_span);
        nodes.chain(self.morph_start_span()).fold(0.0, f64::max)
    }

    /// The first morph track that starts from the current shape: the time of its key 1,
    /// over which the shape runs from the current one to that key's frame.
    pub fn morph_start_span(&self) -> Option<f64> {
        self.morphs
            .iter()
            .find(|m| m.flags.from_current && m.keys.len() > 1)
            .map(|m| f64::from(m.keys[1].time))
    }

    /// Maps a running time onto the clip: wrapped into `0..duration` for [`Wrap::Loop`],
    /// clamped for [`Wrap::Clamp`].
    pub fn time(&self, t: f64, wrap: Wrap) -> f64 {
        wrap.apply(t, self.duration())
    }
}

/// How time beyond the clip's end is treated. The tracks carry no loop flag (the kind-word
/// flags are the curve and the start-from-current bit), so the caller chooses.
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

/// Controller class on a ship gun's root that ties the gun's crew clips to its elevation
/// (`notes/formats/controllers/dat-motion.md`, `MngExtAnim`).
pub const MANAGER_CLASS: &str = "MngExtAnim";

/// One `ExtAnimCtl` in a gun's subtree whose clip the gun's [`ExtAnimManager`] lists: a crew
/// figure's dummy and the clip it plays.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtAnimLink {
    /// The model node carrying the `ExtAnimCtl` (the crew figure hangs below it).
    pub node: usize,
    /// The clip's name (`AnimName`).
    pub clip: String,
    /// The `ExtAnimCtl`'s value range, mapped onto the clip.
    pub driver: Driver,
    /// Files searched for the clip, in order: the files of the figures placed under
    /// [`Self::node`], then the gun's own file (the `.anm` files after them).
    pub sources: Vec<String>,
}

/// A gun's `MngExtAnim` as built into a model: the controlling value's range, the group,
/// the clip list, and the `ExtAnimCtl`s of the gun's subtree that play a listed clip.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtAnimManager {
    /// The gun's root node (the controller's target).
    pub node: usize,
    /// `MinValue..MaxValue`: the gun's elevation range (degrees) the crew clips follow.
    pub range: Driver,
    /// `AnimGroup` (the gun's crew group name; empty if absent).
    pub group: String,
    /// `AnimList`: the clips the gun's elevation drives (empty: none).
    pub clips: Vec<String>,
    /// The linked `ExtAnimCtl`s (one per crew figure's dummy).
    pub links: Vec<ExtAnimLink>,
}

impl ExtAnimManager {
    /// Clip time of a linked clip of length `duration` (s) at the gun's elevation `degrees`:
    /// the elevation held within the manager's range, then spread over the link's range
    /// (time 0 at its `MinValue`, the clip's end at its `MaxValue`).
    pub fn clip_time(range: Driver, link: Driver, degrees: f32, duration: f64) -> f64 {
        let (lo, hi) = (range.min.min(range.max), range.min.max(range.max));
        let value = if degrees.is_finite() {
            degrees.clamp(lo, hi)
        } else {
            range.min
        };
        let span = f64::from(link.max) - f64::from(link.min);
        if span == 0.0 || !duration.is_finite() {
            return 0.0;
        }
        ((f64::from(value) - f64::from(link.min)) / span).clamp(0.0, 1.0) * duration.max(0.0)
    }
}

/// The range, group and clip list of a `MngExtAnim` body (`MinValue`, `MaxValue`,
/// `AnimGroup`, `AnimList`); `None` without a range. Blank list entries are dropped.
pub fn manager_from_tree(
    tree: &controllers::PropertyTree,
) -> Option<(Driver, String, Vec<String>)> {
    let value = |key: &str| tree.get(key).and_then(controllers::Value::as_f32);
    let range = Driver {
        min: value("MinValue")?,
        max: value("MaxValue")?,
    };
    let group = tree
        .get("AnimGroup")
        .and_then(controllers::Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let clips = tree
        .get("AnimList")
        .and_then(controllers::Value::as_strings)
        .map(|names| {
            names
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    Some((range, group, clips))
}

/// Whether scene node `id` is `root` or below it (by the scene's parent links).
fn scene_inside(scene: &Scene, id: ObjectId, root: ObjectId) -> bool {
    let mut at = Some(id);
    for _ in 0..scene.nodes.len() + 1 {
        match at {
            Some(i) if i == root => return true,
            Some(i) => at = scene.node(i).map(|n| n.parent).filter(|p| !p.is_none()),
            None => return false,
        }
    }
    false
}

/// Whether scene node `id` is inside a gun whose `MngExtAnim` lists clips (the node itself
/// or an ancestor carries one), and that gun is in the model being built.
fn in_crew_gun(b: &crate::ModelBuilder<'_>, scene: &Scene, path: &str, id: ObjectId) -> bool {
    if !scene.controllers.iter().any(|c| c.class == MANAGER_CLASS) {
        return false;
    }
    let mut at = Some(id);
    for _ in 0..scene.nodes.len() + 1 {
        let Some(i) = at else {
            return false;
        };
        let listed = scene
            .controllers_of(i)
            .filter(|c| c.class == MANAGER_CLASS)
            .filter_map(|c| controllers::decode(c).ok())
            .any(|body| {
                body.tree()
                    .and_then(manager_from_tree)
                    .is_some_and(|(_, _, clips)| !clips.is_empty())
            });
        if listed {
            return b.node_from(path, i).is_some();
        }
        at = scene.node(i).map(|n| n.parent).filter(|p| !p.is_none());
    }
    false
}

/// The library file and node a placement (record type 11) of a gun's file targets: by the
/// target's name, else by its id; `None` if no library file has it.
fn placed_target(
    library: &crate::unit::LibraryIndex,
    inst: &Instance,
) -> Option<(String, ObjectId)> {
    library
        .name_of(inst.target)
        .and_then(|n| library.find(n))
        .cloned()
        .or_else(|| {
            library
                .file_of(inst.target)
                .map(|f| (f.to_string(), inst.target))
        })
}

/// Called by the model builder once scene node `id` of file `path` (model node `index`)
/// and its subtree are in. If the node lies in a gun whose `MngExtAnim` lists clips, the
/// figures the file places on it (record type 11: the crew library's figures on the crew
/// dummies) are added below it, right after its own children, so they stay inside every
/// node range of the gun that holds the dummy (the training and elevating parts). If the
/// node carries a `MngExtAnim`, the manager is returned with its links (every `ExtAnimCtl`
/// of the gun's subtree that names a listed clip); a manager without a list has no links.
pub(crate) fn gun_crew_manager(
    b: &mut crate::ModelBuilder<'_>,
    scene: &Scene,
    path: &str,
    id: ObjectId,
    index: usize,
) -> Option<ExtAnimManager> {
    let placements: Vec<Instance> = scene
        .instances
        .iter()
        .filter(|i| i.parent == id)
        .cloned()
        .collect();
    if !placements.is_empty() && in_crew_gun(b, scene, path, id) {
        let library = crate::unit::library_index(b.vfs(), b.cache());
        for inst in placements {
            let Some((file, node)) = placed_target(&library, &inst) else {
                tracing::debug!(
                    "{path}: placed gun crew {} not in data/Library",
                    inst.target
                );
                continue;
            };
            let local = frame::local_transform(inst.translation, inst.rotation);
            if let Err(e) = b.place_node(&file, node, index, local) {
                tracing::debug!("{path}: placing gun crew from {file}: {e}");
            }
        }
    }
    let c = scene
        .controllers_of(id)
        .find(|c| c.class == MANAGER_CLASS)?;
    let body = controllers::decode(c).ok()?;
    let (range, group, clips) = manager_from_tree(body.tree()?)?;
    let mut manager = ExtAnimManager {
        node: index,
        range,
        group,
        clips,
        links: Vec::new(),
    };
    if manager.clips.is_empty() {
        return Some(manager);
    }
    let library =
        (!scene.instances.is_empty()).then(|| crate::unit::library_index(b.vfs(), b.cache()));
    for ctl in scene
        .controllers
        .iter()
        .filter(|c| c.class == DRIVER_CLASS && scene_inside(scene, c.target, id))
    {
        let Some((clip, driver)) = crate::model::driver_of(ctl) else {
            continue;
        };
        if !manager.clips.iter().any(|n| n.eq_ignore_ascii_case(&clip)) {
            continue;
        }
        let Some(node) = b.node_from(path, ctl.target) else {
            continue;
        };
        // The files of the figures placed on the dummy, then the gun's own file.
        let mut sources: Vec<String> = Vec::new();
        for inst in scene.instances.iter().filter(|i| i.parent == ctl.target) {
            if let Some((file, _)) = library.as_ref().and_then(|l| placed_target(l, inst))
                && !sources.contains(&file)
            {
                sources.push(file);
            }
        }
        if !sources.iter().any(|s| s == path) {
            sources.push(path.to_string());
        }
        manager.links.push(ExtAnimLink {
            node,
            clip,
            driver,
            sources,
        });
    }
    Some(manager)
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
        Self::bind(model, clip, root, driver, false)
    }

    /// As [`ClipBinding::new`], a track without a node of its own name also taking a node
    /// of a variant figure set ([`variant_key_matches`]): a crew library's variant places
    /// `<P_3iS_AXA00_BR>` where the clip drives `<P_3iS_AXA00>`.
    pub fn new_with_variants(
        model: &Model,
        clip: Arc<Clip>,
        root: usize,
        driver: Option<Driver>,
    ) -> Option<Self> {
        Self::bind(model, clip, root, driver, true)
    }

    fn bind(
        model: &Model,
        clip: Arc<Clip>,
        root: usize,
        driver: Option<Driver>,
        variants: bool,
    ) -> Option<Self> {
        let below: Vec<usize> = (root..model.nodes.len())
            .filter(|&i| model.is_descendant(i, root))
            .collect();
        let find = |name: &str| {
            let key = binding_key(name);
            let names = || {
                below
                    .iter()
                    .map(|&i| (i, binding_key(&model.nodes[i].name)))
            };
            names()
                .find(|(_, n)| n.eq_ignore_ascii_case(key))
                .or_else(|| {
                    names()
                        .filter(|_| variants)
                        .find(|(_, n)| variant_key_matches(key, n))
                })
                .map(|(i, _)| i)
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
        self.apply_from(binding, t, None);
    }

    /// As [`Pose::apply`], for a clip that started with the model in pose `start`: the
    /// tracks that start from the current pose ([`TrackFlags::from_current`]) take their
    /// node's local transform in `start` as key 0.
    pub fn apply_from(&mut self, binding: &ClipBinding, t: f64, start: Option<&Pose>) {
        for ((track, target), adjust) in binding
            .clip
            .tracks
            .iter()
            .zip(&binding.targets)
            .zip(&binding.adjust)
        {
            let Some(&i) = target.as_ref() else {
                continue;
            };
            let from = start
                .filter(|_| track.starts_from_current())
                .and_then(|p| p.local(i))
                .map(|m| adjust.inverse() * m)
                .filter(|m| m.is_finite());
            if let Some(local) = self.local.get_mut(i) {
                *local = *adjust * track.local_from(t, from);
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

/// Whether a node keyed `node` ([`binding_key`]) belongs to a variant figure set of the one
/// a track keyed `track` drives: the key followed by `_` and a non-empty suffix of letters
/// and digits (`P_3iS_AXA00` → `P_3iS_AXA00_BR`; *our reading* of the crew libraries'
/// names). The plain key itself is not a variant.
pub fn variant_key_matches(track: &str, node: &str) -> bool {
    node.len() > track.len() + 1
        && node.is_char_boundary(track.len())
        && node[..track.len()].eq_ignore_ascii_case(track)
        && node[track.len()..]
            .strip_prefix('_')
            .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric()))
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
                            flags: TrackFlags::from_byte(tracks[&b.track].flags),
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
        position_flags: TrackFlags::default(),
        rotation_flags: TrackFlags::default(),
        pre: frame::local_transform([u[6], u[7], u[8]], [u[9], u[10], u[11]]),
        post: frame::local_transform([u[0], u[1], u[2]], [u[3], u[4], u[5]]),
        rest_translation: frame::point(x.translation),
        rest_rotation: frame::euler_rotation(x.rotation),
        positions: Vec::new(),
        rotations: Vec::new(),
    };
    for t in key_tracks {
        match &t.keys {
            TrackKeys::Position(_) => track.position_flags = TrackFlags::from_byte(t.flags),
            TrackKeys::Rotation(_) => track.rotation_flags = TrackFlags::from_byte(t.flags),
            _ => {}
        }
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

/// A kind-0 track: one value over time on a light node (`notes/formats/anm.md`; the
/// lightning flashes' intensity in `data/Library`). Bound by no `AnimationObject`: it plays
/// from its own start.
#[derive(Debug, Clone, PartialEq)]
pub struct ScalarTrack {
    /// The node the track targets (a light).
    pub target: ObjectId,
    /// The track's flags (all of the data's: Bezier).
    pub flags: TrackFlags,
    /// (seconds, value) keys, sorted by time.
    pub keys: Vec<Key<f32>>,
}

impl ScalarTrack {
    /// The value `t` seconds after the track's start (`None` without keys).
    pub fn value_at(&self, t: f64) -> Option<f32> {
        let first = self.keys.first()?;
        Some(sample(&self.keys, t, first.value, self.flags.curve, None))
    }

    /// The last key time (0 without keys).
    pub fn duration(&self) -> f64 {
        self.keys.last().map_or(0.0, |k| f64::from(k.time))
    }
}

/// Every kind-0 scalar track of a parsed scene with the node it targets, in file order.
/// Undecodable bodies are logged and skipped.
pub fn scalar_tracks_from_scene(scene: &Scene, source: &str) -> Vec<ScalarTrack> {
    scene
        .controllers
        .iter()
        .filter(|c| c.class.is_empty())
        .filter_map(|c| match controllers::decode(c) {
            Ok(ControllerBody::Track(t)) => match t.keys {
                TrackKeys::Scalar(keys) => {
                    let mut keys: Vec<Key<f32>> = keys
                        .iter()
                        .filter(|k| k.time.is_finite() && k.value.is_finite())
                        .map(|k| Key {
                            time: k.time,
                            value: k.value,
                        })
                        .collect();
                    keys.sort_by(|a, b| a.time.total_cmp(&b.time));
                    Some(ScalarTrack {
                        target: c.target,
                        flags: TrackFlags::from_byte(t.flags),
                        keys,
                    })
                }
                _ => None,
            },
            Ok(_) => None,
            Err(e) => {
                tracing::debug!("{source}: controller {:?}: {e}", c.id);
                None
            }
        })
        .collect()
}

/// A key value the curves can join: positions, rotations, scalars.
trait Sampled: Copy {
    /// The straight join (rotations: the short arc).
    fn lerp(a: Self, b: Self, s: f32) -> Self;
    /// The value as four components for the Hermite curve.
    fn to_vec4(self) -> Vec4;
    /// Back from four components (rotations renormalised).
    fn from_vec4(v: Vec4) -> Self;
    /// `b` turned to lie on `a`'s side (rotations: the same hemisphere), so the curve takes
    /// the short way.
    fn align(_a: Self, b: Self) -> Self {
        b
    }
}

impl Sampled for Vec3 {
    fn lerp(a: Self, b: Self, s: f32) -> Self {
        a.lerp(b, s)
    }
    fn to_vec4(self) -> Vec4 {
        self.extend(0.0)
    }
    fn from_vec4(v: Vec4) -> Self {
        v.truncate()
    }
}

impl Sampled for Quat {
    fn lerp(a: Self, b: Self, s: f32) -> Self {
        a.slerp(b, s)
    }
    fn to_vec4(self) -> Vec4 {
        Vec4::from(self)
    }
    fn from_vec4(v: Vec4) -> Self {
        Quat::from_vec4(v).normalize()
    }
    fn align(a: Self, b: Self) -> Self {
        if a.dot(b) < 0.0 { -b } else { b }
    }
}

impl Sampled for f32 {
    fn lerp(a: Self, b: Self, s: f32) -> Self {
        a + (b - a) * s
    }
    fn to_vec4(self) -> Vec4 {
        Vec4::new(self, 0.0, 0.0, 0.0)
    }
    fn from_vec4(v: Vec4) -> Self {
        v.x
    }
}

/// Samples sorted keys at `t` with `curve`: `rest` without keys, held before the first and
/// after the last key, joined by the curve in between. `start` replaces key 0's value (the
/// start-from-current flag).
fn sample<T: Sampled>(keys: &[Key<T>], t: f64, rest: T, curve: Curve, start: Option<T>) -> T {
    let value = |i: usize| match (i, start) {
        (0, Some(s)) => s,
        _ => keys[i].value,
    };
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return rest;
    };
    if t.is_nan() || t < f64::from(first.time) {
        return value(0);
    }
    if t >= f64::from(last.time) {
        return value(keys.len() - 1);
    }
    // First key strictly after t; 1..len because t is inside (first, last).
    let next = keys.partition_point(|k| f64::from(k.time) <= t);
    let (a, b) = (next - 1, next);
    let span = f64::from(keys[b].time) - f64::from(keys[a].time);
    if span <= 0.0 {
        return value(b);
    }
    let s = ((t - f64::from(keys[a].time)) / span) as f32;
    match curve {
        Curve::Step => value(a),
        Curve::Bezier if keys.len() > 2 => {
            let time = |i: usize| f64::from(keys[i].time);
            let pa = value(a);
            let pb = T::align(pa, value(b));
            // Tangents (per second) from the neighbours, one-sided at the ends.
            let tangent = |i: usize, here: T| -> Vec4 {
                let lo = i.saturating_sub(1);
                let hi = (i + 1).min(keys.len() - 1);
                let dt = time(hi) - time(lo);
                if dt <= 0.0 {
                    return Vec4::ZERO;
                }
                let (l, h) = (T::align(here, value(lo)), T::align(here, value(hi)));
                (h.to_vec4() - l.to_vec4()) / dt as f32
            };
            let (ma, mb) = (tangent(a, pa) * span as f32, tangent(b, pb) * span as f32);
            let (s2, s3) = (s * s, s * s * s);
            let v = pa.to_vec4() * (2.0 * s3 - 3.0 * s2 + 1.0)
                + ma * (s3 - 2.0 * s2 + s)
                + pb.to_vec4() * (-2.0 * s3 + 3.0 * s2)
                + mb * (s3 - s2);
            T::from_vec4(v)
        }
        Curve::Linear | Curve::Bezier => T::lerp(value(a), value(b), s),
    }
}

#[cfg(test)]
mod curve_tests {
    //! Hand-made tracks for each curve and the start from the current pose.
    use super::*;

    fn keys(values: &[(f32, f32)]) -> Vec<Key<f32>> {
        values
            .iter()
            .map(|&(time, value)| Key { time, value })
            .collect()
    }

    fn at(k: &[Key<f32>], curve: Curve, t: f64) -> f32 {
        sample(k, t, 0.0, curve, None)
    }

    #[test]
    fn flag_bytes_decode() {
        let f = TrackFlags::from_byte(0x80);
        assert_eq!((f.curve, f.from_current), (Curve::Linear, true));
        let f = TrackFlags::from_byte(0x02);
        assert_eq!((f.curve, f.from_current), (Curve::Bezier, false));
        let f = TrackFlags::from_byte(0x81);
        assert_eq!((f.curve, f.from_current), (Curve::Step, true));
        assert_eq!(TrackFlags::from_byte(0x03).curve, Curve::Linear);
    }

    #[test]
    fn linear_step_and_bezier_join_the_keys() {
        let k = keys(&[(0.0, 0.0), (1.0, 1.0), (2.0, 0.0), (3.0, 1.0)]);
        // Linear: straight between keys.
        assert!((at(&k, Curve::Linear, 0.25) - 0.25).abs() < 1e-6);
        assert!((at(&k, Curve::Linear, 1.5) - 0.5).abs() < 1e-6);
        // Step: the earlier key holds until the next.
        assert_eq!(at(&k, Curve::Step, 0.99), 0.0);
        assert_eq!(at(&k, Curve::Step, 1.0), 1.0);
        assert_eq!(at(&k, Curve::Step, 2.5), 0.0);
        // Bezier: through every key, smooth between them.
        for (t, v) in [(0.0, 0.0), (1.0, 1.0), (2.0, 0.0), (3.0, 1.0)] {
            assert!((at(&k, Curve::Bezier, t) - v).abs() < 1e-6, "{t}");
        }
        // Key 1 is a peak: the curve leaves it flat (tangent (0 − 0) / 2 = 0), so just
        // before and after it stays above the straight line.
        let near = at(&k, Curve::Bezier, 0.9);
        assert!(near > 0.9 && near < 1.0, "{near}");
        // The first interval leaves key 0 along the one-sided tangent and flattens
        // towards key 1: above the straight line (0.5) halfway.
        let early = at(&k, Curve::Bezier, 0.5);
        assert!((early - 0.625).abs() < 1e-5, "{early}");
        // No jump in value across a key (continuity both sides).
        let (l, r) = (
            at(&k, Curve::Bezier, 1.0 - 1e-4),
            at(&k, Curve::Bezier, 1.0 + 1e-4),
        );
        assert!((l - r).abs() < 1e-3);
        // Two keys: a Bezier track is the straight line.
        let two = keys(&[(0.0, 2.0), (2.0, 4.0)]);
        assert!((at(&two, Curve::Bezier, 0.5) - 2.5).abs() < 1e-6);
    }

    #[test]
    fn bezier_rotations_stay_unit_and_take_the_short_way() {
        let mut t = NodeTrack::new("n");
        t.rotation_flags = TrackFlags::from_byte(2);
        t.rotations = vec![
            Key {
                time: 0.0,
                value: Quat::IDENTITY,
            },
            Key {
                time: 1.0,
                value: -Quat::from_rotation_y(1.0),
            },
            Key {
                time: 2.0,
                value: Quat::from_rotation_y(2.0),
            },
        ];
        for i in 0..=20 {
            let q = t.rotation_at(f64::from(i) * 0.1);
            assert!((q.length() - 1.0).abs() < 1e-5);
        }
        // Halfway through the first interval: about half a radian, not the long way round.
        let (axis, angle) = t.rotation_at(0.5).to_axis_angle();
        let signed = angle * axis.y.signum();
        let short = if signed > std::f32::consts::PI {
            signed - std::f32::consts::TAU
        } else {
            signed
        };
        assert!((short - 0.5).abs() < 0.1, "{short}");
    }

    #[test]
    fn start_from_current_replaces_key_zero() {
        let mut t = NodeTrack::new("n");
        t.position_flags = TrackFlags::from_byte(0x80);
        t.positions = vec![
            Key {
                time: 0.0,
                value: Vec3::ZERO,
            },
            Key {
                time: 0.1,
                value: Vec3::X,
            },
            Key {
                time: 1.0,
                value: Vec3::Y,
            },
        ];
        assert!(t.starts_from_current());
        assert!((t.start_span() - 0.1).abs() < 1e-6);
        let start = Mat4::from_translation(Vec3::new(0.0, 0.0, 4.0));
        // At the clip start the node is where it was; halfway through the first
        // interval halfway to key 1; from key 1 on the clip's own keys.
        let p = |time: f64| t.local_from(time, Some(start)).w_axis.truncate();
        assert!(p(0.0).abs_diff_eq(Vec3::new(0.0, 0.0, 4.0), 1e-6));
        assert!(p(0.05).abs_diff_eq(Vec3::new(0.5, 0.0, 2.0), 1e-5));
        assert!(p(0.1).abs_diff_eq(Vec3::X, 1e-6));
        assert!(p(0.55).abs_diff_eq(t.local_at(0.55).w_axis.truncate(), 1e-6));
        // Without the flag the start pose is ignored.
        t.position_flags = TrackFlags::default();
        assert!(!t.starts_from_current());
        assert!(
            t.local_from(0.0, Some(start))
                .abs_diff_eq(t.local_at(0.0), 1e-6)
        );
    }

    #[test]
    fn start_from_current_runs_in_pivot_space() {
        let mut t = NodeTrack::new("n");
        t.pre = Mat4::from_translation(Vec3::new(0.0, 1.0, 0.0));
        t.post = Mat4::from_rotation_y(0.3);
        t.rotation_flags = TrackFlags::from_byte(0x80);
        t.rotations = vec![
            Key {
                time: 0.0,
                value: Quat::IDENTITY,
            },
            Key {
                time: 0.2,
                value: Quat::from_rotation_x(1.0),
            },
        ];
        // A start pose made by the track's own rule comes back exactly at time 0.
        let start = t.pre
            * Mat4::from_rotation_translation(Quat::from_rotation_z(0.4), Vec3::ZERO)
            * t.post;
        assert!(t.local_from(0.0, Some(start)).abs_diff_eq(start, 1e-5));
        assert!(
            t.local_from(0.2, Some(start))
                .abs_diff_eq(t.local_at(0.2), 1e-5)
        );
    }

    #[test]
    fn scalar_tracks_follow_their_curve() {
        let track = ScalarTrack {
            target: ObjectId(7),
            flags: TrackFlags::from_byte(0x02),
            keys: keys(&[(0.0, 1.2), (0.5, 1.4), (1.0, 1.0)]),
        };
        assert_eq!(track.value_at(0.0), Some(1.2));
        assert_eq!(track.value_at(5.0), Some(1.0));
        assert!((track.value_at(0.5).unwrap() - 1.4).abs() < 1e-6);
        // Bezier: rounder than the straight line on the way up to the peak.
        assert!(track.value_at(0.4).unwrap() > 1.2 + 0.2 * 0.8);
        assert!((track.duration() - 1.0).abs() < 1e-9);
        let empty = ScalarTrack {
            keys: Vec::new(),
            ..track
        };
        assert_eq!(empty.value_at(0.3), None);
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod gun_crew_tests {
    //! The gun crews' manager (`MngExtAnim`): reading its body, the elevation spread over a
    //! linked clip, and the variant figure names.
    use super::*;
    use crate::model::ModelNode;
    use opensh_formats::controllers::{Property, PropertyTree, Value};

    fn tree(props: Vec<(&str, Value)>) -> PropertyTree {
        PropertyTree {
            class: MANAGER_CLASS.into(),
            properties: props
                .into_iter()
                .map(|(name, value)| Property {
                    name: name.into(),
                    value,
                })
                .collect(),
            diagnostics: Vec::new(),
        }
    }

    #[test]
    fn the_manager_reads_range_group_and_list() {
        let t = tree(vec![
            ("MinValue", Value::Float(-5.0)),
            ("MaxValue", Value::Float(75.0)),
            ("AnimGroup", Value::Str("40mmDouble".into())),
            (
                "AnimList",
                Value::Array(vec![
                    Value::Str("P_40mm_00".into()),
                    Value::Str(" ".into()),
                    Value::Str("P_40mm_01".into()),
                ]),
            ),
        ]);
        let (range, group, clips) = manager_from_tree(&t).expect("manager");
        assert_eq!(
            range,
            Driver {
                min: -5.0,
                max: 75.0
            }
        );
        assert_eq!(group, "40mmDouble");
        assert_eq!(clips, ["P_40mm_00", "P_40mm_01"], "blank entries dropped");
        // A manager without a list (the damaged deck guns' models) links nothing.
        let bare = tree(vec![
            ("MinValue", Value::Float(-5.0)),
            ("MaxValue", Value::Float(65.0)),
            ("AnimName", Value::Empty),
        ]);
        let (_, group, clips) = manager_from_tree(&bare).expect("manager");
        assert!(group.is_empty() && clips.is_empty());
        assert!(manager_from_tree(&tree(vec![])).is_none(), "no range");
    }

    #[test]
    fn the_elevation_spreads_over_the_linked_clip() {
        let range = Driver {
            min: -5.0,
            max: 75.0,
        };
        let t = |deg: f32| ExtAnimManager::clip_time(range, range, deg, 0.4);
        assert_eq!(t(-5.0), 0.0, "the bottom of the range: the first key");
        assert!((t(75.0) - 0.4).abs() < 1e-12, "the top: the last key");
        assert!((t(35.0) - 0.2).abs() < 1e-12, "halfway");
        assert_eq!(t(-20.0), 0.0, "held at the bottom");
        assert!((t(90.0) - 0.4).abs() < 1e-12, "held at the top");
        assert_eq!(t(f32::NAN), 0.0);
        // The manager's range holds the value before the link's range maps it.
        let narrow = Driver {
            min: 0.0,
            max: 40.0,
        };
        let held = ExtAnimManager::clip_time(narrow, range, 75.0, 0.4);
        assert!((held - 0.45 / 0.8 * 0.4).abs() < 1e-12, "{held}");
        assert_eq!(
            ExtAnimManager::clip_time(range, Driver { min: 5.0, max: 5.0 }, 10.0, 0.4),
            0.0,
            "an empty range"
        );
    }

    #[test]
    fn variant_figure_names() {
        assert!(variant_key_matches("P_3iS_AXA00", "P_3iS_AXA00_BR"));
        assert!(variant_key_matches("P_3iS_AXA00", "p_3is_axa00_br2"));
        assert!(!variant_key_matches("P_3iS_AXA00", "P_3iS_AXA00"));
        assert!(!variant_key_matches("P_3iS_AXA00", "P_3iS_AXA00_"));
        assert!(!variant_key_matches("P_3iS_AXA0", "P_3iS_AXA00_BR"));
        assert!(!variant_key_matches("P_3iS_AXA00", "P_3iS_AXA00_B R"));
    }

    #[test]
    fn a_variant_figure_binds_only_without_its_own_name() {
        let node = |name: &str, parent| ModelNode {
            name: name.into(),
            parent,
            local: Mat4::IDENTITY,
        };
        let variant = Model {
            nodes: vec![
                node("Dummy01_P_3iS_AXA00", None),
                node("DMY_3iS_AXA00_BR", Some(0)),
                node("<P_3iS_c_AXA00_BR>", Some(1)),
            ],
            ..Model::default()
        };
        let clip = Arc::new(Clip {
            name: "P_3iS_00".into(),
            source: "crew.dat".into(),
            tracks: vec![NodeTrack::new("<P_3iS_c_AXA00>")],
            morphs: Vec::new(),
            unresolved: Vec::new(),
        });
        assert!(ClipBinding::new(&variant, clip.clone(), 0, None).is_none());
        let b = ClipBinding::new_with_variants(&variant, clip.clone(), 0, None).expect("bound");
        assert_eq!(b.targets, [Some(2)]);
        // The figure's own name wins over a variant.
        let mut both = variant;
        both.nodes.push(node("<P_3iS_c_AXA00>", Some(1)));
        let b = ClipBinding::new_with_variants(&both, clip, 0, None).expect("bound");
        assert_eq!(b.targets, [Some(3)]);
    }
}
