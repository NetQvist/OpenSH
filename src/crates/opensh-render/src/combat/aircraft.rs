use super::*;

/// A trail drawn by the data's effect (`false`: none registered): its generators run
/// along the aircraft's path since it was first damaged ([`data_effect::emit_along`],
/// `effects/particles.md`, "Aircraft"), each particle starting where the aircraft was.
fn data_trail(
    t: &SmokeTrail,
    now: f64,
    v: &View,
    density: f32,
    wind: Vec3,
    past: &dyn Fn(f32) -> Vec3,
    d: &mut Derived,
) -> bool {
    use crate::effects::data_effect;
    let Some(fx) = t.effect.and_then(|id| v.data.get(id)) else {
        return false;
    };
    let along = data_effect::Along {
        now,
        start: f64::NEG_INFINITY,
        path: past,
        rotation: glam::Quat::IDENTITY,
        seed: t.seed ^ 0x706c_616e,
        density,
        wind,
        ceiling: None,
        under_water: false,
        split: 1,
        spread: 0.0,
    };
    let layer = |b: &crate::effects::DataBitmap| v.data.layer(b);
    let mut g = Vec::new();
    for (gi, e) in fx.emitters.iter().enumerate() {
        data_effect::emit_along(
            gi as u32, e.offset, e.radius, e.cone, &e.bitmaps, &layer, &along, &mut g,
        );
    }
    d.groups.push(g);
    true
}

pub(super) fn trail(t: &SmokeTrail, now: f64, v: &View, density: f32, wind: Vec3, d: &mut Derived) {
    let dn = t.density.clamp(0.0, 1.0);
    let (interval, life) = (0.1, 14.0);
    let dark = t.burning || t.falling;
    let base = (0.25 * t.size).clamp(0.6, 6.0);
    let past = |a: f32| {
        let fall = if t.falling {
            Vec3::Y * (0.5 * G * a * a)
        } else {
            Vec3::ZERO
        };
        // Where the aircraft was `a` seconds ago (constant velocity, or free fall).
        t.position - t.velocity * a - fall
    };
    if data_trail(t, now, v, density, wind, &past, d) {
        if t.burning {
            let base = (0.25 * t.size).clamp(0.6, 6.0);
            let flicker = 0.85 + 0.15 * (11.0 * now as f32 + t.seed as f32).sin();
            d.lights.push(light(
                t.position,
                Vec3::new(1.0, 0.42, 0.12),
                3.5 * (base * 2.0).powi(2) * flicker,
            ));
        }
        return;
    }
    let mut g = Vec::new();
    let count = scaled((life / interval) as u32, density);
    for (k, a) in emitted(now, interval / density, life, count) {
        let r = |j| rand3(t.seed, k, j);
        let pos = past(a)
            + horizontal(wind) * a
            + Vec3::Y * (if dark { 1.2 * a } else { 0.4 * a })
            + random_dir(t.seed, k, 1) * (0.3 * base * a.sqrt());
        let mut p = Particle::new(
            pos,
            base * (0.8 + 0.5 * r(3)) * (1.0 + 0.5 * a).powf(0.9),
            SpriteLayer::Puff,
        );
        p.albedo = Vec3::splat(if dark { 0.04 } else { 0.35 });
        p.extinction = if dark { 1.0 } else { 0.3 };
        p.opacity = (dn
            * 0.6
            * smoothstep(0.0, 0.3, a)
            * (-a / 7.0).exp()
            * (1.0 - smoothstep(0.8 * life, life, a)))
        .min(1.0);
        p.forward = 0.2;
        p.rotation = std::f32::consts::TAU * r(4);
        g.push(p);
    }
    if t.burning {
        // Flames licking back from the engine.
        let (fi, fl) = (0.04, 0.35);
        for (k, a) in emitted(now, fi / density, fl, scaled((fl / fi) as u32, density)) {
            let r = |j| rand3(t.seed ^ 0x666c_6d65, k, j);
            let f = a / fl;
            let pos = past(a) + random_dir(t.seed, k, 1) * (0.2 * base);
            let mut p = Particle::new(
                pos,
                base * (0.9 - 0.4 * f) * (0.7 + 0.6 * r(2)),
                SpriteLayer::Flame,
            );
            p.albedo = Vec3::ZERO;
            p.emissive = fire_color(1.0 - f) * 12.0 * (1.0 - f).powf(1.5);
            p.opacity = 0.6 * (1.0 - f);
            p.occlusion = 0.2;
            g.push(p);
        }
        let flicker = 0.85 + 0.15 * (11.0 * now as f32 + t.seed as f32).sin();
        d.lights.push(light(
            t.position,
            Vec3::new(1.0, 0.42, 0.12),
            3.5 * (base * 2.0).powi(2) * flicker,
        ));
    }
    d.groups.push(g);
}

pub(super) fn crash(c: &Crash, now: f64, v: &View, density: f32, wind: Vec3, d: &mut Derived) {
    let splash = &v.splash;
    let a = (now - c.time) as f32;
    if !(0.0..CRASH_LIFE).contains(&a) {
        return;
    }
    // The data's crash effect: drawn as its generators have it, the flash's light kept.
    if data_effect(
        v,
        c.effect,
        (c.position, glam::Quat::IDENTITY),
        (a, c.seed),
        density,
        wind,
        d,
    ) {
        if a < 0.4 {
            d.lights.push(light(
                c.position + Vec3::Y * (0.2 * c.size),
                Vec3::new(1.0, 0.7, 0.35),
                20.0 * c.size * c.size * (-a / 0.12).exp(),
            ));
        }
        return;
    }
    // The splash: a column about half the span high (*guess*).
    let col = PointEffect {
        kind: PointEffectKind::WaterColumn,
        position: c.position,
        age: a,
        strength: (c.size / 90.0).powi(3).clamp(1e-4, 1.0),
        seed: c.seed,
    };
    if a < PointEffectKind::WaterColumn.duration() {
        let mut g = Vec::new();
        water_column(
            &col,
            45.0,
            [
                scaled(50, density),
                scaled(14, density),
                scaled(14, density),
            ],
            wind,
            splash,
            &mut g,
        );
        d.groups.push(g);
    }
    // The fireball of the fuel, a smaller explosion than a torpedo's.
    let blast = PointEffect {
        kind: PointEffectKind::Explosion,
        position: c.position + Vec3::Y * (0.15 * c.size),
        age: a,
        strength: (c.size / 30.0).powi(3).clamp(1e-3, 4.0),
        seed: c.seed.wrapping_add(1),
    };
    if a < 40.0 * blast.strength.cbrt().max(1.0) {
        let mut g = Vec::new();
        explosion(&blast, density, wind, &mut g);
        d.groups.push(g);
    }
    crash_fire(c, now, (a, density, wind), d);
    // The blast's flash lights the sea for an instant.
    if a < 0.4 {
        d.lights.push(light(
            c.position + Vec3::Y * (0.2 * c.size),
            Vec3::new(1.0, 0.7, 0.35),
            20.0 * c.size * c.size * (-a / 0.12).exp(),
        ));
    }
}

/// The burning fuel of a crash on the water for about 45 s, fading (*guess*), its smoke and
/// its light; `a` is the crash's age.
fn crash_fire(c: &Crash, now: f64, (a, density, wind): (f32, f32, Vec3), d: &mut Derived) {
    let burn = 45.0;
    if a >= burn {
        return;
    }
    let fade = (-a / 18.0).exp() * (1.0 - smoothstep(0.7 * burn, burn, a));
    let radius = (0.3 * c.size).max(2.0);
    let mut g = Vec::new();
    let (fi, fl) = (0.05, 1.6);
    for (k, age) in emitted(now, fi / density, fl, scaled((fl / fi) as u32, density)) {
        let r = |j| rand3(c.seed ^ 0x6675_656c, k, j);
        let f = age / fl;
        let te = a - age;
        if te < 0.0 {
            continue;
        }
        let burn_fade = (-te / 18.0).exp() * (1.0 - smoothstep(0.7 * burn, burn, te));
        let dist = radius * r(0).sqrt();
        let ang = std::f32::consts::TAU * r(1);
        let pos = c.position
            + Vec3::new(ang.cos() * dist, 0.4 + 1.3 * age, ang.sin() * dist)
            + horizontal(wind) * (0.2 * age);
        let mut p = Particle::new(
            pos,
            (2.0 + 3.0 * r(2)) * (0.5 + 0.5 * burn_fade) * (1.0 - 0.4 * f),
            SpriteLayer::Flame,
        );
        p.albedo = Vec3::ZERO;
        p.emissive = fire_color(1.0 - f) * 10.0 * (1.0 - f).powf(1.5) * (0.7 + 0.6 * r(3));
        p.opacity = 0.55 * (1.0 - f) * burn_fade;
        p.occlusion = 0.2;
        g.push(p);
    }
    let (si, sl) = (0.4, 25.0);
    for (k, age) in emitted(now, si / density, sl, scaled((sl / si) as u32, density)) {
        let r = |j| rand3(c.seed ^ 0x736d_6f6b, k, j);
        let te = a - age;
        if te < 0.0 {
            continue;
        }
        let burn_fade = 1.0 - smoothstep(0.0, burn, te);
        let rise = 5.0 * 10.0 * (1.0 - (-age / 10.0).exp());
        let pos = c.position
            + Vec3::Y * (1.5 + rise)
            + horizontal(wind) * (0.9 * age)
            + random_dir(c.seed, k, 1) * (0.3 * radius * age.sqrt());
        let mut p = Particle::new(
            pos,
            radius * (0.8 + 0.4 * r(3)) * (1.0 + 0.2 * age).powf(0.9),
            SpriteLayer::Puff,
        );
        p.albedo = Vec3::splat(0.05);
        p.extinction = 1.0;
        p.opacity = 0.75 * smoothstep(0.0, 1.0, age) * (-age / 18.0).exp() * burn_fade;
        p.emissive = fire_color(0.4) * 3.0 * (-age / 1.5).exp() * burn_fade;
        p.rotation = std::f32::consts::TAU * r(4);
        g.push(p);
    }
    d.groups.push(g);
    let size = (0.6 * radius).max(2.0);
    d.lights.push(light(
        c.position + Vec3::Y * (0.6 * size),
        Vec3::new(1.0, 0.42, 0.12),
        3.5 * size * size * fade,
    ));
}
