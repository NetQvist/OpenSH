//! Torpedo reliability (pure functions): pistols, duds and premature detonations, and the
//! drive (steam or electric) that decides whether a torpedo leaves a visible wake. Model and sources: `documentation/simulation/weapons.md`,
//! "Weapons" (Pistols and failures); history: `notes/history/torpedoes.md`.
//!
//! The data has the realism switch `DudTorpedoes` but no rates. The torpedo types fall
//! into three groups by the data's `type` ([`TorpedoFamily`], [`TypeGroup`]); the only date
//! is 1 July 1943, for the `T_I` family (twoteam/behaviour_spec_two_team.md 2.6 (A)). A
//! magnetic pistol fires early at a hazard per second of sea state × the group's rating ×
//! speed (kn) ÷ range (m), so a constant hazard per metre of run past arming
//! ([`Reliability::premature_hazard`]); none in a calm. The impact pistol duds by the angle
//! off square and the group (2.7 (A), [`impact_dud_chance`]). With `DudTorpedoes` off the
//! chances are a quarter ([`OPTION_OFF_SCALE`]); a graze beyond 90 degrees always fails.
//! A working magnetic pistol never fails to sense a hull in its reach, and no torpedo runs
//! in circles or deeper than set (2.18 (A), 2.20 (A?)): the packs' failure at firing
//! (`tuning::TorpedoTuning`) is the only other failure.

use std::f64::consts::PI;

use opensh_core::units::KNOT;

/// Pistol setting (manual p. 20: I = impact only, M = magnetic plus impact).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Pistol {
    /// Impact only.
    #[default]
    Impact,
    /// Magnetic plus impact: detonates under a hull it passes beneath within its reach
    /// ([`MAGNETIC_REACH`]); a contact still fires the impact pistol.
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

/// A torpedo type by the data's `type`, the index of `Basic.cfg` `[TORPEDO_TYPEn]` (the
/// sections' comments name them in all three sets: 0 `T I`, 1 `T I FaT I`, 2 `T II`, 3
/// `T III`, 4 `T III FaT II`, 5 `T IV`, 6 `T V`, 7 `T I LuT I`, 8 `T III LuT II`, 9 `T XI`,
/// 10 `T VII`, *data*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TorpedoFamily {
    /// `T_I`, `T_I_FAT_I`, `T_I_LUT_I`: the only types with a track lookouts can see.
    TI,
    /// `T_II`.
    TII,
    /// `T_III`, `T_III_FAT_II`, `T_III_LUT_II`.
    TIII,
    /// `T_IV`, `T_V`, `T_XI`, `T_VII`.
    Late,
    /// A type index no set uses: rated as the middle group (*guess*).
    Other,
}

impl TorpedoFamily {
    /// The family of the data's `type`.
    pub fn of_type(type_index: i32) -> TorpedoFamily {
        match type_index {
            0 | 1 | 7 => TorpedoFamily::TI,
            2 => TorpedoFamily::TII,
            3 | 4 | 8 => TorpedoFamily::TIII,
            5 | 6 | 9 | 10 => TorpedoFamily::Late,
            _ => TorpedoFamily::Other,
        }
    }

    /// Lookouts can see this torpedo at all: only the `T_I` family
    /// (twoteam/ai_escorts_spec_two_team.md 6.2 (A); behaviour_spec 2.9 (A)).
    pub fn visible_track(self) -> bool {
        self == TorpedoFamily::TI
    }

    /// The failure group on `date` (`YYYYMMDD`): the `T_I` family moves from the early to
    /// the middle group on [`IMPROVED_FROM`] (twoteam/behaviour_spec_two_team.md 2.6 (A)).
    pub fn group(self, date: u32) -> TypeGroup {
        match self {
            TorpedoFamily::TI if date < IMPROVED_FROM => TypeGroup::Early,
            TorpedoFamily::TII => TypeGroup::Early,
            TorpedoFamily::TI | TorpedoFamily::TIII | TorpedoFamily::Other => TypeGroup::Middle,
            TorpedoFamily::Late => TypeGroup::Late,
        }
    }
}

/// The failure groups of twoteam/behaviour_spec_two_team.md 2.6 and 2.7 (A).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeGroup {
    /// The `T_I` family before 1 July 1943, `T_II`.
    Early,
    /// The `T_III` family; the `T_I` family from 1 July 1943.
    Middle,
    /// `T_IV`, `T_V`, `T_XI`, `T_VII`.
    Late,
}

impl TypeGroup {
    /// The magnetic pistol's premature rating (2.6 (A): 0.5 / 0.15 / 0.05).
    pub fn rating(self) -> f64 {
        match self {
            TypeGroup::Early => 0.5,
            TypeGroup::Middle => 0.15,
            TypeGroup::Late => 0.05,
        }
    }

    /// The column of [`IMPACT_BANDS`].
    fn column(self) -> usize {
        self as usize
    }
}

/// Failure chances of one torpedo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reliability {
    /// The type's failure group on the firing date.
    pub group: TypeGroup,
    /// Share of the chances that remain (1, or [`OPTION_OFF_SCALE`] with `DudTorpedoes`
    /// off).
    pub scale: f64,
}

impl Reliability {
    /// The failure chances times `f`.
    pub fn scaled(self, f: f64) -> Reliability {
        Reliability {
            scale: self.scale * f,
            ..self
        }
    }

    /// The magnetic pistol's premature hazard per metre of run past arming, in a sea of
    /// `sea_state` (the enemy's wave figure, WMO 0..9) for a speed setting of `range`
    /// metres: sea state × rating × speed (kn) ÷ range per second
    /// (twoteam/behaviour_spec_two_team.md 2.6 (A)), so sea state × rating ÷ (range ×
    /// [`KNOT`] m/s per kn) per metre at any speed. 0 in a calm.
    pub fn premature_hazard(&self, sea_state: f64, range: f64) -> f64 {
        if range <= 0.0 {
            return 0.0;
        }
        sea_state.max(0.0) * self.group.rating() * self.scale / (range * KNOT)
    }

    /// The dud chance of an armed contact `off_square` radians off square to the face it
    /// strikes ([`impact_dud_chance`]); below 90 degrees times [`Reliability::scale`].
    pub fn impact_dud(&self, off_square: f64) -> f64 {
        let p = impact_dud_chance(self.group, off_square);
        if off_square > PI / 2.0 {
            p
        } else {
            p * self.scale
        }
    }
}

/// Share of the failure rates that remain with `DudTorpedoes` off
/// (twoteam/behaviour_spec_two_team.md 2.6, 2.7 (A): a quarter).
pub const OPTION_OFF_SCALE: f64 = 0.25;
/// Date from which the `T_I` family moves to the middle group (twoteam/behaviour_spec_two_team.md
/// 2.6 (A): 1 July 1943).
pub const IMPROVED_FROM: u32 = 19430701;
/// The contact pistol's dud chance by the angle off square (degrees, upper bound of each
/// band) and the group (early, middle, late): twoteam/behaviour_spec_two_team.md 2.7 (A).
/// Beyond the last band (past 90 degrees, running along or away from the surface) it
/// always fails.
pub const IMPACT_BANDS: [(f64, [f64; 3]); 4] = [
    (40.0, [0.01, 0.01, 0.01]),
    (69.0, [0.33, 0.05, 0.01]),
    (85.0, [1.0, 1.0, 0.01]),
    (90.0, [1.0, 1.0, 0.5]),
];

/// The magnetic pistol feels any surface within this distance (m) of the torpedo's centre,
/// all round, for every type, set and date (twoteam/behaviour_spec_two_team.md 2.18 (A); no
/// data key).
pub const MAGNETIC_REACH: f64 = 2.0;
/// A surface counts as above or below the torpedo within this angle of the vertical (rad;
/// 2.18 (A): about 45 degrees); beside it the pistol reads 0.
pub const MAGNETIC_CONE: f64 = std::f64::consts::FRAC_PI_4;
/// The pistol fires once its reading falls this share below the highest it has had on the
/// run (2.18 (A): a twentieth).
pub const MAGNETIC_FALL: f64 = 1.0 / 20.0;
/// GUESS: an under-keel detonation acts as this many warheads on the hull (manual p. 41:
/// it vents the whole blast into the ship; one such hit can sink a battleship). With the
/// damage model's hit points three warheads break ships up to about 32 000 t.
pub const UNDER_KEEL_FACTOR: f64 = 3.0;
/// The reliability of a torpedo of `family` fired on `date` (`YYYYMMDD`), the
/// `DudTorpedoes` switch on. The drive plays no part in it (no depth error and no circular
/// runs, twoteam/behaviour_spec_two_team.md 2.20 (A?)).
pub fn reliability(date: u32, family: TorpedoFamily, _propulsion: Propulsion) -> Reliability {
    Reliability {
        group: family.group(date),
        scale: 1.0,
    }
}

/// The dud chance (option on) of an armed contact `off_square` radians off square to the
/// face it strikes (0 = square on, past 90 degrees running along or away from it), for a
/// torpedo of `group`: [`IMPACT_BANDS`].
pub fn impact_dud_chance(group: TypeGroup, off_square: f64) -> f64 {
    let deg = off_square.abs().to_degrees();
    IMPACT_BANDS
        .iter()
        .find(|(upper, _)| deg < *upper)
        .map_or(1.0, |(_, p)| p[group.column()])
}

/// What was decided about one torpedo at its launch (from its rolls; [`Faults::roll`]).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Faults {
    /// Run distance at which a magnetic pistol fires early, if it will (it fires only if the
    /// torpedo runs that far; a run ending first never reaches it).
    pub premature_at: Option<f64>,
    /// Uniform roll for the impact pistol at contact (dud if below the contact's chance).
    pub impact_roll: f64,
    /// Metres the torpedo runs deeper than set (only the packs' failure at firing,
    /// `launch::wave_depth_fault_on`).
    pub depth_error: f64,
}

impl Faults {
    /// A torpedo without faults.
    pub const NONE: Faults = Faults {
        premature_at: None,
        impact_roll: 1.0,
        depth_error: 0.0,
    };

    /// Decides the faults of one torpedo from uniform rolls `u[0..5]` in [0, 1):
    /// `pistol` as set, `hazard` the premature hazard per metre past arming
    /// ([`Reliability::premature_hazard`]) and `arming` the arming distance. A magnetic
    /// pistol fires early at a distance past arming drawn from that constant hazard, so a
    /// longer run is likelier to meet it (`u[0]`); `u[5]` is the impact pistol's roll
    /// (`u[1..5]` are spare, kept so the rolls stay where they were).
    pub fn roll(_r: &Reliability, pistol: Pistol, hazard: f64, arming: f64, u: [f64; 6]) -> Faults {
        let magnetic = pistol == Pistol::Magnetic;
        let premature_at = (magnetic && hazard > 0.0).then(|| arming - (1.0 - u[0]).ln() / hazard);
        Faults {
            premature_at,
            impact_roll: u[5],
            depth_error: 0.0,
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
    fn groups_by_type_and_date() {
        let ti = TorpedoFamily::of_type(0);
        assert_eq!(ti.group(19430630), TypeGroup::Early);
        assert_eq!(ti.group(19430701), TypeGroup::Middle);
        assert_eq!(TorpedoFamily::of_type(7).group(19440401), TypeGroup::Middle);
        assert_eq!(TorpedoFamily::of_type(2).group(19440101), TypeGroup::Early);
        assert_eq!(TorpedoFamily::of_type(4).group(19390901), TypeGroup::Middle);
        assert_eq!(TorpedoFamily::of_type(10).group(19440601), TypeGroup::Late);
        assert!(ti.visible_track() && !TorpedoFamily::of_type(2).visible_track());
        assert!(!TorpedoFamily::of_type(6).visible_track());
    }

    #[test]
    fn premature_hazard_by_sea_rating_and_range() {
        // A full run carries about 1.9 x sea state x rating, whatever the speed.
        let r = reliability(19420101, TorpedoFamily::TI, Propulsion::Steam);
        let per_run = r.premature_hazard(1.0, 7500.0) * 7500.0;
        assert!((per_run - 0.5 / KNOT).abs() < 1e-12 && (per_run - 0.97).abs() < 0.01);
        assert_eq!(r.premature_hazard(0.0, 7500.0), 0.0);
        let off = r.scaled(OPTION_OFF_SCALE);
        assert!(
            (off.premature_hazard(3.0, 5000.0) - r.premature_hazard(3.0, 5000.0) / 4.0).abs()
                < 1e-15
        );
    }

    #[test]
    fn impact_bands_by_group_and_option() {
        let deg = |d: f64| d.to_radians();
        let early = reliability(19411001, TorpedoFamily::TI, Propulsion::Steam);
        let late = reliability(19441001, TorpedoFamily::Late, Propulsion::Electric);
        assert_eq!(early.impact_dud(deg(10.0)), 0.01);
        assert_eq!(early.impact_dud(deg(55.0)), 0.33);
        assert_eq!(early.impact_dud(deg(75.0)), 1.0);
        assert_eq!(late.impact_dud(deg(75.0)), 0.01);
        assert_eq!(late.impact_dud(deg(87.0)), 0.5);
        assert_eq!(late.impact_dud(deg(100.0)), 1.0);
        // Option off: a quarter below 90 degrees, a graze past it still always fails.
        let off = early.scaled(OPTION_OFF_SCALE);
        assert_eq!(off.impact_dud(deg(75.0)), 0.25);
        assert_eq!(off.impact_dud(deg(120.0)), 1.0);
    }

    #[test]
    fn faults_from_rolls() {
        let r = reliability(19391001, TorpedoFamily::TI, Propulsion::Steam);
        let hazard = r.premature_hazard(2.0, 5000.0);
        let f = Faults::roll(
            &r,
            Pistol::Magnetic,
            hazard,
            150.0,
            [0.1, 0.5, 0.9, 0.2, 0.9, 0.4],
        );
        let want = 150.0 - (0.9f64).ln() / hazard;
        assert!((f.premature_at.unwrap() - want).abs() < 1e-9);
        assert_eq!(f.depth_error, 0.0);
        let impact = Faults::roll(&r, Pistol::Impact, hazard, 150.0, [0.0; 6]);
        assert!(impact.premature_at.is_none());
        assert_eq!(impact.impact_roll, 0.0);
        let calm = Faults::roll(&r, Pistol::Magnetic, 0.0, 150.0, [0.5; 6]);
        assert!(calm.premature_at.is_none());
    }
}
