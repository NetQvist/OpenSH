//! Patrol-save of the TDC table (ADR 0021; `crate::save`).
//!
//! Saved: the config (`manual_targeting`), every boat's TDC (target data, lock, torpedo
//! settings, tube selection, salvo, spread, pattern dials) and the pending salvo shots
//! (unit, due tick, tube, fan offset and the TDC settings they fire with).
//!
//! Nothing is left out: the notepad, plot and solution modules are pure functions of the
//! state saved here and of the boats' bodies.

use opensh_save::persist::{join, load_option_with, parse_key, save_option, save_slice};
use opensh_save::{DocSection, Persist, SaveError, persist_struct};

use super::*;

persist_struct!(TdcConfig { manual_targeting });
// The window's notepad keeps a running speed clock's first sighting (`[game notepad]`).
persist_struct!(notepad::Fix {
    time,
    bearing,
    range,
    own
});

impl Persist for Tdc {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        self.bearing.save(s, &k("bearing"));
        self.range.save(s, &k("range"));
        self.target_course.save(s, &k("target_course"));
        self.target_speed.save(s, &k("target_speed"));
        self.auto_update.save(s, &k("auto_update"));
        self.optic_input.save(s, &k("optic_input"));
        save_option(s, &k("lock"), &self.lock);
        self.depth.save(s, &k("depth"));
        self.speed_setting.save(s, &k("speed_setting"));
        self.pistol.save(s, &k("pistol"));
        self.salvo.save(s, &k("salvo"));
        self.tube.save(s, &k("tube"));
        self.salvo_tubes.save(s, &k("salvo_tubes"));
        self.spread.save(s, &k("spread"));
        self.pattern.save(s, &k("pattern"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        self.bearing.load(s, &k("bearing"))?;
        self.range.load(s, &k("range"))?;
        self.target_course.load(s, &k("target_course"))?;
        self.target_speed.load(s, &k("target_speed"))?;
        self.auto_update.load(s, &k("auto_update"))?;
        self.optic_input.load(s, &k("optic_input"))?;
        load_option_with(s, &k("lock"), &mut self.lock, || UnitId(0))?;
        self.depth.load(s, &k("depth"))?;
        self.speed_setting.load(s, &k("speed_setting"))?;
        self.pistol.load(s, &k("pistol"))?;
        self.salvo.load(s, &k("salvo"))?;
        self.tube.load(s, &k("tube"))?;
        self.salvo_tubes.load(s, &k("salvo_tubes"))?;
        self.spread.load(s, &k("spread"))?;
        self.pattern.load(s, &k("pattern"))
    }
}

impl Persist for PendingShot {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        self.unit.save(s, &k("unit"));
        self.at.save(s, &k("at"));
        self.tube.save(s, &k("tube"));
        self.offset.save(s, &k("offset"));
        self.tdc.save(s, &k("tdc"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        self.unit.load(s, &k("unit"))?;
        self.at.load(s, &k("at"))?;
        self.tube.load(s, &k("tube"))?;
        self.offset.load(s, &k("offset"))?;
        self.tdc.load(s, &k("tdc"))
    }
}

impl Persist for TdcState {
    fn save(&self, s: &mut DocSection, key: &str) {
        let k = |f: &str| join(key, f);
        self.config.save(s, &k("config"));
        save_slice(s, &k("rows"), &self.rows);
        save_slice(s, &k("pending"), &self.pending);
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let k = |f: &str| join(key, f);
        self.config.load(s, &k("config"))?;
        opensh_save::persist::load_slice(s, &k("rows"), &mut self.rows)?;
        let p = k("pending");
        let n: usize = parse_key(s, &join(&p, "n"))?;
        self.pending.clear();
        for i in 0..n {
            let mut shot = PendingShot {
                unit: UnitId(0),
                at: Tick(0),
                tube: 0,
                offset: 0.0,
                tdc: Tdc::default(),
            };
            shot.load(s, &join(&p, &i.to_string()))?;
            self.pending.push(shot);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::round_trip;

    #[test]
    fn tdc_state_round_trips() {
        let mut a = TdcState {
            config: TdcConfig {
                manual_targeting: true,
            },
            ..TdcState::default()
        };
        a.rows = vec![
            None,
            Some(Tdc {
                bearing: 1.25,
                range: 1234.5,
                lock: Some(UnitId(3)),
                pattern: PatternSettings {
                    leg: Some(800.0),
                    ..PatternSettings::default()
                },
                pistol: Pistol::Magnetic,
                ..Tdc::default()
            }),
        ];
        a.pending.push(PendingShot {
            unit: UnitId(1),
            at: Tick(77),
            tube: 2,
            offset: -0.1,
            tdc: a.rows[1].unwrap(),
        });
        let mut b = TdcState {
            rows: vec![None, None],
            ..TdcState::default()
        };
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
    }
}
