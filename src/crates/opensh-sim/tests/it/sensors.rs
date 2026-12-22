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
    // The crew's rule:
    // the stand-in bridge record's base rate 1 / 15 s × the terms (light 1 / 0.8): about
    // 12 s on average, one draw.
    assert!((0.0..=60.0).contains(&t), "detected after {t} s");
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

/// An enemy eye looks at the contact it holds again at every one of its rounds: a boat that
/// goes under is caught by none after it, so the contact is gone by the first round 3 s
/// after the last catch, whenever the boat vanished.
#[test]
fn an_enemy_eye_looks_at_a_held_contact_at_every_round() {
    for k in 0..12 {
        let (mut state, boat, merchant) = scenario(2000.0, 0.0);
        let mut events = Vec::new();
        run(&mut state, 60.0 + 0.35 * f64::from(k), &mut events);
        assert!(state.sensors.holds(merchant, boat), "held at the start");
        events.clear();
        let gone = state.tick.seconds();
        for _ in 0..200 {
            state.bodies[boat.index()].position.y = -60.0;
            step(&mut state, &[], &mut events);
        }
        let lost = first(&events, false, merchant, boat).expect("lost") - gone;
        // The last catch up to one round (1.3 s) before she vanished, the loss noticed at
        // the round that ends up to 1.3 s after the 3 s.
        assert!((1.6..=4.4).contains(&lost), "run {k}: lost after {lost} s");
    }
}

/// A long freighter 2 km north of the boat, beam-on, between her and the small merchant 4 km
/// north ([`scenario`]).
fn put_between(state: &mut SimState) -> UnitId {
    let class = state.add_class(UnitClass {
        name: "freighter".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 160.0,
                beam: 20.0,
                draught: 8.0,
            },
            mass: 1.2e7,
            mast: Some(30.0),
            ..ShipParams::default()
        }),
    });
    let body = Body {
        position: DVec3::new(0.0, 0.0, -2000.0),
        heading: std::f64::consts::FRAC_PI_2,
        ..Body::default()
    };
    state.spawn(
        "freighter",
        UnitKind::Ship,
        Side::Allies,
        class,
        false,
        body,
    )
}

/// A ship behind another hull is not caught by the boat's watch, hydrophone or radar, while
/// the hull in front is; with realistic sensors off nothing hides her.
#[test]
fn a_ship_behind_another_hull_is_not_detected() {
    use opensh_sim::sensors::library::ElectronicSet;
    use opensh_sim::sensors::radar::RadarCommand;
    // The watch, the hydrophone and the radar on [the merchant, the freighter].
    let look = |realistic: bool, depth: f64| {
        let (mut state, boat, merchant) = scenario(4000.0, depth);
        state.realism.realistic_sensors = realistic;
        // Heading east: the ships are abeam, in the hydrophone's arc.
        state.bodies[boat.index()].heading = std::f64::consts::FRAC_PI_2;
        let freighter = put_between(&mut state);
        let set = ElectronicSet {
            max_range: 10_000.0,
            windows: vec![(0.0, std::f64::consts::TAU)],
            ..ElectronicSet::stock_gema()
        };
        state.sensors.radar.set_radar(boat, Some(set));
        let order = |unit, command| Order { unit, command };
        let orders = [
            order(boat, Command::Radar(RadarCommand::Power(true))),
            order(merchant, Command::Speed(5.0)),
            order(freighter, Command::Speed(5.0)),
        ];
        let mut events = Vec::new();
        step(&mut state, &orders, &mut events);
        let mut caught = [[false; 3]; 2];
        for _ in 0..(300 * 20) {
            state.bodies[boat.index()].position.y = -depth;
            for (k, id) in [merchant, freighter].into_iter().enumerate() {
                // Under way for the hydrophone, held in place for the line.
                let b = &mut state.bodies[id.index()];
                b.speed = 5.0;
                b.position.x = 0.0;
                caught[k][0] |= state.sensors.holds(boat, id);
                caught[k][1] |= state.sensors.acoustic.hydrophone_fix(boat, id).is_some();
                caught[k][2] |= state.sensors.radar.holds(boat, id);
            }
            step(&mut state, &[], &mut events);
        }
        caught
    };
    // On the surface the watch and the radar, 20 m down the hydrophone.
    for (depth, sensors) in [(0.0, [true, false, true]), (20.0, [false, true, false])] {
        let [behind, before] = look(true, depth);
        assert_eq!(behind, [false; 3], "behind her, {depth} m down");
        assert_eq!(before, sensors, "the hull in front, {depth} m down");
        assert_eq!(look(false, depth), [sensors; 2], "realistic sensors off");
    }
}

/// A contact the watch holds stays for its decay time once another hull hides the ship, as
/// one out of sight does, and is found again when the hull is gone.
#[test]
fn a_held_contact_fades_behind_another_hull() {
    let (mut state, boat, merchant) = scenario(4000.0, 0.0);
    let mut events = Vec::new();
    run(&mut state, 60.0, &mut events);
    assert!(state.sensors.holds(boat, merchant));
    let freighter = put_between(&mut state);
    let hidden = state.tick.seconds();
    events.clear();
    run(&mut state, 70.0, &mut events);
    let lost = first(&events, false, boat, merchant).expect("lost") - hidden;
    assert!((59.9..=60.4).contains(&lost), "lost after {lost} s");
    assert!(first(&events, true, boat, freighter).is_some());
    state.bodies[freighter.index()].position.x = 3000.0;
    run(&mut state, 5.0, &mut events);
    assert!(state.sensors.holds(boat, merchant), "found again");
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
    // The ship's eyes on the still periscope 3 km off are just above S at sea state 2
    // (the wave figure about 0.2 barely
    // weakens them), so it may or may not be seen in two minutes: not asserted.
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
            // The defaults leave the eyes' bands open (a synthetic world has no sensor
            // records); the data's `AI_Visual` and the boat's watch give stock's 8 km.
            assert_eq!((c.ai_range, c.watch_range), (8000.0, 8000.0));
            let mut d = VisualConfig::default();
            (d.ai_range, d.watch_range) = (c.ai_range, c.watch_range);
            assert_eq!(c, d);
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
        // The eyes of an aircraft without a record of its own: the `AI_Visual` set's
        // `MaxRange`, which the packs raise (not the stock constant).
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

/// The enemy's fog term: any non-zero
/// `Fog factor` switches it on, whatever its size; clear air and a factor of 0 leave the
/// strength as it is.
#[test]
fn any_fog_factor_switches_the_fog_term_on() {
    use opensh_sim::sensors::VisualConfig;
    use opensh_sim::sensors::detect::{AiLook, ai_strength};

    let strength = |fog: f64, visibility: f64| {
        let cfg = VisualConfig {
            fog_factor: fog,
            ..VisualConfig::default()
        };
        let look = AiLook {
            distance: 600.0,
            band: (0.0, 8000.0),
            visibility,
            light: 1.0,
            waves: 0.0,
            area: 1000.0,
            min_surface: 0.0,
            target_speed: 0.0,
            own_speed: 0.0,
            noise: 1.0,
        };
        ai_strength(&cfg.ai_keys(), cfg.sensitivity, &look)
    };
    let clear = strength(1.0, 1.0e9);
    assert_eq!(strength(0.8, 1.0e9), clear);
    let (oae, stock, gwx) = (
        strength(0.8, 800.0),
        strength(1.0, 800.0),
        strength(1.25, 800.0),
    );
    // The size does not matter.
    assert_eq!(oae, stock);
    assert_eq!(gwx, stock);
    assert!(stock < clear);
    assert_eq!(strength(0.0, 800.0), clear);
}

/// The enemy's eyes divide the light on the target by the data's light factor before
/// holding it to full strength: a light of 1.3 under a factor of 1.3 counts as full light
/// (as 1 under a factor of 1), more than 1 under 1.3. The player's watch reads at most
/// full light either way.
#[test]
fn light_above_full_counts_for_the_enemy_under_a_light_factor() {
    let eta = |daylight: f64, factor: f64| {
        let (mut state, boat, merchant) = scenario(6000.0, 0.0);
        state.sensors.visual.light_factor = factor;
        state.sensors.environment.daylight = daylight;
        let mut events = Vec::new();
        run(&mut state, 2.0, &mut events);
        (
            state
                .sensors
                .time_to_detect(merchant, boat)
                .expect("in reach"),
            state.sensors.time_to_detect(boat, merchant),
        )
    };
    let (bright, watch_bright) = eta(1.3, 1.3);
    let (plain, _) = eta(1.0, 1.0);
    let (dimmed, watch_dimmed) = eta(1.0, 1.3);
    assert!(bright > 0.0 && dimmed > 0.0, "{bright} {dimmed}");
    assert!((bright - plain).abs() < 1e-9 * plain, "{bright} {plain}");
    assert!(dimmed > bright * 1.05, "{dimmed} {bright}");
    assert_eq!(watch_bright, watch_dimmed);
}

/// Real data: how far and how fast an enemy destroyer's eyes find a stopped surfaced boat
/// and a periscope, and the boat's watch a merchant, through a day and two nights (clear
/// noon, overcast noon,
/// sunset, the ends of civil and nautical dusk, a full-moon night, a moonless night, an
/// overcast night), from both sides (looking south and looking north), in every data set.
/// Prints the mean time to the first sighting (s) by range; nothing is asserted (a scan for
/// tuning the light). Run: `cargo test -p opensh-sim --release --test it -- --ignored
/// --nocapture real_sensors_light_scan`.
#[test]
#[ignore]
fn real_sensors_light_scan() {
    use opensh_core::astro::{JulianDay, UtcDateTime};
    use opensh_sim::data::UnitCatalog;
    use opensh_sim::sensors::daylight::{SkyClock, envlight, light_at};

    const RANGES: [f64; 9] = [
        500.0, 1000.0, 1500.0, 2000.0, 3000.0, 4000.0, 5000.0, 6000.0, 8000.0,
    ];
    let jd = |y: i32, mo: u8, d: u8| UtcDateTime::new(y, mo, d, 0, 0, 0.0).unwrap().julian_day();
    for (label, vfs) in opensh_testkit::fresh_sets() {
        let base = opensh_sim::mission::slice_scenario(&vfs, 1)
            .expect("slice scenario")
            .state;
        let boat = base.player().expect("boat");
        let merchant = base
            .ids()
            .find(|&id| id != boat && base.units[id.index()].kind == UnitKind::Ship)
            .expect("merchant");
        let origin = base.sensors.sky.expect("sky clock").origin;
        let geo = origin.to_geo();
        let (lat, lon) = (geo.lat, geo.lon);
        // Instants for the conditions: a June day and a January night here.
        let scan =
            |from: JulianDay,
             days: i64,
             pick: &dyn Fn(&opensh_sim::sensors::daylight::Light) -> bool| {
                (0..days * 24 * 6)
                    .map(|k| from.add_seconds(k * 600))
                    .find(|&t| pick(&light_at(t, lat, lon, 0.0)))
            };
        let june = jd(1941, 6, 1);
        let noon = (0..24 * 6)
            .map(|k| june.add_seconds(k * 600))
            .max_by(|a, b| {
                light_at(*a, lat, lon, 0.0)
                    .sun_elevation_deg
                    .total_cmp(&light_at(*b, lat, lon, 0.0).sun_elevation_deg)
            })
            .unwrap();
        let after = |el: f64| {
            (0..24 * 60)
                .map(|k| noon.add_seconds(k * 60))
                .find(|&t| light_at(t, lat, lon, 0.0).sun_elevation_deg <= el)
                .expect("dusk")
        };
        let winter = jd(1941, 1, 1);
        let full = scan(winter, 120, &|l| {
            l.sun_elevation_deg < -20.0 && l.moon_illuminated > 0.97 && l.moon_elevation_deg > 30.0
        })
        .expect("full-moon night");
        let dark = scan(winter, 120, &|l| {
            l.sun_elevation_deg < -20.0 && l.moon_elevation_deg < -10.0
        })
        .expect("moonless night");
        let conditions = [
            ("clear noon", noon, 0.0),
            ("overcast noon", noon, 1.0),
            ("sunset", after(0.0), 0.0),
            ("civil dusk -6", after(-6.0), 0.0),
            ("nautical dusk -12", after(-12.0), 0.0),
            ("full moon night", full, 0.0),
            ("moonless night", dark, 0.0),
            ("overcast night", dark, 1.0),
        ];
        let catalog = UnitCatalog::build(&vfs);
        let destroyer = catalog
            .entries()
            .iter()
            .filter(|e| e.kind == UnitKind::Ship)
            .filter_map(|e| catalog.load(&vfs, &e.class_name).ok())
            .find(|c| matches!(&c.params, ClassParams::Ship(p) if p.unit_type == 4))
            .expect("a destroyer class");
        println!(
            "== {label}: destroyer {} at {lat:.1} N {lon:.1} E",
            destroyer.name
        );
        for (name, at, cover) in conditions {
            let l = light_at(at, lat, lon, cover);
            let mut prepared = base.clone();
            prepared.weather = None;
            prepared.sensors.sky = Some(SkyClock::new(at, origin, cover));
            let table = prepared
                .sensors
                .env_light
                .as_ref()
                .and_then(|t| t.sample(envlight::weather_type(cover), l.sun_elevation_deg));
            let c = prepared.add_class(destroyer.clone());
            let eye = prepared.spawn(
                "destroyer",
                UnitKind::Ship,
                Side::Allies,
                c,
                false,
                Body {
                    // Beyond her eyes' band, within the boat's own reach (so in play).
                    position: DVec3::new(0.0, 0.0, -12_000.0),
                    ..Body::default()
                },
            );
            // Her eyes from her fit; her hydrophone and sonar off (the eyes alone are read).
            opensh_sim::asw::equip_units(&vfs, &mut prepared, 19410601, &[eye]);
            prepared.sensors.acoustic.set_sets(eye, None, None);
            for id in [boat, merchant] {
                prepared.bodies[id.index()] = Body {
                    position: DVec3::new(if id == boat { 0.0 } else { 30_000.0 }, 0.0, 0.0),
                    heading: std::f64::consts::FRAC_PI_2,
                    ..Body::default()
                };
            }
            let mut events = Vec::new();
            run(&mut prepared, 5.0, &mut events);
            let surfaced = prepared.clone();
            let mut scoped = prepared.clone();
            step(
                &mut scoped,
                &[
                    Order {
                        unit: boat,
                        command: Command::Depth(11.0),
                    },
                    Order {
                        unit: boat,
                        command: Command::Periscope {
                            scope: Scope::Attack,
                            extension: 1.0,
                        },
                    },
                ],
                &mut events,
            );
            run(&mut scoped, 180.0, &mut events);
            let tips: Vec<f64> = opensh_sim::sensors::periscope::masts(&scoped, boat)
                .unwrap_or_default()
                .iter()
                .flatten()
                .map(|m| m.tip)
                .collect();
            println!(
                "-- {name}: sun {:.1} deg, moon {:.1} deg lit {:.2}, cover {cover}, scene daylight \
                 {:.3}, table (ambient, sun) {table:?}, night light {:.3}, boat depth {:.1} m, \
                 mast tips {tips:?}",
                l.sun_elevation_deg,
                l.moon_elevation_deg,
                l.moon_illuminated,
                prepared.sensors.environment.daylight,
                opensh_sim::sensors::daylight::night_light(&prepared),
                scoped.bodies[boat.index()].depth(),
            );
            // The destroyer's eyes on the boat; the boat's watch on the merchant (the
            // merchant `r` m off the boat, the destroyer out of the way).
            for (what, from, looker, target) in [
                ("surfaced boat", &surfaced, eye, boat),
                ("periscope", &scoped, eye, boat),
                ("merchant (watch)", &surfaced, boat, merchant),
            ] {
                for (side, sign) in [("looking south", -1.0), ("looking north", 1.0)] {
                    let times: Vec<String> = RANGES
                        .iter()
                        .map(|&r| {
                            let mut s = from.clone();
                            if looker == boat {
                                s.bodies[eye.index()].position = DVec3::new(-9000.0, 0.0, 0.0);
                                let p = s.bodies[boat.index()].position;
                                s.bodies[target.index()].position =
                                    p - DVec3::new(0.0, 0.0, sign * r);
                            } else {
                                let p = s.bodies[target.index()].position;
                                s.bodies[eye.index()].position = p + DVec3::new(0.0, 0.0, sign * r);
                                s.bodies[eye.index()].heading = 0.0;
                            }
                            let mut ev = Vec::new();
                            run(&mut s, 4.0, &mut ev);
                            match s.sensors.time_to_detect(looker, target) {
                                Some(0.0) => "held".to_string(),
                                Some(t) => format!("{t:.0}"),
                                None => "-".to_string(),
                            }
                        })
                        .collect();
                    println!("   {what:13} {side}: {}", times.join(" "));
                }
            }
        }
    }
    println!("ranges (m): {RANGES:?}");
}

/// The packs' wolfpack eye: an enemy boat whose visual record has the wolfpack range
/// (`sensors::pack_eye`) at the origin and a stopped small merchant `range` metres north of
/// it; the player's boat 500 m south of the enemy boat. `rule`: the packs' profile values on
/// (else none, as in stock); `max_range` the record's `MaxRange`.
fn pack_scene(range: f64, rule: bool, max_range: f64) -> (SimState, UnitId, UnitId) {
    use opensh_sim::asw::AswFit;
    use opensh_sim::asw::data::{AiEye, EyeFit};
    use opensh_sim::sensors::pack_eye::PackEye;

    let (mut state, boat, merchant) = scenario(range, 0.0);
    state.bodies[boat.index()].position = DVec3::new(0.0, 0.0, 500.0);
    let class = state.units[boat.index()].class;
    let pack = state.spawn(
        "pack boat",
        UnitKind::Submarine,
        Side::Axis,
        class,
        false,
        Body::default(),
    );
    opensh_sim::asw::set_fit(
        &mut state,
        pack,
        AswFit {
            eye: EyeFit::Own(AiEye {
                band: (0.0, max_range),
                ..AiEye::default_eyes()
            }),
            ..AswFit::default()
        },
    );
    state.detail.set_force_full(true);
    state.tuning.pack_eye = rule
        .then(|| PackEye::new(Some(1000.0), Some(6000.0), Some(10_000.0)))
        .flatten();
    (state, pack, merchant)
}

/// The packs' wolfpack eye sees a ship within the far range at its first round, by day and
/// by night (its level replaces the fall-off and the factors), never beyond the far range
/// nor in the heaviest fog.
#[test]
fn the_wolfpack_eye_sees_for_certain_within_its_far_range() {
    const RECORD: f64 = opensh_sim::sensors::pack_eye::PACK_EYE_RANGE;
    let gained = |range: f64, daylight: f64, fog_level: Option<i64>, seconds: f64| {
        let (mut state, pack, merchant) = pack_scene(range, true, RECORD);
        state.sensors.environment.daylight = daylight;
        if let Some(level) = fog_level {
            state.sensors.environment.visibility =
                opensh_core::visibility::fog_level_visibility(level);
        }
        let mut events = Vec::new();
        run(&mut state, seconds, &mut events);
        first(&events, true, pack, merchant)
    };
    // At once: the first round ends within 1.3 s.
    for range in [900.0, 3000.0] {
        let t = gained(range, 1.0, None, 2.0).expect("seen at once");
        assert!(t <= 1.35, "{range} m: seen after {t} s");
        let t = gained(range, 0.0, None, 2.0).expect("seen at once at night");
        assert!(t <= 1.35, "{range} m at night: seen after {t} s");
    }
    assert_eq!(
        gained(6500.0, 1.0, None, 60.0),
        None,
        "beyond the far range"
    );
    assert_eq!(gained(900.0, 1.0, Some(3), 60.0), None, "the heaviest fog");
    assert!(gained(900.0, 1.0, Some(2), 2.0).is_some(), "lighter fog");
}

/// Without the packs' rule (stock) the same record is an ordinary eye: the enemy's rule
/// with its fall-off and factors (nothing at night; a mean time far beyond the wolfpack
/// eye's far range by day); the rule leaves an ordinary record alone.
#[test]
fn the_wolfpack_rule_leaves_ordinary_eyes_alone() {
    const RECORD: f64 = opensh_sim::sensors::pack_eye::PACK_EYE_RANGE;
    let eta = |range: f64, rule: bool, max_range: f64, daylight: f64| {
        let (mut state, pack, merchant) = pack_scene(range, rule, max_range);
        state.sensors.environment.daylight = daylight;
        let mut events = Vec::new();
        run(&mut state, 1.5, &mut events);
        (
            state.sensors.time_to_detect(pack, merchant),
            first(&events, true, pack, merchant),
        )
    };
    // The record under the ordinary rule: nothing at night, a mean time at 12 km by day.
    assert_eq!(eta(3000.0, false, RECORD, 0.0), (None, None), "night");
    let (far, _) = eta(12_000.0, false, RECORD, 1.0);
    assert!(far.is_some_and(|t| t > 0.0), "{far:?}");
    // Under the rule: nothing beyond the far range, held at once within it at night.
    assert_eq!(eta(12_000.0, true, RECORD, 1.0), (None, None));
    assert_eq!(eta(3000.0, true, RECORD, 0.0).0, Some(0.0));
    // An ordinary record the same with the packs' rule on or off.
    for (range, daylight) in [(3000.0, 1.0), (7000.0, 1.0), (3000.0, 0.3)] {
        assert_eq!(
            eta(range, true, 8000.0, daylight),
            eta(range, false, 8000.0, daylight),
            "{range} m, daylight {daylight}"
        );
    }
}

/// Open sea 100 m deep with a block of land `height` m high over x in `x` and z in `z`.
#[derive(Debug)]
struct Island {
    x: (f64, f64),
    z: (f64, f64),
    height: f64,
}

impl opensh_sim::seabed::SeabedSource for Island {
    fn depth_at(&self, x: f64, z: f64) -> Option<f64> {
        let inside = (self.x.0..=self.x.1).contains(&x) && (self.z.0..=self.z.1).contains(&z);
        Some(if inside { -self.height } else { 100.0 })
    }
}

fn set_island(state: &mut SimState, island: Island) {
    state.set_seabed(Some(std::sync::Arc::new(island)));
}

/// The boat's watch loses a merchant crossing behind a 50 m island at once and finds her
/// again past it; nothing is reported of her while she is hidden.
#[test]
fn a_ship_behind_an_island_is_lost_and_found_again() {
    let (mut state, boat, merchant) = scenario(4000.0, 0.0);
    // 2 km north, 1 km wide: the line to the merchant 4 km north crosses it while she is
    // within about 1050 m of the boat's meridian.
    set_island(
        &mut state,
        Island {
            x: (-500.0, 500.0),
            z: (-2100.0, -1900.0),
            height: 50.0,
        },
    );
    let mut events = Vec::new();
    let mut held = Vec::new();
    // She runs east at 10 m/s from 3 km west of the meridian (moved by hand each tick).
    for k in 0..(600.0 * 20.0) as u64 {
        let t = k as f64 / 20.0;
        state.bodies[merchant.index()].position.x = -3000.0 + 10.0 * t;
        step(&mut state, &[], &mut events);
        held.push((t, state.sensors.holds(boat, merchant)));
    }
    let gained = first(&events, true, boat, merchant).expect("seen before the island");
    let lost = first(&events, false, boat, merchant).expect("lost behind it");
    assert!(gained < 190.0, "gained at {gained}");
    assert!((190.0..=200.0).contains(&lost), "lost at {lost} s");
    // Not held, and not gained again, while hidden.
    assert!(
        held.iter()
            .all(|&(t, h)| !(200.0..=400.0).contains(&t) || !h)
    );
    let regained = events
        .iter()
        .filter(|e| {
            matches!(e.kind, SimEventKind::ContactGained { observer, target }
                if observer == boat && target == merchant)
        })
        .map(|e| e.tick.seconds())
        .find(|&t| t > lost)
        .expect("found again past the island");
    assert!(
        (400.0..=520.0).contains(&regained),
        "regained at {regained} s"
    );
    assert!(state.sensors.holds(boat, merchant));
}

/// The line of sight ends at 30 % of the target's height: a ship with 60 m masts behind a
/// 15 m ridge is not seen though her masts stand clear of it; without the ridge she is.
#[test]
fn a_tall_ship_whose_low_point_is_hidden_is_not_seen() {
    let tall = |ridge: bool| {
        let (mut state, boat, merchant) = scenario(4000.0, 0.0);
        let mut dims = state.damage.hull(merchant).expect("a hull");
        dims.height = 60.0;
        state.damage.set_hull(merchant, dims);
        if ridge {
            set_island(
                &mut state,
                Island {
                    x: (-1000.0, 1000.0),
                    z: (-2050.0, -1950.0),
                    height: 15.0,
                },
            );
        }
        let mut events = Vec::new();
        run(&mut state, 300.0, &mut events);
        first(&events, true, boat, merchant)
    };
    assert!(tall(false).is_some(), "seen without the ridge");
    assert_eq!(tall(true), None, "hidden by the ridge");
}

/// The enemy's eyes have no terrain test: an escort sees the surfaced boat across the
/// island that hides the escort from the boat's watch.
#[test]
fn terrain_never_hides_the_boat_from_the_enemy() {
    let (mut state, boat, escort) = scenario(3000.0, 0.0);
    set_island(
        &mut state,
        Island {
            x: (-500.0, 500.0),
            z: (-1600.0, -1400.0),
            height: 50.0,
        },
    );
    let mut events = Vec::new();
    run(&mut state, 300.0, &mut events);
    assert!(
        first(&events, true, escort, boat).is_some(),
        "the escort sees her"
    );
    assert_eq!(
        first(&events, true, boat, escort),
        None,
        "the boat's watch does not"
    );
}
