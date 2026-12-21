//! Vertex morphs of meshes: flags, pennants, sails, harbour figures and the other meshes the
//! data animates by stored vertex positions per frame (`notes/formats/anm.md`, "Vertex morph
//! data" and "Mesh morphs in `.dat` files"; `documentation/rendering/animation.md`, "Vertex
//! morphs").
//!
//! A node carrying a `MeshAnimation` or `SynchroMesh` controller has a morphing mesh. Its frames come from a
//! kind-5 track: in a `.dat` the track targets the node's mesh record directly and plays in a
//! loop ([`own_track`]); a clip of an `.anm` file binds a track to the node by name (the
//! packs' flag, `FLG_Play`; the deck crew's bodies). [`MorphBase`] decodes either against
//! the built mesh, [`MeshMorph`] holds the frames ready for the GPU (quantised positions and
//! normals per stored position, the rest shape last), and [`MeshMorph::pose_at`] gives the
//! two frames and the weight to blend at a clip time. Blending happens on the GPU
//! (`opensh_render::morph`); [`MeshMorph::sample`] is the CPU reference.
//!
//! Ship gun crews ([`gun_crews`]): the figures a gun's file places on its crew dummies play
//! the clips the gun's `MngExtAnim` lists, at the clip time of the gun's elevation.

use std::sync::Arc;

use glam::{Vec2, Vec3};
use opensh_core::bounds::Aabb;
use opensh_formats::container::ObjectId;
use opensh_formats::controllers::{self, ControllerBody, MorphTrack, TrackKeys};
use opensh_formats::scene::{Mesh, Scene};
use opensh_vfs::Vfs;

use crate::anim::{
    Clip, ClipBinding, Driver, ExtAnimLink, ExtAnimManager, binding_key, variant_key_matches,
};
use crate::crew::face::decode_morph;
use crate::frame;
use crate::model::{AssetCache, MeshAsset, Model, angle_weighted_normals, build_mesh};

/// The controller class that marks a node whose mesh morphs.
pub const MESH_ANIMATION_CLASS: &str = "MeshAnimation";
/// The other controller class on morphing nodes: the library figures whose own track
/// targets their mesh (harbour figures, oarsmen, sails, the lifeboat crews;
/// `notes/formats/anm.md`, "Mesh morphs in `.dat` files").
pub const SYNCHRO_MESH_CLASS: &str = "SynchroMesh";

/// Whether a controller of `class` marks a node whose mesh morphs.
pub fn is_morph_class(class: &str) -> bool {
    class == MESH_ANIMATION_CLASS || class == SYNCHRO_MESH_CLASS
}

/// What a morph track decodes against: the stored mesh and, per vertex of the built mesh
/// ([`build_mesh`] splits positions by UV), the stored position it shows.
#[derive(Debug, Clone, PartialEq)]
pub struct MorphBase {
    /// The stored mesh (positions in the original frame, faces for the normals).
    pub raw: Mesh,
    /// Built vertex → stored position index.
    pub remap: Arc<[u32]>,
}

impl MorphBase {
    /// The base of a mesh built with these parameters (the same as [`build_mesh`] got, so
    /// the vertex order matches); `None` without positions.
    pub fn new(
        raw: &Mesh,
        slots: &[usize],
        fallback: usize,
        light_channel: Option<u32>,
    ) -> Option<MorphBase> {
        if raw.positions.is_empty() {
            return None;
        }
        // Build once more with each position's index as its coordinates and read it back
        // (`frame::point` scales and flips; x keeps its sign).
        let unit = frame::point([1.0, 0.0, 0.0]).x;
        let tagged = Mesh {
            positions: (0..raw.positions.len()).map(|i| [i as f32; 3]).collect(),
            ..raw.clone()
        };
        let remap: Vec<u32> = build_mesh(&tagged, slots, fallback, light_channel)
            .positions
            .iter()
            .map(|p| (p.x / unit).round().max(0.0) as u32)
            .collect();
        remap
            .iter()
            .all(|&r| (r as usize) < raw.positions.len())
            .then(|| MorphBase {
                raw: raw.clone(),
                remap: remap.into(),
            })
    }

    /// Number of stored positions.
    pub fn count(&self) -> usize {
        self.raw.positions.len()
    }

    /// Decodes a morph track (dense or masked, `anm.md`) onto this mesh; `None` when its
    /// frames do not fit the mesh.
    pub fn decode(&self, name: &str, track: &MorphTrack) -> Option<MeshMorph> {
        Some(MeshMorph {
            name: name.to_string(),
            data: Arc::new(self.decode_data(track)?),
            remap: self.remap.clone(),
        })
    }

    /// The frames of a morph track ([`Self::decode`]), without the vertex map.
    pub fn decode_data(&self, track: &MorphTrack) -> Option<MorphData> {
        let decoded = decode_morph(track, &self.raw.positions)?;
        let keys = decoded.keys.iter().map(|&(t, f)| (t, f as u32)).collect();
        self.data(keys, &decoded.frames)
    }

    /// The morph of `data` on this mesh.
    pub fn with(&self, name: &str, data: Arc<MorphData>) -> MeshMorph {
        MeshMorph {
            name: name.to_string(),
            data,
            remap: self.remap.clone(),
        }
    }

    /// A morph from decoded frames (stored positions, original frame) and `(time, frame)`
    /// keys, thinned to at most [`MAX_MORPH_RATE`] keys a second; the rest shape is
    /// appended as the last frame. `None` without frames or when a frame does not fit the
    /// mesh.
    pub fn morph(
        &self,
        name: &str,
        keys: Vec<(f32, u32)>,
        frames: &[Vec<[f32; 3]>],
    ) -> Option<MeshMorph> {
        Some(MeshMorph {
            name: name.to_string(),
            data: Arc::new(self.data(keys, frames)?),
            remap: self.remap.clone(),
        })
    }

    /// The frames of a morph ([`Self::morph`]), without the vertex map.
    pub fn data(&self, mut keys: Vec<(f32, u32)>, frames: &[Vec<[f32; 3]>]) -> Option<MorphData> {
        let n = self.count();
        if frames.is_empty() || frames.iter().any(|f| f.len() != n) {
            return None;
        }
        keys.retain(|&(t, f)| t.is_finite() && (f as usize) < frames.len());
        keys.sort_by(|a, b| a.0.total_cmp(&b.0));
        if keys.is_empty() {
            keys.push((0.0, 0));
        }
        let keys = thin_keys(&keys);
        // The frames the kept keys show, in key order.
        let mut used: Vec<u32> = keys.iter().map(|k| k.1).collect();
        used.sort_unstable();
        used.dedup();
        let keys: Vec<(f32, u32)> = keys
            .iter()
            .map(|&(t, f)| (t, used.binary_search(&f).unwrap_or(0) as u32))
            .collect();
        let rest_normals = self.raw.normals.as_ref().filter(|s| s.len() == n).map(|s| {
            s.iter()
                .map(|&d| frame::direction(d))
                .collect::<Vec<Vec3>>()
        });
        let shapes = used
            .iter()
            .map(|&f| (&frames[f as usize], false))
            .chain(std::iter::once((&self.raw.positions, true)));
        let mut out = Vec::with_capacity(used.len() + 1);
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for (f, rest) in shapes {
            let positions: Vec<Vec3> = f.iter().map(|&p| frame::point(p)).collect();
            let normals = match (&rest_normals, rest) {
                (Some(r), true) => r.clone(),
                _ => angle_weighted_normals(&positions, &self.raw),
            };
            let frame = MorphFrame::quantise(&positions, &normals)?;
            lo = lo.min(frame.offset);
            hi = hi.max(frame.offset + frame.step * f32::from(u16::MAX));
            out.push(frame);
        }
        Some(MorphData {
            keys,
            frames: out,
            bounds: Aabb { min: lo, max: hi },
            stored_frames: frames.len(),
        })
    }
}

/// Keys a second a morph keeps at most (*ours*: GWX's flags store 125 frames a second;
/// blending between keys 1/30 s apart looks the same and takes a quarter of the memory).
pub const MAX_MORPH_RATE: f32 = 30.0;

/// The keys kept: the first, then each key at least `1 / MAX_MORPH_RATE` s after the last
/// kept one, and the last.
fn thin_keys(keys: &[(f32, u32)]) -> Vec<(f32, u32)> {
    let gap = 1.0 / MAX_MORPH_RATE - 1e-4;
    let mut out: Vec<(f32, u32)> = Vec::with_capacity(keys.len());
    for (i, &k) in keys.iter().enumerate() {
        let last = i + 1 == keys.len();
        match out.last() {
            Some(&(t, _)) if k.0 - t < gap && !last => {}
            Some(&(t, _)) if k.0 - t < gap && out.len() > 1 => {
                // The last key replaces a kept key too close before it.
                *out.last_mut().expect("kept") = k;
            }
            _ => out.push(k),
        }
    }
    out
}

/// One frame of a morph: the stored positions (engine frame) quantised to 16 bits per axis
/// over the frame's bounds, and their unit normals octahedron-encoded in two signed bytes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MorphFrame {
    /// Position of the quantised 0 (engine frame, metres).
    pub offset: Vec3,
    /// Size of one quantisation step per axis.
    pub step: Vec3,
    /// Quantised positions, per stored position.
    pub positions: Vec<[u16; 3]>,
    /// Octahedron-encoded normals (signed bytes), per stored position.
    pub normals: Vec<[i8; 2]>,
}

impl MorphFrame {
    /// Quantises a frame (`None` when a position is not finite).
    pub fn quantise(positions: &[Vec3], normals: &[Vec3]) -> Option<MorphFrame> {
        let lo = positions
            .iter()
            .fold(Vec3::splat(f32::MAX), |m, p| m.min(*p));
        let hi = positions
            .iter()
            .fold(Vec3::splat(f32::MIN), |m, p| m.max(*p));
        if !(lo.is_finite() && hi.is_finite()) || positions.len() != normals.len() {
            return None;
        }
        let step = ((hi - lo) / f32::from(u16::MAX)).max(Vec3::splat(1e-9));
        let max = Vec3::splat(f32::from(u16::MAX));
        Some(MorphFrame {
            offset: lo,
            step,
            positions: positions
                .iter()
                .map(|p| {
                    ((*p - lo) / step)
                        .round()
                        .clamp(Vec3::ZERO, max)
                        .to_array()
                        .map(|c| c as u16)
                })
                .collect(),
            normals: normals.iter().map(|&n| oct_encode(n)).collect(),
        })
    }

    /// Position `i` (engine frame).
    pub fn position(&self, i: usize) -> Vec3 {
        self.offset + Vec3::from_array(self.positions[i].map(f32::from)) * self.step
    }

    /// Unit normal `i`.
    pub fn normal(&self, i: usize) -> Vec3 {
        oct_decode(self.normals[i])
    }
}

/// A unit vector in two signed bytes (octahedron mapping).
pub fn oct_encode(n: Vec3) -> [i8; 2] {
    let n = n.normalize_or(Vec3::Z);
    let n = n / (n.x.abs() + n.y.abs() + n.z.abs());
    let mut p = Vec2::new(n.x, n.y);
    if n.z < 0.0 {
        let s = Vec2::new(n.x.signum(), n.y.signum());
        p = (Vec2::ONE - Vec2::new(p.y.abs(), p.x.abs())) * s;
    }
    let q = (p.clamp(Vec2::splat(-1.0), Vec2::ONE) * 127.0).round();
    [q.x as i8, q.y as i8]
}

/// The unit vector of [`oct_encode`] (the GPU decodes the same way, `shaders/morph.wgsl`).
pub fn oct_decode(e: [i8; 2]) -> Vec3 {
    let p = Vec2::new(f32::from(e[0]), f32::from(e[1])) / 127.0;
    let z = 1.0 - p.x.abs() - p.y.abs();
    let t = (-z).max(0.0);
    let x = p.x + if p.x >= 0.0 { -t } else { t };
    let y = p.y + if p.y >= 0.0 { -t } else { t };
    Vec3::new(x, y, z).normalize_or(Vec3::Z)
}

/// Two frames of a morph and the weight of the second (`a == b`, weight 0 on a frame).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MorphPose {
    /// First frame.
    pub a: u32,
    /// Second frame.
    pub b: u32,
    /// Weight of `b` (0..1).
    pub weight: f32,
}

impl MorphPose {
    /// Frame `i` alone.
    pub const fn frame(i: u32) -> MorphPose {
        MorphPose {
            a: i,
            b: i,
            weight: 0.0,
        }
    }
}

/// The frames of a morph and its keys, shared by every mesh showing it.
#[derive(Debug, Clone, PartialEq)]
pub struct MorphData {
    /// `(time s, frame)` keys, sorted by time.
    pub keys: Vec<(f32, u32)>,
    /// The frames the keys show, then the rest shape (the stored mesh) as the last frame;
    /// per stored position.
    pub frames: Vec<MorphFrame>,
    /// Bounds over every frame (engine frame).
    pub bounds: Aabb,
    /// Frames the track stores (before thinning to [`MAX_MORPH_RATE`]).
    pub stored_frames: usize,
}

impl MorphData {
    /// Bytes held.
    pub fn bytes(&self) -> usize {
        self.frames
            .iter()
            .map(|f| f.positions.len() * 8 + 24)
            .sum::<usize>()
            + self.keys.len() * 8
    }
}

/// A decoded vertex morph on a built mesh, ready for the GPU.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshMorph {
    /// The clip's name, or the node's for a file's own track.
    pub name: String,
    /// The frames (shared between models showing the same stored mesh).
    pub data: Arc<MorphData>,
    /// Built vertex → stored position (shared with the [`MorphBase`]).
    pub remap: Arc<[u32]>,
}

impl MeshMorph {
    /// The frames kept (the rest frame not counted).
    pub fn frame_count(&self) -> usize {
        self.data.frames.len().saturating_sub(1)
    }

    /// The bounds over every frame (engine frame).
    pub fn bounds(&self) -> Aabb {
        self.data.bounds
    }

    /// The rest shape's pose.
    pub fn rest(&self) -> MorphPose {
        MorphPose::frame(self.frame_count() as u32)
    }

    /// Length (s): the last key's time.
    pub fn duration(&self) -> f64 {
        self.data.keys.last().map_or(0.0, |k| f64::from(k.0))
    }

    /// The pose `t` seconds into the clip: linear between the keys' frames, the first and
    /// last frame held outside.
    pub fn pose_at(&self, t: f64) -> MorphPose {
        let keys = &self.data.keys;
        let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
            return self.rest();
        };
        if !t.is_finite() || t <= f64::from(first.0) {
            return MorphPose::frame(first.1);
        }
        if t >= f64::from(last.0) {
            return MorphPose::frame(last.1);
        }
        let next = keys.partition_point(|k| f64::from(k.0) <= t);
        let (a, b) = (keys[next - 1], keys[next]);
        let span = f64::from(b.0 - a.0);
        let weight = if span > 0.0 {
            ((t - f64::from(a.0)) / span) as f32
        } else {
            1.0
        };
        MorphPose {
            a: a.1,
            b: b.1,
            weight,
        }
    }

    /// The pose `t` seconds into the clip played in a loop.
    pub fn looped(&self, t: f64) -> MorphPose {
        let d = self.duration();
        if d > 0.0 && t.is_finite() {
            self.pose_at(t.rem_euclid(d))
        } else {
            self.pose_at(0.0)
        }
    }

    /// Positions and unit normals of a pose per built vertex (the CPU reference of the GPU
    /// blend: positions and normals linear between the two frames, normals renormalised).
    pub fn sample(&self, pose: MorphPose) -> (Vec<Vec3>, Vec<Vec3>) {
        let frames = &self.data.frames;
        let last = frames.len() - 1;
        let fa = &frames[(pose.a as usize).min(last)];
        let fb = &frames[(pose.b as usize).min(last)];
        let w = pose.weight.clamp(0.0, 1.0);
        self.remap
            .iter()
            .map(|&r| {
                let r = r as usize;
                let p = fa.position(r).lerp(fb.position(r), w);
                let n = fa.normal(r).lerp(fb.normal(r), w).normalize_or(Vec3::Z);
                (p, n)
            })
            .unzip()
    }

    /// Bytes held (the frames, shared, and the vertex map).
    pub fn bytes(&self) -> usize {
        self.data.bytes() + self.remap.len() * 4
    }
}

/// A morphing part of a model: the node, its built mesh, the base its tracks decode
/// against and the file's own morph (played in a loop), if the file has one.
#[derive(Debug, Clone, PartialEq)]
pub struct PartMorph {
    /// The node (index into `Model::nodes`).
    pub node: usize,
    /// The node's built mesh (the part's).
    pub mesh: Arc<crate::model::MeshAsset>,
    /// What tracks decode against.
    pub base: Arc<MorphBase>,
    /// The file's own track on the node's mesh ([`own_track`]), decoded.
    pub own: Option<Arc<MeshMorph>>,
}

/// A ship gun's crew figure playing its clip at the gun's elevation: one link of a gun's
/// `MngExtAnim` ([`ExtAnimManager`]) with the clip resolved and bound under the figure's
/// dummy. The body plays the clip's morph, the headgear (the clip's node tracks) moves
/// rigidly.
#[derive(Debug, Clone, PartialEq)]
pub struct GunCrew {
    /// The gun's root node (the manager's).
    pub gun: usize,
    /// The dummy whose `ExtAnimCtl` names the clip (the figure hangs below it).
    pub node: usize,
    /// The manager's range: the gun's elevation (degrees) the clip follows.
    pub range: Driver,
    /// The `ExtAnimCtl`'s range, spread over the clip.
    pub driver: Driver,
    /// The clip.
    pub clip: Arc<Clip>,
    /// The morphing parts the clip's morph tracks drive (index into `Model::morphs`), each
    /// with the morph decoded on the part's mesh.
    pub bodies: Vec<(usize, Arc<MeshMorph>)>,
    /// The clip's node tracks bound below [`Self::node`], if any found its node.
    pub binding: Option<ClipBinding>,
}

impl GunCrew {
    /// Clip time at the gun's elevation `degrees` ([`ExtAnimManager::clip_time`]): the
    /// clip's first key at the bottom of the range, its last key at the top.
    pub fn time_at(&self, degrees: f32) -> f64 {
        ExtAnimManager::clip_time(self.range, self.driver, degrees, self.clip.duration())
    }

    /// Whether the figure moves at all (a body or a bound node track).
    pub fn moves(&self) -> bool {
        !self.bodies.is_empty() || self.binding.is_some()
    }
}

/// The gun crews of `model` ([`GunCrew`]): every link of every gun's manager whose clip is
/// found (in the files of the figures placed under its dummy, the gun's file, then the
/// `.anm` files) and drives a figure below the dummy, by its morph tracks (matched to the
/// morphing parts by the angle-bracket rule, [`crate::anim::binding_key`]) or its node
/// tracks. A body shown by an earlier crew's mesh gets a mesh of its own, so each gun's
/// figures pose apart. Links whose clip drives nothing are left out (their figures keep
/// their stored shape).
pub fn gun_crews(vfs: &Vfs, cache: &mut AssetCache, model: &mut Model) -> Vec<GunCrew> {
    let mut out = Vec::new();
    let mut claimed: Vec<*const MeshAsset> = Vec::new();
    for manager in model.ext_managers.clone() {
        for link in &manager.links {
            let Some(clip) = find_clip(vfs, cache, link) else {
                tracing::debug!("gun crew clip {} not found", link.clip);
                continue;
            };
            let mut bodies = Vec::new();
            for track in &clip.morphs {
                let key = binding_key(&track.node);
                let under = |pm: &PartMorph| model.is_descendant(pm.node, link.node);
                let name = |pm: &PartMorph| binding_key(&model.nodes[pm.node].name);
                let Some(part) = model
                    .morphs
                    .iter()
                    .position(|pm| under(pm) && name(pm).eq_ignore_ascii_case(key))
                    .or_else(|| {
                        model
                            .morphs
                            .iter()
                            .position(|pm| under(pm) && variant_key_matches(key, name(pm)))
                    })
                else {
                    continue;
                };
                let Some(morph) = clip_body(vfs, cache, &clip, &track.node, &model.morphs[part])
                else {
                    tracing::debug!("{}: its morph does not fit the gun crew figure", clip.name);
                    continue;
                };
                own_mesh(model, part, &mut claimed);
                bodies.push((part, morph));
            }
            let binding =
                ClipBinding::new_with_variants(model, clip.clone(), link.node, Some(link.driver));
            let crew = GunCrew {
                gun: manager.node,
                node: link.node,
                range: manager.range,
                driver: link.driver,
                clip,
                bodies,
                binding,
            };
            if crew.moves() {
                out.push(crew);
            }
        }
    }
    out
}

/// The clip of `link`: in its source files in order, then in the first library file
/// holding a clip of that name (a variant crew library places its own figures but plays
/// the clips of the base one), then in the `.anm` files.
fn find_clip(vfs: &Vfs, cache: &mut AssetCache, link: &ExtAnimLink) -> Option<Arc<Clip>> {
    let in_file = |cache: &mut AssetCache, file: &str| {
        cache.clips(vfs, file).ok().and_then(|clips| {
            clips
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case(&link.clip))
                .cloned()
        })
    };
    for source in &link.sources {
        if let Some(c) = in_file(cache, source) {
            return Some(c);
        }
    }
    let library = crate::unit::library_index(vfs, cache);
    if let Some(c) = library
        .clip_file(&link.clip)
        .and_then(|file| in_file(cache, file))
    {
        return Some(c);
    }
    cache.anm_clip(vfs, &link.clip)
}

/// The morph of `clip`'s track on `node` decoded on the morphing part `pm` (cached by clip,
/// node and mesh size, as the tower crews' clips).
fn clip_body(
    vfs: &Vfs,
    cache: &mut AssetCache,
    clip: &Clip,
    node: &str,
    pm: &PartMorph,
) -> Option<Arc<MeshMorph>> {
    let base = pm.base.clone();
    let key = format!("{}|{}|{}|{}", clip.source, clip.name, node, base.count());
    let decoded = (!cache.has_morph(&key))
        .then(|| crate::crew::face::clip_morph(vfs, cache, clip, node, &base.raw.positions))
        .flatten();
    let data = cache.morph_data(key, || {
        let d = decoded?;
        let keys = d.keys.iter().map(|&(t, f)| (t, f as u32)).collect();
        base.data(keys, &d.frames)
    })?;
    Some(Arc::new(base.with(&clip.name, data)))
}

/// Gives morphing part `part` a mesh of its own if an earlier crew's body already shows its
/// mesh (the same library figure placed on several mounts shares one built mesh); the part
/// list follows.
fn own_mesh(model: &mut Model, part: usize, claimed: &mut Vec<*const MeshAsset>) {
    let pm = &model.morphs[part];
    let ptr = Arc::as_ptr(&pm.mesh);
    if !claimed.contains(&ptr) {
        claimed.push(ptr);
        return;
    }
    let (node, old) = (pm.node, pm.mesh.clone());
    let fresh = Arc::new((*old).clone());
    claimed.push(Arc::as_ptr(&fresh));
    for p in model
        .parts
        .iter_mut()
        .filter(|p| p.node == node && Arc::ptr_eq(&p.mesh, &old))
    {
        p.mesh = fresh.clone();
    }
    model.morphs[part].mesh = fresh;
}

/// The morph track of a scene that targets mesh record `mesh` (the `.dat` layout: no
/// `AnimationObject`, the track's target is the mesh; `anm.md`, "Mesh morphs in `.dat`
/// files").
pub fn own_track(scene: &Scene, mesh: ObjectId) -> Option<MorphTrack> {
    scene
        .controllers
        .iter()
        .filter(|c| c.target == mesh && c.class.is_empty())
        .find_map(|c| match controllers::decode(c).ok()? {
            ControllerBody::Track(t) => match t.keys {
                TrackKeys::Morph(m) => Some(m),
                _ => None,
            },
            _ => None,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad() -> Mesh {
        use opensh_formats::scene::Face;
        let face = |p: [u16; 3]| Face {
            positions: p,
            uvs: p,
            material: 0,
        };
        Mesh {
            id: ObjectId(1),
            unknown8: 0,
            positions: vec![
                [0.0, 0.0, 0.0],
                [0.1, 0.0, 0.0],
                [0.1, 0.1, 0.0],
                [0.0, 0.1, 0.0],
            ],
            faces: vec![face([0, 1, 2]), face([0, 2, 3])],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            uv_channels: Vec::new(),
            normals: None,
        }
    }

    #[test]
    fn octahedron_normals_round_trip() {
        for n in [
            Vec3::X,
            -Vec3::Y,
            Vec3::Z,
            -Vec3::Z,
            Vec3::new(0.3, -0.5, -0.8).normalize(),
            Vec3::new(-0.7, 0.1, 0.2).normalize(),
        ] {
            let d = oct_decode(oct_encode(n));
            assert!(d.dot(n) > 0.999, "{n} -> {d}");
        }
    }

    #[test]
    fn base_maps_built_vertices_to_stored_positions() {
        let raw = quad();
        let base = MorphBase::new(&raw, &[0], 0, None).expect("base");
        let built = build_mesh(&raw, &[0], 0, None);
        assert_eq!(base.remap.len(), built.positions.len());
        for (v, &r) in built.positions.iter().zip(base.remap.iter()) {
            assert!((*v - frame::point(raw.positions[r as usize])).length() < 1e-6);
        }
    }

    #[test]
    fn poses_blend_between_keys_and_the_rest_is_last() {
        let raw = quad();
        let base = MorphBase::new(&raw, &[0], 0, None).expect("base");
        let lifted: Vec<[f32; 3]> = raw.positions.iter().map(|p| [p[0], p[1], 0.05]).collect();
        let m = base
            .morph(
                "t",
                vec![(0.0, 0), (1.0, 1)],
                &[raw.positions.clone(), lifted],
            )
            .expect("morph");
        assert_eq!(m.frame_count(), 2);
        assert_eq!(m.rest(), MorphPose::frame(2));
        let p = m.pose_at(0.25);
        assert_eq!((p.a, p.b), (0, 1));
        assert!((p.weight - 0.25).abs() < 1e-6);
        assert_eq!(m.pose_at(5.0), MorphPose::frame(1));
        assert_eq!(m.looped(1.25).a, 0);
        // A quarter of the way: z (engine −z) a quarter of 0.5 m.
        let (pos, normals) = m.sample(p);
        for v in &pos {
            assert!((v.z + 0.125).abs() < 1e-3, "{v}");
        }
        for n in &normals {
            assert!((n.length() - 1.0).abs() < 1e-3);
        }
        // The rest frame is the stored mesh.
        let (rest, _) = m.sample(m.rest());
        for (v, &r) in rest.iter().zip(m.remap.iter()) {
            assert!((*v - frame::point(raw.positions[r as usize])).length() < 1e-4);
        }
    }

    #[test]
    fn frames_that_do_not_fit_the_mesh_are_refused() {
        let raw = quad();
        let base = MorphBase::new(&raw, &[0], 0, None).expect("base");
        assert!(
            base.morph("t", vec![(0.0, 0)], &[vec![[0.0; 3]; 3]])
                .is_none()
        );
        assert!(base.morph("t", vec![], &[]).is_none());
    }

    /// A gun crew figure on `quad` whose clip lifts it over 0.4 s in three frames.
    fn gun_crew() -> (GunCrew, Vec<Vec<[f32; 3]>>) {
        use opensh_formats::controllers::MorphKey;
        let raw = quad();
        let base = MorphBase::new(&raw, &[0], 0, None).expect("base");
        let lift =
            |z: f32| -> Vec<[f32; 3]> { raw.positions.iter().map(|p| [p[0], p[1], z]).collect() };
        let frames = vec![lift(0.0), lift(0.02), lift(0.05)];
        let keys = vec![(0.0, 0), (0.2, 1), (0.4, 2)];
        let morph = Arc::new(
            base.morph("P_40mm_00", keys.clone(), &frames)
                .expect("morph"),
        );
        let range = Driver {
            min: -5.0,
            max: 75.0,
        };
        let clip = Arc::new(Clip {
            name: "P_40mm_00".into(),
            source: "crew.dat".into(),
            tracks: Vec::new(),
            morphs: vec![crate::anim::MorphClipTrack {
                node: "<P_40mm_AXA00>".into(),
                flags: crate::anim::TrackFlags::default(),
                keys: keys
                    .iter()
                    .map(|&(time, frame)| MorphKey {
                        time,
                        frame: frame as u16,
                    })
                    .collect(),
                frame_count: Some(3),
                vertex_count: Some(4),
            }],
            unresolved: Vec::new(),
        });
        let crew = GunCrew {
            gun: 0,
            node: 1,
            range,
            driver: range,
            clip,
            bodies: vec![(0, morph)],
            binding: None,
        };
        (crew, frames)
    }

    #[test]
    fn a_gun_crew_poses_its_clips_ends_at_the_ends_of_the_range() {
        let (crew, frames) = gun_crew();
        let morph = &crew.bodies[0].1;
        let low = morph.pose_at(crew.time_at(-5.0));
        let high = morph.pose_at(crew.time_at(75.0));
        assert_eq!(
            low,
            MorphPose::frame(morph.data.keys[0].1),
            "first key at −5°"
        );
        assert_eq!(
            high,
            MorphPose::frame(morph.data.keys.last().expect("keys").1),
            "last key at 75°"
        );
        // The shapes are the first and last stored frames (engine z is the stored −z).
        for (pose, frame) in [(low, &frames[0]), (high, &frames[2])] {
            let (pos, _) = morph.sample(pose);
            for (v, &r) in pos.iter().zip(morph.remap.iter()) {
                let want = frame::point(frame[r as usize]);
                assert!((*v - want).length() < 1e-4, "{v} vs {want}");
            }
        }
        // Halfway up the range: the middle key.
        let mid = morph.pose_at(crew.time_at(35.0));
        assert!(mid.a == 1 && mid.weight.abs() < 1e-5, "{mid:?}");
        assert!(crew.moves());
    }

    #[test]
    fn a_body_shown_by_an_earlier_crew_gets_its_own_mesh() {
        use crate::model::{ModelNode, Part};
        let raw = quad();
        let base = Arc::new(MorphBase::new(&raw, &[0], 0, None).expect("base"));
        let mesh = Arc::new(build_mesh(&raw, &[0], 0, None));
        let node = |name: &str| ModelNode {
            name: name.into(),
            parent: None,
            local: glam::Mat4::IDENTITY,
        };
        let mut model = Model {
            nodes: vec![node("<P_3iS_AXA00>"), node("<P_3iS_AXA00>")],
            ..Model::default()
        };
        for n in 0..2 {
            model.parts.push(Part {
                name: model.nodes[n].name.clone(),
                node: n,
                transform: glam::Mat4::IDENTITY,
                mesh: mesh.clone(),
            });
            model.morphs.push(PartMorph {
                node: n,
                mesh: mesh.clone(),
                base: base.clone(),
                own: None,
            });
        }
        let mut claimed = Vec::new();
        own_mesh(&mut model, 0, &mut claimed);
        own_mesh(&mut model, 1, &mut claimed);
        assert!(
            Arc::ptr_eq(&model.morphs[0].mesh, &mesh),
            "the first keeps it"
        );
        assert!(
            !Arc::ptr_eq(&model.morphs[1].mesh, &mesh),
            "the second has its own"
        );
        assert!(Arc::ptr_eq(&model.parts[1].mesh, &model.morphs[1].mesh));
        assert!(Arc::ptr_eq(&model.parts[0].mesh, &mesh));
        assert_eq!(*model.morphs[1].mesh, *mesh, "the same geometry");
    }

    #[test]
    fn dense_keys_are_thinned_to_the_rate() {
        let keys: Vec<(f32, u32)> = (0..126).map(|i| (i as f32 / 125.0, i)).collect();
        let kept = thin_keys(&keys);
        assert_eq!(kept.first(), Some(&(0.0, 0)));
        assert_eq!(kept.last(), Some(&(1.0, 125)));
        // Keys every 8 ms: one kept every fifth (40 ms) at most 30 a second.
        assert!(kept.len() <= 32 && kept.len() >= 20, "{}", kept.len());
        for w in kept.windows(2) {
            assert!(w[1].0 - w[0].0 > 1.0 / MAX_MORPH_RATE - 1e-3);
        }
        // Sparse keys stay as they are.
        let sparse = [(0.0, 0), (0.1, 1), (0.2, 2)];
        assert_eq!(thin_keys(&sparse), sparse);
    }
}
