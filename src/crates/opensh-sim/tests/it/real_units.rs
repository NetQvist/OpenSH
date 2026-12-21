//! Real-data group `real_units`: every ship and submarine class of the stock, OAE and GWX
//! data sets loads (`data::UnitCatalog`). `#[ignore]`; roots from `OPENSH_DATA`,
//! `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` (relative roots resolved against `src/`).

use std::time::Instant;

use opensh_sim::UnitKind;
use opensh_sim::data::{UnitCatalog, load_unit_class};
use opensh_sim::physics::KNOT;
use opensh_sim::state::ClassParams;
use opensh_testkit::data_sets;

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
            // The `.sim`'s 761 tonnes are long tons.
            assert_eq!(p.ship.mass, 761.0 * opensh_sim::physics::params::LONG_TON);
        }
    }
}

/// A library `.sim` whose `.dat` differs from it only by a space (`Vfs::companion`) gives
/// its cannons their node names: every `wpn_Cannon` of such a library is a gun of the gun
/// data (OAE's armed trawler's guns).
#[test]
#[ignore]
fn real_units_library_with_a_spaced_name_names_its_guns() {
    use opensh_formats::scene::Scene;
    use opensh_sim::guns::GunLibrary;
    for (label, vfs) in data_sets() {
        let guns = GunLibrary::load(&vfs);
        let mut pairs = 0;
        for sim in vfs.files_in("data/Library") {
            if sim.extension() != "sim" || vfs.exists(&opensh_vfs::sibling(&sim.path, "dat")) {
                continue;
            }
            let Some(dat) = vfs.companion(&sim.path, "dat") else {
                continue;
            };
            pairs += 1;
            let names = Scene::parse_names(&vfs.read(&dat).unwrap()).unwrap().names;
            let scene = Scene::parse(&vfs.read(&sim.path).unwrap()).unwrap();
            let cannons: Vec<String> = scene
                .controllers
                .iter()
                .filter(|c| c.class == "wpn_Cannon")
                .map(|c| {
                    names
                        .get(&c.target)
                        .map(|n| n.to_ascii_lowercase())
                        .unwrap_or_default()
                })
                .collect();
            assert!(!cannons.is_empty(), "{label}: {} holds cannons", sim.path);
            for c in &cannons {
                assert!(
                    guns.guns.contains_key(c),
                    "{label}: gun {c:?} of {}",
                    sim.path
                );
            }
        }
        println!("{label}: {pairs} spaced library pairs");
    }
}

/// The packs' wolfpack visual record, known by its range (`sensors::pack_eye`, never by its
/// name): one in OAE's and GWX's AI sensor libraries, none in stock; the ship and submarine
/// classes whose `.sns` links it on a mid-war date are listed (at least one in each pack).
#[test]
#[ignore]
fn real_units_wolfpack_eye() {
    use opensh_sim::asw::AswLibrary;
    use opensh_sim::asw::data::EyeFit;

    for (label, vfs) in data_sets() {
        let lib = AswLibrary::load(&vfs);
        let records: Vec<&str> = lib
            .eyes
            .values()
            .filter(|e| e.is_pack_record())
            .map(|e| e.name.as_str())
            .collect();
        let catalog = UnitCatalog::build(&vfs);
        let mut carriers = Vec::new();
        for e in catalog.entries() {
            if e.kind == UnitKind::Aircraft {
                continue;
            }
            let Ok(class) = catalog.load(&vfs, &e.class_name) else {
                continue;
            };
            if let EyeFit::Own(eye) = lib.fit(&vfs, &class, 19420601).eye
                && eye.is_pack_record()
            {
                carriers.push(e.class_name.clone());
            }
        }
        println!(
            "{label}: {} wolfpack visual record(s) {records:?}; {} class(es) carry it: {carriers:?}",
            records.len(),
            carriers.len()
        );
        if label == "stock" {
            assert!(records.is_empty() && carriers.is_empty());
        } else {
            assert_eq!(records.len(), 1, "{label}");
            assert!(!carriers.is_empty(), "{label}");
        }
    }
}

/// Every aircraft class sees with the visual record its own `.sns` links: stock's all with the
/// shared one (8 km), OAE's nearly all with the aircraft's own (16 km, from the surface up,
/// where the shared one gives 9 km from 0.1 m), GWX's with the shared one (17 km) but one
/// torpedo bomber's (30 km). A class whose `.sns` links none gets the default eyes, one
/// without a `.sns` the shared ones.
#[test]
#[ignore]
fn real_units_aircraft_eyes() {
    use opensh_sim::asw::AswLibrary;
    use opensh_sim::asw::data::EyeFit;
    use std::collections::BTreeMap;

    for (label, vfs) in data_sets() {
        let lib = AswLibrary::load(&vfs);
        let catalog = UnitCatalog::build(&vfs);
        // Classes by record: its name, range and lowest target top (m).
        let mut eyes: BTreeMap<(String, i64, String), usize> = BTreeMap::new();
        for e in catalog.entries() {
            if e.kind != UnitKind::Aircraft {
                continue;
            }
            let Ok(class) = catalog.load(&vfs, &e.class_name) else {
                continue;
            };
            let EyeFit::Own(eye) = lib.fit(&vfs, &class, 19430601).eye else {
                let sns = opensh_vfs::sibling(&class.model, "sns");
                assert!(!vfs.exists(&sns), "{label}: {} has no eyes", e.class_name);
                continue;
            };
            let low = format!("{:.1}", eye.min_height);
            *eyes
                .entry((eye.name.clone(), eye.band.1 as i64, low))
                .or_default() += 1;
        }
        println!("{label}: {eyes:?}");
        let with = |range: i64, low: &str| -> usize {
            eyes.iter()
                .filter(|((_, r, l), _)| *r == range && l == low)
                .map(|(_, n)| n)
                .sum()
        };
        let all: usize = eyes.values().sum();
        match label {
            "stock" => assert_eq!(with(8000, "0.0"), all),
            "oae" => assert!(with(16_000, "0.0") > all / 2, "{eyes:?}"),
            _ => {
                assert!(with(17_000, "0.1") > all / 2, "{eyes:?}");
                assert_eq!(with(30_000, "0.0"), 1, "{eyes:?}");
            }
        }
    }
}

/// Every aircraft class mounts the guns of its own `.sim`: each `wpn_Cannon` there is one of
/// its fitted guns, by the node it targets. In OAE this includes the ventral turret of the
/// aircraft whose gun block declares a total two bytes past its chunk (bounded by the chunk
/// at load).
#[test]
#[ignore]
fn real_units_aircraft_mount_the_guns_of_their_own_sim() {
    use opensh_formats::scene::Scene;
    use opensh_sim::guns::GunLibrary;
    for (label, vfs) in data_sets() {
        let guns = GunLibrary::load(&vfs);
        let catalog = UnitCatalog::build(&vfs);
        let (mut classes, mut own) = (0, 0);
        for e in catalog.entries() {
            if e.kind != UnitKind::Aircraft {
                continue;
            }
            let Ok(class) = catalog.load(&vfs, &e.class_name) else {
                continue;
            };
            let sim = opensh_vfs::sibling(&class.model, "sim");
            let (Ok(sim_bytes), Ok(dat_bytes)) = (vfs.read(&sim), vfs.read(&class.model)) else {
                continue;
            };
            let scene = Scene::parse(&sim_bytes).unwrap();
            let names = Scene::parse_names(&dat_bytes).unwrap().names;
            let wanted: Vec<String> = scene
                .controllers
                .iter()
                .filter(|c| c.class == "wpn_Cannon")
                .filter_map(|c| names.get(&c.target).cloned())
                .collect();
            if wanted.is_empty() {
                continue;
            }
            classes += 1;
            own += wanted.len();
            let fitted = guns.unit_guns(&vfs, &class.model, 19430601, None);
            for w in &wanted {
                assert!(
                    fitted.iter().any(|g| g.name == *w),
                    "{label}: {}: gun {w:?} of its own .sim not mounted",
                    e.class_name
                );
            }
        }
        println!("{label}: {classes} aircraft classes mount their {own} own guns");
        assert!(classes > 0, "{label}");
    }
}
