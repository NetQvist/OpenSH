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
pub(crate) const FLAT_SOFT: f32 = 1.0;
/// How far above the mean sea a flat sprite lies (m; *our choice*, as the blast's lit patch).
pub(crate) const FLAT_LIFT: f32 = 0.5;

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
    /// ± variation of the weight (share of gravity; the torpedo trails' bubbles rise at
    /// different rates).
    pub weight_variation: f32,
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

    pub(crate) fn ok(&self) -> bool {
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
    /// The ships' fires: the small and the big fire effect
    /// ([`crate::Renderer::set_ship_fire_effects`]).
    pub ship_fire: ShipFireEffects,
}

/// The data effects a burning ship plays at each burning zone (the damage zones' fire
/// links, `#Fire_small` and `#Fire_big` in all three sets' `Zones.cfg`): flames with their
/// smoke generator below them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShipFireEffects {
    /// A small fire (`#Fire_small`).
    pub small: Option<DataEffectId>,
    /// A big fire (`#Fire_big`; the burning oil on the sea plays it too).
    pub big: Option<DataEffectId>,
}

impl ShipFireEffects {
    /// The effect of a fire: its own kind, else the other.
    pub fn pick(&self, big: bool) -> Option<DataEffectId> {
        if big {
            self.big.or(self.small)
        } else {
            self.small.or(self.big)
        }
    }
}

impl DataEffects {
    pub fn get(&self, id: DataEffectId) -> Option<&DataEffect> {
        self.effects.get(usize::from(id.0))
    }

    pub(crate) fn layer(&self, b: &DataBitmap) -> SpriteLayer {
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

/// Most particles one bitmap of a burning zone keeps alive ([`emit_fire`], before the
/// density setting).
pub const MAX_FIRE_PER_BITMAP: u32 = 600;
/// Flame sources per burning zone at most: the zone's footprint is covered by up to this
/// many of the effect's flames (*our reading*: the original plays a zone's effect at each of
/// its boxes, and the observer's burning holds show a cluster of fireballs about a deck
/// house across, `notes/observed/combat/sinking.md`, "Burning merchant afloat").
pub const MAX_FLAME_SOURCES: f32 = 4.0;
/// Radiance of a fire's additive sprites per unit of their colour × opacity (*our fit* to
/// the observer's burning merchants: orange fireballs with yellow cores, bright against an
/// overcast sky without whiting it out; the data's other additive sprites use
/// [`ADDITIVE_RADIANCE`]).
pub const FIRE_RADIANCE: f32 = 3.0;
/// A fire's flame sprites are this many times the data's `Size` across (*our fit*: the
/// observer's burning holds show fireballs about a deck house across, 7–8 m on a 140 m
/// merchant; read as the sprite's width the packs' big fire draws them 3.6 m; the propeller
/// wash's reading of `Size` as half the width gives the same factor,
/// `notes/formats/controllers/dat-effects.md`).
pub const FLAME_SIZE: f32 = 3.0;
/// A fire's smoke puffs are this many times the data's `Size` across (*our fit*: read as
/// the sprite's width in the data's 10 m unit, the packs' big smoke grows from 30 to 300 m
/// and its 300 puffs overlap some fifty deep, a flat black wall; the observer's plume is
/// about the fire's width at the deck and 50–90 m wide a hundred metres up).
pub const SMOKE_SIZE: f32 = 0.6;
/// Radiance of a young smoke puff lit from below by its flames (*our fit*: a faint glow at
/// the foot of the column; the observer's burning merchants show no orange-lit smoke by
/// day).
pub const FLAME_UNDERGLOW: f32 = 0.08;
/// Turbulent wander of a fire's smoke puff: its sideways swing as a share of its size now
/// (*our fit*: ragged, billowing edges instead of a smooth column of round puffs).
pub const SMOKE_WANDER: f32 = 0.3;
/// Share of a fire's smoke puff's opacity lost over its life as it spreads (*our fit*:
/// the observer's plumes are opaque in their cores, translucent at their wide tops and
/// fringes; the packs' smoke has no opacity curve).
pub const SMOKE_THINNING: f32 = 0.7;
/// How strongly a fire's smoke puff shades the rest of its plume ([`Particle::extinction`];
/// *our fit*: at 1 the packs' plume of about 300 wide puffs was a flat black shape).
pub const SMOKE_EXTINCTION: f32 = 0.25;
/// The summed radiance of a fire's flames where they overlap most, at most (*our fit*:
/// the data's flames, summed at [`FIRE_RADIANCE`], overlap tens deep on a fire's foot and
/// came out as one blown-out white blob, a flat tent of light on the water at dusk; capped
/// here they stay orange-yellow through the tone curve, the cores the brightest).
pub const FLAME_CORE: f32 = 12.0;
/// How much each flame sprite varies in size and brightness about the data's values, and a
/// fire's slow flicker (*our fit*: the data's flames are all one size, a row of identical
/// shapes; real flames lick and flicker).
pub const FLAME_FLICKER: f32 = 0.35;
/// A fire's smoke puff wider than this (m) is as much fainter (*our fit*: OAE's big smoke
/// lives 50 s and grows past 100 m; its puffs summed at full strength made the column one
/// opaque black ball; thinned by their width it stays a column, dense at its foot and
/// see-through where it has spread).
pub const SMOKE_FADE_WIDTH: f32 = 25.0;
/// Seconds over which a fire's smoke left in the air thins once the fire is out (was the
/// procedural column's 25 s).
pub const SMOKE_OUT_THINNING: f32 = 25.0;

/// What a burning zone's effect needs of its frame ([`emit_fire`]).
#[derive(Debug, Clone, Copy)]
pub(crate) struct FireEmit {
    /// Where the zone burns now (render frame).
    pub origin: Vec3,
    /// The source's velocity (m/s): what it emitted is left behind as it moves on.
    pub velocity: Vec3,
    /// Radius (m) of the zone's footprint the flames cover.
    pub spread: f32,
    /// How fiercely it burns (0 … 1): thins the effect and shrinks its flames.
    pub intensity: f32,
    /// The effects clock (s).
    pub time: f64,
    pub seed: u32,
    /// Particle density setting.
    pub density: f32,
    /// Wind (m/s, horizontal).
    pub wind: Vec3,
    /// Seconds since the fire went out (0 while it burns): nothing is born any more; what
    /// is in the air drifts off and thins.
    pub out_for: f32,
    /// Share of the smoke births kept (0 … 1): fires burning close together share one
    /// column's worth of smoke between them (`effects/particles.md`, "Fires").
    pub smoke_share: f32,
}

/// The particles of a burning zone playing `effect` continuously (the data's `RunMode` 1
/// repeats the generators' life while the zone burns): each bitmap emits at its peak rate
/// in numbered slots, a slot kept when the rate curve at its phase of the generator's run
/// allows it (the curve's pulses); a particle starts where the source was at its birth and
/// then moves as [`emit`]'s (speed along the cone, weight, wind). Flames are spread over the
/// zone's footprint ([`MAX_FLAME_SOURCES`]); smoke swings sideways as it ages
/// ([`SMOKE_WANDER`]), turns slowly, fades in at its birth and out over the last
/// quarter of its life (*our choices*: the data has no opacity curve for these puffs).
pub(crate) fn emit_fire(
    effects: &DataEffects,
    effect: &DataEffect,
    e: FireEmit,
    out: &mut Vec<Particle>,
) {
    let intensity = e.intensity.clamp(0.0, 1.0);
    if !(e.time.is_finite() && intensity > 0.0 && e.origin.is_finite()) {
        return;
    }
    let density = e.density.clamp(0.05, 1.0);
    let keep = 0.3 + 0.7 * intensity;
    let thin = (-e.out_for.max(0.0) / SMOKE_OUT_THINNING).exp();
    let moved = Vec3::new(e.velocity.x, 0.0, e.velocity.z);
    let smoke_keep = keep * e.smoke_share.clamp(0.0, 1.0);
    // The flames' summed radiance where they overlap (all of them over one source's
    // footprint), brought down to [`FLAME_CORE`]; and the fire's slow flicker.
    let (flame_scale, flicker) = {
        let sum: f32 = effect
            .emitters
            .iter()
            .flat_map(|g| g.bitmaps.iter())
            .filter(|b| b.additive)
            .map(|b| {
                let alive = (b.rate * (b.life + b.life_variation.abs()))
                    .min(MAX_FIRE_PER_BITMAP as f32)
                    .max(0.0);
                alive * b.opacity.max(0.0) * FIRE_RADIANCE
            })
            .sum();
        let t = e.time as f32;
        let phase = (e.seed % 1000) as f32;
        let flicker = 1.0
            + FLAME_FLICKER
                * 0.5
                * ((7.3 * t + phase).sin() * 0.6 + (13.1 * t + 0.37 * phase).sin() * 0.4);
        ((FLAME_CORE / sum.max(1e-3)).min(1.0), flicker)
    };
    for (gi, g) in effect.emitters.iter().enumerate() {
        for (bi, b) in g.bitmaps.iter().enumerate() {
            let layer = effects.layer(b);
            let key = e.seed ^ ((gi as u32) << 20) ^ ((bi as u32) << 12) ^ 0x6669_7265;
            // Flames: as many sources as their width fits into the footprint.
            let width = FLAME_SIZE
                * b.size
                * b.size_curve
                    .iter()
                    .map(|k| k[1])
                    .fold(0.0, f32::max)
                    .max(1.0);
            let sources = if b.additive && width > 0.0 {
                (e.spread / width).powi(2).clamp(1.0, MAX_FLAME_SOURCES)
            } else {
                1.0
            };
            let rate = b.rate * sources * density;
            let life_max = b.life + b.life_variation.abs();
            if !(rate > 0.0 && life_max > 0.0) {
                continue;
            }
            let interval = 1.0 / rate;
            let cap = ((MAX_FIRE_PER_BITMAP as f32 * density).ceil() as u32).max(1);
            let count = ((life_max / interval).ceil() as u32 + 1).min(cap);
            for (k, a) in super::particles::emitted(e.time, interval, life_max, count) {
                let r = |j: u32| rand3(key, k, j);
                // Born after the fire went out: never.
                if a < e.out_for || r(0) > if b.additive { keep } else { smoke_keep } {
                    continue;
                }
                // The rate curve over the generator's repeated run.
                let born = e.time - f64::from(a);
                let phase = (born.rem_euclid(f64::from(g.life)) / f64::from(g.life)) as f32;
                if r(1) > curve_at(&b.rate_curve, phase).clamp(0.0, 1.0) {
                    continue;
                }
                let life = (b.life + b.life_variation * (2.0 * r(2) - 1.0)).max(0.05);
                if a >= life {
                    continue;
                }
                let s = a / life;
                let dir = in_cone(b.direction, g.cone, r(3), r(4));
                let phi = std::f32::consts::TAU * r(5);
                let reach = if b.additive { e.spread } else { 0.5 * e.spread } + g.radius;
                let rho = reach * r(6).sqrt();
                let start = Vec3::new(phi.cos() * rho, 0.0, phi.sin() * rho);
                let speed = (b.speed + b.speed_variation * (2.0 * r(7) - 1.0)).max(0.0);
                let travel = speed * a * curve_mean(&b.speed_curve, s);
                let fall = 0.5 * G * b.weight * curve_mean(&b.weight_curve, s) * a * a;
                let mut size = (b.size + b.size_variation * (2.0 * r(8) - 1.0)).max(0.0)
                    * curve_at(&b.size_curve, s).max(0.0);
                if b.additive {
                    size *= FLAME_SIZE
                        * (0.6 + 0.4 * intensity)
                        * (1.0 + FLAME_FLICKER * (2.0 * r(17) - 1.0));
                } else {
                    size *= SMOKE_SIZE;
                }
                let mut pos =
                    e.origin - moved * a + g.offset + start + dir * travel + e.wind * (b.wind * a)
                        - Vec3::Y * fall;
                let mut opacity = ((b.opacity + b.opacity_variation * (2.0 * r(9) - 1.0))
                    * curve_at(&b.opacity_curve, s))
                .clamp(0.0, 1.0);
                if !b.additive {
                    // Turbulence: each puff swings about on its own slow tones, the more
                    // the bigger it has grown.
                    let w1 = std::f32::consts::TAU / (6.0 + 10.0 * r(10));
                    let w2 = std::f32::consts::TAU / (5.0 + 9.0 * r(11));
                    let p1 = std::f32::consts::TAU * r(12);
                    let p2 = std::f32::consts::TAU * r(13);
                    let swing = SMOKE_WANDER * size * s.sqrt();
                    pos += Vec3::new(
                        (w1 * a + p1).sin(),
                        0.4 * (w2 * a + p1).cos(),
                        (w2 * a + p2).sin(),
                    ) * swing;
                    opacity *= smoothstep(0.0, 0.04, s)
                        * (1.0 - smoothstep(0.75, 1.0, s))
                        * (1.0 - SMOKE_THINNING * s)
                        * (SMOKE_FADE_WIDTH / size.max(1e-3)).min(1.0)
                        * thin;
                }
                if size <= 0.0 || opacity <= 1e-3 || !pos.is_finite() {
                    continue;
                }
                let colour = b.colour_at(s);
                let mut p = Particle::new(pos, size, layer);
                if b.additive {
                    p.albedo = Vec3::ZERO;
                    p.emissive = colour
                        * (opacity
                            * FIRE_RADIANCE
                            * flame_scale
                            * flicker
                            * (1.0 + FLAME_FLICKER * (2.0 * r(18) - 1.0)));
                    p.opacity = 1.0;
                    p.occlusion = 0.0;
                    p.rotation = std::f32::consts::TAU * r(14);
                } else {
                    // Each puff its own shade (a darker core, lighter wisps).
                    p.albedo = colour * (0.6 + 0.8 * r(16));
                    p.opacity = opacity;
                    // Black smoke absorbs, but hundreds of wide puffs summed at full strength
                    // shade the whole plume black (*our fit*).
                    p.extinction = SMOKE_EXTINCTION;
                    p.forward = 0.15;
                    p.rotation = std::f32::consts::TAU * r(14) + 0.15 * (r(15) - 0.5) * a;
                    // Lit from below by the flames while young (faint by day).
                    p.emissive =
                        super::particles::fire_color(0.4) * (FLAME_UNDERGLOW * (-a / 0.8).exp());
                }
                out.push(p);
            }
        }
    }
}

/// What a running generator needs of its frame ([`emit_along`]): a source that emits
/// continuously while it moves, each particle starting where the source was at its birth.
#[derive(Clone, Copy)]
pub(crate) struct Along<'a> {
    /// Simulation seconds now and when the source started to emit: the births lie on a
    /// lattice of the simulation time, so they stay put from frame to frame.
    pub now: f64,
    pub start: f64,
    /// Where the source was `ago` seconds before now (render frame).
    pub path: &'a dyn Fn(f32) -> Vec3,
    /// The source's frame (its offsets, directions and emission disc) → render frame.
    pub rotation: Quat,
    pub seed: u32,
    /// Particle density setting: thins the births evenly (the lattice stays put).
    pub density: f32,
    /// Wind (m/s, horizontal): carries each bitmap by its `WindCoef`.
    pub wind: Vec3,
    /// The sea level above an under-water effect (render frame y): its particles fade out
    /// within a metre below it and never rise above it. `None`: no sea.
    pub ceiling: Option<f32>,
    /// Seen under water (the data's `VisibleUnderWater` `Under`): no silver lining towards
    /// the sun, kept below [`Self::ceiling`].
    pub under_water: bool,
    /// Sprites per data particle: each is born this many times as often at this share of
    /// its opacity (1: as the data has it).
    pub split: u32,
    /// How far a particle drifts sideways (m per √s; 0: none).
    pub spread: f32,
}

/// The particles of one emitter of a running generator (`index` its place in its effect)
/// into `out`: each bitmap emits at its rate (at most `MaxParticles` alive: emitted evenly
/// at most that many a life) on a lattice of the simulation time from [`Along::start`];
/// each particle starts where the source was at its birth (on the emission disc, thrown
/// within the cone), moves by its speed and weight (the data's curves), drifts with the
/// wind, and grows, fades and changes colour by its curves. The torpedoes' trails, the
/// boats' hull bubbles and the aircraft's smoke trails (`moving-parts.md`,
/// `effects/particles.md`) draw this way. `layer` gives a bitmap's sprite layer.
#[allow(clippy::too_many_arguments)]
pub(crate) fn emit_along(
    index: u32,
    offset: Vec3,
    radius: f32,
    cone: f32,
    bitmaps: &[DataBitmap],
    layer: &dyn Fn(&DataBitmap) -> SpriteLayer,
    e: &Along<'_>,
    out: &mut Vec<Particle>,
) {
    let keep = e.density.clamp(0.0, 1.0);
    let split = e.split.max(1);
    if keep <= 0.0 || !(e.now.is_finite() && e.rotation.is_finite()) {
        return;
    }
    for (bi, b) in bitmaps.iter().enumerate() {
        let life_max = b.life + b.life_variation.abs();
        let cap = if b.max > 0 {
            b.max as f32 / b.life.max(1e-3)
        } else {
            f32::INFINITY
        };
        let rate = b.rate.min(cap) * split as f32;
        if !(rate > 0.0 && rate.is_finite() && life_max > 0.0) {
            continue;
        }
        let key = e.seed ^ (index << 20) ^ ((bi as u32) << 12);
        let layer = layer(b);
        let newest = (e.now * f64::from(rate)).floor() as i64;
        let oldest = ((e.now - f64::from(life_max)).max(e.start) * f64::from(rate)).ceil() as i64;
        let wanted = (newest - oldest + 1).clamp(0, 4096);
        let axis = e.rotation * b.direction.normalize_or(Vec3::Y);
        for k in (newest - wanted + 1..=newest).rev() {
            let born = k as f64 / f64::from(rate);
            let a = (e.now - born) as f32;
            let i = k as u32;
            let r = |n: u32| rand3(key, i, n);
            if r(0) > keep {
                continue;
            }
            let life = (b.life + b.life_variation * (2.0 * r(1) - 1.0)).max(0.05);
            if !(0.0..life).contains(&a) {
                continue;
            }
            let s = a / life;
            let mut base = (e.path)(a) + e.rotation * offset;
            // The emission disc across the direction and the cone round it (none when the
            // data gives no area: the torpedo trails).
            let mut dir = axis;
            if radius > 0.0 {
                let across = axis.any_orthonormal_vector();
                let phi = std::f32::consts::TAU * r(10);
                base +=
                    (across * phi.cos() + axis.cross(across) * phi.sin()) * (radius * r(11).sqrt());
            }
            if cone > 0.0 {
                dir = in_cone(axis, cone, r(12), r(13));
            }
            let speed = (b.speed + b.speed_variation * (2.0 * r(2) - 1.0)).max(0.0);
            let travel = dir * (speed * a * curve_mean(&b.speed_curve, s));
            let wvar = if b.weight_variation.is_finite() {
                b.weight_variation
            } else {
                0.0
            };
            let weight = b.weight + wvar * (2.0 * r(3) - 1.0);
            let fall = 0.5 * G * weight * curve_mean(&b.weight_curve, s) * a * a;
            let drift = if e.spread > 0.0 {
                super::particles::random_dir(key, i, 4) * (e.spread * a.sqrt() * r(5))
            } else {
                Vec3::ZERO
            };
            let mut pos = base + travel - Vec3::Y * fall + drift + e.wind * (b.wind * a);
            let size = (b.size + b.size_variation * (2.0 * r(6) - 1.0)).max(0.0)
                * curve_at(&b.size_curve, s).max(0.0);
            let mut fade = 1.0;
            if e.under_water
                && let Some(top) = e.ceiling
            {
                let top = top - 0.5 * size;
                fade = 1.0 - smoothstep(top - 1.0, top, pos.y);
                pos.y = pos.y.min(top);
            }
            let opacity = ((b.opacity + b.opacity_variation * (2.0 * r(7) - 1.0))
                * curve_at(&b.opacity_curve, s)
                / split as f32
                * fade)
                .clamp(0.0, 1.0);
            if size <= 0.0 || opacity <= 1e-3 || !pos.is_finite() {
                continue;
            }
            let colour = b.colour_at(s);
            let mut p = Particle::new(pos, size, layer);
            p.rotation = b.spin_variation * (2.0 * r(8) - 1.0);
            if b.additive {
                p.albedo = Vec3::ZERO;
                p.emissive = colour * (opacity * ADDITIVE_RADIANCE);
                p.opacity = 1.0;
                p.occlusion = 0.0;
            } else {
                p.albedo = colour;
                p.opacity = opacity;
                // Under water no silver lining towards the sun (the observed bubbles show
                // none, `notes/observed/combat/torpedo-camera.md`).
                p.forward = if e.under_water { 0.0 } else { 0.3 };
                p.extinction = 0.3;
            }
            out.push(p);
        }
    }
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    super::particles::smoothstep(e0, e1, x)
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

    /// A big ship fire like the stock data's `#Fire_big`: three flame bitmaps and three
    /// smoke bitmaps (sizes, lives and rates as read, ×10 m and the effect's scales).
    fn big_fire() -> DataEffect {
        let flame = |size: f32, life: f32| DataBitmap {
            max: 600,
            life,
            rate: 65.0,
            size,
            direction: Vec3::Y,
            speed: 2.0,
            opacity: 0.5,
            additive: true,
            colours: vec![(0.0, Vec3::new(1.0, 0.7, 0.2)), (1.0, Vec3::ZERO)],
            ..DataBitmap::default()
        };
        let smoke = |size: f32, rate: f32| DataBitmap {
            max: 600,
            life: 12.0,
            life_variation: 1.0,
            rate,
            size,
            size_curve: vec![[0.0, 7.0], [0.5, 10.0], [1.0, 30.0]],
            direction: Vec3::Y,
            speed: 2.5,
            opacity: 0.4,
            wind: 1.0,
            colours: vec![(0.0, Vec3::splat(0.05))],
            ..DataBitmap::default()
        };
        DataEffect {
            emitters: vec![DataEmitter {
                offset: Vec3::ZERO,
                life: 10.0,
                radius: 0.0,
                cone: 0.3,
                bitmaps: vec![
                    flame(0.7, 0.5),
                    flame(10.0, 0.35),
                    flame(0.7, 0.5),
                    smoke(1.4, 6.0),
                    smoke(2.0, 8.0),
                    smoke(3.0, 6.0),
                ],
            }],
            under_water: false,
        }
        .sanitized()
    }

    #[test]
    fn a_ship_fire_burns_flames_at_its_foot_and_smoke_above() {
        let effect = big_fire();
        let fire = |seed: u32, out: &mut Vec<Particle>| {
            emit_fire(
                &DataEffects::default(),
                &effect,
                FireEmit {
                    origin: Vec3::new(0.0, 10.0, 0.0),
                    velocity: Vec3::ZERO,
                    spread: 8.0,
                    intensity: 1.0,
                    time: 300.0,
                    seed,
                    density: 1.0,
                    wind: Vec3::new(4.0, 0.0, 0.0),
                    out_for: 0.0,
                    smoke_share: 1.0,
                },
                out,
            )
        };
        let mut out = Vec::new();
        fire(1, &mut out);
        let (flames, smoke): (Vec<&Particle>, Vec<&Particle>) =
            out.iter().partition(|p| p.albedo == Vec3::ZERO);
        assert!(!flames.is_empty() && !smoke.is_empty());
        // Flames low, near the deck; smoke rising and leaning downwind.
        assert!(flames.iter().all(|p| p.pos.y < 20.0));
        let top = smoke.iter().map(|p| p.pos.y).fold(0.0, f32::max);
        assert!(top > 40.0, "{top}");
        let lean = smoke.iter().map(|p| p.pos.x).sum::<f32>() / smoke.len() as f32;
        assert!(lean > 5.0, "{lean}");
        // Gone out a minute ago: no flames, the smoke left thinning.
        let mut later = Vec::new();
        emit_fire(
            &DataEffects::default(),
            &effect,
            FireEmit {
                origin: Vec3::new(0.0, 10.0, 0.0),
                velocity: Vec3::ZERO,
                spread: 8.0,
                intensity: 1.0,
                time: 300.0,
                seed: 1,
                density: 1.0,
                wind: Vec3::ZERO,
                out_for: 60.0,
                smoke_share: 1.0,
            },
            &mut later,
        );
        assert!(later.iter().all(|p| p.albedo != Vec3::ZERO));
        // Cost: three fires on each of three ships (printed with `--nocapture`).
        let start = std::time::Instant::now();
        let mut all = Vec::new();
        for seed in 0..9 {
            fire(seed, &mut all);
        }
        println!(
            "one fire {} particles; nine fires {} in {:?}",
            out.len(),
            all.len(),
            start.elapsed()
        );
        assert!(all.len() < 16_384 / 2);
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
