//! Propeller wash (`documentation/rendering/propeller-wash.md`, "Propeller wash"): the cavitation bubbles
//! at the blade tips, the spiral bubble trail streaming aft that slowly rises and fades, a
//! milky haze of finer bubbles, and where a shallow screw churns the sea, a boil of foam and
//! a little spray at the surface. Seen from above and from under water.
//!
//! Engine-neutral and stateless like [`crate::sinking`] and [`crate::combat`]: the caller
//! (the game) describes the screws this frame in plain values ([`crate::Renderer::set_screws`]);
//! every bubble is a closed-form function of its age and seeded random numbers, so a frame
//! renders the same after any history. A bubble emitted `a` seconds ago sits where the screw
//! was (`hub − velocity·a`, the water does not move with the ship), pushed aft by the wash,
//! swirled around the axis, risen by its buoyancy and clipped at the sea surface.
//!
//! The bubbles under water follow the particle library's propeller wash generator when the
//! game hands it over ([`PropWash`], `crate::Renderer::set_propeller_wash`): its bitmaps'
//! textures, rates, lives, sizes, opacities, colours and rise, at every depth, thinned by
//! the throttle. Without it, and for the surface's churn, boil and spray (no data), the
//! strengths below are our choices tuned by eye (*guess*) with the physical trend of
//! cavitation: it needs a fast blade tip and a low ambient pressure, so it is strongest at
//! the surface and when the screw works hard (accelerating, backing), and faint at depth
//! (Brennen, *Cavitation and Bubble Dynamics*, 1995: the cavitation number grows with the
//! pressure `p₀ + ρ g h`).

use std::f32::consts::TAU;

use glam::{Vec2, Vec3};

use crate::effects::particles::{Particle, emitted, horizontal, scaled};
use crate::effects::rand3;
use crate::effects::sprites::SpriteLayer;
use crate::refill;
use crate::sinking::{Patch, PatchKind};
use opensh_core::math::smoothstep;

#[cfg(test)]
mod tests;

/// Most screws drawn (nearest kept).
pub const MAX_SCREWS: usize = 16;

/// Revolutions per second below which a screw makes no wash.
const MIN_RPS: f32 = 0.15;
/// Bubbles per second per screw in the spiral trail and the milky haze (*guess*).
const TRAIL_RATE: f32 = 26.0;
const HAZE_RATE: f32 = 12.0;
/// Seconds the wash's speed relative to the water takes to die away (*guess*).
const WASH_TAU: f32 = 1.5;
/// Seconds the tip vortices take to stop swirling (*guess*).
const SWIRL_TAU: f32 = 1.0;
/// Rise speed of the small bubbles (m/s, *guess*; a 1 mm bubble rises at ≈ 0.1–0.2 m/s).
const RISE: f32 = 0.25;
/// Most bitmaps of the data's propeller wash drawn (sprites `EffectSprite::Wash(0 … 2)`).
pub const WASH_BITMAPS: usize = 3;
/// Most particles of one bitmap of one screw.
const WASH_MAX_PARTICLES: u32 = 400;
/// Sprites drawn per particle of the data's wash: born this many times as often at this
/// share of the opacity, so the cloud keeps its mean cover (*our choice*). One sprite each
/// left the data's cluster textures (a swirl, a ring of bubbles with a hole) legible as
/// single rings, brightest while young (the opacity curve's start); the original's cloud is
/// an even field of fine bubbles (`notes/observed/presentation/underwater.md`, "Propeller
/// wash"; 2 still showed faint swirls, 3 cost about 0.5 ms at 1080p with the cloud filling
/// a fifth of the view).
const WASH_SPLIT: f32 = 3.0;
/// The data bubbles' opacity against the data's (*our fit*: their sprites are metres wide in
/// the data's length unit and hundreds overlap; drawn as given the cloud was a white blob, the
/// observed one a soft pale veil the hull shows through).
const WASH_DATA_OPACITY: f32 = 0.12;
/// The data bubbles' rise against the data's velocity and weight read in the 10 m unit
/// (*our fit*: at 2 m/s and more the cloud stood up from the screws like a column at flank
/// where a fast boat's wash should stream aft; the observer, 2026-12-16).
const WASH_DATA_RISE: f32 = 0.35;
/// Share of the boat's speed at which the slipstream carries the data bubbles aft at full
/// throttle (*our fit*, as above: the cloud reaches half as far again behind the screws at
/// flank; none at rest).
const WASH_DATA_PUSH: f32 = 1.5;
/// Gravity (m/s²): a bitmap's `Weight` is read as a share of it (negative: buoyant).
const GRAVITY: f32 = 9.81;

/// The propeller wash generator of the data (the particle library's `#Propeller_wake`,
/// `notes/formats/controllers/dat-effects.md`, "Propeller wash"), handed over once with
/// `crate::Renderer::set_propeller_wash`. Every turning screw emits each bitmap at its hub.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PropWash {
    /// The bitmaps, at most [`WASH_BITMAPS`]; bitmap `i` draws with the sprite
    /// `EffectSprite::Wash(i)`.
    pub bitmaps: Vec<WashBitmap>,
    /// The fall of the density with the camera's distance (the packs' `GlobalScaleFar`);
    /// `None`: the same at every distance.
    pub fade: Option<WashFade>,
}

/// The density of the wash falling with the camera's distance to the screw: full within
/// `near` m, linearly to `far_share` of it at `far` m and beyond.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WashFade {
    pub near: f32,
    pub far: f32,
    pub far_share: f32,
}

/// One bitmap particle of the propeller wash (values with the generator's `GlobalScale`
/// applied).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WashBitmap {
    /// Particles a second at full throttle (`Creation.Rate × DensityScale`).
    pub rate: f32,
    /// Life (s) and its ± variation (`Life × LifeScale`).
    pub life: f32,
    pub life_variation: f32,
    /// Size (m) and its ± variation (`Size.Size`, `Size.Variation`, `× SizeScale`), and the
    /// factor over the life (`Size.OverLife` keys: share of the life, factor).
    pub size: f32,
    pub size_variation: f32,
    pub size_curve: Vec<Vec2>,
    /// Opacity and its ± variation (`Opacity`), and the factor over the life.
    pub opacity: f32,
    pub opacity_variation: f32,
    pub opacity_curve: Vec<Vec2>,
    /// Linear colour (the first `Color` key × `GlobalColorScale`).
    pub colour: Vec3,
    /// Start velocity (m/s; `Velocity.SpeedDirection × Velocity × VelocityScale`, +y up).
    pub velocity: Vec3,
    /// `Weight × WeightScale`: the share of gravity pulling it down (negative: it rises).
    pub weight: f32,
    /// ± spread of the start rotation (radians; `Spin.Variation`).
    pub spin_variation: f32,
}

impl PropWash {
    /// Keeps the usable bitmaps (finite, a positive rate, life and size), at most
    /// [`WASH_BITMAPS`].
    pub fn sanitized(mut self) -> Self {
        let ok = |b: &WashBitmap| {
            [
                b.rate,
                b.life,
                b.life_variation,
                b.size,
                b.size_variation,
                b.opacity,
                b.opacity_variation,
                b.weight,
                b.spin_variation,
            ]
            .iter()
            .all(|v| v.is_finite())
                && b.colour.is_finite()
                && b.velocity.is_finite()
                && b.size_curve
                    .iter()
                    .chain(&b.opacity_curve)
                    .all(|k| k.is_finite())
                && b.rate > 0.0
                && b.life > 0.0
                && b.size > 0.0
        };
        self.bitmaps.retain(ok);
        self.bitmaps.truncate(WASH_BITMAPS);
        self.fade = self.fade.filter(|f| {
            f.near.is_finite() && f.far.is_finite() && f.far_share.is_finite() && f.far > f.near
        });
        self
    }

    /// The density share at a camera distance `d` (m).
    fn fade_at(&self, d: f32) -> f32 {
        self.fade.map_or(1.0, |f| {
            let t = ((d - f.near) / (f.far - f.near)).clamp(0.0, 1.0);
            1.0 + (f.far_share.clamp(0.0, 1.0) - 1.0) * t
        })
    }
}

/// A curve of (share of the life, factor) keys at `t`: linear between keys, the end keys'
/// values outside them; 1 without keys.
pub(crate) fn curve_at(keys: &[Vec2], t: f32) -> f32 {
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return 1.0;
    };
    if t <= first.x {
        return first.y;
    }
    for w in keys.windows(2) {
        let (a, b) = (w[0], w[1]);
        if t <= b.x {
            let span = b.x - a.x;
            return if span > 1e-6 {
                a.y + (b.y - a.y) * (t - a.x) / span
            } else {
                b.y
            };
        }
    }
    last.y
}

/// One propeller (screw) of a ship or submarine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrewVisual {
    /// The hub (render frame, metres; waves included when the ship rides them).
    pub hub: Vec3,
    /// Unit axis towards the thrust: the way the screw pushes the ship (forward when going
    /// ahead). The wash leaves the opposite way, or this way when `rpm` is negative.
    pub axis: Vec3,
    /// Blade length (m).
    pub radius: f32,
    /// The hub's velocity (m/s): the ship's, so the trail stays where the water was left.
    pub velocity: Vec3,
    /// Revolutions per minute, negative when the screw backs (turns to push the ship aft).
    pub rpm: f32,
    /// How hard the screw works, 0 … 1: about 0.3 steady, towards 1 when accelerating, backing
    /// or crash-stopping (more cavitation).
    pub load: f32,
    /// Share of the plant's rated revolutions the screw turns at, 0 … 1 (the throttle's
    /// magnitude): the data's wash is this dense ([`PropWash`]).
    pub throttle: f32,
    /// Picks the random variation; keep it fixed for the screw.
    pub seed: u32,
}

/// All screws of a frame ([`crate::Renderer::set_screws`]).
#[derive(Debug, Clone, Copy)]
pub struct ScrewsFrame<'a> {
    /// Seconds on a fixed clock (the simulation's; the same as the effects' and ships').
    pub time: f64,
    /// The screws.
    pub screws: &'a [ScrewVisual],
}

/// The renderer's copy of a [`ScrewsFrame`].
#[derive(Debug, Clone, Default)]
pub(crate) struct ScrewsState {
    pub time: f64,
    pub screws: Vec<ScrewVisual>,
    /// The data's propeller wash (kept across frames; `None`: our procedural bubbles).
    pub wash: Option<PropWash>,
}

impl ScrewsState {
    /// Copies the frame, dropping screws with non-finite or meaningless values.
    #[cfg(test)]
    pub fn from_frame(f: &ScrewsFrame<'_>) -> Self {
        let mut s = Self::default();
        s.refill(Some(f));
        s
    }

    /// Replaces this copy with `frame` (`None`: no screws), dropping screws with
    /// non-finite or meaningless values; the buffer is reused.
    pub fn refill(&mut self, frame: Option<&ScrewsFrame<'_>>) {
        let (time, screws) = frame.map_or((0.0, &[][..]), |f| (f.time, f.screws));
        self.time = if time.is_finite() { time } else { 0.0 };
        refill::copy_filtered(&mut self.screws, screws, |s| {
            s.hub.is_finite()
                && s.axis.is_finite()
                && s.axis.length_squared() > 1e-6
                && s.velocity.is_finite()
                && s.rpm.is_finite()
                && s.load.is_finite()
                && s.throttle.is_finite()
                && s.radius.is_finite()
                && s.radius > 0.0
        });
    }

    pub fn is_empty(&self) -> bool {
        self.screws.is_empty()
    }
}

/// What the screws add to a frame.
#[derive(Debug, Clone, Default)]
pub(crate) struct Derived {
    /// One particle group per screw.
    pub groups: Vec<Vec<Particle>>,
    /// Boils of foam at the sea surface.
    pub patches: Vec<Patch>,
}

/// The wash of a screw: how much of it, how much reaches the surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Strength {
    /// Cavitation bubbles (0 … 1): blade tip speed × ambient pressure × load.
    pub cavitation: f32,
    /// Churning of the surface (0 … 1): a screw near the surface sucks air and boils.
    pub churn: f32,
}

/// Wash strengths of a screw `depth` m under the surface (negative: above it).
pub(crate) fn strength(s: &ScrewVisual, depth: f32) -> Strength {
    let rps = s.rpm.abs() / 60.0;
    let tip = TAU * s.radius * rps;
    let load = 0.35 + 0.65 * s.load.clamp(0.0, 1.0);
    // Cavitation starts at a tip speed of a few m/s and saturates near 12 m/s (*guess*,
    // the boats' screws turn slower than a fast ship's).
    let fast = smoothstep(3.0, 12.0, tip);
    // Pressure of the water over the blades: strong when the top blade is near the surface
    // (e-folds over 8 radii), a faint remainder deeper down.
    let over = (depth - s.radius).max(0.0);
    let pressure = 0.12 + 0.88 * (-over / (8.0 * s.radius)).exp();
    // The surface is churned while the disc reaches within a radius or so of it.
    let churn = smoothstep(2.0, 7.0, tip) * (-over / (1.5 * s.radius)).exp() * (0.4 + 0.6 * load);
    Strength {
        cavitation: if rps < MIN_RPS || depth < -s.radius {
            0.0
        } else {
            fast * pressure * load
        },
        churn: if rps < MIN_RPS || depth < -s.radius {
            0.0
        } else {
            churn.clamp(0.0, 1.0)
        },
    }
}

/// Derives the frame's wash from the screws; `surface(x, z)` is the sea's height.
pub(crate) fn derive(
    state: &ScrewsState,
    density: f32,
    camera: Vec3,
    surface: &dyn Fn(f32, f32) -> f32,
) -> Derived {
    let mut d = Derived::default();
    let mut nearest: Vec<&ScrewVisual> = state.screws.iter().collect();
    nearest.sort_by(|a, b| {
        a.hub
            .distance_squared(camera)
            .total_cmp(&b.hub.distance_squared(camera))
    });
    nearest.truncate(MAX_SCREWS);
    for s in nearest {
        let level = surface(s.hub.x, s.hub.z);
        let depth = level - s.hub.y;
        let k = strength(s, depth);
        let data_wash = state.wash.is_some() && turning(s) && depth > 0.0;
        if k.cavitation < 0.01 && k.churn < 0.01 && !data_wash {
            continue;
        }
        let mut group = Vec::new();
        match &state.wash {
            Some(wash) => {
                let fade = wash.fade_at(s.hub.distance(camera));
                data_bubbles(s, wash, state.time, density * fade, level, &mut group);
            }
            None => bubbles(s, &k, state.time, density, level, &mut group),
        }
        if k.churn > 0.03 {
            spray(s, &k, state.time, density, level, &mut group);
            d.patches.push(boil(s, &k));
        }
        if !group.is_empty() {
            d.groups.push(group);
        }
    }
    d
}

/// The screw turns fast enough to make a wash.
fn turning(s: &ScrewVisual) -> bool {
    s.rpm.abs() / 60.0 >= MIN_RPS
}

/// How far (m) and how fast the wash pushes a bubble `a` s old from the disc, and how far
/// it has swirled round the axis (radians): the jet's speed relative to the water relaxing
/// over [`WASH_TAU`], the tip vortices' swirl over [`SWIRL_TAU`] (*guess*).
fn wash_motion(s: &ScrewVisual, a: f32) -> (f32, f32) {
    let rps = s.rpm.abs() / 60.0;
    let tip = TAU * s.radius * rps;
    let u0 = (1.0 + 0.3 * tip).min(7.0) * (0.5 + 0.5 * s.load.clamp(0.0, 1.0));
    let sense = if s.rpm < 0.0 { -1.0 } else { 1.0 };
    let swirl = sense * TAU * 0.35 * rps;
    (
        u0 * WASH_TAU * (1.0 - (-a / WASH_TAU).exp()),
        swirl * SWIRL_TAU * (1.0 - (-a / SWIRL_TAU).exp()),
    )
}

/// The data's propeller wash ([`PropWash`]) of one screw: each bitmap's particles born on
/// the disc at its rate × the throttle (each kept by its own random number, so the lattice
/// of births stays put while the throttle changes), left in the water where they were born
/// (the data's `InertiaCoef` 0), swirled by the wash but not pushed aft (ours), rising by the
/// bitmap's velocity and buoyancy, sized, faded and tinted over their life as the data
/// says, gone at the surface.
fn data_bubbles(
    s: &ScrewVisual,
    wash: &PropWash,
    time: f64,
    density: f32,
    level: f32,
    out: &mut Vec<Particle>,
) {
    let keep = s.throttle.clamp(0.0, 1.0) * density.clamp(0.0, 1.0);
    if keep <= 0.0 || !turning(s) {
        return;
    }
    let w = wash_dir(s);
    let (e1, e2) = w.any_orthonormal_pair();
    for (i, b) in wash.bitmaps.iter().enumerate().take(WASH_BITMAPS) {
        let seed = s.seed ^ (0x7761_7300 + i as u32);
        let interval = 1.0 / (b.rate * WASH_SPLIT);
        let longest = b.life + b.life_variation.abs();
        let count = ((longest / interval).ceil() as u32).min(WASH_MAX_PARTICLES);
        let accel = -b.weight * GRAVITY;
        for (n, a) in emitted(time, interval, longest, count) {
            let r = |j| rand3(seed, n, j);
            if r(0) >= keep {
                continue;
            }
            let life = b.life + b.life_variation * (2.0 * r(1) - 1.0);
            if life <= 0.0 || a > life {
                continue;
            }
            let t = a / life;
            // Only the swirl of the procedural wash: no push aft, the data's bitmaps move by
            // their velocity and weight alone (pushed by the jet they streamed out into a
            // long, sparse cone of single sprites, the original's cloud stays close behind
            // the screw).
            let (_, phi) = wash_motion(s, a);
            let theta = TAU * r(2) + phi;
            // Born anywhere on the disc; the jet widens as it slows (ours).
            let rho = s.radius * (r(3).sqrt() + 0.3 * a.sqrt());
            let rise = (b.velocity * a + Vec3::Y * 0.5 * accel * a * a) * WASH_DATA_RISE;
            // The slipstream carries the cloud aft with the boat's speed and the throttle
            // (none at rest), relaxing over [`WASH_TAU`].
            let aft =
                WASH_DATA_PUSH * s.velocity.length() * WASH_TAU * (1.0 - (-a / WASH_TAU).exp());
            let pos = s.hub - s.velocity * a
                + w * aft
                + (e1 * theta.cos() + e2 * theta.sin()) * rho
                + rise;
            if pos.y > level - 0.15 {
                continue;
            }
            let size =
                (b.size + b.size_variation * (2.0 * r(4) - 1.0)) * curve_at(&b.size_curve, t);
            let opacity = (b.opacity + b.opacity_variation * (2.0 * r(5) - 1.0))
                * curve_at(&b.opacity_curve, t)
                * WASH_DATA_OPACITY
                / WASH_SPLIT;
            if size <= 0.0 || opacity <= 0.0 {
                continue;
            }
            // The data's size is the sprite's width (in metres from the data's unit).
            let mut p = Particle::new(pos, size, SpriteLayer::wash(i));
            p.albedo = b.colour;
            p.opacity = opacity.min(1.0);
            p.forward = 0.5;
            p.extinction = 0.05;
            p.rotation = b.spin_variation * (2.0 * r(6) - 1.0);
            out.push(p);
        }
    }
}

/// Unit direction the wash leaves in (opposite the thrust, or along it when backing).
fn wash_dir(s: &ScrewVisual) -> Vec3 {
    let axis = s.axis.normalize();
    if s.rpm < 0.0 { axis } else { -axis }
}

/// Cavitation bubbles: the spiral of tip vortices rising aft and the milky haze.
fn bubbles(
    s: &ScrewVisual,
    k: &Strength,
    time: f64,
    density: f32,
    level: f32,
    out: &mut Vec<Particle>,
) {
    let (w, rps) = (wash_dir(s), s.rpm.abs() / 60.0);
    let (e1, e2) = w.any_orthonormal_pair();
    let tip = TAU * s.radius * rps;
    let u0 = (1.0 + 0.3 * tip).min(7.0) * (0.5 + 0.5 * s.load.clamp(0.0, 1.0));
    let sense = if s.rpm < 0.0 { -1.0 } else { 1.0 };
    let swirl = sense * TAU * 0.35 * rps;
    let c = k.cavitation;
    // Where a bubble of age `a` is: the screw's old place, pushed by the wash, swirled.
    let place = |a: f32, theta: f32, rho: f32, rise: f32| {
        let push = u0 * WASH_TAU * (1.0 - (-a / WASH_TAU).exp());
        let phi = theta + swirl * SWIRL_TAU * (1.0 - (-a / SWIRL_TAU).exp());
        s.hub - s.velocity * a + w * push + (e1 * phi.cos() + e2 * phi.sin()) * rho + Vec3::Y * rise
    };
    // The spiral trail: bubbles shed from three tips, rising slowly, gone near the surface.
    let life = 3.5 + 3.0 * c;
    let interval = 1.0 / (TRAIL_RATE * density.max(0.05));
    let count = scaled((life / interval).ceil() as u32, 1.0).min(300);
    for (n, a) in emitted(time, interval, life, count) {
        let r = |j| rand3(s.seed, n, j);
        let strand = (n % 3) as f32 * TAU / 3.0 + 0.05 * (n / 3) as f32;
        let rho = s.radius * (0.85 + 0.3 * a.sqrt()).min(2.2) + 0.12 * s.radius * (r(0) - 0.5);
        let rise = RISE * a * (0.6 + 0.8 * r(1));
        let mut pos = place(a, strand, rho, rise);
        pos += Vec3::new(r(2) - 0.5, r(3) - 0.5, r(4) - 0.5) * 0.1 * s.radius * a.sqrt();
        if pos.y > level - 0.15 {
            continue;
        }
        // Young bubbles at the tips are the densest and biggest (the cloud), then they thin.
        let young = (-a / 0.25).exp();
        let size = (0.45 + 0.65 * r(5)) * s.radius.sqrt() * (1.0 + 1.2 * young) + 0.05 * a;
        let mut p = Particle::new(pos, size, SpriteLayer::Bubble);
        p.albedo = Vec3::splat(0.92);
        p.opacity = c
            * (0.55 + 0.45 * young)
            * smoothstep(0.0, 0.15, a)
            * (1.0 - smoothstep(0.55 * life, life, a));
        p.forward = 0.5;
        p.extinction = 0.05;
        p.rotation = TAU * r(6);
        out.push(p);
    }
    // The haze: finer bubbles making the wash milky behind the disc.
    let life = 2.2 + 1.2 * c;
    let interval = 1.0 / (HAZE_RATE * density.max(0.05));
    let count = scaled((life / interval).ceil() as u32, 1.0).min(120);
    for (n, a) in emitted(time, interval, life, count) {
        let r = |j| rand3(s.seed ^ 0x0068_617a, n, j);
        let rho = s.radius * 0.45 * r(0).sqrt();
        let pos = place(a, TAU * r(1), rho, 0.5 * RISE * a);
        if pos.y > level - 0.15 {
            continue;
        }
        let mut p = Particle::new(pos, s.radius * (0.9 + 1.1 * a), SpriteLayer::Puff);
        p.albedo = Vec3::new(0.85, 0.95, 0.95);
        p.opacity =
            0.34 * c * c * smoothstep(0.0, 0.2, a) * (1.0 - smoothstep(0.3 * life, life, a));
        p.forward = 0.4;
        p.extinction = 0.05;
        p.rotation = TAU * r(2);
        out.push(p);
    }
}

/// Spray and foam thrown up where the screw churns the surface.
fn spray(
    s: &ScrewVisual,
    k: &Strength,
    time: f64,
    density: f32,
    level: f32,
    out: &mut Vec<Particle>,
) {
    let w = horizontal(wash_dir(s)).try_normalize().unwrap_or(Vec3::Z);
    let life = 2.5;
    let interval = 1.0 / (14.0 * density.max(0.05));
    let count = scaled((life / interval).ceil() as u32, 1.0).min(80);
    for (n, a) in emitted(time, interval, life, count) {
        let r = |j| rand3(s.seed ^ 0x0073_7072, n, j);
        let along = 1.2 * s.radius * r(0) + 0.8 * a;
        let side = 1.1 * s.radius * (r(1) - 0.5);
        let across = Vec3::new(-w.z, 0.0, w.x);
        let base = Vec3::new(s.hub.x, level, s.hub.z) - horizontal(s.velocity) * a;
        let pos = base + w * along + across * side;
        let rise = 0.9 * s.radius * k.churn * (1.0 - (-a / 0.5).exp()) * (0.5 + r(2));
        let mut p = Particle::new(
            pos + Vec3::Y * (0.1 + rise),
            0.5 * s.radius + 0.7 * s.radius * a,
            SpriteLayer::Spray,
        );
        p.albedo = Vec3::splat(0.95);
        p.opacity =
            0.55 * k.churn * smoothstep(0.0, 0.2, a) * (1.0 - smoothstep(0.4 * life, life, a));
        p.forward = 0.6;
        p.extinction = 0.1;
        p.rotation = TAU * r(3);
        out.push(p);
    }
}

/// The foam boil on the sea above a churning screw, stretched along the way the ship goes
/// (the hull's own wake foam takes over behind it).
fn boil(s: &ScrewVisual, k: &Strength) -> Patch {
    let vh = Vec2::new(s.velocity.x, s.velocity.z);
    let speed = vh.length();
    let w = horizontal(wash_dir(s));
    let dir = if speed > 1.5 {
        -vh / speed
    } else {
        Vec2::new(w.x, w.z).try_normalize().unwrap_or(Vec2::Y)
    };
    let half_length = 2.2 * s.radius + 0.5 * speed;
    Patch {
        kind: PatchKind::ScrewWash,
        centre: Vec2::new(s.hub.x, s.hub.z) + dir * 0.7 * half_length,
        axis: dir,
        half_length,
        half_width: 1.5 * s.radius,
        strength: 0.9 * k.churn,
        seed: s.seed,
    }
}
