//! One simulation tick in the fixed system order of ADR 0016:
//! daylight → orders → AI (helmsmen, convoys, then escorts) → physics → sea floor → aircraft → weapons → guns → ASW (depth
//! charges, aircraft stores in the water) → convoys' reactions → damage → AI alarm → fire → sensors → TDC → supplies (fuel,
//! air) → crew → mission
//! script (objectives, triggers, events), then attention (reads the tick's events, changes no state).

use crate::command::{Command, Order};
use crate::event::SimEvent;
use crate::state::SimState;
use crate::{ai, air, asw, attention, crew, damage, guns, physics, sensors, tdc, weapons};

/// Advances `state` by one tick. `orders` are applied first (in the given order, then by
/// the systems in order); events of the tick are appended to `events`.
pub fn step(state: &mut SimState, orders: &[Order], events: &mut Vec<SimEvent>) {
    let first = events.len();
    // The light of the hour first: the escorts' night tactics read it as well as the sensors.
    sensors::daylight::update(state);
    let mut all: Vec<Order> = orders.to_vec();
    ai::update(state, &mut all, events);
    crate::convoy::orders(state, &mut all, events);
    asw::orders(state, &mut all, events);
    asw::expand_orders(state, &mut all);
    crate::avoid::update(state, &mut all);
    crate::ram::update(state, &mut all);
    guns::defer_dives(state, &mut all, events);
    for order in &all {
        if !state.units.get(order.unit.index()).is_some_and(|u| u.alive) {
            continue;
        }
        physics::apply_order(state, *order);
        weapons::apply_order(state, *order, events);
        tdc::apply_order(state, *order, events);
        sensors::acoustic::apply_order(state, *order, events);
        sensors::periscope::apply_order(state, *order);
        guns::apply_order(state, *order, events);
        if let Command::Crew(command) = order.command {
            // A refusal is recorded on the crew (`Crew::last_refusal()`), not an error.
            let _ = crew::apply_command(state, order.unit, command);
        }
    }
    physics::update(state, events);
    crate::seabed::update(state, events);
    crate::collision::update(state, events);
    air::update(state, events);
    weapons::update(state, events);
    guns::update(state, events);
    asw::update(state, events);
    crate::convoy::update(state, events);
    damage::update(state, events);
    ai::alarm(state, first, events);
    crate::fire::update(state, events);
    sensors::update(state, events);
    tdc::update(state);
    crate::supplies::update(state, first, events);
    crew::update(state, first, events);
    crate::mission::script::update(state, events);
    attention::update(state, first, events);
    state.tick = state.tick.next();
}
