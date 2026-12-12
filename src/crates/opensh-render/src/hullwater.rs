//! Hulls in the water (`documentation/rendering.md`, "Hulls in the water"): the sea
//! deforms around each hull instead of being cut flat by it. Every frame the hulls near the
//! camera are written into a small height and foam map (one texture, about 256² texels over
//! a few hundred metres round the nearest hull) that the ocean shader adds to its waves:
//!
//! - under way: the bow wave's crest at the stem, the trough along the sides, the stern
//!   wave, the diverging crests of the Kelvin wake from bow and stern shoulders, all
//!   scaled by the speed head `U²/2g` and the hull's size;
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
//! The numbers follow the physics of ship waves (the bow wave's height is a fraction of
//! the stagnation head `U²/2g`; Lighthill, *Waves in Fluids*, 1978, ch. 3) and the
//! observations of the original (`notes/observed/wake.md`, `diving.md`: low bow waves,
//! foam hugging the hull, a pale patch of white water over a hull going under); the
//! amplitudes and times are our choices (*guess*) within those.

use std::f32::consts::TAU;

use glam::{Vec2, Vec3};

use crate::effects::particles::{Particle, emitted, smoothstep};
use crate::effects::sprites::SpriteLayer;
use crate::effects::{heading_forward, rand3};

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
}

impl HullWaterState {
    /// Copies the frame, dropping hulls with non-finite or meaningless values.
    pub fn from_frame(f: &HullWaterFrame<'_>) -> Self {
        Self {
            hulls: f
                .hulls
                .iter()
                .filter(|h| {
                    h.position.is_finite()
                        && [
                            h.heading,
                            h.speed,
                            h.deck,
                            h.rise_rate,
                            h.tower,
                            h.tower_height,
                        ]
                        .iter()
                        .all(|v| v.is_finite())
                        && !h.crossing_age.is_nan()
                        && h.length > 0.5
                        && h.beam > 0.1
                        && h.length.is_finite()
                        && h.beam.is_finite()
                })
                .copied()
                .collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.hulls.is_empty()
    }
}

/// The height and foam map of a frame: `MAP_SIZE²` texels of (height m, foam 0 … 1,
/// aerated water 0 … 1, 0), row-major from `origin` (render frame x, z of texel (0, 0)'s
/// centre) along +x then +z, `texel` metres apart.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HullMap {
    pub origin: Vec2,
    pub texel: f32,
    pub data: Vec<[f32; 4]>,
}

impl HullMap {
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
fn half_breadth(length: f32, beam: f32, x: f32) -> f32 {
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
pub(crate) fn hull_sample(h: &HullWater, x: f32, y: f32) -> [f32; 3] {
    let (l, b) = (h.length, h.beam);
    // Most of the map lies outside every term below; this is most of its cost.
    let ay = y.abs();
    // The steady wave system: nothing ahead of the bow wave, nor beyond the widest of its
    // terms (bow, trough, stern, the diverging crests' outer edge).
    let steady_out = x < -0.12 * l || {
        let bow_reach = if x < 0.3 * l {
            4.0 * (0.6 * b + 0.03 * l)
        } else {
            0.0
        };
        let side_reach = if x < 0.9 * l { 4.0 * b } else { 5.0 * b };
        let crest = 0.5 * b + 0.45 * (x - 0.05 * l).max(0.0) + 2.0;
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
        return [0.0; 3];
    }
    let inside = 1.0 - smoothstep(-0.4, 0.3, o);
    let (mut height, mut foam, mut aerated) = (0.0f32, 0.0f32, 0.0f32);
    // Water left on the deck just after it broke the surface (m above the sea level).
    let mut film = None;

    // Under way: the steady wave system, full with the deck above the water, fading as
    // the hull goes under (its submerged wake is the shader's).
    let u = h.speed.max(0.0);
    let head = u * u / (2.0 * G);
    let steady = smoothstep(-2.0, 0.3, h.deck);
    if head > 1e-4 && steady > 0.0 && !steady_out {
        let size = (b / 6.0).sqrt().clamp(0.5, 1.4);
        // Each term only where it is not negligible (most of the map lies outside all of
        // them; this is most of the map's cost).
        // The bow wave: water heaped against the stem and the bow shoulders.
        let bow_scale = 0.6 * b + 0.03 * l;
        let bow = if x < 0.3 * l && outside < 4.0 * bow_scale {
            let bow_x = gauss((x - 0.04 * l) / (0.07 * l));
            0.5 * head * size * bow_x * (-outside / bow_scale).exp()
        } else {
            0.0
        };
        // The trough along the sides amidships.
        let trough = if x > 0.15 * l && x < 0.9 * l && outside < 4.0 * b {
            let mid = smoothstep(0.15 * l, 0.3 * l, x) * (1.0 - smoothstep(0.75 * l, 0.9 * l, x));
            -0.3 * head * size * mid * (-outside / (0.9 * b)).exp()
        } else {
            0.0
        };
        // The stern wave rising behind the hull.
        let stern = if (x - 1.03 * l).abs() < 0.25 * l && ay < 5.0 * b {
            0.35 * head * size * gauss((x - 1.03 * l) / (0.07 * l)) * (-ay / (1.3 * b)).exp()
        } else {
            0.0
        };
        // Diverging crests from the bow and stern shoulders, about 20° off the track, low
        // and decaying with distance (the slopes of the full pattern are the shader's).
        let mut diverging = 0.0;
        for (start, side, amp) in [(0.05 * l, 0.5 * b, 0.22), (l, 0.35 * b, 0.16)] {
            let d = x - start;
            let crest = side + 0.36 * d;
            let w = 0.6 + 0.03 * d;
            // Only near the crest (and the trough just inside it).
            if d > 0.0 && ay > crest - 4.5 * w && ay < crest + 2.5 * w {
                let decay =
                    (l / (l + d)).sqrt() * (-d / (2.5 * l)).exp() * smoothstep(0.0, 0.1 * l, d);
                diverging += amp
                    * head
                    * size
                    * decay
                    * (gauss((ay - crest) / w) - 0.5 * gauss((ay - crest + 1.6 * w) / w));
            }
        }
        let wave = bow + trough + stern + diverging;
        // Nothing far ahead of the stem: the bow wave's own reach is a few metres.
        let ahead = smoothstep(-0.12 * l, -0.02 * l, x);
        height += steady * wave * ahead;
        // White water on the bow crest and the stern wave's top.
        let white = (bow / (0.25 * head * size + 1e-4) - 0.6).clamp(0.0, 1.0) * ahead
            + 0.4 * (stern / (0.3 * head * size + 1e-4) - 0.7).clamp(0.0, 1.0);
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
            // over the hull (a pale patch of churned water, `notes/observed/diving.md`).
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
    // The hull hides the water inside its waterline: no crest pokes through the deck.
    if height > 0.0 && h.deck > 0.0 {
        height *= 1.0 - inside;
    }
    if let Some(level) = film {
        height = height.max(level * inside);
    }
    [height, foam.clamp(0.0, 1.0), aerated.clamp(0.0, 1.0)]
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

/// Builds the map round the hull nearest the camera, or `None` without hulls in range.
/// Its side is about three lengths of that hull (160 … 420 m), its origin snapped to
/// whole texels so the pattern does not swim as the camera moves.
pub(crate) fn build_map(state: &HullWaterState, camera: Vec3) -> Option<HullMap> {
    let cam = Vec2::new(camera.x, camera.z);
    let mut near: Vec<(f32, &HullWater)> = state
        .hulls
        .iter()
        .map(|h| (Vec2::new(h.position.x, h.position.z).distance(cam), h))
        .filter(|(d, _)| *d < RANGE)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(MAX_HULLS);
    let first = near.first()?.1;
    let extent = (3.2 * first.length).clamp(160.0, 420.0);
    let texel = extent / MAP_SIZE as f32;
    let centre = Vec2::new(first.position.x, first.position.z);
    let origin = ((centre - Vec2::splat(0.5 * extent)) / texel).floor() * texel;
    let mut data = vec![[0.0f32; 4]; MAP_SIZE * MAP_SIZE];
    let mut coarse: Vec<[f32; 3]> = Vec::new();
    let mut any = false;
    for &(_, h) in &near {
        let fwd = heading_forward(h.heading);
        let side = Vec2::new(-fwd.y, fwd.x);
        let bow = Vec2::new(h.position.x, h.position.z) + fwd * (0.5 * h.length);
        let (ahead, behind, beside) = reach(h);
        // Bounding box of the hull's reach in texels.
        let corners = [
            bow + fwd * ahead + side * beside,
            bow + fwd * ahead - side * beside,
            bow - fwd * behind + side * beside,
            bow - fwd * behind - side * beside,
        ];
        let lo = corners.iter().fold(Vec2::splat(f32::MAX), |a, c| a.min(*c));
        let hi = corners.iter().fold(Vec2::splat(f32::MIN), |a, c| a.max(*c));
        let to_texel = |p: Vec2| (p - origin) / texel;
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
        any = true;
        // Evaluated on every `STEP`-th texel and interpolated in between: the footprint's
        // features are wider than a few texels, and this is most of the map's cost.
        let (ni, nj) = ((i1 - i0) / STEP + 2, (j1 - j0) / STEP + 2);
        coarse.clear();
        for cj in 0..nj {
            for ci in 0..ni {
                let p =
                    origin + Vec2::new((i0 + ci * STEP) as f32, (j0 + cj * STEP) as f32) * texel;
                let q = p - bow;
                coarse.push(hull_sample(h, -q.dot(fwd), q.dot(side)));
            }
        }
        let inv = 1.0 / STEP as f32;
        for j in j0..=j1 {
            let (cj, fj) = ((j - j0) / STEP, ((j - j0) % STEP) as f32 * inv);
            for i in i0..=i1 {
                let (ci, fi) = ((i - i0) / STEP, ((i - i0) % STEP) as f32 * inv);
                let at = |di: usize, dj: usize| coarse[(cj + dj) * ni + ci + di];
                let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
                if a == [0.0; 3] && b == [0.0; 3] && c == [0.0; 3] && d == [0.0; 3] {
                    continue;
                }
                let cell = &mut data[j * MAP_SIZE + i];
                for k in 0..3 {
                    let top = a[k] + (b[k] - a[k]) * fi;
                    let bottom = c[k] + (d[k] - c[k]) * fi;
                    let v = top + (bottom - top) * fj;
                    if k == 0 {
                        cell[0] += v;
                    } else {
                        cell[k] = cell[k].max(v);
                    }
                }
            }
        }
    }
    if !any {
        return None;
    }
    // Fade to nothing over the outer eighth of the map (no step at its edge).
    let band = MAP_SIZE / 8;
    let weight = |i: usize| smoothstep(0.0, band as f32, i.min(MAP_SIZE - 1 - i) as f32);
    let edge: Vec<f32> = (0..MAP_SIZE).map(weight).collect();
    for (j, row) in data.chunks_exact_mut(MAP_SIZE).enumerate() {
        let wj = edge[j];
        let columns: Box<dyn Iterator<Item = usize>> = if wj < 1.0 {
            Box::new(0..MAP_SIZE)
        } else {
            Box::new((0..band).chain(MAP_SIZE - band..MAP_SIZE))
        };
        for i in columns {
            let f = wj * edge[i];
            for c in &mut row[i][..3] {
                *c *= f;
            }
        }
    }
    Some(HullMap {
        origin,
        texel,
        data,
    })
}

/// Water pouring off the deck edges of hulls that have just surfaced (particle groups,
/// one per hull; with `particles` on): streams falling from both sides of the casing for
/// the first seconds, thinning as the deck drains.
pub(crate) fn drain(
    state: &HullWaterState,
    density: f32,
    camera: Vec3,
    surface: &dyn Fn(f32, f32) -> f32,
) -> Vec<Vec<Particle>> {
    let mut out = Vec::new();
    for (index, h) in state.hulls.iter().enumerate() {
        let t = h.crossing_age;
        if !(0.0..10.0).contains(&t) || h.deck <= 0.0 {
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
        let mut group = Vec::new();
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
        if !group.is_empty() {
            out.push(group);
        }
    }
    out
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
            // The highest water within a beam of the hull's centre line is at the stem.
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
            assert!(best.0 > 0.3, "bow wave {best:?}");
            assert!(best.1.abs() < 0.12 * h.length, "crest at {} m", best.1);
            // A trough beside the hull amidships.
            let p = world(&h, 0.5 * h.length, 0.5 * h.beam + 1.0);
            assert!(map.height(p.x, p.y) < -0.1, "{}", map.height(p.x, p.y));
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
    fn deck_drains_after_surfacing() {
        let flat = |_: f32, _: f32| 0.0;
        let h = HullWater {
            crossing_age: 1.0,
            ..boat()
        };
        let state = HullWaterState::from_frame(&HullWaterFrame { hulls: &[h] });
        let g = drain(&state, 1.0, h.position, &flat);
        assert_eq!(g.len(), 1);
        assert!(g[0].len() > 10);
        let late = HullWater {
            crossing_age: 12.0,
            ..boat()
        };
        let state = HullWaterState::from_frame(&HullWaterFrame { hulls: &[late] });
        assert!(drain(&state, 1.0, h.position, &flat).is_empty());
    }
}
