use super::*;

pub(super) fn muzzle(
    f: &MuzzleFlash,
    now: f64,
    v: &View,
    density: f32,
    wind: Vec3,
    d: &mut Derived,
) {
    let a = (now - f.fired) as f32;
    if !(0.0..FLASH_LIFE).contains(&a) {
        return;
    }
    let turn = glam::Quat::from_rotation_arc(
        Vec3::NEG_Z,
        f.direction.try_normalize().unwrap_or(Vec3::NEG_Z),
    );
    if data_effect(
        v,
        f.effect,
        (f.position, turn),
        (a, f.seed),
        density,
        wind,
        d,
    ) {
        // The flash's light stays ours (the data's sprites do not light the scene).
        if a < 0.12 {
            let s = (f.calibre / 0.088).clamp(0.2, 3.0);
            d.lights.push(light(
                f.position,
                Vec3::new(1.0, 0.7, 0.35),
                900.0 * s * s * (-a / 0.025).exp(),
            ));
        }
        return;
    }
    // 1 = the 8.8 cm deck gun; the 2 cm flak is a fifth of it.
    let s = (f.calibre / 0.088).clamp(0.2, 3.0);
    let dir = f.direction.normalize();
    let mut g = Vec::new();
    if a < 0.12 {
        // A flash of about 25 ms (*guess*), very bright so bloom and the exposure react.
        let k = (-a / 0.025).exp();
        let core = (1.8 * s).max(v.px(f.position, 2.0));
        g.push(glow(
            f.position + dir * (0.6 * s),
            core,
            FLASH_COLOR * (300.0 * k),
        ));
        g.push(streak(
            f.position + dir * (1.4 * s),
            dir * (1.4 * s),
            (0.55 * s).max(v.px(f.position, 1.5)),
            Vec3::new(1.0, 0.6, 0.25) * (150.0 * k),
        ));
        d.lights.push(light(
            f.position + dir * (1.0 * s),
            Vec3::new(1.0, 0.7, 0.35),
            900.0 * s * s * k,
        ));
    }
    // Powder smoke: puffs thrown forward, then drifting and thinning (*guess*).
    for j in 0..scaled(5, density) {
        let r = |k| rand3(f.seed ^ 0x6d7a_6c65, j, k);
        let t = a - 0.015 * j as f32;
        if t <= 0.0 {
            continue;
        }
        let out = s * (1.0 + 5.0 * (1.0 - (-t / 0.5).exp()) * (0.4 + 0.6 * r(0)));
        let pos = f.position
            + dir * out
            + random_dir(f.seed, j, 1) * (0.4 * s * t.sqrt())
            + Vec3::Y * (0.25 * t)
            + horizontal(wind) * (0.7 * t);
        let mut p = Particle::new(
            pos,
            s * (1.0 + 0.8 * r(2)) * (1.0 + 0.7 * t).powf(0.7),
            SpriteLayer::Puff,
        );
        p.albedo = Vec3::splat(0.6);
        p.opacity = 0.3
            * smoothstep(0.0, 0.15, t)
            * (-t / 2.5).exp()
            * (1.0 - smoothstep(0.7 * FLASH_LIFE, FLASH_LIFE, a));
        p.forward = 0.3;
        p.extinction = 0.2;
        p.rotation = std::f32::consts::TAU * r(3);
        g.push(p);
    }
    d.groups.push(g);
}

/// Position of a shell `u` seconds after it left: straight in the horizontal plane at a
/// constant speed, with gravity bending the path (a vacuum trajectory through both ends).
pub(super) fn shell_at(s: &ShellVisual, u: f32) -> Vec3 {
    let t = (s.impact - s.fired) as f32;
    s.origin.lerp(s.end, u / t) + Vec3::Y * (0.5 * G * u * (t - u))
}

pub(super) fn shell(s: &ShellVisual, now: f64, v: &View, wind: Vec3, d: &mut Derived) {
    if !s.tracer && s.trace.is_none() {
        return;
    }
    let t = (s.impact - s.fired) as f32;
    let a = (now - s.fired) as f32;
    if !(0.0..t).contains(&a) {
        return;
    }
    if let Some(trace) = &s.trace {
        data_trace(s, trace, a, v, d);
        return;
    }
    let speed = s.origin.distance(s.end) / t;
    // A bright streak, 50 ms of flight long and no longer than 40 m (*guess*).
    let tail_len = (speed * 0.05).clamp(2.0, 40.0);
    let tail_t = tail_len / speed.max(1.0);
    let head = shell_at(s, a);
    let tail = shell_at(s, (a - tail_t).max(0.0));
    let half = 0.5 * (head - tail);
    if half.length() < 1e-3 {
        return;
    }
    let width = (0.12 + 6.0 * s.calibre)
        .clamp(0.12, 0.5)
        .max(v.px(head, 1.8));
    let mut g = vec![
        streak(tail + half, half, width, TRACER_COLOR * 9.0),
        glow(head, 2.5 * width, TRACER_COLOR * 12.0),
    ];
    // A thin smoke trail behind it, one puff every 60 ms of flight, 1 s long (*guess*).
    let dt = 0.06;
    let k0 = ((a - 1.0).max(0.0) / dt).ceil() as u32;
    let k1 = (a / dt).floor() as u32;
    for k in k0..k1.min(k0 + 18) {
        let u = k as f32 * dt;
        let age = a - u;
        let r = |j| rand3(s.seed ^ 0x7472_6163, k, j);
        let pos = shell_at(s, u)
            + horizontal(wind) * (0.6 * age)
            + Vec3::Y * (0.3 * age)
            + random_dir(s.seed, k, 3) * (0.2 * age);
        let mut p = Particle::new(
            pos,
            (0.4 + 0.5 * age) * (s.calibre / 0.02).clamp(0.6, 2.5),
            SpriteLayer::Puff,
        );
        p.albedo = Vec3::splat(0.7);
        p.opacity = 0.10 * smoothstep(0.0, 0.1, age) * (-age / 0.5).exp();
        p.forward = 0.3;
        p.extinction = 0.05;
        p.rotation = std::f32::consts::TAU * r(4);
        g.push(p);
    }
    d.groups.push(g);
}

/// The data's trace of a round `a` seconds after it left: one additive streak per segment
/// of the span behind the head, as wide as the data's sprites there; at least a pixel wide,
/// its radiance thinned by the widening so a far round stays as bright in all as a near one.
fn data_trace(s: &ShellVisual, trace: &ShellTrace, a: f32, v: &View, d: &mut Derived) {
    let step = trace.span / TRACE_POINTS as f32;
    let mut g = Vec::with_capacity(TRACE_POINTS);
    for k in 0..TRACE_POINTS {
        let u0 = a - step * k as f32;
        if u0 <= 0.0 {
            break;
        }
        let (w, radiance) = (trace.width[k], trace.radiance[k]);
        if w <= 0.0 || radiance.max_element() <= 0.0 {
            continue;
        }
        let head = shell_at(s, u0);
        let tail = shell_at(s, (u0 - step).max(0.0));
        let half = 0.5 * (head - tail);
        let mid = tail + half;
        let drawn = w.max(v.px(mid, 1.0));
        g.push(streak(mid, half, drawn, radiance * (w / drawn)));
    }
    if !g.is_empty() {
        d.groups.push(g);
    }
}
