//! Wakes on the sea: the CPU side (`documentation/rendering/effects/wakes.md`, "Effects", "Wakes").
//!
//! Each wake becomes a small record for the ocean shader (`shaders/ocean.wgsl`,
//! `sample_wakes`): the bow position and heading for the analytic parts (Kelvin waves, bow
//! wave, side wash) and a polyline of stern positions with a half width and an intensity
//! per point for the foam trail. Positions are relative to the camera (the shader's
//! surface coordinates), so they stay exact far from the render origin.
//!
//! Trail model (our choice, tuned by eye against `notes/observed/presentation/environment.md` and
//! `notes/observed/presentation/exterior-rendering.md`: a white wash at the stern 2–3 beams wide fading into a long
//! narrow pale band): the turbulent wake widens slowly with distance behind the stern
//! (`∝ d^0.4`, between the `d^(1/5)` … `d^(1/2)` growth of far and near turbulent ship
//! wakes reported in the literature, e.g. Milgram, Peltzer and Griffin, "Turbulent ship
//! wakes", 1993) and its intensity decays exponentially with age.

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};

use std::f32::consts::TAU;

use super::particles::{Particle, ParticleGroups, emitted};
use super::sprites::SpriteLayer;
use super::{
    HullStrip, OwnedWake, StripFoam, WakeKind, WakeStrip, hash_triple, heading_forward, rand3,
};
use crate::sinking::{MAX_PATCHES, Patch};
use opensh_core::math::smoothstep;

mod pack;
pub(crate) use pack::*;
mod physics;
pub use physics::*;
mod sea_track;
pub(crate) use sea_track::*;
mod trail;
pub(crate) use trail::*;
mod wash;
pub(crate) use wash::*;
#[cfg(test)]
mod model_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod turn_tests;

/// Most wakes drawn at once (the nearest are kept).
pub(crate) const MAX_WAKES: usize = 32;
/// Trail points of all wakes together.
pub(crate) const MAX_WAKE_POINTS: usize = 1024;
/// Points of the smoothed trail packed per wake (the curve through the stern's track,
/// resampled; [`curve_trail`]).
pub(crate) const MAX_POINTS_PER_WAKE: usize = 64;
/// Trail segments per chunk: the shader skips a chunk whose bounding circle is out of
/// reach of the pixel ([`WakeUniforms::chunks`]).
pub(crate) const CHUNK_SEGMENTS: usize = 8;
/// Chunks of all wakes together: each wake's trail starts a chunk of its own.
pub(crate) const MAX_WAKE_CHUNKS: usize = MAX_WAKE_POINTS / CHUNK_SEGMENTS + MAX_WAKES;
/// Track samples read per wake (the stern now, the history points and an interpolated end).
pub(crate) const MAX_TRACK_POINTS: usize = 130;
/// Largest change of direction between two packed trail points (rad, 6°): a turn keeps
/// its arc, not a polygon of long chords.
const MAX_STEP_TURN: f32 = 0.105;
/// Largest change of the band's swept width ([`curve_trail`], step 2) between two packed
/// trail points, per hull length (0.67 m for the boat): the widening in a turn is drawn as
/// the curve has it, not interpolated over a straight run's long step (30 m and more),
/// whose points slide along the trail with the stern from frame to frame and so caught or
/// missed the widening's edge (the band's edge jumped by metres from one frame to the next).
const MAX_STEP_WIDEN: f32 = 0.01;
/// Points of a synthesised straight trail.
const STRAIGHT_POINTS: usize = 12;
/// Standard gravity (m/s²).
const G: f32 = 9.81;
/// Kelvin wave height next to the hull per `U²/g` (low: the observed wakes show no wave
/// pattern in a moderate sea, `notes/observed/presentation/wake.md`).
const KELVIN_SCALE: f32 = 0.04;

/// `Wakes` uniform in `ocean.wgsl` (binding 4 of the ocean group).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct WakeUniforms {
    /// x: wake count (0 = no wakes: the shader skips every wake term), y: 1 = Kelvin waves,
    /// z: patch count, w: the foam animation's clock ([`foam_clock`]).
    pub params: [f32; 4],
    /// Four vec4 per wake, see [`pack`].
    pub wakes: [[f32; 4]; 4 * MAX_WAKES],
    /// Trail points: (x, z) relative to the camera, half width (m), intensity.
    pub points: [[f32; 4]; MAX_WAKE_POINTS],
    /// The world-fixed coordinate along the trail of each point (m, [`along`]), four per
    /// vec4.
    pub along: [[f32; 4]; MAX_WAKE_POINTS / 4],
    /// The foam's texture drift at each point (s at the full scroll, [`drift_at`]), four
    /// per vec4.
    pub drift: [[f32; 4]; MAX_WAKE_POINTS / 4],
    /// The calm band's damping at each point (0 … 1, [`CalmBand::at`]), four per vec4.
    pub calm: [[f32; 4]; MAX_WAKE_POINTS / 4],
    /// Sea-surface patches of sinking ships (see [`pack_patches`]).
    pub patches: [[f32; 4]; 2 * MAX_PATCHES],
    /// Per wake, two per vec4: the bow's coordinate along the track ([`run_coordinate`])
    /// and signed sideways speed relative to headway ([`bow_sweep`]).
    pub flow: [[f32; 4]; MAX_WAKES / 2],
    /// Per wake, four per vec4: a surface hull's strip of foam, its half width (m) from the
    /// centre line ([`strip_half_width`]).
    pub skirt: [[f32; 4]; MAX_WAKES / 4],
    /// Per wake: the radius round the bow within which its Kelvin waves and hull foam
    /// reach, its first trail chunk, its number of chunks ([`chunks`](Self::chunks)) and
    /// the foam layers it draws (bit mask, [`StripFoam`]'s `DisplayLayerN`).
    pub reach: [[f32; 4]; MAX_WAKES],
    /// Per trail chunk ([`CHUNK_SEGMENTS`] segments): the bounding circle of its points
    /// (centre x, z relative to the camera, radius) and their largest half width (negated
    /// where none of them has foam: the calm band's alone). A pixel
    /// farther from the circle than the trail's foam can reach skips the chunk's segments,
    /// and the whole trail when no chunk is in reach (the trails' bounds span kilometres
    /// round a convoy, and every sea pixel inside them ran both loops over all the points).
    pub chunks: [[f32; 4]; MAX_WAKE_CHUNKS],
    /// Per wake: the signed curvature of the path behind its bow (1/m, [`kelvin_bend`]) and
    /// the tangent of its Kelvin pattern's bright arms ([`kelvin_arm`]).
    pub kelvin: [[f32; 4]; MAX_WAKES],
    /// The foam layers ([`WakeFoamLayers::uniform`]): sizes relative to the first, frame
    /// rates, drifts of layers 1–2 and 3–4; then the foam's hue (rgb,
    /// `ocean::WaterLook::wake_chroma`) and its brightness over the water body's
    /// (`ocean::WaterLook::wake_over_body`); then its colour seen from under the water
    /// (linear rgb, `ocean::WaterLook::wake_under`).
    pub foam: [[f32; 4]; 6],
}

/// The four layers of the animated wake foam from the data's wake strip
/// (`notes/formats/val.md`, `ShipWake`: `LayerNTextureSize`, `LayerNSpeed`, the
/// `Speed[]` table's texture scroll at its highest ship speed), shared by every wake: the
/// foam is one world-anchored field (`ocean.wgsl`, "Cut foam").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WakeFoamLayers {
    /// Tile sizes (data units; only their ratios to the first are used).
    pub size: [f32; 4],
    /// Frames a second.
    pub rate: [f32; 4],
    /// Texture scroll (tiles a second) at full speed.
    pub scroll: [[f32; 2]; 4],
}

/// Share of the data's texture scroll the world-anchored layers drift at (*our choice*:
/// the strip's own frame is not known; the whole scroll read as tiles a second in world
/// axes slid the foam visibly over the sea).
const FOAM_DRIFT_SHARE: f32 = 0.35;

impl Default for WakeFoamLayers {
    /// The stock data's hull strips (the Type VIIC's and the warships' alike).
    fn default() -> Self {
        Self {
            size: [2.0, 2.5, 1.5, 3.0],
            rate: [12.0, 9.0, 10.0, 11.0],
            scroll: [[-0.07, -0.15], [0.1, -0.18], [0.07, -0.16], [-0.1, -0.13]],
        }
    }
}

impl WakeFoamLayers {
    /// Whether every value is finite and the sizes and rates positive.
    pub fn is_valid(&self) -> bool {
        self.size.iter().all(|v| v.is_finite() && *v > 0.0)
            && self.rate.iter().all(|v| v.is_finite() && *v >= 0.0)
            && self.scroll.iter().flatten().all(|v| v.is_finite())
    }

    /// The shader's rows: sizes relative to the first layer, rates, drifts. Rates and
    /// drifts are rounded to whole frames and tiles an hour, so the hour-long foam clock
    /// ([`foam_clock`]) wraps without a jump.
    pub(crate) fn uniform(&self) -> [[f32; 4]; 4] {
        let whole = |v: f32| (v * 3600.0).round() / 3600.0;
        let s0 = self.size[0];
        let d = |i: usize| self.scroll[i].map(|v| whole(FOAM_DRIFT_SHARE * v));
        let (d1, d2, d3, d4) = (d(0), d(1), d(2), d(3));
        [
            self.size.map(|s| s / s0),
            self.rate.map(whole),
            [d1[0], d1[1], d2[0], d2[1]],
            [d3[0], d3[1], d4[0], d4[1]],
        ]
    }
}

/// Mean and standard deviation of the wake foam pattern of `frames` as the shader reads it
/// (`ocean.wgsl`, `foam_layer`: the mean of linear RGB times alpha), over the first frame
/// (the frames are one animation of the same foam). The shader's lace stretches the pattern
/// to these (`wake_lace`), so each data set's frames give the same cover: the stock frames
/// average 0.44 (s.d. 0.25), the mods' 512² frames are much darker (0.18 in sRGB terms)
/// though the original draws both as a bright lace
/// (`documentation/rendering/effects/wake-foam-trail.md`, "Soft foam"). `[0.5, 0.25]` without
/// frames.
pub(crate) fn foam_frame_stats(frames: &[crate::scene::TextureData]) -> [f32; 2] {
    let Some(t) = frames.first() else {
        return [0.5, 0.25];
    };
    let srgb = t.color_space == crate::scene::ColorSpace::Srgb;
    let (mut sum, mut sum2, mut n) = (0.0f64, 0.0f64, 0usize);
    for px in t.pixels.chunks_exact(4) {
        let rgb = glam::Vec3::new(px[0] as f32, px[1] as f32, px[2] as f32) / 255.0;
        let rgb = if srgb {
            opensh_core::color::srgb_to_linear_rgb_clamped(rgb)
        } else {
            rgb
        };
        let v = f64::from((rgb.x + rgb.y + rgb.z) / 3.0 * px[3] as f32 / 255.0);
        sum += v;
        sum2 += v * v;
        n += 1;
    }
    if n == 0 {
        return [0.5, 0.25];
    }
    let mean = sum / n as f64;
    let sd = (sum2 / n as f64 - mean * mean).max(0.0).sqrt();
    [mean as f32, (sd as f32).max(0.02)]
}

/// Period (m, along and across the heading) of the noise breaking up a hull's foam in its
/// flow frame (`ocean.wgsl`, `wake_flow_streaks`): whole cells of every octave (7, 2.5, 13
/// and 26 m along; 1.6, 0.6, 6 and 7 m across).
pub(crate) const FLOW_PERIOD: [f64; 2] = [910.0, 168.0];

/// Where a wake's run wraps (m): 72 periods of the hull's breakup along (so that does not
/// show there; the trail's streaks, not tiled, change once every 65 km run).
pub(crate) const RUN_WRAP: f64 = 72.0 * FLOW_PERIOD[0];

/// The foam's coordinate along the track (m) at the hull centre of a wake that has run
/// `run` metres ([`crate::effects::Wake::run`]), wrapped ([`RUN_WRAP`]). The bow is half a
/// length ahead of it, the stern half a length behind, a trail point its distance along
/// the curve behind the stern: a parcel of water keeps its coordinate as the hull runs on,
/// whatever the heading, the speed, the camera or the render origin.
pub(crate) fn run_coordinate(run: f64) -> f32 {
    run.rem_euclid(RUN_WRAP) as f32
}

impl Default for WakeUniforms {
    fn default() -> Self {
        Self::zeroed()
    }
}
