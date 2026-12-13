//! Real-data tests of the career tables (`real_career` group) over the data sets named by
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` (relative roots resolve against
//! `src/`). Ignored by default; run with
//! `cargo test --release -p opensh-campaign --test real_career -- --ignored --nocapture`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use opensh_campaign::career::{CareerData, PatrolTracker};
use opensh_campaign::flotilla::year_month;
use opensh_campaign::grid::GridSquare;
use opensh_campaign::radio::{RadioSchedule, load_messages};
use opensh_campaign::save;
use opensh_campaign::time::CampaignTime;
use opensh_vfs::Vfs;
use opensh_world::overview::ReliefOverview;

fn data_sets() -> Vec<(&'static str, Vfs)> {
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
            out.push((label, Vfs::new([root]).expect("data root readable")));
        }
    }
    if out.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
    out
}

/// Sea level in the relief byte scale (`notes/formats/raw.md`).
const SEA_LEVEL: u8 = 46;

/// Share of a square's 5 × 5 sample points that are at sea.
fn sea_share(relief: &ReliefOverview, sq: &GridSquare) -> f64 {
    let mut sea = 0;
    for i in 0..5 {
        for j in 0..5 {
            let lat = sq.north - (sq.north - sq.south) * (f64::from(i) + 0.5) / 5.0;
            let lon = sq.west + (sq.east - sq.west) * (f64::from(j) + 0.5) / 5.0;
            if relief.relief_at(opensh_core::coords::GeoPos::new(lon, lat, 0.0)) < SEA_LEVEL {
                sea += 1;
            }
        }
    }
    f64::from(sea) / 25.0
}

/// Every flotilla has a base and a patrol grid at every month of its dated entries; the
/// pool grids that the grid table places lie mostly at sea; the starting entries give a
/// career whose orders, radio and save work.
#[test]
#[ignore]
fn every_flotilla_has_bases_and_patrol_grids() {
    for (label, vfs) in data_sets() {
        let data = CareerData::load(&vfs);
        let relief = ReliefOverview::open_map1(&vfs).expect("Map1");
        let radio = load_messages(&vfs, "en");
        assert!(!radio.is_empty(), "{label}: radio messages");
        assert!(!data.flotillas.flotillas.is_empty(), "{label}: flotillas");
        let mut unplaced: BTreeMap<String, usize> = BTreeMap::new();
        let mut placed = 0usize;
        let mut land_squares: BTreeMap<String, f64> = BTreeMap::new();
        let mut months = 0;
        for f in &data.flotillas.flotillas {
            assert!(
                !f.bases.is_empty(),
                "{label}: flotilla {} has no base",
                f.index
            );
            // Every month from the first entry to the last entry + 11 months.
            let first = f.entries.iter().map(|e| e.from).min().unwrap_or(0);
            let last = f.entries.iter().map(|e| e.from).max().unwrap_or(0) + 11;
            for ym in first..=last.min(year_month(1945, 5)) {
                let (y, m) = (ym.div_euclid(12), ym.rem_euclid(12) as u32 + 1);
                let t = CampaignTime::from_ymd_hm(y, m, 15, 8, 0).unwrap();
                months += 1;
                assert!(
                    f.base_at(ym).is_some(),
                    "{label}: F{} {y}-{m}: no base",
                    f.index
                );
                let grid = f.patrol_grid(t, 3, 1);
                assert!(
                    grid.is_some(),
                    "{label}: F{} {y}-{m:02}: no placeable patrol grid in {:?}",
                    f.index,
                    f.pool_at(t)
                );
            }
            for e in &f.entries {
                for g in e.pools.iter().flatten().flatten() {
                    match GridSquare::parse(g) {
                        Some(sq) => {
                            placed += 1;
                            let share = sea_share(&relief, &sq);
                            if share < 0.5 {
                                land_squares.insert(g.clone(), share);
                            }
                        }
                        None => *unplaced.entry(g.clone()).or_default() += 1,
                    }
                }
            }
        }
        eprintln!(
            "{label}: {} flotillas, {months} flotilla-months with a base and a grid; {placed} pool \
             grids placed, unplaced names {unplaced:?}",
            data.flotillas.flotillas.len()
        );
        eprintln!(
            "{label}: {} distinct placed pool squares less than half at sea: {:?}",
            land_squares.len(),
            land_squares
        );
        // Starting entries: a career, its orders, the radio and a save round trip.
        let mut starts = 0;
        for f in data
            .flotillas
            .flotillas
            .iter()
            .take(data.flotillas.starting)
        {
            for (i, e) in f.entries.iter().enumerate().filter(|(_, e)| e.starting) {
                let c = data
                    .new_career("Test", f.index, i, Vec::new(), 1)
                    .unwrap_or_else(|| panic!("{label}: F{} entry {i}: no career", f.index));
                let o = c.orders.clone().expect("orders");
                assert!(o.square().is_some());
                assert_ne!(c.boat_name, "?", "{label}: F{} entry {i}: boat", f.index);
                assert!(
                    !c.torpedoes.is_empty(),
                    "{label}: F{} {i}: torpedo load",
                    f.index
                );
                let _ = e;
                let mut t = PatrolTracker::new(o.clone(), RadioSchedule::new(&radio, o.start, 1));
                t.update(o.start, o.departure_geo(), true, true);
                let profile = save::SaveProfile::new(label);
                let back =
                    save::from_text(&save::to_text(&c, &profile), &profile).expect("save loads");
                assert_eq!(back, c);
                starts += 1;
            }
        }
        eprintln!("{label}: {starts} starting entries give careers");
        assert!(starts > 0);
    }
}

/// Share of a square's 7 × 7 sample points at sea (finer than [`sea_share`], for the survey).
fn sea_share_fine(relief: &ReliefOverview, sq: &GridSquare) -> f64 {
    let n = 7;
    let mut sea = 0;
    for i in 0..n {
        for j in 0..n {
            let lat = sq.north - (sq.north - sq.south) * (f64::from(i) + 0.5) / f64::from(n);
            let lon = sq.west + (sq.east - sq.west) * (f64::from(j) + 0.5) / f64::from(n);
            if relief.relief_at(opensh_core::coords::GeoPos::new(lon, lat, 0.0)) < SEA_LEVEL {
                sea += 1;
            }
        }
    }
    f64::from(sea) / f64::from(n * n)
}

/// The patrol pool squares of every flotilla lie mostly at sea (`notes/content/world/naval-grid.md`):
/// prints, per data set, the distribution of the sea share of the distinct pool squares that
/// the grid places (and the use-weighted mean), and the squares less than half at sea.
#[test]
#[ignore]
fn real_campaign_grid_pool_sea() {
    for (label, vfs) in data_sets() {
        let data = CareerData::load(&vfs);
        let relief = ReliefOverview::open_map1(&vfs).expect("Map1");
        let mut uses: BTreeMap<String, usize> = BTreeMap::new();
        for f in &data.flotillas.flotillas {
            for e in &f.entries {
                for g in e.pools.iter().flatten().flatten() {
                    *uses.entry(g.trim().to_ascii_uppercase()).or_default() += 1;
                }
            }
        }
        let mut buckets = [0usize; 4];
        let (mut weighted, mut weight) = (0.0, 0.0);
        let mut low: Vec<(String, f64)> = Vec::new();
        let mut unplaced = Vec::new();
        for (name, n) in &uses {
            let Some(sq) = GridSquare::parse(name) else {
                unplaced.push(name.clone());
                continue;
            };
            let s = sea_share_fine(&relief, &sq);
            buckets[((s * 4.0) as usize).min(3)] += 1;
            weighted += s * *n as f64;
            weight += *n as f64;
            if s < 0.5 {
                low.push((name.clone(), s));
            }
        }
        let placed: usize = buckets.iter().sum();
        eprintln!(
            "{label}: {placed} distinct pool squares placed, {} unplaced {unplaced:?}; sea share \
             <25% {} | 25-50% {} | 50-75% {} | >=75% {}; use-weighted mean {:.3}",
            unplaced.len(),
            buckets[0],
            buckets[1],
            buckets[2],
            buckets[3],
            weighted / weight.max(1.0)
        );
        eprintln!(
            "{label}: less than half at sea: {}",
            low.iter()
                .map(|(n, s)| format!("{n} {:.0}%", s * 100.0))
                .collect::<Vec<_>>()
                .join(", ")
        );
        assert!(placed > 0, "{label}: no pool square placed");
        // Measured table: stock 24 of 581, OAE 28 of 1139, GWX 29 of 1146 below half
        // (the pools hold coastal squares too).
        assert!(
            low.len() * 20 <= placed,
            "{label}: {} of {placed} pool squares less than half at sea",
            low.len()
        );
    }
}
