//! Lingering foam (`documentation/rendering/ocean/lingering-foam.md`), an enhancement beyond
//! our own: foam left on the water after a breaking crest, a hull's bow
//! wave and wash, a wake, a splash or a sinking has passed, kept in two channels of the
//! foam history's map round the camera (`foam_history`). The map's step feeds them from
//! the sea's own foam terms (the whitecaps' folds, the hull wakes, the hull map, the
//! sinking ships' patches) and from the splashes listed here, lets them fade, and moves
//! them with the water's drift; the sea draws them as the wakes' lace where they are more
//! than the foam there now.
//!
//! Only the look: nothing here reaches the simulation, and the foam never shows more than
//! its sources showed (the captures are below 1), never where the player could not see the
//! source itself (no torpedo tracks, no submerged hulls' wakes).

use glam::{DVec2, Vec3};

use crate::effects::data_effect::{DataEffect, DataEffects, curve_at};
use crate::effects::{PointEffect, PointEffectKind};

/// Most splashes feeding the map at once (`ocean.wgsl` `MAX_FOAM_SOURCES`).
pub(crate) const MAX_SOURCES: usize = 32;

/// The surface's drift with the wind as a share of the wind speed (*ours*, no set's data
/// has a drift or current: the textbook wind drift of the top centimetres, about 3 % of
/// the wind at 10 m).
pub(crate) const WIND_DRIFT: f32 = 0.03;

/// Seconds over which a whitecap's lingering foam falls to 1/e (*ours*: the thin foam a
/// breaking crest leaves covers a few times the sea its whitecaps do, so it lasts a few
/// times their life; at 12 s it laced the whole sea at 10 m/s; the data's `SeaFoam`
/// speeds still decide the whitecap itself).
pub(crate) const WHITECAP_KEEP_S: f32 = 4.0;

/// Seconds over which the foam of wakes, splashes and sinkings falls to 1/e (*ours*: a
/// ship's foam stays visible for a minute or two as a faint lace).
pub(crate) const EVENT_KEEP_S: f32 = 40.0;

/// Share of a whitecap's foam level that lingers once the crest has passed (*ours*).
pub(crate) const WHITECAP_CAPTURE: f32 = 0.4;

/// Share of a wake's, splash's or sinking's foam that lingers (*ours*; below 1, so the
/// lingering foam never shows more than its source did).
pub(crate) const EVENT_CAPTURE: f32 = 0.5;

/// A water column's base surge reaches about this far (m) at strength 1 (the mean speed
/// of `effects::particles::bursts::base_surge`'s ring, 7 m/s, over its 3 s time scale).
const COLUMN_SURGE: f32 = 21.0;
/// Seconds a column's or dome's white water keeps its strength (1/e; the base surge's
/// own fade is 4 s, the falling spray's longer).
const SPLASH_FADE_S: f32 = 6.0;
/// A shell's splash is this share of a column (18 m against 45 m high, the particles').
const SHELL_SCALE: f32 = 0.4;
/// The dome over a blast under water: its spray's radius at strength 1 (`bursts::dome`).
const DOME_RADIUS: f32 = 15.0;
/// A flat data sprite counts as white water from this luminance of its colour up (the
/// data's dark flat sprites are oil, not foam).
const WHITE_SPRITE: f32 = 0.5;

/// The foam sources of this frame's point effects: `[x, z, radius, amount]`, `x`, `z`
/// relative to the camera at `camera` (render frame), into `out` (cleared; at most
/// [`MAX_SOURCES`], the strongest kept). Water columns, shell splashes and domes by their
/// size and age; the data's effects by their flat white sprites on the sea (the data's
/// `Alignement` 2 patches): reach and life from the data.
pub(crate) fn foam_sources(
    points: &[PointEffect],
    data: &DataEffects,
    camera: Vec3,
    out: &mut Vec<[f32; 4]>,
) {
    out.clear();
    for e in points {
        let c = e.strength.max(0.0).cbrt();
        let age = e.age.max(0.0);
        let fade = (-age / SPLASH_FADE_S).exp();
        let surge = 1.0 - (-age / 3.0).exp();
        let (radius, amount) = match e.kind {
            PointEffectKind::WaterColumn => (c * COLUMN_SURGE * surge.max(0.15), fade),
            PointEffectKind::ShellSplash => {
                (SHELL_SCALE * c * COLUMN_SURGE * surge.max(0.15), fade)
            }
            PointEffectKind::Dome => (c * DOME_RADIUS, fade),
            PointEffectKind::Data(id) | PointEffectKind::DataChosen(id) => match data.get(id) {
                Some(fx) => data_patch(fx, age),
                None => (0.0, 0.0),
            },
            _ => (0.0, 0.0),
        };
        if radius > 0.1 && amount > 0.01 {
            let q = e.position - camera;
            out.push([q.x, q.z, radius, amount.min(1.0)]);
        }
    }
    if out.len() > MAX_SOURCES {
        out.sort_by(|a, b| (b[2] * b[3]).total_cmp(&(a[2] * a[3])));
        out.truncate(MAX_SOURCES);
    }
}

/// The white patch a data effect lays on the sea at `age` s: the reach (m) and opacity of
/// its flat, white, blended sprites while they live (none for an effect seen under water
/// only).
fn data_patch(fx: &DataEffect, age: f32) -> (f32, f32) {
    if fx.under_water {
        return (0.0, 0.0);
    }
    let mut best = (0.0f32, 0.0f32);
    for em in &fx.emitters {
        for b in &em.bitmaps {
            if !b.flat || b.additive {
                continue;
            }
            let white = b
                .colours
                .iter()
                .map(|(_, c)| 0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z)
                .fold(if b.colours.is_empty() { 1.0 } else { 0.0 }, f32::max);
            let end = em.life + b.start + b.life + b.life_variation;
            if white < WHITE_SPRITE || age < b.start || age > end {
                continue;
            }
            let peak = |keys: &[[f32; 2]]| {
                keys.iter()
                    .map(|k| k[1])
                    .fold(curve_at(keys, 0.0), f32::max)
            };
            let half = 0.5 * (b.size + b.size_variation.abs()) * peak(&b.size_curve).max(0.0);
            let reach = DVec2::new(f64::from(em.offset.x), f64::from(em.offset.z)).length() as f32
                + em.radius.max(0.0)
                + half;
            let amount = (b.opacity * peak(&b.opacity_curve)).clamp(0.0, 1.0);
            if reach * amount > best.0 * best.1 {
                best = (reach, amount);
            }
        }
    }
    best
}

/// The lingering foam's drift with the water: the offset (m) of the map's lingering
/// channels from its grid, kept within one texel, the whole texels passed into the shift.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Drift {
    /// Offset (m, x and z) in `[0, texel)`.
    pub offset: DVec2,
}

impl Drift {
    /// Moves the water by `velocity` (m/s) over `dt` s on a map of `texel` m: returns the
    /// whole texels it passed (x, z), the offset kept within one texel.
    pub fn advance(&mut self, velocity: DVec2, dt: f64, texel: f64) -> [i64; 2] {
        let o = self.offset + velocity * dt;
        let whole = (o / texel).floor();
        self.offset = o - whole * texel;
        if !self.offset.is_finite() {
            self.offset = DVec2::ZERO;
            return [0, 0];
        }
        [whole.x as i64, whole.y as i64]
    }
}

/// The factor a channel keeps over `dt` s when it falls to 1/e in `keep` s.
pub(crate) fn keep_factor(dt: f32, keep: f32) -> f32 {
    (-dt.max(0.0) / keep.max(1e-3)).exp()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::data_effect::{DataBitmap, DataEmitter};

    fn point(kind: PointEffectKind, age: f32) -> PointEffect {
        PointEffect {
            kind,
            position: Vec3::new(30.0, 0.0, -40.0),
            age,
            strength: 1.0,
            seed: 1,
        }
    }

    #[test]
    fn the_drift_keeps_the_offset_within_a_texel() {
        let mut d = Drift::default();
        let mut passed = [0i64; 2];
        // 0.3 m/s east, 0.1 m/s north, for 100 steps of 0.1 s on 2 m texels: 3 m and 1 m.
        for _ in 0..100 {
            let s = d.advance(DVec2::new(0.3, -0.1), 0.1, 2.0);
            passed = [passed[0] + s[0], passed[1] + s[1]];
        }
        let total = DVec2::new(passed[0] as f64 * 2.0, passed[1] as f64 * 2.0) + d.offset;
        assert!((total - DVec2::new(3.0, -1.0)).length() < 1e-9, "{total}");
        assert!(d.offset.x >= 0.0 && d.offset.x < 2.0 && d.offset.y >= 0.0 && d.offset.y < 2.0);
        assert_eq!(passed, [1, -1]);
    }

    #[test]
    fn splashes_feed_foam_and_spread_with_their_age() {
        let data = DataEffects::default();
        let mut out = Vec::new();
        let cam = Vec3::new(10.0, 5.0, 0.0);
        foam_sources(
            &[point(PointEffectKind::WaterColumn, 1.0)],
            &data,
            cam,
            &mut out,
        );
        assert_eq!(out.len(), 1);
        assert_eq!([out[0][0], out[0][1]], [20.0, -40.0]);
        let young = out[0];
        foam_sources(
            &[point(PointEffectKind::WaterColumn, 5.0)],
            &data,
            cam,
            &mut out,
        );
        assert!(out[0][2] > young[2] && out[0][3] < young[3]);
        // A shell's splash is smaller; a fireball lays no foam.
        foam_sources(
            &[point(PointEffectKind::ShellSplash, 1.0)],
            &data,
            cam,
            &mut out,
        );
        assert!(out[0][2] < young[2]);
        foam_sources(
            &[point(PointEffectKind::Explosion, 1.0)],
            &data,
            cam,
            &mut out,
        );
        assert!(out.is_empty());
    }

    #[test]
    fn a_data_effect_feeds_foam_by_its_flat_white_sprites() {
        let sprite = |flat, colour: f32| DataBitmap {
            flat,
            life: 4.0,
            rate: 1.0,
            size: 10.0,
            opacity: 0.8,
            colours: vec![(0.0, Vec3::splat(colour))],
            ..Default::default()
        };
        let effect = |b: DataBitmap| DataEffect {
            emitters: vec![DataEmitter {
                life: 1.0,
                radius: 3.0,
                bitmaps: vec![b],
                ..Default::default()
            }],
            under_water: false,
        };
        let data = DataEffects {
            effects: vec![
                effect(sprite(true, 0.9)),
                effect(sprite(false, 0.9)),
                effect(sprite(true, 0.05)),
            ],
            ..Default::default()
        };
        let mut out = Vec::new();
        let at = |id: u16, age: f32| PointEffect {
            kind: PointEffectKind::Data(crate::effects::data_effect::DataEffectId(id)),
            ..point(PointEffectKind::Flash, age)
        };
        foam_sources(&[at(0, 2.0)], &data, Vec3::ZERO, &mut out);
        assert_eq!(out.len(), 1);
        assert!((out[0][2] - 8.0).abs() < 1e-5 && (out[0][3] - 0.8).abs() < 1e-5);
        // Over after the sprites' life; a standing sprite or a dark (oil) one lays none.
        foam_sources(
            &[at(0, 6.0), at(1, 2.0), at(2, 2.0)],
            &data,
            Vec3::ZERO,
            &mut out,
        );
        assert!(out.is_empty());
    }
}
