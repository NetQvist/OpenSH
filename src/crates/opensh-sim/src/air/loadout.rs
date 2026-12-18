//! Equipping aircraft: stores and radar sets by date from the data.

use super::*;

/// The stores of the loadout `wanted` (the mission's `Loadout`), else of the class's
/// anti-submarine loadout.
pub(super) fn stores_of(
    p: &AircraftParams,
    lib: Option<&AirLibrary>,
    wanted: Option<&str>,
) -> Vec<StoreParams> {
    if let Some(w) = wanted
        && p.loadout_named(w).is_none()
    {
        tracing::debug!(
            loadout = w,
            "mission loadout not in the class; anti-submarine loadout used"
        );
    }
    p.loadout_for(wanted).map_or_else(Vec::new, |l| {
        l.stores
            .iter()
            .map(|s| match lib {
                Some(lib) => lib.store(s),
                None => StoreParams {
                    name: s.clone(),
                    contact_fuse: !s.to_ascii_lowercase().contains("depthcharge"),
                    ..StoreParams::stock_air_depth_charge()
                },
            })
            .collect()
    })
}

pub(super) fn radar_of(
    p: &AircraftParams,
    lib: Option<&AirLibrary>,
    date: u32,
) -> Option<RadarSet> {
    let link = if date == 0 {
        p.radars.first().map(|r| r.link.as_str())
    } else {
        p.radar_on(date)
    }?;
    lib.and_then(|l| l.radar(link))
        .or_else(|| data::stock_radar(link))
}

/// Loads the store and radar libraries and fits every aircraft for `date` (`YYYYMMDD`):
/// the stores of the mission's `Loadout` ([`crate::state::UnitInfo::loadout`]) when the
/// class has that loadout, else of its anti-submarine loadout.
pub fn equip(vfs: &Vfs, state: &mut SimState, date: u32) {
    let ids: Vec<UnitId> = state.ids().collect();
    equip_units(vfs, state, date, &ids);
}

/// [`equip`] for some units (groups added later); the libraries are loaded once.
pub fn equip_units(vfs: &Vfs, state: &mut SimState, date: u32, ids: &[UnitId]) {
    if state.air.library.is_none() {
        let guns = state
            .guns
            .library
            .clone()
            .unwrap_or_else(|| crate::guns::data::GunLibrary::shared(vfs));
        state.air.library = Some(AirLibrary::shared(vfs, &guns));
    }
    state.air.date = date;
    let lib = state.air.library.clone();
    let guns = state.guns.library.clone();
    for &id in ids {
        let ClassParams::Aircraft(p) = &state.class_of(id).params else {
            continue;
        };
        let fit_date = state.fit_date(id, date);
        let wanted = state.units[id.index()].loadout.as_deref();
        let eqp = opensh_vfs::sibling_of(&state.class_of(id).model, "dat", "eqp")
            .and_then(|path| vfs.read(&path).ok());
        let mut stores = match (p.loadout_for(wanted), lib.as_deref(), eqp.as_deref()) {
            // The loadout's bombs and charges on the fit's date, from the bomb and the
            // underwing pylons (OAE dates both; its rockets fire as guns, `guns`).
            (Some(l), Some(lib), Some(eqp)) => {
                let is_gun = |link: &str| guns.as_deref().is_some_and(|g| g.is_gun(link));
                data::store_links(eqp, &l.name, Some(fit_date))
                    .iter()
                    .filter(|link| data::is_store_link(link, lib, is_gun))
                    .map(|link| lib.store(link))
                    .collect()
            }
            _ => stores_of(p, lib.as_deref(), wanted),
        };
        // The loadout's aerial torpedoes on the fit's date (`T` pylons): a rack the gun
        // library mounts (GWX's `AiR_torp_rack`) is a gun the aircraft's gunnery fires
        // (`guns`), not a store; any other (GWX's `AirTorpedo`) is a bomb-type store, let go
        // and falling as a bomb (twoteam/behaviour_spec_two_team.md 11.5 (A?, as read)).
        if let (Some(l), Some(lib)) = (p.loadout_for(wanted), lib.as_deref())
            && !l.torpedoes.is_empty()
        {
            let links = eqp.as_deref().map_or_else(
                || l.torpedoes.clone(),
                |b| data::torpedo_links(b, &l.name, Some(fit_date)),
            );
            let is_gun = |link: &str| guns.as_deref().is_some_and(|g| g.is_gun(link));
            stores.extend(
                links
                    .iter()
                    .filter(|t| !is_gun(t))
                    .map(|t| lib.torpedo_store(t, &l.name)),
            );
        }
        let radar = radar_of(p, lib.as_deref(), fit_date);
        if let Some(r) = state.air.rows.get_mut(id.index()) {
            r.stores = stores;
            r.radar = radar;
        }
    }
}
