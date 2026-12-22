//! Class numbers from the data and fitting the boats: the scenario's finish.

use super::*;

/// The cfg `Displacement` (tons) of a unit class, as the career counts it; `None` if the
/// class file or the key is missing.
pub fn class_displacement(vfs: &Vfs, catalog: &UnitCatalog, class: &str) -> Option<f64> {
    class_cfg_number(vfs, catalog, class, "Displacement").filter(|t| *t > 0.0)
}

/// A number of a unit class's cfg `[Unit]` section (`Displacement`, `RenownAwarded`);
/// `None` if the class file or the key is missing or not a finite number.
pub fn class_cfg_number(vfs: &Vfs, catalog: &UnitCatalog, class: &str, key: &str) -> Option<f64> {
    let entry = catalog.find(class)?;
    let bytes = vfs.read(&entry.cfg).ok()?;
    let ini = opensh_formats::ini::Ini::parse(&bytes, opensh_formats::ini::Comments::Inline);
    ini.get("Unit", key)
        .and_then(opensh_formats::ini::parse_f64_comma)
        .filter(|t| t.is_finite())
}

/// Gives the mission script the tonnage and renown of the state's classes it does not know
/// yet, up to the last one that is no torpedo: at the load, and of the ones that join later
/// (the campaign's traffic around a mission, a save's). A torpedo fired in play brings a
/// class without figures, so the list is the same before and after a load. Nothing without
/// a script.
pub(crate) fn script_class_figures(vfs: &Vfs, catalog: &UnitCatalog, state: &mut SimState) {
    let Some(script) = state.mission.as_mut() else {
        return;
    };
    let torpedo = |c: &UnitClass| matches!(c.params, ClassParams::Torpedo(_));
    let known = state.classes.iter().rposition(|c| !torpedo(c));
    let classes = &state.classes[..known.map_or(0, |last| last + 1)];
    for c in classes.iter().skip(script.class_tonnage.len()) {
        script
            .class_tonnage
            .push(class_displacement(vfs, catalog, &c.name));
    }
    for c in classes.iter().skip(script.class_renown.len()) {
        let renown = class_cfg_number(vfs, catalog, &c.name, "RenownAwarded");
        script.class_renown.push(renown.unwrap_or(0.0));
    }
}

/// The loading steps after spawning, shared by every scenario: the realism switches of
/// the data's `[Normal]` preset (`realism::RealismSettings`; stock values if the file is
/// missing), sensor and depth-charge fits for `date` (`YYYYMMDD`, `asw::equip`) and the
/// player's crew of the year of `date` (`crew::load_player_crew_for_date`; the mission's
/// `crew_rating` no longer picks it; a boat whose roster does not load sails without a
/// crew, with a warning).
pub fn finish_scenario(vfs: &Vfs, state: &mut SimState, date: u32, crew_rating: i64) {
    finish_scenario_with(vfs, state, date, crew_rating, Equipment::shared(vfs));
}

/// [`finish_scenario`] with the sensors' equipment tables and library read already.
pub fn finish_scenario_with(
    vfs: &Vfs,
    state: &mut SimState,
    date: u32,
    _crew_rating: i64,
    equipment: Equipment,
) {
    let settings = crate::realism::RealismSettings::load(vfs).unwrap_or_else(|e| {
        tracing::debug!(error = %e, "realism settings not loaded; stock presets");
        crate::realism::RealismSettings::default()
    });
    state.set_realism(settings.preset(crate::realism::Preset::Normal));
    crate::guns::equip(vfs, state, date);
    crate::asw::equip(vfs, state, date);
    // Before the sensors: the snorkel head's warning receiver needs the snorkel.
    let boats: Vec<UnitId> = state.ids().collect();
    crate::sensors::periscope::equip_snorkels(vfs, state, date, &boats);
    crate::sensors::library::equip_with(vfs, state, date, equipment);
    crate::air::equip(vfs, state, date);
    let ids: Vec<UnitId> = state.ids().collect();
    crate::weapons::dated::equip_units(vfs, state, date, &ids);
    crate::fire::equip(vfs, state);
    crate::damage::keel::equip(vfs, state);
    crate::collision::hull::equip(vfs, state);
    crate::hazards::equip(vfs, state);
    crate::deck_cargo::equip(vfs, state, date);
    if let Err(e) = crate::crew::load_player_crew_for_date(vfs, state, date) {
        tracing::warn!(error = %e, "player crew not loaded; the boat sails without a crew");
    }
}

/// Puts the rest of the chosen boat's fit on the player (after [`finish_scenario`]): the
/// electronics of its version, its tower's guns (`guns::fitted`) and an active sonar when
/// the fit holds one (as a career's boat, `documentation/campaign/careers/dockyard.md`, "Boat fit").
/// Fits the player's boat of a scenario built without a chosen boat (a campaign patrol
/// without a career) as a chosen one: its class's version ([`crate::fit::class_boat`]) with
/// the fit of `year` (tower, guns, electronics, the places at the guns). Nothing when the
/// class has no version in `Basic.cfg`. Several player boats (multiplayer seats) are each
/// fitted for their own class; [`SimState::fit`] is the first fitted boat's (one fit for
/// the state).
pub fn fit_class_boat(state: &mut SimState, basic: &opensh_formats::ini::Ini, year: i32) {
    let players: Vec<UnitId> = state.players().collect();
    let mut first = true;
    for id in players {
        let class = state.class_of(id).name.clone();
        let Some(boat) = crate::fit::class_boat(basic, &class) else {
            continue;
        };
        let Some(fit) = crate::fit::BoatFit::year_default(basic, boat, year) else {
            continue;
        };
        if first {
            state.fit = Some(fit.clone());
            first = false;
        }
        let p = PlayerBoat { class, boat, year };
        fit_boat(state, id, &p, basic, &fit);
    }
}

/// Takes the guns not allowed off every player boat (a naval academy course's boat, in
/// training and exam alike, the course's
/// `AcademyFit` says which stay): `deck` keeps the deck gun, `flak` the first that many
/// flak mounts. Call it after the mission has loaded.
pub fn retain_player_guns(state: &mut SimState, deck: bool, flak: usize) {
    let players: Vec<UnitId> = state.players().collect();
    for id in players {
        state.guns.retain_stations(id, deck, flak);
    }
}

/// Takes every torpedo off every player boat: tubes, reserves and deck containers (a naval
/// academy course without torpedoes). Call it after the mission has loaded.
pub fn remove_player_torpedoes(state: &mut SimState) {
    let players: Vec<UnitId> = state.players().collect();
    for id in players {
        state.weapons.remove_torpedoes(id);
    }
}

/// Fits every player boat as the chosen boat `p` ([`fit_boat`]).
pub(super) fn fit_chosen_boat(
    state: &mut SimState,
    p: &PlayerBoat,
    basic: &opensh_formats::ini::Ini,
    fit: &crate::fit::BoatFit,
) {
    let players: Vec<UnitId> = state.players().collect();
    for id in players {
        fit_boat(state, id, p, basic, fit);
    }
}

/// Fits player boat `id` as boat `p` with `fit`: the electronics of its version, its
/// tower's guns, the places at them and an active sonar when the fit holds one.
fn fit_boat(
    state: &mut SimState,
    id: UnitId,
    p: &PlayerBoat,
    basic: &opensh_formats::ini::Ini,
    fit: &crate::fit::BoatFit,
) {
    if let (Some(lib), Some(table)) = (
        state.sensors.electronics.clone(),
        state.sensors.equipment.clone(),
    ) {
        let names = table.resolve(fit, p.boat);
        crate::sensors::library::fit_unit(state, id, &lib, &names);
        crate::sensors::library::fit_with_tower(state, id, &lib, &table, p.boat);
    }
    let mounts = crate::guns::fitted::fit_player(state, id, basic, fit);
    crate::guns::fitted::fit_crew_places(state, id);
    if fit.has(crate::fit::Slot::Sonar) {
        let hydrophone = state.sensors.acoustic.hydrophone(id).cloned();
        state.sensors.acoustic.set_sets(
            id,
            hydrophone,
            Some(crate::sensors::acoustic::AcousticSet::boat_sonar()),
        );
    }
    tracing::info!(
        class = p.class,
        boat = ?p.boat,
        year = p.year,
        mounts,
        "mission: the chosen boat fitted"
    );
}

/// The torpedo fit (tubes and load) of a submarine class in `year`; `None` with a warning
/// if it cannot be loaded (the boat then has no tubes).
pub fn submarine_fit(vfs: &Vfs, class_name: &str, year: i32) -> Option<SubmarineFit> {
    weapons::load_submarine_fit(vfs, class_name, year)
        .inspect_err(|e| {
            tracing::warn!(class = class_name, error = %e, "submarine fit not loaded; no tubes");
        })
        .ok()
}

/// Adds a class to the state; for a submarine first registers its torpedo fit from
/// `load_fit`, so that boats spawned with it get their tubes.
pub(crate) fn add_class_with_fit(
    state: &mut SimState,
    class: UnitClass,
    load_fit: &mut impl FnMut(&str) -> Option<SubmarineFit>,
) -> ClassId {
    if matches!(class.params, ClassParams::Submarine(_))
        && let Some(mut fit) = load_fit(&class.name)
    {
        if let ClassParams::Submarine(sub) = &class.params {
            fit.split_by_model(&sub.tube_mouths);
        }
        state.weapons.register_fit(&class.name, fit);
    }
    state.add_class(class)
}

#[cfg(test)]
mod academy_tests {
    use super::*;
    use crate::guns::GunParams;
    use crate::state::Side;
    use std::sync::Arc;

    fn boat() -> (SimState, UnitId) {
        let mut state = SimState::new(1);
        let class = state.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(Default::default()),
        });
        let id = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            class,
            true,
            Body::default(),
        );
        state.guns.set_mounts(
            id,
            vec![
                Arc::new(GunParams::stand_in_deck_gun()),
                Arc::new(GunParams::stand_in_flak()),
            ],
        );
        (state, id)
    }

    #[test]
    fn each_course_keeps_its_guns() {
        let kept = |deck, flak| {
            let (mut state, id) = boat();
            retain_player_guns(&mut state, deck, flak);
            state.guns.mounts(id).len()
        };
        assert_eq!(kept(false, 0), 0);
        assert_eq!(kept(true, 0), 1);
        assert_eq!(kept(false, 1), 1);
        assert_eq!(kept(true, usize::MAX), 2);
        let (mut state, id) = boat();
        retain_player_guns(&mut state, false, 1);
        assert_eq!(
            state.guns.mounts(id)[0].station,
            crate::guns::GunStation::Flak
        );
    }
}
