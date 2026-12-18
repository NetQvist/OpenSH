//! The weapons page's orders (`Command::Weapons`): the "Auto Loading" switch and moving
//! torpedoes between tubes, the rooms' stores and the deck containers. Rules and sources:
//! `documentation/simulation/weapons.md`, "Weapons", "Stores and moves".
//!
//! Each store is a row of places (`Basic.cfg` counts; the bow room's `ForeResExtra`
//! places last). A tube reloaded by itself takes the torpedo in the last filled place of
//! its room's store; a torpedo taken out of a tube goes to the first free place (observed
//! by an agent playing the original stock game, 2026-12-12).
//!
//! At sea: within a room anything (store → tube, tube → store, tube → tube take one
//! reload time in the room's queue; store places are rearranged at once), also submerged;
//! the bow and stern rooms never exchange; deck containers ↔ their own room's store only
//! surfaced, in a reasonable sea and with no enemy near, one torpedo at a time taking the
//! data's transfer time (the observer, 2026-12-12, from play). In port everything is allowed
//! and immediate.

use crate::command::Order;
use crate::event::{SimEvent, SimEventKind};
use crate::physics::SubmarineParams;
use crate::sensors::acoustic::hostile;
use crate::state::{SimState, UnitId, UnitKind};

use super::{Launcher, TRANSFER_MAX_WAVE_HEIGHT, TransferRefusal};

/// GUESS: an enemy (ship, aircraft or surfaced boat) the boat holds within this range (m)
/// stops deck work: nobody brings a torpedo up through the hatches with the enemy about
/// (the observer, 2026-12-12: "no enemy close by"; the distance is ours).
pub const DECK_WORK_ENEMY_RANGE: f64 = 10_000.0;

/// A store of the weapons page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Store {
    /// A tube (index: bow tubes first, then stern tubes).
    Tube,
    /// The bow room's store (reserve places, then the extra places).
    ForeReserve,
    /// The stern room's store.
    AftReserve,
    /// The bow group of deck containers.
    ForeExternal,
    /// The stern group of deck containers.
    AftExternal,
}

impl Store {
    /// Whether the store belongs to the stern end (for a tube: decided by the tube).
    fn stern(self) -> bool {
        matches!(self, Store::AftReserve | Store::AftExternal)
    }

    fn is_deck(self) -> bool {
        matches!(self, Store::ForeExternal | Store::AftExternal)
    }
}

/// One place of a store (for [`Store::Tube`]: the tube index).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StorePlace {
    /// Which store.
    pub store: Store,
    /// Place in it (0-based).
    pub index: u8,
}

impl StorePlace {
    /// A place.
    pub fn new(store: Store, index: u8) -> Self {
        Self { store, index }
    }
}

/// A weapons-page order (`Command::Weapons`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponsCommand {
    /// The "Auto Loading" tick.
    AutoLoading(bool),
    /// Drag a torpedo from one place to another; a refusal is reported as
    /// `SimEventKind::TorpedoMoveRefused`.
    Move {
        /// Place dragged from.
        from: StorePlace,
        /// Place dropped on.
        to: StorePlace,
    },
    /// Open (`Q`) or close (`W`) a tube's outer door ([`super::DOOR_SECONDS`]).
    TubeDoor {
        /// Tube index.
        tube: u8,
        /// Open it (else close it).
        open: bool,
    },
}

/// A torpedo moving between a deck group and its room's store.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Transfer {
    /// The stern group and room.
    pub stern: bool,
    /// The torpedo (index into kinds).
    pub kind: usize,
    /// Work left (s).
    pub left: f64,
    /// From the room up to the deck (else down into the room).
    pub outward: bool,
}

impl Transfer {
    pub(super) fn view(&self) -> TransferView {
        TransferView {
            stern: self.stern,
            outward: self.outward,
            seconds_left: self.left,
        }
    }
}

/// A transfer as the weapons page shows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransferView {
    /// The stern group and room.
    pub stern: bool,
    /// From the room up to the deck.
    pub outward: bool,
    /// Seconds left (the work pauses while deck work is not allowed).
    pub seconds_left: f64,
}

/// A store's places from a loadout list, padded with empty places to `capacity`.
pub(super) fn places(load: &[usize], capacity: usize) -> Vec<Option<usize>> {
    let mut v: Vec<Option<usize>> = load.iter().copied().map(Some).collect();
    v.resize(capacity.max(load.len()), None);
    v
}

/// Puts `kind` into the first free place; false if the store is full.
pub(super) fn put_first_free(store: &mut [Option<usize>], kind: usize) -> bool {
    match store.iter_mut().find(|p| p.is_none()) {
        Some(p) => {
            *p = Some(kind);
            true
        }
        None => false,
    }
}

impl Launcher {
    /// A room's store.
    pub(super) fn room(&mut self, stern: bool) -> &mut Vec<Option<usize>> {
        if stern {
            &mut self.aft_reserve
        } else {
            &mut self.fore_reserve
        }
    }

    /// A deck group.
    pub(super) fn deck(&mut self, stern: bool) -> &mut Vec<Option<usize>> {
        if stern {
            &mut self.aft_external
        } else {
            &mut self.fore_external
        }
    }

    /// Takes the torpedo from the last filled place of a room's store.
    pub(super) fn take_last(&mut self, stern: bool) -> Option<usize> {
        self.room(stern).iter_mut().rev().find_map(Option::take)
    }

    /// Free places of a room's store not yet promised to a torpedo on its way there.
    pub(super) fn free_places(&mut self, stern: bool) -> usize {
        let coming = self
            .tubes
            .iter()
            .filter(|t| t.stern == stern && t.unloading && t.reloading.is_some())
            .count()
            + usize::from(
                self.transfer
                    .is_some_and(|tr| tr.stern == stern && !tr.outward),
            );
        let free = self.room(stern).iter().filter(|p| p.is_none()).count();
        free.saturating_sub(coming)
    }

    /// Lands a finished transfer in the first free place of its destination.
    pub(super) fn finish_transfer(&mut self, tr: Transfer) {
        let to = if tr.outward {
            self.deck(tr.stern)
        } else {
            self.room(tr.stern)
        };
        if !put_first_free(to, tr.kind) {
            tracing::warn!("transfer finished without a free place; torpedo kept below");
            put_first_free(self.room(tr.stern), tr.kind);
        }
    }

    /// The places of a store (tubes excluded).
    fn store(&mut self, store: Store) -> &mut Vec<Option<usize>> {
        match store {
            Store::ForeReserve | Store::Tube => &mut self.fore_reserve,
            Store::AftReserve => &mut self.aft_reserve,
            Store::ForeExternal => &mut self.fore_external,
            Store::AftExternal => &mut self.aft_external,
        }
    }

    /// The end (stern or bow) of a place, if it exists.
    fn end_of(&self, p: StorePlace) -> Option<bool> {
        let i = usize::from(p.index);
        match p.store {
            Store::Tube => self.tubes.get(i).map(|t| t.stern),
            s => {
                let len = match s {
                    Store::ForeReserve => self.fore_reserve.len(),
                    Store::AftReserve => self.aft_reserve.len(),
                    Store::ForeExternal => self.fore_external.len(),
                    _ => self.aft_external.len(),
                };
                (i < len).then_some(s.stern())
            }
        }
    }

    /// In port: every move, at once.
    fn move_in_port(&mut self, from: StorePlace, to: StorePlace) -> Result<(), TransferRefusal> {
        let (fi, ti) = (usize::from(from.index), usize::from(to.index));
        match (from.store, to.store) {
            (Store::Tube, Store::Tube) => {
                let k = self.tubes[fi].loaded.ok_or(TransferRefusal::Empty)?;
                if self.tubes[ti].loaded.is_some() || self.tubes[ti].reloading.is_some() {
                    return Err(TransferRefusal::Occupied);
                }
                self.tubes[ti].loaded_on = self.tubes[fi].loaded_on;
                self.tubes[fi].loaded = None;
                self.tubes[ti].loaded = Some(k);
            }
            (Store::Tube, s) => {
                let k = self.tubes[fi].loaded.ok_or(TransferRefusal::Empty)?;
                let places = self.store(s);
                if places[ti].is_none() {
                    places[ti] = Some(k);
                } else if !put_first_free(places, k) {
                    return Err(TransferRefusal::NoRoom);
                }
                self.tubes[fi].loaded = None;
            }
            (s, Store::Tube) => {
                let t = &self.tubes[ti];
                if t.loaded.is_some() || t.reloading.is_some() {
                    return Err(TransferRefusal::Occupied);
                }
                let k = self.store(s)[fi].take().ok_or(TransferRefusal::Empty)?;
                self.tubes[ti].loaded = Some(k);
                self.tubes[ti].loaded_on = 0;
            }
            (a, b) => {
                let k = self.store(a)[fi].take().ok_or(TransferRefusal::Empty)?;
                let other = self.store(b)[ti].replace(k);
                // An occupied place swaps with the one dragged from.
                self.store(a)[fi] = other;
            }
        }
        Ok(())
    }
}

/// Whether deck work may run now: the boat surfaced, the sea within the boat's storm
/// limit (`guns::deck_too_rough`; without the data a significant wave height ≤
/// [`TRANSFER_MAX_WAVE_HEIGHT`]) and no enemy near ([`DECK_WORK_ENEMY_RANGE`]); under a
/// data set's deck-reload rule (`tuning::ExternalReload`) also no faster than Ahead Slow.
pub fn deck_work_allowed(state: &SimState, unit: UnitId) -> Result<(), TransferRefusal> {
    if !SubmarineParams::surfaced(&state.bodies[unit.index()]) {
        return Err(TransferRefusal::NotSurfaced);
    }
    let rough = crate::guns::deck_too_rough(state, unit)
        .unwrap_or_else(|| state.sea.significant_height() > TRANSFER_MAX_WAVE_HEIGHT);
    if rough {
        return Err(TransferRefusal::RoughSea);
    }
    if enemy_near(state, unit) {
        return Err(TransferRefusal::EnemyNear);
    }
    if state.tuning.external_reload.is_some_and(|r| r.slow_only) && faster_than_slow(state, unit) {
        return Err(TransferRefusal::TooFast);
    }
    Ok(())
}

/// The telegraph (or the step nearest an ordered speed) stands above Ahead Slow, ahead or
/// astern.
fn faster_than_slow(state: &SimState, unit: UnitId) -> bool {
    use crate::command::EngineOrder as E;
    !matches!(
        state.physics.helm(unit).telegraph,
        E::Stop | E::Slow | E::SlowAstern
    )
}

/// A hostile ship, aircraft or surfaced boat the unit holds within
/// [`DECK_WORK_ENEMY_RANGE`].
fn enemy_near(state: &SimState, unit: UnitId) -> bool {
    let me = state.bodies[unit.index()].position;
    let side = state.units[unit.index()].side;
    state.live_ids().any(|t| {
        let u = &state.units[t.index()];
        let kind_ok = match u.kind {
            UnitKind::Ship | UnitKind::Aircraft => true,
            UnitKind::Submarine => crate::guns::surfaced_boat(state, t),
            UnitKind::Torpedo => false,
        };
        let d = state.bodies[t.index()].position - me;
        t != unit
            && u.alive
            && kind_ok
            && hostile(side, u.side)
            && state.sensors.holds(unit, t)
            && (d.x * d.x + d.z * d.z).sqrt() <= DECK_WORK_ENEMY_RANGE
    })
}

/// Sets the "Auto Loading" switch; switched on, empty tubes start reloading from their
/// room's store at once.
pub fn set_auto_loading(state: &mut SimState, unit: UnitId, on: bool) {
    let realistic = state.realism.realistic_reload;
    let Some(Some(l)) = state.weapons.launchers.get_mut(unit.index()) else {
        return;
    };
    l.auto_loading = on;
    if on {
        for i in 0..l.tubes.len() {
            l.start_reload(i, realistic);
        }
    }
}

/// Marks a boat in port (moves allowed and immediate) or at sea.
pub fn set_in_port(state: &mut SimState, unit: UnitId, in_port: bool) {
    if let Some(Some(l)) = state.weapons.launchers.get_mut(unit.index()) {
        l.in_port = in_port;
    }
}

/// Moves a torpedo as a drag on the weapons page does (rules: module docs).
pub fn move_torpedo(
    state: &mut SimState,
    unit: UnitId,
    from: StorePlace,
    to: StorePlace,
) -> Result<(), TransferRefusal> {
    let realistic = state.realism.realistic_reload;
    let deck = if from.store.is_deck() || to.store.is_deck() {
        Some(deck_work_allowed(state, unit))
    } else {
        None
    };
    let Some(Some(l)) = state.weapons.launchers.get_mut(unit.index()) else {
        return Err(TransferRefusal::NoLauncher);
    };
    let (Some(from_end), Some(to_end)) = (l.end_of(from), l.end_of(to)) else {
        return Err(TransferRefusal::NotAllowed);
    };
    if from == to {
        return Ok(());
    }
    if l.in_port {
        return l.move_in_port(from, to);
    }
    if from_end != to_end {
        return Err(TransferRefusal::OtherRoom);
    }
    let stern = from_end;
    let (fi, ti) = (usize::from(from.index), usize::from(to.index));
    let idle = |l: &Launcher, i: usize| l.tubes[i].reloading.is_none();
    match (from.store, to.store) {
        (Store::Tube, Store::Tube) => {
            if !idle(l, fi) {
                return Err(TransferRefusal::Busy);
            }
            let k = l.tubes[fi].loaded.ok_or(TransferRefusal::Empty)?;
            if l.tubes[ti].loaded.is_some() || !idle(l, ti) {
                return Err(TransferRefusal::Occupied);
            }
            l.tubes[fi].loaded = None;
            l.begin_work(ti, k, false, realistic);
        }
        (Store::Tube, s) if !s.is_deck() => {
            if !idle(l, fi) {
                return Err(TransferRefusal::Busy);
            }
            let k = l.tubes[fi].loaded.ok_or(TransferRefusal::Empty)?;
            if l.free_places(stern) == 0 {
                return Err(TransferRefusal::NoRoom);
            }
            l.tubes[fi].loaded = None;
            l.begin_work(fi, k, true, realistic);
        }
        (s, Store::Tube) if !s.is_deck() => {
            if l.tubes[ti].loaded.is_some() || !idle(l, ti) {
                return Err(TransferRefusal::Occupied);
            }
            let k = l.room(stern)[fi].take().ok_or(TransferRefusal::Empty)?;
            l.begin_work(ti, k, false, realistic);
        }
        (a, b) if !a.is_deck() && !b.is_deck() => {
            // Rearranging the room's store: at once; an occupied place swaps.
            let room = l.room(stern);
            let k = room[fi].take().ok_or(TransferRefusal::Empty)?;
            room[fi] = room[ti].replace(k);
        }
        (a, b) if a.is_deck() && !b.is_deck() && b != Store::Tube => {
            deck.unwrap_or(Ok(()))?;
            if l.transfer.is_some() {
                return Err(TransferRefusal::Busy);
            }
            if l.free_places(stern) == 0 {
                return Err(TransferRefusal::NoRoom);
            }
            let k = l.deck(stern)[fi].take().ok_or(TransferRefusal::Empty)?;
            l.transfer = Some(Transfer {
                stern,
                kind: k,
                left: l.transfer_time(realistic),
                outward: false,
            });
        }
        (a, b) if !a.is_deck() && a != Store::Tube && b.is_deck() => {
            deck.unwrap_or(Ok(()))?;
            if l.transfer.is_some() {
                return Err(TransferRefusal::Busy);
            }
            if l.deck(stern).iter().all(Option::is_some) {
                return Err(TransferRefusal::NoRoom);
            }
            let k = l.room(stern)[fi].take().ok_or(TransferRefusal::Empty)?;
            l.transfer = Some(Transfer {
                stern,
                kind: k,
                left: l.transfer_time(realistic),
                outward: true,
            });
        }
        _ => return Err(TransferRefusal::NotAllowed),
    }
    Ok(())
}

/// Carries out a weapons-page order; a refused move emits
/// [`SimEventKind::TorpedoMoveRefused`].
pub fn apply_command(
    state: &mut SimState,
    unit: UnitId,
    command: WeaponsCommand,
    events: &mut Vec<SimEvent>,
) {
    match command {
        WeaponsCommand::AutoLoading(on) => set_auto_loading(state, unit, on),
        WeaponsCommand::TubeDoor { tube, open } => {
            super::order_door(state, unit, tube, open, events)
        }
        WeaponsCommand::Move { from, to } => {
            if let Err(reason) = move_torpedo(state, unit, from, to) {
                tracing::debug!(?unit, ?from, ?to, ?reason, "torpedo move refused");
                events.push(SimEvent {
                    tick: state.tick,
                    kind: SimEventKind::TorpedoMoveRefused { unit, reason },
                });
            }
        }
    }
}

/// The order as an [`Order`] (scripts and the game).
pub fn order(unit: UnitId, command: WeaponsCommand) -> Order {
    Order {
        unit,
        command: crate::command::Command::Weapons(command),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_pad_and_fill() {
        let mut v = places(&[3, 4], 4);
        assert_eq!(v, vec![Some(3), Some(4), None, None]);
        assert!(put_first_free(&mut v, 7));
        assert_eq!(v[2], Some(7));
        v[0] = None;
        assert!(put_first_free(&mut v, 8));
        assert_eq!(v[0], Some(8));
    }
}
