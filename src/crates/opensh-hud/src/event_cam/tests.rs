use super::*;
use opensh_sim::Tick;
use opensh_sim::snapshot::{PlayerView, UnitView};

const BOAT: UnitId = UnitId(0);

#[test]
fn the_impact_shake_reads_and_fades() {
    let s = ImpactShake::parse(
            b"[TorpedoImpact]\r\nShakeMagnitude=0.02\r\nShakeFrequency=30\r\nShakeDuration=2\r\nBlurIntensity=0.01\r\nBlurDuration=1\r\n",
        )
        .expect("section");
    assert_eq!((s.magnitude, s.frequency, s.duration), (0.02, 30.0, 2.0));
    let w = Shake::weights(7);
    let (yaw, pitch) = s.swing(0.013, w);
    assert!(yaw.abs() <= 0.02 && pitch.abs() <= 0.02 && yaw != 0.0);
    assert_eq!(s.swing(2.5, w), (0.0, 0.0));
    assert!(ImpactShake::parse(b"[Other]\r\nA=1\r\n").is_none());
}

/// The blur is `BlurIntensity / BlurDuration x time left` of the main blur's strength,
/// clamped to 0..=1; the main blur is `[BlurEffect] MaxBlurMipMap` read as 2^m pixels.
#[test]
fn the_impact_blur_is_a_share_of_the_main_blur() {
    let s = ImpactShake::parse(b"[TorpedoImpact]\r\nBlurIntensity=0.01\r\nBlurDuration=1\r\n")
        .expect("section");
    assert_eq!(s.blur_px(0.0), 0.0, "no main blur record: no blur");
    let s = s.with_blur_effect(
        b"[WaterDroplets]\r\nMaxBlurMipMap=2\r\n\r\n[BlurEffect]\r\nMaxBlurMipMap=4\r\n",
    );
    assert_eq!(s.full_blur_px, 16.0);
    assert!((s.blur_strength(0.0) - 0.01).abs() < 1e-12);
    assert!((s.blur_strength(0.5) - 0.005).abs() < 1e-12);
    assert!((s.blur_strength(0.999) - 0.000_01).abs() < 1e-9);
    assert_eq!(s.blur_strength(1.0), 0.0);
    assert_eq!(s.blur_strength(-0.1), 0.0, "nothing before the hit");
    assert!((s.blur_px(0.0) - 0.16).abs() < 1e-6);
    // A strong intensity is clamped to the main blur's full strength.
    let strong = ImpactShake {
        blur: 5.0,
        blur_duration: 2.0,
        ..s
    };
    assert_eq!(strong.blur_strength(0.0), 1.0);
    assert!((strong.blur_strength(1.8) - 0.5).abs() < 1e-12);
}

/// The triangle wave: 0, 1, 0, -1 at the quarters, straight in between.
#[test]
fn the_shake_is_a_triangle_wave_with_seeded_weights() {
    for (x, y) in [
        (0.0, 0.0),
        (0.25, 1.0),
        (0.5, 0.0),
        (0.75, -1.0),
        (1.0, 0.0),
        (0.125, 0.5),
    ] {
        assert!((triangle(x) - y).abs() < 1e-12, "triangle({x})");
    }
    assert!((triangle(-0.25) + 1.0).abs() < 1e-12);
    // The weights: deterministic per seed, each 0.5 to 1 either way.
    assert_eq!(Shake::weights(42), Shake::weights(42));
    assert_ne!(Shake::weights(42), Shake::weights(43));
    for seed in 0..64 {
        for w in Shake::weights(seed) {
            assert!((SHAKE_WEIGHT_MIN..=1.0).contains(&w.abs()), "{w}");
        }
    }
    // A peak a quarter period in: the magnitude x the fade x the weight.
    let s = Shake {
        magnitude: 0.02,
        frequency: 30.0,
        duration: 2.0,
    };
    let t = 0.25 / 30.0;
    let (yaw, pitch) = s.swing(t, [1.0, -0.5]);
    let a = 0.02 * (1.0 - t / 2.0);
    assert!((yaw - a).abs() < 1e-12 && (pitch + 0.5 * a).abs() < 1e-12);
}

/// The launch shake: 0.04 at 3 Hz for 3 s, started by a torpedo strictly within 6 m.
#[test]
fn the_launch_shake_is_small_and_short() {
    assert_eq!(
        (
            LAUNCH_SHAKE.magnitude,
            LAUNCH_SHAKE.frequency,
            LAUNCH_SHAKE.duration
        ),
        (0.04, 3.0, 3.0)
    );
    let peak = (0..3000)
        .map(|i| {
            LAUNCH_SHAKE
                .swing(f64::from(i) / 1000.0, [1.0, 1.0])
                .0
                .abs()
        })
        .fold(0.0, f64::max);
    assert!(peak <= 0.04 && peak > 0.035, "{peak}");
    assert_ne!(LAUNCH_SHAKE.swing(2.9, [1.0, 1.0]), (0.0, 0.0));
    assert_eq!(LAUNCH_SHAKE.swing(3.0, [1.0, 1.0]), (0.0, 0.0));
    let eye = DVec3::new(10.0, -5.0, 20.0);
    assert!(launch_shake_due(eye, eye + DVec3::new(5.99, 0.0, 0.0)));
    assert!(!launch_shake_due(eye, eye + DVec3::new(0.0, 6.01, 0.0)));
}

/// The optics' launched-torpedo item comes first in the data with a crop to the sheet's
/// foot (`h` 1): the row is the weapons screen's cell crop, not the whole sheet.
#[test]
fn the_icon_row_skips_crops_to_the_sheet_foot() {
    let ini = "[G1 I1]\r\nName=Torp6\r\nType=1031\r\nItemID=0x1\r\nParentID=0x0\r\n\
                   Pos=0,-93,130,18\r\nMaterials=2\r\n\
                   Mat 0=data/menu/gui/layout/tmstor00.tga\r\nCrop 0=0,0.816406,1,1\r\n\
                   Mat 1=data/menu/gui/layout/tmstor00.tga\r\n\r\n\
                   [G2 I1]\r\nName=Torpedo4_1\r\nType=1031\r\nItemID=0x2\r\nParentID=0x0\r\n\
                   Pos=283,9,128,17\r\nMaterials=2\r\n\
                   Mat 0=data/menu/gui/layout/tmstor00.tga\r\nCrop 0=0,0,-1,0.0742188\r\n\
                   Mat 1=data/menu/gui/layout/tmstor00.tga\r\nCrop 1=0,0.0742188,-1,0.0742188\r\n";
    let layout = opensh_formats::menu::MenuLayout::parse(ini.as_bytes());
    assert!((icon_row(&layout) - 0.074_218_8).abs() < 1e-6);
    // Only whole-sheet crops: the built-in row.
    let only = opensh_formats::menu::MenuLayout::parse(ini.split("[G2").next().unwrap().as_bytes());
    assert_eq!(icon_row(&only), ICON_ROW);
}

fn snapshot(t: u64, torpedoes: &[(u32, bool)]) -> Snapshot {
    let mut units = vec![UnitView {
        id: BOAT,
        kind: UnitKind::Submarine,
        ..UnitView::default()
    }];
    for &(id, alive) in torpedoes {
        while units.len() < id as usize {
            let n = units.len() as u32;
            units.push(UnitView {
                id: UnitId(n),
                ..UnitView::default()
            });
        }
        units.push(UnitView {
            id: UnitId(id),
            kind: UnitKind::Torpedo,
            alive,
            position: DVec3::new(0.0, -3.0, -100.0),
            launcher: Some(BOAT),
            ..UnitView::default()
        });
    }
    Snapshot {
        index: Default::default(),
        removed_oil: Vec::new(),
        tick: Tick(t),
        units,
        player: Some(PlayerView {
            id: BOAT,
            ..PlayerView::default()
        }),
        contacts: Vec::new(),
        depth_charges: Vec::new(),
        weather: None,
        sea_scale: Default::default(),
        hazards: Default::default(),
        land: Vec::new(),
        clock_shift_s: 0,
    }
}

fn event(t: u64, kind: SimEventKind) -> SimEvent {
    SimEvent {
        tick: Tick(t),
        kind,
    }
}

fn fired(t: u64, torpedo: u32) -> SimEvent {
    fired_at(t, torpedo, None)
}

/// A launch by the boat with her TDC locked on `aimed`.
fn fired_at(t: u64, torpedo: u32, aimed: Option<UnitId>) -> SimEvent {
    event(
        t,
        SimEventKind::TorpedoFired {
            shooter: BOAT,
            torpedo: UnitId(torpedo),
            tube: 0,
            aimed,
        },
    )
}

#[test]
fn opens_on_launch_and_closes_at_the_end_of_the_run() {
    let mut cam = EventCam::new(true);
    assert!(!cam.is_open());
    cam.on_events(&[fired(10, 1)], &snapshot(10, &[(1, true)]));
    assert!(cam.is_open());
    assert_eq!(cam.followed(), Some(UnitId(1)));
    assert_eq!(cam.icons(), 1);
    let end = event(500, SimEventKind::TorpedoRanOut { torpedo: UnitId(1) });
    cam.on_events(&[end], &snapshot(500, &[(1, false)]));
    assert!(!cam.is_open());
    assert_eq!(cam.icons(), 0);
}

#[test]
fn a_hit_shows_for_a_while_then_closes() {
    let mut cam = EventCam::new(true);
    cam.on_events(&[fired(10, 1)], &snapshot(10, &[(1, true)]));
    let hit = event(
        300,
        SimEventKind::TorpedoHit {
            torpedo: UnitId(1),
            target: UnitId(0),
            position: DVec3::new(0.0, -3.0, -400.0),
        },
    );
    let s = snapshot(300, &[(1, false)]);
    cam.on_events(&[hit], &s);
    assert!(cam.is_open() && cam.showing_hit());
    assert_eq!(cam.icons(), 0);
    let sea = |_: f64, _: f64| 0.0;
    let c = cam
        .camera(15.0, &[], DVec3::ZERO, &sea)
        .expect("hit camera");
    assert!(c.position.y > 0.0, "the hit is watched from above the sea");
    let ticks_per_s = (1.0 / Tick(1).seconds()).round() as u64;
    let later = 300 + (HIT_LINGER_S as u64 + 1) * ticks_per_s;
    cam.observe(&snapshot(later, &[(1, false)]));
    assert!(!cam.is_open());
}

#[test]
fn follows_the_newest_and_falls_back_to_the_others() {
    let mut cam = EventCam::new(true);
    cam.on_events(&[fired(10, 1)], &snapshot(10, &[(1, true)]));
    cam.on_events(&[fired(20, 2)], &snapshot(20, &[(1, true), (2, true)]));
    assert_eq!(cam.followed(), Some(UnitId(2)));
    assert_eq!(cam.icons(), 2);
    // The followed one goes (a dud): back to the other one still running.
    let dud = event(
        200,
        SimEventKind::TorpedoDud {
            torpedo: UnitId(2),
            target: UnitId(0),
        },
    );
    cam.on_events(&[dud], &snapshot(200, &[(1, true), (2, false)]));
    assert_eq!(cam.followed(), Some(UnitId(1)));
    // A torpedo vanishing without an event ends too.
    cam.observe(&snapshot(210, &[(1, false), (2, false)]));
    assert!(!cam.is_open());
}

#[test]
fn focus_fills_the_screen_until_toggled_or_closed() {
    let mut cam = EventCam::new(true);
    cam.toggle_focus();
    assert!(!cam.focused(), "nothing to focus while closed");
    cam.on_events(&[fired(10, 1)], &snapshot(10, &[(1, true)]));
    cam.toggle_focus();
    assert!(cam.focused());
    let w = WindowLayout::full_screen(1600, 900);
    assert_eq!((w.picture.w, w.picture.h, w.close), (1600.0, 900.0, None));
    cam.toggle_focus();
    assert!(!cam.focused());
    cam.toggle_focus();
    // The torpedo's run ends: the window closes and the focus with it.
    let end = event(500, SimEventKind::TorpedoRanOut { torpedo: UnitId(1) });
    cam.on_events(&[end], &snapshot(500, &[(1, false)]));
    assert!(!cam.focused());
    cam.on_events(&[fired(600, 2)], &snapshot(600, &[(2, true)]));
    assert!(!cam.focused(), "a new launch opens the small window");
}

#[test]
fn close_button_and_option() {
    let mut cam = EventCam::new(true);
    cam.on_events(&[fired(10, 1)], &snapshot(10, &[(1, true)]));
    cam.close();
    assert!(!cam.is_open());
    assert_eq!(cam.icons(), 1, "the icon stays while the torpedo runs");
    // The next launch opens it again.
    cam.on_events(&[fired(20, 2)], &snapshot(20, &[(1, true), (2, true)]));
    assert!(cam.is_open());
    // Option off: nothing opens, no icons.
    let mut off = EventCam::new(false);
    off.on_events(&[fired(10, 1)], &snapshot(10, &[(1, true)]));
    assert!(!off.is_open());
    assert_eq!(off.icons(), 0);
    assert!(off.icon_kinds().is_empty());
    assert!(off.camera(1.0, &[], DVec3::ZERO, &|_, _| 0.0).is_none());
    cam.set_enabled(false);
    assert!(!cam.is_open());
}

#[test]
fn activate_opens_on_the_newest_and_steps_to_older_ones() {
    let mut cam = EventCam::new(true);
    cam.activate();
    assert!(!cam.is_open(), "nothing running: nothing opens");
    let snap = snapshot(20, &[(1, true), (2, true)]);
    cam.on_events(&[fired(10, 1), fired(20, 2)], &snap);
    cam.close();
    cam.activate();
    assert_eq!(cam.followed(), Some(UnitId(2)));
    cam.activate();
    assert_eq!(cam.followed(), Some(UnitId(1)));
    cam.activate();
    assert_eq!(cam.followed(), Some(UnitId(2)), "wraps to the newest");
    cam.set_enabled(false);
    cam.activate();
    assert!(!cam.is_open());
}

#[test]
fn launches_by_others_are_ignored() {
    let mut cam = EventCam::new(true);
    let other = event(
        10,
        SimEventKind::TorpedoFired {
            shooter: UnitId(7),
            torpedo: UnitId(1),
            tube: 0,
            aimed: None,
        },
    );
    cam.on_events(&[other], &snapshot(10, &[(1, true)]));
    assert!(!cam.is_open());
    assert_eq!(cam.icons(), 0);
}

#[test]
fn the_camera_moves_around_the_torpedo_and_stays_under_water() {
    let sea = |_: f64, _: f64| 0.0;
    let p = DVec3::new(100.0, -3.0, -200.0);
    // Heading north (−Z).
    let (ahead, _) = run_shot(p, 0.0, 2.8, &sea);
    let (side, _) = run_shot(p, 0.0, 9.0, &sea);
    assert!(ahead.z < p.z && ahead.y > p.y, "ahead and above");
    assert!((side.x - p.x).abs() > 8.0, "from the side");
    for e in [ahead, side] {
        assert!(e.y <= -UNDER_SURFACE_M + 1e-9, "under water: {e}");
    }
    // A camera from the follow: relative to the render origin, looking at the torpedo.
    let mut cam = EventCam::new(true);
    cam.on_events(&[fired(0, 1)], &snapshot(0, &[(1, true)]));
    let pose = UnitPose {
        id: UnitId(1),
        position: p,
        heading: 0.0,
        pitch: 0.0,
        roll: 0.0,
    };
    let poses = [
        UnitPose {
            id: BOAT,
            position: DVec3::ZERO,
            heading: 0.0,
            pitch: 0.0,
            roll: 0.0,
        },
        pose,
    ];
    let origin = DVec3::new(90.0, 0.0, -190.0);
    let c = cam.camera(4.9, &poses, origin, &sea).unwrap();
    let to = (p - origin).as_vec3() - c.position;
    assert!(c.forward().dot(to.normalize()) > 0.99);
    // The launch shot: fixed ahead of and below the tube mouth (the torpedo seen first
    // 100 m ahead of the boat), looking back towards the boat.
    let c = cam.camera(1.0, &poses, origin, &sea).unwrap();
    let eye = c.position.as_dvec3() + origin;
    assert!(
        eye.z < -100.0 && eye.y < -3.0,
        "ahead of and below the mouth: {eye}"
    );
    assert!(c.forward().z > 0.5, "looking back at the boat");
}

fn wp(x: f64, y: f64, z: f64, speed: f64) -> script::Waypoint {
    script::Waypoint {
        pos: DVec3::new(x, y, z),
        tangent: DVec3::ZERO,
        speed,
    }
}

fn shot(event: i32, priority: i32, camera: script::Path) -> script::EventShot {
    script::EventShot {
        event,
        name: String::new(),
        priority,
        interrupt_same: false,
        life: 10.0,
        camera,
        target: script::Path::new(vec![wp(0.0, 0.0, 0.0, 1.0)], false),
        camera_follow: script::Follow::default(),
        target_follow: script::Follow::default(),
    }
}

#[test]
fn a_path_runs_at_the_waypoint_speeds_and_holds_at_the_end() {
    let p = script::Path::new(vec![wp(0.0, 0.0, 0.0, 2.0), wp(0.0, 0.0, 10.0, 0.0)], false);
    assert!((p.run_time() - 5.0).abs() < 1e-6);
    assert!((p.at(2.5).unwrap().z - 5.0).abs() < 0.5);
    assert_eq!(p.at(99.0).unwrap(), DVec3::new(0.0, 0.0, 10.0));
}

#[test]
fn the_data_shots_start_by_priority_and_place_the_camera_in_the_subjects_frame() {
    let script = EventScript {
        shots: vec![
            shot(
                script::event::TORPEDO_LAUNCH_RIGHT,
                125,
                script::Path::new(vec![wp(0.0, 1.0, 40.0, 0.0)], false),
            ),
            shot(
                script::event::TORPEDO_CRUISE,
                126,
                script::Path::new(vec![wp(0.0, 0.0, 7.0, 0.0)], false),
            ),
        ],
    };
    let mut cam = EventCam::new(true);
    cam.set_script(Some(script));
    cam.on_events(&[fired(10, 1)], &snapshot(10, &[(1, true)]));
    assert!(cam.is_open());
    assert_eq!(cam.event(), Some(script::event::TORPEDO_LAUNCH_RIGHT));
    let sea = |_: f64, _: f64| 0.0;
    let boat = UnitPose {
        id: BOAT,
        position: DVec3::new(100.0, 0.0, 0.0),
        heading: 0.0,
        pitch: 0.0,
        roll: 0.0,
    };
    let c = cam.camera(0.1, &[boat], DVec3::ZERO, &sea).expect("camera");
    // 40 m ahead of the boat (north is -Z) and 1 m up; the torpedo's course is the boat's.
    assert!((c.position.z + 40.0).abs() < 1e-3 && (c.position.x - 100.0).abs() < 1e-3);
    // The cruise shot (higher priority) takes over after the launch shot's time.
    let ticks_per_s = (1.0 / Tick(1).seconds()).round() as u64;
    cam.observe(&snapshot(10 + 3 * ticks_per_s, &[(1, true)]));
    assert_eq!(cam.event(), Some(script::event::TORPEDO_CRUISE));
    // The run ends without a hit: the window closes.
    let end = event(
        10 + 4 * ticks_per_s,
        SimEventKind::TorpedoRanOut { torpedo: UnitId(1) },
    );
    cam.on_events(&[end], &snapshot(10 + 4 * ticks_per_s, &[(1, false)]));
    assert!(!cam.is_open());
}

/// The sinking shot of another ship waits until her reference point is more than 7 m
/// under the sea, however long that takes.
#[test]
fn the_sinking_shot_waits_for_the_hull_to_go_under() {
    let script = EventScript {
        shots: vec![shot(
            script::event::SHIP_SINK,
            100,
            script::Path::new(vec![wp(0.0, 5.0, 30.0, 0.0)], false),
        )],
    };
    let mut cam = EventCam::new(true);
    cam.set_script(Some(script));
    let with_ship = |t: u64, y: f64| {
        let mut s = snapshot(t, &[]);
        s.units.push(UnitView {
            id: UnitId(5),
            kind: UnitKind::Ship,
            alive: false,
            length: 100.0,
            position: DVec3::new(0.0, y, -300.0),
            ..UnitView::default()
        });
        s
    };
    let lost = event(10, SimEventKind::Sunk { unit: UnitId(5) });
    cam.on_events(&[lost], &with_ship(10, 0.0));
    cam.observe(&with_ship(20, -0.5));
    assert!(!cam.is_open(), "still afloat");
    cam.observe(&with_ship(30, -6.99));
    assert!(!cam.is_open(), "not yet 7 m under");
    cam.observe(&with_ship(9_000, -7.01));
    assert_eq!(cam.event(), Some(script::event::SHIP_SINK));
}

/// The real file in every set: 16 shots with their chains (needs the data).
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_script_has_sixteen_shots() {
    let Ok(root) = std::env::var("OPENSH_DATA") else {
        return;
    };
    // Relative roots resolve against `src/` (two levels above the crate).
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(root);
    let bytes = std::fs::read(root.join("data/Library/EventCamera.dat")).expect("file");
    let script = EventScript::parse(&bytes).expect("script");
    assert_eq!(script.shots.len(), 16);
    let cruise = script.shot(script::event::TORPEDO_CRUISE).expect("cruise");
    assert!(cruise.camera.looped() && cruise.camera.points().len() == 4);
    assert_eq!(cruise.priority, 126);
    let launch = script
        .shot(script::event::TORPEDO_LAUNCH_LEFT)
        .expect("launch");
    assert!((launch.camera.points()[0].pos.z - 48.2).abs() < 0.5);
}

#[test]
fn a_shot_without_a_life_has_no_time_limit() {
    assert_eq!(script::life_of(25.0), 25.0);
    assert_eq!(script::life_of(0.0), f64::INFINITY);
    assert_eq!(script::life_of(f64::NAN), f64::INFINITY);
}

/// North is -Z, east +X: a ship heading north has her starboard side to the east.
#[test]
fn the_target_pass_gate_and_side() {
    let ship = DVec3::new(0.0, 0.0, -1000.0);
    // 199.9 m off her starboard side (east): raised, on the right.
    assert_eq!(
        target_pass(
            ship + DVec3::new(199.9, -3.0, 0.0).normalize() * 199.9,
            ship,
            0.0
        ),
        Some(true)
    );
    assert_eq!(
        target_pass(ship + DVec3::new(-150.0, 0.0, -50.0), ship, 0.0),
        Some(false)
    );
    assert_eq!(
        target_pass(ship + DVec3::new(200.01, 0.0, 0.0), ship, 0.0),
        None
    );
    // Heading east: her starboard side is to the south (+Z).
    let east = std::f64::consts::FRAC_PI_2;
    assert_eq!(
        target_pass(ship + DVec3::new(0.0, 0.0, 100.0), ship, east),
        Some(true)
    );
}

#[test]
fn the_impact_view_by_the_aimed_ship() {
    use script::event::*;
    let ship = DVec3::new(50.0, 0.0, 50.0);
    // Heading north: ahead is -Z, starboard +X.
    let at = |x: f64, z: f64| impact_view(ship + DVec3::new(x, -4.0, z), ship, 0.0);
    assert_eq!(at(5.0, -30.0), Some(IMPACT_FRONT_RIGHT));
    assert_eq!(at(-5.0, -30.0), Some(IMPACT_FRONT_LEFT));
    assert_eq!(at(5.0, 30.0), Some(IMPACT_BACK_RIGHT));
    assert_eq!(at(-5.0, 30.0), Some(IMPACT_BACK_LEFT));
    assert!(impact_view(ship + DVec3::new(0.0, 0.0, 199.9), ship, 0.0).is_some());
    assert_eq!(
        impact_view(ship + DVec3::new(0.0, 0.0, 200.1), ship, 0.0),
        None
    );
}

#[test]
fn the_sink_gate_is_seven_metres() {
    assert!(!sink_shot_due(-6.99));
    assert!(!sink_shot_due(-7.0));
    assert!(sink_shot_due(-7.01));
    assert_eq!(SINK_SHOT_DEPTH_M, 7.0);
}

#[test]
fn a_charge_near_the_boat_raises_its_shot_once() {
    let boat = DVec3::new(0.0, -20.0, 0.0);
    let far = DVec3::new(55.1, -20.0, 0.0);
    let (raised, due) = near_charges(&[], &[far], boat);
    assert!(raised.is_empty() && due.is_none(), "outside 55 m");
    let near = DVec3::new(54.9, -20.0, 0.0);
    let (raised, due) = near_charges(&[], &[far, near], boat);
    assert_eq!((raised.clone(), due), (vec![near], Some(near)));
    // The same charge sinking further: not again.
    let sunk = near - DVec3::new(0.0, 4.0, 0.0);
    let (raised, due) = near_charges(&raised, &[sunk], boat);
    assert_eq!((raised.clone(), due), (vec![sunk], None));
    // Gone off: forgotten; a new charge at another spot raises again.
    let (raised, _) = near_charges(&raised, &[], boat);
    assert!(raised.is_empty());
    let other = DVec3::new(0.0, -10.0, 30.0);
    assert_eq!(near_charges(&raised, &[other], boat).1, Some(other));
}

#[test]
fn the_plane_firing_gate_is_reach_and_a_fifteen_degree_cone() {
    // A store from 100 m at 60 m/s comes down 60 x sqrt(200 / g) m ahead.
    let reach = store_reach(100.0, 60.0);
    assert!((reach - 60.0 * (200.0 / 9.81_f64).sqrt()).abs() < 1e-6);
    assert_eq!(store_reach(-5.0, 60.0), 0.0);
    let plane = DVec3::new(0.0, 100.0, 0.0);
    // Heading north (-Z): the target 200 m ahead, 14.9 and 15.1 degrees off the heading.
    let off = |deg: f64, d: f64| {
        let a = deg.to_radians();
        DVec3::new(a.sin() * d, 0.0, -a.cos() * d)
    };
    assert!(plane_firing(plane, 0.0, reach, off(14.9, 200.0)));
    assert!(plane_firing(plane, 0.0, reach, off(-14.9, 200.0)));
    assert!(!plane_firing(plane, 0.0, reach, off(15.1, 200.0)));
    assert!(!plane_firing(plane, 0.0, reach, off(0.0, reach + 0.1)));
    assert!(plane_firing(plane, 0.0, reach, off(0.0, reach - 0.1)));
}

#[test]
fn the_event_range_is_the_gameplay_range_less_two_kilometres() {
    assert_eq!(EVENT_RANGE_M, 4000.0);
    assert_eq!(event_range(8000.0), 6000.0);
    let boat = DVec3::ZERO;
    let at = |x: f64| DVec3::new(x, 0.0, 0.0);
    assert!(!out_of_range(boat, at(3999.0), at(3999.0), EVENT_RANGE_M));
    assert!(out_of_range(boat, at(4001.0), at(100.0), EVENT_RANGE_M));
    assert!(out_of_range(boat, at(100.0), at(4001.0), EVENT_RANGE_M));
}

const SHIP: UnitId = UnitId(5);

/// A snapshot with the boat at the origin heading north, the TDC locked on [`SHIP`] at
/// `ship`, and the torpedo 1 at `torpedo` (alive).
fn aimed_snapshot(t: u64, torpedo: Option<DVec3>, ship: DVec3) -> Snapshot {
    let mut s = snapshot(t, &[]);
    while s.units.len() < 5 {
        let n = s.units.len() as u32;
        s.units.push(UnitView {
            id: UnitId(n),
            ..UnitView::default()
        });
    }
    if let Some(p) = torpedo {
        s.units[1] = UnitView {
            id: UnitId(1),
            kind: UnitKind::Torpedo,
            alive: true,
            position: p,
            launcher: Some(BOAT),
            ..UnitView::default()
        };
    }
    s.units.push(UnitView {
        id: SHIP,
        kind: UnitKind::Ship,
        alive: true,
        length: 120.0,
        position: ship,
        ..UnitView::default()
    });
    let tdc = opensh_sim::tdc::TdcView {
        tdc: opensh_sim::tdc::Tdc {
            lock: Some(SHIP),
            ..Default::default()
        },
        aob: 0.0,
        solution: None,
        torpedo_speed: None,
        salvo_presets: Default::default(),
    };
    s.player.as_mut().unwrap().tdc = Some(tdc);
    s
}

fn all_shots() -> EventScript {
    use script::event::*;
    let still = |z: f64| script::Path::new(vec![wp(-10.0, 0.0, z, 0.0)], false);
    let mut shots: Vec<script::EventShot> = [
        (TORPEDO_LAUNCH_RIGHT, 125),
        (TORPEDO_CRUISE, 126),
        (TORPEDO_TARGET_LEFT, 130),
        (IMPACT_FRONT_LEFT, 131),
        (IMPACT_FRONT_RIGHT, 131),
        (IMPACT_BACK_LEFT, 131),
        (IMPACT_BACK_RIGHT, 131),
        (DEPTH_CHARGE, 150),
        (PLANE_DAMAGED, 128),
    ]
    .into_iter()
    .map(|(e, p)| shot(e, p, still(5.0)))
    .collect();
    for s in &mut shots {
        s.life = 60.0;
    }
    EventScript { shots }
}

fn ticks(s: f64) -> u64 {
    (s / Tick(1).seconds()).round() as u64
}

/// The target-pass shot: raised once when the torpedo first comes within 200 m of the
/// aimed ship, on the torpedo, mirrored on her right.
#[test]
fn the_target_pass_shot_follows_the_torpedo_near_its_aimed_ship() {
    let ship = DVec3::new(0.0, 0.0, -2000.0);
    for (x, right) in [(150.0, true), (-150.0, false)] {
        let mut cam = EventCam::new(true);
        cam.set_script(Some(all_shots()));
        let launch = aimed_snapshot(0, Some(DVec3::new(0.0, -3.0, -5.0)), ship);
        cam.on_events(&[fired_at(0, 1, Some(SHIP))], &launch);
        cam.observe(&aimed_snapshot(
            ticks(60.0),
            Some(ship + DVec3::new(x, -3.0, 200.5)),
            ship,
        ));
        assert_eq!(
            cam.event(),
            Some(script::event::TORPEDO_CRUISE),
            "outside 200 m"
        );
        cam.observe(&aimed_snapshot(
            ticks(61.0),
            Some(ship + DVec3::new(x, -3.0, 130.0)),
            ship,
        ));
        assert_eq!(cam.event(), Some(script::event::TORPEDO_TARGET_LEFT));
        assert_eq!(cam.mirrored(), right);
        // The mirrored camera sits on the other side of the torpedo.
        let torpedo = ship + DVec3::new(x, -3.0, 130.0);
        let pose = UnitPose {
            id: UnitId(1),
            position: torpedo,
            heading: 0.0,
            pitch: 0.0,
            roll: 0.0,
        };
        let c = cam.camera(61.0, &[pose], DVec3::ZERO, &|_, _| 0.0).unwrap();
        let side = f64::from(c.position.x) - torpedo.x;
        assert_eq!(side > 0.0, right, "camera side {side}");
    }
}

/// The impact view is chosen against the aimed ship only when the torpedo ends within
/// 200 m of her; a hit farther away shows none.
#[test]
fn the_impact_view_needs_the_end_near_the_aimed_ship() {
    let ship = DVec3::new(0.0, 0.0, -2000.0);
    let hit = |at: DVec3, target: UnitId| {
        event(
            ticks(90.0),
            SimEventKind::TorpedoHit {
                torpedo: UnitId(1),
                target,
                position: at,
            },
        )
    };
    let mut cam = EventCam::new(true);
    cam.set_script(Some(all_shots()));
    cam.on_events(
        &[fired_at(0, 1, Some(SHIP))],
        &aimed_snapshot(0, Some(DVec3::new(0.0, -3.0, -5.0)), ship),
    );
    // On her starboard bow.
    let end = ship + DVec3::new(6.0, -4.0, -30.0);
    cam.on_events(&[hit(end, SHIP)], &aimed_snapshot(ticks(90.0), None, ship));
    assert_eq!(cam.event(), Some(script::event::IMPACT_FRONT_RIGHT));
    // Another torpedo hits a ship 300 m from the aimed one: no impact view.
    let mut cam = EventCam::new(true);
    cam.set_script(Some(all_shots()));
    cam.on_events(
        &[fired_at(0, 1, Some(SHIP))],
        &aimed_snapshot(0, Some(DVec3::new(0.0, -3.0, -5.0)), ship),
    );
    let elsewhere = ship + DVec3::new(300.0, -4.0, 0.0);
    cam.on_events(
        &[hit(elsewhere, UnitId(4))],
        &aimed_snapshot(ticks(90.0), None, ship),
    );
    assert!(!cam.event().is_some_and(script::event::is_impact));
}

/// A running shot ends at once when the boat is farther than the event range from its
/// subject.
#[test]
fn the_cruise_shot_ends_beyond_the_event_range() {
    let ship = DVec3::new(0.0, 0.0, -9000.0);
    let mut cam = EventCam::new(true);
    cam.set_script(Some(all_shots()));
    cam.on_events(
        &[fired_at(0, 1, Some(SHIP))],
        &aimed_snapshot(0, Some(DVec3::new(0.0, -3.0, -5.0)), ship),
    );
    cam.observe(&aimed_snapshot(
        ticks(10.0),
        Some(DVec3::new(0.0, -3.0, -3990.0)),
        ship,
    ));
    assert_eq!(cam.event(), Some(script::event::TORPEDO_CRUISE));
    cam.observe(&aimed_snapshot(
        ticks(11.0),
        Some(DVec3::new(0.0, -3.0, -4010.0)),
        ship,
    ));
    assert!(!cam.is_open());
}

/// A charge coming within 55 m of the boat raises the depth charge shot once, fixed where
/// the charge is.
#[test]
fn a_charge_near_the_boat_starts_the_depth_charge_shot() {
    let mut cam = EventCam::new(true);
    cam.set_script(Some(all_shots()));
    let with_charge = |t: u64, p: DVec3| {
        let mut s = snapshot(t, &[]);
        s.depth_charges.push(opensh_sim::asw::DepthChargeView {
            position: p,
            fall_speed: 2.5,
            contact: false,
            name: String::new(),
        });
        s
    };
    cam.observe(&with_charge(10, DVec3::new(0.0, -2.0, 55.2)));
    assert!(!cam.is_open());
    cam.observe(&with_charge(20, DVec3::new(0.0, -2.0, 54.0)));
    assert_eq!(cam.event(), Some(script::event::DEPTH_CHARGE));
    // A detonation far away raises nothing of its own.
    let mut quiet = EventCam::new(true);
    quiet.set_script(Some(all_shots()));
    let blast = event(
        30,
        SimEventKind::DepthChargeDetonated {
            position: DVec3::new(0.0, -30.0, 900.0),
            strength: 1.0,
            range: 30.0,
        },
    );
    quiet.on_events(&[blast], &snapshot(30, &[]));
    assert!(!quiet.is_open());
}

/// The plane's explosion: shot down above the water; the shot ends 4 s after the plane
/// reaches the sea. One already in the sea raises nothing.
#[test]
fn the_plane_explosion_shot_ends_four_seconds_after_the_sea() {
    let plane = UnitId(3);
    let with_plane = |t: u64, y: f64| {
        let mut s = snapshot(t, &[]);
        while s.units.len() < 3 {
            let n = s.units.len() as u32;
            s.units.push(UnitView {
                id: UnitId(n),
                ..UnitView::default()
            });
        }
        s.units.push(UnitView {
            id: plane,
            kind: UnitKind::Aircraft,
            alive: false,
            position: DVec3::new(500.0, y, 0.0),
            ..UnitView::default()
        });
        s
    };
    let down = |t: u64| {
        event(
            t,
            SimEventKind::AircraftDestroyed {
                unit: plane,
                by: None,
            },
        )
    };
    let mut cam = EventCam::new(true);
    cam.set_script(Some(all_shots()));
    cam.on_events(&[down(ticks(1.0))], &with_plane(ticks(1.0), 0.0));
    assert!(!cam.is_open(), "already in the sea");
    cam.on_events(&[down(ticks(2.0))], &with_plane(ticks(2.0), 150.0));
    assert_eq!(cam.event(), Some(script::event::PLANE_DAMAGED));
    let crash = event(
        ticks(10.0),
        SimEventKind::AircraftCrashed {
            unit: plane,
            position: DVec3::new(500.0, 0.0, 0.0),
        },
    );
    cam.on_events(&[crash], &with_plane(ticks(10.0), 0.0));
    cam.observe(&with_plane(ticks(13.9), 0.0));
    assert!(cam.is_open());
    cam.observe(&with_plane(ticks(14.0), 0.0));
    assert!(!cam.is_open());
}

/// The launch shake starts when the torpedo passes within 6 m of the launch shot's camera.
#[test]
fn a_torpedo_passing_the_launch_camera_shakes_it() {
    let mut cam = EventCam::new(true);
    cam.set_script(Some(all_shots()));
    let boat_ahead = |t: u64, z: f64| {
        let mut s = snapshot(t, &[(1, true)]);
        s.units[1].position = DVec3::new(0.0, -3.0, z);
        s
    };
    cam.on_events(&[fired(0, 1)], &boat_ahead(0, -5.0));
    assert_eq!(cam.event(), Some(script::event::TORPEDO_LAUNCH_RIGHT));
    // The camera: 10 m to port and 5 m ahead of the boat ([`all_shots`]).
    cam.observe(&boat_ahead(5, -5.0));
    assert_eq!(cam.launch_shake_start(), None, "11 m off");
    let mut s = boat_ahead(15, -5.0);
    s.units[1].position = DVec3::new(-5.0, 0.0, -5.0);
    cam.observe(&s);
    assert_eq!(cam.launch_shake_start(), Some(Tick(15).seconds()));
}

/// A shot out of the event range does not start, so it never cuts the running shot: a
/// torpedo passing its aimed ship 5 km from the boat leaves a near plane's shot on screen.
#[test]
fn a_shot_out_of_the_event_range_does_not_cut_the_running_one() {
    let ship = DVec3::new(0.0, 0.0, -5000.0);
    let plane = UnitId(3);
    let with_plane = |t: u64, torpedo: DVec3| {
        let mut s = aimed_snapshot(t, Some(torpedo), ship);
        s.units[3] = UnitView {
            id: plane,
            kind: UnitKind::Aircraft,
            alive: false,
            position: DVec3::new(500.0, 150.0, 0.0),
            ..UnitView::default()
        };
        s
    };
    let mut cam = EventCam::new(true);
    cam.set_script(Some(all_shots()));
    cam.on_events(
        &[fired_at(0, 1, Some(SHIP))],
        &with_plane(0, DVec3::new(0.0, -3.0, -5.0)),
    );
    let down = event(
        ticks(2.0),
        SimEventKind::AircraftDestroyed {
            unit: plane,
            by: None,
        },
    );
    cam.on_events(
        &[down],
        &with_plane(ticks(2.0), DVec3::new(0.0, -3.0, -30.0)),
    );
    assert_eq!(cam.event(), Some(script::event::PLANE_DAMAGED));
    // The torpedo within 200 m of her, 4.85 km from the boat: its target pass (of a higher
    // priority) does not start.
    cam.observe(&with_plane(
        ticks(30.0),
        ship + DVec3::new(100.0, -3.0, 150.0),
    ));
    assert_eq!(cam.event(), Some(script::event::PLANE_DAMAGED));
}
