//! Real-data group `real_units`: every ship and submarine class of the stock, OAE and GWX
//! data sets loads (`data::UnitCatalog`). `#[ignore]`; roots from `OPENSH_DATA`,
//! `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` (relative roots resolved against `src/`).

use std::path::{Path, PathBuf};
use std::time::Instant;

use opensh_sim::UnitKind;
use opensh_sim::data::{UnitCatalog, load_unit_class};
use opensh_sim::physics::KNOT;
use opensh_sim::state::ClassParams;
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

#[test]
#[ignore]
fn real_units_all_classes_load() {
    for (label, vfs) in data_sets() {
        let start = Instant::now();
        let catalog = UnitCatalog::build(&vfs);
        let (mut ships, mut subs, mut no_model, mut no_power) = (0, 0, 0, 0);
        let mut aircraft = 0;
        let mut failures = Vec::new();
        for e in catalog.entries() {
            match catalog.load(&vfs, &e.class_name) {
                Ok(class) => {
                    if !vfs.exists(&class.model) {
                        no_model += 1;
                    }
                    let ship = match &class.params {
                        ClassParams::Ship(p) => {
                            ships += 1;
                            p
                        }
                        ClassParams::Submarine(p) => {
                            subs += 1;
                            assert!(p.depths.surface < p.depths.max, "{}", e.class_name);
                            &p.ship
                        }
                        ClassParams::Aircraft(p) => {
                            aircraft += 1;
                            assert_eq!(e.kind, UnitKind::Aircraft, "{}", e.class_name);
                            assert!(
                                p.max_speed > p.min_speed && p.radius > 0.0 && p.span > 0.0,
                                "{}: {p:?}",
                                e.class_name
                            );
                            continue;
                        }
                        ClassParams::Torpedo(_) => panic!("{}: torpedo", e.class_name),
                    };
                    assert!(
                        ship.hull.length > 0.0 && ship.mass > 0.0,
                        "{}",
                        e.class_name
                    );
                    if ship.propulsion.power == 0.0 {
                        no_power += 1;
                    }
                    assert_eq!(
                        e.kind == UnitKind::Submarine,
                        matches!(class.params, ClassParams::Submarine(_))
                    );
                }
                Err(err) => failures.push(format!("{}: {err}", e.class_name)),
            }
        }
        println!(
            "{label}: {} units, {ships} ships, {subs} submarines, {aircraft} aircraft loaded in {:.2} s; \
             {no_model} without model, {no_power} without power data; {} failures",
            catalog.entries().len(),
            start.elapsed().as_secs_f64(),
            failures.len()
        );
        for f in &failures {
            println!("  {f}");
        }
        assert!(failures.is_empty());
    }
}

#[test]
#[ignore]
fn real_units_type_viic() {
    for (label, vfs) in data_sets() {
        // By class id (as in `.mis` files) and by folder name.
        let class = load_unit_class(&vfs, "SSTypeVIIC").expect("VIIC");
        let by_folder = load_unit_class(&vfs, "NSS_Uboat7c").expect("VIIC folder");
        assert_eq!(class.name, by_folder.name);
        let ClassParams::Submarine(p) = &class.params else {
            panic!("not a submarine")
        };
        println!(
            "{label} {}: {} | {:.1} / {:.1} kt, {:.1} x {:.1} x {:.1} m, {:.0} / {:.0} t, \
             {:.0} / {:.0} kW, depths {:?}, telegraph {:?}",
            class.name,
            class.model,
            p.ship.max_speed() / KNOT,
            p.electric.max_speed / KNOT,
            p.ship.hull.length,
            p.ship.hull.beam,
            p.ship.hull.draught,
            p.ship.mass / 1000.0,
            p.submerged_mass / 1000.0,
            p.ship.propulsion.power / 1000.0,
            p.electric.power / 1000.0,
            p.depths,
            p.ship.telegraph.fractions,
        );
        assert!(vfs.exists(&class.model));
        if label == "stock" {
            assert!((p.ship.max_speed() / KNOT - 17.0).abs() < 1e-6);
            assert!((p.electric.max_speed / KNOT - 7.6).abs() < 1e-6);
            assert_eq!(p.depths.crash, 70.0);
            assert_eq!(p.depths.periscope, 12.0);
            assert_eq!(p.ship.hull.length, 67.4);
            assert_eq!(p.ship.mass, 761.0e3);
        }
    }
}
