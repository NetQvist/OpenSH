//! Diesels damaged by running hard (`Tuning::diesel_overload`; the packs' patch settings file (data)
//! gives the values; both packs ship the rule off, so the profile switches it on; stock has none;
//! twoteam/behaviour_spec_two_team.md 1.14 (A)). Once per whole game second the player's boat
//! runs ahead on her diesels surfaced ([`rolls`]: not on the snorkel, never astern), one of them
//! fails with the chance of [`crate::tuning::DieselOverload::chance`] at the ordered engine
//! setting and the number of diesels hurt but not destroyed. AI boats never damage their own
//! engines.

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

/// Rolls the overload failure for the player's boat when it [`rolls`], on each tick a whole
/// game second completes.
pub(crate) fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let Some(overload) = state.tuning.diesel_overload else {
        return;
    };
    if state.tick.0 == 0 || !state.tick.0.is_multiple_of(u64::from(TICKS_PER_SECOND)) {
        return;
    }
    for id in state.live_ids() {
        if !rolls(state, id) {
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
        let chance = overload.chance(ordered_share(state, id).max(0.0), damaged);
        if chance <= 0.0
            || unit_random(state.seed, state.tick, id, Stream::DieselOverload.salt()) >= chance
        {
            continue;
        }
        fail_one(state, id, &diesels, damaged, events);
    }
}

/// Whether the overload rule rolls for unit `id`: the player's live boat with her diesels
/// running surfaced (not on the snorkel) and her engines ordered ahead. AI boats never damage
/// their own engines.
pub fn rolls(state: &SimState, id: UnitId) -> bool {
    let Some(unit) = state.units.get(id.index()) else {
        return false;
    };
    unit.alive
        && unit.player
        && state.physics.diesels_running(id)
        && !state.physics.snorkelling(id)
        && ordered_share(state, id) >= 0.0
}

/// The ordered engine setting as a signed share of full (−1..1, − = astern): the telegraph
/// step's fraction, or a speed typed in knots as its share of the plant's top speed.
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
    share.clamp(-1.0, 1.0)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::damage::equipment::BoatEquipment;
    use crate::physics::params::LONG_TON;
    use crate::physics::{HullDims, KNOT, Propulsion, ShipParams, SubmarineParams};
    use crate::state::{Body, UnitClass, UnitKind};
    use crate::tuning::DieselOverload;
    use crate::{Command, EngineOrder, Order};
    use glam::DVec3;

    /// A Type VIIC-sized boat (`player` or AI) at keel depth `keel` (0: surfaced) and `kt`
    /// knots with a Type VII's equipment, under an overload law that fails a diesel every
    /// second it rolls.
    fn boat(player: bool, keel: f64, kt: f64) -> (SimState, UnitId) {
        let mut state = SimState::new(7);
        let class = state.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(SubmarineParams {
                ship: ShipParams {
                    hull: HullDims {
                        length: 67.1,
                        beam: 6.2,
                        draught: 4.8,
                    },
                    mass: 761.0 * LONG_TON,
                    propulsion: Propulsion {
                        max_speed: 17.0 * KNOT,
                        ..Propulsion::default()
                    },
                    ..ShipParams::default()
                },
                electric: Propulsion {
                    max_speed: 7.6 * KNOT,
                    ..Propulsion::default()
                },
                submerged_mass: 865.0 * LONG_TON,
                plane_places: [Some([24.5, -2.52]), Some([-28.9, -2.23])],
                ..SubmarineParams::default()
            }),
        });
        let depths = crate::physics::Depths::default();
        let y = if keel > 0.0 {
            -(keel - depths.datum())
        } else {
            0.0
        };
        let id = state.spawn(
            "u",
            UnitKind::Submarine,
            crate::state::Side::Axis,
            class,
            player,
            Body {
                position: DVec3::new(0.0, y, 0.0),
                speed: kt * KNOT,
                ..Body::default()
            },
        );
        state.physics.set_crew_orders(false);
        state.damage.set_equipment(id, BoatEquipment::type_vii());
        state.tuning.diesel_overload = Some(DieselOverload {
            base: 1.0,
            factor: [1.0; 3],
            exponent: [0.0; 3],
            floor: 1e-6,
        });
        (state, id)
    }

    /// Runs `orders` then `seconds`; whether the diesels were damaged, and whether the
    /// diesels ran at the end (the snorkel's too).
    fn run(state: &mut SimState, id: UnitId, orders: &[Command], seconds: f64) -> (bool, bool) {
        let orders: Vec<Order> = orders
            .iter()
            .map(|&command| Order { unit: id, command })
            .collect();
        let mut events = Vec::new();
        crate::step(state, &orders, &mut events);
        for _ in 1..(seconds * TICKS_PER_SECOND as f64) as usize {
            crate::step(state, &[], &mut events);
        }
        (
            state.damage.system_health(id, BoatSystem::Diesels) < 1.0,
            state.physics.diesels_running(id),
        )
    }

    #[test]
    fn the_overload_rolls_for_the_player_running_ahead_surfaced() {
        let (mut s, id) = boat(true, 0.0, 0.0);
        let (hurt, running) = run(&mut s, id, &[Command::Telegraph(EngineOrder::Flank)], 5.0);
        assert!(running && hurt);
    }

    #[test]
    fn the_overload_never_rolls_for_an_ai_boat() {
        let (mut s, id) = boat(false, 0.0, 0.0);
        let (hurt, running) = run(&mut s, id, &[Command::Telegraph(EngineOrder::Flank)], 30.0);
        assert!(running && !hurt);
    }

    #[test]
    fn the_overload_never_rolls_astern() {
        let (mut s, id) = boat(true, 0.0, 0.0);
        let (hurt, running) = run(
            &mut s,
            id,
            &[Command::Telegraph(EngineOrder::FullAstern)],
            30.0,
        );
        assert!(running && !hurt);
    }

    #[test]
    fn the_overload_never_rolls_on_the_snorkel() {
        let (mut s, id) = boat(true, 10.0, 4.0);
        let (hurt, running) = run(
            &mut s,
            id,
            &[
                Command::Depth(10.0),
                Command::Speed(4.0 * KNOT),
                Command::Snorkel(true),
            ],
            30.0,
        );
        assert!(s.physics.snorkelling(id), "on the snorkel");
        assert!(running && !hurt);
    }
}
