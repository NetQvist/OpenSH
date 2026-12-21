//! The escorts' decisions per tick ([`think`]): each escort's situation, its fix, its mode
//! changes and its steering, then the calls and star shells collected over all escorts
//! (part of [`super`]).

use super::*;
use crate::scratch::fill_live;

/// What every escort's decision this tick shares: the tick, the configuration, the
/// doctrine's table and its tunables, which units are escorts and each escort's own best
/// fix, and the night.
pub(super) struct ThinkCtx {
    pub(super) tick: Tick,
    pub(super) cfg: crate::asw::AswConfig,
    /// The escort doctrine's table (`SimState::fidelity`).
    pub(super) tactics: Tactics,
    /// Hard escorts' star-shell interval while attacking (s; `Tunable::AswAttackStarInterval`).
    pub(super) attack_star_interval: f64,
    /// The listener's least distance from the contact (m; `Tunable::AswListenerStandoff`).
    pub(super) listener_standoff: f64,
    escorts: Vec<bool>,
    own: Vec<Option<(UnitId, Fix, u8)>>,
    night: bool,
    /// The rows whose mode is not [`EscortMode::Patrol`] (any order), kept up to date
    /// while the escorts think: only an escort's own row changes in its turn.
    hunting: Vec<usize>,
}

/// Decisions collected over all escorts and carried out after the loop.
#[derive(Default)]
pub(super) struct Pending {
    /// Escorts starting an attack, whose group's plan brings more (3.4 (A)).
    calls: Vec<UnitId>,
    /// Escorts on patrol that found a boat: their group's leader plans (3.4 (A),
    /// [`plan_attacks`]).
    plans: Vec<UnitId>,
    /// Escorts released from a hunt whose helpers are let go.
    released: Vec<UnitId>,
    /// Star shells to fire: by whom, where.
    flares: Vec<(UnitId, DVec3)>,
    /// Escorts whose plan ended while they still remember the boat: their group plans
    /// afresh (3.8 (A), [`replan`]).
    replans: Vec<UnitId>,
}

/// One escort's view of the hunt this tick, gathered before its row is changed.
pub(super) struct Situation {
    pub(super) id: UnitId,
    pub(super) body: crate::state::Body,
    pub(super) max_speed: f64,
    /// Her turning radius at full rudder (m) at her top speed and at
    /// [`Self::listen_speed`] (the ship's handling, from her data type and length).
    pub(super) turn_radius: (f64, f64),
    /// The best fix known (its own or its partner's), and whether the partner's.
    best: Option<(UnitId, Fix, u8)>,
    /// Where the ship whose fix `best` is stands: this escort, or her partner (a bearing is
    /// that ship's).
    best_from: DVec3,
    /// Rolls of this approach (offset chance, angle, side), keyed by the runs made.
    pub(super) rolls: (f64, f64, f64),
    /// Skill of the group's leader (the escort's own when alone): it decides the offset
    /// approach (4.2 (A)).
    pub(super) leader_skill: f64,
    /// Another escort holds the lead of an attack on the same target (4.4 (A)).
    pub(super) other_lead: bool,
    /// While another leads: how far this escort keeps from the aim, clear of the leader's
    /// pattern ([`lead_keep_off`]; 0 otherwise).
    pub(super) lead_keep_off: f64,
    /// The target is in sight of this escort's own eyes.
    pub(super) in_sight: bool,
    /// The target's depth now, if it is a live submarine.
    pub(super) boat_depth: Option<f64>,
    /// Water depth under the escort (none without a sea floor).
    pub(super) water: Option<f64>,
    stars: u32,
    /// Its own eyes or sonar hold the target now: the contact is firm (2.8 (A)).
    firm: bool,
    /// A sweeping escort's group centre (the sweep's illumination point, 3.6 (A)).
    centre: Option<DVec3>,
    /// Its hedgehog salvo is still leaving the launcher ([`hedgehog_release`], 4.5 (A)).
    pub(super) salvo_out: bool,
    /// The speed at which its sonar keeps most of its range
    /// ([`crate::asw::sonar_listening_speed`]; m/s).
    pub(super) listen_speed: f64,
    /// The sink rate of its depth charges (m/s; the first rack's or thrower's charge, *data*
    /// `fall_speed`; none without one).
    pub(super) fall_speed: Option<f64>,
    /// A ship with throwers but no racks passes her aim this far abeam: her throwers' shortest
    /// range that lands clear of her ([`kgun_throw`]; m).
    pub(super) throw_offset: Option<f64>,
    /// Charges of her own still sinking.
    pub(super) charges_out: bool,
    /// Her sonar's closest and farthest range (m), how far its beam looks down below the
    /// horizontal and how far either side of the bow it covers (rad): *data* `MinRange`,
    /// `MaxRange`, `MaxElevation` − 90°, `MaxBearing`.
    pub(super) sonar: Option<(f64, f64, f64, f64)>,
}

/// Escorts decide and steer.
pub(crate) fn think(state: &mut SimState, orders: &mut Vec<Order>, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let cfg = state.asw.config;
    crate::asw::radar::sweep(state);
    let n = state.units.len();
    let mut escorts = std::mem::take(&mut state.scratch.asw.escorts);
    // A removed unit (not alive) is no escort.
    fill_live(&mut escorts, n, false, state.live_ids(), |id| {
        is_escort(state, id.index())
    });
    let mut hunting = std::mem::take(&mut state.scratch.asw.hunting);
    hunting.clear();
    hunting.extend(
        state
            .asw
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.mode != EscortMode::Patrol)
            .map(|(j, _)| j),
    );
    let mut own = std::mem::take(&mut state.scratch.asw.own);
    fill_live(&mut own, n, None, state.live_ids(), |id| {
        if escorts[id.index()] && state.detail.full(id) {
            best_fix(state, id, &hunting)
        } else {
            None
        }
    });
    let night = is_night(state);
    let mut ctx = ThinkCtx {
        tick,
        cfg,
        tactics: Tactics::in_force(state),
        attack_star_interval: state
            .tunables
            .get(crate::tunables::Tunable::AswAttackStarInterval),
        listener_standoff: state
            .tunables
            .get(crate::tunables::Tunable::AswListenerStandoff),
        escorts,
        own,
        night,
        hunting,
    };
    let mut pending = Pending::default();
    for i in state.live_ids().map(|id| id.index()) {
        // Out of play (`detail`) an escort keeps its route or station; an alarm brings
        // it into play at the next check.
        if !ctx.escorts[i] || !state.detail.full(UnitId(i as u32)) {
            // An escort out of the fight (8.2 (A)) drops its hunt.
            if state.asw.rows[i].mode != EscortMode::Patrol && !ctx.escorts[i] {
                state.asw.rows[i].set_mode(EscortMode::Patrol, tick);
            }
        } else {
            think_one(state, i, &ctx, &mut pending, orders, events);
        }
        // Row `i` alone may have changed its mode in its turn.
        let now = state.asw.rows[i].mode != EscortMode::Patrol;
        match (ctx.hunting.iter().position(|&j| j == i), now) {
            (Some(k), false) => {
                ctx.hunting.swap_remove(k);
            }
            (None, true) => ctx.hunting.push(i),
            _ => {}
        }
    }
    let Pending {
        calls,
        plans,
        released,
        flares,
        replans,
    } = pending;
    for p in released {
        for r in state.asw.rows.iter_mut() {
            if r.partner == Some(p) {
                r.partner = None;
            }
        }
    }
    for caller in calls {
        call_help(state, caller, events);
    }
    plan_attacks(state, &plans, events);
    for id in replans {
        replan(state, id);
    }
    for (escort, position) in flares {
        fire_unless_held_back(state, escort, position, events);
    }
    state.scratch.asw.escorts = ctx.escorts;
    state.scratch.asw.own = ctx.own;
    state.scratch.asw.hunting = ctx.hunting;
}

/// Escort `i` decides (fix, mode, star shells) and steers.
pub(super) fn think_one(
    state: &mut SimState,
    i: usize,
    ctx: &ThinkCtx,
    pending: &mut Pending,
    orders: &mut Vec<Order>,
    events: &mut Vec<SimEvent>,
) {
    let tick = ctx.tick;
    let s = situation(state, i, ctx);
    let (id, body) = (s.id, s.body);
    // The sonar's echo, for the range it holds the contact at.
    let held = state.asw.rows[i]
        .target
        .and_then(|t| state.sensors.acoustic.sonar_fix(id, t));
    // 8.2 (A): a damaged ship (water in her hull, or any damage to her rudder, a screw or
    // its engine room: `DamageState::ship_damaged`) leaves her hunt and takes no other
    // while she is damaged ([`leave_hunt`]).
    let hurt = state.damage.ship_damaged(id);
    let row = &mut state.asw.rows[i];
    row.damaged |= hurt;
    let (fresh_quality, fix_age) = take_fix(row, &s, held, (tick, &ctx.tactics));
    // The remembered depth: the boat's depth at the last detection (charges are set to
    // it, twoteam/ai_escorts_spec_two_team.md 4.6 (A)).
    if fix_age <= FRESH
        && let Some(d) = s.boat_depth
    {
        row.depth = Some(d);
    }

    // Mode changes.
    if hurt {
        leave_hunt(row, id, tick, pending, events);
    } else {
        change_mode(
            row,
            &state.units,
            &s,
            ctx,
            (fresh_quality, fix_age),
            pending,
            events,
        );
    }

    // Illumination at night (3.5, 3.7 (A)), at most the guns' reach away (*data*:
    // `Sim.cfg [AI Cannons] Max fire range`); a round due while one burns near its aim is
    // held back (`fire_unless_held_back`), the clock drawn anew.
    let star_range = state.guns.ai.cannons.max_fire_range;
    let r = (
        roll(state, tick, id, 0x5A_0000),
        roll(state, tick, id, 0x5A_0001),
    );
    let row = &mut state.asw.rows[i];
    // (A sweeping escort fires its own one shell, `change_mode`.)
    if ctx.night
        && !matches!(row.mode, EscortMode::Patrol | EscortMode::Sweep)
        && s.stars > 0
        && tick >= row.next_star
    {
        let (at, every) = star_shell(row, &body, r, ctx);
        if horizontal_hypot(at - body.position) <= star_range {
            row.stars_fired += 1;
            row.next_star = Tick(tick.0 + (every / DT).round().max(1.0) as u64);
            pending.flares.push((id, at));
        }
    }

    // Steering. The sonar detects in every mode; whether it pings audibly follows its own
    // rule (`sensors::acoustic::ping_sounds`), not the mode.
    if row.mode == EscortMode::Patrol {
        row.last_course = None;
        row.last_speed = None;
        row.last_rudder = None;
        state.ai.resume(id);
        return;
    }
    // No ramming run (twoteam/ai_escorts_spec_two_team.md 7.5 (A)): a boat in sight near the
    // surface gets no charges and the escort comes on through the lead point (4.5 (A)).
    let (helm, speed) = steer(row, &s, ctx, (fresh_quality, fix_age));
    let row = &mut state.asw.rows[i];
    match helm {
        Helm::Course(course) => {
            let course = course.rem_euclid(std::f64::consts::TAU);
            row.last_rudder = None;
            if row
                .last_course
                .is_none_or(|c| angle_diff(course, c).abs() > COURSE_EPSILON)
            {
                row.last_course = Some(course);
                orders.push(Order {
                    unit: id,
                    command: Command::Course(course),
                });
            }
        }
        Helm::Hold => {}
        Helm::Rudder(r) => {
            row.last_course = None;
            if row
                .last_rudder
                .is_none_or(|l| (l - r).abs() > 0.25f64.to_radians())
            {
                row.last_rudder = Some(r);
                orders.push(Order {
                    unit: id,
                    command: Command::Rudder(r),
                });
            }
        }
    }
    if row.last_speed != Some(speed) {
        row.last_speed = Some(speed);
        orders.push(Order {
            unit: id,
            command: Command::Speed(speed),
        });
    }
}

/// Where the next star shell goes and how long until the one after (s): searching for a
/// datum, over the datum (3.5 (A)); hunting, towards the contact [`STAR_DISTANCE`] out from
/// the escort (3.7 (A)); the interval on average [`STAR_INTERVAL`] at random
/// (exponential) in every hunting mode; under Hard escorts, while attacking, the tunable
/// attack interval ([`STAR_INTERVAL_ENGAGED`]). `r` two draws.
fn star_shell(
    row: &Escort,
    body: &crate::state::Body,
    r: (f64, f64),
    ctx: &ThinkCtx,
) -> (DVec3, f64) {
    let (datum, _) = row.reckoned(ctx.tick, &ctx.tactics);
    let at = if row.mode == EscortMode::Investigate {
        datum
    } else {
        let to = flat(datum - body.position);
        let dir = if to.length() > 1.0 {
            to.normalize()
        } else {
            body.forward()
        };
        let d = STAR_DISTANCE.0 + (STAR_DISTANCE.1 - STAR_DISTANCE.0) * r.0;
        flat(body.position) + dir * d
    };
    let every = if row.mode == EscortMode::Attack && ctx.tactics.attack_stars {
        ctx.attack_star_interval
    } else {
        -STAR_INTERVAL * (1.0 - r.1).max(1e-6).ln()
    };
    (at, every)
}

/// Escort `i`'s situation: its body and speeds, the best fix (its partner's knowledge when
/// better, by voice radio; a partner no longer an escort is dropped), the rolls of this
/// approach, its group leader's skill, whether another escort leads the attack on its
/// target, the target in sight and its depth, the water under it and star shells left.
pub(super) fn situation(state: &mut SimState, i: usize, ctx: &ThinkCtx) -> Situation {
    let (escorts, own) = (&ctx.escorts, &ctx.own);
    let id = UnitId(i as u32);
    let body = state.bodies[i];
    let listen_speed = crate::asw::sonar_listening_speed(
        &state.sensors.acoustic.config,
        state.asw.config.listening_reach,
    );
    let (max_speed, turn_radius) = match &state.class_of(id).params {
        crate::state::ClassParams::Ship(p) => {
            let max = p.max_speed();
            let h = crate::physics::handling::Handling::for_ship(p);
            let radius = |v: f64| {
                let rate = h.steady_rate(h.max_rudder, v, p.hull.length, false).abs();
                if rate > 1e-9 { v / rate } else { 0.0 }
            };
            (max, (radius(max), radius(listen_speed.min(max))))
        }
        _ => (0.0, (0.0, 0.0)),
    };
    // The partner's knowledge, when better (voice radio).
    let mut best = own[i];
    let mut best_from = body.position;
    // A listener's fixes reach the attackers of its group (voice radio); a listener with
    // no attacker left attacks herself.
    if let Some((k, from)) = listener_fix(state, i, own, &ctx.hunting)
        && better(k, best)
    {
        best = Some(k);
        best_from = from;
    }
    if state.asw.rows[i].listener && listener_released(attackers_left(state, i, &ctx.hunting)) {
        state.asw.rows[i].listener = false;
    }
    if let Some(p) = state.asw.rows[i].partner {
        if escorts.get(p.index()).copied().unwrap_or(false) {
            if let Some(pb) = own[p.index()]
                && better(pb, best)
            {
                best = Some(pb);
                best_from = state.bodies[p.index()].position;
            }
        } else {
            state.asw.rows[i].partner = None;
        }
    }
    let attacks = Tick(u64::from(state.asw.rows[i].attacks));
    let rolls = (
        roll(state, attacks, id, 0xA1),
        roll(state, attacks, id, 0xA2),
        roll(state, attacks, id, 0xA3),
    );
    let leader_skill = state
        .convoy
        .convoy_of(id)
        .and_then(|c| state.convoy.leader(c))
        .and_then(|l| state.asw.rows.get(l.index()))
        .map_or(state.asw.rows[i].skill.0, |r| r.skill.0);
    let target = state.asw.rows[i].target;
    // An attacking row is not on patrol: `ctx.hunting` holds it.
    let leader = target
        .and_then(|_| {
            ctx.hunting.iter().copied().find(|&j| {
                let r = &state.asw.rows[j];
                j != i && r.lead && r.mode == EscortMode::Attack && r.target == target
            })
        })
        .map(|j| UnitId(j as u32));
    let other_lead = leader.is_some();
    let lead_keep_off = leader.map_or(0.0, |l| lead_keep_off(state, l, id));
    let live_boat = target.filter(|t| {
        state
            .units
            .get(t.index())
            .is_some_and(|u| u.alive && u.kind == UnitKind::Submarine)
    });
    let in_sight = live_boat.is_some_and(|t| state.sensors.holds(id, t));
    let boat_depth = live_boat.map(|t| state.bodies[t.index()].depth());
    let water = state.seabed.depth_at(body.position.x, body.position.z);
    let stars = star_stock(state, id).saturating_sub(state.asw.rows[i].stars_fired);
    let firm = target
        .or(best.map(|b| b.0))
        .is_some_and(|t| super::firm(state, id, t));
    let salvo_out = {
        let row = &state.asw.rows[i];
        let release = row
            .launchers
            .iter()
            .find(|l| l.kind == LauncherKind::Hedgehog)
            .map_or(0.0, |h| {
                hedgehog_release(h.ranges.last().copied().unwrap_or(0.0), h.spread)
            });
        row.salvo_at
            .is_some_and(|at| age(ctx.tick, at) <= release.max(DT))
    };
    let launchers = &state.asw.rows[i].launchers;
    let fall_speed = launchers
        .iter()
        .find(|l| matches!(l.kind, LauncherKind::Rack | LauncherKind::Thrower) && l.ammo > 0)
        .map(|l| l.charge.fall_speed);
    let racks = launchers
        .iter()
        .any(|l| l.kind == LauncherKind::Rack && l.ammo > 0);
    let beam = state.damage.hull(id).map_or(0.0, |h| h.beam);
    let throw_offset = (!racks)
        .then(|| {
            launchers
                .iter()
                .filter(|l| l.kind == LauncherKind::Thrower && l.ammo > 0)
                .map(|l| kgun_throw(l, 0.0, beam))
                .min_by(f64::total_cmp)
        })
        .flatten();
    let charges_out = state
        .asw
        .charges()
        .iter()
        .any(|c| c.escort == id && !c.contact);
    let sonar = state.sensors.acoustic.sonar_set(id).map(|s| {
        (
            s.min_range,
            s.max_range,
            s.elevations.1 - std::f64::consts::FRAC_PI_2,
            s.bearings.1,
        )
    });
    let centre = (state.asw.rows[i].mode == EscortMode::Sweep)
        .then(|| state.convoy.convoy_of(id))
        .flatten()
        .and_then(|c| group_centre(state, c));
    Situation {
        id,
        centre,
        body,
        max_speed,
        turn_radius,
        best,
        best_from,
        rolls,
        leader_skill,
        other_lead,
        lead_keep_off,
        in_sight,
        boat_depth,
        water,
        stars,
        firm,
        salvo_out,
        listen_speed,
        fall_speed,
        throw_offset,
        charges_out,
        sonar,
    }
}

/// The range at which the sonar holds the contact (`held`: the sonar's fix on the target),
/// and new knowledge from the best fix. Returns the quality of a fresh fix and the age of
/// the escort's fix (s).
pub(super) fn take_fix(
    row: &mut Escort,
    s: &Situation,
    held: Option<Fix>,
    (tick, tactics): (Tick, &Tactics),
) -> (Option<u8>, f64) {
    let body = s.body;
    let echo = held.filter(|f| age(tick, f.at) <= 2.0 * DT);
    match (echo, row.sonar_range) {
        (Some(f), _) => row.sonar_range = Some(horizontal_hypot(f.position - body.position)),
        (None, Some(_)) if held.is_none_or(|f| age(tick, f.at) > FRESH) => {
            row.sonar_range = None;
        }
        _ => {}
    }

    // New knowledge.
    let mut fresh_quality = None;
    if let Some((t, f, q)) = s.best {
        if row.fix_at.is_none_or(|at| f.at >= at) {
            // Hard escorts ([`Tactics::bearing_tracks`]): attacking a boat whose track she
            // has (a course and speed from an earlier sonar, eye or radar fix), a hydrophone
            // bearing keeps the track: the boat is put on the bearing at the range the track
            // reckons, her course and speed kept (*ours*: the spec takes the hydrophone's
            // rough range and a stop, 2.9 (A), which threw away the track a run in is aimed
            // by). Faithful: the rough range and no motion.
            let track = tactics.bearing_tracks
                && q == 0
                && row.mode == EscortMode::Attack
                && row.target == Some(t)
                && horizontal_hypot(row.velocity) > 1e-6;
            if track {
                // The bearing is the ship's that heard her (this one or her partner).
                let since = row.fix_at.map_or(0.0, |at| age(f.at, at));
                let (reckoned, _) =
                    reckon_track(row.datum, row.velocity, since, tactics.track_reckon);
                let from = s.best_from;
                let range = horizontal_hypot(reckoned - from);
                let dir = flat(f.position - from).normalize_or_zero();
                row.datum = flat(from) + dir * range;
                // The bearings correct the track: every [`TRACK_GAP`] the run between the
                // bearing-placed positions is blended half into her course and speed
                // (*ours*: a boat that turns or changes speed is followed).
                match row.track_from {
                    Some((at, p)) if age(f.at, at) >= TRACK_GAP => {
                        let seen = (row.datum - p) / age(f.at, at);
                        if horizontal_hypot(seen) <= TRACK_SPEED_MAX {
                            row.velocity = flat(0.5 * (row.velocity + seen));
                        }
                        row.track_from = Some((f.at, row.datum));
                    }
                    Some(_) => {}
                    None => row.track_from = Some((f.at, row.datum)),
                }
            } else {
                if row.target != Some(t) {
                    row.depth = None;
                }
                // Hard escorts: a first hydrophone bearing on a boat she was told of or held
                // before gives her course and speed from the run between the two points
                // (*ours*: the spec's stop, 2.9 (A), lost a boat running on from a datum).
                let gap = row.fix_at.map_or(0.0, |at| age(f.at, at));
                let earlier = tactics.bearing_tracks
                    && row.mode != EscortMode::Patrol
                    && row.target.is_none_or(|u| u == t)
                    && horizontal_hypot(row.velocity) <= 1e-6
                    && gap >= TRACK_GAP;
                let run = (flat(f.position) - row.datum) / gap.max(DT);
                row.velocity = if q > 0 {
                    f.velocity
                } else if earlier && horizontal_hypot(run) <= TRACK_SPEED_MAX {
                    run
                } else {
                    DVec3::ZERO
                };
                // A course from two rough hydrophone ranges steers the search only.
                row.track_firm = q > 0;
                if q > 0 {
                    row.firm_at = Some(f.at);
                    row.track_from = Some((f.at, row.datum));
                } else {
                    row.track_from = None;
                }
                row.datum = flat(f.position);
            }
            row.target = Some(t);
            row.fix_at = Some(f.at);
        }
        if age(tick, f.at) <= FRESH {
            fresh_quality = Some(q);
        }
    }
    let fix_age = row.fix_at.map_or(f64::INFINITY, |at| age(tick, at));
    (fresh_quality, fix_age)
}

/// The escort's mode changes on the fix (`fix`: fresh quality and age;
/// twoteam/ai_escorts_spec_two_team.md 3.3, 3.4, 3.5, 3.6, 3.8 (A)): an escort on patrol
/// that finds a boat has its group's leader plan ([`plan_attacks`]: an attack, or at night
/// the sweep), with or without charges left (no ammunition check, 3.3 (A)); one called to an
/// attack joins it; a remembered datum (an alarm) brings a search. A search ends at once on
/// a firm or heard contact and a sweep on a firm one, an attack being planned instead. The
/// hunt ends after an hour's attack, a 20-minute search, a sweep done or at daybreak, once
/// the contact goes the data's lost-contact time without a detection, or when the boat is
/// gone. Crew skill changes none of these (3.8 (A)).
pub(super) fn change_mode(
    row: &mut Escort,
    units: &[crate::state::UnitInfo],
    s: &Situation,
    ctx: &ThinkCtx,
    fix: (Option<u8>, f64),
    pending: &mut Pending,
    events: &mut Vec<SimEvent>,
) {
    let (tick, cfg) = (ctx.tick, &ctx.cfg);
    let id = s.id;
    let (fresh_quality, fix_age) = fix;
    // The contact is forgotten after the data's lost-contact time without a detection
    // (2.9, 3.8 (A)).
    let forgotten = fix_age > cfg.lost_contact_time;
    let mut give_up = false;
    match row.mode {
        EscortMode::Patrol => {
            if fresh_quality.is_some() {
                if row.partner.is_some() {
                    // Called to the attack: part of its caller's plan.
                    row.set_mode(EscortMode::Attack, tick);
                    row.plan_since = tick;
                } else {
                    pending.plans.push(id);
                }
            } else if let Some(a) = row.alarm.take() {
                row.datum = flat(a);
                row.velocity = DVec3::ZERO;
                row.fix_at = Some(tick);
                row.set_mode(EscortMode::Investigate, tick);
                row.plan_since = tick;
            }
        }
        EscortMode::Investigate | EscortMode::Search => {
            if fresh_quality.is_some() {
                // The search ends at once: the contact is firm or heard (3.5 (A)).
                start_attack(row, id, tick, pending);
            } else if row.mode == EscortMode::Investigate
                && horizontal_hypot(row.reckoned(tick, &ctx.tactics).0 - s.body.position)
                    <= SEARCH_START
            {
                row.set_mode(EscortMode::Search, tick);
            } else if age(tick, row.plan_since) > SEARCH_LIMIT || forgotten {
                give_up = true;
            }
        }
        EscortMode::Sweep => {
            if s.firm {
                // The sweep ends early on a firm contact (3.6 (A)).
                start_attack(row, id, tick, pending);
            } else if !ctx.night || age(tick, row.plan_since) > SEARCH_LIMIT {
                // Day breaks (3.6 (A)); a sweep that cannot finish (*ours*).
                give_up = true;
            } else if let Some(p) = &mut row.sweep {
                if !p.turned && horizontal_hypot(p.run - s.body.position) <= SWEEP_REACHED {
                    p.turned = true;
                    // The illumination round 1 km out from the group's centre through the
                    // escort (3.6 (A), round 9).
                    if s.stars > 0 {
                        let at = sweep_flare(s.body.position, s.centre, s.body.forward());
                        p.flare = at;
                        row.stars_fired += 1;
                        pending.flares.push((id, at));
                    }
                } else if p.turned && horizontal_hypot(p.out - s.body.position) <= SWEEP_REACHED {
                    // Out to its side: it rejoins (3.6 (A)).
                    give_up = true;
                }
            } else {
                give_up = true;
            }
        }
        EscortMode::Attack => {
            // At most an hour; sooner once the contact is forgotten (3.8 (A)). A contact
            // only remembered stays this attack's (its lead point dead-reckoned, 2.9 (A)).
            if age(tick, row.since) > ATTACK_LIMIT || forgotten {
                give_up = true;
            }
        }
    }
    // Satisfied: the hunted boat is gone (sunk). A convoy escort is not held to its
    // station while it hunts (the observer, 2026-12-13: "they would hunt until satisfied and
    // then return to the convoy").
    if row.mode != EscortMode::Patrol
        && row.run.is_none()
        && row
            .target
            .is_some_and(|t| !units.get(t.index()).is_some_and(|u| u.alive))
    {
        give_up = true;
    }
    if give_up {
        // A plan that ends while the boat is still remembered is followed by a new one
        // (3.8 (A), round 9); a forgotten or sunk boat ends the hunt.
        let sunk = row
            .target
            .is_some_and(|t| !units.get(t.index()).is_some_and(|u| u.alive));
        if !forgotten && !sunk {
            pending.replans.push(id);
        }
        row.set_mode(EscortMode::Patrol, tick);
        row.partner = None;
        pending.released.push(id);
        events.push(SimEvent {
            tick,
            kind: SimEventKind::EscortGaveUp { escort: id },
        });
    }
    row.alarm = None;
}

/// A damaged escort (8.2 (A), `DamageState::ship_damaged`) leaves her hunt cleanly and
/// starts none: a hunt she is on ends at once (her run, her partner and her helpers let go,
/// `EscortGaveUp`; no new plan follows), an alarm waiting for her is dropped, and back on
/// patrol her own route or station takes her helm again (`think_one`), so she never sits on
/// a hunt's path her machinery cannot follow. A contact she holds still reaches her group's
/// leader by the side's detections (`share::alarms`).
fn leave_hunt(
    row: &mut Escort,
    id: UnitId,
    tick: Tick,
    pending: &mut Pending,
    events: &mut Vec<SimEvent>,
) {
    row.alarm = None;
    row.queued_alarm = None;
    if row.mode == EscortMode::Patrol {
        return;
    }
    row.set_mode(EscortMode::Patrol, tick);
    row.partner = None;
    pending.released.push(id);
    events.push(SimEvent {
        tick,
        kind: SimEventKind::EscortGaveUp { escort: id },
    });
}

/// A search or sweep turns into an attack planned on the contact (3.5, 3.6 (A)): the escort
/// brings the nearest free escorts unless it was itself called.
fn start_attack(row: &mut Escort, id: UnitId, tick: Tick, pending: &mut Pending) {
    row.set_mode(EscortMode::Attack, tick);
    row.plan_since = tick;
    if row.partner.is_none() {
        pending.calls.push(id);
    }
}

/// How the escort's helm is ordered.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Helm {
    /// Steer a compass course (radians).
    Course(f64),
    /// Hold the rudder at this angle (radians, + starboard).
    Rudder(f64),
    /// Leave the rudder as it is: amidships on the course held (4.5 (A): while rolling).
    Hold,
}

/// Helm and speed of a hunting escort (not on patrol) by its mode.
pub(super) fn steer(
    row: &mut Escort,
    s: &Situation,
    ctx: &ThinkCtx,
    fix: (Option<u8>, f64),
) -> (Helm, f64) {
    let tick = ctx.tick;
    let body = s.body;
    let driven = ctx.tactics.pace == Pace::Driven;
    // Faithful: 15 kt (3.5 (A)); Hard: no faster than the sonar's listening speed.
    let search = if driven {
        SEARCH_SPEED.min(s.listen_speed).min(s.max_speed)
    } else {
        SEARCH_SPEED.min(s.max_speed)
    };
    match row.mode {
        EscortMode::Patrol => unreachable!("patrolling escorts are not steered here"),
        EscortMode::Investigate => {
            // Run to the datum (3.5 (A)) at 15 kt. Hard: at flank speed, slowing to the
            // sonar's listening speed (no faster than the spec's 15 kt) for the last
            // [`SEARCH_SLOW`] before the search (*ours*: the user's rule that destroyers are
            // aggressive; the listening speed because at 15 kt a weak early sonar loses most
            // of its range).
            let (at, _) = row.reckoned(tick, &ctx.tactics);
            let far = horizontal_hypot(at - body.position) > SEARCH_START + SEARCH_SLOW;
            let speed = if far && driven { s.max_speed } else { search };
            (Helm::Course(bearing_of(at - body.position)), speed)
        }
        EscortMode::Search => {
            // A slowly opening spiral: full rudder easing off evenly over
            // [`SPIRAL_EASE`], to the side drawn when the search began (3.5 (A)), at 15 kt
            // with no listening stops. Hard: at the sonar's listening speed, stopping to
            // listen for the first [`LISTEN_STOP`] of every [`LISTEN_CYCLE`] (*ours*: the
            // user's rule that a destroyer slows so that her hydrophone and sonar work).
            // A datum with a known course moves on along it (Hard: [`TRACK_RECKON`]): the
            // spiral follows it, the escort closing it again once it lies farther than twice
            // [`SEARCH_START`] (*ours*).
            let (at, _) = row.reckoned(tick, &ctx.tactics);
            if horizontal_hypot(row.velocity) > 1e-6
                && horizontal_hypot(at - body.position) > 2.0 * SEARCH_START
            {
                return (Helm::Course(bearing_of(at - body.position)), search);
            }
            let side = if s.rolls.2 < 0.5 { 1.0 } else { -1.0 };
            let since = age(tick, row.since);
            let ease = (1.0 - since / SPIRAL_EASE).max(0.0);
            let speed = if driven && since % LISTEN_CYCLE < LISTEN_STOP {
                0.0
            } else {
                search
            };
            (
                Helm::Rudder(side * crate::physics::model::MAX_RUDDER * ease),
                speed,
            )
        }
        EscortMode::Sweep => match row.sweep {
            // Ahead at up to 30 kt to the point abreast the contact, then out to its side at
            // 9 kt (3.6 (A)).
            Some(p) if !p.turned => (
                Helm::Course(bearing_of(p.run - body.position)),
                SWEEP_SPEED.min(s.max_speed),
            ),
            Some(p) => (
                Helm::Course(bearing_of(p.out - body.position)),
                SWEEP_OUT_SPEED.min(s.max_speed),
            ),
            None => (Helm::Hold, search),
        },
        EscortMode::Attack => attack_steer(row, s, ctx, fix),
    }
}

#[cfg(test)]
pub(super) mod tests;
