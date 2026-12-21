//! Diesel fuel: the burn law (`documentation/simulation/supplies.md`, "Supplies").
//!
//! The diesels burn what they give. A driving diesel gives what its screw needs: the share
//! r³ of its rated power, r the screw's revolutions share that holds the ordered speed against
//! the hull's resistance `k·u·(1 + u)` (`r³ = v²(1 + v) / (V²(1 + V))`,
//! [`model::motor_revolutions`], the law the screws and the battery's drain use), less in
//! proportion to the screws' damage. A charging diesel gives the charge's power
//! ([`model::charge_power`]). Either burns at least [`IDLE_BURN`] of its rated burn while
//! it runs. The rated burn, the diesels' at full revolutions (flank), is set so that the
//! data's one point of the surfaced range table, `Ranges.Surfaced` (`miles` at `knots`, the
//! `.sim`'s `unit_Submarine`; stock Type VIIC 6500 nm at 12 kt), comes out exactly.

use crate::physics::model;
use crate::physics::{Endurance, Propulsion};

/// Share of a diesel's rated burn (its burn at full revolutions) it never falls below while it
/// runs, also engaged without power. *Reference*; no data key holds it. The screws' r³
/// reaches it at about 46 % of full revolutions (∛0.1).
pub const IDLE_BURN: f64 = 0.1;

/// What the diesels do besides driving the screws ([`plant_burn`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Charge {
    /// No charge runs: both diesels drive.
    None,
    /// One diesel charges at full revolutions, declutched from its screw, while the other
    /// drives (both whole); `c` the battery's charge, share of its full nominal capacity.
    Declutched { c: f64 },
    /// One diesel damaged: the other charges and drives, its charge at `x` (0..1) of its full
    /// revolutions (its shaft's) and taking its power first; `c` as above.
    Shared { x: f64, c: f64 },
}

/// The screws' power share at the speed `v` (m/s) the throttle drives for, `v_max` the
/// diesels' flank speed: r³ of the hull law ([`model::motor_revolutions`]); 1 at flank.
pub fn drive_load(v_max: f64, v: f64) -> f64 {
    let r = model::motor_revolutions(v, v_max);
    r * r * r
}

/// The diesels' flank speed (m/s) the burn law works with: `v_max`, else (no plant data) the
/// range point's speed (*ours*).
pub fn flank_speed(e: &Endurance, v_max: f64) -> f64 {
    if v_max > 0.0 { v_max } else { e.speed }
}

/// A running diesel's burn as a share of its rated burn at `load` (its output over its rated
/// power): the load, at least [`IDLE_BURN`].
pub fn diesel_burn(load: f64) -> f64 {
    load.max(IDLE_BURN)
}

/// The diesels' rated burn: the share of the tank burnt per second with both driving at full
/// revolutions. The data's range `R` at its speed `u` comes out exactly: `1 / (t_ref ·`
/// [`diesel_burn`]`(load(u)))`, `t_ref = R / u`. 0 without range data (the boat then never
/// runs dry). `v_max` the diesels' flank speed ([`flank_speed`]).
pub fn rated_burn(e: &Endurance, v_max: f64) -> f64 {
    if e.range <= 0.0 || e.speed <= 0.0 {
        return 0.0;
    }
    let v_max = flank_speed(e, v_max);
    let t_ref = e.range / e.speed;
    1.0 / (t_ref * diesel_burn(drive_load(v_max, e.speed)))
}

/// The charging diesel's revolutions over the motors' rated ones at its own full
/// revolutions, r₀ = ∛(P_d / P_e) (`d` the diesels, `e` the motors); 1 without power data.
pub fn charge_revolutions(d: &Propulsion, e: &Propulsion) -> f64 {
    if d.power > 0.0 && e.power > 0.0 {
        (d.power / e.power).cbrt()
    } else {
        1.0
    }
}

/// The charge's power over the diesels' rated power: ½ × the motors' rated power × r ×
/// (r − c²) ([`model::charge_power`]) over `P_d`, `r` the charging diesel's revolutions over
/// the motors' rated ones, `c` the battery's charge. *Reference*. 0 without power data.
pub fn charge_load(d: &Propulsion, e: &Propulsion, r: f64, c: f64) -> f64 {
    if d.power > 0.0 && e.power > 0.0 {
        model::charge_power(e.power, r, c) / d.power
    } else {
        0.0
    }
}

/// Share of the tank burnt per second by the running diesels (`d`; the motors `e`) over the
/// range point `range`, a driving diesel's load being `drive` (its screw's r³ × the diesels'
/// share of their power now × the screws' health) and `charge` what else they do. Each of
/// the two diesels burns half the rated burn at full revolutions (*ours*), times
/// [`diesel_burn`] of its own load (`charge` is a share of both diesels' power, so twice that
/// of one):
/// - [`Charge::None`]: both drive, `rated · diesel_burn(drive)`;
/// - [`Charge::Declutched`]: one drives its screw, one charges at r₀:
///   `½ rated · (diesel_burn(drive) + diesel_burn(2 · charge))`;
/// - [`Charge::Shared`]: the charge at x·r₀ takes its share `s = 2 · charge` (at most 0.9)
///   of the power first, the screws the rest: `rated · diesel_burn((1 − s) · drive +
///   charge)`.
pub fn plant_burn(
    range: &Endurance,
    d: &Propulsion,
    e: &Propulsion,
    drive: f64,
    charge: Charge,
) -> f64 {
    let rated = rated_burn(range, d.max_speed);
    if rated <= 0.0 {
        return 0.0;
    }
    let drive = drive.max(0.0);
    let r0 = charge_revolutions(d, e);
    let load = match charge {
        Charge::None => diesel_burn(drive),
        Charge::Declutched { c } => {
            let charge = charge_load(d, e, r0, c);
            0.5 * (diesel_burn(drive) + diesel_burn(2.0 * charge))
        }
        Charge::Shared { x, c } => {
            let charge = charge_load(d, e, x.clamp(0.0, 1.0) * r0, c);
            let taken = (2.0 * charge).clamp(0.0, 0.9);
            diesel_burn((1.0 - taken) * drive + charge)
        }
    };
    rated * load
}

/// Share of the tank burnt per second with both diesels driving for the speed `v` (m/s;
/// `v_max` their flank speed) and the screws at `screw_health` (0..1): the rated burn ×
/// [`diesel_burn`] of the screws' load × their health. 0 without range data.
pub fn burn_rate_damaged(e: &Endurance, v_max: f64, v: f64, screw_health: f64) -> f64 {
    let load = drive_load(flank_speed(e, v_max), v.abs()) * screw_health.clamp(0.0, 1.0);
    rated_burn(e, v_max) * diesel_burn(load)
}

/// [`burn_rate_damaged`] with whole screws.
pub fn burn_rate(e: &Endurance, v_max: f64, v: f64) -> f64 {
    burn_rate_damaged(e, v_max, v, 1.0)
}

/// Range (m) with a full tank at a steady speed `v` (m/s) through calm water on the
/// diesels alone, no charge running: `v / burn` with the burn of [`burn_rate`] (the floor
/// included); `None` without range data or at rest. `v_max` is the diesels' flank speed.
pub fn range_at(e: &Endurance, v_max: f64, v: f64) -> Option<f64> {
    if e.range <= 0.0 || e.speed <= 0.0 || v <= 0.0 {
        return None;
    }
    Some(v / burn_rate(e, v_max, v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{KNOT, NAUTICAL_MILE};

    /// Horsepower in watts.
    const HP: f64 = 745.7;

    /// A stock-valued Type VIIC: 6500 nm at 12 kt (*data*, the `.sim`'s `Ranges.Surfaced`),
    /// 17 kt and 3200 hp on the diesels, 7.6 kt and 750 hp on the motors.
    fn viic() -> (Endurance, Propulsion, Propulsion) {
        (
            Endurance {
                range: 6500.0 * NAUTICAL_MILE,
                speed: 12.0 * KNOT,
            },
            Propulsion {
                max_speed: 17.0 * KNOT,
                power: 3200.0 * HP,
                ..Propulsion::default()
            },
            Propulsion {
                max_speed: 7.6 * KNOT,
                power: 750.0 * HP,
                ..Propulsion::default()
            },
        )
    }

    /// The range (nm) at `kt` by the burn of `plant_burn` with no charge.
    fn plant_range(e: &Endurance, d: &Propulsion, el: &Propulsion, kt: f64) -> f64 {
        let v = kt * KNOT;
        let burn = plant_burn(e, d, el, drive_load(d.max_speed, v), Charge::None);
        v / burn / NAUTICAL_MILE
    }

    #[test]
    fn the_data_range_comes_out_exactly_at_its_speed() {
        let (e, d, el) = viic();
        assert!((plant_range(&e, &d, &el, 12.0) - 6500.0).abs() < 1e-6);
        let r = range_at(&e, d.max_speed, 12.0 * KNOT).unwrap() / NAUTICAL_MILE;
        assert!((r - 6500.0).abs() < 1e-6, "{r}");
        // A stock-valued IXC: 11 000 nm at 12 kt (*data*), 18.3 kt flank.
        let ixc = Endurance {
            range: 11_000.0 * NAUTICAL_MILE,
            speed: 12.0 * KNOT,
        };
        let r = range_at(&ixc, 18.3 * KNOT, 12.0 * KNOT).unwrap() / NAUTICAL_MILE;
        assert!((r - 11_000.0).abs() < 1e-6, "{r}");
        // Synthetic classes: a range point below the floor's knee, one above flank, and an
        // unknown flank speed.
        for (nm, kt, flank) in [
            (2000.0, 5.0, 16.0),
            (900.0, 20.0, 15.0),
            (4000.0, 10.0, 0.0),
        ] {
            let e = Endurance {
                range: nm * NAUTICAL_MILE,
                speed: kt * KNOT,
            };
            let r = range_at(&e, flank * KNOT, kt * KNOT).unwrap() / NAUTICAL_MILE;
            assert!((r - nm).abs() < 1e-6, "{nm} nm at {kt} kt: {r}");
        }
    }

    #[test]
    fn the_burn_follows_the_screws_power_by_the_hull_law() {
        let (e, d, _) = viic();
        let at = |kt: f64| range_at(&e, d.max_speed, kt * KNOT).unwrap() / NAUTICAL_MILE;
        // Range ∝ v / r³ with r³ ∝ v²(1 + v): 10 kt goes 6500 × (12 / 10) × (load at 12 /
        // load at 10), about 9 100 nm on the VIIC; flank about 3 400 nm.
        let law = |kt: f64| {
            let (v, u) = (kt * KNOT, 12.0 * KNOT);
            6500.0 * (v / u) * (u * u * (1.0 + u)) / (v * v * (1.0 + v))
        };
        for kt in [9.0, 10.0, 14.0, 17.0] {
            assert!((at(kt) - law(kt)).abs() < 1e-6, "{kt} kt: {}", at(kt));
        }
        assert!((at(10.0) - 9110.0).abs() < 10.0, "{}", at(10.0));
        assert!((at(17.0) - 3380.0).abs() < 10.0, "{}", at(17.0));
        assert!(at(17.0) < at(12.0) && at(12.0) < at(10.0) && at(10.0) < at(8.0));
        assert!(range_at(&e, d.max_speed, 0.0).is_none());
        // Flank is the rated burn.
        assert!(
            (burn_rate(&e, d.max_speed, d.max_speed) - rated_burn(&e, d.max_speed)).abs() < 1e-18
        );
    }

    #[test]
    fn idle_burns_the_floor() {
        let (e, d, el) = viic();
        let rated = rated_burn(&e, d.max_speed);
        let floor = IDLE_BURN * rated;
        // Engaged without power, and at a creep: the floor; the screws' r³ passes it at about
        // 7.5 kt on the VIIC.
        assert!((burn_rate(&e, d.max_speed, 0.0) - floor).abs() < 1e-18);
        assert!((plant_burn(&e, &d, &el, 0.0, Charge::None) - floor).abs() < 1e-18);
        assert!((burn_rate(&e, d.max_speed, 7.0 * KNOT) - floor).abs() < 1e-18);
        assert!(burn_rate(&e, d.max_speed, 8.0 * KNOT) > floor);
    }

    #[test]
    fn charging_burns_the_charges_power_over_the_rated_power() {
        let (e, d, el) = viic();
        let rated = rated_burn(&e, d.max_speed);
        // At full revolutions, r₀ = ∛(3200 / 750), an empty battery: ½ · 750 hp · r₀² over
        // 3200 hp, about 0.31 of the rated burn.
        let r0 = (3200.0_f64 / 750.0).cbrt();
        let share = 0.5 * 750.0 * r0 * r0 / 3200.0;
        assert!((charge_load(&d, &el, r0, 0.0) - share).abs() < 1e-12);
        assert!((share - 0.308).abs() < 1e-3, "{share}");
        // Stopped, both whole: the driving diesel at its floor, the charging one at its load.
        let stopped = plant_burn(&e, &d, &el, 0.0, Charge::Declutched { c: 0.0 });
        let want = rated * 0.5 * (IDLE_BURN + 2.0 * share);
        assert!(
            (stopped - want).abs() < 1e-15 * rated.max(1.0),
            "{stopped} vs {want}"
        );
        // The charge falls as the battery fills: (r₀ − c²).
        let fuller = plant_burn(&e, &d, &el, 0.0, Charge::Declutched { c: 0.9 });
        let want = rated * 0.5 * (IDLE_BURN + 2.0 * share * (r0 - 0.81) / r0);
        assert!((fuller - want).abs() < 1e-12 * rated, "{fuller} vs {want}");
        // One diesel damaged, its shaft stopped: no charge power, the floor.
        let shared = plant_burn(&e, &d, &el, 0.0, Charge::Shared { x: 0.0, c: 0.0 });
        assert!((shared - IDLE_BURN * rated).abs() < 1e-18);
        // At full revolutions it charges and drives: the charge first, the screws the rest.
        let shared = plant_burn(&e, &d, &el, 1.0, Charge::Shared { x: 1.0, c: 0.0 });
        let want = rated * ((1.0 - 2.0 * share) + share);
        assert!((shared - want).abs() < 1e-12 * rated, "{shared} vs {want}");
        // Without power data no charge load (the floor stays).
        let none = Propulsion::default();
        assert_eq!(charge_load(&none, &el, 1.0, 0.0), 0.0);
        assert_eq!(charge_revolutions(&none, &el), 1.0);
    }

    #[test]
    fn a_damaged_screw_burns_less_at_the_same_telegraph() {
        let (e, d, _) = viic();
        let whole = burn_rate(&e, d.max_speed, d.max_speed);
        let half = burn_rate_damaged(&e, d.max_speed, d.max_speed, 0.5);
        assert!((half / whole - 0.5).abs() < 1e-12);
        // Never below the floor.
        let wrecked = burn_rate_damaged(&e, d.max_speed, d.max_speed, 0.0);
        assert!((wrecked - IDLE_BURN * whole).abs() < 1e-18);
    }

    #[test]
    fn no_data_no_burn() {
        let e = Endurance::default();
        let (_, d, el) = viic();
        assert_eq!(burn_rate(&e, 8.0, 6.0), 0.0);
        assert_eq!(rated_burn(&e, 8.0), 0.0);
        assert_eq!(
            plant_burn(&e, &d, &el, 1.0, Charge::Declutched { c: 0.0 }),
            0.0
        );
        assert_eq!(range_at(&e, 8.0, 6.0), None);
    }
}
