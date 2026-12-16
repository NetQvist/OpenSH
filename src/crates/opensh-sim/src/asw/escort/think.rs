//! The escorts' decisions per tick ([`think`]): each escort's situation, its fix, its mode
//! changes and its steering, then the calls, creeping attacks and star shells collected over
//! all escorts (part of [`super`]).

use super::*;
use crate::scratch::fill_live;

/// What every escort's decision this tick shares: the tick, the configuration and
/// doctrine, which units are escorts and each escort's own best fix, and the night.
pub(super) struct ThinkCtx {
    tick: Tick,
    cfg: crate::asw::AswConfig,
    doctrine: Doctrine,
    escorts: Vec<bool>,
    own: Vec<Option<(UnitId, Fix, u8)>>,
    night: bool,
    /// The listening speed from the data's sensor speed terms (m/s;
    /// [`crate::asw::listening_speed`]).
    listen: f64,
}

/// Decisions collected over all escorts and carried out after the loop.
#[derive(Default)]
pub(super) struct Pending {
    /// Escorts calling a partner to help.
    calls: Vec<UnitId>,
    /// Directors and the partner they direct in a creeping attack.
    creep: Vec<(UnitId, UnitId)>,
    /// Partners released when an escort gives up.
    released: Vec<UnitId>,
    /// Star shells to fire over a datum.
    flares: Vec<(UnitId, DVec3)>,
}

/// One escort's view of the hunt this tick, gathered before its row is changed.
pub(super) struct Situation {
    id: UnitId,
    body: crate::state::Body,
    keel: f64,
    max_speed: f64,
    /// The sprint to a datum: the ship's telegraph Ahead Full (m/s; *data*).
    run_speed: f64,
    /// The best fix known (its own or its partner's), and whether the partner's.
    best: Option<(UnitId, Fix, u8)>,
    relayed: bool,
    partner_creeping: bool,
    /// The sonar's lowest elevation (`AcousticSet::elevations`, the larger end), if it
    /// has one.
    sonar_low: Option<f64>,
    aim_roll: (f64, f64, f64),
    stars: u32,
}

/// Escorts decide and steer.
pub(crate) fn think(state: &mut SimState, orders: &mut Vec<Order>, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let cfg = state.asw.config;
    let doctrine = Doctrine::for_date(state.asw.date);
    crate::asw::radar::sweep(state);
    let n = state.units.len();
    let mut escorts = std::mem::take(&mut state.scratch.asw.escorts);
    // A removed unit (not alive) is no escort.
    fill_live(&mut escorts, n, false, state.live_ids(), |id| {
        is_escort(state, id.index())
    });
    let mut own = std::mem::take(&mut state.scratch.asw.own);
    fill_live(&mut own, n, None, state.live_ids(), |id| {
        if escorts[id.index()] && state.detail.full(id) {
            best_fix(state, id)
        } else {
            None
        }
    });
    let night = state.sensors.environment.daylight < NIGHT;
    let listen = crate::asw::listening_speed(&state.sensors.acoustic.config, cfg.listening_reach);
    let ctx = ThinkCtx {
        tick,
        cfg,
        doctrine,
        escorts,
        own,
        night,
        listen,
    };
    let mut pending = Pending::default();
    for i in state.live_ids().map(|id| id.index()) {
        // Out of play (`detail`) an escort keeps its route or station; an alarm brings
        // it into play at the next check.
        if !ctx.escorts[i] || !state.detail.full(UnitId(i as u32)) {
            continue;
        }
        think_one(state, i, &ctx, &mut pending, orders, events);
    }
    let Pending {
        calls,
        creep,
        released,
        flares,
    } = pending;
    for p in released {
        if let Some(r) = state.asw.rows.get_mut(p.index()) {
            r.partner = None;
            r.creeping = false;
        }
    }
    for caller in calls {
        call_help(state, caller, &ctx.doctrine, events);
    }
    for (director, p) in creep {
        if let Some(r) = state.asw.rows.get_mut(p.index())
            && r.ammo() > 0
        {
            r.partner = Some(director);
            r.creeping = true;
            if r.mode != EscortMode::Attack {
                r.set_mode(EscortMode::Attack, tick);
                r.creeping = true;
            }
        }
    }
    for (escort, position) in flares {
        crate::asw::fire_star_shell(state, escort, position, events);
    }
    state.scratch.asw.escorts = ctx.escorts;
    state.scratch.asw.own = ctx.own;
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
    // Depth from the range at which the sonar lost the contact under its beam.
    let held = state.asw.rows[i]
        .target
        .and_then(|t| state.sensors.acoustic.sonar_fix(id, t));
    let row = &mut state.asw.rows[i];
    let (fresh_quality, fix_age) = take_fix(row, &s, held, tick);

    // Mode changes.
    let was = row.mode;
    change_mode(
        row,
        &state.units,
        &s,
        ctx,
        (fresh_quality, fix_age),
        pending,
        events,
    );

    // Star shells over the datum at night, at most the guns' reach away (*data*:
    // `Sim.cfg [AI Cannons] Max fire range`, stock 6000 m, OAE 20 000 m, GWX 31 000 m).
    let star_range = state.guns.ai.cannons.max_fire_range;
    let row = &mut state.asw.rows[i];
    if ctx.night
        && row.mode != EscortMode::Patrol
        && s.stars > 0
        && tick >= row.next_star
        && horizontal_hypot(row.datum - body.position) <= star_range
    {
        row.stars_fired += 1;
        row.next_star = Tick(tick.0 + (STAR_INTERVAL / DT) as u64);
        pending.flares.push((id, row.datum));
    }

    // Steering.
    if row.mode == EscortMode::Patrol {
        row.last_course = None;
        row.last_speed = None;
        if was != EscortMode::Patrol {
            state.sensors.acoustic.set_sonar_active(id, false);
        }
        state.ai.resume(id);
        if state.ram.target(id).is_some() {
            state.ram.set(id, None, false);
        }
        return;
    }
    let (sonar_on, (mut course, mut speed)) = steer(row, &s, ctx, fix_age, events);
    // A surfaced boat in sight and close: ram it (`notes/manual/enemy-threats.md`).
    match ram_course(state, id, fix_age, s.max_speed) {
        Some((c, sp, target, opening)) => {
            (course, speed) = (c, sp);
            state.ram.set(id, Some(target), opening);
        }
        None => state.ram.set(id, None, false),
    }
    state.sensors.acoustic.set_sonar_active(id, sonar_on);
    let row = &mut state.asw.rows[i];
    let course = course.rem_euclid(std::f64::consts::TAU);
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
    if row.last_speed != Some(speed) {
        row.last_speed = Some(speed);
        orders.push(Order {
            unit: id,
            command: Command::Speed(speed),
        });
    }
}

/// Escort `i`'s situation: its body, keel and top speed, the best fix (its partner's
/// knowledge when better, by voice radio; a partner no longer an escort is dropped), its
/// sonar set, aim rolls for the next attack and star shells left.
pub(super) fn situation(state: &mut SimState, i: usize, ctx: &ThinkCtx) -> Situation {
    let (escorts, own) = (&ctx.escorts, &ctx.own);
    let id = UnitId(i as u32);
    let body = state.bodies[i];
    let keel = body.depth() + state.damage.hull(id).map_or(0.0, |h| h.draft);
    let (max_speed, run_speed) = match &state.class_of(id).params {
        crate::state::ClassParams::Ship(p) => (
            p.max_speed(),
            p.telegraph.fraction(crate::command::EngineOrder::Full) * p.max_speed(),
        ),
        _ => (0.0, 0.0),
    };
    // The partner's knowledge, when better (voice radio).
    let mut best = own[i];
    let mut relayed = false;
    let mut partner_creeping = false;
    if let Some(p) = state.asw.rows[i].partner {
        if escorts.get(p.index()).copied().unwrap_or(false) {
            if let Some(pb) = own[p.index()]
                && better(pb, best)
            {
                best = Some(pb);
                relayed = true;
            }
            let pr = &state.asw.rows[p.index()];
            partner_creeping = pr.creeping && pr.mode == EscortMode::Attack;
        } else {
            state.asw.rows[i].partner = None;
        }
    }
    let sonar_low = state
        .sensors
        .acoustic
        .sonar_set(id)
        .map(|set| set.elevations.1);
    let attacks = state.asw.rows[i].attacks;
    let aim_roll = (
        roll(state, Tick(u64::from(attacks)), id, 0xA1),
        roll(state, Tick(u64::from(attacks)), id, 0xA2),
        roll(state, Tick(u64::from(attacks)), id, 0xA3),
    );
    let stars = star_stock(state, id).saturating_sub(state.asw.rows[i].stars_fired);
    Situation {
        id,
        body,
        keel,
        max_speed,
        run_speed,
        best,
        relayed,
        partner_creeping,
        sonar_low,
        aim_roll,
        stars,
    }
}

/// The contact's depth from where the sonar lost it under the beam (`held`: the sonar's
/// fix on the target), and new knowledge from the best fix. Returns the quality of a fresh
/// fix and the age of the escort's fix (s).
pub(super) fn take_fix(
    row: &mut Escort,
    s: &Situation,
    held: Option<Fix>,
    tick: Tick,
) -> (Option<u8>, f64) {
    let body = s.body;
    let echo = held.filter(|f| age(tick, f.at) <= 2.0 * DT);
    match (echo, row.sonar_range) {
        (Some(f), _) => row.sonar_range = Some(horizontal_hypot(f.position - body.position)),
        (None, Some(r)) if held.is_none_or(|f| age(tick, f.at) > FRESH) => {
            if row.mode == EscortMode::Attack
                && r < LOST_UNDER_BEAM
                && let Some(low) = s.sonar_low
            {
                let down = (low - std::f64::consts::FRAC_PI_2).max(0.01);
                row.depth = Some(r * down.tan() + s.keel);
            }
            row.sonar_range = None;
        }
        _ => {}
    }

    // New knowledge.
    let mut fresh_quality = None;
    if let Some((t, f, q)) = s.best {
        if row.fix_at.is_none_or(|at| f.at >= at) {
            if row.target != Some(t) {
                row.depth = None;
            }
            row.target = Some(t);
            row.datum = flat(f.position);
            row.velocity = if q > 0 { f.velocity } else { DVec3::ZERO };
            row.fix_at = Some(f.at);
        }
        if age(tick, f.at) <= FRESH {
            fresh_quality = Some(q);
        }
    }
    let fix_age = row.fix_at.map_or(f64::INFINITY, |at| age(tick, at));
    (fresh_quality, fix_age)
}

/// The escort's mode changes (patrol, investigate, search, attack, direct) on the fix
/// (`fix`: fresh quality and age); gives up a hunt that has gone cold or whose boat is
/// gone.
pub(super) fn change_mode(
    row: &mut Escort,
    units: &[crate::state::UnitInfo],
    s: &Situation,
    ctx: &ThinkCtx,
    fix: (Option<u8>, f64),
    pending: &mut Pending,
    events: &mut Vec<SimEvent>,
) {
    let (tick, cfg, doctrine) = (ctx.tick, &ctx.cfg, &ctx.doctrine);
    let id = s.id;
    let (fresh_quality, fix_age) = fix;
    let armed = row.ammo() > 0;
    let search_time = cfg.lost_contact_time * doctrine.persistence * row.skill.persistence();
    let mut give_up = false;
    match row.mode {
        EscortMode::Patrol => on_patrol(row, units, s, ctx, fix, armed, pending),
        EscortMode::Investigate | EscortMode::Search => {
            give_up = hunting(row, s, ctx, fix, (armed, search_time), pending);
        }
        EscortMode::Attack => {
            if !armed && row.run.is_none() {
                row.set_mode(EscortMode::Search, tick);
            } else if doctrine.creeping
                && !row.creeping
                && row.run.is_none()
                && fresh_quality == Some(2)
                && !s.relayed
                && let Some(p) = row.partner
            {
                row.set_mode(EscortMode::Direct, tick);
                pending.creep.push((id, p));
            }
        }
        EscortMode::Direct => {
            if fix_age > cfg.attack_fix_age || row.partner.is_none() {
                row.set_mode(EscortMode::Search, tick);
            } else if !s.partner_creeping && age(tick, row.since) > 60.0 {
                // The partner is done (or never came): attack again ourselves.
                row.set_mode(EscortMode::Attack, tick);
            }
        }
    }
    // Satisfied: the hunted boat is gone (sunk). A convoy escort is not held to its
    // station while it hunts (the observer, 2026-12-13: "they would hunt until satisfied and
    // then return to the convoy"); it gives up only on the lost-contact time above or on a
    // kill, then the convoy brings it back.
    if row.mode != EscortMode::Patrol
        && row.run.is_none()
        && row
            .target
            .is_some_and(|t| !units.get(t.index()).is_some_and(|u| u.alive))
    {
        give_up = true;
    }
    if give_up {
        row.set_mode(EscortMode::Patrol, tick);
        row.creeping = false;
        if let Some(p) = row.partner.take() {
            pending.released.push(p);
        }
        events.push(SimEvent {
            tick,
            kind: SimEventKind::EscortGaveUp { escort: id },
        });
    }
    row.alarm = None;
}

/// [`change_mode`] on patrol: a contact once reported is acted on after the reaction
/// delay (attack or investigate), an alarm sends the escort to investigate.
fn on_patrol(
    row: &mut Escort,
    units: &[crate::state::UnitInfo],
    s: &Situation,
    ctx: &ThinkCtx,
    (fresh_quality, fix_age): (Option<u8>, f64),
    armed: bool,
    pending: &mut Pending,
) {
    let (tick, cfg, doctrine) = (ctx.tick, &ctx.cfg, &ctx.doctrine);
    let id = s.id;
    // A contact once reported is acted on after the reaction delay, on its
    // last fix: a brief one (a boat heard for a few seconds as she passes)
    // used to be forgotten the moment it faded and was never investigated.
    if let Some(q) = fresh_quality {
        let n = row.noticed.get_or_insert((tick, q));
        n.1 = n.1.max(q);
    }
    if row
        .target
        .is_none_or(|t| !units.get(t.index()).is_some_and(|u| u.alive))
    {
        row.noticed = None;
    }
    if let Some((since, q)) = row.noticed {
        if age(tick, since) >= row.skill.reaction() {
            row.noticed = None;
            let mode = if q >= 1 && armed && fix_age <= cfg.attack_fix_age {
                EscortMode::Attack
            } else {
                EscortMode::Investigate
            };
            row.set_mode(mode, tick);
            if doctrine.coordinated && row.partner.is_none() {
                pending.calls.push(id);
            }
        }
    } else if let Some(a) = row.alarm.take() {
        row.noticed = None;
        row.datum = flat(a);
        row.velocity = DVec3::ZERO;
        row.fix_at = Some(tick);
        row.set_mode(EscortMode::Investigate, tick);
    } else {
        row.noticed = None;
    }
}

/// [`change_mode`] investigating or searching: attack on a good fresh fix, search at the
/// datum, investigate again on a faint one; true when hunted out (`search_time` past both
/// the fix and the search).
fn hunting(
    row: &mut Escort,
    s: &Situation,
    ctx: &ThinkCtx,
    (fresh_quality, fix_age): (Option<u8>, f64),
    (armed, search_time): (bool, f64),
    pending: &mut Pending,
) -> bool {
    let (tick, cfg, doctrine) = (ctx.tick, &ctx.cfg, &ctx.doctrine);
    let (id, body) = (s.id, s.body);
    if fresh_quality.is_some_and(|q| q >= 1) && armed {
        row.set_mode(EscortMode::Attack, tick);
        if doctrine.coordinated && row.partner.is_none() {
            pending.calls.push(id);
        }
    } else if row.mode == EscortMode::Investigate
        && horizontal_hypot(row.datum - body.position) <= cfg.datum_radius
    {
        row.set_mode(EscortMode::Search, tick);
    } else if row.mode == EscortMode::Search && fresh_quality == Some(0) {
        row.set_mode(EscortMode::Investigate, tick);
    } else if fix_age > search_time
        && (row.mode == EscortMode::Search && age(tick, row.since) > search_time
            || age(tick, row.since) > INVESTIGATE_LIMIT + search_time)
    {
        // Hunted out: the clock runs from the start of the search at the datum.
        // An escort still on its way to a datum keeps going (it used to give up on
        // the way, a green crew after 4.5 minutes), unless it cannot get there.
        return true;
    }
    false
}

/// Course and speed of a hunting escort (not on patrol) by its mode, and whether its sonar
/// pings (not while creeping).
pub(super) fn steer(
    row: &mut Escort,
    s: &Situation,
    ctx: &ThinkCtx,
    fix_age: f64,
    events: &mut Vec<SimEvent>,
) -> (bool, (f64, f64)) {
    let (tick, cfg) = (ctx.tick, &ctx.cfg);
    let (id, body, max_speed) = (s.id, s.body, s.max_speed);
    let listen = ctx.listen.min(max_speed);
    // Far from the datum the escort sprints; near it, it slows to listen or to attack.
    let far = horizontal_hypot(row.datum - body.position) > cfg.run_distance;
    let run = s.run_speed.max(listen);
    let mut sonar_on = true;
    let steering = match row.mode {
        EscortMode::Patrol => unreachable!("patrolling escorts are not steered here"),
        EscortMode::Investigate => {
            let to = row.datum - body.position;
            if far {
                // A fresh run to a distant datum: hold off and sweep again when there.
                row.dwell_since = None;
                (bearing_of(to), run)
            } else if horizontal_hypot(to) > cfg.standoff && row.dwell_since.is_none() {
                (bearing_of(to), listen)
            } else {
                // Hold off bow on and sweep before closing (the sonar needs time on
                // a target outside its blind cone).
                let since = *row.dwell_since.get_or_insert(tick);
                if age(tick, since) < DWELL {
                    standoff(row, &body, listen)
                } else {
                    (bearing_of(to), listen)
                }
            }
        }
        EscortMode::Search => {
            let radius = cfg.search_radius + cfg.search_growth * age(tick, row.since);
            let point = |leg: u32| {
                if let Some(p) = row.partner {
                    // A box round the datum, the partner on the opposite corner.
                    let start = if p.0 < id.0 { 2 } else { 0 };
                    let a = (45.0 + 90.0 * f64::from(leg + start)).to_radians();
                    row.datum + heading_vector(a) * radius * std::f64::consts::SQRT_2
                } else {
                    // A star: legs through the datum to a growing circle, 135° apart.
                    let a = (f64::from(leg) * 135.0).to_radians();
                    row.datum + heading_vector(a) * radius
                }
            };
            if horizontal_hypot(point(row.leg) - body.position) < cfg.datum_radius {
                row.leg += 1;
            }
            (bearing_of(point(row.leg) - body.position), listen)
        }
        EscortMode::Direct => standoff(row, &body, listen),
        EscortMode::Attack => {
            let speed = if row.creeping {
                sonar_on = false;
                cfg.creep_speed.min(max_speed)
            } else if far && row.run.is_none() && row.phase == Phase::Approach {
                run
            } else {
                cfg.attack_speed.min(0.8 * max_speed).max(1.0)
            };
            match row.phase {
                Phase::Opening(aim, distance) => {
                    if row.run.is_none() && horizontal_hypot(aim - body.position) >= distance {
                        if fix_age <= cfg.attack_fix_age {
                            row.phase = Phase::Approach;
                            row.approach_since = tick;
                        } else {
                            row.datum = flat(row.datum + row.velocity * fix_age);
                            row.set_mode(EscortMode::Search, tick);
                        }
                    }
                    (row.last_course.unwrap_or(body.heading), speed)
                }
                Phase::Approach => {
                    let hedgehog = row
                        .hedgehog()
                        .filter(|_| {
                            !row.creeping
                                && tick >= row.hedgehog_ready
                                && fix_age <= HEDGEHOG_FIX_AGE
                                && (row.sonar_range.is_some() || age(tick, row.since) < 1.0)
                        })
                        .cloned();
                    if let Some(h) = hedgehog {
                        hedgehog_approach(row, &body, &h, fix_age, s.aim_roll, speed, tick)
                    } else if row.charges() == 0 {
                        // Only the hedgehog left and reloading: stand off.
                        standoff(row, &body, listen)
                    } else {
                        let approach = Approach {
                            body: &body,
                            cfg,
                            doctrine: &ctx.doctrine,
                            fix_age,
                            aim_roll: s.aim_roll,
                            speed,
                            tick,
                            id,
                        };
                        charge_approach(row, &approach, events)
                    }
                }
            }
        }
    };
    (sonar_on, steering)
}
