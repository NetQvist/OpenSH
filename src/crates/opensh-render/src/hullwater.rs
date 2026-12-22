//! Hulls in the water (`documentation/rendering/hulls-in-water.md`, "Hulls in the water"): the sea
//! deforms around each hull instead of being cut flat by it. Every frame the hulls near the
//! camera are written into small height and foam maps (256² texels over a few hundred
//! metres round the nearest hull, and round each of the next nearest hulls under way up to
//! the setting's count: "More than one map") that the ocean shader adds to its waves:
//!
//! - under way: the bow wave's crest at the stem, the trough along the sides, the stern
//!   wave, the diverging crests of the Kelvin wake from bow and stern shoulders, all
//!   scaled by one height (`bow_wave_height`): growing with the speed head `U²/g` but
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
//! look we aim for (low bow waves,
//! foam hugging the hull, a pale patch of white water over a hull going under); the
//! amplitudes and times are our choices (*guess*) within those.

use std::f32::consts::TAU;

use glam::{Vec2, Vec3};

use crate::effects::particles::{Particle, ParticleGroups, emitted};
use crate::effects::sprites::SpriteLayer;
use crate::effects::{heading_forward, rand3};
use crate::refill;
use opensh_core::math::smoothstep;

mod cut;
pub use cut::*;
mod deck;
pub use deck::*;
mod field;
pub(crate) use field::*;
mod laws;
pub use laws::*;
mod layout;
pub(crate) use layout::*;
mod profile;
pub use profile::*;
mod sample;
pub use sample::*;
mod spray;
pub use spray::*;

#[cfg(test)]
mod tests;

/// Texels along each side of the map.
pub const MAP_SIZE: usize = 256;
/// Most hulls written into the maps (the nearest to the camera are kept).
pub const MAX_HULLS: usize = 16;
/// Most hull maps (layers of the hull map texture; `GraphicsSettings::hull_maps` chooses
/// how many are used).
pub const MAX_MAPS: usize = 8;
/// Hull maps by default: the nearest hull's and three more (*our choice*: a convoy's
/// nearest ships and an escort or two keep their bow waves; enhancement beyond the
/// original, which deforms the sea round one hull).
pub const DEFAULT_MAPS: usize = 4;
/// Hulls farther than this from the camera are not drawn into the maps (m; *our choice*:
/// a convoy seen through the periscope at its usual ranges of one to three kilometres;
/// far off the mesh draws the waves low-passed, the white water stays).
const RANGE: f32 = 3000.0;
/// Speed through the water (m/s, about 1 kn) above which a hull outside the maps before it
/// gets a map of its own (*our choice*: a stopped hull raises no waves worth a map).
const OWN_MAP_SPEED: f32 = 0.5;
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
/// body. *Our fit* at 16–17 kn (the water heaped along a Type
/// VIIC's fore body, its saddle tanks partly awash).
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
    bow_wave_height_at(speed, length, beam, draught_estimate(beam))
}

/// [`bow_wave_height`] with the immersed `draught` (m) of the entry known (a cut hull's,
/// [`HullCutStations::entry_draught`]): a bow going under at speed drives a deeper entry
/// and heaps more water, one coming out a shallower one, less.
pub(crate) fn bow_wave_height_at(speed: f32, length: f32, beam: f32, draught: f32) -> f32 {
    let u = speed.max(0.0);
    if u <= 0.0 || length <= 0.0 || beam <= 0.0 {
        return 0.0;
    }
    let draught = draught.clamp(0.8, 9.0);
    let froude_draught = u / (G * draught).sqrt();
    let tan_entry = entry_slope(length, beam);
    let highest = 2.2 * tan_entry * u * u / G / (1.0 + froude_draught);
    let froude_length = u / (G * length).sqrt();
    let over = (froude_length - PLANING_FROUDE).max(0.0) / PLANING_WIDTH;
    BOW_MAX * (BOW_SHARE * highest / BOW_MAX).tanh() / (1.0 + over * over)
}

/// The waterline's half entrance angle's tangent of a hull of `length` and `beam` (m) without
/// its cut: the fine entry over the first 15 % of the length reaches the full half beam;
/// its mean slope over twice that.
fn entry_slope(length: f32, beam: f32) -> f32 {
    (0.5 * beam / (0.3 * length.max(0.1))).clamp(0.08, 0.35)
}

/// [`HullWater::bow_churn`] at `speed` (m/s) of a waterline entry of half angle `atan
/// tan_entry` and immersed `draught` (m).
pub(crate) fn bow_churn_at(speed: f32, tan_entry: f32, draught: f32) -> f32 {
    let froude_draught = speed.max(0.0) / (G * draught.clamp(0.8, 9.0)).sqrt();
    let t = tan_entry.max(0.0);
    let ratio = 4.4 * t * (1.0 + t * t).sqrt() / (1.0 + froude_draught);
    smoothstep(1.0, BOW_CHURN_FULL, ratio)
}

/// Times Noblesse et al.'s bound at which a bow wave churns fully ([`bow_churn_at`]; *ours*).
const BOW_CHURN_FULL: f32 = 1.25;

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
    /// Pitch and roll of the hull (radians, bow up and starboard down positive), as posed.
    pub pitch: f32,
    pub roll: f32,
    /// The hull's cut from its model's profile ([`HullCutStations`]; `None`: a generic
    /// boat-like plan of `length` × `beam`, and `deck`, `rise_rate` and `crossing_age` hold
    /// for the whole hull).
    pub cut: Option<HullCutStations>,
}

/// One station of a hull's cut ([`HullCutStations`]).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HullStation {
    /// Half breadth of the hull where the sea cuts it here (m): the map's waterline plan.
    pub half_breadth: f32,
    /// The deck's height above the sea level here (m; negative under water), of the
    /// calm-water pose as [`HullWater::deck`].
    pub deck: f32,
    /// Wave height relative to the moving deck (m). Subtract from the calm freeboard
    /// to get the actual cut. Zero without a wave sample.
    pub wave: f32,
    /// Half the starboard minus port rise against the rolled deck (m).
    pub cross_wave: f32,
    /// Retained crest water on the port and starboard halves of the casing (m).
    pub retained: [f32; 2],
    /// The deck's vertical speed here (m/s, positive rising).
    pub rise_rate: f32,
    /// Seconds since the deck here last crossed the sea level ([`f32::INFINITY`]: long ago).
    pub crossing_age: f32,
    /// How it crossed: the deck's vertical speed through the sea level then (m/s, up
    /// positive), the hull's speed ahead and its pitch then (`documentation/rendering/
    /// hulls-in-water.md`, "From the motion"; 0 when it never crossed).
    pub crossing_rate: f32,
    pub crossing_speed: f32,
    pub crossing_pitch: f32,
}

/// What a hull's cut against the sea gives its map (`documentation/rendering/
/// hulls-in-water.md`, "The cut"): [`STATIONS`] stations evenly from the stem (hull-frame x
/// 0) to the stern (`length`), each with its own plan, deck and crossing, and the part of
/// the hull piercing the sea, on which its steady waves stand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullCutStations {
    /// Hull-frame x (m behind the stem) of the front and back of the part piercing the sea
    /// (the whole hull: `[0, length]`).
    pub wet: [f32; 2],
    /// The hull's immersed depth behind the wet entry (m, the sea over the keel; 0: not
    /// known): the bow wave's draught.
    pub entry_draught: f32,
    pub stations: [HullStation; STATIONS],
}

impl HullCutStations {
    /// All values usable (finite; crossing ages may be infinite).
    fn is_valid(&self) -> bool {
        self.wet.iter().all(|v| v.is_finite())
            && self.wet[1] > self.wet[0]
            && self.entry_draught.is_finite()
            && self.stations.iter().all(|s| {
                s.half_breadth.is_finite()
                    && s.retained.iter().all(|d| (0.0..=RETAINED_MAX).contains(d))
                    && s.half_breadth >= 0.0
                    && [
                        s.deck,
                        s.wave,
                        s.cross_wave,
                        s.rise_rate,
                        s.crossing_rate,
                        s.crossing_speed,
                        s.crossing_pitch,
                    ]
                    .iter()
                    .all(|v| v.is_finite())
                    && !s.crossing_age.is_nan()
            })
    }
}

impl HullWater {
    /// Length (m) of the part piercing the sea, on which the steady waves stand.
    pub fn wet_length(&self) -> f32 {
        self.cut
            .map_or(self.length, |c| (c.wet[1] - c.wet[0]).max(0.5))
    }

    /// Height (m) of its bow wave ([`bow_wave_height`] of the part piercing the sea, from
    /// its entry's draught when the cut gives one); a churning bow wave
    /// ([`Self::bow_churn`]) no higher than the speed head `U²/2g`.
    pub(crate) fn bow_wave(&self) -> f32 {
        let (u, l) = (self.speed.max(0.0), self.wet_length());
        let height = match self.cut {
            Some(c) if c.entry_draught > 0.0 => {
                bow_wave_height_at(u, l, self.beam, c.entry_draught)
            }
            _ => bow_wave_height(u, l, self.beam),
        };
        let head = u * u / (2.0 * G);
        height + (height.min(head) - height) * self.bow_churn()
    }

    /// How far its bow wave churns (0: a steady crest that overturns as a smooth sheet, 1:
    /// unsteady, breaking and churning from the stem), by Noblesse et al.'s criterion: the
    /// crest is steady and plunging while `4.4 tan α / cos α ≤ 1 + F_D` (`α` the waterline's
    /// half entrance angle, `F_D = U/√(gD)` the draught Froude number): a fine bow (the
    /// boat's, about 12°) at any speed, a full bow (a freighter's, about 20° and more) only
    /// above some 12 kn (`documentation/rendering/effects/wake-physics.md`, section 2 and
    /// "What this means for OpenSH", 8). `α` from the cut's waterline over the first tenth
    /// of the wet length where the cut gives one, else the hull's estimate; full churn by
    /// 1.25 times the bound (*ours*).
    pub(crate) fn bow_churn(&self) -> f32 {
        let u = self.speed.max(0.0);
        let l = self.wet_length();
        let (tan_entry, draught) = match self.cut {
            Some(c) => {
                let run = 0.1 * l;
                let hb = sample::plan_half_breadth(self, c.wet[0] + run)
                    - sample::plan_half_breadth(self, c.wet[0]);
                let draught = if c.entry_draught > 0.0 {
                    c.entry_draught
                } else {
                    draught_estimate(self.beam)
                };
                ((hb / run.max(0.1)).clamp(0.05, 1.0), draught)
            }
            None => (entry_slope(l, self.beam), draught_estimate(self.beam)),
        };
        bow_churn_at(u, tan_entry, draught)
    }

    /// The hull as it was `tau` seconds earlier, as far as its vertical motion tells: each
    /// deck lower by its vertical speed × `tau`, each crossing `tau` younger (not yet:
    /// long ago).
    pub fn earlier(&self, tau: f32) -> Self {
        let back = |age: f32| {
            if age >= tau { age - tau } else { f32::INFINITY }
        };
        let mut h = Self {
            crossing_age: back(self.crossing_age),
            deck: self.deck - self.rise_rate * tau,
            ..*self
        };
        if let Some(c) = h.cut.as_mut() {
            for s in &mut c.stations {
                s.crossing_age = back(s.crossing_age);
                s.deck -= s.rise_rate * tau;
            }
        }
        h
    }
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
    /// The marks over dived boats ([`crate::Renderer::set_surface_marks`]).
    pub marks: Vec<crate::SurfaceMark>,
    /// Whether the marks have a picture ([`crate::Renderer::set_surface_mark_picture`];
    /// kept across frames).
    pub mark_picture: bool,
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
                    h.pitch,
                    h.roll,
                ]
                .iter()
                .all(|v| v.is_finite())
                && h.cut.is_none_or(|c| c.is_valid())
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
