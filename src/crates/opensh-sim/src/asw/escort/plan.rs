//! The group leader's plan for a contact (twoteam/ai_escorts_spec_two_team.md 3.4, 3.5, 3.6
//! (A); part of [`super`]): each plan that applies draws its weight × an even random number
//! and the highest wins. An attack (weight 1) for a firm or heard contact, the nearest free
//! escorts by [`attackers_for`]; a search (weight 1) for a remembered one, the nearest free
//! escort alone; and at night, for a contact that is not firm, within [`SWEEP_LEADER_RANGE`]
//! of the leader and more than [`SWEEP_AHEAD`] ahead of the group's centre, the night sweep
//! (weight [`SWEEP_WEIGHT`]) by every free escort on its station in the front part of the
//! formation.

use super::*;

/// The weight of the attack and the search plans (3.4 (A)).
pub const PLAN_WEIGHT: f64 = 1.0;
/// The night sweep's weight (3.4 (A)): against an attack or a search alone it wins two
/// times in three.
pub const SWEEP_WEIGHT: f64 = 1.5;
/// The sweep applies to a contact within this of the group's leader (m; 3.4 (A)) ...
pub const SWEEP_LEADER_RANGE: f64 = 5000.0;
/// ... and more than this ahead of the group's centre (m; 3.4 (A)).
pub const SWEEP_AHEAD: f64 = 2000.0;
/// An escort counts as on its station within this of it (m; 7.3 (A): "within 50 m").
pub const ON_STATION: f64 = 50.0;
/// A sweeping escort runs ahead at up to this (m/s; 3.6 (A): 30 kt, or its top speed if
/// lower) ...
pub const SWEEP_SPEED: f64 = 30.0 * KNOT;
/// ... to a point abreast of the contact less this (m; 3.6 (A): 1 km) ...
pub const SWEEP_SHORT: f64 = 1000.0;
/// ... fires an illumination round this far out (m; 3.6 (A): "about 1 km out from the
/// convoy"; *our reading*, A?: 1 km further out to its own station's side from that point)
/// ...
pub const SWEEP_FLARE_OUT: f64 = 1000.0;
/// ... then steers this much further out to its own station's side (m; 3.6 (A)) ...
pub const SWEEP_OUT: f64 = 500.0;
/// ... at this speed (m/s; 3.6 (A): 9 kt), and rejoins.
pub const SWEEP_OUT_SPEED: f64 = 9.0 * KNOT;
/// A sweep point counts as reached within this (m). *Ours.*
pub const SWEEP_REACHED: f64 = 150.0;

/// One escort's night sweep (3.6 (A)): the point it runs to, the shell's point, the point
/// out to its side, and whether it has turned out.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct SweepPlan {
    pub(crate) run: DVec3,
    pub(crate) flare: DVec3,
    pub(crate) out: DVec3,
    pub(crate) turned: bool,
}

/// What a group's leader sends at a contact.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum GroupPlan {
    /// The nearest free escort searches the datum (3.5 (A)).
    Search(UnitId),
    /// These escorts sweep ahead (3.6 (A)).
    Sweep(Vec<UnitId>),
}

/// Whether `id`'s own eyes or sonar hold `t` now (a fix within [`FRESH`]): the contact is
/// firm (2.8 (A)); radar or hydrophone alone make it heard.
pub(crate) fn firm(state: &SimState, id: UnitId, t: UnitId) -> bool {
    let a = &state.sensors.acoustic;
    [a.sonar_fix(id, t), state.sensors.visual_fix(id, t)]
        .into_iter()
        .flatten()
        .any(|f| age(state.tick, f.at) <= FRESH)
}

/// The escorts of `convoy` that would sweep for a contact at `contact` that is not firm
/// (3.4, 3.6 (A)): none by day or unless the contact lies within [`SWEEP_LEADER_RANGE`] of
/// the leader and more than [`SWEEP_AHEAD`] ahead of the group's centre; else every free
/// escort within [`ON_STATION`] of its station whose station lies ahead of the centre (the
/// front part of the formation, *our reading*, A?).
pub(crate) fn sweepers(
    state: &SimState,
    convoy: crate::convoy::ConvoyId,
    contact: DVec3,
) -> Vec<UnitId> {
    if state.sensors.environment.daylight >= NIGHT {
        return Vec::new();
    }
    let (Some(view), Some(leader)) = (state.convoy.view(convoy), state.convoy.leader(convoy))
    else {
        return Vec::new();
    };
    let members = state.convoy.members(convoy);
    if members.is_empty() {
        return Vec::new();
    }
    let centre = members
        .iter()
        .map(|u| flat(state.bodies[u.index()].position))
        .sum::<DVec3>()
        / members.len() as f64;
    let fwd = heading_vector(view.course);
    let near_leader =
        horizontal_hypot(contact - state.bodies[leader.index()].position) <= SWEEP_LEADER_RANGE;
    if !near_leader || flat(contact - centre).dot(fwd) <= SWEEP_AHEAD {
        return Vec::new();
    }
    free_escorts(state, convoy, None)
        .into_iter()
        .filter(|&u| {
            state.convoy.station_position(u).is_some_and(|st| {
                horizontal_hypot(st - state.bodies[u.index()].position) <= ON_STATION
                    && flat(st - centre).dot(fwd) > 0.0
            })
        })
        .collect()
}

/// Whether the night sweep (weight [`SWEEP_WEIGHT`]) beats the other plan (weight
/// [`PLAN_WEIGHT`]) on two draws for `unit` (3.4 (A)).
pub(crate) fn sweep_wins(state: &SimState, unit: UnitId, salt: u64) -> bool {
    let other = PLAN_WEIGHT * roll(state, state.tick, unit, 0x91_0000 + 2 * salt);
    let sweep = SWEEP_WEIGHT * roll(state, state.tick, unit, 0x91_0001 + 2 * salt);
    sweep > other
}

/// Starts the night sweep of `escorts` of `convoy` on a contact at `contact` (boat `target`
/// if known; 3.6 (A)): each runs to the point abreast of the contact less [`SWEEP_SHORT`]
/// on its own line, then out to its own station's side.
pub(crate) fn start_sweep(
    state: &mut SimState,
    convoy: crate::convoy::ConvoyId,
    escorts: &[UnitId],
    contact: DVec3,
    target: Option<UnitId>,
) {
    let tick = state.tick;
    let Some(view) = state.convoy.view(convoy) else {
        return;
    };
    let fwd = heading_vector(view.course);
    let right = DVec3::new(view.course.cos(), 0.0, view.course.sin());
    let guide = flat(view.position);
    let along = flat(contact - guide).dot(fwd) - SWEEP_SHORT;
    for &e in escorts {
        let at = flat(state.bodies[e.index()].position);
        let lateral = (at - guide).dot(right);
        let side = if lateral >= 0.0 { 1.0 } else { -1.0 };
        let run = guide + fwd * along + right * lateral;
        let plan = SweepPlan {
            run,
            flare: run + right * side * SWEEP_FLARE_OUT,
            out: run + right * side * SWEEP_OUT,
            turned: false,
        };
        let r = &mut state.asw.rows[e.index()];
        r.set_mode(EscortMode::Sweep, tick);
        r.plan_since = tick;
        r.sweep = Some(plan);
        r.alarm = None;
        r.queued_alarm = None;
        if target.is_some() {
            r.target = target;
        }
        r.datum = flat(contact);
        r.velocity = DVec3::ZERO;
        r.fix_at = Some(tick);
    }
}

/// The plans of the escorts that found a contact this tick while on patrol (3.2, 3.4 (A)):
/// a group already attacking the boat (or sweeping for it, the contact not firm) only keeps
/// its hunt; at night a contact that is not firm and lies ahead may bring the sweep
/// ([`sweepers`], [`sweep_wins`]); otherwise the attack, the finder bringing the nearest
/// free escorts ([`call_help`]).
pub(crate) fn plan_attacks(state: &mut SimState, finders: &[UnitId], events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    for &id in finders {
        let row = &state.asw.rows[id.index()];
        let Some(t) = row.target.filter(|_| row.mode == EscortMode::Patrol) else {
            continue;
        };
        let contact = row.datum;
        let is_firm = firm(state, id, t);
        let convoy = state.convoy.convoy_of(id);
        if let Some(c) = convoy {
            let hunted = state.convoy.members(c).into_iter().any(|u| {
                let r = &state.asw.rows[u.index()];
                r.target == Some(t)
                    && (r.mode == EscortMode::Attack || r.mode == EscortMode::Sweep && !is_firm)
            });
            if hunted {
                continue;
            }
            if !is_firm {
                let sweep = sweepers(state, c, contact);
                if !sweep.is_empty() && sweep_wins(state, id, u64::from(t.0)) {
                    start_sweep(state, c, &sweep, contact, Some(t));
                    continue;
                }
            }
        }
        let r = &mut state.asw.rows[id.index()];
        r.set_mode(EscortMode::Attack, tick);
        r.plan_since = tick;
        call_help(state, id, events);
    }
}

/// The plan of group `g`'s leader for a remembered contact at `fix` (3.4, 3.5, 3.6 (A)):
/// the search by the group's nearest free escort to `at`, or at night, when it applies
/// and wins the draw, the sweep; `None` when no escort is free.
pub(crate) fn remembered_plan(
    state: &SimState,
    g: Group,
    free: Vec<UnitId>,
    at: DVec3,
    fix: DVec3,
    salt: u64,
) -> Option<GroupPlan> {
    if let Group::Convoy(c) = g {
        let sweep = sweepers(state, c, fix);
        if let Some(&first) = sweep.first()
            && sweep_wins(state, state.convoy.leader(c).unwrap_or(first), salt)
        {
            return Some(GroupPlan::Sweep(sweep));
        }
    }
    free.into_iter()
        .map(|u| (horizontal_hypot(state.bodies[u.index()].position - at), u))
        .min_by(|x, y| x.0.total_cmp(&y.0).then(x.1.0.cmp(&y.1.0)))
        .map(|(_, u)| GroupPlan::Search(u))
}
