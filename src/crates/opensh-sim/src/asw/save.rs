//! Patrol-save of the anti-submarine table (ADR 0021; `crate::save`).
//!
//! Saved: every escort's row (`escort/save.rs`), the depth charges in the water, the star
//! shells burning, the detonations of the tick, the jolt kicks still to come, the last
//! kick each boat felt, and the scenario date.
//!
//! Left out: the constants (`AswState::config`, read from the data), and per escort the
//! radar set and the doctrine (derived from the date when needed).

use glam::DVec3;
use opensh_save::persist::{join, load_slice, parse_key, save_slice};
use opensh_save::{DocSection, Persist, SaveError, persist_enum, persist_struct};

use super::data::{DepthChargeParams, LauncherKind};
use super::{AswState, DepthCharge, Detonation, Flare, Kick, Launcher};
use crate::guns::data::AmmoDamage;
use crate::state::UnitId;
use crate::time::Tick;

persist_enum!(LauncherKind {
    Rack,
    Thrower,
    Hedgehog,
});

pub(crate) fn save_damage(s: &mut DocSection, key: &str, d: &AmmoDamage) {
    d.min_effect.save(s, &join(key, "min_effect"));
    d.max_effect.save(s, &join(key, "max_effect"));
    d.penetration.save(s, &join(key, "penetration"));
    d.min_radius.save(s, &join(key, "min_radius"));
    d.max_radius.save(s, &join(key, "max_radius"));
}

pub(crate) fn load_damage(s: &DocSection, key: &str, d: &mut AmmoDamage) -> Result<(), SaveError> {
    d.min_effect.load(s, &join(key, "min_effect"))?;
    d.max_effect.load(s, &join(key, "max_effect"))?;
    d.penetration.load(s, &join(key, "penetration"))?;
    d.min_radius.load(s, &join(key, "min_radius"))?;
    d.max_radius.load(s, &join(key, "max_radius"))
}

impl Persist for DepthChargeParams {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        self.name.save(s, &k("name"));
        self.fall_speed.save(s, &k("fall_speed"));
        self.default_depth.save(s, &k("default_depth"));
        self.depth_precision.save(s, &k("depth_precision"));
        self.explosion_range.save(s, &k("explosion_range"));
        self.impulse.save(s, &k("impulse"));
        save_damage(s, &k("damage"), &self.damage);
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        self.name.load(s, &k("name"))?;
        self.fall_speed.load(s, &k("fall_speed"))?;
        self.default_depth.load(s, &k("default_depth"))?;
        self.depth_precision.load(s, &k("depth_precision"))?;
        self.explosion_range.load(s, &k("explosion_range"))?;
        self.impulse.load(s, &k("impulse"))?;
        load_damage(s, &k("damage"), &mut self.damage)
    }
}

persist_struct!(Launcher {
    name,
    kind,
    ranges,
    reload,
    ammo,
    charge,
    spread,
});

impl Default for DepthCharge {
    fn default() -> Self {
        Self {
            escort: UnitId(0),
            position: DVec3::ZERO,
            detonation_depth: 0.0,
            params: DepthChargeParams::default(),
            contact: false,
        }
    }
}
persist_struct!(DepthCharge {
    escort,
    position,
    detonation_depth,
    params,
    contact,
});

impl Default for Flare {
    fn default() -> Self {
        Self {
            escort: UnitId(0),
            position: DVec3::ZERO,
            until: Tick(0),
        }
    }
}
persist_struct!(Flare {
    escort,
    position,
    until,
});

impl Default for Detonation {
    fn default() -> Self {
        Self {
            position: DVec3::ZERO,
            effect: 0.0,
            damage: AmmoDamage::SMALL,
            impulse: 0.0,
            range: 0.0,
        }
    }
}

impl Persist for Detonation {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        self.position.save(s, &k("position"));
        self.effect.save(s, &k("effect"));
        save_damage(s, &k("damage"), &self.damage);
        self.impulse.save(s, &k("impulse"));
        self.range.save(s, &k("range"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        self.position.load(s, &k("position"))?;
        self.effect.load(s, &k("effect"))?;
        load_damage(s, &k("damage"), &mut self.damage)?;
        self.impulse.load(s, &k("impulse"))?;
        self.range.load(s, &k("range"))
    }
}

impl Default for Kick {
    fn default() -> Self {
        Self {
            at: Tick(0),
            unit: UnitId(0),
            roll: 0.0,
            pitch: 0.0,
            heave: 0.0,
            push: 0.0,
            strength: 0.0,
        }
    }
}
persist_struct!(Kick {
    at,
    unit,
    roll,
    pitch,
    heave,
    push,
    strength,
});

impl Persist for AswState {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        save_slice(s, &k("rows"), &self.rows);
        self.charges.save(s, &k("charges"));
        self.date.save(s, &k("date"));
        self.flares.save(s, &k("flares"));
        self.detonations.save(s, &k("detonations"));
        self.kicks.save(s, &k("kicks"));
        let felt = k("felt");
        s.set(&join(&felt, "n"), self.felt.len());
        for (i, (unit, at, strength)) in self.felt.iter().enumerate() {
            let at_key = join(&felt, &i.to_string());
            unit.save(s, &join(&at_key, "unit"));
            at.save(s, &join(&at_key, "at"));
            strength.save(s, &join(&at_key, "strength"));
        }
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        load_slice(s, &k("rows"), &mut self.rows)?;
        self.charges.load(s, &k("charges"))?;
        self.date.load(s, &k("date"))?;
        self.flares.load(s, &k("flares"))?;
        self.detonations.load(s, &k("detonations"))?;
        self.kicks.load(s, &k("kicks"))?;
        let felt = k("felt");
        let n: usize = parse_key(s, &join(&felt, "n"))?;
        self.felt.clear();
        for i in 0..n {
            let at_key = join(&felt, &i.to_string());
            let (mut unit, mut at, mut strength) = (UnitId(0), Tick(0), 0.0f64);
            unit.load(s, &join(&at_key, "unit"))?;
            at.load(s, &join(&at_key, "at"))?;
            strength.load(s, &join(&at_key, "strength"))?;
            self.felt.push((unit, at, strength));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asw::escort::Escort;
    use crate::save::round_trip;

    #[test]
    fn charges_and_flares_round_trip() {
        let mut a = AswState {
            rows: vec![
                Escort::new(Vec::new()),
                Escort::new(vec![Launcher::stock_rack()]),
            ],
            ..AswState::default()
        };
        a.charges = vec![DepthCharge {
            escort: UnitId(1),
            detonation_depth: 75.0,
            contact: true,
            ..DepthCharge::default()
        }];
        a.flares = vec![Flare::default()];
        a.detonations = vec![Detonation::default()];
        a.kicks = vec![Kick {
            unit: UnitId(0),
            roll: 0.02,
            ..Kick::default()
        }];
        a.felt = vec![(UnitId(0), Tick(11), 0.5)];
        a.date = 19430101;
        let mut b = AswState {
            rows: vec![
                Escort::new(Vec::new()),
                Escort::new(vec![Launcher::stock_rack()]),
            ],
            ..AswState::default()
        };
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
    }
}
