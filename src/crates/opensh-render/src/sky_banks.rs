//! The data's cloud banks on the sky (`documentation/rendering/sky-banks.md`): soft, faint
//! sprites ("puffs") that the sky scene's emitters place around the viewer, as the sky's
//! own objects (fixed relative to the viewer, in the sky scene's units). The puffs are
//! placed in closed form from the time (no state): each lives its data life over and over,
//! reborn at a new random place on its bank's emission disc, so the banks are fully formed
//! from the first frame and creep along their own drift (`Wind.GlobalWind`), not the
//! weather's wind. Drawn by `pass::sky_banks` and lit in the sky pass like the cloud deck;
//! the banks the data reflects are drawn mirrored too, for the sea (`ocean.wgsl`
//! `reflected_banks`). A bank whose `SphereRadius` sphere misses a view is not placed for it.
//! The sky scene's aurora object goes the same way, drawn only at the strength the
//! simulation gives each frame ([`SkyBank::aurora`], [`set_aurora`]).

use glam::{Mat4, Vec3, Vec4};

use crate::effects::data_effect::{DataBitmap, curve_at};
use crate::effects::rand3;
use crate::scene::TextureData;

/// The puffs' opacity against the data's. *Our fit* (with the GWX mod pack): read as the data gives it,
/// the overhead bank's hundreds of flat puffs (each wider than its height above the eye)
/// sum to an even pale veil that hides the data's cloud layer (straight up in heavy fog at
/// 19:35 sRGB 156, 165, 172 ± 2 even at 0.15 of it) where the wanted sky is its picture
/// and cloud layer with soft grey blotches (106, 129, 143 ± 14); without the banks 96, 118,
/// 132 ± 7; at this share 116, 134, 145 ± 5, the layer's streaks seen through the banks.
const OPACITY_FIT: f32 = 0.03;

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
    /// The emitter's sphere (`SphereRadius`, sky-scene units) round its place: *our
    /// reading*, the emitter's bounds, so a bank is placed for a view only when its sphere
    /// meets the view (GWX's 3000 holds the viewer: always).
    pub sphere_radius: f32,
    /// The sea reflects it (`WaterReflection` `Reflection`).
    pub reflected: bool,
    /// Its puff layers: the texture index and the data's bitmap, in sky-scene units
    /// (sizes and speeds) and seconds.
    pub layers: Vec<(u16, DataBitmap)>,
    /// The sky's northern lights, not a cloud bank: drawn at this strength only (none
    /// until [`set_aurora`] gives one). `None`: a cloud bank.
    pub aurora: Option<AuroraStrength>,
}

/// The aurora object's strength this frame (the simulation's northern lights,
/// `opensh_sim::sensors::aurora`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AuroraStrength {
    /// The multiple of the data's colour the puffs are drawn with.
    pub light: f32,
    /// The puffs' opacity before their opacity curve and texture, in place of the data's
    /// own (which holds the object hidden until it is driven); 0: not drawn.
    pub opacity: f32,
}

/// Gives the aurora banks of `banks` this frame's strength (`light` the colour's multiple,
/// `opacity` the puffs' opacity); cloud banks are left alone.
pub fn set_aurora(banks: &mut [SkyBank], light: f32, opacity: f32) {
    for a in banks.iter_mut().filter_map(|b| b.aurora.as_mut()) {
        *a = AuroraStrength {
            light: light.max(0.0),
            opacity: opacity.clamp(0.0, 1.0),
        };
    }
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
    /// The bank it belongs to (index into the banks).
    pub bank: u16,
}

/// Whether `bank`'s sphere (`SphereRadius` round its place; no sphere: its place alone)
/// meets the view `view_proj` (sky-scene units, the viewer at the origin): inside its side
/// planes and not wholly behind the viewer. The depth planes are left out: the puffs are
/// drawn on the far plane whatever their distance.
pub(crate) fn bank_in_view(bank: &SkyBank, view_proj: Mat4) -> bool {
    let m = view_proj.transpose();
    let (r0, r1, r3) = (m.x_axis, m.y_axis, m.w_axis);
    let c = bank.position.extend(1.0);
    let r = bank.sphere_radius.max(0.0);
    [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r3]
        .iter()
        .all(|p: &Vec4| {
            let len = p.truncate().length();
            len <= 0.0 || p.dot(c) >= -r * len
        })
}

/// The puffs of the banks `keep` keeps (by index) at `time` (s), the wake's colour `tint`
/// (linear) on the banks that take it.
pub(crate) fn puffs(
    banks: &[SkyBank],
    keep: impl Fn(usize) -> bool,
    time: f64,
    tint: Vec3,
    out: &mut Vec<Puff>,
) {
    out.clear();
    for (bi, bank) in banks.iter().enumerate().filter(|(i, _)| keep(*i)) {
        if bank
            .aurora
            .is_some_and(|a| a.opacity <= 0.0 || a.light <= 0.0)
        {
            continue;
        }
        let axis_tint = if bank.wake_tint { tint } else { Vec3::ONE };
        // The aurora's strength: its opacity in place of the data's, its colour's multiple
        // (a cloud bank: the data's opacity under the fit, its colour).
        let (base, fit, light) = match bank.aurora {
            Some(a) => (Some(a.opacity), 1.0, a.light),
            None => (None, OPACITY_FIT, 1.0),
        };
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
                let opacity = ((base.unwrap_or(b.opacity)
                    + b.opacity_variation * (2.0 * r(1) - 1.0))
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
                let opacity = fit * opacity;
                out.push(Puff {
                    position,
                    size,
                    colour: b.colour_at(s) * axis_tint * light,
                    opacity,
                    // The data's spin (0 in every bank: the flat puff textures stay level).
                    rotation: b.spin_variation * (2.0 * r(8) - 1.0),
                    texture: *texture,
                    bank: bi as u16,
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
            sphere_radius: 0.0,
            reflected: true,
            aurora: None,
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
            puffs(&[bank()], |_| true, t, Vec3::ONE, &mut out);
            // Up to its cap, those past their visible share left out.
            assert!((3..=10).contains(&out.len()), "{t}: {}", out.len());
            for p in &out {
                assert!(p.position.distance(Vec3::new(0.0, 50.0, -1000.0)) < 300.0 + 600.0 * 2.0);
                assert!(p.opacity <= OPACITY_FIT * 0.045 + 1e-6);
            }
        }
    }

    #[test]
    fn a_bank_is_in_a_view_by_its_sphere() {
        // Looking north (−z) with a 60° field: a bank 1000 north is in view, one 1000 south
        // only when its sphere reaches round the viewer.
        let view_proj =
            glam::camera::rh::proj::directx::perspective(60f32.to_radians(), 1.0, 10.0, 1.0);
        let mut b = bank();
        assert!(bank_in_view(&b, view_proj));
        b.position = Vec3::new(0.0, 50.0, 1000.0);
        assert!(!bank_in_view(&b, view_proj));
        b.sphere_radius = 900.0;
        assert!(!bank_in_view(&b, view_proj));
        // GWX's banks: 3000 round places 1100–1400 out hold the viewer.
        b.sphere_radius = 3000.0;
        assert!(bank_in_view(&b, view_proj));
        // Off to the side: in view once the sphere reaches past the side plane.
        b.position = Vec3::new(1000.0, 0.0, -100.0);
        b.sphere_radius = 0.0;
        assert!(!bank_in_view(&b, view_proj));
        b.sphere_radius = 900.0;
        assert!(bank_in_view(&b, view_proj));
    }

    #[test]
    fn the_aurora_is_drawn_only_at_its_strength() {
        let mut banks = vec![
            bank(),
            SkyBank {
                aurora: Some(AuroraStrength::default()),
                wake_tint: false,
                ..bank()
            },
        ];
        // The data holds the object hidden (a negative opacity); undriven it is not drawn.
        if let Some((_, b)) = banks[1].layers.first_mut() {
            b.opacity = -0.2;
        }
        let mut out = Vec::new();
        puffs(&banks, |_| true, 1234.5, Vec3::ONE, &mut out);
        assert!(out.iter().all(|p| p.bank == 0));
        let clouds: Vec<Puff> = out.clone();
        // Driven: its puffs at the strength's opacity (under their curve) and the colour's
        // multiple, no cloud fit; the cloud bank unchanged.
        set_aurora(&mut banks, 2.5, 0.3);
        assert_eq!(banks[0].aurora, None);
        puffs(&banks, |_| true, 1234.5, Vec3::ONE, &mut out);
        let (sky, aurora): (Vec<Puff>, Vec<Puff>) = out.iter().partition(|p| p.bank == 0);
        assert_eq!(sky, clouds);
        assert!(!aurora.is_empty());
        for p in &aurora {
            assert!(p.opacity > 0.0 && p.opacity <= 0.3 + 1e-6, "{}", p.opacity);
        }
        assert!(aurora.iter().any(|p| p.opacity > OPACITY_FIT));
        let white = aurora.iter().map(|p| p.colour.x).fold(0.0, f32::max);
        assert!((white - 2.5).abs() < 1e-5, "{white}");
        // Back to nothing.
        set_aurora(&mut banks, 0.0, 0.0);
        puffs(&banks, |_| true, 1234.5, Vec3::ONE, &mut out);
        assert!(out.iter().all(|p| p.bank == 0));
    }

    #[test]
    fn the_same_time_places_the_same_puffs() {
        let (mut a, mut b) = (Vec::new(), Vec::new());
        puffs(&[bank()], |_| true, 1234.5, Vec3::ONE, &mut a);
        puffs(&[bank()], |_| true, 1234.5, Vec3::ONE, &mut b);
        assert_eq!(a, b);
    }
}
