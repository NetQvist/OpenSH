use super::*;

/// Brightness of a torpedo column's flash (its life from the data, [`SplashLook`]): *our
/// fit*: a white burst in the binocular view at 560 m.
const WATER_FLASH: f32 = 30.0;
/// A torpedo's white curtain ([`curtain`]): the time constant of its rise (s), how long it
/// stands at full height before it falls (s) and when it has fallen into mist (s). *Our
/// fit*: low at the hit, a tall fan above the masts 2 s later, a white wall
/// hiding the hull, gone (a low grey haze left) 3–4 s after the hit.
pub(crate) const CURTAIN_RISE: f32 = 0.4;
pub(crate) const CURTAIN_HOLD: f32 = 1.7;
pub(crate) const CURTAIN_GONE: f32 = 3.2;
/// "Albedo" of a curtain, above 1: a wall of white water is lit from all round (light
/// scattered on through the sheet, the sea's glare below) where a puff takes the light of
/// one sphere facing the camera. *Our fit*: the wall reads pure white in daylight,
/// 233 in sRGB under a clear noon sky, about the data's spray colour (226, 233, 233,
/// `$torp_great_explosion`); lit as spray (0.87) it drew grey, 150–160.
const CURTAIN_BRIGHTNESS: f32 = 1.6;
/// Half width of a curtain's top over its height (the fan flaring out as it rises; *our
/// fit*: three columns of a hit span about 60 m at the top, observed).
const CURTAIN_FLARE: f32 = 0.22;

/// A torpedo's white curtain (strength ≥ 1): a wall of white water standing from the sea
/// to its top as one sheet, not drops flying up one by one. Each puff has its place in the
/// wall (a height share `u` and a side offset that grows with the height: a fan) and
/// rises to it as `1 − e^(−t/CURTAIN_RISE)`; the wall stands until [`CURTAIN_HOLD`], then
/// sags and thins out by [`CURTAIN_GONE`], leaving the mist of [`water_column`].
pub(super) fn curtain(
    e: &PointEffect,
    height: f32,
    count: u32,
    wind: Vec3,
    look: &SplashLook,
    out: &mut Vec<Particle>,
) {
    let c = e.strength.cbrt();
    let (seed, age) = (e.seed, e.age);
    let big = e.strength.max(1.0).sqrt();
    let white = look.spray_albedo * (CURTAIN_BRIGHTNESS / SplashLook::SPRAY_BRIGHTNESS);
    for j in 0..count {
        let r = |k| rand3(seed, j, k);
        // Keep the foot, shaft and crown of each jet together even when the
        // density setting cuts the number of jets. Vary their reach and pitch.
        let jet = |k| rand3(seed, j / 4, k);
        let t = age - 0.12 * jet(1);
        if t <= 0.0 {
            continue;
        }
        let tier = j % 4;
        let u = (tier as f32 + 0.25 + 0.6 * r(0)) * 0.25;
        let hold = CURTAIN_HOLD + 0.4 * jet(6);
        let ang = TAU * jet(2);
        let dir = Vec3::new(ang.cos(), 0.0, ang.sin());
        let reach = height * (0.66 + 0.37 * jet(8));
        let flare = CURTAIN_FLARE * (0.35 + 1.2 * jet(3));
        let foot = c * (1.0 + 3.5 * jet(4));
        // The visible top runs down the jet as the water breaks into fine
        // spray. Individual drops sag under gravity while the sheet disperses.
        let shape = |t: f32| {
            let rise = 1.0 - (-t / (CURTAIN_RISE * (0.5 + 0.7 * u))).exp();
            let fall = (t - hold).max(0.0);
            let collapse = smoothstep(hold, CURTAIN_GONE + 0.5, t);
            let y = reach * u * rise * (1.0 - 0.64 * collapse) - 0.5 * G * fall * fall;
            (y, rise, collapse)
        };
        let place = |t: f32| {
            let (y, rise, collapse) = shape(t);
            let dist = foot + flare * reach * u * rise + 3.0 * collapse;
            let drift = wind * (t - 0.7).max(0.0) * (0.12 + 0.32 * u);
            e.position + dir * dist + Vec3::Y * y + drift
        };
        let (y, rise, collapse) = shape(t);
        let size = c
            * big
            * (3.4 + 2.2 * r(5))
            * (0.55 + 0.45 * rise)
            * (1.15 - 0.58 * u + 0.25 * collapse);
        if y < -0.5 * size {
            continue;
        }
        let layer = match tier {
            0 => SpriteLayer::Puff,
            1 | 2 if jet(9) < 0.45 => SpriteLayer::Spray,
            _ => SpriteLayer::Droplets,
        };
        let mut p = Particle::new(place(t), size, layer);
        p.velocity = Some(path_velocity(place, t));
        let axis = Vec3::Y + dir * (flare * (1.0 - smoothstep(hold - 0.5, hold + 0.6, t)));
        let length = reach * rise * (0.20 + 0.10 * r(7)) * (1.0 - 0.52 * collapse);
        p.streak = axis * if tier == 0 { 0.62 * length } else { length };
        p.opacity = smoothstep(0.0, 0.08, t)
            * (1.0 - smoothstep(hold, CURTAIN_GONE + 0.3 * r(3), t))
            * (0.74 + 0.26 * r(10));
        p.albedo = white;
        // Sunlit white water scattering on: it hardly shadows itself.
        p.extinction = 0.0;
        p.forward = 0.3;
        out.push(p);
    }
}

/// Spray, mist and base surge of a water column (`tall` m for strength 1).
pub(crate) fn water_column(
    e: &PointEffect,
    tall: f32,
    counts: [u32; 3],
    wind: Vec3,
    look: &SplashLook,
    out: &mut Vec<Particle>,
) {
    let c = e.strength.cbrt();
    let height = tall * c;
    let base = e.position;
    let age = e.age;
    let apex_time = (2.0 * height / G).sqrt();
    // A torpedo's (strength 1 and more): a short white flash at the foot of the column,
    // the data's additive splash of a torpedo explosion (`$Splash_water`: white, 0.8 s).
    if e.strength >= 1.0 && age < look.flash_life {
        let f = age / look.flash_life;
        let mut p = Particle::new(
            base + Vec3::Y * (0.15 * height),
            0.35 * height,
            SpriteLayer::Puff,
        );
        p.albedo = Vec3::ZERO;
        p.emissive = Vec3::new(1.0, 0.97, 0.92) * WATER_FLASH * (1.0 - f) * (1.0 - f);
        p.occlusion = 0.0;
        out.push(p);
    }
    // A torpedo's: a white curtain standing as one sheet; its mist comes as it falls.
    let torpedo = e.strength >= 1.0;
    let mist_start = if torpedo {
        curtain(e, height, counts[0], wind, look, out);
        CURTAIN_HOLD
    } else {
        0.4 * apex_time
    };
    column_spray(e, height, counts[0], wind, look, out);
    mist(e, (height, mist_start), counts[1], wind, out);
    base_surge(e, counts[2], wind, out);
}

/// The spray of a water column, thrown up and falling back slower (drag on the drops).
fn column_spray(
    e: &PointEffect,
    height: f32,
    count: u32,
    wind: Vec3,
    look: &SplashLook,
    out: &mut Vec<Particle>,
) {
    let c = e.strength.cbrt();
    let base = e.position;
    let seed = e.seed;
    let age = e.age;
    let torpedo = e.strength >= 1.0;
    // Column spray, thrown up and falling back slower (drag on the drops).
    for j in 0..if torpedo { 0 } else { count } {
        let r = |k| rand3(seed, j, k);
        let h = height * (0.3 + 0.7 * r(0).powf(0.7));
        let v = (2.0 * G * h).sqrt();
        let t = age - 0.3 * r(1);
        if t <= 0.0 {
            continue;
        }
        let t_apex = v / G;
        let rise = |t: f32| {
            if t < t_apex {
                v * t - 0.5 * G * t * t
            } else {
                h - 0.5 * 0.6 * G * (t - t_apex).powi(2)
            }
        };
        let ang = TAU * r(2);
        let dir = Vec3::new(ang.cos(), 0.0, ang.sin());
        let spread = (0.04 + 0.14 * r(3)) * v;
        let place = |t: f32| {
            let dist = 3.0 * c * r(4) + spread * 2.0 * (1.0 - (-t / 2.0).exp());
            let drift = wind * (t - 1.0).max(0.0) * 0.5;
            base + dir * dist + Vec3::Y * rise(t) + drift
        };
        let y = rise(t);
        // A torpedo's sheet: bigger drops of spray, overlapping into one white wall.
        let big = e.strength.max(1.0).sqrt();
        let size = c * big * (2.0 + 2.5 * r(5)) * (0.5 + 0.5 * (t / 0.5).min(1.0)) + 0.9 * t;
        if y < -0.3 * size {
            continue;
        }
        let end = t_apex + 2.5 + 2.0 * r(6);
        let mut p = Particle::new(place(t), size, SpriteLayer::Spray);
        p.velocity = Some(path_velocity(place, t));
        // The data's torpedo spray: opaque (opacity 1) and white (226, 233, 233).
        p.opacity = smoothstep(0.0, 0.08, t) * (1.0 - smoothstep(t_apex, end, t));
        p.albedo = look.spray_albedo;
        // White water scatters more than it shadows: a dense column stays white.
        p.extinction = 0.05;
        p.forward = 0.6;
        p.rotation = TAU * r(7);
        out.push(p);
    }
}

/// The mist of a collapsing column, drifting with the wind.
fn mist(
    e: &PointEffect,
    (height, mist_start): (f32, f32),
    count: u32,
    wind: Vec3,
    out: &mut Vec<Particle>,
) {
    let c = e.strength.cbrt();
    let base = e.position;
    let seed = e.seed;
    let age = e.age;
    // Mist from the collapsing column, drifting with the wind.
    for j in 0..count {
        let r = |k| rand3(seed ^ 0x6d69_7374, j, k);
        let torpedo = e.strength >= 1.0;
        let t = age - mist_start * (1.0 + if torpedo { 0.75 } else { 2.5 } * r(0));
        if t <= 0.0 {
            continue;
        }
        let ang = TAU * r(1);
        let place = |t: f32| {
            let (radius, y) = if torpedo {
                // Mist settles and spreads with the falling sheet, leaving a
                // thin bank at the surface instead of spawning high in clear air.
                let settle = (-t / 1.35).exp();
                (
                    c * (13.0 - 7.0 * settle),
                    height * (0.04 + 0.45 * r(3) * settle),
                )
            } else {
                (4.0 * c, (height * (0.15 + 0.7 * r(3)) - 0.3 * t).max(0.0))
            };
            base + Vec3::new(ang.cos(), 0.0, ang.sin()) * (radius * r(2))
                + Vec3::Y * y
                + wind * t * 0.8
        };
        let mut p = Particle::new(
            place(t),
            c * (7.0 + 5.0 * r(4)) * (1.0 + 0.12 * t),
            SpriteLayer::Puff,
        );
        p.velocity = Some(path_velocity(place, t));
        let decay = if torpedo { 3.5 } else { 7.0 };
        p.opacity = 0.35 * smoothstep(0.0, 1.5, t) * (-t / decay).exp();
        p.albedo = Vec3::splat(0.85);
        p.extinction = 0.12;
        p.forward = 0.5;
        p.rotation = TAU * r(5) + 0.02 * t;
        out.push(p);
    }
}

/// The base surge of a water column: a ring of spray rolling out over the water.
fn base_surge(e: &PointEffect, count: u32, wind: Vec3, out: &mut Vec<Particle>) {
    let c = e.strength.cbrt();
    let base = e.position;
    let seed = e.seed;
    let age = e.age;
    // Base surge: a ring of spray rolling out over the water.
    for j in 0..count {
        let r = |k| rand3(seed ^ 0x6261_7365, j, k);
        let t = age - 0.2;
        if t <= 0.0 {
            continue;
        }
        let ang = TAU * (j as f32 + 0.3 * r(0)) / count as f32;
        let speed = c * (5.0 + 4.0 * r(1));
        let place = |t: f32| {
            let dist = speed * 3.0 * (1.0 - (-t / 3.0).exp());
            base + Vec3::new(ang.cos(), 0.0, ang.sin()) * dist + Vec3::Y * c + wind * t * 0.5
        };
        let mut p = Particle::new(
            place(t),
            c * (4.0 + 3.0 * r(2)) * (1.0 + 0.25 * t),
            SpriteLayer::Puff,
        );
        p.velocity = Some(path_velocity(place, t));
        p.opacity = 0.6 * smoothstep(0.0, 0.3, t) * (-t / 4.0).exp();
        p.albedo = Vec3::splat(0.85);
        p.extinction = 0.12;
        p.forward = 0.4;
        p.rotation = TAU * r(3);
        out.push(p);
    }
}

/// Radius of an explosion's fireball at strength 1 (m), the time constant of its cooling
/// from orange (s) and its glow (radiance at full heat). *Our fit* to a ship broken by a
/// torpedo: orange balls of fire a few metres to a deck house across at the
/// break and along the hull, with yellow cores, among grey smoke, for seconds; was 9 m
/// with a white-hot ball cooling within a second (a white-yellow ball filling the optic).
pub(crate) const FIREBALL_RADIUS: f32 = 6.0;
pub(crate) const FIREBALL_COOLING: f32 = 1.8;
const FIREBALL_GLOW: f32 = 12.0;

/// Heat (1 white-hot … 0 cold) of a fireball's puff `t` s old: a white core cooling within
/// a fraction of a second, then an orange glow cooling over [`FIREBALL_COOLING`] (`slow`
/// scales it per puff).
pub(crate) fn fireball_heat(t: f32, slow: f32) -> f32 {
    0.5 * (-t / (FIREBALL_COOLING * slow)).exp() + 0.5 * (-t / 0.15).exp()
}

/// Flash, fireball and the black smoke cloud of an explosion.
pub(crate) fn explosion(e: &PointEffect, density: f32, wind: Vec3, out: &mut Vec<Particle>) {
    let c = e.strength.cbrt();
    let base = e.position;
    let (seed, age) = (e.seed, e.age);
    let r0 = FIREBALL_RADIUS * c;
    // Flash: a short, very bright additive glow (bloom and exposure react to it).
    if age < 0.25 {
        let mut p = Particle::new(base, 3.0 * r0, SpriteLayer::Puff);
        p.albedo = Vec3::ZERO;
        p.emissive = Vec3::new(1.0, 0.85, 0.6) * 400.0 * (-age / 0.05).exp();
        p.occlusion = 0.0;
        out.push(p);
    }
    // Fireball: puffs expanding fast, a white core turning orange, cooling to dark red.
    for j in 0..scaled(24, density) {
        let r = |k| rand3(seed, j, k);
        let t = age;
        if t > 6.0 {
            break;
        }
        let mut dir = random_dir(seed, j, 0);
        dir.y = dir.y.abs() * 0.8 + 0.2;
        let place = |t: f32| {
            let radius = r0 * (1.0 - (-t / 0.12).exp()) * (0.3 + 0.7 * r(2));
            base + dir.normalize() * radius + Vec3::Y * (2.0 * c * t)
        };
        let size = r0 * (0.7 + 0.4 * r(3)) * (0.6 + 0.4 * (t / 0.2).min(1.0)) + 1.0 * t;
        let heat = fireball_heat(t, 0.7 + 0.6 * r(4));
        let mut p = Particle::new(place(t), size, SpriteLayer::Puff);
        p.velocity = Some(path_velocity(place, t));
        p.albedo = Vec3::splat(0.04);
        p.emissive = fire_color(heat) * FIREBALL_GLOW * heat.powf(1.5);
        p.opacity = 1.0 - smoothstep(1.5, 4.0 + 1.5 * r(5), t);
        p.occlusion = 1.0 - 0.7 * heat;
        p.rotation = TAU * r(6) + t * (r(7) - 0.5);
        out.push(p);
    }
    // Black smoke rising out of the fireball and drifting off with the wind: many smaller
    // overlapping puffs swinging about as they rise (36 big round ones read as balloons).
    for j in 0..scaled(96, density) {
        let r = |k| rand3(seed ^ 0x736d_6b65, j, k);
        let t = age - (0.15 + 1.2 * r(0));
        if t <= 0.0 {
            continue;
        }
        let rise_speed = c * (5.0 + 3.0 * r(1));
        let start = random_dir(seed ^ 0x736d_6b65, j, 2) * (0.8 * r0 * r(4));
        let grown = |t: f32| c * (4.0 + 3.0 * r(5)) * (1.0 + 0.15 * t);
        let place = |t: f32| {
            let rise = rise_speed * 8.0 * (1.0 - (-t / 8.0).exp());
            let swing = Vec3::new(
                (0.7 * t + TAU * r(8)).sin(),
                0.4 * (0.5 * t + TAU * r(9)).cos(),
                (0.6 * t + TAU * r(10)).sin(),
            ) * (0.3 * grown(t) * (t / 10.0).min(1.0).sqrt());
            base + start + Vec3::Y * rise + wind * t * 0.9 + swing
        };
        let mut p = Particle::new(place(t), grown(t), SpriteLayer::Puff);
        p.velocity = Some(path_velocity(place, t));
        p.albedo = Vec3::splat(0.05) * (0.7 + 0.6 * r(11));
        p.extinction = 1.0;
        p.opacity = 0.55
            * smoothstep(0.0, 0.5, t)
            * (-t / 14.0).exp()
            * (1.0 - smoothstep(30.0, 40.0, age));
        p.emissive = fire_color(0.5) * 1.5 * (-t / 0.5).exp();
        p.rotation = TAU * r(6) + 0.1 * (r(7) - 0.5) * t;
        out.push(p);
    }
    if e.strength >= FRAGMENT_STRENGTH {
        fragments(e, density, wind, out);
    }
}

/// A [`PointEffectKind::Flash`]: full from 0.2 s to [`FLASH_HOLD`], gone by [`FLASH_GONE`]
/// (s); it overexposes the view by up to [`FLASH_EV`] stops, by the square of the share
/// of the view's height a disc of [`FLASH_REACH`] m × strength^(1/3) round it fills. *Our
/// fit*: 5 to 10 s after the impact the whole binocular view at 560 m was
/// overexposed (the sea 96 → 228 in sRGB, the hull's dark paint 70 → 155, the clear sky
/// near white, the black smoke still dark: about 2.5 stops), not at the impact nor at the
/// break 2 s after it, normal again by 18 s; from the bridge or outside, a flash 500 m off
/// fills a small part of the view and hardly shows.
pub(crate) const FLASH_HOLD: f32 = 4.0;
pub(crate) const FLASH_GONE: f32 = 8.0;
pub(crate) const FLASH_EV: f32 = 2.8;
pub(crate) const FLASH_REACH: f32 = 45.0;

/// The overexposure (stops, 0 … [`FLASH_EV`]) of the view from `camera` by the frame's
/// flashes: each [`PointEffectKind::Flash`] adds its time profile × the share of the view's
/// height its disc covers (squared), fading out as it leaves the view; the sum saturates.
pub(crate) fn flash_overexposure(points: &[PointEffect], camera: &crate::camera::Camera) -> f32 {
    let half = (0.5 * camera.fov_y).clamp(1e-3, 1.5);
    // The view's corner (a wide screen's), where a flash leaves it.
    let edge = (half.tan() * 1.8).atan();
    let forward = camera.forward();
    let mut sum = 0.0;
    for e in points
        .iter()
        .filter(|e| e.kind == PointEffectKind::Flash && (0.0..FLASH_GONE).contains(&e.age))
    {
        let profile =
            smoothstep(0.0, 0.2, e.age) * (1.0 - smoothstep(FLASH_HOLD, FLASH_GONE, e.age));
        let rel = e.position - camera.position;
        let d = rel.length().max(1.0);
        let radius = (FLASH_REACH * e.strength.max(0.0).cbrt() / d).atan();
        let off = forward.dot(rel / d).clamp(-1.0, 1.0).acos();
        let seen = 1.0 - smoothstep(edge, edge + radius, off);
        sum += profile * (radius / half).min(1.0).powi(2) * seen;
    }
    // The long white-out was observed through binoculars. A nearby burst can
    // fill a wide external view too, but the eye adapts to the surrounding sky.
    let optic = 1.0 - smoothstep(0.26, 0.70, camera.fov_y);
    FLASH_EV * (0.18 + 0.82 * optic) * (1.0 - (-6.0 * sum).exp())
}

/// Radius of the gas bubble of a blast under water at strength 1 (m). *Guess* in the
/// spirit of the usual bubble scaling (radius ∝ (charge / (depth + 10 m))^(1/3)): about
/// 4.5 m for a torpedo warhead at a few tens of metres.
const BLAST_BUBBLE: f32 = 4.5;
/// Pulse period of that bubble at strength 1 (s; *guess*, same scaling).
const BLAST_PULSE: f32 = 0.6;
/// Below this depth a blast lights no patch of the sea above it (m). *Guess.*
pub(super) const BLAST_PATCH_DEPTH: f32 = 60.0;
/// Depth over which the patch's light falls by e (m; *guess*: light from the flash
/// scattered on its way up, more than the clear-water extinction).
const BLAST_PATCH_FADE: f32 = 12.0;

/// A blast under water (`PointEffectKind::UnderwaterBlast`): flash, pulsing gas bubble,
/// rising bubble cloud, and for a shallow one a lit patch on the sea at `sea` (the sea
/// level, render frame; `None`: no sea, no patch, bubbles unbounded).
pub(crate) fn underwater_blast(
    e: &PointEffect,
    density: f32,
    sea: Option<f32>,
    out: &mut Vec<Particle>,
) {
    let c = e.strength.max(1e-3).cbrt();
    let base = e.position;
    let (seed, age) = (e.seed, e.age);
    let radius = BLAST_BUBBLE * c;
    let period = BLAST_PULSE * c;
    let depth = sea.map(|s| s - base.y);
    // The flash: brief and muffled by the water round it (orange-white, no fireball).
    if age < 0.3 {
        let mut p = Particle::new(base, 2.0 * radius, SpriteLayer::Glow);
        p.albedo = Vec3::ZERO;
        p.emissive = Vec3::new(1.0, 0.82, 0.55) * 12.0 * (-age / 0.06).exp();
        p.occlusion = 0.0;
        out.push(p);
    }
    // The gas bubble: swells to its radius, collapses, swells again weaker, then breaks
    // up into the cloud; it migrates upwards as it pulses.
    let bubble_life = 2.5 * period;
    if age < bubble_life {
        let swell = |age: f32| {
            let pulse = (std::f32::consts::PI * age / period).sin().abs();
            radius * (0.15 + 0.85 * pulse * (-age / (1.2 * period)).exp())
        };
        let r = swell(age);
        for j in 0..scaled(28, density) {
            let dir = random_dir(seed ^ 0x6275_6262, j, 0);
            let place = |age: f32| base + Vec3::Y * (1.5 * age) + dir * swell(age);
            let mut p = Particle::new(place(age), 0.9 * r.max(0.4), SpriteLayer::Bubble);
            p.velocity = Some(path_velocity(place, age));
            p.albedo = Vec3::splat(0.8);
            p.opacity = 0.7 * (1.0 - smoothstep(0.7 * bubble_life, bubble_life, age));
            p.extinction = 0.15;
            p.forward = 0.3;
            p.rotation = TAU * rand3(seed ^ 0x6275_6262, j, 3);
            out.push(p);
        }
    }
    // The bubble cloud: what the gas breaks into, rising and spreading, gone at the sea.
    for j in 0..scaled(48, density) {
        let r = |k| rand3(seed ^ 0x636c_6f75, j, k);
        let t = age - (1.5 + r(0)) * period;
        if t <= 0.0 {
            continue;
        }
        let start = random_dir(seed ^ 0x636c_6f75, j, 1) * (0.8 * radius * r(2).cbrt());
        let grown = |t: f32| c * (1.2 + 1.3 * r(4)) * (1.0 + 0.15 * t);
        let free = |t: f32| {
            let rise = (0.6 + 1.2 * r(3)) * t + 1.5 * bubble_life;
            let spread = horizontal(start).normalize_or_zero() * (0.3 * t);
            base + start + spread + Vec3::Y * rise
        };
        // Bubbles reaching the sea burst there.
        let top = |t: f32| sea.map(|s| s - 0.5 * grown(t));
        let place = |t: f32| {
            let mut pos = free(t);
            if let Some(top) = top(t) {
                pos.y = pos.y.min(top);
            }
            pos
        };
        let size = grown(t);
        let mut fade = 1.0 - smoothstep(6.0, 10.0 + 2.0 * r(5), t);
        if let Some(top) = top(t) {
            fade *= 1.0 - smoothstep(top - 1.5, top, free(t).y);
        }
        let mut p = Particle::new(place(t), size, SpriteLayer::Bubble);
        p.velocity = Some(path_velocity(place, t));
        p.albedo = Vec3::splat(0.78);
        p.opacity = 0.5 * smoothstep(0.0, 0.3, t) * fade;
        p.extinction = 0.15;
        p.forward = 0.3;
        p.rotation = TAU * r(6);
        out.push(p);
    }
    // The flash seen from above: the sea over a shallow blast lights up for an instant,
    // a pale green-white patch about as wide as the blast is deep.
    if let (Some(s), Some(d)) = (sea, depth)
        && (0.0..BLAST_PATCH_DEPTH).contains(&d)
        && age < 0.4
    {
        let half = 0.5 * (radius + 1.2 * d);
        let mut p = Particle::new(Vec3::new(base.x, s + 0.5, base.z), 2.0, SpriteLayer::Glow);
        p.albedo = Vec3::ZERO;
        p.emissive =
            Vec3::new(0.75, 1.0, 0.85) * 25.0 * (-d / BLAST_PATCH_FADE).exp() * (-age / 0.1).exp();
        p.occlusion = 0.0;
        p.streak = Vec3::X * half;
        p.sheet = Vec3::Z * half;
        out.push(p);
    }
}

/// The white dome over a blast under water (`PointEffectKind::Dome`): a mound of white
/// water that rises in half a second and slumps, then white water spreading on the sea.
pub(crate) fn dome(e: &PointEffect, density: f32, wind: Vec3, out: &mut Vec<Particle>) {
    let c = e.strength.max(1e-3).cbrt();
    let base = e.position;
    let (seed, age) = (e.seed, e.age);
    let height = 10.0 * c;
    let radius = 15.0 * c;
    // The mound: rises (0.5 s), holds and slumps back over about 2 s.
    let lifted = |age: f32| smoothstep(0.0, 0.5, age) * (1.0 - smoothstep(0.8, 2.8, age));
    let lift = lifted(age);
    if lift > 0.0 {
        for j in 0..scaled(60, density) {
            let r = |k| rand3(seed ^ 0x646f_6d65, j, k);
            let q = r(0).sqrt();
            let ang = TAU * r(1);
            let place = |age: f32| {
                // Spreads a little as it rises and falls.
                let reach = radius * q * (0.7 + 0.3 * smoothstep(0.0, 2.5, age));
                let y = height * lifted(age) * (1.0 - q * q);
                base + Vec3::new(ang.cos(), 0.0, ang.sin()) * reach + Vec3::Y * y
            };
            let size = c * (3.0 + 2.5 * r(2)) * (1.0 - 0.4 * q);
            let mut p = Particle::new(place(age), size, SpriteLayer::Spray);
            p.velocity = Some(path_velocity(place, age));
            p.albedo = Vec3::splat(0.86);
            p.opacity = 0.85 * lift.sqrt();
            p.extinction = 0.15;
            p.forward = 0.5;
            p.rotation = TAU * r(3);
            out.push(p);
        }
    }
    // White water left on the sea, spreading and fading.
    for j in 0..scaled(24, density) {
        let r = |k| rand3(seed ^ 0x7768_6974, j, k);
        let t = age - 0.6;
        if t <= 0.0 {
            continue;
        }
        let ang = TAU * (j as f32 + 0.5 * r(0)) / 24.0;
        let place = |t: f32| {
            let reach = radius * (0.2 + 0.8 * r(1)) * (1.0 + 0.6 * (1.0 - (-t / 4.0).exp()));
            base + Vec3::new(ang.cos(), 0.0, ang.sin()) * reach
                + Vec3::Y * (0.5 * c)
                + wind * (0.2 * t)
        };
        let mut p = Particle::new(
            place(t),
            c * (5.0 + 4.0 * r(2)) * (1.0 + 0.1 * t),
            SpriteLayer::Puff,
        );
        p.velocity = Some(path_velocity(place, t));
        p.albedo = Vec3::splat(0.85);
        p.opacity = 0.5 * smoothstep(0.0, 0.5, t) * (-t / 5.0).exp();
        p.extinction = 0.12;
        p.forward = 0.4;
        p.rotation = TAU * r(3);
        out.push(p);
    }
}

/// Explosions at least this strong throw burning wreckage.
pub(crate) const FRAGMENT_STRENGTH: f32 = 0.5;

/// Burning wreckage thrown out by a big explosion: pieces on ballistic arcs (launched at
/// 35–75° and 14–26 m/s × the strength's cube root), each a flame trailing black smoke,
/// burning on for a few seconds where it falls (*our fit* to a C2
/// breaking in two: a third burning piece beside the two
/// halves 5–10 s after the break).
fn fragments(e: &PointEffect, density: f32, wind: Vec3, out: &mut Vec<Particle>) {
    let c = e.strength.cbrt();
    let (seed, age) = (e.seed ^ 0x6672_6167, e.age);
    let n = scaled((5.0 * c) as u32, density);
    for j in 0..n {
        let r = |k| rand3(seed, j, k);
        let az = TAU * r(0);
        let el = (35.0 + 40.0 * r(1)).to_radians();
        let v = c * (14.0 + 12.0 * r(2));
        let vel = Vec3::new(az.cos() * el.cos(), el.sin(), az.sin() * el.cos()) * v;
        // It lands back at the height it started from, less the few metres to the sea.
        let drop = 3.0;
        let t_land = (vel.y + (vel.y * vel.y + 2.0 * G * drop).sqrt()) / G;
        let at = |t: f32| {
            let t = t.clamp(0.0, t_land);
            e.position + vel * t - Vec3::Y * (0.5 * G * t * t)
        };
        let burn = 4.0 + 6.0 * r(3);
        if age > t_land + burn {
            continue;
        }
        let landed = age >= t_land;
        let fade = if landed {
            1.0 - smoothstep(0.0, burn, age - t_land)
        } else {
            1.0
        };
        // A short incandescent trail follows the piece in flight. Once down,
        // a smaller orange flame rises from the water and bends in the wind.
        let size = (1.6 + 1.2 * r(4)) * c;
        let flick = 0.75 + 0.25 * (19.0 * age + TAU * r(5)).sin();
        let down = smoothstep(t_land - 0.08, t_land + 0.16, age);
        let flow = horizontal(wind).clamp_length_max(9.0);
        let tail = |t: f32| {
            let flight = (at(t - 0.12) - at(t)) * 0.5;
            let upright = (Vec3::Y + flow * 0.07) * size * 0.65;
            flight.lerp(upright, smoothstep(t_land - 0.08, t_land + 0.16, t))
        };
        let centre = |t| at(t) + tail(t) * 0.7;
        let width = size * (0.35 + 0.22 * down) * (0.65 + 0.35 * fade);
        let mut p = Particle::new(centre(age), width, SpriteLayer::Flame);
        p.velocity = Some(path_velocity(centre, age));
        p.streak = tail(age) * (0.55 + 0.65 * flick);
        p.albedo = Vec3::ZERO;
        p.emissive = fire_color(0.12 + 0.38 * (1.0 - down)) * 3.2 * flick * fade;
        p.opacity = 0.8 * fade;
        p.occlusion = 0.2;
        out.push(p);
        // The smoke trail: puffs left along the arc, then rising from the burning piece.
        for k in 0..scaled(10, density) {
            let left = age - 0.3 * k as f32;
            if left < 0.0 {
                break;
            }
            let since = age - left;
            let pos = at(left) + Vec3::Y * (2.4 * since) + horizontal(wind) * (0.8 * since);
            let mut q = Particle::new(pos, c * (1.0 + 1.2 * since), SpriteLayer::Puff);
            // Bridge the distance between successive points on the arc.
            q.streak = (at(left) - at(left - 0.3)) * 0.68;
            // The k-th puff is always the one left 0.3·k s ago: it follows the arc.
            q.velocity = Some(path_velocity(at, left));
            q.albedo = Vec3::splat(0.06);
            q.extinction = 1.0;
            q.opacity =
                0.55 * (1.0 - since / 3.2).max(0.0) * if left > t_land { fade } else { 1.0 };
            q.rotation = TAU * r(6 + k);
            out.push(q);
        }
    }
}
