//! Ships' shaft revolutions (part of [`super`]): the revolutions law and its lag.
//!
//! A ship's screws turn at a target set by her engine throttle (`Row::throttle`, which
//! follows the telegraph or ordered speed at the machinery's rate) through the revolutions
//! law ([`revolution_share`], *reference*), × her rated revolutions (`.sim`
//! `Propulsion.eng_rpm`, *data*; [`ShipParams::rated_rpm`]) × the share her damage leaves
//! her engines (`DamageState::speed_factor`: her screws' revolution share by their engine
//! rooms' wreck × her flooding's cut of the throttle, the share her push is scaled by).
//! The shafts follow the target exponentially, [`dive::SHAFT_TAU`] behind (the boats' own
//! shaft lag, *reference*), and an engine that is out or a ship that is lost runs down the
//! same way instead of stopping at once. Nothing else cuts them: screws out of the water
//! keep turning. One pass after the ships' steps ([`update`]); the shafts move nothing.
//! Boats keep their own shafts (`step::step_submarine`).

use super::*;
use crate::detail::Detail;

/// Within this of their target (rpm) a ship's shafts settle on it, so a stopped ship's
/// stand still and her row comes to rest. *Ours* (the boats' run-down rest, 0.01 rpm).
pub const SHAFT_SETTLE: f64 = 0.01;

/// The share of the rated revolutions (signed) a ship's screws are driven at by engine
/// throttle `throttle` (−1 ..= 1) with top speed `max_speed` (m/s): with `s` = throttle ×
/// top speed and `V` the top speed, `((|s| + 1) s² / ((V + 1) V²))^⅓ × sign(s)`
/// (*reference*): the hull law of [`model::motor_revolutions`], which the boats' screws,
/// battery drain and fuel burn use too. Full ahead turns the rated revolutions; a third of
/// the throttle about 0.35 of them (a little more than linear, the more so the slower the
/// ship). 0 without a top speed.
pub fn revolution_share(throttle: f64, max_speed: f64) -> f64 {
    let v = max_speed;
    if !(v.is_finite() && v > 0.0) {
        return 0.0;
    }
    let s = throttle.clamp(-1.0, 1.0) * v;
    model::motor_revolutions(s, v) * s.signum()
}

impl ShipParams {
    /// Rated shaft revolutions per minute: the `.sim` `Propulsion.eng_rpm` (*data*), else the
    /// flank speed in knots × [`SHIP_RPM_PER_KNOT`](crate::snapshot::SHIP_RPM_PER_KNOT)
    /// (*our choice*).
    pub fn rated_rpm(&self) -> f64 {
        if self.propulsion.rpm > 0.0 {
            self.propulsion.rpm
        } else {
            (self.max_speed() / KNOT).max(0.0) * crate::snapshot::SHIP_RPM_PER_KNOT
        }
    }
}

/// A ship's target shaft revolutions (rpm, signed): her rated revolutions × the
/// [`revolution_share`] of `throttle` × `factor`, the share her damage leaves her engines
/// (0..1); 0 when her engines no longer run (`running` false: lost, or `factor` 0).
pub fn target_rpm(p: &ShipParams, throttle: f64, factor: f64, running: bool) -> f64 {
    if !running {
        return 0.0;
    }
    p.rated_rpm() * revolution_share(throttle, p.max_speed()) * factor.clamp(0.0, 1.0)
}

/// Shaft revolutions `rpm` after `dt` seconds following `target`: exponentially with the
/// time constant [`dive::SHAFT_TAU`] (63 % of a change in one constant), settling on the
/// target within [`SHAFT_SETTLE`].
pub fn follow(rpm: f64, target: f64, dt: f64) -> f64 {
    let next = target + (rpm - target) * (-dt.max(0.0) / dive::SHAFT_TAU).exp();
    if (next - target).abs() < SHAFT_SETTLE {
        target
    } else {
        next
    }
}

/// Ship `id`'s target shaft revolutions now ([`target_rpm`]): nothing once she is lost
/// or sinking.
fn target_of(state: &SimState, id: UnitId, p: &ShipParams) -> f64 {
    let running = state.units[id.index()].alive && !state.damage.is_sinking(id);
    let factor = if running {
        state.damage.speed_factor(id)
    } else {
        0.0
    };
    target_rpm(p, state.physics.throttle(id), factor, running)
}

/// Ship `id`'s shaft revolutions per minute now (signed, negative = astern; 0 for any other
/// unit). Before her first step, and after loading a save that has none, her target.
pub fn ship_shaft_rpm(state: &SimState, id: UnitId) -> f64 {
    let ClassParams::Ship(p) = &state.class_of(id).params else {
        return 0.0;
    };
    state
        .physics
        .ship_shafts
        .get(id.index())
        .copied()
        .flatten()
        .unwrap_or_else(|| target_of(state, id, p))
}

/// One tick of every ship's shafts, after the physics' steps (their throttles are this
/// tick's). A ship out of play (`detail`) follows once a simulated second (spread by unit
/// id, as her far step), a second at a time; a ship's first step (spawned, or loaded from a
/// save without shafts) sets them at their target.
pub(super) fn update(state: &mut SimState) {
    let n = state.units.len();
    if state.physics.ship_shafts.len() < n {
        state.physics.ship_shafts.resize(n, None);
    }
    let tick = state.tick.0;
    for i in state.live_ids().map(|id| id.index()) {
        let id = UnitId(i as u32);
        let ClassParams::Ship(p) = &state.class_of(id).params else {
            continue;
        };
        let far = state.units[i].alive && state.detail.level(id) != Detail::Full;
        let dt = if far {
            if !(tick + i as u64).is_multiple_of(FAR_TICKS) {
                continue;
            }
            FAR_TICKS as f64 * DT
        } else {
            DT
        };
        let target = target_of(state, id, p);
        let slot = &mut state.physics.ship_shafts[i];
        *slot = Some(slot.map_or(target, |rpm| follow(rpm, target, dt)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Side, UnitClass};

    /// A steamer of 10 kn with rated revolutions `rpm`.
    fn steamer(rpm: f64) -> (SimState, UnitId) {
        let mut st = SimState::new(1);
        let class = st.add_class(UnitClass {
            name: "C".into(),
            model: "m".into(),
            params: ClassParams::Ship(ShipParams {
                mass: 5.0e6,
                propulsion: Propulsion {
                    max_speed: 10.0 * KNOT,
                    power: 2_000.0 * 745.7,
                    rpm,
                },
                ..Default::default()
            }),
        });
        let id = st.spawn(
            "a",
            UnitKind::Ship,
            Side::Allies,
            class,
            true,
            Body::default(),
        );
        st.physics.set_crew_orders(false);
        (st, id)
    }

    fn run(st: &mut SimState, orders: &[Order], seconds: f64) {
        let mut events = Vec::new();
        crate::step::step(st, orders, &mut events);
        for _ in 1..(seconds * crate::time::TICKS_PER_SECOND as f64).round() as usize {
            crate::step::step(st, &[], &mut events);
        }
    }

    fn telegraph(id: UnitId, order: EngineOrder) -> Order {
        Order {
            unit: id,
            command: Command::Telegraph(order),
        }
    }

    #[test]
    fn the_law_at_a_third_two_thirds_full_and_astern() {
        let v = 8.0;
        let law = |r: f64| {
            let s: f64 = r * v;
            ((s.abs() + 1.0) * s * s / ((v + 1.0) * v * v)).cbrt() * s.signum()
        };
        let third = revolution_share(1.0 / 3.0, v);
        assert!((third - law(1.0 / 3.0)).abs() < 1e-12);
        assert!((third - 0.356).abs() < 0.001, "a third: {third}");
        let two = revolution_share(2.0 / 3.0, v);
        assert!((two - 0.679).abs() < 0.001, "two thirds: {two}");
        assert!(
            (revolution_share(1.0, v) - 1.0).abs() < 1e-12,
            "full: rated"
        );
        assert!(
            (revolution_share(-1.0 / 3.0, v) + third).abs() < 1e-12,
            "astern"
        );
        assert_eq!(revolution_share(0.0, v), 0.0);
        assert_eq!(
            revolution_share(0.5, 0.0),
            0.0,
            "no top speed, no revolutions"
        );
        // A slower ship turns relatively more at a third.
        assert!(revolution_share(1.0 / 3.0, 3.0) > third);
    }

    #[test]
    fn the_shafts_cover_63_percent_of_a_step_in_a_second() {
        let mut rpm = 0.0;
        for _ in 0..crate::time::TICKS_PER_SECOND {
            rpm = follow(rpm, 100.0, DT);
        }
        let e = 100.0 * (1.0 - (-1.0f64).exp());
        assert!((rpm - e).abs() < 1e-9, "{rpm} vs {e}");
        // A second at once is the same as twenty steps.
        assert!((follow(0.0, 100.0, 1.0) - rpm).abs() < 1e-9);
        // They settle on the target.
        assert_eq!(follow(99.995, 100.0, DT), 100.0);
    }

    #[test]
    fn a_ship_spins_up_a_second_behind_her_target() {
        let (mut st, id) = steamer(100.0);
        assert_eq!(ship_shaft_rpm(&st, id), 0.0, "all stop");
        run(&mut st, &[telegraph(id, EngineOrder::Flank)], 60.0);
        let p = match &st.class_of(id).params {
            ClassParams::Ship(p) => p.clone(),
            _ => unreachable!(),
        };
        let at = |st: &SimState| ship_shaft_rpm(st, id);
        assert_eq!(at(&st), 100.0, "flank: the rated revolutions");
        run(&mut st, &[telegraph(id, EngineOrder::OneThird)], 30.0);
        let third = st.physics.throttle(id);
        let want = 100.0 * revolution_share(third, p.max_speed());
        assert!((at(&st) - want).abs() < 1e-9, "{} vs {want}", at(&st));
        assert!(at(&st) > 100.0 * third, "above linear");
        // Stopping, the shafts run on a little behind the engines: the view's share keeps
        // giving the rated revolutions (the engine sounds read them from it).
        run(&mut st, &[telegraph(id, EngineOrder::Stop)], 2.0);
        let share = crate::snapshot::view_shaft_share(&st, id);
        assert!(at(&st) > 0.0, "still turning");
        assert!(
            (share * 100.0 - at(&st)).abs() < 1e-9,
            "{share} {}",
            at(&st)
        );
    }

    #[test]
    fn a_lost_ship_runs_down_instead_of_stopping() {
        let (mut st, id) = steamer(100.0);
        run(&mut st, &[telegraph(id, EngineOrder::Flank)], 60.0);
        st.units[id.index()].alive = false;
        run(&mut st, &[], 1.0);
        let rpm = ship_shaft_rpm(&st, id);
        let e = 100.0 * (-1.0f64).exp();
        assert!((rpm - e).abs() < 1e-6, "a second after: {rpm} vs {e}");
        assert_eq!(
            crate::snapshot::Snapshot::capture(&st)
                .unit(id)
                .unwrap()
                .shaft_rpm,
            rpm,
            "the snapshot shows the running-down shafts"
        );
        run(&mut st, &[], 15.0);
        assert_eq!(ship_shaft_rpm(&st, id), 0.0, "and then stand");
    }

    #[test]
    fn an_engine_out_runs_down_and_damage_lowers_the_target() {
        let p = ShipParams {
            propulsion: Propulsion {
                max_speed: 8.0,
                power: 1.0e6,
                rpm: 120.0,
            },
            ..Default::default()
        };
        let whole = target_rpm(&p, 1.0, 1.0, true);
        assert_eq!(whole, 120.0);
        // One of two screws' engine rooms half wrecked: the screws' revolution share.
        let share = model::screws_revolution_share([1.0, 0.5]);
        let hurt = target_rpm(&p, 1.0, share, true);
        assert!((hurt - 120.0 * share).abs() < 1e-12 && hurt < whole);
        // The engines out: nothing to follow, the shafts run down a second behind.
        assert_eq!(target_rpm(&p, 1.0, 0.0, true), 0.0);
        assert_eq!(target_rpm(&p, 1.0, 1.0, false), 0.0);
        let after = follow(whole, target_rpm(&p, 1.0, 0.0, true), 1.0);
        assert!((after - whole * (-1.0f64).exp()).abs() < 1e-9);
    }

    #[test]
    fn rated_revolutions_from_the_data_or_the_flank_speed() {
        let (st, id) = steamer(0.0);
        let ClassParams::Ship(p) = &st.class_of(id).params else {
            unreachable!()
        };
        assert!((p.rated_rpm() - 10.0 * crate::snapshot::SHIP_RPM_PER_KNOT).abs() < 1e-9);
        let (st, id) = steamer(90.0);
        let ClassParams::Ship(p) = &st.class_of(id).params else {
            unreachable!()
        };
        assert_eq!(p.rated_rpm(), 90.0);
    }
}
