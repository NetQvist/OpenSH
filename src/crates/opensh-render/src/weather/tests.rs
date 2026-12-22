use super::*;
use crate::sky::sun_direction;

#[test]
fn clouds_setting_parses_and_the_cheap_settings_keep_the_flat_deck() {
    assert_eq!("volumetric".parse(), Ok(CloudQuality::Volumetric));
    assert_eq!("Flat".parse(), Ok(CloudQuality::Flat));
    assert_eq!("off".parse(), Ok(CloudQuality::Off));
    assert!("puffy".parse::<CloudQuality>().is_err());
    assert_eq!(WeatherSettings::default().clouds, CloudQuality::Flat);
    assert_eq!(WeatherSettings::LOW.clouds, CloudQuality::Flat);
    assert!(!CloudQuality::Off.on() && CloudQuality::Flat.on());
}

#[test]
fn cloud_layer_thickness_blends_by_kind() {
    let mut w = Weather::preset(WeatherPreset::Partly);
    w.cloud_kind = CloudKind::Broken;
    w.cloud_mix = 0.0;
    assert_eq!(w.cloud_thickness_m(), CloudKind::Broken.thickness_m());
    w.cloud_mix = 1.0;
    assert_eq!(
        w.cloud_thickness_m(),
        CloudKind::Broken.heavier().thickness_m()
    );
}

#[test]
fn mission_levels_map_to_weather() {
    let clear = Weather::from_mission(&MissionWeather::default());
    assert_eq!(clear.cloud_cover, 0.0);
    assert_eq!(clear.precipitation, PrecipitationKind::None);
    assert_eq!(clear.visibility_m, 20_000.0);

    let storm = Weather::from_mission(&MissionWeather {
        fog: 1,
        clouds: 2,
        precip: 2,
        wind_heading_deg: 90.0,
        wind_speed: 15.0,
        ..Default::default()
    });
    assert_eq!(storm.cloud_kind, CloudKind::Storm);
    assert_eq!(storm.precipitation, PrecipitationKind::Rain);
    assert_eq!(storm.precipitation_intensity, 1.0);
    assert_eq!(storm.visibility_m, FOG_LEVEL_VISIBILITY_M[1]);
    // Heading 90 = coming from the east, blowing towards -X.
    assert!(storm.wind.abs_diff_eq(Vec3::new(-15.0, 0.0, 0.0), 1e-4));
    assert!(storm.effective_visibility_m() < 1500.0);

    // Rain from a clear sky gets a deck; out-of-range levels clamp.
    let rain = Weather::from_mission(&MissionWeather {
        fog: 9,
        precip: 1,
        ..Default::default()
    });
    assert!(rain.cloud_cover >= 0.85 && rain.cloud_kind == CloudKind::Overcast);
    assert_eq!(rain.visibility_m, FOG_LEVEL_VISIBILITY_M[3]);

    let arctic = MissionWeather {
        clouds: 2,
        precip: 1,
        sea_type: Some(150),
        month: Some(1),
        ..Default::default()
    };
    // No snow in any set: arctic seas get the same rain.
    assert_eq!(
        Weather::from_mission(&arctic).precipitation,
        PrecipitationKind::Rain
    );
    let summer = MissionWeather {
        month: Some(7),
        ..arctic
    };
    assert_eq!(
        Weather::from_mission(&summer).precipitation,
        PrecipitationKind::Rain
    );
}

#[test]
fn visibility_from_extinction() {
    let fog = Weather::preset(WeatherPreset::Fog);
    let v = fog.effective_visibility_m();
    assert!((v - FOG_LEVEL_VISIBILITY_M[3]).abs() < 0.01 * v, "{v}");
    // The clear air alone is far clearer than any fog level.
    let clear = Weather::preset(WeatherPreset::Clear);
    assert!((clear.effective_visibility_m() - 20_000.0).abs() < 50.0);
}

#[test]
fn presets_parse() {
    assert_eq!("Storm".parse(), Ok(WeatherPreset::Storm));
    assert!("hail".parse::<WeatherPreset>().is_err());
}

#[test]
fn celestial_rotation_places_the_pole_and_the_meridian() {
    // At 50 N the celestial pole stands 50° above the northern horizon.
    let m = celestial_rotation(50.0, 123.0);
    let pole = m * Vec3::Z;
    let up = 50f32.to_radians();
    assert!(
        pole.abs_diff_eq(Vec3::new(0.0, up.sin(), -up.cos()), 1e-5),
        "{pole}"
    );
    // A star on the equator at RA = LST is on the meridian, due south, at 90 − φ.
    let lst = 123f32.to_radians();
    let star = m * Vec3::new(lst.cos(), lst.sin(), 0.0);
    let el = 40f32.to_radians();
    assert!(
        star.abs_diff_eq(Vec3::new(0.0, el.sin(), el.cos()), 1e-5),
        "{star}"
    );
    // Six sidereal hours later it sets due west (−X).
    let m6 = celestial_rotation(50.0, 123.0 + 90.0);
    let set = m6 * Vec3::new(lst.cos(), lst.sin(), 0.0);
    assert!(set.abs_diff_eq(Vec3::NEG_X, 1e-5), "{set}");
    assert!((m.determinant() - 1.0).abs() < 1e-5);
}

#[test]
fn moon_phase_law() {
    assert!((moon_phase_brightness(0.0) - 1.0).abs() < 1e-6);
    // Quarter moon: about a tenth of full (the known opposition surge).
    let q = moon_phase_brightness(90.0);
    assert!((0.07..0.12).contains(&q), "{q}");
    assert!(moon_phase_brightness(170.0) < 0.01);
    let full = moon_phase_angle_deg(Vec3::Y, Vec3::NEG_Y);
    assert!(full < 1e-3);
}

#[test]
fn no_weather_changes_nothing() {
    let l = Lighting::daylight(sun_direction(30.0, 40.0), SkyDesc::default());
    let (out, u) = prepare(
        &l,
        None,
        None,
        Vec3::ZERO,
        None,
        Vec3::ZERO,
        (None, None, None),
    );
    assert_eq!(out, l);
    assert_eq!(u, WeatherUniforms::off());
}

#[test]
fn overcast_is_dimmer_and_greyer() {
    let l = Lighting::daylight(sun_direction(30.0, 40.0), SkyDesc::default());
    let clear = weather_lighting(&l, Some(&Weather::preset(WeatherPreset::Clear)), None);
    let over = weather_lighting(&l, Some(&Weather::preset(WeatherPreset::Overcast)), None);
    let storm = weather_lighting(&l, Some(&Weather::preset(WeatherPreset::Storm)), None);
    assert_eq!(clear.sky_color, l.sky_color);
    // The light under the deck: less than clear sky plus sun, grey, storms darker.
    let total = luminance(l.sun_color * l.direction_to_sun.y + PI * l.sky_color);
    assert!(PI * luminance(over.sky_color) < 0.5 * total);
    assert!(luminance(storm.sky_color) < luminance(over.sky_color));
    let blue = |c: Vec3| c.z / c.x;
    assert!(blue(over.sky_color) < blue(clear.sky_color));
    assert!(over.ground_color.max_element() < clear.ground_color.max_element());
}

#[test]
fn the_moon_light_scale_scales_the_moonlight_only() {
    let sun = sun_direction(0.0, -30.0);
    let l = Lighting::daylight(sun, SkyDesc::default());
    let full_moon = NightSky::new(sun_direction(180.0, 40.0), 50.0, 0.0);
    let mut s = WeatherState {
        night: Some(full_moon),
        ..Default::default()
    };
    let (_, one) = s.prepare(&l);
    s.night = Some(NightSky {
        moon_light_scale: 3.2,
        ..full_moon
    });
    let (_, more) = s.prepare(&l);
    assert!((more.moon_light[0] / one.moon_light[0] - 3.2).abs() < 1e-3);
    // The disc keeps its radiance.
    assert_eq!(more.moon_light[3], one.moon_light[3]);
}

#[test]
fn moonlight_brightens_the_night() {
    let sun = sun_direction(0.0, -30.0);
    let l = Lighting::daylight(sun, SkyDesc::default());
    let full_moon = NightSky::new(sun_direction(180.0, 40.0), 50.0, 0.0);
    let new_moon = NightSky::new(sun_direction(10.0, 40.0), 50.0, 0.0);
    let mut s = WeatherState {
        night: Some(full_moon),
        ..Default::default()
    };
    let (lit, u) = s.prepare(&l);
    s.night = Some(new_moon);
    let (dark, _) = s.prepare(&l);
    // The moonless glow is tuned to the observed night sky and the original draws no
    // moonlit scene, so the full moon adds far less than in nature (about 1.3× here).
    assert!(luminance(lit.sky_color) > 1.15 * luminance(dark.sky_color));
    assert!(u.moon_light[0] > 0.0 && u.moon_dir[3] > 0.99);
    // Even a moonless night is not pitch black (the glow of the night sky).
    assert!(dark.sky_color.min_element() > 0.0);
    // And far below daylight.
    let day = Lighting::daylight(sun_direction(0.0, 40.0), SkyDesc::default());
    assert!(luminance(lit.sky_color) < 0.01 * luminance(day.sky_color));
}

#[test]
fn equalize_ranks_as_a_stable_sort_by_value() {
    // Values with ties, as the data's 8-bit channels have.
    let v: Vec<f32> = (0..5000u32)
        .map(|i| (hash_pair(i, 7, 3) * 40.0).floor())
        .collect();
    let mut order: Vec<u32> = (0..v.len() as u32).collect();
    order.sort_by(|&a, &b| v[a as usize].total_cmp(&v[b as usize]));
    let n = (v.len() - 1) as f32;
    let mut want = vec![0.0; v.len()];
    let mut i = 0;
    while i < order.len() {
        let mut j = i;
        while j + 1 < order.len() && v[order[j + 1] as usize] == v[order[i] as usize] {
            j += 1;
        }
        for &k in &order[i..=j] {
            want[k as usize] = (i + j) as f32 * 0.5 / n;
        }
        i = j + 1;
    }
    let mut got = v;
    equalize(&mut got);
    assert_eq!(got, want);
}

#[test]
fn cloud_map_is_equalised_and_tiles() {
    let map = cloud_map(None, None);
    assert_eq!((map.width, map.height), (256, 256));
    let r: Vec<u8> = map.pixels.chunks(4).map(|p| p[0]).collect();
    let above = r.iter().filter(|&&v| v > 127).count() as f32 / r.len() as f32;
    assert!((above - 0.5).abs() < 0.02, "{above}");
    // From a data-like texture: density in alpha, any size.
    let tex = TextureData {
        label: "t".into(),
        width: 32,
        height: 32,
        pixels: (0..32 * 32)
            .flat_map(|i| [200, 210, 220, (i % 199) as u8])
            .collect(),
        color_space: ColorSpace::Srgb,
    };
    let m = cloud_map(Some(&tex), Some(&tex));
    assert_eq!(m.width, 32);
    assert_eq!(m.pixels.len(), 32 * 32 * 4);
}

#[test]
fn particle_counts_follow_intensity_and_settings() {
    let mut s = WeatherState {
        weather: Some(Weather::preset(WeatherPreset::Storm)),
        ..Default::default()
    };
    assert_eq!(s.particle_count(), MAX_RAIN_DROPS);
    assert_eq!(s.distant_drops(), DISTANT_RAIN_DROPS);
    s.set_settings(WeatherSettings {
        distant_rain: false,
        ..WeatherSettings::default()
    });
    assert_eq!((s.particle_count(), s.distant_drops()), (MAX_RAIN_DROPS, 0));
    s.set_settings(WeatherSettings::LOW);
    assert_eq!((s.particle_count(), s.distant_drops()), (0, 0));
    s.set_settings(WeatherSettings::default());
    s.weather = Some(Weather::preset(WeatherPreset::Overcast));
    assert_eq!(s.particle_count(), 0);
}

fn deg(e: f32) -> f32 {
    e.to_radians().sin()
}

#[test]
fn fog_levels_are_drawn_to_the_shared_visibility() {
    let k = visibility::KOSCHMIEDER as f32;
    let clear = visibility::CLEAR_AIR_EXTINCTION as f32;
    let shared = |v: f32| k / v - clear;
    // The clear day's haze as before.
    let haze = shared(FOG_LEVEL_VISIBILITY_M[0]);
    let (h, near) = drawn_fog(haze);
    assert!((h - drawn_fog_extinction(haze)).abs() < 1e-9, "{h}");
    assert!((near - FOG_NEAR_SHARE * FOG_LEVEL_VISIBILITY_M[0]).abs() < 1.0);
    // Each fog level: 2 % contrast at its own visibility (the watch's range).
    for &v in &FOG_LEVEL_VISIBILITY_M[1..] {
        let (sigma, r) = drawn_fog(shared(v));
        let depth = (sigma + clear) * v * v / (v + r);
        assert!((depth - k).abs() < 0.01 * k, "{v}: {depth}");
    }
    // Monotonic and continuous over the whole range.
    let mut prev = 0.0;
    for i in 0..400 {
        let v = 30_000.0 * (0.98f32).powi(i);
        let (sigma, _) = drawn_fog(shared(v));
        assert!(sigma >= prev - 1e-9, "{v}: {sigma} < {prev}");
        assert!(prev == 0.0 || sigma < prev * 1.2 + 1e-6, "{v}: jump");
        prev = sigma;
    }
    // The original's fog 1 profile (the sea's fog share at 32 m eye height): about 0.05
    // at 1.2 km, 0.73 at 6.2 km.
    let (sigma, r) = drawn_fog(shared(FOG_LEVEL_VISIBILITY_M[1]));
    let share = |d: f32| 1.0 - (-sigma * (-32.0f32 / 200.0).exp() * d * d / (d + r)).exp();
    assert!((share(1_200.0) - 0.05).abs() < 0.02, "{}", share(1_200.0));
    assert!((share(6_200.0) - 0.73).abs() < 0.12, "{}", share(6_200.0));
}

#[test]
fn fog_takes_the_horizon_brightness() {
    let haze = Vec3::new(0.65, 0.69, 0.73);
    let bright = Vec3::splat(2.0);
    // Clear day: never darker than the horizon, may be brighter.
    assert!(luminance(haze_light(bright, haze, 1.0, (0.0, 0.0))) > 1.5);
    assert!(luminance(haze_light(Vec3::splat(0.2), haze, 1.0, (0.0, 0.0))) > 0.99);
    // In fog: the horizon's brightness.
    assert!((luminance(haze_light(bright, haze, 1.0, (1.0, 1.0))) - 1.0).abs() < 1e-4);
    // Under the data's sky (no cap) the fog keeps the clear day's brightness, so the
    // exposure anchored to it does not jump as fog comes in.
    let clear_day = luminance(haze_light(bright, haze, 1.0, (0.0, 0.0)));
    let fog = luminance(haze_light(bright, haze, 1.0, (1.0, 0.0)));
    assert!((fog / clear_day - 1.0).abs() < 0.02, "{fog} {clear_day}");
    assert_eq!(fog_share(0.0), 0.0);
    let k = visibility::KOSCHMIEDER as f32;
    let clear = visibility::CLEAR_AIR_EXTINCTION as f32;
    assert!(fog_share(k / FOG_LEVEL_VISIBILITY_M[1] - clear) > 0.999);
}

/// A thick fog bank is grey with a little blue (`FOG_TINT`): the clear day's haze keeps its
/// colour, fog level 3 loses more than half of it, at the same brightness.
#[test]
fn heavy_fog_is_grey() {
    let k = visibility::KOSCHMIEDER as f32;
    let clear = visibility::CLEAR_AIR_EXTINCTION as f32;
    let shared = |level: usize| k / FOG_LEVEL_VISIBILITY_M[level] - clear;
    let blue = Vec3::new(0.1, 0.22, 0.38);
    let spread = |c: Vec3| c.max_element() - c.min_element();
    assert!((spread(fog_grey(blue, shared(0))) - spread(blue)).abs() < 1e-3);
    let (one, three) = (fog_grey(blue, shared(1)), fog_grey(blue, shared(3)));
    assert!(spread(three) < 0.45 * spread(blue) && spread(three) < spread(one));
    assert!((luminance(three) - luminance(blue)).abs() < 1e-4);
}

#[test]
fn twilight_glow_ends_between_ten_and_twelve_and_a_half_degrees() {
    let haze = Some(Vec3::new(0.17, 0.23, 0.29));
    assert!(twilight_glow(deg(-9.5), haze).max_element() > 0.0);
    assert_eq!(twilight_glow(deg(-13.0), haze), Vec3::ZERO);
    assert_eq!(twilight_glow(deg(3.0), haze), Vec3::ZERO);
    // The sky's own gain: none at dawn's 2.4° below, the full gain at 7° below.
    assert_eq!(twilight_sky_gain(deg(-2.4)), 1.0);
    assert!((twilight_sky_gain(deg(-7.0)) - TWILIGHT_SKY_GAIN).abs() < 1e-4);
    assert!(twilight_sky_gain(deg(-9.5)) < 2.0);
    // 03:00 (9.5° below) keeps the gain it had with the full gain 4 (about 1.47).
    assert!((twilight_sky_gain(deg(-9.5)) - 1.47).abs() < 0.03);
    assert!((twilight_sky_gain(deg(-7.7)) - TWILIGHT_SKY_GAIN).abs() < 1e-4);
    assert_eq!(twilight_sky_gain(deg(-11.0)), 1.0);
    // The dawn fill only just below the horizon.
    assert!(dawn_share(deg(-2.4)) > 0.99);
    assert_eq!(dawn_share(deg(1.0)), 0.0);
    assert_eq!(dawn_share(deg(-6.9)), 0.0);
}

#[test]
fn data_colours_tint_the_fill_and_the_low_sun() {
    let c = |r: u8, g: u8, b: u8| Vec3::new(r as f32, g as f32, b as f32) / 255.0;
    // Stock Atlantic ambient: warm at 2°, blue at night; black: no tint.
    let dawn = fill_hue(c(56, 29, 14)).unwrap();
    assert!(dawn.x > 1.2 && dawn.x > dawn.y && dawn.y > dawn.z, "{dawn}");
    let night = fill_hue(c(13, 19, 30)).unwrap();
    assert!(night.z > night.y && night.y > night.x, "{night}");
    assert!((luminance(night) - 1.0).abs() < 0.2);
    assert!(fill_hue(Vec3::ZERO).is_none());
    // A deep red low sun takes the table's orange; same luminance; a high sun keeps its
    // colour.
    let red = Vec3::new(3.0, 1.0, 0.2);
    let sun = c(221, 171, 130);
    let low = low_sun_hue(red, Vec3::new(0.0, deg(2.0), 1.0), sun);
    assert!((luminance(low) - luminance(red)).abs() < 1e-4);
    assert!(low.x / low.z < red.x / red.z, "{low}");
    assert_eq!(low_sun_hue(red, Vec3::new(0.0, deg(30.0), 1.0), sun), red);
    // All of the table's hue from 4° down, part of it at 12°, none from 20° up.
    let hue = unit_hue(sun).unwrap();
    assert!(
        (low / luminance(low) - hue).abs().max_element() < 1e-4,
        "{low}"
    );
    let mid = low_sun_hue(red, Vec3::new(0.0, deg(12.0), 1.0), sun);
    assert!(
        mid.x / mid.z < red.x / red.z && mid.x / mid.z > hue.x / hue.z,
        "{mid}"
    );
    let up = |e: f32| Vec3::new(0.0, e.to_radians().sin(), e.to_radians().cos());
    assert_eq!(low_sun_hue(red, up(20.5), sun), red);
    assert_ne!(low_sun_hue(red, up(19.0), sun), red);
    assert_eq!(
        low_sun_hue(red, Vec3::new(0.0, deg(2.0), 1.0), Vec3::ZERO),
        red
    );
}

#[test]
fn thin_layer_is_the_clear_weather_type() {
    assert_eq!(thin_cloud_share(0.0), 1.0);
    assert!((thin_cloud_share(0.25) - 0.5).abs() < 1e-6);
    assert_eq!(thin_cloud_share(0.5), 0.0);
    assert_eq!(thin_cloud_share(1.0), 0.0);
}

#[test]
fn cloud_layers_keep_the_textures_and_find_an_empty_layer() {
    let t = |w: u32, a: [u8; 2]| TextureData {
        label: String::new(),
        width: w,
        height: 1,
        pixels: [[200, 220, 240, a[0]], [0, 0, 0, a[1]]]
            .iter()
            .cycle()
            .take(w as usize)
            .flatten()
            .copied()
            .collect(),
        color_space: ColorSpace::Srgb,
    };
    assert_eq!(thin_cloud_mean(&t(2, [0, 0])), None);
    assert!((thin_cloud_mean(&t(2, [255, 51])).unwrap() - 0.6).abs() < 1e-6);
    let (a, b) = (t(2, [255, 51]), t(4, [10, 20]));
    let (edge, layers) = cloud_layers(&[Some(&a), None, Some(&b)]);
    assert_eq!((edge, layers.len()), (4, 3));
    assert!(layers.iter().all(|l| l.len() == 4 * 4 * 4));
    // The missing type is clear; the stored ones keep their colour and alpha.
    assert!(layers[1].iter().all(|&v| v == 0));
    assert_eq!(&layers[2][..4], &[200, 220, 240, 10]);
}

#[test]
fn deck_takes_the_cloud_colour_hue_at_its_luminance() {
    let light = Vec3::new(2.0, 2.0, 2.2);
    // White by day: no change in hue.
    let day = cloud_hue(light, Vec3::ONE);
    assert!((day - light).abs().max_element() < 1e-5, "{day}");
    // The tables' sunset pink: redder, same luminance.
    let dusk = cloud_hue(light, Vec3::new(175.0, 124.0, 122.0) / 255.0);
    assert!((luminance(dusk) - luminance(light)).abs() < 1e-4);
    assert!(dusk.x > dusk.y && dusk.y < light.y, "{dusk}");
    // Black: no tint.
    assert_eq!(cloud_hue(light, Vec3::ZERO), light);
}

#[test]
fn thin_layer_turns_the_deck_on_in_clear_weather() {
    let l = Lighting::daylight(sun_direction(160.0, 40.0), SkyDesc::default());
    let clear = Weather::preset(WeatherPreset::Clear);
    let off = prepare(
        &l,
        Some(&clear),
        None,
        Vec3::ZERO,
        None,
        Vec3::ZERO,
        (None, None, None),
    )
    .1;
    assert_eq!(off.cloud_map[3], 0.0);
    assert_eq!(off.thin[0], 0.0);
    let (lit, on) = prepare(
        &l,
        Some(&clear),
        None,
        Vec3::ZERO,
        None,
        Vec3::ZERO,
        (None, Some(0.1), None),
    );
    assert_eq!((on.cloud_map[3], on.thin[0]), (1.0, 1.0));
    // Its mean opacity takes its share of the sun.
    assert!((on.cloud_map2[2] - 0.9).abs() < 1e-5, "{:?}", on.cloud_map2);
    assert!(lit.ambient_fill.is_finite());
}

/// The star grid holds every star of the night sky, each in its own cell and in every cell
/// a pixel within its reach falls in; the shader's cell arithmetic and constants are ours.
#[test]
fn star_grid_finds_every_star_near_it() {
    use super::stars::{STAR_CELLS_PER_EDGE, STAR_REACH_DEG, star_cell};
    let grid = star_grid();
    let cells = (6 * STAR_CELLS_PER_EDGE * STAR_CELLS_PER_EDGE) as usize;
    assert_eq!(grid.cell_starts.len(), cells + 1);
    assert!(grid.cell_starts.windows(2).all(|w| w[0] <= w[1]));
    assert_eq!(*grid.cell_starts.last().unwrap() as usize, grid.stars.len());
    let all = opensh_core::stars::night_sky_stars();
    assert!(grid.stars.len() >= all.len() && grid.stars.len() < all.len() * 3);
    let in_cell = |c: u32, id: u32| {
        let r = grid.cell_starts[c as usize] as usize..grid.cell_starts[c as usize + 1] as usize;
        grid.stars[r].iter().any(|s| s.packed & 0xffff == id)
    };
    for (i, s) in all.iter().enumerate().step_by(7) {
        let (a, d) = (s.0.to_radians(), s.1.to_radians());
        let dir = Vec3::new(d.cos() * a.cos(), d.cos() * a.sin(), d.sin());
        let (e1, e2) = dir.any_orthonormal_pair();
        // Points around it at 0.9 of its reach.
        for k in 0..16 {
            let (sa, ca) = (k as f32 * std::f32::consts::FRAC_PI_8).sin_cos();
            let r = (STAR_REACH_DEG.0 * 0.9).to_radians();
            let p = (dir + (e1 * ca + e2 * sa) * r.tan()).normalize();
            assert!(in_cell(star_cell(p), i as u32), "star {i} from {p}");
        }
    }
    let src = include_str!("../../shaders/sky_stars.wgsl");
    assert!(src.contains(&format!("SKY_STAR_CELLS: u32 = {STAR_CELLS_PER_EDGE}u;")));
    let airglow = NIGHT_SKY_RATIO / STAR_RATIO;
    assert!(src.contains(&format!(
        "SKY_AIRGLOW: vec3<f32> = vec3<f32>({:.1}, {:.1}, {:.1});",
        airglow.x, airglow.y, airglow.z
    )));
}

/// The sky is fully dark only with the sun 18 degrees down and no moon up; a full moon
/// high up and twilight wash it out.
#[test]
fn dark_sky_follows_sun_and_moon() {
    let sun = |deg: f32| Vec3::new(0.0, deg.to_radians().sin(), -deg.to_radians().cos());
    let down = Vec3::NEG_Y;
    assert_eq!(dark_sky_visibility(sun(-25.0), down), 1.0);
    assert!(dark_sky_visibility(sun(-12.0), down) < 0.01);
    // A full moon opposite the sun, 25 degrees up.
    let full = -sun(-25.0);
    let v = dark_sky_visibility(sun(-25.0), full);
    assert!((0.05..0.12).contains(&v), "{v}");
    // A thin crescent near the sun washes out little.
    let crescent = Vec3::new(0.0, 0.3, -0.95).normalize();
    assert!(dark_sky_visibility(sun(-25.0), crescent) > 0.6);
}
