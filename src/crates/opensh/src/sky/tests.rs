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

/// The stock periscopes' lens: 4 s of drops, 3 s of blur, 0.3 m (`Radius` 0.03).
const SCOPE_LENS: crate::station_eye::CameraEffects = crate::station_eye::CameraEffects {
    drops_s: 4.0,
    blur_s: 3.0,
    radius_m: 0.3,
};

fn lens(mode: crate::view::ViewMode, effects: bool) -> LensCamera {
    LensCamera {
        mode,
        rain: wet_lens_view(mode),
        effects: effects.then_some(SCOPE_LENS),
    }
}

#[test]
fn the_lens_wets_in_rain_but_outside_cameras_stay_dry() {
    use crate::view::ViewMode as M;
    let mut l = LensWater::default();
    let bridge = lens(M::Bridge, false);
    assert_eq!(l.update(0.1, bridge, 5.0, 0.4).wet, Some(0.4));
    assert_eq!(l.update(0.1, lens(M::External, false), 5.0, 0.4).wet, None);
    assert_eq!(
        l.update(0.1, bridge, -0.5, 0.4).wet,
        None,
        "no drops under the sea"
    );
    // A camera without lens effects gets no drops from the sea: only the rain's.
    assert_eq!(l.update(0.1, bridge, 5.0, 0.0).wet, Some(0.0));
    let at_the_surface = l.update(0.1, bridge, 0.0, 0.0);
    assert_eq!((at_the_surface.wet, at_the_surface.blur), (Some(0.0), 0.0));
    assert!((l.clock - 0.5).abs() < 1e-6);
}

#[test]
fn drops_after_coming_out_and_near_the_surface() {
    use crate::view::ViewMode as M;
    let scope = lens(M::Periscope, true);
    let mut l = LensWater::default();
    l.update(0.1, scope, -1.0, 0.0);
    // Out of the sea: full drops, fading over `DropsDuration`.
    assert_eq!(l.update(0.1, scope, 0.5, 0.0).wet, Some(1.0));
    let wet = l.update(1.0, scope, 2.0, 0.0).wet.unwrap();
    assert!((wet - 0.75).abs() < 1e-6, "{wet}");
    assert_eq!(l.update(3.0, scope, 2.0, 0.0).wet, Some(0.0));
    // Above, the last height within `Radius`: at least (1 − depth / Radius) of them.
    l.update(0.1, scope, 0.1, 0.0);
    let wet = l.update(0.1, scope, 0.15, 0.0).wet.unwrap();
    assert!((wet - 0.5).abs() < 1e-6, "{wet}");
    // From farther up, a dip towards the surface throws no water.
    l.update(5.0, scope, 2.0, 0.0);
    assert_eq!(l.update(0.1, scope, 0.15, 0.0).wet, Some(0.0));
    // The rain's wetness shows where it is more.
    assert_eq!(l.update(0.1, scope, 2.0, 0.6).wet, Some(0.6));
    // An outside camera with lens effects: the drops alone, none once they ran off.
    let ship = lens(M::Ship, true);
    let mut l = LensWater::default();
    l.update(0.1, ship, -1.0, 0.9);
    assert_eq!(l.update(0.1, ship, 1.0, 0.9).wet, Some(1.0));
    assert_eq!(l.update(5.0, ship, 1.0, 0.9).wet, None);
}

#[test]
fn going_under_blurs_the_lens() {
    use crate::view::ViewMode as M;
    let scope = lens(M::Periscope, true);
    let mut l = LensWater::default();
    l.update(0.1, scope, 1.0, 0.0);
    // Under the sea after being above: full blur, fading over `BlurDuration`.
    assert_eq!(l.update(0.1, scope, -0.5, 0.0).blur, 1.0);
    let blur = l.update(1.5, scope, -2.0, 0.0).blur;
    assert!((blur - 0.5).abs() < 1e-6, "{blur}");
    assert_eq!(l.update(2.0, scope, -2.0, 0.0).blur, 0.0);
    // Below, the last depth within `Radius`: at least (1 + depth / Radius) of it.
    l.update(0.1, scope, -0.1, 0.0);
    let blur = l.update(0.1, scope, -0.15, 0.0).blur;
    assert!((blur - 0.5).abs() < 1e-6, "{blur}");
    // No blur without the controller, nor in another camera's first frame.
    let mut l = LensWater::default();
    let bare = lens(M::Periscope, false);
    l.update(0.1, bare, 1.0, 0.0);
    assert_eq!(l.update(0.1, bare, -0.5, 0.0).blur, 0.0);
    l.update(0.1, scope, 1.0, 0.0);
    assert_eq!(
        l.update(0.1, lens(M::ObsPeriscope, true), -0.5, 0.0).blur,
        0.0
    );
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
    // From the east, as the sea the hulls ride (`sea::wind_direction`).
    assert!(
        rain.wind
            .abs_diff_eq(glam::Vec3::new(-12.0, 0.0, 0.0), 1e-3)
    );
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

#[test]
fn the_rain_loop_follows_the_drawn_rain() {
    use opensh_core::visibility::Precipitation as P;
    // Heard as hard as the sky draws it; snow never plays the rain.
    assert_eq!(sound_rain(0.1, P::Rain), 0.1);
    assert_eq!(sound_rain(1.7, P::Rain), 1.0);
    assert_eq!(sound_rain(0.0, P::Rain), 0.0);
    assert_eq!(sound_rain(0.8, P::Snow), 0.0);
}
