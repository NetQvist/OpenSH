//! Patrol-save of the weapons table (ADR 0021; `crate::save`).
//!
//! Saved: the config; per boat the launcher (every tube with its load, reload under way
//! and its work left, unloading flag and reload order, its outer door and a shot waiting
//! for it (a save without the door loads it shut); the bow and stern reserves and the
//! deck containers place by place; reload and transfer times; the transfer in progress;
//! the next reload order; the store slots; the auto-loading and in-port switches); the
//! reload rates of the tick; and every torpedo run in flight (course, depth, speed,
//! distance run, programme, steering progress, pistol, faults).
//!
//! Left out: [`Launcher::kinds`] (the fit's torpedo classes; every saved index into it
//! refers to the rebuilt list) and `Launcher::salvos` (the fit's salvo presets), `fits`
//! (registration data) and `hulls` (set from the class at spawn).

use opensh_save::persist::{self, join, load_option_with, parse_key, raw, save_option};
use opensh_save::{DocSection, Persist, SaveError, persist_enum, persist_struct, persist_variants};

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
} [skip: loaded_on]);

persist_struct!(Shot {
    tube,
    course,
    depth,
    speed_setting,
    pattern,
    aim_run,
    pistol,
});

impl Shot {
    /// A placeholder a saved waiting shot loads into.
    fn blank() -> Self {
        Self {
            tube: 0,
            course: 0.0,
            depth: 0.0,
            speed_setting: 0,
            pattern: PatternSettings::default(),
            aim_run: None,
            pistol: Pistol::Impact,
        }
    }
}

/// The door's fields; a save written before doors were kept has none: shut. One written
/// before shots waited for the door has no waiting shot.
impl Persist for Door {
    fn save(&self, s: &mut DocSection, key: &str) {
        self.open.save(s, &join(key, "open"));
        self.travel.save(s, &join(key, "travel"));
        self.hold.save(s, &join(key, "hold"));
        save_option(s, &join(key, "shot"), &self.shot);
    }
    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        if s.get(&join(key, "travel")).is_none() {
            *self = Door::default();
            return Ok(());
        }
        self.open.load(s, &join(key, "open"))?;
        self.travel.load(s, &join(key, "travel"))?;
        self.hold.load(s, &join(key, "hold"))?;
        self.shot = None;
        if s.get(&join(key, "shot")).is_some() {
            load_option_with(s, &join(key, "shot"), &mut self.shot, Shot::blank)?;
        }
        Ok(())
    }
}
persist_struct!(Transfer {
    stern,
    kind,
    left,
    outward,
});

persist_variants!(Program {
    Straight as "straight",
    Ladder {
        straight_run,
        leg,
        starboard
    } as "ladder",
    Zigzag {
        straight_run,
        base,
        leg,
        angle,
        starboard
    } as "zigzag",
    Homing { straight_run } as "homing",
});
persist_struct!(Steering {
    turns,
    forced,
    next_turn_at,
    homing_on [option UnitId(0)],
});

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
            ejecting: 0.0,
            dated: 0,
        }
    }
}

persist_struct!(TorpedoRun {
    shooter,
    course,
    depth,
    speed,
    range,
    travelled,
    program,
    steering,
    pistol,
    faults,
    // Saves before the eject rule have no key: the torpedo runs.
    ejecting [if_saved],
    // Saves before the dated tube entry have none: the mission's date.
    dated [if_saved],
});

persist_struct!(Launcher {
    tubes [rows],
    fore_reserve,
    aft_reserve,
    fore_external,
    aft_external,
    fore_reload_seconds,
    aft_reload_seconds,
    transfer_seconds,
    transfer [option Transfer {
        stern: false,
        kind: 0,
        left: 0.0,
        outward: false,
    }],
    // Saves before the deck-securing rule have no key: nothing to secure.
    securing [if_saved],
    next_order,
    slots,
    auto_loading,
    in_port,
} [skip: kinds, salvos, eject_seconds, mouths]);

impl Persist for WeaponsState {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        self.config.save(s, &k("config"));
        if self.unlimited_torpedoes {
            s.set(&k("unlimited_torpedoes"), true);
        }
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
        self.unlimited_torpedoes = s.get(&k("unlimited_torpedoes")).is_some();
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
                ejecting: 0.5,
                dated: 19430701,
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

    #[test]
    fn the_unlimited_flag_round_trips_and_is_saved_only_when_set() {
        let mut a = WeaponsState {
            unlimited_torpedoes: true,
            ..WeaponsState::default()
        };
        let mut b = WeaponsState::default();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
        assert!(b.unlimited_torpedoes);
        a.unlimited_torpedoes = false;
        let mut sec = DocSection::new("w");
        a.save(&mut sec, "weapons");
        assert!(sec.get("weapons.unlimited_torpedoes").is_none());
        b.unlimited_torpedoes = true;
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
        assert!(!b.unlimited_torpedoes);
    }

    #[test]
    fn a_door_with_a_waiting_shot_round_trips() {
        let a = Door {
            open: true,
            travel: 0.35,
            hold: 0.0,
            shot: Some(Shot {
                tube: 2,
                course: 1.25,
                depth: 4.0,
                speed_setting: 1,
                pattern: PatternSettings {
                    leg: Some(800.0),
                    ..PatternSettings::default()
                },
                aim_run: Some(950.0),
                pistol: Pistol::Magnetic,
            }),
        };
        let mut b = Door::default();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
        let shut = Door::default();
        let mut c = a;
        assert_eq!(round_trip(&shut, &mut c).unwrap(), None);
    }
}
