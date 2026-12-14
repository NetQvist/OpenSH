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

/// The stock Type IIA's tier-1 start crew has 5 men in its 11-place bow room (as the
/// original's career start, `notes/observed/crew/crew-screen.md`): below the data's
/// `Interval1` (the None state), yet it reloads, slower than a Minimal room
/// (`crew::under_manned_reload_speed`); an empty room does not.
#[test]
#[ignore]
fn real_crew_under_manned_iia_bow_room_reloads_slowly() {
    use opensh_sim::crew::{System, reload_speed};
    use opensh_sim::data::load_unit_class;
    use opensh_sim::{Body, Side, SimState, UnitKind};
    let Some((_, vfs)) = data_sets().into_iter().find(|(l, _)| *l == "stock") else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let mut state = SimState::new(1);
    let class = state.add_class(load_unit_class(&vfs, "SSTypeIIA").expect("the IIA"));
    let boat = state.spawn(
        "IIA",
        UnitKind::Submarine,
        Side::Axis,
        class,
        true,
        Body::default(),
    );
    let crew = load_crew(&vfs, "SSTypeIIA", 1).expect("tier 1");
    let bow = crew.status(Compartment::BowTorpedo);
    let row = crew.row(Compartment::BowTorpedo).expect("a row");
    eprintln!(
        "IIA bow room: {} men, effect {:.2}, {:?}, Interval1 {}",
        bow.men, bow.effect, bow.level, row.intervals[0]
    );
    state.crew.assign(boat, crew);
    let speed = reload_speed(&state, boat, System::BowReload);
    let minimal = EfficiencyLevel::Minimal.reload_speed();
    eprintln!("reload speed {speed:.3} (Minimal {minimal:.3})");
    assert!(bow.men > 0);
    if bow.level == EfficiencyLevel::None {
        let want = minimal * bow.effect / row.intervals[0];
        assert!((speed - want).abs() < 1e-9, "{speed} vs {want}");
        assert!(speed > 0.0 && speed < minimal);
    } else {
        assert!(speed >= minimal);
    }
    assert_eq!(
        opensh_sim::crew::under_manned_reload_speed(0.0, Some(6.1)),
        0.0
    );
}
