use super::*;
use opensh_core::astro::UtcDateTime;
use opensh_render::{CloudKind, PrecipitationKind};

fn info(month: u8) -> MissionInfo {
    MissionInfo {
        start: UtcDateTime::new(1941, month, 1, 0, 0, 0.0).unwrap(),
        origin_lat_lon: (70.0, 20.0),
        clock_offset_h: 0,
    }
}

#[test]
fn the_object_sun_rises_towards_the_horizon() {
    assert_eq!(object_sun(60.0), OBJECT_SUN);
    assert_eq!(object_sun(15.0), OBJECT_SUN);
    assert_eq!(object_sun(10.0), LOW_SUN_OBJECT_SUN);
    assert_eq!(object_sun(-5.0), LOW_SUN_OBJECT_SUN);
    let mid = object_sun(12.5);
    assert!((mid - 0.5 * (OBJECT_SUN + LOW_SUN_OBJECT_SUN)).abs() < 1e-6);
    assert!(object_sun(11.0) > object_sun(14.0));
    // A flat light: the fill on a shaded side is near the direct sun on a lit one.
    const { assert!(OUTDOOR_FILL >= 0.75 * OBJECT_SUN) };
}

#[test]
fn night_exposure_falls_after_the_twilight() {
    assert_eq!(night_exposure(-9.5), 1.0);
    assert!((night_exposure(-13.0) - NIGHT_EXPOSURE).abs() < 1e-6);
    assert!(night_exposure(-11.5) < 1.0 && night_exposure(-11.5) > NIGHT_EXPOSURE);
}

#[test]
fn the_lens_wets_in_rain_and_after_a_dip() {
    let mut l = LensWater::default();
    assert_eq!(l.update(0.1, true, 5.0, 0.4), Some(0.4));
    assert_eq!(
        l.update(0.1, false, 5.0, 0.4),
        None,
        "outside cameras stay dry"
    );
    assert_eq!(
        l.update(0.1, true, -0.5, 0.0),
        None,
        "no drops under the sea"
    );
    let after = l.update(1.0, true, 5.0, 0.0).unwrap();
    assert!((after - (1.0 - 1.0 / LENS_DRY_S)).abs() < 1e-5);
    assert_eq!(l.update(LENS_DRY_S, true, 5.0, 0.0), Some(0.0));
    assert!((l.clock - (0.3 + 1.0 + f64::from(LENS_DRY_S))).abs() < 1e-6);
    // A crest rising near the lens throws water on it, then it dries.
    let wet = l.update(0.1, true, 0.25 * LENS_WAVE_REACH, 0.0).unwrap();
    assert!((wet - 0.75).abs() < 1e-5);
    let later = l.update(1.0, true, 5.0, 0.0).unwrap();
    assert!((later - (0.75 - 1.0 / LENS_DRY_S)).abs() < 1e-5);
}

#[test]
fn mission_keys_become_the_weather() {
    let w = opensh_sim::mission::Weather {
        fog: 0,
        clouds: 0,
        precip: 2,
        wind_heading_deg: 90.0,
        wind_speed: 12.0,
    };
    let rain = mission_weather(&w, &info(7), Some(150));
    assert_eq!(rain.precipitation, PrecipitationKind::Rain);
    assert_eq!(rain.cloud_kind, CloudKind::Storm);
    // No snow in any set: the Arctic winter rains too.
    let arctic = mission_weather(&w, &info(1), Some(150));
    assert_eq!(arctic.precipitation, PrecipitationKind::Rain);
    assert!((rain.wind.length() - 12.0).abs() < 1e-3);
}

#[test]
fn the_sim_light_uses_the_drawn_sun() {
    // The simulation's daylight clock and the renderer's sun clock for one mission see
    // the same sun (the sim's elevation is geometric, the sky's refracted: under 0.6°
    // apart), so the picture and the sensors agree on day, dusk and night.
    let info = MissionInfo {
        start: UtcDateTime::new(1941, 6, 1, 18, 0, 0.0).unwrap(),
        origin_lat_lon: (50.0, -20.0),
        clock_offset_h: 0,
    };
    let origin = WorldPos::from_geo(GeoPos::new(-20.0, 50.0, 0.0));
    let clock =
        opensh_sim::sensors::daylight::SkyClock::from_mission((1941, 6, 1, 18, 0, 0), origin, 0, 0)
            .unwrap();
    let mut sun = SunClock::new(info);
    let mut last = f64::INFINITY;
    for hour in 0..=6u64 {
        let s = hour * 3600;
        sun.lighting(s as f64);
        let drawn = sun.sun_elevation_deg();
        let light = opensh_sim::sensors::daylight::light_at(clock.time_at(s), 50.0, -20.0, 0.0);
        assert!(
            (drawn - light.sun_elevation_deg).abs() < 0.6,
            "{hour} h: drawn {drawn:.2}°, sim {:.2}°",
            light.sun_elevation_deg
        );
        // Dusk (sunset about 21:15 UTC there): the light falls through the evening.
        assert!(light.daylight <= last, "{hour} h: {}", light.daylight);
        last = light.daylight;
    }
    assert!(last < 0.3, "night by midnight UTC: {last}");
}

#[test]
fn the_sensors_see_as_far_as_the_drawn_fog() {
    // The number the game gives the simulation is the renderer's own, and the mission
    // loader's mapping gives the same (within the renderer's f32).
    for (fog, precip, wind, sea, month) in [
        (3, 0, 7.0, Some(0), 6),
        (0, 2, 15.0, Some(0), 6),
        (1, 1, 5.0, Some(150), 1),
        (0, 0, 22.0, None, 8),
    ] {
        let w = opensh_sim::mission::Weather {
            fog,
            clouds: 1,
            precip,
            wind_heading_deg: 90.0,
            wind_speed: wind,
        };
        let mut i = info(month);
        i.origin_lat_lon = (50.0, -20.0);
        let drawn = sensor_visibility(&w, &i, sea);
        let sim = opensh_sim::mission::weather_visibility(&w);
        assert!(
            (drawn - sim).abs() / sim < 1e-4,
            "{fog} {precip} {wind}: drawn {drawn}, sim {sim}"
        );
    }
    let heavy = opensh_sim::mission::Weather {
        fog: 3,
        ..Default::default()
    };
    let v = sensor_visibility(&heavy, &info(6), None);
    let want = opensh_core::visibility::FOG_LEVEL_VISIBILITY_M[3];
    assert!((v - want).abs() < 0.01 * want, "{v}");
}

#[test]
fn night_sky_follows_the_clock() {
    let mut sun = SunClock::new(info(6));
    let a = sun.night_sky(0.0);
    let b = sun.night_sky(6.0 * 3600.0);
    assert_ne!(a, b, "the stars turn with the sidereal time");
}
