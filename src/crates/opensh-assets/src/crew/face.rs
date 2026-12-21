//! Faces: the heads' expression and mouth morphs (`data/Animations/OFF_Face01.anm`;
//! layout `notes/formats/anm.md`, "Vertex morph data") and the blink timing of the head's
//! `FacialExpression` controller.
//!
//! - **Expressions** (`ExpressionNormal/Happy/Angry/Scared`, the head's `ExpressionNames`):
//!   two frames each, eyes open (frame 0) and closed (frame 1; the frames differ only at eye
//!   height, Likely a blink).
//! - **Mouth shapes** (`SpeechNormal/…`, the `LipsSync` controller's `MorphSetNames`): eight
//!   frames, picked by the lip-sync shape `s` through the clip's key `s` (`crate::crew::lips`).
//! - Both are masked morph tracks: they store only the coordinates that move; the rest of
//!   the face keeps the head mesh's positions. A face is the head mesh plus the
//!   expression's change and the mouth's change from the rest face.

use std::collections::HashMap;
use std::sync::Arc;

use opensh_core::rng::fmix64;
use opensh_formats::controllers::{
    self, ControllerBody, MorphFrames, MorphTrack, TrackKeys, Value,
};
use opensh_formats::scene::Mesh;
use opensh_vfs::Vfs;

use super::BodyMorph;
use super::lips::MouthPose;
use crate::anim::{Clip, binding_key};
use crate::model::{AssetCache, MeshAsset, build_mesh};

/// Expression names when the head does not list them (the stock names).
pub const EXPRESSIONS: [&str; 4] = [
    "ExpressionNormal",
    "ExpressionHappy",
    "ExpressionAngry",
    "ExpressionScared",
];
/// Mouth-shape set names when the head does not list them (the stock names).
pub const SPEECH_SETS: [&str; 4] = ["SpeechNormal", "SpeechHappy", "SpeechAngry", "SpeechScared"];

/// Blink timing from the head's `FacialExpression` controller (seconds). *Our reading* of
/// the property names: a blink every `low`..`high` seconds, closing over `down`, staying
/// closed `stay`, opening over `up`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blink {
    /// Shortest time between blinks (`LowTime`).
    pub low: f32,
    /// Longest time between blinks (`HighTime`).
    pub high: f32,
    /// Closing time (`SpeedDown`).
    pub down: f32,
    /// Time closed (`StayDown`).
    pub stay: f32,
    /// Opening time (`SpeedUp`).
    pub up: f32,
}

impl Default for Blink {
    /// The values of the stock heads.
    fn default() -> Self {
        Blink {
            low: 0.5,
            high: 6.0,
            down: 0.08,
            stay: 0.04,
            up: 0.08,
        }
    }
}

impl Blink {
    /// How closed the eyes are at `t` seconds (0 open .. 1 closed) for a figure `seed`:
    /// one blink per slot of the mean interval, at a place in the slot that varies with the
    /// slot (stateless, so any time can be sampled).
    pub fn closed_at(&self, t: f64, seed: u64) -> f32 {
        let length = f64::from(self.down + self.stay + self.up);
        let slot = f64::from(self.low + self.high) * 0.5;
        if !t.is_finite() || slot <= length || length <= 0.0 {
            return 0.0;
        }
        let k = (t / slot).floor();
        let h = fmix64(seed ^ (k as i64 as u64).wrapping_mul(0x2545_F491_4F6C_DD1D));
        let start = k * slot + (h as f64 / u64::MAX as f64) * (slot - length);
        let x = (t - start) as f32;
        if x < 0.0 {
            0.0
        } else if x < self.down {
            x / self.down.max(1e-3)
        } else if x < self.down + self.stay {
            1.0
        } else if x < self.down + self.stay + self.up {
            1.0 - (x - self.down - self.stay) / self.up.max(1e-3)
        } else {
            0.0
        }
    }
}

/// Morale (fraction of the maximum) below which a calm face looks scared, with crew life
/// (`CrewCues::life`; *guess*; the observer, 2026-12-13: faces show morale).
pub const LOW_MORALE: f32 = 0.35;
/// Fatigue (fraction of the maximum) from which the eyelids hang, with crew life
/// (`CrewCues::life`; *guess*; the observer, 2026-12-13: faces show fatigue).
pub const TIRED_FROM: f32 = 0.3;
/// How far the lids hang at full fatigue (0 open .. 1 closed; *guess*).
pub const TIRED_LIDS: f32 = 0.45;

/// The expression a face shows with crew life (`CrewCues::life`; without it the graph's
/// alone): the graph's (`expression`, lower case) unless it is the calm one, which low
/// morale turns scared (*our choice*: no happy face from morale alone, a fresh crew starts
/// at its maximum; the graphs cheer on a hit).
pub fn mood_expression(expression: &str, morale: Option<f32>) -> &str {
    match morale {
        Some(m) if expression == "expressionnormal" && m < LOW_MORALE => "expressionscared",
        _ => expression,
    }
}

/// How far a tired man's eyelids hang with crew life (0..[`TIRED_LIDS`]; without it the
/// lids follow the blinks alone).
pub fn tired_lids(fatigue: f32) -> f32 {
    if !fatigue.is_finite() {
        return 0.0;
    }
    ((fatigue - TIRED_FROM) / (1.0 - TIRED_FROM)).clamp(0.0, 1.0) * TIRED_LIDS
}

/// What a face shows (default: calm, eyes open, mouth closed).
#[derive(Debug, Clone, PartialEq)]
pub struct FaceState {
    /// Expression set (lower case).
    pub expression: String,
    /// Mouth-shape set (lower case).
    pub lips: String,
    /// Eyes closed 0..1.
    pub closed: f32,
    /// The mouth.
    pub mouth: MouthPose,
}

impl Default for FaceState {
    fn default() -> Self {
        FaceState {
            expression: "expressionnormal".into(),
            lips: "speechnormal".into(),
            closed: 0.0,
            mouth: MouthPose::REST,
        }
    }
}

/// A head's face morphs, ready to pose.
#[derive(Debug, Clone)]
pub struct FaceRig {
    /// The morphed node's binding name (`OFF_Face01`).
    pub node: String,
    /// The head mesh as stored and its material count.
    mesh: Mesh,
    slots: usize,
    /// Expression (lower case) → open and closed eyes.
    expressions: HashMap<String, [Vec<[f32; 3]>; 2]>,
    /// Mouth-shape set (lower case) → its decoded clip (frames and keys).
    speech: HashMap<String, BodyMorph>,
    /// Blink timing.
    pub blink: Blink,
    /// The eyes (`EyeBall` controllers).
    pub eyes: Vec<super::eyes::EyeBall>,
}

impl FaceRig {
    /// The face of a head file (its first mesh node and the clips its controllers name);
    /// `None` when the head has no mesh or no clip decodes.
    pub fn load(vfs: &Vfs, cache: &mut AssetCache, head: &str) -> Option<FaceRig> {
        let scene = cache.scene(vfs, head).ok()?;
        let node = scene.nodes.iter().find(|n| scene.mesh(n.mesh).is_some())?;
        let mesh = scene.mesh(node.mesh)?.clone();
        let slots = node.materials.len().max(1);
        let morph_node = binding_key(scene.name(node.id).unwrap_or("")).to_string();
        let mut expressions_names: Vec<String> = Vec::new();
        let mut speech_names: Vec<String> = Vec::new();
        let mut blink = Blink::default();
        for c in &scene.controllers {
            let Ok(body) = controllers::decode(c) else {
                continue;
            };
            let Some(tree) = body.tree() else { continue };
            let list = |k: &str| -> Vec<String> {
                match tree.get(k) {
                    Some(Value::Array(items)) => items
                        .iter()
                        .filter_map(|v| v.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect(),
                    _ => Vec::new(),
                }
            };
            match c.class.as_str() {
                "FacialExpression" => {
                    expressions_names = list("ExpressionNames");
                    let f = |k: &str, d: f32| {
                        tree.get(k)
                            .and_then(Value::as_f32)
                            .filter(|v| v.is_finite() && *v > 0.0)
                            .unwrap_or(d)
                    };
                    let d = Blink::default();
                    blink = Blink {
                        low: f("LowTime", d.low),
                        high: f("HighTime", d.high),
                        down: f("SpeedDown", d.down),
                        stay: f("StayDown", d.stay),
                        up: f("SpeedUp", d.up),
                    };
                }
                "LipsSync" => speech_names = list("MorphSetNames"),
                _ => {}
            }
        }
        if expressions_names.is_empty() {
            expressions_names = EXPRESSIONS.iter().map(|s| s.to_string()).collect();
        }
        if speech_names.is_empty() {
            speech_names = SPEECH_SETS.iter().map(|s| s.to_string()).collect();
        }
        let mut rig = FaceRig {
            node: morph_node,
            mesh,
            slots,
            expressions: HashMap::new(),
            speech: HashMap::new(),
            blink,
            eyes: super::eyes::EyeBall::of_scene(&scene),
        };
        for name in &expressions_names {
            let Some(m) = rig.morph(vfs, cache, name) else {
                continue;
            };
            let open = m.frames.first().cloned();
            let closed = m.frames.get(1).cloned().or_else(|| open.clone());
            if let (Some(o), Some(c)) = (open, closed) {
                rig.expressions.insert(name.to_ascii_lowercase(), [o, c]);
            }
        }
        for name in &speech_names {
            if let Some(m) = rig.morph(vfs, cache, name) {
                rig.speech.insert(name.to_ascii_lowercase(), m);
            }
        }
        (!rig.expressions.is_empty() || !rig.speech.is_empty()).then_some(rig)
    }

    fn morph(&self, vfs: &Vfs, cache: &mut AssetCache, clip: &str) -> Option<BodyMorph> {
        let clip = cache.anm_clip(vfs, clip)?;
        clip_morph(vfs, cache, &clip, &self.node, &self.mesh.positions)
    }

    /// Number of expressions and mouth-shape sets decoded.
    pub fn counts(&self) -> (usize, usize) {
        (self.expressions.len(), self.speech.len())
    }

    /// The rest face (as stored).
    pub fn rest(&self) -> &[[f32; 3]] {
        &self.mesh.positions
    }

    /// The positions of mouth shape `shape` of a set (rest for an unknown set or shape).
    fn shape(&self, set: &str, shape: i32) -> Option<&[[f32; 3]]> {
        let m = self.speech.get(set)?;
        let key = usize::try_from(shape).ok()?;
        let frame = m.keys.get(key)?.1;
        m.frames.get(frame).map(Vec::as_slice)
    }

    /// The face's positions for `state` (head mesh order, as stored).
    pub fn positions(&self, state: &FaceState) -> Vec<[f32; 3]> {
        let rest = &self.mesh.positions;
        let mut out = rest.clone();
        let add = |out: &mut Vec<[f32; 3]>, frame: &[[f32; 3]], w: f32| {
            if w == 0.0 || frame.len() != rest.len() {
                return;
            }
            for ((o, p), r) in out.iter_mut().zip(frame).zip(rest) {
                for k in 0..3 {
                    o[k] += (p[k] - r[k]) * w;
                }
            }
        };
        let expression = self
            .expressions
            .get(&state.expression)
            .or_else(|| self.expressions.get("expressionnormal"));
        if let Some([open, closed]) = expression {
            let c = state.closed.clamp(0.0, 1.0);
            add(&mut out, open, 1.0 - c);
            add(&mut out, closed, c);
        }
        let set = if self.speech.contains_key(&state.lips) {
            state.lips.as_str()
        } else {
            "speechnormal"
        };
        let m = state.mouth;
        if !m.is_rest() {
            if let Some(a) = self.shape(set, m.a) {
                add(&mut out, a, 1.0 - m.f.clamp(0.0, 1.0));
            }
            if let Some(b) = self.shape(set, m.b) {
                add(&mut out, b, m.f.clamp(0.0, 1.0));
            }
        }
        out
    }

    /// The face mesh for `state` (normals recomputed; one submesh per material slot of
    /// the head node, like the figure's head part).
    pub fn mesh(&self, state: &FaceState) -> MeshAsset {
        // Normals from the posed shape (stored ones are the rest pose's).
        let posed = Mesh {
            positions: self.positions(state),
            normals: None,
            ..self.mesh.clone()
        };
        let slots: Vec<usize> = (0..self.slots).collect();
        build_mesh(&posed, &slots, slots.len(), None)
    }

    /// Bytes held (decoded frames).
    pub fn bytes(&self) -> usize {
        let v = self.mesh.positions.len() * 12;
        v * (1 + self.expressions.len() * 2)
            + self
                .speech
                .values()
                .map(|m| m.frames.len() * v)
                .sum::<usize>()
    }
}

/// Decodes a morph track onto a mesh's stored positions: the dense layout (every
/// coordinate per frame) or the masked one (only the coordinates the frame's bit mask
/// names; the others keep `rest`). Positions are `i16 × scale + offset` (the frame header's
/// two `f32`; `notes/formats/anm.md`).
pub fn decode_morph(track: &MorphTrack, rest: &[[f32; 3]]) -> Option<BodyMorph> {
    match &track.frames {
        MorphFrames::Frames { .. } => BodyMorph::decode(track, rest.len()).map(|mut m| {
            m.frames.retain(|f| f.len() == rest.len());
            m
        }),
        MorphFrames::Raw(raw) => {
            let (frames, _) = masked_frames(raw, rest)?;
            BodyMorph::from_frames(track, frames)
        }
    }
}

/// The frames of a masked morph block: `u32 F`, `u32 V`, F × (`f32 scale`, `f32 offset`,
/// V × `i16`), then a bit mask over the 3 × N coordinates (`⌈3N/8⌉` bytes, lowest bit
/// first) with V bits set. Returns the frames and the masked coordinate count.
pub fn masked_frames(raw: &[u8], rest: &[[f32; 3]]) -> Option<(Vec<Vec<[f32; 3]>>, usize)> {
    let u32_at = |o: usize| -> Option<u32> {
        raw.get(o..o + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let f = u32_at(0)? as usize;
    let v = u32_at(4)? as usize;
    let frame_len = 8usize.checked_add(v.checked_mul(2)?)?;
    let frames_end = 8usize.checked_add(f.checked_mul(frame_len)?)?;
    let coords = rest.len() * 3;
    let mask = raw.get(frames_end..)?;
    if mask.len() != coords.div_ceil(8) || f == 0 {
        return None;
    }
    let set: Vec<usize> = (0..coords)
        .filter(|&i| mask[i / 8] >> (i % 8) & 1 == 1)
        .collect();
    if set.len() != v {
        return None;
    }
    let flat_rest: Vec<f32> = rest.iter().flatten().copied().collect();
    let frames = (0..f)
        .map(|k| {
            let o = 8 + k * frame_len;
            let scale = f32::from_le_bytes(raw[o..o + 4].try_into().unwrap_or([0; 4]));
            let offset = f32::from_le_bytes(raw[o + 4..o + 8].try_into().unwrap_or([0; 4]));
            let (scale, offset) = if scale.is_finite() && offset.is_finite() {
                (scale, offset)
            } else {
                (0.0, 0.0)
            };
            let mut flat = flat_rest.clone();
            for (j, &c) in set.iter().enumerate() {
                let q = i16::from_le_bytes([raw[o + 8 + 2 * j], raw[o + 9 + 2 * j]]);
                flat[c] = f32::from(q) * scale + offset;
            }
            flat.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect()
        })
        .collect();
    Some((frames, v))
}

/// The decoded morph of `clip` for the node `node` (re-reads the clip's file), on a mesh
/// whose stored positions are `rest`.
pub fn clip_morph(
    vfs: &Vfs,
    cache: &mut AssetCache,
    clip: &Clip,
    node: &str,
    rest: &[[f32; 3]],
) -> Option<BodyMorph> {
    let scene = cache.scene(vfs, &clip.source).ok()?;
    let mut track = None;
    for c in &scene.controllers {
        if c.class != controllers::ANIMATION_OBJECT_CLASS {
            continue;
        }
        if let Ok(ControllerBody::AnimationObject(a)) = controllers::decode(c)
            && a.name.eq_ignore_ascii_case(&clip.name)
        {
            track = a
                .bindings
                .iter()
                .find(|b| binding_key(&b.node).eq_ignore_ascii_case(binding_key(node)))
                .map(|b| b.track);
            break;
        }
    }
    let id = track?;
    let c = scene.controllers.iter().find(|c| c.id == id)?;
    match controllers::decode(c).ok()? {
        ControllerBody::Track(t) => match &t.keys {
            TrackKeys::Morph(m) => decode_morph(m, rest),
            _ => None,
        },
        _ => None,
    }
}

/// Shared face rigs per head file.
#[derive(Debug, Default)]
pub struct FaceKit {
    rigs: HashMap<String, Option<Arc<FaceRig>>>,
}

impl FaceKit {
    /// The rig of a head file, once.
    pub fn rig(&mut self, vfs: &Vfs, cache: &mut AssetCache, head: &str) -> Option<Arc<FaceRig>> {
        let key = head.to_ascii_lowercase();
        if let Some(r) = self.rigs.get(&key) {
            return r.clone();
        }
        let rig = FaceRig::load(vfs, cache, head).map(Arc::new);
        self.rigs.insert(key, rig.clone());
        rig
    }

    /// Bytes held.
    pub fn bytes(&self) -> usize {
        self.rigs.values().flatten().map(|r| r.bytes()).sum()
    }
}

#[cfg(test)]
impl FaceRig {
    /// A face with one vertex and no morphs, the stock blink timing and no eyes (tests).
    pub(crate) fn bare() -> FaceRig {
        FaceRig {
            node: "Face".into(),
            mesh: Mesh {
                id: opensh_formats::container::ObjectId(0),
                unknown8: 0,
                positions: vec![[0.0; 3]],
                faces: Vec::new(),
                uvs: Vec::new(),
                uv_channels: Vec::new(),
                normals: None,
            },
            slots: 1,
            expressions: HashMap::new(),
            speech: HashMap::new(),
            blink: Blink::default(),
            eyes: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests;
