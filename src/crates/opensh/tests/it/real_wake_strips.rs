//! Wake strips of classes first seen mid-mission (`#[ignore]`, `OPENSH_DATA`): a ship class
//! that had no unit at the start gets its data strip when its first unit spawns
//! (`effects::HullStrips`, `EffectsTracker::stream_hull_strips`;
//! `documentation/rendering/effects/wakes.md`).

use opensh::effects::hull_strips;
use opensh::session::{load_scenario, open_vfs};
use opensh_sim::data::UnitCatalog;
use opensh_sim::state::ClassParams;
use opensh_sim::{Body, Side, Snapshot, UnitKind};
use opensh_testkit::stock_root;

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_a_class_spawned_mid_mission_gets_its_data_strip() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(&[root]).unwrap();
    let path = vfs
        .files_in("data/NavalAcademy")
        .into_iter()
        .map(|e| e.path.clone())
        .find(|p| p.ends_with("Navigation.mis"))
        .expect("the navigation course");
    let mut state = load_scenario(&vfs, Some(&path), "strips", 1).unwrap().state;
    let mut strips = hull_strips(&vfs, &state);
    // A ship class with a strip in its data and no unit in the mission.
    let catalog = UnitCatalog::build(&vfs);
    let class = catalog
        .entries()
        .iter()
        .filter(|e| e.kind == UnitKind::Ship)
        .filter(|e| !state.classes.iter().any(|c| c.name == e.class_name))
        .filter_map(|e| opensh_sim::data::load_entry(&vfs, e).ok())
        .find(|c| opensh_app::wake_strip::read(&vfs, &c.model).is_some())
        .expect("a ship class with a wake strip");
    let ClassParams::Ship(p) = &class.params else {
        panic!("a ship");
    };
    let want = opensh_app::wake_strip::read(&vfs, &class.model)
        .and_then(|w| w.hull_strip(p.propulsion.max_speed as f32))
        .expect("its strip");
    // The viewer's flank speed (the `.cfg`'s) for the same model.
    let cfg = opensh_app::wake_strip::cfg_flank_speed(&vfs, &class.model);
    println!("flank: sim {} m/s, cfg {cfg:?}", p.propulsion.max_speed);
    assert!(cfg.is_some_and(|v| v > 0.0), "the .cfg's MaxSpeed");
    let name = class.name.clone();
    assert_eq!(strips.get(&name), None, "not read before its unit");
    let id = state.add_class(class);
    state.spawn(
        "late ship",
        UnitKind::Ship,
        Side::Allies,
        id,
        false,
        Body::default(),
    );
    let snap = Snapshot::capture(&state);
    strips.read(
        &vfs,
        snap.units.iter().map(|u| (&*u.class, u.kind, &*u.model)),
    );
    println!("{name}: {want:?}");
    assert_eq!(strips.get(&name), Some(want));
}
