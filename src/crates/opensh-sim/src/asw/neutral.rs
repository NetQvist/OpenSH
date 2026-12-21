//! Neutrals turn on an offender: a neutral is
//! hostile to nobody until it is hit; the unit that hit it then counts as hostile to every
//! neutral for 24 hours of game time, the clock starting again at 24 hours each time any
//! unit detects the offender. A player's boat offends whatever its own side: before the war
//! it is a neutral too (*reference*). Model in `documentation/simulation/escorts/contacts-and-crews.md`, "Neutrals".

use crate::event::{SimEvent, SimEventKind};
use crate::state::{Side, SimState, UnitId};
use crate::time::{DT, Tick};

/// How long an offender stays hostile to every neutral after the hit or its last detection
/// (s; 24 hours of game time).
pub const OFFENDER_TIME: f64 = 24.0 * 3600.0;

/// Whether units `a` and `b` are hostile to each other: their sides are
/// (`sensors::acoustic::hostile`), or one is neutral and the other an offender whose clock
/// still runs (`documentation/simulation/detail-levels.md`).
pub fn hostile_units(state: &SimState, a: UnitId, b: UnitId) -> bool {
    let (Some(ua), Some(ub)) = (state.units.get(a.index()), state.units.get(b.index())) else {
        return false;
    };
    if crate::sensors::acoustic::hostile(ua.side, ub.side) {
        return true;
    }
    let offends = |u: UnitId| {
        state
            .asw
            .offenders
            .iter()
            .any(|&(o, until)| o == u && until > state.tick)
    };
    (ua.side == Side::Neutral && offends(b)) || (ub.side == Side::Neutral && offends(a))
}

/// The hits of this tick on neutrals make their shooters offenders; an offender any unit
/// holds has its clock started again; offenders whose clock ran out are forgotten.
pub(crate) fn update(state: &mut SimState, events: &[SimEvent]) {
    let tick = state.tick;
    let n = state.units.len();
    let until = Tick(tick.0 + (OFFENDER_TIME / DT).round() as u64);
    let mut hit: Vec<UnitId> = Vec::new();
    for e in events.iter().filter(|e| e.tick == tick) {
        let (shooter, target) = match e.kind {
            SimEventKind::TorpedoHit {
                torpedo, target, ..
            }
            | SimEventKind::TorpedoDud { torpedo, target } => {
                (state.weapons.run(torpedo).map(|r| r.shooter), target)
            }
            SimEventKind::ShellHit {
                shooter, target, ..
            } => (Some(shooter), target),
            SimEventKind::AirTorpedoHit {
                aircraft, target, ..
            } => (Some(aircraft), target),
            _ => continue,
        };
        let Some(s) = shooter.filter(|s| s.index() < n) else {
            continue;
        };
        // A neutral AI unit's stray round starts no war among the neutrals (*ours*).
        let by = &state.units[s.index()];
        if target.index() < n
            && target != s
            && state.units[target.index()].side == Side::Neutral
            && (by.side != Side::Neutral || by.player)
        {
            hit.push(s);
        }
    }
    let offenders = &mut state.asw.offenders;
    for s in hit {
        match offenders.iter_mut().find(|(o, _)| *o == s) {
            Some(o) => o.1 = until,
            None => offenders.push((s, until)),
        }
    }
    if state.asw.offenders.is_empty() {
        return;
    }
    // Detected by any unit: the clock starts again.
    let mut offenders = std::mem::take(&mut state.asw.offenders);
    for (o, left) in offenders.iter_mut() {
        let seen = state
            .live_ids()
            .any(|u| u != *o && !state.units[u.index()].player && state.sensors.holds(u, *o));
        if seen {
            *left = until;
        }
    }
    offenders
        .retain(|&(o, left)| left > tick && state.units.get(o.index()).is_some_and(|u| u.alive));
    state.asw.offenders = offenders;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{ShipParams, SubmarineParams};
    use crate::state::{Body, ClassParams, UnitClass, UnitKind};

    #[test]
    fn a_neutral_hit_makes_the_shooter_every_neutrals_enemy_for_a_day() {
        let mut state = SimState::new(1);
        let boat_class = state.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(SubmarineParams::default()),
        });
        let ship_class = state.add_class(UnitClass {
            name: "ship".into(),
            model: String::new(),
            params: ClassParams::Ship(ShipParams::default()),
        });
        let mut spawn =
            |kind, side, class| state.spawn("u", kind, side, class, false, Body::default());
        let boat = spawn(UnitKind::Submarine, Side::Axis, boat_class);
        let neutral = spawn(UnitKind::Ship, Side::Neutral, ship_class);
        let other = spawn(UnitKind::Ship, Side::Neutral, ship_class);
        assert!(!hostile_units(&state, boat, other));
        let events = vec![SimEvent {
            tick: state.tick,
            kind: SimEventKind::ShellHit {
                shooter: boat,
                mount: 0,
                target: neutral,
                position: glam::DVec3::ZERO,
            },
        }];
        update(&mut state, &events);
        assert!(hostile_units(&state, boat, other) && hostile_units(&state, neutral, boat));
        // Neutrals stay at peace with each other.
        assert!(!hostile_units(&state, neutral, other));
        state.tick = Tick(state.tick.0 + (OFFENDER_TIME / DT) as u64 + 1);
        update(&mut state, &[]);
        assert!(!hostile_units(&state, boat, other));
    }

    #[test]
    fn a_neutral_players_hit_makes_it_the_neutrals_enemy_but_a_neutral_ships_does_not() {
        for player in [true, false] {
            let mut state = SimState::new(1);
            let boat_class = state.add_class(UnitClass {
                name: "boat".into(),
                model: String::new(),
                params: ClassParams::Submarine(SubmarineParams::default()),
            });
            let ship_class = state.add_class(UnitClass {
                name: "ship".into(),
                model: String::new(),
                params: ClassParams::Ship(ShipParams::default()),
            });
            let mut spawn = |kind, class, player| {
                state.spawn("u", kind, Side::Neutral, class, player, Body::default())
            };
            let boat = spawn(UnitKind::Submarine, boat_class, player);
            let struck = spawn(UnitKind::Ship, ship_class, false);
            let other = spawn(UnitKind::Ship, ship_class, false);
            assert!(!hostile_units(&state, other, boat));
            let events = [SimEvent {
                tick: state.tick,
                kind: SimEventKind::ShellHit {
                    shooter: boat,
                    mount: 0,
                    target: struck,
                    position: glam::DVec3::ZERO,
                },
            }];
            update(&mut state, &events);
            assert_eq!(hostile_units(&state, other, boat), player);
            assert_eq!(hostile_units(&state, boat, other), player);
            assert!(!hostile_units(&state, struck, other));
        }
    }
}
