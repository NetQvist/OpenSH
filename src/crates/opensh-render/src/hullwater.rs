//! Hulls in the water (`documentation/rendering/hulls-in-water.md`, "Hulls in the water"): the sea
//! deforms around each hull instead of being cut flat by it. Every frame the hulls near the
//! camera are written into a small height and foam map (one texture, about 256² texels over
//! a few hundred metres round the nearest hull) that the ocean shader adds to its waves:
//!
//! - under way: the bow wave's crest at the stem, the trough along the sides, the stern
//!   wave, the diverging crests of the Kelvin wake from bow and stern shoulders, all
//!   scaled by one height ([`bow_wave_height`]): growing with the speed head `U²/g` but
//!   held down by the draught Froude number and, past hull speed, by the length Froude
//!   number (a fast, light craft rides over its waves instead of heaping them up);
//! - surfacing: a bulge of water welling up over the hull before it breaks the surface,
//!   then water streaming off deck and casing (foam over and round the hull, particles
//!   pouring off the deck edges) and rings spreading from the hull and settling within
//!   about half a minute;
//! - diving: white water washing over the deck as it goes under, the sea closing over the
//!   hull and behind the tower with a swirl of foam.
//!
//! Engine-neutral and stateless like [`crate::screws`]: the caller describes the hulls in
//! plain values each frame ([`crate::Renderer::set_hull_water`]), including how long ago
//! the deck last crossed the sea level, so a frame renders the same after any history.
//! The numbers follow the physics of ship waves (the bow wave's height from the speed
//! head, the entrance angle and the draught Froude number: Noblesse, Hendrix, Faul and
//! Slutsky, "Simple analytical expressions for the height of the highest bow wave",
//! J. Ship Research 50, 2006; the wave pattern: Lighthill, *Waves in Fluids*, 1978, ch. 3)
//! and the
//! observations of the original (`notes/observed/presentation/wake.md`, `notes/observed/handling/diving.md`: low bow waves,
//! foam hugging the hull, a pale patch of white water over a hull going under); the
//! amplitudes and times are our choices (*guess*) within those.

use std::f32::consts::TAU;

use glam::{Vec2, Vec3};

use crate::effects::particles::{Particle, ParticleGroups, emitted};
use crate::effects::sprites::SpriteLayer;
use crate::effects::{heading_forward, rand3};
use crate::refill;
use opensh_core::math::smoothstep;

/// Texels along each side of the map.
pub const MAP_SIZE: usize = 256;
/// Most hulls written into the map (the nearest to the camera are kept).
pub const MAX_HULLS: usize = 16;
/// Hulls farther than this from the camera are not drawn into the map (m).
const RANGE: f32 = 900.0;
/// The footprint is evaluated on every `STEP`-th texel of the map and interpolated.
const STEP: usize = 2;
/// Standard gravity (m/s²).
const G: f32 = 9.81;
/// Seconds after the deck crossed the sea level beyond which nothing of the crossing
/// remains (the transients below have decayed to under 1 %).
pub const SETTLE_TIME: f32 = 40.0;
/// Mip levels of the map (256² down to 1²): the ocean's vertices read the level of their
/// own spacing, so a coarse mesh far from the camera draws the map low-passed instead of
/// catching its crests at random (spikes that came and went with the camera distance).
pub const MAP_LEVELS: usize = MAP_SIZE.trailing_zeros() as usize + 1;
/// Share of the highest bow wave (the run-up on the stem face) the map holds along the fore
/// body. *Our fit* to the original stock game at 16–17 kn (the water heaped along a Type
/// VIIC's fore body, its saddle tanks partly awash: `notes/observed/presentation/wake.md`).
const BOW_SHARE: f32 = 1.0;
/// The heaped water saturates towards this height (m): the original's big ships keep a low
/// bow wave at speed (a short curl at the stem, no tall sheet; same note).
const BOW_MAX: f32 = 1.0;
/// Length Froude number above which the hull starts to rise over its waves (semi-planing)
/// and the width of the fall-off beyond it.
const PLANING_FROUDE: f32 = 0.5;
const PLANING_WIDTH: f32 = 0.4;
/// Narrowest feature of the steady wave system (m): about two of the finest map's
/// evaluation steps (`STEP` texels of at least 0.625 m), so no crest is thinner than the
/// map can hold.
const MIN_FEATURE: f32 = 4.0;

/// Draught (m) of a hull of beam `beam` (m), for the bow wave: about 0.45 beams
/// (destroyers about 0.3, merchants and boats 0.45 … 0.75; *our estimate*), 0.8 … 9 m.
fn draught_estimate(beam: f32) -> f32 {
    (0.45 * beam).clamp(0.8, 9.0)
}

/// Height (m) of the water heaped beside the stem of a hull of waterline `length` and
/// `beam` (m) at `speed` (m/s); the trough, stern wave and diverging crests are fixed
/// shares of it.
///
/// The highest bow wave on the stem is `2.2 tan α · U²/g / (1 + F_D)` (Noblesse et al.
/// 2006, from model tests over a wide range of speeds and hull forms), with `α` the
/// waterline's half entrance angle and `F_D = U / √(g D)` the draught Froude number: it
/// grows like `U²` at low speed and only like `U` at high speed. Past about hull speed
/// (length Froude number `F_L = U / √(g L)` over 0.5) a light, fast hull rides up and its
/// wave system stops growing; the map's height falls off as `1 / (1 + ((F_L − 0.5) /
/// 0.4)²)`. Of that the map holds [`BOW_SHARE`], saturating towards [`BOW_MAX`]
/// (`M tanh(a / M)`, before the fall-off). Results: a boat of 67 m at 16 kn about 0.7 m, a
/// destroyer at 30 kn about 1.0 m, a fast motor boat of 33 m at 35 kn about 0.4 m, a
/// merchant at 10 kn about 0.7 m
/// (it was ten times that when the height was a share of `U²/2g` alone).
pub(crate) fn bow_wave_height(speed: f32, length: f32, beam: f32) -> f32 {
    let u = speed.max(0.0);
    if u <= 0.0 || length <= 0.0 || beam <= 0.0 {
        return 0.0;
    }
    let draught = draught_estimate(beam);
    let froude_draught = u / (G * draught).sqrt();
    // The waterline's half entrance angle (the fine entry over the first 15 % of the
    // length reaches the full half beam; its mean slope over twice that).
    let tan_entry = (0.5 * beam / (0.3 * length)).clamp(0.08, 0.35);
    let highest = 2.2 * tan_entry * u * u / G / (1.0 + froude_draught);
    let froude_length = u / (G * length).sqrt();
    let over = (froude_length - PLANING_FROUDE).max(0.0) / PLANING_WIDTH;
    BOW_MAX * (BOW_SHARE * highest / BOW_MAX).tanh() / (1.0 + over * over)
}

/// One hull in the water ([`HullWaterFrame`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullWater {
    /// Centre of the hull's waterplane (render frame, metres); `y` is the sea level there.
    pub position: Vec3,
    /// Compass heading (radians, 0 = −Z, as [`crate::Wake`]).
    pub heading: f32,
    /// Speed through the water (m/s, ahead positive).
    pub speed: f32,
    /// Waterline length and beam (m).
    pub length: f32,
    pub beam: f32,
    /// Height of the deck (casing) above the sea level (m); negative under water.
    pub deck: f32,
    /// Vertical speed of the hull (m/s, positive rising).
    pub rise_rate: f32,
    /// Seconds since the deck last crossed the sea level (going up: surfacing; going down:
    /// diving; the sign of `deck` tells which). [`f32::INFINITY`]: long ago.
    pub crossing_age: f32,
    /// Along-hull offset of the tower (superstructure) from the centre (m, + forward).
    pub tower: f32,
    /// Height of the tower's top above the deck (m; 0: none).
    pub tower_height: f32,
    /// Picks the random variation; keep it fixed for the hull.
    pub seed: u32,
    /// Waves washing along the waterline (0 … 1, the caller's measure of the sea moving
    /// against the hull; 0 in a calm sea): a band of broken white water against the side,
    /// at rest or under way (`documentation/rendering/hulls-in-water.md`).
    pub wash: f32,
}

/// The hulls of a frame ([`crate::Renderer::set_hull_water`]).
#[derive(Debug, Clone, Copy)]
pub struct HullWaterFrame<'a> {
    /// The hulls.
    pub hulls: &'a [HullWater],
}

/// The renderer's copy of a [`HullWaterFrame`].
#[derive(Debug, Clone, Default)]
pub(crate) struct HullWaterState {
    pub hulls: Vec<HullWater>,
    /// The stream sets' running nodes ([`crate::Renderer::set_hull_streams`]; kept apart
    /// from the hulls, set by their own call).
    pub streams: Vec<crate::HullStream>,
    /// The boats' hull bubble nodes ([`crate::Renderer::set_hull_bubbles`]).
    pub bubbles: Vec<crate::HullBubble>,
    /// The places of the hulls whose data draws the water off their casing (a stream set):
    /// [`drain`] leaves them out.
    pub streamed: Vec<Vec3>,
}

impl HullWaterState {
    /// Copies the frame, dropping hulls with non-finite or meaningless values.
    #[cfg(test)]
    pub fn from_frame(f: &HullWaterFrame<'_>) -> Self {
        let mut s = Self::default();
        s.refill(Some(f));
        s
    }

    /// Replaces this copy with `frame` (`None`: no hulls), dropping hulls with non-finite
    /// or meaningless values; the buffer is reused.
    pub fn refill(&mut self, frame: Option<&HullWaterFrame<'_>>) {
        let hulls = frame.map_or(&[][..], |f| f.hulls);
        refill::copy_filtered(&mut self.hulls, hulls, |h| {
            h.position.is_finite()
                && [
                    h.heading,
                    h.speed,
                    h.deck,
                    h.rise_rate,
                    h.tower,
                    h.tower_height,
                    h.wash,
                ]
                .iter()
                .all(|v| v.is_finite())
                && !h.crossing_age.is_nan()
                && h.length > 0.5
                && h.beam > 0.1
                && h.length.is_finite()
                && h.beam.is_finite()
        });
    }

    pub fn is_empty(&self) -> bool {
        self.hulls.is_empty()
    }
}

/// The height and foam map of a frame on the CPU (the reference the GPU's build and
/// [`HullField`] are checked against): `MAP_SIZE²` texels of (height m, foam 0 … 1,
/// aerated water 0 … 1, contact 0 … 1), row-major from `origin` (render frame x, z of texel (0, 0)'s
/// centre) along +x then +z, `texel` metres apart; `mips` are the coarser levels 1 …
/// `MAP_LEVELS − 1` (each texel the mean of four of the level below, as the GPU's mip
/// chain).
#[cfg(test)]
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HullMap {
    pub origin: Vec2,
    pub texel: f32,
    pub data: Vec<[f32; 4]>,
    pub mips: Vec<Vec<[f32; 4]>>,
}

/// Mip level of the hull map an ocean vertex reads: the level whose texel matches the
/// mesh's spacing there (`spacing` m, the radial spacing of the camera-centred grid, as
/// the wave cascades'), so the mesh never samples the map finer than it can draw.
/// `ocean.wgsl` (`hull_lod`) computes the same; this copy is the tests'.
#[cfg(test)]
pub(crate) fn mesh_lod(spacing: f32, texel: f32) -> f32 {
    ((spacing / texel).log2() - MESH_LOD_BIAS).clamp(0.0, (MAP_LEVELS - 1) as f32)
}

/// Levels finer than the radial spacing's that the mesh reads (the grid's angular spacing
/// is a third of its radial one; `ocean.wgsl`'s `HULL_MESH_LOD_BIAS`).
#[cfg(test)]
const MESH_LOD_BIAS: f32 = 1.0;

/// The coarser levels of a `MAP_SIZE²` level-0 map (2×2 box filter).
#[cfg(test)]
fn mip_chain(level0: &[[f32; 4]]) -> Vec<Vec<[f32; 4]>> {
    let mut out: Vec<Vec<[f32; 4]>> = Vec::with_capacity(MAP_LEVELS - 1);
    let mut n = MAP_SIZE;
    while n > 1 {
        let src: &[[f32; 4]] = out.last().map_or(level0, |v| v.as_slice());
        let m = n / 2;
        let mut level = vec![[0.0f32; 4]; m * m];
        for j in 0..m {
            for i in 0..m {
                let at = |di: usize, dj: usize| src[(2 * j + dj) * n + 2 * i + di];
                let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
                let cell = &mut level[j * m + i];
                for k in 0..4 {
                    cell[k] = 0.25 * (a[k] + b[k] + c[k] + d[k]);
                }
            }
        }
        out.push(level);
        n = m;
    }
    out
}

#[cfg(test)]
impl HullMap {
    /// Texels of `level` (0: [`Self::data`]) and its side.
    pub fn level(&self, level: usize) -> (&[[f32; 4]], usize) {
        match level {
            0 => (&self.data, MAP_SIZE),
            l => (&self.mips[l - 1], MAP_SIZE >> l),
        }
    }

    /// Trilinear sample at render-frame (x, z) and fractional mip `lod`, as the GPU's
    /// sampler (clamped to the edge; zero outside the map).
    #[cfg(test)]
    pub fn sample_lod(&self, x: f32, z: f32, lod: f32) -> [f32; 4] {
        let corner = self.origin - Vec2::splat(0.5 * self.texel);
        let extent = self.texel * MAP_SIZE as f32;
        let (fx, fz) = ((x - corner.x) / extent, (z - corner.y) / extent);
        if !(0.0..=1.0).contains(&fx) || !(0.0..=1.0).contains(&fz) {
            return [0.0; 4];
        }
        let lod = lod.clamp(0.0, (MAP_LEVELS - 1) as f32);
        let l0 = lod.floor() as usize;
        let l1 = (l0 + 1).min(MAP_LEVELS - 1);
        let bilinear = |l: usize| {
            let (data, n) = self.level(l);
            let u = (fx * n as f32 - 0.5).clamp(0.0, (n - 1) as f32);
            let v = (fz * n as f32 - 0.5).clamp(0.0, (n - 1) as f32);
            let (i, j) = (u.floor() as usize, v.floor() as usize);
            let (i1, j1) = ((i + 1).min(n - 1), (j + 1).min(n - 1));
            let (fu, fv) = (u - i as f32, v - j as f32);
            let mut out = [0.0; 4];
            for (c, o) in out.iter_mut().enumerate() {
                let a = data[j * n + i][c] + (data[j * n + i1][c] - data[j * n + i][c]) * fu;
                let b = data[j1 * n + i][c] + (data[j1 * n + i1][c] - data[j1 * n + i][c]) * fu;
                *o = a + (b - a) * fv;
            }
            out
        };
        let (a, b) = (bilinear(l0), bilinear(l1));
        let t = lod - l0 as f32;
        std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t)
    }

    /// Side of the map (m).
    #[cfg(test)]
    pub fn extent(&self) -> f32 {
        self.texel * MAP_SIZE as f32
    }

    /// Bilinear sample at render-frame (x, z); zero outside.
    pub fn sample(&self, x: f32, z: f32) -> [f32; 4] {
        let u = (x - self.origin.x) / self.texel;
        let v = (z - self.origin.y) / self.texel;
        let max = (MAP_SIZE - 1) as f32;
        if !(0.0..=max).contains(&u) || !(0.0..=max).contains(&v) {
            return [0.0; 4];
        }
        let (i, j) = (
            (u.floor() as usize).min(MAP_SIZE - 2),
            (v.floor() as usize).min(MAP_SIZE - 2),
        );
        let (fu, fv) = (u - i as f32, v - j as f32);
        let at = |i: usize, j: usize| self.data[j * MAP_SIZE + i];
        let mut out = [0.0; 4];
        for (c, o) in out.iter_mut().enumerate() {
            let a = at(i, j)[c] + (at(i + 1, j)[c] - at(i, j)[c]) * fu;
            let b = at(i, j + 1)[c] + (at(i + 1, j + 1)[c] - at(i, j + 1)[c]) * fu;
            *o = a + (b - a) * fv;
        }
        out
    }

    /// Height (m) at render-frame (x, z).
    pub fn height(&self, x: f32, z: f32) -> f32 {
        self.sample(x, z)[0]
    }
}

/// Waterline half breadth `x` metres behind the stem (as the wakes': a fine entry over the
/// first 15 %, narrower at the stern).
pub(crate) fn half_breadth(length: f32, beam: f32, x: f32) -> f32 {
    if !(0.0..=length).contains(&x) {
        return 0.0;
    }
    0.5 * beam
        * (x / (0.15 * length)).clamp(0.0, 1.0).sqrt()
        * (1.0 - 0.35 * smoothstep(0.85 * length, length, x))
}

/// Distance (m) from the waterplane's outline, negative inside, at hull-frame (x behind
/// the stem, y to the side).
fn outline_distance(length: f32, beam: f32, x: f32, y: f32) -> f32 {
    if x < 0.0 {
        return Vec2::new(x, y).length();
    }
    if x > length {
        let end = 0.5 * beam * 0.65;
        return Vec2::new(x - length, (y.abs() - end).max(0.0)).length();
    }
    y.abs() - half_breadth(length, beam, x)
}

fn gauss(t: f32) -> f32 {
    (-t * t).exp()
}

/// Height, foam and aerated water one hull adds at hull-frame (x m behind the stem, y m to
/// the side). Zero far ahead of the stem; zero everywhere when stopped and long settled.
/// `amp` is the hull's bow wave height ([`bow_wave_height`]). `shaders/hull_map.wgsl`
/// (`hull_sample`) computes the same: keep both in step.
fn hull_sample_amp(h: &HullWater, amp: f32, x: f32, y: f32) -> [f32; 4] {
    let (l, b) = (h.length, h.beam);
    // Most of the map lies outside every term below; this is most of its cost.
    let ay = y.abs();
    // The steady wave system: nothing ahead of the bow wave, nor beyond the widest of its
    // terms (bow, trough, stern, the diverging crests' outer edge).
    let steady_out = x < -0.12 * l || {
        let bow_reach = if x < 0.6 * l {
            4.0 * (0.6 * b + 0.03 * l)
        } else {
            0.0
        };
        let side_reach = if x < 0.9 * l { 4.0 * b } else { 5.0 * b };
        let crest = 0.5 * b + 0.45 * (x - 0.05 * l).max(0.0) + 2.0 + 0.03 * l + MIN_FEATURE;
        ay > 0.5 * b + bow_reach.max(side_reach).max(crest)
    };
    let o = outline_distance(l, b, x, y);
    let outside = o.max(0.0);
    // A crossing: nothing beyond its rings and the foam and aerated water round the hull.
    let rising = h.rise_rate > 0.05 && h.deck < 0.5 && h.deck > -6.0;
    let age = h.crossing_age.max(0.0);
    let transient_out = (age >= SETTLE_TIME || outside > 25.0 + 3.3 * age)
        && (!rising || outside > 2.5 * b + 0.3 * l);
    if steady_out && transient_out {
        return [0.0; 4];
    }
    let inside = 1.0 - smoothstep(-0.4, 0.3, o);
    let (mut height, mut foam, mut aerated) = (0.0f32, 0.0f32, 0.0f32);
    // Water left on the deck just after it broke the surface (m above the sea level).
    let mut film = None;

    // Under way: the steady wave system, full with the deck above the water, fading as
    // the hull goes under (its submerged wake is the shader's).
    let u = h.speed.max(0.0);
    let steady = smoothstep(-2.0, 0.3, h.deck);
    if amp > 1e-4 && steady > 0.0 && !steady_out {
        // Each term only where it is not negligible (most of the map lies outside all of
        // them; this is most of the map's cost). Lengths along the hull no shorter than
        // MIN_FEATURE: a short hull's crests stay as wide as the map can hold.
        let along = (0.07 * l).max(MIN_FEATURE);
        // The bow wave: water heaped against the stem and the bow shoulders.
        // Steep on its outer face (the heaped water seen from the side, foam on its face).
        let bow_scale = 0.35 * b + 0.02 * l;
        // Steep at the stem, a long crest heaped along the fore body behind it (the water
        // piled against the sides from the stem to about the tower, the casing awash in
        // it: the observer's screenshots of the original at 16 kn).
        let bow = if x < 0.6 * l && outside < 4.0 * bow_scale {
            let crest_x = (0.1 * l).max(0.5 * along);
            let run = if x < crest_x {
                along
            } else {
                (0.2 * l).max(along)
            };
            let bow_x = gauss((x - crest_x) / run);
            amp * bow_x * (-outside / bow_scale).exp()
        } else {
            0.0
        };
        // The trough along the sides amidships.
        let trough = if x > 0.3 * l && x < 0.92 * l && outside < 4.0 * b {
            let mid = smoothstep(0.3 * l, 0.45 * l, x) * (1.0 - smoothstep(0.8 * l, 0.92 * l, x));
            -0.45 * amp * mid * (-outside / (0.9 * b)).exp()
        } else {
            0.0
        };
        // The stern wave rising behind the hull, its crest a crest length behind the stern
        // (rising from the transom, not stepping up beside it: a step is more than the
        // ocean's mesh can draw).
        let stern_x = l + along;
        let stern = if (x - stern_x).abs() < 3.5 * along && ay < 5.0 * b {
            // Rounded on the centre line (no cusp for the mesh to clip).
            let across = (ay * ay + 0.25 * b * b).sqrt() - 0.5 * b;
            0.5 * amp * gauss((x - stern_x) / along) * (-across / (1.3 * b)).exp()
        } else {
            0.0
        };
        // Diverging crests from the bow and stern shoulders, about 20° off the track, low
        // and decaying with distance (the slopes of the full pattern are the shader's).
        let mut diverging = 0.0;
        for (start, side, share) in [(0.05 * l, 0.5 * b, 0.44), (l, 0.35 * b, 0.32)] {
            let d = x - start;
            let crest = side + 0.36 * d;
            let w = 0.5 * MIN_FEATURE + 0.01 * l + 0.03 * d;
            // Only near the crest (and the trough just inside it).
            if d > 0.0 && ay > crest - 4.5 * w && ay < crest + 2.5 * w {
                let decay =
                    (l / (l + d)).sqrt() * (-d / (2.5 * l)).exp() * smoothstep(0.0, 0.1 * l, d);
                diverging += share
                    * amp
                    * decay
                    * (gauss((ay - crest) / w) - 0.5 * gauss((ay - crest + 1.6 * w) / w));
            }
        }
        let wave = bow + trough + stern + diverging;
        // Nothing far ahead of the stem: the bow wave's own reach is a few metres.
        let ahead = smoothstep(-0.12 * l, -0.02 * l, x);
        height += steady * wave * ahead;
        // White water on the water heaped along the fore body (its face towards a camera
        // near the water carries the foam: the original at 16–17 kn, the observer's
        // screenshots) and on the stern wave's top.
        // (Only on the crest close against the side: spread out to where the heaped water
        // is a tenth of its height it drew a rounded white blob round the bow, the shader's
        // hull foam does the rest: `documentation/rendering/effects/wakes.md`, "Hull foam".)
        let white = 0.8 * smoothstep(0.55, 0.85, bow / (amp + 1e-4)) * ahead
            + 0.4 * (stern / (0.45 * amp + 1e-4) - 0.7).clamp(0.0, 1.0);
        foam = foam.max(steady * white.min(1.0) * smoothstep(1.0, 4.0, u));
    }

    let t = h.crossing_age.max(0.0);
    // Surfacing, before the deck breaks the surface: water welling up over the hull.
    if h.rise_rate > 0.05 && h.deck < 0.5 && h.deck > -6.0 {
        let footprint = gauss((x - 0.5 * l) / (0.45 * l)) * gauss(ay / (0.8 * b + 2.0));
        let lift = 0.6 * h.rise_rate.min(1.5) * (h.deck.min(0.0) / 3.0).exp();
        height += lift * footprint;
        // Pale, churned water over the hull, the first foam as the casing nears the top.
        aerated = aerated.max((3.0 * lift).min(1.0) * footprint);
        foam = foam.max(smoothstep(-1.5, 0.3, h.deck) * 0.7 * footprint);
    }
    if t < SETTLE_TIME {
        let fade = 1.0 - smoothstep(0.6 * SETTLE_TIME, SETTLE_TIME, t);
        if h.deck >= 0.0 {
            // Surfaced: water streaming off deck and casing into a ring of foam hugging
            // the hull, rings spreading out and settling.
            let off = (-t / 4.0).exp() * (-outside / 2.5).exp();
            foam = foam.max(off * fade);
            // A sheet of water on the casing, draining over its edges within a few seconds
            // (drawn as the sea's surface over the deck, white).
            let depth = 0.45 * (-t / 1.5).exp();
            if depth > 0.03 {
                film = Some(h.deck + depth);
                foam = foam.max(inside * (-t / 2.5).exp());
            }
            aerated = aerated.max((-t / 8.0).exp() * (-outside / 6.0).exp() * fade);
            let r = 1.0 + 2.2 * t;
            let w = 1.5 + 0.35 * t;
            let amp = 0.45 * (b / 6.0).clamp(0.5, 1.5) * (-t / 6.0).exp() * fade;
            let ring = gauss((outside - r) / w) - 0.6 * gauss((outside - r + 1.8 * w) / w);
            height += amp * ring * (1.0 - inside);
            foam = foam.max(0.6 * (-t / 3.0).exp() * gauss((outside - r) / w) * fade);
        } else {
            // Diving: white water washing over the deck as it goes under, the sea closing
            // over the hull (a pale patch of churned water, `notes/observed/handling/diving.md`).
            let shallow = 1.0 - smoothstep(0.0, 4.0, -h.deck);
            let over = gauss(ay / (0.5 * b + 1.0))
                * smoothstep(-0.05 * l, 0.05 * l, x)
                * (1.0 - smoothstep(0.95 * l, 1.1 * l, x));
            foam = foam.max(0.8 * shallow * over * (-t / 10.0).exp() * fade);
            aerated = aerated.max(shallow.max(0.4 * (-t / 15.0).exp()) * over * fade);
            let sink = (-h.rise_rate).clamp(0.0, 1.5);
            height -= 0.25 * sink * shallow * over;
            // The sea closing behind the tower as its top goes under.
            if h.tower_height > 0.0 {
                let top = h.deck + h.tower_height;
                let closing = (1.0 - smoothstep(0.0, 2.5, -top)) * smoothstep(-1.0, 0.0, -top);
                let tx = 0.5 * l - h.tower;
                let s = gauss((x - tx - 3.0) / 6.0) * gauss(ay / 2.5);
                foam = foam.max(0.9 * closing * s);
                height += 0.3 * closing * s;
            }
            // A low ring drawn in towards the hull.
            let r = (12.0 - 2.0 * t).max(0.0);
            height -= 0.15 * (-t / 5.0).exp() * gauss((outside - r) / 2.0) * shallow * fade;
        }
    }
    // Waves washing along the waterline, at rest or under way: broken white water against
    // the side, a band about a metre and a half wide (observed in the original stock game,
    // two boats stopped in a 10 m/s wind and in a storm: a faint rim of disturbed water at
    // the waterline, some white water round the hull in the storm,
    // `notes/observed/presentation/wake.md`).
    if h.wash > 0.0 {
        let rim = h.wash
            * smoothstep(-1.0, 0.3, h.deck)
            * (-outside / (0.8 + 0.06 * b)).exp()
            * (1.0 - inside);
        foam = foam.max(0.9 * rim);
        aerated = aerated.max(rim);
    }
    // The hull hides the water inside its waterline: no crest pokes through the deck.
    if height > 0.0 && h.deck > 0.0 {
        height *= 1.0 - inside;
    }
    if let Some(level) = film {
        height = height.max(level * inside);
    }
    let contact = steady
        * smoothstep(0.0, 2.0, u)
        * (1.0 - smoothstep(0.0, (0.45 * b).clamp(2.0, 5.0), outside));
    [
        height,
        foam.clamp(0.0, 1.0),
        aerated.clamp(0.0, 1.0),
        contact,
    ]
}

/// The height (m) hull `h` alone adds to the sea at render-frame (x, z): its footprint as the
/// map holds it, without the map's texels, mips or edge fade. The game times the crossings
/// of the hulls' stream nodes against the sea as drawn (`opensh_present::hull_streams`).
pub fn hull_water_height(h: &HullWater, x: f32, z: f32) -> f32 {
    let fwd = heading_forward(h.heading);
    let side = Vec2::new(-fwd.y, fwd.x);
    let bow = Vec2::new(h.position.x, h.position.z) + fwd * (0.5 * h.length);
    let q = Vec2::new(x, z) - bow;
    let amp = bow_wave_height(h.speed.max(0.0), h.length, h.beam);
    hull_sample_amp(h, amp, -q.dot(fwd), q.dot(side))[0]
}

/// Reach of a hull's map entries ahead of, behind and beside it (m).
fn reach(h: &HullWater) -> (f32, f32, f32) {
    let l = h.length;
    // The rings of a recent crossing (none once settled).
    let rings = if h.crossing_age < SETTLE_TIME {
        1.0 + 2.2 * h.crossing_age.max(0.0) + 6.0
    } else {
        6.0
    };
    (
        0.15 * l + rings,
        1.8 * l + rings,
        (0.7 * l).max(4.0 * h.beam) + rings,
    )
}

/// One hull drawn into the map ([`MapLayout`]).
#[derive(Debug, Clone, Copy)]
pub(crate) struct PlacedHull {
    pub hull: HullWater,
    /// The stem relative to the map's centre (m) and the hull's forward unit vector.
    pub bow: Vec2,
    pub fwd: Vec2,
    /// [`bow_wave_height`] of the hull.
    pub amp: f32,
    /// The texels it reaches, inclusive (`i0`, `j0` even: the lattice it is evaluated on,
    /// every `STEP`-th texel of the map, does not shift when a box edge rounds one texel
    /// either way).
    pub i0: usize,
    pub i1: usize,
    pub j0: usize,
    pub j1: usize,
}

impl PlacedHull {
    /// Lattice points along `i` and `j` (the box's even texels and one beyond).
    fn lattice_size(&self) -> (usize, usize) {
        (
            (self.i1 - self.i0) / STEP + 2,
            (self.j1 - self.j0) / STEP + 2,
        )
    }

    fn contains(&self, i: usize, j: usize) -> bool {
        (self.i0..=self.i1).contains(&i) && (self.j0..=self.j1).contains(&j)
    }
}

/// Where a frame's map lies and the hulls drawn into it: round the hull nearest the camera,
/// its side about three lengths of that hull (160 … 420 m), its texels anchored to that hull
/// (centred on it, not snapped to the render frame), so a steady hull rasterises the same
/// way wherever the camera and the render origin are. The GPU builds the map from it
/// (`shaders/hull_map.wgsl`), [`HullField`] answers the CPU's queries.
#[derive(Debug, Clone, Default)]
pub(crate) struct MapLayout {
    /// The map's centre (render frame x, z; the nearest hull's centre).
    pub centre: Vec2,
    /// Texel (0, 0)'s centre (render frame x, z).
    pub origin: Vec2,
    /// Texel size and side of the map (m).
    pub texel: f32,
    pub extent: f32,
    /// The hulls reaching the map, nearest the camera first.
    pub hulls: Vec<PlacedHull>,
    /// Working list: hulls in range by distance.
    near: Vec<(f32, usize)>,
}

impl MapLayout {
    /// Lays the map out round the hull nearest `camera`; `false` without hulls in range.
    pub fn plan(&mut self, state: &HullWaterState, camera: Vec3) -> bool {
        self.hulls.clear();
        let cam = Vec2::new(camera.x, camera.z);
        self.near.clear();
        self.near.extend(
            state
                .hulls
                .iter()
                .enumerate()
                .map(|(k, h)| (Vec2::new(h.position.x, h.position.z).distance(cam), k))
                .filter(|(d, _)| *d < RANGE),
        );
        // (By distance, ties in the caller's order.)
        self.near
            .sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        self.near.truncate(MAX_HULLS);
        let Some(&(_, first)) = self.near.first() else {
            return false;
        };
        let first = &state.hulls[first];
        let extent = (3.2 * first.length).clamp(160.0, 420.0);
        let texel = extent / MAP_SIZE as f32;
        let centre = Vec2::new(first.position.x, first.position.z);
        self.centre = centre;
        self.origin = centre - Vec2::splat(0.5 * extent);
        self.texel = texel;
        self.extent = extent;
        for &(_, k) in &self.near {
            let h = state.hulls[k];
            let fwd = heading_forward(h.heading);
            let side = Vec2::new(-fwd.y, fwd.x);
            // (Relative to the map's centre: exact for the hull it is centred on, so its
            // texels do not depend on where it lies in the render frame.)
            let bow = (Vec2::new(h.position.x, h.position.z) - centre) + fwd * (0.5 * h.length);
            let (ahead, behind, beside) = reach(&h);
            // Bounding box of the hull's reach in texels.
            let corners = [
                bow + fwd * ahead + side * beside,
                bow + fwd * ahead - side * beside,
                bow - fwd * behind + side * beside,
                bow - fwd * behind - side * beside,
            ];
            let lo = corners.iter().fold(Vec2::splat(f32::MAX), |a, c| a.min(*c));
            let hi = corners.iter().fold(Vec2::splat(f32::MIN), |a, c| a.max(*c));
            let to_texel = |p: Vec2| p / texel + Vec2::splat(0.5 * MAP_SIZE as f32);
            let (a, z) = (to_texel(lo), to_texel(hi));
            let max = (MAP_SIZE - 1) as f32;
            let (i0, i1) = (
                a.x.floor().clamp(0.0, max) as usize,
                z.x.ceil().clamp(0.0, max) as usize,
            );
            let (j0, j1) = (
                a.y.floor().clamp(0.0, max) as usize,
                z.y.ceil().clamp(0.0, max) as usize,
            );
            if i0 >= i1 || j0 >= j1 {
                continue;
            }
            self.hulls.push(PlacedHull {
                hull: h,
                bow,
                fwd,
                amp: bow_wave_height(h.speed.max(0.0), h.length, h.beam),
                i0: i0 / STEP * STEP,
                i1,
                j0: j0 / STEP * STEP,
                j1,
            });
        }
        !self.hulls.is_empty()
    }

    /// Hull `k`'s value at the even texel `(i, j)` of its lattice.
    fn lattice(&self, k: usize, i: usize, j: usize) -> [f32; 4] {
        let p = &self.hulls[k];
        let side = Vec2::new(-p.fwd.y, p.fwd.x);
        let q = Vec2::new(i as f32, j as f32) * self.texel - Vec2::splat(0.5 * self.extent) - p.bow;
        hull_sample_amp(&p.hull, p.amp, -q.dot(p.fwd), q.dot(side))
    }

    /// Texel `(i, j)` of level 0 (height, foam, aerated water), with `lattice(k, i, j)` hull
    /// `k`'s value at an even texel: each hull's lattice interpolated (the footprint's
    /// features are wider than a few texels, and evaluating it is most of the map's cost),
    /// heights summed, foam and aerated water the most of any hull; faded to nothing over
    /// the outer eighth of the map (no step at its edge). `hull_map.wgsl` (`build`) computes
    /// the same.
    fn texel_with(
        &self,
        i: usize,
        j: usize,
        mut lattice: impl FnMut(usize, usize, usize) -> [f32; 4],
    ) -> [f32; 4] {
        let mut cell = [0.0f32; 4];
        let (ie, je) = (i / STEP * STEP, j / STEP * STEP);
        let inv = 1.0 / STEP as f32;
        let (fi, fj) = ((i - ie) as f32 * inv, (j - je) as f32 * inv);
        for (k, p) in self.hulls.iter().enumerate() {
            if !p.contains(i, j) {
                continue;
            }
            // (A weight of zero leaves the nearer point exactly: the far one is not needed.)
            let a = lattice(k, ie, je);
            let top = if fi > 0.0 {
                lerp4(a, lattice(k, ie + STEP, je), fi)
            } else {
                a
            };
            let v = if fj > 0.0 {
                let c = lattice(k, ie, je + STEP);
                let bottom = if fi > 0.0 {
                    lerp4(c, lattice(k, ie + STEP, je + STEP), fi)
                } else {
                    c
                };
                lerp4(top, bottom, fj)
            } else {
                top
            };
            cell[0] += v[0];
            cell[1] = cell[1].max(v[1]);
            cell[2] = cell[2].max(v[2]);
            cell[3] = cell[3].max(v[3]);
        }
        let f = edge_weight(j) * edge_weight(i);
        cell.map(|c| c * f)
    }

    /// The layout as the GPU build's uniform block.
    pub fn uniforms(&self) -> HullMapUniforms {
        let mut u = HullMapUniforms {
            map: [self.texel, 0.5 * self.extent, self.hulls.len() as f32, 0.0],
            ..Default::default()
        };
        for (g, p) in u.hulls.iter_mut().zip(&self.hulls) {
            let h = &p.hull;
            *g = HullUniforms {
                frame: [p.bow.x, p.bow.y, p.fwd.x, p.fwd.y],
                size: [h.length, h.beam, h.speed, h.deck],
                // (Long ago as a large finite age: shaders may assume finite values.)
                motion: [
                    h.rise_rate,
                    h.crossing_age.min(1.0e6),
                    h.tower,
                    h.tower_height,
                ],
                extra: [p.amp, h.wash.clamp(0.0, 1.0), 0.0, 0.0],
                texels: [p.i0, p.i1, p.j0, p.j1].map(|v| v as u32),
            };
        }
        u
    }
}

fn lerp4(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

/// The fade at the map's edge along one axis (texel index): 0 at the edge, 1 from an eighth
/// of the map in.
fn edge_weight(i: usize) -> f32 {
    let band = MAP_SIZE / 8;
    smoothstep(0.0, band as f32, i.min(MAP_SIZE - 1 - i) as f32)
}

/// One hull of [`HullMapUniforms`] (`hull_map.wgsl`, `Hull`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct HullUniforms {
    pub frame: [f32; 4],
    pub size: [f32; 4],
    pub motion: [f32; 4],
    pub extra: [f32; 4],
    pub texels: [u32; 4],
}

/// The GPU build's uniform block (`hull_map.wgsl`, `Params`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct HullMapUniforms {
    pub map: [f32; 4],
    pub hulls: [HullUniforms; MAX_HULLS],
}

/// The CPU's view of a frame's hull map: its texels evaluated where asked (the particles'
/// sea surface near the hulls), each hull's lattice point at most once per frame, so a
/// query reads exactly what the GPU's map holds at level 0 without building all of it.
/// Kept between frames ([`Self::update`] reuses its lists).
#[derive(Debug, Default)]
pub(crate) struct HullField {
    pub layout: MapLayout,
    set: bool,
    /// Each hull's lattice from `starts[k]`, row-major (`NaN`: not evaluated yet).
    memo: std::cell::RefCell<Vec<[f32; 4]>>,
    starts: Vec<usize>,
}

impl HullField {
    /// Lays out this frame's map (`false`: no hulls in range, nothing to draw or query).
    pub fn update(&mut self, state: &HullWaterState, camera: Vec3) -> bool {
        self.set = self.layout.plan(state, camera);
        self.starts.clear();
        let memo = self.memo.get_mut();
        memo.clear();
        if self.set {
            for p in &self.layout.hulls {
                self.starts.push(memo.len());
                let (ni, nj) = p.lattice_size();
                memo.resize(memo.len() + ni * nj, [f32::NAN; 4]);
            }
        }
        self.set
    }

    /// Clears the field (no map this frame).
    pub fn clear(&mut self) {
        self.set = false;
    }

    /// Texel `(i, j)` of level 0.
    fn texel(&self, memo: &mut [[f32; 4]], i: usize, j: usize) -> [f32; 4] {
        let layout = &self.layout;
        layout.texel_with(i, j, |k, i, j| {
            let p = &layout.hulls[k];
            let ni = p.lattice_size().0;
            let slot = &mut memo[self.starts[k] + (j - p.j0) / STEP * ni + (i - p.i0) / STEP];
            if slot[0].is_nan() {
                *slot = layout.lattice(k, i, j);
            }
            *slot
        })
    }

    /// Bilinear sample of level 0 at render-frame (x, z); zero outside the map or without
    /// one.
    pub fn sample(&self, x: f32, z: f32) -> [f32; 3] {
        if !self.set {
            return [0.0; 3];
        }
        let l = &self.layout;
        let u = (x - l.origin.x) / l.texel;
        let v = (z - l.origin.y) / l.texel;
        let max = (MAP_SIZE - 1) as f32;
        if !(0.0..=max).contains(&u) || !(0.0..=max).contains(&v) {
            return [0.0; 3];
        }
        let (i, j) = (
            (u.floor() as usize).min(MAP_SIZE - 2),
            (v.floor() as usize).min(MAP_SIZE - 2),
        );
        let (fu, fv) = (u - i as f32, v - j as f32);
        let memo = &mut self.memo.borrow_mut();
        let a = self.texel(memo, i, j);
        let b = self.texel(memo, i + 1, j);
        let c = self.texel(memo, i, j + 1);
        let d = self.texel(memo, i + 1, j + 1);
        std::array::from_fn(|k| {
            let top = a[k] + (b[k] - a[k]) * fu;
            let bottom = c[k] + (d[k] - c[k]) * fu;
            top + (bottom - top) * fv
        })
    }

    /// Height (m) at render-frame (x, z).
    pub fn height(&self, x: f32, z: f32) -> f32 {
        self.sample(x, z)[0]
    }
}

/// The whole map on the CPU, round the hull nearest the camera, or `None` without hulls in
/// range: the reference of the GPU's build and of [`HullField`] (tests).
#[cfg(test)]
pub(crate) fn build_map(state: &HullWaterState, camera: Vec3) -> Option<HullMap> {
    let mut field = HullField::default();
    if !field.update(state, camera) {
        return None;
    }
    let memo = &mut field.memo.borrow_mut().clone();
    let mut data = vec![[0.0f32; 4]; MAP_SIZE * MAP_SIZE];
    for j in 0..MAP_SIZE {
        for i in 0..MAP_SIZE {
            data[j * MAP_SIZE + i] = field.texel(memo, i, j);
        }
    }
    let mips = mip_chain(&data);
    Some(HullMap {
        origin: field.layout.origin,
        texel: field.layout.texel,
        data,
        mips,
    })
}

/// Water pouring off the deck edges of hulls that have just surfaced (particle groups added
/// to `out`, one per hull; with `particles` on): streams falling from both sides of the
/// casing for the first seconds, thinning as the deck drains.
pub(crate) fn drain(
    state: &HullWaterState,
    density: f32,
    camera: Vec3,
    surface: &dyn Fn(f32, f32) -> f32,
    out: &mut ParticleGroups,
) {
    for (index, h) in state.hulls.iter().enumerate() {
        let t = h.crossing_age;
        if !(0.0..10.0).contains(&t) || h.deck <= 0.0 || state.streamed.contains(&h.position) {
            continue;
        }
        if Vec2::new(h.position.x - camera.x, h.position.z - camera.z).length() > 1200.0 {
            continue;
        }
        let strength = (-t / 3.0).exp() * smoothstep(0.0, 0.3, h.deck);
        if strength < 0.02 {
            continue;
        }
        let fwd = heading_forward(h.heading);
        let side = Vec2::new(-fwd.y, fwd.x);
        let bow = Vec2::new(h.position.x, h.position.z) + fwd * (0.5 * h.length);
        let group = out.start();
        let life = 1.2;
        let interval = 0.025 / density.max(0.1);
        let count = (life / interval).ceil() as u32 + 1;
        let time = f64::from(t);
        for (k, a) in emitted(time, interval, life, count) {
            let r = |j| rand3(h.seed ^ 0x6472_6e21 ^ index as u32, k, j);
            // Where along the casing this stream leaves the deck (most from the middle).
            let x = h.length * (0.1 + 0.8 * r(0));
            let sign = if r(1) < 0.5 { 1.0 } else { -1.0 };
            let edge = half_breadth(h.length, h.beam, x) * 0.85;
            let out_v = 0.5 + 0.8 * r(2);
            let fall = 0.5 * G * a * a;
            let xz = bow - fwd * x + side * sign * (edge + out_v * a);
            let sea = surface(xz.x, xz.y);
            let y = h.position.y + h.deck - fall;
            if y < sea - 0.3 {
                continue;
            }
            let mut p = Particle::new(
                Vec3::new(xz.x, y.max(sea), xz.y),
                0.5 + 0.4 * r(3),
                SpriteLayer::Spray,
            );
            // A falling sheet: streaked downwards.
            p.streak = Vec3::new(0.0, -0.4 - G * a * 0.15, 0.0);
            p.albedo = Vec3::splat(0.85);
            p.opacity = 0.55 * strength * smoothstep(0.0, 0.1, a);
            p.forward = 0.5;
            p.extinction = 0.1;
            p.rotation = TAU * r(4);
            group.push(p);
        }
        out.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boat() -> HullWater {
        HullWater {
            position: Vec3::new(30.0, 0.0, -20.0),
            heading: 0.0,
            speed: 5.7,
            length: 67.0,
            beam: 6.2,
            deck: 1.8,
            rise_rate: 0.0,
            crossing_age: f32::INFINITY,
            tower: 4.0,
            tower_height: 4.5,
            seed: 7,
            wash: 0.0,
        }
    }

    fn map_of(hulls: &[HullWater]) -> HullMap {
        let state = HullWaterState::from_frame(&HullWaterFrame { hulls });
        build_map(&state, hulls[0].position + Vec3::new(40.0, 20.0, 0.0)).expect("a map")
    }

    /// Hull-frame (x behind the stem, y to the side) → render frame (x, z).
    fn world(h: &HullWater, x: f32, y: f32) -> Vec2 {
        let fwd = heading_forward(h.heading);
        let side = Vec2::new(-fwd.y, fwd.x);
        Vec2::new(h.position.x, h.position.z) + fwd * (0.5 * h.length - x) + side * y
    }

    #[test]
    fn bow_wave_sits_at_the_stem_trough_along_the_sides() {
        for heading in [0.0, 0.7, 2.9] {
            let h = HullWater { heading, ..boat() };
            let map = map_of(&[h]);
            // The highest water beside the hull is on the fore body, near the stem.
            let mut best = (f32::MIN, 0.0);
            for k in 0..140 {
                let x = -0.2 * h.length + k as f32;
                for y in [-0.6 * h.beam, 0.6 * h.beam] {
                    let p = world(&h, x, y);
                    let v = map.height(p.x, p.y);
                    if v > best.0 {
                        best = (v, x);
                    }
                }
            }
            assert!(best.0 > 0.1, "bow wave {best:?}");
            // (heaped along the fore body, highest near the stem)
            assert!(
                best.1 > 0.0 && best.1 < 0.25 * h.length,
                "crest at {} m",
                best.1
            );
            // A trough beside the hull amidships.
            let p = world(&h, 0.5 * h.length, 0.5 * h.beam + 1.0);
            assert!(map.height(p.x, p.y) < -0.05, "{}", map.height(p.x, p.y));
        }
    }

    #[test]
    fn nothing_ahead_of_the_bow_beyond_its_wave() {
        let h = HullWater {
            heading: 1.3,
            speed: 7.7,
            ..boat()
        };
        let map = map_of(&[h]);
        for i in 0..60 {
            for j in 0..41 {
                let x = -0.15 * h.length - i as f32;
                let y = -40.0 + 2.0 * j as f32;
                let p = world(&h, x, y);
                let s = map.sample(p.x, p.y);
                assert!(s[0].abs() < 0.01 && s[1] < 0.01, "{s:?} at {x}, {y}");
            }
        }
    }

    #[test]
    fn waves_wash_a_white_rim_along_a_stopped_hull() {
        let still = HullWater {
            speed: 0.0,
            ..boat()
        };
        let washed = HullWater { wash: 0.8, ..still };
        let (calm, rough) = (map_of(&[still]), map_of(&[washed]));
        // Abeam, just outside the waterline: white and aerated water in waves, none in a calm
        // sea; gone some metres out; the water's height unchanged.
        let beside = |m: &HullMap, out: f32| {
            let p = world(&still, 0.5 * still.length, 0.5 * still.beam + out);
            m.sample(p.x, p.y)
        };
        assert_eq!(beside(&calm, 0.5)[1], 0.0);
        let near = beside(&rough, 0.5);
        assert!(near[1] > 0.3 && near[2] > 0.4, "{near:?}");
        assert!(beside(&rough, 8.0)[1] < 0.05);
        assert!((near[0] - beside(&calm, 0.5)[0]).abs() < 1e-6);
    }

    #[test]
    fn settles_to_flat() {
        // Stopped and long surfaced: nothing.
        let still = HullWater {
            speed: 0.0,
            ..boat()
        };
        let state = HullWaterState::from_frame(&HullWaterFrame { hulls: &[still] });
        let flat = build_map(&state, still.position).unwrap();
        assert!(
            flat.data
                .iter()
                .all(|c| c[0] == 0.0 && c[1] == 0.0 && c[2] == 0.0)
        );
        // Just surfaced: rings and foam, dying away; nothing left after SETTLE_TIME.
        let peak = |t: f32| {
            let h = HullWater {
                speed: 0.0,
                crossing_age: t,
                ..boat()
            };
            let m = map_of(&[h]);
            m.data.iter().fold((0.0f32, 0.0f32), |a, c| {
                (a.0.max(c[0].abs()), a.1.max(c[1]))
            })
        };
        let (h0, f0) = peak(1.0);
        let (h5, _) = peak(5.0);
        let (h20, _) = peak(20.0);
        assert!(h0 > 0.2 && f0 > 0.5, "{h0} {f0}");
        assert!(h0 > h5 && h5 > h20, "{h0} {h5} {h20}");
        assert_eq!(peak(SETTLE_TIME), (0.0, 0.0));
        // Diving: foam over the hull while shallow, gone once settled deep.
        let diving = |t: f32, deck: f32| {
            let h = HullWater {
                speed: 3.0,
                deck,
                rise_rate: -1.1,
                crossing_age: t,
                ..boat()
            };
            let m = map_of(&[h]);
            let p = world(&h, 0.5 * h.length, 0.0);
            m.sample(p.x, p.y)[1]
        };
        assert!(diving(2.0, -0.5) > 0.5);
        assert!(diving(SETTLE_TIME, -20.0) < 1e-3);
    }

    #[test]
    fn water_never_heaps_over_a_surfaced_deck() {
        // A boat long surfaced (riding a storm's waves does not make her surface again:
        // the caller gives the calm-water deck) at any speed: inside her outline the map
        // never lifts the water to her deck (the observer, 2026-12-13: no hump of water over
        // the whole casing).
        for speed in [0.0, 2.0, 4.0, 6.0, 8.7] {
            let h = HullWater { speed, ..boat() };
            let map = map_of(&[h]);
            for i in 0..=67 {
                for j in -2..=2 {
                    let p = world(&h, i as f32, 0.15 * h.beam * j as f32);
                    let v = map.height(p.x, p.y);
                    assert!(v < 0.75 * h.deck, "{v} m at {i} m, speed {speed}");
                }
            }
        }
    }

    #[test]
    fn surfacing_wells_up_over_the_hull() {
        let h = HullWater {
            speed: 2.0,
            deck: -1.0,
            rise_rate: 1.0,
            crossing_age: f32::INFINITY,
            ..boat()
        };
        let map = map_of(&[h]);
        let p = world(&h, 0.5 * h.length, 0.0);
        let s = map.sample(p.x, p.y);
        assert!(s[0] > 0.2 && s[2] > 0.1, "{s:?}");
    }

    #[test]
    fn map_follows_the_nearest_hull_and_fades_at_its_edge() {
        let a = boat();
        let b = HullWater {
            position: Vec3::new(500.0, 0.0, 600.0),
            ..boat()
        };
        let state = HullWaterState::from_frame(&HullWaterFrame { hulls: &[b, a] });
        let m = build_map(&state, a.position).unwrap();
        let c = m.origin + Vec2::splat(0.5 * m.extent());
        assert!(c.distance(Vec2::new(a.position.x, a.position.z)) < 2.0 * m.texel);
        let edge = MAP_SIZE - 1;
        for i in 0..MAP_SIZE {
            for c in [
                m.data[i],
                m.data[edge * MAP_SIZE + i],
                m.data[i * MAP_SIZE],
                m.data[i * MAP_SIZE + edge],
            ] {
                assert_eq!(c[0], 0.0);
            }
        }
        let empty = HullWaterState::default();
        assert!(build_map(&empty, Vec3::ZERO).is_none());
        let bad = HullWater {
            length: f32::NAN,
            ..boat()
        };
        assert!(HullWaterState::from_frame(&HullWaterFrame { hulls: &[bad] }).is_empty());
    }

    #[test]
    fn map_texels_follow_the_hull_not_the_camera_or_origin() {
        // The same hull a fraction of a texel elsewhere in the render frame (another
        // render origin), seen from different cameras: the same texels round it.
        let a = boat();
        let b = HullWater {
            position: a.position + Vec3::new(0.37, 0.0, -0.81),
            ..boat()
        };
        let map = |h: HullWater, camera: Vec3| {
            build_map(
                &HullWaterState::from_frame(&HullWaterFrame { hulls: &[h] }),
                camera,
            )
            .unwrap()
        };
        let m = map(a, a.position + Vec3::new(30.0, 8.0, 5.0));
        let n = map(b, b.position + Vec3::new(-120.0, 40.0, 210.0));
        let shift = n.origin - m.origin;
        assert!((shift - Vec2::new(0.37, -0.81)).length() < 1e-3, "{shift}");
        let worst = m
            .data
            .iter()
            .zip(&n.data)
            .map(|(p, q)| (p[0] - q[0]).abs().max((p[1] - q[1]).abs()))
            .fold(0.0f32, f32::max);
        let at = (0..m.data.len())
            .max_by(|&i, &j| {
                let d = |k: usize| (m.data[k][0] - n.data[k][0]).abs();
                d(i).total_cmp(&d(j))
            })
            .unwrap();
        assert!(
            worst < 1e-3,
            "{worst} at {} {}: {:?} {:?}",
            at % MAP_SIZE,
            at / MAP_SIZE,
            m.data[at],
            n.data[at]
        );
    }

    /// Hulls of the classes the observer compared: (length m, beam m).
    const SMALL_FAST: (f32, f32) = (33.0, 5.1);
    const DESTROYER: (f32, f32) = (114.0, 12.0);
    const MERCHANT: (f32, f32) = (150.0, 21.0);
    const BOAT: (f32, f32) = (67.0, 6.2);
    const KNOT: f32 = 0.514_444;

    fn class(dims: (f32, f32), knots: f32) -> HullWater {
        HullWater {
            position: Vec3::new(12.0, 0.0, -7.0),
            heading: 0.6,
            speed: knots * KNOT,
            length: dims.0,
            beam: dims.1,
            deck: 2.0,
            tower: 0.0,
            tower_height: 0.0,
            ..boat()
        }
    }

    /// Highest and lowest water in a hull's map.
    fn extremes(h: HullWater) -> (f32, f32) {
        let m = map_of(&[h]);
        m.data
            .iter()
            .fold((f32::MIN, f32::MAX), |a, c| (a.0.max(c[0]), a.1.min(c[0])))
    }

    #[test]
    fn bow_wave_height_stays_within_its_froude_bounds() {
        // Peak of the water heaped round the hull (m) by length Froude number F_L: low
        // below 0.3 (merchants, boats cruising), up to about a metre near hull speed
        // (destroyers at 30 kn) and a little past it, and lower again once planing (a fast light craft rides over its
        // waves): the bounds of `documentation/rendering/hulls-in-water.md`, "Hulls in the water".
        let bound = |f: f32| {
            if f < 0.3 {
                1.0
            } else if f < 0.8 {
                1.2
            } else {
                0.7
            }
        };
        for (dims, top) in [
            (SMALL_FAST, 42.0),
            (DESTROYER, 36.0),
            (MERCHANT, 16.0),
            (BOAT, 18.0),
        ] {
            let mut k = 2.0;
            while k <= top {
                let h = class(dims, k);
                let froude = h.speed / (G * h.length).sqrt();
                let (high, low) = extremes(h);
                assert!(
                    high <= bound(froude) && -low <= bound(froude),
                    "{dims:?} at {k} kn (F_L {froude:.2}): {high:.2} / {low:.2} m"
                );
                k += 2.0;
            }
        }
        // Visible at speed: a few tenths of a metre for every class.
        for (dims, k) in [
            (SMALL_FAST, 35.0),
            (DESTROYER, 30.0),
            (MERCHANT, 10.0),
            (BOAT, 17.0),
        ] {
            let (high, _) = extremes(class(dims, k));
            assert!(high > 0.15, "{dims:?} at {k} kn: {high:.2} m");
        }
        // The fast small craft heaps up less than the destroyer, and no more at 42 kn
        // than at 30 kn.
        let small = |k| extremes(class(SMALL_FAST, k)).0;
        assert!(small(35.0) < extremes(class(DESTROYER, 30.0)).0);
        assert!(
            small(42.0) <= small(30.0) * 1.05,
            "{} {}",
            small(42.0),
            small(30.0)
        );
        // The law itself: zero at rest, rising with speed below hull speed.
        assert_eq!(bow_wave_height(0.0, 67.0, 6.2), 0.0);
        assert!(bow_wave_height(4.0, 67.0, 6.2) < bow_wave_height(8.0, 67.0, 6.2));
    }

    /// The height the ocean mesh draws at render-frame point `p` with the camera at
    /// `camera` (x, z): the grid's triangle round `p`, each vertex reading the map at its
    /// own mip level (`ocean.wgsl`, `vs_main`; no sea waves).
    fn drawn(map: &HullMap, radii: &[f32], segments: usize, camera: Vec2, p: Vec2) -> f32 {
        let rel = p - camera;
        let r = rel.length();
        let i = radii.partition_point(|&x| x <= r) - 1;
        let step = TAU / segments as f32;
        let angle = rel.y.atan2(rel.x).rem_euclid(TAU);
        let j = ((angle / step).floor() as usize).min(segments - 1);
        let a = (r - radii[i]) / (radii[i + 1] - radii[i]);
        let b = angle / step - j as f32;
        let vertex = |ri: usize, aj: usize| {
            let (s, c) = (aj as f32 * step).sin_cos();
            let v = Vec2::new(c, s) * radii[ri];
            let spacing = (v.length() * 3.0 * TAU / segments as f32).max(1e-3);
            let w = camera + v;
            map.sample_lod(w.x, w.y, mesh_lod(spacing, map.texel))[0]
        };
        let (vp, vq) = (vertex(i, j), vertex(i, j + 1));
        let (vr, vs) = (vertex(i + 1, j), vertex(i + 1, j + 1));
        if a + b <= 1.0 {
            vp + b * (vq - vp) + a * (vr - vp)
        } else {
            vs + (1.0 - a) * (vq - vs) + (1.0 - b) * (vr - vs)
        }
    }

    #[test]
    fn hull_water_height_is_the_same_from_any_camera_distance() {
        let segments = 512;
        let (vertices, _) = crate::ocean::polar_grid(segments as u32, 3000.0);
        let radii: Vec<f32> = (0..(vertices.len() - 1) / segments)
            .map(|i| vertices[1 + i * segments][0])
            .collect();
        for (dims, knots) in [
            (SMALL_FAST, 35.0),
            (DESTROYER, 30.0),
            (MERCHANT, 10.0),
            (BOAT, 17.0),
        ] {
            let h = class(dims, knots);
            let (l, b) = (h.length, h.beam);
            let centre = Vec2::new(h.position.x, h.position.z);
            // The camera off the beam, 20, 80 and 300 m from the hull's centre, in a few
            // directions and nudged by fractions of the mesh's spacing there.
            let cameras = |d: f32| {
                (0..6).map(move |k| {
                    let a = 0.4 + 0.9 * k as f32;
                    centre + Vec2::new(a.cos(), a.sin()) * (d + 0.37 * k as f32)
                })
            };
            // The map does not depend on where the camera is.
            let state = HullWaterState::from_frame(&HullWaterFrame { hulls: &[h] });
            let maps: Vec<HullMap> = [20.0, 80.0, 300.0]
                .iter()
                .map(|&d| {
                    let c = cameras(d).next().unwrap();
                    build_map(&state, Vec3::new(c.x, 15.0, c.y)).unwrap()
                })
                .collect();
            assert!(maps.iter().all(|m| *m == maps[0]), "{dims:?}");
            let map = &maps[0];
            let (high, low) = extremes(h);
            let peak = high.max(-low);
            // Fixed points: the bow crest beside the stem, the trough amidships, the stern
            // wave, a diverging crest and open water well off the hull.
            let points = [
                (0.04 * l, 0.6 * b),
                (0.5 * l, 0.5 * b + 1.5),
                (l + (0.07 * l).max(MIN_FEATURE), 0.0),
                (0.6 * l, 0.5 * b + 0.2 * l),
                (0.5 * l, 0.7 * l),
            ];
            for &(x, y) in &points {
                let p = world(&h, x, y);
                let truth = map.height(p.x, p.y);
                let at = |d: f32| -> Vec<f32> {
                    cameras(d)
                        .map(|c| drawn(map, &radii, segments, c, p))
                        .collect()
                };
                for d in [20.0f32, 80.0, 300.0] {
                    // About a pixel and a half on a 1080-line screen at 60° field of view
                    // (1.5 mm per metre of distance): the mesh far away draws the water
                    // low-passed, never so that it shows.
                    let tolerance = 0.0015 * d + 0.02 * peak;
                    for v in at(d) {
                        // Never higher or deeper than the water itself (no spikes), and the
                        // same water from wherever the camera is.
                        assert!(
                            v.abs() <= peak + 1e-3,
                            "{dims:?} ({x:.0}, {y:.0}) from {d} m: {v:.3} beyond {peak:.3}"
                        );
                        assert!(
                            (v - truth).abs() <= tolerance,
                            "{dims:?} ({x:.0}, {y:.0}) from {d} m: {v:.3}, the water {truth:.3}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn mip_chain_keeps_the_mean_and_matches_the_shader() {
        let m = map_of(&[class(SMALL_FAST, 35.0)]);
        assert_eq!(m.mips.len(), MAP_LEVELS - 1);
        let mean = |data: &[[f32; 4]]| {
            data.iter().map(|c| f64::from(c[0])).sum::<f64>() / data.len() as f64
        };
        let base = mean(&m.data);
        for level in &m.mips {
            assert!((mean(level) - base).abs() < 1e-6, "{} {base}", mean(level));
        }
        assert_eq!(m.mips.last().unwrap().len(), 1);
        let shader = include_str!("../shaders/ocean.wgsl");
        assert!(shader.contains(&format!("const HULL_MAP_LEVELS: f32 = {}.0;", MAP_LEVELS)));
        assert!(shader.contains(&format!("const HULL_MAP_SIZE: f32 = {}.0;", MAP_SIZE)));
        assert!(shader.contains(&format!(
            "const HULL_MESH_LOD_BIAS: f32 = {:.1};",
            MESH_LOD_BIAS
        )));
    }

    #[test]
    fn deck_drains_after_surfacing() {
        let flat = |_: f32, _: f32| 0.0;
        let h = HullWater {
            crossing_age: 1.0,
            ..boat()
        };
        let state = HullWaterState::from_frame(&HullWaterFrame { hulls: &[h] });
        let mut g = ParticleGroups::default();
        drain(&state, 1.0, h.position, &flat, &mut g);
        let g = g.as_slice();
        assert_eq!(g.len(), 1);
        assert!(g[0].len() > 10);
        let late = HullWater {
            crossing_age: 12.0,
            ..boat()
        };
        let state = HullWaterState::from_frame(&HullWaterFrame { hulls: &[late] });
        let mut g = ParticleGroups::default();
        drain(&state, 1.0, h.position, &flat, &mut g);
        assert!(g.as_slice().is_empty());
        // A hull whose stream set draws its water: none of ours.
        let mut state = HullWaterState::from_frame(&HullWaterFrame { hulls: &[h] });
        state.streamed.push(h.position);
        let mut g = ParticleGroups::default();
        drain(&state, 1.0, h.position, &flat, &mut g);
        assert!(g.as_slice().is_empty());
    }
}
