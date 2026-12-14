//! Torpedo transfers from the deck stores and the reload rates (part of [`super`]).

use super::*;

/// Factor of the reload and transfer times with `RealisticReload` on: the data's times are
/// the fresh-crew times with it off (`load_time` x 60 s: the stock medium boat's 1.32 is 79 s;
/// a Normal crew, 2/3 as fast, takes the observed 120 s); with it on they take 6 times as
/// long (8 min fresh, 12 Normal, 24 Minimal; the transfer 6.6 -> 40 min). Fitted to the
/// observer's figures from play, 2026-12-12, and the observation (`notes/observed/combat/sinking.md`).
pub const REALISTIC_RELOAD_FACTOR: f64 = 6.0;

/// GUESS: the highest significant wave height (m) at which torpedoes are moved from the deck
/// containers (the observer, from play: possible in calm water only).
pub const TRANSFER_MAX_WAVE_HEIGHT: f64 = 1.0;

/// Why a deck transfer cannot start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferRefusal {
    /// The unit has no torpedo system.
    NoLauncher,
    /// The boat is not surfaced.
    NotSurfaced,
    /// The sea is too rough ([`TRANSFER_MAX_WAVE_HEIGHT`]).
    RoughSea,
    /// No torpedo in that deck group.
    NoExternal,
    /// A transfer is already under way, or the tube is at work.
    Busy,
    /// An enemy is near ([`DECK_WORK_ENEMY_RANGE`]): nobody works on deck.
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
    /// Not a move the crew makes (a tube straight to a deck container and back, or deck
    /// containers among themselves).
    NotAllowed,
}

/// Whether deck work (a transfer) may run now: the boat surfaced, a reasonable sea, no
/// enemy near ([`stores::deck_work_allowed`]).
pub(super) fn transfer_allowed(state: &SimState, unit: UnitId) -> Result<(), TransferRefusal> {
    stores::deck_work_allowed(state, unit)
}

/// Starts moving the first torpedo of the bow (`stern` false) or stern deck group into its
/// room's reserve. Takes the transfer time (the data's `xfer_time` on the reload scale, see
/// [`load::RELOAD_SECONDS_PER_UNIT`]), needs a free place in the room, runs only while deck work
/// is allowed ([`stores::deck_work_allowed`]: surfaced, a reasonable sea, no enemy near; it
/// pauses otherwise) and at the normal rate *(guess: no crew effect yet)*. The weapons page
/// moves a chosen torpedo with [`move_torpedo`].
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
    if l.transfer.is_some() || l.securing > 0.0 {
        return Err(TransferRefusal::Busy);
    }
    if l.deck(stern).iter().all(Option::is_none) {
        return Err(TransferRefusal::NoExternal);
    }
    if l.free_places(stern) == 0 {
        return Err(TransferRefusal::NoRoom);
    }
    let kind = l
        .deck(stern)
        .iter_mut()
        .find_map(Option::take)
        .ok_or(TransferRefusal::NoExternal)?;
    l.transfer = Some(stores::Transfer {
        stern,
        kind,
        left: l.transfer_time(realistic),
        outward: false,
    });
    Ok(())
}

/// Reload work (s) treated as finished (rounding of the per-tick steps).
pub(super) const RELOAD_EPSILON: f64 = 1e-9;

/// An alarm breaks off a deck transfer under a data set's rules
/// (`tuning::ExternalReload`): the torpedo goes back where it came from and the crew needs
/// the drawn securing time before the boat may dive. Returns the seconds left to secure
/// (`None`: no such rule, or nothing on deck to secure).
pub(crate) fn interrupt_transfer(state: &mut SimState, unit: UnitId) -> Option<f64> {
    let rule = state.tuning.external_reload?;
    let draw = roll(state.seed ^ 0x5EC0_0000, state.tick.0, unit);
    let l = state.weapons.launchers.get_mut(unit.index())?.as_mut()?;
    if l.securing > 0.0 {
        return Some(l.securing);
    }
    let tr = l.transfer.take()?;
    let back = if tr.outward {
        l.room(tr.stern)
    } else {
        l.deck(tr.stern)
    };
    if !stores::put_first_free(back, tr.kind) {
        stores::put_first_free(l.room(tr.stern), tr.kind);
    }
    l.securing = rule.secure_time(draw).max(DT);
    Some(l.securing)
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
