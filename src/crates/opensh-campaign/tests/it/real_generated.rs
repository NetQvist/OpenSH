//! Real-data tests of the generated multiplayer battles over the data sets named by
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`. Ignored by default; run with
//! `cargo test --release -p opensh-campaign real_generated -- --ignored --nocapture`.

use opensh_campaign::Campaign;
use opensh_campaign::generated::{BattleChoices, GeneratedBattle, generate_with, option_counts};
use opensh_sim::data::UnitCatalog;
use opensh_sim::mission::{self, mis};
use opensh_testkit::data_sets;
use opensh_vfs::Vfs;

/// Choice combinations: every target type, sizes, ranges, windows, with and without air.
fn combos() -> Vec<BattleChoices> {
    let n = option_counts();
    let mut out = Vec::new();
    for i in 0..12u32 {
        out.push(BattleChoices {
            year_month: 193_900 + 100 * (i % 6) + 1 + (i % 12),
            time_of_day: (i % u32::from(n.time_of_day)) as u8,
            sea_state: (i % u32::from(n.sea_state)) as u8,
            precipitation: ((i / 2) % u32::from(n.precipitation)) as u8,
            target_type: (i % u32::from(n.target_type)) as u8,
            target_size: (i % u32::from(n.target_size)) as u8,
            escort_size: (i % u32::from(n.escort_size)) as u8,
            escort_experience: (i % u32::from(n.escort_experience)) as u8,
            air_cover: (i % 2) as u8,
            range: (i % u32::from(n.range)) as u8,
            seed: u64::from(i) * 7 + 1,
        });
    }
    out
}

fn check(label: &str, vfs: &Vfs, campaign: &Campaign, catalog: &UnitCatalog, seats: usize) {
    for c in combos() {
        let b: GeneratedBattle = generate_with(vfs, campaign, &c, seats, "SSTypeVIIC")
            .unwrap_or_else(|e| panic!("{label} {c:?}: {e}"));
        let again = generate_with(vfs, campaign, &c, seats, "SSTypeVIIC").unwrap();
        assert_eq!(b, again, "{label}: not deterministic");
        let file = mis::parse(b.mis_text.as_bytes()).unwrap();
        assert!(
            file.dropped_units.is_empty(),
            "{label} {:?}",
            file.dropped_units
        );
        let seat_units: Vec<_> = file.units.iter().filter(|u| u.commander).collect();
        assert_eq!(seat_units.len(), seats, "{label}");
        assert!(seat_units.iter().all(|u| !u.waypoints.is_empty()));
        let ai: usize = file.groups.iter().map(|g| g.units.len()).sum();
        assert_eq!(ai, b.target_units + b.air_units, "{label}");
        assert!(b.target_units > b.escort_units, "{label}: no target");
        let scenario = mission::build_scenario(
            &file,
            1,
            |n| catalog.load(vfs, n),
            |n| mission::submarine_fit(vfs, n, file.header.year),
        );
        let r = &scenario.report;
        assert!(
            r.missing_classes.is_empty(),
            "{label} {c:?}: {:?}",
            r.missing_classes
        );
        assert_eq!(r.malformed, 0, "{label}");
        assert_eq!(r.spawned, seats + ai - r.delayed, "{label} {c:?}: {r:?}");
        eprintln!(
            "{label}: {} on {} {:02}:{:02}: {} ships ({} escorts), {} aircraft, {} seats",
            b.title,
            b.date,
            b.time.0,
            b.time.1,
            b.target_units,
            b.escort_units,
            b.air_units,
            b.seats
        );
    }
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_generated_battles_load_with_seats_and_target() {
    for (label, vfs) in data_sets() {
        let campaign = Campaign::load(&vfs).unwrap();
        let catalog = UnitCatalog::build(&vfs);
        for seats in [1, 4, 8] {
            check(label, &vfs, &campaign, &catalog, seats);
        }
    }
}
