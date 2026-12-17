//! Diesel fuel: the burn law (`documentation/simulation/supplies.md`, "Supplies").
//!
//! The data gives each boat one point of its surfaced range table, `Ranges.Surfaced`
//! (`miles` at `knots`, the `.sim`'s `unit_Submarine`; stock Type VIIC 6500 nm at 12 kt).
//! The burn follows the battery model's form ([`crate::physics::model::battery_drain`]): a
//! share of the tank per second of `(u / u_ref)^3 / t_ref`, `t_ref` = range / speed, so the
//! data's range at its speed comes out exactly and the range at speed `u` is
//! `R_ref · (u / u_ref)^(−2)`; a running diesel never burns below [`IDLE_BURN`] of its rated
//! burn, the burn at full revolutions (twoteam/behaviour_spec_two_team.md 1.8 (A)).

use crate::physics::{Endurance, Propulsion, SubmarineParams};

/// Exponent of the fuel burn per hour on the speed: the cube of the screw's revolutions
/// (twoteam/behaviour_spec_two_team.md 1.8 (A), corrected; the speed follows the
/// revolutions). Range ∝ u^−2.
pub const FUEL_EXPONENT: f64 = 3.0;

/// Share of the rated burn (the burn at full revolutions, the diesels at Flank) a running
/// diesel never falls below: "about a tenth of its rated output", so the floor holds below
/// about 46 % of full revolutions (∛0.1; twoteam/behaviour_spec_two_team.md 1.8 (A); the
/// observed "burning fuel at the least rate" while the diesels are engaged without power,
/// `notes/observed/handling/dive-sequence.md`). No data key holds it.
pub const IDLE_BURN: f64 = 0.1;

/// A diesel charging the battery burns this share of the fuel rate at the data's range
/// speed (12 kt) on top of the propulsion (a diesel only charging: its charging power, at
/// least [`IDLE_BURN`], twoteam/behaviour_spec_two_team.md 1.8 (A)). *Guess*: one diesel charging at about a quarter
/// of the plant's power, about 0.7 × the power for 12 kt on a Type VIIC.
pub const CHARGE_FUEL: f64 = 0.7;

/// Share of the tank burnt per second with the diesels driving at the speed equivalent
/// `v` (m/s; the engine throttle × the surfaced flank speed) and screws at `screw_health`
/// (0..1): `(v / u_ref)^`[`FUEL_EXPONENT`] `/ t_ref` × the screws' health (a damaged screw
/// needs less, twoteam/behaviour_spec_two_team.md 1.8 (A)). 0 without range data (the boat
/// then never runs dry). `v` is capped at 1.5 × `v_max`. For a running diesel: never below
/// [`IDLE_BURN`] of the rated burn at `v_max` (also with `v` 0, engaged without power).
pub fn burn_rate_damaged(e: &Endurance, v_max: f64, v: f64, screw_health: f64) -> f64 {
    propulsion_burn(e, v_max, v, screw_health).max(idle_burn(e, v_max))
}

/// The propulsion's share of [`burn_rate_damaged`], without the floor.
pub fn propulsion_burn(e: &Endurance, v_max: f64, v: f64, screw_health: f64) -> f64 {
    let Some(t_ref) = t_ref(e) else { return 0.0 };
    let v_max = if v_max > 0.0 { v_max } else { e.speed };
    let v = v.abs().min(1.5 * v_max);
    (v / e.speed).powf(FUEL_EXPONENT) / t_ref * screw_health.clamp(0.0, 1.0)
}

/// The least burn of a running diesel ([`IDLE_BURN`] of the burn at `v_max`).
pub fn idle_burn(e: &Endurance, v_max: f64) -> f64 {
    let v_max = if v_max > 0.0 { v_max } else { e.speed };
    IDLE_BURN * propulsion_burn(e, v_max, v_max, 1.0)
}

/// Seconds the data's range takes at its speed (`None` without range data).
fn t_ref(e: &Endurance) -> Option<f64> {
    (e.range > 0.0 && e.speed > 0.0).then(|| e.range / e.speed)
}

/// [`burn_rate_damaged`] with whole screws.
pub fn burn_rate(e: &Endurance, v_max: f64, v: f64) -> f64 {
    burn_rate_damaged(e, v_max, v, 1.0)
}

/// Share of the tank burnt per second by a diesel charging the battery
/// ([`CHARGE_FUEL`] × the rate at the range speed).
pub fn charge_rate(e: &Endurance) -> f64 {
    t_ref(e).map_or(0.0, |t| CHARGE_FUEL / t)
}

/// Range (m) with a full tank at a steady speed `v` (m/s) through calm water on the
/// diesels alone: `v · t / burn` with the burn of [`burn_rate`] (`R_ref · (v / u_ref)^(1 − k)`
/// above the idle floor); `None` without range data or at rest. `v_max` is the diesels'
/// flank speed.
pub fn range_at(e: &Endurance, v_max: f64, v: f64) -> Option<f64> {
    if e.range <= 0.0 || e.speed <= 0.0 || v <= 0.0 {
        return None;
    }
    Some(v / burn_rate(e, v_max, v))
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
        let r = range_at(&e, 17.0 * KNOT, 12.0 * KNOT).unwrap() / NAUTICAL_MILE;
        assert!((r - 6500.0).abs() < 1e-6);
    }

    #[test]
    fn slower_goes_further() {
        let e = viic();
        let at = |kt: f64| range_at(&e, 17.0 * KNOT, kt * KNOT).unwrap() / NAUTICAL_MILE;
        // Cube law: the range falls with the square of the speed above the floor.
        let sq = |kt: f64| 6500.0 * (12.0 / kt) * (12.0 / kt);
        assert!((at(10.0) - sq(10.0)).abs() < 1.0, "{}", at(10.0));
        assert!((at(17.0) - sq(17.0)).abs() < 1.0, "{}", at(17.0));
        assert!(at(17.0) < at(12.0) && at(12.0) < at(10.0) && at(10.0) < at(6.0));
        assert!(range_at(&e, 17.0 * KNOT, 0.0).is_none());
    }

    #[test]
    fn a_running_diesel_burns_at_least_a_tenth_of_the_rated_burn() {
        let e = viic();
        let rated = burn_rate(&e, 17.0 * KNOT, 17.0 * KNOT);
        let floor = IDLE_BURN * rated;
        // Engaged without power, and at a creep: the floor; it holds below ∛0.1 ≈ 46 % of
        // full revolutions.
        assert!((burn_rate(&e, 17.0 * KNOT, 0.0) - floor).abs() < 1e-15);
        assert!((burn_rate(&e, 17.0 * KNOT, 7.5 * KNOT) - floor).abs() < 1e-15);
        assert!(burn_rate(&e, 17.0 * KNOT, 8.2 * KNOT) > floor);
        // Above it: the cube of the speed; a damaged screw needs less.
        let (a, b) = (
            burn_rate(&e, 17.0 * KNOT, 8.5 * KNOT),
            burn_rate(&e, 17.0 * KNOT, 17.0 * KNOT),
        );
        assert!((b / a - 8.0).abs() < 1e-9);
        let half = burn_rate_damaged(&e, 17.0 * KNOT, 17.0 * KNOT, 0.5);
        assert!((half / b - 0.5).abs() < 1e-9);
    }

    #[test]
    fn no_data_no_burn() {
        let e = Endurance::default();
        assert_eq!(burn_rate(&e, 8.0, 6.0), 0.0);
        assert_eq!(charge_rate(&e), 0.0);
        assert_eq!(range_at(&e, 8.0, 6.0), None);
        assert!(charge_rate(&viic()) > 0.0);
    }
}
