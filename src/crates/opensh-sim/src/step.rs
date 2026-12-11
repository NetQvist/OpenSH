//! One simulation tick in the fixed system order of ADR 0016:
//! orders → AI → physics → weapons → damage → sensors → TDC, then attention (reads the tick's
//! events, changes no state).

use crate::command::Order;
use crate::event::SimEvent;
use crate::state::SimState;
use crate::{ai, attention, damage, physics, sensors, tdc, weapons};

/// Advances `state` by one tick. `orders` are applied first (in the given order, then by
/// the systems in order); events of the tick are appended to `events`.
pub fn step(state: &mut SimState, orders: &[Order], events: &mut Vec<SimEvent>) {
    let first = events.len();
    let mut all: Vec<Order> = orders.to_vec();
    ai::update(state, &mut all, events);
    for order in &all {
        if !state.units.get(order.unit.index()).is_some_and(|u| u.alive) {
            continue;
        }
        physics::apply_order(state, *order);
        weapons::apply_order(state, *order, events);
        tdc::apply_order(state, *order, events);
    }
    physics::update(state, events);
    weapons::update(state, events);
    damage::update(state, events);
    sensors::update(state, events);
    tdc::update(state);
    attention::update(state, first, events);
    state.tick = state.tick.next();
}
