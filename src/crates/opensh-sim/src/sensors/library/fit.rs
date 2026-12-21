//! Fitting the units' electronics at load and on refit.

use super::*;

/// Loads the libraries and fits the player's boat for `date` (`YYYYMMDD`) from its boat
/// fit: [`SimState::fit`] when the game set one (a career patrol: the purchases), else the
/// boat's default for the year (`BoatFit::year_default`), which then becomes
/// [`SimState::fit`]. Also reads the data set's radar
/// and warning constants. A boat the tables do not know gets nothing. Call once after
/// building a scenario (`mission::finish_scenario`); after the fit changes call
/// [`refit`].
pub fn equip(vfs: &Vfs, state: &mut SimState, date: u32) {
    equip_with(vfs, state, date, Equipment::shared(vfs));
}

/// [`equip`] with the tables and library read already.
pub fn equip_with(vfs: &Vfs, state: &mut SimState, date: u32, equipment: Equipment) {
    let Equipment { basic, table, lib } = equipment;
    state.sensors.warning.date = date;
    state.sensors.radar.family = super::super::radar::RadarFamily::load(vfs);
    state.sensors.warning.family = super::super::warning::WarningFamily::load(vfs, &lib);
    let year = (date / 10_000) as i32;
    for id in state.ids() {
        if !state.units[id.index()].player {
            continue;
        }
        let class = state.class_of(id);
        if !matches!(class.params, ClassParams::Submarine(_)) {
            continue;
        }
        let Some(boat) = table.boat_of_class(&class.name) else {
            tracing::debug!(class = class.name, "no equipment table for the boat");
            continue;
        };
        let fit = match &state.fit {
            Some(f) => f.clone(),
            None => match BoatFit::year_default(&basic, boat, year) {
                // The year's default becomes the boat's fit, so every reader of
                // fitted equipment (the snorkel's orders) follows the data's dates.
                Some(f) => {
                    state.fit = Some(f.clone());
                    f
                }
                None => BoatFit::default(),
            },
        };
        let names = table.resolve(&fit, boat);
        fit_unit(state, id, &lib, &names);
        fit_with_tower(state, id, &lib, &table, boat);
    }
    state.sensors.electronics = Some(std::sync::Arc::new(lib));
    state.sensors.equipment = Some(std::sync::Arc::new(table));
}

/// Fits the player's boat again from [`SimState::fit`] (after a purchase or a load), with
/// the libraries [`equip`] read; nothing before [`equip`].
pub fn refit(state: &mut SimState) {
    let (Some(lib), Some(table), Some(fit)) = (
        state.sensors.electronics.clone(),
        state.sensors.equipment.clone(),
        state.fit.clone(),
    ) else {
        return;
    };
    for id in state.ids() {
        if !state.units[id.index()].player {
            continue;
        }
        let Some(boat) = table.boat_of_class(&state.class_of(id).name) else {
            continue;
        };
        let names = table.resolve(&fit, boat);
        fit_unit(state, id, &lib, &names);
        fit_with_tower(state, id, &lib, &table, boat);
    }
}

/// What comes with the boat's tower and snorkel beside the bought sets: the snorkel
/// head's warning receiver when the boat has a snorkel and its table offers one by the
/// date ([`EquipmentTable::snorkel_receiver`]), and, where the data set keeps a fixed
/// forward radar beside a rotating one (`Tuning::fixed_front_radar`: OAE with its optional
/// tower mod laid over the data), the newest fixed forward set of the boat's table by the
/// date (not revolving, not all round).
pub fn fit_with_tower(
    state: &mut SimState,
    id: UnitId,
    lib: &ElectronicsLibrary,
    table: &EquipmentTable,
    boat: Boat,
) {
    let date = state.sensors.warning.date;
    let snorkel = state
        .snorkel_fitted(id)
        .then(|| table.snorkel_receiver(boat, date))
        .flatten()
        .and_then(|n| lib.set(n))
        .filter(|s| s.kind == SetKind::Warning)
        .cloned();
    state.sensors.warning.set_snorkel_receiver(id, snorkel);
    let rotating = state.sensors.radar.radar(id).is_some_and(|s| s.revolving);
    let front = (state.tuning.fixed_front_radar && rotating)
        .then(|| {
            table
                .radars_by_date(boat, date)
                .into_iter()
                .filter_map(|n| lib.set(n))
                .find(|s| s.kind == SetKind::Radar && !s.revolving && !s.all_round())
                .cloned()
        })
        .flatten();
    state.sensors.radar.set_front_radar(id, front);
}

/// Fits a unit with the named sets (unknown names fit nothing, logged); the radar is
/// switched off, the warning receiver on, the decoys fully stocked.
pub fn fit_unit(state: &mut SimState, id: UnitId, lib: &ElectronicsLibrary, fit: &ElectronicsFit) {
    let find = |name: &Option<String>, kind: SetKind| {
        let n = name.as_deref()?;
        match lib.set(n) {
            Some(s) if s.kind == kind => Some(s.clone()),
            Some(s) => {
                // GWX lists its FuMO 391 (a warning receiver by `SensorType`) under both.
                tracing::debug!(set = n, kind = ?s.kind, "set of another kind; fitted as it is");
                None
            }
            None => {
                tracing::debug!(set = n, "set not in the library");
                None
            }
        }
    };
    let radar = find(&fit.radar, SetKind::Radar);
    // A set listed as a radar that the data makes a warning receiver works as one.
    let warning = find(&fit.warning, SetKind::Warning).or_else(|| {
        fit.radar
            .as_deref()
            .and_then(|n| lib.set(n))
            .filter(|s| s.kind == SetKind::Warning)
            .cloned()
    });
    let decoy = fit.decoy.as_deref().and_then(|n| lib.decoy(n)).cloned();
    state.sensors.radar.set_radar(id, radar);
    state.sensors.warning.set_receiver(id, warning);
    state.sensors.decoys.set_launcher(id, decoy);
}
