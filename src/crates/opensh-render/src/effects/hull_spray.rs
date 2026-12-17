//! The spray generators the data puts on each hull (`documentation/rendering/effects/particles.md`,
//! "Hull spray"): the white water thrown off the stem, the churn at the stern and a boat's
//! diesel exhaust, emitted all the time the hull runs within each generator's speed and height
//! windows. Each class's generators are handed over once ([`crate::Renderer::set_hull_sprays`],
//! read by `opensh_fxdata::ship_spray::hull_spray`) and each hull names its class in its
//! [`super::BowSpray::spray`].
//!
//! Stateless like every effect here: each emitter has a fixed lattice of birth times; a
//! particle born `a` seconds ago was left where the emitter was then (`node − velocity·a`;
//! a bitmap that moves with the hull, `LocalMovement`, falls behind by [`LOCAL_LAG`] of it), flies by the bitmap's velocity, weight and
//! the generator's drift (the curves integrated in a few steps), never sinks below the sea
//! (white water lies on it), and is sized, faded and tinted along its life as the data says.
//! A slot is kept with the probability of the speed window's density scale × the rate curve
//! over the generator's life, so the lattice stays put while the speed changes.
//!
//! The data's rates (hundreds a second per generator) are drawn as fewer sprites: up to
//! [`near_count`] per bitmap within [`LOD_NEAR`] of the camera, falling with the square of the
//! distance beyond, by halving the lattice (a slot of the coarser lattice is one of the finer
//! one, the others fade out over each octave, so nothing pops). Each drawn sprite stands for
//! `m` of the data's particles: its opacity is theirs stacked (`1 − (1 − α)^(m / g²)`), and
//! past [`MERGE_FREE`] it grows by `g = √(m / MERGE_FREE)` (at most [`GROW_MAX`]) so a far
//! hull's spray is a few large soft sprites, down to one, rather than gone; none is drawn
//! narrower than [`PIXELS_MIN`] pixels (wider and as much fainter).

use std::f32::consts::TAU;

use glam::{Vec2, Vec3};

use super::data_effect::{DataBitmap, curve_at};
use super::particles::{G, Particle, ParticleGroups, emitted};
use super::sprites::SpriteLayer;
use super::{OwnedWake, WakeKind, hash_triple, heading_forward, rand3};
use opensh_core::math::smoothstep;

#[cfg(test)]
mod tests;

/// A registered class's hull spray ([`crate::Renderer::set_hull_sprays`]): its index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HullSprayId(pub u16);

/// Most sprite textures the hull sprays may bring (layers of the sprite array after the
/// data effects').
pub const HULL_SPRITES: usize = 24;

/// Which part of the hull a generator belongs to (what gates it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum HullPart {
    /// The stem's generators (`siajF…`): white water thrown off the bow.
    #[default]
    Bow,
    /// The stern's (`siajB`): low churn behind the screws.
    Stern,
    /// A boat's diesel exhaust (drawn while its diesels run,
    /// [`super::BowSpray::exhaust`]).
    Exhaust,
}

/// Scales of a generator's values at the low end of its speed window
/// (`FastGenSpeedControl.MinParameters`), growing linearly to 1 at its top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SprayScales {
    pub velocity: f32,
    pub weight: f32,
    pub size: f32,
    pub opacity: f32,
    pub life: f32,
    pub density: f32,
}

impl Default for SprayScales {
    fn default() -> Self {
        Self {
            velocity: 1.0,
            weight: 1.0,
            size: 1.0,
            opacity: 1.0,
            life: 1.0,
            density: 1.0,
        }
    }
}

impl SprayScales {
    /// The scales at share `f` (0 … 1) of the window: from these to 1.
    pub(crate) fn at(&self, f: f32) -> Self {
        let l = |k: f32| k + (1.0 - k) * f;
        Self {
            velocity: l(self.velocity),
            weight: l(self.weight),
            size: l(self.size),
            opacity: l(self.opacity),
            life: l(self.life),
            density: l(self.density),
        }
    }

    fn ok(&self) -> bool {
        [
            self.velocity,
            self.weight,
            self.size,
            self.opacity,
            self.life,
            self.density,
        ]
        .iter()
        .all(|v| v.is_finite() && *v >= 0.0)
    }
}

/// One spray generator of a hull (model frame: +x starboard, +y up from the waterline, −z
/// towards the bow; metres, seconds, metres a second).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HullEmitter {
    pub part: HullPart,
    /// The generator's node in the model frame.
    pub position: Vec3,
    /// Radius of the emission disc (m) and the half-angle of the emission cone (radians)
    /// round each bitmap's direction.
    pub radius: f32,
    pub cone: f32,
    /// The generator's own drift (`Wind.LocalWind`, model frame, m/s) at the top of its
    /// speed window, and at its low end (`MinParameters.LocalWind`).
    pub drift: Vec3,
    pub drift_low: Vec3,
    /// The generator's life (s, `LifeTime`): its bitmaps' rate curves run over it, repeating.
    pub life: f32,
    /// Speeds (m/s) from which it emits and where it is full (`FastGenSpeedControl`);
    /// `None`: full at any speed.
    pub speeds: Option<[f32; 2]>,
    /// Its scales at the window's low end.
    pub low: SprayScales,
    /// Heights (m) of the node above the sea within which it emits
    /// (`FastGenHeightControl`); `None`: any.
    pub heights: Option<[f32; 2]>,
    /// The particles. `direction` is in the model frame and keeps the data's length (the
    /// throw is `direction × speed`; a zero direction throws nothing); `sprite` indexes the
    /// hull sprays' textures.
    pub bitmaps: Vec<DataBitmap>,
    /// The bitmaps move with the hull (`LocalMovement`: the bow's and the stern's white
    /// water; the exhaust's smoke is left in the air).
    pub local: bool,
}

impl HullEmitter {
    fn ok(&self) -> bool {
        self.position.is_finite()
            && self.radius.is_finite()
            && self.cone.is_finite()
            && self.drift.is_finite()
            && self.drift_low.is_finite()
            && self.life.is_finite()
            && self.low.ok()
            && self
                .speeds
                .is_none_or(|s| s[0].is_finite() && s[1].is_finite())
            && self
                .heights
                .is_none_or(|h| h[0].is_finite() && h[1].is_finite())
    }
}

/// The spray generators of one class.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HullSpray {
    pub emitters: Vec<HullEmitter>,
}

impl HullSpray {
    /// Keeps the usable emitters and bitmaps (finite values, a positive rate, life and size).
    pub fn sanitized(mut self) -> Self {
        for e in &mut self.emitters {
            e.bitmaps.retain(DataBitmap::ok);
            if !(e.life.is_finite() && e.life > 0.0) {
                e.life = 1.0;
            }
        }
        self.emitters.retain(|e| e.ok() && !e.bitmaps.is_empty());
        self
    }
}

/// The hull sprays and the sprite layers of their textures, kept by the renderer.
#[derive(Debug, Clone, Default)]
pub(crate) struct HullSprays {
    pub sprays: Vec<HullSpray>,
    /// Sprite-array layer of each texture handed over (index = `DataBitmap::sprite`).
    pub layers: Vec<SpriteLayer>,
}

impl HullSprays {
    fn layer(&self, b: &DataBitmap) -> SpriteLayer {
        b.sprite
            .and_then(|s| self.layers.get(usize::from(s)).copied())
            .unwrap_or(SpriteLayer::Spray)
    }
}

/// Sprites drawn per bitmap near the camera at full particle density (*our choice*: the
/// data's 500–2000 a second for one to two seconds are thousands; the bow's few hundred
/// keep it a soft cloud of small sprites, a few hundred per hull in all).
fn near_count(part: HullPart) -> f32 {
    match part {
        HullPart::Bow => 1000.0,
        HullPart::Stern => 300.0,
        HullPart::Exhaust => 70.0,
    }
}

/// Distance (m) within which a bitmap draws [`near_count`] sprites (*our choice*).
pub(crate) const LOD_NEAR: f32 = 50.0;
/// Fewest sprites a bitmap keeps however far (*our choice*: a far hull's spray is a spot).
const MIN_COUNT: f32 = 2.0;
/// Data particles one sprite may stand for before it grows (*our choice*).
const MERGE_FREE: f32 = 6.0;
/// Most a merged sprite grows (× the data's size; *our choice*).
const GROW_MAX: f32 = 6.0;
/// Narrowest a sprite is drawn (pixels; wider and as much fainter below it).
const PIXELS_MIN: f32 = 2.0;
/// Farthest hull drawn (m) and most hulls (nearest kept).
const RANGE: f32 = 12_000.0;
const MAX_HULLS: usize = 64;
/// Steps of the integration of a particle's flight over its curves.
const STEPS: usize = 6;
/// How far (m) a hull lies below its mean waterline before its generators' heights follow
/// it down (*our fit*: a seaway's heave and pitch are within it).
const SINK_SLACK: f32 = 0.5;
/// Soft edge (m) of a height window.
const HEIGHT_SOFT: f32 = 0.3;
/// Share of the hull's run a particle that moves with the hull (`LocalMovement`) still
/// falls behind (*our fit*: the observed bow spray starts bright at the stem and runs aft
/// along the fore body; wholly in the hull's frame it stood as a ball at the stem).
const LOCAL_LAG: f32 = 0.8;
/// How the bow's drops share the sheet's throw: a drop flies at `u^BREAKUP` of it, `u`
/// uniform (*our fit*: the data throws every drop at one speed (± 10 %), which draws the
/// sheet as a thin white line 3–4 m off the hull; the observed bow spray is a band
/// dense at the hull thinning out to single drops at that reach).
const BREAKUP: f32 = 1.5;
/// Least distance (m) of the bow's spray outside the hull's waterline (*our choice*).
const HULL_MARGIN: f32 = 0.15;
/// Share of the world's wind (× the bitmap's `WindCoef`) that carries a bitmap moving with
/// the hull (`LocalMovement`) (*our fit*: the data's `WindCoef` 1 with the whole wind, or
/// half of it as the particle falls behind, laid the bow's and stern's white water 8–12 m
/// out to the lee side in a 10 m/s wind, where the original's lies on both sides alike; at
/// this share a 10 m/s wind leans it about half a metre over its 2 s life).
pub(crate) const LOCAL_WIND: f32 = 0.025;
/// Share of the wake colour's darkness in the white water's (*our fit*: as dark as the wake
/// colour it read grey against the observed white churn). Its hue is the wake colour's
/// wholly ([`white_water`]), as the foam's on the sea.
const WAKE_TINT: f32 = 0.25;

/// The white water's colour under the wake colour `tint` (at most white): the tint's hue
/// at [`WAKE_TINT`] of its darkness, so the spray and the foam it falls on are one colour.
pub(crate) fn white_water(tint: Vec3) -> Vec3 {
    let m = tint.max_element();
    if m <= 1e-4 {
        return Vec3::ONE.lerp(tint, WAKE_TINT);
    }
    tint / m * (1.0 + (m - 1.0) * WAKE_TINT)
}
/// The sprites' width against the data's `Size` read in the 10 m unit (*our fit*, the same
/// for every class): the classes' own sizes put a merchant's bow sprites (0.35 growing
/// 2.5 ×) four times the boat's (0.3 × 0.5–0.7); at 0.5 the boat's bow spray is the observed
/// low band at the waterline and the merchant's mound stands about 2 m (observed 1–1.5 m).
const SIZE_FIT: f32 = 0.5;
/// The exhaust's opacity against the data's (*our fit*: the observed haze is barely seen
/// over the stern; drawn as the data gives it, a grey bank).
const EXHAUST_OPACITY: f32 = 0.3;

/// What the hull sprays of one frame share.
#[derive(Clone, Copy)]
pub(crate) struct SprayFrame<'a> {
    pub time: f64,
    /// Particle density (the graphics setting).
    pub density: f32,
    /// The wake's colour (`UseShipWakeColor`), at most white.
    pub tint: Vec3,
    /// Wind (m/s, horizontal).
    pub wind: Vec3,
    pub camera: Vec3,
    /// Metres per pixel at a metre's distance (the view's vertical field over its height).
    pub per_px: f32,
    /// Spray of the sea (bow and stern) drawn; the exhaust is drawn either way.
    pub sea: bool,
    pub surface: &'a dyn Fn(f32, f32) -> f32,
}

/// Particles drawn this frame by the hull sprays (counts for the report).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct SprayCount {
    pub hulls: u32,
    pub particles: u32,
}

/// The spray of every surface hull with a class's generators as particle groups (one per
/// hull and part) into `out`.
pub(crate) fn sprays(
    wakes: &[OwnedWake],
    data: &HullSprays,
    frame: SprayFrame<'_>,
    out: &mut ParticleGroups,
    near: &mut Vec<(usize, f32)>,
) -> SprayCount {
    let mut count = SprayCount::default();
    near.clear();
    near.extend(
        wakes
            .iter()
            .enumerate()
            .filter(|(_, w)| matches!(w.kind, WakeKind::Hull))
            .filter_map(|(i, w)| {
                let id = w.bow_spray?.spray?;
                data.sprays.get(usize::from(id.0))?;
                let d = Vec2::new(w.position.x - frame.camera.x, w.position.z - frame.camera.z)
                    .length();
                let d = (d - 0.5 * w.length)
                    .max(0.0)
                    .hypot(frame.camera.y - w.position.y);
                (d < RANGE).then_some((i, d))
            }),
    );
    near.sort_unstable_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    near.truncate(MAX_HULLS);
    for &(i, _) in near.iter() {
        let w = &wakes[i];
        let Some(b) = w.bow_spray else { continue };
        let Some(spray) = b.spray.and_then(|id| data.sprays.get(usize::from(id.0))) else {
            continue;
        };
        let mut any = false;
        for part in [HullPart::Bow, HullPart::Stern, HullPart::Exhaust] {
            if part != HullPart::Exhaust && !frame.sea {
                continue;
            }
            let group = out.start();
            for (ei, e) in spray.emitters.iter().enumerate() {
                if e.part == part {
                    hull_emitter(w, i as u32, ei as u32, e, data, frame, group);
                }
            }
            count.particles += group.len() as u32;
            any |= !group.is_empty();
            out.finish();
        }
        count.hulls += u32::from(any);
    }
    count
}

/// What one generator `e` of hull `w` shares between its particles.
struct EmitterCtx<'a, 'f> {
    w: &'a OwnedWake,
    e: &'a HullEmitter,
    frame: SprayFrame<'f>,
    /// The generator's scales at the hull's speed.
    s: SprayScales,
    /// Gate of the exhaust by the hull's state.
    gate_part: f32,
    fwd: Vec2,
    side: Vec2,
    /// The hull's length.
    l: f32,
    /// The generator's node over the waterline.
    node: Vec3,
    /// The stem (the waterline's fore end) the bow's spray is kept outside of.
    stem: Vec2,
    /// Upward speed available at the bow and signed cross-flow / headway.
    lift: f32,
    sweep: f32,
    velocity: Vec3,
    drift: Vec3,
    /// Distance from the camera to the node.
    dist: f32,
    /// Metres per pixel at the node.
    px: f32,
    seed: u32,
}

/// Model frame to the render frame (x starboard, y up, −z ahead) of a hull heading `fwd`.
fn turn(fwd: Vec2, side: Vec2, m: Vec3) -> Vec3 {
    let h = side * m.x - fwd * m.z;
    Vec3::new(h.x, m.y, h.y)
}

impl EmitterCtx<'_, '_> {
    fn turn(&self, m: Vec3) -> Vec3 {
        turn(self.fwd, self.side, m)
    }
}

/// The lattice of one bitmap's particles (octave, rate, identity seed).
struct Lattice {
    key: u32,
    max_rate: f32,
    /// Data particles a slot of this lattice stands for.
    per_slot: f32,
    fade: f32,
    step: f32,
    layer: SpriteLayer,
}

/// One particle's birth: its seeds, age, place and throw, before its look.
struct Launch {
    id: u32,
    age: f32,
    weight: f32,
    gate: f32,
    t: f32,
    throw: Vec3,
    carry: Vec3,
    vy: f32,
    start: Vec3,
}

/// The particles of one generator `e` of hull `w` (its `index` among the wakes).
fn hull_emitter(
    w: &OwnedWake,
    index: u32,
    ei: u32,
    e: &HullEmitter,
    data: &HullSprays,
    frame: SprayFrame<'_>,
    out: &mut Vec<Particle>,
) {
    let Some(bow) = w.bow_spray else { return };
    let v = w.speed;
    let gate_part = match e.part {
        HullPart::Exhaust => bow.exhaust.clamp(0.0, 1.0),
        _ => 1.0,
    };
    if gate_part <= 0.0 {
        return;
    }
    // The speed window: none below it, its low end's scales growing to 1 at its top.
    let f = match e.speeds {
        Some([lo, hi]) => {
            if v < lo || (lo <= 0.0 && hi <= 0.0) {
                return;
            }
            ((v - lo) / (hi - lo).max(0.01)).clamp(0.0, 1.0)
        }
        None => 1.0,
    };
    let s = e.low.at(f);
    let fwd = heading_forward(w.heading);
    let side = Vec2::new(-fwd.y, fwd.x);
    let surface = frame.surface;
    let centre = Vec2::new(w.position.x, w.position.z);
    // The hull's mean waterline: the sea along its middle half (as the bow bursts').
    let l = w.length;
    let mean = [-0.25f32, 0.0, 0.25]
        .iter()
        .map(|k| {
            let p = centre + fwd * (k * l);
            surface(p.x, p.y)
        })
        .sum::<f32>()
        / 3.0;
    let node2 = centre + fwd * (bow.model_ahead - e.position.z) + side * e.position.x;
    // The node rides at its place over the hull's mean waterline; a hull that has sunk
    // or trimmed below that (a boat diving, bow first) takes it down with it, past half a metre
    // of slack (a surfaced hull's heave and pitch in a seaway stay as they were).
    let sunk = bow.attitude.map_or(0.0, |[origin, rise]| {
        (mean - (origin - rise * e.position.z) - SINK_SLACK).max(0.0)
    });
    let node = Vec3::new(node2.x, mean + e.position.y - sunk, node2.y);
    // The stem (the waterline's fore end) the bow's spray is kept outside of.
    let stem = centre + fwd * bow.forward.clamp(0.0, 0.5 * l);
    // Sample ahead of the crest the hull itself raises. Entering the
    // rising face of a swell adds to the water thrown by the fine entry.
    let (lift, sweep) = if e.part == HullPart::Bow {
        let span = (w.beam * 0.6).clamp(2.0, 6.0);
        let ahead = stem + fwd * span;
        let face = (surface(ahead.x, ahead.y) - surface(stem.x, stem.y)) / span;
        let rise = (face * v).clamp(-1.5, 2.5);
        let head = crate::hullwater::bow_wave_height(v, l, w.beam);
        ((2.0 * G * head).sqrt() + rise, super::wake::bow_sweep(w))
    } else {
        (0.0, 0.0)
    };
    let lag = if e.local { LOCAL_LAG } else { 1.0 };
    let velocity = Vec3::new(fwd.x, 0.0, fwd.y) * v * lag;
    let drift = turn(fwd, side, e.drift_low.lerp(e.drift, f));
    let dist = node.distance(frame.camera).max(1.0);
    let px = frame.per_px.max(1e-5) * dist;
    let seed = hash_triple(w.length.to_bits(), w.beam.to_bits(), index) ^ (ei << 24);
    let ctx = EmitterCtx {
        w,
        e,
        frame,
        s,
        gate_part,
        fwd,
        side,
        l,
        node,
        stem,
        lift,
        sweep,
        velocity,
        drift,
        dist,
        px,
        seed,
    };
    for (bi, b) in e.bitmaps.iter().enumerate() {
        bitmap_particles(&ctx, data, (bi as u32, ei), b, out);
    }
}

/// The particles of one bitmap `b` (`bi`, `ei`: its index and its generator's) of a generator.
fn bitmap_particles(
    ctx: &EmitterCtx<'_, '_>,
    data: &HullSprays,
    (bi, ei): (u32, u32),
    b: &DataBitmap,
    out: &mut Vec<Particle>,
) {
    let (e, frame, dist) = (ctx.e, ctx.frame, ctx.dist);
    let key = ctx.seed ^ hash_triple(bi, 0x6873_7072, ei);
    // The data's particles alive at full speed, and our lattice.
    let longest = (b.life + b.life_variation.abs()).max(0.05);
    let max_rate = b.rate
        * b.rate_curve
            .iter()
            .map(|k| k[1])
            .fold(if b.rate_curve.is_empty() { 1.0 } else { 0.0 }, f32::max)
            .max(1e-3);
    let alive = max_rate * longest;
    if alive <= 0.0 {
        return;
    }
    let base = (near_count(e.part) * frame.density.clamp(0.1, 1.0))
        .min(alive)
        .max(1.0);
    let base_interval = longest / base;
    // Sprites wanted at this distance, as octaves of the lattice.
    let want = (base * (LOD_NEAR / dist).powi(2).min(1.0)).max(MIN_COUNT.min(base));
    let lod = (base / want).log2().clamp(0.0, 20.0);
    let level = lod.floor();
    let fade = lod - level;
    let step = 2f32.powi(level as i32);
    let interval = base_interval * step;
    // Data particles a slot of this lattice stands for.
    let per_slot = max_rate * interval;
    let n = (longest / interval).ceil() as u32 + 1;
    let layer = data.layer(b);
    let lattice = Lattice {
        key,
        max_rate,
        per_slot,
        fade,
        step,
        layer,
    };
    for (k, a) in emitted(frame.time, interval, longest, n) {
        let Some(launch) = launch(ctx, &lattice, b, k, a) else {
            continue;
        };
        if let Some(p) = sprite(ctx, &lattice, b, &launch) {
            out.push(p);
        }
    }
}

/// Birth of the particle in slot `k` at age `a`: kept or not by the density, its age against
/// its life, its place by the height window, its throw and its flight so far.
fn launch(
    ctx: &EmitterCtx<'_, '_>,
    lat: &Lattice,
    b: &DataBitmap,
    k: u32,
    a: f32,
) -> Option<Launch> {
    let (e, frame, s, node) = (ctx.e, ctx.frame, ctx.s, ctx.node);
    let surface = frame.surface;
    // The particle's identity on the finest lattice.
    let id = k.wrapping_mul(lat.step as u32);
    let r = |j: u32| rand3(lat.key, id, j);
    // Odd slots of this octave fade out towards the next; even ones take their share.
    let (weight, stays) = if k.is_multiple_of(2) {
        (1.0 + lat.fade, true)
    } else {
        (1.0 - lat.fade, false)
    };
    if !stays && weight <= 1e-3 {
        return None;
    }
    // Kept with the density at this speed × the rate curve over the generator's life.
    let born = frame.time - f64::from(a);
    let phase = (born / f64::from(e.life)).rem_euclid(1.0) as f32;
    let keep = s.density * b.rate * curve_at(&b.rate_curve, phase) / lat.max_rate;
    if r(0) >= keep {
        return None;
    }
    let life = ((b.life + b.life_variation * (2.0 * r(1) - 1.0)) * s.life).max(0.05);
    if a >= life {
        return None;
    }
    let t = a / life;
    // Where it was born: the node then (the hull ran on along its heading), anywhere
    // on the emission disc.
    let phi = TAU * r(2);
    let rho = e.radius * r(3).sqrt();
    let mut start = node - ctx.velocity * a + Vec3::new(phi.cos(), 0.0, phi.sin()) * rho;
    // The height window: the node's height above the sea where it was born.
    let gate = match e.heights {
        Some([lo, hi]) => {
            let h = node.y - surface(start.x, start.z);
            smoothstep(lo - HEIGHT_SOFT, lo, h) * (1.0 - smoothstep(hi, hi + HEIGHT_SOFT, h))
        }
        None => 1.0,
    };
    if gate <= 1e-3 {
        return None;
    }
    // Thrown along its direction (within the cone), slowed by the speed curve,
    // pulled by its weight along the weight curve, drifting with the generator's
    // wind and the world's.
    // The bow's sheet breaks into drops thrown at any share of its speed, most of
    // them slow ([`BREAKUP`]): a band from the hull out to the sheet's reach.
    let breakup = if e.part == HullPart::Bow {
        r(11).powf(BREAKUP)
    } else {
        1.0
    };
    let throw = ctx.turn(in_cone(b.direction, e.cone, r(4), r(5)))
        * ((b.speed + b.speed_variation * (2.0 * r(6) - 1.0)).max(0.0) * s.velocity * breakup);
    // The world's wind leans white water that moves with the hull only a little
    // ([`LOCAL_WIND`]); it carries the exhaust's smoke as the data says.
    let wind_share = if e.local { LOCAL_WIND } else { 1.0 };
    let carry = ctx.drift + frame.wind * (b.wind * wind_share);
    let dt = a / STEPS as f32;
    let mut vy = 0.0;
    let mut fall = 0.0;
    let mut along = 0.0;
    for j in 0..STEPS {
        let tm = (j as f32 + 0.5) * dt / life;
        along += curve_at(&b.speed_curve, tm) * dt;
        let acc = -G * b.weight * s.weight * curve_at(&b.weight_curve, tm);
        fall += (vy + 0.5 * acc * dt) * dt;
        vy += acc * dt;
    }
    start += throw * along + carry * a + Vec3::Y * fall;
    Some(Launch {
        id,
        age: a,
        weight,
        gate,
        t,
        throw,
        carry,
        vy,
        start,
    })
}

/// The sprite of a launched particle: the bow's stem kept clear, its size, opacity and look,
/// or `None` when it would not be seen.
fn sprite(
    ctx: &EmitterCtx<'_, '_>,
    lat: &Lattice,
    b: &DataBitmap,
    launch: &Launch,
) -> Option<Particle> {
    let (e, w, frame, s) = (ctx.e, ctx.w, ctx.frame, ctx.s);
    let (fwd, side, l) = (ctx.fwd, ctx.side, ctx.l);
    let surface = frame.surface;
    let r = |j: u32| rand3(lat.key, launch.id, j);
    let Launch {
        weight,
        gate,
        t,
        throw,
        carry,
        vy,
        ..
    } = *launch;
    let mut start = launch.start;
    // The stem's spray rides out along the fore body as the hull widens behind it:
    // its throw is counted from the waterline's edge, never inside it (*our
    // reading*: the bow's white water is pushed aside by the hull; left in the water
    // it lay under the casing).
    if e.part == HullPart::Bow {
        let rel = Vec2::new(start.x, start.z) - ctx.stem;
        let x = -rel.dot(fwd);
        let y = rel.dot(side);
        if x > 0.0 && x < l {
            let edge = crate::hullwater::half_breadth(l, w.beam, x) + HULL_MARGIN;
            let sign = if y == 0.0 {
                b.direction.x.signum()
            } else {
                y.signum()
            };
            let p = Vec2::new(start.x, start.z) + side * (sign * (edge + y.abs()) - y);
            start.x = p.x;
            start.z = p.y;
        }
    }
    let mut size = (b.size + b.size_variation * (2.0 * r(7) - 1.0)).max(0.0)
        * curve_at(&b.size_curve, t).max(0.0)
        * s.size
        * SIZE_FIT;
    // White water lies on the sea; it never sinks into it (*our reading*: the data's
    // weight curves pull the bow's spray down at once, and the observed stems keep a
    // bright mound at the waterline). The sea hides the sprite's lower half.
    let sea = surface(start.x, start.z);
    start.y = start.y.max(sea);
    let mut launch_vy = 0.0;
    if e.part == HullPart::Bow {
        // The faster fringe of the sheet leaves the crest. Separate the
        // airborne drops from the water sliding aft along the hull.
        let side_of_stem = (Vec2::new(start.x, start.z) - ctx.stem).dot(side).signum();
        let load = (1.0 + side_of_stem * ctx.sweep).clamp(0.65, 1.35);
        let fringe = r(12);
        let up = ctx.lift.max(0.0) * load * (0.25 + 0.9 * fringe * fringe);
        let age = launch.age;
        let height = (up - 0.5 * G * age) * age;
        if height > start.y - sea {
            start.y = sea + height;
            launch_vy = up - G * age;
        }
        size *= 1.0 - 0.56 * fringe * fringe;
    }
    let alpha = ((b.opacity + b.opacity_variation * (2.0 * r(8) - 1.0))
        * curve_at(&b.opacity_curve, t)
        * s.opacity)
        .clamp(0.0, 1.0);
    if size <= 0.0 || alpha <= 1e-3 {
        return None;
    }
    // One sprite for `m` of the data's: theirs stacked, grown past a few.
    let m = lat.per_slot * weight;
    let grow = (m / MERGE_FREE).sqrt().clamp(1.0, GROW_MAX);
    let mut opacity = 1.0 - (1.0 - alpha.min(0.999)).powf(m / (grow * grow));
    size *= grow;
    let floor = PIXELS_MIN * ctx.px;
    if size < floor {
        opacity *= (size / floor).powi(2);
        size = floor;
    }
    let part_opacity = if e.part == HullPart::Exhaust {
        EXHAUST_OPACITY
    } else {
        1.0
    };
    let opacity = opacity * gate * ctx.gate_part * part_opacity;
    if opacity <= 2e-3 {
        return None;
    }
    let mut p = Particle::new(start, size, lat.layer);
    if e.part == HullPart::Bow {
        // Follow the throw relative to the moving stem. Once the spray
        // lands, flatten its downward motion into a surface streak.
        let mut velocity =
            throw * curve_at(&b.speed_curve, t) + carry - Vec3::new(fwd.x, 0.0, fwd.y) * w.speed;
        velocity.y += vy;
        if launch_vy != 0.0 {
            velocity.y = launch_vy;
        }
        if start.y <= sea {
            velocity.y = velocity.y.max(0.0);
        }
        p.streak = (velocity * 0.06).clamp_length_max(0.45 * size);
        p.edge_fade = 0.35;
    }
    p.albedo = if e.part == HullPart::Exhaust {
        b.colour_at(t)
    } else {
        white_water(frame.tint) * b.colour_at(t)
    };
    p.opacity = opacity.min(1.0);
    // A random turn of the sprite (*our choice*: the data's spin is 0, and one
    // texture the same way up repeats visibly).
    p.rotation = TAU * r(9) + b.spin_variation * (2.0 * r(10) - 1.0);
    p.forward = 0.3;
    p.extinction = if e.part == HullPart::Exhaust {
        0.3
    } else {
        0.02
    };
    Some(p)
}

/// A vector within `cone` radians of `dir`, as long as `dir`.
pub(crate) fn in_cone(dir: Vec3, cone: f32, u: f32, v: f32) -> Vec3 {
    let len = dir.length();
    if len <= 1e-6 || cone <= 1e-4 {
        return dir;
    }
    let d = dir / len;
    let cos_t = 1.0 - u * (1.0 - cone.min(std::f32::consts::PI).cos());
    let sin_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
    let phi = TAU * v;
    let (a, b) = d.any_orthonormal_pair();
    (d * cos_t + (a * phi.cos() + b * phi.sin()) * sin_t) * len
}
