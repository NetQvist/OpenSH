//! Patrol-save of the weapons table (ADR 0021; `crate::save`).
//!
//! Saved: the config; per boat the launcher (every tube with its load, reload under way
//! and its work left, unloading flag and reload order, its outer door (a save without it
//! loads the door shut); the bow and stern reserves and the
//! deck containers place by place; reload and transfer times; the transfer in progress;
//! the next reload order; the store slots; the auto-loading and in-port switches); the
//! reload rates of the tick; and every torpedo run in flight (course, depth, speed,
//! distance run, programme, steering progress, pistol, faults).
//!
//! Left out: [`Launcher::kinds`] (the fit's torpedo classes; every saved index into it
//! refers to the rebuilt list), `fits` (registration data) and `hulls` (set from the class
//! at spawn).

use opensh_save::persist::{self, join, load_option_with, parse_key, raw, save_option};
use opensh_save::{DocSection, Persist, SaveError, persist_enum, persist_struct};

use super::run::TorpedoRun;
use super::stores::Transfer;
use super::*;

persist_enum!(Pistol {
    Impact as "impact",
    Magnetic as "magnetic",
});
persist_struct!(Faults {
    premature_at,
    circular_at,
    circle_starboard,
    magnetic_works,
    impact_roll,
    depth_error,
});
persist_struct!(PatternSettings {
    straight_run,
    leg,
    starboard,
    second_gyro,
    angle,
});
persist_struct!(WeaponsConfig {
    dud_chance,
    date,
    reload_factor,
});
persist_struct!(StoreSlots {
    fore_intern,
    fore_extra,
    aft_intern,
    fore_external,
    aft_external,
});
persist_struct!(Tube {
    stern,
    loaded,
    reloading,
    unloading,
    reload_order,
    door,
});

/// The door's fields; a save written before doors were kept has none: shut.
impl Persist for Door {
    fn save(&self, s: &mut DocSection, key: &str) {
        self.open.save(s, &join(key, "open"));
        self.travel.save(s, &join(key, "travel"));
        self.hold.save(s, &join(key, "hold"));
    }
    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        if s.get(&join(key, "travel")).is_none() {
            *self = Door::default();
            return Ok(());
        }
        self.open.load(s, &join(key, "open"))?;
        self.travel.load(s, &join(key, "travel"))?;
        self.hold.load(s, &join(key, "hold"))
    }
}
persist_struct!(Transfer {
    stern,
    kind,
    left,
    outward,
});

fn val<T: Persist + Default>(s: &DocSection, key: &str) -> Result<T, SaveError> {
    let mut v = T::default();
    v.load(s, key)?;
    Ok(v)
}

fn save_unit(s: &mut DocSection, key: &str, id: &Option<UnitId>) {
    save_option(s, key, id);
}

fn load_unit(s: &DocSection, key: &str, id: &mut Option<UnitId>) -> Result<(), SaveError> {
    load_option_with(s, key, id, || UnitId(0))
}

impl Persist for Program {
    fn save(&self, s: &mut DocSection, key: &str) {
        match *self {
            Program::Straight => {
                s.set(key, "straight");
            }
            Program::Ladder {
                straight_run,
                leg,
                starboard,
            } => {
                s.set(key, "ladder");
                straight_run.save(s, &join(key, "straight_run"));
                leg.save(s, &join(key, "leg"));
                starboard.save(s, &join(key, "starboard"));
            }
            Program::Zigzag {
                straight_run,
                base,
                leg,
                angle,
                starboard,
            } => {
                s.set(key, "zigzag");
                straight_run.save(s, &join(key, "straight_run"));
                base.save(s, &join(key, "base"));
                leg.save(s, &join(key, "leg"));
                angle.save(s, &join(key, "angle"));
                starboard.save(s, &join(key, "starboard"));
            }
            Program::Homing { straight_run } => {
                s.set(key, "homing");
                straight_run.save(s, &join(key, "straight_run"));
            }
        }
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let f = |name: &str| join(key, name);
        *self = match raw(s, key)? {
            "straight" => Program::Straight,
            "ladder" => Program::Ladder {
                straight_run: val(s, &f("straight_run"))?,
                leg: val(s, &f("leg"))?,
                starboard: val(s, &f("starboard"))?,
            },
            "zigzag" => Program::Zigzag {
                straight_run: val(s, &f("straight_run"))?,
                base: val(s, &f("base"))?,
                leg: val(s, &f("leg"))?,
                angle: val(s, &f("angle"))?,
                starboard: val(s, &f("starboard"))?,
            },
            "homing" => Program::Homing {
                straight_run: val(s, &f("straight_run"))?,
            },
            other => return Err(s.bad(key, other)),
        };
        Ok(())
    }
}

impl Persist for Steering {
    fn save(&self, s: &mut DocSection, key: &str) {
        self.turns.save(s, &join(key, "turns"));
        self.forced.save(s, &join(key, "forced"));
        self.next_turn_at.save(s, &join(key, "next_turn_at"));
        save_unit(s, &join(key, "homing_on"), &self.homing_on);
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        self.turns.load(s, &join(key, "turns"))?;
        self.forced.load(s, &join(key, "forced"))?;
        self.next_turn_at.load(s, &join(key, "next_turn_at"))?;
        load_unit(s, &join(key, "homing_on"), &mut self.homing_on)
    }
}

impl TorpedoRun {
    /// A placeholder a saved run loads into.
    fn blank() -> Self {
        let program = Program::Straight;
        Self {
            shooter: UnitId(0),
            course: 0.0,
            depth: 0.0,
            speed: 0.0,
            range: 0.0,
            travelled: 0.0,
            steering: Steering::start(&program),
            program,
            pistol: Pistol::Impact,
            faults: Faults::NONE,
        }
    }
}

impl Persist for TorpedoRun {
    fn save(&self, s: &mut DocSection, key: &str) {
        self.shooter.save(s, &join(key, "shooter"));
        self.course.save(s, &join(key, "course"));
        self.depth.save(s, &join(key, "depth"));
        self.speed.save(s, &join(key, "speed"));
        self.range.save(s, &join(key, "range"));
        self.travelled.save(s, &join(key, "travelled"));
        self.program.save(s, &join(key, "program"));
        self.steering.save(s, &join(key, "steering"));
        self.pistol.save(s, &join(key, "pistol"));
        self.faults.save(s, &join(key, "faults"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        self.shooter.load(s, &join(key, "shooter"))?;
        self.course.load(s, &join(key, "course"))?;
        self.depth.load(s, &join(key, "depth"))?;
        self.speed.load(s, &join(key, "speed"))?;
        self.range.load(s, &join(key, "range"))?;
        self.travelled.load(s, &join(key, "travelled"))?;
        self.program.load(s, &join(key, "program"))?;
        self.steering.load(s, &join(key, "steering"))?;
        self.pistol.load(s, &join(key, "pistol"))?;
        self.faults.load(s, &join(key, "faults"))
    }
}

impl Persist for Launcher {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        persist::save_slice(s, &k("tubes"), &self.tubes);
        self.fore_reserve.save(s, &k("fore_reserve"));
        self.aft_reserve.save(s, &k("aft_reserve"));
        self.fore_external.save(s, &k("fore_external"));
        self.aft_external.save(s, &k("aft_external"));
        self.fore_reload_seconds.save(s, &k("fore_reload_seconds"));
        self.aft_reload_seconds.save(s, &k("aft_reload_seconds"));
        self.transfer_seconds.save(s, &k("transfer_seconds"));
        save_option(s, &k("transfer"), &self.transfer);
        self.securing.save(s, &k("securing"));
        self.next_order.save(s, &k("next_order"));
        self.slots.save(s, &k("slots"));
        self.auto_loading.save(s, &k("auto_loading"));
        self.in_port.save(s, &k("in_port"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        persist::load_slice(s, &k("tubes"), &mut self.tubes)?;
        self.fore_reserve.load(s, &k("fore_reserve"))?;
        self.aft_reserve.load(s, &k("aft_reserve"))?;
        self.fore_external.load(s, &k("fore_external"))?;
        self.aft_external.load(s, &k("aft_external"))?;
        self.fore_reload_seconds
            .load(s, &k("fore_reload_seconds"))?;
        self.aft_reload_seconds.load(s, &k("aft_reload_seconds"))?;
        self.transfer_seconds.load(s, &k("transfer_seconds"))?;
        load_option_with(s, &k("transfer"), &mut self.transfer, || Transfer {
            stern: false,
            kind: 0,
            left: 0.0,
            outward: false,
        })?;
        // Saves before the deck-securing rule have no key: nothing to secure.
        if s.get(&k("securing")).is_some() {
            self.securing.load(s, &k("securing"))?;
        }
        self.next_order.load(s, &k("next_order"))?;
        self.slots.load(s, &k("slots"))?;
        self.auto_loading.load(s, &k("auto_loading"))?;
        self.in_port.load(s, &k("in_port"))
    }
}

impl Persist for WeaponsState {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        self.config.save(s, &k("config"));
        let l = k("launchers");
        s.set(&join(&l, "n"), self.launchers.len());
        for (i, row) in self.launchers.iter().enumerate() {
            save_option(s, &join(&l, &i.to_string()), row);
        }
        persist::save_slice(s, &k("reload_rates"), &self.reload_rates);
        let r = k("runs");
        s.set(&join(&r, "n"), self.runs.len());
        for (i, row) in self.runs.iter().enumerate() {
            save_option(s, &join(&r, &i.to_string()), row);
        }
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        self.config.load(s, &k("config"))?;
        let l = k("launchers");
        let n: usize = parse_key(s, &join(&l, "n"))?;
        if n != self.launchers.len() {
            return Err(SaveError::Restore(format!(
                "[{}] `{l}` has {n} rows, the scenario {}",
                s.name,
                self.launchers.len()
            )));
        }
        for (i, row) in self.launchers.iter_mut().enumerate() {
            let rk = join(&l, &i.to_string());
            if raw(s, &rk)?.is_empty() {
                *row = None;
            } else if let Some(launcher) = row {
                launcher.load(s, &rk)?;
            } else {
                return Err(SaveError::Restore(format!(
                    "[{}] `{rk}`: a launcher saved for a unit the scenario gave none",
                    s.name
                )));
            }
        }
        persist::load_slice(s, &k("reload_rates"), &mut self.reload_rates)?;
        let r = k("runs");
        let n: usize = parse_key(s, &join(&r, "n"))?;
        if n != self.runs.len() {
            return Err(SaveError::Restore(format!(
                "[{}] `{r}` has {n} rows, the scenario {}",
                s.name,
                self.runs.len()
            )));
        }
        for (i, row) in self.runs.iter_mut().enumerate() {
            load_option_with(s, &join(&r, &i.to_string()), row, TorpedoRun::blank)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::round_trip;

    #[test]
    fn runs_and_config_round_trip() {
        let mut a = WeaponsState {
            config: WeaponsConfig {
                date: Some(19420101),
                dud_chance: 0.1,
                ..WeaponsConfig::default()
            },
            launchers: vec![None, None],
            ..WeaponsState::default()
        };
        a.reload_rates = vec![[1.0, 0.5], [0.25, f64::INFINITY]];
        let program = Program::Zigzag {
            straight_run: 500.0,
            base: 1.0,
            leg: 800.0,
            angle: 0.5,
            starboard: false,
        };
        a.runs = vec![
            None,
            Some(TorpedoRun {
                shooter: UnitId(0),
                course: 2.5,
                depth: 4.0,
                speed: 15.0,
                range: 5000.0,
                travelled: 123.456,
                steering: Steering {
                    turns: 2,
                    forced: -0.3,
                    next_turn_at: f64::INFINITY,
                    homing_on: Some(UnitId(1)),
                },
                program,
                pistol: Pistol::Magnetic,
                faults: Faults {
                    premature_at: Some(900.0),
                    ..Faults::NONE
                },
            }),
        ];
        let mut b = WeaponsState {
            launchers: vec![None, None],
            reload_rates: vec![[1.0; 2]; 2],
            runs: vec![None, None],
            ..WeaponsState::default()
        };
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
    }
}
