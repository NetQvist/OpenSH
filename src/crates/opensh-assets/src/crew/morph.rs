//! Body morphs decoded and baked into clips shared by every figure.

use opensh_core::bounds::Aabb;

use super::*;

/// A body's vertex-morph track decoded (`anm.md`, "Body morphs"): absolute positions of
/// the body mesh's vertices per frame, in the original frame and units.
#[derive(Debug, Clone, PartialEq)]
pub struct BodyMorph {
    /// (time, frame) keys sorted by time.
    pub keys: Vec<(f32, usize)>,
    /// Frames: one position per vertex of the body mesh.
    pub frames: Vec<Vec<[f32; 3]>>,
}

impl BodyMorph {
    /// Decodes a dense morph track body: frame `f` vertex `v` is `i16 × scale + offset`,
    /// with `scale` and `offset` the frame header's two `f32` and three packed values per
    /// vertex (x, y, z). `None` when the frames do not match `vertices` or are not
    /// decodable. Masked tracks: [`face::decode_morph`].
    pub fn decode(track: &controllers::MorphTrack, vertices: usize) -> Option<BodyMorph> {
        let MorphFrames::Frames {
            vertex_count,
            frames,
        } = &track.frames
        else {
            return None;
        };
        if *vertex_count as usize != vertices * 3 || frames.is_empty() {
            return None;
        }
        let frames: Vec<Vec<[f32; 3]>> = frames
            .iter()
            .map(|f| {
                let h = f.header;
                let scale = f32::from_le_bytes([h[0], h[1], h[2], h[3]]);
                let offset = f32::from_le_bytes([h[4], h[5], h[6], h[7]]);
                let (scale, offset) = if scale.is_finite() && offset.is_finite() {
                    (scale, offset)
                } else {
                    (0.0, 0.0)
                };
                f.data
                    .chunks_exact(3)
                    .map(|c| [c[0], c[1], c[2]].map(|v| f32::from(v as i16) * scale + offset))
                    .collect()
            })
            .collect();
        Self::from_frames(track, frames)
    }

    /// A morph from decoded frames and the track's keys (keys naming a missing frame are
    /// dropped); `None` without frames.
    pub fn from_frames(
        track: &controllers::MorphTrack,
        frames: Vec<Vec<[f32; 3]>>,
    ) -> Option<BodyMorph> {
        if frames.is_empty() {
            return None;
        }
        let mut keys: Vec<(f32, usize)> = track
            .keys
            .iter()
            .filter(|k| k.time.is_finite() && usize::from(k.frame) < frames.len())
            .map(|k| (k.time, usize::from(k.frame)))
            .collect();
        keys.sort_by(|a, b| a.0.total_cmp(&b.0));
        if keys.is_empty() {
            keys.push((0.0, 0));
        }
        Some(BodyMorph { keys, frames })
    }

    /// The times a clip of `duration` seconds bakes this morph at: its start, every key
    /// time inside the clip and its end (ascending, at least [`BAKE_TIME_EPSILON`] apart).
    /// Between two of them [`Self::sample`] is linear, so blending the baked frames
    /// linearly gives the morph itself.
    pub fn bake_times(&self, duration: f64) -> Vec<f64> {
        let d = if duration.is_finite() {
            duration.max(0.0)
        } else {
            0.0
        };
        let mut times = vec![0.0];
        for &(t, _) in &self.keys {
            let t = f64::from(t);
            let last = times[times.len() - 1];
            if t >= last + BAKE_TIME_EPSILON && t <= d - BAKE_TIME_EPSILON {
                times.push(t);
            }
        }
        times.push(d);
        times
    }

    /// Positions at `t` seconds: linear between the keys' frames, held outside.
    pub fn sample(&self, t: f64) -> Vec<[f32; 3]> {
        let (first, last) = (self.keys[0], self.keys[self.keys.len() - 1]);
        if t <= f64::from(first.0) {
            return self.frames[first.1].clone();
        }
        if t >= f64::from(last.0) {
            return self.frames[last.1].clone();
        }
        let next = self.keys.partition_point(|k| f64::from(k.0) <= t);
        let (a, b) = (self.keys[next - 1], self.keys[next]);
        let span = f64::from(b.0 - a.0);
        let f = if span > 0.0 {
            ((t - f64::from(a.0)) / span) as f32
        } else {
            1.0
        };
        self.frames[a.1]
            .iter()
            .zip(&self.frames[b.1])
            .map(|(p, q)| [0, 1, 2].map(|k| p[k] + (q[k] - p[k]) * f))
            .collect()
    }
}

/// The body a clip's poses belong to: the built rest mesh (topology, UVs, submeshes), the
/// stored mesh (faces, for the normals) and per built vertex its stored position index.
#[derive(Debug, Clone)]
pub struct BodyRest {
    /// The built rest mesh.
    pub mesh: Arc<MeshAsset>,
    /// The stored mesh.
    pub raw: Mesh,
    /// Built vertex → stored position index.
    pub remap: Vec<u32>,
}

impl BodyRest {
    /// The rest of a stored mesh with `slots` materials; `None` when it has no positions.
    /// Faces past them take the first, as in the figure's model (`ModelBuilder`): both must
    /// split into the same submeshes.
    pub fn new(raw: Mesh, slots: usize) -> Option<BodyRest> {
        let slots: Vec<usize> = (0..slots.max(1)).collect();
        let mesh = Arc::new(build_mesh(&raw, &slots, slots[0], None));
        // Built vertex → stored position: build once more with each position's index as
        // its coordinates and read it back.
        let unit = crate::frame::point([1.0, 0.0, 0.0]).x;
        let tagged = Mesh {
            positions: (0..raw.positions.len()).map(|i| [i as f32; 3]).collect(),
            ..raw.clone()
        };
        let remap: Vec<u32> = build_mesh(&tagged, &slots, slots[0], None)
            .positions
            .iter()
            .map(|p| (p.x / unit).round().max(0.0) as u32)
            .collect();
        (remap.len() == mesh.positions.len()
            && remap.iter().all(|&r| (r as usize) < raw.positions.len()))
        .then_some(BodyRest { mesh, raw, remap })
    }

    /// Number of stored positions.
    pub fn count(&self) -> usize {
        self.raw.positions.len()
    }

    /// The built mesh for stored positions (engine frame): positions remapped, normals
    /// from the shape.
    pub fn mesh_for(&self, positions: &[Vec3]) -> Option<MeshAsset> {
        let (positions, normals) = self.posed(positions)?;
        let bounds = bounds_of(&positions).unwrap_or(self.mesh.bounds);
        Some(MeshAsset {
            positions,
            normals,
            bounds,
            ..(*self.mesh).clone()
        })
    }

    /// The built mesh's positions and normals for stored positions (engine frame), in
    /// the built mesh's vertex order: [`Self::mesh_for`] without the rest of the mesh,
    /// whose uvs, indices and submeshes are [`Self::mesh`]'s.
    pub fn posed(&self, positions: &[Vec3]) -> Option<(Vec<Vec3>, Vec<Vec3>)> {
        if positions.len() != self.count() {
            return None;
        }
        let normals = crate::model::angle_weighted_normals(positions, &self.raw);
        let pick = |v: &[Vec3]| {
            self.remap
                .iter()
                .map(|&r| v[r as usize])
                .collect::<Vec<_>>()
        };
        Some((pick(positions), pick(&normals)))
    }

    /// Bytes held.
    pub fn bytes(&self) -> usize {
        mesh_bytes(&self.mesh) + self.remap.len() * 4 + self.raw.positions.len() * 12
    }
}

/// One baked body pose: the stored positions (engine frame), quantised to 16 bits per
/// coordinate over the clip's bounds ([`BakedClip::quant`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BodyFrame {
    /// Quantised positions.
    pub positions: Vec<[u16; 3]>,
}

impl BodyFrame {
    /// Bytes held.
    pub fn bytes(&self) -> usize {
        self.positions.len() * 6
    }
}

/// A clip ready for figures: its node tracks and the body baked at the morph's key times
/// ([`BodyMorph::bake_times`]).
#[derive(Debug, Clone)]
pub struct BakedClip {
    /// The clip (node tracks: head, headgear, binocular sockets).
    pub clip: Arc<Clip>,
    /// Times of the baked frames (seconds, ascending, from 0 to the clip's duration; one
    /// per body frame when the clip has a body morph).
    pub times: Vec<f64>,
    /// The body pose per baked frame (empty when the clip has no body morph: the figure
    /// keeps the rest body).
    pub bodies: Vec<BodyFrame>,
    /// Dequantisation of [`BodyFrame::positions`]: (offset, step) per axis.
    pub quant: (Vec3, Vec3),
    /// The body the poses belong to (shared by every clip of the kit).
    pub rest: Option<Arc<BodyRest>>,
}

impl BakedClip {
    /// The clip's length (seconds).
    pub fn duration(&self) -> f64 {
        self.clip.duration()
    }

    /// The baked frame nearest to `t` seconds into the clip.
    pub fn frame_at(&self, t: f64) -> usize {
        match self.frames_between(t) {
            Some((_, j, x)) if x >= 0.5 => j,
            Some((i, _, _)) => i,
            None => 0,
        }
    }

    /// The baked frames around `t` seconds into the clip and the weight of the second:
    /// `(i, j, w)` with `j = i + 1` between frames, `w` the share of the span between them
    /// (`w` 0 and `i == j` on a frame). Not rounded: the data's shake clips move parts of
    /// the body several metres a second between keys 0.04 s apart, so even a millisecond
    /// off would show.
    pub fn frames_around(&self, t: f64) -> (usize, usize, f32) {
        let Some((i, j, x)) = self.frames_between(t) else {
            return (0, 0, 0.0);
        };
        let w = x as f32;
        if w <= 0.0 {
            (i, i, 0.0)
        } else if w >= 1.0 {
            (j, j, 0.0)
        } else {
            (i, j, w)
        }
    }

    /// The baked frames around `t` (clamped into the clip) and the exact share of the way
    /// from the first to the second (0..1); `None` without two frame times.
    fn frames_between(&self, t: f64) -> Option<(usize, usize, f64)> {
        let n = self.times.len();
        if n < 2 || !t.is_finite() {
            return None;
        }
        let t = t.clamp(self.times[0], self.times[n - 1]);
        let j = self.times.partition_point(|&x| x <= t).clamp(1, n - 1);
        let i = j - 1;
        let span = self.times[j] - self.times[i];
        let x = if span > 0.0 {
            ((t - self.times[i]) / span).clamp(0.0, 1.0)
        } else {
            1.0
        };
        Some((i, j, x))
    }

    /// The body's stored positions (engine frame) `t` seconds into the clip as a figure
    /// shows them: the baked frames around `t` blended by [`Self::frames_around`]'s
    /// weight. `None` without a body.
    pub fn stored_at(&self, t: f64) -> Option<Vec<Vec3>> {
        let (i, j, w) = self.frames_around(t);
        let mut p = self.positions(i)?;
        if j != i
            && let Some(q) = self.positions(j)
        {
            for (a, b) in p.iter_mut().zip(q) {
                *a = a.lerp(b, w);
            }
        }
        Some(p)
    }

    /// The stored positions of frame `i` (engine frame).
    pub fn positions(&self, i: usize) -> Option<Vec<Vec3>> {
        let (offset, step) = self.quant;
        let f = self.bodies.get(i)?;
        Some(
            f.positions
                .iter()
                .map(|q| offset + Vec3::from_array(q.map(f32::from)) * step)
                .collect(),
        )
    }

    /// Quantises poses (stored positions, engine frame) over their bounds.
    pub fn quantise(poses: &[Vec<Vec3>]) -> (Vec<BodyFrame>, (Vec3, Vec3)) {
        let all: Vec<Vec3> = poses.iter().flatten().copied().collect();
        let Some(Aabb { min: lo, max: hi }) = bounds_of(&all) else {
            return (Vec::new(), (Vec3::ZERO, Vec3::ZERO));
        };
        let step = ((hi - lo) / f32::from(u16::MAX)).max(Vec3::splat(1e-9));
        let frames = poses
            .iter()
            .map(|p| BodyFrame {
                positions: p
                    .iter()
                    .map(|v| {
                        ((*v - lo) / step)
                            .round()
                            .clamp(Vec3::ZERO, Vec3::splat(f32::from(u16::MAX)))
                            .to_array()
                            .map(|c| c as u16)
                    })
                    .collect(),
            })
            .collect();
        (frames, (lo, step))
    }

    /// The body mesh of baked frame `i`.
    pub fn body(&self, i: usize) -> Option<MeshAsset> {
        self.rest.as_ref()?.mesh_for(&self.positions(i)?)
    }

    /// Bytes held by the baked poses.
    pub fn bytes(&self) -> usize {
        self.bodies.iter().map(BodyFrame::bytes).sum()
    }
}

/// The bounds of some points (`None` when empty or not finite).
pub fn bounds_of(points: &[Vec3]) -> Option<Aabb> {
    let lo = points.iter().fold(Vec3::splat(f32::MAX), |m, p| m.min(*p));
    let hi = points.iter().fold(Vec3::splat(f32::MIN), |m, p| m.max(*p));
    (lo.is_finite() && hi.is_finite() && !points.is_empty()).then_some(Aabb { min: lo, max: hi })
}

/// Approximate bytes of a mesh asset.
pub fn mesh_bytes(m: &MeshAsset) -> usize {
    m.positions.len() * 32 + m.uv1.as_ref().map_or(0, |u| u.len() * 8) + m.indices.len() * 4
}
