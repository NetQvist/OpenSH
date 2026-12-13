//! Diesel fuel: the burn law (`documentation/simulation/supplies.md`, "Supplies").
//!
//! The data gives each boat one point of its surfaced range table, `Ranges.Surfaced`
//! (`miles` at `knots`, the `.sim`'s `unit_Submarine`; stock Type VIIC 6500 nm at 12 kt).
//! The burn follows the battery model's form ([`crate::physics::model::battery_drain`]): a
//! share of the tank per second of `(u / u_ref)^k / t_ref`, `t_ref` = range / speed, so the
//! data's range at its speed comes out exactly and the range at speed `u` is
//! `R_ref · (u / u_ref)^(1 − k)`.

use crate::physics::{Endurance, Propulsion, SubmarineParams};

/// Exponent of the fuel burn per hour on the speed. *Historical*: the Type VIIC's
/// 8 500 nm at 10 kt against the data's 6 500 nm at 12 kt gives
/// `k = 1 + ln(8500 / 6500) / ln(12 / 10)` = 2.47 (range ∝ u^−1.47; flank 17 kt about
/// 3 900 nm).
pub const FUEL_EXPONENT: f64 = 2.47;

/// A diesel charging the battery burns this share of the fuel rate at the data's range
/// speed (12 kt) on top of the propulsion. *Guess*: one diesel charging at about a quarter
/// of the plant's power, about 0.7 × the power for 12 kt on a Type VIIC.
pub const CHARGE_FUEL: f64 = 0.7;

/// Share of the tank burnt per second with the diesels driving at the speed equivalent
/// `v` (m/s; the engine throttle × the surfaced flank speed): `(v / u_ref)^`
/// [`FUEL_EXPONENT`] `/ t_ref`. 0 without range data (the boat then never runs dry).
/// `v` is capped at 1.5 × `v_max`.
pub fn burn_rate(e: &Endurance, v_max: f64, v: f64) -> f64 {
    if e.range <= 0.0 || e.speed <= 0.0 {
        return 0.0;
    }
    let v_max = if v_max > 0.0 { v_max } else { e.speed };
    let v = v.abs().min(1.5 * v_max);
    let t_ref = e.range / e.speed;
    (v / e.speed).powf(FUEL_EXPONENT) / t_ref
}

/// Share of the tank burnt per second by a diesel charging the battery
/// ([`CHARGE_FUEL`] × the rate at the range speed).
pub fn charge_rate(e: &Endurance) -> f64 {
    CHARGE_FUEL * burn_rate(e, e.speed, e.speed)
}

/// Range (m) with a full tank at a steady speed `v` (m/s) through calm water on the
/// diesels alone: `R_ref · (v / u_ref)^(1 − k)`; `None` without range data or at rest.
pub fn range_at(e: &Endurance, v: f64) -> Option<f64> {
    if e.range <= 0.0 || e.speed <= 0.0 || v <= 0.0 {
        return None;
    }
    Some(e.range * (v / e.speed).powf(1.0 - FUEL_EXPONENT))
}

/// The surfaced speed (m/s) whose diesel power drives the submerged hull at `u` on the
/// snorkel: the same share of the motors' flank power, `V_s · (u / V_e) · ∛(P_e / P_d)`
/// (power ∝ speed³ on both hulls). Without power data, `u`.
pub fn snorkel_equivalent(p: &SubmarineParams, u: f64) -> f64 {
    snorkel_speed(&p.ship.propulsion, &p.electric, u)
}

/// [`snorkel_equivalent`] from the diesel plant `d` and the motors `e`.
pub fn snorkel_speed(d: &Propulsion, e: &Propulsion, u: f64) -> f64 {
    if d.power > 0.0 && e.power > 0.0 && d.max_speed > 0.0 && e.max_speed > 0.0 {
        d.max_speed * (u.abs() / e.max_speed) * (e.power / d.power).cbrt()
    } else {
        u.abs()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{KNOT, NAUTICAL_MILE};

    fn viic() -> Endurance {
        Endurance {
            range: 6500.0 * NAUTICAL_MILE,
            speed: 12.0 * KNOT,
        }
    }

    #[test]
    fn the_data_range_comes_out_exactly() {
        let e = viic();
        let rate = burn_rate(&e, 17.0 * KNOT, 12.0 * KNOT);
        let hours = 1.0 / rate / 3600.0;
        let nm = hours * 12.0;
        assert!((nm - 6500.0).abs() < 1e-6, "{nm}");
        let r = range_at(&e, 12.0 * KNOT).unwrap() / NAUTICAL_MILE;
        assert!((r - 6500.0).abs() < 1e-6);
    }

    #[test]
    fn slower_goes_further() {
        let e = viic();
        let at = |kt: f64| range_at(&e, kt * KNOT).unwrap() / NAUTICAL_MILE;
        // History: about 8 500 nm at 10 kt.
        assert!((at(10.0) - 8500.0).abs() < 30.0, "{}", at(10.0));
        assert!(at(17.0) < at(12.0) && at(12.0) < at(10.0) && at(10.0) < at(6.0));
        assert!((3700.0..4100.0).contains(&at(17.0)), "{}", at(17.0));
        assert!(range_at(&e, 0.0).is_none());
    }

    #[test]
    fn no_data_no_burn() {
        let e = Endurance::default();
        assert_eq!(burn_rate(&e, 8.0, 6.0), 0.0);
        assert_eq!(charge_rate(&e), 0.0);
        assert_eq!(burn_rate(&viic(), 8.0, 0.0), 0.0);
        assert!(charge_rate(&viic()) > 0.0);
    }
}
