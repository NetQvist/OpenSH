//! Real-data tests of the campaign layers over the data sets named by `OPENSH_DATA`,
//! `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` (relative roots resolve against `src/`). Ignored by
//! default; run with
//! `cargo test --release -p opensh-campaign -- --ignored --nocapture`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use opensh_campaign::{Area, Campaign, CampaignTime, GroupCategory, Layer, SpawnGroup};
use opensh_core::coords::GeoPos;
use opensh_vfs::Vfs;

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

fn load(label: &str, vfs: &Vfs) -> Campaign {
    let started = Instant::now();
    let c = Campaign::load(vfs).expect("campaign loads");
    eprintln!(
        "{label}: loaded in {:.2?}: {:?}",
        started.elapsed(),
        c.report()
    );
    c
}

/// North Atlantic box used for the statistics: 35..65 N, 70 W..5 W.
const NORTH_ATLANTIC: Area = Area::Box {
    west: -70.0,
    east: -5.0,
    south: 35.0,
    north: 65.0,
};

/// A convoy for the statistics: a random-layer sea group with at least five non-escort
/// ships and at least one escort.
fn is_convoy(g: &SpawnGroup) -> bool {
    let (ships, escorts) = g.count_escorts();
    g.key.layer == Layer::Random && g.category == GroupCategory::Sea && ships >= 5 && escorts >= 1
}

#[test]
#[ignore]
fn real_campaign_load_counts() {
    for (label, vfs) in data_sets() {
        let c = load(label, &vfs);
        let r = c.report();
        assert_eq!(r.layers.len(), 3, "{label}");
        // Template counts from notes/formats/mis.md (RndGroup sections; groups plus
        // stand-alone units of the scripted and land layers).
        let (rnd, scr, lnd) = match label {
            "stock" => (1716, 10 + 1942, 37 + 129),
            "oae" => (2651, 505 + 6588, 86 + 1702),
            _ => (2849, 662 + 7763, 86 + 2202),
        };
        assert_eq!(r.random_groups, rnd, "{label}");
        assert_eq!(r.scripted_groups, scr, "{label}");
        assert_eq!(r.land_groups, lnd, "{label}");
        assert!(r.roster_classes > 300, "{label}");
        let ordnance = c.ordnance_in(CampaignTime::parse("1941-06-01").unwrap(), &Area::World);
        eprintln!("{label}: ordnance active 1941-06-01: {}", ordnance.len());
    }
}

#[test]
#[ignore]
fn real_campaign_deterministic() {
    for (label, vfs) in data_sets() {
        let c = load(label, &vfs);
        let t = CampaignTime::parse("1942-03-15T06:00").unwrap();
        let a = c.spawns_in(t, &NORTH_ATLANTIC, 7);
        let b = c.spawns_in(t, &NORTH_ATLANTIC, 7);
        assert_eq!(a, b, "{label}");
        // Each group found in the box is found again around its own position.
        for g in a.iter().filter(|g| g.key.layer == Layer::Random).take(20) {
            let near = c.spawns_in(t, &Area::around(g.geo(), 1000.0), 7);
            assert!(near.iter().any(|n| n == g), "{label}: {}", g.name);
        }
        let other = c.spawns_in(t, &NORTH_ATLANTIC, 8);
        eprintln!(
            "{label}: 1942-03-15 North Atlantic: {} groups (seed 7), {} (seed 8)",
            a.len(),
            other.len()
        );
    }
}

#[test]
#[ignore]
fn real_campaign_monthly_north_atlantic() {
    for (label, vfs) in data_sets() {
        let c = load(label, &vfs);
        let started = Instant::now();
        eprintln!(
            "{label}: month    | random sea air | scripted sea air | land | convoys ships/convoy escorts/convoy | unresolved"
        );
        let mut by_year: BTreeMap<i32, (usize, usize, usize)> = BTreeMap::new();
        let mut months = 0;
        let mut queries_s = 0.0;
        for year in 1939..=1945 {
            for month in 1..=12 {
                if (year == 1939 && month < 9) || (year == 1945 && month > 5) {
                    continue;
                }
                let t = CampaignTime::from_ymd_hm(year, month, 1, 12, 0).unwrap();
                let q = Instant::now();
                let groups = c.spawns_in(t, &NORTH_ATLANTIC, 1);
                queries_s += q.elapsed().as_secs_f64();
                months += 1;
                let count = |layer: Layer, cat: GroupCategory| {
                    groups
                        .iter()
                        .filter(|g| g.key.layer == layer && g.category == cat)
                        .count()
                };
                let convoys: Vec<&SpawnGroup> = groups.iter().filter(|g| is_convoy(g)).collect();
                let ships: usize = convoys.iter().map(|g| g.count_escorts().0).sum();
                let escorts: usize = convoys.iter().map(|g| g.count_escorts().1).sum();
                let unresolved: usize = groups.iter().map(|g| g.unresolved_units).sum();
                let e = by_year.entry(year).or_default();
                e.0 += convoys.len();
                e.1 += ships;
                e.2 += escorts;
                let per = |n: usize| {
                    if convoys.is_empty() {
                        0.0
                    } else {
                        n as f64 / convoys.len() as f64
                    }
                };
                eprintln!(
                    "{label}: {year}-{month:02}  | {:>6} {:>3} | {:>8} {:>3} | {:>4} | {:>7} {:>12.1} {:>14.1} | {unresolved}",
                    count(Layer::Random, GroupCategory::Sea),
                    count(Layer::Random, GroupCategory::Air),
                    count(Layer::Scripted, GroupCategory::Sea),
                    count(Layer::Scripted, GroupCategory::Air),
                    groups.iter().filter(|g| g.key.layer == Layer::Land).count(),
                    convoys.len(),
                    per(ships),
                    per(escorts),
                );
            }
        }
        for (year, (n, ships, escorts)) in &by_year {
            let n1 = (*n).max(1) as f64;
            eprintln!(
                "{label}: {year}: convoy snapshots {n}, mean {:.1} ships, {:.1} escorts",
                *ships as f64 / n1,
                *escorts as f64 / n1
            );
        }
        let total: usize = by_year.values().map(|v| v.0).sum();
        assert!(total > 0, "{label}: no convoys in the North Atlantic");
        eprintln!(
            "{label}: {months} monthly world queries over the box in {:.2?} total ({:.1} ms each)",
            started.elapsed(),
            queries_s * 1000.0 / months as f64
        );
    }
}

#[test]
#[ignore]
fn real_campaign_templates() {
    for (label, vfs) in data_sets() {
        let c = load(label, &vfs);
        // Convoy templates: nominal size (sum of No) and expected size (No x probability).
        let mut n = 0;
        let (mut ships, mut escorts, mut exp_ships, mut exp_escorts) = (0u32, 0u32, 0.0, 0.0);
        let mut interval_days = Vec::new();
        for g in c.random_groups() {
            let s: u32 = g.units.iter().filter(|u| !u.escort).map(|u| u.count).sum();
            let e: u32 = g.units.iter().filter(|u| u.escort).map(|u| u.count).sum();
            if s < 5 || e < 1 || g.category != GroupCategory::Sea {
                continue;
            }
            n += 1;
            ships += s;
            escorts += e;
            for u in &g.units {
                let x = f64::from(u.count) * u.spawn_probability as f64 / 100.0;
                if u.escort {
                    exp_escorts += x;
                } else {
                    exp_ships += x;
                }
            }
            interval_days.push(g.interval_min as f64 / 1440.0);
        }
        interval_days.sort_by(f64::total_cmp);
        let n1 = f64::from(n.max(1));
        eprintln!(
            "{label}: {n} convoy templates: nominal {:.1} ships + {:.1} escorts, expected {:.1} + {:.1}; spawn interval median {:.1} d",
            f64::from(ships) / n1,
            f64::from(escorts) / n1,
            exp_ships / n1,
            exp_escorts / n1,
            interval_days
                .get(interval_days.len() / 2)
                .copied()
                .unwrap_or(0.0)
        );
        // Unresolved class choice over a world snapshot.
        let t = CampaignTime::parse("1942-06-01").unwrap();
        let all = c.spawns_in(t, &Area::World, 1);
        let units: usize = all.iter().map(|g| g.units.len()).sum();
        let unresolved: usize = all.iter().map(|g| g.unresolved_units).sum();
        let random = all.iter().filter(|g| g.key.layer == Layer::Random).count();
        eprintln!(
            "{label}: world 1942-06-01: {} groups ({random} random instances), {units} units, {unresolved} random units without a roster class",
            all.len()
        );
        assert!(units > 0, "{label}");
        let _ = GeoPos::default();
    }
}
