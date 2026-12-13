//! Fuel on the real data (`opensh_sim::supplies`; `documentation/simulation/supplies.md`,
//! "Supplies"): a Type VIIC's diesel range at its range table's speed (`Ranges.Surfaced` of
//! its `.sim`) on each data set. `#[ignore]`; roots from `OPENSH_DATA`, `OPENSH_DATA_OAE`,
//! `OPENSH_DATA_GWX`.

use std::path::{Path, PathBuf};

use glam::DVec3;

use opensh_sim::data::UnitCatalog;
use opensh_sim::physics::{KNOT, NAUTICAL_MILE};
use opensh_sim::state::ClassParams;
use opensh_sim::supplies::fuel;
use opensh_sim::{
    Body, Command, Order, Realism, Side, SimEvent, SimState, TICKS_PER_SECOND, UnitKind, step,
};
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

fn run(s: &mut SimState, orders: &[Order], seconds: f64) {
    let mut events: Vec<SimEvent> = Vec::new();
    step(s, orders, &mut events);
    for _ in 1..(seconds * TICKS_PER_SECOND as f64) as usize {
        events.clear();
        step(s, &[], &mut events);
    }
}

#[test]
#[ignore]
fn real_supplies_viic_fuel_range() {
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        let class = catalog.load(&vfs, "SSTypeVIIC").expect("Type VIIC");
        let ClassParams::Submarine(p) = class.params.clone() else {
            panic!("{label}: the Type VIIC is no submarine");
        };
        let table = p.range_surfaced;
        assert!(
            table.range > 0.0 && table.speed > 0.0,
            "{label}: no range table"
        );
        let mut ranges = Vec::new();
        for kt in [table.speed / KNOT, 10.0] {
            let mut s = SimState::new(3);
            let c = s.add_class(class.clone());
            let id = s.spawn(
                "u",
                UnitKind::Submarine,
                Side::Axis,
                c,
                true,
                Body {
                    position: DVec3::ZERO,
                    speed: kt * KNOT,
                    ..Body::default()
                },
            );
            s.physics.set_crew_orders(false);
            s.set_realism(Realism::realistic());
            let order = Order {
                unit: id,
                command: Command::Speed(kt * KNOT),
            };
            run(&mut s, &[order], 300.0);
            let before = s.supplies.fuel(id);
            run(&mut s, &[], 1800.0);
            let used = before - s.supplies.fuel(id);
            let speed = s.bodies[id.index()].speed / KNOT;
            let nm = 0.5 / used * speed;
            let law = fuel::range_at(&table, kt * KNOT).unwrap() / NAUTICAL_MILE;
            println!("{label} VIIC: {kt:.0} kt ({speed:.2} made good) {nm:.0} nm, law {law:.0} nm");
            assert!(
                (nm - law).abs() < 0.02 * law,
                "{label} {kt} kt: {nm} vs {law}"
            );
            ranges.push(nm);
        }
        // At the table's speed the range is the table's.
        let data = table.range / NAUTICAL_MILE;
        println!(
            "{label} VIIC: data {data:.0} nm at {:.0} kt",
            table.speed / KNOT
        );
        assert!(
            (ranges[0] - data).abs() < 0.02 * data,
            "{label}: {} vs {data}",
            ranges[0]
        );
        assert!(ranges[1] > ranges[0], "{label}: slower should go further");
    }
}
