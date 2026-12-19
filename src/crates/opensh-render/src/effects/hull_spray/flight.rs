//! Flight of the hull spray and the drain jets (documentation/rendering/effects/particles.md).

use super::*;

/// Steps of the integration of a particle's flight over its curves.
const STEPS: usize = 6;

/// Point the streak along the flow past the stem. The size curve supplies
/// the patch length. The flying fringe is fine and the landed water thins
/// and fades as it spreads. Motion vectors take the world velocity.
pub(super) fn bow_streak(
    p: &mut Particle,
    ctx: &EmitterCtx<'_, '_>,
    launch: &Launch,
    b: &DataBitmap,
    sea: f32,
    launch_vy: Option<f32>,
    [width, length]: [f32; 2],
) {
    let t = launch.t;
    let mut velocity = launch.throw * curve_at(&b.speed_curve, t) + launch.carry - ctx.velocity;
    velocity.y = if p.pos.y <= sea {
        0.0
    } else {
        launch_vy.unwrap_or(velocity.y + launch.vy)
    };
    let air = smoothstep(0.0, 0.35, p.pos.y - sea);
    let thickness = (0.48 + 0.25 * width - 0.24 * t) * (1.0 - 0.35 * air);
    p.streak = velocity.normalize_or_zero() * (p.size * (0.38 + 0.24 * length));
    p.size = (p.size * thickness).max(PIXELS_MIN * ctx.px);
    p.velocity = Some(velocity + Vec3::new(ctx.fwd.x, 0.0, ctx.fwd.y) * ctx.w.speed);
    p.edge_fade = 0.35;
    p.opacity *= 1.0 - 0.65 * smoothstep(0.25, 0.95, t);
}

/// Vertical speed, fall and integrated throw time for spray and drain bitmaps.
pub(crate) fn integrate(
    b: &DataBitmap,
    scales: &SprayScales,
    a: f32,
    life: f32,
) -> (f32, f32, f32) {
    let dt = a / STEPS as f32;
    let (mut vy, mut fall, mut along) = (0.0f32, 0.0f32, 0.0f32);
    for j in 0..STEPS {
        let tm = (j as f32 + 0.5) * dt / life;
        along += curve_at(&b.speed_curve, tm) * dt;
        let acc = -G * b.weight * scales.weight * curve_at(&b.weight_curve, tm);
        fall += (vy + 0.5 * acc * dt) * dt;
        vy += acc * dt;
    }
    (vy, fall, along)
}

/// A vector within `cone` radians of `dir`, as long as `dir`.
pub(crate) fn in_cone(dir: Vec3, cone: f32, u: f32, v: f32) -> Vec3 {
    let len = dir.length();
    if len <= 1e-6 || cone <= 1e-4 {
        return dir;
    }
    let d = dir / len;
    let cos_t = 1.0 - u * (1.0 - cone.min(std::f32::consts::PI).cos());
    let sin_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
    let phi = TAU * v;
    let (a, b) = d.any_orthonormal_pair();
    (d * cos_t + (a * phi.cos() + b * phi.sin()) * sin_t) * len
}
