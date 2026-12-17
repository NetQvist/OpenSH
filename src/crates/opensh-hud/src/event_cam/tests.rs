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
    let (yaw, pitch) = s.swing(0.013);
    assert!(yaw.abs() <= 0.02 && pitch.abs() <= 0.02 && yaw != 0.0);
    assert_eq!(s.swing(2.5), (0.0, 0.0));
    assert!((s.blur_px(0.0, 400) - 4.0).abs() < 1e-4);
    assert!((s.blur_px(0.5, 400) - 2.0).abs() < 1e-4);
    assert_eq!(s.blur_px(1.0, 400), 0.0);
    assert!(ImpactShake::parse(b"[Other]\r\nA=1\r\n").is_none());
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
    event(
        t,
        SimEventKind::TorpedoFired {
            shooter: BOAT,
            torpedo: UnitId(torpedo),
            tube: 0,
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

/// The sinking shot of another ship waits until her hull is under the sea.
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
    cam.observe(&with_ship(30, -2.5));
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
