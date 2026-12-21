//! The enemy pings the player's boat hears ([`ping_sounds`]): tied to the enemy sonar's own
//! result, not to the ship's hunt (twoteam/ai_escorts_spec_two_team.md 2.2, "The ping the
//! player hears" (A); part of [`super`]). An enemy sonar detects at all times; only its
//! audible ping, the ship's pinging state (`AcousticState::sonar_active`), follows this rule.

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
/// (twoteam/ai_escorts_spec_two_team.md 2.2, "The ping the player hears" (A); "The chosen
/// target", "A surfaced boat" and "When the pinging starts" (A), answers_round9_sensors
/// sonarsurface AI 2.2 (A)):
/// - a ship's ping is heard only while its chosen target is the boat, she lies within its
///   sonar's maximum range, and its sonar either has her or gave her a strength above S in
///   its last round. The chosen target is always one of the ship's contacts (3.2): a ship
///   with no contact of the boat ([`crate::asw::escort::has_contact`]: none of its sensors
///   holds her, it neither remembers her nor took her from another unit) never pings her,
///   however strong its sonar's reading; a ship hunting another boat does not ping this one;
/// - the sonar has her while its contact is held: in its last round, or in the 3 s grace
///   after it (2.8) while none of the ship's other sensors (eyes, radar, hydrophone) has her;
///   so a boat that rises out of the set's height band stops the pinging at once when the
///   ship sees her, else after the grace at most, and it stays stopped while the ship keeps
///   her by eye or radar;
/// - the player hears the pings of one ship per boat ([`PINGING_SHIPS`]; two,
///   [`PINGING_SHIPS_EXTRA`], with the extra `two_pingers_heard`): the one whose sonar has
///   her first, then the higher strength, then the nearer (a ship that stopped keeps no
///   standing: the A? of 2.2 on a stopped ship's place is not built). A ship left out holds
///   no countdown: when she becomes the one heard, her first ping comes one interval later;
/// - a ship starting to ping, the first time or after any stop, is heard one
///   [`ping_interval`] later (at that moment's range and catch), then every interval; a ship
///   that stopped for want of any contact of the boat holds her countdown where it stood
///   and goes on from there once she has one again (A?);
/// - each ping heard is a `PingHeard` with its loudness ([`ping_loudness`]), and "Enemy is
///   pinging us" (`Pinged`) comes with a heard ping at most every [`PING_REPORT_INTERVAL`]
///   (when the report is given is not settled by the specification; ours);
/// - every enemy ship's pinging state (`AcousticState::sonar_active`) is set to whether she is
///   one of the ships heard: it drives only the sound and the report, never her detection.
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
    // The ships heard: per boat the best one (two with the extra), each ship once.
    let per_boat_cap = heard_per_boat(state);
    candidates.sort_by(|x, y| {
        y.caught
            .cmp(&x.caught)
            .then(y.strength.total_cmp(&x.strength))
            .then(x.range.total_cmp(&y.range))
    });
    let mut heard: Vec<Candidate> = Vec::new();
    for c in candidates {
        let per_boat = heard.iter().filter(|h| h.boat == c.boat).count();
        if per_boat < per_boat_cap && !heard.iter().any(|h| h.ship == c.ship) {
            heard.push(c);
        }
    }
    // Ships that stop for want of any contact of a player boat hold their countdown.
    let lost: Vec<bool> = (0..state.sensors.acoustic.last_ping.len())
        .map(|o| {
            state.sensors.acoustic.last_ping[o].is_some()
                && !heard.iter().any(|c| c.ship.index() == o)
                && !players
                    .iter()
                    .any(|&b| crate::asw::escort::has_contact(state, UnitId(o as u32), b))
        })
        .collect();
    let acoustic = &mut state.sensors.acoustic;
    // The pinging state: the enemy ships heard, and no other.
    for (o, unit) in state.units.iter().enumerate() {
        if !unit.player
            && let Some(on) = acoustic.sonar_active.get_mut(o)
        {
            *on = heard.iter().any(|c| c.ship.index() == o);
        }
    }
    let n = acoustic.last_ping.len();
    acoustic.ping_paused.resize(n, None);
    for (o, &lost) in lost.iter().enumerate().take(n) {
        if acoustic.last_ping[o].is_none() || heard.iter().any(|c| c.ship.index() == o) {
            continue;
        }
        if lost {
            if acoustic.ping_paused[o].is_none() {
                acoustic.ping_paused[o] = Some(tick);
            }
        } else {
            // Any other stop: the interval starts afresh.
            acoustic.last_ping[o] = None;
            acoustic.ping_paused[o] = None;
        }
    }
    for c in heard {
        let o = c.ship.index();
        // A held countdown goes on from where it stood.
        if let (Some(last), Some(paused)) = (acoustic.last_ping[o], acoustic.ping_paused[o]) {
            acoustic.last_ping[o] = Some(Tick(last.0 + tick.0.saturating_sub(paused.0)));
        }
        acoustic.ping_paused[o] = None;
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

/// How many ships' pings a boat hears at a time: [`PINGING_SHIPS`], or
/// [`PINGING_SHIPS_EXTRA`] with the extra `two_pingers_heard`.
fn heard_per_boat(state: &SimState) -> usize {
    if state.fidelity.on(Switch::TwoPingersHeard) {
        PINGING_SHIPS_EXTRA
    } else {
        PINGING_SHIPS
    }
}

/// Keeps the loudness draws apart from the manual pings' range errors on the same stream.
const PING_LOUDNESS_SALT: u64 = 0x50_0000;

/// The ship of `look` as a candidate to ping its boat, if its ping may be heard now.
fn candidate(state: &SimState, look: &SonarLook) -> Option<Candidate> {
    let (ship, boat) = (UnitId(look.listener), UnitId(look.target));
    let (o, p) = (ship.index(), boat.index());
    let (su, bu) = (state.units.get(o)?, state.units.get(p)?);
    if !su.alive || !bu.alive || su.removed || bu.removed || su.player || !hostile(su.side, bu.side)
    {
        return None;
    }
    let a = &state.sensors.acoustic;
    let body = state.bodies[o];
    let keel = keel_depth(&body, state.damage.hull(ship).as_ref());
    let set = detection::active_sonar(a, o, keel, true)?;
    // The ship's chosen target: one of its contacts, the hunt's own first (2.2, "The chosen
    // target" (A)). A ship hunting another boat does not ping this one; a ship with no
    // contact of her never pings her.
    if let Some(v) = state.asw.escort(ship)
        && v.mode != crate::asw::EscortMode::Patrol
        && v.target.is_some_and(|t| t != boat)
    {
        return None;
    }
    if !crate::asw::escort::has_contact(state, ship, boat) {
        return None;
    }
    let range = horizontal_hypot(state.bodies[p].position - body.position);
    if range > set.max_range {
        return None;
    }
    let above = look.strength > look.s;
    let held = a.sonar.get(o, p).is_some_and(|t| t.held);
    // "Any other sensor": eyes, radar or hydrophone (2.2 (A), round 9: the enemy has no
    // sensor that hears the boat's radar).
    let others = state.sensors.holds(ship, boat)
        || crate::asw::radar::fix(state, ship, boat).is_some()
        || a.hydrophone_fix(ship, boat).is_some();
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
