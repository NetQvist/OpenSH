//! Diesels damaged by running hard (`Tuning::diesel_overload`; the packs' patch settings file (data);
//! stock has none). Each tick a boat's diesels run (surfaced on diesels or on the snorkel,
//! `PhysicsState::diesels_running`), one of them fails with the chance per second of
//! [`crate::tuning::DieselOverload::chance`] at the engine's telegraph fraction (the
//! throttle, 0..1 of flank) and the number of diesels already damaged.

use super::repair::SystemStatus;
use super::{BoatSystem, ZONE_HP_SCALE, report_item};
use crate::event::{SimEvent, SimEventKind};
use crate::rng::{Stream, unit_random};
use crate::state::{SimState, UnitId};
use crate::time::DT;

/// Health a diesel keeps after an overload failure (a repairable "Damaged" engine). *Guess*:
/// the patch settings give the chance only, not the harm.
pub const OVERLOAD_HEALTH: f64 = 0.5;

/// Rolls the overload failure for every live boat whose diesels run.
pub(crate) fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let Some(overload) = state.tuning.diesel_overload else {
        return;
    };
    for id in state.live_ids() {
        if !state.units[id.index()].alive || !state.physics.diesels_running(id) {
            continue;
        }
        let diesels: Vec<usize> = state.damage.rows[id.index()]
            .equipment
            .iter()
            .enumerate()
            .filter(|(_, e)| e.system == Some(BoatSystem::Diesels))
            .map(|(k, _)| k)
            .collect();
        if diesels.is_empty() {
            continue;
        }
        let row = &state.damage.rows[id.index()];
        let damaged = diesels
            .iter()
            .filter(|&&k| row.item_status[k] != SystemStatus::Functional)
            .count();
        let speed = state.physics.throttle(id).abs();
        let chance = overload.chance(speed, damaged) * DT;
        if chance <= 0.0
            || unit_random(state.seed, state.tick, id, Stream::DieselOverload.salt()) >= chance
        {
            continue;
        }
        fail_one(state, id, &diesels, events);
    }
}

/// Damages one diesel: a whole one if any (picked at random), else the healthiest.
fn fail_one(state: &mut SimState, id: UnitId, diesels: &[usize], events: &mut Vec<SimEvent>) {
    let tick = state.tick;
    let pick = unit_random(state.seed, tick, id, Stream::DieselOverloadPick.salt());
    let row = &mut state.damage.rows[id.index()];
    let whole: Vec<usize> = diesels
        .iter()
        .copied()
        .filter(|&k| row.item_status[k] == SystemStatus::Functional)
        .collect();
    let k = if whole.is_empty() {
        *diesels
            .iter()
            .min_by(|&&a, &&b| row.item_damage[a].total_cmp(&row.item_damage[b]))
            .expect("diesels is not empty")
    } else {
        whole[((pick * whole.len() as f64) as usize).min(whole.len() - 1)]
    };
    let cap = row.equipment[k].hit_points * ZONE_HP_SCALE;
    // A whole engine drops to OVERLOAD_HEALTH; a damaged one loses as much again.
    row.item_damage[k] = (row.item_damage[k] + (1.0 - OVERLOAD_HEALTH) * cap).min(cap);
    report_item(row, id, k, tick, events);
    events.push(SimEvent {
        tick,
        kind: SimEventKind::SystemDamaged {
            unit: id,
            system: BoatSystem::Diesels,
            health: row.system_health(BoatSystem::Diesels),
        },
    });
}
