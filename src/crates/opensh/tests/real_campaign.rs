//! Campaign patrol on the stock data (`#[ignore]`, `OPENSH_DATA`; relative roots are
//! resolved against `src/`).

use std::path::PathBuf;

use opensh::campaign::{PatrolStart, STREAM_INTERVAL, patrol_scenario};
use opensh::session::{Session, open_vfs};
use opensh_sim::Snapshot;

fn data_root() -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os("OPENSH_DATA")?);
    Some(if root.is_relative() {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root)
    } else {
        root
    })
}

/// Ten minutes of patrol off Brest at full speed: traffic is placed at the start and
/// streamed every game minute; the same seed gives the same run.
fn patrol(root: &std::path::Path, seed: u64) -> (String, opensh::campaign::StreamStats, usize) {
    let vfs = open_vfs(&[root.to_path_buf()]).unwrap();
    let start = PatrolStart::parse("1941-06-01T12:00", "47.5N,5W", "SSTypeVIIC", 200.0).unwrap();
    let t = std::time::Instant::now();
    let (scenario, streamer) = patrol_scenario(&vfs, &start, seed).unwrap();
    println!("patrol built in {:.2?}", t.elapsed());
    let mut session = Session::new(scenario).unwrap();
    session.patrol = Some(streamer);
    let script = opensh::script::parse("t=0:telegraph full").unwrap();
    let t = std::time::Instant::now();
    session.run(&script, 600 * 20, |_| 0.0);
    println!("600 s simulated in {:.2?}", t.elapsed());
    let snap = Snapshot::capture(&session.state);
    let present = snap.units.iter().filter(|u| !u.removed).count();
    let patrol = session.patrol.as_ref().unwrap();
    for (name, ids) in patrol.active_groups() {
        println!("  active: {name} {ids:?}");
    }
    (session.dump(), patrol.stats(), present)
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_campaign_patrol_streams_traffic() {
    let Some(root) = data_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let (dump, stats, present) = patrol(&root, 1);
    println!("{stats:?}, {present} units present");
    // One update at the start and one per game minute (the last at 600 s).
    assert_eq!(stats.updates, 1 + (600.0 / STREAM_INTERVAL) as usize);
    assert!(stats.groups_entered >= 1, "{stats:?}");
    assert_eq!(
        present,
        1 + stats.units_spawned - stats.units_removed,
        "{stats:?}"
    );
    assert!(dump.contains("\"Player\" (SSTypeVIIC)"));
    let (again, _, _) = patrol(&root, 1);
    assert_eq!(dump, again, "same seed, different patrol");
}

/// A small radius next to a fast patrol boat: it enters at the start and is taken out of
/// the running scenario once it is beyond 1.2× the radius.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_campaign_groups_leave() {
    let Some(root) = data_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(&[root]).unwrap();
    let start = PatrolStart::parse("1941-06-01T12:00", "49.0N,5.1W", "SSTypeVIIC", 20.0).unwrap();
    let (scenario, streamer) = patrol_scenario(&vfs, &start, 1).unwrap();
    let mut session = Session::new(scenario).unwrap();
    session.patrol = Some(streamer);
    session.run(&[], 1800 * 20, |_| 0.0);
    let stats = session.patrol.as_ref().unwrap().stats();
    println!("{stats:?}");
    assert!(
        stats.groups_entered >= 1 && stats.groups_left >= 1,
        "{stats:?}"
    );
    let snap = Snapshot::capture(&session.state);
    let present = snap.units.iter().filter(|u| !u.removed).count();
    assert_eq!(present, 1 + stats.units_spawned - stats.units_removed);
    assert!(snap.units.iter().any(|u| u.removed));
}
