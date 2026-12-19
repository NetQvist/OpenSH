use super::*;

/// Colour of a fire's light (*our fit*: orange, the observer's burning merchant (GWX) casts
/// a short broken orange glitter on the sea under each fire; was (1, 0.62, 0.26), a long
/// yellow-white streak).
pub const FIRE_LIGHT_COLOR: Vec3 = Vec3::new(1.0, 0.5, 0.2);
/// A fire's radiant intensity per m² of flame size at full intensity (*our fit*: between
/// the observed C2's bright streak at 560 m (stock) and the GWX merchant's short glitter;
/// was 10, a long bright white streak on the sea).
pub const FIRE_LIGHT: f32 = 5.0;

/// Whole cycles of every tone the fires' flicker (7.3 and 17.9 rad/s) and the debris' bob
/// (1 and 1.3 per phase radian) are made of (s, or phase radians): 20π.
pub(super) const TONE_PERIOD: f64 = 20.0 * std::f64::consts::PI;

/// A clock (s) for those tones, wrapped in `f64` at [`TONE_PERIOD`] before it becomes
/// `f32`, so the motion keeps its steps after weeks of game time (an `f32` of the plain
/// time steps by 0.125 s after three weeks) and the wrap does not show.
pub(super) fn tone_clock(t: f64) -> f32 {
    t.rem_euclid(TONE_PERIOD) as f32
}

/// The light of a fire `size` m across burning at `intensity` (0..1), flickering on two
/// incommensurate tones (*guess*) at `time`; `phase` spreads several fires apart.
pub(crate) fn fire_light(size: f32, intensity: f32, time: f64, phase: f32) -> Vec3 {
    let t = tone_clock(time + f64::from(phase) * 1.7);
    let flicker = 0.85 + 0.1 * (7.3 * t).sin() + 0.05 * (17.9 * t + 1.3).sin();
    FIRE_LIGHT_COLOR * FIRE_LIGHT * size * size * intensity * flicker
}

/// The lights of the fires among the effects' smoke sources (burning oil on the sea,
/// [`SmokeKind::Fire`] while its flames burn), added to `lights` and the nearest
/// [`MAX_SHIP_LIGHTS`] kept.
pub(crate) fn smoke_lights(
    smoke: &[SmokeEmitter],
    time: f64,
    camera: Vec3,
    lights: &mut Vec<FireLight>,
) {
    let before = lights.len();
    for (j, s) in smoke.iter().enumerate() {
        if s.kind != SmokeKind::Fire || s.out_for > 0.0 || s.density <= 0.0 {
            continue;
        }
        lights.push(FireLight {
            position: s.position + Vec3::Y * (0.6 * s.size),
            color: fire_light(s.size, s.density.min(1.0), time, j as f32),
            soot_radius: 0.0,
        });
    }
    if lights.len() > before {
        lights.sort_by(|a, b| {
            a.position
                .distance(camera)
                .total_cmp(&b.position.distance(camera))
        });
        lights.truncate(MAX_SHIP_LIGHTS);
    }
}

/// A fire's point light and soot sphere.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FireLight {
    pub position: Vec3,
    /// Radiant intensity (relative units; irradiance = intensity / d²).
    pub color: Vec3,
    /// Soot radius (m) around the fire.
    pub soot_radius: f32,
}

/// A hull box for wetness: world → model rows, half extents and the box centre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct WetBox {
    pub world_to_model: Mat4,
    pub min: Vec3,
    pub max: Vec3,
    /// 1 = sinking (wet everywhere below the intact waterline), lower afloat.
    pub wet: f32,
}

/// A particle source of a ship (built by `effects::particles`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ShipParticles {
    /// Bubbles rising from a submerged point towards the surface (`rate` 0 … 1).
    Bubbles {
        origin: Vec3,
        spread: f32,
        surface: f32,
        rate: f32,
        seed: u32,
    },
    /// Spray bursts of escaping air along a waterline footprint.
    Burst {
        centre: Vec3,
        axis: Vec2,
        half_length: f32,
        half_width: f32,
        rate: f32,
        seed: u32,
    },
    /// A burning zone: the data's fire effect (flames over the zone and their smoke,
    /// `effects::data_effect::emit_fire`), else OpenSH's own flames and column.
    Fire {
        /// Where it burns (render frame).
        position: Vec3,
        /// The ship's velocity: the smoke is left behind.
        velocity: Vec3,
        /// Radius of the burning footprint (m).
        size: f32,
        /// 0 … 1.
        intensity: f32,
        /// The big fire effect rather than the small one.
        big: bool,
        /// No smoke can predate the first damage to this ship.
        damaged_for: f32,
        seed: u32,
    },
    /// Oil burning on the water: low flames over a disc.
    OilFire {
        centre: Vec3,
        radius: f32,
        intensity: f32,
        seed: u32,
    },
    /// The data's oil spots on a slick ([`crate::Renderer::set_slick_effect`]): its effect
    /// started anew every run of its generators while fresh oil comes up.
    OilSpots {
        /// Where the oil comes up, on the mean sea.
        origin: Vec3,
        /// Seconds since the oil began to leak.
        age: f32,
        /// Seconds after the start during which it is fed (runs start only before then).
        fed: f32,
        /// The slick's drift (m/s), which carries the spots.
        drift: Vec3,
        /// Size factor (the amount of oil).
        scale: f32,
        seed: u32,
    },
}
