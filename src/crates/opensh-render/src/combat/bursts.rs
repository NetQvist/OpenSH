use super::*;

/// Strength of the library's shell splash (1 = 18 m high) for a projectile of `size` m:
/// about 15 m for 8.8 cm, 3 m for 2 cm, 36 m at most for a bomb (*guess*, scaled from
/// shell splashes of a few metres to a few tens of metres).
pub(super) fn splash_strength(size: f32) -> f32 {
    ((size / 0.1).powf(3.6)).clamp(1e-4, 8.0)
}

pub(super) fn burst(b: &Burst, now: f64, v: &View, density: f32, wind: Vec3, d: &mut Derived) {
    let a = (now - b.time) as f32;
    if a < 0.0 {
        return;
    }
    // A bomb's or charge's splash (or the heaviest shells') throws a shock ring over the
    // sea, with the data's splash or OpenSH's own.
    if b.kind == BurstKind::Splash && b.size >= RING_MIN_SIZE && a < RING_LIFE {
        let mut g = Vec::new();
        shock_ring(b.position, (a, ring_scale(b.size)), b.seed, density, &mut g);
        d.groups.push(g);
    }
    if a < crate::effects::data_effect::MAX_DURATION
        && data_effect(
            v,
            b.effect,
            (b.position, glam::Quat::IDENTITY),
            (a, b.seed),
            density,
            wind,
            d,
        )
    {
        return;
    }
    match b.kind {
        BurstKind::Splash => burst_splash(b, a, (v, density, wind), d),
        BurstKind::Flak => burst_flak(b, a, (v, density, wind), d),
        BurstKind::Hit => burst_hit(b, a, (v, density, wind), d),
    }
}

/// The splash of burst `b` at age `a`.
fn burst_splash(b: &Burst, a: f32, (v, density, wind): (&View, f32, Vec3), d: &mut Derived) {
    let strength = splash_strength(b.size);
    let c = strength.cbrt();
    if a > SPLASH_LIFE * c.max(0.4) {
        return;
    }
    let k = c.clamp(0.25, 1.0);
    let e = PointEffect {
        kind: PointEffectKind::ShellSplash,
        position: b.position,
        age: a,
        strength,
        seed: b.seed,
    };
    let mut g = Vec::new();
    water_column(
        &e,
        18.0,
        [
            scaled((32.0 * k) as u32, density),
            scaled((8.0 * k) as u32, density),
            scaled((10.0 * k) as u32, density),
        ],
        wind,
        &v.splash,
        &mut g,
    );
    d.groups.push(g);
}

/// The flak of burst `b` at age `a`.
fn burst_flak(b: &Burst, a: f32, (v, density, wind): (&View, f32, Vec3), d: &mut Derived) {
    if a > FLAK_LIFE {
        return;
    }
    // Burst radius 6 m for 8.8 cm, 3 m for 2 cm (*guess*; a flak burst's cloud was
    // some ten metres across, *historical* order of magnitude).
    let radius = (6.0 * (b.size / 0.088).sqrt()).clamp(2.0, 10.0);
    let mut g = Vec::new();
    if a < 0.08 {
        let k = (-a / 0.02).exp();
        g.push(glow(
            b.position,
            (2.0 * radius).max(v.px(b.position, 2.0)),
            Vec3::new(1.0, 0.75, 0.4) * (250.0 * k),
        ));
        d.lights.push(light(
            b.position,
            Vec3::new(1.0, 0.8, 0.5),
            4000.0 * (radius / 6.0).powi(2) * k,
        ));
    }
    for j in 0..scaled(7, density) {
        let r = |k| rand3(b.seed ^ 0x666c_616b, j, k);
        let grow = 1.0 - (-a / 0.15).exp();
        let pos = b.position
            + random_dir(b.seed, j, 4) * (0.5 * radius * r(0) * grow)
            + Vec3::Y * (0.6 * a)
            + horizontal(wind) * (0.8 * a);
        let mut p = Particle::new(
            pos,
            radius * (0.6 + 0.6 * r(1)) * (0.15 + 0.85 * grow) * (1.0 + 0.04 * a),
            SpriteLayer::Puff,
        );
        p.albedo = Vec3::splat(0.03);
        p.extinction = 1.0;
        p.opacity = 0.85
            * smoothstep(0.0, 0.05, a)
            * (-a / 6.0).exp()
            * (1.0 - smoothstep(0.7 * FLAK_LIFE, FLAK_LIFE, a));
        p.emissive = fire_color(0.5) * (6.0 * (-a / 0.15).exp());
        p.rotation = std::f32::consts::TAU * r(2);
        g.push(p);
    }
    d.groups.push(g);
}

/// The hit of burst `b` at age `a`.
fn burst_hit(b: &Burst, a: f32, (v, density, wind): (&View, f32, Vec3), d: &mut Derived) {
    if a > HIT_LIFE {
        return;
    }
    let s = (b.size / 0.088).clamp(0.2, 3.0);
    let mut g = Vec::new();
    if a < 0.1 {
        let k = (-a / 0.02).exp();
        g.push(glow(
            b.position,
            (1.2 * s).max(v.px(b.position, 2.0)),
            Vec3::new(1.0, 0.7, 0.35) * (200.0 * k),
        ));
        d.lights.push(light(
            b.position,
            Vec3::new(1.0, 0.7, 0.35),
            500.0 * s * s * k,
        ));
    }
    // Sparks thrown out on ballistic paths.
    for j in 0..scaled(6, density) {
        let r = |k| rand3(b.seed ^ 0x7370_726b, j, k);
        let t = a;
        if t > 0.7 * (0.5 + r(3)) {
            continue;
        }
        let dir = random_dir(b.seed, j, 5);
        let vel = dir * (6.0 + 10.0 * r(0)) * s.sqrt();
        let pos = b.position + vel * t - Vec3::Y * (0.5 * G * t * t);
        let half = (vel - Vec3::Y * (G * t)) * 0.03;
        g.push(streak(
            pos,
            half,
            (0.05 * s.sqrt()).max(v.px(pos, 1.5)),
            TRACER_COLOR * 30.0,
        ));
    }
    for j in 0..scaled(3, density) {
        let r = |k| rand3(b.seed ^ 0x6869_7473, j, k);
        let t = a - 0.03 * j as f32;
        if t <= 0.0 {
            continue;
        }
        let pos = b.position
            + random_dir(b.seed, j, 6) * (0.6 * s * t.sqrt())
            + Vec3::Y * (0.8 * t)
            + horizontal(wind) * (0.6 * t);
        let mut p = Particle::new(
            pos,
            s * (1.0 + 0.6 * r(0)) * (1.0 + 0.8 * t),
            SpriteLayer::Puff,
        );
        p.albedo = Vec3::splat(0.12);
        p.extinction = 0.5;
        p.opacity = 0.5 * smoothstep(0.0, 0.1, t) * (-t / 1.5).exp();
        p.rotation = std::f32::consts::TAU * r(1);
        g.push(p);
    }
    d.groups.push(g);
}

pub(super) fn store(s: &FallingStore, v: &View, d: &mut Derived) {
    let Some(dir) = s.velocity.try_normalize() else {
        return;
    };
    let half = dir * (0.5 * s.length);
    let width = s.diameter.max(v.px(s.position, 1.5));
    let mut p = Particle::new(s.position, width, SpriteLayer::Glow);
    p.streak = half;
    // Dark olive steel, lit by the sun and sky like any particle.
    p.albedo = match s.kind {
        StoreKind::Bomb => Vec3::new(0.07, 0.075, 0.06),
        StoreKind::DepthCharge => Vec3::new(0.09, 0.09, 0.085),
    };
    p.opacity = 1.0;
    p.extinction = 0.3;
    d.groups.push(vec![p]);
}

/// Wedges per propeller disc.
pub(super) const PROP_WEDGES: u32 = 10;

pub(super) fn prop(p: &PropDisc, v: &View, d: &mut Derived) {
    let axis = p.axis.normalize();
    let view = (p.hub - v.camera).try_normalize().unwrap_or(Vec3::NEG_Z);
    let facing = axis.dot(view).abs();
    let u = axis.any_orthonormal_vector();
    let w = axis.cross(u);
    // Seen edge-on the disc is a thin line: the wedges' width follows the facing.
    let across = (std::f32::consts::TAU * p.radius / PROP_WEDGES as f32) * (0.12 + 0.88 * facing);
    let mut g = Vec::new();
    for k in 0..PROP_WEDGES {
        let th = std::f32::consts::TAU * (k as f32 + 0.5) / PROP_WEDGES as f32;
        let radial = u * th.cos() + w * th.sin();
        let mut q = Particle::new(
            p.hub + radial * (0.5 * p.radius),
            (1.5 * across).max(v.px(p.hub, 1.0)),
            SpriteLayer::Glow,
        );
        q.streak = radial * (0.5 * p.radius);
        q.albedo = Vec3::splat(0.12);
        q.opacity = 0.2 * p.strength.min(1.0);
        q.extinction = 0.1;
        g.push(q);
    }
    d.groups.push(g);
}
