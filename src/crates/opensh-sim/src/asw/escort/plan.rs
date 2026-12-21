//! The group leader's plan for a contact
//! (part of [`super`]): each plan that applies draws its weight × an even random number
//! and the highest wins. An attack (weight 1) for a firm or heard contact, the nearest free
//! escorts by [`attackers_for`]; a search (weight 1) for a remembered one, the nearest free
//! escort alone; and at night, for a contact that is not firm, within [`SWEEP_RANGE`] of
//! the ship whose contact it is and more than [`SWEEP_AHEAD`] ahead of the group's centre,
//! the night sweep (weight [`SWEEP_WEIGHT`]) by every free escort within
//! [`SWEEP_ON_STATION`] of its station whose station is not astern of the convoy's rearmost
//! ship (`documentation/simulation/escorts/hunt-and-plans.md`). An attack plan of two or more
//! escorts may name one of them its listener ([`pick_listener`]), under both escort doctrines.

use super::*;

/// The weight of the attack and the search plans
/// (`documentation/simulation/escorts/hunt-and-plans.md`).
pub const PLAN_WEIGHT: f64 = 1.0;
/// The night sweep's weight (`documentation/simulation/escorts/hunt-and-plans.md`): against an
/// attack or a search alone it wins two times in three.
pub const SWEEP_WEIGHT: f64 = 1.5;
/// The sweep applies to a contact within this of the ship whose contact it is (m:
/// the reporting member, the passing ship of a shared contact, not
/// the leader) ...
pub const SWEEP_RANGE: f64 = 5000.0;
/// ... and more than this ahead of the group's centre (m;
/// `documentation/simulation/escorts/hunt-and-plans.md`).
pub const SWEEP_AHEAD: f64 = 2000.0;
/// A free escort sweeps when within this of its station (m;
/// `documentation/simulation/escorts/hunt-and-plans.md`), measured while it keeps station with no
/// orders.
pub const SWEEP_ON_STATION: f64 = 500.0;
/// A sweeping escort runs ahead at up to this (m/s; 30 kt, or its top speed if lower) ...
pub const SWEEP_SPEED: f64 = 30.0 * KNOT;
/// ... straight ahead along the leader's course from its own place to this short of abreast
/// of the contact (its own place when the contact is less than this ahead of it; m;
/// `documentation/simulation/escorts/hunt-and-plans.md`)...
pub const SWEEP_SHORT: f64 = 1000.0;
/// ... fires an illumination round there this far from itself, outwards on the line from the
/// group's centre through it (a lone escort dead ahead; m;
/// `documentation/simulation/escorts/hunt-and-plans.md`) ...
pub const SWEEP_FLARE_OUT: f64 = 1000.0;
/// ... then makes for a point this far square to the leader's course from the run point, on
/// its station's side (m; `documentation/simulation/escorts/hunt-and-plans.md`) ...
pub const SWEEP_OUT: f64 = 500.0;
/// ... at this speed (m/s; 9 kt), and rejoins.
pub const SWEEP_OUT_SPEED: f64 = 9.0 * KNOT;
/// A sweep point counts as reached within this (m;
/// `documentation/simulation/escorts/hunt-and-plans.md`).
pub const SWEEP_REACHED: f64 = 300.0;
/// The listener tactic: an attack plan of two or more escorts makes its last escort the
/// listener with this chance, drawn once per plan, else every escort attacks (*reference*:
/// about half and half) ...
pub const LISTENER_CHANCE: f64 = 0.5;
/// ... and the listener holds within this of the remembered contact (m; *reference*: about
/// 600 m), stopped and listening, its fixes reaching the attackers of its group by voice
/// radio, until no other escort of the plan attacks ([`listener_released`]) ...
pub const LISTENER_HOLD: f64 = 600.0;
/// ... no closer than this, clear of the attackers' charges (m; the default of
/// `Tunable::AswListenerStandoff`, *ours*: escorts never hurt one another).
pub const LISTENER_STANDOFF: f64 = 300.0;

/// One escort's night sweep (`documentation/simulation/escorts/hunt-and-plans.md`): the point it
/// runs to, the point out to its side, and whether it has turned out. (`flare` is kept for old
/// saves; the round's point is taken when the run is done, [`sweep_flare`].)
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct SweepPlan {
    pub(crate) run: DVec3,
    pub(crate) flare: DVec3,
    pub(crate) out: DVec3,
    pub(crate) turned: bool,
}

/// Where a sweeping escort at `at` aims its illumination round when its run is done
/// (`documentation/simulation/escorts/hunt-and-plans.md`): [`SWEEP_FLARE_OUT`] from itself,
/// outwards on the line from its group's `centre` through it; a lone escort (no centre, or on it)
/// dead ahead (`forward`).
pub(crate) fn sweep_flare(at: DVec3, centre: Option<DVec3>, forward: DVec3) -> DVec3 {
    let out = centre
        .map(|c| flat(at - c))
        .filter(|d| d.length() > 1.0)
        .map_or(flat(forward), |d| d.normalize());
    flat(at) + out.normalize_or_zero() * SWEEP_FLARE_OUT
}

/// The centre of `convoy`'s group (the mean position of its members).
pub(crate) fn group_centre(state: &SimState, convoy: crate::convoy::ConvoyId) -> Option<DVec3> {
    let members = state.convoy.members(convoy);
    (!members.is_empty()).then(|| {
        members
            .iter()
            .map(|u| flat(state.bodies[u.index()].position))
            .sum::<DVec3>()
            / members.len() as f64
    })
}

/// The leader's course of `convoy` (its heading; the formation's base course without a
/// leader).
fn leader_course(state: &SimState, convoy: crate::convoy::ConvoyId) -> Option<f64> {
    state
        .convoy
        .leader(convoy)
        .and_then(|l| state.bodies.get(l.index()))
        .map(|b| b.heading)
        .or_else(|| state.convoy.view(convoy).map(|v| v.course))
}

/// Whether the plan's draw `r` in `[0, 1)` makes it a listener plan ([`LISTENER_CHANCE`]).
pub fn listener_drawn(r: f64) -> bool {
    r < LISTENER_CHANCE
}

/// The listener of an attack plan whose escorts are `attackers` (the finder or the nearest
/// escort first) on boat `target`: with two or more, its last escort when the plan's seeded draw
/// ([`listener_drawn`]) makes it a listener plan; else none.
pub(crate) fn pick_listener(
    state: &SimState,
    attackers: &[UnitId],
    target: Option<UnitId>,
) -> Option<UnitId> {
    let (&first, &last) = (attackers.first()?, attackers.last()?);
    if attackers.len() < 2 {
        return None;
    }
    let salt = 0x4C_0000 + target.map_or(0, |t| u64::from(t.0));
    listener_drawn(roll(state, state.tick, first, salt)).then_some(last)
}

/// Whether a listener stops listening and attacks: no other escort attacks its boat
/// (`attackers_left` false), so it never waits on an attack that is over.
pub fn listener_released(attackers_left: bool) -> bool {
    !attackers_left
}

/// What a group's leader sends at a contact.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum GroupPlan {
    /// The nearest free escort searches the datum.
    Search(UnitId),
    /// These escorts sweep ahead.
    Sweep(Vec<UnitId>),
    /// These escorts attack a contact another unit holds firm or heard.
    Attack(Vec<UnitId>),
}

/// Whether `id`'s own eyes or sonar hold `t` now (a fix within [`FRESH`]): the contact is
/// firm (`documentation/simulation/escorts/hunt-and-plans.md`); radar or hydrophone alone make it
/// heard.
pub(crate) fn firm(state: &SimState, id: UnitId, t: UnitId) -> bool {
    let a = &state.sensors.acoustic;
    [a.sonar_fix(id, t), state.sensors.visual_fix(id, t)]
        .into_iter()
        .flatten()
        .any(|f| age(state.tick, f.at) <= FRESH)
}

/// The escorts of `convoy` that would sweep for a contact at `contact` that is not firm,
/// held by a ship at `holder` (`documentation/simulation/escorts/hunt-and-plans.md`): none by day
/// or unless the contact lies within [`SWEEP_RANGE`] of `holder` and more than [`SWEEP_AHEAD`]
/// ahead of the group's centre along the leader's course; else every free escort within
/// [`SWEEP_ON_STATION`] of its station whose station is not astern of the rearmost
/// non-escort ship's station (or the leader's when none is astern): only stern escorts are
/// left out.
pub(crate) fn sweepers(
    state: &SimState,
    convoy: crate::convoy::ConvoyId,
    contact: DVec3,
    holder: DVec3,
) -> Vec<UnitId> {
    if !is_night(state) {
        return Vec::new();
    }
    let (Some(centre), Some(leader), Some(course)) = (
        group_centre(state, convoy),
        state.convoy.leader(convoy),
        leader_course(state, convoy),
    ) else {
        return Vec::new();
    };
    let fwd = heading_vector(course);
    let near = horizontal_hypot(contact - holder) <= SWEEP_RANGE;
    if !near || flat(contact - centre).dot(fwd) <= SWEEP_AHEAD {
        return Vec::new();
    }
    let along = |p: DVec3| flat(p - centre).dot(fwd);
    // The rearmost non-escort ship's station, or the leader's when none lies astern of it.
    let leader_at = state
        .convoy
        .station_position(leader)
        .unwrap_or(state.bodies[leader.index()].position);
    let rear = state
        .convoy
        .members(convoy)
        .into_iter()
        .filter(|&u| u != leader && !is_escort(state, u.index()))
        .filter_map(|u| state.convoy.station_position(u))
        .map(along)
        .fold(along(leader_at), f64::min);
    free_escorts(state, convoy, None)
        .into_iter()
        .filter(|&u| {
            state.convoy.station_position(u).is_some_and(|st| {
                horizontal_hypot(st - state.bodies[u.index()].position) <= SWEEP_ON_STATION
                    && along(st) >= rear - 1e-6
            })
        })
        .collect()
}

/// Whether the night sweep (weight [`SWEEP_WEIGHT`]) beats the other plan (weight
/// [`PLAN_WEIGHT`]) on two draws for `unit` (`documentation/simulation/escorts/hunt-and-plans.md`).
pub(crate) fn sweep_wins(state: &SimState, unit: UnitId, salt: u64) -> bool {
    let other = PLAN_WEIGHT * roll(state, state.tick, unit, 0x91_0000 + 2 * salt);
    let sweep = SWEEP_WEIGHT * roll(state, state.tick, unit, 0x91_0001 + 2 * salt);
    sweep > other
}

/// Starts the night sweep of `escorts` of `convoy` on a contact at `contact` (boat `target`
/// if known; `documentation/simulation/escorts/hunt-and-plans.md`): each runs from its own place
/// straight ahead along the leader's course to [`SWEEP_SHORT`] short of abreast of the contact (its
/// own place when the contact is less than that ahead of it), then to a point [`SWEEP_OUT`] square
/// to the course from there on its station's side. Both points are fixed now.
pub(crate) fn start_sweep(
    state: &mut SimState,
    convoy: crate::convoy::ConvoyId,
    escorts: &[UnitId],
    contact: DVec3,
    target: Option<UnitId>,
    fix_at: Tick,
) {
    let tick = state.tick;
    let (Some(course), Some(centre)) = (leader_course(state, convoy), group_centre(state, convoy))
    else {
        return;
    };
    let fwd = heading_vector(course);
    let right = DVec3::new(course.cos(), 0.0, course.sin());
    for &e in escorts {
        let at = flat(state.bodies[e.index()].position);
        let ahead = (flat(contact - at).dot(fwd) - SWEEP_SHORT).max(0.0);
        let run = at + fwd * ahead;
        let station = state.convoy.station_position(e).map_or(at, flat);
        let side = if (station - centre).dot(right) >= 0.0 {
            1.0
        } else {
            -1.0
        };
        let plan = SweepPlan {
            run,
            flare: run,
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
        r.fix_at = Some(fix_at);
    }
}

/// The plans of the escorts that found a contact this tick while on patrol
/// (`documentation/simulation/escorts/hunt-and-plans.md`): a group already attacking the boat (or
/// sweeping for it, the contact not firm) only keeps its hunt; at night a contact that is not firm
/// and lies ahead may bring the sweep ([`sweepers`], [`sweep_wins`]); otherwise the attack, the
/// finder bringing the nearest free escorts ([`call_help`]).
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
                // The 5 km from the ship whose contact it is: the finder.
                let sweep = sweepers(state, c, contact, state.bodies[id.index()].position);
                if !sweep.is_empty() && sweep_wins(state, id, u64::from(t.0)) {
                    start_sweep(state, c, &sweep, contact, Some(t), tick);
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

/// The plan of group `g`'s leader for a remembered contact at `fix` held by a ship at
/// `holder`: the search by the group's nearest free escort to `at`, or
/// at night, when it applies and wins the draw, the sweep; `None` when no escort is free.
pub(crate) fn remembered_plan(
    state: &SimState,
    g: Group,
    free: Vec<UnitId>,
    at: DVec3,
    (fix, holder): (DVec3, DVec3),
    salt: u64,
) -> Option<GroupPlan> {
    if let Group::Convoy(c) = g {
        let sweep = sweepers(state, c, fix, holder);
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

/// The plan of group `g`'s leader for a contact at `fix` that another unit (a merchant, an
/// aircraft, another group's ship) holds firm (`is_firm`: eyes or sonar) or heard (radar or
/// hydrophone), passed on by the ship at `holder`: the attack by the [`attackers_for`] free
/// escorts nearest the contact (one, two of two or three, three of four or more), or at
/// night, for a contact that is not firm, possibly the sweep ([`sweepers`], [`sweep_wins`]);
/// `None` when no escort is free.
pub(crate) fn held_plan(
    state: &SimState,
    g: Group,
    free: Vec<UnitId>,
    (fix, holder): (DVec3, DVec3),
    is_firm: bool,
    salt: u64,
) -> Option<GroupPlan> {
    if !is_firm && let Group::Convoy(c) = g {
        let sweep = sweepers(state, c, fix, holder);
        if let Some(&first) = sweep.first()
            && sweep_wins(state, state.convoy.leader(c).unwrap_or(first), salt)
        {
            return Some(GroupPlan::Sweep(sweep));
        }
    }
    let mut near: Vec<(f64, UnitId)> = free
        .into_iter()
        .map(|u| (horizontal_hypot(state.bodies[u.index()].position - fix), u))
        .collect();
    if near.is_empty() {
        return None;
    }
    near.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.0.cmp(&y.1.0)));
    let n = attackers_for(near.len());
    Some(GroupPlan::Attack(
        near.into_iter().take(n).map(|(_, u)| u).collect(),
    ))
}

/// Starts the attack of `escorts` on boat `target` at `fix`, moving at `velocity`, a fix
/// taken at `fix_at`: each runs at it as on a contact of its own, its lead point
/// dead-reckoned until its own sensors find the boat; the first and the second share their
/// fixes by voice radio, the others take the first's. The last may be the plan's listener
/// ([`pick_listener`]).
pub(crate) fn start_held_attack(
    state: &mut SimState,
    escorts: &[UnitId],
    target: UnitId,
    (fix, velocity): (DVec3, DVec3),
    fix_at: Tick,
) {
    let tick = state.tick;
    let listener = pick_listener(state, escorts, Some(target));
    for (k, &e) in escorts.iter().enumerate() {
        let partner = if k == 0 {
            escorts.get(1).copied()
        } else {
            escorts.first().copied()
        };
        let r = &mut state.asw.rows[e.index()];
        r.set_mode(EscortMode::Attack, tick);
        r.plan_since = tick;
        if r.target != Some(target) {
            r.depth = None;
        }
        r.target = Some(target);
        r.datum = flat(fix);
        r.velocity = flat(velocity);
        r.track_firm = horizontal_hypot(velocity) > 1e-6;
        r.firm_at = Some(fix_at);
        r.track_from = None;
        r.fix_at = Some(fix_at);
        r.alarm = None;
        r.queued_alarm = None;
        r.partner = partner;
        r.listener = Some(e) == listener;
    }
}

/// A new plan after one ended while escort `id` still remembers its boat: the hour and the 20
/// minutes cap one plan, not the hunt. A boat one of its sensors still holds (firm or heard) gets
/// an attack from its patrol's own detection (`think`); a remembered one gets the group leader's
/// remembered plan ([`remembered_plan`]): a search by the nearest free escort, or at night possibly
/// the sweep. The contact keeps its clock (passing it on restarts nothing), so the hunt ends
/// `Lost contact time` after its last detection. Planned at once (*ours*: the leader's next
/// round is about a second later).
pub(crate) fn replan(state: &mut SimState, id: UnitId) {
    let tick = state.tick;
    let row = &state.asw.rows[id.index()];
    let (Some(fix_at), Some(t)) = (row.fix_at, row.target) else {
        return;
    };
    if row.mode != EscortMode::Patrol
        || age(tick, fix_at) > state.asw.config.lost_contact_time
        || !state.units.get(t.index()).is_some_and(|u| u.alive)
        || holds_any(state, id, t)
    {
        return;
    }
    let (fix, _) = row.reckoned(tick, &Tactics::in_force(state));
    let (velocity, depth) = (row.velocity, row.depth);
    let datum = row.datum;
    let g = group_of(state, id);
    let free = free_of(state, g);
    let holder = state.bodies[id.index()].position;
    let salt = 0x3_8000 + u64::from(id.0) * 64 + u64::from(t.0 % 64);
    match (
        remembered_plan(state, g, free, holder, (fix, holder), salt),
        g,
    ) {
        (Some(GroupPlan::Search(u)), _) => {
            let r = &mut state.asw.rows[u.index()];
            r.target = Some(t);
            r.datum = datum;
            r.velocity = velocity;
            r.depth = depth;
            r.fix_at = Some(fix_at);
            r.alarm = None;
            r.set_mode(EscortMode::Investigate, tick);
            r.plan_since = tick;
        }
        (Some(GroupPlan::Sweep(escorts)), Group::Convoy(c)) => {
            start_sweep(state, c, &escorts, fix, Some(t), fix_at);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_listener_is_picked_about_half_the_time_holds_near_the_contact_and_never_stalls() {
        // About half the plans over the seeds (each plan's own seeded draw).
        let picks = (0..2000u64)
            .filter(|&seed| {
                listener_drawn(crate::rng::unit_random(
                    seed,
                    Tick(40),
                    UnitId(3),
                    crate::rng::Stream::AswAi.salt() + 0x4C_0001,
                ))
            })
            .count();
        assert!((900..=1100).contains(&picks), "{picks} of 2000");
        // The hold: closes from afar, stops between the stand-off and 600 m, draws off when
        // closer.
        let approach = 12.0 * KNOT;
        let b = 1.0;
        assert_eq!(
            listener_order(2000.0, b, approach, LISTENER_STANDOFF),
            (Helm::Course(b), approach)
        );
        assert_eq!(
            listener_order(450.0, b, approach, LISTENER_STANDOFF),
            (Helm::Hold, 0.0)
        );
        let (helm, speed) = listener_order(100.0, b, 25.0, LISTENER_STANDOFF);
        assert_eq!(helm, Helm::Course(b + std::f64::consts::PI));
        assert!(speed > 0.0 && speed <= LISTEN_MIN);
        // Walked along her own orders she settles inside 600 m, from far or from on top of
        // the boat, and stays there.
        for start in [4000.0, 50.0] {
            let mut d: f64 = start;
            for _ in 0..20 * 1200 {
                let (helm, v) = listener_order(d, 0.0, approach, LISTENER_STANDOFF);
                let step = v * DT;
                d = match helm {
                    Helm::Course(0.0) => d - step,
                    Helm::Course(_) => d + step,
                    _ => d,
                };
            }
            assert!(
                (LISTENER_STANDOFF..=LISTENER_HOLD).contains(&d),
                "from {start} m: {d:.0} m"
            );
        }
        // She never waits on an attack that is over.
        assert!(listener_released(false));
        assert!(!listener_released(true));
    }
}
