//! The slice's escort: its class from the data or a stand-in, and the escort scenario.

use super::*;

/// Class name of the slice escort (stock Flower-class corvette).
pub const SLICE_ESCORT_CLASS: &str = "COFlower";

/// A stand-in Flower-class corvette when the data cannot be loaded (unit catalogue
/// values, `notes/content/units/unit-folders.md`: 60.6 × 9.7 m, 950 t, 16 kt, `UnitType` 1).
pub fn stand_in_escort_class() -> UnitClass {
    let mut ship = ShipParams::default();
    ship.hull.length = 60.6;
    ship.hull.beam = 9.7;
    ship.hull.draught = 3.5;
    ship.mass = 950.0e3;
    ship.mast = Some(20.9);
    ship.propulsion.max_speed = 16.0 * KNOT;
    ship.unit_type = 1;
    UnitClass {
        name: SLICE_ESCORT_CLASS.into(),
        model: "data/Sea/NCO_Flower/NCO_Flower.dat".into(),
        params: ClassParams::Ship(ship),
    }
}

/// `UnitType` code of a corvette (`notes/content/units/unit-folders.md`, "Unit type codes").
pub(super) const CORVETTE: i32 = 1;

/// The slice escort's class from the data: [`SLICE_ESCORT_CLASS`]; in a data set without
/// that class id (OAE has the corvette as `COFlowerV2`) a corvette whose class id starts with
/// it, else the data set's first corvette by class id. `None` when the data has no corvette.
pub fn slice_escort_class(vfs: &Vfs) -> Option<UnitClass> {
    if let Ok(class) = crate::data::load_unit_class(vfs, SLICE_ESCORT_CLASS) {
        return Some(class);
    }
    let catalog = crate::data::UnitCatalog::build(vfs);
    let ships = catalog
        .entries()
        .iter()
        .filter(|e| e.kind == UnitKind::Ship);
    let prefix = SLICE_ESCORT_CLASS.to_lowercase();
    let (named, others): (Vec<_>, Vec<_>) =
        ships.partition(|e| e.class_name.to_lowercase().starts_with(&prefix));
    named.into_iter().chain(others).find_map(|e| {
        let class = crate::data::load_entry(vfs, e).ok()?;
        let ClassParams::Ship(ship) = &class.params else {
            return None;
        };
        (ship.unit_type == CORVETTE).then_some(class)
    })
}

/// The slice scenario (`mission::slice_scenario`: its units, realism, fits and crew) plus
/// a corvette escorting the merchant: 1500 m ahead of it on the same course and speed,
/// fitted for 1941-06-01 (stock: Type 123 hydrophone and Type 128 sonar, two racks, two
/// K-guns). The corvette is [`slice_escort_class`]'s.
pub fn slice_escort_scenario(vfs: &Vfs, seed: u64) -> Result<Scenario, MissionError> {
    let mut scenario = crate::mission::slice_units(vfs, seed)?;
    let state = &mut scenario.state;
    let class = slice_escort_class(vfs).unwrap_or_else(|| {
        tracing::warn!("no corvette in the data; the slice escort is a stand-in");
        stand_in_escort_class()
    });
    let class_id = state.add_class(class);
    let merchant = state
        .ids()
        .find(|&id| state.units[id.index()].kind == UnitKind::Ship)
        .ok_or_else(|| MissionError::Invalid("slice scenario has no merchant".into()))?;
    let mb = state.bodies[merchant.index()];
    let start = mb.position + mb.forward() * 1500.0;
    let escort = state.spawn(
        "Escort",
        UnitKind::Ship,
        Side::Allies,
        class_id,
        false,
        Body {
            position: start,
            ..mb
        },
    );
    let far = start + mb.forward() * 60_000.0;
    state.ai.set_route(
        escort,
        crate::ai::Route::new(vec![crate::ai::Waypoint::new(far, mb.speed)], mb.speed),
    );
    crate::mission::finish_scenario(
        vfs,
        state,
        crate::mission::SLICE_DATE,
        crate::mission::SLICE_CREW_RATING,
    );
    scenario.report.spawned += 1;
    Ok(scenario)
}
