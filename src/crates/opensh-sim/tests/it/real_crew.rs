//! Real-data group `real_crew`: the crew rules and every crew roster of the stock, OAE and
//! GWX data sets load, and the stock start crews work. `#[ignore]`; roots from
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` (relative roots resolved against
//! `src/`).

use std::time::Instant;

use opensh_sim::crew::{Compartment, CrewRules, EfficiencyLevel, load_crew};
use opensh_testkit::data_sets;

/// One class per boat type (the version names of `[SUBMARINE0..3]`).
const CLASSES: [&str; 4] = ["SSTypeIIA", "SSTypeVIIC", "SSTypeIXC", "SSTypeXXI"];

#[test]
#[ignore]
fn real_crew_rules() {
    for (label, vfs) in data_sets() {
        let rules = CrewRules::load(&vfs).expect("rules");
        assert_eq!(rules.ranks.len(), 9, "{label}");
        assert_eq!(rules.efficiency.len(), 13, "{label}");
        // The rows are keyed by distinct slot counts and rise with them.
        let mut keys: Vec<u32> = rules.efficiency.iter().map(|r| r.crew).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), 13, "{label}");
        let mut rows = rules.efficiency.clone();
        rows.sort_by_key(|r| r.crew);
        for w in rows.windows(2) {
            assert!(w[0].intervals[0] < w[1].intervals[0], "{label}");
            assert!(w[0].intervals[1] < w[1].intervals[1], "{label}");
        }
        let q = rules.fatigue[Compartment::BowQuarters.id()];
        assert!(q.specific(0) <= 0.0 && q.regular(0) == 0.0, "{label}");
        eprintln!(
            "{label}: diesel specific surfaced/submerged {} / {}, electric {} / {}",
            rules.fatigue[3].specific(0),
            rules.fatigue[3].specific(1),
            rules.fatigue[4].specific(0),
            rules.fatigue[4].specific(1)
        );
    }
}

#[test]
#[ignore]
fn real_crew_all_rosters_load() {
    for (label, vfs) in data_sets() {
        let start = Instant::now();
        let mut loaded = 0;
        for class in CLASSES {
            for tier in 1..=3 {
                let crew = load_crew(&vfs, class, tier)
                    .unwrap_or_else(|e| panic!("{label} {class} tier {tier}: {e}"));
                loaded += 1;
                let aboard = crew.members.len();
                for c in Compartment::ALL {
                    let s = crew.status(c);
                    assert!(
                        s.men <= crew.layout.capacity(c) || c.is_quarters(),
                        "{label} {class} {tier} {c:?}: {} men",
                        s.men
                    );
                }
                let levels: Vec<String> = Compartment::ALL
                    .into_iter()
                    .filter(|c| crew.layout.has(*c) && crew.status(*c).men > 0)
                    .map(|c| {
                        let s = crew.status(c);
                        format!("{}:{}/{:.1}{:?}", c.id(), s.men, s.effect, s.level)
                    })
                    .collect();
                eprintln!(
                    "{label} {} tier {tier}: {aboard} aboard, {} ashore; {}",
                    crew.layout.label,
                    crew.ashore,
                    levels.join(" ")
                );
                // Every start crew can drive the boat on the surface.
                if label == "stock" {
                    assert!(
                        crew.status(Compartment::DieselEngines).level >= EfficiencyLevel::Minimal,
                        "{label} {class} {tier}"
                    );
                    assert!(
                        crew.status(Compartment::CommandRoom).level >= EfficiencyLevel::Normal,
                        "{label} {class} {tier}"
                    );
                }
            }
        }
        assert_eq!(loaded, 12);
        eprintln!("{label}: 12 rosters in {:.2?}", start.elapsed());
    }
}
