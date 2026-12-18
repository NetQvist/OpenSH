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

use opensh_save::Value;
use opensh_save::json::{self, check_len, load_option_rows};
use serde::{Deserialize, Serialize};

use super::run::TorpedoRun;
use super::*;

impl Shot {
    /// A placeholder a saved waiting shot loads into.
    pub(crate) fn blank() -> Self {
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

impl TorpedoRun {
    /// A placeholder a saved run loads into (and the defaults of a run's missing keys).
    pub(crate) fn blank() -> Self {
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
            magnetic_peak: 0.0,
            magnetic_on: None,
        }
    }
}

/// The weapons table as saved: the launchers are loaded into the rebuilt ones in place
/// (their torpedo classes, salvos and tube mouths are the fit's, never saved).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedWeapons {
    config: WeaponsConfig,
    unlimited_torpedoes: bool,
    launchers: Vec<Value>,
    reload_rates: Vec<[f64; 2]>,
    runs: Vec<Option<TorpedoRun>>,
}

impl opensh_save::Mirror for WeaponsState {
    type Saved = SavedWeapons;

    fn to_saved(&self) -> SavedWeapons {
        SavedWeapons {
            config: self.config,
            unlimited_torpedoes: self.unlimited_torpedoes,
            launchers: self.launchers.iter().map(json::to_value).collect(),
            reload_rates: self.reload_rates.clone(),
            runs: self.runs.clone(),
        }
    }

    fn load_saved(&mut self, saved: SavedWeapons) -> Result<(), String> {
        self.config = saved.config;
        self.unlimited_torpedoes = saved.unlimited_torpedoes;
        load_option_rows(&mut self.launchers, &saved.launchers, None)
            .map_err(|e| e.at_key("launchers").to_string())?;
        check_len(saved.reload_rates.len(), self.reload_rates.len())
            .map_err(|e| e.at_key("reload_rates").to_string())?;
        self.reload_rates = saved.reload_rates;
        check_len(saved.runs.len(), self.runs.len()).map_err(|e| e.at_key("runs").to_string())?;
        self.runs = saved.runs;
        Ok(())
    }

    fn blank() -> WeaponsState {
        WeaponsState::default()
    }
}

opensh_save::mirror_serde!(WeaponsState);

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
                    listen_in: 1.5,
                    homing_side: -1.0,
                },
                program,
                pistol: Pistol::Magnetic,
                faults: Faults {
                    premature_at: Some(900.0),
                    ..Faults::NONE
                },
                ejecting: 0.5,
                dated: 19430701,
                magnetic_peak: 0.0,
                magnetic_on: None,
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
    fn the_unlimited_flag_round_trips() {
        let mut a = WeaponsState {
            unlimited_torpedoes: true,
            ..WeaponsState::default()
        };
        let mut b = WeaponsState::default();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
        assert!(b.unlimited_torpedoes);
        a.unlimited_torpedoes = false;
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
