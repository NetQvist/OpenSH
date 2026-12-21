use super::*;

/// [`prepare_with_volume`] without the volumetric clouds' light.
#[cfg(test)]
pub(super) fn prepare(
    lighting: &Lighting,
    weather: Option<&Weather>,
    night: Option<&NightSky>,
    moon_sky_per_unit: Vec3,
    haze: Option<Vec3>,
    horizon_clear: Vec3,
    deck: (Option<f32>, Option<f32>, Option<Vec3>),
) -> (Lighting, WeatherUniforms) {
    let (l, u, _) = prepare_with_volume(
        lighting,
        weather,
        night,
        moon_sky_per_unit,
        haze.map(|color| Haze {
            color,
            data_sky: false,
        }),
        horizon_clear,
        deck,
    );
    (l, u)
}

/// The tables' haze as the fog takes it.
#[derive(Clone, Copy)]
pub(super) struct Haze {
    /// The tables' `FogColor` (sRGB).
    pub color: Vec3,
    /// The data's sky is drawn: it and the exposure take their brightness from the haze, so
    /// fog must not change the haze's (`HAZE_OVER_HORIZON` is for the model's sky).
    pub data_sky: bool,
}

/// What the steps of [`prepare_with_volume`] share.
struct Inputs<'a> {
    lighting: &'a Lighting,
    weather: Option<&'a Weather>,
    sky_desc: SkyDesc,
    /// The unit direction to the sun.
    sun: Vec3,
    /// The sun's illuminance at the top of the atmosphere.
    sun_top: f32,
    haze: Option<Haze>,
    horizon_clear: Vec3,
}

/// The moon and the night glow of one frame.
struct Moon {
    ground: Vec3,
    top: Vec3,
    dir: Vec3,
    sky: Vec3,
    night_sky: Vec3,
    /// How far above the horizon the moon stands (its direction's height, at least 0).
    up: f32,
}

/// What the cloud deck changes: the cover and the light through it.
struct Deck {
    cover: f32,
    mean_t: f32,
    sky_color: Vec3,
    /// The sky's light under the deck (radiance), for the horizon under clouds.
    under_deck: Vec3,
    volume: CloudVolume,
}

pub(super) fn prepare_with_volume(
    lighting: &Lighting,
    weather: Option<&Weather>,
    night: Option<&NightSky>,
    moon_sky_per_unit: Vec3,
    haze: Option<Haze>,
    horizon_clear: Vec3,
    (cloud_tile_m, thin_mean, cloud_color): (Option<f32>, Option<f32>, Option<Vec3>),
) -> (Lighting, WeatherUniforms, CloudVolume) {
    let mut u = WeatherUniforms::off();
    let mut l = *lighting;
    if weather.is_none() && night.is_none() {
        l.ambient_fill = object_fill(&l, 1.0, lighting.ambient_fill, 0.0, 0.0);
        return (l, u, CloudVolume::default());
    }
    let sky_desc = match lighting.background {
        Background::Sky(s) => s,
        Background::Color(_) => SkyDesc::default(),
    };
    let sun = lighting.direction_to_sun.try_normalize().unwrap_or(Vec3::Y);
    let sun_top = luminance(sky_desc.sun_illuminance).max(0.0);
    let inputs = Inputs {
        lighting,
        weather,
        sky_desc,
        sun,
        sun_top,
        haze,
        horizon_clear,
    };

    let moon = night_light(&inputs, night, moon_sky_per_unit, &mut u);
    let (moon_ground, moon_up, moon_sky, night_sky) =
        (moon.ground, moon.up, moon.sky, moon.night_sky);
    let clear_sky = lighting.sky_color + moon_sky + night_sky;
    let albedo = sky_desc.ground_albedo;

    let Deck {
        cover,
        mean_t,
        sky_color,
        under_deck,
        volume,
    } = cloud_deck(
        &inputs,
        &moon,
        clear_sky,
        (cloud_tile_m, thin_mean, cloud_color),
        &mut u,
    );
    let ground_light = lighting.sun_color * sun.y.max(0.0) * mean_t
        + moon_ground * moon_up * mean_t
        + PI * sky_color;
    let ground_color = match lighting.background {
        Background::Sky(_) => albedo * ground_light / PI,
        Background::Color(_) => {
            let before = luminance(lighting.sun_color * sun.y.max(0.0) + PI * lighting.sky_color);
            lighting.ground_color * (luminance(ground_light) / before.max(1e-9))
        }
    };
    l.sky_color = sky_color;
    l.ground_color = ground_color;
    if let Some(w) = weather {
        l.exposure *= 1.0 + (OVERCAST_EXPOSURE - 1.0) * cover * w.overcast_blend();
    }
    // The clear sky just above the horizon (mean of four azimuths, `horizon_clear`), with
    // the night glow: the fill's floor through twilight and the haze's least brightness.
    let horizon = luminance((horizon_clear + night_sky + moon_sky).lerp(under_deck, cover));
    l.ambient_fill = object_fill(&l, mean_t, lighting.ambient_fill, horizon, cover);
    if let Some(w) = weather {
        l.ambient_fill *= overcast_fill_scale(w, sun.y);
    }
    u.night_sky[3] = horizon;
    // The sky's own gain on the twilight glow (minus 1; sky and reflections only).
    u.cloud_map2[3] = twilight_sky_gain(sun.y) - 1.0;

    if let Some(w) = weather {
        fog_and_precipitation(&inputs, w, &moon, (mean_t, sky_color, ground_color), &mut u);
    }
    (l, u, volume)
}

/// Night: moon, its sky, the glow of the moonless sky, stars (into `u`).
fn night_light(
    c: &Inputs<'_>,
    night: Option<&NightSky>,
    moon_sky_per_unit: Vec3,
    u: &mut WeatherUniforms,
) -> Moon {
    let (sky_desc, sun, sun_top, haze) = (c.sky_desc, c.sun, c.sun_top, c.haze.map(|h| h.color));
    let mut moon_ground = Vec3::ZERO;
    let mut moon_top = Vec3::ZERO;
    let mut moon_dir = Vec3::NEG_Y;
    let mut moon_sky = Vec3::ZERO;
    let night_sky = if night.is_some() {
        NIGHT_SKY_RATIO * sun_top + twilight_glow(sun.y, haze) * sun_top
    } else {
        Vec3::ZERO
    };
    if let Some(n) = night {
        moon_dir = n.moon_direction.try_normalize().unwrap_or(Vec3::NEG_Y);
        let phase = moon_phase_brightness(moon_phase_angle_deg(sun, moon_dir));
        moon_top = MOON_TINT * (sun_top * MOON_LIGHT_RATIO * phase * n.moon_light_scale.max(0.0));
        let unit = SkyDesc {
            sun_illuminance: Vec3::ONE,
            ..sky_desc
        };
        moon_ground = moon_top * sky::sun_at(MIN_ALTITUDE, moon_dir, &unit);
        moon_sky = moon_sky_per_unit * moon_top / PI;
        let radius = n.moon_angular_radius.clamp(1e-4, 0.1);
        let solid_angle = std::f32::consts::TAU * (1.0 - radius.cos());
        u.moon_dir = moon_dir.extend(radius.cos()).to_array();
        u.moon_light = moon_ground
            .extend(sun_top * MOON_SUN_RATIO / solid_angle)
            .to_array();
        u.moon_sky = moon_sky.extend(luminance(moon_top)).to_array();
        let m = n.celestial_to_world;
        u.stars_x = m.x_axis.extend(sun_top * STAR_RATIO).to_array();
        u.stars_y = m.y_axis.extend(0.0).to_array();
        u.stars_z = m
            .z_axis
            .extend(dark_sky_visibility(sun, moon_dir))
            .to_array();
        u.night_sky = night_sky.extend(0.0).to_array();
    }
    let moon_up = moon_dir.y.max(0.0);
    Moon {
        ground: moon_ground,
        top: moon_top,
        dir: moon_dir,
        sky: moon_sky,
        night_sky,
        up: moon_up,
    }
}

/// Clouds: the light through the deck becomes the ambient under it (into `u`), and the
/// volume's light.
fn cloud_deck(
    c: &Inputs<'_>,
    moon: &Moon,
    clear_sky: Vec3,
    (cloud_tile_m, thin_mean, cloud_color): (Option<f32>, Option<f32>, Option<Vec3>),
    u: &mut WeatherUniforms,
) -> Deck {
    let (lighting, weather, sky_desc, sun) = (c.lighting, c.weather, c.sky_desc, c.sun);
    let (moon_top, moon_dir, moon_sky, night_sky, moon_up) =
        (moon.top, moon.dir, moon.sky, moon.night_sky, moon.up);
    let mut volume = CloudVolume::default();
    let (cover, tau, mut mean_t) = weather.map_or((0.0, 0.0, 1.0), |w| {
        (
            w.cloud_cover.clamp(0.0, 1.0),
            w.cloud_optical_depth(),
            w.mean_cloud_transmittance(),
        )
    });
    // The data's clear-weather layer: its mean opacity takes its share of the light.
    let thin = match (weather, thin_mean) {
        (Some(_), Some(m)) if m > 0.0 => thin_cloud_share(cover),
        _ => 0.0,
    };
    mean_t *= 1.0 - thin * thin_mean.unwrap_or(0.0).clamp(0.0, 1.0);
    let mut sky_color = clear_sky;
    // The sky's light under the deck (radiance), for the horizon under clouds.
    let mut under_deck = Vec3::ZERO;
    if let Some(w) = weather
        && (cover > 0.0 || thin > 0.0)
    {
        let base = w.cloud_base_m.clamp(50.0, 12_000.0);
        let sun_at_deck = sky::sun_at(base, sun, &sky_desc);
        let top = sun_at_deck * sun.y.max(0.0)
            + PI * (lighting.sky_color + moon_sky + night_sky)
            + moon_top * moon_up;
        // Two-stream diffuse transmittance of a slab with asymmetry g = 0.85 (physics).
        let diffuse = 1.0 / (1.0 + 0.75 * tau * (1.0 - 0.85));
        let under = top * diffuse / PI;
        // Cloud light is grey with a little blue left: the overcast at about
        // RGB 80, 85, 97 (the tint is tuned).
        let grey = Vec3::splat(luminance(under)) * OVERCAST_TINT;
        let under = under.lerp(grey, 0.75);
        under_deck = under;
        sky_color = clear_sky.lerp(under, cover);
        // At night the deck keeps the night's base glow (the twilight and the moonless
        // sky's light, which stand in for the dark-adapted eye) and only takes the
        // moonlight away, greyed: *art direction*, a storm night
        // as bright as a clear night (sea sRGB 7, 13, 17 against 7, 14, 18). Physically the deck would dim it
        // 10-20 times, more than the exposure can make up, and the frame went black.
        let glow = lighting.sky_color + night_sky;
        let night_deck = glow.lerp(Vec3::splat(luminance(glow)) * OVERCAST_TINT, cover);
        sky_color = sky_color.lerp(night_deck, night_share(sun.y));
        let drift = w.wind * CLOUD_DRIFT_FACTOR as f32;
        let tile = f64::from(cloud_tile_m.unwrap_or_else(|| w.cloud_kind.tile_m()));
        let t = w.time_s;
        let wrap = |v: f64, period: f64| v.rem_euclid(period) as f32;
        let ox = w.origin.x + f64::from(drift.x) * -t;
        let oz = w.origin.y + f64::from(drift.z) * -t;
        // The map is sampled at (position − drift·t) / tile.
        u.clouds = [cover, base, tau, w.overcast_blend()];
        u.cloud_map = [
            wrap(ox / tile, 1.0),
            wrap(oz / tile, 1.0),
            1.0 / tile as f32,
            1.0,
        ];
        u.cloud_map2 = [
            wrap(ox / (tile * MACRO_TILES), 1.0),
            wrap(oz / (tile * MACRO_TILES), 1.0),
            mean_t,
            0.0,
        ];
        // Multiple scattering in the deck greys its underside like the light under it.
        let top_grey = Vec3::splat(luminance(top)) * OVERCAST_TINT;
        // The overcast deck seen is dimmer than the light it lets through
        // ([`OVERCAST_DECK_RADIANCE`]); broken clouds keep their white.
        let seen = 1.0 + (OVERCAST_DECK_RADIANCE - 1.0) * w.overcast_blend();
        let light = top.lerp(top_grey, 0.75) * seen;
        let light = cloud_color.map_or(light, |c| cloud_hue(light, c));
        u.cloud_light = light.extend(0.0).to_array();
        u.cloud_sun = sun_at_deck.extend(0.0).to_array();
        u.thin = [thin, 0.0, 0.0, 0.0];
        // The volume's direct light: the sun, or the moon once it gives more at the layer.
        let moon_at_deck = if moon_top.max_element() > 0.0 {
            let unit = SkyDesc {
                sun_illuminance: Vec3::ONE,
                ..sky_desc
            };
            moon_top * sky::sun_at(base, moon_dir, &unit)
        } else {
            Vec3::ZERO
        };
        let (light_dir, direct) =
            if luminance(moon_at_deck) * moon_up > luminance(sun_at_deck) * sun.y.max(0.0) {
                (moon_dir, moon_at_deck)
            } else {
                (sun, sun_at_deck)
            };
        let direct = direct * seen;
        let thickness_m = w.cloud_thickness_m();
        volume = CloudVolume {
            light_dir,
            light: cloud_color.map_or(direct, |c| cloud_hue(direct, c)),
            thickness_m,
            extinction: tau * CLOUD_EXTINCTION_SCALE / thickness_m,
            storm: w.storm_blend(),
        };
    }
    Deck {
        cover,
        mean_t,
        sky_color,
        under_deck,
        volume,
    }
}

/// Fog, precipitation and wind of the weather `w` (into `u`): the fog lit by the sky and the
/// ground (`light`: the deck's mean transmittance, the sky's and the ground's colour).
fn fog_and_precipitation(
    c: &Inputs<'_>,
    w: &Weather,
    moon: &Moon,
    (mean_t, sky_color, ground_color): (f32, Vec3, Vec3),
    u: &mut WeatherUniforms,
) {
    let (lighting, sun, haze, horizon_clear) = (c.lighting, c.sun, c.haze, c.horizon_clear);
    let (moon_ground, moon_up) = (moon.ground, moon.up);
    let (fog_shared, precip, spray) = w.extinctions();
    let (fog, near) = drawn_fog(fog_shared);
    let precip_height = w.cloud_base_m.clamp(100.0, 3000.0);
    u.fog = [
        fog,
        w.fog_height_m.clamp(10.0, 10_000.0),
        precip,
        precip_height,
    ];
    u.fog2 = [spray, SPRAY_HEIGHT_M, 1.0, near.min(1.0e5)];
    let (dry, _) = overcast_shares(w, sun.y);
    u.stars_y[3] = (1.0 - OVERCAST_SKY_SEEN) * dry * (1.0 - fog_share(fog_shared));
    // Fog lit by the sky and ground and, multiply scattered, by the sun and moon.
    const ALBEDO: f32 = 0.95;
    let diffuse_sun = (lighting.sun_color * sun.y.max(0.0) + moon_ground * moon_up) * mean_t;
    let mut iso = ALBEDO * (0.7 * sky_color + 0.3 * ground_color + diffuse_sun / (2.0 * PI));
    if let (Some(h), Background::Sky(_)) = (haze, lighting.background) {
        let cap = if h.data_sky {
            0.0
        } else {
            fog_share(fog_shared)
        };
        iso = haze_light(
            iso,
            h.color,
            luminance(horizon_clear) * mean_t,
            (fog_share(fog_shared), cap),
        );
        iso = fog_grey(iso, fog_shared);
    }
    // The sun forward-scattered round its direction only in fog: the clear day's haze
    // is as bright towards the sun as away from it
    // (`FogColor`, 166, 176, 187 both ways at 08:00 and 16:00; it was 207 into the sun;
    // *our fit*).
    // How far fog veils the data sky's clouds (`sky.wgsl`).
    u.thin[1] = fog_share(fog_shared);
    // The fog's banks, and the drifting map they are read from under a cloudless sky too.
    u.thin[2] = fog_share(fog_shared);
    if u.thin[2] > 0.0 && u.cloud_map[2] <= 0.0 {
        let tile = f64::from(w.cloud_kind.tile_m());
        let along = |origin: f64, wind: f32| {
            let drift = f64::from(wind * CLOUD_DRIFT_FACTOR as f32) * w.time_s;
            ((origin - drift) / tile).rem_euclid(1.0) as f32
        };
        u.cloud_map = [
            along(w.origin.x, w.wind.x),
            along(w.origin.y, w.wind.z),
            1.0 / tile as f32,
            0.0,
        ];
    }
    let forward = ALBEDO * 0.5 * mean_t * fog_share(fog_shared);
    u.fog_light = iso.extend(forward).to_array();
    let i = w.precipitation_intensity.clamp(0.0, 1.0);
    let kind = match w.precipitation {
        PrecipitationKind::None => 0.0,
        PrecipitationKind::Rain => 1.0,
        PrecipitationKind::Snow => 2.0,
    };
    u.precip = [
        kind,
        if kind > 0.0 { i } else { 0.0 },
        w.wetness.clamp(0.0, 1.0),
        w.time_s.rem_euclid(TIME_WRAP_S) as f32,
    ];
    let wind = Vec3::new(w.wind.x, 0.0, w.wind.z);
    let ripples = if w.precipitation == PrecipitationKind::Rain {
        i
    } else {
        0.0
    };
    u.wind = wind.extend(ripples).to_array();
}
