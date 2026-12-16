//! The spray generators the data puts on each hull (`documentation/rendering/effects/particles.md`,
//! "Hull spray"): the white water thrown off the stem, the churn at the stern and a boat's
//! diesel exhaust, emitted all the time the hull runs within each generator's speed and height
//! windows. Each class's generators are handed over once ([`crate::Renderer::set_hull_sprays`],
//! read by `opensh_app::ship_spray::hull_spray`) and each hull names its class in its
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
/// Share of the wake's colour in the white water's (*our fit*: tinted wholly it read grey
/// against the observed white churn).
const WAKE_TINT: f32 = 0.25;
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
    // Model frame to the render frame (x starboard, y up, −z ahead).
    let turn = |m: Vec3| {
        let h = side * m.x - fwd * m.z;
        Vec3::new(h.x, m.y, h.y)
    };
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
    let lag = if e.local { LOCAL_LAG } else { 1.0 };
    let velocity = Vec3::new(fwd.x, 0.0, fwd.y) * v * lag;
    let drift = turn(e.drift_low.lerp(e.drift, f));
    let dist = node.distance(frame.camera).max(1.0);
    let px = frame.per_px.max(1e-5) * dist;
    let seed = hash_triple(w.length.to_bits(), w.beam.to_bits(), index) ^ (ei << 24);
    for (bi, b) in e.bitmaps.iter().enumerate() {
        let key = seed ^ hash_triple(bi as u32, 0x6873_7072, ei);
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
            continue;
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
        for (k, a) in emitted(frame.time, interval, longest, n) {
            // The particle's identity on the finest lattice.
            let id = k.wrapping_mul(step as u32);
            let r = |j: u32| rand3(key, id, j);
            // Odd slots of this octave fade out towards the next; even ones take their share.
            let (weight, stays) = if k % 2 == 0 {
                (1.0 + fade, true)
            } else {
                (1.0 - fade, false)
            };
            if !stays && weight <= 1e-3 {
                continue;
            }
            // Kept with the density at this speed × the rate curve over the generator's life.
            let born = frame.time - f64::from(a);
            let phase = (born / f64::from(e.life)).rem_euclid(1.0) as f32;
            let keep = s.density * b.rate * curve_at(&b.rate_curve, phase) / max_rate;
            if r(0) >= keep {
                continue;
            }
            let life = ((b.life + b.life_variation * (2.0 * r(1) - 1.0)) * s.life).max(0.05);
            if a >= life {
                continue;
            }
            let t = a / life;
            // Where it was born: the node then (the hull ran on along its heading), anywhere
            // on the emission disc.
            let phi = TAU * r(2);
            let rho = e.radius * r(3).sqrt();
            let mut start = node - velocity * a + Vec3::new(phi.cos(), 0.0, phi.sin()) * rho;
            // The height window: the node's height above the sea where it was born.
            let gate = match e.heights {
                Some([lo, hi]) => {
                    let h = node.y - surface(start.x, start.z);
                    smoothstep(lo - HEIGHT_SOFT, lo, h)
                        * (1.0 - smoothstep(hi, hi + HEIGHT_SOFT, h))
                }
                None => 1.0,
            };
            if gate <= 1e-3 {
                continue;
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
            let throw = turn(in_cone(b.direction, e.cone, r(4), r(5)))
                * ((b.speed + b.speed_variation * (2.0 * r(6) - 1.0)).max(0.0)
                    * s.velocity
                    * breakup);
            // The world's wind leans white water that moves with the hull only a little
            // ([`LOCAL_WIND`]); it carries the exhaust's smoke as the data says.
            let wind_share = if e.local { LOCAL_WIND } else { 1.0 };
            let carry = drift + frame.wind * (b.wind * wind_share);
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
            // The stem's spray rides out along the fore body as the hull widens behind it:
            // its throw is counted from the waterline's edge, never inside it (*our
            // reading*: the bow's white water is pushed aside by the hull; left in the water
            // it lay under the casing).
            if e.part == HullPart::Bow {
                let rel = Vec2::new(start.x, start.z) - stem;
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
            let alpha = ((b.opacity + b.opacity_variation * (2.0 * r(8) - 1.0))
                * curve_at(&b.opacity_curve, t)
                * s.opacity)
                .clamp(0.0, 1.0);
            if size <= 0.0 || alpha <= 1e-3 {
                continue;
            }
            // One sprite for `m` of the data's: theirs stacked, grown past a few.
            let m = per_slot * weight;
            let grow = (m / MERGE_FREE).sqrt().clamp(1.0, GROW_MAX);
            let mut opacity = 1.0 - (1.0 - alpha.min(0.999)).powf(m / (grow * grow));
            size *= grow;
            let floor = PIXELS_MIN * px;
            if size < floor {
                opacity *= (size / floor).powi(2);
                size = floor;
            }
            let part_opacity = if e.part == HullPart::Exhaust {
                EXHAUST_OPACITY
            } else {
                1.0
            };
            let opacity = opacity * gate * gate_part * part_opacity;
            if opacity <= 2e-3 {
                continue;
            }
            let mut p = Particle::new(start, size, layer);
            if e.part == HullPart::Bow {
                // Follow the throw relative to the moving stem. Once the spray
                // lands, flatten its downward motion into a surface streak.
                let mut velocity = throw * curve_at(&b.speed_curve, t) + carry
                    - Vec3::new(fwd.x, 0.0, fwd.y) * w.speed;
                velocity.y += vy;
                if start.y <= sea {
                    velocity.y = velocity.y.max(0.0);
                }
                p.streak = (velocity * 0.06).clamp_length_max(0.45 * size);
                p.edge_fade = 0.35;
            }
            p.albedo = if e.part == HullPart::Exhaust {
                b.colour_at(t)
            } else {
                Vec3::ONE.lerp(frame.tint, WAKE_TINT) * b.colour_at(t)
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
            out.push(p);
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::BowSpray;

    fn bitmap(direction: Vec3) -> DataBitmap {
        DataBitmap {
            life: 2.0,
            rate: 500.0,
            size: 1.5,
            direction,
            speed: 9.0,
            speed_curve: vec![[0.0, 1.2], [0.25, 0.5], [0.75, 0.0], [1.0, 0.0]],
            opacity: 1.0,
            opacity_curve: vec![[0.0, 0.1], [0.15, 1.0], [0.75, 0.2], [1.0, 0.0]],
            ..DataBitmap::default()
        }
    }

    fn spray() -> HullSprays {
        let bow = HullEmitter {
            part: HullPart::Bow,
            position: Vec3::new(0.0, 0.0, -30.0),
            radius: 0.2,
            life: 10.0,
            speeds: Some([2.0, 5.0]),
            low: SprayScales {
                opacity: 0.2,
                ..SprayScales::default()
            },
            heights: Some([-2.5, 10.0]),
            bitmaps: vec![
                bitmap(Vec3::new(0.3, 0.0, 0.0)),
                bitmap(Vec3::new(-0.3, 0.0, 0.0)),
            ],
            ..HullEmitter::default()
        };
        let exhaust = HullEmitter {
            part: HullPart::Exhaust,
            position: Vec3::new(2.0, 1.5, 25.0),
            life: 20.0,
            speeds: Some([0.0, 10.0]),
            bitmaps: vec![DataBitmap {
                life: 6.0,
                rate: 75.0,
                size: 0.4,
                size_curve: vec![[0.0, 7.0], [1.0, 17.0]],
                direction: Vec3::new(0.15, 1.0, 0.8),
                speed: 2.75,
                opacity: 0.05,
                ..DataBitmap::default()
            }],
            ..HullEmitter::default()
        };
        HullSprays {
            sprays: vec![
                HullSpray {
                    emitters: vec![bow, exhaust],
                }
                .sanitized(),
            ],
            layers: Vec::new(),
        }
    }

    fn hull(speed: f32, exhaust: f32, kind: WakeKind) -> OwnedWake {
        OwnedWake {
            position: Vec3::ZERO,
            heading: 0.0,
            speed,
            beam: 6.0,
            length: 67.0,
            kind,
            hull_strip: None,
            bow_spray: Some(BowSpray {
                forward: 30.0,
                life: 2.0,
                rate: 1000.0,
                speeds: None,
                low: [1.0; 3],
                spray: Some(HullSprayId(0)),
                model_ahead: 0.0,
                exhaust,
                attitude: None,
            }),
            trail: Vec::new(),
        }
    }

    fn run(wakes: &[OwnedWake], time: f64, camera: Vec3) -> (Vec<Vec<Particle>>, SprayCount) {
        let mut out = ParticleGroups::default();
        let flat = |_: f32, _: f32| 0.0;
        let frame = SprayFrame {
            time,
            density: 1.0,
            tint: Vec3::ONE,
            wind: Vec3::ZERO,
            camera,
            per_px: 0.001,
            sea: true,
            surface: &flat,
        };
        let c = sprays(wakes, &spray(), frame, &mut out, &mut Vec::new());
        (out.as_slice().to_vec(), c)
    }

    #[test]
    fn the_bow_throws_spray_in_a_calm_sea_within_its_speed_window() {
        let cam = Vec3::new(40.0, 5.0, -30.0);
        // Below the window: nothing from the bow; the exhaust only with diesels running.
        let (g, c) = run(&[hull(1.0, 0.0, WakeKind::Hull)], 50.0, cam);
        assert_eq!(c.particles, 0, "{g:?}");
        let (_, c) = run(&[hull(1.0, 1.0, WakeKind::Hull)], 50.0, cam);
        assert!(c.particles > 0);
        // At flank, a flat sea: a continuous plume at the stem, left behind as the hull runs.
        let (g, c) = run(&[hull(8.7, 0.0, WakeKind::Hull)], 50.0, cam);
        assert!(c.particles > 150, "{}", c.particles);
        let bow: Vec<&Particle> = g.iter().flatten().collect();
        let z_max = bow.iter().map(|p| p.pos.z).fold(f32::MIN, f32::max);
        let z_min = bow.iter().map(|p| p.pos.z).fold(f32::MAX, f32::min);
        assert!(z_min > -31.5 && z_max > -20.0, "{z_min} {z_max}");
        // Thrown to both sides, a few metres out, lying on or above the sea.
        assert!(bow.iter().any(|p| p.pos.x > 1.0) && bow.iter().any(|p| p.pos.x < -1.0));
        assert!(bow.iter().all(|p| p.pos.x.abs() < 8.0 && p.pos.y >= 0.0));
        // The same input, the same particles.
        let (h, _) = run(&[hull(8.7, 0.0, WakeKind::Hull)], 50.0, cam);
        assert_eq!(
            g.iter().flatten().map(|p| p.pos).collect::<Vec<_>>(),
            h.iter().flatten().map(|p| p.pos).collect::<Vec<_>>()
        );
        // A dived boat throws nothing.
        let (_, c) = run(
            &[hull(8.7, 1.0, WakeKind::Submerged { depth: 10.0 })],
            50.0,
            cam,
        );
        assert_eq!(c.particles, 0);
    }

    #[test]
    fn a_beam_wind_leans_the_white_water_only_a_little() {
        let mut out = ParticleGroups::default();
        let flat = |_: f32, _: f32| 0.0;
        let frame = SprayFrame {
            time: 50.0,
            density: 1.0,
            tint: Vec3::ONE,
            wind: Vec3::new(10.0, 0.0, 0.0),
            camera: Vec3::new(40.0, 5.0, -30.0),
            per_px: 0.001,
            sea: true,
            surface: &flat,
        };
        let wakes = [hull(8.7, 0.0, WakeKind::Hull)];
        sprays(&wakes, &spray(), frame, &mut out, &mut Vec::new());
        let xs: Vec<f32> = out.as_slice()[0].iter().map(|p| p.pos.x).collect();
        let (lo, hi) = xs
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
        // Both sides alike, within a metre.
        assert!(lo < -1.0 && hi > 1.0, "{lo} {hi}");
        assert!((hi + lo).abs() < 1.0, "{lo} {hi}");
    }

    #[test]
    fn far_hulls_keep_a_few_larger_sprites() {
        let near = run(
            &[hull(8.7, 0.0, WakeKind::Hull)],
            50.0,
            Vec3::new(40.0, 5.0, -30.0),
        )
        .0;
        let far = run(
            &[hull(8.7, 0.0, WakeKind::Hull)],
            50.0,
            Vec3::new(3000.0, 400.0, -30.0),
        )
        .0;
        let count = |g: &[Vec<Particle>]| g.iter().map(Vec::len).sum::<usize>();
        let mean_size = |g: &[Vec<Particle>]| {
            g.iter().flatten().map(|p| p.size).sum::<f32>() / count(g).max(1) as f32
        };
        assert!(
            count(&far) >= 1 && count(&far) < count(&near) / 10,
            "{} {}",
            count(&far),
            count(&near)
        );
        assert!(mean_size(&far) > 3.0 * mean_size(&near));
        assert!(far.iter().flatten().any(|p| p.opacity > 0.25));
    }

    #[test]
    fn the_lattice_thins_without_popping() {
        // Moving the camera a little changes the sprites a little: the survivors of a
        // coarser octave are the same particles.
        let a = run(
            &[hull(8.7, 0.0, WakeKind::Hull)],
            50.0,
            Vec3::new(200.0, 20.0, 0.0),
        )
        .0;
        let b = run(
            &[hull(8.7, 0.0, WakeKind::Hull)],
            50.0,
            Vec3::new(203.0, 20.0, 0.0),
        )
        .0;
        let cover = |g: &[Vec<Particle>]| {
            g.iter()
                .flatten()
                .map(|p| p.opacity * p.size * p.size)
                .sum::<f32>()
        };
        let (ca, cb) = (cover(&a), cover(&b));
        assert!((ca - cb).abs() < 0.1 * ca, "{ca} {cb}");
    }

    #[test]
    fn a_convoy_costs_a_few_sprites_a_ship() {
        // The hull layers follow the fixed and data layers (the shader's `HULL_LAYER`).
        assert_eq!(crate::effects::sprites::HULL_LAYER, 49);
        // Forty ships 1–8 km off, slow, and the boat close by at flank.
        let mut wakes: Vec<OwnedWake> = (0..40)
            .map(|i| {
                let mut w = hull(3.5, 0.0, WakeKind::Hull);
                w.position = Vec3::new(1000.0 + 180.0 * i as f32, 0.0, -2000.0);
                w
            })
            .collect();
        let cam = Vec3::new(40.0, 5.0, -30.0);
        let (_, alone) = run(&[hull(8.7, 1.0, WakeKind::Hull)], 50.0, cam);
        wakes.push(hull(8.7, 1.0, WakeKind::Hull));
        let start = std::time::Instant::now();
        let (g, c) = run(&wakes, 50.0, cam);
        let spent = start.elapsed();
        let convoy = c.particles - alone.particles;
        println!(
            "boat {} particles, convoy of 40 {convoy}, {spent:?}",
            alone.particles
        );
        assert_eq!(c.hulls, 41);
        assert!((40..40 * 40).contains(&convoy), "{convoy}");
        // Every far ship keeps a visible bright spot at its stem.
        assert!(g.iter().flatten().filter(|p| p.pos.x > 900.0).count() >= 40);
    }
}
