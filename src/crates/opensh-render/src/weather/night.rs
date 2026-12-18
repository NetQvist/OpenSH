use super::*;

/// The night sky: the moon and the stars' orientation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NightSky {
    /// Unit direction towards the moon (engine frame), e.g. from `astro::sky_state`'s
    /// `moon.direction()`; below the horizon is fine (no moon then). The phase follows
    /// from this and the sun direction.
    pub moon_direction: Vec3,
    /// Rotation from the celestial equatorial frame (x: right ascension 0 h on the equator,
    /// y: 6 h, z: north celestial pole) to the engine frame: [`celestial_rotation`].
    pub celestial_to_world: Mat3,
    /// Apparent radius of the moon's disc (rad). Art direction like the sun's: the real
    /// moon is 0.0045 rad (0.26°); [`DEFAULT_MOON_RADIUS_DEG`] draws it twice as large.
    pub moon_angular_radius: f32,
    /// Multiple of the moon's light on the scene (not its disc): 1 normally; a data set's
    /// moon light multiplier under the sky's cover (`opensh_sim::sensors::factors::
    /// NightLook::moon_light`, OAE).
    pub moon_light_scale: f32,
    /// The moon's place in its synodic cycle (0 and 1 new, 0.5 full): which tile of the data's
    /// phase picture is drawn. The caller sets it from `astro::MoonPhase::cycle`; 0.5
    /// (full) by default.
    pub moon_cycle: f32,
}

/// Default apparent moon radius in degrees (twice the real moon, like the sun's disc).
pub const DEFAULT_MOON_RADIUS_DEG: f32 = 0.5;

impl NightSky {
    /// The night sky at `latitude_deg` with local sidereal time `lst_deg` (Greenwich
    /// sidereal time + east longitude) and the moon along `moon_direction`.
    pub fn new(moon_direction: Vec3, latitude_deg: f64, lst_deg: f64) -> Self {
        Self {
            moon_direction: moon_direction.try_normalize().unwrap_or(Vec3::NEG_Y),
            celestial_to_world: celestial_rotation(latitude_deg, lst_deg),
            moon_angular_radius: DEFAULT_MOON_RADIUS_DEG.to_radians(),
            moon_light_scale: 1.0,
            moon_cycle: 0.5,
        }
    }

    /// [`NightSky::new`] at the instant `time` (UT): the stars' J2000 places carried to the
    /// mean equator and equinox of the date (`opensh_core::stars::precession_from_j2000`)
    /// before the sidereal turn, as the sky stood then.
    pub fn at_epoch(
        moon_direction: Vec3,
        latitude_deg: f64,
        lst_deg: f64,
        time: opensh_core::astro::JulianDay,
    ) -> Self {
        let p = opensh_core::stars::precession_from_j2000(time.0);
        let rows = p.map(|r| r.map(|v| v as f32));
        // `from_cols_array_2d` takes columns; the rows given are its transpose.
        let precession = Mat3::from_cols_array_2d(&rows).transpose();
        let night = Self::new(moon_direction, latitude_deg, lst_deg);
        Self {
            celestial_to_world: night.celestial_to_world * precession,
            ..night
        }
    }
}

/// Rotation from equatorial coordinates (x: RA 0 h, y: RA 6 h, z: north celestial pole)
/// to the engine frame (east +X, up +Y, north −Z) for an observer at `latitude_deg` when the
/// local sidereal time is `lst_deg`: hour angle = LST − RA; elevation and azimuth by the
/// standard spherical astronomy transform (Meeus, ch. 13).
pub fn celestial_rotation(latitude_deg: f64, lst_deg: f64) -> Mat3 {
    let (sp, cp) = latitude_deg.to_radians().sin_cos();
    let (sl, cl) = lst_deg.to_radians().sin_cos();
    // For e = (x, y, z): cos δ cos H = x cos L + y sin L; cos δ sin H = x sin L − y cos L.
    // east = −cos δ sin H; north = cos φ sin δ − sin φ cos δ cos H;
    // up = sin φ sin δ + cos φ cos δ cos H. Engine: (east, up, −north).
    let image = |x: f64, y: f64, z: f64| {
        let cos_h = x * cl + y * sl;
        let sin_h = x * sl - y * cl;
        let east = -sin_h;
        let north = cp * z - sp * cos_h;
        let up = sp * z + cp * cos_h;
        Vec3::new(east as f32, up as f32, -north as f32)
    };
    Mat3::from_cols(
        image(1.0, 0.0, 0.0),
        image(0.0, 1.0, 0.0),
        image(0.0, 0.0, 1.0),
    )
}

/// Moon brightness relative to full at phase angle `alpha_deg` (0 = full, 180 = new):
/// the standard magnitude–phase law m(α) = m₀ + 0.026|α| + 4·10⁻⁹ α⁴ (Allen, *Astrophysical
/// Quantities*; physics).
pub fn moon_phase_brightness(alpha_deg: f32) -> f32 {
    let a = alpha_deg.abs().min(180.0);
    10f32.powf(-0.4 * (0.026 * a + 4e-9 * a.powi(4)))
}

/// Phase angle of the moon in degrees from the two directions (sun at infinity): the
/// angle at the moon between the sun and the observer.
pub fn moon_phase_angle_deg(sun: Vec3, moon: Vec3) -> f32 {
    sun.dot(-moon).clamp(-1.0, 1.0).acos().to_degrees()
}

/// The full moon's illuminance relative to the sun's (physics: about 0.25 lux against
/// 1.2·10⁵ lux). Used for the moon's disc, so it is as faint as the real one by day.
pub(super) const MOON_SUN_RATIO: f32 = 2.1e-6;
/// The full moon's illuminance for lighting, relative to the top-of-atmosphere sun:
/// *art direction* (about 190× the real ratio), standing in for the dark-adapted eye so a
/// moonlit night reads within the exposure limits (`ExposureSettings::max_ev`) instead of
/// black. Tuned on the screenshots in `documentation/rendering/weather.md`, then lowered
/// from 450× as the original's nights show no moonlit scene at all (observed by an agent
/// playing the original stock game: its bridge at 22:00 on 15 January 1941, moon two days
/// past full, lit by nothing).
pub(super) const MOON_LIGHT_RATIO: f32 = 4.0e-4;
/// Colour of moonlight (slightly warmer than the sun's spectrum; physics: the lunar
/// albedo rises towards red).
pub(super) const MOON_TINT: Vec3 = Vec3::new(1.0, 0.96, 0.90);
/// Radiance of the moonless night sky (airglow and starlight), per unit of the sun's
/// top-of-atmosphere illuminance. *Art direction*: with the exposure limit, the
/// observed night sky of the original (about sRGB 4,5,7, `notes/observed/presentation/environment.md`);
/// its blue lowered (2.5 to 2.0) after the daylight comparison's nights, near-grey in the
/// original (`notes/observed/presentation/daylight.md`).
pub(super) const NIGHT_SKY_RATIO: Vec3 = Vec3::new(1.4e-5, 1.6e-5, 2.0e-5);
/// Twilight glow at a sun 4° below the horizon, per unit of the sun's top-of-atmosphere
/// illuminance, and its fall per degree lower ([`twilight_glow`]). *Art direction*, fitted
/// to the daylight comparison with the original (observed by an agent playing the original
/// stock game, `notes/observed/presentation/daylight.md`): at 03:00 (sun about 9° down) the
/// whole picture is blue-grey with the sky about 36, 50, 62, at 04:00 (2.4° down) about
/// 50, 63, 81; our clear-sky model gives the sky almost nothing below 6°.
const TWILIGHT_AT_4: f32 = 1.5e-3;
/// See [`TWILIGHT_AT_4`].
const TWILIGHT_FALL_PER_DEG: f32 = 1.35;
/// Sun elevations (degrees) between which the twilight glow ends: the original's 22:00
/// (sun 13° down at the comparison's fitted position) is night, its 03:00 (9.5° down) still
/// blue-grey.
const TWILIGHT_END_DEG: (f32, f32) = (-12.5, -10.0);
/// The twilight glow's extra brightness in the sky itself (the dome and its reflection in
/// the sea, not the ambient or the water body), at most ([`twilight_sky_gain`]). *Our fit*:
/// at 21:00 (sun 6.9° down) the original's sky is a bright blue-grey (86, 108, 120) over a
/// dark near sea (36, 47, 54), its far sea reflecting that sky (76, 82, 89); our glow lit
/// sky and sea alike. The sea's reflection takes more of it (`ocean.wgsl`,
/// `TWILIGHT_REFLECTION_*`); 4 before the far sea was fitted, raised to keep the sky's
/// brightness as the brighter sea lowered the exposure.
pub(super) const TWILIGHT_SKY_GAIN: f32 = 5.0;

/// The sky's gain on the twilight glow (`TWILIGHT_SKY_GAIN`) for a sun at `sun_y` (sine of
/// its elevation): 1 down to 3° below the horizon, the full gain from 6.5° to 7.7°, back to
/// 1 by 10° (the original's 04:00 and 03:00 skies need none).
pub fn twilight_sky_gain(sun_y: f32) -> f32 {
    let e = sun_y.clamp(-1.0, 1.0).asin().to_degrees();
    let bump = (1.0 - smoothstep(-6.5, -3.0, e)) * smoothstep(-10.0, -7.7, e);
    1.0 + (TWILIGHT_SKY_GAIN - 1.0) * bump
}

/// Radiance of the twilight glow (per unit of the sun's top-of-atmosphere illuminance) for
/// the sun's height `sun_y` (sine of its elevation), in the hue of the data's haze colour
/// `haze` (the tables' `FogColor` by sun height, [`haze_light`]'s share of it): a
/// direction-less lift of the sky, the water's reflections and the ambient through
/// nautical twilight, where the clear-sky model is far darker than the original's sky. It
/// fades out as the sun rises above the horizon (the model's own sky takes over) and below
/// `TWILIGHT_END_DEG`.
pub fn twilight_glow(sun_y: f32, haze: Option<Vec3>) -> Vec3 {
    let e = sun_y.clamp(-1.0, 1.0).asin().to_degrees();
    let fade =
        smoothstep(TWILIGHT_END_DEG.0, TWILIGHT_END_DEG.1, e) * (1.0 - smoothstep(-2.0, 2.0, e));
    if fade <= 0.0 {
        return Vec3::ZERO;
    }
    let level = TWILIGHT_AT_4 * TWILIGHT_FALL_PER_DEG.powf(e + 4.0) * fade;
    haze.map_or(Vec3::ONE, haze_hue) * level
}

/// Star brightness: radiance × solid angle of a magnitude-0 star per unit of the sun's
/// top-of-atmosphere illuminance. *Art direction* (about 4000× the real ratio), so the
/// brightest stars show as near-white points at the night exposure, as observed.
pub(super) const STAR_RATIO: f32 = 4.0e-7;

/// How dark the sky is for the eye (1 on a moonless night after astronomical twilight),
/// for the Milky Way's contrast and the faintest stars seen (`sky_stars.wgsl`: the limiting
/// magnitude is 6 + 1.25 log10 of it). Twilight: the limit rises half a magnitude per degree
/// the sun is above 18° down (about magnitude 3 at 12° down); moonlight: a moon high in the
/// sky at full phase brightens the sky about twelvefold (limit about 4.6), less by its phase
/// law and as it sinks towards the horizon. *Our choice*, after the usual naked-eye limits
/// (6 on a dark night, about 4.5 under a full moon, 3 at the end of nautical twilight).
pub fn dark_sky_visibility(sun: Vec3, moon: Vec3) -> f32 {
    let e = sun.y.clamp(-1.0, 1.0).asin().to_degrees();
    let twilight = 10f32.powf(-0.8 * (0.5 * (e + 18.0)).max(0.0));
    let moon = moon.try_normalize().unwrap_or(Vec3::NEG_Y);
    let moon_e = moon.y.clamp(-1.0, 1.0).asin().to_degrees();
    let phase = moon_phase_brightness(moon_phase_angle_deg(sun, moon));
    let lit = MOON_WASH * phase * smoothstep(-2.0, 25.0, moon_e);
    (twilight / (1.0 + lit)).clamp(0.0, 1.0)
}

/// A full moon high in the sky raises the sky's brightness for the eye by 1 + this
/// ([`dark_sky_visibility`]).
const MOON_WASH: f32 = 11.0;
