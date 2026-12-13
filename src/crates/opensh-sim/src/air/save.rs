//! Save of the air table (`[sim air]`): per unit the aircraft row (mode, attack phase,
//! route and the waypoint flown for, search square, height, speed, fuel, damage, the
//! stores still aboard, radar and its tracks, base, target and datum, the run in
//! progress, attack count), the stores falling through the air and the homing torpedoes
//! in the water.
//!
//! Left out: the aircraft's parameter record (`Row::params`, shared data made by the
//! rebuild), the scenario date, the libraries and the air bases (set from the data when
//! the scenario is built; nothing changes them during play).

use glam::DVec3;
use opensh_save::persist::{join, load_option_with, load_slice, save_option, save_slice};
use opensh_save::{DocSection, Persist, SaveError, persist_enum, persist_struct};

use super::data::{RadarSet, StoreParams};
use super::homing::HomingRun;
use super::{
    AirMode, AirRoute, AirState, AirWaypoint, AttackPhase, FallingStore, RadarTrack, Row, Run,
};
use crate::asw::data::DepthChargeParams;
use crate::guns::data::AmmoDamage;
use crate::state::UnitId;
use crate::time::Tick;

persist_enum!(AirMode {
    Patrol,
    Attack,
    Return,
    Landed,
    Down
});
persist_enum!(AttackPhase {
    Approach,
    Run,
    Breakaway
});
persist_struct!(AirWaypoint {
    position,
    speed,
    jump
});
persist_struct!(AirRoute {
    waypoints,
    remove_at_end
});
persist_struct!(RadarTrack {
    target,
    progress,
    held,
    last_seen
});
persist_struct!(Run {
    released,
    stick,
    along_error,
    cross_error,
    next
});
persist_struct!(RadarSet {
    name,
    max_range,
    min_surface
});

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
            name: String::new(),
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
        }
    }
}

/// A store: its names, the embedded charge and the damage record, all by field.
impl Persist for StoreParams {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        self.name.save(s, &k("name"));
        let c = &self.charge;
        c.name.save(s, &k("charge.name"));
        c.fall_speed.save(s, &k("charge.fall_speed"));
        c.default_depth.save(s, &k("charge.default_depth"));
        c.depth_precision.save(s, &k("charge.depth_precision"));
        c.explosion_range.save(s, &k("charge.explosion_range"));
        c.impulse.save(s, &k("charge.impulse"));
        save_damage(s, &k("charge.damage"), &c.damage);
        self.contact_fuse.save(s, &k("contact_fuse"));
        let damage = self.damage.as_ref().map(damage_array);
        save_option(s, &k("damage"), &damage);
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        self.name.load(s, &k("name"))?;
        let c: &mut DepthChargeParams = &mut self.charge;
        c.name.load(s, &k("charge.name"))?;
        c.fall_speed.load(s, &k("charge.fall_speed"))?;
        c.default_depth.load(s, &k("charge.default_depth"))?;
        c.depth_precision.load(s, &k("charge.depth_precision"))?;
        c.explosion_range.load(s, &k("charge.explosion_range"))?;
        c.impulse.load(s, &k("charge.impulse"))?;
        load_damage(s, &k("charge.damage"), &mut c.damage)?;
        self.contact_fuse.load(s, &k("contact_fuse"))?;
        let mut damage: Option<[f64; 5]> = None;
        damage.load(s, &k("damage"))?;
        self.damage = damage.map(array_damage);
        Ok(())
    }
}

fn damage_array(d: &AmmoDamage) -> [f64; 5] {
    [
        d.min_effect,
        d.max_effect,
        d.penetration,
        d.min_radius,
        d.max_radius,
    ]
}

fn array_damage(a: [f64; 5]) -> AmmoDamage {
    AmmoDamage {
        min_effect: a[0],
        max_effect: a[1],
        penetration: a[2],
        min_radius: a[3],
        max_radius: a[4],
    }
}

fn save_damage(s: &mut DocSection, key: &str, d: &AmmoDamage) {
    damage_array(d).save(s, key);
}

fn load_damage(s: &DocSection, key: &str, d: &mut AmmoDamage) -> Result<(), SaveError> {
    let mut a = damage_array(d);
    a.load(s, key)?;
    *d = array_damage(a);
    Ok(())
}

persist_struct!(FallingStore {
    aircraft,
    position,
    velocity,
    params
});

impl Persist for Row {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        self.aircraft.save(s, &k("aircraft"));
        self.started.save(s, &k("started"));
        self.mode.save(s, &k("mode"));
        self.phase.save(s, &k("phase"));
        self.route.save(s, &k("route"));
        self.next.save(s, &k("next"));
        self.search.save(s, &k("search"));
        self.height.save(s, &k("height"));
        self.speed.save(s, &k("speed"));
        self.fuel.save(s, &k("fuel"));
        self.damage.save(s, &k("damage"));
        self.hit_points.save(s, &k("hit_points"));
        save_slice(s, &k("stores"), &self.stores);
        save_option(s, &k("radar"), &self.radar);
        self.radar_tracks.save(s, &k("radar_tracks"));
        self.base.save(s, &k("base"));
        save_option(s, &k("target"), &self.target);
        self.datum.save(s, &k("datum"));
        self.datum_velocity.save(s, &k("datum_velocity"));
        self.datum_at.save(s, &k("datum_at"));
        self.shallow_at.save(s, &k("shallow_at"));
        self.announced.save(s, &k("announced"));
        self.run.save(s, &k("run"));
        self.attacks.save(s, &k("attacks"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        self.aircraft.load(s, &k("aircraft"))?;
        self.started.load(s, &k("started"))?;
        self.mode.load(s, &k("mode"))?;
        self.phase.load(s, &k("phase"))?;
        self.route.load(s, &k("route"))?;
        self.next.load(s, &k("next"))?;
        self.search.load(s, &k("search"))?;
        self.height.load(s, &k("height"))?;
        self.speed.load(s, &k("speed"))?;
        self.fuel.load(s, &k("fuel"))?;
        self.damage.load(s, &k("damage"))?;
        self.hit_points.load(s, &k("hit_points"))?;
        self.stores.load(s, &k("stores"))?;
        load_option_with(s, &k("radar"), &mut self.radar, RadarSet::default)?;
        self.radar_tracks.load(s, &k("radar_tracks"))?;
        self.base.load(s, &k("base"))?;
        load_option_with(s, &k("target"), &mut self.target, || UnitId(0))?;
        self.datum.load(s, &k("datum"))?;
        self.datum_velocity.load(s, &k("datum_velocity"))?;
        self.datum_at.load(s, &k("datum_at"))?;
        self.shallow_at.load(s, &k("shallow_at"))?;
        self.announced.load(s, &k("announced"))?;
        self.run.load(s, &k("run"))?;
        self.attacks.load(s, &k("attacks"))
    }
}

persist_struct!(HomingRun {
    aircraft,
    target,
    position,
    until,
});

impl Persist for AirState {
    fn save(&self, s: &mut DocSection, key: &str) {
        save_slice(s, &join(key, "rows"), &self.rows);
        self.stores.save(s, &join(key, "stores"));
        self.homing.save(s, &join(key, "homing"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        load_slice(s, &join(key, "rows"), &mut self.rows)?;
        self.stores.load(s, &join(key, "stores"))?;
        // Saves before the homing torpedoes have none.
        if s.get(&join(&join(key, "homing"), "n")).is_some() {
            self.homing.load(s, &join(key, "homing"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::round_trip;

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
                cross_error: 3.25,
                next: 0.6,
            };
            r.attacks = 2;
        }
        a.stores.push(FallingStore {
            aircraft: UnitId(1),
            position: DVec3::new(1.0, 90.0, 3.0),
            velocity: DVec3::new(50.0, -4.0, 0.1),
            params: StoreParams::stock_air_depth_charge(),
        });
        let mut b = AirState::default();
        b.rows.push(Row::default());
        b.rows.push(Row::default());
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b.rows[1].stores, a.rows[1].stores);
        assert_eq!(b.stores, a.stores);
    }
}
