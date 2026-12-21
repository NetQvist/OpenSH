//! The air the crew breathes submerged (`documentation/simulation/supplies.md`, "Breathing
//! air"; twoteam/crew_spec_two_team.md 7.7, 7.8 (A)).
//!
//! The air is used in steps of [`AIR_STEP`] (10 minutes of game time) while the boat does not
//! count as surfaced (snorkelling counts as surfaced) and the realism option `LimitedO2` is
//! on; surfaced, snorkelling or with the option off the step is a reset instead. Two models,
//! chosen per data set (`Tuning::air`):
//! - [`AirModel::Stock`]: one fixed time per boat type ([`STOCK_AIR_HOURS`]); nothing else
//!   changes it (not the men aboard, the hull's size, silent running, reloading or repairs).
//!   A reset clears it.
//! - [`AirModel::Oxygen`] (the OAE and GWX packs' executable patches): a step uses a per-type
//!   rate times the healthy men aboard over a per-type reference crew
//!   ([`PACK_REFERENCE_CREW`]), times a load factor ([`load`]). The renewable air runs first
//!   (shown as the oxygen falling from 21 % to 17.5 %), then the bottles; a reset restores
//!   only the renewable part, the bottles used stay used.
//!
//! When the air reaches its end (stock: the type's hours; the packs: the bottles' end) every
//! man aboard is lost at once (7.8 (A)); nothing harms the men before that moment. The air
//! rule ends nothing else: the value is held at its end, "Can't breathe!" comes again at
//! every step while submerged, and the boat stays with every station empty (7.8 (A), round
//! 9).

/// Normal oxygen content of the air (percent).
pub const O2_NORMAL: f64 = 21.0;
/// Oxygen content (percent) at the end of the renewable air, where the packs' bottles take
/// over (the chief's "Oxygen limit", `Menu/en_menu.txt` 4817). *Reference.* The renewable
/// hours ([`PACK_RENEWABLE_HOURS`]) run from 21 % down to it.
pub const O2_BOTTLED: f64 = 17.5;

/// The air is used (or reset) once per this many seconds of game time (twoteam/
/// crew_spec_two_team.md 7.7 (A)).
pub const AIR_STEP: f64 = 600.0;

/// Stock: hours of air from the last surfacing, by boat type (II, VII, IX, XXI; the crew
/// layout's type). twoteam/crew_spec_two_team.md 7.7 (A). The row is the boat's family,
/// `Basic.cfg` `[SUBMARINE0..3]` (`crew::data::BoatLayout::for_class`): II = IIA, IID; VII =
/// VIIB, VIIC, VIIC/41, VIIC/42; IX = IXB, IXC, IXC/40, IXD2; XXI (7.7 (A), round 9).
pub const STOCK_AIR_HOURS: [f64; 4] = [30.0, 36.0, 40.0, 46.0];
/// The packs: hours of renewable air at the reference crew and a factor of 1, by boat type
/// (II, VII, IX, XXI); the set's `RenewableFactor` stretches them (OAE 3.5: about 19 / 22 /
/// 24½ / 27 h; GWX 2: about 11 / 12½ / 14 / 15½ h). twoteam/crew_spec_two_team.md 7.7 (A;
/// values fixed in the packs' patch, no data key; the rows by family as [`STOCK_AIR_HOURS`]).
pub const PACK_RENEWABLE_HOURS: [f64; 4] = [5.5, 6.25, 7.0, 7.75];
/// The packs: hours of bottles at the reference crew and a factor of 1, by boat type; the
/// set's `BottledFactor` stretches them (OAE 1: about 35 / 44 / 49 / 98 h; GWX 2.5: about
/// 89 / 110 / 122 / 245 h; 7.7 (A), as [`PACK_RENEWABLE_HOURS`]).
pub const PACK_BOTTLED_HOURS: [f64; 4] = [35.5, 44.0, 49.0, 98.0];
/// The packs: the reference crew of each boat type (men aboard) the hours above hold at;
/// more men shorten both in proportion (7.7 (A), as [`PACK_RENEWABLE_HOURS`]).
pub const PACK_REFERENCE_CREW: [f64; 4] = [25.0, 37.0, 44.0, 50.0];
/// The packs' load factor while repairs are under way (7.7 (A)).
pub const REPAIR_LOAD: f64 = 1.5;
/// ... while torpedoes are reloaded inside the boat (7.7 (A)).
pub const RELOAD_LOAD: f64 = 1.3;
/// ... rigged for silent running with nothing heavier going on (7.7 (A; A? that it needs
/// silent running and nothing else)).
pub const SILENT_LOAD: f64 = 0.7;

/// Which air model the data set expects.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum AirModel {
    /// Stock: fixed hours per boat type ([`STOCK_AIR_HOURS`]).
    #[default]
    Stock,
    /// The packs: renewable air, then the bottles, by type, crew and load.
    Oxygen {
        /// The set's factor on the renewable hours ([`PACK_RENEWABLE_HOURS`]).
        renewable_factor: f64,
        /// The set's factor on the bottles' hours ([`PACK_BOTTLED_HOURS`]).
        bottled_factor: f64,
    },
}

impl AirModel {
    /// The packs' oxygen model with their factors on the renewable air and the bottles (OAE
    /// 3.5 and 1, GWX 2 and 2.5; `opensh-app/profiles/<id>.ini`).
    pub fn oxygen(renewable_factor: f64, bottled_factor: f64) -> Self {
        AirModel::Oxygen {
            renewable_factor: renewable_factor.max(0.0),
            bottled_factor: bottled_factor.max(0.0),
        }
    }

    /// Stock: the hours of air of boat type `t` (0..3: II, VII, IX, XXI; others the VII).
    pub fn stock_hours(t: usize) -> f64 {
        STOCK_AIR_HOURS[type_row(t)]
    }

    /// The packs: hours of renewable air and of bottles of boat type `t` at its reference
    /// crew and a load of 1; `None` in stock.
    pub fn pack_hours(&self, t: usize) -> Option<(f64, f64)> {
        match *self {
            AirModel::Stock => None,
            AirModel::Oxygen {
                renewable_factor,
                bottled_factor,
            } => {
                let t = type_row(t);
                Some((
                    PACK_RENEWABLE_HOURS[t] * renewable_factor,
                    PACK_BOTTLED_HOURS[t] * bottled_factor,
                ))
            }
        }
    }
}

/// The table row of boat type `t` (0..3), the VII for any other: a boat in no family (the
/// packs' XXIII, a career boat in no set) takes the VII's row (*ours*; 7.7 A? for a single
/// mission's boat outside the families).
fn type_row(t: usize) -> usize {
    if t < 4 { t } else { 1 }
}

/// What a boat breathes with in a step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Breathing {
    /// The boat type (0..3: II, VII, IX, XXI; the crew layout's).
    pub type_index: usize,
    /// Healthy men aboard (the wounded and the dead use none); `None` for a boat without a
    /// crew model (the type's reference crew).
    pub men: Option<f64>,
    /// The packs' load factor ([`load`]).
    pub load: f64,
}

/// The air in one boat.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Atmosphere {
    /// Stock: the share of the type's hours used (0 = fresh, 1 = spent).
    #[serde(alias = "co2")]
    pub used: f64,
    /// The packs: the renewable air as the oxygen content in percent (21 fresh, 17.5 used
    /// up).
    pub oxygen: f64,
    /// The packs: bottles left, 0..1.
    pub bottled: f64,
    /// Seconds into the current [`AIR_STEP`].
    pub clock: f64,
}

impl Default for Atmosphere {
    fn default() -> Self {
        Atmosphere {
            used: 0.0,
            oxygen: O2_NORMAL,
            bottled: 1.0,
            clock: 0.0,
        }
    }
}

impl Atmosphere {
    /// Runs the step clock for `dt` seconds; at each full [`AIR_STEP`] the air is used one
    /// step (`using`: submerged with `LimitedO2` on) or reset. Returns true when a step in
    /// this call ended with the air at its end: the step that spends it and every step
    /// after it while submerged ("Can't breathe!" every 10 minutes; twoteam/
    /// crew_spec_two_team.md 7.8 (A), round 9).
    pub fn tick(&mut self, model: AirModel, b: &Breathing, using: bool, dt: f64) -> bool {
        self.clock += dt.max(0.0);
        let mut spent = false;
        while self.clock >= AIR_STEP {
            self.clock -= AIR_STEP;
            if using {
                self.use_step(model, b);
                spent |= self.spent(model);
            } else {
                self.reset();
            }
        }
        spent
    }

    /// One step of air used.
    pub fn use_step(&mut self, model: AirModel, b: &Breathing) {
        match model {
            AirModel::Stock => {
                let hours = AirModel::stock_hours(b.type_index);
                self.used = (self.used + AIR_STEP / (hours * 3600.0)).min(1.0);
            }
            AirModel::Oxygen { .. } => {
                let Some((renewable, bottles)) = model.pack_hours(b.type_index) else {
                    return;
                };
                let t = type_row(b.type_index);
                let crew = b.men.map_or(1.0, |m| m.max(0.0) / PACK_REFERENCE_CREW[t]);
                let amount = crew * b.load.max(0.0) * AIR_STEP / 3600.0;
                if amount <= 0.0 {
                    return;
                }
                // The renewable air first, then the bottles for the rest of the step.
                let mut hours = amount;
                if renewable > 0.0 {
                    let left = (self.oxygen - O2_BOTTLED).max(0.0) / (O2_NORMAL - O2_BOTTLED);
                    let take = (hours / renewable).min(left);
                    self.oxygen -= take * (O2_NORMAL - O2_BOTTLED);
                    hours -= take * renewable;
                } else {
                    self.oxygen = O2_BOTTLED;
                }
                if hours > 1e-12 {
                    self.oxygen = O2_BOTTLED;
                    self.bottled = if bottles > 0.0 {
                        (self.bottled - hours / bottles).max(0.0)
                    } else {
                        0.0
                    };
                }
            }
        }
    }

    /// A reset step (surfaced, snorkelling or `LimitedO2` off): stock clears the air, the
    /// packs restore the renewable part (21 %) but not the bottles.
    pub fn reset(&mut self) {
        self.used = 0.0;
        self.oxygen = O2_NORMAL;
    }

    /// The air is at its end (stock: the type's hours used; the packs: the bottles empty).
    pub fn spent(&self, model: AirModel) -> bool {
        match model {
            AirModel::Stock => self.used >= 1.0 - 1e-12,
            AirModel::Oxygen { .. } => self.bottled <= 0.0 && self.oxygen <= O2_BOTTLED + 1e-9,
        }
    }

    /// The level the type-39 dial shows, 0..1: the air used (stock, its "CO2 level" face) or
    /// the bottles used (the packs; 0 = full bottles). *Likely*: the packs' gauge rises as
    /// the bottles empty, as the stock needle does (GWX's dial runs backwards, `RealVal=1,0`,
    /// so its oxygen face reads full at the start of its sweep).
    pub fn gauge(&self, model: AirModel) -> f64 {
        match model {
            AirModel::Stock => self.used.clamp(0.0, 1.0),
            AirModel::Oxygen { .. } => (1.0 - self.bottled).clamp(0.0, 1.0),
        }
    }

    /// The air left as the chief reports it, 0..1 (the data's "Oxygen down to %d%%" and
    /// "Oxygen reserve %d%%"; OAE words the first "Resource balance of breathing
    /// cartridges"): stock 1 − the air used, the packs the bottles left. *Our reading.*
    pub fn reserve(&self, model: AirModel) -> f64 {
        match model {
            AirModel::Stock => (1.0 - self.used).clamp(0.0, 1.0),
            AirModel::Oxygen { .. } => self.bottled.clamp(0.0, 1.0),
        }
    }

    /// The packs' bottles are in use: the renewable air is spent ([`O2_BOTTLED`]) and
    /// bottles are left; never in stock.
    pub fn on_bottles(&self, model: AirModel) -> bool {
        matches!(model, AirModel::Oxygen { .. })
            && self.oxygen <= O2_BOTTLED + 1e-9
            && self.bottled > 0.0
    }
}

/// What raises or lowers the packs' use of air.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Work {
    /// Torpedoes are being reloaded inside the boat.
    pub reloading: bool,
    /// Repairs are under way.
    pub repairing: bool,
    /// Rigged for silent running.
    pub silent: bool,
}

/// The packs' load factor: the highest that applies of repairs [`REPAIR_LOAD`], an inside
/// reload [`RELOAD_LOAD`] and normal 1; [`SILENT_LOAD`] rigged for silent running with
/// neither (twoteam/crew_spec_two_team.md 7.7 (A; A? that ×0.7 needs silent running and
/// nothing else)). Stock has no load factor.
pub fn load(w: &Work) -> f64 {
    if w.repairing {
        REPAIR_LOAD
    } else if w.reloading {
        RELOAD_LOAD
    } else if w.silent {
        SILENT_LOAD
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: f64 = 3600.0;

    fn vii(men: Option<f64>, load: f64) -> Breathing {
        Breathing {
            type_index: 1,
            men,
            load,
        }
    }

    /// Hours submerged until the air is spent, stepped a minute at a time.
    fn hours_to_end(model: AirModel, b: &Breathing, mut a: Atmosphere) -> f64 {
        let mut t = 0.0;
        while t < 2000.0 * HOUR {
            t += 60.0;
            if a.tick(model, b, true, 60.0) {
                return t / HOUR;
            }
        }
        f64::INFINITY
    }

    #[test]
    fn stock_lasts_the_types_hours_whatever_the_crew() {
        let m = AirModel::Stock;
        let h = hours_to_end(m, &vii(Some(52.0), 1.0), Atmosphere::default());
        assert!((h - 36.0).abs() < 1e-6, "{h}");
        let ii = Breathing {
            type_index: 0,
            men: Some(10.0),
            load: 1.5,
        };
        assert!((hours_to_end(m, &ii, Atmosphere::default()) - 30.0).abs() < 1e-6);
        // A reset clears it at the next step, not gradually.
        let mut a = Atmosphere {
            used: 0.9,
            ..Atmosphere::default()
        };
        assert!(!a.tick(m, &vii(None, 1.0), false, 599.0));
        assert_eq!(a.used, 0.9);
        a.tick(m, &vii(None, 1.0), false, 1.0);
        assert_eq!(a.used, 0.0);
    }

    #[test]
    fn spent_air_is_called_again_every_step_while_submerged() {
        // "Can't breathe!" every 10 minutes submerged once the air is spent, never on the
        // surface (twoteam/crew_spec_two_team.md 7.8 (A), round 9).
        let m = AirModel::Stock;
        let mut a = Atmosphere {
            used: 1.0,
            ..Atmosphere::default()
        };
        assert!(a.tick(m, &vii(None, 1.0), true, AIR_STEP));
        assert!(!a.tick(m, &vii(None, 1.0), true, AIR_STEP - 1.0));
        assert!(a.tick(m, &vii(None, 1.0), true, 1.0));
        assert!(!a.tick(m, &vii(None, 1.0), false, AIR_STEP));
    }

    #[test]
    fn packs_renewable_then_bottles_by_crew_and_load() {
        // OAE, a Type VII at its reference crew: about 22 h renewable, then 44 h of bottles.
        let m = AirModel::oxygen(3.5, 1.0);
        let b = vii(Some(37.0), 1.0);
        let mut a = Atmosphere::default();
        let mut t = 0.0;
        while !a.on_bottles(m) {
            a.tick(m, &b, true, 600.0);
            t += 600.0;
        }
        assert!((t / HOUR - 6.25 * 3.5).abs() < 0.2, "{}", t / HOUR);
        let h = hours_to_end(m, &b, Atmosphere::default());
        assert!((h - (6.25 * 3.5 + 44.0)).abs() < 0.2, "{h}");
        // 50 men: about 16 h and 32½ h.
        let h50 = hours_to_end(m, &vii(Some(50.0), 1.0), Atmosphere::default());
        assert!(
            (h50 - (6.25 * 3.5 + 44.0) * 37.0 / 50.0).abs() < 0.2,
            "{h50}"
        );
        // Surfacing restores the renewable air, not the bottles.
        let mut a = Atmosphere {
            oxygen: O2_BOTTLED,
            bottled: 0.4,
            ..Atmosphere::default()
        };
        a.tick(m, &b, false, 600.0);
        assert_eq!((a.oxygen, a.bottled), (O2_NORMAL, 0.4));
    }

    #[test]
    fn the_renewable_air_ends_at_17_5_percent_in_the_types_hours() {
        assert_eq!(O2_BOTTLED, 17.5);
        // OAE, a Type VII at its reference crew: half the renewable hours bring the oxygen
        // half way from 21 % to 17.5 %.
        let m = AirModel::oxygen(3.5, 1.0);
        let b = vii(Some(37.0), 1.0);
        let mut a = Atmosphere::default();
        let half = 6.25 * 3.5 / 2.0 * HOUR;
        let mut t = 0.0;
        while t + AIR_STEP <= half + 1e-9 {
            a.tick(m, &b, true, AIR_STEP);
            t += AIR_STEP;
        }
        let want = O2_NORMAL - (O2_NORMAL - O2_BOTTLED) * t / (6.25 * 3.5 * HOUR);
        assert!((a.oxygen - want).abs() < 1e-9, "{} vs {want}", a.oxygen);
        assert!(a.oxygen > 19.0 && !a.on_bottles(m));
        // Run on: the oxygen stops at 17.5 % and the bottles take over.
        while !a.on_bottles(m) {
            a.tick(m, &b, true, AIR_STEP);
        }
        assert!((a.oxygen - 17.5).abs() < 1e-9, "{}", a.oxygen);
    }

    #[test]
    fn the_load_takes_the_highest_factor() {
        let w = |reloading, repairing, silent| Work {
            reloading,
            repairing,
            silent,
        };
        assert_eq!(load(&w(false, false, false)), 1.0);
        assert_eq!(load(&w(true, true, true)), REPAIR_LOAD);
        assert_eq!(load(&w(true, false, true)), RELOAD_LOAD);
        assert_eq!(load(&w(false, false, true)), SILENT_LOAD);
    }
}
