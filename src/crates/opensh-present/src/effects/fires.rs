//! Fires of land sites under fire and of burning oil on the sea.

use super::*;

/// What a land site under fire shows ([`site_fires`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SiteDamage {
    /// Where it stands (mission frame; `y` its ground).
    pub position: DVec3,
    /// Health 0..1.
    pub health: f64,
    /// When it was destroyed (simulation seconds), if it is.
    pub destroyed_at: Option<f64>,
}

/// The smoke of a land site under fire (`to_render` places a mission-frame point): a
/// damaged site smoulders (a small [`SmokeKind::Fire`] as thick as it is damaged), a
/// destroyed one burns ([`SITE_FIRE_SIZE`]) for [`SITE_BURN`], then its column drifts off;
/// `None` once that is over or for an unhurt site. *Our choice*: the data gives land units
/// no fire or damage look (no wreck model, no zones' fires).
pub fn site_fires(
    site: u32,
    d: &SiteDamage,
    now: f64,
    to_render: impl Fn(DVec3) -> Vec3,
) -> Option<SmokeEmitter> {
    let position = to_render(d.position + DVec3::Y * SITE_FIRE_HEIGHT);
    let seed = site.wrapping_mul(0x5173_1E5D) ^ 0x7369_7465;
    match d.destroyed_at {
        Some(at) => {
            let out_for = (now - at - SITE_BURN).max(0.0) as f32;
            (out_for <= FIRE_SMOKE_LIFE).then_some(SmokeEmitter {
                position,
                velocity: Vec3::ZERO,
                size: SITE_FIRE_SIZE,
                density: 1.0,
                kind: SmokeKind::Fire,
                seed,
                out_for,
            })
        }
        None => {
            let hurt = (1.0 - d.health).clamp(0.0, 1.0) as f32;
            (hurt > 0.0).then_some(SmokeEmitter {
                position,
                velocity: Vec3::ZERO,
                size: SITE_SMOKE_SIZE * hurt.sqrt().max(0.3),
                density: hurt,
                kind: SmokeKind::Fire,
                seed,
                out_for: 0.0,
            })
        }
    }
}

/// The fires of a patch of burning oil (`to_render` places a mission-frame point on the
/// sea surface in the render frame): one at the centre, the others spread over the inner
/// part of the patch at seeded angles, each a [`SmokeKind::Fire`] (flames and a black
/// column) about half as wide as its share of the patch (*our fit* to the observed fire
/// on the water by the broken C2: one tall column, not a wall of flame). At `now` past
/// the patch's full burn the flames are out and its column lingers ([`oil_out_for`]).
pub fn oil_fires(
    oil: &opensh_sim::fire::BurningOil,
    unit: u32,
    k: u32,
    now: f64,
    to_render: impl Fn(DVec3) -> Vec3,
) -> Vec<SmokeEmitter> {
    let n = ((oil.radius / OIL_FIRE_SPACING).ceil() as usize).clamp(1, OIL_FIRES);
    let seed = unit.wrapping_mul(0x2C1B_3C6D) ^ k.wrapping_mul(0x297A_2D39) ^ 0x6f69_6c66;
    let out_for = oil_out_for(oil, now);
    // The column in the air came from the full fire; nothing new rises once it is out.
    let intensity = if out_for > 0.0 {
        1.0
    } else {
        oil.intensity.clamp(0.0, 1.0)
    };
    let size = ((0.6 * oil.radius / n as f64).clamp(3.0, 8.0) * intensity.sqrt()) as f32;
    (0..n)
        .map(|j| {
            let p = if j == 0 {
                oil.position
            } else {
                let a = std::f64::consts::TAU
                    * (j as f64 / (n - 1) as f64 + f64::from(seed % 997) / 997.0);
                let r = 0.55 * oil.radius;
                oil.position + DVec3::new(a.cos() * r, 0.0, a.sin() * r)
            };
            SmokeEmitter {
                position: to_render(p),
                velocity: Vec3::ZERO,
                size,
                density: intensity as f32,
                kind: SmokeKind::Fire,
                seed: seed.wrapping_add(j as u32 * 7919),
                out_for,
            }
        })
        .collect()
}

/// Seconds since a patch of burning oil went out as drawn (0 while it burns): its flames
/// end when the simulation's oil begins to die down ([`opensh_sim::fire::BurningOil::burn`],
/// from the data's burning-oil life), and its black column then drifts off over the
/// renderer's [`FIRE_SMOKE_LIFE`] instead of vanishing with the patch.
pub fn oil_out_for(oil: &opensh_sim::fire::BurningOil, now: f64) -> f32 {
    (now - oil.since.seconds() - oil.burn).max(0.0) as f32
}
