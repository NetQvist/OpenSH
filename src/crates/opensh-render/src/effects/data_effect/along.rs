use super::*;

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
    /// Particle density setting: thins the births evenly (the lattice stays put) of the
    /// bitmaps whose generators the data flags for it ([`DataBitmap::density`]).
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
    let split = e.split.max(1);
    if !(e.now.is_finite() && e.rotation.is_finite()) {
        return;
    }
    for (bi, b) in bitmaps.iter().enumerate() {
        let keep = b.density(e.density).clamp(0.0, 1.0);
        if keep <= 0.0 {
            continue;
        }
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
                super::super::particles::random_dir(key, i, 4) * (e.spread * a.sqrt() * r(5))
            } else {
                Vec3::ZERO
            };
            let mut pos = base + travel - Vec3::Y * fall + drift + e.wind * (b.wind * a);
            let mut size = (b.size + b.size_variation * (2.0 * r(6) - 1.0)).max(0.0)
                * curve_at(&b.size_curve, s).max(0.0);
            let mut fade = 1.0;
            if e.under_water
                && let Some(top) = e.ceiling
            {
                // Rising gas expands as pressure falls. The bitmap's size curve
                // gives the diameter at release pressure (about 10 m per atm).
                let head = |y: f32| 10.1 + (top - y).max(0.0);
                size *= (head(base.y) / head(pos.y)).cbrt();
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
                // Under water no silver lining towards the sun (the bubbles show
                // none).
                p.forward = if e.under_water { 0.0 } else { 0.3 };
                p.extinction = 0.3;
            }
            out.push(p);
        }
    }
}
