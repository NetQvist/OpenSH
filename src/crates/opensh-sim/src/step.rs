//! One simulation tick in the fixed system order:
//! weather → daylight → detail levels → orders → AI (helmsmen, convoys, escorts, then torpedo dodges) → physics → sea floor → collisions → hazards (mines, nets, survivors) → aircraft → weapons → guns → land → searchlights → ASW (depth
//! charges, aircraft stores in the water) → convoys' reactions → damage → AI alarm (damaged ships leave their formations) → fire → sensors → TDC → supplies (fuel,
//! air) → crew → mission
//! script (objectives, triggers, events) → the spent units' release (`SimState::release_spent`),
//! then attention (reads the tick's events, changes no state).

use crate::command::{Command, Order};
use crate::event::SimEvent;
use crate::state::SimState;
use crate::{ai, air, asw, attention, crew, damage, guns, physics, sensors, tdc, weapons};

/// Advances `state` by one tick. `orders` are applied first (in the given order, then by
/// the systems in order); events of the tick are appended to `events`.
pub fn step(state: &mut SimState, orders: &[Order], events: &mut Vec<SimEvent>) {
    step_probed(state, orders, events, &mut ());
}

/// A hook called after each system of a tick with the system's name (performance tests
/// time the systems with it; the simulation itself never reads a clock). The
/// unit type `()` is the no-op probe of [`step`].
pub trait StepProbe {
    /// The system `system` has just run.
    fn after(&mut self, system: &'static str);
}

impl StepProbe for () {
    #[inline(always)]
    fn after(&mut self, _system: &'static str) {}
}

/// [`step`] with a probe called after each system (in the order of the module docs; names:
/// `weather`, `daylight`, `detail`, `orders`, `physics`, `seabed`, `collision`, `hazards`, `air`, `weapons`, `guns`, `land`, `searchlights`, `asw`,
/// `convoy`, `damage`, `alarm`, `fire`, `sensors`, `tdc`, `supplies`, `crew`, `mission`,
/// `attention`). Same results as [`step`].
pub fn step_probed<P: StepProbe>(
    state: &mut SimState,
    orders: &[Order],
    events: &mut Vec<SimEvent>,
    probe: &mut P,
) {
    let first = events.len();
    // Flags changed on `units` between ticks are seen from here on.
    state.refresh_player();
    // A new day may bring a country into the war or out of it.
    crate::sides::update(state);
    // The weather first: the light, the sea and the sensors read it.
    crate::weather::update(state, events);
    probe.after("weather");
    // The light of the hour first: the escorts' night tactics read it as well as the sensors.
    sensors::daylight::update(state);
    probe.after("daylight");
    // Who is in play (by the light and the weather of the tick): the detail levels.
    crate::detail::update(state);
    probe.after("detail");
    let mut all = std::mem::take(&mut state.scratch.orders);
    crate::scratch::refill(&mut all, orders.iter().copied());
    ai::update(state, &mut all, events);
    crate::convoy::orders(state, &mut all, events);
    asw::orders(state, &mut all, events);
    asw::expand_orders(state, &mut all);
    ai::dodge_orders(state, &mut all);
    ai::manual::apply(state, &mut all);
    crate::avoid::update(state, &mut all);
    crate::crew::posts::refuse_orders(state, &mut all, events);
    crate::physics::refuse_dives(state, &mut all, events);
    crate::physics::silent_orders(state, &mut all);
    for order in &all {
        if !state.units.get(order.unit.index()).is_some_and(|u| u.alive) {
            continue;
        }
        physics::apply_order(state, *order);
        weapons::apply_order(state, *order, events);
        tdc::apply_order(state, *order, events);
        sensors::acoustic::apply_order(state, *order, events);
        sensors::periscope::apply_order(state, *order);
        sensors::apply_electronics_order(state, *order, events);
        guns::apply_order(state, *order, events);
        crate::fittings::apply_order(state, *order, events);
        crate::debug::apply_order(state, *order);
        if let Command::HoldFatigue(held) = order.command {
            state.crew.fatigue_held = held;
        }
        if let Command::Crew(command) = order.command {
            // A refusal is recorded on the crew (`Crew::last_refusal()`), not an error.
            let _ = crew::apply_command(state, order.unit, command);
        }
    }
    state.scratch.orders = all;
    probe.after("orders");
    physics::update(state, events);
    probe.after("physics");
    crate::seabed::update(state, events);
    probe.after("seabed");
    crate::fittings::update(state);
    probe.after("fittings");
    crate::collision::update(state, events);
    probe.after("collision");
    crate::hazards::update(state, events);
    probe.after("hazards");
    // The enemy's detection rounds of this tick, before what acts after a round.
    sensors::begin_rounds(state);
    air::update(state, events);
    probe.after("air");
    weapons::update(state, events);
    probe.after("weapons");
    guns::update(state, events);
    probe.after("guns");
    crate::land::update(state, events);
    probe.after("land");
    crate::searchlight::update(state);
    probe.after("searchlights");
    asw::update(state, events);
    probe.after("asw");
    crate::hazards::blast_triggers(state, first, events);
    probe.after("mine blasts");
    crate::convoy::update(state, first, events);
    probe.after("convoy");
    damage::update(state, events);
    probe.after("damage");
    crate::fittings::react_to_events(state, first, events);
    ai::alarm(state, first, events);
    crate::convoy::leave_damaged(state, first, events);
    probe.after("alarm");
    crate::fire::update(state, events);
    probe.after("fire");
    sensors::update(state, events);
    probe.after("sensors");
    tdc::update(state);
    probe.after("tdc");
    crate::supplies::update(state, first, events);
    probe.after("supplies");
    crew::update(state, first, events);
    probe.after("crew");
    crate::mission::script::update(state, events);
    probe.after("mission");
    // The spent torpedoes and the wrecks at rest give back their rows (changes nothing
    // that runs).
    state.release_spent();
    attention::update(state, first, events);
    probe.after("attention");
    state.tick = state.tick.next();
}
