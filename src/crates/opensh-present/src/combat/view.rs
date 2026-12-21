//! Capturing what the game needs of the simulation's guns and aircraft.

use super::*;

/// The bore of a gun (m) from its library name (`88mm…`, `20mm…`, `4inch…`, `2cm…`), else by
/// role.
pub fn calibre_of(gun: &GunParams) -> f32 {
    let name = gun.name.to_ascii_lowercase();
    let bytes = name.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric()) {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            let value: f32 = name[start..i].parse().unwrap_or(0.0);
            let rest = &name[i..];
            let metres = if rest.starts_with("mm") {
                value / 1000.0
            } else if rest.starts_with("cm") {
                value / 100.0
            } else if rest.starts_with("in") {
                value * 0.0254
            } else {
                0.0
            };
            if (0.005..0.5).contains(&metres) {
                return metres;
            }
        }
        i += 1;
    }
    match gun.role {
        GunRole::Surface => SURFACE_CALIBRE,
        GunRole::AntiAircraft => AA_CALIBRE,
    }
}

/// The bore of a land site's gun (m): its own, else as [`calibre_of`] by its name and role.
fn site_calibre(gun: &opensh_sim::land::SiteGun) -> f32 {
    gun.calibre.map_or_else(
        || {
            calibre_of(&GunParams {
                name: gun.name.clone(),
                role: if gun.anti_aircraft {
                    GunRole::AntiAircraft
                } else {
                    GunRole::Surface
                },
                ..GunParams::stand_in_flak()
            })
        },
        |c| c as f32,
    )
}

impl CombatView {
    /// Captures the tables of `state`; `events` are the events published with it (the bore
    /// of each gun that fired).
    pub fn capture(state: &SimState, events: &[SimEvent]) -> Self {
        let player = state.player();
        let mount = |id: UnitId, m: u8| state.guns.mounts(id).get(usize::from(m));
        let shells = state.guns.shells.iter().map(|s| {
            let gun = mount(s.shooter, s.mount).map(|m| m.gun.clone());
            let light = gun
                .as_ref()
                .is_some_and(|g| g.role == GunRole::AntiAircraft);
            let seed = mix(u64::from(s.shooter.0) << 8 | u64::from(s.mount), s.fired.0);
            ShellView {
                shooter: Shooter::Unit(s.shooter),
                mount: s.mount,
                origin: s.origin,
                end: s.end,
                fired: s.fired.seconds(),
                impact: s.impact.seconds(),
                calibre: gun.as_deref().map_or(AA_CALIBRE, calibre_of),
                tracer: light && seed.is_multiple_of(TRACER_EVERY),
            }
        });
        // The land sites' rounds: from the site's guns to where they fall.
        let site_gun = |site: u32, gun: u8| {
            state
                .land
                .sites
                .get(site as usize)
                .and_then(|s| s.guns.get(usize::from(gun)))
        };
        let land_shells = state.land.shells.iter().map(|s| {
            let gun = site_gun(s.site, s.gun);
            let light = gun.is_some_and(|g| g.anti_aircraft);
            let seed = mix(
                (1 << 40 | u64::from(s.site)) << 8 | u64::from(s.gun),
                s.fired.0,
            );
            let origin = state
                .land
                .sites
                .get(s.site as usize)
                .map_or(s.end, |site| site.position);
            ShellView {
                shooter: Shooter::Site(s.site),
                mount: s.gun,
                origin,
                end: s.end,
                fired: s.fired.seconds(),
                impact: s.impact.seconds(),
                calibre: gun.map_or(SURFACE_CALIBRE, site_calibre),
                tracer: light && seed.is_multiple_of(TRACER_EVERY),
            }
        });
        let shells = shells.chain(land_shells).collect();
        let stores = state
            .air
            .stores_in_air()
            .iter()
            .map(|s| StoreView {
                position: s.position,
                velocity: s.velocity,
                bomb: s.params.contact_fuse,
                name: s.params.name.clone(),
            })
            .collect();
        let calibres = events
            .iter()
            .filter_map(|e| match e.kind {
                SimEventKind::GunFired { unit, mount: m, .. } => {
                    mount(unit, m).map(|g| ((Shooter::Unit(unit), m), calibre_of(&g.gun)))
                }
                SimEventKind::LandGunFired { site, gun, .. } => {
                    site_gun(site, gun).map(|g| ((Shooter::Site(site), gun), site_calibre(g)))
                }
                _ => None,
            })
            .collect();
        let mut gun_reports: Vec<((UnitId, u8), opensh_player::guns::GunReport)> = Vec::new();
        for e in events {
            if let SimEventKind::GunFired { unit, mount: m, .. } = e.kind
                && !gun_reports.iter().any(|(k, _)| *k == (unit, m))
                && let Some(g) = mount(unit, m)
            {
                gun_reports.push((
                    (unit, m),
                    opensh_player::guns::GunReport {
                        effect: g.gun.muzzle_effect.clone(),
                        calibre: calibre_of(&g.gun),
                    },
                ));
            }
        }
        Self {
            stations: player.map_or_else(Vec::new, |p| guns::station_views(state, p)),
            guns_too_rough: player.is_some_and(|p| guns::guns_too_rough(state, p)),
            crew: state.guns.crew,
            shells,
            stores,
            aircraft: state.air.views(),
            mount_targets: mount_targets(state),
            site_mounts: site_mounts(state),
            searchlights: opensh_sim::searchlight::beams(state),
            calibres,
            gun_reports,
            attack: player.and_then(|p| opensh_sim::tdc::plot::attack_plot(state, p)),
            flares: state
                .asw
                .flares()
                .iter()
                .filter(|f| f.until > state.tick)
                .map(|f| FlareView {
                    position: f.position,
                    left: f.until.seconds() - state.tick.seconds(),
                })
                .collect(),
        }
    }

    /// The view of an aircraft.
    pub fn aircraft(&self, id: UnitId) -> Option<&AircraftView> {
        self.aircraft.iter().find(|a| a.id == id)
    }
}
