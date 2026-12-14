//! Dive orders wait for the gun crews to clear the deck ([`defer_dives`]; part of
//! [`super`]).

use super::*;

/// Clears the deck for dive orders of boats with gun crews on deck: the guns stop at once
/// and the crews go below. A crash dive waits [`DECK_CLEAR`] / [`FLAK_CLEAR`] /
/// [`BOTH_CLEAR`] seconds for them, then is given; an ordinary depth order goes on at once
/// (the observer, 2026-12-13). Runs before the orders are applied.
pub fn defer_dives(state: &mut SimState, orders: &mut Vec<Order>, events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    // Release dives whose deck is clear (after the loop below: men who cannot get below,
    // the wounded and the dead, are left on deck rather than holding the boat up).
    let mut released = Vec::new();
    for i in 0..state.guns.rows.len() {
        if let Some((until, _)) = &state.guns.rows[i].clearing
            && tick.0 >= until.0
        {
            let (_, cmds) = state.guns.rows[i].clearing.take().expect("clearing");
            let unit = UnitId(i as u32);
            released.extend(cmds.into_iter().map(|command| Order { unit, command }));
        }
    }
    let mut k = 0;
    while k < orders.len() {
        let o = orders[k];
        let i = o.unit.index();
        let dive = match o.command {
            Command::CrashDive => true,
            Command::Depth(d) => {
                match &state.classes[state.units.get(i).map_or(0, |u| u.class.0 as usize)].params {
                    ClassParams::Submarine(p) => d > p.depths.surface + 1.0,
                    _ => false,
                }
            }
            _ => false,
        };
        if !dive
            || state
                .units
                .get(i)
                .is_none_or(|u| u.kind != UnitKind::Submarine)
            || !SubmarineParams::surfaced(&state.bodies[i])
        {
            k += 1;
            continue;
        }
        if let Some((_, cmds)) = state.guns.rows[i].clearing.as_mut() {
            cmds.push(o.command);
            orders.remove(k);
            continue;
        }
        let deck = has_crew_out(state, o.unit, GunStation::Deck);
        let flak = has_crew_out(state, o.unit, GunStation::Flak);
        let wait = match (deck, flak) {
            (true, true) => BOTH_CLEAR,
            (true, false) => DECK_CLEAR,
            (false, true) => FLAK_CLEAR,
            (false, false) => {
                k += 1;
                continue;
            }
        };
        // An ordinary dive does not wait: the crews leave their posts as the vents open (the
        // observer, 2026-12-13, `notes/observed/handling/dive-sequence.md`); a crash dive waits for them.
        let ordinary = !matches!(o.command, Command::CrashDive);
        let until = Tick(tick.0 + (wait / DT).round() as u64);
        let row = &mut state.guns.rows[i];
        if !ordinary {
            row.clearing = Some((until, vec![o.command]));
        }
        row.manned = [false; 2];
        for m in &mut row.mounts {
            m.target = None;
        }
        if !ordinary {
            orders.remove(k);
        }
        if state.crew.get(o.unit).is_some() {
            for s in [GunStation::Deck, GunStation::Flak] {
                let _ = crate::crew::apply_command(
                    state,
                    o.unit,
                    CrewCommand::ToQuarters(s.compartment()),
                );
            }
        }
        if ordinary {
            k += 1;
            continue;
        }
        events.push(SimEvent {
            tick,
            kind: SimEventKind::DeckClearing {
                unit: o.unit,
                seconds: wait,
            },
        });
    }
    orders.extend(released);
}

/// Whether men are at a station of a boat (crew model: anyone in the compartment; else the
/// manned flag).
pub(super) fn has_crew_out(state: &SimState, id: UnitId, station: GunStation) -> bool {
    let row = &state.guns.rows[id.index()];
    if !row.mounts.iter().any(|m| m.station == station) && state.crew.get(id).is_none() {
        return false;
    }
    match state.crew.get(id) {
        Some(c) if c.layout.has(station.compartment()) => {
            !c.members_in(station.compartment()).is_empty()
        }
        _ => row.manned[station.index()],
    }
}
