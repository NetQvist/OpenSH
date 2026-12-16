//! Effect particles on the CPU (`documentation/rendering/effects/particles.md`, "Effects", "Particles"):
//! explosions, water columns, splashes, funnel smoke and fires as camera-facing
//! billboards.
//!
//! **Stateless**: a particle's state is a closed-form function of its age and of seeded
//! random numbers (`rand3(seed, particle, attribute)`), never integrated frame by frame.
//! Continuous emitters number their puffs by emission slot `k = ⌊time / interval⌋ − i`, so
//! a puff keeps its random values for its whole life while time advances. Same inputs,
//! same particles, on any machine and after any history.
//!
//! Motion models (our choices, tuned by eye): spray is ballistic with a slower fall (air
//! drag on drops); smoke rises with an exponentially decaying buoyant speed and its
//! horizontal velocity relaxes from the source's velocity to the wind
//! (`x(a) = x_e + w·a + (v − w)·τ·(1 − e^(−a/τ))`), with a √age random spread
//! (turbulent diffusion). Lighting inputs: each group (one effect or emitter) shades
//! itself towards the sun and the sky by summing the coverage of the puffs in between (a
//! cheap self-shadow, in the spirit of "Opacity shadow maps", Kim and Neumann 2001); the
//! sky's aerial perspective is evaluated per group (at its centre) with the CPU
//! atmosphere model.

use std::f32::consts::TAU;

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use super::sprites::SpriteLayer;
use super::{
    EffectsState, FunnelSmokeLook, PointEffect, PointEffectKind, SmokeEmitter, SmokeKind,
    SplashLook, rand3,
};
use crate::scene::{Background, Lighting};
use crate::sinking::ShipParticles;

/// Most particles drawn in one frame (the farthest are dropped beyond it).
pub(crate) const MAX_PARTICLES: usize = 16_384;
pub(crate) const G: f32 = 9.81;
/// Occluders per group for the self-shadow sum.
const MAX_OCCLUDERS: usize = 64;

/// One billboard in the effects pass's instance buffer (`shaders/effects.wgsl`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(crate) struct ParticleRaw {
    /// xyz: centre (render frame); w: diameter (m).
    pub center_size: [f32; 4],
    /// rgb: albedo (linear); a: opacity.
    pub albedo_opacity: [f32; 4],
    /// rgb: emitted radiance; a: rotation (radians).
    pub emissive_rotation: [f32; 4],
    /// rgb: transmittance of the air to the camera; a: sprite layer.
    pub through_layer: [f32; 4],
    /// rgb: in-scattered light of the air in front; a: soft-depth distance (m).
    pub inscatter_soft: [f32; 4],
    /// x: sun transmittance through the group, y: sky visibility, z: forward scattering
    /// (0 … 1), w: occlusion (1 = "over", 0 = additive).
    pub light: [f32; 4],
    /// xyz: half-length vector of a stretched billboard (tracers, falling bombs, propeller
    /// wedges, hull wash: the quad runs along it and `size` is its width); zero = a round
    /// billboard. w: edge-on fade (0 … 1; the share of opacity lost as the line of sight
    /// turns along the axis).
    pub streak: [f32; 4],
    /// xyz: half-height vector of a sheet fixed in the world (spanned with `streak`; the
    /// hull wash); zero = the quad faces the camera.
    pub sheet: [f32; 4],
}

impl ParticleRaw {
    pub const ATTRIBUTES: [wgpu::VertexAttribute; 8] = wgpu::vertex_attr_array![
        0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4,
        5 => Float32x4, 6 => Float32x4, 7 => Float32x4
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

/// A particle before lighting and packing.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Particle {
    pub pos: Vec3,
    pub size: f32,
    pub albedo: Vec3,
    pub opacity: f32,
    pub emissive: Vec3,
    pub rotation: f32,
    pub layer: SpriteLayer,
    /// Strength of forward (silver-lining) scattering: spray and thin mist.
    pub forward: f32,
    pub occlusion: f32,
    /// How strongly it shadows the rest of its group (optical depth per unit coverage):
    /// white spray scatters most light on (weak), black smoke absorbs (strong).
    pub extinction: f32,
    /// Half-length vector of a stretched billboard (zero: round).
    pub streak: Vec3,
    /// How much a stretched billboard fades when seen along its axis (0: not at all, 1:
    /// gone end-on; flat sheets of white water, not tracers).
    pub edge_fade: f32,
    /// Half-height vector of a sheet fixed in the world, spanned with `streak` (zero: the
    /// quad faces the camera). Nothing of it turns with the view: white water on the sea.
    pub sheet: Vec3,
}

impl Particle {
    pub fn new(pos: Vec3, size: f32, layer: SpriteLayer) -> Self {
        Self {
            pos,
            size,
            albedo: Vec3::splat(0.5),
            opacity: 1.0,
            emissive: Vec3::ZERO,
            rotation: 0.0,
            layer,
            forward: 0.0,
            occlusion: 1.0,
            extinction: 0.6,
            streak: Vec3::ZERO,
            edge_fade: 0.0,
            sheet: Vec3::ZERO,
        }
    }
}

pub(crate) fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Colour of glowing gas from hot (1) to cooling (0): white-yellow, orange, dark red
/// (a hand-made ramp along the black-body colours).
pub(crate) fn fire_color(heat: f32) -> Vec3 {
    let h = heat.clamp(0.0, 1.0);
    let red = Vec3::new(1.0, 0.22, 0.03);
    let orange = Vec3::new(1.0, 0.52, 0.15);
    let white = Vec3::new(1.0, 0.86, 0.62);
    if h < 0.5 {
        red.lerp(orange, h * 2.0)
    } else {
        orange.lerp(white, h * 2.0 - 1.0)
    }
}

/// Uniform random direction on the unit sphere.
pub(crate) fn random_dir(seed: u32, j: u32, k: u32) -> Vec3 {
    let z = 2.0 * rand3(seed, j, k) - 1.0;
    let phi = TAU * rand3(seed, j, k + 1);
    let s = (1.0 - z * z).max(0.0).sqrt();
    Vec3::new(s * phi.cos(), z, s * phi.sin())
}

pub(crate) fn horizontal(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

pub(crate) fn scaled(n: u32, density: f32) -> u32 {
    ((n as f32 * density).ceil() as u32).max(1)
}

/// Brightness of a torpedo column's flash (its life from the data, [`SplashLook`]): *our
/// fit* to the observed hit, a white burst in the binocular view at 560 m.
const WATER_FLASH: f32 = 30.0;
/// A torpedo's white curtain ([`curtain`]): the time constant of its rise (s), how long it
/// stands at full height before it falls (s) and when it has fallen into mist (s). *Our
/// fit* to the hits observed in the original stock game (`notes/observed/combat/sinking.md`,
/// "White curtain"): low at the hit, a tall fan above the masts 2 s later, a white wall
/// hiding the hull, gone (a low grey haze left) 3–4 s after the hit.
pub(crate) const CURTAIN_RISE: f32 = 0.4;
pub(crate) const CURTAIN_HOLD: f32 = 1.7;
pub(crate) const CURTAIN_GONE: f32 = 3.2;
/// "Albedo" of a curtain, above 1: a wall of white water is lit from all round (light
/// scattered on through the sheet, the sea's glare below) where a puff takes the light of
/// one sphere facing the camera. *Our fit*: the observed wall read pure white in daylight,
/// 233 in sRGB under a clear noon sky, about the data's spray colour (226, 233, 233,
/// `$torp_great_explosion`); lit as spray (0.87) it drew grey, 150–160.
const CURTAIN_WHITE: Vec3 = Vec3::new(1.55, 1.6, 1.6);
/// Share of a curtain's puffs in its solid white body low down (the rest are streaks of
/// falling water over its whole height).
const CURTAIN_CORE: f32 = 0.5;
/// Half width of a curtain's top over its height (the fan flaring out as it rises; *our
/// fit*: three columns of a hit span about 60 m at the top, observed).
const CURTAIN_FLARE: f32 = 0.22;

/// A torpedo's white curtain (strength ≥ 1): a wall of white water standing from the sea
/// to its top as one sheet, not drops flying up one by one. Each puff has its place in the
/// wall (a height share `u` and a side offset that grows with the height: a fan) and
/// rises to it as `1 − e^(−t/CURTAIN_RISE)`; the wall stands until [`CURTAIN_HOLD`], then
/// sags and thins out by [`CURTAIN_GONE`], leaving the mist of [`water_column`].
fn curtain(e: &PointEffect, height: f32, count: u32, wind: Vec3, out: &mut Vec<Particle>) {
    let c = e.strength.cbrt();
    let (seed, age) = (e.seed, e.age);
    let big = e.strength.max(1.0).sqrt();
    for j in 0..count {
        let r = |k| rand3(seed, j, k);
        let t = age - 0.12 * r(1);
        if t <= 0.0 {
            continue;
        }
        // A solid white body low down (soft puffs) and streaks of falling water over the
        // whole height (observed: a white base, vertical streaks above it).
        let core = r(9) < CURTAIN_CORE;
        let u = if core {
            0.55 * r(0).powf(1.2)
        } else {
            r(0).powf(0.7)
        };
        // Lower parts reach their place sooner; the top keeps climbing a little longer.
        let rise = 1.0 - (-t / (CURTAIN_RISE * (0.5 + 0.7 * u))).exp();
        let hold = CURTAIN_HOLD + 0.4 * r(6);
        let fall = (t - hold).max(0.0);
        let y = height * u * (0.85 + 0.15 * r(8)) * rise - 0.5 * 0.45 * G * fall * fall;
        let ang = TAU * r(2);
        let dir = Vec3::new(ang.cos(), 0.0, ang.sin());
        let dist = c * (2.0 + 2.5 * r(4)) + CURTAIN_FLARE * height * u.powf(1.5) * rise;
        let mut size = c * big * (2.0 + 2.5 * r(5)) * (0.45 + 0.55 * rise) + 1.2 * t;
        if y < -0.3 * size {
            continue;
        }
        let drift = wind * (t - 1.0).max(0.0) * 0.5;
        let layer = if core {
            SpriteLayer::Puff
        } else {
            SpriteLayer::Droplets
        };
        let mut streak = Vec3::ZERO;
        if !core {
            // Long and narrow along the fall line.
            streak = Vec3::Y * (0.9 * size);
            size *= 0.6;
        }
        let mut p = Particle::new(
            e.position + dir * dist + Vec3::Y * y.max(0.2 * size) + drift,
            size,
            layer,
        );
        p.streak = streak;
        p.opacity =
            smoothstep(0.0, 0.08, t) * (1.0 - smoothstep(hold, CURTAIN_GONE + 0.3 * r(3), t));
        p.albedo = CURTAIN_WHITE;
        // Sunlit white water scattering on: it hardly shadows itself.
        p.extinction = 0.0;
        p.forward = 0.3;
        p.rotation = TAU * r(7);
        out.push(p);
    }
}

/// Spray, mist and base surge of a water column (`tall` m for strength 1).
pub(crate) fn water_column(
    e: &PointEffect,
    tall: f32,
    counts: [u32; 3],
    wind: Vec3,
    look: &SplashLook,
    out: &mut Vec<Particle>,
) {
    let c = e.strength.cbrt();
    let height = tall * c;
    let base = e.position;
    let seed = e.seed;
    let age = e.age;
    let apex_time = (2.0 * height / G).sqrt();
    // A torpedo's (strength 1 and more): a short white flash at the foot of the column,
    // the data's additive splash of a torpedo explosion (`$Splash_water`: white, 0.8 s).
    if e.strength >= 1.0 && age < look.flash_life {
        let f = age / look.flash_life;
        let mut p = Particle::new(
            base + Vec3::Y * (0.15 * height),
            0.35 * height,
            SpriteLayer::Puff,
        );
        p.albedo = Vec3::ZERO;
        p.emissive = Vec3::new(1.0, 0.97, 0.92) * WATER_FLASH * (1.0 - f) * (1.0 - f);
        p.occlusion = 0.0;
        out.push(p);
    }
    // A torpedo's: a white curtain standing as one sheet; its mist comes as it falls.
    let torpedo = e.strength >= 1.0;
    let mist_start = if torpedo {
        curtain(e, height, counts[0], wind, out);
        CURTAIN_HOLD
    } else {
        0.4 * apex_time
    };
    // Column spray, thrown up and falling back slower (drag on the drops).
    for j in 0..if torpedo { 0 } else { counts[0] } {
        let r = |k| rand3(seed, j, k);
        let h = height * (0.3 + 0.7 * r(0).powf(0.7));
        let v = (2.0 * G * h).sqrt();
        let t = age - 0.3 * r(1);
        if t <= 0.0 {
            continue;
        }
        let t_apex = v / G;
        let y = if t < t_apex {
            v * t - 0.5 * G * t * t
        } else {
            h - 0.5 * 0.6 * G * (t - t_apex).powi(2)
        };
        let ang = TAU * r(2);
        let dir = Vec3::new(ang.cos(), 0.0, ang.sin());
        let spread = (0.04 + 0.14 * r(3)) * v;
        let dist = 3.0 * c * r(4) + spread * 2.0 * (1.0 - (-t / 2.0).exp());
        // A torpedo's sheet: bigger drops of spray, overlapping into one white wall.
        let big = e.strength.max(1.0).sqrt();
        let size = c * big * (2.0 + 2.5 * r(5)) * (0.5 + 0.5 * (t / 0.5).min(1.0)) + 0.9 * t;
        if y < -0.3 * size {
            continue;
        }
        let drift = wind * (t - 1.0).max(0.0) * 0.5;
        let end = t_apex + 2.5 + 2.0 * r(6);
        let mut p = Particle::new(
            base + dir * dist + Vec3::Y * y + drift,
            size,
            SpriteLayer::Spray,
        );
        // The data's torpedo spray: opaque (opacity 1) and white (226, 233, 233).
        p.opacity = smoothstep(0.0, 0.08, t) * (1.0 - smoothstep(t_apex, end, t));
        p.albedo = look.spray_albedo;
        // White water scatters more than it shadows: a dense column stays white.
        p.extinction = 0.05;
        p.forward = 0.6;
        p.rotation = TAU * r(7);
        out.push(p);
    }
    // Mist from the collapsing column, drifting with the wind.
    for j in 0..counts[1] {
        let r = |k| rand3(seed ^ 0x6d69_7374, j, k);
        let t = age - mist_start * (1.0 + 2.5 * r(0));
        if t <= 0.0 {
            continue;
        }
        let ang = TAU * r(1);
        let pos = base
            + Vec3::new(ang.cos(), 0.0, ang.sin()) * (4.0 * c * r(2))
            + Vec3::Y * (height * (0.15 + 0.7 * r(3)) - 0.3 * t).max(0.0)
            + wind * t * 0.8;
        let mut p = Particle::new(
            pos,
            c * (7.0 + 5.0 * r(4)) * (1.0 + 0.12 * t),
            SpriteLayer::Puff,
        );
        p.opacity = 0.35 * smoothstep(0.0, 1.5, t) * (-t / 7.0).exp();
        p.albedo = Vec3::splat(0.85);
        p.extinction = 0.12;
        p.forward = 0.5;
        p.rotation = TAU * r(5) + 0.02 * t;
        out.push(p);
    }
    // Base surge: a ring of spray rolling out over the water.
    for j in 0..counts[2] {
        let r = |k| rand3(seed ^ 0x6261_7365, j, k);
        let t = age - 0.2;
        if t <= 0.0 {
            continue;
        }
        let ang = TAU * (j as f32 + 0.3 * r(0)) / counts[2] as f32;
        let speed = c * (5.0 + 4.0 * r(1));
        let dist = speed * 3.0 * (1.0 - (-t / 3.0).exp());
        let pos = base + Vec3::new(ang.cos(), 0.0, ang.sin()) * dist + Vec3::Y * c + wind * t * 0.5;
        let mut p = Particle::new(
            pos,
            c * (4.0 + 3.0 * r(2)) * (1.0 + 0.25 * t),
            SpriteLayer::Puff,
        );
        p.opacity = 0.6 * smoothstep(0.0, 0.3, t) * (-t / 4.0).exp();
        p.albedo = Vec3::splat(0.85);
        p.extinction = 0.12;
        p.forward = 0.4;
        p.rotation = TAU * r(3);
        out.push(p);
    }
}

/// Radius of an explosion's fireball at strength 1 (m), the time constant of its cooling
/// from orange (s) and its glow (radiance at full heat). *Our fit* to the ship broken by a
/// torpedo observed in the original stock game (`notes/observed/combat/sinking.md`,
/// "Orange balls"): orange balls of fire a few metres to a deck house across at the
/// break and along the hull, with yellow cores, among grey smoke, for seconds; was 9 m
/// with a white-hot ball cooling within a second (a white-yellow ball filling the optic).
pub(crate) const FIREBALL_RADIUS: f32 = 6.0;
pub(crate) const FIREBALL_COOLING: f32 = 1.8;
const FIREBALL_GLOW: f32 = 12.0;

/// Heat (1 white-hot … 0 cold) of a fireball's puff `t` s old: a white core cooling within
/// a fraction of a second, then an orange glow cooling over [`FIREBALL_COOLING`] (`slow`
/// scales it per puff).
pub(crate) fn fireball_heat(t: f32, slow: f32) -> f32 {
    0.5 * (-t / (FIREBALL_COOLING * slow)).exp() + 0.5 * (-t / 0.15).exp()
}

/// Flash, fireball and the black smoke cloud of an explosion.
pub(crate) fn explosion(e: &PointEffect, density: f32, wind: Vec3, out: &mut Vec<Particle>) {
    let c = e.strength.cbrt();
    let base = e.position;
    let (seed, age) = (e.seed, e.age);
    let r0 = FIREBALL_RADIUS * c;
    // Flash: a short, very bright additive glow (bloom and exposure react to it).
    if age < 0.25 {
        let mut p = Particle::new(base, 3.0 * r0, SpriteLayer::Puff);
        p.albedo = Vec3::ZERO;
        p.emissive = Vec3::new(1.0, 0.85, 0.6) * 400.0 * (-age / 0.05).exp();
        p.occlusion = 0.0;
        out.push(p);
    }
    // Fireball: puffs expanding fast, a white core turning orange, cooling to dark red.
    for j in 0..scaled(24, density) {
        let r = |k| rand3(seed, j, k);
        let t = age;
        if t > 6.0 {
            break;
        }
        let mut dir = random_dir(seed, j, 0);
        dir.y = dir.y.abs() * 0.8 + 0.2;
        let radius = r0 * (1.0 - (-t / 0.12).exp()) * (0.3 + 0.7 * r(2));
        let pos = base + dir.normalize() * radius + Vec3::Y * (2.0 * c * t);
        let size = r0 * (0.7 + 0.4 * r(3)) * (0.6 + 0.4 * (t / 0.2).min(1.0)) + 1.0 * t;
        let heat = fireball_heat(t, 0.7 + 0.6 * r(4));
        let mut p = Particle::new(pos, size, SpriteLayer::Puff);
        p.albedo = Vec3::splat(0.04);
        p.emissive = fire_color(heat) * FIREBALL_GLOW * heat.powf(1.5);
        p.opacity = 1.0 - smoothstep(1.5, 4.0 + 1.5 * r(5), t);
        p.occlusion = 1.0 - 0.7 * heat;
        p.rotation = TAU * r(6) + t * (r(7) - 0.5);
        out.push(p);
    }
    // Black smoke rising out of the fireball and drifting off with the wind: many smaller
    // overlapping puffs swinging about as they rise (36 big round ones read as balloons).
    for j in 0..scaled(96, density) {
        let r = |k| rand3(seed ^ 0x736d_6b65, j, k);
        let t = age - (0.15 + 1.2 * r(0));
        if t <= 0.0 {
            continue;
        }
        let rise_speed = c * (5.0 + 3.0 * r(1));
        let rise = rise_speed * 8.0 * (1.0 - (-t / 8.0).exp());
        let start = random_dir(seed ^ 0x736d_6b65, j, 2) * (0.8 * r0 * r(4));
        let size = c * (4.0 + 3.0 * r(5)) * (1.0 + 0.15 * t);
        let swing = Vec3::new(
            (0.7 * t + TAU * r(8)).sin(),
            0.4 * (0.5 * t + TAU * r(9)).cos(),
            (0.6 * t + TAU * r(10)).sin(),
        ) * (0.3 * size * (t / 10.0).min(1.0).sqrt());
        let pos = base + start + Vec3::Y * rise + wind * t * 0.9 + swing;
        let mut p = Particle::new(pos, size, SpriteLayer::Puff);
        p.albedo = Vec3::splat(0.05) * (0.7 + 0.6 * r(11));
        p.extinction = 1.0;
        p.opacity = 0.55
            * smoothstep(0.0, 0.5, t)
            * (-t / 14.0).exp()
            * (1.0 - smoothstep(30.0, 40.0, age));
        p.emissive = fire_color(0.5) * 1.5 * (-t / 0.5).exp();
        p.rotation = TAU * r(6) + 0.1 * (r(7) - 0.5) * t;
        out.push(p);
    }
    if e.strength >= FRAGMENT_STRENGTH {
        fragments(e, density, wind, out);
    }
}

/// A [`PointEffectKind::Flash`]: full from 0.2 s to [`FLASH_HOLD`], gone by [`FLASH_GONE`]
/// (s); it overexposes the view by up to [`FLASH_EV`] stops, by the square of the share
/// of the view's height a disc of [`FLASH_REACH`] m × strength^(1/3) round it fills. *Our
/// fit* to the hit observed in the original stock game (`notes/observed/combat/sinking.md`,
/// "White-out"): 5 to 10 s after the impact the whole binocular view at 560 m was
/// overexposed (the sea 96 → 228 in sRGB, the hull's dark paint 70 → 155, the clear sky
/// near white, the black smoke still dark: about 2.5 stops), not at the impact nor at the
/// break 2 s after it, normal again by 18 s; from the bridge or outside, a flash 500 m off
/// fills a small part of the view and hardly shows.
pub(crate) const FLASH_HOLD: f32 = 4.0;
pub(crate) const FLASH_GONE: f32 = 8.0;
pub(crate) const FLASH_EV: f32 = 2.8;
pub(crate) const FLASH_REACH: f32 = 45.0;

/// The overexposure (stops, 0 … [`FLASH_EV`]) of the view from `camera` by the frame's
/// flashes: each [`PointEffectKind::Flash`] adds its time profile × the share of the view's
/// height its disc covers (squared), fading out as it leaves the view; the sum saturates.
pub(crate) fn flash_overexposure(points: &[PointEffect], camera: &crate::camera::Camera) -> f32 {
    let half = (0.5 * camera.fov_y).clamp(1e-3, 1.5);
    // The view's corner (a wide screen's), where a flash leaves it.
    let edge = (half.tan() * 1.8).atan();
    let forward = camera.forward();
    let mut sum = 0.0;
    for e in points
        .iter()
        .filter(|e| e.kind == PointEffectKind::Flash && (0.0..FLASH_GONE).contains(&e.age))
    {
        let profile =
            smoothstep(0.0, 0.2, e.age) * (1.0 - smoothstep(FLASH_HOLD, FLASH_GONE, e.age));
        let rel = e.position - camera.position;
        let d = rel.length().max(1.0);
        let radius = (FLASH_REACH * e.strength.max(0.0).cbrt() / d).atan();
        let off = forward.dot(rel / d).clamp(-1.0, 1.0).acos();
        let seen = 1.0 - smoothstep(edge, edge + radius, off);
        sum += profile * (radius / half).min(1.0).powi(2) * seen;
    }
    FLASH_EV * (1.0 - (-6.0 * sum).exp())
}

/// Radius of the gas bubble of a blast under water at strength 1 (m). *Guess* in the
/// spirit of the usual bubble scaling (radius ∝ (charge / (depth + 10 m))^(1/3)): about
/// 4.5 m for a torpedo warhead at a few tens of metres.
const BLAST_BUBBLE: f32 = 4.5;
/// Pulse period of that bubble at strength 1 (s; *guess*, same scaling).
const BLAST_PULSE: f32 = 0.6;
/// Below this depth a blast lights no patch of the sea above it (m). *Guess.*
const BLAST_PATCH_DEPTH: f32 = 60.0;
/// Depth over which the patch's light falls by e (m; *guess*: light from the flash
/// scattered on its way up, more than the clear-water extinction).
const BLAST_PATCH_FADE: f32 = 12.0;

/// A blast under water (`PointEffectKind::UnderwaterBlast`): flash, pulsing gas bubble,
/// rising bubble cloud, and for a shallow one a lit patch on the sea at `sea` (the sea
/// level, render frame; `None`: no sea, no patch, bubbles unbounded).
pub(crate) fn underwater_blast(
    e: &PointEffect,
    density: f32,
    sea: Option<f32>,
    out: &mut Vec<Particle>,
) {
    let c = e.strength.max(1e-3).cbrt();
    let base = e.position;
    let (seed, age) = (e.seed, e.age);
    let radius = BLAST_BUBBLE * c;
    let period = BLAST_PULSE * c;
    let depth = sea.map(|s| s - base.y);
    // The flash: brief and muffled by the water round it (orange-white, no fireball).
    if age < 0.3 {
        let mut p = Particle::new(base, 2.0 * radius, SpriteLayer::Glow);
        p.albedo = Vec3::ZERO;
        p.emissive = Vec3::new(1.0, 0.82, 0.55) * 12.0 * (-age / 0.06).exp();
        p.occlusion = 0.0;
        out.push(p);
    }
    // The gas bubble: swells to its radius, collapses, swells again weaker, then breaks
    // up into the cloud; it migrates upwards as it pulses.
    let bubble_life = 2.5 * period;
    if age < bubble_life {
        let pulse = (std::f32::consts::PI * age / period).sin().abs();
        let r = radius * (0.15 + 0.85 * pulse * (-age / (1.2 * period)).exp());
        let centre = base + Vec3::Y * (1.5 * age);
        for j in 0..scaled(28, density) {
            let dir = random_dir(seed ^ 0x6275_6262, j, 0);
            let mut p = Particle::new(centre + dir * r, 0.9 * r.max(0.4), SpriteLayer::Bubble);
            p.albedo = Vec3::splat(0.8);
            p.opacity = 0.7 * (1.0 - smoothstep(0.7 * bubble_life, bubble_life, age));
            p.extinction = 0.15;
            p.forward = 0.3;
            p.rotation = TAU * rand3(seed ^ 0x6275_6262, j, 3);
            out.push(p);
        }
    }
    // The bubble cloud: what the gas breaks into, rising and spreading, gone at the sea.
    for j in 0..scaled(48, density) {
        let r = |k| rand3(seed ^ 0x636c_6f75, j, k);
        let t = age - (1.5 + r(0)) * period;
        if t <= 0.0 {
            continue;
        }
        let start = random_dir(seed ^ 0x636c_6f75, j, 1) * (0.8 * radius * r(2).cbrt());
        let rise = (0.6 + 1.2 * r(3)) * t + 1.5 * bubble_life;
        let spread = horizontal(start).normalize_or_zero() * (0.3 * t);
        let mut pos = base + start + spread + Vec3::Y * rise;
        let size = c * (1.2 + 1.3 * r(4)) * (1.0 + 0.15 * t);
        let mut fade = 1.0 - smoothstep(6.0, 10.0 + 2.0 * r(5), t);
        if let Some(s) = sea {
            // Bubbles reaching the sea burst there.
            let top = s - 0.5 * size;
            fade *= 1.0 - smoothstep(top - 1.5, top, pos.y);
            pos.y = pos.y.min(top);
        }
        let mut p = Particle::new(pos, size, SpriteLayer::Bubble);
        p.albedo = Vec3::splat(0.78);
        p.opacity = 0.5 * smoothstep(0.0, 0.3, t) * fade;
        p.extinction = 0.15;
        p.forward = 0.3;
        p.rotation = TAU * r(6);
        out.push(p);
    }
    // The flash seen from above: the sea over a shallow blast lights up for an instant,
    // a pale green-white patch about as wide as the blast is deep.
    if let (Some(s), Some(d)) = (sea, depth)
        && (0.0..BLAST_PATCH_DEPTH).contains(&d)
        && age < 0.4
    {
        let half = 0.5 * (radius + 1.2 * d);
        let mut p = Particle::new(Vec3::new(base.x, s + 0.5, base.z), 2.0, SpriteLayer::Glow);
        p.albedo = Vec3::ZERO;
        p.emissive =
            Vec3::new(0.75, 1.0, 0.85) * 25.0 * (-d / BLAST_PATCH_FADE).exp() * (-age / 0.1).exp();
        p.occlusion = 0.0;
        p.streak = Vec3::X * half;
        p.sheet = Vec3::Z * half;
        out.push(p);
    }
}

/// The white dome over a blast under water (`PointEffectKind::Dome`): a mound of white
/// water that rises in half a second and slumps, then white water spreading on the sea.
pub(crate) fn dome(e: &PointEffect, density: f32, wind: Vec3, out: &mut Vec<Particle>) {
    let c = e.strength.max(1e-3).cbrt();
    let base = e.position;
    let (seed, age) = (e.seed, e.age);
    let height = 10.0 * c;
    let radius = 15.0 * c;
    // The mound: rises (0.5 s), holds and slumps back over about 2 s.
    let lift = smoothstep(0.0, 0.5, age) * (1.0 - smoothstep(0.8, 2.8, age));
    if lift > 0.0 {
        for j in 0..scaled(60, density) {
            let r = |k| rand3(seed ^ 0x646f_6d65, j, k);
            let q = r(0).sqrt();
            let ang = TAU * r(1);
            // Spreads a little as it rises and falls.
            let reach = radius * q * (0.7 + 0.3 * smoothstep(0.0, 2.5, age));
            let y = height * lift * (1.0 - q * q);
            let size = c * (3.0 + 2.5 * r(2)) * (1.0 - 0.4 * q);
            let mut p = Particle::new(
                base + Vec3::new(ang.cos(), 0.0, ang.sin()) * reach + Vec3::Y * y,
                size,
                SpriteLayer::Spray,
            );
            p.albedo = Vec3::splat(0.86);
            p.opacity = 0.85 * lift.sqrt();
            p.extinction = 0.15;
            p.forward = 0.5;
            p.rotation = TAU * r(3);
            out.push(p);
        }
    }
    // White water left on the sea, spreading and fading.
    for j in 0..scaled(24, density) {
        let r = |k| rand3(seed ^ 0x7768_6974, j, k);
        let t = age - 0.6;
        if t <= 0.0 {
            continue;
        }
        let ang = TAU * (j as f32 + 0.5 * r(0)) / 24.0;
        let reach = radius * (0.2 + 0.8 * r(1)) * (1.0 + 0.6 * (1.0 - (-t / 4.0).exp()));
        let pos = base
            + Vec3::new(ang.cos(), 0.0, ang.sin()) * reach
            + Vec3::Y * (0.5 * c)
            + wind * (0.2 * t);
        let mut p = Particle::new(
            pos,
            c * (5.0 + 4.0 * r(2)) * (1.0 + 0.1 * t),
            SpriteLayer::Puff,
        );
        p.albedo = Vec3::splat(0.85);
        p.opacity = 0.5 * smoothstep(0.0, 0.5, t) * (-t / 5.0).exp();
        p.extinction = 0.12;
        p.forward = 0.4;
        p.rotation = TAU * r(3);
        out.push(p);
    }
}

/// Explosions at least this strong throw burning wreckage.
pub(crate) const FRAGMENT_STRENGTH: f32 = 0.5;

/// Burning wreckage thrown out by a big explosion: pieces on ballistic arcs (launched at
/// 35–75° and 14–26 m/s × the strength's cube root), each a flame trailing black smoke,
/// burning on for a few seconds where it falls (*our fit* to the observation of a C2
/// breaking in two, `notes/observed/combat/sinking.md`: a third burning piece beside the two
/// halves 5–10 s after the break).
fn fragments(e: &PointEffect, density: f32, wind: Vec3, out: &mut Vec<Particle>) {
    let c = e.strength.cbrt();
    let (seed, age) = (e.seed ^ 0x6672_6167, e.age);
    let n = scaled((5.0 * c) as u32, density);
    for j in 0..n {
        let r = |k| rand3(seed, j, k);
        let az = TAU * r(0);
        let el = (35.0 + 40.0 * r(1)).to_radians();
        let v = c * (14.0 + 12.0 * r(2));
        let vel = Vec3::new(az.cos() * el.cos(), el.sin(), az.sin() * el.cos()) * v;
        // It lands back at the height it started from, less the few metres to the sea.
        let drop = 3.0;
        let t_land = (vel.y + (vel.y * vel.y + 2.0 * G * drop).sqrt()) / G;
        let at = |t: f32| {
            let t = t.clamp(0.0, t_land);
            e.position + vel * t - Vec3::Y * (0.5 * G * t * t)
        };
        let burn = 4.0 + 6.0 * r(3);
        if age > t_land + burn {
            continue;
        }
        let head = at(age);
        let landed = age >= t_land;
        let fade = if landed {
            1.0 - smoothstep(0.0, burn, age - t_land)
        } else {
            1.0
        };
        // The flame.
        let size = (1.6 + 1.2 * r(4)) * c * if landed { 1.4 } else { 1.0 };
        let flick = 0.75 + 0.25 * (19.0 * age + TAU * r(5)).sin();
        let mut p = Particle::new(head + Vec3::Y * (0.4 * size), size, SpriteLayer::Flame);
        p.albedo = Vec3::ZERO;
        p.emissive = fire_color(0.8) * 14.0 * flick * fade;
        p.opacity = 0.8 * fade;
        p.occlusion = 0.2;
        out.push(p);
        // The smoke trail: puffs left along the arc, then rising from the burning piece.
        for k in 0..scaled(10, density) {
            let left = age - 0.3 * k as f32;
            if left < 0.0 {
                break;
            }
            let since = age - left;
            let pos = at(left) + Vec3::Y * (1.5 * since) + horizontal(wind) * (0.8 * since);
            let mut q = Particle::new(pos, c * (1.5 + 1.2 * since), SpriteLayer::Puff);
            q.albedo = Vec3::splat(0.06);
            q.extinction = 1.0;
            q.opacity = 0.7 * (1.0 - since / 3.2).max(0.0) * if left > t_land { fade } else { 1.0 };
            q.rotation = TAU * r(6 + k);
            out.push(q);
        }
    }
}

/// Puffs of a continuous source alive at `time`, oldest first: (slot k, age).
pub(crate) fn emitted(
    time: f64,
    interval: f32,
    life: f32,
    count: u32,
) -> impl Iterator<Item = (u32, f32)> {
    let interval_f64 = f64::from(interval);
    let now = (time / interval_f64).floor();
    (0..count).rev().filter_map(move |i| {
        let k = now - f64::from(i);
        let age = (time - k * interval_f64) as f32;
        (age <= life).then_some((k.rem_euclid(4_294_967_296.0) as u32, age))
    })
}

/// Horizontal displacement of a puff `a` seconds old relative to where its source is now:
/// the source moved on at `v`, the puff relaxed from `v` to the wind `w` (time `tau`).
fn drift(v: Vec3, w: Vec3, a: f32, tau: f32) -> Vec3 {
    let (v, w) = (horizontal(v), horizontal(w));
    -v * a + w * a + (v - w) * tau * (1.0 - (-a / tau).exp())
}

/// Speed (m/s) at which a fire's smoke column keeps climbing once its first rush is spent
/// (*guess*: columns of burning ships stood hundreds of metres high).
pub(crate) const COLUMN_CLIMB: f32 = 2.0;

/// Time constant (s) in which a fire's column thins once the fire is out.
const OUT_THINNING: f32 = 25.0;

/// Brightness of a ship fire's flames (*our fit* to the observed burning C2 by day: bright
/// yellow-white cores under the black smoke, not soft orange).
const FLAME_GLOW: f32 = 22.0;

/// Funnel smoke or a fire's flames and smoke column.
/// Seconds between two funnel smoke puffs (*our choice*).
const FUNNEL_INTERVAL: f32 = 0.12;
/// Our puffs per the data's opacity: we draw about a tenth of the data's particles
/// (90 a second), each larger, so each carries more of the plume's cover (*fit to the
/// observed wisps*, `notes/observed/presentation/wake.md`, "Funnel smoke").
const FUNNEL_OPACITY_GAIN: f32 = 2.5;
/// Time (s) over which a funnel puff loses its ship's speed (*our choice* for the data's
/// inertia 0: the gas leaves the funnel with some of it).
const FUNNEL_INERTIA_S: f32 = 0.6;

fn smoke(
    s: &SmokeEmitter,
    funnel: &FunnelSmokeLook,
    time: f64,
    density: f32,
    wind: Vec3,
    out: &mut Vec<Particle>,
) {
    let d = s.density.clamp(0.0, 1.5);
    match s.kind {
        SmokeKind::Funnel => {
            // A thin wisp after the data's generator (`FunnelSmokeLook`): short-lived,
            // faint puffs about the funnel's width that grow to about 2.5 × and are left
            // behind where they were blown out (the data's inertia 0: they hardly keep the
            // ship's speed), rising and drifting with the wind.
            let look = funnel;
            let life = look.life * 1.1;
            let count = scaled((life / FUNNEL_INTERVAL) as u32 + 1, density);
            for (k, a) in emitted(time, FUNNEL_INTERVAL / density, life, count) {
                let r = |j| rand3(s.seed, k, j);
                // Each puff's own life: ±10 % (the data's life variation, 1 s in 12).
                let t = a / (look.life * (0.9 + 0.2 * r(6)));
                if t >= 1.0 {
                    continue;
                }
                // Hot gas climbing steadily (*fit to the observed wisps*, which rise a few
                // tens of metres before they fade).
                let rise = (2.5 + r(0)) * a;
                let spread = random_dir(s.seed, k, 1) * (0.25 * s.size * a.sqrt());
                let pos = s.position
                    + drift(s.velocity, wind, a, FUNNEL_INERTIA_S)
                    + Vec3::Y * rise
                    + spread;
                let size = s.size * (0.8 + 0.4 * r(3)) * look.size_at(t);
                let mut p = Particle::new(pos, size, SpriteLayer::Puff);
                p.albedo = look.albedo;
                p.opacity = (d
                    * FUNNEL_OPACITY_GAIN
                    * look.opacity
                    * (0.6 + 0.8 * r(7))
                    * look.alpha_at(t))
                .min(1.0);
                p.forward = 0.25;
                p.rotation = TAU * r(4) + a * 0.05 * (r(5) - 0.5);
                out.push(p);
            }
        }
        SmokeKind::Fire => {
            // Flames: licking tongues, mostly additive; a big fire's reach higher and live
            // longer (about 3 × its size tall: 20 m for an 8 m hold fire; *our fit* to the
            // observed burning C2, `notes/observed/combat/sinking.md`, where the flames on the
            // break stood above the deck houses).
            let (interval, life) = (0.06, 0.9 + 0.08 * s.size.min(20.0));
            let rise = 5.0 + 0.9 * s.size.min(20.0);
            let count = scaled((life / interval) as u32, density);
            let flicker_seed = s.seed ^ 0x666c_616d;
            for (k, a) in emitted(time, interval / density, life, count) {
                // Born after the source went out: never.
                if a < s.out_for {
                    continue;
                }
                let r = |j| rand3(flicker_seed, k, j);
                let off = Vec3::new(r(0) - 0.5, 0.0, r(1) - 0.5) * (0.8 * s.size);
                let pos = s.position
                    + off
                    + Vec3::Y * (a * rise + 0.3 * s.size)
                    + horizontal(wind) * a * 0.3;
                let f = a / life;
                let size = s.size * 0.75 * (1.0 - 0.5 * f) * (0.7 + 0.6 * r(2));
                let mut p = Particle::new(pos, size, SpriteLayer::Flame);
                p.albedo = Vec3::ZERO;
                // Yellow-white over most of the tongue, orange only at its tip (observed:
                // the burning C2's fires had yellow-white cores, `notes/observed/combat/sinking.md`).
                p.emissive =
                    fire_color(1.0 - f * f) * FLAME_GLOW * (1.0 - f).powf(1.5) * (0.7 + 0.6 * r(3));
                p.opacity = 0.65 * (1.0 - f) * d.min(1.0);
                p.occlusion = 0.2;
                p.rotation = 0.3 * (r(4) - 0.5);
                out.push(p);
            }
            // The black column: hot smoke shoots up, then keeps climbing slowly (a buoyant
            // plume) while it widens, leans downwind and thins out (*guesses*; it used to
            // level off at about 60 m and swell into one opaque ball there).
            let (interval, life) = (0.3, super::FIRE_SMOKE_LIFE);
            let count = scaled((life / interval) as u32, density);
            for (k, a) in emitted(time, interval / density, life, count) {
                // Born after the source went out: never.
                if a < s.out_for {
                    continue;
                }
                let r = |j| rand3(s.seed, k, j);
                let rise_speed = 4.0 + 2.0 * r(0);
                let rise = rise_speed * 8.0 * (1.0 - (-a / 8.0).exp()) + COLUMN_CLIMB * a;
                let spread = random_dir(s.seed, k, 1) * (0.3 * s.size * a.sqrt());
                let pos = s.position
                    + drift(s.velocity, wind, a, 3.0)
                    + Vec3::Y * (rise + 0.5 * s.size)
                    + spread;
                let size = s.size * (1.0 + 0.5 * r(3)) * (1.0 + 0.1 * a);
                let mut p = Particle::new(pos, size, SpriteLayer::Puff);
                p.albedo = Vec3::splat(0.05);
                p.extinction = 1.0;
                p.opacity = (d
                    * 0.85
                    * smoothstep(0.0, 1.0, a)
                    * (-a / 18.0).exp()
                    * (1.0 - smoothstep(0.75 * life, life, a)))
                .min(1.0);
                // Out: the column left in the air thins as it drifts off (*guess*; kept
                // as dense, its last puffs hung on as one black ball).
                p.opacity *= (-s.out_for / OUT_THINNING).exp();
                // Lit from below by the flames while young.
                p.emissive = fire_color(0.4) * 3.0 * d * (-a / 1.5).exp();
                p.rotation = TAU * r(4) + a * 0.04 * (r(5) - 0.5);
                out.push(p);
            }
        }
    }
}

/// Fires within this distance (m) of each other share one column's worth of smoke (*our
/// fit*: a ship's burning holds and the oil fires along and behind it, some 25 in a row,
/// each with the data's full plume summed into one opaque black ball three ship lengths
/// wide; the observer's burning merchants show one tall leaning column or a few).
pub const FIRE_SHARE_RADIUS: f32 = 80.0;
/// Fires' smoke columns' worth in a frame at most (*our fit*, as [`FIRE_SHARE_RADIUS`]).
pub const MAX_FIRE_COLUMNS: f32 = 4.0;

/// The share of its smoke each fire at `fires` keeps (same order): one over the fires
/// burning within [`FIRE_SHARE_RADIUS`] of it (itself included), and all of them together
/// at most [`MAX_FIRE_COLUMNS`] columns' worth.
pub(crate) fn smoke_shares(fires: &[Vec3]) -> Vec<f32> {
    let r2 = FIRE_SHARE_RADIUS * FIRE_SHARE_RADIUS;
    let mut shares: Vec<f32> = fires
        .iter()
        .map(|p| {
            let near = fires
                .iter()
                .filter(|q| q.distance_squared(*p) <= r2)
                .count();
            1.0 / near.max(1) as f32
        })
        .collect();
    let total: f32 = shares.iter().sum();
    if total > MAX_FIRE_COLUMNS {
        let k = MAX_FIRE_COLUMNS / total;
        shares.iter_mut().for_each(|s| *s *= k);
    }
    shares
}

/// A fire as the data's fire effect plays it (`data_effect::emit_fire`): `spread` the radius
/// of its footprint, `big` its kind, `smoke_share` the share of its smoke it keeps
/// ([`smoke_shares`]). `false` (nothing drawn) without the data's effect.
#[allow(clippy::too_many_arguments)]
fn data_fire(
    s: &SmokeEmitter,
    spread: f32,
    big: bool,
    (time, data): (f64, &super::data_effect::DataEffects),
    density: f32,
    wind: Vec3,
    smoke_share: f32,
    out: &mut Vec<Particle>,
) -> bool {
    let Some(fx) = data.ship_fire.pick(big).and_then(|id| data.get(id)) else {
        return false;
    };
    super::data_effect::emit_fire(
        data,
        fx,
        super::data_effect::FireEmit {
            origin: s.position,
            velocity: s.velocity,
            spread,
            intensity: s.density.clamp(0.0, 1.0),
            time,
            seed: s.seed,
            density,
            wind,
            out_for: s.out_for,
            smoke_share,
        },
        out,
    );
    true
}

/// Particles of a sinking or burning ship (`sinking::derive`): fires, bubble streams,
/// bursts of escaping air at the waterline, oil burning on the water.
fn ship_particles(
    src: &ShipParticles,
    (time, data): (f64, &super::data_effect::DataEffects),
    density: f32,
    wind: Vec3,
    smoke_share: f32,
    out: &mut Vec<Particle>,
) {
    match *src {
        ShipParticles::Fire {
            position,
            velocity,
            size,
            intensity,
            big,
            seed,
        } => {
            let source = SmokeEmitter {
                position,
                velocity,
                size: size * intensity.clamp(0.0, 1.0).sqrt(),
                density: intensity,
                kind: SmokeKind::Fire,
                seed,
                out_for: 0.0,
            };
            if !data_fire(
                &source,
                size,
                big,
                (time, data),
                density,
                wind,
                smoke_share,
                out,
            ) {
                smoke(
                    &source,
                    &FunnelSmokeLook::default(),
                    time,
                    density,
                    wind,
                    out,
                );
            }
        }
        ShipParticles::OilSpots {
            origin,
            age,
            fed,
            drift,
            scale,
            seed,
        } => {
            let Some(fx) = data.slick.and_then(|id| data.get(id)) else {
                return;
            };
            // One run of the generators, started anew every run while the oil is fed;
            // each run's spots stay where it began, drifting with the slick.
            let run = fx
                .emitters
                .iter()
                .map(|e| e.life)
                .fold(0.0, f32::max)
                .max(1.0);
            let last = fx.full_duration();
            let first = (((age - last) / run).floor().max(0.0)) as u32;
            let newest = (age.min(fed) / run).floor().max(0.0) as u32;
            for k in first..=newest.min(first + 8) {
                let start = k as f32 * run;
                if start > fed || start > age {
                    break;
                }
                super::data_effect::emit(
                    data,
                    fx,
                    super::data_effect::DataEmit {
                        origin,
                        age: age - start,
                        scale,
                        rotation: glam::Quat::IDENTITY,
                        seed: seed ^ k.wrapping_mul(0x9e37_79b9),
                        density,
                        wind: drift,
                        ceiling: None,
                    },
                    out,
                );
            }
        }
        ShipParticles::Bubbles {
            origin,
            spread,
            surface,
            rate,
            seed,
        } => {
            // Clusters of bubbles rise at about 0.8 m/s (*guess*; the data's bubble
            // generators live 10 s, `notes/formats/controllers/README.md`) and wobble; they end at the surface.
            let depth = (surface - origin.y).max(0.0);
            let life = (depth / 0.8).clamp(1.0, 40.0);
            // A soft, grainy column of fine bubbles widening upwards (*our fit* to the
            // observer's GWX shot from under water; the data's sinking bubbles draw 2–4 m
            // sprites growing to three times that): many wide, faint clusters.
            let interval = 0.12 / rate.max(0.05);
            let count = scaled((life / interval).ceil() as u32, density).min(320);
            for (k, a) in emitted(time, interval / density, life, count) {
                let r = |j| rand3(seed, k, j);
                let speed = 0.6 + 0.5 * r(0);
                let y = origin.y + speed * a;
                if y > surface - 0.2 {
                    continue;
                }
                let ang = TAU * r(1);
                let wobble = 0.4 * (2.3 * a + TAU * r(2)).sin();
                let pos = origin
                    + Vec3::new(ang.cos(), 0.0, ang.sin()) * (spread * r(3) + wobble)
                    + Vec3::Y * (y - origin.y);
                let grow = 1.0 + 2.0 * (a / life);
                let mut p = Particle::new(pos, (1.5 + 1.5 * r(4)) * grow, SpriteLayer::Bubble);
                p.albedo = Vec3::splat(0.8);
                p.opacity =
                    0.45 * smoothstep(0.0, 0.5, a) * (1.0 - smoothstep(0.8 * life, life, a));
                p.forward = 0.5;
                p.extinction = 0.05;
                p.rotation = TAU * r(5);
                out.push(p);
            }
        }
        ShipParticles::Burst {
            centre,
            axis,
            half_length,
            half_width,
            rate,
            seed,
        } => {
            let side = glam::Vec2::new(-axis.y, axis.x);
            let on_rim = |r1: f32, r2: f32| {
                // A point on the footprint's rim, a little outside it.
                let perimeter = 4.0 * (half_length + half_width);
                let s = r1 * perimeter;
                let (u, v) = if s < 2.0 * half_length {
                    (s - half_length, half_width)
                } else if s < 2.0 * half_length + 2.0 * half_width {
                    (half_length, s - 2.0 * half_length - half_width)
                } else if s < 4.0 * half_length + 2.0 * half_width {
                    (s - 3.0 * half_length - 2.0 * half_width, -half_width)
                } else {
                    (-half_length, s - 4.0 * half_length - 3.0 * half_width)
                };
                let o = 1.0 + 1.5 * r2;
                let (u, v) = (u + u.signum() * o * 0.3, v + v.signum() * o);
                let q = axis * u + side * v;
                centre + Vec3::new(q.x, 0.0, q.y)
            };
            // Spray of bursting air: short white puffs thrown up a metre or two.
            let (interval, life) = (0.05 / rate.max(0.05), 2.2);
            let count = scaled((life / interval) as u32, density).min(120);
            for (k, a) in emitted(time, interval / density, life, count) {
                let r = |j| rand3(seed ^ 0x6275_7273, k, j);
                let v = 2.0 + 3.0 * r(0);
                let y = (v * a - 0.5 * G * a * a).max(0.0);
                let pos = on_rim(r(1), r(2)) + Vec3::Y * y + wind * 0.3 * a;
                let mut p = Particle::new(pos, 1.2 + 1.8 * r(3) + 1.2 * a, SpriteLayer::Spray);
                p.albedo = Vec3::splat(0.85);
                p.opacity =
                    0.75 * smoothstep(0.0, 0.1, a) * (1.0 - smoothstep(0.4 * life, life, a));
                p.forward = 0.5;
                p.extinction = 0.12;
                p.rotation = TAU * r(4);
                out.push(p);
            }
            // Low foam mist over the water (the data's sinking foam: 8 m puffs at opacity
            // 0.29 growing to 1.8 times, 30 s; we keep 20 s).
            let (interval, life) = (0.8 / rate.max(0.05), 20.0);
            let count = scaled((life / interval) as u32, density).min(60);
            for (k, a) in emitted(time, interval / density, life, count) {
                let r = |j| rand3(seed ^ 0x666f_616d, k, j);
                let pos = on_rim(r(0), r(1)) + Vec3::Y * 1.0 + wind * 0.5 * a;
                let grow = 1.0 + 0.8 * (a / life);
                let mut p = Particle::new(pos, 8.0 * (0.8 + 0.4 * r(2)) * grow, SpriteLayer::Puff);
                p.albedo = Vec3::splat(0.85);
                p.opacity = 0.29
                    * rate.min(1.0)
                    * smoothstep(0.0, 2.0, a)
                    * (1.0 - smoothstep(0.5 * life, life, a));
                p.forward = 0.4;
                p.extinction = 0.1;
                p.rotation = TAU * r(3) + 0.02 * a;
                out.push(p);
            }
        }
        ShipParticles::OilFire {
            centre,
            radius,
            intensity,
            seed,
        } => {
            // Flames over the burning slick: the data's burning-oil fire lives 1.3 s × 2
            // and rises at 1.2 m/s × 1.1; its colours run yellow, orange-red, black.
            let (interval, life) = (0.02, 2.6);
            let count = scaled((life / interval) as u32, density).min(150);
            for (k, a) in emitted(time, interval / density, life, count) {
                let r = |j| rand3(seed, k, j);
                let d = radius * r(0).sqrt();
                let ang = TAU * r(1);
                let f = a / life;
                let pos = centre
                    + Vec3::new(ang.cos() * d, 0.5 + 1.3 * a, ang.sin() * d)
                    + wind * 0.2 * a;
                let size = (2.5 + 3.5 * r(2)) * (1.0 - 0.4 * f);
                let mut p = Particle::new(pos, size, SpriteLayer::Flame);
                p.albedo = Vec3::ZERO;
                p.emissive =
                    fire_color(1.0 - f * f) * FLAME_GLOW * (1.0 - f).powf(1.5) * (0.7 + 0.6 * r(3));
                p.opacity = 0.55 * (1.0 - f) * intensity.min(1.0);
                p.occlusion = 0.2;
                p.rotation = 0.3 * (r(4) - 0.5);
                out.push(p);
            }
        }
    }
}

/// The puffs of a group that shade the others ([`group_light`]), one list per field.
#[derive(Debug, Default)]
pub(crate) struct Occluders {
    index: Vec<usize>,
    x: Vec<f32>,
    y: Vec<f32>,
    z: Vec<f32>,
    radius2: Vec<f32>,
    coverage: Vec<f32>,
}

/// Puffs lit together in [`group_light`] (independent sums side by side, which the
/// compiler turns into vector instructions; each sum adds its terms in the same order as
/// one puff at a time, so the result is the same to the bit).
const LANES: usize = 8;

/// Self-shadowing inside one group: summed coverage of the puffs between each puff and
/// the sun, and above it (sky), turned into transmittances, one `(sun, sky)` per puff
/// passed to `out` in order.
fn group_light(group: &[Particle], sun: Vec3, occ: &mut Occluders, mut out: impl FnMut(f32, f32)) {
    // Occluders: large groups use every k-th puff with k times the weight (fixed order,
    // deterministic), so the cost stays O(n · 64).
    let stride = group.len().div_ceil(MAX_OCCLUDERS).max(1);
    let Occluders {
        index,
        x,
        y,
        z,
        radius2,
        coverage,
    } = occ;
    for v in [&mut *x, &mut *y, &mut *z, &mut *radius2, &mut *coverage] {
        v.clear();
    }
    index.clear();
    for (j, q) in group.iter().enumerate().step_by(stride) {
        let c = q.opacity * q.occlusion * q.extinction * stride as f32;
        if c > 0.0 {
            index.push(j);
            x.push(q.pos.x);
            y.push(q.pos.y);
            z.push(q.pos.z);
            radius2.push((0.5 * q.size).powi(2));
            coverage.push(c);
        }
    }
    for (first, chunk) in group.chunks(LANES).enumerate() {
        let first = first * LANES;
        let lane = |f: fn(&Particle) -> f32| {
            std::array::from_fn::<f32, LANES, _>(|l| chunk.get(l).map_or(0.0, f))
        };
        let (px, py, pz) = (lane(|p| p.pos.x), lane(|p| p.pos.y), lane(|p| p.pos.z));
        let (mut od_sun, mut od_up) = ([0.0f32; LANES], [0.0f32; LANES]);
        for o in 0..index.len() {
            let (ox, oy, oz, r2, c) = (x[o], y[o], z[o], radius2[o], coverage[o]);
            // (The puff itself is no occluder of its own: its radius² zero there.)
            let mut r2s = [r2; LANES];
            if let Some(own) = r2s.get_mut(index[o].wrapping_sub(first)) {
                *own = 0.0;
            }
            for l in 0..LANES {
                let (vx, vy, vz) = (ox - px[l], oy - py[l], oz - pz[l]);
                let len2 = vx * vx + vy * vy + vz * vz;
                // Towards the sun.
                let along = vx * sun.x + vy * sun.y + vz * sun.z;
                let perp2 = len2 - along * along;
                let perp2 = if perp2 > 0.0 { perp2 } else { 0.0 };
                let term = c * (1.0 - perp2 / r2);
                od_sun[l] += if along > 0.0 && perp2 < r2s[l] {
                    term
                } else {
                    0.0
                };
                // Straight up.
                let perp2 = len2 - vy * vy;
                let perp2 = if perp2 > 0.0 { perp2 } else { 0.0 };
                let term = c * (1.0 - perp2 / r2);
                od_up[l] += if vy > 0.0 && perp2 < r2s[l] {
                    term
                } else {
                    0.0
                };
            }
        }
        for l in 0..chunk.len() {
            out((-od_sun[l]).exp(), (-0.4 * od_up[l]).exp().max(0.3));
        }
    }
}

/// Particle groups kept between frames: started and filled each frame, cleared, not freed.
#[derive(Debug, Default)]
pub(crate) struct ParticleGroups {
    groups: Vec<Vec<Particle>>,
    len: usize,
}

impl ParticleGroups {
    /// Forgets the groups (keeping their lists).
    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// Starts a group: an empty list to fill (end it with [`Self::finish`]).
    pub fn start(&mut self) -> &mut Vec<Particle> {
        if self.len == self.groups.len() {
            self.groups.push(Vec::new());
        }
        self.len += 1;
        let group = &mut self.groups[self.len - 1];
        group.clear();
        group
    }

    /// Ends the group last started, dropping it if it stayed empty.
    pub fn finish(&mut self) {
        if self.len > 0 && self.groups[self.len - 1].is_empty() {
            self.len -= 1;
        }
    }

    /// Adds copies of `groups` (the empty ones left out).
    pub fn extend_from(&mut self, groups: &[Vec<Particle>]) {
        for g in groups {
            self.start().extend_from_slice(g);
            self.finish();
        }
    }

    /// The groups of this frame.
    pub fn as_slice(&self) -> &[Vec<Particle>] {
        &self.groups[..self.len]
    }
}

/// All particles of the frame, lit, with aerial perspective, sorted back to front and
/// packed for the GPU (at most [`MAX_PARTICLES`], the nearest kept).
#[cfg(test)]
pub(crate) fn build(
    state: &EffectsState,
    time: f64,
    ship_smoke: &[SmokeEmitter],
    ships: &[ShipParticles],
    density: f32,
    camera: Vec3,
    lighting: &Lighting,
) -> Vec<ParticleRaw> {
    build_with(
        state,
        time,
        ship_smoke,
        ships,
        &[],
        density,
        camera,
        lighting,
        None,
    )
}

/// [`build`] with extra groups of ready-made particles and the sea level
/// ([`ParticleSources`]).
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_with(
    state: &EffectsState,
    time: f64,
    ship_smoke: &[SmokeEmitter],
    ships: &[ShipParticles],
    extra: &[Vec<Particle>],
    density: f32,
    camera: Vec3,
    lighting: &Lighting,
    sea_level: Option<f32>,
) -> Vec<ParticleRaw> {
    let mut buffers = ParticleBuffers::default();
    build_into(
        &mut buffers,
        &ParticleSources {
            state,
            time,
            ship_smoke,
            ships,
            extra,
            density,
            camera,
            lighting,
            sea_level,
            view: None,
            lens_reach: LensSprayReach::DEFAULT,
        },
    );
    buffers.out
}

/// What a frame's particles are made from ([`build_into`]).
#[derive(Debug, Clone, Copy)]
pub(crate) struct ParticleSources<'a> {
    /// The effects of the frame.
    pub state: &'a EffectsState,
    /// The effects clock.
    pub time: f64,
    /// Smoke of damaged ships.
    pub ship_smoke: &'a [SmokeEmitter],
    /// Bubbles and spray of damaged ships.
    pub ships: &'a [ShipParticles],
    /// Ready-made groups (gunfire and air combat, `crate::combat`; screws, launches,
    /// draining decks, bow wash), each shaded as one group.
    pub extra: &'a [Vec<Particle>],
    /// Particle density setting.
    pub density: f32,
    /// Eye position.
    pub camera: Vec3,
    /// The frame's light.
    pub lighting: &'a Lighting,
    /// Sea level (render frame; blasts under water light the sea above them and their
    /// bubbles burst there).
    pub sea_level: Option<f32>,
    /// The view's clip volume: groups wholly outside it are not lit, sorted or drawn
    /// (`None`: every group). Presentation only: what the effects are does not depend on
    /// it.
    pub view: Option<&'a crate::cull::Frustum>,
    /// How near spray must come to the eye to wet the lens ([`lens_spray`]).
    pub lens_reach: LensSprayReach,
}

/// How near water particles must come to the eye to splash the lens (m), by source
/// (`documentation/rendering/storm.md`, "Lens droplets"): the packs'
/// `EffectsProximityCtrl` distances where they have them, else [`LensSprayReach::DEFAULT`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LensSprayReach {
    /// Thrown droplets ([`SpriteLayer::Droplets`]: the bow's spray), any source.
    pub droplets: f32,
    /// The spray of a water column ([`PointEffectKind::WaterColumn`]).
    pub column: f32,
    /// The spray of a dome over a blast under water ([`PointEffectKind::Dome`]).
    pub dome: f32,
    /// The spray of a shell's splash ([`PointEffectKind::ShellSplash`]).
    pub splash: f32,
    /// Other spray: the crests' in a storm, the hulls' and the damaged ships'.
    pub spray: f32,
    /// How fast each source wets the lens relative to ordinary spray, in the order of the
    /// reaches above (thrown droplets, column, dome, splash, other spray): the packs'
    /// `DropletsPerSec` over [`LENS_DROPS_PER_S`]; 1 without data.
    pub rate: [f32; 5],
    /// How long (s, the lens clock) the spray's water takes to run off: the packs'
    /// `DropletsMaxDuration`, else [`crate::storm::LENS_SPRAY_DRY_S`].
    pub dry_s: f32,
    /// The drops' size factor on the lens (the packs' `DropletsSizeScale`; 1 without data).
    pub drop_scale: f32,
}

/// The drops a second of ordinary spray on the lens, the reference of
/// [`LensSprayReach::rate`]: the packs' `DropletsPerSec` of the bow's thrown droplets and
/// the hulls' water (3), the sources that kept [`LENS_SPRAY_FULL`](crate::storm::LENS_SPRAY_FULL)'s
/// tuning. *Our choice* of reference.
pub const LENS_DROPS_PER_S: f32 = 3.0;

impl LensSprayReach {
    /// *Our choice*: a thrown drop lands on the lens when it passes within a metre and a
    /// half; spray hangs wider, the more the bigger the burst.
    pub const DEFAULT: Self = Self {
        droplets: 1.5,
        column: 15.0,
        dome: 10.0,
        splash: 6.0,
        spray: 4.0,
        rate: [1.0; 5],
        dry_s: crate::storm::LENS_SPRAY_DRY_S,
        drop_scale: 1.0,
    };
}

impl Default for LensSprayReach {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The water of a group of `particles` reaching the eye at `camera`: per water particle
/// (spray and thrown droplets, not the sheets lying on the sea) its opacity × how far
/// inside its reach its nearest edge comes (1 at the eye, 0 at the reach; `droplets` for
/// thrown droplets, `spray` for spray); summed, per unit of the particle density
/// (`density`), so the setting does not change how wet the lens gets.
pub(crate) fn lens_spray(
    particles: &[Particle],
    camera: Vec3,
    (droplets, spray): (f32, f32),
    density: f32,
) -> f32 {
    let sum: f32 = particles
        .iter()
        .filter(|p| p.sheet == Vec3::ZERO)
        .filter_map(|p| {
            let r = match p.layer {
                SpriteLayer::Droplets => droplets,
                SpriteLayer::Spray => spray,
                _ => return None,
            };
            let d = (p.pos.distance(camera) - 0.5 * p.size).max(0.0);
            (r > 0.0 && d < r && p.opacity.is_finite())
                .then(|| p.opacity.clamp(0.0, 1.0) * (1.0 - d / r))
        })
        .sum();
    sum / density.max(0.05)
}

/// Whether any of `group`'s sprites can reach into `view`: the box round their centres
/// grown by the farthest a sprite's corner lies from its centre (a rotated square, a
/// streak or a sheet), and by a hundredth of its distance (the temporal jitter moves the
/// image by under a pixel). Particles not drawn anyway (not finite) are left out.
fn group_in_view(group: &[Particle], camera: Vec3, view: &crate::cull::Frustum) -> bool {
    let (mut min, mut max) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for p in group {
        let reach = p.size.abs() + p.streak.length() + p.sheet.length();
        if p.pos.is_finite() && reach.is_finite() {
            min = min.min(p.pos - reach);
            max = max.max(p.pos + reach);
        }
    }
    if min.cmpgt(max).any() {
        return false;
    }
    let margin = 0.01 * (0.5 * (min + max)).distance(camera);
    view.intersects(&crate::bounds::Aabb::new(min - margin, max + margin))
}

/// The working lists of [`build_into`], kept between frames so building allocates only
/// while the scene grows.
#[derive(Debug, Default)]
pub(crate) struct ParticleBuffers {
    particles: Vec<Particle>,
    /// Per particle: sun transmittance, sky visibility, air in-scattering and transmittance.
    lights: Vec<(f32, f32, Vec3, Vec3)>,
    group: Vec<Particle>,
    occluders: Occluders,
    /// The packed particles drawn and, by distance, their draw order.
    packed: Vec<ParticleRaw>,
    order: Vec<(f32, u32)>,
    /// The result of the last build.
    pub out: Vec<ParticleRaw>,
    /// The water reaching the eye in the last build ([`lens_spray`]).
    pub lens_spray: f32,
}

/// All particles of the frame, lit, with aerial perspective, sorted back to front and
/// packed for the GPU (at most [`MAX_PARTICLES`], the nearest kept), into `buffers.out`.
pub(crate) fn build_into<'b>(
    buffers: &'b mut ParticleBuffers,
    src: &ParticleSources<'_>,
) -> &'b [ParticleRaw] {
    let ParticleSources {
        state,
        time,
        ship_smoke,
        ships,
        extra,
        density,
        camera,
        lighting,
        sea_level,
        view,
        lens_reach,
    } = *src;
    let ParticleBuffers {
        particles,
        lights,
        group,
        occluders,
        packed,
        order,
        out,
        lens_spray: spray_at_lens,
    } = buffers;
    particles.clear();
    lights.clear();
    group.clear();
    *spray_at_lens = 0.0;
    let wind = horizontal(state.wind);
    let sun = lighting.direction_to_sun.try_normalize().unwrap_or(Vec3::Y);
    let sky = match lighting.background {
        Background::Sky(sky) => Some(sky),
        Background::Color(_) => None,
    };
    // `spray`: the lens reach of the group's spray.
    let mut flush = |group: &mut Vec<Particle>,
                     particles: &mut Vec<Particle>,
                     (spray, rate): (f32, f32)| {
        if group.is_empty() {
            return;
        }
        // Out of the view: not drawn, so not lit either (each group shadows only itself).
        if view.is_some_and(|v| !group_in_view(group, camera, v)) {
            group.clear();
            return;
        }
        *spray_at_lens += rate * lens_spray(group, camera, (lens_reach.droplets, spray), density);
        // Aerial perspective once per group, at its centre (a group spans far less than
        // its distance, where the haze matters).
        let centre = group.iter().map(|p| p.pos).sum::<Vec3>() / group.len() as f32;
        let rel = centre - camera;
        let dist = rel.length();
        let (inscatter, through) = match &sky {
            Some(sky) if dist > 1.0 && dist.is_finite() => {
                crate::sky::aerial(camera.y, rel / dist, dist, sun, sky)
            }
            _ => (Vec3::ZERO, Vec3::ONE),
        };
        group_light(group, sun, occluders, |sun_t, sky_v| {
            lights.push((sun_t, sky_v, inscatter, through));
        });
        particles.append(group);
    };
    for e in &state.points {
        if e.age > e.kind.duration() * e.strength.cbrt().max(1.0) {
            continue;
        }
        match e.kind {
            // A torpedo's column (strength above 1) is a dense white sheet: more spray the
            // stronger it is (the data's torpedo explosion throws 350 white spray puffs).
            PointEffectKind::WaterColumn => water_column(
                e,
                45.0,
                [
                    scaled(80, density * e.strength.max(1.0).powf(0.66)),
                    scaled(24, density),
                    scaled(24, density),
                ],
                wind,
                &state.splash,
                group,
            ),
            PointEffectKind::ShellSplash => water_column(
                e,
                18.0,
                [scaled(32, density), scaled(8, density), scaled(10, density)],
                wind,
                &state.splash,
                group,
            ),
            PointEffectKind::Explosion => explosion(e, density, wind, group),
            PointEffectKind::UnderwaterBlast => {
                underwater_blast(e, density, sea_level, group);
            }
            PointEffectKind::Dome => dome(e, density, wind, group),
            // No particles: it whites out the view (`flash_veil`).
            PointEffectKind::Flash => {}
            PointEffectKind::Data(id) => {
                if let Some(fx) = state.data.get(id) {
                    super::data_effect::emit(
                        &state.data,
                        fx,
                        super::data_effect::DataEmit {
                            origin: e.position,
                            age: e.age,
                            scale: e.strength,
                            rotation: glam::Quat::IDENTITY,
                            seed: e.seed,
                            density,
                            wind,
                            ceiling: sea_level,
                        },
                        group,
                    );
                }
            }
        }
        let r = &lens_reach;
        let reach = match e.kind {
            PointEffectKind::WaterColumn => (r.column, r.rate[1]),
            PointEffectKind::Dome => (r.dome, r.rate[2]),
            PointEffectKind::ShellSplash => (r.splash, r.rate[3]),
            _ => (r.spray, r.rate[4]),
        };
        flush(group, particles, reach);
    }
    // Fires close together share their smoke ([`smoke_shares`]): the burning oil's and
    // sites' first, then the ships' own, in the order drawn below.
    let fires: Vec<Vec3> = state
        .smoke
        .iter()
        .chain(ship_smoke)
        .filter(|s| s.kind == SmokeKind::Fire)
        .map(|s| s.position)
        .chain(ships.iter().filter_map(|src| match *src {
            ShipParticles::Fire { position, .. } => Some(position),
            _ => None,
        }))
        .collect();
    let shares = smoke_shares(&fires);
    let mut share = shares.iter().copied();
    for s in state.smoke.iter().chain(ship_smoke) {
        // A fire (burning oil on the sea) plays the data's big fire where it has one.
        let data = s.kind == SmokeKind::Fire && {
            let k = share.next().unwrap_or(1.0);
            data_fire(
                s,
                s.size,
                true,
                (time, &state.data),
                density,
                wind,
                k,
                group,
            )
        };
        if !data {
            smoke(s, &state.funnel, time, density, wind, group);
        }
        flush(group, particles, (lens_reach.spray, lens_reach.rate[4]));
    }
    for src in ships {
        let k = match src {
            ShipParticles::Fire { .. } => share.next().unwrap_or(1.0),
            _ => 1.0,
        };
        ship_particles(src, (time, &state.data), density, wind, k, group);
        flush(group, particles, (lens_reach.spray, lens_reach.rate[4]));
    }
    for g in extra {
        group.extend_from_slice(g);
        flush(group, particles, (lens_reach.spray, lens_reach.rate[4]));
    }
    packed.clear();
    packed.extend(
        particles
            .iter()
            .zip(lights.iter())
            .filter(|(p, _)| p.opacity > 1e-3 && p.size > 0.0 && p.pos.is_finite())
            .map(|(p, &(sun_t, sky_v, inscatter, through))| ParticleRaw {
                center_size: p.pos.extend(p.size).to_array(),
                albedo_opacity: p.albedo.extend(p.opacity.min(1.0)).to_array(),
                emissive_rotation: p.emissive.extend(p.rotation).to_array(),
                through_layer: through.extend(p.layer.index()).to_array(),
                inscatter_soft: inscatter.extend(0.35 * p.size).to_array(),
                light: [sun_t, sky_v, p.forward, p.occlusion],
                streak: p.streak.extend(p.edge_fade).to_array(),
                sheet: p.sheet.extend(0.0).to_array(),
            }),
    );
    order.clear();
    order.extend(packed.iter().enumerate().map(|(k, raw)| {
        let pos = Vec3::from_slice(&raw.center_size[..3]);
        (pos.distance(camera), k as u32)
    }));
    // (Equal distances keep their generation order.)
    let near_first = |a: &(f32, u32), b: &(f32, u32)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1));
    if order.len() > MAX_PARTICLES {
        order.select_nth_unstable_by(MAX_PARTICLES, near_first);
        order.truncate(MAX_PARTICLES);
    }
    // Back to front.
    order.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    out.clear();
    out.extend(order.iter().map(|&(_, k)| packed[k as usize]));
    out
}

/// Horizontal (x, z) of a vector (tests).
#[cfg(test)]
fn xz(v: Vec3) -> glam::Vec2 {
    glam::Vec2::new(v.x, v.z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Lighting;
    use crate::sky::{SkyDesc, sun_direction};

    /// A slick's spots: a flat dark bitmap, 4 a second, each living 20 s, from a 10 s run.
    fn slick_effects(slick: bool) -> super::super::data_effect::DataEffects {
        use super::super::data_effect::{DataBitmap, DataEffect, DataEffectId, DataEmitter};
        super::super::data_effect::DataEffects {
            effects: vec![DataEffect {
                emitters: vec![DataEmitter {
                    life: 10.0,
                    radius: 5.0,
                    bitmaps: vec![DataBitmap {
                        flat: true,
                        max: 5,
                        life: 20.0,
                        rate: 4.0,
                        size: 40.0,
                        direction: Vec3::Y,
                        opacity: 0.8,
                        colours: vec![(0.0, Vec3::splat(0.01))],
                        wind: 1.0,
                        ..DataBitmap::default()
                    }],
                    ..DataEmitter::default()
                }],
                under_water: false,
            }],
            layers: Vec::new(),
            slick: slick.then_some(DataEffectId(0)),
            ship_fire: Default::default(),
        }
    }

    fn spots(data: &super::super::data_effect::DataEffects, age: f32, fed: f32) -> Vec<Particle> {
        let mut out = Vec::new();
        ship_particles(
            &ShipParticles::OilSpots {
                origin: Vec3::new(100.0, 0.0, 0.0),
                age,
                fed,
                drift: Vec3::new(0.1, 0.0, 0.0),
                scale: 1.0,
                seed: 7,
            },
            (0.0, data),
            1.0,
            Vec3::ZERO,
            1.0,
            &mut out,
        );
        out
    }

    #[test]
    fn a_slick_lays_the_data_spots_flat_while_it_is_fed() {
        let data = slick_effects(true);
        let young = spots(&data, 5.0, f32::INFINITY);
        assert!(!young.is_empty() && young.len() <= 5, "{}", young.len());
        assert!(
            young
                .iter()
                .all(|p| p.sheet != Vec3::ZERO && p.albedo.x < 0.05)
        );
        // Fed on: a later run lays spots again; past its feeding and the last spot's life,
        // nothing.
        assert!(!spots(&data, 95.0, f32::INFINITY).is_empty());
        assert!(spots(&data, 95.0, 30.0).is_empty());
        // Without the data's slick effect only the sea's film is drawn.
        assert!(spots(&slick_effects(false), 5.0, f32::INFINITY).is_empty());
    }

    fn state(points: Vec<PointEffect>, smoke: Vec<SmokeEmitter>, time: f64) -> EffectsState {
        EffectsState {
            time,
            wind: Vec3::new(5.0, 0.0, 0.0),
            wakes: Vec::new(),
            points,
            smoke,
            funnel: FunnelSmokeLook::default(),
            splash: SplashLook::default(),
            data: Default::default(),
            hull: Default::default(),
        }
    }

    fn funnel() -> SmokeEmitter {
        SmokeEmitter {
            position: Vec3::new(0.0, 20.0, 0.0),
            velocity: Vec3::new(0.0, 0.0, -6.0),
            size: 3.0,
            density: 0.6,
            kind: SmokeKind::Funnel,
            seed: 3,
            out_for: 0.0,
        }
    }

    fn column(age: f32) -> PointEffect {
        PointEffect {
            kind: PointEffectKind::WaterColumn,
            position: Vec3::new(0.0, 0.0, -300.0),
            age,
            strength: 1.0,
            seed: 9,
        }
    }

    #[test]
    fn groups_out_of_view_are_left_out_and_the_rest_drawn_as_before() {
        // A column ahead of the camera and one behind it: looking ahead, the build keeps
        // exactly the particles the full build has of the column ahead.
        let light = Lighting::daylight(sun_direction(120.0, 30.0), SkyDesc::default());
        let behind = PointEffect {
            position: Vec3::new(0.0, 0.0, 400.0),
            seed: 4,
            ..column(2.0)
        };
        let s = state(vec![column(2.0), behind], Vec::new(), 1234.5);
        let eye = Vec3::new(0.0, 10.0, 50.0);
        let camera =
            crate::camera::Camera::look_at(eye, Vec3::new(0.0, 10.0, -300.0), 0.8, 0.5, 1e5);
        let frustum = crate::cull::Frustum::from_matrix(camera.view_projection(16.0 / 9.0));
        let run = |view| {
            let mut buffers = ParticleBuffers::default();
            build_into(
                &mut buffers,
                &ParticleSources {
                    state: &s,
                    time: s.time,
                    ship_smoke: &[],
                    ships: &[],
                    extra: &[],
                    density: 1.0,
                    camera: eye,
                    lighting: &light,
                    sea_level: None,
                    view,
                    lens_reach: LensSprayReach::DEFAULT,
                },
            );
            buffers.out
        };
        let (all, seen) = (run(None), run(Some(&frustum)));
        let ahead: Vec<ParticleRaw> = all
            .iter()
            .filter(|p| p.center_size[2] < 0.0)
            .copied()
            .collect();
        assert!(!ahead.is_empty() && ahead.len() < all.len());
        assert_eq!(seen, ahead);
    }

    #[test]
    fn particles_are_deterministic_and_sorted() {
        let light = Lighting::daylight(sun_direction(120.0, 30.0), SkyDesc::default());
        let s = state(vec![column(2.0)], vec![funnel()], 1234.5);
        let a = build(
            &s,
            s.time,
            &[],
            &[],
            1.0,
            Vec3::new(0.0, 10.0, 50.0),
            &light,
        );
        let b = build(
            &s,
            s.time,
            &[],
            &[],
            1.0,
            Vec3::new(0.0, 10.0, 50.0),
            &light,
        );
        assert!(!a.is_empty());
        assert_eq!(a, b);
        let cam = Vec3::new(0.0, 10.0, 50.0);
        let d: Vec<f32> = a
            .iter()
            .map(|p| Vec3::from_slice(&p.center_size[..3]).distance(cam))
            .collect();
        assert!(d.windows(2).all(|w| w[0] >= w[1]), "back to front");
        // Fewer with a lower density.
        assert!(build(&s, s.time, &[], &[], 0.3, cam, &light).len() < a.len());
    }

    #[test]
    fn column_rises_then_ends() {
        let light = Lighting::daylight(sun_direction(120.0, 30.0), SkyDesc::default());
        let cam = Vec3::new(0.0, 10.0, 0.0);
        let top = |age| {
            build(
                &state(vec![column(age)], vec![], 0.0),
                0.0,
                &[],
                &[],
                1.0,
                cam,
                &light,
            )
            .iter()
            .map(|p| p.center_size[1])
            .fold(0.0f32, f32::max)
        };
        assert!(top(0.5) < top(2.5), "{} {}", top(0.5), top(2.5));
        assert!(top(2.5) > 25.0 && top(2.5) < 70.0, "{}", top(2.5));
        assert!(
            build(
                &state(vec![column(30.0)], vec![], 0.0),
                0.0,
                &[],
                &[],
                1.0,
                cam,
                &light
            )
            .is_empty()
        );
    }

    /// The curtain's puffs of a torpedo hit (strength 2.5, the game's) at `age`.
    fn curtain_at(age: f32) -> Vec<Particle> {
        let e = PointEffect {
            strength: 2.5,
            ..column(age)
        };
        let mut out = Vec::new();
        curtain(&e, 45.0 * 2.5f32.cbrt(), 147, Vec3::ZERO, &mut out);
        out.retain(|p| p.opacity > 0.05);
        out
    }

    #[test]
    fn a_torpedo_curtain_stands_tall_and_wide_then_falls_within_four_seconds() {
        // Observed: low at the hit, a fan above the masts 2 s later, a white wall hiding
        // the hull, gone 3–4 s after the hit.
        let height = 45.0 * 2.5f32.cbrt();
        let top = |age| {
            curtain_at(age)
                .iter()
                .map(|p| p.pos.y + 0.5 * p.size)
                .fold(0.0f32, f32::max)
        };
        assert!(top(0.2) < 0.6 * height, "{} at 0.2 s", top(0.2));
        assert!(top(1.0) > 0.75 * height, "{} at 1 s", top(1.0));
        assert!(top(2.0) > 0.85 * height, "{} at 2 s", top(2.0));
        // It stands as one wall from the sea up: puffs in every fifth of its height.
        let wall = curtain_at(1.5);
        for band in 0..5 {
            let (lo, hi) = (band as f32 * 0.2 * height, (band + 1) as f32 * 0.2 * height);
            assert!(
                wall.iter().any(|p| (lo..hi).contains(&p.pos.y)),
                "nothing between {lo} and {hi} m"
            );
        }
        // About 30 m across at the top (half of the three columns' 60 m observed).
        let spread = wall
            .iter()
            .map(|p| p.pos.x.abs().max((p.pos.z + 300.0).abs()))
            .fold(0.0f32, f32::max);
        assert!((12.0..30.0).contains(&spread), "{spread} m");
        // White and opaque while it stands; gone by 4 s.
        assert!(wall.iter().all(|p| p.albedo.min_element() > 0.9));
        assert!(curtain_at(4.0).is_empty(), "{} left", curtain_at(4.0).len());
    }

    #[test]
    fn a_fireball_burns_orange_for_seconds() {
        // A white core within a fraction of a second, then orange, cooling over seconds.
        assert!(fireball_heat(0.0, 1.0) > 0.99);
        let orange = fireball_heat(1.0, 1.0);
        assert!((0.2..0.45).contains(&orange), "{orange}");
        let c = fire_color(orange);
        assert!(c.y < 0.6 * c.x && c.z < 0.25, "{c:?}");
        assert!(fireball_heat(4.0, 1.0) < 0.1);
        let e = PointEffect {
            kind: PointEffectKind::Explosion,
            position: Vec3::ZERO,
            age: 2.5,
            strength: 1.2,
            seed: 3,
        };
        let mut out = Vec::new();
        explosion(&e, 1.0, Vec3::ZERO, &mut out);
        let glowing: Vec<_> = out
            .iter()
            .filter(|p| p.emissive.x > 0.3 && p.opacity > 0.3)
            .collect();
        assert!(!glowing.is_empty(), "no fire at 2.5 s");
        // A ball of a few metres to a deck house across, not one filling the optic.
        let size = glowing.iter().map(|p| p.size).fold(0.0f32, f32::max);
        assert!((4.0..15.0).contains(&size), "{size} m");
    }

    #[test]
    fn a_flash_whites_out_an_optic_trained_on_it_not_a_wide_view() {
        let flash = |age| PointEffect {
            kind: PointEffectKind::Flash,
            position: Vec3::new(0.0, 5.0, -560.0),
            age,
            strength: 1.0,
            seed: 1,
        };
        let eye = Vec3::new(0.0, 5.0, 0.0);
        let at = Vec3::new(0.0, 5.0, -560.0);
        let optic = crate::camera::Camera::look_at(eye, at, 0.26, 1.0, 1e4);
        let bridge = crate::camera::Camera::look_at(eye, at, 1.05, 1.0, 1e4);
        let away = crate::camera::Camera::look_at(eye, Vec3::new(0.0, 5.0, 560.0), 0.26, 1.0, 1e4);
        let ev = |age, cam: &crate::camera::Camera| flash_overexposure(&[flash(age)], cam);
        // Full in the optic over its hold (observed: white at 4.5 s), then gone.
        assert!(
            ev(1.0, &optic) > 2.0 && ev(4.5, &optic) > 2.0,
            "{}",
            ev(1.0, &optic)
        );
        assert!(ev(0.0, &optic) < 0.01 && ev(FLASH_GONE, &optic) < 0.01);
        assert!(ev(1.0, &bridge) < 0.5, "{}", ev(1.0, &bridge));
        assert!(ev(1.0, &away) == 0.0);
        // Other effects never white out the view.
        let column = [column(1.0)];
        assert_eq!(flash_overexposure(&column, &optic), 0.0);
    }

    #[test]
    fn a_blast_under_water_stays_there_and_lights_the_sea_only_when_shallow() {
        let blast = |depth: f32, age: f32| {
            let e = PointEffect {
                kind: PointEffectKind::UnderwaterBlast,
                position: Vec3::new(10.0, 2.0 - depth, -50.0),
                age,
                strength: 0.5,
                seed: 4,
            };
            let mut out = Vec::new();
            underwater_blast(&e, 1.0, Some(2.0), &mut out);
            out
        };
        let glowing =
            |ps: &[Particle]| ps.iter().filter(|p| p.emissive.max_element() > 0.0).count();
        for depth in [10.0, 40.0, 120.0] {
            for age in [0.02, 0.5, 2.0, 6.0, 12.0] {
                let ps = blast(depth, age);
                // Nothing above the sea but the lit patch (a flat sheet on it), and no fire.
                for p in &ps {
                    let sheet = p.sheet != Vec3::ZERO;
                    assert!(
                        sheet || p.pos.y + 0.5 * p.size <= 2.0 + 1e-3,
                        "{depth} m, {age} s"
                    );
                    assert!(p.layer != SpriteLayer::Flame);
                }
                if age > 0.4 {
                    assert_eq!(glowing(&ps), 0, "the flash is brief");
                }
            }
            // The flash: at the blast, plus a patch on the sea when shallow.
            let first = blast(depth, 0.02);
            let patch = first.iter().find(|p| p.sheet != Vec3::ZERO);
            assert_eq!(patch.is_some(), depth < BLAST_PATCH_DEPTH, "{depth} m");
            if let Some(p) = patch {
                assert!((p.pos.y - 2.5).abs() < 1e-4);
            }
        }
        // The patch dims with depth.
        let patch = |d| {
            blast(d, 0.02)
                .into_iter()
                .find(|p| p.sheet != Vec3::ZERO)
                .unwrap()
                .emissive
                .y
        };
        assert!(patch(10.0) > 3.0 * patch(40.0));
        // Bubbles have risen after a few seconds.
        let mean_y = |ps: &[Particle]| ps.iter().map(|p| p.pos.y).sum::<f32>() / ps.len() as f32;
        assert!(mean_y(&blast(40.0, 6.0)) > mean_y(&blast(40.0, 1.0)) + 3.0);
    }

    #[test]
    fn a_dome_rises_and_slumps_on_the_sea() {
        let top = |age: f32| {
            let e = PointEffect {
                kind: PointEffectKind::Dome,
                position: Vec3::ZERO,
                age,
                strength: 0.5,
                seed: 4,
            };
            let mut out = Vec::new();
            dome(&e, 1.0, Vec3::ZERO, &mut out);
            out.iter().map(|p| p.pos.y).fold(0.0, f32::max)
        };
        assert!(top(0.6) > 6.0, "{}", top(0.6));
        assert!(top(4.0) < 3.0, "{}", top(4.0));
    }

    #[test]
    fn smoke_trails_downwind_and_is_stable_over_time() {
        let light = Lighting::daylight(sun_direction(120.0, 30.0), SkyDesc::default());
        let cam = Vec3::new(0.0, 10.0, 200.0);
        let at = |t| {
            build(
                &state(vec![], vec![funnel()], t),
                t,
                &[],
                &[],
                1.0,
                cam,
                &light,
            )
        };
        let p = at(100.0);
        // Old puffs are downwind (+x) and behind the ship (it moves towards −z).
        let far = p
            .iter()
            .map(|p| Vec3::from_slice(&p.center_size[..3]))
            .max_by(|a, b| xz(*a).length().total_cmp(&xz(*b).length()))
            .unwrap();
        assert!(far.x > 20.0 && far.z > 20.0, "{far}");
        // A puff keeps its identity: half an interval later the plume changes only a little.
        let q = at(100.05);
        assert!(p.len().abs_diff(q.len()) <= 2, "{} {}", p.len(), q.len());
    }

    #[test]
    fn funnel_smoke_is_a_thin_short_wisp() {
        // The data's look: faint puffs that live about 8 s (FunnelSmokeLook::default).
        let s = state(vec![], vec![funnel()], 100.0);
        let mut out = Vec::new();
        smoke(&s.smoke[0], &s.funnel, s.time, 1.0, s.wind, &mut out);
        assert!(!out.is_empty());
        let most = out.iter().map(|p| p.opacity).fold(0.0, f32::max);
        assert!(most < 0.5, "{most}");
        // Gone within the ship's and the wind's travel over a life (6 + 5 m/s × 8.4 s × 1.1).
        let reach = out
            .iter()
            .map(|p| xz(p.pos - s.smoke[0].position).length())
            .fold(0.0, f32::max);
        assert!(reach < 11.0 * 8.4 * 1.15, "{reach}");
        // Born about a funnel wide.
        let smallest = out.iter().map(|p| p.size).fold(f32::INFINITY, f32::min);
        assert!(smallest < 1.3 * s.smoke[0].size, "{smallest}");
    }

    #[test]
    fn fire_smoke_is_a_rising_thinning_column() {
        let light = Lighting::daylight(sun_direction(120.0, 30.0), SkyDesc::default());
        let cam = Vec3::new(0.0, 10.0, 400.0);
        let fire = SmokeEmitter {
            position: Vec3::ZERO,
            velocity: Vec3::ZERO,
            size: 6.0,
            density: 1.0,
            kind: SmokeKind::Fire,
            seed: 7,
            out_for: 0.0,
        };
        let p = build(
            &state(vec![], vec![fire], 200.0),
            200.0,
            &[],
            &[],
            1.0,
            cam,
            &light,
        );
        let smoke: Vec<_> = p
            .iter()
            .filter(|p| p.albedo_opacity[0] < 0.1 && p.center_size[1] > 10.0)
            .collect();
        let top = smoke
            .iter()
            .max_by(|a, b| a.center_size[1].total_cmp(&b.center_size[1]))
            .unwrap();
        let low = smoke
            .iter()
            .min_by(|a, b| a.center_size[1].total_cmp(&b.center_size[1]))
            .unwrap();
        // Climbs far above the old 60 m ceiling, stays narrower than tall, thins as it goes.
        assert!(top.center_size[1] > 120.0, "{:?}", top.center_size);
        assert!(
            top.center_size[3] < 0.5 * top.center_size[1],
            "{:?}",
            top.center_size
        );
        assert!(top.albedo_opacity[3] < 0.2 * low.albedo_opacity[3].max(0.05));
        // Downwind (+x).
        assert!(top.center_size[0] > 100.0, "{:?}", top.center_size);
    }

    #[test]
    fn self_shadow_darkens_the_far_side() {
        let mut a = Particle::new(Vec3::ZERO, 10.0, SpriteLayer::Puff);
        a.extinction = 1.0;
        let b = Particle {
            pos: Vec3::new(0.0, 4.0, 0.0),
            ..a
        };
        let mut l = Vec::new();
        group_light(&[a, b], Vec3::Y, &mut Occluders::default(), |s, k| {
            l.push((s, k))
        });
        assert!(l[0].0 < 0.5 && (l[1].0 - 1.0).abs() < 1e-6, "{l:?}");
    }

    #[test]
    fn spray_near_the_eye_counts_at_the_lens() {
        let eye = Vec3::new(0.0, 5.0, 0.0);
        let at = |d: f32, layer| {
            let mut p = Particle::new(eye + Vec3::new(0.0, 0.0, -d), 0.0, layer);
            p.opacity = 1.0;
            p
        };
        let reach = (2.0, 10.0);
        // An opaque droplet at the eye counts 1, half its reach away a half.
        assert!(
            (lens_spray(&[at(0.0, SpriteLayer::Droplets)], eye, reach, 1.0) - 1.0).abs() < 1e-6
        );
        assert!(
            (lens_spray(&[at(1.0, SpriteLayer::Droplets)], eye, reach, 1.0) - 0.5).abs() < 1e-6
        );
        // Spray reaches farther; smoke, beyond the reach and sheets on the sea do not count.
        assert!((lens_spray(&[at(5.0, SpriteLayer::Spray)], eye, reach, 1.0) - 0.5).abs() < 1e-6);
        assert_eq!(
            lens_spray(&[at(0.0, SpriteLayer::Puff)], eye, reach, 1.0),
            0.0
        );
        assert_eq!(
            lens_spray(&[at(3.0, SpriteLayer::Droplets)], eye, reach, 1.0),
            0.0
        );
        let mut sheet = at(0.0, SpriteLayer::Spray);
        sheet.sheet = Vec3::X;
        assert_eq!(lens_spray(&[sheet], eye, reach, 1.0), 0.0);
        // Per unit of density: half the particles at half the density count the same.
        let two = [at(0.0, SpriteLayer::Spray), at(0.0, SpriteLayer::Spray)];
        assert_eq!(
            lens_spray(&two, eye, reach, 1.0),
            lens_spray(&two[..1], eye, reach, 0.5)
        );
    }

    #[test]
    fn emitted_slots_are_unique_and_young_first_last() {
        let v: Vec<_> = emitted(10.25, 0.5, 4.0, 20).collect();
        assert!(v.iter().all(|&(_, a)| (0.0..=4.0).contains(&a)));
        assert!(v.windows(2).all(|w| w[0].1 > w[1].1 && w[0].0 < w[1].0));
        assert_eq!(v.last().unwrap().1, 0.25);
    }
}
