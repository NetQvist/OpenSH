//! Memory budget of a campaign patrol (`#[ignore]`, `OPENSH_DATA`, `OPENSH_DATA_OAE`,
//! `OPENSH_DATA_GWX`; relative roots are resolved against `src/`; see
//! `documentation/game/memory.md`).
//!
//! The headless patrol of the observer's measurement (54.2N 7.5E, the default date and boat,
//! 200 km of traffic) with the sea floor, plus the CPU side of the window's unit models:
//! the models of the units within the streaming range, built through one asset cache as the
//! window's world does (its caches are capped by bytes). The heap is counted by the tracking
//! allocator; the boat runs at flank speed so the streaming moves. Asserted: the heap after
//! loading stays under [`LOAD_BUDGET`], and after [`RUN_SECONDS`] it has grown by less
//! than [`GROWTH_MARGIN`]; the process's private bytes stay under [`PRIVATE_BUDGET`].
//!
//! The open-sea soak (`real_memory_slow_open_sea_soak_heap_slope`, run only with
//! `OPENSH_MEMORY_SOAK=<set>:<year>[:<days>]`): the same headless patrol without the
//! career and its captain, for weeks of simulated time in the open Atlantic, the boat on a
//! slow box course; the heap's slope from day [`SLOPE_FROM_DAY`] on stays under
//! [`HEAP_SLOPE_BOUND_MB`] per simulated day. The career soak (`stress_soak.rs`) checks the
//! same bound on a whole patrol.
#![allow(clippy::float_cmp, clippy::unwrap_used)]

use std::path::PathBuf;

use opensh::campaign::{PatrolStart, patrol_scenario};
use opensh::session::{Session, open_vfs};
use opensh::world::MODEL_LOAD_RANGE;
use opensh_assets::{AssetCache, UnitOptions, load_unit};
use opensh_memtrack::{Tracking, mb, report};
use opensh_sim::{Snapshot, UnitKind};

#[global_allocator]
static ALLOC: Tracking = Tracking;

/// Heap after loading the patrol (bytes). Measured: 79 / 96 / 89 MB (stock, OAE, GWX).
const LOAD_BUDGET: usize = 150 << 20;
/// Heap growth allowed over the run (bytes): the event log and the traffic that streams in.
/// Measured: +7 / +8 / +1 MB.
const GROWTH_MARGIN: usize = 24 << 20;
/// Private bytes of this test process at the end (bytes). Measured: 104 / 155 / 161 MB.
const PRIVATE_BUDGET: usize = 300 << 20;
/// Simulated seconds at flank speed.
const RUN_SECONDS: u64 = 600;
/// The open-sea soak's place: the open Atlantic west of the Channel's approaches, some
/// 350 km from the nearest land (*ours*).
const OPEN_SEA: &str = "50N,15W";
/// The open-sea soak's simulated days unless the run names them (*ours*).
const SOAK_DAYS: u32 = 60;
/// Hours on each leg of the box course (*ours*).
const LEG_HOURS: u32 = 6;
/// The heap's slope is fitted from this simulated day on (*ours*; as the career soak).
const SLOPE_FROM_DAY: f64 = 10.0;
/// The least span past [`SLOPE_FROM_DAY`] for the check (days; *ours*).
const SLOPE_MIN_DAYS: f64 = 5.0;
/// The written bound on the heap's slope (MB per simulated day; *ours*, as the career soak).
const HEAP_SLOPE_BOUND_MB: f64 = 1.0;

fn data_roots() -> Vec<(&'static str, PathBuf)> {
    let mut out = Vec::new();
    for (label, var) in [
        ("stock", "OPENSH_DATA"),
        ("oae", "OPENSH_DATA_OAE"),
        ("gwx", "OPENSH_DATA_GWX"),
    ] {
        if let Some(root) = opensh_testkit::data_root(var) {
            out.push((label, root));
        }
    }
    out
}

/// Builds (and drops) the models of the units near the boat, as the window's world loads
/// them; the cache keeps what its caps allow.
fn build_near_models(
    vfs: &opensh_vfs::Vfs,
    cache: &mut AssetCache,
    snap: &Snapshot,
    date: u32,
) -> usize {
    let Some(boat) = snap.player.as_ref().and_then(|p| snap.unit(p.id)) else {
        return 0;
    };
    let options = UnitOptions {
        date: Some(date),
        ..UnitOptions::default()
    };
    let mut models: Vec<&str> = snap
        .units
        .iter()
        .filter(|u| u.kind != UnitKind::Torpedo && !u.model.is_empty())
        .filter(|u| {
            let d = u.position - boat.position;
            (d.x * d.x + d.z * d.z).sqrt() <= MODEL_LOAD_RANGE
        })
        .map(|u| &*u.model)
        .collect();
    models.sort_unstable();
    models.dedup();
    for m in &models {
        if let Err(e) = load_unit(vfs, cache, m, &options) {
            eprintln!("  {m}: {e}");
        }
    }
    models.len()
}

#[test]
#[ignore = "needs OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)"]
fn real_memory_slow_campaign_patrol_stays_within_budget() {
    let roots = data_roots();
    if roots.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
        return;
    }
    // One data set after the other: the heap counters are process-wide.
    for (label, root) in roots {
        let base = report().total;
        let vfs = open_vfs(&[root]).unwrap();
        let start =
            PatrolStart::parse("1941-06-01T12:00", "54.2N,7.5E", "SSTypeVIIC", 200.0).unwrap();
        let (mut scenario, streamer) =
            patrol_scenario(&vfs, &start, 1, Default::default()).unwrap();
        let floor = opensh::land::LandData::open(&vfs);
        opensh::seabed::install(&mut scenario.state, floor.as_ref());
        let mut session = Session::new(scenario).unwrap();
        session.patrol = Some(streamer);
        let date = session.info.date_yyyymmdd();
        let mut cache = AssetCache::new();
        let near = build_near_models(&vfs, &mut cache, &Snapshot::capture(&session.state), date);
        let loaded = report();
        let at_load = loaded.total.saturating_sub(base);
        println!(
            "{label}: after load {:.1} MB heap ({near} models near), private {:?} MB\n{loaded}",
            mb(at_load),
            opensh_memtrack::private_bytes().map(mb)
        );
        assert!(
            at_load < LOAD_BUDGET,
            "{label}: {:.1} MB at load",
            mb(at_load)
        );

        // At flank for the run; the models near the boat are refreshed every game minute.
        let script = opensh::script::parse("t=0:telegraph flank").unwrap();
        for _ in 0..RUN_SECONDS / 60 {
            session.run(&script, 60 * 20, |_| 0.0);
            build_near_models(&vfs, &mut cache, &Snapshot::capture(&session.state), date);
        }
        let ran = report();
        let after = ran.total.saturating_sub(base);
        let private = opensh_memtrack::private_bytes();
        println!(
            "{label}: after {RUN_SECONDS} s at flank {:.1} MB heap (growth {:+.1} MB), private {:?} MB\n{ran}",
            mb(after),
            (after as f64 - at_load as f64) / 1e6,
            private.map(mb)
        );
        assert!(
            after < at_load + GROWTH_MARGIN,
            "{label}: heap grew from {:.1} to {:.1} MB",
            mb(at_load),
            mb(after)
        );
        if let Some(p) = private {
            assert!(p < PRIVATE_BUDGET, "{label}: private {:.1} MB", mb(p));
        }
        drop((session, cache, floor, vfs));
    }
}

/// The least-squares slope (MB per day) of (day, MB) samples from day `from` on, with the
/// window's span in days (`None` with fewer than two samples or no spread in time).
fn heap_slope(samples: &[(f64, f64)], from: f64) -> Option<(f64, f64)> {
    let w: Vec<(f64, f64)> = samples.iter().copied().filter(|p| p.0 >= from).collect();
    if w.len() < 2 {
        return None;
    }
    let n = w.len() as f64;
    let mx = w.iter().map(|p| p.0).sum::<f64>() / n;
    let my = w.iter().map(|p| p.1).sum::<f64>() / n;
    let sxx: f64 = w.iter().map(|p| (p.0 - mx).powi(2)).sum();
    if sxx <= 0.0 {
        return None;
    }
    let sxy: f64 = w.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    Some((sxy / sxx, w[w.len() - 1].0 - w[0].0))
}

#[test]
fn heap_slope_ignores_the_days_before_the_window() {
    let samples: Vec<(f64, f64)> = (1..=24 * 16)
        .map(|h| {
            let d = f64::from(h) / 24.0;
            (d, if d < 10.0 { 5.0 * d } else { 40.0 + 0.5 * d })
        })
        .collect();
    let (slope, span) = heap_slope(&samples, SLOPE_FROM_DAY).unwrap();
    assert!((slope - 0.5).abs() < 1e-9 && (span - 6.0).abs() < 1e-9);
    assert!(heap_slope(&samples[..10], SLOPE_FROM_DAY).is_none());
}

#[test]
#[ignore = "needs OPENSH_MEMORY_SOAK=<set>:<year>[:<days>] and the set's data root"]
fn real_memory_slow_open_sea_soak_heap_slope() {
    let Ok(run) = std::env::var("OPENSH_MEMORY_SOAK") else {
        eprintln!("skipped: set OPENSH_MEMORY_SOAK=<set>:<year>[:<days>]");
        return;
    };
    let parts: Vec<&str> = run.split(':').collect();
    let set = parts.first().copied().unwrap_or("stock");
    let year: i32 = parts.get(1).and_then(|y| y.parse().ok()).unwrap_or(1942);
    let days: u32 = parts
        .get(2)
        .and_then(|d| d.parse().ok())
        .unwrap_or(SOAK_DAYS);
    let var = match set {
        "stock" => "OPENSH_DATA",
        "oae" => "OPENSH_DATA_OAE",
        "gwx" => "OPENSH_DATA_GWX",
        other => panic!("OPENSH_MEMORY_SOAK: unknown set `{other}`"),
    };
    let Some(root) = opensh_testkit::data_root(var) else {
        eprintln!("skipped: {var} is not set");
        return;
    };
    let base = report().total;
    let vfs = open_vfs(&[root]).unwrap();
    let date = format!("{year}-06-01T12:00");
    let start = PatrolStart::parse(&date, OPEN_SEA, "SSTypeVIIC", 200.0).unwrap();
    let (mut scenario, streamer) = patrol_scenario(&vfs, &start, 1, Default::default()).unwrap();
    let floor = opensh::land::LandData::open(&vfs);
    opensh::seabed::install(&mut scenario.state, floor.as_ref());
    let mut session = Session::new(scenario).unwrap();
    session.patrol = Some(streamer);
    let mut samples: Vec<(f64, f64)> = Vec::new();
    let mut last_tick = session.state.tick;
    for hour in 0..days * 24 {
        // A slow box course: a leg each way in turn (an order already due is given at the
        // start of each run).
        let course = (hour / LEG_HOURS) % 4 * 90;
        let script =
            opensh::script::parse(&format!("t=0:telegraph slow;t=0:course {course}")).unwrap();
        session.run(&script, 3600 * 20, |_| 0.0);
        // The game keeps no list of every event (the window drains them each frame).
        session.events.clear();
        assert!(
            session.state.tick > last_tick,
            "{set} {year}: the clock stopped at hour {hour}"
        );
        last_tick = session.state.tick;
        let heap = mb(report().total.saturating_sub(base));
        samples.push((f64::from(hour + 1) / 24.0, heap));
        if (hour + 1) % 24 == 0 {
            eprintln!(
                "memory-soak {set} {year} day {}: heap {heap:.1} MB, {} units in play, {} in the state",
                (hour + 1) / 24,
                session.state.units.iter().filter(|u| !u.removed).count(),
                session.state.units.len()
            );
        }
    }
    let ended = report();
    println!(
        "{set} {year}: {days} simulated days, heap {:.1} MB, private {:?} MB\n{ended}",
        mb(ended.total.saturating_sub(base)),
        opensh_memtrack::private_bytes().map(mb)
    );
    match heap_slope(&samples, SLOPE_FROM_DAY) {
        Some((slope, span)) if span >= SLOPE_MIN_DAYS => {
            println!(
                "{set} {year}: heap slope {slope:+.2} MB/day over days {SLOPE_FROM_DAY:.0}-{days} (bound {HEAP_SLOPE_BOUND_MB:.1})"
            );
            assert!(
                slope <= HEAP_SLOPE_BOUND_MB,
                "{set} {year}: heap slope {slope:+.2} MB per simulated day over days {SLOPE_FROM_DAY:.0}-{days}"
            );
        }
        _ => {
            let short = heap_slope(&samples, 1.0).map_or(0.0, |s| s.0);
            println!(
                "{set} {year}: heap slope {short:+.2} MB/day from day 1 (unchecked: under {:.0} days)",
                SLOPE_FROM_DAY + SLOPE_MIN_DAYS
            );
        }
    }
}
