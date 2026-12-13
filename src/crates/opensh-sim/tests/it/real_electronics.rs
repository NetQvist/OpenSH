//! Real-data group `real_electronics`: the boats' radars and warning receivers, the decoy
//! types, the enemy radars' bands, which boat carries what by date, and detection ranges
//! per the data, in every data set. Run: `OPENSH_DATA=../assets/stock
//! OPENSH_DATA_OAE=../assets/oae OPENSH_DATA_GWX=../assets/gwx cargo test -p opensh-sim
//! --release --test real_electronics -- --ignored --nocapture`.

use opensh_formats::ini::{Comments, Ini};
use opensh_sim::data::UnitCatalog;
use opensh_sim::fit::BoatFit;
use opensh_sim::sensors::library::{self, ElectronicsLibrary, EquipmentTable, SetKind};
use opensh_sim::sensors::radar::{RadarFamily, radar_range};
use opensh_sim::sensors::warning::{Band, receiver_bands};
use opensh_sim::{Body, Side, SimState, UnitKind};
use opensh_testkit::par_sets;
use opensh_vfs::Vfs;

fn basic(vfs: &Vfs) -> Ini {
    Ini::parse(
        &vfs.read(library::BASIC_CFG).expect("Basic.cfg"),
        Comments::Inline,
    )
}

#[test]
#[ignore]
fn real_electronics_library() {
    par_sets(|label, vfs| {
        let table = EquipmentTable::load(vfs);
        let mut lib = ElectronicsLibrary::load(vfs);
        lib.resolve_missing(vfs, &table.names());
        let radars: Vec<_> = lib.sets().filter(|s| s.kind == SetKind::Radar).collect();
        let warnings: Vec<_> = lib.sets().filter(|s| s.kind == SetKind::Warning).collect();
        let list = |v: &[&library::ElectronicSet]| {
            v.iter()
                .map(|s| {
                    format!(
                        "{} {:.0} m{}{}",
                        s.name,
                        s.max_range,
                        if s.revolving { " rot" } else { "" },
                        if s.all_round() { "" } else { " fixed" }
                    )
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let decoys: Vec<String> = lib
            .decoys()
            .map(|d| {
                format!(
                    "{} {:.0} min {:.0} m² ×{}",
                    d.name,
                    d.life / 60.0,
                    d.surface,
                    d.count
                )
            })
            .collect();
        let unresolved: Vec<String> = table
            .names()
            .into_iter()
            .filter(|n| lib.set(n).is_none() && lib.decoy(n).is_none())
            .collect();
        println!(
            "{label}: radars [{}]; receivers [{}]; decoys [{}]; table names not in a library: {unresolved:?}",
            list(&radars),
            list(&warnings),
            decoys.join(", ")
        );
        // Every set: four or more radars, the four stock receivers, five decoys of 5 to 15
        // minutes.
        assert!(radars.len() >= 4, "{label}");
        for n in ["FuMB1Metox", "FuMB7Naxos", "FuMB10Borkum", "FuMB26Tunis"] {
            assert_eq!(
                lib.set(n).map(|s| s.kind),
                Some(SetKind::Warning),
                "{label} {n}"
            );
        }
        assert_eq!(lib.decoys().count(), 5, "{label}");
        let lives: Vec<f64> = lib.decoys().map(|d| d.life).collect();
        assert_eq!(lives, vec![300.0, 450.0, 600.0, 750.0, 900.0], "{label}");
        assert!(lib.decoys().all(|d| d.noise == 0.0 && d.count == 10));
        // The fixed forward array covers ±20° of the bow.
        let gema = lib.set("FuMO29GEMA").expect("GEMA");
        assert!(!gema.all_round());
        assert!(gema.covers(19f64.to_radians()) && !gema.covers(25f64.to_radians()));
        // Stock: every name of the tables is in the library.
        if label == "stock" {
            assert!(unresolved.is_empty(), "{unresolved:?}");
            assert_eq!(lib.set("FuMB1Metox").unwrap().max_range, 4000.0);
            assert_eq!(lib.set("FuMB7Naxos").unwrap().max_range, 7500.0);
        }
        // The packs' FuMB 37 snorkel sets come from their other library files: OAE all
        // three (its second sensor file), GWX only the VII's (its snorkel equipment file);
        // no GWX library file holds the IX sets its table names.
        if label != "stock" {
            let fumb37 = lib.set("FuMB37_7").expect("FuMB37_7");
            assert_eq!((fumb37.kind, fumb37.max_range), (SetKind::Warning, 7250.0));
        }
        match label {
            "oae" => assert!(unresolved.is_empty(), "{unresolved:?}"),
            "gwx" => assert_eq!(unresolved, ["FuMB37_9", "FuMB37_92"]),
            _ => {}
        }
        // Enemy radars: bands by the data's smallest echo.
        let mut bands = [0usize; 3];
        for name in [
            "Type286",
            "Type290",
            "Type271",
            "Type273",
            "Type277",
            "Type268",
            "TypeSC",
            "TypeSG",
            "TypeSS",
            "ASVMarkI",
            "ASVMarkII",
            "ASVMarkIII",
            "ASVMarkVI",
            "ASVMarkVII",
        ] {
            let set = lib
                .enemy_radar(name)
                .unwrap_or_else(|| panic!("{label} {name}"));
            bands[Band::of_enemy_set(set) as usize] += 1;
        }
        println!("{label}: enemy radars by band (metre, 10 cm, 3 cm): {bands:?}");
        assert_eq!(bands, [5, 6, 3], "{label}");
        for (n, b) in [
            ("ASVMarkII", Band::Metre),
            ("ASVMarkIII", Band::TenCentimetre),
        ] {
            assert_eq!(Band::of_enemy_set(lib.enemy_radar(n).unwrap()), b);
        }
        assert!(receiver_bands("FuMB1Metox") == vec![Band::Metre]);
    });
}

#[test]
#[ignore]
fn real_electronics_fits_by_boat_and_date() {
    par_sets(|label, vfs| {
        let ini = basic(vfs);
        let table = EquipmentTable::parse(&ini);
        let viic = table.boat_of_class("SSTypeVIIC").expect("VIIC");
        let mut lines = Vec::new();
        for (t, versions) in table.boats.iter().enumerate() {
            for (v, name) in versions.iter().enumerate() {
                let row: Vec<String> = (1939..=1945)
                    .filter_map(|y| {
                        let fit = BoatFit::year_default(&ini, (t, v), y)?;
                        let n = table.resolve(&fit, (t, v));
                        Some(format!(
                            "{y}: {}/{}/{}",
                            n.radar.as_deref().unwrap_or("-"),
                            n.warning.as_deref().unwrap_or("-"),
                            n.decoy.as_deref().unwrap_or("-")
                        ))
                    })
                    .collect();
                if !row.is_empty() {
                    lines.push(format!("{label} {name}: {}", row.join("; ")));
                }
            }
        }
        println!("{}", lines.join("\n"));
        let at = |y| table.resolve(&BoatFit::year_default(&ini, viic, y).unwrap(), viic);
        // No set before 1943 in stock and OAE (GWX fits the VIIC's radar in 1942).
        assert_eq!(at(1941).warning, None, "{label}");
        assert_eq!(at(1941).decoy, None, "{label}");
        let f43 = at(1943);
        assert_eq!(f43.radar.as_deref(), Some("FuMO29GEMA"), "{label}");
        assert_eq!(f43.warning.as_deref(), Some("FuMB1Metox"), "{label}");
        assert_eq!(f43.decoy.as_deref(), Some("BoldType1"), "{label}");
        // 1945: Naxos in stock (string 1282), the packs list 1282 as Borkum / Naxos by
        // their own order.
        assert!(at(1945).warning.is_some(), "{label}");
        // The purchase tables: the first radar from February 1942 for VII and IX.
        let gema = table
            .items
            .iter()
            .find(|i| i.name_id == 1275)
            .expect("item 1275");
        assert_eq!(gema.available, (1942, 2));
        assert_eq!(gema.name_for(viic), Some("FuMO29GEMA"));
    });
}

#[test]
#[ignore]
fn real_electronics_detection_ranges() {
    par_sets(|label, vfs| {
        let lib = ElectronicsLibrary::load(vfs);
        let family = RadarFamily::load(vfs);
        // Echoes (m²): a 78 m merchant side on (mast 20 m: 78 × 8), a surfaced VIIC
        // (67 × 2.5), a periscope head 0.1.
        let mut lines = Vec::new();
        for s in lib.sets().filter(|s| s.kind == SetKind::Radar) {
            let r = |a: f64| radar_range(s, &family, a, 0.0, 1.0);
            lines.push(format!(
                "{label} {}: merchant {:.0} m, boat {:.0} m, periscope {:.0} m",
                s.name,
                r(624.0),
                r(167.5),
                r(0.1)
            ));
            // Ships and boats are seen at the full range of every set.
            assert!((r(624.0) - s.max_range * family.range_factor).abs() < 1.0);
        }
        println!("{}", lines.join("\n"));
    });
}

#[test]
#[ignore]
fn real_electronics_equip_fits_the_player() {
    par_sets(|label, vfs| {
        let catalog = UnitCatalog::build(vfs);
        let Some(entry) = catalog
            .entries()
            .iter()
            .find(|e| e.class_name.eq_ignore_ascii_case("SSTypeVIIC"))
        else {
            panic!("{label}: no VIIC class");
        };
        let class = catalog.load(vfs, &entry.class_name).expect("VIIC loads");
        let mut state = SimState::new(1);
        let c = state.add_class(class);
        let boat = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            c,
            true,
            Body::default(),
        );
        library::equip(vfs, &mut state, 19_430_601);
        let radar = state.sensors.radar.radar(boat).map(|s| s.name.clone());
        let rwr = state.sensors.warning.receiver(boat).map(|s| s.name.clone());
        let decoy = state.sensors.decoys.launcher(boat).map(|d| d.name.clone());
        println!("{label} VIIC June 1943: {radar:?} {rwr:?} {decoy:?}");
        assert_eq!(radar.as_deref(), Some("FuMO29GEMA"));
        assert_eq!(rwr.as_deref(), Some("FuMB1Metox"));
        assert_eq!(decoy.as_deref(), Some("BoldType1"));
        assert_eq!(state.sensors.decoys.left(boat), 10);
        // The career's fit wins: no radar bought, a later receiver.
        let mut fit = BoatFit::year_default(&basic(vfs), (1, 1), 1943).unwrap();
        fit.set(opensh_sim::fit::Slot::Radar, None);
        fit.set(opensh_sim::fit::Slot::RadarWarningReceiver, Some(1283));
        state.fit = Some(fit);
        library::refit(&mut state);
        assert!(state.sensors.radar.radar(boat).is_none());
        assert_eq!(
            state
                .sensors
                .warning
                .receiver(boat)
                .map(|s| s.name.as_str()),
            Some("FuMB26Tunis"),
            "{label}"
        );
    });
}
