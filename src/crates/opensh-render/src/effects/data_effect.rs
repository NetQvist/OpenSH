//! Particle effects described by the data's generators (`documentation/rendering/effects/particles.md`,
//! "Effects from the data"): the game hands the renderer once, at load, a list of
//! [`DataEffect`]s (each the generators of one particle-library effect, converted to metres
//! and seconds by `opensh_app::data_effects`) and their sprite textures
//! ([`crate::Renderer::set_data_effects`]); a [`super::PointEffect`] of kind
//! [`super::PointEffectKind::Data`], a combat burst or a muzzle flash then names one by its
//! [`DataEffectId`].
//!
//! Stateless like every effect here: each particle is a seeded function of the effect's age.
//! A generator of life `L` emits `rate × Creation.OverLife(t / L)` particles a second over
//! `[0, L]` (once: a point effect does not repeat); particle `i` is born where the running
//! sum of that rate passes `i + ½`, starts on the emission disc and flies along its
//! direction within the emission cone, its speed scaled by `Velocity.OverLife`, pulled by
//! `Weight × g × Weight.OverLife`, drifting with the wind × `WindCoef`; its size, opacity
//! and colour follow their curves over its own life.

use glam::{Quat, Vec3};

use super::particles::{G, Particle};
use super::rand3;
use super::sprites::SpriteLayer;

/// A registered data effect ([`crate::Renderer::set_data_effects`]): its index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DataEffectId(pub u16);

/// Most sprite textures the data effects may bring (the extra layers of the sprite array).
pub const DATA_SPRITES: usize = 40;

/// Radiance an additive data sprite adds per unit of its colour × opacity. *Our choice*
/// (the data adds the display colour; a flash about as bright as the lightning's sprite,
/// `opensh_app::storm::FLASH_SPRITE_RADIANCE`).
pub const ADDITIVE_RADIANCE: f32 = 3.0;

/// Most particles one bitmap of one effect makes (before the density setting).
pub const MAX_PER_BITMAP: u32 = 400;

/// Seconds a data effect lasts at most (its generators' lives plus their particles'), the
/// cap of [`DataEffect::duration`].
pub const MAX_DURATION: f32 = 60.0;
/// A flat sprite's soft-depth size (m): it fades into the sea within a few decimetres.
const FLAT_SOFT: f32 = 1.0;
/// How far above the mean sea a flat sprite lies (m; *our choice*, as the blast's lit patch).
const FLAT_LIFT: f32 = 0.5;

/// A curve over a share of a life: `(share, factor)` keys rising in the share. Empty = 1.
pub type Keys = Vec<[f32; 2]>;

/// The factor of `keys` at share `t` (1 without keys; the end keys' beyond them).
pub fn curve_at(keys: &[[f32; 2]], t: f32) -> f32 {
    match keys.len() {
        0 => 1.0,
        _ if t <= keys[0][0] => keys[0][1],
        n if t >= keys[n - 1][0] => keys[n - 1][1],
        _ => keys
            .windows(2)
            .find(|w| t <= w[1][0])
            .map_or(keys[keys.len() - 1][1], |w| {
                let span = (w[1][0] - w[0][0]).max(1e-6);
                w[0][1] + (w[1][1] - w[0][1]) * (t - w[0][0]) / span
            }),
    }
}

/// The mean of `keys` over `[0, t]` (numerically, 8 steps; 1 without keys).
fn curve_mean(keys: &[[f32; 2]], t: f32) -> f32 {
    if keys.is_empty() || t <= 0.0 {
        return curve_at(keys, 0.0);
    }
    let n = 8;
    (0..n)
        .map(|k| curve_at(keys, t * (k as f32 + 0.5) / n as f32))
        .sum::<f32>()
        / n as f32
}

/// One bitmap (sprite) of a data emitter: metres, seconds, linear colours.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DataBitmap {
    /// Index of its texture among the sprites handed over with the effects (`None`: a
    /// procedural puff, or glow when additive).
    pub sprite: Option<u16>,
    /// Added (fire, flashes) rather than blended by its coverage.
    pub additive: bool,
    /// Lies flat on the sea (`Alignement` 2: the rings and white patches) rather than
    /// facing the camera.
    pub flat: bool,
    /// Most alive at once (`MaxParticles`; 0: no cap).
    pub max: u32,
    /// Life (s) and its ± variation.
    pub life: f32,
    pub life_variation: f32,
    /// Particles a second and its factor over the generator's life.
    pub rate: f32,
    pub rate_curve: Keys,
    /// Diameter (m), its ± variation and its factor over the life.
    pub size: f32,
    pub size_variation: f32,
    pub size_curve: Keys,
    /// Start direction (unit, render frame), speed (m/s), ± variation and factor over life.
    pub direction: Vec3,
    pub speed: f32,
    pub speed_variation: f32,
    pub speed_curve: Keys,
    /// Share of gravity (negative: rising) and its factor over the life.
    pub weight: f32,
    pub weight_curve: Keys,
    /// Opacity, ± variation and factor over the life.
    pub opacity: f32,
    pub opacity_variation: f32,
    pub opacity_curve: Keys,
    /// Colour keys over the life: share and linear colour (empty: white).
    pub colours: Vec<(f32, Vec3)>,
    /// How much the wind carries it.
    pub wind: f32,
    /// ± spread of the start rotation (radians).
    pub spin_variation: f32,
    /// Seconds after the generator's start it begins.
    pub start: f32,
}

impl DataBitmap {
    /// The colour at share `t` of the life (linear; white without keys).
    pub fn colour_at(&self, t: f32) -> Vec3 {
        let k = &self.colours;
        match k.len() {
            0 => Vec3::ONE,
            1 => k[0].1,
            _ if t <= k[0].0 => k[0].1,
            _ => k
                .windows(2)
                .find(|w| t <= w[1].0)
                .map_or(k[k.len() - 1].1, |w| {
                    let s = ((t - w[0].0) / (w[1].0 - w[0].0).max(1e-6)).clamp(0.0, 1.0);
                    w[0].1.lerp(w[1].1, s)
                }),
        }
    }

    fn ok(&self) -> bool {
        let curves = [
            &self.rate_curve,
            &self.size_curve,
            &self.speed_curve,
            &self.weight_curve,
            &self.opacity_curve,
        ];
        [
            self.life,
            self.life_variation,
            self.rate,
            self.size,
            self.size_variation,
            self.speed,
            self.speed_variation,
            self.weight,
            self.opacity,
            self.opacity_variation,
            self.wind,
            self.spin_variation,
            self.start,
        ]
        .iter()
        .all(|v| v.is_finite())
            && self.direction.is_finite()
            && curves
                .iter()
                .all(|c| c.iter().all(|k| k[0].is_finite() && k[1].is_finite()))
            && self
                .colours
                .iter()
                .all(|(t, c)| t.is_finite() && c.is_finite())
            && self.life > 0.0
            && self.rate > 0.0
            && self.size > 0.0
    }
}

/// One generator of a data effect.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DataEmitter {
    /// Offset from the effect's point (m, render frame).
    pub offset: Vec3,
    /// The generator's life (s): it emits over `[0, life]`.
    pub life: f32,
    /// Radius of the emission disc (m) and the half-angle of the emission cone (radians).
    pub radius: f32,
    pub cone: f32,
    pub bitmaps: Vec<DataBitmap>,
}

/// The generators of one effect of the data.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DataEffect {
    pub emitters: Vec<DataEmitter>,
    /// Seen under water only (the data's `VisibleUnderWater`): no particle rises out of
    /// the sea ([`DataEmit::ceiling`]).
    pub under_water: bool,
}

impl DataEffect {
    /// Keeps the usable emitters and bitmaps (finite values, a positive rate, life and
    /// size).
    pub fn sanitized(mut self) -> Self {
        for e in &mut self.emitters {
            e.bitmaps.retain(DataBitmap::ok);
            if !(e.life.is_finite() && e.life > 0.0) {
                e.life = 1.0;
            }
            if !(e.radius.is_finite() && e.cone.is_finite() && e.offset.is_finite()) {
                e.bitmaps.clear();
            }
        }
        self.emitters.retain(|e| !e.bitmaps.is_empty());
        self
    }

    /// Seconds until the last particle is gone (at most [`MAX_DURATION`]).
    pub fn duration(&self) -> f32 {
        self.full_duration().min(MAX_DURATION)
    }

    /// Seconds until the last particle is gone, uncapped (the slick's long-lived spots).
    pub fn full_duration(&self) -> f32 {
        self.emitters
            .iter()
            .flat_map(|e| {
                e.bitmaps
                    .iter()
                    .map(move |b| e.life + b.start + b.life + b.life_variation)
            })
            .fold(0.0, f32::max)
    }
}

/// The data effects and the sprite layers of their textures, kept by the renderer.
#[derive(Debug, Clone, Default)]
pub(crate) struct DataEffects {
    pub effects: Vec<DataEffect>,
    /// Sprite-array layer of each texture handed over (index = `DataBitmap::sprite`).
    pub layers: Vec<SpriteLayer>,
    /// The effect drawn on oil slicks ([`crate::Renderer::set_slick_effect`]).
    pub slick: Option<DataEffectId>,
}

impl DataEffects {
    pub fn get(&self, id: DataEffectId) -> Option<&DataEffect> {
        self.effects.get(usize::from(id.0))
    }

    fn layer(&self, b: &DataBitmap) -> SpriteLayer {
        b.sprite
            .and_then(|s| self.layers.get(usize::from(s)).copied())
            .unwrap_or(if b.additive {
                SpriteLayer::Glow
            } else {
                SpriteLayer::Puff
            })
    }
}

/// The birth times of a bitmap's particles over its generator's life (s after the
/// generator's start), at most `cap`.
fn births(life: f32, b: &DataBitmap, cap: u32, out: &mut Vec<f32>) {
    out.clear();
    let steps = 64;
    let dt = life / steps as f32;
    let mut sum = 0.0;
    let mut next = 0.5;
    for k in 0..steps {
        let t0 = k as f32 * dt;
        let r0 = b.rate * curve_at(&b.rate_curve, t0 / life).max(0.0);
        let r1 = b.rate * curve_at(&b.rate_curve, (t0 + dt) / life).max(0.0);
        let add = 0.5 * (r0 + r1) * dt;
        while sum + add >= next && (out.len() as u32) < cap {
            let f = if add > 0.0 { (next - sum) / add } else { 0.0 };
            out.push(t0 + f * dt);
            next += 1.0;
        }
        sum += add;
        if out.len() as u32 >= cap {
            break;
        }
    }
    // A rate too low to reach half a particle (the data's one-off sprites, rate 0.01 with
    // one allowed): one at the start.
    if out.is_empty() && b.max >= 1 && sum > 0.0 {
        out.push(0.0);
    }
}

/// Unit vector within `cone` radians of `dir`.
fn in_cone(dir: Vec3, cone: f32, u: f32, v: f32) -> Vec3 {
    let dir = dir.try_normalize().unwrap_or(Vec3::Y);
    if cone <= 1e-4 {
        return dir;
    }
    let cos_t = 1.0 - u * (1.0 - cone.min(std::f32::consts::PI).cos());
    let sin_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
    let phi = std::f32::consts::TAU * v;
    let a = dir.any_orthonormal_vector();
    let b = dir.cross(a);
    (dir * cos_t + (a * phi.cos() + b * phi.sin()) * sin_t).normalize_or(dir)
}

/// What a data effect needs of its frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DataEmit {
    /// Where the effect stands (render frame).
    pub origin: Vec3,
    /// Seconds since it started.
    pub age: f32,
    /// Size factor (1: the data's).
    pub scale: f32,
    /// Turns the effect's frame (its offsets and directions; identity: as the data has
    /// it, +Y up, −Z the forward of what carries it).
    pub rotation: Quat,
    pub seed: u32,
    /// Particle density setting.
    pub density: f32,
    /// Wind (m/s, horizontal).
    pub wind: Vec3,
    /// The sea level (render frame) an under-water effect stays below (`None`: unbounded).
    pub ceiling: Option<f32>,
}

/// The particles of `effect` at `e.age` into `out`.
pub(crate) fn emit(
    effects: &DataEffects,
    effect: &DataEffect,
    e: DataEmit,
    out: &mut Vec<Particle>,
) {
    if !(e.age >= 0.0 && e.age.is_finite()) {
        return;
    }
    let mut born = Vec::new();
    for (gi, g) in effect.emitters.iter().enumerate() {
        for (bi, b) in g.bitmaps.iter().enumerate() {
            let cap = ((MAX_PER_BITMAP as f32 * e.density.clamp(0.05, 1.0)).ceil() as u32).max(1);
            births(g.life, b, cap, &mut born);
            // The density setting thins the particles evenly.
            let keep = e.density.clamp(0.05, 1.0);
            let key = e.seed ^ ((gi as u32) << 20) ^ ((bi as u32) << 12);
            let layer = effects.layer(b);
            let mut alive = 0u32;
            for (i, &t0) in born.iter().enumerate() {
                let i = i as u32;
                let r = |k: u32| rand3(key, i, k);
                if keep < 1.0 && r(0) > keep {
                    continue;
                }
                let life = (b.life + b.life_variation * (2.0 * r(1) - 1.0)).max(0.05);
                let a = e.age - t0 - b.start;
                if !(0.0..life).contains(&a) {
                    continue;
                }
                if b.max > 0 && alive >= b.max {
                    break;
                }
                alive += 1;
                let s = a / life;
                // Start on the emission disc (across the direction), along the cone.
                let axis = e.rotation * b.direction;
                let dir = in_cone(axis, g.cone, r(2), r(3));
                let across = axis.any_orthonormal_vector();
                let around = axis.cross(across);
                let phi = std::f32::consts::TAU * r(4);
                let rho = g.radius * r(5).sqrt();
                let start = (across * phi.cos() + around * phi.sin()) * rho;
                let speed = (b.speed + b.speed_variation * (2.0 * r(6) - 1.0)).max(0.0);
                let travel = speed * a * curve_mean(&b.speed_curve, s);
                let fall = 0.5 * G * b.weight * curve_mean(&b.weight_curve, s) * a * a;
                let pos = e.origin + (e.rotation * g.offset + start + dir * travel) * e.scale
                    - Vec3::Y * (fall * e.scale)
                    + e.wind * (b.wind * a);
                if effect.under_water
                    && let Some(top) = e.ceiling
                    && pos.y > top
                {
                    continue;
                }
                let size = (b.size + b.size_variation * (2.0 * r(7) - 1.0)).max(0.0)
                    * curve_at(&b.size_curve, s).max(0.0)
                    * e.scale;
                let opacity = ((b.opacity + b.opacity_variation * (2.0 * r(8) - 1.0))
                    * curve_at(&b.opacity_curve, s))
                .clamp(0.0, 1.0);
                if size <= 0.0 || opacity <= 1e-3 {
                    continue;
                }
                let colour = b.colour_at(s);
                let mut p = Particle::new(pos, size, layer);
                p.rotation = b.spin_variation * (2.0 * r(9) - 1.0);
                if b.additive {
                    p.albedo = Vec3::ZERO;
                    p.emissive = colour * (opacity * ADDITIVE_RADIANCE);
                    p.opacity = 1.0;
                    p.occlusion = 0.0;
                } else {
                    p.albedo = colour;
                    p.opacity = opacity;
                    p.forward = 0.3;
                    p.extinction = 0.3;
                }
                if b.flat {
                    // A sheet on the sea: its extent is in the two half-vectors; the size
                    // left is the soft-depth reach, kept small (the sea is right under it),
                    // and it lies a little above the mean sea.
                    p.streak = Vec3::X * (0.5 * size);
                    p.sheet = Vec3::Z * (0.5 * size);
                    p.size = FLAT_SOFT;
                    p.pos.y += FLAT_LIFT;
                }
                out.push(p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn splash() -> DataEffect {
        DataEffect {
            emitters: vec![DataEmitter {
                offset: Vec3::ZERO,
                life: 1.0,
                radius: 0.0,
                cone: 0.0,
                bitmaps: vec![DataBitmap {
                    max: 50,
                    life: 2.0,
                    rate: 20.0,
                    size: 1.0,
                    direction: Vec3::Y,
                    speed: 10.0,
                    weight: 1.0,
                    opacity: 1.0,
                    ..DataBitmap::default()
                }],
            }],
            under_water: false,
        }
        .sanitized()
    }

    fn run(effect: &DataEffect, age: f32) -> Vec<Particle> {
        let mut out = Vec::new();
        emit(
            &DataEffects::default(),
            effect,
            DataEmit {
                origin: Vec3::ZERO,
                age,
                scale: 1.0,
                rotation: Quat::IDENTITY,
                seed: 7,
                density: 1.0,
                wind: Vec3::ZERO,
                ceiling: None,
            },
            &mut out,
        );
        out
    }

    #[test]
    fn a_generator_emits_its_rate_over_its_life_and_they_fly_and_fall() {
        let e = splash();
        assert_eq!(e.duration(), 3.0);
        // 20 a second for 1 s; at 0.5 s about half are out.
        let half = run(&e, 0.5);
        assert!((9..=11).contains(&half.len()), "{}", half.len());
        // Thrown up at 10 m/s against gravity: the oldest near 10·0.5 − 4.9·0.25 m.
        let top = half.iter().map(|p| p.pos.y).fold(0.0, f32::max);
        assert!((3.0..4.0).contains(&top), "{top}");
        assert_eq!(run(&e, 1.5).len(), 20);
        assert!(run(&e, 3.1).is_empty());
        // The same age gives the same particles.
        let a = run(&e, 1.2);
        let b = run(&e, 1.2);
        assert!(
            a.iter()
                .zip(&b)
                .all(|(p, q)| p.pos == q.pos && p.size == q.size)
        );
    }

    #[test]
    fn curves_shape_rate_size_and_opacity() {
        let mut e = splash();
        let b = &mut e.emitters[0].bitmaps[0];
        // Only in the first fifth of the generator's life.
        b.rate_curve = vec![[0.0, 1.0], [0.2, 1.0], [0.2001, 0.0], [1.0, 0.0]];
        b.size_curve = vec![[0.0, 1.0], [1.0, 3.0]];
        b.opacity_curve = vec![[0.0, 1.0], [1.0, 0.0]];
        b.additive = true;
        let ps = run(&e, 1.9);
        assert!((3..=5).contains(&ps.len()), "{}", ps.len());
        for p in &ps {
            assert!(p.size > 2.5, "{}", p.size);
            assert_eq!(p.occlusion, 0.0);
            assert!(p.emissive.x > 0.0 && p.emissive.x < 0.2 * ADDITIVE_RADIANCE);
        }
        assert_eq!(curve_at(&[[0.0, 2.0], [1.0, 4.0]], 0.25), 2.5);
        assert_eq!(curve_at(&[], 0.25), 1.0);
    }

    #[test]
    fn a_one_off_sprite_lies_flat_and_bad_bitmaps_go() {
        let e = DataEffect {
            emitters: vec![DataEmitter {
                life: 10.0,
                bitmaps: vec![
                    DataBitmap {
                        flat: true,
                        max: 1,
                        life: 15.0,
                        rate: 0.01,
                        size: 14.0,
                        opacity: 0.5,
                        ..DataBitmap::default()
                    },
                    DataBitmap {
                        life: f32::NAN,
                        rate: 1.0,
                        size: 1.0,
                        ..DataBitmap::default()
                    },
                ],
                ..DataEmitter::default()
            }],
            under_water: false,
        }
        .sanitized();
        assert_eq!(e.emitters[0].bitmaps.len(), 1);
        let ps = run(&e, 3.0);
        assert_eq!(ps.len(), 1);
        assert!(ps[0].sheet.length() > 6.0 && ps[0].streak.length() > 6.0);
        // It lies just above the sea and fades into it within a metre, not its breadth.
        assert!(ps[0].pos.y > 0.0 && ps[0].size <= 1.0);
    }

    #[test]
    fn an_under_water_effect_stays_below_the_sea() {
        let mut e = splash();
        e.under_water = true;
        let mut out = Vec::new();
        let at = |ceiling| DataEmit {
            origin: Vec3::new(0.0, -2.0, 0.0),
            age: 1.0,
            scale: 1.0,
            rotation: Quat::IDENTITY,
            seed: 7,
            density: 1.0,
            wind: Vec3::ZERO,
            ceiling,
        };
        emit(&DataEffects::default(), &e, at(Some(0.0)), &mut out);
        assert!(!out.is_empty() && out.iter().all(|p| p.pos.y <= 0.0));
        let clipped = out.len();
        out.clear();
        emit(&DataEffects::default(), &e, at(None), &mut out);
        assert!(out.len() > clipped);
    }
}
