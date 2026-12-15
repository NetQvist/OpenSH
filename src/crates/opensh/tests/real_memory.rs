//! Memory budget of a campaign patrol (`#[ignore]`, `OPENSH_DATA`, `OPENSH_DATA_OAE`,
//! `OPENSH_DATA_GWX`; relative roots are resolved against `src/`; see
//! `documentation/architecture.md`, "Memory").
//!
//! The headless patrol of the observer's measurement (54.2N 7.5E, the default date and boat,
//! 200 km of traffic) with the sea floor, plus the CPU side of the window's unit models:
//! the models of the units within the streaming range, built through one asset cache as the
//! window's world does (its caches are capped by bytes). The heap is counted by the tracking
//! allocator; the boat runs at flank speed so the streaming moves. Asserted: the heap after
//! loading stays under [`LOAD_BUDGET`], and after [`RUN_SECONDS`] it has grown by less
//! than [`GROWTH_MARGIN`]; the process's private bytes stay under [`PRIVATE_BUDGET`].

use std::path::{Path, PathBuf};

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

fn data_roots() -> Vec<(&'static str, PathBuf)> {
    let mut out = Vec::new();
    for (label, var) in [
        ("stock", "OPENSH_DATA"),
        ("oae", "OPENSH_DATA_OAE"),
        ("gwx", "OPENSH_DATA_GWX"),
    ] {
        if let Some(root) = std::env::var_os(var) {
            let mut root = PathBuf::from(root);
            if root.is_relative() {
                root = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join(root);
            }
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
    let Some(boat) = snap
        .player
        .as_ref()
        .and_then(|p| snap.units.get(p.id.index()))
    else {
        return 0;
    };
    let options = UnitOptions {
        date: Some(date),
        ..UnitOptions::default()
    };
    let mut models: Vec<&str> = snap
        .units
        .iter()
        .filter(|u| !u.removed && u.kind != UnitKind::Torpedo && !u.model.is_empty())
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
fn real_memory_campaign_patrol_stays_within_budget() {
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
