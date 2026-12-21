//! Engines and battery: throttle following the telegraph or the ordered speed, the speed
//! from the throttle, and the battery's charge (part of [`super`]).

use super::*;

/// A submarine's plant for [`follow_telegraph`].
#[derive(Debug, Clone, Copy)]
pub(super) struct Plant {
    /// The telegraph's steps drive at this share of their fraction (submarines:
    /// [`model::STEADY_SPEED_SHARE`]; an ordered speed is held exactly).
    pub(super) step_share: f64,
}

/// A surface ship's engines (twoteam/behaviour_spec_two_team.md 1.13 (A)): the screws'
/// revolution share (`Row::throttle`) follows the order within about a second
/// ([`handling::SHIP_SCREW_RATE`]), with no ramp and no wait when reversing; a speed order
/// asks for a share by the tick's law ([`SpeedLaw`], [`ship_wanted`]): carrying out an
/// order the share the present speed needs plus [`handling::SHIP_SPEED_GAIN`] per m/s of
/// error, on her waypoints the fixed share of her mission speed, keeping station the
/// group's throttle (1.13, round 9). The push is constant power: the power that holds the
/// revolutions' steady speed `v_t = r·max` (the dynamics' resistance there times `v_t`)
/// over the speed through the water (at least [`super::step::MIN_PUSH_SPEED`]), astern
/// [`handling::SHIP_ASTERN`] of it, held to the `.sim`'s `max_force` × the weight where that
/// is not 0 (`max_force`, per unit of the moving mass here). So a ship gathers way quickly
/// at first and then more slowly, and settles at the ordered speed. Her damage scales the
/// revolutions through `dynamics.max_speed` (`Hurt::speed_factor`,
/// `DamageState::speed_factor`): each screw turns slower by its engine room's wreck, the
/// screws together as the share [`model::screws_revolution_share`] gives, and her flooding
/// cuts her throttle; the far step (`kinematic`) and her convoy read the same share.
pub(super) fn step_ship_engine(
    telegraph: &Telegraph,
    dynamics: &SpeedDynamics,
    plant_max: f64,
    max_force: f64,
    row: &mut Row,
    body: &mut Body,
) {
    let wanted = ship_wanted(telegraph, plant_max, row, body.speed);
    row.throttle = model::approach(row.throttle, wanted, handling::SHIP_SCREW_RATE * DT);
    if row.throttle != 0.0 {
        row.engine_dir = row.throttle.signum();
    }
    row.reversing = 0.0;
    body.speed = ship_way(dynamics, row.throttle, max_force, body, 0.0, DT);
}

/// The revolution share a ship's engines are asked for: the telegraph's step, or for a speed
/// order by the tick's law (`Row::law`, used up here; twoteam/behaviour_spec_two_team.md
/// 1.13 (A), round 9): carrying out an order the share of the present speed `v` plus
/// [`handling::SHIP_SPEED_GAIN`] × the error (m/s), on her waypoints the fixed share the
/// ordered speed needs (no error term), keeping station the group's throttle, within the
/// telegraph's range; until the first order the spawn's throttle (her AI's first: the
/// fixed share of her start speed, round 9 stopcreep).
pub(super) fn ship_wanted(telegraph: &Telegraph, plant_max: f64, row: &mut Row, v: f64) -> f64 {
    let law = std::mem::take(&mut row.law);
    let lowest = telegraph.fractions.iter().copied().fold(0.0, f64::min);
    let highest = telegraph.fractions.iter().copied().fold(0.0, f64::max);
    if let SpeedLaw::Station(throttle) = law {
        row.telegraph_ordered = true;
        let r = throttle.clamp(0.0, 1.0).min(highest);
        row.helm.telegraph = nearest_step(telegraph, r);
        return r;
    }
    match row.helm.ordered_speed {
        Some(order) if row.telegraph_ordered => {
            let fixed = speed_fraction(telegraph, order, plant_max);
            row.helm.telegraph = nearest_step(telegraph, fixed);
            if plant_max <= 0.0 {
                return 0.0;
            }
            match law {
                SpeedLaw::Fixed => fixed,
                _ => {
                    (v / plant_max + handling::SHIP_SPEED_GAIN * (order - v)).clamp(lowest, highest)
                }
            }
        }
        _ if row.telegraph_ordered => telegraph.fraction(row.helm.telegraph),
        _ => row.throttle,
    }
}

/// A surface ship's speed after `dt` at revolution share `r` ([`step_ship_engine`]), with
/// `loss` (m/s², ≥ 0) taken off the way by a turn the step does not model itself (the far
/// step, `kinematic`; 0 in play, where `step::ship_turn` takes it). The loss never
/// carries her backwards.
pub(super) fn ship_way(
    d: &SpeedDynamics,
    r: f64,
    max_force: f64,
    body: &Body,
    loss: f64,
    dt: f64,
) -> f64 {
    let v = body.speed;
    let steady = (r * d.max_speed).abs();
    let power = d.drag(steady) * steady * d.thrust_share.clamp(0.0, 1.0);
    let mut push = r.signum() * power / v.abs().max(super::step::MIN_PUSH_SPEED);
    if r < 0.0 {
        push *= handling::SHIP_ASTERN;
    }
    if max_force > 0.0 {
        let most = max_force * model::G;
        push = push.clamp(-most, most);
    }
    let turn = if v == 0.0 {
        0.0
    } else {
        loss.clamp(0.0, v.abs() / dt.max(f64::MIN_POSITIVE)) * v.signum()
    };
    let next = v + (push - d.drag(v) - turn) * dt;
    // With the screws stopped the drag never carries her backwards.
    if r == 0.0 && (next * v < 0.0 || next.abs() < model::REST_SPEED) {
        return 0.0;
    }
    // Never step across the revolutions' steady speed: a stiff unit (much power on little
    // mass: OAE's float planes on the water, 3.7 MW on 20 t for 2 kt) would overshoot it
    // further each tick until the speed ran to infinity (*ours*, as
    // [`model::SpeedDynamics::step`]; exact for small steps).
    let target = r * d.max_speed;
    if (v - target) * (next - target) < 0.0 {
        target
    } else {
        next
    }
}

/// The throttle follows the telegraph (or the ordered speed as a fraction of `plant_max`) at
/// the machinery's rate; until the first telegraph order the engines keep the spawn speed.
/// Returns the throttle before the tick.
pub(super) fn follow_telegraph(
    telegraph: &Telegraph,
    plant: Plant,
    plant_max: f64,
    row: &mut Row,
) -> f64 {
    let wanted = match row.helm.ordered_speed {
        Some(v) if row.telegraph_ordered => {
            let fraction = speed_fraction(telegraph, v, plant_max);
            row.helm.telegraph = nearest_step(telegraph, fraction);
            fraction
        }
        _ if row.telegraph_ordered => telegraph.fraction(row.helm.telegraph) * plant.step_share,
        _ => row.throttle,
    };
    let previous = row.throttle;
    row.throttle = engine_step(row, wanted);
    previous
}

/// A submarine's throttle after one tick towards `wanted` at [`model::THROTTLE_RATE`];
/// reversing passes through stop (her motors reverse at once).
pub(super) fn engine_step(row: &mut Row, wanted: f64) -> f64 {
    let rate = model::THROTTLE_RATE * DT;
    let t = row.throttle;
    if t != 0.0 && wanted != 0.0 && wanted.signum() != t.signum() {
        // Come down to stop first.
        return model::approach(t, 0.0, rate);
    }
    row.reversing = 0.0;
    let next = model::approach(t, wanted, rate);
    if next != 0.0 {
        row.engine_dir = next.signum();
    }
    next
}

/// The engine fraction for an exact speed `v`: `v / plant_max`, clamped to the telegraph's
/// range (full astern … flank).
pub(super) fn speed_fraction(telegraph: &Telegraph, v: f64, plant_max: f64) -> f64 {
    if plant_max <= 0.0 {
        return 0.0;
    }
    let lowest = telegraph.fractions.iter().copied().fold(0.0, f64::min);
    let highest = telegraph.fractions.iter().copied().fold(0.0, f64::max);
    (v / plant_max).clamp(lowest, highest)
}

/// The telegraph step whose fraction is nearest `fraction`.
pub(super) fn nearest_step(telegraph: &Telegraph, fraction: f64) -> EngineOrder {
    let mut best = (f64::INFINITY, EngineOrder::Stop);
    for order in ALL_ORDERS {
        let d = (telegraph.fraction(order) - fraction).abs();
        if d < best.0 {
            best = (d, order);
        }
    }
    best.1
}

/// Battery: drains while the motors drive, by their screws' revolutions (`revs`; nothing at
/// stop, so a coasting boat draws nothing), each screw its share of the motors' power ×
/// r³(1 + r), the data's endurance (`Ranges.Submerged`) reproduced exactly; with a data set's
/// electric floor (`floor_watts`, the packs) the first screw draws at least that while the
/// screws turn ([`model::battery_drain`]); charges while the diesels run (surfaced or on the
/// snorkel) by the charge law [`model::charge_power`]: half the motors' rated power × r × (r
/// − c²) over the battery's energy ([`model::battery_energy`]), r the charging diesel's
/// revolutions over the motors' rated ones (`charge_revs`). With both diesels whole one
/// charges at full revolutions (r = ∛(P_d/P_e)) while the other drives, so the charge does
/// not depend on the speed and the drive has half their power meanwhile
/// (`step::Drive::charge_half`); with one damaged the healthy one charges and drives, r
/// following its screw's revolutions (`step::charge_revolutions`;
/// charging does not slow the boat with an unlimited or full battery). Only in recharge mode
/// (`charging`; standard propulsion: the diesels run but none charges). A larger battery
/// (`capacity`, the fitted batteries' `Energy`) drains and charges that much slower.
/// Battery damage lowers what it holds: the charge never exceeds `cap` (share of the
/// undamaged capacity, [`model::battery_cap`]; charge above it is lost).
pub(super) struct BatteryStep {
    pub(super) diesels: bool,
    pub(super) charging: bool,
    pub(super) drain: bool,
    pub(super) floor_watts: f64,
    pub(super) capacity: f64,
    pub(super) cap: f64,
    /// The charging diesel's revolutions over the motors' rated ones (r of the charge law).
    pub(super) charge_revs: f64,
    /// The motors' screws' revolution share (r of the drain law).
    pub(super) revs: f64,
}

/// One tick of the battery ([`BatteryStep`]).
pub(super) fn step_battery(p: &SubmarineParams, row: &mut Row, b: &BatteryStep) {
    let cap = b.cap.clamp(0.0, 1.0);
    if b.diesels {
        if b.charging && cap > 0.0 {
            // The charge's share `c` is of the full nominal capacity, so a damaged battery
            // never reaches the step (1.3 (A), round 4).
            let energy =
                model::battery_energy(&p.range_submerged, p.electric.power, p.electric.max_speed)
                    * b.capacity.max(1e-3);
            let rate = if energy > 0.0 {
                model::charge_power(p.electric.power, b.charge_revs, row.battery) / energy
            } else {
                model::CHARGE_RATE * b.capacity.max(1e-3).recip()
            };
            row.battery += DT * rate;
        }
    } else if b.drain {
        let rate = model::battery_drain(
            &p.range_submerged,
            p.electric.power,
            p.electric.max_speed,
            p.screw_count,
            b.revs,
            b.floor_watts,
        ) / b.capacity.max(1e-3);
        row.battery = (row.battery - rate * DT).max(0.0);
    }
    row.battery = row.battery.min(cap);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stiff unit (OAE's float plane on the water: 20.3 t, 3.7 MW for 2 kt) gathers way
    /// to its top speed and holds it: the speed never runs away (the soak's NaN).
    #[test]
    fn stiff_ship_settles_at_its_top_speed() {
        let plant = Propulsion {
            max_speed: 1.028_888,
            power: 3_728_500.0,
            rpm: 85.0,
        };
        let d = SpeedDynamics::new(&plant, 20_321.0);
        let mut body = Body::default();
        for _ in 0..(60.0 / DT) as usize {
            body.speed = ship_way(&d, 1.0, 0.0, &body, 0.0, DT);
            assert!(body.speed.is_finite() && body.speed <= plant.max_speed + 1e-9);
        }
        assert!(
            (body.speed - plant.max_speed).abs() < 1e-3,
            "{}",
            body.speed
        );
    }

    /// A destroyer-like plant (40 000 hp, 1 500 t, 36 kt) at full revolutions with her two
    /// screws' engine rooms wrecked by `engines` settles where the screws' powers together
    /// hold her: each screw gives half the power its own revolutions would.
    #[test]
    fn thrust_falls_with_engine_room_damage() {
        let plant = Propulsion {
            max_speed: 36.0 * KNOT,
            power: 40_000.0 * 745.7,
            rpm: 350.0,
        };
        let steady = |engines: [f64; 2]| {
            let mut d = SpeedDynamics::new(&plant, 1.5e6);
            d.max_speed *= model::screws_revolution_share(engines.map(|e| 1.0 - e));
            // From her full speed she slows to where the damaged screws hold her.
            let mut body = Body {
                speed: plant.max_speed,
                ..Body::default()
            };
            for _ in 0..(600.0 / DT) as usize {
                body.speed = ship_way(&d, 1.0, 0.0, &body, 0.0, DT);
            }
            body.speed
        };
        let whole = steady([0.0, 0.0]);
        assert!((whole - plant.max_speed).abs() < 1e-6, "{whole}");
        let mut last = whole;
        for engines in [[0.25, 0.0], [0.5, 0.0], [1.0, 0.0], [1.0, 0.5]] {
            let v = steady(engines);
            assert!(v < last, "{engines:?}: {v} after {last}");
            last = v;
            // The speed whose power is the mean of the screws' own, by bisection.
            let d = SpeedDynamics::new(&plant, 1.5e6);
            let power = |v: f64| d.drag(v) * v;
            let want = engines
                .iter()
                .map(|e| power((1.0 - e) * plant.max_speed))
                .sum::<f64>()
                / 2.0;
            let (mut lo, mut hi) = (0.0, plant.max_speed);
            for _ in 0..60 {
                let mid = 0.5 * (lo + hi);
                if power(mid) < want {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            assert!(
                (v - lo).abs() <= 0.01 * plant.max_speed,
                "{engines:?}: {v} vs {lo}"
            );
        }
        // Both engine rooms wrecked: no push at all, she only coasts on (her way dies away
        // against the hull's resistance).
        let dead = steady([1.0, 1.0]);
        assert!(dead < 0.02 * plant.max_speed, "{dead}");
    }
}
