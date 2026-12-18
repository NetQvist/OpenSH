//! The air the crew breathes submerged (`documentation/simulation/supplies.md`, "Supplies").
//!
//! Two models, chosen per data set by the executable (`Tuning::air`, ADR 0019 step 3):
//! - [`AirModel::Co2`] (stock): CO2 builds up while submerged and is vented on the
//!   surface or on the snorkel; the CO2 gauge (`Dials.cfg` type 39, "CO2 level", 0..1)
//!   shows it. Mod-pack documentation (clean-room rewrite, `gwx/kc-manual`) says the
//!   stock air lasts about 40 h dived and is fully renewed on surfacing; the stock manual
//!   (`gwx/stock-manual`) that the air is replenished on the surface; the stock patch
//!   notes (`gwx/stock-1.4-readme`) that the snorkel renews it as well.
//! - [`AirModel::Oxygen`] (the OAE and GWX packs' executable patches; mod-pack
//!   documentation, clean-room rewrite, `oae/hsie-patch-v16b1`, `gwx/kc-manual`): oxygen
//!   falls from 21 % to 17 % in about 5–7 h at a duration factor of 1, then the engineer
//!   adds bottled oxygen (about 30–100 h by boat type at 1, never refilled at sea) and
//!   holds 17 %; surfacing restores 21 %. Consumption rises with the crew, repairs,
//!   flooding work and reloading and falls under silent running. The former CO2 gauge
//!   shows the bottled supply (GWX's `Dials.cfg` names the type-39 dial "O2 level").
//!
//! Effects of foul air ([`Atmosphere::distress`]) are OpenSH's guesses
//! (`documentation/open-values.md`): extra fatigue first, then losses.

/// Normal oxygen content of the air (percent).
pub const O2_NORMAL: f64 = 21.0;
/// Oxygen content (percent) at which the engineer starts the bottled oxygen (packs).
pub const O2_BOTTLED: f64 = 17.0;
/// Below this oxygen content (percent) men start to collapse. *Guess.*
pub const O2_LOSSES: f64 = 13.0;
/// Lowest oxygen content (percent) the model goes to.
pub const O2_FLOOR: f64 = 8.0;
/// Highest CO2 level (share of the limit) the model goes to.
pub const CO2_CEILING: f64 = 2.0;
/// From this CO2 level (share of the limit) the crew tires faster. *Guess.*
pub const CO2_PENALTY: f64 = 0.75;

/// Stock: hours submerged until the CO2 reaches the limit (level 1) for the reference boat
/// and crew ([`REF_SUBMERGED_MASS`], [`REF_CREW`]). Mod-pack documentation (clean-room
/// rewrite, `gwx/kc-manual`: "after 40 h dived" in the stock game); a statement about stock
/// to be checked against observation (`documentation/open-values.md`).
pub const STOCK_CO2_HOURS: f64 = 40.0;
/// Packs: hours from 21 % to 17 % at a duration factor of 1 (mod-pack documentation,
/// clean-room rewrite, `oae/hsie-patch-v16b1`, `gwx/kc-manual`: "about 5–7 hours"; the
/// middle).
pub const OXYGEN_RENEWABLE_HOURS: f64 = 6.0;
/// Packs: hours the bottled oxygen lasts at a duration factor of 1 for the reference boat
/// (same documents: "about 30–100 hours depending on boat type"). *Guess* within that range
/// for the Type VIIC; other boats scale with their volume and crew ([`breathing`]).
pub const OXYGEN_BOTTLED_HOURS: f64 = 50.0;

/// Time (s) to vent foul air on the surface or the snorkel: from the CO2 limit to fresh,
/// or from 17 % to 21 % oxygen. *Guess* (the documents: surfacing restores the air).
pub const VENT_TIME: f64 = 900.0;

/// Reference boat for the breathing rate: the stock Type VIIC's submerged mass (kg; its
/// `.sim`, data).
pub const REF_SUBMERGED_MASS: f64 = 865.0e3;
/// Reference crew for the breathing rate (men aboard). *Guess* (a Type VIIC carried 44–56).
pub const REF_CREW: f64 = 50.0;
/// Consumption × (1 + this) while torpedoes are reloaded. *Guess* (the documents say only
/// "more").
pub const RELOAD_LOAD: f64 = 0.25;
/// Consumption × (1 + this) while the crew repairs or fights flooding. *Guess.*
pub const REPAIR_LOAD: f64 = 0.25;
/// Consumption × this under silent running (the crew rests). *Guess.*
pub const SILENT_LOAD: f64 = 0.75;

/// Extra fatigue per hour at full distress, as a share of each man's fatigue span
/// (`FatigueMax − FatigueMin`). *Guess.*
pub const DISTRESS_FATIGUE: f64 = 0.5;
/// Chance per hour that a man collapses at distress 1 (it grows with the distress past 1).
/// *Guess.*
pub const LOSS_RATE: f64 = 0.02;
/// Hit points a collapse costs, as a share of the man's rank hit points. *Guess* (four
/// collapses kill).
pub const LOSS_DAMAGE: f64 = 0.25;

/// Which air model the data set expects.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AirModel {
    /// CO2 builds up submerged and reaches the limit after `hours` (reference boat, normal
    /// work).
    Co2 {
        /// Hours to the limit.
        hours: f64,
    },
    /// Oxygen falls from 21 % to 17 % in `renewable_hours`, then the bottles hold 17 % for
    /// `bottled_hours` (never refilled at sea), then it falls further.
    Oxygen {
        /// Hours of renewable air (21 % → 17 %).
        renewable_hours: f64,
        /// Hours of bottled oxygen.
        bottled_hours: f64,
    },
}

impl Default for AirModel {
    /// Stock: the CO2 model.
    fn default() -> Self {
        AirModel::Co2 {
            hours: STOCK_CO2_HOURS,
        }
    }
}

impl AirModel {
    /// The packs' oxygen model with their duration factors on the renewable air and the
    /// bottles (OAE 3.5 and 1, GWX 2 and 2.5; `opensh-app/profiles/<id>.ini`).
    pub fn oxygen(renewable_factor: f64, bottled_factor: f64) -> Self {
        AirModel::Oxygen {
            renewable_hours: OXYGEN_RENEWABLE_HOURS * renewable_factor.max(0.0),
            bottled_hours: OXYGEN_BOTTLED_HOURS * bottled_factor.max(0.0),
        }
    }
}

/// The air in one boat.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Atmosphere {
    /// CO2 as a share of the limit (CO2 model; 0 = fresh, 1 = the limit).
    pub co2: f64,
    /// Oxygen content in percent (oxygen model; 21 = fresh).
    pub oxygen: f64,
    /// Bottled oxygen left, 0..1 (oxygen model).
    pub bottled: f64,
}

impl Default for Atmosphere {
    fn default() -> Self {
        Atmosphere {
            co2: 0.0,
            oxygen: O2_NORMAL,
            bottled: 1.0,
        }
    }
}

impl Atmosphere {
    /// Breathes for `dt` seconds at the breathing rate `load` (1 = the reference boat at
    /// normal work, [`breathing`]).
    pub fn breathe(&mut self, model: AirModel, load: f64, dt: f64) {
        let load = load.max(0.0);
        match model {
            AirModel::Co2 { hours } => {
                if hours > 0.0 {
                    self.co2 = (self.co2 + load * dt / (hours * 3600.0)).min(CO2_CEILING);
                }
            }
            AirModel::Oxygen {
                renewable_hours,
                bottled_hours,
            } => {
                if renewable_hours <= 0.0 {
                    return;
                }
                let drop = (O2_NORMAL - O2_BOTTLED) * load * dt / (renewable_hours * 3600.0);
                let above = (self.oxygen - O2_BOTTLED).max(0.0);
                if drop <= 0.0 || drop < above {
                    self.oxygen -= drop.max(0.0);
                    return;
                }
                // At 17 % the bottles hold the air while they last.
                self.oxygen -= above;
                let below = drop - above;
                let share = below / drop;
                let used = if bottled_hours > 0.0 {
                    load * dt * share / (bottled_hours * 3600.0)
                } else {
                    f64::INFINITY
                };
                if self.bottled >= used {
                    self.bottled -= used;
                } else {
                    // Bottles empty part-way: the rest of the step falls below 17 %.
                    let left = if used.is_finite() && used > 0.0 {
                        1.0 - self.bottled / used
                    } else {
                        1.0
                    };
                    self.bottled = 0.0;
                    self.oxygen = (self.oxygen - below * left).max(O2_FLOOR);
                }
            }
        }
    }

    /// Vents the boat for `dt` seconds (surfaced or on the snorkel): CO2 falls and oxygen
    /// rises back to normal in [`VENT_TIME`]; the bottles are not refilled.
    pub fn vent(&mut self, dt: f64) {
        self.co2 = (self.co2 - dt / VENT_TIME).max(0.0);
        self.oxygen = (self.oxygen + (O2_NORMAL - O2_BOTTLED) * dt / VENT_TIME).min(O2_NORMAL);
    }

    /// How bad the air is: 0 = no effect; 0..1 the crew tires faster; from 1 men collapse
    /// (CO2 model: 0 below [`CO2_PENALTY`] of the limit, 1 at the limit; oxygen model: 0 at
    /// 17 % and above, 1 at [`O2_LOSSES`]). *Guesses.*
    pub fn distress(&self, model: AirModel) -> f64 {
        match model {
            AirModel::Co2 { .. } => ((self.co2 - CO2_PENALTY) / (1.0 - CO2_PENALTY)).max(0.0),
            AirModel::Oxygen { .. } => {
                ((O2_BOTTLED - self.oxygen) / (O2_BOTTLED - O2_LOSSES)).max(0.0)
            }
        }
    }

    /// The level the type-39 dial shows, 0..1: the CO2 level (CO2 model) or the bottled
    /// oxygen used (oxygen model; 0 = full bottles). *Likely*: the packs' gauge rises as the
    /// bottles empty, as the stock CO2 needle does (GWX's dial runs backwards, `RealVal=1,0`,
    /// so its oxygen face reads full at the start of its sweep).
    pub fn gauge(&self, model: AirModel) -> f64 {
        match model {
            AirModel::Co2 { .. } => self.co2.clamp(0.0, 1.0),
            AirModel::Oxygen { .. } => (1.0 - self.bottled).clamp(0.0, 1.0),
        }
    }

    /// The air left as the chief reports it, 0..1 (the data's "Oxygen down to %d%%" and
    /// "Oxygen reserve %d%%"; OAE words the first "Resource balance of breathing
    /// cartridges"): stock 1 − the CO2 level, the packs the bottled oxygen left. *Our
    /// reading.*
    pub fn reserve(&self, model: AirModel) -> f64 {
        match model {
            AirModel::Co2 { .. } => (1.0 - self.co2).clamp(0.0, 1.0),
            AirModel::Oxygen { .. } => self.bottled.clamp(0.0, 1.0),
        }
    }

    /// The packs' breathing apparatus is in use: the oxygen is down to 17 % and bottles are
    /// left (OAE: "the engineer asks for breathing apparatus"); never in the CO2 model.
    pub fn on_bottles(&self, model: AirModel) -> bool {
        matches!(model, AirModel::Oxygen { .. })
            && self.oxygen <= O2_BOTTLED + 1e-9
            && self.bottled > 0.0
    }
}

/// What raises or lowers the breathing rate.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Work {
    /// Men aboard (alive); `None` for a boat without a crew model (the reference crew,
    /// scaled with the boat's volume).
    pub men: Option<f64>,
    /// The boat's submerged mass (kg; its volume).
    pub submerged_mass: f64,
    /// Torpedoes are being reloaded.
    pub reloading: bool,
    /// The crew repairs or fights flooding.
    pub repairing: bool,
    /// Rigged for silent running.
    pub silent: bool,
}

/// Breathing rate relative to the reference boat at normal work: crew / [`REF_CREW`] over
/// volume / [`REF_SUBMERGED_MASS`] (more men use the air faster, a bigger hull holds more
/// of it; the documents: consumption by crew number, bottles by boat type), × the work
/// loads ([`RELOAD_LOAD`], [`REPAIR_LOAD`], [`SILENT_LOAD`]).
pub fn breathing(w: &Work) -> f64 {
    let volume = if w.submerged_mass > 0.0 {
        w.submerged_mass / REF_SUBMERGED_MASS
    } else {
        1.0
    };
    let crew = w.men.map_or(volume, |m| m / REF_CREW);
    let mut load = crew / volume;
    if w.reloading {
        load *= 1.0 + RELOAD_LOAD;
    }
    if w.repairing {
        load *= 1.0 + REPAIR_LOAD;
    }
    if w.silent {
        load *= SILENT_LOAD;
    }
    load
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: f64 = 3600.0;

    /// Hours until `done` holds, breathing at `load` in 60 s steps.
    fn hours_until(
        model: AirModel,
        load: f64,
        mut a: Atmosphere,
        done: impl Fn(&Atmosphere) -> bool,
    ) -> f64 {
        let mut t = 0.0;
        while !done(&a) && t < 1000.0 * HOUR {
            a.breathe(model, load, 60.0);
            t += 60.0;
        }
        t / HOUR
    }

    #[test]
    fn stock_co2_reaches_the_limit_in_40_hours() {
        let m = AirModel::default();
        let h = hours_until(m, 1.0, Atmosphere::default(), |a| a.co2 >= 1.0);
        assert!((h - 40.0).abs() < 0.05, "{h}");
        let mut a = Atmosphere::default();
        a.breathe(m, 1.0, 40.0 * HOUR);
        assert!((a.gauge(m) - 1.0).abs() < 1e-9 && (a.distress(m) - 1.0).abs() < 1e-9);
        a.co2 = 0.5;
        assert_eq!(a.distress(m), 0.0);
        // Venting on the surface clears the limit in VENT_TIME.
        a.co2 = 1.0;
        a.vent(VENT_TIME);
        assert_eq!(a.co2, 0.0);
    }

    #[test]
    fn oxygen_timeline_renewable_then_bottled() {
        // GWX factors 2 and 2.5: 12 h to 17 %, then 125 h of bottles.
        let m = AirModel::oxygen(2.0, 2.5);
        let to17 = hours_until(m, 1.0, Atmosphere::default(), |a| a.oxygen <= O2_BOTTLED);
        assert!((to17 - 12.0).abs() < 0.05, "{to17}");
        let empty = hours_until(m, 1.0, Atmosphere::default(), |a| a.bottled <= 0.0);
        assert!((empty - 137.0).abs() < 0.1, "{empty}");
        // Bottles hold 17 % until empty, the gauge rises as they empty.
        let mut a = Atmosphere::default();
        a.breathe(m, 1.0, 74.5 * HOUR);
        assert!((a.oxygen - O2_BOTTLED).abs() < 1e-9 && (a.bottled - 0.5).abs() < 1e-3);
        assert!((a.gauge(m) - 0.5).abs() < 1e-3);
        assert_eq!(a.distress(m), 0.0);
        // Then the oxygen falls on at the renewable rate: 13 % (distress 1) 12 h later.
        let mut b = Atmosphere { bottled: 0.0, ..a };
        b.oxygen = O2_BOTTLED;
        b.breathe(m, 1.0, 12.0 * HOUR);
        assert!((b.oxygen - O2_LOSSES).abs() < 1e-6, "{}", b.oxygen);
        assert!((b.distress(m) - 1.0).abs() < 1e-6);
        // Surfacing restores 21 % but not the bottles.
        b.vent(2.0 * VENT_TIME);
        assert_eq!(b.oxygen, O2_NORMAL);
        assert_eq!(b.bottled, 0.0);
    }

    #[test]
    fn oae_renewable_factor() {
        let m = AirModel::oxygen(3.5, 1.0);
        let to17 = hours_until(m, 1.0, Atmosphere::default(), |a| a.oxygen <= O2_BOTTLED);
        assert!((to17 - 21.0).abs() < 0.05, "{to17}");
        let bottles = hours_until(m, 1.0, Atmosphere::default(), |a| a.bottled <= 0.0) - to17;
        assert!((bottles - 50.0).abs() < 0.1, "{bottles}");
    }

    #[test]
    fn work_changes_the_rate() {
        let base = Work {
            men: Some(REF_CREW),
            submerged_mass: REF_SUBMERGED_MASS,
            ..Work::default()
        };
        assert!((breathing(&base) - 1.0).abs() < 1e-12);
        let busy = Work {
            reloading: true,
            repairing: true,
            ..base
        };
        assert!(breathing(&busy) > 1.5);
        let silent = Work {
            silent: true,
            ..base
        };
        assert!(breathing(&silent) < 1.0);
        // Twice the volume, the same crew: half the rate; no crew model: the reference.
        let big = Work {
            submerged_mass: 2.0 * REF_SUBMERGED_MASS,
            ..base
        };
        assert!((breathing(&big) - 0.5).abs() < 1e-12);
        let ai = Work {
            men: None,
            submerged_mass: 2.0 * REF_SUBMERGED_MASS,
            ..Work::default()
        };
        assert!((breathing(&ai) - 1.0).abs() < 1e-12);
    }
}
