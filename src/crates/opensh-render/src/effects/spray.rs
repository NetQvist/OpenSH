//! Spray blown off the breaking crests in a storm (`documentation/rendering/effects/particles.md`,
//! "Storm spray"): above [`SPRAY_ONSET`] the wind tears white spray off the highest crests
//! near the camera and carries it downwind, where it falls back and thins out within
//! [`SPRAY_LIFE`].
//!
//! Stateless and anchored to the world: the sea round the camera is cut into cells of
//! [`SPRAY_CELL`] m on a world lattice (the render origin's world position from the
//! ocean, reduced cell by cell in `f64`), and each cell may throw spray at emission slots
//! of its own (a seeded phase, every [`SPRAY_INTERVAL`] s). A slot throws when a crest
//! stood at the cell's point at that moment: read from the sea now where that crest has
//! travelled since (at the waves' peak phase speed downwind), so a puff fades in and out
//! with the crest it came from and never pops. The camera only picks which cells are near
//! enough to draw ([`SPRAY_RANGE`]); a puff's place and look depend on the world and the
//! game's time alone.

use std::f32::consts::TAU;

use glam::{DVec2, Vec2, Vec3};

use super::particles::{G, Particle, ParticleGroups};
use super::rand3;
use super::sprites::SpriteLayer;
use opensh_core::math::smoothstep;

/// Wind (m/s) above which spray flies off the crests, and where it is full. *Our fit*
/// (Beaufort 7–8: "foam begins to be blown in streaks", "edges of crests break into
/// spindrift", 14–20 m/s, WMO sea-state code; the original's storm at 15 m/s shows soft
/// white over the breaking crests, none is seen at 10 m/s,
/// `notes/observed/presentation/sea-state.md`, `storm.md`).
pub(crate) const SPRAY_ONSET: f32 = 11.0;
pub(crate) const SPRAY_FULL: f32 = 18.0;
/// Lattice spacing (m), emission interval of a cell (s) and the life of a puff (s).
/// *Our choice*: one crest a few cells across throws a few puffs a second.
pub(crate) const SPRAY_CELL: f64 = 12.0;
pub(crate) const SPRAY_INTERVAL: f32 = 0.7;
pub(crate) const SPRAY_LIFE: f32 = 1.8;
/// No spray beyond this distance from the camera (m): a 2 m puff is a few pixels there.
pub(crate) const SPRAY_RANGE: f32 = 200.0;
/// A crest throws spray from this many standard deviations of the sea's height up, fully
/// from the second (*our choice*: about the highest 5 % of the sea, the crests that break).
const CREST_FROM: f32 = 1.3;
const CREST_FULL: f32 = 2.1;
/// Cells per side of a particle group (shaded together: self-shadow and haze).
const GROUP_CELLS: i64 = 4;

/// The sea as the spray reads it.
pub(crate) struct CrestSea<'a> {
    /// Displacement `(Dx, h, Dz)` of the surface point over a world reference point.
    pub displacement: &'a dyn Fn(DVec2) -> [f32; 3],
    /// World `(x, z)` of the render frame's origin.
    pub origin: DVec2,
    /// Render `y` of the mean sea level.
    pub level: f32,
    /// Standard deviation of the sea's height (m).
    pub height_std: f32,
    /// Phase speed of the waves' peak (m/s).
    pub crest_speed: f32,
}

/// How strong the spray is at wind `u` (m/s): 0 below [`SPRAY_ONSET`], 1 from
/// [`SPRAY_FULL`].
pub(crate) fn spray_strength(u: f32) -> f32 {
    smoothstep(SPRAY_ONSET, SPRAY_FULL, u)
}

/// The spray off the crests round `camera`, a group per block of cells, into `out`.
pub(crate) fn crest_spray(
    sea: &CrestSea<'_>,
    wind: Vec3,
    time: f64,
    density: f32,
    camera: Vec3,
    out: &mut ParticleGroups,
) {
    let wind = Vec2::new(wind.x, wind.z);
    let u = wind.length();
    let strength = spray_strength(u);
    let above = camera.y - sea.level;
    if strength < 0.01 || above > SPRAY_RANGE || sea.height_std <= 0.0 {
        return;
    }
    let dir = wind / u;
    let reach = (SPRAY_RANGE * SPRAY_RANGE - above * above).max(0.0).sqrt();
    let cell = SPRAY_CELL;
    let eye = sea.origin + DVec2::new(f64::from(camera.x), f64::from(camera.z));
    let lo = ((eye - f64::from(reach)) / cell).floor();
    let hi = ((eye + f64::from(reach)) / cell).ceil();
    let (i0, j0, i1, j1) = (lo.x as i64, lo.y as i64, hi.x as i64, hi.y as i64);
    let interval = SPRAY_INTERVAL / density.clamp(0.1, 1.0);
    let slots = (SPRAY_LIFE / interval).ceil() as i64 + 1;
    let level = sea.level;
    let (from, full) = (CREST_FROM * sea.height_std, CREST_FULL * sea.height_std);
    // Blocks of cells, each one group.
    let block = |v: i64| v.div_euclid(GROUP_CELLS);
    for bi in block(i0)..=block(i1) {
        for bj in block(j0)..=block(j1) {
            let group = out.start();
            for i in (bi * GROUP_CELLS).max(i0)..((bi + 1) * GROUP_CELLS).min(i1 + 1) {
                for j in (bj * GROUP_CELLS).max(j0)..((bj + 1) * GROUP_CELLS).min(j1 + 1) {
                    let corner = DVec2::new(i as f64, j as f64) * cell;
                    let local = corner - sea.origin;
                    let near = Vec2::new(local.x as f32, local.y as f32)
                        + Vec2::splat(0.5 * cell as f32)
                        - Vec2::new(camera.x, camera.z);
                    if near.length() > reach + cell as f32 {
                        continue;
                    }
                    let seed = cell_seed(i, j);
                    let phase = f64::from(rand3(seed, 0, 0)) * f64::from(interval);
                    let newest = ((time - phase) / f64::from(interval)).floor() as i64;
                    for k in (newest - slots + 1)..=newest {
                        let born = phase + k as f64 * f64::from(interval);
                        let age = (time - born) as f32;
                        if !(0.0..SPRAY_LIFE).contains(&age) {
                            continue;
                        }
                        let slot = seed ^ (k as u32).wrapping_mul(0x9E37_79B9);
                        let r = |a| rand3(slot, 1, a);
                        let jitter = DVec2::new(f64::from(r(0)), f64::from(r(1))) * cell;
                        // The crest that stood here then has run on downwind since.
                        let run = dir * (sea.crest_speed * age);
                        let now = corner + jitter + DVec2::new(f64::from(run.x), f64::from(run.y));
                        let d = (sea.displacement)(now);
                        let crest = smoothstep(from, full, d[1]);
                        if crest < 0.02 {
                            continue;
                        }
                        let at = now - sea.origin;
                        let start = Vec2::new(at.x as f32 + d[0], at.y as f32 + d[2]) - run;
                        let mut spray = puff(
                            start,
                            level + d[1],
                            age,
                            dir,
                            u,
                            sea.crest_speed,
                            crest * strength,
                            r,
                        );
                        // Mist mixes back into the breaking water as it falls.
                        spray.opacity *= smoothstep(-0.5, 0.0, spray.pos.y - level - d[1]);
                        if spray.opacity > 0.0 {
                            group.push(spray);
                        }
                    }
                }
            }
            out.finish();
        }
    }
}

/// One puff of spray thrown off a crest at `start` (render x, z) and height `y0`, `age`
/// seconds ago: carried downwind from the crest's speed up to most of the wind's
/// (relaxing over 0.18–0.4 s), thrown up 1.5–3.5 m/s and falling back slowed by the air,
/// growing and thinning out.
#[allow(clippy::too_many_arguments)]
fn puff(
    start: Vec2,
    y0: f32,
    age: f32,
    dir: Vec2,
    wind: f32,
    crest_speed: f32,
    strength: f32,
    r: impl Fn(u32) -> f32,
) -> Particle {
    let carry = 0.55 + 0.25 * r(2);
    // Fine mist follows the air sooner and settles more slowly. Integrate
    // linear drag on both axes with the same response time for each puff.
    let tau = 0.4 - 0.22 * r(2);
    let decay = (-age / tau).exp();
    let travel = tau * (1.0 - decay);
    let gain = carry * wind - crest_speed;
    let along = crest_speed * age + gain * (age - travel);
    let lateral = Vec2::new(-dir.y, dir.x) * (2.0 * r(3) - 1.0);
    let xz = start + dir * along + lateral * (1.0 + age);
    let up = 1.5 + 2.0 * r(4);
    let terminal = G * tau;
    let y = y0 + (up + terminal) * travel - terminal * age;
    let size = (0.8 + 1.2 * r(5)) * (1.0 + 0.8 * age);
    let mut p = Particle::new(Vec3::new(xz.x, y, xz.y), size, SpriteLayer::Spray);
    // Stretched along its flight (a streak of spindrift), seen side-on.
    let speed = crest_speed + gain * (1.0 - decay);
    let v = dir * speed + lateral;
    p.streak = Vec3::new(v.x, (up + terminal) * decay - terminal, v.y) * 0.15;
    p.edge_fade = 0.3;
    p.albedo = Vec3::splat(0.9);
    p.opacity = 0.6
        * strength
        * smoothstep(0.0, 0.15, age)
        * (1.0 - smoothstep(0.45 * SPRAY_LIFE, SPRAY_LIFE, age));
    p.extinction = 0.04;
    p.forward = 0.7;
    p.rotation = TAU * r(6);
    p
}

/// A cell's seed from its lattice indices.
fn cell_seed(i: i64, j: i64) -> u32 {
    let h = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    (h ^ (h >> 29)) as u32 ^ 0x7370_7279
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sea of long crests running along +x: `h = A cos(k (x − c t))`, no sideways
    /// displacement.
    fn swell(amp: f32, wavelength: f32, speed: f32, time: f64) -> impl Fn(DVec2) -> [f32; 3] {
        move |p: DVec2| {
            let k = TAU / wavelength;
            let phase = k as f64 * (p.x - f64::from(speed) * time);
            [0.0, amp * phase.cos() as f32, 0.0]
        }
    }

    fn spray(origin: DVec2, camera: Vec3, wind: f32, time: f64) -> Vec<Particle> {
        let sea_fn = swell(3.0, 80.0, 11.0, time);
        let sea = CrestSea {
            displacement: &sea_fn,
            origin,
            level: 0.0,
            height_std: 3.0 / 2f32.sqrt(),
            crest_speed: 11.0,
        };
        let mut out = ParticleGroups::default();
        crest_spray(&sea, Vec3::new(wind, 0.0, 0.0), time, 1.0, camera, &mut out);
        out.as_slice().concat()
    }

    #[test]
    fn spray_turns_down_and_falls_past_its_launch_height() {
        let at = |age| puff(Vec2::ZERO, 0.0, age, Vec2::X, 15.0, 6.0, 1.0, |_| 0.4);
        assert!(at(0.1).pos.y > 0.0);
        assert!(at(1.0).pos.y < -0.5);
        for age in [0.1, 0.8] {
            let velocity = (at(age + 0.001).pos - at(age - 0.001).pos) / 0.002;
            assert!((velocity - at(age).streak / 0.15).length() < 0.01);
        }
    }

    #[test]
    fn spray_flies_only_in_a_storm() {
        let cam = Vec3::new(0.0, 10.0, 0.0);
        assert!(spray(DVec2::ZERO, cam, 10.0, 100.0).is_empty());
        let storm = spray(DVec2::ZERO, cam, 15.0, 100.0);
        assert!(!storm.is_empty());
        assert!(storm.len() < 600, "{} puffs", storm.len());
        assert!(spray_strength(15.0) > 0.4 && spray_strength(15.0) < 0.8);
        // Only off the crests (from 1.3 σ up), never out of the troughs.
        let from = CREST_FROM * 3.0 / 2f32.sqrt();
        for p in &storm {
            assert!(p.pos.y > from - 0.51 && p.pos.y < 3.0 + 6.0, "{:?}", p.pos);
        }
        // Too high above the sea: nothing.
        assert!(spray(DVec2::ZERO, Vec3::new(0.0, 400.0, 0.0), 18.0, 100.0).is_empty());
    }

    #[test]
    fn spray_is_anchored_to_the_world_not_the_camera() {
        // The same world point seen with two render origins and two camera places: every
        // puff seen in both is at the same world place.
        let t = 250.0;
        let a = spray(DVec2::new(1000.0, 500.0), Vec3::new(0.0, 8.0, 0.0), 16.0, t);
        let b = spray(
            DVec2::new(1030.0, 480.0),
            Vec3::new(-10.0, 8.0, 40.0),
            16.0,
            t,
        );
        let world =
            |o: DVec2, p: &Particle| DVec2::new(o.x + f64::from(p.pos.x), o.y + f64::from(p.pos.z));
        let set_b: Vec<_> = b
            .iter()
            .map(|p| world(DVec2::new(1030.0, 480.0), p))
            .collect();
        let mut shared = 0;
        for p in &a {
            let w = world(DVec2::new(1000.0, 500.0), p);
            if set_b.iter().any(|q| q.distance(w) < 1e-2) {
                shared += 1;
            }
        }
        assert!(shared > a.len() / 2, "{shared} of {} shared", a.len());
    }

    #[test]
    fn a_puff_fades_in_and_out_and_flies_downwind() {
        // Follow puffs over time: none appears or vanishes at full opacity.
        let cam = Vec3::new(0.0, 10.0, 0.0);
        let mut max_jump: f32 = 0.0;
        let frames: Vec<Vec<Particle>> = (0..40)
            .map(|n| spray(DVec2::ZERO, cam, 17.0, 300.0 + f64::from(n) * 0.05))
            .collect();
        for w in frames.windows(2) {
            let total = |f: &[Particle]| f.iter().map(|p| p.opacity).sum::<f32>();
            max_jump = max_jump.max((total(&w[1]) - total(&w[0])).abs());
        }
        let mean = frames
            .iter()
            .map(|f| f.iter().map(|p| p.opacity).sum::<f32>())
            .sum::<f32>()
            / frames.len() as f32;
        assert!(mean > 0.0);
        assert!(max_jump < 0.25 * mean, "jump {max_jump} against {mean}");
        // A young puff is near its crest, an old one far downwind of where it started.
        let p = puff(Vec2::ZERO, 2.0, 1.5, Vec2::X, 17.0, 11.0, 1.0, |_| 0.5);
        assert!(p.pos.x > 11.0 * 1.5, "{:?}", p.pos);
        assert!(p.opacity < 0.2);
        let young = puff(Vec2::ZERO, 2.0, 0.3, Vec2::X, 17.0, 11.0, 1.0, |_| 0.5);
        assert!(young.opacity > 0.3 && young.pos.y > 2.0);
    }
}
