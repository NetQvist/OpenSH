//! The enemy pings the player's boat hears ([`ping_sounds`]): tied to the enemy sonar's own
//! result, not to the ship's hunt (twoteam/ai_escorts_spec_two_team.md 2.2, "The ping the
//! player hears" (A); part of [`super`]).

use super::*;

/// One ship that may ping a player boat this tick.
#[derive(Debug, Clone, Copy)]
struct Candidate {
    ship: UnitId,
    boat: UnitId,
    /// The sonar has her: caught her in its last round, or within the 3 s grace of 2.8
    /// while no other sensor of the ship has her.
    caught: bool,
    strength: f64,
    range: f64,
    max_range: f64,
}

/// The pings the player boats hear this tick, after every sensor has looked
/// (twoteam/ai_escorts_spec_two_team.md 2.2, "The ping the player hears" (A)):
/// - a ship's ping is heard only while its chosen target is the boat (a ship hunting no
///   boat counts as choosing her, *our reading*), she lies within its sonar's maximum range,
///   and its sonar either has her or gave her a strength above S in its last round;
/// - the sonar has her while its contact is held: in its last round, or in the 3 s grace
///   after it (2.8) while no other sensor of the ship (eyes, radar, hydrophone, the boat's
///   radar heard) has her; so a boat that rises out of the set's height band stops the
///   pinging at once when the ship sees her, else after the grace at most, and it stays
///   stopped while the ship keeps her by eye or radar;
/// - at most [`PINGING_SHIPS`] ships ping a boat: those whose sonar has her first, then
///   the higher strength, then the nearer;
/// - a ship starting to ping is heard one [`ping_interval`] later, then every interval;
///   each ping heard is a `PingHeard` with its loudness ([`ping_loudness`]), and "Enemy is
///   pinging us" (`Pinged`) comes with a heard ping at most every [`PING_REPORT_INTERVAL`]
///   (when the report is given is not settled by the specification; ours).
pub fn ping_sounds(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let players: Vec<UnitId> = state.players().collect();
    let mut candidates: Vec<Candidate> = Vec::new();
    if !players.is_empty() {
        let a = &state.sensors.acoustic;
        for look in &a.sonar_looks {
            if let Some(c) = candidate(state, look) {
                candidates.push(c);
            }
        }
    }
    // The ships heard: per boat the best two, each ship once.
    candidates.sort_by(|x, y| {
        y.caught
            .cmp(&x.caught)
            .then(y.strength.total_cmp(&x.strength))
            .then(x.range.total_cmp(&y.range))
    });
    let mut heard: Vec<Candidate> = Vec::new();
    for c in candidates {
        let per_boat = heard.iter().filter(|h| h.boat == c.boat).count();
        if per_boat < PINGING_SHIPS && !heard.iter().any(|h| h.ship == c.ship) {
            heard.push(c);
        }
    }
    let acoustic = &mut state.sensors.acoustic;
    for (o, last) in acoustic.last_ping.iter_mut().enumerate() {
        if last.is_some() && !heard.iter().any(|c| c.ship.index() == o) {
            *last = None;
        }
    }
    for c in heard {
        let o = c.ship.index();
        let Some(last) = acoustic.last_ping[o] else {
            // The first ping comes one interval after the pinging starts.
            acoustic.last_ping[o] = Some(tick);
            continue;
        };
        let since = tick.0.saturating_sub(last.0) as f64 * DT;
        if since + 1e-9 < ping_interval(c.range, c.caught) {
            continue;
        }
        acoustic.last_ping[o] = Some(tick);
        let roll = crate::rng::unit_random(
            state.seed,
            tick,
            c.ship,
            crate::rng::Stream::PingRange.salt() + PING_LOUDNESS_SALT + u64::from(c.boat.0),
        );
        events.push(SimEvent {
            tick,
            kind: SimEventKind::PingHeard {
                by: c.ship,
                target: c.boat,
                loudness: ping_loudness(c.range, c.max_range, c.caught, roll),
            },
        });
        let p = c.boat.index();
        if acoustic.last_pinged[p]
            .is_none_or(|t| tick.0.saturating_sub(t.0) as f64 * DT >= PING_REPORT_INTERVAL)
        {
            acoustic.last_pinged[p] = Some(tick);
            events.push(SimEvent {
                tick,
                kind: SimEventKind::Pinged {
                    by: c.ship,
                    target: c.boat,
                },
            });
        }
    }
}

/// Keeps the loudness draws apart from the manual pings' range errors on the same stream.
const PING_LOUDNESS_SALT: u64 = 0x50_0000;

/// The ship of `look` as a candidate to ping its boat, if its ping may be heard now.
fn candidate(state: &SimState, look: &SonarLook) -> Option<Candidate> {
    let (ship, boat) = (UnitId(look.listener), UnitId(look.target));
    let (o, p) = (ship.index(), boat.index());
    let (su, bu) = (state.units.get(o)?, state.units.get(p)?);
    if !su.alive || !bu.alive || su.removed || bu.removed || !hostile(su.side, bu.side) {
        return None;
    }
    let a = &state.sensors.acoustic;
    let body = state.bodies[o];
    let keel = keel_depth(&body, state.damage.hull(ship).as_ref());
    let set = detection::active_sonar(a, o, keel)?;
    // The ship's chosen target: the boat it hunts (none: no other boat chosen).
    if let Some(v) = state.asw.escort(ship)
        && v.mode != crate::asw::EscortMode::Patrol
        && v.target.is_some_and(|t| t != boat)
    {
        return None;
    }
    let range = horizontal_hypot(state.bodies[p].position - body.position);
    if range > set.max_range {
        return None;
    }
    let above = look.strength > look.s;
    let held = a.sonar.get(o, p).is_some_and(|t| t.held);
    let others = state.sensors.holds(ship, boat)
        || crate::asw::radar::fix(state, ship, boat).is_some()
        || a.hydrophone_fix(ship, boat).is_some()
        || state.sensors.intercept.fix(ship, boat).is_some();
    let caught = held && (above || !others);
    (caught || above).then_some(Candidate {
        ship,
        boat,
        caught,
        strength: look.strength,
        range,
        max_range: set.max_range,
    })
}
