//! Real-data group `real_night_light`: OAE's night light factor on an escort's eyes
//! (`documentation/simulation/sensor-factors.md`, "Night light factor"). Run:
//! `OPENSH_DATA_OAE=../assets/oae cargo test -p opensh-sim --release -- real_night_light
//! --ignored --nocapture` (or `python tools/test.py area night_light`).
//!
//! A destroyer steams at a stopped, surfaced boat beam-on to her at night, under a full,
//! a half and a new moon, in a clear sky and under heavy cloud; the distance at which her
//! eyes first hold the boat is printed beside the pack's own detection guide
//! (mod-pack documentation `oae/nsap-detection-guide`, its escort rows): full moon clear
//! 4.2–4.6 km, half moon 2.2–2.3 km, new moon 1.0–1.3 km, heavy cloud 0.4–1.1 km whatever the
//! moon. The distances are reported, not asserted: which way the moon moves the enemy's
//! factor is what the comparison shows.

use glam::DVec3;
use opensh_core::astro::{JulianDay, UtcDateTime};
use opensh_core::coords::WorldPos;
use opensh_formats::ini::{self, Comments, Ini};
use opensh_sim::ai::{Route, Waypoint};
use opensh_sim::data::UnitCatalog;
use opensh_sim::physics::KNOT;
use opensh_sim::sensors::daylight::{self, SkyClock};
use opensh_sim::sensors::factors::{self, SensorFactors};
use opensh_sim::state::ClassParams;
use opensh_sim::{Body, Side, SimState, UnitClass, UnitKind, step};
use opensh_vfs::Vfs;

/// The date the escort's fit is read for (no radar on a destroyer yet).
const DATE: u32 = 19410115;
/// How far north of the boat the destroyer starts (m; inside OAE's 9 km eye band).
const START_M: f64 = 7000.0;
/// The destroyer's speed (kn).
const ESCORT_KN: f64 = 8.0;
/// Runs per condition.
const SEEDS: u64 = 3;

/// The data set's global tuning file: the one `.cfg` in `data/Cfg` with keys before any
/// section header.
fn global_tuning(vfs: &Vfs) -> Option<Ini> {
    vfs.files_in("data/Cfg")
        .into_iter()
        .filter(|e| e.extension() == "cfg")
        .find_map(|e| {
            let ini = Ini::parse(&vfs.read(&e.path).ok()?, Comments::Inline);
            ini.section("").is_some().then_some(ini)
        })
}

/// OAE's night groups as the game loads them (`SensorFactors::read_night`, with the sky
/// scene's day fog distances).
fn night_factors(vfs: &Vfs) -> SensorFactors {
    let g = global_tuning(vfs).expect("OAE's global tuning file");
    let num = |k: &str| g.get("", k).and_then(ini::parse_f64);
    let visuals = num("Switch crew visuals correction on or off").is_some_and(|v| v != 0.0);
    let mut f = SensorFactors::default();
    f.read_night(&num, visuals);
    if let (Some(d), Ok(sea)) = (
        f.night_fog_distance.as_mut(),
        opensh_world::SeaConstants::load(vfs),
    ) {
        d.day = sea
            .fog_distances
            .iter()
            .map(|d| f64::from(d.objects.1))
            .collect();
    }
    f
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Moon {
    Full,
    Half,
    New,
}

/// A dark instant (the sun more than 18° down) at `origin` in the first 90 days of 1941 for
/// `moon`, the moon as high as such nights give: full at least 98 % lit, half 45–55 %, new at
/// most 2 %.
fn night_of(moon: Moon, origin: WorldPos) -> JulianDay {
    let geo = origin.to_geo();
    let start = UtcDateTime::midnight(1941, 1, 1)
        .expect("date")
        .julian_day();
    let mut best: Option<(f64, JulianDay)> = None;
    for hour in 0..90 * 24 {
        let t = start.add_seconds(hour * 3600);
        let l = daylight::light_at(t, geo.lat, geo.lon, 0.0);
        let lit = l.moon_illuminated;
        let fits = match moon {
            Moon::Full => lit >= 0.98,
            Moon::Half => (0.45..=0.55).contains(&lit),
            Moon::New => lit <= 0.02,
        };
        if l.sun_elevation_deg >= -18.0 || !fits {
            continue;
        }
        let score = match moon {
            Moon::New => -l.moon_elevation_deg,
            _ => l.moon_elevation_deg,
        };
        if best.is_none_or(|(s, _)| score > s) {
            best = Some((score, t));
        }
    }
    best.expect("a night for the moon").1
}

/// The first destroyer class of the set.
fn destroyer(vfs: &Vfs) -> UnitClass {
    let catalog = UnitCatalog::build(vfs);
    catalog
        .entries()
        .iter()
        .filter(|e| e.kind == UnitKind::Ship)
        .filter_map(|e| catalog.load(vfs, &e.class_name).ok())
        .find(|c| matches!(&c.params, ClassParams::Ship(p) if p.unit_type == 4))
        .expect("a destroyer class")
}

/// One run: the distance (m) at which the destroyer first holds the boat by sight, `None`
/// if she never does before passing within 150 m.
fn sighting(
    vfs: &Vfs,
    factors: &SensorFactors,
    class: &UnitClass,
    at: JulianDay,
    clouds: i64,
    seed: u64,
) -> Option<f64> {
    let mut state: SimState = opensh_sim::mission::slice_scenario(vfs, seed)
        .expect("slice scenario")
        .state;
    let boat = state.player().expect("boat");
    for id in state.ids().filter(|&id| id != boat).collect::<Vec<_>>() {
        state.bodies[id.index()].position = DVec3::new(0.0, 0.0, 80_000.0);
    }
    // The boat stopped on the surface, beam-on to the destroyer coming from the north.
    state.bodies[boat.index()].position = DVec3::ZERO;
    state.bodies[boat.index()].heading = std::f64::consts::FRAC_PI_2;
    state.bodies[boat.index()].speed = 0.0;
    // A fixed night: the sky clock at the instant, the cover of the clouds, a calm sea, the
    // fog level of the guide's column (clear: fog 0; heavy cloud: fog 1).
    state.weather = None;
    let origin = state.sensors.sky.expect("slice clock").origin;
    state.sensors.sky = Some(SkyClock::new(at, origin, daylight::cloud_cover(clouds, 0)));
    state.sensors.environment.visibility =
        opensh_core::visibility::fog_level_visibility(if clouds >= 2 { 1 } else { 0 });
    state.sea = opensh_sim::sea::Sea::new(
        opensh_ocean::SeaState::wind(1.0, opensh_sim::sea::wind_direction(0.0)),
        seed,
        opensh_sim::sea::WaveConfig::load(vfs),
    );
    state.tuning.sensor_factors = factors.clone();
    let c = state.add_class(class.clone());
    let speed = ESCORT_KN * KNOT;
    let from = DVec3::new(0.0, 0.0, -START_M);
    let escort = state.spawn(
        "destroyer",
        UnitKind::Ship,
        Side::Allies,
        c,
        false,
        Body {
            position: from,
            heading: std::f64::consts::PI,
            speed,
            ..Body::default()
        },
    );
    state.ai.set_route(
        escort,
        Route::new(
            vec![Waypoint::new(DVec3::new(0.0, 0.0, START_M), speed)],
            speed,
        ),
    );
    opensh_sim::asw::equip_units(vfs, &mut state, DATE, &[escort]);
    let mut events = Vec::new();
    let ticks = (2.0 * START_M / speed * 20.0) as u64;
    for _ in 0..ticks {
        step(&mut state, &[], &mut events);
        events.clear();
        let d = state.bodies[escort.index()].position - state.bodies[boat.index()].position;
        let range = d.x.hypot(d.z);
        if state.sensors.holds(escort, boat) {
            return Some(range);
        }
        if range < 150.0 {
            return None;
        }
    }
    None
}

#[test]
#[ignore]
fn real_night_light_escort_sighting_by_moon_and_cloud() {
    let Some((_, vfs)) = opensh_testkit::fresh_sets()
        .into_iter()
        .find(|(l, _)| *l == "oae")
    else {
        return;
    };
    let factors = night_factors(&vfs);
    let night = factors.night_light.expect("OAE's night light keys");
    println!("night light: {night:?}");
    // The night light's value at full dark under a clear full moon high: 1 / 1.4 / (1 − 0.6).
    let sky = factors::NightSky {
        sun_elevation_deg: -30.0,
        classes: factors::sky_classes(0.0, 0.0),
        moon_brightness: 1.0,
        moon_elevation_deg: 60.0,
        northern_lights: 0.0,
    };
    let full = night.value(1.3, &sky, factors::MOON_ALBEDO);
    assert!((full - 1.0 / 1.4 / 0.4).abs() < 1e-6, "{full}");
    let class = destroyer(&vfs);
    let origin = opensh_sim::mission::slice_scenario(&vfs, 1)
        .expect("slice scenario")
        .state
        .sensors
        .sky
        .expect("slice clock")
        .origin;
    let guide = |moon: Moon, clouds: i64| match (moon, clouds) {
        (_, 2) => "0.4-1.1 km",
        (Moon::Full, _) => "4.2-4.6 km",
        (Moon::Half, _) => "2.2-2.3 km",
        (Moon::New, _) => "1.0-1.3 km",
    };
    let mut runs = Vec::new();
    for moon in [Moon::Full, Moon::Half, Moon::New] {
        let at = night_of(moon, origin);
        for clouds in [0, 2] {
            for seed in 1..=SEEDS {
                runs.push((moon, at, clouds, seed));
            }
        }
    }
    let seen = opensh_testkit::par_map(&runs, |&(_, at, clouds, seed)| {
        sighting(&vfs, &factors, &class, at, clouds, seed)
    });
    println!(
        "destroyer {} at {ESCORT_KN} kn from {START_M} m, boat stopped beam-on",
        class.name
    );
    for (i, chunk) in runs.chunks(SEEDS as usize).enumerate() {
        let (moon, at, clouds, _) = chunk[0];
        let geo = origin.to_geo();
        let l = daylight::light_at(at, geo.lat, geo.lon, daylight::cloud_cover(clouds, 0));
        let ranges: Vec<String> = seen[i * SEEDS as usize..(i + 1) * SEEDS as usize]
            .iter()
            .map(|r| r.map_or_else(|| "not seen".to_owned(), |m| format!("{:.0} m", m)))
            .collect();
        println!(
            "{moon:?} moon ({:.0} % lit, {:.0} deg up, sun {:.0} deg), clouds {clouds}: {} \
             (guide {})",
            100.0 * l.moon_illuminated,
            l.moon_elevation_deg,
            l.sun_elevation_deg,
            ranges.join(", "),
            guide(moon, clouds),
        );
    }
}
