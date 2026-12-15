//! Deck cargo (`documentation/simulation/missions.md`, "Deck cargo";
//! `notes/content/units/deck-cargo.md`): which cargo model a ship shows on deck.
//!
//! The mission gives each unit its `CargoExt` ([`crate::state::UnitInfo::cargo_ext`]), a
//! 0-based index into the data's `Sea/CargoDef.cfg`; the entry names the model (a library
//! root) and the dates it is shipped. A ship carries it when its model has deck-cargo
//! nodes (`Cargo_Parent_…`, [`opensh_assets::cargo`]); the choice is the mission's, so the
//! same mission puts the same cargo on the same ships whatever the seed. The data gives
//! the cargo no weight (no mass, no tonnage: the class's `Displacement` stays).

use std::collections::HashMap;
use std::sync::Arc;

use opensh_assets::cargo::{CargoDef, cargo_node_count};
use opensh_vfs::Vfs;

use crate::state::{SimState, UnitId, UnitKind};

/// [`equip_units`] for every unit of `state`.
pub fn equip(vfs: &Vfs, state: &mut SimState, date: u32) {
    let ids: Vec<UnitId> = state.ids().collect();
    equip_units(vfs, state, date, &ids);
}

/// Sets [`crate::state::UnitInfo::deck_cargo`] of the ships `ids` from their `CargoExt`
/// on `date` (`YYYYMMDD`): the cargo model when the entry has one in its dates and the
/// ship's model has deck-cargo nodes, else none.
pub fn equip_units(vfs: &Vfs, state: &mut SimState, date: u32, ids: &[UnitId]) {
    equip_units_with(vfs, None, state, date, ids);
}

/// [`equip_units`] with the cargo table `def` already read (a catalogue's,
/// [`crate::data::UnitCatalog::cargo_def`]); `None` reads it when a ship needs it.
pub fn equip_units_with(
    vfs: &Vfs,
    def: Option<&CargoDef>,
    state: &mut SimState,
    date: u32,
    ids: &[UnitId],
) {
    let wanted: Vec<(UnitId, i64)> = ids
        .iter()
        .filter_map(|&id| {
            let u = &state.units[id.index()];
            (u.kind == UnitKind::Ship)
                .then_some(u.cargo_ext)
                .flatten()
                .map(|c| (id, c))
        })
        .collect();
    if wanted.is_empty() {
        return;
    }
    let read;
    let def = match def {
        Some(d) => d,
        None => {
            read = CargoDef::load(vfs);
            &read
        }
    };
    // Per model: does it carry deck cargo (read once; shared with the unit's other readers).
    let mut carries: HashMap<String, bool> = HashMap::new();
    for (id, cargo_ext) in wanted {
        let link = def.link(cargo_ext, date);
        let model = &state.class_of(id).model;
        let has_nodes = link.is_some()
            && *carries.entry(model.clone()).or_insert_with(|| {
                opensh_assets::shared::unit_scene(vfs, model)
                    .is_ok_and(|scene| cargo_node_count(&scene) > 0)
            });
        state.units[id.index()].deck_cargo = link.filter(|_| has_nodes).map(Arc::from);
    }
}
