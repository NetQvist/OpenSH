//! AI submarines fitted for their own date: a unit whose `CfgDate` falls in another year
//! than the scenario carries its class's tubes and default load of that year
//! (`documentation/simulation/missions.md`, "Fit date"; the class's fit registered at the
//! first spawn is the scenario year's).

use std::collections::HashMap;

use opensh_vfs::Vfs;

use super::{Launcher, SubmarineFit, WeaponsState, load_submarine_fit};
use crate::state::{ClassParams, SimState, UnitId};

/// The year of a `YYYYMMDD` date.
fn year_of(date: u32) -> i32 {
    i32::try_from(date / 10_000).unwrap_or(0)
}

/// Refits every AI submarine of `ids` whose fit date ([`SimState::fit_date`]) lies in
/// another year than `date` (`YYYYMMDD`) with its class's fit of that year; each class and
/// year is read once. A fit that does not load leaves the scenario year's (a warning).
pub fn equip_units(vfs: &Vfs, state: &mut SimState, date: u32, ids: &[UnitId]) {
    let dated: Vec<UnitId> = ids
        .iter()
        .copied()
        .filter(|&id| year_of(state.fit_date(id, date)) != year_of(date))
        .collect();
    refit_units(vfs, state, date, &dated);
}

/// Gives every AI submarine of `ids` its class's fit of the year of its fit date, whatever
/// fit it has (each class and year is read once; a fit that does not load changes nothing,
/// with a warning).
pub(crate) fn refit_units(vfs: &Vfs, state: &mut SimState, date: u32, ids: &[UnitId]) {
    let mut fits: HashMap<(String, i32), Option<SubmarineFit>> = HashMap::new();
    for &id in ids {
        let info = &state.units[id.index()];
        if info.player || !matches!(state.class_of(id).params, ClassParams::Submarine(_)) {
            continue;
        }
        let year = year_of(state.fit_date(id, date));
        let class = state.class_of(id).name.clone();
        let fit = fits
            .entry((class.to_ascii_lowercase(), year))
            .or_insert_with(|| {
                let mut fit = load_submarine_fit(vfs, &class, year)
                    .inspect_err(|e| {
                        tracing::warn!(%class, year, error = %e, "dated submarine fit not loaded");
                    })
                    .ok()?;
                if let ClassParams::Submarine(sub) = &state.class_of(id).params {
                    fit.split_by_model(&sub.tube_mouths);
                }
                Some(fit)
            });
        if let Some(fit) = fit.as_ref() {
            state.weapons.refit(id, fit);
        }
    }
}

impl WeaponsState {
    /// Gives unit `id` the tubes and load of `fit` (a unit with no row yet: nothing).
    pub fn refit(&mut self, id: UnitId, fit: &SubmarineFit) {
        let factor = self.config.reload_factor;
        if let Some(row) = self.launchers.get_mut(id.index()) {
            *row = Some(Launcher::new(fit, factor));
        }
    }
}
