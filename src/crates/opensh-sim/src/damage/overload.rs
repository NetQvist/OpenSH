//! Diesels damaged by running hard (`Tuning::diesel_overload`; the packs' patch settings file (data)
//! gives the values; both packs ship the rule off, so the profile switches it on; stock has none;
//! twoteam/behaviour_spec_two_team.md 1.14 (A)). Once per whole game second a boat's diesels run
//! (surfaced on diesels or on the snorkel, `PhysicsState::diesels_running`), one of them fails
//! with the chance of [`crate::tuning::DieselOverload::chance`] at the ordered engine setting
//! and the number of diesels hurt but not destroyed.

use super::repair::SystemStatus;
use super::{BoatSystem, ZONE_HP_SCALE, report_item};
use crate::event::{SimEvent, SimEventKind};
use crate::rng::{Stream, unit_random};
use crate::state::{ClassParams, SimState, UnitId};
use crate::time::TICKS_PER_SECOND;

/// Share of a diesel's capacity a failure adds while no diesel is damaged yet: drawn evenly
/// from this range (twoteam/behaviour_spec_two_team.md 1.14 (A)).
pub const HARM_FIRST: (f64, f64) = (0.01, 0.59);
/// The same once any diesel is damaged.
pub const HARM_LATER: (f64, f64) = (0.30, 1.00);

/// Rolls the overload failure for every live boat whose diesels run, on each tick a whole game
/// second completes.
pub(crate) fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let Some(overload) = state.tuning.diesel_overload else {
        return;
    };
    if state.tick.0 == 0 || !state.tick.0.is_multiple_of(u64::from(TICKS_PER_SECOND)) {
        return;
    }
    for id in state.live_ids() {
        if !state.units[id.index()].alive || !state.physics.diesels_running(id) {
            continue;
        }
        let row = &state.damage.rows[id.index()];
        let diesels: Vec<usize> = row
            .equipment
            .iter()
            .enumerate()
            .filter(|(_, e)| e.system == Some(BoatSystem::Diesels))
            .map(|(k, _)| k)
            .collect();
        let damaged = diesels
            .iter()
            .filter(|&&k| {
                !gone(row, k)
                    && matches!(
                        row.item_status[k],
                        SystemStatus::Damaged | SystemStatus::NotWorking
                    )
            })
            .count();
        let chance = overload.chance(ordered_share(state, id), damaged);
        if chance <= 0.0
            || unit_random(state.seed, state.tick, id, Stream::DieselOverload.salt()) >= chance
        {
            continue;
        }
        fail_one(state, id, &diesels, damaged, events);
    }
}

/// The ordered engine setting as a share of full (0..1): the telegraph step's fraction, or a
/// speed typed in knots as its share of the plant's top speed; astern counts by its size.
fn ordered_share(state: &SimState, id: UnitId) -> f64 {
    let helm = state.physics.helm(id);
    let (telegraph, top) = match &state.class_of(id).params {
        ClassParams::Ship(p) => (&p.telegraph, p.max_speed()),
        ClassParams::Submarine(p) => (&p.ship.telegraph, p.ship.max_speed()),
        _ => return 0.0,
    };
    let share = match helm.ordered_speed {
        Some(v) if top > 0.0 => v / top,
        Some(_) => 0.0,
        None => telegraph.fraction(helm.telegraph),
    };
    share.abs().min(1.0)
}

/// Whether diesel `k` is destroyed (at whole damage).
fn gone(row: &super::Row, k: usize) -> bool {
    row.item_destroyed[k] || row.item_damage[k] >= row.equipment[k].hit_points * ZONE_HP_SCALE
}

/// Damages one diesel: the most damaged of those not destroyed (ties at random), by a share of
/// its capacity drawn from [`HARM_FIRST`] while no diesel was damaged, else [`HARM_LATER`].
fn fail_one(
    state: &mut SimState,
    id: UnitId,
    diesels: &[usize],
    damaged: usize,
    events: &mut Vec<SimEvent>,
) {
    let tick = state.tick;
    let pick = unit_random(state.seed, tick, id, Stream::DieselOverloadPick.salt());
    let harm = unit_random(state.seed, tick, id, Stream::DieselOverloadHarm.salt());
    let row = &mut state.damage.rows[id.index()];
    let alive: Vec<usize> = diesels.iter().copied().filter(|&k| !gone(row, k)).collect();
    let Some(worst) = alive
        .iter()
        .map(|&k| row.item_damage[k])
        .max_by(f64::total_cmp)
    else {
        return;
    };
    let ties: Vec<usize> = alive
        .into_iter()
        .filter(|&k| row.item_damage[k] >= worst)
        .collect();
    let k = ties[((pick * ties.len() as f64) as usize).min(ties.len() - 1)];
    let (lo, hi) = if damaged == 0 { HARM_FIRST } else { HARM_LATER };
    let cap = row.equipment[k].hit_points * ZONE_HP_SCALE;
    row.item_damage[k] = (row.item_damage[k] + (lo + (hi - lo) * harm) * cap).min(cap);
    if row.item_damage[k] >= cap && row.equipment[k].destructible {
        row.item_destroyed[k] = true;
    }
    report_item(row, id, k, tick, events);
    // Every failure drops the time compression to 1 (twoteam/behaviour_spec_two_team.md
    // 1.14 (A)), destroying or not.
    events.push(SimEvent {
        tick,
        kind: SimEventKind::DieselOverloadFailure { unit: id },
    });
    // A failure that destroys the diesel gives no "diesel damaged" report (its equipment
    // report says destroyed); the system report stays for one that leaves it short of that,
    // or that takes the last diesel.
    let health = row.system_health(BoatSystem::Diesels);
    if !gone(row, k) || health <= 0.0 {
        events.push(SimEvent {
            tick,
            kind: SimEventKind::SystemDamaged {
                unit: id,
                system: BoatSystem::Diesels,
                health,
            },
        });
    }
}
