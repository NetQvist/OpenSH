//! Campaign patrol on the stock data (`#[ignore]`, `OPENSH_DATA`; relative roots are
//! resolved against `src/`).

use opensh::campaign::{PatrolStart, STREAM_INTERVAL, patrol_scenario};
use opensh::session::{Session, open_vfs};
use opensh_sim::Snapshot;
use opensh_testkit::stock_root;

/// Ten minutes of patrol off Brest at full speed: traffic is placed at the start and
/// streamed every game minute; the same seed gives the same run.
fn patrol(root: &std::path::Path, seed: u64) -> (String, opensh::campaign::StreamStats, usize) {
    let vfs = open_vfs(&[root.to_path_buf()]).unwrap();
    let start = PatrolStart::parse("1941-06-01T12:00", "47.5N,5W", "SSTypeVIIC", 200.0).unwrap();
    let t = std::time::Instant::now();
    let (scenario, streamer) = patrol_scenario(&vfs, &start, seed, Default::default()).unwrap();
    println!("patrol built in {:.2?}", t.elapsed());
    let mut session = Session::new(scenario).unwrap();
    session.patrol = Some(streamer);
    let script = opensh::script::parse("t=0:telegraph full").unwrap();
    let t = std::time::Instant::now();
    session.run(&script, 600 * 20, |_| 0.0);
    println!("600 s simulated in {:.2?}", t.elapsed());
    let snap = Snapshot::capture(&session.state);
    let present = snap.units.len();
    let patrol = session.patrol.as_ref().unwrap();
    for (name, ids) in patrol.active_groups() {
        println!("  active: {name} {ids:?}");
    }
    (session.dump(), patrol.stats(), present)
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_campaign_patrol_streams_traffic() {
    let Some(root) = stock_root() else {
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
/// the running scenario once it is beyond 1.2× the radius. The start point is placed about
/// 15 km astern of a scripted 25 kn patrol boat that has been on its looping route since
/// over a year before the start (*our fit*: 15.0 km at the start, 26.6 km at +15 min,
/// 26.9 km at +30 min; a start right on the boat fails, as it turns about 12 km on and
/// stays inside 24 km). Its position depends on how long routes are dead-reckoned, so a
/// change to route speeds moves it and the point is refitted.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_campaign_groups_leave() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(&[root]).unwrap();
    let start = PatrolStart::parse("1941-06-01T12:00", "49.04N,5.46W", "SSTypeVIIC", 20.0).unwrap();
    let (scenario, streamer) = patrol_scenario(&vfs, &start, 1, Default::default()).unwrap();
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
    // Units removed for good leave the snapshot.
    let present = snap.units.len();
    assert_eq!(present, 1 + stats.units_spawned - stats.units_removed);
    assert!(present < session.state.units.len());
}

/// Hours of patrol among the traffic read no data on the ticking thread: the classes the
/// campaign streams in, the aircraft, the other boats, the coast batteries' land sites were
/// read before the ticks or on a worker (`documentation/game/threads.md`, "Data on the
/// simulation thread"). Every configured set: off the Western Approaches (convoys, escorts,
/// aircraft) and along the Brittany coast (batteries and flak). Stock has no land group on
/// the Brittany coast, so its coast run is the Strait of Dover, off the Allied batteries of
/// the Kent coast (the packs' Dover run adds their sites there too).
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_campaign_slow_ticks_read_no_files() {
    // Position, seed, hours, busy (traffic) or coast (land sites).
    let runs = [
        ("49.0N,8.0W", 3, 6, true),
        ("48.3N,4.8W", 5, 6, false),
        ("51.0N,1.8E", 7, 2, false),
    ];
    let results = opensh_testkit::par_sets(|label, vfs| {
        // Each run on a thread of its own (the watch counts per thread), all three at once.
        std::thread::scope(|s| {
            let handles: Vec<_> = runs
                .into_iter()
                .map(|(pos, seed, hours, busy)| {
                    let run = s.spawn(move || {
                        let start =
                            PatrolStart::parse("1941-06-01T12:00", pos, "SSTypeVIIC", 200.0)
                                .unwrap();
                        let (scenario, streamer) =
                            patrol_scenario(vfs, &start, seed, Default::default()).unwrap();
                        let mut session = Session::new(scenario).unwrap();
                        session.patrol = Some(streamer);
                        let script = opensh::script::parse("t=0:telegraph full").unwrap();
                        let t = std::time::Instant::now();
                        session.run(&script, hours * 3600 * 20, |_| 0.0);
                        let patrol = session.patrol.as_ref().unwrap();
                        let stats = patrol.stats();
                        let (reads, files) = opensh_vfs::stats::thread_watched_reads();
                        let (classes, bytes) = patrol.read_ahead_held();
                        let sites = session.state.land.sites.len();
                        println!(
                            "{label} {pos}: {hours} h in {:.2?}: {stats:?}; {sites} land sites; {reads} \
                             reads on the ticking thread; {classes} classes read ahead ({:.1} MB)",
                            t.elapsed(),
                            bytes as f64 / 1e6
                        );
                        for f in &files {
                            println!("  {label} read: {f}");
                        }
                        (stats, reads, files, sites)
                    });
                    (pos, busy, run)
                })
                .collect();
            handles
                .into_iter()
                .map(|(pos, busy, h)| (label, pos, busy, h.join().unwrap()))
                .collect::<Vec<_>>()
        })
    });
    let mut coast_sites = 0;
    for set in results {
        for (label, pos, busy, (stats, reads, files, sites)) in set {
            if busy {
                assert!(stats.groups_entered >= 3, "{pos}: {stats:?}");
            } else {
                coast_sites += sites;
            }
            if label == "stock" && pos.ends_with('E') {
                assert!(sites > 0, "stock {pos}: no land sites met off Dover");
            }
            assert_eq!(
                reads, 0,
                "{pos}: files read on the ticking thread: {files:?}"
            );
        }
    }
    assert!(coast_sites > 0, "no land sites met along the coast");
}
