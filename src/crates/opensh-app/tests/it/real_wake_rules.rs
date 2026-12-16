//! Real-data tests for the units' wake strips and bow spray windows
//! (`opensh_fxdata::wake_strip`, `opensh_fxdata::ship_spray`; `notes/formats/val.md`, `ShipWake`,
//! "Units"): every strip of a unit with its node, the boats' tower strips (the awash trail
//! and a feather per periscope) and the data's speed windows. Ignored by default; run with
//! `cargo test -p opensh-app --test it real_wake_rules:: -- --ignored --nocapture`.

use std::path::PathBuf;

use opensh_fxdata::wake_strip::{self, WakeData};
use opensh_vfs::Vfs;

/// The root an environment variable names (relative roots against `src/`).
fn root(var: &str) -> Option<PathBuf> {
    opensh_testkit::data_root(var)
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
#[ignore]
fn real_wake_rules_boat_and_merchant_strips() {
    let Some(root) = root("OPENSH_DATA") else {
        eprintln!("skipped: OPENSH_DATA not set");
        return;
    };
    let vfs = Vfs::new([root]).expect("data root readable");
    let boat = wake_strip::read_unit(&vfs, "data/Submarine/NSS_Uboat7c/NSS_Uboat7c.dat");
    for s in &boat {
        println!(
            "VIIC {:?} at {:?}: {:?} s, start {:?}, height {:?}, fade {:?}, opacity {:?}, {:?}",
            s.node,
            s.position,
            s.total_time,
            s.start,
            s.height,
            s.fade,
            s.opacity_speeds,
            s.texture
        );
    }
    // The hull's own strip: the surfaced trail, laid with its waterline node at the sea.
    let hull: Vec<&WakeData> = boat
        .iter()
        .filter(|s| !s.on_mast() && s.lays_at(0.0))
        .collect();
    assert_eq!(hull.len(), 1, "{boat:#?}");
    let h = hull[0];
    assert_eq!(h.total_time, Some(30.0));
    assert!(close(h.start.unwrap()[0], 0.9));
    assert_eq!(h.height, Some([-0.45, 0.15]));
    assert_eq!(h.opacity_speeds, Some([0.01, 0.5]));
    assert_eq!(h.layers.map(|l| l.fps), [12.0, 9.0, 10.0, 11.0]);
    let strip = h.hull_strip().unwrap();
    assert!(close(strip.half_width, 9.0) && close(strip.opacity.unwrap()[1], 5.0));
    // The foam's scroll against the speed (`Speed[]`): none at rest, the full scroll at
    // the table's top (1.5, 15 m/s); every layer drawn.
    println!("VIIC hull scroll rows {:?}", h.scroll_rows);
    let foam = strip.foam;
    assert_eq!(foam.rows, 3, "{:?}", h.scroll_rows);
    assert_eq!(foam.scroll_share(0.0), 0.0);
    assert_eq!(foam.scroll_share(15.0), 1.0);
    assert!(foam.scroll_share(5.0) > 0.0 && foam.scroll_share(5.0) < 1.0);
    assert_eq!(foam.shown, [true; 4]);
    // Not at periscope depth (the reference 7.5 m down).
    assert!(!h.lays_at(7.5));
    // The tower (the last of the `.eqp`'s base set): its main strip laid only below the
    // sea (awash), and a feather on each periscope.
    let awash: Vec<&WakeData> = boat
        .iter()
        .filter(|s| !s.on_mast() && !s.lays_at(0.0))
        .collect();
    assert_eq!(awash.len(), 1, "{boat:#?}");
    let a = awash[0];
    assert_eq!(a.total_time, Some(10.0));
    assert!(close(a.start.unwrap()[0], 0.6));
    assert!(close(a.height.unwrap()[0], 0.19));
    assert_eq!(a.fade, Some([0.9, 0.1]));
    assert_eq!(a.texture.as_deref(), Some("siaj.tga"));
    assert_eq!(a.layers.map(|l| l.fps), [10.0, 7.0, 8.0, 9.0]);
    assert!(a.lays_at(4.0) && !a.lays_at(7.5));
    let masts: Vec<&WakeData> = boat.iter().filter(|s| s.on_mast()).collect();
    assert_eq!(masts.len(), 2, "{boat:#?}");
    for m in masts {
        assert_eq!(m.total_time, Some(5.0));
        assert!(close(m.start.unwrap()[0], 0.1));
        assert_eq!(m.layers.map(|l| l.shown), [true, true, false, false]);
        assert_eq!(m.strip_foam().shown, [true, true, false, false]);
    }
    // Every strip's node at the waterline of the assembled boat.
    assert!(boat.iter().all(|s| s.position.unwrap().y.abs() < 0.2));
    // The foam frames from the data: twelve named.
    assert_eq!(h.foam.len(), 12);
    assert_eq!(h.foam[0].to_ascii_lowercase(), "foam01.tga");

    // A medium merchant: one strip, 120 s, ±2.8, full from 0.27.
    let ship = wake_strip::read_unit(&vfs, "data/Sea/NKC3/NKC3.dat");
    assert_eq!(ship.len(), 1, "{ship:#?}");
    let m = &ship[0];
    assert_eq!(m.total_time, Some(120.0));
    assert!(close(m.start.unwrap()[0], 2.8));
    assert_eq!(m.texture.as_deref(), Some("siaj_nave.tga"));
    assert!(close(m.opacity_speeds.unwrap()[1], 0.27));
    assert!(m.lays_at(0.0));

    // The bow spray windows: the boat's thrown pair from 0.2 to 0.5 (2 to 5 m/s), weak
    // below the top (`MinParameters`); the tower's own generator only awash.
    let gens = opensh_fxdata::ship_spray::read(&vfs, "data/Submarine/NSS_Uboat7c/NSS_Uboat7c.dat");
    let bow = opensh_fxdata::ship_spray::bow_spray(&gens).expect("a bow");
    assert_eq!(bow.speed_window, Some([0.2, 0.5]));
    let render = bow.to_render(30.0);
    assert!(close(render.speeds.unwrap()[0], 2.0) && close(render.speeds.unwrap()[1], 5.0));
    println!("VIIC bow spray low-speed scales {:?}", bow.low_scale);
    assert!(bow.low_scale.is_some());
    let tower = opensh_fxdata::ship_spray::read(&vfs, "data/Objects/Turm7c_1_hd.dat");
    assert_eq!(tower.len(), 1);
    assert_eq!(tower[0].height_window, Some([-0.58, -0.18]));
    assert_eq!(tower[0].speed_window, Some([0.18, 0.5]));
    assert_eq!(tower[0].low_scale, Some([0.2, 0.5, 0.8]));

    // The game's foam: a hull strip's twelve frames and its layers.
    let foam = opensh_app::foam::load(&vfs);
    assert_eq!(foam.frames.len(), 12);
    let layers = foam.layers.expect("layers");
    assert_eq!(layers.rate, [12.0, 9.0, 10.0, 11.0]);
    assert_eq!(layers.size, [2.0, 2.5, 1.5, 3.0]);
}

/// Every boat of each set with a tower (or its own tower nodes) has a hull strip laid at the
/// sea, and every strip falls in one role (hull, awash or mast).
#[test]
#[ignore]
fn real_wake_rules_boats_have_their_roles() {
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some(root) = root(var) else {
            eprintln!("skipped: {var} not set");
            continue;
        };
        let vfs = Vfs::new([root]).expect("data root readable");
        let (mut boats, mut awash, mut masts) = (0, 0, 0);
        for e in vfs.files_with_extension("dat") {
            let lower = e.path.to_ascii_lowercase();
            if !lower.starts_with("data/submarine/") {
                continue;
            }
            let strips = wake_strip::read_unit(&vfs, &e.path);
            if strips.is_empty() {
                continue;
            }
            boats += 1;
            assert!(
                strips.iter().any(|s| !s.on_mast() && s.lays_at(0.0)),
                "{var} {}: no hull strip {strips:#?}",
                e.path
            );
            awash += usize::from(strips.iter().any(|s| !s.on_mast() && !s.lays_at(0.0)));
            masts += strips.iter().filter(|s| s.on_mast()).count();
            // A mast's strip is laid only below the sea (a raised mast at depth).
            for s in strips.iter().filter(|s| s.on_mast()) {
                assert!(!s.lays_at(-0.5), "{var} {}: {s:?}", e.path);
            }
        }
        println!(
            "{var}: {boats} boats with strips, {awash} with an awash strip, {masts} mast strips"
        );
        assert!(boats > 0 && awash > 0 && masts > 0, "{var}");
    }
}
