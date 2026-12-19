//! Real-data group `real_torpedoes`: torpedo classes and submarine torpedo fits of every
//! data set. Run: `OPENSH_DATA=../assets/stock OPENSH_DATA_OAE=../assets/oae
//! OPENSH_DATA_GWX=../assets/gwx cargo test -p opensh-sim --release --test real_torpedoes
//! -- --ignored --nocapture`.

use std::time::Instant;

use opensh_sim::data::load_torpedo_class;
use opensh_sim::state::ClassParams;
use opensh_sim::weapons::{KNOT, load_submarine_fit, load_torpedo_classes};
use opensh_testkit::data_sets;

#[test]
#[ignore]
fn real_torpedoes_classes() {
    for (label, vfs) in data_sets() {
        let start = Instant::now();
        let classes = load_torpedo_classes(&vfs).expect("torpedo classes load");
        // Stock and both mods: 11 torpedo controllers, type indices 0..=10, each once.
        assert_eq!(classes.len(), 11, "{label}");
        let mut types = Vec::new();
        let mut strips = 0;
        for c in &classes {
            let ClassParams::Torpedo(p) = &c.params else {
                panic!("not a torpedo class");
            };
            assert!(!p.speeds.is_empty());
            assert!(p.speeds.iter().all(|&(s, r)| s > 0.0 && r > 0.0));
            assert!(p.max_gyro_angle > 0.0 && p.impulse > 0.0);
            types.push(p.type_index);
            let speeds: Vec<String> = p
                .speeds
                .iter()
                .map(|&(s, r)| format!("{:.1} kn/{r} m", s / KNOT))
                .collect();
            println!(
                "{label} type {:2} {:16} {:?} depth {} gyro {:.0} deg impulse {} {}",
                p.type_index,
                c.name,
                p.guidance,
                p.default_depth,
                p.max_gyro_angle.to_degrees(),
                p.impulse,
                speeds.join(", ")
            );
            // The measured length: the model's box along its axis, a 7 m class torpedo.
            println!("{label} {}: length {:.2} m", c.name, p.length);
            assert!(
                (7.0..=7.6).contains(&p.length),
                "{label} {}: length {:.2} m",
                c.name,
                p.length
            );
            let again = load_torpedo_class(&vfs, &c.name).expect("by name");
            assert_eq!(again.name, c.name);
            // The surface strip: on the steam (`G7a`) models only, 0.15 (1.5 m) half
            // width, the set's strip time (stock 5 s, OAE 7 s, GWX 30 s), opacity from
            // 0.2 to 5 (2 to 50 m/s) and laid at any depth 0 … 10 (0 to 100 m).
            let steam = c.name.to_ascii_lowercase().contains("g7a");
            match p.surface_wake {
                Some(w) => {
                    assert!(steam, "{label} {}: a strip on a non-steam model", c.name);
                    assert!((w.half_width - 1.5).abs() < 1e-5, "{label} {w:?}");
                    let o = w.opacity.expect("opacity speeds");
                    assert!(
                        (o[0] - 2.0).abs() < 1e-5 && (o[1] - 50.0).abs() < 1e-4,
                        "{o:?}"
                    );
                    assert_eq!(w.depths, Some([0.0, 100.0]), "{label} {w:?}");
                    let time = match label {
                        "stock" => 5.0,
                        "oae" => 7.0,
                        _ => 30.0,
                    };
                    assert!((w.time - time).abs() < 1e-6, "{label} {w:?}");
                    strips += 1;
                }
                None => assert!(!steam, "{label} {}: no strip on a steam model", c.name),
            }
        }
        assert_eq!(strips, 3, "{label}: the straight, FaT and LuT steam models");
        types.sort();
        assert_eq!(types, (0..=10).collect::<Vec<_>>(), "{label}");
        // The slice's torpedoes: steam (type 0) with three settings, electric (type 2).
        let steam = load_torpedo_class(&vfs, "0").expect("type 0");
        let ClassParams::Torpedo(p) = &steam.params else {
            unreachable!()
        };
        assert_eq!(p.speeds.len(), 3, "{label}");
        assert!(load_torpedo_class(&vfs, "2").is_ok());
        println!(
            "{label}: {} classes in {:?}",
            classes.len(),
            start.elapsed()
        );
    }
}

#[test]
#[ignore]
fn real_torpedoes_submarine_fits() {
    for (label, vfs) in data_sets() {
        let start = Instant::now();
        let mut playable = 0;
        let units: Vec<String> = vfs
            .files_in("data/Submarine")
            .into_iter()
            .filter(|e| e.extension() == "cfg")
            .filter_map(|e| {
                let mut parts = e.path.rsplit('/');
                let file = parts.next()?;
                let folder = parts.next()?;
                file[..file.len() - 4]
                    .eq_ignore_ascii_case(folder)
                    .then(|| folder.to_string())
            })
            .collect();
        for unit in &units {
            let fit = match load_submarine_fit(&vfs, unit, 1941) {
                Ok(f) => f,
                Err(e) => {
                    println!("{label} {unit}: {e}");
                    continue;
                }
            };
            let loaded = fit.tubes.iter().filter(|t| t.is_some()).count();
            if loaded > 0 {
                playable += 1;
            }
            println!(
                "{label} {unit} ({}): tubes {}+{} loaded {loaded}, reserve {}+{}, external {}+{}, \
                 reload {:.0}/{:.0} s, kinds {:?}",
                fit.class_name,
                fit.fore_tubes,
                fit.aft_tubes,
                fit.fore_reserve.len(),
                fit.aft_reserve.len(),
                fit.fore_external.len(),
                fit.aft_external.len(),
                fit.fore_reload_seconds,
                fit.aft_reload_seconds,
                fit.kinds
                    .iter()
                    .map(|k| k.name.as_str())
                    .collect::<Vec<_>>()
            );
        }
        // The eight playable boats of every set have a default load.
        assert!(playable >= 8, "{label}: {playable}");
        // The slice's boat: 4 bow + 1 stern tube, 6 + 1 internal reserves (notes).
        let vii = load_submarine_fit(&vfs, "SSTypeVIIC", 1940).expect("VIIC fit");
        assert_eq!((vii.fore_tubes, vii.aft_tubes), (4, 1), "{label}");
        assert_eq!(vii.tubes.len(), 5);
        assert!(vii.tubes.iter().all(Option::is_some));
        assert_eq!((vii.fore_reserve.len(), vii.aft_reserve.len()), (6, 1));
        println!("{label}: {} units in {:?}", units.len(), start.elapsed());
    }
}

/// Each boat's door hold after a shot is its own `wpn_SubTorpedoSys` `eject_time` (stock
/// and GWX 1.2 s; OAE's other value, 1.271 s, reaches the fit), and the depth dial of a spawned
/// boat starts at its carried torpedoes' `depth`.
#[test]
#[ignore]
fn real_torpedoes_eject_time_and_start_depth() {
    for (label, vfs) in data_sets() {
        let mut seen = std::collections::BTreeSet::new();
        for unit in [
            "SSTypeVIIC",
            "SSTypeIXC",
            "SSTypeIIA",
            "SSTypeVIIB",
            "SSTypeXXI",
        ] {
            let Ok(fit) = load_submarine_fit(&vfs, unit, 1943) else {
                continue;
            };
            assert!((1.0..2.0).contains(&fit.eject_seconds), "{label} {unit}");
            seen.insert((fit.eject_seconds * 1000.0).round() as i64);
            let depth = fit
                .kinds
                .iter()
                .find_map(|k| match &k.params {
                    ClassParams::Torpedo(p) => Some(p.default_depth),
                    _ => None,
                })
                .expect("torpedo kinds");
            let mut state = opensh_sim::SimState::new(1);
            let class = state.add_class(opensh_sim::UnitClass {
                name: fit.class_name.clone(),
                model: String::new(),
                params: ClassParams::Submarine(Default::default()),
            });
            state.weapons.register_fit(&fit.class_name.clone(), fit);
            let id = state.spawn(
                unit,
                opensh_sim::UnitKind::Submarine,
                opensh_sim::Side::Axis,
                class,
                true,
                opensh_sim::Body::default(),
            );
            assert_eq!(state.tdc.get(id).unwrap().depth, depth, "{label} {unit}");
        }
        println!("{label}: eject times (ms) {seen:?}");
        match label {
            "stock" | "gwx" => assert_eq!(seen.into_iter().collect::<Vec<_>>(), vec![1200]),
            // OAE gives some boats 1.271 s: the pack's value reaches the fit.
            "oae" => assert!(seen.contains(&1271), "{label}: {seen:?}"),
            _ => {}
        }
    }
}

/// Every boat class of every set has a mouth for each of its tubes from its model's tube
/// doors (`SubmarineParams::tube_mouths`): the bow tubes forward of midships (z < 0, z runs
/// aft), the stern tubes aft (`documentation/simulation/weapons/firing-and-runs.md`).
#[test]
#[ignore]
fn real_torpedoes_tube_mouths() {
    for (label, vfs) in data_sets() {
        let units: Vec<String> = vfs
            .files_in("data/Submarine")
            .into_iter()
            .filter(|e| e.extension() == "cfg")
            .filter_map(|e| {
                let mut parts = e.path.rsplit('/');
                let file = parts.next()?;
                let folder = parts.next()?;
                file[..file.len() - 4]
                    .eq_ignore_ascii_case(folder)
                    .then(|| folder.to_string())
            })
            .collect();
        let mut checked = 0;
        let mut missing = Vec::new();
        for unit in &units {
            let Ok(class) = opensh_sim::data::load_unit_class(&vfs, unit) else {
                continue;
            };
            let ClassParams::Submarine(p) = &class.params else {
                continue;
            };
            let Ok(mut fit) = load_submarine_fit(&vfs, unit, 1941) else {
                continue;
            };
            // As the mission does (`mission::add_class_with_fit`): a fit from the `.sim`
            // alone (the packs' VIIF transport) takes its stern tubes from the model.
            fit.split_by_model(&p.tube_mouths);
            let tubes = usize::from(fit.fore_tubes) + usize::from(fit.aft_tubes);
            if tubes == 0 {
                continue;
            }
            checked += 1;
            println!(
                "{label} {unit}: {}+{} tubes, mouths {:?}",
                fit.fore_tubes, fit.aft_tubes, p.tube_mouths
            );
            if p.tube_mouths.len() < tubes || p.tube_mouths[..tubes].iter().any(Option::is_none) {
                missing.push(unit.clone());
                continue;
            }
            if unit.eq_ignore_ascii_case("NSS_Uboat7f") {
                assert_eq!((fit.fore_tubes, fit.aft_tubes), (4, 1), "{label} {unit}");
            }
            for (k, m) in p.tube_mouths[..tubes].iter().enumerate() {
                let z = m.unwrap()[2];
                if k < usize::from(fit.fore_tubes) {
                    assert!(z < 0.0, "{label} {unit}: bow tube {k} at z {z}");
                } else {
                    assert!(z > 0.0, "{label} {unit}: stern tube {k} at z {z}");
                }
            }
        }
        println!("{label}: {checked} boats with tubes, without mouths {missing:?}");
        assert!(checked >= 8, "{label}: {checked}");
        assert!(
            missing.is_empty(),
            "{label}: tubes without mouths {missing:?}"
        );
    }
}
