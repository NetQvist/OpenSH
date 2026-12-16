//! The data's cloud banks on the sky (`documentation/rendering/sky-banks.md`): soft, faint
//! sprites ("puffs") that the sky scene's emitters place around the viewer, as the sky's
//! own objects (fixed relative to the viewer, in the sky scene's units). The puffs are
//! placed in closed form from the time (no state): each lives its data life over and over,
//! reborn at a new random place on its bank's emission disc, so the banks are fully formed
//! from the first frame and creep along their own drift (`Wind.GlobalWind`), not the
//! weather's wind. Drawn by `pass::sky_banks` and lit in the sky pass like the cloud deck.

use glam::Vec3;

use crate::effects::data_effect::{DataBitmap, curve_at};
use crate::effects::rand3;
use crate::scene::TextureData;

/// How fast a puff fades as it grows around the viewer: its opacity over (half its size /
/// its distance) to this power (*our choice*: drawn as the data gives it, GWX's overhead
/// bank, hundreds of faint puffs each several times wider than its distance, veils the
/// whole sky in a flat grey; at 2 a lighter veil stays).
const ENCLOSED_FADE: f32 = 2.0;

/// The puff's half size over its distance above which it fades (*our fit*: about 30°
/// across).
const ENCLOSED_REACH: f32 = 0.27;

/// The puffs' opacity against the data's (*our fit* to the observer's screenshots of the
/// original with GWX: read as the data gives it, the banks only grey the sky a little,
/// where the screenshots show readable soft masses).
const OPACITY_FIT: f32 = 4.0;

/// The cloud banks of a data set, with the textures their puffs use.
#[derive(Debug, Clone, Default)]
pub struct SkyBanks {
    pub banks: Vec<SkyBank>,
    /// The puffs' textures (RGBA, sRGB colour).
    pub textures: Vec<TextureData>,
}

/// One emitter of the sky scene.
#[derive(Debug, Clone)]
pub struct SkyBank {
    /// Where it sits relative to the viewer (sky-scene units, engine axes).
    pub position: Vec3,
    /// Its emission disc's radius (sky-scene units) and cone (radians).
    pub radius: f32,
    pub cone: f32,
    /// Its own drift (sky-scene units per second).
    pub drift: Vec3,
    /// The puffs take the wake's colour (`UseShipWakeColor`).
    pub wake_tint: bool,
    /// Its puff layers: the texture index and the data's bitmap, in sky-scene units
    /// (sizes and speeds) and seconds.
    pub layers: Vec<(u16, DataBitmap)>,
}

/// One puff as drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Puff {
    /// Relative to the viewer (sky-scene units).
    pub position: Vec3,
    /// Width (sky-scene units).
    pub size: f32,
    /// Linear colour (the keys' grey, tinted) and opacity.
    pub colour: Vec3,
    pub opacity: f32,
    /// The sprite's turn (radians).
    pub rotation: f32,
    pub texture: u16,
}

/// The puffs of `banks` at `time` (s), the wake's colour `tint` (linear) on the banks that
/// take it.
pub(crate) fn puffs(banks: &[SkyBank], time: f64, tint: Vec3, out: &mut Vec<Puff>) {
    out.clear();
    for (bi, bank) in banks.iter().enumerate() {
        let axis_tint = if bank.wake_tint { tint } else { Vec3::ONE };
        for (li, (texture, b)) in bank.layers.iter().enumerate() {
            // As many as the data keeps alive: its rate over a life, at most its cap.
            let alive = (b.rate.max(0.0) * b.life.max(0.0)).ceil() as u32;
            let n = if b.max > 0 { alive.min(b.max) } else { alive };
            let key = ((bi as u32) << 16) ^ ((li as u32) << 8) ^ 0x5b_7c;
            for i in 0..n {
                let r0 = |k: u32| rand3(key, i, k);
                let life = (b.life + b.life_variation * (2.0 * r0(0) - 1.0)).max(1.0);
                // Spread evenly over the life, so the bank is formed from the start.
                let cycle =
                    time / f64::from(life) + (f64::from(i) + f64::from(r0(1))) / f64::from(n);
                let k = cycle.floor();
                let s = (cycle - k) as f32;
                let age = s * life;
                let born = k as i64 as u32;
                let r = |j: u32| rand3(key ^ born.wrapping_mul(0x9e37_79b9), i, j);
                let opacity = ((b.opacity + b.opacity_variation * (2.0 * r(1) - 1.0))
                    * curve_at(&b.opacity_curve, s))
                .clamp(0.0, 1.0);
                let size = (b.size + b.size_variation * (2.0 * r(2) - 1.0)).max(0.0)
                    * curve_at(&b.size_curve, s).max(0.0);
                if opacity <= 1e-4 || size <= 0.0 {
                    continue;
                }
                let up = b.direction.try_normalize().unwrap_or(Vec3::Y);
                let (across, around) = up.any_orthonormal_pair();
                let phi = std::f32::consts::TAU * r(3);
                let rho = bank.radius * r(4).sqrt();
                let dir = crate::effects::hull_spray::in_cone(b.direction, bank.cone, r(5), r(6));
                let speed = (b.speed + b.speed_variation * (2.0 * r(7) - 1.0)).max(0.0);
                let position = bank.position
                    + (across * phi.cos() + around * phi.sin()) * rho
                    + dir * (speed * age)
                    + bank.drift * (b.wind * age);
                // A puff around the viewer has no outline and would only veil the whole
                // sky: faded out as it encloses the viewer (*our choice*, [`ENCLOSED_FADE`]).
                let reach = (0.5 * size / position.length().max(1e-3) / ENCLOSED_REACH).max(1.0);
                let opacity = OPACITY_FIT * opacity / reach.powf(ENCLOSED_FADE);
                if opacity <= 1e-4 {
                    continue;
                }
                out.push(Puff {
                    position,
                    size,
                    colour: b.colour_at(s) * axis_tint,
                    opacity,
                    // The data's spin (0 in every bank: the flat puff textures stay level).
                    rotation: b.spin_variation * (2.0 * r(8) - 1.0),
                    texture: *texture,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bank() -> SkyBank {
        SkyBank {
            position: Vec3::new(0.0, 50.0, -1000.0),
            radius: 300.0,
            cone: 0.0,
            drift: Vec3::new(0.0, 0.0, -1.0),
            wake_tint: true,
            layers: vec![(
                0,
                DataBitmap {
                    max: 10,
                    life: 600.0,
                    rate: 1.4,
                    size: 55.0,
                    size_curve: vec![[0.0, 7.0], [0.2, 20.0]],
                    opacity: 0.045,
                    opacity_curve: vec![[0.0, 0.0], [0.05, 0.7], [0.4, 1.0], [0.6, 0.0]],
                    direction: Vec3::Y,
                    speed: 0.7,
                    wind: 1.0,
                    ..Default::default()
                },
            )],
        }
    }

    #[test]
    fn a_bank_is_formed_from_the_start_and_stays_put() {
        let mut out = Vec::new();
        for t in [0.0, 1.0e4, 3.7e6] {
            puffs(&[bank()], t, Vec3::ONE, &mut out);
            // Up to its cap, those past their visible share left out.
            assert!((3..=10).contains(&out.len()), "{t}: {}", out.len());
            for p in &out {
                assert!(p.position.distance(Vec3::new(0.0, 50.0, -1000.0)) < 300.0 + 600.0 * 2.0);
                assert!(p.opacity <= OPACITY_FIT * 0.045 + 1e-6);
            }
        }
    }

    #[test]
    fn the_same_time_places_the_same_puffs() {
        let (mut a, mut b) = (Vec::new(), Vec::new());
        puffs(&[bank()], 1234.5, Vec3::ONE, &mut a);
        puffs(&[bank()], 1234.5, Vec3::ONE, &mut b);
        assert_eq!(a, b);
    }
}
