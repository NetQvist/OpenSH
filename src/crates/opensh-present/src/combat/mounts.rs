//! Every unit's and land site's gun mounts and their targets.

use super::*;

/// A simulation gun mount and its target (every unit's mounts, in mount order), captured
/// with the combat view ([`CombatView`]).
#[derive(Debug, Clone, PartialEq)]
pub struct MountTarget {
    /// The unit carrying it.
    pub unit: UnitId,
    /// The gun (its name matches the model's turret; its range table gives the elevation).
    pub gun: Arc<GunParams>,
    /// The unit it is laid on, if any.
    pub target: Option<UnitId>,
    /// The mount is wrecked (its health is nil: a ship's mount shot to pieces, a boat's
    /// station whose equipment is destroyed or not working): the world draws the gun's
    /// wreck model in its place.
    pub wrecked: bool,
    /// Where a ship's mount stands and the bearings and elevations it may fire at (the
    /// simulation's, `opensh_sim::guns::limits`): the drawn gun keeps to them as the
    /// simulation's does.
    pub limits: Option<Arc<opensh_sim::guns::limits::MountLimits>>,
}

/// Every unit's mounts with their targets.
pub fn mount_targets(state: &SimState) -> Vec<MountTarget> {
    state
        .ids()
        .flat_map(|id| {
            state
                .guns
                .mounts(id)
                .iter()
                .enumerate()
                .map(move |(mi, m)| MountTarget {
                    unit: id,
                    gun: m.gun.clone(),
                    target: m.target(),
                    wrecked: opensh_sim::guns::mount_health(state, id, mi) <= 0.0,
                    limits: m.limits.clone(),
                })
        })
        .collect()
}

/// A land site's gun and its target (every site's guns, in gun order), captured with the
/// combat view: the simulation keeps a site's guns by name only, so the gun is the
/// library's of that name (a stand-in of its role and name without one).
#[derive(Debug, Clone, PartialEq)]
pub struct SiteMount {
    /// The site (index in `LandState::sites`).
    pub site: u32,
    /// The gun (its name matches the model's turret; its range table gives the elevation).
    pub gun: Arc<GunParams>,
    /// The boat it fires at, if any.
    pub target: Option<UnitId>,
}

/// Every land site's guns with their targets (the site's).
pub fn site_mounts(state: &SimState) -> Vec<SiteMount> {
    let lib = state.guns.library.as_deref();
    state
        .land
        .active()
        .flat_map(|(i, s)| {
            let target = s.target.filter(|_| s.in_action()).map(UnitId);
            s.guns.iter().map(move |g| {
                let gun = lib
                    .and_then(|l| l.guns.get(&g.name.to_ascii_lowercase()))
                    .cloned()
                    .unwrap_or_else(|| {
                        let stand_in = if g.anti_aircraft {
                            GunParams::stand_in_flak()
                        } else {
                            GunParams::stand_in_deck_gun()
                        };
                        Arc::new(GunParams {
                            name: g.name.clone(),
                            role: if g.anti_aircraft {
                                GunRole::AntiAircraft
                            } else {
                                GunRole::Surface
                            },
                            ..stand_in
                        })
                    });
                SiteMount {
                    site: i as u32,
                    gun,
                    target,
                }
            })
        })
        .collect()
}
