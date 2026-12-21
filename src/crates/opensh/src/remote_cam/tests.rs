use super::*;
use opensh_sim::Tick;
use opensh_sim::snapshot::{PlayerView, UnitView};

const BOAT: UnitId = UnitId(0);
const TORP: UnitId = UnitId(1);

fn snapshot(t: u64, torpedo_alive: bool) -> Snapshot {
    let units = vec![
        UnitView {
            id: BOAT,
            kind: UnitKind::Submarine,
            ..UnitView::default()
        },
        UnitView {
            id: TORP,
            kind: UnitKind::Torpedo,
            alive: torpedo_alive,
            position: DVec3::new(0.0, -3.0, -100.0),
            ..UnitView::default()
        },
    ];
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

fn fired(t: u64) -> SimEvent {
    SimEvent {
        tick: Tick(t),
        kind: SimEventKind::TorpedoFired {
            shooter: BOAT,
            torpedo: TORP,
            tube: 0,
            aimed: None,
        },
    }
}

fn flat(_: f64, _: f64) -> f64 {
    0.0
}

fn poses(snap: &Snapshot) -> Vec<UnitPose> {
    snap.units.iter().map(UnitPose::of).collect()
}

fn shell(mount: u8, fired: f64, impact: f64) -> ShellView {
    ShellView {
        shooter: Shooter::Unit(BOAT),
        mount,
        origin: DVec3::new(0.0, 3.0, 0.0),
        end: DVec3::new(0.0, 0.0, -2000.0),
        fired,
        impact,
        calibre: 0.088,
        tracer: false,
    }
}

#[test]
fn rides_behind_a_running_torpedo_under_the_surface() {
    let snap = snapshot(10, true);
    let mut cam = RemoteCam::default();
    cam.on_events(&[fired(10)], &snap);
    let combat = CombatView::default();
    assert!(cam.start(&combat, Some(BOAT), 1.0, ViewMode::Periscope));
    assert_eq!(cam.back(), Some(ViewMode::Periscope));
    let (eye, target) = cam
        .shot(1.0, &poses(&snap), &combat, Some(BOAT), &flat)
        .unwrap();
    // Heading 0 (north, −Z): the eye south of the torpedo, below the surface, looking
    // north past it.
    assert!(eye.z > -100.0 && target.z < -100.0, "{eye} {target}");
    assert!(eye.y <= -UNDER_SURFACE_M + 1e-9);
}

#[test]
fn nothing_in_flight_does_not_start() {
    let mut cam = RemoteCam::default();
    let combat = CombatView::default();
    assert!(!cam.start(&combat, Some(BOAT), 0.0, ViewMode::External));
    assert_eq!(cam.followed(), None);
    assert_eq!(cam.back(), None);
}

#[test]
fn a_hit_is_shown_then_the_camera_gives_up() {
    let snap = snapshot(10, true);
    let mut cam = RemoteCam::default();
    cam.on_events(&[fired(10)], &snap);
    let combat = CombatView::default();
    cam.start(&combat, Some(BOAT), 1.0, ViewMode::External);
    cam.shot(1.0, &poses(&snap), &combat, Some(BOAT), &flat);
    let hit_tick = 20 * u64::from(opensh_sim::TICKS_PER_SECOND);
    let hit = SimEvent {
        tick: Tick(hit_tick),
        kind: SimEventKind::TorpedoHit {
            torpedo: TORP,
            target: UnitId(5),
            position: DVec3::new(0.0, -3.0, -400.0),
        },
    };
    let gone = snapshot(hit_tick, false);
    cam.on_events(&[hit], &gone);
    let t = Tick(hit_tick).seconds();
    let (eye, target) = cam
        .shot(t + 1.0, &poses(&gone), &combat, Some(BOAT), &flat)
        .expect("the hit is shown");
    assert!(eye.y > 0.0 && (target.z + 400.0).abs() < 1e-6);
    assert!(
        cam.shot(
            t + TORPEDO_LINGER_S + 0.1,
            &poses(&gone),
            &combat,
            Some(BOAT),
            &flat
        )
        .is_none()
    );
}

#[test]
fn follows_a_round_to_its_fall_and_steps_between_rounds() {
    let combat = CombatView {
        shells: vec![shell(0, 1.0, 5.0), shell(0, 3.0, 9.0)],
        ..CombatView::default()
    };
    let mut cam = RemoteCam::default();
    assert!(cam.start(&combat, Some(BOAT), 3.5, ViewMode::DeckGun));
    assert_eq!(
        cam.followed(),
        Some(Remote::Shell {
            mount: 0,
            fired: 3.0
        })
    );
    cam.cycle(&combat, Some(BOAT), 3.5, true);
    assert_eq!(
        cam.followed(),
        Some(Remote::Shell {
            mount: 0,
            fired: 1.0
        })
    );
    // In flight: behind and above the round, looking along its track (north).
    let (eye, target) = cam.shot(4.0, &[], &combat, Some(BOAT), &flat).unwrap();
    assert!(target.z < eye.z);
    // After its impact: the fall, then the newest round still in flight.
    let (eye, target) = cam.shot(5.5, &[], &combat, Some(BOAT), &flat).unwrap();
    assert!((target.z + 2000.0).abs() < 1e-6 && eye.z > -2000.0);
    cam.shot(5.0 + SHELL_LINGER_S + 0.1, &[], &combat, Some(BOAT), &flat)
        .unwrap();
    assert_eq!(
        cam.followed(),
        Some(Remote::Shell {
            mount: 0,
            fired: 3.0
        })
    );
}

#[test]
fn a_round_follows_the_drawn_path() {
    let s = shell(0, 0.0, 4.0);
    let (start, _) = round_at(&s, 0.0);
    let (end, _) = round_at(&s, 4.0);
    assert!((start - s.origin).length() < 1e-9 && (end - s.end).length() < 1e-9);
    let (mid, v) = round_at(&s, 2.0);
    // Mid-flight gravity has cancelled the climb: only the slope between the ends is left.
    assert!(mid.y > 1.5 && (v.y - (s.end.y - s.origin.y) / 4.0).abs() < 1e-9);
}
