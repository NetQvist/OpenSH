//! Torpedo reliability (pure functions): pistols, duds, premature detonations, depth-keeping
//! errors and circular runners by date, and the drive (steam or electric) that decides
//! whether a torpedo leaves a visible wake. Model and sources: `documentation/simulation.md`,
//! "Weapons" (Pistols and failures); history: `notes/history/torpedoes.md`.
//!
//! The data has the realism switch `DudTorpedoes` but no rates; the manual describes the
//! failure modes (p. 41, 51); the rates below are our own, anchored to the dated history
//! where it gives a figure and marked *guess* where it does not. With `DudTorpedoes` off
//! every torpedo is [`Reliability::PERFECT`].

use std::f64::consts::PI;

/// Pistol setting (manual p. 20: I = impact only, M = magnetic plus impact).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pistol {
    /// Impact only.
    #[default]
    Impact,
    /// Magnetic plus impact: detonates under the keel when the torpedo passes beneath a
    /// hull close enough to sense it; a contact still fires the impact pistol.
    Magnetic,
}

/// How a torpedo is driven, from its designation in the data (the library node name:
/// `G7a_TI` steam, `G7e_TII`/`G7es_TV` electric, `G7ut_TVII` turbine).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Propulsion {
    /// Steam (`G7a`): a highly visible wake (manual p. 50).
    #[default]
    Steam,
    /// Electric (`G7e`, `G7es`): essentially wakeless (manual p. 50, 52).
    Electric,
    /// Turbine (`G7ut`): a combustion drive; leaves a wake (*Likely*, no source on its
    /// wake; treated as steam).
    Turbine,
}

impl Propulsion {
    /// The drive of a torpedo class by its designation (case-insensitive prefix; unknown
    /// names count as steam, the visible case).
    pub fn of_designation(name: &str) -> Propulsion {
        let n = name.to_ascii_lowercase();
        if n.starts_with("g7ut") {
            Propulsion::Turbine
        } else if n.starts_with("g7e") {
            Propulsion::Electric
        } else {
            Propulsion::Steam
        }
    }

    /// The torpedo leaves a wake that lookouts can see.
    pub fn leaves_wake(self) -> bool {
        !matches!(self, Propulsion::Electric)
    }
}

/// Failure chances of one torpedo (0..1) and its depth-keeping error.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reliability {
    /// An armed contact at right angles fails to fire (impact pistol).
    pub impact_dud: f64,
    /// A magnetic pistol fires early, somewhere on the run after arming.
    pub magnetic_premature: f64,
    /// A magnetic pistol fails to sense a hull it passes under.
    pub magnetic_failure: f64,
    /// The torpedo runs this many metres deeper than set.
    pub depth_error: f64,
    /// The gyro fails after the turn and the torpedo runs in circles.
    pub circular: f64,
}

impl Reliability {
    /// No failures (`DudTorpedoes` off).
    pub const PERFECT: Reliability = Reliability {
        impact_dud: 0.0,
        magnetic_premature: 0.0,
        magnetic_failure: 0.0,
        depth_error: 0.0,
        circular: 0.0,
    };
}

/// HISTORICAL: the G7e ran about 6 ft (1.8 m) deeper than set until the cause was found in
/// January 1942 (`notes/history/torpedoes.md` [C]).
pub const DEPTH_ERROR: f64 = 1.8;
/// HISTORICAL: contact firing needs at least 16° between track and hull
/// (`notes/history/torpedoes.md` [W]); flatter hits are duds.
pub const MIN_IMPACT_ANGLE: f64 = 16.0 * PI / 180.0;
/// GUESS: depth below the keel within which the magnetic pistol senses a hull (manual p. 41:
/// set draught + 1–2 m; too deep and the field is not sensed). To be measured.
pub const MAGNETIC_RANGE: f64 = 2.5;
/// GUESS: an under-keel detonation acts as this many warheads on the hull (manual p. 41:
/// it vents the whole blast into the ship; one such hit can sink a battleship). With the
/// damage model's hit points three warheads break ships up to about 32 000 t.
pub const UNDER_KEEL_FACTOR: f64 = 3.0;
/// GUESS: per-shot chance of a circular run (no figure found in our sources).
pub const CIRCULAR_CHANCE: f64 = 0.005;

/// One period of the failure history: from `from` (`YYYYMMDD`, inclusive) on.
struct Period {
    from: u32,
    impact_dud: f64,
    magnetic_premature: f64,
    magnetic_failure: f64,
    /// Depth error of steam torpedoes (electric: [`DEPTH_ERROR`] until [`DEPTH_FIX`]).
    steam_depth_error: f64,
}

/// HISTORICAL: date the G7e depth fault counts as fixed: found 1942-01-30, summarised in a
/// memorandum of 1942-02-09 ([C]); from the next day on.
pub const DEPTH_FIX: u32 = 19420210;

/// The failure periods, oldest first (sources per row in `documentation/simulation.md`).
const PERIODS: [Period; 5] = [
    // War start to the restriction of magnetic firing (1940-04-11): the torpedo crisis.
    // [C]: 30–35 % of attacks failed in the Norwegian campaign; three of three magnetic
    // prematures (Ark Royal), three of three contact failures (Nelson). Rates: per torpedo,
    // our reading of those figures.
    Period {
        from: 0,
        impact_dud: 0.30,
        magnetic_premature: 0.30,
        magnetic_failure: 0.15,
        steam_depth_error: DEPTH_ERROR,
    },
    // 1940-04-11 [C]: magnetic firing restricted; the commission reported in late July
    // 1940; [W]: contact and depth faults "mostly solved" by the end of the campaign.
    Period {
        from: 19400411,
        impact_dud: 0.30,
        magnetic_premature: 0.30,
        magnetic_failure: 0.15,
        steam_depth_error: DEPTH_ERROR,
    },
    // From August 1940: improved, still unreliable ([W]: crisis until the end of 1941).
    // GUESS rates.
    Period {
        from: 19400801,
        impact_dud: 0.10,
        magnetic_premature: 0.15,
        magnetic_failure: 0.10,
        steam_depth_error: 0.0,
    },
    // 1942: after the crisis. GUESS rates between the crisis and the British ~2 % ([H]).
    Period {
        from: 19420101,
        impact_dud: 0.05,
        magnetic_premature: 0.10,
        magnetic_failure: 0.08,
        steam_depth_error: 0.0,
    },
    // December 1942 [C], [W]: a new pistol, magnetic and contact. GUESS rates near the
    // British defect rate of about 2.2 % ([H]).
    Period {
        from: 19421201,
        impact_dud: 0.03,
        magnetic_premature: 0.03,
        magnetic_failure: 0.05,
        steam_depth_error: 0.0,
    },
];

/// The reliability of a torpedo with `propulsion` fired on `date` (`YYYYMMDD`).
pub fn reliability(date: u32, propulsion: Propulsion) -> Reliability {
    let p = PERIODS
        .iter()
        .rev()
        .find(|p| date >= p.from)
        .unwrap_or(&PERIODS[0]);
    let depth_error = match propulsion {
        Propulsion::Electric if date < DEPTH_FIX => DEPTH_ERROR,
        Propulsion::Electric => 0.0,
        _ => p.steam_depth_error,
    };
    Reliability {
        impact_dud: p.impact_dud,
        magnetic_premature: p.magnetic_premature,
        magnetic_failure: p.magnetic_failure,
        depth_error,
        circular: CIRCULAR_CHANCE,
    }
}

/// Factor on the premature chance from weather and place (manual p. 41: worse in bad
/// weather and in some regions; [C]/[W]: the fjords, high latitudes). GUESS shape:
/// 1 + significant wave height / 4 m (at most 2), doubled at or above 60° latitude.
pub fn premature_factor(significant_height: f64, latitude_deg: Option<f64>) -> f64 {
    let weather = (1.0 + significant_height.max(0.0) / 4.0).min(2.0);
    let region = if latitude_deg.is_some_and(|l| l.abs() >= 60.0) {
        2.0
    } else {
        1.0
    };
    weather * region
}

/// The dud chance of an armed contact hitting a hull at `impact_angle` (radians between
/// the torpedo's track and the hull's axis): always a dud below [`MIN_IMPACT_ANGLE`],
/// otherwise `base · (2 − sin θ)` (manual p. 51: the failure chance grows as the angle
/// departs from 90°; GUESS shape), at most 1.
pub fn impact_dud_chance(base: f64, impact_angle: f64) -> f64 {
    let s = impact_angle.sin().abs();
    if base <= 0.0 {
        return 0.0;
    }
    if s < MIN_IMPACT_ANGLE.sin() {
        return 1.0;
    }
    (base * (2.0 - s)).min(1.0)
}

/// What was decided about one torpedo at its launch (from its rolls; [`Faults::roll`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Faults {
    /// Run distance at which a magnetic pistol fires early, if it will.
    pub premature_at: Option<f64>,
    /// Run distance after which the torpedo circles (the gyro fails), if it will.
    pub circular_at: Option<f64>,
    /// The circle turns to starboard (else port).
    pub circle_starboard: bool,
    /// The magnetic pistol works (senses a hull it passes under).
    pub magnetic_works: bool,
    /// Uniform roll for the impact pistol at contact (dud if below the contact's chance).
    pub impact_roll: f64,
    /// Metres the torpedo runs deeper than set.
    pub depth_error: f64,
}

impl Faults {
    /// A torpedo without faults.
    pub const NONE: Faults = Faults {
        premature_at: None,
        circular_at: None,
        circle_starboard: true,
        magnetic_works: true,
        impact_roll: 1.0,
        depth_error: 0.0,
    };

    /// Decides the faults of one torpedo from uniform rolls `u[0..5]` in [0, 1):
    /// `pistol` as set, `premature` the (weather-scaled) premature chance, `arming` the
    /// arming distance and `planned` the expected run to the target (the premature point
    /// lies uniformly between them).
    pub fn roll(
        r: &Reliability,
        pistol: Pistol,
        premature: f64,
        arming: f64,
        planned: f64,
        u: [f64; 6],
    ) -> Faults {
        let magnetic = pistol == Pistol::Magnetic;
        let premature_at = (magnetic && u[0] < premature.min(0.95))
            .then(|| arming + u[1] * (planned - arming).max(0.0));
        let circular_at = (u[2] < r.circular).then_some(arming * 0.5);
        Faults {
            premature_at,
            circular_at,
            circle_starboard: u[3] < 0.5,
            magnetic_works: !(magnetic && u[4] < r.magnetic_failure),
            impact_roll: u[5],
            depth_error: r.depth_error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn propulsion_from_designation() {
        assert_eq!(Propulsion::of_designation("G7a_TI"), Propulsion::Steam);
        assert_eq!(Propulsion::of_designation("g7e_TII"), Propulsion::Electric);
        assert_eq!(Propulsion::of_designation("G7es_TV"), Propulsion::Electric);
        assert_eq!(Propulsion::of_designation("G7ut_TVII"), Propulsion::Turbine);
        assert!(Propulsion::Steam.leaves_wake() && !Propulsion::Electric.leaves_wake());
    }

    #[test]
    fn periods_by_date() {
        let crisis = reliability(19391015, Propulsion::Electric);
        assert_eq!(crisis.impact_dud, 0.30);
        assert_eq!(crisis.depth_error, DEPTH_ERROR);
        let late40 = reliability(19401015, Propulsion::Steam);
        assert_eq!((late40.impact_dud, late40.depth_error), (0.10, 0.0));
        assert_eq!(
            reliability(19420115, Propulsion::Electric).depth_error,
            DEPTH_ERROR
        );
        assert_eq!(reliability(19420301, Propulsion::Electric).depth_error, 0.0);
        assert_eq!(
            reliability(19430101, Propulsion::Steam).magnetic_premature,
            0.03
        );
    }

    #[test]
    fn impact_angle_shapes_the_dud_chance() {
        assert_eq!(impact_dud_chance(0.1, PI / 2.0), 0.1);
        assert!((impact_dud_chance(0.1, PI / 6.0) - 0.15).abs() < 1e-12);
        assert_eq!(impact_dud_chance(0.1, 10f64.to_radians()), 1.0);
        assert_eq!(impact_dud_chance(0.0, 0.0), 0.0);
    }

    #[test]
    fn faults_from_rolls() {
        let r = reliability(19391001, Propulsion::Steam);
        let f = Faults::roll(
            &r,
            Pistol::Magnetic,
            0.3,
            150.0,
            1150.0,
            [0.1, 0.5, 0.9, 0.2, 0.9, 0.4],
        );
        assert_eq!(f.premature_at, Some(650.0));
        assert!(f.circular_at.is_none() && f.magnetic_works && f.circle_starboard);
        let impact = Faults::roll(&r, Pistol::Impact, 0.3, 150.0, 1150.0, [0.0; 6]);
        assert!(impact.premature_at.is_none() && impact.magnetic_works);
        assert_eq!(impact.circular_at, Some(75.0));
        assert!((premature_factor(2.0, Some(65.0)) - 3.0).abs() < 1e-12);
        assert_eq!(premature_factor(20.0, None), 2.0);
    }
}
