//! Save of the land sites (`sim.land`): every site added so far (removed ones too, so
//! indices stay stable) with its guns' next-round times, counts and target, its model,
//! footprint, strength and damage, and the rounds in flight. Nothing is left out: the
//! sites come from the campaign's streaming, not from the rebuild.

#[cfg(test)]
mod tests {
    use super::super::*;
    #[allow(unused_imports)]
    use super::*;
    use crate::state::Side;
    use crate::time::Tick;
    use glam::DVec3;

    #[test]
    fn land_round_trip() {
        let a = LandState {
            sites: vec![LandSite {
                name: "BR Medium Coastal Defense#1".into(),
                class: "CDBunkerMedium".into(),
                kind: SiteKind::Structure,
                side: Side::Allies,
                country: Some("British".into()),
                position: DVec3::new(1.5, 15.0, -2.25),
                heading: 2.5,
                skill: 0.8,
                guns: vec![SiteGun {
                    name: "8InchDoubleT".into(),
                    anti_aircraft: true,
                    max_range: 15_000.0,
                    interval: 3.3,
                    muzzle_speed: 800.0,
                    calibre: Some(0.203),
                    damage: [0.5, 2.0, 9.0, 0.3, 0.5],
                    volley: 2,
                    next: Tick(77),
                    fired: 13,
                    traverse: [350.0, 190.0],
                    elevation: [-10.0, 90.0],
                    windows: vec![350.0, 190.0, -10.0, 90.0],
                    aim: vec![1000.0, 2.0, 4000.0, 9.5],
                }],
                group: 9,
                active: false,
                fired: 4,
                hits: 1,
                target: Some(3),
                sight: 8000.0,
                model: "data/Land/X/X.dat".into(),
                size: [11.5, 13.8],
                strength: SiteStrength {
                    hit_points: 120.0,
                    armour: Some(25.0),
                    multiplier: 1.5,
                    ..SiteStrength::default()
                },
                damage: 40.25,
                destroyed: true,
                loadout: Some("40mm Quadruple".into()),
            }],
            shells: vec![LandShell {
                site: 0,
                gun: 1,
                fired: Tick(80),
                target: Some(3),
                impact: Tick(99),
                hit: true,
                end: DVec3::new(3.0, 0.0, 4.0),
                effect: 120.5,
                damage: crate::guns::AmmoDamage {
                    min_effect: 0.5,
                    max_effect: 2.0,
                    penetration: 50.0,
                    min_radius: 0.3,
                    max_radius: 1.5,
                },
                local: DVec3::new(-3.5, 2.75, 0.0),
            }],
        };
        let mut b = LandState::default();
        assert_eq!(crate::save::round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b.sites, a.sites);
        assert_eq!(b.shells, a.shells);
    }
}
