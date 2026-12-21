//! The land layer's units as sites for the simulation (`opensh_sim::land`): every land
//! unit of a streamed group but the bases becomes a [`LandSiteSpec`] at its mission-frame
//! position with its heading; the simulation makes those with guns or a searchlight
//! defences (coastal bunkers, AA platforms, searchlights; *data*: their `.eqp` and the
//! class) and the rest structures (houses, a village, lighthouses: drawn and hittable).

use glam::DVec3;
use opensh_core::coords::WorldPos;
use opensh_sim::land::LandSiteSpec;
use opensh_sim::state::Side;

use crate::layers::UnitKind;
use crate::spawn::SpawnGroup;

use super::pack_key;

/// The sim's side of a campaign side code (1 Allies, 2 Axis, else neutral).
pub fn sim_side(code: i64) -> Side {
    match code {
        1 => Side::Allies,
        2 => Side::Axis,
        _ => Side::Neutral,
    }
}

/// The land units of `group` as sites in the mission frame of `origin` (the sim's
/// `mission_origin`), tagged with the group's [`pack_key`]. Air bases (`Type` 406) and naval
/// bases (407) are left out: they have no guns and the air patrols use the bases.
pub fn site_specs(group: &SpawnGroup, origin: WorldPos) -> Vec<LandSiteSpec> {
    let tag = pack_key(group.key);
    group
        .units
        .iter()
        .filter(|u| u.kind == UnitKind::Land && !matches!(u.type_code, 406 | 407))
        .map(|u| {
            let d = origin.delta_to(u.position);
            LandSiteSpec {
                name: u.name.clone(),
                class: u.class.clone(),
                side: sim_side(u.side),
                country: (!u.origin.is_empty()).then(|| u.origin.clone()),
                position: DVec3::new(d.x, 0.0, d.z),
                heading: u.heading_deg.to_radians().rem_euclid(std::f64::consts::TAU),
                crew_rating: u.crew_rating,
                loadout: u.loadout.clone(),
                group: tag,
            }
        })
        .collect()
}
