//! Keeping an escort's own side clear of her charges (part of [`super`]). *Ours*: the rule
//! that the AI never hurts its own side, under either doctrine, as [`self_safe_setting`]
//! keeps a ship clear of her own charges.
//!
//! - While another escort leads an attack, the others hold outside her pattern's reach of
//!   the aim ([`lead_keep_off`]): one inside it turns away and runs no pattern of her own
//!   (`approach::attack_steer`), the attack plan's listener stands off at least as far.
//! - No charge goes in the water while a ship of her side could be within its damage reach
//!   when it goes off ([`friend_in_reach`]): the escort holds her releases, and her empty
//!   launchers' fire calls, that tick ([`run_patterns`]) and drops on once the ship is clear.

use super::*;

/// The racks and throwers of a ship, loaded or not (their charges set her pattern's reach).
fn charge_launchers(launchers: &[Launcher]) -> impl Iterator<Item = &Launcher> {
    launchers
        .iter()
        .filter(|l| matches!(l.kind, LauncherKind::Rack | LauncherKind::Thrower))
}

/// How far from ship `id`'s centre one of her charges can put its burst (m): her stern
/// (half her length) or her longest throw, whichever is farther.
fn drop_reach(state: &SimState, id: UnitId) -> f64 {
    let half = state.damage.hull(id).map_or(0.0, |h| h.length / 2.0);
    charge_launchers(state.asw.launchers(id))
        .filter(|l| l.kind == LauncherKind::Thrower)
        .flat_map(|l| l.ranges.iter().copied())
        .fold(half, f64::max)
}

/// The largest damage reach of ship `id`'s charges ([`blast_reach`]; 0 without any).
fn charge_reach(state: &SimState, id: UnitId) -> f64 {
    charge_launchers(state.asw.launchers(id))
        .map(|l| blast_reach(&l.charge))
        .fold(0.0, f64::max)
}

/// The distance (m) escort `own` keeps from the aim of an attack `leader` leads: the run's
/// box over the boat ([`OVER_BOX`] to either side and along), the leader's farthest drop
/// from her centre ([`drop_reach`]) and her charges' reach ([`blast_reach`]), plus `own`'s
/// half length.
pub(super) fn lead_keep_off(state: &SimState, leader: UnitId, own: UnitId) -> f64 {
    let half = state.damage.hull(own).map_or(0.0, |h| h.length / 2.0);
    std::f64::consts::SQRT_2 * OVER_BOX
        + drop_reach(state, leader)
        + charge_reach(state, leader)
        + half
}

/// Depths (m) at which a charge of escort `id` may go off this tick: the contact's depth
/// (or each charge's default) ± [`DEPTH_SPREAD`] within the year's limit, no shallower than
/// her own safe setting at `speed` and `hull` off the stern ([`self_safe_setting`]), widened
/// by each charge's `depth_precision` and never above 2 m; with the slowest fall speed and
/// the largest reach of her charges. Every charge launcher counts, loaded or empty: an
/// empty launcher's fire call (the data set's out-of-charges count) is held exactly where a
/// loaded one in its place would be. `None` without charge launchers.
fn burst_span(
    state: &SimState,
    id: UnitId,
    speed: f64,
    hull: &crate::damage::HullProfile,
) -> Option<Span> {
    let row = &state.asw.rows[id.index()];
    let limit = charge_depth_limit(state, id);
    charge_launchers(&row.launchers)
        .map(|l| {
            let c = &l.charge;
            let depth = row.depth.unwrap_or(c.default_depth);
            let floor = self_safe_setting(c, speed, 0.0, 0.0, hull);
            let shallow = depth_setting(depth, 0.0, 0.0, limit);
            let deep = depth_setting(depth, 1.0, floor, limit);
            Span {
                shallow: (shallow - c.depth_precision).max(2.0),
                deep: deep + c.depth_precision,
                fall: c.fall_speed.max(0.1),
                reach: blast_reach(c),
            }
        })
        .reduce(|a, b| Span {
            shallow: a.shallow.min(b.shallow),
            deep: a.deep.max(b.deep),
            fall: a.fall.min(b.fall),
            reach: a.reach.max(b.reach),
        })
}

/// The bursts an escort's charges may make: between `shallow` and `deep` (m), sinking at
/// `fall` (m/s), hurting a hull within `reach` (m).
#[derive(Debug, Clone, Copy)]
struct Span {
    shallow: f64,
    deep: f64,
    fall: f64,
    reach: f64,
}

/// Depth step (m) at which [`friend_in_reach`] tries the bursts of a span.
const SPAN_STEP: f64 = 1.0;

/// True when a live ship of escort `id`'s side (other than her own hull, which
/// [`self_safe_setting`] keeps clear) could lie within a charge's reach when it goes off,
/// were she to release one now at `speed` (m/s) with `hull`: the burst anywhere within her
/// [`drop_reach`] and at any depth of her [`burst_span`]; the ship anywhere she can run to
/// at her present speed by then (any course), her hull as a disc of her half length down
/// to her draught.
pub(super) fn friend_in_reach(
    state: &SimState,
    id: UnitId,
    speed: f64,
    hull: &crate::damage::HullProfile,
) -> bool {
    let Some(span) = burst_span(state, id, speed, hull) else {
        return false;
    };
    let side = state.units[id.index()].side;
    let from = flat(state.bodies[id.index()].position);
    let drop = drop_reach(state, id);
    state.units.iter().enumerate().any(|(j, u)| {
        if j == id.index() || !u.alive || u.kind != UnitKind::Ship || u.side != side {
            return false;
        }
        let body = state.bodies[j];
        let (half, draft) = state
            .damage
            .hull(UnitId(j as u32))
            .map_or((0.0, 0.0), |h| (h.length / 2.0, h.draft));
        let apart = horizontal_hypot(flat(body.position) - from) - drop - half;
        let run = body.speed.abs();
        // Clear of every burst: the nearest she can come (at the deepest burst) and the
        // shallowest burst's height over her keel together lie beyond the reach.
        let nearest = (apart - run * span.deep / span.fall).max(0.0);
        let least_below = (span.shallow - draft).max(0.0);
        if nearest * nearest + least_below * least_below > span.reach * span.reach {
            return false;
        }
        let mut burst = span.shallow;
        loop {
            let near = (apart - run * burst / span.fall).max(0.0);
            let below = (burst - draft).max(0.0);
            if near * near + below * below <= span.reach * span.reach {
                return true;
            }
            if burst >= span.deep {
                return false;
            }
            burst = (burst + SPAN_STEP).min(span.deep);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asw::stand_in_escort_class;
    use crate::state::{Body, Side};

    fn two_escorts(apart: f64, second_side: Side) -> (SimState, UnitId, UnitId) {
        let mut state = SimState::new(5);
        let c = state.add_class(stand_in_escort_class());
        let a = state.spawn("a", UnitKind::Ship, Side::Allies, c, false, Body::default());
        let b = state.spawn(
            "b",
            UnitKind::Ship,
            second_side,
            c,
            false,
            Body {
                position: DVec3::new(apart, 0.0, 0.0),
                ..Body::default()
            },
        );
        state.asw.rows[a.index()].depth = Some(20.0);
        (state, a, b)
    }

    #[test]
    fn a_friend_close_by_holds_the_charges_and_one_clear_of_them_does_not() {
        let (state, a, _) = two_escorts(120.0, Side::Allies);
        let hull = state.damage.hull(a).expect("hull");
        assert!(friend_in_reach(&state, a, 8.0, &hull));
        let (state, a, _) = two_escorts(2000.0, Side::Allies);
        assert!(!friend_in_reach(&state, a, 8.0, &hull));
        // Another side's ship is not held for.
        let (state, a, _) = two_escorts(120.0, Side::Axis);
        assert!(!friend_in_reach(&state, a, 8.0, &hull));
    }

    #[test]
    fn an_empty_escort_is_held_where_a_loaded_one_would_be() {
        let (mut state, a, _) = two_escorts(120.0, Side::Allies);
        let hull = state.damage.hull(a).expect("hull");
        for l in &mut state.asw.rows[a.index()].launchers {
            l.ammo = 0;
        }
        assert!(friend_in_reach(&state, a, 8.0, &hull));
        let (mut state, a, _) = two_escorts(2000.0, Side::Allies);
        for l in &mut state.asw.rows[a.index()].launchers {
            l.ammo = 0;
        }
        assert!(!friend_in_reach(&state, a, 8.0, &hull));
    }

    #[test]
    fn a_running_friend_is_held_for_farther_off() {
        let (mut state, a, b) = two_escorts(300.0, Side::Allies);
        let hull = state.damage.hull(a).expect("hull");
        assert!(!friend_in_reach(&state, a, 8.0, &hull));
        state.bodies[b.index()].speed = 15.0;
        assert!(friend_in_reach(&state, a, 8.0, &hull));
    }

    #[test]
    fn the_keep_off_covers_the_leaders_box_drop_and_reach() {
        let (state, a, b) = two_escorts(1000.0, Side::Allies);
        let keep = lead_keep_off(&state, a, b);
        let half = state.damage.hull(b).expect("hull").length / 2.0;
        assert!(keep >= std::f64::consts::SQRT_2 * OVER_BOX + charge_reach(&state, a) + half);
    }
}
