//! Engines and battery: throttle following the telegraph or the ordered speed, the speed
//! from the throttle, and the battery's charge (part of [`super`]).

use super::*;

/// A unit's main machinery for [`step_engine`]: the kind and, for merchants, the power
/// ramp (`handling::power_ramp`).
#[derive(Debug, Clone, Copy)]
pub(super) struct Plant {
    pub(super) machinery: Machinery,
    pub(super) power_ramp: Option<f64>,
    /// The telegraph's steps drive at this share of their fraction (submarines:
    /// [`model::STEADY_SPEED_SHARE`]; an ordered speed is held exactly).
    pub(super) step_share: f64,
}

/// Throttle follows the telegraph (or the ordered speed as a fraction of the current plant's
/// undamaged maximum `plant_max`); speed follows the throttle, less the turn drag.
pub(super) fn step_engine(
    telegraph: &Telegraph,
    dynamics: &SpeedDynamics,
    plant: Plant,
    plant_max: f64,
    length: f64,
    row: &mut Row,
    body: &mut Body,
) {
    let previous = follow_telegraph(telegraph, plant, plant_max, row);
    let power_ramp = plant.power_ramp;
    // A plant with a power ramp raises its power (∝ rpm³) ahead at most 1/ramp per second
    // (`handling::MERCHANT_POWER_RAMP`).
    if let Some(ramp) = power_ramp.filter(|r| *r > 0.0)
        && row.throttle > 0.0
        && row.throttle > previous.max(0.0)
    {
        let p = previous.max(0.0);
        let at_once = handling::power_at_once(body.speed, dynamics.max_speed);
        let cap = (p * p * p + DT / ramp).max(at_once).cbrt();
        row.throttle = row.throttle.min(cap);
    }
    body.speed = dynamics.step_turning(body.speed, row.throttle, body.turn_rate, length, DT);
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
    row.throttle = engine_step(row, wanted, plant.machinery);
    previous
}

/// The throttle after one tick towards `wanted` at the machinery's rate; reversing passes
/// through stop and waits there the machinery's reversing time.
pub(super) fn engine_step(row: &mut Row, wanted: f64, machinery: Machinery) -> f64 {
    let rate = machinery.throttle_rate() * DT;
    let t = row.throttle;
    if t != 0.0 && wanted != 0.0 && wanted.signum() != t.signum() {
        // Come down to stop first.
        return model::approach(t, 0.0, rate);
    }
    if t == 0.0
        && wanted != 0.0
        && row.engine_dir != 0.0
        && (wanted > 0.0) != (row.engine_dir > 0.0)
    {
        row.reversing += DT;
        if row.reversing + 1e-9 < machinery.reverse_time() {
            return 0.0;
        }
        row.engine_dir = wanted.signum();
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

/// Battery: drains while the motors drive, with their output (throttle × the electric
/// flank speed; nothing at stop, so a coasting boat draws nothing), the data's endurance
/// (`Ranges.Submerged`) reproduced exactly; with a data set's electric floor (`floor_watts`,
/// the packs) the first screw draws at least that while the screws turn
/// ([`model::electric_floor_drain`]); charges while the diesels run (surfaced or on the
/// snorkel) by the charge law [`model::charge_power`]: half the motors' rated power × r × (r
/// − c²) over the battery's energy ([`model::battery_energy`]), r the charging diesel's
/// revolutions over the motors' rated ones (`charge_revs`). With both diesels whole one
/// charges at full revolutions (r = ∛(P_d/P_e)) while the other drives, so the charge does
/// not depend on the speed and the drive has half their power meanwhile
/// (`step::Drive::charge_half`); with one damaged the healthy one charges and drives, r
/// following its screw's revolutions (`step::charge_revolutions`;
/// twoteam/behaviour_spec_two_team.md 1.3 (A), rounds 4 and 6; the observer's 2026-12-12
/// report that charging does not slow the boat is kept in `notes/observed/handling/`, A?
/// there: an unlimited or full battery; [`model::battery_drain`]). Only in recharge mode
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
        let v = row.throttle.abs() * p.electric.max_speed;
        let motors = model::battery_drain(&p.range_submerged, p.electric.max_speed, v);
        let rate = model::electric_floor_drain(
            &p.range_submerged,
            p.electric.power,
            p.electric.max_speed,
            p.screw_count,
            motors,
            b.floor_watts,
        ) / b.capacity.max(1e-3);
        row.battery = (row.battery - rate * DT).max(0.0);
    }
    row.battery = row.battery.min(cap);
}
