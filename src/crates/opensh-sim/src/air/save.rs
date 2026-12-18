//! Save of the air table (`[sim air]`): per unit the aircraft row (mode, attack phase,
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
use opensh_save::persist::{join, load_slice, load_vec_with, save_option, save_slice};
use opensh_save::{DocSection, Persist, SaveError, persist_enum, persist_struct};

use super::data::{RadarSet, StoreParams};
use super::homing::HomingRun;
use super::torpedo::TorpedoRun;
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
        save_damage_array(s, &k("charge.damage"), &c.damage);
        self.contact_fuse.save(s, &k("contact_fuse"));
        let damage = self.damage.as_ref().map(damage_array);
        save_option(s, &k("damage"), &damage);
        if let Some(t) = &self.torpedo {
            save_damage_array(s, &k("torpedo.damage"), &t.damage);
            t.homing.save(s, &k("torpedo.homing"));
            t.range.save(s, &k("torpedo.range"));
        }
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
        load_damage_array(s, &k("charge.damage"), &mut c.damage)?;
        self.contact_fuse.load(s, &k("contact_fuse"))?;
        let mut damage: Option<[f64; 5]> = None;
        damage.load(s, &k("damage"))?;
        self.damage = damage.map(array_damage);
        // Stores saved before the aircraft torpedoes are none.
        self.torpedo = None;
        if s.get(&k("torpedo.range")).is_some() {
            let mut t = super::data::AirTorpedo {
                damage: STOCK_DAMAGE,
                homing: false,
                range: 0.0,
            };
            load_damage_array(s, &k("torpedo.damage"), &mut t.damage)?;
            t.homing.load(s, &k("torpedo.homing"))?;
            t.range.load(s, &k("torpedo.range"))?;
            self.torpedo = Some(t);
        }
        Ok(())
    }
}

/// The record a loaded torpedo starts from (overwritten by the saved one).
const STOCK_DAMAGE: AmmoDamage = super::data::STOCK_AIR_DEPTH_CHARGE_DAMAGE;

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

/// A store's damage record as five numbers under `key.0` … `key.4` (the air table's own
/// form; the other tables save it by field, `AmmoDamage`'s `Persist`).
fn save_damage_array(s: &mut DocSection, key: &str, d: &AmmoDamage) {
    damage_array(d).save(s, key);
}

/// Reads [`save_damage_array`]'s form.
fn load_damage_array(s: &DocSection, key: &str, d: &mut AmmoDamage) -> Result<(), SaveError> {
    let mut a = damage_array(d);
    a.load(s, key)?;
    *d = array_damage(a);
    Ok(())
}

persist_struct!(FallingStore {
    aircraft,
    position,
    velocity,
    params,
    // Saves before the aircraft torpedoes have none.
    target [option UnitId(0)],
    aim [if_saved],
});

persist_struct!(TorpedoRun {
    aircraft,
    target [option UnitId(0)],
    position,
    heading,
    left,
    damage,
});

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

persist_struct!(Row {
    aircraft,
    started,
    mode,
    phase,
    route,
    next,
    search,
    height,
    speed,
    fuel,
    damage,
    hit_points,
    // Saves before aircraft were damaged part by part have none.
    parts [if_saved "n"],
    stores,
    radar,
    radar_tracks,
    base,
    // Saves before carriers' aircraft have none.
    carrier [if_saved],
    target [option UnitId(0)],
    datum,
    datum_velocity,
    datum_at,
    shallow_at,
    announced,
    run,
    attacks,
    // Saves before the dive's elevator have none (0: neutral).
    elevator [if_saved],
} [skip: params]);

persist_struct!(HomingRun {
    aircraft,
    target,
    position,
    until,
    // Saves before the data's homing torpedoes have none.
    charge [if_saved],
});

impl Persist for AirState {
    fn save(&self, s: &mut DocSection, key: &str) {
        save_slice(s, &join(key, "rows"), &self.rows);
        self.stores.save(s, &join(key, "stores"));
        self.homing.save(s, &join(key, "homing"));
        self.torpedoes.save(s, &join(key, "torpedoes"));
        save_slice(s, &join(key, "bases"), &self.bases);
        self.date.save(s, &join(key, "date"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        load_slice(s, &join(key, "rows"), &mut self.rows)?;
        self.stores.load(s, &join(key, "stores"))?;
        // Saves before the homing torpedoes have none.
        let homing = join(key, "homing");
        if s.get(&join(&homing, "n")).is_some() {
            self.homing.load(s, &homing)?;
        }
        // Saves before the aircraft torpedoes have none.
        let torpedoes = join(key, "torpedoes");
        self.torpedoes.clear();
        if s.get(&join(&torpedoes, "n")).is_some() {
            self.torpedoes.load(s, &torpedoes)?;
        }
        // Saves before the bases were saved keep the rebuilt scenario's.
        let bases = join(key, "bases");
        if s.get(&join(&bases, "n")).is_some() {
            load_vec_with(s, &bases, &mut self.bases, || {
                (crate::state::Side::Allies, DVec3::ZERO)
            })?;
        }
        let date = join(key, "date");
        if s.get(&date).is_some() {
            self.date.load(s, &date)?;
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
