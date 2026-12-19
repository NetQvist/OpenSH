//! Torpedo transfers from the deck stores and the reload rates (part of [`super`]).

use super::*;

/// Factor of the reload and transfer times with `RealisticReload` on: the data's times are
/// the fresh-crew times with it off (`load_time` x 60 s: the stock medium boat's 1.32 is 79 s;
/// a Normal crew, 2/3 as fast, takes 120 s); with it on they take 6 times as
/// long (8 min fresh, 12 Normal, 24 Minimal; the transfer 6.6 -> 40 min). Fitted.
pub const REALISTIC_RELOAD_FACTOR: f64 = 6.0;

/// GUESS: under the packs' rule (`tuning::ExternalReload`), for a boat without a storm
/// limit, the highest significant wave height (m) at which torpedoes are moved from the
/// deck containers (possible in calm water only). Stock has no
/// weather limit on deck work.
pub const TRANSFER_MAX_WAVE_HEIGHT: f64 = 1.0;

/// Why a deck transfer cannot start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferRefusal {
    /// The unit has no torpedo system.
    NoLauncher,
    /// The boat is not surfaced.
    NotSurfaced,
    /// The sea is too rough (the packs: the boat's storm limit, else
    /// [`TRANSFER_MAX_WAVE_HEIGHT`]).
    RoughSea,
    /// No torpedo in that deck group.
    NoExternal,
    /// Every container of the group is ordered down already, the crew is securing the
    /// deck, or the tube is at work.
    Busy,
    /// An enemy is near ([`DECK_WORK_ENEMY_RANGE`], the packs): nobody works on deck.
    EnemyNear,
    /// Faster than Ahead Slow while the data set allows deck work only at slow speed
    /// (`tuning::ExternalReload::slow_only`).
    TooFast,
    /// No torpedo at the place dragged from.
    Empty,
    /// The tube dragged to is loaded or at work.
    Occupied,
    /// No free place in the store dragged to.
    NoRoom,
    /// Bow and stern rooms (and their deck groups) do not exchange torpedoes at sea.
    OtherRoom,
    /// Not a move the crew makes (a tube straight into another tube, a tube straight to a
    /// deck container and back, or deck containers among themselves).
    NotAllowed,
    /// The tube's outer door is ordered open: the crew works the tube only with it shut.
    DoorOpen,
}

/// Whether deck work may run now ([`stores::deck_work_allowed`]: surfaced; the packs add
/// weather, speed and alarm rules).
pub(super) fn transfer_allowed(state: &SimState, unit: UnitId) -> Result<(), TransferRefusal> {
    stores::deck_work_allowed(state, unit)
}

/// Orders the first torpedo of the bow (`stern` false) or stern deck group not yet ordered
/// down into its room's store (as a drag on the weapons page does with a chosen one,
/// [`move_torpedo`]). The work takes the transfer time (the data's `xfer_time` on the
/// reload scale, see [`load::RELOAD_SECONDS_PER_UNIT`]) at the room crew's pace, after the
/// orders before it; it needs the boat surfaced and a free place in the room.
pub fn start_transfer(
    state: &mut SimState,
    unit: UnitId,
    stern: bool,
) -> Result<(), TransferRefusal> {
    transfer_allowed(state, unit)?;
    let realistic = state.realism.realistic_reload;
    let Some(Some(l)) = state.weapons.launchers.get_mut(unit.index()) else {
        return Err(TransferRefusal::NoLauncher);
    };
    if l.securing > 0.0 {
        return Err(TransferRefusal::Busy);
    }
    if l.deck(stern).iter().all(Option::is_none) {
        return Err(TransferRefusal::NoExternal);
    }
    let count = l.deck(stern).len().min(usize::from(u8::MAX)) as u8;
    let place = (0..count)
        .filter(|&p| l.on_deck(stern, p).is_some())
        .find(|&p| {
            !l.deck_orders
                .iter()
                .any(|o| o.stern == stern && o.place == p)
        })
        .ok_or(TransferRefusal::Busy)?;
    l.order_down(stern, place, realistic)
}

/// Reload work (s) treated as finished (rounding of the per-tick steps).
pub(super) const RELOAD_EPSILON: f64 = 1e-9;

/// An alarm breaks off the deck work under a data set's rules (`tuning::ExternalReload`):
/// every order is dropped (the torpedoes stay in their containers, the work done is lost)
/// and the crew needs the drawn securing time before the boat may dive. Returns the
/// seconds left to secure (`None`: no such rule, or nothing on deck to secure).
pub(crate) fn interrupt_transfer(state: &mut SimState, unit: UnitId) -> Option<f64> {
    let rule = state.tuning.external_reload?;
    let realistic = state.realism.realistic_reload;
    let draw = roll(state.seed ^ 0x5EC0_0000, state.tick.0, unit);
    let l = state.weapons.launchers.get_mut(unit.index())?.as_mut()?;
    if l.securing > 0.0 {
        return Some(l.securing);
    }
    l.adopt_old_transfer(realistic);
    if l.deck_orders.is_empty() {
        return None;
    }
    l.deck_orders.clear();
    l.securing = rule.secure_time(draw).max(DT);
    Some(l.securing)
}

/// Deck-work pace of a unit's bow and stern room: the room crew's pace
/// (`crew::System::BowReload` / `SternReload`, 1.0 without a crew; 0 = too few men), 0
/// while its tubes' health is below [`stores::DECK_WORK_MIN_HEALTH`] or the boat is rigged
/// for silent running.
pub(super) fn deck_paces(state: &SimState, unit: UnitId) -> [f64; 2] {
    use crate::crew::{self, System};
    use crate::damage::BoatSystem;
    if state.sensors.acoustic.silent_running(unit) {
        return [0.0; 2];
    }
    let pace = |room: System, tubes: BoatSystem| {
        if state.damage.system_health(unit, tubes) < stores::DECK_WORK_MIN_HEALTH {
            0.0
        } else {
            crew::reload_speed(state, unit, room)
        }
    };
    [
        pace(System::BowReload, BoatSystem::BowTubes),
        pace(System::SternReload, BoatSystem::SternTubes),
    ]
}

/// Reload rate of a unit's bow and stern room: crew efficiency of the room
/// (`crew::System::BowReload` / `SternReload`, 1.0 without a crew; 0 = no reload) × the
/// tubes' health (`damage::BoatSystem::BowTubes` / `SternTubes`); 0 while rigged for
/// silent running.
pub fn reload_rates(state: &SimState, unit: UnitId) -> [f64; 2] {
    use crate::crew::{self, System};
    use crate::damage::BoatSystem;
    // Rigged for silent running the noisy work stops: no reloads (the stock manual, p. 29).
    if state.sensors.acoustic.silent_running(unit) {
        return [0.0; 2];
    }
    // A data set may stop reloads near the surface in a storm (`tuning::StormReload`).
    if let Some(storm) = state.tuning.storm_reload {
        let wind = state.sea.sea_state().map_or(0.0, |s| s.wind.speed);
        if !storm.allows(wind, state.bodies[unit.index()].depth()) {
            return [0.0; 2];
        }
    }
    [
        crew::reload_speed(state, unit, System::BowReload)
            * state.damage.system_health(unit, BoatSystem::BowTubes),
        crew::reload_speed(state, unit, System::SternReload)
            * state.damage.system_health(unit, BoatSystem::SternTubes),
    ]
}
