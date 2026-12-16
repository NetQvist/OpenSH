//! The built-in slice scenario (a boat and a merchant).

use super::*;

/// Class name of the slice's player boat (stock Type VIIC).
pub const SLICE_PLAYER_CLASS: &str = "SSTypeVIIC";
/// Class name of the slice's merchant (stock C2 cargo ship, about 140 m, 6200 t).
pub const SLICE_MERCHANT_CLASS: &str = "KLS";
/// Start of the slice scenario, UTC.
pub const SLICE_START_UTC: (i32, u32, u32, u32, u32, u32) = (1941, 6, 1, 12, 0, 0);
/// Mission date of the slice as `YYYYMMDD`.
pub const SLICE_DATE: u32 = 19410601;
/// Crew rating of the slice's player boat: [`mis::DEFAULT_CREW_RATING`] (tier 3, the stock
/// Type VII crew most missions give).
pub const SLICE_CREW_RATING: i64 = mis::DEFAULT_CREW_RATING;
/// Merchant speed in the slice, knots.
pub const SLICE_MERCHANT_SPEED_KN: f64 = 8.0;
/// Weather of the built-in slice scenario: the mission editor's default wind, 5 m/s
/// (`notes/manual/mission-editor/mission-parameters.md`), blowing south (heading 180); the
/// game's stand-in weather for the slice is the same.
pub const SLICE_WEATHER: Weather = Weather {
    fog: 0,
    clouds: 0,
    precip: 0,
    wind_heading_deg: 180.0,
    wind_speed: 5.0,
};

/// Stand-in classes for the slice while `data::load_unit_class` cannot load them: the
/// unit folder's model, the `.cfg` `MaxSpeed`/`MaxSpeedSubmerged` (knots) and the hull
/// length from the unit catalogue (`notes/content/units/README.md`); everything else default.
pub(super) fn slice_fallback_class(vfs: &Vfs, name: &str) -> UnitClass {
    let submarine = name == SLICE_PLAYER_CLASS;
    let (model, max_kn, length) = if submarine {
        ("data/Submarine/NSS_Uboat7c/NSS_Uboat7c.dat", 17.0, 67.0)
    } else {
        ("data/Sea/NKLS_/NKLS_.dat", 15.5, 140.5)
    };
    let mut ship = ShipParams::default();
    ship.propulsion.max_speed = max_kn * KNOT;
    ship.hull.length = length;
    let params = if submarine {
        ClassParams::Submarine(SubmarineParams {
            ship,
            electric: Propulsion {
                max_speed: 7.6 * KNOT,
                ..Propulsion::default()
            },
            ..SubmarineParams::default()
        })
    } else {
        ClassParams::Ship(ship)
    };
    UnitClass {
        name: name.to_string(),
        model: if vfs.exists(model) {
            model.to_string()
        } else {
            String::new()
        },
        params,
    }
}

/// The built-in slice scenario: the player's Type VIIC and one merchant about 3 km off on a
/// crossing course, North Atlantic, daylight. Used until mission loading covers the slice,
/// and by tests.
///
/// Origin 50 N 20 W, 1941-06-01 12:00 UTC. The boat lies stopped at the origin, surfaced,
/// heading north. The merchant starts 3 km away on bearing 045 and steers west (270) at
/// 8 knots towards a waypoint 60 km on, so it crosses about 2.1 km ahead of the boat's bow
/// after roughly 8.6 minutes; it holds that course afterwards.
pub fn slice_scenario(vfs: &Vfs, seed: u64) -> Result<Scenario, MissionError> {
    let mut scenario = slice_units(vfs, seed)?;
    finish_scenario(vfs, &mut scenario.state, SLICE_DATE, SLICE_CREW_RATING);
    Ok(scenario)
}

/// The slice's units without [`finish_scenario`] (for scenarios that add units first).
pub(crate) fn slice_units(vfs: &Vfs, seed: u64) -> Result<Scenario, MissionError> {
    let origin = WorldPos::from_geo(GeoPos::new(-20.0, 50.0, 0.0));
    let geo = origin.to_geo();
    let mut state = SimState::new(seed);
    let mut report = LoadReport::default();

    let class = |state: &mut SimState, name: &str| {
        let class = data::load_unit_class(vfs, name).unwrap_or_else(|e| {
            tracing::warn!(class = name, error = %e, "slice class not loaded; using a stand-in");
            slice_fallback_class(vfs, name)
        });
        add_class_with_fit(state, class, &mut |n| {
            submarine_fit(vfs, n, SLICE_START_UTC.0)
        })
    };
    let boat_class = class(&mut state, SLICE_PLAYER_CLASS);
    let merchant_class = class(&mut state, SLICE_MERCHANT_CLASS);

    state.spawn(
        "Player",
        UnitKind::Submarine,
        Side::Axis,
        boat_class,
        true,
        Body::default(),
    );

    let bearing = 45.0_f64.to_radians();
    let start = heading_vector(bearing) * 3000.0;
    let speed = SLICE_MERCHANT_SPEED_KN * KNOT;
    let heading = 270.0_f64.to_radians();
    let merchant = state.spawn(
        "Merchant",
        UnitKind::Ship,
        Side::Allies,
        merchant_class,
        false,
        Body {
            position: start,
            heading,
            speed,
            ..Body::default()
        },
    );
    let far = start + heading_vector(heading) * 60_000.0;
    state
        .ai
        .set_route(merchant, Route::new(vec![Waypoint::new(far, speed)], speed));
    report.spawned = 2;
    state.sea = sea::Sea::from_weather(&SLICE_WEATHER, seed, sea::WaveConfig::load(vfs));
    state.sensors.sky = sky_clock(SLICE_START_UTC, origin, &SLICE_WEATHER);
    state.sensors.environment.visibility =
        weather_visibility(&SLICE_WEATHER, None, Some(SLICE_START_UTC.1));
    // The slice's weather stays as it is (no variation).
    state.weather = Some(
        crate::weather::DynamicWeather::new(SLICE_WEATHER, crate::weather::WeatherRules::default())
            .with_region(None, Some(SLICE_START_UTC.1)),
    );

    Ok(Scenario {
        state,
        start_utc: SLICE_START_UTC,
        clock_offset_h: 0,
        origin_lat_lon: (geo.lat, geo.lon),
        title: String::new(),
        weather: SLICE_WEATHER,
        report,
    })
}
