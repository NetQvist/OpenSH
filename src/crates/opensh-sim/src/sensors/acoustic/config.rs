//! Hydrophone and sonar sets and the acoustic configuration from the data (part of
//! [`super`]).

use super::*;

/// What an acoustic set does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AcousticKind {
    /// Passive listening: bearing only.
    Hydrophone,
    /// Active sonar (echo ranging): range and bearing, betrays the sender.
    Sonar,
}

/// One hydrophone or sonar set with the limits of its library entry. Angles in radians.
#[derive(Debug, Clone, PartialEq)]
pub struct AcousticSet {
    /// Library node name (e.g. a sonar mark), or a generic name.
    pub name: String,
    /// Passive or active.
    pub kind: AcousticKind,
    /// Closest range (m; `MinRange`, 0 for the boat's sets).
    pub min_range: f64,
    /// Range against the reference target (m; `MaxRange`); never exceeded.
    pub max_range: f64,
    /// Target keel heights it detects (m, negative = below the sea; `MinHeight`,
    /// `MaxHeight`).
    pub target_heights: (f64, f64),
    /// Listener keel heights at which it works (`MinSensorHeight`, `MaxSensorHeight`;
    /// boat sets only), `None` = always.
    pub sensor_heights: Option<(f64, f64)>,
    /// Relative bearings it covers, either side of the bow (`MinBearing`..`MaxBearing`,
    /// read by [`bow_arc`]: the minimum never above the maximum).
    pub bearings: (f64, f64),
    /// Elevations it covers: π/2 = horizontal, larger = below (`MinElevation`..
    /// `MaxElevation`; reading Likely: 90°..100° makes the historical close-range blind
    /// spot of early sonars).
    pub elevations: (f64, f64),
    /// Width of a manual ping's beam (boat sets: `SweepArc`); 0 = the whole arc.
    pub beam: f64,
    /// The set's own `Sensitivity` (AI sets; 0: none): replaces `Sim.cfg`'s when not zero
    /// (twoteam/ai_escorts_spec_two_team.md 2.3, 2.5 (A)).
    pub raw_sensitivity: f64,
    /// `SweepPeriod` (s; boat sets, 0 = none): with `SweepArc` and `ProbInsideArc` the crew
    /// rule's base rate (twoteam/ai_escorts_spec_two_team.md 2.5, the player's crew (A)).
    pub sweep_period: f64,
    /// `ProbInsideArc` (boat sets).
    pub prob_in_beam: f64,
    /// `PreciseRange` (m; boat sets): the crew's range line starts there.
    pub precise_range: f64,
    /// `Surface` (m²; boat sets): the crew's aspect term's needed area at `MaxRange`.
    pub surface: f64,
    /// `RPMDetLevel` (boat sets): a target below this share of its full revolutions is
    /// not heard (twoteam/behaviour_spec_two_team.md 3.2 (A); 0 = no gate).
    pub rpm_level: f64,
}

pub(super) fn deg(d: f64) -> f64 {
    d.to_radians()
}

/// Bearing limits written either side of the bow (`MinBearing`..`MaxBearing` of the AI
/// records, the first `Bearing` window of the boats' sets; degrees off the bow on both
/// sides) as radians. This form does not run across north: a record whose minimum exceeds
/// its maximum is logged and read as 0..max, the arc over the bow (*ours*; for a boat set's
/// window written across north, `340..20`, that is its own short arc, 20° either side).
pub fn bow_arc(record: &str, min_deg: f64, max_deg: f64) -> (f64, f64) {
    if min_deg > max_deg {
        tracing::warn!(
            record,
            min_deg,
            max_deg,
            "bearing limits with the minimum above the maximum; read as 0..maximum"
        );
        return (0.0, max_deg.to_radians());
    }
    (min_deg.to_radians(), max_deg.to_radians())
}

impl AcousticSet {
    /// The generic AI hydrophone (`AI_Hydrophone`, stock data).
    pub fn ai_hydrophone() -> Self {
        Self {
            name: "AI_Hydrophone".into(),
            kind: AcousticKind::Hydrophone,
            min_range: 10.0,
            max_range: 6000.0,
            target_heights: (-300.0, -10.0),
            sensor_heights: None,
            bearings: (0.0, deg(135.0)),
            elevations: (deg(80.0), deg(170.0)),
            beam: 0.0,
            raw_sensitivity: 0.0,
            sweep_period: 0.0,
            prob_in_beam: 0.0,
            precise_range: 0.0,
            surface: 0.0,
            rpm_level: 0.0,
        }
    }

    /// The generic AI sonar (`AI_Sonar`, stock data).
    pub fn ai_sonar() -> Self {
        Self {
            name: "AI_Sonar".into(),
            kind: AcousticKind::Sonar,
            min_range: 100.0,
            max_range: 4000.0,
            bearings: (0.0, deg(90.0)),
            elevations: (deg(90.0), deg(100.0)),
            ..Self::ai_hydrophone()
        }
    }

    /// The boat's first hydrophone (the `GHG` group listener, stock `Sensors.dat`).
    pub fn boat_hydrophone() -> Self {
        Self {
            name: "GHG".into(),
            kind: AcousticKind::Hydrophone,
            min_range: 0.0,
            max_range: 20_000.0,
            target_heights: (-300.0, 0.0),
            sensor_heights: Some((-500.0, -8.0)),
            bearings: (deg(10.0), deg(150.0)),
            elevations: (0.0, deg(360.0)),
            beam: deg(16.0),
            raw_sensitivity: 0.0,
            sweep_period: 30.0,
            prob_in_beam: 0.95,
            precise_range: 0.0,
            surface: 0.0,
            rpm_level: 0.25,
        }
    }

    /// The boat's active sonar upgrade (the `SGerat` set, stock `Sensors.dat`; fitted
    /// from 1942 by the upgrade tables, `notes/content/rules/boats.md`).
    pub fn boat_sonar() -> Self {
        Self {
            name: "SGerat".into(),
            kind: AcousticKind::Sonar,
            min_range: 0.0,
            max_range: 4000.0,
            target_heights: (-300.0, 0.0),
            sensor_heights: Some((-500.0, -5.0)),
            bearings: (0.0, deg(120.0)),
            elevations: (0.0, deg(360.0)),
            beam: deg(5.0),
            raw_sensitivity: 0.0,
            sweep_period: 10.0,
            prob_in_beam: 0.95,
            precise_range: 0.0,
            surface: 50.0,
            rpm_level: 0.0,
        }
    }
}

/// The constants of one acoustic family (`Sim.cfg` section × `Sensors.cfg` family).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AcousticFamily {
    /// Shortest detection time (s).
    pub detection_time: f64,
    /// At sensitivity × effective range the detection time doubles (`Sim.cfg`
    /// `Sensitivity`: stock 0.03, the packs 0.04). The hydrophone's also sets a boat's noise
    /// ([`AcousticConfig::boat_noise`]).
    pub sensitivity: f64,
    /// `Sim.cfg` waves factor.
    pub waves: f64,
    /// `Sim.cfg` speed factor (m/s; the file gives knots): hydrophone = the speed of the
    /// reference target and of the listener's own-noise scale; sonar = the own speed at
    /// which the set is deaf (reading Likely; history agrees, see the doc).
    pub speed_reference: f64,
    /// `Sim.cfg` noise factor (hydrophone).
    pub noise: f64,
    /// `Sim.cfg` enemy surface factor (sonar, m²): reference echo area.
    pub surface_reference: f64,
    /// `Sensors.cfg` range factor.
    pub range_factor: f64,
    /// `Sensors.cfg` waves factor.
    pub family_waves: f64,
    /// `Sensors.cfg` (own) speed factor.
    pub family_speed: f64,
    /// `Sensors.cfg` aspect weight.
    pub family_aspect: f64,
    /// `Sensors.cfg` noise factor.
    pub family_noise: f64,
    /// `Sensors.cfg` already tracking modifier.
    pub tracking_modifier: f64,
    /// `Sensors.cfg` decay time (s).
    pub tracking_decay: f64,
}

/// Acoustic constants; defaults are the stock values.
#[derive(Debug, Clone, PartialEq)]
pub struct AcousticConfig {
    /// Hydrophone family.
    pub hydrophone: AcousticFamily,
    /// Active sonar family.
    pub sonar: AcousticFamily,
    /// How long a hydrophone contact is kept unheard (s; `Contacts.cfg` imprecise decay).
    pub hydrophone_decay: f64,
    /// How long a sonar contact is kept without an echo (s; `Sim.cfg [Sonar] Lose time`).
    pub sonar_decay: f64,
    /// Speed class thresholds of merchants (m/s; `[ContactSpeeds] Merchant`).
    pub merchant_speeds: [f64; 4],
    /// Speed class thresholds of warships, U-boats included (m/s; `Warship`).
    pub warship_speeds: [f64; 4],
}

/// A first report's "Short range" below this, metres (twoteam/crew_reports_spec_two_team.md
/// 3.3 (A): fixed, not `Contacts.cfg [ContactRange]`).
pub const FIRST_REPORT_SHORT_M: f64 = 1000.0;
/// A first report's "Medium range" below this, metres (same citation).
pub const FIRST_REPORT_MEDIUM_M: f64 = 3000.0;

/// The range class of `range` metres in a first report (the watch officer's sighting, the
/// radar contact, the sound man's first report): below [`FIRST_REPORT_SHORT_M`] short,
/// below [`FIRST_REPORT_MEDIUM_M`] medium, else long, whatever the distance.
pub fn first_report_class(range: f64) -> RangeClass {
    if range < FIRST_REPORT_SHORT_M {
        RangeClass::Short
    } else if range < FIRST_REPORT_MEDIUM_M {
        RangeClass::Medium
    } else {
        RangeClass::Long
    }
}

impl Default for AcousticConfig {
    fn default() -> Self {
        Self {
            hydrophone: AcousticFamily {
                detection_time: 1.0,
                sensitivity: 0.03,
                waves: 0.5,
                speed_reference: 15.0 * KNOT,
                noise: 1.0,
                surface_reference: 0.0,
                range_factor: 1.0,
                family_waves: 0.2,
                family_speed: 0.5,
                family_aspect: 0.0,
                family_noise: 0.5,
                tracking_modifier: 20.0,
                tracking_decay: 150.0,
            },
            sonar: AcousticFamily {
                detection_time: 20.0,
                sensitivity: 0.03,
                waves: 0.5,
                speed_reference: 20.0 * KNOT,
                noise: 0.0,
                surface_reference: 200.0,
                range_factor: 1.0,
                family_waves: 0.0,
                family_speed: 0.0,
                family_aspect: 1.0,
                family_noise: 0.0,
                tracking_modifier: 20.0,
                tracking_decay: 150.0,
            },
            hydrophone_decay: 600.0,
            sonar_decay: 30.0,
            merchant_speeds: [0.1 * KNOT, 8.0 * KNOT, 12.0 * KNOT, 35.0 * KNOT],
            warship_speeds: [0.1 * KNOT, 8.0 * KNOT, 19.0 * KNOT, 35.0 * KNOT],
        }
    }
}

impl AcousticConfig {
    /// Reads `Sim.cfg`, `Sensors.cfg` and `Contacts.cfg`; missing keys keep the stock
    /// default (logged).
    pub fn load(vfs: &Vfs) -> Self {
        let mut c = Self::default();
        let read = |path: &str| match vfs.read(path) {
            Ok(bytes) => Some(Ini::parse(&bytes, Comments::Inline)),
            Err(e) => {
                tracing::warn!("{path}: {e}; acoustic sensor defaults used");
                None
            }
        };
        let set = |ini: &Option<Ini>, section: &str, key: &str, field: &mut f64| match ini
            .as_ref()
            .and_then(|i| i.section(section)?.get_f64(key))
        {
            Some(v) => *field = v,
            None => tracing::warn!("[{section}] {key} missing; default {field} used"),
        };
        let knots = |ini: &Option<Ini>, section: &str, key: &str, field: &mut f64| {
            let mut kn = *field / KNOT;
            set(ini, section, key, &mut kn);
            *field = kn * KNOT;
        };
        let sim = read("data/Cfg/Sim.cfg");
        let sensors = read("data/Cfg/Sensors.cfg");
        for (section, fam) in [("Hydrophone", &mut c.hydrophone), ("Sonar", &mut c.sonar)] {
            set(&sim, section, "Detection time", &mut fam.detection_time);
            set(&sim, section, "Sensitivity", &mut fam.sensitivity);
            set(&sim, section, "Waves factor", &mut fam.waves);
            knots(&sim, section, "Speed factor", &mut fam.speed_reference);
            let p = "SensorParameters";
            set(
                &sensors,
                p,
                &format!("{section} range factor"),
                &mut fam.range_factor,
            );
            set(
                &sensors,
                p,
                &format!("{section} waves factor"),
                &mut fam.family_waves,
            );
            set(
                &sensors,
                p,
                &format!("{section} speed factor"),
                &mut fam.family_speed,
            );
            set(
                &sensors,
                p,
                &format!("{section} aspect"),
                &mut fam.family_aspect,
            );
            set(
                &sensors,
                p,
                &format!("{section} noise factor"),
                &mut fam.family_noise,
            );
            set(
                &sensors,
                p,
                &format!("{section} already tracking modifier"),
                &mut fam.tracking_modifier,
            );
            set(
                &sensors,
                p,
                &format!("{section} decay time"),
                &mut fam.tracking_decay,
            );
        }
        set(&sim, "Hydrophone", "Noise factor", &mut c.hydrophone.noise);
        set(
            &sim,
            "Sonar",
            "Enemy surface factor",
            &mut c.sonar.surface_reference,
        );
        set(&sim, "Sonar", "Lose time", &mut c.sonar_decay);
        let contacts = read("data/Cfg/Contacts.cfg");
        set(
            &contacts,
            "ContactSettings",
            "Decay Time For Imprecise Sensor Contacts",
            &mut c.hydrophone_decay,
        );
        let speeds = |key: &str, field: &mut [f64; 4]| {
            let v: Option<Vec<f64>> = contacts
                .as_ref()
                .and_then(|i| i.get("ContactSpeeds", key))
                .map(|s| {
                    s.split(',')
                        .filter_map(|x| x.trim().parse::<f64>().ok())
                        .collect()
                });
            match v {
                Some(v) if v.len() == 4 => {
                    for (f, x) in field.iter_mut().zip(v) {
                        *f = x * KNOT;
                    }
                }
                _ => tracing::warn!("[ContactSpeeds] {key} missing; default used"),
            }
        };
        speeds("Merchant", &mut c.merchant_speeds);
        speeds("Warship", &mut c.warship_speeds);
        c
    }

    /// A boat's noise as the enemy hears it ([`boat_noise`]) with this data set's hydrophone
    /// `Sensitivity` (`Sim.cfg [Hydrophone]`, [`AcousticFamily::sensitivity`]).
    pub fn boat_noise(
        &self,
        share: f64,
        engine: f64,
        motor: f64,
        screws: u32,
        silent: bool,
    ) -> f64 {
        boat_noise(
            self.hydrophone.sensitivity,
            share,
            engine,
            motor,
            screws,
            silent,
        )
    }

    /// The range class of `range` metres in a first report: fixed limits, not
    /// `Contacts.cfg [ContactRange]` (that serves the sound man's reports on request;
    /// twoteam/crew_reports_spec_two_team.md 3.3 (A), 6.7 (A)).
    pub fn range_class(&self, range: f64) -> RangeClass {
        first_report_class(range)
    }

    /// The speed class of a unit of `class` at `speed` m/s.
    pub fn speed_class(&self, class: ContactClass, speed: f64) -> SpeedClass {
        let t = match class {
            ContactClass::Merchant => &self.merchant_speeds,
            ContactClass::Warship => &self.warship_speeds,
        };
        let s = speed.abs();
        if s < t[0] {
            SpeedClass::Stationary
        } else if s < t[1] {
            SpeedClass::Slow
        } else if s < t[2] {
            SpeedClass::Medium
        } else if s < t[3] {
            SpeedClass::Fast
        } else {
            SpeedClass::VeryFast
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bow_arcs_never_run_across_north() {
        let r = |d: f64| d.to_radians();
        assert_eq!(bow_arc("ok", 10.0, 150.0), (r(10.0), r(150.0)));
        assert_eq!(bow_arc("all round", 0.0, 180.0), (0.0, r(180.0)));
        // The minimum above the maximum: the arc over the bow up to the maximum.
        assert_eq!(bow_arc("inverted", 340.0, 20.0), (0.0, r(20.0)));
        assert_eq!(bow_arc("inverted", 90.0, 45.0), (0.0, r(45.0)));
    }
}
