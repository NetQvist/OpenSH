//! The remote camera on real data (`documentation/game/event-camera.md`, "Remote camera"):
//! a torpedo fired at the stock slice's merchant is ridden to its hit, the hit is shown,
//! then the camera gives up; the camera never changes the run.

use glam::DVec3;
use opensh::combat::CombatView;
use opensh::remote_cam::{Remote, RemoteCam, TORPEDO_LINGER_S, UNDER_SURFACE_M};
use opensh::script;
use opensh::session::{Session, load_scenario, open_vfs};
use opensh_gamesound::events::EventLog;
use opensh_sim::pose::UnitPose;
use opensh_sim::snapshot::Snapshot;
use opensh_sim::{SimEvent, SimEventKind};
use opensh_testkit::stock_root;

/// What one tick's shot showed.
struct Seen {
    time: f64,
    followed: Option<Remote>,
    shot: Option<(DVec3, DVec3)>,
    torpedo: Option<(DVec3, f64)>,
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_remote_cam_rides_a_torpedo_to_its_hit() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(&[root]).unwrap();
    let orders =
        script::parse("t=0:telegraph stop; t=58:tdc lock; t=58:tdc send; t=59:tdc fire").unwrap();
    let run = |ride: bool| {
        let mut session = Session::new(load_scenario(&vfs, None, "slice", 1).unwrap()).unwrap();
        let mut cam = RemoteCam::default();
        let mut seen: Vec<Seen> = Vec::new();
        let mut hit: Option<DVec3> = None;
        let none = CombatView::default();
        let mut observe = |snap: &Snapshot, events: &[SimEvent], _: &mut EventLog| {
            for e in events {
                if let SimEventKind::TorpedoHit { position, .. } = e.kind {
                    hit.get_or_insert(position);
                }
            }
            if !ride {
                return;
            }
            cam.on_events(events, snap);
            let player = snap.player.as_ref().map(|p| p.id);
            let now = snap.tick.seconds();
            let poses: Vec<UnitPose> = snap.units.iter().map(UnitPose::of).collect();
            let shot = cam.shot(now, &poses, &none, player, &|_, _| 0.0);
            let followed = cam.followed();
            let torpedo = match followed {
                Some(Remote::Torpedo(id)) => {
                    snap.units.get(id.index()).map(|u| (u.position, u.heading))
                }
                _ => None,
            };
            seen.push(Seen {
                time: now,
                followed,
                shot,
                torpedo,
            });
        };
        session.run_observed(
            &orders,
            420 * 20,
            |_| 45f64.to_radians(),
            Some(&mut observe),
        );
        (session.dump(), hit, seen)
    };
    let (plain, plain_hit, _) = run(false);
    let (dump, hit, seen) = run(true);
    let hit = hit.unwrap_or_else(|| panic!("no hit:\n{dump}"));
    assert_eq!(plain_hit, Some(hit), "the camera changed the run");
    assert_eq!(plain, dump, "the camera changed the run");

    // Ridden from behind while it ran, under the surface.
    let running: Vec<&Seen> = seen
        .iter()
        .filter(|s| s.torpedo.is_some() && s.shot.is_some())
        .collect();
    assert!(running.len() > 20 * 5, "rode {} ticks", running.len());
    for s in &running {
        let ((p, heading), (eye, target)) = (s.torpedo.unwrap(), s.shot.unwrap());
        let ahead = DVec3::new(heading.sin(), 0.0, -heading.cos());
        assert!((p - eye).dot(ahead) > 5.0, "eye not behind at {}", s.time);
        assert!(
            (target - p).dot(ahead) > 5.0,
            "not looking ahead at {}",
            s.time
        );
        if p.y < 0.0 {
            assert!(
                eye.y <= -UNDER_SURFACE_M + 1e-6,
                "eye above water at {}",
                s.time
            );
        }
    }
    // Then the hit, looked at from above the sea, for its linger; then nothing.
    let end = seen
        .iter()
        .position(|s| s.followed.is_none() && s.shot.is_some())
        .expect("the hit shown");
    let (eye, target) = seen[end].shot.unwrap();
    assert!(eye.y > 0.0);
    let d = target - hit;
    assert!(d.x.hypot(d.z) < 1e-6, "looks at the impact");
    let shown_until = seen[end..]
        .iter()
        .take_while(|s| s.shot.is_some())
        .last()
        .unwrap()
        .time;
    let linger = shown_until - seen[end].time;
    assert!(
        (TORPEDO_LINGER_S - 0.2..=TORPEDO_LINGER_S + 0.1).contains(&linger),
        "hit shown {linger} s"
    );
    assert!(seen.last().unwrap().shot.is_none(), "gave up after the hit");
}
