//! Particle effects described by the data's generators (`documentation/rendering/effects/particles.md`,
//! "Effects from the data"): the game hands the renderer once, at load, a list of
//! [`DataEffect`]s (each the generators of one particle-library effect, converted to metres
//! and seconds by `opensh_fxdata::data_effects`) and their sprite textures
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
use opensh_core::math::smoothstep;

use super::particles::{G, Particle};
use super::rand3;
use super::sprites::SpriteLayer;

mod along;
pub(crate) use along::*;
mod emit;
pub(crate) use emit::*;
mod fire;
pub use fire::*;

#[cfg(test)]
mod tests;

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

/// How many times one played effect may be swapped for its alternative in a row (an
/// alternative that chooses again; *ours*: no set chains them, this only stops a loop).
pub const MAX_CHOICE_HOPS: u8 = 3;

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
    /// The particle-density setting leaves it whole: its generator is not one the data
    /// flags for thinning (`IsDensityModifierActive` false: halos, flashes, flat patches).
    pub full_density: bool,
}

impl DataBitmap {
    /// The share of its particles the particle-density setting `setting` keeps: the
    /// setting itself, or all of them when the data leaves this generator whole
    /// ([`Self::full_density`]).
    pub fn density(&self, setting: f32) -> f32 {
        if self.full_density { 1.0 } else { setting }
    }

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
    /// The data's `EffectChoices` on the nodes from the effect's root down to this
    /// generator's node, the root's first ([`EffectChoice`]; every emitter carries the
    /// root's).
    pub choices: Vec<NodeChoice>,
    /// How it grows with a source value (the data's `ScalableParticleEffect` on its node or
    /// the nearest node above it; `None`: it has none).
    pub scaling: Option<StrengthScaling>,
}

/// Where a played effect is swapped for another by its height (the data's
/// `EffectChoices`): with [`Self::under`], an effect below [`Self::height`] is replaced;
/// without it, one above. The replacement plays at the same point; an empty link plays
/// nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectChoice {
    /// `Water.Under`.
    pub under: bool,
    /// `Water.Height` (m above the sea).
    pub height: f32,
    /// `Water.Alternative` (`None`: plays nothing).
    pub alternative: Option<DataEffectId>,
}

/// The root choices of a set of effects ([`DataEffect::root_choice`], by
/// [`DataEffectId`]): what plays for an effect started at a height, chosen once where it
/// starts (a ship's zone effect, a follow-on carried with its unit; drawn as
/// `PointEffectKind::DataChosen`, so the ship's heave does not switch it).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RootChoices(Vec<Option<EffectChoice>>);

impl RootChoices {
    /// The root choices of `effects` (`DataEffectId(i)` = the `i`th).
    pub fn of<'a>(effects: impl IntoIterator<Item = &'a DataEffect>) -> Self {
        Self(effects.into_iter().map(DataEffect::root_choice).collect())
    }

    /// No effects known (OpenSH's own effects only).
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The effect that plays for `id` started `height` m above the sea: itself, or its
    /// alternative's choice in turn (at most [`MAX_CHOICE_HOPS`] swaps, the renderer's own
    /// limit); `None`: nothing plays.
    pub fn choose(&self, id: DataEffectId, height: f32) -> Option<DataEffectId> {
        let mut id = id;
        for hop in 0..=MAX_CHOICE_HOPS {
            let choice = self.0.get(usize::from(id.0)).copied().flatten();
            match choice.map_or(Chosen::Keep, |c| c.choose(height)) {
                Chosen::Keep => return Some(id),
                // Past the hops nothing plays, as in the renderer.
                Chosen::Replace(next) if hop < MAX_CHOICE_HOPS => id = next?,
                Chosen::Replace(_) => return None,
            }
        }
        None
    }
}

/// What an [`EffectChoice`] makes of an effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chosen {
    /// It plays as it is.
    Keep,
    /// It is replaced by this effect (`None`: by nothing).
    Replace(Option<DataEffectId>),
}

impl EffectChoice {
    /// The choice for an effect `height` m above the sea (a height that is not finite keeps
    /// it).
    pub fn choose(&self, height: f32) -> Chosen {
        let swap = if self.under {
            height < self.height
        } else {
            height > self.height
        };
        if swap {
            Chosen::Replace(self.alternative)
        } else {
            Chosen::Keep
        }
    }
}

/// An [`EffectChoice`] on one node of an effect.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NodeChoice {
    /// Which node of the effect carries it (0: the root; then depth first in file order).
    pub node: u16,
    /// The node's offset from the effect's point (m, the effect's frame).
    pub offset: Vec3,
    pub choice: EffectChoice,
}

/// How a generator grows with a source value (the data's `ScalableParticleEffect`): at
/// scale `k` ([`StrengthScaling::scale`]) each of its values is `target × k + own × (1 −
/// k)`, the target its own value times the factor here; the emission disc and cone blend
/// towards the record's; the generator moves `k ×` [`Self::move_to`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrengthScaling {
    /// The factor on the source value (`Scale`).
    pub factor: f32,
    /// Subtracted from the source value times the factor (0: the data has none).
    pub offset: f32,
    /// The target factors on life, rate, speed, weight, size and spin (`GlobalScale`).
    pub life: f32,
    pub density: f32,
    pub velocity: f32,
    pub weight: f32,
    pub size: f32,
    pub spin: f32,
    /// The emission disc's radius (m) and the cone's half-angle (radians) at full scale.
    pub radius: f32,
    pub cone: f32,
    /// How far the generator moves at full scale (m, the effect's frame): towards the
    /// node the record's `MoveTo` links (zero without one).
    pub move_to: Vec3,
}

impl Default for StrengthScaling {
    fn default() -> Self {
        Self {
            factor: 1.0,
            offset: 0.0,
            life: 1.0,
            density: 1.0,
            velocity: 1.0,
            weight: 1.0,
            size: 1.0,
            spin: 1.0,
            radius: 0.0,
            cone: 0.0,
            move_to: Vec3::ZERO,
        }
    }
}

/// The blend share of a source `value` under `factor` and `offset`: `value × factor −
/// offset`, held to 0 … 1 (0 when not finite).
pub fn strength_scale(value: f32, factor: f32, offset: f32) -> f32 {
    let k = value * factor - offset;
    if k.is_finite() {
        k.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

impl StrengthScaling {
    /// The blend share for a source `value` ([`strength_scale`]).
    pub fn scale(&self, value: f32) -> f32 {
        strength_scale(value, self.factor, self.offset)
    }

    fn ok(&self) -> bool {
        [
            self.factor,
            self.offset,
            self.life,
            self.density,
            self.velocity,
            self.weight,
            self.size,
            self.spin,
            self.radius,
            self.cone,
        ]
        .iter()
        .all(|v| v.is_finite())
            && self.move_to.is_finite()
    }
}

impl DataEmitter {
    /// The generator as a source `value` grows it ([`StrengthScaling`]): `None` (no source,
    /// or the source is gone) or no scaling of its own leaves it as the data has it.
    pub fn scaled(&self, value: Option<f32>) -> DataEmitter {
        let mut g = self.clone();
        let (Some(value), Some(s)) = (value, self.scaling) else {
            return g;
        };
        let k = s.scale(value);
        let blend = |own: f32, target: f32| target * k + own * (1.0 - k);
        let by = |f: f32| blend(1.0, f);
        g.radius = blend(self.radius, s.radius);
        g.cone = blend(self.cone, s.cone);
        g.offset = self.offset + s.move_to * k;
        for b in &mut g.bitmaps {
            b.life *= by(s.life);
            b.life_variation *= by(s.life);
            b.rate *= by(s.density);
            b.speed *= by(s.velocity);
            b.speed_variation *= by(s.velocity);
            b.weight *= by(s.weight);
            b.weight_variation *= by(s.weight);
            b.size *= by(s.size);
            b.size_variation *= by(s.size);
            b.spin_variation *= by(s.spin);
        }
        g
    }
}

/// The generators of one effect of the data.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DataEffect {
    pub emitters: Vec<DataEmitter>,
    /// Seen under water only (the data's `VisibleUnderWater`): no particle rises out of
    /// the sea (`DataEmit::ceiling`).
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
            e.choices
                .retain(|c| c.offset.is_finite() && c.choice.height.is_finite());
            e.scaling = e.scaling.filter(StrengthScaling::ok);
            if !(e.radius.is_finite() && e.cone.is_finite() && e.offset.is_finite()) {
                e.bitmaps.clear();
            }
        }
        self.emitters.retain(|e| !e.bitmaps.is_empty());
        self
    }

    /// The choice on the effect's root (every emitter carries it), if it has one.
    pub fn root_choice(&self) -> Option<EffectChoice> {
        self.emitters
            .first()
            .and_then(|e| e.choices.first())
            .filter(|c| c.node == 0)
            .map(|c| c.choice)
    }

    /// Seconds until the last particle is gone (at most `MAX_DURATION`).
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
