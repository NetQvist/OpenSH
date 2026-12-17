//! Reusable per-tick buffers (`documentation/simulation/performance.md`, "Performance"): the
//! systems fill them afresh every tick instead of allocating, so they carry no state from
//! one tick to the next. Not saved, not compared ([`crate::save::differences`]), and a
//! cloned state starts with empty buffers.
//!
//! A system takes its buffers out of [`SimState::scratch`](crate::state::SimState) with
//! `std::mem::take` (so the rest of the state stays borrowable), refills them, and puts
//! them back at the end of its step, keeping their capacity.

use crate::command::Order;
use crate::{
    ai, air, asw, avoid, collision, convoy, damage, guns, hazards, physics, sensors, supplies,
    weapons,
};

/// The per-tick buffers of every system.
#[derive(Default)]
pub(crate) struct Scratch {
    /// The tick's orders: the caller's, then those the AI adds (`step`).
    pub(crate) orders: Vec<Order>,
    /// Visual detection's per-unit terms (`sensors::update`).
    pub(crate) visual: sensors::VisualScratch,
    /// Hydrophones' and sonars' per-unit terms (`sensors::acoustic::update`).
    pub(crate) acoustic: sensors::acoustic::AcousticScratch,
    /// The warning receivers' radar emitters (`sensors::warning::update`).
    pub(crate) warning: sensors::warning::WarningScratch,
    /// The rounds landing (`guns::update`).
    pub(crate) guns: guns::ShellScratch,
    /// The torpedoes' homing targets (`weapons::update`).
    pub(crate) weapons: weapons::FlightScratch,
    /// The convoys' members on station (`convoy::orders`).
    pub(crate) convoy: convoy::ConvoyScratch,
    /// The helmsmen's evasions and runners, the alarm's ships and alerts (`ai`).
    pub(crate) ai: ai::AiScratch,
    /// The hulls near each other and the restored orders (`avoid::update`).
    pub(crate) avoid: avoid::AvoidScratch,
    /// The hull shapes and last tick's contacts (`collision::update`).
    pub(crate) collision: collision::CollisionScratch,
    /// The tick's explosions and hits (`damage::update`).
    pub(crate) damage: damage::HitScratch,
    /// The hulls due a sample of the sea (`physics::update`).
    pub(crate) waves: physics::WaveScratch,
    /// The hulls and the fields near them (`hazards::update`).
    pub(crate) hazards: hazards::HazardScratch,
    /// The escorts' fixes, alarms, patterns, charges and radar echoes (`asw`).
    pub(crate) asw: asw::AswScratch,
    /// The aircraft's radar echoes (`air::update`).
    pub(crate) air: air::AirScratch,
    /// The radar emitters heard (`sensors::intercept::update`).
    pub(crate) intercept: sensors::intercept::InterceptScratch,
    /// The men collapsing from foul air (`supplies::update`).
    pub(crate) supplies: supplies::SupplyScratch,
    /// Every pairwise query tests every pair instead of using the broad phase
    /// (`crate::broad`): the reference the broad phase is compared with in tests
    /// ([`SimState::set_brute_force_pairs`](crate::state::SimState::set_brute_force_pairs)).
    /// A setting, not a buffer; a cloned state starts without it.
    pub(crate) brute_force: bool,
    /// The spent units released this second (`SimState::release_spent`).
    pub(crate) spent: Vec<crate::state::UnitId>,
    /// Spent units keep their rows
    /// ([`SimState::set_keep_spent`](crate::state::SimState::set_keep_spent)): the
    /// reference the release is compared with in tests. A setting, not a buffer; a cloned
    /// state starts without it.
    pub(crate) keep_spent: bool,
}

impl Clone for Scratch {
    /// Buffers hold nothing between ticks: a clone starts empty.
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl std::fmt::Debug for Scratch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Scratch")
    }
}

/// Fills `buf` with one item per unit row (`n` rows): `f(id)` for the rows `live` gives
/// ([`crate::SimState::live_ids`]), `rest` for the others (units removed before the
/// tick), keeping its capacity. A patrol keeps a row for every unit it ever streamed in:
/// only the live ones cost their item.
pub(crate) fn fill_live<T: Clone>(
    buf: &mut Vec<T>,
    n: usize,
    rest: T,
    live: impl IntoIterator<Item = crate::UnitId>,
    mut f: impl FnMut(crate::UnitId) -> T,
) {
    buf.clear();
    buf.resize(n, rest);
    for id in live {
        buf[id.index()] = f(id);
    }
}

/// Clears `buf` and fills it from `items`, keeping its capacity.
pub(crate) fn refill<T>(buf: &mut Vec<T>, items: impl IntoIterator<Item = T>) {
    buf.clear();
    buf.extend(items);
}
