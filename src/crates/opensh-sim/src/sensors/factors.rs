//! One mechanism for the data sets' extra sensor factors
//! (`documentation/simulation/sensor-factors.md`, "Sensor factors"): the enemy's sensors by
//! year of the war, the water stirred by depth charges, a boat near the surface, shallow
//! water, thermal layers, escorts out of charges, moonlight and the northern lights
//! (`super::aurora`). Stock has none of them
//! ([`SensorFactors::default`] changes nothing); OAE's values come from its global tuning
//! file (*data*, read by the executable: `opensh::profile::load_tuning`).
//!
//! The acoustic groups act on the enemy's sensors through one hydrophone and one sonar total
//! per player boat (`super::impairment`); this module holds the data's values, the year
//! factor, the layer's depth and the interior's quiet under it.

use opensh_core::astro::{JulianDay, UtcDateTime};

/// A depth-limited effect on hydrophone and sonar (near the surface, shallow water).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DepthEffect {
    /// Effect on hydrophones.
    pub hydrophone: f64,
    /// Effect on sonar.
    pub sonar: f64,
    /// Depth (m) at which the effect has faded out.
    pub max_depth: f64,
}

impl DepthEffect {
    /// The weight at `depth` m: 1 at the surface, falling linearly to 0 at
    /// [`DepthEffect::max_depth`].
    pub fn weight(&self, depth: f64) -> f64 {
        if self.max_depth <= 0.0 {
            return 0.0;
        }
        (1.0 - depth.max(0.0) / self.max_depth).clamp(0.0, 1.0)
    }
}

/// One region's thermal layer.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ThermalRegion {
    /// Largest effect on hydrophones.
    pub hydrophone: f64,
    /// Largest effect on sonar.
    pub sonar: f64,
    /// How far the layer sinks below its offset over the year (m; deepest at the end of
    /// winter, *our reading*).
    pub amplitude: f64,
    /// Shallowest layer depth (m).
    pub offset: f64,
    /// Largest random move of the layer around its seasonal depth (m; the whole span).
    pub spread: f64,
    /// Sharpness of the sound deflection (negative; the file's k-factor).
    pub k: f64,
}

impl ThermalRegion {
    fn blend(a: &Self, b: &Self, t: f64) -> Self {
        let m = |x: f64, y: f64| x + (y - x) * t;
        Self {
            hydrophone: m(a.hydrophone, b.hydrophone),
            sonar: m(a.sonar, b.sonar),
            amplitude: m(a.amplitude, b.amplitude),
            offset: m(a.offset, b.offset),
            spread: m(a.spread, b.spread),
            k: m(a.k, b.k),
        }
    }
}

/// Thermal layers by region: polar, seasonal (temperate) and tropical waters by latitude.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ThermalLayers {
    /// Distance north or south of the equator (map metres) where the polar region starts.
    pub polar_start_m: f64,
    /// Where the seasonal region starts.
    pub season_start_m: f64,
    /// Width of the transition zones as a share of their start.
    pub transition: f64,
    /// Mean days between the layer's moves.
    pub move_days: f64,
    /// Wind mixes the water down to at most this depth (m) at the strongest wind.
    pub wind_depth: f64,
    /// The boat's interior ambience is lowered by at most this share below the layer (the
    /// file: "interior ambient sound attenuation when passing a thermal layer"; 0..1).
    pub interior_attenuation: f64,
    /// Polar region.
    pub polar: ThermalRegion,
    /// Seasonal region.
    pub season: ThermalRegion,
    /// Tropical region.
    pub tropical: ThermalRegion,
}

impl ThermalLayers {
    /// The region's values at `north_m` (map metres from the equator), blended linearly
    /// across the transition zones.
    pub fn region(&self, north_m: f64) -> ThermalRegion {
        let lat = north_m.abs();
        let ramp = |start: f64| {
            let w = (self.transition.max(0.0) * start).max(1.0);
            ((lat - (start - 0.5 * w)) / w).clamp(0.0, 1.0)
        };
        let to_season = ramp(self.season_start_m);
        let to_polar = ramp(self.polar_start_m);
        let warm = ThermalRegion::blend(&self.tropical, &self.season, to_season);
        ThermalRegion::blend(&warm, &self.polar, to_polar)
    }

    /// The layer depth (m) in `region` at simulated second `seconds` with wind `wind` m/s,
    /// `season` 0..1 (1 at the end of winter, [`season_of`]): the offset plus the amplitude
    /// × season plus a random move within ± half the spread, drawn anew every
    /// [`ThermalLayers::move_days`] (a hash of `seed`), never above the offset and at least
    /// the wind-mixed depth (`wind_depth` × wind / 15 m/s). *Our reading* of the file's
    /// keys.
    pub fn layer_depth(
        &self,
        region: &ThermalRegion,
        seed: u64,
        seconds: f64,
        wind: f64,
        season: f64,
    ) -> f64 {
        let period = self.move_days.max(0.01) * 86_400.0;
        let n = (seconds.max(0.0) / period) as u64;
        let u = crate::rng::unit_random(
            seed,
            crate::time::Tick(n),
            crate::state::UnitId(0),
            crate::rng::Stream::ThermalLayer.salt(),
        );
        let mixed = self.wind_depth * (wind / crate::weather::MAX_WIND).clamp(0.0, 1.0);
        let seasonal = region.offset + region.amplitude * season.clamp(0.0, 1.0);
        (seasonal + region.spread * (u - 0.5))
            .max(region.offset)
            .max(mixed)
    }

    /// The share (0..1) by which the interior ambience is lowered for a boat at `depth` m
    /// under a layer at `layer` m in `region`: the attenuation × the layer's weight
    /// (1 − e^(k × (depth − layer))) below it, none above. *Our reading.*
    pub fn interior_quiet(&self, region: &ThermalRegion, layer: f64, depth: f64) -> f64 {
        if depth <= layer {
            return 0.0;
        }
        let w = (1.0 - (region.k.min(0.0) * (depth - layer)).exp()).clamp(0.0, 1.0);
        (self.interior_attenuation * w).clamp(0.0, 1.0)
    }
}

/// The season's share 0..1 of the layer's yearly sinking at `north_m` (map metres north of
/// the equator) on day `day_of_year` (1..366): 1 at the end of winter (1 March in the
/// north, 1 September in the south), 0 half a year later, a cosine between. *Our reading.*
pub fn season_of(day_of_year: f64, north_m: f64) -> f64 {
    let deepest = if north_m >= 0.0 { 60.0 } else { 243.0 };
    0.5 * (1.0 + (std::f64::consts::TAU * (day_of_year - deepest) / 365.25).cos())
}

/// Moonlight on the visual detection at night, and how much moonlight is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moonlight {
    /// Share of the night's darkness loss a full moon takes away (0 without the crew
    /// visuals switch: the moon then only changes what is drawn).
    pub full_moon_impact: f64,
    /// The moon's light under a cloudy sky, as a share of a clear sky's (an overcast sky
    /// passes none).
    pub cloudy_share: f64,
    /// Moon elevation (degrees) below which its light fades.
    pub fade_elevation_deg: f64,
    /// The drawn moonlight under a clear sky, as a multiple of the set's own (the file's
    /// "Moon light multiplier": "the amount of moonlight and not so much detection").
    pub light_multiplier: f64,
}

/// Cloud cover below which the sky counts as clear, and from which overcast. *Our choice.*
pub const MOON_CLOUD_LIMITS: (f64, f64) = (0.3, 0.85);
/// Width of the cloud cover over which the sky's class blends into the next around each
/// of [`MOON_CLOUD_LIMITS`], so a thickening deck dims the moon smoothly. *Our choice.*
pub const MOON_CLOUD_BLEND: f64 = 0.1;

/// The sky's share in each of the file's four weather classes (clear, cloudy, overcast,
/// overcast with rain or mist; summing to 1) under `cover` with `rain` (0..1, [`rain_share`]):
/// the rain's share whole, the rest split by the cover at [`MOON_CLOUD_LIMITS`], each
/// limit blended over [`MOON_CLOUD_BLEND`] of cover, so a changing sky moves smoothly from
/// one class to the next. *Our reading* of the file's classes.
pub fn sky_classes(cover: f64, rain: f64) -> [f64; 4] {
    let step = |limit: f64| {
        let t = ((cover - limit) / MOON_CLOUD_BLEND + 0.5).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let (a, b) = (step(MOON_CLOUD_LIMITS.0), step(MOON_CLOUD_LIMITS.1));
    let dry = 1.0 - rain.clamp(0.0, 1.0);
    [dry * (1.0 - a), dry * (a - b), dry * b, 1.0 - dry]
}

/// The rain's share 0..1 of the weather class from a precipitation intensity (the
/// weather's `precip_intensity`): whole from the light rain's intensity on (*our reading*:
/// the file's last class is any rain).
pub fn rain_share(precip_intensity: f64) -> f64 {
    let light = opensh_core::visibility::precip_level_intensity(1);
    if light > 0.0 {
        (precip_intensity / light).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The share 0..1 of the moon's light that passes a sky of weather classes `classes`
/// ([`sky_classes`]): 1 clear, `cloudy` cloudy, none overcast or in rain (the file's
/// comment: "no moonlight when it is overcast. This is also used for rain & mist").
fn moon_through(classes: &[f64; 4], cloudy: f64) -> f64 {
    classes[0] + classes[1] * cloudy.clamp(0.0, 1.0)
}

impl Moonlight {
    /// The share 0..1 of the moon's light that passes a sky of `cover`: 1 clear, the
    /// cloudy share cloudy, 0 overcast (the file's three classes), blended across
    /// [`MOON_CLOUD_BLEND`] around each limit ([`sky_classes`] without rain).
    pub fn sky_share(&self, cover: f64) -> f64 {
        moon_through(&sky_classes(cover, 0.0), self.cloudy_share)
    }

    /// The moon's weight 0..1 with `illuminated` fraction, at `elevation_deg`, under
    /// `cover`.
    pub fn weight(&self, illuminated: f64, elevation_deg: f64, cover: f64) -> f64 {
        if elevation_deg <= 0.0 {
            return 0.0;
        }
        let height = if self.fade_elevation_deg > 0.0 {
            (elevation_deg / self.fade_elevation_deg).min(1.0)
        } else {
            1.0
        };
        illuminated.clamp(0.0, 1.0) * height * self.sky_share(cover)
    }

    /// The drawn moonlight's multiple of the set's own under `cover`: the multiplier ×
    /// the sky's share (the file: clear the multiplier, cloudy × the cloudy share,
    /// overcast, rain and mist none). The phase and the moon's height are drawn already.
    pub fn drawn_light(&self, cover: f64) -> f64 {
        self.light_multiplier.max(0.0) * self.sky_share(cover)
    }

    /// Daylight as the visual model sees it under a moon of `weight`: the darkness
    /// (1 − daylight) less the full moon's impact × weight. The player's side always; the
    /// enemy's eyes only in a set without the night light factor ([`NightLight`], which
    /// carries the moon for them).
    pub fn lit(&self, daylight: f64, weight: f64) -> f64 {
        let dark = 1.0 - daylight.clamp(0.0, 1.0);
        1.0 - dark * (1.0 - self.full_moon_impact.clamp(0.0, 1.0) * weight.clamp(0.0, 1.0))
    }
}

/// The night light factor's weather classes in the file's order, as its keys name them
/// ("Night light factor `<class>`").
pub const NIGHT_LIGHT_CLASSES: [&str; 4] = ["clear", "cloudy", "overcast", "overcast rain mist"];

/// The enemy's light factor at night (OAE's global tuning file; read whatever the crew
/// visuals switch says): the `Sim.cfg` `[Visual]` `Light factor` the enemy's eyes divide
/// the light on a target by is the file's day value while the sun is up, moves towards the
/// weather's night factor as the sun sinks below the horizon and is then lowered by the
/// moon (× (1 − impact × the moon's share), the file's own worked example) and the
/// northern lights, so a bright moon lets the enemy see farther. [`NightLight::value`]
/// works in the light's weight, the factor's reciprocal ([`light_weight`],
/// [`eye_light_factor`]). The player's side keeps [`Moonlight`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NightLight {
    /// The night light factors by weather class ([`NIGHT_LIGHT_CLASSES`]) as the file gives
    /// them: the factor the enemy's eyes divide by in full dark without a moon (OAE 1.4
    /// each; "higher means less chance of detection"); the night's weight is their
    /// reciprocal (1 / 1.4 ≈ 0.71). A class at 0 or below keeps the day's weight (*ours*:
    /// the file allows 0, which has no reciprocal).
    pub night: [f64; 4],
    /// The sun's tangent below the horizon at which the night's value is reached (the
    /// file's "Night light threshold sun under horizon"; OAE −0.25, about 14° down).
    pub threshold_tan: f64,
    /// How much a full moon high in a clear sky takes away of the night's factor (the
    /// file's "Impact full moon on light factor"; OAE 0.6: its example, 20 with an impact
    /// of 0.25 becomes 15 under a full moon).
    pub full_moon_impact: f64,
    /// The moon's light under a cloudy sky, as a share of a clear sky's (the file's "Moon
    /// light intensity cloudy as % from clear wheather"; OAE 0.6).
    pub cloudy_share: f64,
    /// Moon elevation (degrees) below which its light fades (the file's "Start fading
    /// Moonlight degree above horizon"; OAE 50).
    pub fade_elevation_deg: f64,
}

/// The multiplier on the cube of the moon's phase brightness in the night light's moon
/// share ([`NightLight::moon_share`], at most 1 after it): 1, so a half moon gives an
/// eighth of a full moon's share. *Reference*; the data carries no such key. The default of
/// the tunable `sensors.moon_albedo`.
pub const MOON_ALBEDO: f64 = 1.0;

/// The sky the night light factor reads at one instant ([`NightLight::value`]).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NightSky {
    /// Sun elevation (degrees, geometric).
    pub sun_elevation_deg: f64,
    /// The weather's share in each class ([`sky_classes`]).
    pub classes: [f64; 4],
    /// The moon's phase brightness, 0 at new moon rising linearly to 1 at full and back
    /// ([`phase_brightness`]).
    pub moon_brightness: f64,
    /// Moon elevation (degrees).
    pub moon_elevation_deg: f64,
    /// The northern lights' share `s` ([`northern_lights_share`]; 0 without them): the
    /// weight gains the night's base × `s` after the moon's divisor.
    pub northern_lights: f64,
}

/// The moon's phase brightness 0..1 from its illuminated fraction: 1 − the phase angle ÷
/// 180°, so it rises linearly with the phase position from 0 at new moon to 1 at full
/// (twice the position's distance from new moon) and falls back.
pub fn phase_brightness(illuminated: f64) -> f64 {
    let cos_angle = (2.0 * illuminated.clamp(0.0, 1.0) - 1.0).clamp(-1.0, 1.0);
    1.0 - cos_angle.acos() / std::f64::consts::PI
}

impl NightLight {
    /// Reads the night light keys through `num` (a key's number in the data set's global
    /// tuning file); `None` without the threshold or any night factor.
    pub fn from_keys(num: &dyn Fn(&str) -> Option<f64>) -> Option<Self> {
        let factors = NIGHT_LIGHT_CLASSES.map(|c| num(&format!("Night light factor {c}")));
        if factors.iter().all(Option::is_none) {
            return None;
        }
        Some(Self {
            night: factors.map(|f| f.unwrap_or(0.0)),
            threshold_tan: num("Night light threshold sun under horizon")?,
            full_moon_impact: num("Impact full moon on light factor").unwrap_or(0.0),
            cloudy_share: num("Moon light intensity cloudy as % from clear wheather")
                .unwrap_or(0.0),
            fade_elevation_deg: num("Start fading Moonlight degree above horizon").unwrap_or(0.0),
        })
    }

    /// The night's weight under weather classes `classes`: the classes' reciprocal night
    /// factors blended by their shares, a class without a factor at `day` (the day's
    /// weight, [`light_weight`]).
    pub fn night_value(&self, classes: &[f64; 4], day: f64) -> f64 {
        classes
            .iter()
            .zip(self.night)
            .map(|(w, n)| w.max(0.0) * if n > 0.0 { 1.0 / n } else { day })
            .sum()
    }

    /// The weight at the sun's tangent `sun_tan` before the moon: `day` with the sun up,
    /// then linear in the tangent to `night` at [`NightLight::threshold_tan`], `night`
    /// below.
    pub fn ramp(&self, day: f64, night: f64, sun_tan: f64) -> f64 {
        if sun_tan >= 0.0 {
            return day;
        }
        let t = if self.threshold_tan < 0.0 {
            (sun_tan / self.threshold_tan).clamp(0.0, 1.0)
        } else {
            1.0
        };
        day + t * (night - day)
    }

    /// The moon's share 0..1: the cube of the phase brightness × `albedo` (at most 1) ×
    /// the fade below [`NightLight::fade_elevation_deg`] (linear; nothing below the
    /// horizon) × the share passing the sky (clear 1, cloudy the cloudy share, overcast and
    /// rain none). A half moon gives an eighth of a full one.
    pub fn moon_share(
        &self,
        brightness: f64,
        elevation_deg: f64,
        classes: &[f64; 4],
        albedo: f64,
    ) -> f64 {
        if elevation_deg <= 0.0 {
            return 0.0;
        }
        let phase = (brightness.clamp(0.0, 1.0).powi(3) * albedo.max(0.0)).min(1.0);
        let fade = if self.fade_elevation_deg > 0.0 {
            (elevation_deg / self.fade_elevation_deg).min(1.0)
        } else {
            1.0
        };
        phase * fade * moon_through(classes, self.cloudy_share)
    }

    /// The moon's divisor on the weight: 1 − the full moon's impact × `share` (the factor
    /// × that), 1 where that is 0 or less.
    pub fn moon_divisor(&self, share: f64) -> f64 {
        let d = 1.0 - self.full_moon_impact * share;
        if d > 0.0 { d } else { 1.0 }
    }

    /// The night light's value, the weight the enemy's eyes give the light on a target,
    /// under `sky` from the day's weight `day` ([`light_weight`] of `Sim.cfg`'s light
    /// factor) with the moon's phase multiplier `albedo`: `day` with the sun up; below the
    /// horizon the ramp ([`NightLight::ramp`]) to the weather's night weight, divided by
    /// the moon's divisor, plus that base × the northern lights' share (`base × J / (1 −
    /// impact × J)`, [`super::aurora::NorthernLights::share`]): the aurora's term sits
    /// beside the moon's, before the one conversion, so both raise the weight and both let
    /// the enemy see farther. [`eye_light_factor`] turns it into the factor the enemy's
    /// eyes divide by.
    pub fn value(&self, day: f64, sky: &NightSky, albedo: f64) -> f64 {
        let sun_tan = sky.sun_elevation_deg.clamp(-89.0, 89.0).to_radians().tan();
        if sun_tan >= 0.0 {
            return day;
        }
        let base = self.ramp(day, self.night_value(&sky.classes, day), sun_tan);
        let share = self.moon_share(
            sky.moon_brightness,
            sky.moon_elevation_deg,
            &sky.classes,
            albedo,
        );
        base / self.moon_divisor(share) + base * sky.northern_lights.max(0.0)
    }
}

/// The weight the enemy's eyes give the light on a target under light factor `factor`
/// (`Sim.cfg`'s, or a night light factor): its reciprocal, the terms [`NightLight::value`]
/// works in; `None` for a factor of 0 or less (the light term off).
pub fn light_weight(factor: f64) -> Option<f64> {
    (factor > 0.0).then(|| 1.0 / factor)
}

/// The light factor the enemy's eyes divide the light on a target by, from the night
/// light's value ([`NightLight::value`]): the one place where that value becomes the
/// eyes' factor, its reciprocal (the file: a night factor's "higher means less chance of
/// detection", and the moon lowers it). No weight: no sight by the light (an endless
/// factor).
pub fn eye_light_factor(value: f64) -> f64 {
    if value > 0.0 {
        1.0 / value
    } else {
        f64::INFINITY
    }
}

/// The northern lights' share on the night light's value ([`NightSky::northern_lights`]):
/// the data set's northern lights at their strength now at the player's place
/// ([`super::aurora::now`], [`super::aurora::NorthernLights::share`]); 0 without them.
pub fn northern_lights_share(state: &crate::state::SimState) -> f64 {
    aurora_share(super::aurora::now(state))
}

/// [`northern_lights_share`] of an already worked out [`super::aurora::now`].
fn aurora_share(aurora: Option<(super::aurora::NorthernLights, f64)>) -> f64 {
    aurora.map_or(0.0, |(n, j)| n.share(j))
}

/// The light factor the enemy's eyes divide by now, from `day` (`Sim.cfg`'s): the data
/// set's night light ([`NightLight`]) under the sky clock's last light at the player's
/// place (its sun and moon), the sky's cloud cover and the weather's rain here; `None`
/// without the set's night light, the sky clock's light or a day factor above 0 (the
/// day's value stands).
pub fn enemy_light_factor(state: &crate::state::SimState, day: f64) -> Option<f64> {
    enemy_light_factor_with(state, day, super::aurora::now(state))
}

/// [`enemy_light_factor`] with the northern lights now already worked out
/// ([`super::aurora::now`]; one sensor pass works them out once).
pub fn enemy_light_factor_with(
    state: &crate::state::SimState,
    day: f64,
    aurora: Option<(super::aurora::NorthernLights, f64)>,
) -> Option<f64> {
    let n = state.tuning.sensor_factors.night_light?;
    let day = light_weight(day)?;
    let clock = state.sensors.sky?;
    let light = clock.light?;
    let rain = state
        .weather
        .as_ref()
        .map_or(0.0, |w| rain_share(w.here().precip_intensity));
    let sky = NightSky {
        sun_elevation_deg: light.sun_elevation_deg,
        classes: sky_classes(clock.cloud_cover, rain),
        moon_brightness: phase_brightness(light.moon_illuminated),
        moon_elevation_deg: light.moon_elevation_deg,
        northern_lights: aurora_share(aurora),
    };
    let albedo = state.tunables.get(crate::tunables::Tunable::MoonAlbedo);
    Some(eye_light_factor(n.value(day, &sky, albedo)))
}

/// The night's visual fog factors by fog level (0..3) and moon (the file's "Night visual
/// fog factor FM `<n>`" / "NM `<n>`"; its comment: used at night instead of `Sensors.cfg`'s
/// visual fog factor, higher = shorter detection; 0 = the day's value). Full-moon values
/// exist for the light fog levels only.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NightFog {
    /// Under a full moon, by fog level.
    pub full_moon: Vec<f64>,
    /// Under a new moon, by fog level.
    pub new_moon: Vec<f64>,
}

impl NightFog {
    /// The visual fog factor at fog level `level` under a moon of weight `moon` (0..1,
    /// [`Moonlight::weight`]) at `daylight`, from the day's `day`: the new-moon value
    /// moved towards the full-moon one by the moon (a level without a full-moon value keeps
    /// the new-moon one), eased in by the darkness (1 − daylight). *Our reading.*
    pub fn factor(&self, level: usize, moon: f64, daylight: f64, day: f64) -> f64 {
        let pick = |v: &[f64]| v.get(level).copied().filter(|x| *x > 0.0);
        let new = pick(&self.new_moon).unwrap_or(day);
        let night =
            pick(&self.full_moon).map_or(new, |full| new + moon.clamp(0.0, 1.0) * (full - new));
        let dark = 1.0 - daylight.clamp(0.0, 1.0);
        day + dark * (night - day)
    }
}

/// The night's fog distances by fog level and moon (the file's "Night
/// ObjectsRelativeZMax FM `<n>`" / "NM `<n>`"; its comment: used at night instead of the day's
/// `ObjectsRelativeZMax` of the sky scene's fog ranges, higher = more distant fog and a
/// longer detection range; 0 = the day's value). Full-moon values exist for the light fog
/// levels only.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NightFogDistance {
    /// Under a full moon, by fog level.
    pub full_moon: Vec<f64>,
    /// Under a new moon, by fog level (before [`NightFogDistance::new_moon_impact`]).
    pub new_moon: Vec<f64>,
    /// Factor on the new-moon values (the file's "Impact new moon on ObjectsRelativeZMax").
    pub new_moon_impact: f64,
    /// The day's `ObjectsRelativeZMax` by fog level (the sky scene's `EnvSim.FogDistances[]`,
    /// `opensh_world::SeaConstants::fog_distances`).
    pub day: Vec<f64>,
}

impl NightFogDistance {
    /// The factor on the visibility at fog level `level` under a moon of weight `moon`
    /// (0..1, [`Moonlight::weight`]) at `daylight`: the night's fog distance over the
    /// day's (the new-moon value × its impact moved towards the full-moon one by the moon;
    /// a level without a full-moon value keeps the new-moon one; a level without either or
    /// without a day value keeps the day's), eased in by the darkness (1 − daylight), as
    /// [`NightFog::factor`]. *Our reading*: the fog ranges are relative to one far
    /// distance, so the visibility scales with them.
    pub fn visibility_scale(&self, level: usize, moon: f64, daylight: f64) -> f64 {
        let pick = |v: &[f64]| v.get(level).copied().filter(|x| *x > 0.0);
        let Some(day) = pick(&self.day) else {
            return 1.0;
        };
        let new = pick(&self.new_moon).map(|v| v * self.new_moon_impact.max(0.0));
        let full = pick(&self.full_moon);
        let night = match (new, full) {
            (Some(n), Some(f)) => n + moon.clamp(0.0, 1.0) * (f - n),
            (Some(n), None) => n,
            (None, Some(f)) => day + moon.clamp(0.0, 1.0) * (f - day),
            (None, None) => day,
        };
        let dark = 1.0 - daylight.clamp(0.0, 1.0);
        1.0 + dark * (night / day - 1.0)
    }
}

/// What the night does to the sight and to the picture now: one source for the visual
/// sensors ([`crate::sensors::update`]) and the drawn sky (the snapshot's
/// [`crate::weather::WeatherView`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NightLook {
    /// The moon's weight 0..1 ([`Moonlight::weight`]; 0 without the set's moonlight).
    pub moon: f64,
    /// The fog level here (0..3, [`fog_level_of`]).
    pub fog_level: usize,
    /// The drawn moonlight's multiple of the set's own ([`Moonlight::drawn_light`]; 0
    /// without: the moon lights nothing in stock and GWX;
    /// `documentation/rendering/ocean/shading.md`).
    pub moon_light: f64,
    /// The factor on the visibility, the watch's and the drawn fog's
    /// ([`NightFogDistance::visibility_scale`]; 1 without).
    pub visibility_scale: f64,
    /// The sky scene's aurora object's light: the multiple of its own colour it is drawn
    /// with ([`super::aurora::NorthernLights::light`]; 0 without northern lights or between
    /// their episodes).
    pub aurora_light: f64,
    /// The aurora object's opacity ([`super::aurora::NorthernLights::opacity`]; 0: not
    /// drawn).
    pub aurora_opacity: f64,
}

impl NightLook {
    /// Nothing changed (stock): the moon is a picture and gives no light.
    pub const NONE: NightLook = NightLook {
        moon: 0.0,
        fog_level: 0,
        moon_light: 0.0,
        visibility_scale: 1.0,
        aurora_light: 0.0,
        aurora_opacity: 0.0,
    };
}

/// The night's look now: the moon from the sky clock's last light under its cloud cover,
/// the fog level of the weather here (else of the sensors' visibility), the sky's
/// daylight (before the moon's correction), and the northern lights at their strength
/// now ([`super::aurora::now`]).
pub fn night_look(state: &crate::state::SimState) -> NightLook {
    night_look_with(state, super::aurora::now(state))
}

/// [`night_look`] with the northern lights now already worked out ([`super::aurora::now`]).
pub fn night_look_with(
    state: &crate::state::SimState,
    aurora: Option<(super::aurora::NorthernLights, f64)>,
) -> NightLook {
    let (aurora_light, aurora_opacity) =
        aurora.map_or((0.0, 0.0), |(n, j)| (n.light(j), n.opacity(j)));
    NightLook {
        aurora_light,
        aurora_opacity,
        ..moon_look(state)
    }
}

/// [`night_look`]'s moon and fog (no northern lights: the moon's weight alone needs no
/// walk of the aurora's clock).
pub(crate) fn moon_look(state: &crate::state::SimState) -> NightLook {
    let f = &state.tuning.sensor_factors;
    let Some(m) = f.moonlight else {
        return NightLook::NONE;
    };
    let Some(clock) = state.sensors.sky else {
        return NightLook::NONE;
    };
    let cover = clock.cloud_cover;
    let moon = clock.light.map_or(0.0, |l| {
        m.weight(l.moon_illuminated, l.moon_elevation_deg, cover)
    });
    let env = &state.sensors.environment;
    let fog_level = state.weather.as_ref().map_or_else(
        || fog_level_of(env.visibility),
        |w| fog_level_of(w.here().fog_visibility_m),
    );
    NightLook {
        moon,
        fog_level,
        moon_light: m.drawn_light(cover),
        visibility_scale: f
            .night_fog_distance
            .as_ref()
            .map_or(1.0, |d| d.visibility_scale(fog_level, moon, env.daylight)),
        ..NightLook::NONE
    }
}

/// The fog level (0..3) nearest to a visibility (m), as the weather's levels
/// (shared with the HUD's visibility report).
pub use opensh_core::visibility::nearest_fog_level as fog_level_of;

/// The data set's sensor factors (`tuning::Tuning::sensor_factors`). `Default`: none
/// (stock).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SensorFactors {
    /// How strongly the acoustic effects act on the enemy's sensors, by year (first year,
    /// factor), oldest first; empty: fully (1).
    pub year_effect: Vec<(i32, f64)>,
    /// The water stirred by each depth charge going off.
    pub charge_disturbance: Option<super::impairment::ChargeDisturbance>,
    /// A boat near the surface is hidden in the waves' noise.
    pub near_surface: Option<DepthEffect>,
    /// Echoes in shallow water (the sea depth under the boat).
    pub shallow_water: Option<super::impairment::ShallowWater>,
    /// The escorts' sensors fail for a while once their fire calls keep finding no charge.
    pub out_of_charges: Option<super::impairment::OutOfCharges>,
    /// Thermal layers.
    pub thermal: Option<ThermalLayers>,
    /// Moonlight on visual detection.
    pub moonlight: Option<Moonlight>,
    /// The night's visual fog factors (with the moonlight's switch).
    pub night_fog: Option<NightFog>,
    /// The night's fog distances (with the moonlight's switch).
    pub night_fog_distance: Option<NightFogDistance>,
    /// The enemy's light factor at night (outside the crew visuals switch).
    pub night_light: Option<NightLight>,
    /// The northern lights (`super::aurora`): on the enemy's night light factor and drawn.
    pub northern_lights: Option<super::aurora::NorthernLights>,
    /// The enemy's sonar and hydrophones work this much better or worse per patrol: a
    /// factor in 1 ± this on their ranges, drawn from the patrol's seed (OAE's random sonar
    /// option; *our choice* of the form; 0: off).
    pub random_sonar: f64,
    /// The thermal layer is this much shallower or deeper per patrol: a factor in 1 ± this
    /// on its depth, drawn from the patrol's seed (OAE's random thermocline option; *our
    /// choice*; 0: off).
    pub random_thermocline: f64,
}

impl SensorFactors {
    /// True if nothing is set (stock).
    pub fn is_empty(&self) -> bool {
        self.near_surface.is_none()
            && self.charge_disturbance.is_none()
            && self.out_of_charges.is_none()
            && self.shallow_water.is_none()
            && self.thermal.is_none()
            && self.moonlight.is_none()
            && self.night_fog.is_none()
            && self.night_fog_distance.is_none()
            && self.night_light.is_none()
            && self.northern_lights.is_none()
            && self.random_sonar == 0.0
    }

    /// Reads the night's groups through `num` (a key's number in the data set's global
    /// tuning file), `visuals` the file's crew visuals switch: the moonlight (its full-moon
    /// impact on the player's side only with the switch; the drawn light's multiplier
    /// outside it), the night's fog factors and fog distances (with the switch; the fog
    /// distances' day values come from the sky scene, `day` left empty here) and the
    /// enemy's night light factor (outside it).
    pub fn read_night(&mut self, num: &dyn Fn(&str) -> Option<f64>, visuals: bool) {
        let impact = num("Impact full moon on light factor").filter(|_| visuals);
        let multiplier = num("Moon light multiplier");
        if impact.is_some() || multiplier.is_some() {
            self.moonlight = Some(Moonlight {
                full_moon_impact: impact.unwrap_or(0.0),
                cloudy_share: num("Moon light intensity cloudy as % from clear wheather")
                    .unwrap_or(0.0),
                fade_elevation_deg: num("Start fading Moonlight degree above horizon")
                    .unwrap_or(0.0),
                light_multiplier: multiplier.unwrap_or(1.0),
            });
        }
        if impact.is_some() {
            let by_level = |key: &str, moon: &str| -> Vec<f64> {
                (0..4)
                    .map_while(|i| num(&format!("{key} {moon} {i}")))
                    .collect()
            };
            let fog = "Night visual fog factor";
            let (full_moon, new_moon) = (by_level(fog, "FM"), by_level(fog, "NM"));
            if !(full_moon.is_empty() && new_moon.is_empty()) {
                self.night_fog = Some(NightFog {
                    full_moon,
                    new_moon,
                });
            }
            let zmax = "Night ObjectsRelativeZMax";
            let (full_moon, new_moon) = (by_level(zmax, "FM"), by_level(zmax, "NM"));
            if !(full_moon.is_empty() && new_moon.is_empty()) {
                self.night_fog_distance = Some(NightFogDistance {
                    full_moon,
                    new_moon,
                    new_moon_impact: num("Impact new moon on ObjectsRelativeZMax").unwrap_or(1.0),
                    day: Vec::new(),
                });
            }
        }
        self.night_light = NightLight::from_keys(num);
    }

    /// A factor in 1 ± `spread` for `salt` under the patrol's `seed`.
    fn patrol_factor(seed: u64, spread: f64, salt: u64) -> f64 {
        let u = crate::rng::unit_random(
            seed,
            crate::time::Tick(0),
            crate::state::UnitId(0),
            crate::rng::Stream::ThermalLayer.salt() ^ salt,
        );
        1.0 + spread.clamp(0.0, 0.9) * (2.0 * u - 1.0)
    }

    /// The patrol's factors on the enemy's (hydrophone, sonar) ranges ([`random_sonar`]).
    ///
    /// [`random_sonar`]: SensorFactors::random_sonar
    pub fn enemy_acoustic_scale(&self, seed: u64) -> (f64, f64) {
        if self.random_sonar <= 0.0 {
            return (1.0, 1.0);
        }
        (
            Self::patrol_factor(seed, self.random_sonar, 0x4859_4452),
            Self::patrol_factor(seed, self.random_sonar, 0x534f_4e41),
        )
    }

    /// The patrol's factor on the thermal layer's depth ([`random_thermocline`]).
    ///
    /// [`random_thermocline`]: SensorFactors::random_thermocline
    pub fn thermocline_scale(&self, seed: u64) -> f64 {
        if self.random_thermocline <= 0.0 {
            return 1.0;
        }
        Self::patrol_factor(seed, self.random_thermocline, 0x5448_4552)
    }

    /// The year table's value for `year`: the latest entry not after it (the first entry
    /// before the table), 1 without a table.
    pub fn year_value(&self, year: i32) -> f64 {
        self.year_effect
            .iter()
            .rev()
            .find(|(from, _)| *from <= year)
            .or(self.year_effect.first())
            .map_or(1.0, |(_, f)| f.max(0.0))
    }

    /// The enemy's year factor at instant `at`: linear by the hour of the year from this
    /// year's value ([`SensorFactors::year_value`]) to the next year's (the last entry holds
    /// after the table); 1 without a table or an instant.
    pub fn year_factor(&self, at: Option<JulianDay>) -> f64 {
        let Some(t) = at.filter(|_| !self.year_effect.is_empty()) else {
            return 1.0;
        };
        let year = t.to_utc().year;
        let (this, next) = (self.year_value(year), self.year_value(year + 1));
        let start = |y: i32| UtcDateTime::midnight(y, 1, 1).map(|u| u.julian_day().0);
        let (Some(a), Some(b)) = (start(year), start(year + 1)) else {
            return this;
        };
        let hours = ((b - a) * 24.0).round().max(1.0);
        // Whole hours; the small margin keeps an exact hour from falling to the one before.
        let hour = ((t.0 - a) * 24.0 + 1.0e-6).floor().clamp(0.0, hours);
        this + (next - this) * hour / hours
    }
}

/// The thermal layer at the player's latitude (else the mission origin's) now: its depth
/// (the season from the mission's clock, the wind here, the patrol's random factor) and
/// region; `None` without thermal layers.
pub fn layer_here(state: &crate::state::SimState) -> Option<(f64, ThermalRegion)> {
    let f = &state.tuning.sensor_factors;
    let t = f.thermal?;
    let clock = state.sensors.sky;
    let seconds = state.tick.0 as f64 / f64::from(crate::time::TICKS_PER_SECOND);
    let at = state
        .player()
        .map_or(glam::DVec3::ZERO, |p| state.bodies[p.index()].position);
    // Map metres north of the equator (the world position's z points south).
    let north = clock.map_or(0.0, |c| -c.origin.offset(at).0.z);
    let region = t.region(north);
    let wind = crate::weather::wind_speed(state).unwrap_or(0.0);
    let season = clock.map_or(0.5, |c| {
        let u = c.time_at(seconds as u64).to_utc();
        let before: f64 = [
            31.0, 28.0, 31.0, 30.0, 31.0, 30.0, 31.0, 31.0, 30.0, 31.0, 30.0,
        ]
        .iter()
        .take(usize::from(u.month.clamp(1, 12)) - 1)
        .sum();
        season_of(before + f64::from(u.day), north)
    });
    let depth =
        t.layer_depth(&region, state.seed, seconds, wind, season) * f.thermocline_scale(state.seed);
    Some((depth, region))
}

/// The share (0..1) by which the player's interior ambience is lowered below the thermal
/// layer ([`ThermalLayers::interior_quiet`]); 0 without layers or a player.
pub fn interior_quiet(state: &crate::state::SimState) -> f64 {
    state.player().map_or(0.0, |p| interior_quiet_for(state, p))
}

/// [`interior_quiet`] of player boat `p` (any of a multiplayer battle's; the layer is the
/// one at the first player boat's latitude, [`layer_here`]).
pub fn interior_quiet_for(state: &crate::state::SimState, p: crate::state::UnitId) -> f64 {
    let Some(t) = state.tuning.sensor_factors.thermal else {
        return 0.0;
    };
    let Some((layer, region)) = layer_here(state) else {
        return 0.0;
    };
    t.interior_quiet(&region, layer, state.bodies[p.index()].depth())
}

/// The year of instant `t`.
pub fn year_of(t: JulianDay) -> i32 {
    t.to_utc().year
}

#[cfg(test)]
mod tests;
