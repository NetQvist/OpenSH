use super::*;

/// Puffs of a continuous source alive at `time`, oldest first: (slot k, age).
pub(crate) fn emitted(
    time: f64,
    interval: f32,
    life: f32,
    count: u32,
) -> impl Iterator<Item = (u32, f32)> {
    let interval_f64 = f64::from(interval);
    let now = (time / interval_f64).floor();
    (0..count).rev().filter_map(move |i| {
        let k = now - f64::from(i);
        let age = (time - k * interval_f64) as f32;
        (age <= life).then_some((k.rem_euclid(4_294_967_296.0) as u32, age))
    })
}

/// Horizontal displacement of a puff `a` seconds old relative to where its source is now:
/// the source moved on at `v`, the puff relaxed from `v` to the wind `w` (time `tau`).
fn drift(v: Vec3, w: Vec3, a: f32, tau: f32) -> Vec3 {
    let (v, w) = (horizontal(v), horizontal(w));
    -v * a + w * a + (v - w) * tau * (1.0 - (-a / tau).exp())
}

/// Speed (m/s) at which a fire's smoke column keeps climbing once its first rush is spent
/// (*guess*: columns of burning ships stood hundreds of metres high).
pub(crate) const COLUMN_CLIMB: f32 = 2.0;

/// Time constant (s) in which a fire's column thins once the fire is out.
const OUT_THINNING: f32 = 25.0;

/// Brightness of a ship fire's flames (*our fit* to the observed burning C2 by day: bright
/// yellow-white cores under the black smoke, not soft orange).
const FLAME_GLOW: f32 = 22.0;

/// Funnel smoke or a fire's flames and smoke column.
/// Seconds between two funnel smoke puffs (*our choice*).
const FUNNEL_INTERVAL: f32 = 0.12;
/// Our puffs per the data's opacity: we draw about a tenth of the data's particles
/// (90 a second), each larger, so each carries more of the plume's cover (*tuned*).
const FUNNEL_OPACITY_GAIN: f32 = 2.5;
/// Time (s) over which a funnel puff loses its ship's speed (*our choice* for the data's
/// inertia 0: the gas leaves the funnel with some of it).
const FUNNEL_INERTIA_S: f32 = 0.6;

pub(super) fn smoke(
    s: &SmokeEmitter,
    funnel: &FunnelSmokeLook,
    (time, max_age): (f64, f32),
    density: f32,
    wind: Vec3,
    out: &mut Vec<Particle>,
) {
    let d = s.density.clamp(0.0, 1.5);
    match s.kind {
        SmokeKind::Funnel => {
            // A thin wisp after the data's generator (`FunnelSmokeLook`): short-lived,
            // faint puffs about the funnel's width that grow to about 2.5 × and are left
            // behind where they were blown out (the data's inertia 0: they hardly keep the
            // ship's speed), rising and drifting with the wind.
            let look = funnel;
            let life = look.life * 1.1;
            let count = scaled((life / FUNNEL_INTERVAL) as u32 + 1, density);
            for (k, a) in emitted(time, FUNNEL_INTERVAL / density, life, count) {
                let r = |j| rand3(s.seed, k, j);
                // Each puff's own life: ±10 % (the data's life variation, 1 s in 12).
                let t = a / (look.life * (0.9 + 0.2 * r(6)));
                if t >= 1.0 {
                    continue;
                }
                // Hot gas climbing steadily (*fit to the observed wisps*, which rise a few
                // tens of metres before they fade).
                let rise = (2.5 + r(0)) * a;
                let spread = random_dir(s.seed, k, 1) * (0.25 * s.size * a.sqrt());
                let pos = s.position
                    + drift(s.velocity, wind, a, FUNNEL_INERTIA_S)
                    + Vec3::Y * rise
                    + spread;
                let size = s.size * (0.8 + 0.4 * r(3)) * look.size_at(t);
                let mut p = Particle::new(pos, size, SpriteLayer::Puff);
                p.albedo = look.albedo;
                p.opacity = (d
                    * FUNNEL_OPACITY_GAIN
                    * look.opacity
                    * (0.6 + 0.8 * r(7))
                    * look.alpha_at(t))
                .min(1.0);
                p.forward = 0.25;
                p.rotation = TAU * r(4) + a * 0.05 * (r(5) - 0.5);
                out.push(p);
            }
        }
        SmokeKind::Fire => {
            // Flames: licking tongues, mostly additive; a big fire's reach higher and live
            // longer (about 3 × its size tall: 20 m for an 8 m hold fire; *our fit*: the
            // flames on a burning C2's break stand above the deck houses).
            let (interval, life) = (0.06, 0.9 + 0.08 * s.size.min(20.0));
            let rise = 5.0 + 0.9 * s.size.min(20.0);
            let count = scaled((life / interval) as u32, density);
            let flicker_seed = s.seed ^ 0x666c_616d;
            for (k, a) in emitted(time, interval / density, life.min(max_age), count) {
                // Born after the source went out: never.
                if a < s.out_for {
                    continue;
                }
                let r = |j| rand3(flicker_seed, k, j);
                let off = Vec3::new(r(0) - 0.5, 0.0, r(1) - 0.5) * (0.8 * s.size);
                let pos = s.position
                    + off
                    + Vec3::Y * (a * rise + 0.3 * s.size)
                    + horizontal(wind) * a * 0.3;
                let f = a / life;
                let size = s.size * 0.75 * (1.0 - 0.5 * f) * (0.7 + 0.6 * r(2));
                let mut p = Particle::new(pos, size, SpriteLayer::Flame);
                p.albedo = Vec3::ZERO;
                // Yellow-white over most of the tongue, orange only at its tip (a
                // burning C2's fires have yellow-white cores).
                p.emissive =
                    fire_color(1.0 - f * f) * FLAME_GLOW * (1.0 - f).powf(1.5) * (0.7 + 0.6 * r(3));
                p.opacity = 0.65 * (1.0 - f) * d.min(1.0);
                p.occlusion = 0.2;
                p.rotation = 0.3 * (r(4) - 0.5);
                out.push(p);
            }
            // The black column: hot smoke shoots up, then keeps climbing slowly (a buoyant
            // plume) while it widens, leans downwind and thins out (*guesses*; it used to
            // level off at about 60 m and swell into one opaque ball there).
            let (interval, life) = (0.3, super::super::FIRE_SMOKE_LIFE);
            let count = scaled((life / interval) as u32, density);
            for (k, a) in emitted(time, interval / density, life.min(max_age), count) {
                // Born after the source went out: never.
                if a < s.out_for {
                    continue;
                }
                let r = |j| rand3(s.seed, k, j);
                let rise_speed = 4.0 + 2.0 * r(0);
                let rise = rise_speed * 8.0 * (1.0 - (-a / 8.0).exp()) + COLUMN_CLIMB * a;
                let spread = random_dir(s.seed, k, 1) * (0.3 * s.size * a.sqrt());
                let pos = s.position
                    + drift(s.velocity, wind, a, 3.0)
                    + Vec3::Y * (rise + 0.5 * s.size)
                    + spread;
                let size = s.size * (1.0 + 0.5 * r(3)) * (1.0 + 0.1 * a);
                let mut p = Particle::new(pos, size, SpriteLayer::Puff);
                p.albedo = Vec3::splat(0.05);
                p.extinction = 1.0;
                p.opacity = (d
                    * 0.85
                    * smoothstep(0.0, 1.0, a)
                    * (-a / 18.0).exp()
                    * (1.0 - smoothstep(0.75 * life, life, a)))
                .min(1.0);
                // Out: the column left in the air thins as it drifts off (*guess*; kept
                // as dense, its last puffs hung on as one black ball).
                p.opacity *= (-s.out_for / OUT_THINNING).exp();
                // Lit from below by the flames while young.
                p.emissive = fire_color(0.4) * 3.0 * d * (-a / 1.5).exp();
                p.rotation = TAU * r(4) + a * 0.04 * (r(5) - 0.5);
                out.push(p);
            }
        }
    }
}

/// Fires within this distance (m) of each other share one column's worth of smoke (*our
/// fit*: a ship's burning holds and the oil fires along and behind it, some 25 in a row,
/// each with the data's full plume summed into one opaque black ball three ship lengths
/// wide; the observer's burning merchants show one tall leaning column or a few).
pub const FIRE_SHARE_RADIUS: f32 = 80.0;
/// Fires' smoke columns' worth in a frame at most (*our fit*, as [`FIRE_SHARE_RADIUS`]).
pub const MAX_FIRE_COLUMNS: f32 = 4.0;

/// The share of its smoke each fire at `fires` keeps (same order): one over the fires
/// burning within [`FIRE_SHARE_RADIUS`] of it (itself included), and all of them together
/// at most [`MAX_FIRE_COLUMNS`] columns' worth.
pub(crate) fn smoke_shares(fires: &[Vec3]) -> Vec<f32> {
    let r2 = FIRE_SHARE_RADIUS * FIRE_SHARE_RADIUS;
    let mut shares: Vec<f32> = fires
        .iter()
        .map(|p| {
            let near = fires
                .iter()
                .filter(|q| q.distance_squared(*p) <= r2)
                .count();
            1.0 / near.max(1) as f32
        })
        .collect();
    let total: f32 = shares.iter().sum();
    if total > MAX_FIRE_COLUMNS {
        let k = MAX_FIRE_COLUMNS / total;
        shares.iter_mut().for_each(|s| *s *= k);
    }
    shares
}

/// A fire as the data's fire effect plays it (`data_effect::emit_fire`): `spread` the radius
/// of its footprint, `big` its kind, `smoke_share` the share of its smoke it keeps
/// ([`smoke_shares`]). `false` (nothing drawn) without the data's effect.
#[allow(clippy::too_many_arguments)]
pub(super) fn data_fire(
    s: &SmokeEmitter,
    spread: f32,
    big: bool,
    (time, max_age, data): (f64, f32, &super::super::data_effect::DataEffects),
    density: f32,
    wind: Vec3,
    smoke_share: f32,
    out: &mut Vec<Particle>,
) -> bool {
    let Some(fx) = data.ship_fire.pick(big).and_then(|id| data.get(id)) else {
        return false;
    };
    super::super::data_effect::emit_fire(
        data,
        fx,
        super::super::data_effect::FireEmit {
            origin: s.position,
            velocity: s.velocity,
            spread,
            intensity: s.density.clamp(0.0, 1.0),
            time,
            max_age,
            seed: s.seed,
            density,
            wind,
            out_for: s.out_for,
            smoke_share,
        },
        out,
    );
    true
}

/// Particles of a sinking or burning ship (`sinking::derive`): fires, bubble streams,
/// bursts of escaping air at the waterline, oil burning on the water.
pub(super) fn ship_particles(
    src: &ShipParticles,
    (time, data): (f64, &super::super::data_effect::DataEffects),
    density: f32,
    (wind, sea_level): (Vec3, f32),
    smoke_share: f32,
    out: &mut Vec<Particle>,
) {
    match src {
        ShipParticles::Fire { .. } => ship_fire(src, (time, data), density, wind, smoke_share, out),
        ShipParticles::OilSpots { .. } => ship_oil_spots(src, data, density, sea_level, out),
        ShipParticles::Bubbles { .. } => ship_bubbles(src, time, density, out),
        ShipParticles::Burst { .. } => ship_burst(src, time, density, wind, out),
        ShipParticles::OilFire { .. } => ship_oil_fire(src, time, density, wind, out),
    }
}

/// A burning ship's fire: the data's zone fire, else the procedural smoke column.
fn ship_fire(
    src: &ShipParticles,
    (time, data): (f64, &super::super::data_effect::DataEffects),
    density: f32,
    wind: Vec3,
    smoke_share: f32,
    out: &mut Vec<Particle>,
) {
    let ShipParticles::Fire {
        position,
        velocity,
        size,
        intensity,
        big,
        damaged_for,
        seed,
    } = *src
    else {
        return;
    };
    let source = SmokeEmitter {
        position,
        velocity,
        size: size * intensity.clamp(0.0, 1.0).sqrt(),
        density: intensity,
        kind: SmokeKind::Fire,
        seed,
        out_for: 0.0,
    };
    if !data_fire(
        &source,
        size,
        big,
        (time, damaged_for, data),
        density,
        wind,
        smoke_share,
        out,
    ) {
        smoke(
            &source,
            &FunnelSmokeLook::default(),
            (time, damaged_for),
            density,
            wind,
            out,
        );
    }
}

/// Oil spots on the water from the data's slick effect.
fn ship_oil_spots(
    src: &ShipParticles,
    data: &super::super::data_effect::DataEffects,
    density: f32,
    sea_level: f32,
    out: &mut Vec<Particle>,
) {
    let ShipParticles::OilSpots {
        origin,
        age,
        fed,
        drift,
        scale,
        seed,
    } = *src
    else {
        return;
    };
    let Some(fx) = data.slick.and_then(|id| data.get(id)) else {
        return;
    };
    // One run of the generators, started anew every run while the oil is fed;
    // each run's spots stay where it began, drifting with the slick.
    let run = fx
        .emitters
        .iter()
        .map(|e| e.life)
        .fold(0.0, f32::max)
        .max(1.0);
    let last = fx.full_duration();
    let first = (((age - last) / run).floor().max(0.0)) as u32;
    let newest = (age.min(fed) / run).floor().max(0.0) as u32;
    for k in first..=newest.min(first + 8) {
        let start = k as f32 * run;
        if start > fed || start > age {
            break;
        }
        super::super::data_effect::emit(
            data,
            fx,
            super::super::data_effect::DataEmit {
                origin,
                age: age - start,
                scale,
                rotation: glam::Quat::IDENTITY,
                seed: seed ^ k.wrapping_mul(0x9e37_79b9),
                density,
                wind: drift,
                ceiling: None,
                sea: sea_level,
                root_chosen: false,
            },
            out,
        );
    }
}

/// Clusters of bubbles rising from a sinking hull.
fn ship_bubbles(src: &ShipParticles, time: f64, density: f32, out: &mut Vec<Particle>) {
    let ShipParticles::Bubbles {
        origin,
        spread,
        surface,
        rate,
        seed,
    } = *src
    else {
        return;
    };
    // Clusters of bubbles rise at about 0.8 m/s (*guess*; the data's bubble
    // generators live 10 s, `notes/formats/controllers/README.md`) and wobble; they end at the surface.
    let depth = (surface - origin.y).max(0.0);
    let life = (depth / 0.8).clamp(1.0, 40.0);
    // A soft, grainy column of fine bubbles widening upwards (*our fit* to the
    // observer's GWX shot from under water; the data's sinking bubbles draw 2–4 m
    // sprites growing to three times that): many wide, faint clusters.
    let interval = 0.12 / rate.max(0.05);
    let count = scaled((life / interval).ceil() as u32, density).min(320);
    for (k, a) in emitted(time, interval / density, life, count) {
        let r = |j| rand3(seed, k, j);
        let speed = 0.6 + 0.5 * r(0);
        let y = origin.y + speed * a;
        if y > surface - 0.2 {
            continue;
        }
        let ang = TAU * r(1);
        let wobble = 0.4 * (2.3 * a + TAU * r(2)).sin();
        let pos = origin
            + Vec3::new(ang.cos(), 0.0, ang.sin()) * (spread * r(3) + wobble)
            + Vec3::Y * (y - origin.y);
        let grow = 1.0 + 2.0 * (a / life);
        let mut p = Particle::new(pos, (1.5 + 1.5 * r(4)) * grow, SpriteLayer::Bubble);
        p.albedo = Vec3::splat(0.8);
        p.opacity = 0.45 * smoothstep(0.0, 0.5, a) * (1.0 - smoothstep(0.8 * life, life, a));
        p.forward = 0.5;
        p.extinction = 0.05;
        p.rotation = TAU * r(5);
        out.push(p);
    }
}

/// Bursts of escaping air and foam along the footprint's rim.
fn ship_burst(src: &ShipParticles, time: f64, density: f32, wind: Vec3, out: &mut Vec<Particle>) {
    let ShipParticles::Burst {
        centre,
        axis,
        half_length,
        half_width,
        rate,
        seed,
    } = *src
    else {
        return;
    };
    let side = glam::Vec2::new(-axis.y, axis.x);
    let on_rim = |r1: f32, r2: f32| {
        // A point on the footprint's rim, a little outside it.
        let perimeter = 4.0 * (half_length + half_width);
        let s = r1 * perimeter;
        let (u, v) = if s < 2.0 * half_length {
            (s - half_length, half_width)
        } else if s < 2.0 * half_length + 2.0 * half_width {
            (half_length, s - 2.0 * half_length - half_width)
        } else if s < 4.0 * half_length + 2.0 * half_width {
            (s - 3.0 * half_length - 2.0 * half_width, -half_width)
        } else {
            (-half_length, s - 4.0 * half_length - 3.0 * half_width)
        };
        let o = 1.0 + 1.5 * r2;
        let (u, v) = (u + u.signum() * o * 0.3, v + v.signum() * o);
        let q = axis * u + side * v;
        centre + Vec3::new(q.x, 0.0, q.y)
    };
    // Spray of bursting air: short white puffs thrown up a metre or two.
    let (interval, life) = (0.05 / rate.max(0.05), 2.2);
    let count = scaled((life / interval) as u32, density).min(120);
    for (k, a) in emitted(time, interval / density, life, count) {
        let r = |j| rand3(seed ^ 0x6275_7273, k, j);
        let v = 2.0 + 3.0 * r(0);
        let y = (v * a - 0.5 * G * a * a).max(0.0);
        let pos = on_rim(r(1), r(2)) + Vec3::Y * y + wind * 0.3 * a;
        let mut p = Particle::new(pos, 1.2 + 1.8 * r(3) + 1.2 * a, SpriteLayer::Spray);
        p.albedo = Vec3::splat(0.85);
        p.opacity = 0.75 * smoothstep(0.0, 0.1, a) * (1.0 - smoothstep(0.4 * life, life, a));
        p.forward = 0.5;
        p.extinction = 0.12;
        p.rotation = TAU * r(4);
        out.push(p);
    }
    // Low foam mist over the water (the data's sinking foam: 8 m puffs at opacity
    // 0.29 growing to 1.8 times, 30 s; we keep 20 s).
    let (interval, life) = (0.8 / rate.max(0.05), 20.0);
    let count = scaled((life / interval) as u32, density).min(60);
    for (k, a) in emitted(time, interval / density, life, count) {
        let r = |j| rand3(seed ^ 0x666f_616d, k, j);
        let pos = on_rim(r(0), r(1)) + Vec3::Y * 1.0 + wind * 0.5 * a;
        let grow = 1.0 + 0.8 * (a / life);
        let mut p = Particle::new(pos, 8.0 * (0.8 + 0.4 * r(2)) * grow, SpriteLayer::Puff);
        p.albedo = Vec3::splat(0.85);
        p.opacity = 0.29
            * rate.min(1.0)
            * smoothstep(0.0, 2.0, a)
            * (1.0 - smoothstep(0.5 * life, life, a));
        p.forward = 0.4;
        p.extinction = 0.1;
        p.rotation = TAU * r(3) + 0.02 * a;
        out.push(p);
    }
}

/// Flames over a burning oil slick.
fn ship_oil_fire(
    src: &ShipParticles,
    time: f64,
    density: f32,
    wind: Vec3,
    out: &mut Vec<Particle>,
) {
    let ShipParticles::OilFire {
        centre,
        radius,
        intensity,
        seed,
    } = *src
    else {
        return;
    };
    // Flames over the burning slick: the data's burning-oil fire lives 1.3 s × 2
    // and rises at 1.2 m/s × 1.1; its colours run yellow, orange-red, black.
    let (interval, life) = (0.02, 2.6);
    let count = scaled((life / interval) as u32, density).min(150);
    for (k, a) in emitted(time, interval / density, life, count) {
        let r = |j| rand3(seed, k, j);
        let d = radius * r(0).sqrt();
        let ang = TAU * r(1);
        let f = a / life;
        let pos = centre + Vec3::new(ang.cos() * d, 0.5 + 1.3 * a, ang.sin() * d) + wind * 0.2 * a;
        let size = (2.5 + 3.5 * r(2)) * (1.0 - 0.4 * f);
        let mut p = Particle::new(pos, size, SpriteLayer::Flame);
        p.albedo = Vec3::ZERO;
        p.emissive =
            fire_color(1.0 - f * f) * FLAME_GLOW * (1.0 - f).powf(1.5) * (0.7 + 0.6 * r(3));
        p.opacity = 0.55 * (1.0 - f) * intensity.min(1.0);
        p.occlusion = 0.2;
        p.rotation = 0.3 * (r(4) - 0.5);
        out.push(p);
    }
}
