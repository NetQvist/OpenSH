//! The attack run (part of [`super`]), as the
//! doctrine's table says ([`Tactics`]), and the listener's hold ([`listener_order`]). There
//! is no ramming run (`documentation/simulation/escorts/hunt-and-plans.md`): over a boat in sight
//! near the surface the escort keeps steering through the lead point at full speed and drops
//! nothing.
//!
//! Faithful ([`Lead::Skill`], [`Pace::Measured`]): the aim is the remembered contact led by
//! the crew's skill ([`skill_lead`]), re-aimed every tick; the speeds are
//! [`measured_speed`]'s; a waiting escort stops outside the leader's pattern
//! ([`lead_keep_off`]); charges fall on any remembered aim.
//!
//! Hard escorts (*ours*, the user's rules that destroyers are deadly to a boat that only runs
//! ahead, run in at flank speed and reacquire a contact lost after a run): the run in goes at
//! flank speed and is aimed where the boat will be when the charges reach her depth, by the
//! track taken before the run ([`lead_point`]); after the run she listens and pings at her
//! sonar's listening speed until she holds the boat again ([`work_band`]).
//!
//! Under both: a ship with throwers and no racks passes her aim abeam at a throw (she never
//! throws under her own keel); an aim inside her turning circle is come round to at the
//! slower speed and a passed point is opened out from, so no run circles the boat; while
//! another leads, an escort keeps outside the leader's pattern ([`lead_keep_off`], *ours*).

use super::*;

/// The lead point of a Hard escort's attack ([`Lead::Intercept`], *ours*, in place of the
/// depth × skill × speed ÷ 3, [`skill_lead`]): where the contact's track
/// ([`Escort::reckoned_after`]) puts the boat
/// when charges dropped on arrival reach her remembered depth: the run's time from `from`
/// at `speed` plus the charges' sink time (depth ÷ their `fall_speed`, *data*), found by a
/// few rounds of fixed-point iteration. Returns the point and the contact's speed (m/s).
pub(super) fn lead_point(
    row: &Escort,
    tick: Tick,
    from: DVec3,
    speed: f64,
    fall_speed: Option<f64>,
    tactics: &Tactics,
) -> (DVec3, f64) {
    let depth = row.depth.unwrap_or(0.0).max(0.0);
    let sink = fall_speed.filter(|f| *f > 0.0).map_or(0.0, |f| depth / f);
    let (mut at, boat_speed) = row.reckoned_after(tick, sink, tactics);
    if boat_speed > 1e-6 && speed > boat_speed {
        for _ in 0..6 {
            let run = horizontal_hypot(at - from) / speed;
            at = row.reckoned_after(tick, run + sink, tactics).0;
        }
    }
    (at, boat_speed)
}

/// Helm and speed of an attacking escort (`documentation/simulation/escorts/attack-and-charges.md`;
/// with the departures of this module). The plan's listener holds near the contact instead
/// ([`listener_order`]). Faithful: she steers for [`skill_lead`]'s aim at [`measured_speed`],
/// stopping while another holds the lead. Hard: with a held contact (any fresh fix) she runs in at
/// flank speed (her data top speed) and stays committed to the run, deaf or not, until she has
/// passed the aim; without one and not committed she comes towards the reckoned boat at her sonar's
/// listening speed to regain her (full speed while the point lies beyond [`FULL_SPEED_BEYOND`]).
/// She steers for the lead point, on an offset while 500 m to 3 km off when the leader's skill
/// gives one, or on the tangent that brings it abeam at her throw ([`Situation::throw_offset`]);
/// the first escort to have the point [`LEAD_AHEAD`] ahead within [`LEAD_RANGE`] takes the
/// lead; over the boat ([`OVER_BOX`]) the run starts ([`run_patterns`] rolls the charges)
/// and the helm is held inside [`HOLD_INSIDE`]; a passed point is opened out from before the
/// next run, at flank speed while her own charges sink, then at the slower speed (*ours*).
/// Fires the hedgehog in its window.
pub(super) fn attack_steer(
    row: &mut Escort,
    s: &Situation,
    ctx: &ThinkCtx,
    (fresh_quality, fix_age): (Option<u8>, f64),
) -> (Helm, f64) {
    let tick = ctx.tick;
    let cfg = &ctx.cfg;
    let tactics = &ctx.tactics;
    let measured = tactics.pace == Pace::Measured;
    let body = s.body;
    let flank = s.max_speed.max(LISTEN_MIN.min(s.max_speed));
    let listen = s.listen_speed.clamp(1.0, s.max_speed.max(1.0));
    let (contact, boat_speed) = row.reckoned(tick, tactics);
    let to_contact = horizontal_hypot(contact - body.position);
    let seen = fresh_quality == Some(1);
    // Faithful full speed: her own eyes or radar hold the boat now, whatever her best fix
    // (a sonar fix ranks above them).
    let eyes_or_radar = seen
        || s.in_sight
        || row
            .target
            .is_some_and(|t| row.radar_tracks.iter().any(|k| k.target == t && k.held));
    // The slower speed: faithful, the contact's speed + 5 kt (at least 12 kt); Hard, the
    // sonar's listening speed.
    let close = if measured {
        measured_speed(flank, boat_speed, 0.0, false, false)
    } else {
        listen
    };
    if row.listener {
        let approach = if measured {
            measured_speed(flank, boat_speed, to_contact, eyes_or_radar, false)
        } else if to_contact > FULL_SPEED_BEYOND {
            flank
        } else {
            listen
        };
        row.run = None;
        row.lead = false;
        row.committed = false;
        row.phase = Phase::Approach;
        row.approach_since = tick;
        let to = flat(contact - body.position);
        // Never inside another's pattern ([`lead_keep_off`]).
        let standoff = if s.other_lead {
            ctx.listener_standoff.max(s.lead_keep_off)
        } else {
            ctx.listener_standoff
        };
        return listener_order(to.length(), bearing_of(to), approach, standoff);
    }
    let aim = match tactics.lead {
        Lead::Skill => skill_lead(
            contact,
            row.velocity,
            boat_speed,
            row.depth.unwrap_or(0.0),
            row.skill.0,
        ),
        Lead::Intercept => lead_point(row, tick, body.position, flank, s.fall_speed, tactics).0,
    };
    if let Phase::Opening(from, distance) = row.phase {
        if horizontal_hypot(from - body.position) >= distance {
            row.phase = Phase::Approach;
            row.approach_since = tick;
        } else {
            // Straight on, clear of her own charges at flank speed, then slowing.
            let speed = if s.charges_out { flank } else { close };
            return (Helm::Course(bearing_of(body.position - from)), speed);
        }
    }
    // Never inside another's pattern (*ours*, both doctrines, the rule that the AI never hurts
    // its own side): while another escort leads, one within her keep-off of the aim
    // ([`lead_keep_off`]) turns away from it at the slower speed and runs no pattern, so a
    // waiting escort stops (faithful) or works the band (Hard) only outside it.
    if !row.lead && s.other_lead && horizontal_hypot(aim - body.position) < s.lead_keep_off {
        row.run = None;
        return (Helm::Course(bearing_of(flat(body.position - aim))), close);
    }
    // A run is committed on a fix that gives the boat's range (sonar, eyes or radar), or a
    // hydrophone bearing on a track one gave no longer than [`FIRM_TRACK_AGE`] ago
    // ([`take_fix`], `track_firm`, `firm_at`); else on the hydrophone she closes at flank on
    // the intercept until her sonar can reach the boat, then slows for it.
    let firm_track = row.track_firm
        && horizontal_hypot(row.velocity) > 1e-6
        && row
            .firm_at
            .is_some_and(|at| age(tick, at) <= FIRM_TRACK_AGE);
    if !measured && fresh_quality.is_some_and(|q| q > 0 || firm_track) {
        row.committed = true;
    }
    let drawn_side = if s.rolls.2 < 0.5 { 1.0 } else { -1.0 };
    // Reacquiring (Hard, *ours*): no fresh fix and no run committed, she works the band round
    // the boat's reckoned position ([`work_band`]).
    if !measured
        && !row.committed
        && fresh_quality.is_none()
        && let Some(steer) = work_band(row, s, (tick, tactics), fix_age, (flank, listen))
    {
        return steer;
    }
    let fwd = body.forward();
    let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
    let to = flat(aim - body.position);
    let d = to.length();
    let (ahead, side) = (to.dot(fwd), to.dot(right));

    // One escort runs in, the others wait.
    let window = d <= LEAD_RANGE && (LEAD_AHEAD.0..=LEAD_AHEAD.1).contains(&ahead);
    if row.lead && (ahead <= -LEAD_PASSED || d > LEAD_RANGE) {
        row.lead = false;
    } else if !row.lead && window && !s.other_lead {
        row.lead = true;
    }
    let wait = window && !row.lead && s.other_lead;
    // Waiting while another runs in: faithful, she stops (below); Hard (*ours*, in place of
    // the stop), she circles the boat in the band, her sonar on her, ready to run in
    // next.
    if wait
        && !measured
        && let Some(steer) = work_band(row, s, (tick, tactics), fix_age, (flank, listen))
    {
        return steer;
    }

    // Over the boat.
    let over = ahead.abs() <= OVER_BOX && side.abs() <= OVER_BOX && !wait;
    // A boat in sight near the surface is not depth-charged: the escort comes on at full
    // speed through the lead point (no ramming run, no stop).
    let spare = s.in_sight && s.boat_depth.is_some_and(|d| d < NO_CHARGE_DEPTH);
    let deep_water = s.water.is_none_or(|w| w > SHALLOW_WATER);
    // Faithful: charges fall on any remembered aim. Hard: no charges on a stale or rough
    // point (*ours*): the run needs a committed track; a ship without a sonar may still drop
    // on a fix no older than [`RACK_FRESH`] (the hydrophone's rough range is all she has).
    let aimed = measured || row.committed || (s.sonar.is_none() && fix_age <= RACK_FRESH);
    if over && !spare && deep_water && aimed {
        if row.run.is_none() {
            row.attacks += 1;
            row.run = Some(Run {
                aim,
                ..Run::default()
            });
        }
    } else if row.run.is_some() {
        row.run = None;
    }
    if let Some(run) = &mut row.run {
        run.aim = aim;
    }

    // The hedgehog (`documentation/simulation/escorts/attack-and-charges.md`): the point within its
    // window ahead. While its salvo leaves the launcher, and only inside the shot's window, the
    // escort holds its course and brakes ([`hedgehog_brake`]).
    let slowed = s.salvo_out && !spare && side.abs() <= HEDGEHOG_WINDOW;
    if let Some(h) = row.hedgehog().cloned() {
        let throw = h.throw_range();
        let fired = row.run.is_some_and(|r| r.hedgehog);
        if tick >= row.hedgehog_ready
            && !fired
            && !spare
            && side.abs() <= HEDGEHOG_WINDOW
            && (ahead - throw).abs() <= HEDGEHOG_WINDOW
        {
            if let Some(l) = row
                .launchers
                .iter_mut()
                .find(|l| l.kind == LauncherKind::Hedgehog && l.ammo > 0)
            {
                l.ammo -= 1;
            }
            row.hedgehog_ready = Tick(tick.0 + (h.reload / DT) as u64);
            row.hedgehog_salvos += 1;
            row.pending_salvo = Some((aim, h));
            row.salvo_at = Some(tick);
            if let Some(r) = &mut row.run {
                r.hedgehog = true;
            }
        }
    }

    // Speed (Hard, *ours*: flank on a held or committed run, else listening; under
    // both an aim inside her turning circle at flank speed is come round to at the slower
    // speed, where she turns tighter, so a run does not circle the boat).
    let rel = angle_diff(bearing_of(to), body.heading);
    let inside_turn = !over && d < 2.0 * s.turn_radius.0 * rel.sin().abs() && rel.abs() > 0.0;
    // On a hydrophone bearing alone (no run committed) she runs in at flank on the
    // intercept (the lead point on the boat's reckoned track) until the point lies inside
    // the band where her sonar's beam reaches the boat ([`regain_band`]), and only then slows
    // to let the sonar find her; a ship without a sonar runs in at flank throughout (*ours*:
    // the user's rule that destroyers are aggressive; the observer, 2026-12-19, destroyers
    // creeping at listening speed on a boat they heard).
    let intercept = fresh_quality.is_some()
        && regain_band(s, row.depth.unwrap_or(0.0)).is_none_or(|(_, outer)| d > outer);
    let speed = if wait {
        0.0
    } else if slowed {
        // Asked 0.5 m/s less the present speed, as a telegraph setting: full astern from any
        // fair speed.
        hedgehog_brake(body.speed, s.max_speed) * s.max_speed
    } else if measured {
        if inside_turn {
            close
        } else {
            measured_speed(flank, boat_speed, to_contact, eyes_or_radar, over)
        }
    } else if (row.committed || over || seen || intercept || d > FULL_SPEED_BEYOND) && !inside_turn
    {
        flank
    } else if fresh_quality.is_none() && fix_age % LISTEN_CYCLE >= LISTEN_CYCLE - LISTEN_STOP {
        // Without sonar ([`regain_band`]): she stops to listen for the last
        // [`LISTEN_STOP`] of every [`LISTEN_CYCLE`] since her last fix (*ours*).
        0.0
    } else {
        listen
    };

    // The point passed: open out before the next run (*ours*).
    if ahead <= -LEAD_PASSED && d <= LEAD_RANGE && !over {
        row.phase = Phase::Opening(aim, cfg.open_distance);
        row.run = None;
        row.committed = false;
        let speed = if s.charges_out { flank } else { close };
        return (Helm::Course(body.heading), speed);
    }
    if row.run.is_none() && age(tick, row.approach_since) > APPROACH_LIMIT && d > OVER_BOX {
        // Could not get there: run out and come in again, the lead given up so no other
        // escort waits on her.
        row.phase = Phase::Opening(flat(body.position), cfg.open_distance);
        row.approach_since = tick;
        row.committed = false;
        row.lead = false;
    }

    // Helm: held amidships close over the boat, on the throw's tangent, an offset
    // approach, or straight at the point.
    if (over && ahead.abs() <= HOLD_INSIDE) || slowed {
        return (Helm::Hold, speed);
    }
    let bearing = bearing_of(to);
    // The aim stays on the side it is on; the drawn side while it is dead ahead.
    let aim_side = if rel.abs() < 1e-3 {
        drawn_side
    } else {
        rel.signum()
    };
    if let Some(r) = s.throw_offset.filter(|r| *r > 0.0) {
        // Pass the aim abeam at the throw: the tangent of the circle of that radius.
        let a = (r / d.max(1e-6)).min(1.0).asin();
        return (Helm::Course(bearing - aim_side * a), speed);
    }
    let offset = s.rolls.0 < s.leader_skill - OFFSET_CHANCE_LESS;
    if offset && (OFFSET_BAND.0..=OFFSET_BAND.1).contains(&d) {
        let a = (OFFSET_DEG.0 + (OFFSET_DEG.1 - OFFSET_DEG.0) * s.rolls.1).to_radians();
        return (Helm::Course(bearing - aim_side * a), speed);
    }
    (Helm::Course(bearing), speed)
}

/// Helm and speed of the plan's listener ([`LISTENER_CHANCE`]) at distance `d` (m) from the
/// remembered contact on bearing `bearing`: beyond [`LISTENER_HOLD`] she closes it at
/// `approach`; inside `standoff` ([`LISTENER_STANDOFF`]) she draws off from it, at no more
/// than [`LISTEN_MIN`]; between them she stops, helm held, and listens. She never runs
/// over the boat or drops.
pub(super) fn listener_order(d: f64, bearing: f64, approach: f64, standoff: f64) -> (Helm, f64) {
    if d > LISTENER_HOLD {
        (Helm::Course(bearing), approach.max(0.0))
    } else if d < standoff.min(LISTENER_HOLD) {
        (
            Helm::Course(bearing + std::f64::consts::PI),
            approach.clamp(0.0, LISTEN_MIN),
        )
    } else {
        (Helm::Hold, 0.0)
    }
}

/// Helm and speed of an escort working the band ([`regain_band`]) round the boat's reckoned
/// position at the sonar's listening speed, flank while more than [`BAND_SLOW`] outside it
/// (*ours*): straight in from outside it, closing on a spiral with the boat inside her
/// sonar's arc ([`REGAIN_ANGLES`]), drawing off once at its inner edge until past the outer,
/// and stopping to listen with the boat inside the arc ([`LISTEN_CYCLE`]). `None` without a
/// sonar. No run, and no lead, while she works it.
fn work_band(
    row: &mut Escort,
    s: &Situation,
    (tick, tactics): (Tick, &Tactics),
    fix_age: f64,
    (flank, listen): (f64, f64),
) -> Option<(Helm, f64)> {
    let (inner, outer) = regain_band(s, row.depth.unwrap_or(0.0))?;
    let body = s.body;
    row.run = None;
    row.lead = false;
    row.approach_since = tick;
    let to = flat(row.reckoned(tick, tactics).0 - body.position);
    let d = to.length();
    if d <= inner {
        row.regain_out = true;
    } else if d >= outer {
        row.regain_out = false;
    }
    let bearing = bearing_of(to);
    let rel = angle_diff(bearing, body.heading);
    let side = if rel.abs() < 1e-3 {
        if s.rolls.2 < 0.5 { 1.0 } else { -1.0 }
    } else {
        rel.signum()
    };
    let off = if row.regain_out {
        REGAIN_ANGLES.1
    } else if d > outer {
        0.0
    } else {
        REGAIN_ANGLES.0
    };
    let in_arc = s.sonar.is_some_and(|o| rel.abs() <= o.3);
    let speed = if d > outer + BAND_SLOW {
        flank
    } else if d <= outer && in_arc && fix_age % LISTEN_CYCLE >= LISTEN_CYCLE - LISTEN_STOP {
        0.0
    } else {
        listen
    };
    Some((Helm::Course(bearing - side * off), speed))
}

/// The band (inner, outer radius, m) a reacquiring escort works in round the boat's
/// reckoned position (*ours*): [`REGAIN_BAND`] × the range at which her sonar's beam
/// reaches the remembered `depth` (its look-down, *data*), the inner edge no closer than
/// [`OVER_BOX`] or 1.5 × the sonar's closest range, the outer at least 300 m beyond it and
/// no farther than 0.8 × its range. `None` without a sonar.
pub(super) fn regain_band(s: &Situation, depth: f64) -> Option<(f64, f64)> {
    let (min, max, down, _) = s.sonar.filter(|o| o.1 > 0.0)?;
    let under = if down > 1e-3 && down < std::f64::consts::FRAC_PI_2 - 1e-3 {
        depth.max(0.0) / down.tan()
    } else {
        0.0
    };
    let far = 0.8 * max;
    let inner = (REGAIN_BAND.0 * under)
        .max(1.5 * min)
        .max(OVER_BOX)
        .min(far);
    let outer = (REGAIN_BAND.1 * under)
        .max(inner + 300.0)
        .min(far.max(inner));
    Some((inner, outer))
}
