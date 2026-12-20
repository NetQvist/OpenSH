//! Save of the air table (`sim.air`): per unit the aircraft row (mode, attack phase,
//! route and the waypoint flown for, search square, height, speed, fuel, damage (the pool
//! and per part), the
//! stores still aboard, radar and its tracks, base, target and datum, the run in
//! progress, attack count), the stores falling through the air and the homing torpedoes
//! in the water, the air bases and the date of the latest fit (a campaign patrol adds the
//! bases of the groups that stream in and fits them for the day they come,
//! `mission::spawn_group`, which the rebuild does not repeat).
//!
//! Left out: the aircraft's parameter record (`Row::params`, shared data made by the
//! rebuild) and the libraries.

use glam::DVec3;

use super::data::{RadarSet, StoreParams};
use super::torpedo::TorpedoRun;
use super::{AirWaypoint, FallingStore, RadarTrack};
use crate::guns::data::AmmoDamage;
use crate::state::UnitId;
use crate::time::Tick;

impl Default for AirWaypoint {
    fn default() -> Self {
        Self {
            position: DVec3::ZERO,
            speed: None,
            jump: None,
        }
    }
}

impl Default for RadarTrack {
    fn default() -> Self {
        Self {
            target: UnitId(0),
            progress: 0.0,
            held: false,
            last_seen: Tick(0),
        }
    }
}

impl Default for RadarSet {
    fn default() -> Self {
        Self {
            name: "".into(),
            max_range: 0.0,
            min_surface: 0.0,
        }
    }
}

impl Default for StoreParams {
    fn default() -> Self {
        Self::stock_air_depth_charge()
    }
}

impl Default for FallingStore {
    fn default() -> Self {
        Self {
            aircraft: UnitId(0),
            position: DVec3::ZERO,
            velocity: DVec3::ZERO,
            params: StoreParams::default(),
            target: None,
            aim: 0.0,
        }
    }
}

/// The record a loaded torpedo starts from (overwritten by the saved one).
const STOCK_DAMAGE: AmmoDamage = super::data::STOCK_AIR_DEPTH_CHARGE_DAMAGE;

impl Default for TorpedoRun {
    fn default() -> Self {
        Self {
            aircraft: UnitId(0),
            target: None,
            position: DVec3::ZERO,
            heading: 0.0,
            left: 0.0,
            damage: STOCK_DAMAGE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::homing::HomingRun;
    use super::super::*;
    #[allow(unused_imports)]
    use super::*;
    use crate::save::round_trip;

    fn array_damage(a: [f64; 5]) -> AmmoDamage {
        AmmoDamage {
            min_effect: a[0],
            max_effect: a[1],
            penetration: a[2],
            min_radius: a[3],
            max_radius: a[4],
        }
    }

    #[test]
    fn air_state_round_trips() {
        let mut a = AirState::default();
        for _ in 0..2 {
            a.rows.push(Row::default());
        }
        {
            let r = &mut a.rows[1];
            r.aircraft = true;
            r.started = true;
            r.mode = AirMode::Attack;
            r.phase = AttackPhase::Run;
            r.route = AirRoute {
                waypoints: vec![AirWaypoint {
                    position: DVec3::new(1.0, 300.0, 2.0),
                    speed: Some(55.5),
                    jump: Some(crate::ai::Jump {
                        to: 0,
                        probability: 30,
                    }),
                }],
                remove_at_end: true,
            };
            r.search = Some((DVec3::new(9.0, 0.0, 8.0), 3, 0.123_456_789));
            r.fuel = 123_456.789_012;
            r.damage = 0.4;
            r.hit_points = 3.0;
            r.parts = vec![0.25, 0.0, 4.5];
            r.stores = vec![StoreParams::stock_air_depth_charge(); 3];
            r.stores[1].contact_fuse = true;
            r.stores[1].damage = Some(array_damage([1.0, 2.0, 3.0, 4.0, 5.0]));
            r.radar = Some(RadarSet {
                name: "radar".into(),
                max_range: 9000.0,
                min_surface: 1.5,
            });
            r.radar_tracks = vec![RadarTrack {
                target: UnitId(0),
                progress: 0.37,
                held: true,
                last_seen: Tick(44),
            }];
            r.target = Some(UnitId(0));
            r.datum_at = Tick(12);
            r.run = Run {
                released: 1,
                stick: 4,
                along_error: -7.5,
                next: 0.6,
            };
            r.attacks = 2;
            r.leave_height = Some(1_500.0);
            r.elevator = -0.123_456_789;
        }
        a.stores.push(FallingStore {
            aircraft: UnitId(1),
            position: DVec3::new(1.0, 90.0, 3.0),
            velocity: DVec3::new(50.0, -4.0, 0.1),
            params: StoreParams::stock_air_depth_charge(),
            target: Some(UnitId(0)),
            aim: 1.25,
        });
        let mut torpedo = StoreParams::stock_air_depth_charge();
        torpedo.torpedo = Some(super::super::data::AirTorpedo {
            damage: array_damage([100.0, 200.0, 15.0, 0.5, 20.0]),
            homing: true,
            range: 4389.0,
        });
        a.rows[1].stores.push(torpedo);
        a.torpedoes.push(TorpedoRun {
            aircraft: UnitId(1),
            target: Some(UnitId(0)),
            position: DVec3::new(10.0, -3.0, 20.0),
            heading: 0.75,
            left: 1234.5,
            damage: array_damage([120.0, 180.0, 100.0, 3.0, 7.0]),
        });
        a.homing.push(HomingRun {
            aircraft: UnitId(1),
            target: UnitId(0),
            position: DVec3::new(1.0, -10.0, 2.0),
            until: Tick(99),
            charge: Some(2100.5),
        });
        a.bases
            .push((crate::state::Side::Allies, DVec3::new(-5.0e5, 0.0, 2.0e5)));
        a.date = 19_400_902;
        let mut b = AirState::default();
        b.rows.push(Row::default());
        b.rows.push(Row::default());
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b.rows[1].stores, a.rows[1].stores);
        assert_eq!(b.stores, a.stores);
        assert_eq!(b.torpedoes, a.torpedoes);
        assert_eq!(b.homing, a.homing);
        assert_eq!(b.bases, a.bases);
        assert_eq!(b.date, a.date);
        // The dive's elevator comes back as it was (a save made in a dive resumes it).
        assert_eq!(b.rows[1].elevator, a.rows[1].elevator);
    }
}
