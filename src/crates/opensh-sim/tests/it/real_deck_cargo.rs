//! Deck cargo from the missions (`#[ignore]`; group `real_deck_cargo`;
//! `documentation/simulation/missions.md`, "Deck cargo"): the packs' C3 freighters of a
//! convoy mission carry the cargo their `CargoExt` names, the same whatever the seed; no
//! stock ship has deck-cargo nodes, so no stock ship carries any.
//!
//! Run: `cargo test -p opensh-sim --release --test it real_deck_cargo -- --ignored
//! --nocapture` with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set.

use opensh_sim::data::UnitCatalog;
use opensh_sim::mission::load_mission_with;
use opensh_testkit::par_sets;

/// A convoy mission in all three sets (stock: no deck-cargo nodes).
const STOCK_CONVOY: &str = "data/SingleMissions/English/Happy Times/happy times.mis";
/// A GWX convoy with two C3 freighters, `CargoExt` 1 (freight containers) and 7 (trucks).
const GWX_CONVOY: &str =
    "data/SingleMissions/English/Russian Convoy (GWX)/Russian Convoy (GWX).mis";

/// (class, deck cargo) of every unit carrying cargo, in unit order.
fn carried(
    vfs: &opensh_vfs::Vfs,
    catalog: &UnitCatalog,
    path: &str,
    seed: u64,
) -> Vec<(String, String)> {
    let s = load_mission_with(vfs, catalog, path, seed).expect("the mission loads");
    s.state
        .ids()
        .filter_map(|id| {
            let u = &s.state.units[id.index()];
            let cargo = u.deck_cargo.as_deref()?;
            Some((s.state.class_of(id).name.clone(), cargo.to_string()))
        })
        .collect()
}

#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_deck_cargo_missions() {
    par_sets(|label, vfs| {
        let catalog = UnitCatalog::build(vfs);
        let stock = carried(vfs, &catalog, STOCK_CONVOY, 1);
        println!("{label}: {STOCK_CONVOY}: {stock:?}");
        if label == "stock" {
            assert!(stock.is_empty(), "no stock model has deck-cargo nodes");
        }
        if label != "gwx" {
            return;
        }
        let a = carried(vfs, &catalog, GWX_CONVOY, 1);
        let b = carried(vfs, &catalog, GWX_CONVOY, 77);
        println!("{label}: {GWX_CONVOY}: {a:?}");
        assert_eq!(a, b, "the mission chooses the cargo, not the seed");
        assert_eq!(
            a,
            vec![
                ("C3Cargo".to_string(), "Container".to_string()),
                ("C3Cargo".to_string(), "Truck".to_string()),
            ]
        );
    });
}
