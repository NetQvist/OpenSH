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
    // The crew's rule (twoteam/ai_escorts_spec_two_team.md 2.5, the player's crew (A)):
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
    // (twoteam/ai_escorts_spec_two_team.md 2.4 (A): the wave figure about 0.2 barely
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

/// The enemy's fog term (twoteam/ai_escorts_spec_two_team.md 2.4 (A)): any non-zero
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
    // twoteam/ai_escorts_spec_two_team.md 2.4 (A): the size does not matter.
    assert_eq!(oae, stock);
    assert_eq!(gwx, stock);
    assert!(stock < clear);
    assert_eq!(strength(0.0, 800.0), clear);
}
