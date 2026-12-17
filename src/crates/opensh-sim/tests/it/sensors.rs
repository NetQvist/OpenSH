//! Sensors: visual detection, contact decay, periscope rule (synthetic scenarios).

use glam::DVec3;
use opensh_sim::physics::{HullDims, ShipParams, SubmarineParams};
use opensh_sim::sensors::SensorEnvironment;
use opensh_sim::sensors::periscope::Scope;
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, Order, Side, SimEvent, SimEventKind, SimState, Snapshot, UnitClass, UnitId,
    UnitKind, step,
};

/// A surfaced or submerged boat at the origin and a stopped small merchant `range` metres
/// north of it, broadside on (heading east).
fn scenario(range: f64, boat_depth: f64) -> (SimState, UnitId, UnitId) {
    let mut state = SimState::new(5);
    let sub = state.add_class(UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams::default()),
    });
    let ship = state.add_class(UnitClass {
        name: "small merchant".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 78.3,
                beam: 10.6,
                draught: 6.8,
            },
            mass: 2.325e6,
            ..ShipParams::default()
        }),
    });
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        sub,
        true,
        Body {
            position: DVec3::new(0.0, -boat_depth, 0.0),
            ..Body::default()
        },
    );
    let merchant = state.spawn(
        "merchant",
        UnitKind::Ship,
        Side::Allies,
        ship,
        false,
        Body {
            position: DVec3::new(0.0, 0.0, -range),
            heading: std::f64::consts::FRAC_PI_2,
            ..Body::default()
        },
    );
    (state, boat, merchant)
}

fn run(state: &mut SimState, seconds: f64, events: &mut Vec<SimEvent>) {
    for _ in 0..(seconds * 20.0).round() as u64 {
        step(state, &[], events);
    }
}

fn first(events: &[SimEvent], gained: bool, observer: UnitId, target: UnitId) -> Option<f64> {
    events.iter().find_map(|e| match e.kind {
        SimEventKind::ContactGained {
            observer: o,
            target: t,
        } if gained && o == observer && t == target => Some(e.tick.seconds()),
        SimEventKind::ContactLost {
            observer: o,
            target: t,
        } if !gained && o == observer && t == target => Some(e.tick.seconds()),
        _ => None,
    })
}

#[test]
fn ship_at_4_km_seen_in_clear_day() {
    let (mut state, boat, merchant) = scenario(4000.0, 0.0);
    let mut events = Vec::new();
    run(&mut state, 60.0, &mut events);
    let t = first(&events, true, boat, merchant).expect("detected");
    eprintln!("small merchant at 4 km, clear day: detected after {t:.2} s");
    // Expected about 18 s: effective range ≈ 11.3 km, t = 0.5 s × (1 + 4000 / 113).
    assert!((15.0..=22.0).contains(&t), "detected after {t} s");
    let c = state.sensors.contacts_of(boat);
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].target, merchant);
    assert!((c[0].range - 4000.0).abs() < 1.0);
    assert!(c[0].bearing.abs() < 1e-6 || (c[0].bearing - std::f64::consts::TAU).abs() < 1e-6);
    assert_eq!(Snapshot::capture(&state).contacts, c);
}

#[test]
fn not_seen_at_night_in_poor_visibility() {
    let (mut state, boat, merchant) = scenario(4000.0, 0.0);
    state.sensors.environment = SensorEnvironment {
        daylight: 0.0,
        visibility: 1500.0,
        sea_state: 3.0,
    };
    let mut events = Vec::new();
    run(&mut state, 600.0, &mut events);
    assert!(first(&events, true, boat, merchant).is_none());
    assert!(state.sensors.contacts_of(boat).is_empty());
}

#[test]
fn contact_lost_after_decay_and_reacquired_quickly() {
    let (mut state, boat, merchant) = scenario(4000.0, 0.0);
    let mut events = Vec::new();
    run(&mut state, 30.0, &mut events);
    assert!(state.sensors.holds(boat, merchant));
    // The merchant vanishes over the horizon.
    state.bodies[merchant.index()].position.z = -40_000.0;
    let gone = state.tick.seconds();
    run(&mut state, 59.0, &mut events);
    assert!(
        state.sensors.holds(boat, merchant),
        "kept for the decay time"
    );
    run(&mut state, 2.0, &mut events);
    let lost = first(&events, false, boat, merchant).expect("lost");
    // A held contact is re-checked every `HELD_RECHECK_TICKS`: its loss of sight is
    // noticed up to that many ticks late.
    let recheck = opensh_sim::sensors::HELD_RECHECK_TICKS as f64 * opensh_sim::time::DT;
    assert!(
        (lost - gone - 60.0).abs() <= 0.1 + recheck,
        "lost {} s after",
        lost - gone
    );
    assert!(state.sensors.contacts_of(boat).is_empty());
    // Back in sight within the tracking-bonus time: re-acquired almost at once.
    state.bodies[merchant.index()].position.z = -4000.0;
    let back = state.tick.seconds();
    events.clear();
    run(&mut state, 2.0, &mut events);
    let again = first(&events, true, boat, merchant).expect("re-acquired");
    assert!(again - back < 0.5, "re-acquired after {} s", again - back);
}

#[test]
fn periscope_rule() {
    // At periscope depth (reference point 6 m down: keel 11.8 m) with the periscope down the
    // boat is blind.
    let (mut state, boat, merchant) = scenario(3000.0, 6.0);
    let mut events = Vec::new();
    run(&mut state, 120.0, &mut events);
    assert!(
        first(&events, true, boat, merchant).is_none(),
        "periscope down"
    );
    // Raised, the boat sees the ship...
    step(
        &mut state,
        &[Order {
            unit: boat,
            command: Command::Periscope {
                scope: Scope::Attack,
                extension: 1.0,
            },
        }],
        &mut events,
    );
    run(&mut state, 120.0, &mut events);
    assert!(state.sensors.holds(boat, merchant), "periscope sees");
    // ...but the ship does not see the still periscope 3 km off.
    assert!(!state.sensors.holds(merchant, boat));
    // Deep, the boat sees nothing.
    let (mut state, boat, merchant) = scenario(3000.0, 30.0);
    let mut events = Vec::new();
    run(&mut state, 120.0, &mut events);
    assert!(first(&events, true, boat, merchant).is_none());
    // Surfaced, the boat is seen by the ship.
    let (mut state, boat, merchant) = scenario(3000.0, 0.0);
    let mut events = Vec::new();
    run(&mut state, 120.0, &mut events);
    assert!(state.sensors.holds(merchant, boat));
}

#[test]
fn detection_is_deterministic() {
    let play = || {
        let (mut state, ..) = scenario(5000.0, 0.0);
        let mut events = Vec::new();
        run(&mut state, 90.0, &mut events);
        (Snapshot::capture(&state), events)
    };
    assert_eq!(play(), play());
}

/// Real data: the visual constants load from every data set; stock equals the defaults.
#[test]
#[ignore]
fn real_sensors_visual_config() {
    use opensh_sim::sensors::VisualConfig;
    for (label, var) in [
        ("stock", "OPENSH_DATA"),
        ("oae", "OPENSH_DATA_OAE"),
        ("gwx", "OPENSH_DATA_GWX"),
    ] {
        let Some(root) = opensh_testkit::data_root(var) else {
            continue;
        };
        let vfs = opensh_vfs::Vfs::new([root]).expect("data root readable");
        let c = VisualConfig::load(&vfs);
        println!("{label}: {c:?}");
        if label == "stock" {
            assert_eq!(c, VisualConfig::default());
        }
        assert!(c.detection_time > 0.0 && c.contact_decay > 0.0);
        // The sensor libraries: the boats' `Periscope` range, the AI's lowest target.
        let (range, min_height) = match label {
            "gwx" => (5000.0, 0.1),
            "oae" => (6000.0, 0.1),
            _ => (6000.0, 0.0),
        };
        assert_eq!(c.periscope_range, range, "{label}");
        assert!((c.ai_min_height - min_height).abs() < 1e-6, "{label}");
        // The aircraft's eyes: the `AI_Visual` set's `MaxRange`, which the packs raise
        // (not the stock constant).
        let aircraft = match label {
            "gwx" => 17_000.0,
            "oae" => 9000.0,
            _ => 8000.0,
        };
        assert_eq!(c.aircraft_range, aircraft, "{label}");
        // `Sim.cfg` (`SIM.CFG` in the packs): `[Visual]` fog, light and enemy surface factors
        // (OAE's fog factor is below 1, GWX's above), `[AI detection]` lost contact time
        // (minutes) and `[Mech]` wave keys, as the file has them.
        let (fog, light, surface, lost, waves) = match label {
            "oae" => (0.8, 1.3, 100.0, 30.0, (0.7, 0.06)),
            "gwx" => (1.25, 2.0, 350.0, 30.0, (0.5, 0.03)),
            _ => (1.0, 1.0, 400.0, 15.0, (0.5, 0.03)),
        };
        assert_eq!(
            (c.fog_factor, c.light_factor, c.enemy_surface),
            (fog, light, surface),
            "{label}"
        );
        let asw = opensh_sim::asw::AswConfig::load(&vfs);
        assert_eq!(asw.lost_contact_time, lost * 60.0, "{label}");
        // The other `Sim.cfg` keys of the review's second list: `[Visual]` detection time,
        // sensitivity, waves and enemy speed; `[Radar]` waves, detection time, sensitivity.
        let waves_visual = match label {
            "oae" => 0.8,
            _ => 1.0,
        };
        assert_eq!(
            (
                c.detection_time,
                c.sensitivity,
                c.waves_factor,
                c.enemy_speed
            ),
            (0.5, 0.01, waves_visual, 15.0 * opensh_sim::physics::KNOT),
            "{label}"
        );
        let radar = opensh_sim::sensors::radar::RadarFamily::load(&vfs);
        let waves_radar = if label == "stock" { 1.0 } else { 0.9 };
        assert_eq!(
            (radar.sim_waves, radar.detection_time, radar.sensitivity),
            (waves_radar, 1.0, 0.01),
            "{label}"
        );
        let w = opensh_sim::sea::WaveConfig::load(&vfs);
        assert_eq!((w.amplitude, w.attenuation), waves, "{label}");
    }
}

/// The sensors' sea terms read the sea where each unit is (`weather::local_sea`): an
/// escort in a gale front hears and sees worse than one in calm water, against the same
/// target at the same range (`documentation/simulation/sensors-light-weather.md`, "Weather").
#[test]
fn an_escort_in_a_gale_front_hears_and_sees_worse() {
    use glam::DVec2;
    use opensh_sim::sensors::acoustic::AcousticSet;
    use opensh_sim::weather::local_sea::{LocalSea, unit_sea_state};
    use opensh_sim::weather::{DynamicWeather, WeatherRules};
    use opensh_sim::{EngineOrder, mission::Weather as Levels};

    let mut state = SimState::new(11);
    let levels = Levels {
        wind_speed: 8.0,
        wind_heading_deg: 90.0,
        ..Levels::default()
    };
    state.set_weather(Some(DynamicWeather::new(levels, WeatherRules::patrol(5.0))));
    let mut events = Vec::new();
    step(&mut state, &[], &mut events);
    // The roughest and the calmest place of the fronts within 300 km.
    let local = LocalSea::of(&state).expect("the sea varies by position");
    let mut spots: Vec<(f64, DVec2)> = (-30..=30)
        .flat_map(|i| (-30..=30).map(move |j| DVec2::new(i as f64, j as f64) * 10_000.0))
        .map(|p| (local.scale_at(p), p))
        .collect();
    spots.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (calm, rough) = (spots[0], spots[spots.len() - 1]);
    eprintln!(
        "sea scale calm {:.2} at {}, rough {:.2} at {}",
        calm.0, calm.1, rough.0, rough.1
    );
    assert!(rough.0 > 1.25 && calm.0 < 0.8);
    let escort = state.add_class(UnitClass {
        name: "escort".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 62.0,
                beam: 10.0,
                draught: 4.5,
            },
            mass: 1.0e6,
            ..ShipParams::default()
        }),
    });
    let merchant = state.add_class(UnitClass {
        name: "merchant".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 78.3,
                beam: 10.6,
                draught: 6.8,
            },
            mass: 2.325e6,
            ..ShipParams::default()
        }),
    });
    // At each place an escort, a merchant 6 km north (sight) and one 2 km east under way
    // (hearing; the sea does not slow her below the storm limit).
    let mut groups = Vec::new();
    let mut orders = Vec::new();
    for (_, at) in [calm, rough] {
        let p = |dx: f64, dz: f64| DVec3::new(at.x + dx, 0.0, at.y + dz);
        let e = state.spawn(
            "escort",
            UnitKind::Ship,
            Side::Allies,
            escort,
            false,
            Body {
                position: p(0.0, 0.0),
                ..Body::default()
            },
        );
        let far = state.spawn(
            "far",
            UnitKind::Ship,
            Side::Axis,
            merchant,
            false,
            Body {
                position: p(0.0, -6000.0),
                heading: std::f64::consts::FRAC_PI_2,
                ..Body::default()
            },
        );
        let near = state.spawn(
            "near",
            UnitKind::Ship,
            Side::Axis,
            merchant,
            false,
            Body {
                position: p(2000.0, 0.0),
                speed: 5.0,
                ..Body::default()
            },
        );
        let mut set = AcousticSet::boat_hydrophone();
        set.sensor_heights = None;
        set.bearings = (0.0, std::f64::consts::PI);
        state.sensors.acoustic.set_sets(e, Some(set), None);
        orders.push(Order {
            unit: near,
            command: Command::Telegraph(EngineOrder::Flank),
        });
        groups.push((e, far, near));
    }
    step(&mut state, &orders, &mut events);
    run(&mut state, 3.0, &mut events);
    let seas: Vec<f64> = groups
        .iter()
        .map(|g| unit_sea_state(&state, g.0).expect("modelled sea"))
        .collect();
    let speeds: Vec<f64> = groups
        .iter()
        .map(|g| state.bodies[g.2.index()].speed)
        .collect();
    let see: Vec<Option<f64>> = groups
        .iter()
        .map(|&(e, far, _)| state.sensors.time_to_detect(e, far))
        .collect();
    let hear: Vec<Option<f64>> = groups
        .iter()
        .map(|&(e, _, near)| state.sensors.acoustic.time_to_detect(e, near))
        .collect();
    eprintln!("sea states {seas:?}, near speeds {speeds:?}; to see {see:?}, to hear {hear:?}");
    assert!(seas[1] > seas[0] + 1.0, "{seas:?}");
    assert!(
        (speeds[0] - speeds[1]).abs() < 0.02 * speeds[0],
        "{speeds:?}"
    );
    let worse = |calm: Option<f64>, rough: Option<f64>| {
        let calm = calm.expect("the calm escort detects");
        rough.is_none_or(|r| r > calm * 1.05)
    };
    assert!(worse(see[0], see[1]), "sight {see:?}");
    assert!(worse(hear[0], hear[1]), "hearing {hear:?}");
}

#[test]
fn a_ship_against_the_twilight_glow_is_seen_farther() {
    use opensh_core::astro::UtcDateTime;
    use opensh_core::coords::{GeoPos, WorldPos};
    use opensh_sim::sensors::daylight::{SkyClock, place};
    // 50 N 20 W, 1941-06-01, the sun 8–10° under the horizon after sunset: the same
    // merchant 6.5 km off towards the set sun stands black against the glow and is
    // sighted; on the opposite bearing it is lost in the dark sea.
    let start = (0..120)
        .map(|m| {
            UtcDateTime::new(1941, 6, 1, 21, 30, 0.0)
                .unwrap()
                .julian_day()
                .add_seconds(m * 60)
        })
        .find(|&t| {
            place::place_sky(t, 50.0, -20.0, 0.0)
                .light
                .sun_elevation_deg
                < -8.0
        })
        .expect("dusk");
    let sky = place::place_sky(start, 50.0, -20.0, 0.0);
    let origin = WorldPos::from_geo(GeoPos::new(-20.0, 50.0, 0.0));
    let sighted = |towards_sun: bool| {
        let (mut state, boat, merchant) = scenario(6500.0, 0.0);
        let az = if towards_sun {
            sky.sun_azimuth_deg
        } else {
            sky.sun_azimuth_deg + 180.0
        };
        state.bodies[merchant.index()].position = opensh_core::coords::bearing_vector(az) * 6500.0;
        state.sensors.sky = Some(SkyClock::new(start, origin, 0.0));
        let mut events = Vec::new();
        run(&mut state, 120.0, &mut events);
        first(&events, true, boat, merchant)
    };
    let west = sighted(true);
    let east = sighted(false);
    eprintln!(
        "sun {:.1}° at {:.0}°, daylight {:.2}: towards the sun {west:?}, away {east:?}",
        sky.light.sun_elevation_deg, sky.sun_azimuth_deg, sky.light.daylight
    );
    assert!(west.is_some() && east.is_none());
}

/// A data root with only `data/Cfg/SIM.CFG` (upper case, as the packs name it) under the
/// system temp folder; removed on drop.
struct CfgRoot(std::path::PathBuf);

impl CfgRoot {
    fn new(tag: &str, cfg: &str) -> Self {
        let root = std::env::temp_dir().join(format!("opensh_simcfg_{tag}_{}", std::process::id()));
        let dir = root.join("data").join("Cfg");
        std::fs::create_dir_all(&dir).expect("temp folder");
        std::fs::write(dir.join("SIM.CFG"), cfg).expect("temp file");
        Self(root)
    }

    fn vfs(&self) -> opensh_vfs::Vfs {
        opensh_vfs::Vfs::new([self.0.clone()]).expect("temp root readable")
    }
}

impl Drop for CfgRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `Sim.cfg` text with the keys of the review's section, with `fog` as the `[Visual]` fog factor.
fn sim_cfg_text(fog: &str) -> String {
    format!(
        "[Mech]\nWaves amplitude=0.7\t;[0,1]\nWaves attenuation=0.06\t;>=0\n\
         [AI Cannons]\nMax error angle=4\nMax fire range=20000\nMax fire wait=6\n\
         [AI AA guns]\nMax error angle=5\nMax fire range=2500\nMax fire wait=4\n\
         [AI detection]\nLost contact time=30\t;[min]\n\
         [Visual]\nFog factor={fog}\t;[>=0]\nLight factor=1.3\nEnemy surface factor=100\n"
    )
}

/// Every key of `Sim.cfg`'s first sections is read from a file named in the packs' case
/// (`SIM.CFG`), with the file's own values (here OAE's), and the fog factor is kept as
/// written, below 1 (OAE 0.8) or above (GWX 1.25), not clamped on load.
#[test]
fn sim_cfg_keys_are_read_through_the_packs_file_name() {
    use opensh_sim::asw::AswConfig;
    use opensh_sim::guns::AiGunnery;
    use opensh_sim::sea::WaveConfig;
    use opensh_sim::sensors::VisualConfig;

    for (tag, fog, want) in [("oae", "0.8", 0.8), ("gwx", "1.25", 1.25)] {
        let root = CfgRoot::new(tag, &sim_cfg_text(fog));
        let vfs = root.vfs();
        let waves = WaveConfig::load(&vfs);
        assert_eq!((waves.amplitude, waves.attenuation), (0.7, 0.06));
        let ai = AiGunnery::load(&vfs);
        assert_eq!(
            (
                ai.cannons.max_error_deg,
                ai.cannons.max_fire_range,
                ai.cannons.max_fire_wait
            ),
            (4.0, 20_000.0, 6.0)
        );
        assert_eq!(
            (
                ai.aa.max_error_deg,
                ai.aa.max_fire_range,
                ai.aa.max_fire_wait
            ),
            (5.0, 2500.0, 4.0)
        );
        assert_eq!(AswConfig::load(&vfs).lost_contact_time, 30.0 * 60.0);
        let v = VisualConfig::load(&vfs);
        assert_eq!(v.fog_factor, want);
        assert_eq!((v.light_factor, v.enemy_surface), (1.3, 100.0));
    }
}

/// A fog weight below 1 lets a ship be seen farther in fog than a full weight does, and a
/// weight above 1 acts as a full one (the blend's weight cannot pass 1); clear air is
/// the same for all.
#[test]
fn the_fog_factor_scales_how_much_fog_shortens_the_sight() {
    use opensh_sim::sensors::{VisualConfig, visual_range};

    let range = |fog: f64, visibility: f64| {
        let cfg = VisualConfig {
            fog_factor: fog,
            ..VisualConfig::default()
        };
        let env = SensorEnvironment {
            visibility,
            ..SensorEnvironment::default()
        };
        visual_range(&cfg, &env, 10.0, 1000.0, 20.0, 0.0)
    };
    let clear = range(1.0, 1.0e9);
    assert_eq!(range(0.8, 1.0e9), clear);
    assert_eq!(range(1.25, 1.0e9), clear);
    let (oae, stock, gwx) = (range(0.8, 800.0), range(1.0, 800.0), range(1.25, 800.0));
    assert!(oae > stock, "{oae} {stock}");
    assert_eq!(gwx, stock);
    assert!(stock < clear);
}
