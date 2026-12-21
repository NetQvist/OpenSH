//! The water the data's stream sets pour out of a boat's hull (`documentation/rendering/
//! hulls-in-water.md`, "Streams from the hull"): the mod packs put a node at each drain hole
//! of a boat's casing (and at its bow, waterline and deck) whose `WaterInteraction` creates a
//! particle generator of the library; each generator's `WaterSurfaceTransition` starts it when
//! its own node comes out of the sea (or, `Diving`, goes under), and it runs once over its
//! `LifeTime` (its rate curve falling to nothing). The game times each node's crossings
//! (`opensh_present::hull_streams`); the generators are registered with the classes' hull
//! sprays ([`crate::Renderer::set_hull_sprays`]) and each stream names its set and emitter.
//!
//! Stateless like [`super::hull_spray`] (whose flight, colour and merging rules it shares): a
//! fixed lattice of birth times per bitmap; a slot born `a` seconds ago belongs to the newest
//! run that had started by then (an earlier one ends where the next begins) and is kept with
//! the probability of the rate curve at its share of that run. Particles move with the hull
//! while the generator does (a node with `WorldLink` leaves them where they were born) and,
//! as the data says (`VisibleUnderWater` false), are not drawn under the sea.

use std::f32::consts::TAU;

use glam::{Mat3, Vec3};

use super::data_effect::{DataBitmap, curve_at};
use super::hull_spray::{
    HullEmitter, HullSprayId, HullSprays, SprayFrame, SprayScales, in_cone, integrate,
};
use super::particles::{Particle, ParticleGroups, emitted};
use super::sprites::SpriteLayer;
use super::{hash_triple, rand3};
use opensh_core::math::smoothstep;

/// One node of a stream set this frame ([`crate::Renderer::set_hull_streams`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullStream {
    /// The registered set (a [`crate::HullSpray`] of the classes' hull sprays) and the
    /// generator in it.
    pub spray: HullSprayId,
    pub emitter: u16,
    /// The node now (render frame).
    pub position: Vec3,
    /// The node's frame (the data's directions and its emission disc) → render frame.
    pub basis: Mat3,
    /// The hull's velocity (render frame, m/s) and its speed through the water (m/s, the
    /// generator's speed window).
    pub velocity: Vec3,
    pub speed: f32,
    /// The node's height above the sea now (m; the generator's height window).
    pub height: f32,
    /// Seconds since the generator's last two starts, newest first ([`f32::INFINITY`]: none).
    pub runs: [f32; 2],
    /// The particles stay with the node (no `WorldLink`).
    pub attached: bool,
    /// Picks the random variation (fixed per node).
    pub seed: u32,
    /// Share of the data's rate it pours at (0 … 1; 1: as the data has it): the water its
    /// part of the hull carried out (`crate::hullwater::stream_strength`).
    pub strength: f32,
}

impl HullStream {
    fn ok(&self) -> bool {
        self.position.is_finite()
            && self.basis.is_finite()
            && self.velocity.is_finite()
            && self.speed.is_finite()
            && self.height.is_finite()
            && self.strength.is_finite()
            && !self.runs.iter().any(|r| r.is_nan())
    }

    /// Whether any run can still have particles alive `longest` seconds after it ended.
    fn live(&self, run: f32, longest: f32) -> bool {
        self.runs[0] < run + longest
    }
}

/// Sprites per bitmap of one stream near the camera at full particle density (*our choice*:
/// a boat has a hundred or more stream nodes; a few dozen sprites each keep a casing's
/// streams to a few thousand).
const NEAR_COUNT: f32 = 24.0;
/// Distance (m) within which a bitmap draws [`NEAR_COUNT`] (*our choice*).
const LOD_NEAR: f32 = 60.0;
/// Farthest node drawn (m; *our choice*: a stream is a few pixels beyond).
const RANGE: f32 = 800.0;
/// Most particles of all streams in a frame (*our choice*; the nearest streams first).
const BUDGET: usize = 12_000;
/// Data particles one sprite may stand for before it grows, and most it grows (× size).
const MERGE_FREE: f32 = 6.0;
const GROW_MAX: f32 = 4.0;
/// Within this distance (m) a sprite never grows for the particles it stands for (*our
/// choice*): each node's fall stays as thin as one of its drops, and a row of slots reads as
/// a row of separate falls (grown, neighbouring falls ran together into clumps).
const THIN_RANGE: f32 = 150.0;
/// Narrowest sprite (pixels; wider and as much fainter below it).
const PIXELS_MIN: f32 = 1.5;
/// Soft edge (m) of a height window and of the sea hiding a particle.
const SOFT: f32 = 0.3;
const SEA_SOFT: f32 = 0.15;
/// The sprites' width against the data's `Size` read in the 10 m unit (*our fit*, as the
/// hull spray's `SIZE_FIT`: the casing streams' streaked bitmap, 2 m in the data, draws
/// 1.2 m tall and its streaks about 0.5 m wide, the falls 1–2 m and a slot wide).
const SIZE_FIT: f32 = 0.6;
/// Brightness of the falling water over the data's white (*our fit*, as the torpedo
/// curtain's white: thin falling water lit through and from the sea's glare reads near
/// white even on the hull's shaded side).
const WATER_WHITE: f32 = 1.4;

/// Particles drawn this frame by the streams (counts for the report).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct StreamCount {
    pub streams: u32,
    pub particles: u32,
}

/// The particles of every running stream as one particle group per hull set into `out`;
/// `near` is a reused working list.
pub(crate) fn streams(
    list: &[HullStream],
    data: &HullSprays,
    frame: SprayFrame<'_>,
    out: &mut ParticleGroups,
    near: &mut Vec<(usize, f32)>,
) -> StreamCount {
    let mut count = StreamCount::default();
    near.clear();
    near.extend(list.iter().enumerate().filter_map(|(i, s)| {
        let e = data
            .sprays
            .get(usize::from(s.spray.0))?
            .emitters
            .get(usize::from(s.emitter))?;
        let longest = e
            .bitmaps
            .iter()
            .map(|b| b.life + b.life_variation.abs())
            .fold(0.0f32, f32::max);
        if !s.ok() || !s.live(e.life.max(0.0), longest) {
            return None;
        }
        let d = s.position.distance(frame.camera);
        (d < RANGE).then_some((i, d))
    }));
    near.sort_unstable_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    let group = out.start();
    for &(i, d) in near.iter() {
        if group.len() >= BUDGET {
            break;
        }
        let before = group.len();
        stream(&list[i], d, data, frame, group);
        count.streams += u32::from(group.len() > before);
    }
    count.particles = group.len() as u32;
    out.finish();
    count
}

/// The particles of stream `s` (`dist` m from the camera).
fn stream(
    s: &HullStream,
    dist: f32,
    data: &HullSprays,
    frame: SprayFrame<'_>,
    out: &mut Vec<Particle>,
) {
    let Some(e) = data
        .sprays
        .get(usize::from(s.spray.0))
        .and_then(|set| set.emitters.get(usize::from(s.emitter)))
    else {
        return;
    };
    // The speed window: none below it, its low end's scales growing to 1 at its top.
    let f = match e.speeds {
        Some([lo, hi]) => {
            if s.speed < lo || (lo <= 0.0 && hi <= 0.0) {
                return;
            }
            ((s.speed - lo) / (hi - lo).max(0.01)).clamp(0.0, 1.0)
        }
        None => 1.0,
    };
    // The height window: the node's height above the sea.
    let gate = match e.heights {
        Some([lo, hi]) => {
            smoothstep(lo - SOFT, lo, s.height) * (1.0 - smoothstep(hi, hi + SOFT, s.height))
        }
        None => 1.0,
    };
    if gate <= 1e-3 {
        return;
    }
    let scales = e.low.at(f);
    let run = e.life.max(0.05);
    let lag = if s.attached && e.local { 0.0 } else { 1.0 };
    let drift = s.basis * e.drift_low.lerp(e.drift, f);
    let px = frame.per_px.max(1e-5) * dist.max(1.0);
    // The active list changes each time another drain starts or stops.
    let ctx = StreamCtx {
        s,
        e,
        frame,
        scales,
        gate,
        run,
        lag,
        drift,
        px,
        seed: s.seed,
        dist,
    };
    for (bi, b) in e.bitmaps.iter().enumerate() {
        bitmap_particles(&ctx, data, bi as u32, b, out);
    }
}

/// The shared values of one stream's generator.
struct StreamCtx<'a, 'f> {
    s: &'a HullStream,
    e: &'a HullEmitter,
    frame: SprayFrame<'f>,
    scales: SprayScales,
    /// The height window's gate.
    gate: f32,
    /// Seconds one run of the generator lasts.
    run: f32,
    lag: f32,
    drift: Vec3,
    /// Metres per pixel at the node.
    px: f32,
    seed: u32,
    dist: f32,
}

/// The lattice of one bitmap's particles (octave, rate, identity seed).
struct Lattice {
    key: u32,
    max_rate: f32,
    per_slot: f32,
    fade: f32,
    step: f32,
    layer: SpriteLayer,
    /// An attached sideways jet has a continuous core between the scattered drops.
    jet: bool,
    /// Persistent variation of the outflow between neighbouring holes.
    discharge: f32,
}

/// The particles of bitmap `bi` (`b`) of a stream's generator.
fn bitmap_particles(
    ctx: &StreamCtx<'_, '_>,
    data: &HullSprays,
    bi: u32,
    b: &DataBitmap,
    out: &mut Vec<Particle>,
) {
    let (s, frame, dist) = (ctx.s, ctx.frame, ctx.dist);
    let key = ctx.seed ^ hash_triple(bi, 0x7374_726d, u32::from(s.emitter));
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
    // The particle-density setting thins only the generators the data flags for it.
    let base = (NEAR_COUNT * b.density(frame.density).clamp(0.1, 1.0))
        .min(alive)
        .max(1.0);
    let want = (base * (LOD_NEAR / dist.max(1.0)).powi(2).min(1.0)).max(1.0);
    let lod = (base / want).log2().clamp(0.0, 20.0);
    let level = lod.floor();
    let fade = lod - level;
    let step = 2f32.powi(level as i32);
    let interval = longest / base * step;
    let per_slot = max_rate * interval;
    let n = (longest / interval).ceil() as u32 + 1;
    let layer = b
        .sprite
        .and_then(|i| data.layers.get(usize::from(i)).copied())
        .unwrap_or(SpriteLayer::Spray);
    let lattice = Lattice {
        key,
        max_rate,
        per_slot,
        fade,
        step,
        layer,
        jet: s.attached && ctx.e.local && !b.flat && b.direction.x.abs() > b.direction.y.abs(),
        discharge: 0.75 + 0.25 * rand3(s.seed, 0, 18),
    };
    // Stagger adjacent slots so a whole row cannot pulse on the same tick.
    let phase = f64::from(rand3(key, 0, 17) * longest / base);
    for (k, a) in emitted(frame.time + phase, interval, longest, n) {
        if out.len() >= BUDGET {
            break;
        }
        if let Some(q) = particle(ctx, &lattice, b, k, a) {
            out.push(q);
        }
    }
}

/// The particle of slot `k` at age `a`, or `None` when it is not born, not alive, under the
/// sea or too faint to see.
fn particle(
    ctx: &StreamCtx<'_, '_>,
    lat: &Lattice,
    b: &DataBitmap,
    k: u32,
    a: f32,
) -> Option<Particle> {
    let (s, e, scales) = (ctx.s, ctx.e, ctx.scales);
    let surface = ctx.frame.surface;
    let id = k.wrapping_mul(lat.step as u32);
    let r = |j: u32| rand3(lat.key, id, j);
    let (weight, stays) = if k.is_multiple_of(2) {
        (1.0 + lat.fade, true)
    } else {
        (1.0 - lat.fade, false)
    };
    if !stays && weight <= 1e-3 {
        return None;
    }
    // The run it was born in: the newest started by then; an earlier one ends where
    // the next began.
    let since = born_in(s.runs, a, ctx.run)?;
    let rate = b.rate * curve_at(&b.rate_curve, since / ctx.run) / lat.max_rate;
    let keep = (scales.density * s.strength * rate).clamp(0.0, 1.0);
    // For the jet, carry thinning in the coverage as well as the number of
    // drops. Otherwise a weak pour flickers between isolated puffs and gaps.
    let chance = if lat.jet { (keep * 4.0).min(1.0) } else { keep };
    if r(0) >= chance {
        return None;
    }
    let life = ((b.life + b.life_variation * (2.0 * r(1) - 1.0)) * scales.life).max(0.05);
    if a >= life {
        return None;
    }
    let t = a / life;
    let phi = TAU * r(2);
    let coherence = if lat.jet {
        1.0 - smoothstep(0.0, 0.6, t)
    } else {
        0.0
    };
    let spread = 1.0 - 0.85 * coherence;
    let rho = e.radius * r(3).sqrt() * spread;
    let disc = s.basis * Vec3::new(phi.cos() * rho, 0.0, phi.sin() * rho);
    let mut p = s.position - s.velocity * (a * ctx.lag) + disc;
    // As the generator's discharge falls, so does the head driving the jet.
    // The last water clings closer to the casing.
    let pressure = if lat.jet {
        lat.discharge * (0.45 + 0.55 * rate.clamp(0.0, 1.0).sqrt())
    } else {
        1.0
    };
    let throw = s.basis
        * in_cone(b.direction, e.cone * spread, r(4), r(5))
        * ((b.speed + spread * b.speed_variation * (2.0 * r(6) - 1.0)).max(0.0)
            * scales.velocity
            * pressure);
    // Water moving with the hull takes only a little of the world's wind (as the
    // hull spray's, `LOCAL_WIND`): the falls drop down the side, not blow off.
    let wind_share = if e.local {
        super::hull_spray::LOCAL_WIND
    } else {
        1.0
    };
    let carry = ctx.drift + ctx.frame.wind * b.wind * wind_share;
    let (vy, fall, along) = integrate(b, &scales, a, life);
    p += throw * along + carry * a + Vec3::Y * fall;
    // Not drawn under the sea (`VisibleUnderWater` false).
    let wet = 1.0 - smoothstep(0.0, SEA_SOFT, surface(p.x, p.z) - p.y);
    if wet <= 1e-3 {
        return None;
    }
    let mut size = (b.size + b.size_variation * (2.0 * r(7) - 1.0)).max(0.0)
        * curve_at(&b.size_curve, t).max(0.0)
        * scales.size
        * SIZE_FIT;
    let alpha = ((b.opacity + b.opacity_variation * (2.0 * r(8) - 1.0))
        * curve_at(&b.opacity_curve, t)
        * scales.opacity)
        .clamp(0.0, 1.0);
    if size <= 0.0 || alpha <= 1e-3 {
        return None;
    }
    let m = lat.per_slot * weight;
    let grow = if ctx.dist < THIN_RANGE {
        1.0
    } else {
        (m / MERGE_FREE).sqrt().clamp(1.0, GROW_MAX)
    };
    let mut opacity = 1.0 - (1.0 - alpha.min(0.999)).powf(m / (grow * grow));
    size *= grow;
    let floor = PIXELS_MIN * ctx.px;
    if size < floor {
        opacity *= (size / floor).powi(2);
        size = floor;
    }
    let opacity = opacity * ctx.gate * wet * (keep / chance);
    if opacity <= 2e-3 {
        return None;
    }
    let mut q = Particle::new(p, size, lat.layer);
    q.albedo = WATER_WHITE * b.colour_at(t);
    q.opacity = opacity.min(1.0);
    // Upright: the textures are streams falling down their height (the data's spin
    // only turns them).
    q.rotation = b.spin_variation * (2.0 * r(10) - 1.0);
    q.forward = 0.3;
    q.extinction = 0.0;
    if b.flat {
        // A sheet on the sea (`Alignement` 2: the rings), as the data effects'.
        q.streak = Vec3::X * (0.5 * size);
        q.sheet = Vec3::Z * (0.5 * size);
        q.size = super::data_effect::FLAT_SOFT;
        q.pos.y = q.pos.y.max(surface(q.pos.x, q.pos.z)) + super::data_effect::FLAT_LIFT;
    } else {
        let flow = throw * curve_at(&b.speed_curve, t) + carry + Vec3::Y * vy;
        if lat.jet {
            shape_jet(&mut q, flow, s.velocity, a, coherence, floor);
        } else if size > floor {
            let sheet = smoothstep(0.25, 1.1, size);
            q.size = (size * (1.0 - 0.55 * sheet)).max(floor);
            q.streak = (flow * 0.075).clamp_length_max(0.48 * size);
            q.opacity *= 1.0 - 0.45 * sheet;
        }
    }
    Some(q)
}

/// A narrow neck, curving down and separating into strands. The top of the
/// texture points against the flow. Limit its length near the drain.
fn shape_jet(q: &mut Particle, flow: Vec3, hull: Vec3, age: f32, coherence: f32, floor: f32) {
    let width = q.size * (0.32 - 0.10 * coherence);
    q.streak = (-flow * age.min(0.105)).clamp_length_max(0.7 * q.size);
    q.size = width.max(floor);
    q.opacity *= width / q.size;
    q.velocity = Some(hull + flow);
}

/// Seconds into its run a particle born `a` seconds ago was born, for runs that started
/// `runs` seconds ago (newest first) and last `run` seconds each (an earlier one cut short
/// where the next began); `None`: born outside every run.
fn born_in(runs: [f32; 2], a: f32, run: f32) -> Option<f32> {
    let [newest, before] = runs;
    if a <= newest {
        let since = newest - a;
        return (since < run).then_some(since);
    }
    if a <= before {
        let since = before - a;
        return (since < run.min(before - newest)).then_some(since);
    }
    None
}

/// Horizontal part of `v` (tests).
#[cfg(test)]
fn flat(v: Vec3) -> glam::Vec2 {
    glam::Vec2::new(v.x, v.z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::data_effect::DataBitmap;
    use crate::effects::{HullEmitter, HullPart, HullSpray};

    fn data() -> HullSprays {
        let bitmap = DataBitmap {
            life: 0.75,
            rate: 40.0,
            rate_curve: vec![[0.0, 2.0], [1.0, 0.0]],
            size: 0.2,
            direction: Vec3::new(-1.0, 0.0, 0.0),
            speed: 1.0,
            weight: 1.25,
            opacity: 0.8,
            ..DataBitmap::default()
        };
        HullSprays {
            sprays: vec![HullSpray {
                emitters: vec![HullEmitter {
                    part: HullPart::Stern,
                    life: 3.5,
                    bitmaps: vec![bitmap],
                    local: true,
                    ..HullEmitter::default()
                }],
            }],
            layers: Vec::new(),
        }
    }

    fn node(runs: [f32; 2]) -> HullStream {
        HullStream {
            spray: HullSprayId(0),
            emitter: 0,
            position: Vec3::new(3.0, 2.0, -10.0),
            basis: Mat3::IDENTITY,
            velocity: Vec3::ZERO,
            speed: 0.0,
            height: 2.0,
            runs,
            attached: true,
            seed: 5,
            strength: 1.0,
        }
    }

    fn run(list: &[HullStream], time: f64) -> (StreamCount, Vec<Particle>) {
        let flat_sea = |_: f32, _: f32| 0.0;
        let frame = SprayFrame {
            time,
            density: 1.0,
            tint: Vec3::ONE,
            wind: Vec3::ZERO,
            camera: Vec3::new(10.0, 3.0, -10.0),
            per_px: 1e-3,
            sea: true,
            surface: &flat_sea,
        };
        let mut out = ParticleGroups::default();
        let c = streams(list, &data(), frame, &mut out, &mut Vec::new());
        (c, out.as_slice().iter().flatten().copied().collect())
    }

    #[test]
    fn a_stream_runs_once_after_its_start_and_falls_to_the_sea() {
        // Just started: water pouring out sideways and falling, never under the sea.
        let (c, p) = run(&[node([0.5, f32::INFINITY])], 100.0);
        assert_eq!(c.streams, 1);
        assert!(p.len() > 5, "{}", p.len());
        assert!(
            p.iter()
                .all(|q| q.pos.y <= 2.0 + 1e-3 && q.pos.y >= -SEA_SOFT)
        );
        assert!(p.iter().all(|q| flat(q.pos).x <= 3.0 + 0.5));
        // Long after its run: nothing; never started: nothing.
        assert!(run(&[node([10.0, f32::INFINITY])], 100.0).1.is_empty());
        assert!(run(&[node([f32::INFINITY; 2])], 100.0).1.is_empty());
        // Thinning over the run (the rate curve falls to nothing).
        let early = run(&[node([0.8, f32::INFINITY])], 100.0).1.len();
        let late = run(&[node([3.2, f32::INFINITY])], 100.0).1.len();
        assert!(late < early, "{late} {early}");
    }

    #[test]
    fn a_jet_keeps_its_pattern_as_neighbouring_drains_start() {
        let s = node([0.6, f32::INFINITY]);
        let mut other = s;
        other.position.z += 5.0;
        other.seed += 1;
        let drops = |list: &[HullStream]| {
            run(list, 100.0)
                .1
                .into_iter()
                .filter(|p| p.pos.z < -9.0)
                .map(|p| (p.pos, p.streak, p.opacity))
                .collect::<Vec<_>>()
        };
        let alone = drops(&[s]);
        assert!(alone.iter().any(|(_, axis, _)| axis.y > 0.0));
        assert_eq!(alone, drops(&[other, s]));
    }

    #[test]
    fn runs_hand_over() {
        assert_eq!(born_in([1.0, 5.0], 0.5, 3.5), Some(0.5));
        // Born in the earlier run before the newer started.
        assert_eq!(born_in([1.0, 5.0], 2.0, 3.5), Some(3.0));
        // The earlier run had ended.
        assert_eq!(born_in([1.0, 9.0], 2.0, 3.5), None);
        assert_eq!(born_in([f32::INFINITY; 2], 0.1, 3.5), None);
    }
}
