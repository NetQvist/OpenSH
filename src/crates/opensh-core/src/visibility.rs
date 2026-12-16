//! Visibility at sea level from the mission's weather: fog level, precipitation and wind
//! spray (`documentation/simulation/sensors.md`, "Sensors", "Visibility"; renderer:
//! `documentation/rendering/weather.md`, "Weather and night"). One mapping for the picture
//! (`opensh_render::Weather`) and for detection (`opensh_sim` visual sensors), so what is
//! seen is what is detected.
//!
//! Each effect is an extinction coefficient (1/m) over the clear air's own; they add, and the
//! visibility is Koschmieder's distance at which a dark object keeps 2 % of its contrast.

/// Visibility in metres (2 % contrast) for the mission's `Fog` levels 0..3, which the menu
/// text names None, Light, Medium, Heavy (data: menu strings 4100–4103, order Likely the
/// level). One table for the picture and the watch: the renderer draws each level so a dark
/// object keeps 2 % of its contrast at exactly this range (`opensh_render::weather::drawn_fog`).
/// - 0: 20 km, the simulation's default visibility (*guess*; the picture draws the clear
///   day's haze thinner, `documentation/rendering/weather.md`).
/// - 1: 12 km, *observed*: in the original's fog 1 the sea fades with distance to about 2 %
///   contrast at 12 km (an agent playing the original stock game,
///   `notes/observed/presentation/daylight.md`, "Fog profile").
/// - 2, 3: level 1 scaled by the data's sea fog ends (`EnvSim.FogDistances[]`
///   `SeaRelativeZMax`, stock 0.2 / 0.15 / 0.035 for levels 1 / 2 / 3,
///   `notes/formats/env.md`): 9 km eased to 10 km (the original's fog 1 and 2 look alike
///   near the boat) and 2.1 km.
pub const FOG_LEVEL_VISIBILITY_M: [f64; 4] = [20_000.0, 12_000.0, 10_000.0, 2_100.0];
/// Precipitation intensity for `Precip` levels 0..2, named None, Medium, Heavy (data:
/// strings 4120–4122; the random-mission screen says "rain" and "heavy rain").
pub const PRECIP_LEVEL_INTENSITY: [f64; 3] = [0.0, 0.5, 1.0];
/// ln(1/0.02): Koschmieder's constant for a 2 % contrast threshold (physics).
pub const KOSCHMIEDER: f64 = 3.912;
/// The clear-sky atmosphere's own extinction at sea level (green; the renderer's sky
/// Rayleigh + Mie), already in the sky model, so fog adds only what is beyond it.
pub const CLEAR_AIR_EXTINCTION: f64 = 1.8e-5;
/// Visibility in rain at intensity 0 → 1 (m). *Guess*: light rain several km, heavy rain
/// about 1.5 km.
pub const RAIN_VISIBILITY_M: (f64, f64) = (12_000.0, 1_500.0);
/// Visibility in snow at intensity 0 → 1 (m). *Guess*: snow hides more than rain.
pub const SNOW_VISIBILITY_M: (f64, f64) = (4_000.0, 500.0);
/// Intensity up to which the rain's or snow's extinction grows from none to its table's
/// (`RAIN_VISIBILITY_M`, `SNOW_VISIBILITY_M`): a trace of rain, as the weather fronts' small
/// anomalies leave, is no 12 km rain haze. *Our choice* (the wetness fades in alike); the
/// mission levels (0.5, 1) are above it and unchanged.
pub const PRECIP_FADE_IN: f64 = 0.2;
/// Wind (m/s) where spray haze starts and where it is full. *Guess* (whitecaps and blown
/// spray from about a strong breeze up to storm force, `notes/history/weather-and-sea.md`).
pub const SPRAY_WIND: (f64, f64) = (11.0, 25.0);
/// Visibility in full spray (m). *Guess.*
pub const SPRAY_VISIBILITY_M: f64 = 2500.0;
/// Sea type of the Arctic colour table (`notes/formats/env.md`): snow there.
pub const ARCTIC_SEA_TYPE: i64 = 150;

/// What falls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Precipitation {
    /// Nothing.
    #[default]
    None,
    /// Rain.
    Rain,
    /// Snow.
    Snow,
}

impl Precipitation {
    /// What falls for a `Precip` level in sea type `sea_type` in `month` (1..12): snow
    /// instead of rain in the Arctic sea type from October to May (*guess*: the data has no
    /// temperature).
    pub fn of_mission(precip: i64, sea_type: Option<i64>, month: Option<u32>) -> Self {
        if precip <= 0 {
            return Self::None;
        }
        let cold_month = month.is_some_and(|mo| !(6..=9).contains(&mo));
        if sea_type == Some(ARCTIC_SEA_TYPE) && cold_month {
            Self::Snow
        } else {
            Self::Rain
        }
    }
}

/// The fog visibility (m) of a mission `Fog` level (out of range clamped).
pub fn fog_level_visibility(fog: i64) -> f64 {
    FOG_LEVEL_VISIBILITY_M[fog.clamp(0, FOG_LEVEL_VISIBILITY_M.len() as i64 - 1) as usize]
}

/// The mission `Fog` level (0..3) whose visibility ([`FOG_LEVEL_VISIBILITY_M`]) is nearest
/// to `visibility_m` on a log scale (unknown or not finite: 0).
pub fn nearest_fog_level(visibility_m: f64) -> usize {
    if !visibility_m.is_finite() {
        return 0;
    }
    let d = |v: f64| (v.ln() - visibility_m.max(1.0).ln()).abs();
    FOG_LEVEL_VISIBILITY_M
        .iter()
        .enumerate()
        .min_by(|a, b| d(*a.1).total_cmp(&d(*b.1)))
        .map_or(0, |(i, _)| i)
}

/// The fog level 0 … 3 of a visibility (m), continuous: log-linear between the levels'
/// visibilities ([`FOG_LEVEL_VISIBILITY_M`]), clamped to the ends.
pub fn fog_level_of(visibility_m: f64) -> f64 {
    if !visibility_m.is_finite() {
        return 0.0;
    }
    let v = visibility_m.max(1.0).ln();
    let t = FOG_LEVEL_VISIBILITY_M;
    for i in 0..t.len() - 1 {
        let (a, b) = (t[i].ln(), t[i + 1].ln());
        if v >= b {
            return i as f64 + ((a - v) / (a - b)).clamp(0.0, 1.0);
        }
    }
    (t.len() - 1) as f64
}

/// The precipitation intensity 0..1 of a mission `Precip` level (out of range clamped).
pub fn precip_level_intensity(precip: i64) -> f64 {
    PRECIP_LEVEL_INTENSITY[precip.clamp(0, PRECIP_LEVEL_INTENSITY.len() as i64 - 1) as usize]
}

/// Extinction coefficients at sea level (1/m) of the fog or haze (meteorological visibility
/// `fog_visibility_m`), the precipitation and the wind's spray, each over the clear air's.
pub fn extinctions(
    fog_visibility_m: f64,
    precipitation: Precipitation,
    intensity: f64,
    wind_speed: f64,
) -> (f64, f64, f64) {
    let fog = (KOSCHMIEDER / fog_visibility_m.max(10.0) - CLEAR_AIR_EXTINCTION).max(0.0);
    let i = if intensity.is_finite() {
        intensity.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let lerp = |(a, b): (f64, f64)| a + (b - a) * i;
    let fade_in = (i / PRECIP_FADE_IN).min(1.0);
    let precip = match precipitation {
        _ if i <= 0.0 => 0.0,
        Precipitation::None => 0.0,
        Precipitation::Rain => KOSCHMIEDER / lerp(RAIN_VISIBILITY_M) * fade_in,
        Precipitation::Snow => KOSCHMIEDER / lerp(SNOW_VISIBILITY_M) * fade_in,
    };
    let wind = if wind_speed.is_finite() {
        wind_speed.abs()
    } else {
        0.0
    };
    let t = ((wind - SPRAY_WIND.0) / (SPRAY_WIND.1 - SPRAY_WIND.0)).clamp(0.0, 1.0);
    let spray = t * t * (3.0 - 2.0 * t);
    (
        fog,
        precip,
        spray * spray * KOSCHMIEDER / SPRAY_VISIBILITY_M,
    )
}

/// The visibility at sea level from everything together (m).
pub fn effective_visibility_m(
    fog_visibility_m: f64,
    precipitation: Precipitation,
    intensity: f64,
    wind_speed: f64,
) -> f64 {
    let (f, p, s) = extinctions(fog_visibility_m, precipitation, intensity, wind_speed);
    KOSCHMIEDER / (f + p + s + CLEAR_AIR_EXTINCTION)
}

/// The visibility (m) of a mission's weather keys: `Fog` and `Precip` levels, wind speed
/// (m/s), sea type and month (for snow; see [`Precipitation::of_mission`]).
pub fn mission_visibility_m(
    fog: i64,
    precip: i64,
    wind_speed: f64,
    sea_type: Option<i64>,
    month: Option<u32>,
) -> f64 {
    effective_visibility_m(
        fog_level_visibility(fog),
        Precipitation::of_mission(precip, sea_type, month),
        precip_level_intensity(precip),
        wind_speed,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_fog_level_is_nearest_to_its_own_visibility() {
        for (level, v) in FOG_LEVEL_VISIBILITY_M.iter().enumerate() {
            assert_eq!(nearest_fog_level(*v), level);
            assert_eq!(nearest_fog_level(v * 1.04), level, "{v}");
            assert_eq!(nearest_fog_level(v * 0.96), level, "{v}");
        }
        assert_eq!(nearest_fog_level(50_000.0), 0);
        assert_eq!(nearest_fog_level(100.0), 3);
        assert_eq!(nearest_fog_level(f64::NAN), 0);
    }

    #[test]
    fn fog_levels_map_to_their_visibility() {
        // Clear air alone: the 20 km of fog level 0.
        let clear = mission_visibility_m(0, 0, 5.0, None, None);
        assert!((clear - 20_000.0).abs() < 1.0, "{clear}");
        for (level, want) in FOG_LEVEL_VISIBILITY_M.iter().enumerate() {
            let v = mission_visibility_m(level as i64, 0, 5.0, None, None);
            assert!((v - want).abs() / want < 0.01, "{level}: {v}");
        }
        // Heavy fog 500 m; out-of-range levels clamp.
        assert_eq!(fog_level_visibility(9), 2_100.0);
        assert_eq!(fog_level_visibility(-1), 20_000.0);
    }

    #[test]
    fn rain_snow_and_spray_add_up() {
        let rain = mission_visibility_m(0, 2, 5.0, None, Some(1));
        assert!((rain - 1_395.0).abs() < 10.0, "{rain}");
        let snow = mission_visibility_m(0, 2, 5.0, Some(ARCTIC_SEA_TYPE), Some(1));
        assert!(snow < 500.0, "{snow}");
        let summer = mission_visibility_m(0, 2, 5.0, Some(ARCTIC_SEA_TYPE), Some(7));
        assert_eq!(summer, rain);
        let gale = mission_visibility_m(0, 0, 25.0, None, None);
        assert!((gale - 2_220.0).abs() < 30.0, "{gale}");
        // Fog and a storm together: below either alone.
        let both = mission_visibility_m(1, 2, 15.0, None, None);
        assert!(both < rain && both < 5_000.0);
        assert!(effective_visibility_m(f64::NAN, Precipitation::Rain, f64::NAN, f64::NAN) > 0.0);
    }

    #[test]
    fn fog_level_is_continuous_in_the_visibility() {
        for (level, v) in FOG_LEVEL_VISIBILITY_M.iter().enumerate() {
            assert!((fog_level_of(*v) - level as f64).abs() < 1e-9, "{v}");
        }
        assert_eq!(fog_level_of(50_000.0), 0.0);
        assert_eq!(fog_level_of(100.0), 3.0);
        let mid = fog_level_of((20_000.0f64 * 12_000.0).sqrt());
        assert!((mid - 0.5).abs() < 1e-9, "{mid}");
        assert_eq!(fog_level_of(f64::NAN), 0.0);
    }

    #[test]
    fn a_trace_of_rain_is_no_rain_haze() {
        let v = |i| effective_visibility_m(20_000.0, Precipitation::Rain, i, 2.0);
        assert!(v(1e-6) > 19_900.0, "{}", v(1e-6));
        // Thickening without a step up to the table's light rain.
        assert!(v(0.05) < v(0.01) && v(0.1) < v(0.05) && v(0.2) < v(0.1));
        let light =
            KOSCHMIEDER / (KOSCHMIEDER / 20_000.0 + KOSCHMIEDER / (12_000.0 - 0.2 * 10_500.0));
        assert!((v(0.2) - light).abs() < 1.0, "{}", v(0.2));
    }
}
