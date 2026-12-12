//! Per-type handling: machinery response and turning (`documentation/physics-review-ships.md`,
//! "Surge" and "Yaw"; `documentation/simulation.md`, "Physics").
//!
//! The data has no manoeuvring values (`Rudders.drag` and `drag.LR` are the same for every
//! stock ship), so the machinery and the turning come from history by type (cfg
//! `UnitType`). Submarines keep the Type VIIC calibration (surfaced trials) and get their
//! own submerged gain law.

use std::f64::consts::PI;

use super::model;
use super::params::ShipParams;

/// The kind of main machinery (not in the data; from the class's type).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Machinery {
    /// Triple-expansion steam (tramps, Liberty ships, corvettes, frigates).
    TripleExpansion,
    /// Geared steam turbines (destroyers, cruisers, battleships, liners).
    Turbine,
    /// Turbo-electric (T2 tankers).
    TurboElectric,
    /// Diesel (motor ships, small craft).
    Diesel,
    /// Submarine diesel-electric plant (diesels surfaced, motors submerged).
    Submarine,
}

impl Machinery {
    /// Rate at which the throttle follows the telegraph (fraction of flank per second).
    /// *Guess / naval architecture* (`physics-review-ships.md`, machinery table); the
    /// submarine's is observed ([`model::THROTTLE_RATE`], 2026-12-12).
    pub fn throttle_rate(self) -> f64 {
        match self {
            Machinery::TripleExpansion => 0.10,
            Machinery::Turbine => 0.05,
            Machinery::TurboElectric | Machinery::Diesel => 0.08,
            Machinery::Submarine => model::THROTTLE_RATE,
        }
    }

    /// Thrust at rest as a multiple of the thrust at the ordered speed, for the same
    /// throttle (surface ships; the static or bollard thrust ratio). Below the ordered
    /// speed the thrust follows the constant-power law of
    /// [`SpeedDynamics::thrust_at`](super::model::SpeedDynamics::thrust_at) with the
    /// bollard speed `max_speed / ratio`; 1 = thrust ∝ rpm² only. Steam plants: *tuning*
    /// to the observation (by an agent playing the original stock game, 2026-12-12,
    /// `notes/observed/sinking.md`) of an alerted stock C2 that made 7 kn 60 s after
    /// starting from a stop (2.0 gives 6.9 kn; the rpm² law alone 3.5 kn); turbines and
    /// turbo-electric drives keep the same (*guess*: both give high torque at low rpm).
    /// Diesels 1 (*guess*: torque-limited, no gain at low speed). Submarines have their
    /// own observed law (`model::SURFACED_BOLLARD_SPEED`).
    pub fn static_thrust_ratio(self) -> f64 {
        match self {
            Machinery::TripleExpansion | Machinery::Turbine | Machinery::TurboElectric => 2.0,
            Machinery::Diesel | Machinery::Submarine => 1.0,
        }
    }

    /// Dead time (s) at stop when the engines reverse. *Guess* (turbines: history, 90 s
    /// to half astern from 14 kt on a cruiser); electric motors reverse at once.
    pub fn reverse_time(self) -> f64 {
        match self {
            Machinery::TripleExpansion => 10.0,
            Machinery::Turbine => 30.0,
            Machinery::TurboElectric => 15.0,
            Machinery::Diesel => 20.0,
            Machinery::Submarine => 0.0,
        }
    }

    /// Astern thrust as a share of the ahead thrust at the same rpm fraction. *Guess*
    /// (turbines weak astern: history).
    pub fn astern_factor(self) -> f64 {
        match self {
            Machinery::TripleExpansion => 0.8,
            Machinery::Turbine => 0.5,
            Machinery::TurboElectric | Machinery::Diesel => 0.7,
            Machinery::Submarine => 1.0,
        }
    }
}

/// Turning and machinery of one hull.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Handling {
    /// Main machinery.
    pub machinery: Machinery,
    /// Nomoto gain K′ at Froude number 0.
    pub nomoto_k: f64,
    /// Growth of the turning diameter with the Froude number (β; 0 for ships, whose
    /// [`Handling::rate_cap`] does that job).
    pub froude_slope: f64,
    /// Largest turn rate at hard over (rad/s), if the type has one.
    pub rate_cap: Option<f64>,
    /// Nomoto time constant T′ (T = T′·L/u).
    pub nomoto_t: f64,
    /// Hard-over rudder (rad).
    pub max_rudder: f64,
    /// Rudder slew rate (rad/s).
    pub rudder_rate: f64,
    /// Speed loss in a turn: the turn drag `κ·c·(r·L)²`.
    pub turn_drag: f64,
    /// Submerged gain law `K′ = k₀/(1 + β·u_kt)` (submarines): (k₀, β per knot).
    pub submerged: Option<(f64, f64)>,
}

/// Submerged Nomoto gain at rest (*historical calibration*: Type VIIC submerged circles at
/// 32°, port, 280 m at 8 kt and 180 m at 1.5 kt, `notes/history/uboat-performance.md`;
/// `physics-review-submarine.md` item 5), rescaled from the trials' 32° to the observed
/// 40° hard over ([`model::MAX_RUDDER`], observed 2026-12-12) so hard over keeps the circles.
pub const SUBMERGED_NOMOTO_K: f64 = 1.54 * model::TRIAL_RUDDER / model::MAX_RUDDER;
/// Fall of the submerged gain per knot (same calibration).
pub const SUBMERGED_GAIN_SLOPE: f64 = 0.098;

const DEG: f64 = PI / 180.0;

/// One row of the per-type turning table (`physics-review-ships.md`, "Yaw").
struct TypeRow {
    machinery: Machinery,
    /// Hard-over steady diameter at low speed in lengths.
    d_min: f64,
    /// Turn-rate cap at hard over (°/s).
    rate_cap: Option<f64>,
    /// Hard-over rudder (°).
    rudder: f64,
    /// Rudder rate (°/s).
    rudder_rate: f64,
    /// T′.
    nomoto_t: f64,
}

/// The type table: *history* where `physics-review-ships.md` cites it (merchants 3–4 L,
/// destroyers 3.3 L at 15 kt and about 7.6 L at 30 kt, battleships 2.6–2.8 L), else
/// *guess*; turn drag c = 5 for every ship (*guess*).
fn type_row(p: &ShipParams) -> TypeRow {
    use Machinery::*;
    let row = |machinery, d_min, rate_cap, rudder_rate, nomoto_t| TypeRow {
        machinery,
        d_min,
        rate_cap,
        rudder: 35.0,
        rudder_rate,
        nomoto_t,
    };
    match p.unit_type {
        // Patrol craft (small diesel craft).
        0 => row(Diesel, 3.0, Some(5.0), 3.0, 1.5),
        // Corvette, frigate, minesweeper, minelayer / minor warship.
        1 | 2 | 5 | 12 => row(TripleExpansion, 3.0, Some(5.0), 3.0, 1.5),
        // Destroyer escort, destroyer.
        3 | 4 => row(Turbine, 3.3, Some(1.9), 3.0, 1.5),
        // Light and heavy cruisers.
        6 | 7 => row(Turbine, 3.5, Some(1.5), 3.0, 1.7),
        // Carriers, battlecruiser, battleship.
        8..=11 => row(Turbine, 2.7, Some(2.2), 2.5, 2.0),
        // Auxiliary cruiser (converted liner), troop transport (liner).
        13 | 103 => row(Turbine, 4.0, None, 2.5, 2.0),
        // Tanker (T2: turbo-electric).
        101 => row(TurboElectric, 3.4, None, 2.3, 3.0),
        // Cargo, replenishment, coastal, environmental, unknown: slow merchant.
        _ => row(TripleExpansion, 3.5, None, 2.3, 2.0),
    }
}

impl Handling {
    /// The Type VIIC calibration used for every submarine (surfaced trials and submerged
    /// gain law, *historical*; rudder 40° at 10°/s, observed 2026-12-12).
    pub const SUBMARINE: Handling = Handling {
        machinery: Machinery::Submarine,
        nomoto_k: model::NOMOTO_K,
        froude_slope: model::TURN_FROUDE_SLOPE,
        rate_cap: None,
        nomoto_t: model::NOMOTO_T,
        max_rudder: model::MAX_RUDDER,
        rudder_rate: model::RUDDER_RATE,
        turn_drag: model::TURN_SPEED_LOSS,
        submerged: Some((SUBMERGED_NOMOTO_K, SUBMERGED_GAIN_SLOPE)),
    };

    /// A surface ship's handling from its type (`K′₀ = 2/((D_min/L)·δ_max)`).
    pub fn for_ship(p: &ShipParams) -> Handling {
        let r = type_row(p);
        let max_rudder = r.rudder * DEG;
        Handling {
            machinery: r.machinery,
            nomoto_k: 2.0 / (r.d_min * max_rudder),
            froude_slope: 0.0,
            rate_cap: r.rate_cap.map(|c| c * DEG),
            nomoto_t: r.nomoto_t,
            max_rudder,
            rudder_rate: r.rudder_rate * DEG,
            turn_drag: 5.0,
            submerged: None,
        }
    }

    /// Nomoto gain K′ at `speed` (submerged: the submerged law).
    pub fn nomoto(&self, speed: f64, length: f64, submerged: bool) -> f64 {
        match self.submerged {
            Some((k0, beta)) if submerged => k0 / (1.0 + beta * speed.abs() / super::KNOT),
            _ => self.nomoto_k / (1.0 + self.froude_slope * model::froude(speed, length)),
        }
    }

    /// Steady turn rate for rudder `rudder` (rad/s): `K′·u/L·δ`, capped at
    /// `rate_cap·δ/δ_max`.
    pub fn steady_rate(&self, rudder: f64, speed: f64, length: f64, submerged: bool) -> f64 {
        let r = self.nomoto(speed, length, submerged) * speed / length.max(1.0) * rudder;
        match self.rate_cap {
            Some(cap) => {
                let limit = cap * (rudder / self.max_rudder).abs();
                r.clamp(-limit, limit)
            }
            None => r,
        }
    }

    /// Nomoto time constant `T′·L/u` (s).
    pub fn yaw_time(&self, speed: f64, length: f64) -> f64 {
        self.nomoto_t * length.max(1.0) / speed.abs().max(model::MIN_STEER_SPEED)
    }

    /// Turn rate after one step: `T·ṙ + r = r_s(δ)`.
    pub fn yaw_step(
        &self,
        rate: f64,
        rudder: f64,
        speed: f64,
        length: f64,
        submerged: bool,
        dt: f64,
    ) -> f64 {
        model::lag(
            rate,
            self.steady_rate(rudder, speed, length, submerged),
            self.yaw_time(speed, length),
            dt,
        )
    }

    /// The course helmsman ([`model::helm_rudder`]) with this handling.
    pub fn helm_rudder(
        &self,
        error: f64,
        rate: f64,
        speed: f64,
        length: f64,
        submerged: bool,
    ) -> f64 {
        if error.abs() < model::COURSE_DEADBAND && rate.abs() < 1.0e-5 {
            return 0.0;
        }
        let max_rate = self
            .steady_rate(self.max_rudder, speed, length, submerged)
            .abs();
        if max_rate < 1.0e-6 {
            return self.max_rudder * error.signum();
        }
        // Rate per radian of rudder, linear below the cap.
        let gain = max_rate / self.max_rudder;
        let lag = self.yaw_time(speed, length) + self.max_rudder / self.rudder_rate;
        let alpha = max_rate / (model::HELM_LEAD * lag);
        let size = error.abs();
        let wanted = error.signum()
            * max_rate
                .min((2.0 * alpha * size).sqrt())
                .min(size / (model::HELM_TAIL * lag));
        let sign = speed.signum();
        (sign * (wanted + model::HELM_DAMPING * (wanted - rate)) / gain)
            .clamp(-self.max_rudder, self.max_rudder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::KNOT;

    #[test]
    fn submarine_matches_the_free_functions_surfaced() {
        let h = Handling::SUBMARINE;
        for kt in [2.0, 8.0, 17.0] {
            let u = kt * KNOT;
            let a = h.steady_rate(0.3, u, 67.4, false);
            let b = model::yaw_gain(u, 67.4) * 0.3;
            assert!((a - b).abs() < 1e-12, "{a} {b}");
        }
    }

    #[test]
    fn ship_types_differ() {
        let ship = |t| ShipParams {
            unit_type: t,
            ..ShipParams::default()
        };
        assert_eq!(Handling::for_ship(&ship(4)).machinery, Machinery::Turbine);
        assert_eq!(
            Handling::for_ship(&ship(102)).machinery,
            Machinery::TripleExpansion
        );
        let dd = Handling::for_ship(&ship(4));
        // Low speed: diameter 3.3 L at hard over.
        let u = 2.0;
        let r = dd.steady_rate(dd.max_rudder, u, 115.0, false);
        assert!((2.0 * u / r / 115.0 - 3.3).abs() < 1e-9);
    }

    #[test]
    fn submerged_circles_match_the_viic_trials() {
        let h = Handling::SUBMARINE;
        for (kt, history) in [(8.0, 280.0), (3.0, 205.0), (1.5, 180.0)] {
            let u = kt * KNOT;
            let d = 2.0 * u / h.steady_rate(h.max_rudder, u, 67.4, true);
            println!("submerged circle at {kt} kt: {d:.0} m (history {history} m)");
            assert!((d / history - 1.0).abs() < 0.1);
        }
    }

    #[test]
    fn destroyer_circle_grows_with_speed() {
        let dd = Handling::for_ship(&ShipParams {
            unit_type: 4,
            ..ShipParams::default()
        });
        // A 122 m fleet destroyer (the review's table: 3.3 L at 15 kt, about 7.6 L at 30 kt).
        let l = 122.0;
        let d = |kt: f64| {
            let u = kt * KNOT;
            2.0 * u / dd.steady_rate(dd.max_rudder, u, l, false) / l
        };
        println!(
            "destroyer circle: 5 kt {:.1} L, 15 kt {:.1} L, 30 kt {:.1} L",
            d(5.0),
            d(15.0),
            d(30.0)
        );
        assert!((d(5.0) - 3.3).abs() < 1e-9);
        assert!((3.3..4.0).contains(&d(15.0)));
        assert!((d(30.0) / 7.6 - 1.0).abs() < 0.05);
    }
}
