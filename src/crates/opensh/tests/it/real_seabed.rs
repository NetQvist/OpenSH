//! The sea floor from the world relief on the real data (`#[ignore]`; `OPENSH_DATA`,
//! optionally `OPENSH_DATA_OAE` / `OPENSH_DATA_GWX`; relative roots are resolved against
//! `src/`): plausible depths at places of known depth (general geography: a shallow bank
//! and the central North Sea, the open Atlantic, land), and the stock-set single missions
//! with the floor installed: how many units start below the relief's floor (exempt), and
//! how many touch it in the first minute.
//!
//! Run: `cd src && OPENSH_DATA=../assets/stock OPENSH_DATA_OAE=../assets/oae
//! OPENSH_DATA_GWX=../assets/gwx cargo test -p opensh --release --test real_seabed --
//! --ignored --nocapture`.

use std::path::PathBuf;
use std::time::Instant;

use opensh::land::LandData;
use opensh::seabed::WorldSeabed;
use opensh::session::open_vfs;
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_sim::seabed::SeabedSource;
use opensh_sim::{SimEventKind, TICKS_PER_SECOND, step};
use opensh_testkit::par_map;
use opensh_vfs::Vfs;

fn root(var: &str) -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os(var)?);
    Some(if root.is_relative() {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root)
    } else {
        root
    })
}

/// The data sets that are set, each on its own (the mods are complete installs).
fn data_sets() -> Vec<(&'static str, Vfs)> {
    let mut out = Vec::new();
    for (label, var) in [
        ("stock", "OPENSH_DATA"),
        ("OAE", "OPENSH_DATA_OAE"),
        ("GWX", "OPENSH_DATA_GWX"),
    ] {
        if let Some(r) = root(var) {
            out.push((label, open_vfs(&[r]).expect("data root")));
        }
    }
    if out.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
    out
}

/// (name, longitude, latitude, expected depth range in metres). Depths from general
/// geography, widened for the relief's 1 km grid and the Low-confidence byte mapping
/// (`notes/formats/bfd.md`); the mods re-made the shelf.
const PLACES: [(&str, f64, f64, (f64, f64)); 6] = [
    ("Dogger Bank", 2.0, 54.8, (5.0, 60.0)),
    ("central North Sea", 3.0, 56.5, (25.0, 150.0)),
    ("western Channel", -4.0, 49.8, (30.0, 150.0)),
    (
        "open Atlantic west of Ireland",
        -20.0,
        52.0,
        (300.0, 6000.0),
    ),
    ("Bay of Biscay abyssal plain", -7.0, 45.0, (300.0, 6000.0)),
    ("land: Paris basin", 2.4, 48.8, (-2000.0, -10.0)),
];

#[test]
#[ignore]
fn real_seabed_depths_at_known_places() {
    for (label, vfs) in data_sets() {
        let data = LandData::open(&vfs).expect("terrain database");
        for (name, lon, lat, (lo, hi)) in PLACES {
            let origin = WorldPos::from_geo(GeoPos::new(lon, lat, 0.0));
            let floor = WorldSeabed::new(data.db.clone(), origin);
            let start = Instant::now();
            let d = floor.depth_at(0.0, 0.0).expect("a depth");
            let first = start.elapsed();
            // A few km around: cached cell, the cost per query.
            let start = Instant::now();
            let n = 1000;
            let mut sum = 0.0;
            for i in 0..n {
                sum += floor
                    .depth_at(f64::from(i) * 5.0, f64::from(i % 7) * 50.0)
                    .unwrap_or(0.0);
            }
            let per = start.elapsed() / n;
            println!(
                "{label}: {name} ({lat:.1}N {lon:.1}E): {d:.0} m (first {first:.2?}, then {per:.2?} per query; mean {:.0} m)",
                sum / f64::from(n)
            );
            assert!((lo..=hi).contains(&d), "{label} {name}: {d} m");
        }
    }
}

#[test]
#[ignore]
fn real_seabed_single_missions() {
    for (label, vfs) in data_sets() {
        let Some(data) = LandData::open(&vfs) else {
            panic!("{label}: no terrain database");
        };
        let catalog = opensh_sim::data::UnitCatalog::build(&vfs);
        let paths: Vec<String> = vfs
            .files_in("data/SingleMissions")
            .into_iter()
            .filter(|e| e.extension() == "mis")
            .map(|e| e.path.clone())
            .collect();
        let start = Instant::now();
        // The missions run in parallel; per mission: (ships and boats, below the floor,
        // floor contacts, with damage, the player's water under the keel when a player).
        let per_mission = par_map(&paths, |path| {
            let Ok(scenario) = opensh_sim::mission::load_mission_with(&vfs, &catalog, path, 1)
            else {
                return None;
            };
            let mut state = scenario.state;
            opensh::seabed::install(&mut state, Some(&data));
            let mut events = Vec::new();
            step(&mut state, &[], &mut events);
            let (mut units, mut exempt, mut contacts, mut damaged) =
                (0usize, 0usize, 0usize, 0usize);
            for id in state.ids() {
                let kind = state.units[id.index()].kind;
                if !matches!(
                    kind,
                    opensh_sim::UnitKind::Ship | opensh_sim::UnitKind::Submarine
                ) {
                    continue;
                }
                units += 1;
                if opensh_sim::seabed::depth_under_keel(&state, id).is_some_and(|d| d < 0.0) {
                    exempt += 1;
                }
            }
            let player = state
                .player()
                .map(|p| opensh_sim::seabed::depth_under_keel(&state, p));
            for _ in 0..60 * TICKS_PER_SECOND {
                step(&mut state, &[], &mut events);
            }
            for e in &events {
                if let SimEventKind::SeabedContact { damaged: d, .. } = e.kind {
                    contacts += 1;
                    damaged += usize::from(d);
                }
            }
            Some((units, exempt, contacts, damaged, player))
        });
        let done = per_mission.iter().flatten();
        let units: usize = done.clone().map(|m| m.0).sum();
        let exempt: usize = done.clone().map(|m| m.1).sum();
        let contacts: usize = done.clone().map(|m| m.2).sum();
        let damaged: usize = done.clone().map(|m| m.3).sum();
        let players = done.clone().filter(|m| m.4.is_some()).count();
        let mut player_floor: Vec<f64> = done.filter_map(|m| m.4.flatten()).collect();
        player_floor.sort_by(f64::total_cmp);
        let median = player_floor.get(player_floor.len() / 2).copied();
        println!(
            "{label}: {} missions in {:.1?}: {units} ships and boats, {exempt} start below the \
             floor (exempt), {contacts} floor contacts in the first minute ({damaged} with \
             damage); player boats {players}, water under the keel min {:.0} m, median {:.0?} m",
            paths.len(),
            start.elapsed(),
            player_floor.first().copied().unwrap_or(f64::NAN),
            median
        );
        assert!(units > 0);
        // Missions start in navigable water: few units below the relief's floor, and the
        // first minute brings few contacts.
        assert!(
            exempt * 10 <= units,
            "{label}: {exempt} of {units} below the floor"
        );
        assert!(contacts * 20 <= units, "{label}: {contacts} contacts");
    }
}

/// The naval academy's navigation course (stock): the boat starts surfaced in a narrow
/// sound. The owner's side-by-side screenshot of the original stock game (2026-12-12) shows
/// the sea floor about 10-20 m below the keel there. Prints the relief bytes and the mask
/// around the start, the floor depth and the simulation's water under the keel.
#[test]
#[ignore]
fn real_seabed_academy_navigation_start() {
    let Some(r) = root("OPENSH_DATA") else {
        eprintln!("skipped: set OPENSH_DATA");
        return;
    };
    let vfs = open_vfs(&[r]).expect("data root");
    let data = LandData::open(&vfs).expect("terrain database");
    let catalog = opensh_sim::data::UnitCatalog::build(&vfs);
    let path = vfs
        .files_in("data/NavalAcademy")
        .into_iter()
        .map(|e| e.path.clone())
        .find(|p| p.ends_with("Navigation.mis"))
        .expect("the navigation course");
    let scenario =
        opensh_sim::mission::load_mission_with(&vfs, &catalog, &path, 1).expect("mission");
    let mut state = scenario.state;
    let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
    let player = state.player().expect("a player boat");
    let body = state.bodies[player.index()];
    let start = origin.offset(body.position);
    let geo = start.to_geo();
    println!(
        "{path}: start {:.4}N {:.4}E, reference point y {:.1} m",
        geo.lat, geo.lon, body.position.y
    );
    let cell = data.db.load_cell_at(geo).expect("cell");
    println!(
        "relief {:.2} -> {:.1} m (cell height_at), mask {:?}",
        cell.relief_at(geo),
        cell.height_at(geo),
        cell.mask_at(geo)
    );
    // Relief bytes (rounded) where the mask is sea, '##' on land, 25 x 25 samples of
    // 1/120 degree around the start: the sound is all 46 (no bathymetry), the channel to
    // the south falls to the 30s.
    for dy in -12..=12 {
        let row: String = (-12..=12)
            .map(|dx| {
                let p = GeoPos::new(
                    geo.lon + f64::from(dx) / 120.0,
                    geo.lat - f64::from(dy) / 120.0,
                    0.0,
                );
                let c = data.db.load_cell_at(p).expect("cell");
                if c.mask_at(p) == opensh_world::terrain::MaskClass::Sea {
                    format!("{:3.0}", c.relief_at(p))
                } else {
                    " ##".to_string()
                }
            })
            .collect();
        println!("  {row}");
    }
    let floor = WorldSeabed::new(data.db.clone(), origin);
    let d = floor
        .depth_at(body.position.x, body.position.z)
        .expect("a depth");
    println!("floor depth at the start (as the tiles shape it): {d:.1} m");
    opensh::seabed::install(&mut state, Some(&data));
    let mut events = Vec::new();
    step(&mut state, &[], &mut events);
    let keel = opensh_sim::seabed::depth_under_keel(&state, player);
    println!("simulation: water under the keel {keel:.1?} m");
    // The original: the floor 10-20 m under the surfaced boat's keel (about 6 m down), so
    // 16-26 m; the course orders periscope depth here (keel about 11 m). Widened for the
    // 1 km relief and the Low fill depth.
    assert!((13.0..=30.0).contains(&d), "floor {d} m");
    assert!(keel.is_some_and(|k| (5.0..=25.0).contains(&k)), "{keel:?}");
}
