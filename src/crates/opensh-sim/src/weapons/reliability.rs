//! Torpedo reliability (pure functions): pistols, duds, premature detonations, depth-keeping
//! errors and circular runners by date, and the drive (steam or electric) that decides
//! whether a torpedo leaves a visible wake. Model and sources: `documentation/simulation/weapons.md`,
//! "Weapons" (Pistols and failures); history: `notes/history/torpedoes.md`.
//!
//! The data has the realism switch `DudTorpedoes` but no rates (the stock `.sim`/`.cfg`
//! files carry no pistol angle limits or failure chances). The model is the owner's
//! description (2026-12-12): no special 1939-41 penalty; early torpedoes stay unreliable
//! until July 1943 and then improve in one step; the impact pistol fails by angle band; the
//! magnetic pistol pre-detonates in rough seas. With `DudTorpedoes` off the rates are a
//! quarter ([`OPTION_OFF_SCALE`], [`Reliability::scaled`]).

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
    /// An armed contact 40-70 degrees off square fails to fire (impact pistol, middle band;
    /// a data set's own table replaces it).
    pub impact_dud: f64,
    /// The same for a hit within 40 degrees of square.
    pub impact_square: f64,
    /// A magnetic pistol fires early, somewhere on the run after arming, in a heavy sea
    /// ([`HEAVY_SEA`]).
    pub magnetic_premature: f64,
    /// The same in a calm sea.
    pub magnetic_premature_calm: f64,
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
        impact_square: 0.0,
        magnetic_premature: 0.0,
        magnetic_premature_calm: 0.0,
        magnetic_failure: 0.0,
        depth_error: 0.0,
        circular: 0.0,
    };

    /// The failure chances times `f` (depth error and circular runs unchanged).
    pub fn scaled(self, f: f64) -> Reliability {
        Reliability {
            impact_dud: self.impact_dud * f,
            impact_square: self.impact_square * f,
            magnetic_premature: self.magnetic_premature * f,
            magnetic_premature_calm: self.magnetic_premature_calm * f,
            magnetic_failure: self.magnetic_failure * f,
            ..self
        }
    }
}

/// Share of the failure rates that remain with `DudTorpedoes` off (the owner: about a
/// quarter).
pub const OPTION_OFF_SCALE: f64 = 0.25;
/// Date from which the torpedoes improve, in one step (the owner: July 1943).
pub const IMPROVED_FROM: u32 = 19430701;
/// Significant wave height (m) of a heavy sea for the magnetic pistol. *(guess)*
pub const HEAVY_SEA: f64 = 5.0;
/// A hit this far (radians) or less off square is in the best band (owner: ~40 degrees).
pub const SQUARE_BAND: f64 = 40.0 * PI / 180.0;
/// A hit more than this far off square always fails, the torpedo bounces (owner: ~70).
pub const BOUNCE_BAND: f64 = 70.0 * PI / 180.0;

/// HISTORICAL: the G7e ran about 6 ft (1.8 m) deeper than set until the cause was found in
/// January 1942 (`notes/history/torpedoes.md` [C]).
pub const DEPTH_ERROR: f64 = 1.8;
/// Contact firing needs at least this angle between track and hull (owner: more than 70°
/// off square bounces); flatter hits are duds.
pub const MIN_IMPACT_ANGLE: f64 = PI / 2.0 - BOUNCE_BAND;
/// GUESS: depth below the keel within which the magnetic pistol senses a hull (manual p. 41:
/// set draught + 1–2 m; too deep and the field is not sensed). To be measured.
pub const MAGNETIC_RANGE: f64 = 2.5;
/// GUESS: an under-keel detonation acts as this many warheads on the hull (manual p. 41:
/// it vents the whole blast into the ship; one such hit can sink a battleship). With the
/// damage model's hit points three warheads break ships up to about 32 000 t.
pub const UNDER_KEEL_FACTOR: f64 = 3.0;
/// GUESS: per-shot chance of a circular run (no figure found in our sources).
pub const CIRCULAR_CHANCE: f64 = 0.005;

/// HISTORICAL: date the G7e depth fault counts as fixed: found 1942-01-30, summarised in a
/// memorandum of 1942-02-09 ([C]); from the next day on.
pub const DEPTH_FIX: u32 = 19420210;
/// HISTORICAL: the steam torpedoes' depth fault counts as solved from this date ([W]).
const STEAM_DEPTH_FIX: u32 = 19400801;
/// Single guess-free figure of the owner: a hit within [`SQUARE_BAND`] of square fails 1/100.
const SQUARE_DUD: f64 = 0.01;

/// The reliability of a torpedo with `propulsion` fired on `date` (`YYYYMMDD`): the owner's
/// two periods, before and from [`IMPROVED_FROM`].
pub fn reliability(date: u32, propulsion: Propulsion) -> Reliability {
    let early = date < IMPROVED_FROM;
    let depth_error = match propulsion {
        Propulsion::Electric if date < DEPTH_FIX => DEPTH_ERROR,
        Propulsion::Electric => 0.0,
        _ if date < STEAM_DEPTH_FIX => DEPTH_ERROR,
        _ => 0.0,
    };
    Reliability {
        impact_dud: if early { 1.0 / 3.0 } else { 0.05 },
        impact_square: SQUARE_DUD,
        // Owner: rarely in calm, a good share in a heavy sea; far steadier from mid-1943.
        magnetic_premature: if early { 0.5 } else { 0.1 },
        magnetic_premature_calm: if early { 0.02 } else { 0.01 },
        // GUESS: the owner gave no figure for a magnetic pistol that fails to sense.
        magnetic_failure: if early { 0.10 } else { 0.05 },
        depth_error,
        circular: CIRCULAR_CHANCE,
    }
}

/// Chance that a magnetic pistol fires early in a sea of `significant_height` metres:
/// from the calm to the heavy-sea rate, linearly up to [`HEAVY_SEA`].
pub fn premature_chance(r: &Reliability, significant_height: f64) -> f64 {
    let t = (significant_height.max(0.0) / HEAVY_SEA).min(1.0);
    r.magnetic_premature_calm + (r.magnetic_premature - r.magnetic_premature_calm) * t
}

/// The dud chance of an armed contact hitting a hull at `impact_angle` (radians between the
/// torpedo's track and the hull's axis): by the angle off square (90° minus the track to
/// axis angle): up to [`SQUARE_BAND`] `square`; up to [`BOUNCE_BAND`] `middle`; worse
/// always fails (bounces). A zero `middle` is a perfect pistol (a data set's table without failures).
pub fn impact_dud_chance(square: f64, middle: f64, impact_angle: f64) -> f64 {
    if middle <= 0.0 {
        return 0.0;
    }
    let off = PI / 2.0 - impact_angle.sin().abs().asin();
    if off <= SQUARE_BAND {
        square.min(middle)
    } else if off <= BOUNCE_BAND {
        middle
    } else {
        1.0
    }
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
        let early = reliability(19391015, Propulsion::Electric);
        assert_eq!(early, {
            let mut e = reliability(19420101, Propulsion::Electric);
            e.depth_error = DEPTH_ERROR;
            e
        });
        assert_eq!(early.depth_error, DEPTH_ERROR);
        assert!((early.impact_dud - 1.0 / 3.0).abs() < 1e-12);
        let late = reliability(19430701, Propulsion::Steam);
        assert_eq!((late.impact_dud, late.depth_error), (0.05, 0.0));
        assert_eq!(
            reliability(19430630, Propulsion::Steam).impact_dud,
            early.impact_dud
        );
        assert_eq!(
            reliability(19420115, Propulsion::Electric).depth_error,
            DEPTH_ERROR
        );
        assert_eq!(reliability(19420301, Propulsion::Electric).depth_error, 0.0);
        assert_eq!(
            reliability(19400301, Propulsion::Steam).depth_error,
            DEPTH_ERROR
        );
        assert_eq!(reliability(19401001, Propulsion::Steam).depth_error, 0.0);
    }

    #[test]
    fn impact_angle_bands() {
        let r = reliability(19411001, Propulsion::Steam);
        let at = |off_deg: f64| {
            let track_to_axis = (90.0 - off_deg).to_radians();
            impact_dud_chance(r.impact_square, r.impact_dud, track_to_axis)
        };
        assert_eq!(at(0.0), 0.01);
        assert_eq!(at(39.0), 0.01);
        assert!((at(41.0) - 1.0 / 3.0).abs() < 1e-12);
        assert!((at(69.0) - 1.0 / 3.0).abs() < 1e-12);
        assert_eq!(at(71.0), 1.0);
        assert_eq!(at(89.0), 1.0);
        // Hit from the other side: the same.
        assert_eq!(impact_dud_chance(0.01, 0.2, -PI / 2.0), 0.01);
        assert_eq!(impact_dud_chance(0.0, 0.0, 0.0), 0.0);
    }

    /// Fraction of `n` rolls below `p`, from a fixed-seed generator.
    fn monte_carlo(p: f64, n: u32, seed: u64) -> f64 {
        let mut x = seed;
        let mut hits = 0;
        for _ in 0..n {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            if ((x >> 11) as f64 / (1u64 << 53) as f64) < p {
                hits += 1;
            }
        }
        f64::from(hits) / f64::from(n)
    }

    #[test]
    fn failure_rates_by_band_and_date() {
        let n = 40_000;
        for (date, mid) in [(19411001, 1.0 / 3.0), (19440101, 0.05)] {
            let r = reliability(date, Propulsion::Steam);
            let band = |off: f64, seed| {
                let p = impact_dud_chance(r.impact_square, r.impact_dud, (90.0 - off).to_radians());
                monte_carlo(p, n, seed)
            };
            assert!((band(10.0, 1) - 0.01).abs() < 0.003, "{date}");
            assert!((band(55.0, 2) - mid).abs() < 0.012, "{date}");
            assert_eq!(band(80.0, 3), 1.0);
        }
    }

    #[test]
    fn magnetic_premature_by_sea_and_date() {
        let n = 40_000;
        let early = reliability(19420101, Propulsion::Steam);
        let late = reliability(19440101, Propulsion::Steam);
        let calm = monte_carlo(premature_chance(&early, 0.0), n, 4);
        let heavy = monte_carlo(premature_chance(&early, 6.0), n, 5);
        assert!(calm < 0.04 && heavy > 0.45, "{calm} {heavy}");
        assert!(premature_chance(&early, 2.5) > calm && premature_chance(&early, 2.5) < heavy);
        let late_heavy = monte_carlo(premature_chance(&late, 6.0), n, 6);
        assert!(
            late_heavy < 0.12 && late_heavy < heavy / 3.0,
            "{late_heavy}"
        );
    }

    #[test]
    fn option_off_is_a_quarter() {
        let n = 80_000;
        let r = reliability(19411001, Propulsion::Steam);
        let off = r.scaled(OPTION_OFF_SCALE);
        let rate = |r: &Reliability, off_deg: f64, seed| {
            let p = impact_dud_chance(r.impact_square, r.impact_dud, (90.0 - off_deg).to_radians());
            monte_carlo(p, n, seed)
        };
        let (on_mid, off_mid) = (rate(&r, 55.0, 7), rate(&off, 55.0, 8));
        assert!((off_mid / on_mid - 0.25).abs() < 0.03, "{on_mid} {off_mid}");
        assert_eq!(
            premature_chance(&off, 6.0),
            premature_chance(&r, 6.0) * 0.25
        );
        assert_eq!(off.depth_error, r.depth_error);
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
    }
}
