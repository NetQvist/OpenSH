//! The weapons page's orders (`Command::Weapons`): the "Auto Loading" switch and moving
//! torpedoes between tubes, the rooms' stores and the deck containers. Rules and sources:
//! `documentation/simulation/weapons/torpedo-room.md`, "Weapons", "Stores and moves".
//!
//! Each store is a row of places (`Basic.cfg` counts; the bow room's `ForeResExtra`
//! places last). A tube reloaded by itself takes the torpedo in the last filled place of
//! its room's store; a torpedo taken out of a tube goes to the first free place (observed
//! by an agent playing the original stock game, 2026-12-12).
//!
//! At sea, also submerged: store → tube and tube → store take one reload time in the
//! room's queue, and only with the tube's outer door shut (not ordered open). A torpedo
//! never goes straight from one tube into another, and the bow and stern rooms never
//! exchange.
//!
//! Restowing (a torpedo dragged to another place of its room's store) is room work too:
//! the room's tube load time at the pace of its tube work ([`super::reload_rates`]), and
//! only while none of its tubes is being loaded or unloaded. A drop on a filled place
//! swaps the two torpedoes in that one work time. Both stay where they are until the work
//! is done, and both places are taken meanwhile (no reload takes from them, nothing is put
//! into them, no other order touches them). Orders queue up per room, the one nearest done
//! works; only finishing ends one (diving, silent running or an alarm merely hold it).
//!
//! Deck containers: a drag from a container onto its own room's store orders the torpedo
//! down (surfaced only). Orders queue up, each container once; the bow and stern ends work
//! at the same time, each on the order nearest done, and only while no tube of that room
//! is being loaded or unloaded. The work takes the data's transfer time at the room crew's
//! pace and stops while the room's tubes are badly damaged. The torpedo stays in its
//! container until the work is done and then goes to the first free place of the room;
//! with none free it stays on deck. Diving drops every order (the work done is lost, the
//! torpedoes stay on deck). The packs add their weather rule, the telegraph cap and the
//! crash-dive alarm (`tuning::ExternalReload`). Nothing goes from a room up into a deck
//! container at sea.
//! A room busy restowing brings nothing down until it is done.
//! In port everything is allowed and immediate (restowing under way is finished at once).

use crate::command::Order;
use crate::event::{SimEvent, SimEventKind};
use crate::fidelity::Switch;
use crate::physics::SubmarineParams;
use crate::sensors::acoustic::hostile;
use crate::state::{SimState, UnitId, UnitKind};
use crate::time::DT;
use crate::tunables::Tunable;

use super::{Launcher, TRANSFER_MAX_WAVE_HEIGHT, TransferRefusal};

/// GUESS: with OpenSH's extra `deck_work_enemy_watch` (off in Faithful) and the packs'
/// deck-reload rule (`tuning::ExternalReload`), an enemy (ship, aircraft or surfaced boat)
/// the boat holds within this range (m) is an alarm that stops deck work: nobody brings a
/// torpedo up through the hatches with the enemy about (the distance is ours; tunable
/// `weapons.deck_work_enemy_range`). Without the extra nothing breaks the work off when an
/// enemy comes near.
pub const DECK_WORK_ENEMY_RANGE: f64 = 10_000.0;

/// *Reference*: under the packs' rule a transfer whose work left is at most this share of
/// its whole time when the weather turns is finished at once; any other is held (its work
/// done kept) until the weather allows deck work again.
pub const DECK_WORK_NEARLY_DONE: f64 = 0.25;

/// Health of a room's tubes (0..1) below which its crew brings nothing down from the deck.
pub const DECK_WORK_MIN_HEALTH: f64 = 0.5;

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

/// A torpedo ordered down from a deck container into its room's store. The torpedo stays
/// in the container until the work is done.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct DeckOrder {
    /// The stern group and room.
    pub stern: bool,
    /// The container (place in its deck group).
    pub place: u8,
    /// Work left (s at the data's pace).
    pub left: f64,
    /// The whole work (s at the data's pace): an order whose work left is still this has
    /// not begun.
    pub total: f64,
}

impl DeckOrder {
    /// The work has begun.
    fn started(&self) -> bool {
        self.left < self.total - super::RELOAD_EPSILON
    }
}

/// A transfer as older saves kept it: the torpedo already out of its container (read
/// only, see [`Launcher::adopt_old_transfer`]).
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
    /// The deck container the torpedo came out of, if known.
    #[serde(default)]
    pub place: Option<u8>,
    /// The transfer's whole time (s; 0 unknown).
    #[serde(default)]
    pub total: f64,
}

/// A deck order as the weapons page shows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransferView {
    /// The stern group and room.
    pub stern: bool,
    /// From the room up to the deck (never at sea: kept for the readers of older views).
    pub outward: bool,
    /// Work left in seconds at the data's pace ([`super::StoresView::crew_pace`] scales
    /// it; the work pauses while deck work is not allowed).
    pub seconds_left: f64,
    /// The whole work in seconds at the data's pace.
    pub total: f64,
    /// The deck container the torpedo is in.
    pub place: Option<u8>,
    /// `[TORPEDO_TYPEn]` index of the torpedo moved.
    pub type_index: Option<i32>,
    /// The work has begun (else it waits for its turn, the room or the weather).
    pub started: bool,
}

impl TransferView {
    /// Share of the work done, 0..=1.
    pub fn done(&self) -> f64 {
        if self.total > 0.0 {
            (1.0 - self.seconds_left / self.total).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

/// A torpedo being restowed: carried from one place of its room's store to another, the
/// torpedo at the place dropped on (if any) going the other way. Both stay in their places
/// until the work is done.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Restow {
    /// The stern room (else the bow room).
    pub stern: bool,
    /// Place dragged from.
    pub from: u8,
    /// Place dropped on.
    pub to: u8,
    /// Work left (s at the data's pace).
    pub left: f64,
    /// The whole work (s at the data's pace).
    pub total: f64,
}

impl Restow {
    /// The work has begun.
    fn started(&self) -> bool {
        self.left < self.total - super::RELOAD_EPSILON
    }

    /// Whether `place` of the room `stern` is one of its two places.
    fn holds(&self, stern: bool, place: usize) -> bool {
        self.stern == stern && (usize::from(self.from) == place || usize::from(self.to) == place)
    }
}

/// A restow as the weapons page shows it: both places show the work.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RestowView {
    /// The stern room (else the bow room).
    pub stern: bool,
    /// Place dragged from.
    pub from: u8,
    /// Place dropped on.
    pub to: u8,
    /// `[TORPEDO_TYPEn]` index of the torpedo going from `from` to `to`.
    pub from_type: Option<i32>,
    /// `[TORPEDO_TYPEn]` index of the torpedo going the other way (`None`: the place
    /// dropped on was empty, `from` ends up empty).
    pub to_type: Option<i32>,
    /// Work left in seconds at the data's pace ([`super::StoresView::room_pace`] scales it).
    pub seconds_left: f64,
    /// The whole work in seconds at the data's pace.
    pub total: f64,
    /// The work has begun (else it waits for its turn or for the room's tubes).
    pub started: bool,
}

impl RestowView {
    /// Share of the work done, 0..=1.
    pub fn done(&self) -> f64 {
        if self.total > 0.0 {
            (1.0 - self.seconds_left / self.total).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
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

    /// A room's store, read only.
    fn room_places(&self, stern: bool) -> &[Option<usize>] {
        if stern {
            &self.aft_reserve
        } else {
            &self.fore_reserve
        }
    }

    /// Whether a place of a room's store is being restowed.
    pub(super) fn restowing(&self, stern: bool, place: usize) -> bool {
        self.restows.iter().any(|r| r.holds(stern, place))
    }

    /// Takes the torpedo from the last filled place of a room's store (places being
    /// restowed are passed over).
    pub(super) fn take_last(&mut self, stern: bool) -> Option<usize> {
        let room = self.room_places(stern);
        let i = (0..room.len())
            .rev()
            .find(|&i| room[i].is_some() && !self.restowing(stern, i))?;
        self.room(stern)[i].take()
    }

    /// Puts a torpedo into the first free place of a room's store not being restowed; false
    /// if there is none.
    pub(super) fn put_in_room(&mut self, stern: bool, kind: usize) -> bool {
        let room = self.room_places(stern);
        let Some(i) = (0..room.len()).find(|&i| room[i].is_none() && !self.restowing(stern, i))
        else {
            return false;
        };
        self.room(stern)[i] = Some(kind);
        true
    }

    /// Free places of a room's store not yet promised to a torpedo coming out of a tube
    /// (deck orders promise nothing: one finding the room full stays on deck); a place
    /// being restowed is not free.
    pub(super) fn free_places(&mut self, stern: bool) -> usize {
        let coming = self
            .tubes
            .iter()
            .filter(|t| t.stern == stern && t.unloading && t.reloading.is_some())
            .count();
        let room = self.room_places(stern);
        let free = (0..room.len())
            .filter(|&i| room[i].is_none() && !self.restowing(stern, i))
            .count();
        free.saturating_sub(coming)
    }

    /// Orders a torpedo of a room's store to another place of it (a filled one: the two
    /// swap), at the room's tube load time.
    pub(super) fn order_restow(
        &mut self,
        stern: bool,
        from: u8,
        to: u8,
        realistic: bool,
    ) -> Result<(), TransferRefusal> {
        let (fi, ti) = (usize::from(from), usize::from(to));
        if self.restowing(stern, fi) || self.restowing(stern, ti) {
            return Err(TransferRefusal::Busy);
        }
        if self.room_places(stern)[fi].is_none() {
            return Err(TransferRefusal::Empty);
        }
        let total = self.tube_seconds(stern, realistic);
        self.restows.push(Restow {
            stern,
            from,
            to,
            left: total,
            total,
        });
        Ok(())
    }

    /// Ends a restow: the two places exchange what they hold.
    fn finish_restow(&mut self, r: Restow) {
        let room = self.room(r.stern);
        let (a, b) = (usize::from(r.from), usize::from(r.to));
        if a < room.len() && b < room.len() {
            room.swap(a, b);
        }
    }

    /// Finishes every restow at once (the boat comes into port).
    pub(super) fn finish_restows(&mut self) {
        for r in std::mem::take(&mut self.restows) {
            self.finish_restow(r);
        }
    }

    /// One tick of restowing at the rooms' tube-work `rates` (bow, stern): per room the
    /// order nearest done (ties: the older order) advances, unless a tube of that room is
    /// being loaded or unloaded. In port every restow is done at once.
    pub(super) fn tick_restows(&mut self, rates: [f64; 2]) {
        if self.in_port {
            self.finish_restows();
            return;
        }
        for stern in [false, true] {
            let rate = rates[usize::from(stern)];
            let room_busy = self
                .tubes
                .iter()
                .any(|t| t.stern == stern && t.reloading.is_some());
            if room_busy || rate <= 0.0 {
                continue;
            }
            let next = self
                .restows
                .iter()
                .enumerate()
                .filter(|(_, r)| r.stern == stern)
                .min_by(|(_, a), (_, b)| a.left.total_cmp(&b.left))
                .map(|(i, _)| i);
            let Some(i) = next else {
                continue;
            };
            self.restows[i].left -= DT * rate;
            if self.restows[i].left <= super::RELOAD_EPSILON {
                let done = self.restows.remove(i);
                self.finish_restow(done);
            }
        }
    }

    /// A restow as the weapons page shows it.
    pub(super) fn restow_view(&self, r: &Restow) -> RestowView {
        let room = self.room_places(r.stern);
        let ty = |p: u8| {
            room.get(usize::from(p))
                .copied()
                .flatten()
                .and_then(|k| self.kinds.get(k))
                .and_then(super::type_index)
        };
        RestowView {
            stern: r.stern,
            from: r.from,
            to: r.to,
            from_type: ty(r.from),
            to_type: ty(r.to),
            seconds_left: r.left,
            total: r.total,
            started: r.started(),
        }
    }

    /// The torpedo in a deck container.
    pub(super) fn on_deck(&self, stern: bool, place: u8) -> Option<usize> {
        let group = if stern {
            &self.aft_external
        } else {
            &self.fore_external
        };
        group.get(usize::from(place)).copied().flatten()
    }

    /// A deck order as the weapons page shows it.
    pub(super) fn order_view(&self, o: &DeckOrder) -> TransferView {
        TransferView {
            stern: o.stern,
            outward: false,
            seconds_left: o.left,
            total: o.total,
            place: Some(o.place),
            type_index: self
                .on_deck(o.stern, o.place)
                .and_then(|k| self.kinds.get(k))
                .and_then(super::type_index),
            started: o.started(),
        }
    }

    /// Orders the torpedo in a deck container down into its room (once per container).
    pub(super) fn order_down(
        &mut self,
        stern: bool,
        place: u8,
        realistic: bool,
    ) -> Result<(), TransferRefusal> {
        if self.securing > 0.0 {
            return Err(TransferRefusal::Busy);
        }
        if self.on_deck(stern, place).is_none() {
            return Err(TransferRefusal::Empty);
        }
        if self
            .deck_orders
            .iter()
            .any(|o| o.stern == stern && o.place == place)
        {
            return Ok(());
        }
        if self.free_places(stern) == 0 {
            return Err(TransferRefusal::NoRoom);
        }
        let total = self.transfer_time(realistic);
        self.deck_orders.push(DeckOrder {
            stern,
            place,
            left: total,
            total,
        });
        Ok(())
    }

    /// Ends a deck order: its torpedo goes from the container into the first free place
    /// of the room; with none free it stays in the container.
    fn finish_order(&mut self, o: DeckOrder) {
        let Some(k) = self.on_deck(o.stern, o.place) else {
            return;
        };
        if self.put_in_room(o.stern, k) {
            self.deck(o.stern)[usize::from(o.place)] = None;
        }
    }

    /// Turns a transfer of an older save back into a deck order: the torpedo returns to
    /// its container (or the first free one; else into the room at once), and the work
    /// done is kept.
    pub(super) fn adopt_old_transfer(&mut self, realistic: bool) {
        let Some(tr) = self.old_transfer.take() else {
            return;
        };
        if tr.outward {
            if !self.put_in_room(tr.stern, tr.kind) {
                put_first_free(self.deck(tr.stern), tr.kind);
            }
            return;
        }
        let deck = self.deck(tr.stern);
        let place = match tr.place.map(usize::from) {
            Some(p) if deck.get(p).is_some_and(Option::is_none) => Some(p),
            _ => deck.iter().position(Option::is_none),
        };
        let Some(place) = place else {
            self.put_in_room(tr.stern, tr.kind);
            return;
        };
        deck[place] = Some(tr.kind);
        let total = if tr.total > 0.0 {
            tr.total
        } else {
            self.transfer_time(realistic).max(tr.left)
        };
        self.deck_orders.push(DeckOrder {
            stern: tr.stern,
            place: place as u8,
            left: tr.left.clamp(0.0, total),
            total,
        });
    }

    /// One tick of deck work at the bow and stern rooms' paces: per end the order nearest
    /// done (ties: the lower container) advances, unless a tube of that room is being
    /// loaded or unloaded or its store restowed. Orders whose container has been emptied
    /// are dropped.
    pub(super) fn tick_deck_work(&mut self, paces: [f64; 2]) {
        let orders = std::mem::take(&mut self.deck_orders);
        let mut kept: Vec<DeckOrder> = orders
            .into_iter()
            .filter(|o| self.on_deck(o.stern, o.place).is_some())
            .collect();
        for stern in [false, true] {
            let pace = paces[usize::from(stern)];
            let room_busy = self
                .tubes
                .iter()
                .any(|t| t.stern == stern && t.reloading.is_some())
                || self.restows.iter().any(|r| r.stern == stern);
            if room_busy || pace <= 0.0 {
                continue;
            }
            let next = kept
                .iter()
                .enumerate()
                .filter(|(_, o)| o.stern == stern)
                .min_by(|(_, a), (_, b)| a.left.total_cmp(&b.left).then(a.place.cmp(&b.place)))
                .map(|(i, _)| i);
            let Some(i) = next else {
                continue;
            };
            kept[i].left -= DT * pace;
            if kept[i].left <= super::RELOAD_EPSILON {
                let done = kept.remove(i);
                self.finish_order(done);
            }
        }
        self.deck_orders = kept;
    }

    /// The weather is too bad for deck work under the packs' rule
    /// ([`DECK_WORK_NEARLY_DONE`]): a transfer nearly done is finished at once, any other
    /// is held as it stands (the work done is kept; it does not advance meanwhile).
    pub(super) fn weather_turns(&mut self) {
        let orders = std::mem::take(&mut self.deck_orders);
        let mut kept = Vec::with_capacity(orders.len());
        for o in orders {
            if o.started() && o.left <= o.total * DECK_WORK_NEARLY_DONE {
                self.finish_order(o);
            } else {
                kept.push(o);
            }
        }
        self.deck_orders = kept;
    }

    /// Whether any torpedo is ordered down from the deck.
    pub(super) fn deck_work_ordered(&self) -> bool {
        !self.deck_orders.is_empty() || self.old_transfer.is_some()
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

/// Whether deck work may run now: the boat surfaced. Under a data set's deck-reload rule
/// (`tuning::ExternalReload`, the packs) also the weather within the boat's storm limit,
/// wind or rain (`guns::deck_too_rough`; without the data a significant wave height ≤
/// [`TRANSFER_MAX_WAVE_HEIGHT`]), and, with the extra `deck_work_enemy_watch`, no enemy
/// near ([`DECK_WORK_ENEMY_RANGE`]). Speed never stops the work: the telegraph is capped
/// instead (`physics::refuse_dives`).
pub fn deck_work_allowed(state: &SimState, unit: UnitId) -> Result<(), TransferRefusal> {
    if !SubmarineParams::surfaced(&state.bodies[unit.index()]) {
        return Err(TransferRefusal::NotSurfaced);
    }
    if state.tuning.external_reload.is_none() {
        return Ok(());
    }
    let rough = crate::guns::deck_too_rough(state, unit)
        .unwrap_or_else(|| state.sea.significant_height() > TRANSFER_MAX_WAVE_HEIGHT);
    if rough {
        return Err(TransferRefusal::RoughSea);
    }
    if state.fidelity.on(Switch::DeckWorkEnemyWatch) && enemy_near(state, unit) {
        return Err(TransferRefusal::EnemyNear);
    }
    Ok(())
}

/// A hostile ship, aircraft or surfaced boat the unit holds within
/// [`DECK_WORK_ENEMY_RANGE`] (tunable `weapons.deck_work_enemy_range`).
fn enemy_near(state: &SimState, unit: UnitId) -> bool {
    let range = state.tunables.get(Tunable::DeckWorkEnemyRange);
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
            && (d.x * d.x + d.z * d.z).sqrt() <= range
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

/// Marks a boat in port (moves allowed and immediate; restowing under way is finished at
/// once) or at sea.
pub fn set_in_port(state: &mut SimState, unit: UnitId, in_port: bool) {
    if let Some(Some(l)) = state.weapons.launchers.get_mut(unit.index()) {
        l.in_port = in_port;
        if in_port {
            l.finish_restows();
        }
    }
}

/// The stores as the weapons page shows them: [`super::WeaponsState::stores`] with the
/// bow and stern rooms' crew pace and working pace (the time a tube's work still takes is
/// its work left over the working pace; a crew pace of 0: the room has too few men) and
/// whether the sea holds the tube work under way.
pub fn view(state: &SimState, unit: UnitId) -> super::StoresView {
    use crate::crew::{System, reload_speed};
    let mut v = state.weapons.stores(unit);
    v.crew_pace = [
        reload_speed(state, unit, System::BowReload),
        reload_speed(state, unit, System::SternReload),
    ];
    v.room_pace = super::reload_rates(state, unit);
    v.room_damage = room_damage(state, unit);
    v.reload_held_by_sea = super::storm_holds_reload(state, unit)
        && (v.tube_work.iter().any(Option::is_some) || !v.restows.is_empty());
    v
}

/// Structure damage (share of hit points, 0..1) of the bow and stern torpedo rooms: the
/// compartments the rooms are in (0 for a unit without them).
pub fn room_damage(state: &SimState, unit: UnitId) -> [f64; 2] {
    use crate::crew::Compartment;
    [
        state.damage.location_damage(unit, Compartment::BowTorpedo),
        state
            .damage
            .location_damage(unit, Compartment::SternTorpedo),
    ]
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
    // The crew works a tube only with its outer door shut: a tube ordered open is neither
    // loaded nor unloaded.
    let door_open = |l: &Launcher, i: usize| l.tubes[i].door.open;
    match (from.store, to.store) {
        (Store::Tube, s) if !s.is_deck() && s != Store::Tube => {
            if !idle(l, fi) {
                return Err(TransferRefusal::Busy);
            }
            let k = l.tubes[fi].loaded.ok_or(TransferRefusal::Empty)?;
            if door_open(l, fi) {
                return Err(TransferRefusal::DoorOpen);
            }
            if l.free_places(stern) == 0 {
                return Err(TransferRefusal::NoRoom);
            }
            l.tubes[fi].loaded = None;
            l.begin_work(fi, k, true, realistic);
        }
        (s, Store::Tube) if !s.is_deck() && s != Store::Tube => {
            if l.tubes[ti].loaded.is_some() || !idle(l, ti) {
                return Err(TransferRefusal::Occupied);
            }
            if door_open(l, ti) {
                return Err(TransferRefusal::DoorOpen);
            }
            if l.restowing(stern, fi) {
                return Err(TransferRefusal::Busy);
            }
            let k = l.room(stern)[fi].take().ok_or(TransferRefusal::Empty)?;
            l.begin_work(ti, k, false, realistic);
        }
        (a, b) if !a.is_deck() && !b.is_deck() && a != Store::Tube && b != Store::Tube => {
            // Restowing the room's store: room work of one tube load time; a filled place
            // swaps.
            l.order_restow(stern, from.index, to.index, realistic)?;
        }
        (a, b) if a.is_deck() && !b.is_deck() && b != Store::Tube => {
            deck.unwrap_or(Ok(()))?;
            l.order_down(stern, from.index, realistic)?;
        }
        // At sea a torpedo goes from tube to tube only through the store, the crew only
        // brings torpedoes down from the deck: nothing goes back up into a container, and
        // the containers are not rearranged.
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
    use crate::state::UnitClass;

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

    /// A surfaced boat with two bow tubes (tube I empty, tube II loaded), three bow store
    /// places (two torpedoes) and a deck container each end (the bow one full).
    fn boat() -> (SimState, UnitId) {
        use crate::physics::SubmarineParams;
        use crate::state::{Body, ClassParams, Side};
        use crate::weapons::{EJECT_SECONDS, StoreSlots, SubmarineFit, TorpedoParams};
        let mut state = SimState::new(7);
        let torpedo = UnitClass {
            name: "A".into(),
            model: "torpedo.dat".into(),
            params: ClassParams::Torpedo(TorpedoParams {
                type_index: 2,
                ..TorpedoParams::default()
            }),
        };
        state.weapons.register_fit(
            "TestBoat",
            SubmarineFit {
                unit: "boat".into(),
                class_name: "TestBoat".into(),
                fore_tubes: 2,
                aft_tubes: 0,
                kinds: vec![torpedo],
                tubes: vec![None, Some(0)],
                fore_reserve: vec![0, 0],
                aft_reserve: vec![],
                fore_external: vec![0],
                aft_external: vec![],
                fore_reload_seconds: 120.0,
                aft_reload_seconds: 120.0,
                transfer_seconds: 396.0,
                eject_seconds: EJECT_SECONDS,
                salvos: Vec::new(),
                slots: StoreSlots {
                    fore_intern: 3,
                    fore_external: 1,
                    aft_external: 1,
                    ..Default::default()
                },
            },
        );
        let class = state.add_class(UnitClass {
            name: "TestBoat".into(),
            model: "boat.dat".into(),
            params: ClassParams::Submarine(SubmarineParams::default()),
        });
        let boat = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            class,
            true,
            Body::default(),
        );
        set_auto_loading(&mut state, boat, false);
        (state, boat)
    }

    #[test]
    fn nothing_goes_up_into_a_deck_container_at_sea() {
        let (mut state, boat) = boat();
        let room = StorePlace::new(Store::ForeReserve, 0);
        let deck = StorePlace::new(Store::ForeExternal, 0);
        // Empty the bow container in port (at once), then back at sea.
        set_in_port(&mut state, boat, true);
        let free = StorePlace::new(Store::ForeReserve, 2);
        assert_eq!(move_torpedo(&mut state, boat, deck, free), Ok(()));
        set_in_port(&mut state, boat, false);
        assert_eq!(state.weapons.stores(boat).fore_external, vec![None]);
        assert_eq!(
            move_torpedo(&mut state, boat, room, deck),
            Err(TransferRefusal::NotAllowed)
        );
        assert_eq!(state.weapons.stores(boat).fore_reserve[0], Some(2));
        assert!(state.weapons.stores(boat).transfers.is_empty());
        // In port the crew may stow it on deck.
        set_in_port(&mut state, boat, true);
        assert_eq!(move_torpedo(&mut state, boat, room, deck), Ok(()));
        assert_eq!(state.weapons.stores(boat).fore_external, vec![Some(2)]);
    }

    #[test]
    fn the_view_tells_the_work_on_tubes_and_containers() {
        let (mut state, boat) = boat();
        let v = view(&state, boat);
        assert_eq!(v.tube_work, vec![None, None]);
        assert_eq!(v.crew_pace, [1.0, 1.0], "no crew aboard: the data's pace");
        assert_eq!(v.room_pace, [1.0, 1.0]);
        // Store place 1 into tube I: queued until the room begins.
        let from = StorePlace::new(Store::ForeReserve, 1);
        let to = StorePlace::new(Store::Tube, 0);
        move_torpedo(&mut state, boat, from, to).unwrap();
        let w = view(&state, boat).tube_work[0].expect("loading");
        assert_eq!(w.type_index, Some(2));
        assert!(!w.unloading && !w.started);
        let mut events = Vec::new();
        for _ in 0..crate::time::TICKS_PER_SECOND * 10 {
            crate::step(&mut state, &[], &mut events);
        }
        let w = view(&state, boat).tube_work[0].expect("still loading");
        assert!(w.started && w.work_left < 120.0, "{w:?}");
        // The bow container's torpedo on its way down shows on its container.
        let up = StorePlace::new(Store::ForeExternal, 0);
        let down = StorePlace::new(Store::ForeReserve, 1);
        move_torpedo(&mut state, boat, up, down).unwrap();
        let t = view(&state, boat).transfer.expect("moving");
        assert_eq!(
            (t.place, t.type_index, t.started),
            (Some(0), Some(2), false)
        );
        assert_eq!(t.done(), 0.0);
        // The torpedo stays in its container until the work is done.
        assert_eq!(state.weapons.stores(boat).fore_external, vec![Some(2)]);
    }

    fn launcher(state: &mut SimState, boat: UnitId) -> &mut Launcher {
        state.weapons.launchers[boat.index()].as_mut().unwrap()
    }

    /// The fixture with three bow containers (two full) and an empty bow store place.
    fn deck_boat() -> (SimState, UnitId) {
        let (mut state, boat) = boat();
        let l = launcher(&mut state, boat);
        l.fore_external = vec![Some(0), None, Some(0)];
        (state, boat)
    }

    #[test]
    fn deck_orders_queue_and_the_one_nearest_done_runs() {
        let (mut state, boat) = deck_boat();
        let l = launcher(&mut state, boat);
        l.fore_reserve = vec![None, None, None];
        l.order_down(false, 2, false).unwrap();
        l.order_down(false, 0, false).unwrap();
        // Ordering a container twice changes nothing; an empty one is refused.
        l.order_down(false, 2, false).unwrap();
        assert_eq!(l.order_down(false, 1, false), Err(TransferRefusal::Empty));
        assert_eq!(l.deck_orders.len(), 2);
        // Both wait at the whole time: the lower container goes first.
        l.tick_deck_work([1.0, 1.0]);
        assert!(l.deck_orders[1].started() && !l.deck_orders[0].started());
        // At half pace (a tired crew) the work runs half as fast.
        let before = l.deck_orders[1].left;
        l.tick_deck_work([0.5, 1.0]);
        assert!((before - l.deck_orders[1].left - DT * 0.5).abs() < 1e-12);
        // No pace (too few men or wrecked tubes): nothing moves.
        l.tick_deck_work([0.0, 1.0]);
        assert!((before - l.deck_orders[1].left - DT * 0.5).abs() < 1e-12);
        // Done: into the first free place; the container empties, the next order runs.
        l.deck_orders[1].left = DT * 0.5;
        l.tick_deck_work([1.0, 1.0]);
        assert_eq!(l.fore_external, vec![None, None, Some(0)]);
        assert_eq!(l.fore_reserve, vec![Some(0), None, None]);
        assert_eq!(l.deck_orders.len(), 1);
        l.tick_deck_work([1.0, 1.0]);
        assert!(l.deck_orders[0].started());
    }

    #[test]
    fn deck_work_waits_while_the_room_works_on_a_tube() {
        let (mut state, boat) = deck_boat();
        let l = launcher(&mut state, boat);
        l.order_down(false, 0, false).unwrap();
        l.begin_work(0, 0, false, false);
        l.tick_deck_work([1.0, 1.0]);
        assert!(!l.deck_orders[0].started(), "the room loads tube I first");
        l.tubes[0].reloading = None;
        l.tick_deck_work([1.0, 1.0]);
        assert!(l.deck_orders[0].started());
    }

    #[test]
    fn a_torpedo_finding_the_room_full_stays_on_deck() {
        let (mut state, boat) = deck_boat();
        let l = launcher(&mut state, boat);
        l.order_down(false, 0, false).unwrap();
        // The free place is taken meanwhile.
        l.fore_reserve = vec![Some(0), Some(0), Some(0)];
        l.deck_orders[0].left = DT * 0.5;
        l.tick_deck_work([1.0, 1.0]);
        assert!(l.deck_orders.is_empty());
        assert_eq!(l.fore_external, vec![Some(0), None, Some(0)]);
        // And no order is taken while the room is full.
        assert_eq!(l.order_down(false, 2, false), Err(TransferRefusal::NoRoom));
    }

    #[test]
    fn under_the_weather_rule_nearly_done_finishes_and_the_rest_is_held() {
        let (mut state, boat) = deck_boat();
        let l = launcher(&mut state, boat);
        l.fore_reserve = vec![None, None, None];
        l.order_down(false, 0, false).unwrap();
        l.order_down(false, 2, false).unwrap();
        let total = l.deck_orders[0].total;
        // A quarter left exactly: finished; half left: held with its work done kept.
        l.deck_orders[0].left = total * DECK_WORK_NEARLY_DONE;
        l.deck_orders[1].left = total * 0.5;
        l.weather_turns();
        assert_eq!(l.fore_external, vec![None, None, Some(0)]);
        assert_eq!(l.fore_reserve, vec![Some(0), None, None]);
        assert_eq!(l.deck_orders.len(), 1);
        assert_eq!(l.deck_orders[0].left, total * 0.5);
        // Still bad weather: nothing changes.
        l.weather_turns();
        assert_eq!(l.deck_orders[0].left, total * 0.5);
    }

    /// Ticks of restowing at `rates` until the room's last order is done (at most an hour).
    fn restow_ticks(l: &mut Launcher, rates: [f64; 2]) -> u32 {
        let mut n = 0;
        while !l.restows.is_empty() && n < 72_000 {
            l.tick_restows(rates);
            n += 1;
        }
        n
    }

    #[test]
    fn restowing_takes_the_rooms_load_time_at_the_crews_pace() {
        let (mut state, boat) = boat();
        let l = launcher(&mut state, boat);
        // The bow room's load time (120 s); the torpedo stays in place 0 meanwhile.
        l.order_restow(false, 0, 2, false).unwrap();
        assert_eq!(l.restows[0].total, 120.0);
        l.tick_restows([1.0, 1.0]);
        assert_eq!(l.fore_reserve, vec![Some(0), Some(0), None]);
        let ticks = 1 + restow_ticks(l, [1.0, 1.0]);
        assert_eq!(ticks, 120 * crate::time::TICKS_PER_SECOND);
        assert_eq!(l.fore_reserve, vec![None, Some(0), Some(0)]);
        // A room at half pace (a tired crew or damaged tubes) takes twice as long.
        l.order_restow(false, 2, 0, false).unwrap();
        let ticks = restow_ticks(l, [0.5, 1.0]);
        assert_eq!(ticks, 240 * crate::time::TICKS_PER_SECOND);
        assert_eq!(l.fore_reserve, vec![Some(0), Some(0), None]);
        // Realistic reloads: six times the time, like the tubes.
        l.order_restow(false, 0, 2, true).unwrap();
        assert_eq!(l.restows[0].total, l.tube_seconds(false, true));
        assert_eq!(l.restows[0].total, 720.0);
        // No pace (too few men, silent running): nothing moves, nothing is dropped.
        l.tick_restows([0.0, 1.0]);
        assert_eq!(l.restows[0].left, 720.0);
    }

    #[test]
    fn restowing_waits_while_the_room_works_a_tube_and_holds_deck_work() {
        let (mut state, boat) = deck_boat();
        let l = launcher(&mut state, boat);
        l.fore_reserve = vec![Some(0), None, None];
        l.order_restow(false, 0, 1, false).unwrap();
        l.begin_work(0, 0, false, false);
        l.tick_restows([1.0, 1.0]);
        assert!(!l.restows[0].started(), "the room loads tube I first");
        l.tubes[0].reloading = None;
        l.tick_restows([1.0, 1.0]);
        assert!(l.restows[0].started());
        // Deck work waits for the room's restowing; the stern room's does not.
        l.order_down(false, 0, false).unwrap();
        l.tick_deck_work([1.0, 1.0]);
        assert!(!l.deck_orders[0].started());
        restow_ticks(l, [1.0, 1.0]);
        l.tick_deck_work([1.0, 1.0]);
        assert!(l.deck_orders[0].started());
    }

    #[test]
    fn a_restow_onto_a_filled_place_swaps_both_in_one_work_time() {
        let (mut state, boat) = boat();
        let l = launcher(&mut state, boat);
        l.kinds.push(l.kinds[0].clone());
        l.fore_reserve = vec![Some(0), Some(1), None];
        l.order_restow(false, 0, 1, false).unwrap();
        let v = l.restow_view(&l.restows[0]);
        assert_eq!(
            (v.from_type, v.to_type, v.started),
            (Some(2), Some(2), false)
        );
        assert_eq!(v.done(), 0.0);
        let ticks = restow_ticks(l, [1.0, 1.0]);
        assert_eq!(ticks, 120 * crate::time::TICKS_PER_SECOND);
        assert_eq!(l.fore_reserve, vec![Some(1), Some(0), None]);
    }

    #[test]
    fn places_being_restowed_are_taken() {
        let (mut state, boat) = boat();
        let l = launcher(&mut state, boat);
        // Place 1 (the last filled) to the empty place 2.
        l.order_restow(false, 1, 2, false).unwrap();
        // Neither place takes another order; nothing goes into the empty one.
        assert_eq!(
            l.order_restow(false, 2, 0, false),
            Err(TransferRefusal::Busy)
        );
        assert_eq!(
            l.order_restow(false, 0, 1, false),
            Err(TransferRefusal::Busy)
        );
        assert_eq!(l.free_places(false), 0);
        assert!(!l.put_in_room(false, 0));
        // A reload takes the last torpedo not being moved.
        assert_eq!(l.take_last(false), Some(0));
        assert_eq!(l.fore_reserve, vec![None, Some(0), None]);
        assert_eq!(l.take_last(false), None);
        // Half done: the view tells it.
        l.tick_restows([1.0, 1.0]);
        l.restows[0].left = 60.0;
        let v = l.restow_view(&l.restows[0]);
        assert_eq!(
            (v.from, v.to, v.from_type, v.to_type),
            (1, 2, Some(2), None)
        );
        assert!(v.started && (v.done() - 0.5).abs() < 1e-12);
        // An empty place cannot be restowed.
        assert_eq!(
            l.order_restow(false, 0, 1, false),
            Err(TransferRefusal::Busy)
        );
        l.restows.clear();
        assert_eq!(
            l.order_restow(false, 0, 2, false),
            Err(TransferRefusal::Empty)
        );
    }

    #[test]
    fn a_drag_within_the_store_is_room_work_at_sea_and_immediate_in_port() {
        let (mut state, boat) = boat();
        let a = StorePlace::new(Store::ForeReserve, 0);
        let b = StorePlace::new(Store::ForeReserve, 2);
        assert_eq!(move_torpedo(&mut state, boat, a, b), Ok(()));
        // At sea the torpedo is still in place 0, both places show the work.
        let v = view(&state, boat);
        assert_eq!(v.fore_reserve, vec![Some(2), Some(2), None]);
        assert_eq!(v.restows.len(), 1);
        // A restowing place goes into no tube.
        assert_eq!(
            move_torpedo(
                &mut state,
                boat,
                StorePlace::new(Store::ForeReserve, 0),
                StorePlace::new(Store::Tube, 0)
            ),
            Err(TransferRefusal::Busy)
        );
        // The game runs it: one load time (120 s).
        let mut events = Vec::new();
        for _ in 0..crate::time::TICKS_PER_SECOND * 119 {
            crate::step(&mut state, &[], &mut events);
        }
        assert_eq!(state.weapons.stores(boat).fore_reserve[2], None);
        for _ in 0..crate::time::TICKS_PER_SECOND * 2 {
            crate::step(&mut state, &[], &mut events);
        }
        assert_eq!(
            state.weapons.stores(boat).fore_reserve,
            vec![None, Some(2), Some(2)]
        );
        // In port: at once, and coming into port finishes a restow under way.
        assert_eq!(move_torpedo(&mut state, boat, b, a), Ok(()));
        set_in_port(&mut state, boat, true);
        assert!(state.weapons.stores(boat).restows.is_empty());
        assert_eq!(
            state.weapons.stores(boat).fore_reserve,
            vec![Some(2), Some(2), None]
        );
        assert_eq!(move_torpedo(&mut state, boat, a, b), Ok(()));
        assert_eq!(
            state.weapons.stores(boat).fore_reserve,
            vec![None, Some(2), Some(2)]
        );
    }

    #[test]
    fn the_view_carries_the_torpedo_rooms_damage() {
        use crate::crew::Compartment;
        let (mut state, boat) = boat();
        assert_eq!(view(&state, boat).room_damage, [0.0, 0.0]);
        state
            .damage
            .set_location_damage(boat, Compartment::BowTorpedo, 0.7);
        let d = view(&state, boat).room_damage;
        assert!((d[0] - 0.7).abs() < 1e-9 && d[1] == 0.0, "{d:?}");
        state
            .damage
            .set_location_damage(boat, Compartment::SternTorpedo, 0.3);
        let d = view(&state, boat).room_damage;
        assert!((d[1] - 0.3).abs() < 1e-9, "{d:?}");
    }

    #[test]
    fn restows_survive_a_save() {
        let (mut state, boat) = boat();
        let l = launcher(&mut state, boat);
        l.order_restow(false, 0, 2, false).unwrap();
        l.restows[0].left = 50.0;
        let mut back = l.clone();
        back.restows.clear();
        assert_eq!(crate::save::round_trip(&*l, &mut back).unwrap(), None);
        assert_eq!(back.restows, l.restows);
    }

    #[test]
    fn a_transfer_of_an_older_save_becomes_an_order_again() {
        let (mut state, boat) = deck_boat();
        let l = launcher(&mut state, boat);
        // Saved with the torpedo of container 1 already out, 100 s done.
        l.old_transfer = Some(Transfer {
            stern: false,
            kind: 0,
            left: 296.0,
            outward: false,
            place: Some(1),
            total: 396.0,
        });
        assert!(l.deck_work_ordered());
        l.adopt_old_transfer(false);
        assert_eq!(l.fore_external, vec![Some(0), Some(0), Some(0)]);
        assert_eq!(
            l.deck_orders,
            vec![DeckOrder {
                stern: false,
                place: 1,
                left: 296.0,
                total: 396.0
            }]
        );
        assert!(l.old_transfer.is_none());
    }

    #[test]
    fn deck_work_stops_with_badly_damaged_tubes_or_silent_running() {
        use crate::command::Command;
        use crate::damage::BoatSystem;
        use crate::weapons::deck_paces;
        let (mut state, boat) = boat();
        // No crew aboard: the data's pace at both ends.
        assert_eq!(deck_paces(&state, boat), [1.0, 1.0]);
        // Bow tubes under half health: the bow end brings nothing down; above it the crew
        // works at its own pace, not slowed by the damage (unlike the tube work).
        assert_eq!(DECK_WORK_MIN_HEALTH, 0.5);
        state
            .damage
            .set_system_health(boat, BoatSystem::BowTubes, 0.45);
        assert_eq!(deck_paces(&state, boat), [0.0, 1.0]);
        state
            .damage
            .set_system_health(boat, BoatSystem::BowTubes, 0.55);
        assert_eq!(deck_paces(&state, boat), [1.0, 1.0]);
        assert!(super::super::reload_rates(&state, boat)[0] < 0.6);
        // Rigged for silent running: nothing at either end.
        let mut events = Vec::new();
        crate::sensors::acoustic::apply_order(
            &mut state,
            Order {
                unit: boat,
                command: Command::SilentRunning(true),
            },
            &mut events,
        );
        assert_eq!(deck_paces(&state, boat), [0.0, 0.0]);
    }

    #[test]
    fn an_alarm_drops_the_deck_orders_and_the_crew_secures_the_deck() {
        use crate::weapons::interrupt_transfer;
        let (mut state, boat) = deck_boat();
        launcher(&mut state, boat)
            .order_down(false, 0, false)
            .unwrap();
        // Stock has no alarm rule: the order stands.
        assert_eq!(interrupt_transfer(&mut state, boat), None);
        assert_eq!(launcher(&mut state, boat).deck_orders.len(), 1);
        // Under the packs' rule the order is dropped, the torpedo stays in its container and
        // the crew secures the deck for its drawn time; meanwhile nothing is ordered down.
        state.tuning.external_reload = Some(crate::tuning::ExternalReload {
            speed_cap: Some(0.25),
            secure: (270.0, 781.0),
        });
        let secure = interrupt_transfer(&mut state, boat).expect("securing");
        assert!(
            (270.0..=781.0).contains(&secure) && secure.fract() == 0.0,
            "{secure}"
        );
        let l = launcher(&mut state, boat);
        assert!(l.deck_orders.is_empty());
        assert_eq!(l.fore_external, vec![Some(0), None, Some(0)]);
        assert_eq!(l.order_down(false, 2, false), Err(TransferRefusal::Busy));
        // Asked again while securing: the time left, nothing else.
        assert_eq!(interrupt_transfer(&mut state, boat), Some(secure));
    }

    /// An enemy near stops deck work only with the extra `deck_work_enemy_watch`.
    #[test]
    fn an_enemy_near_stops_deck_work_only_with_the_extra() {
        use crate::fidelity::{Profile, Switch};
        use crate::state::{Body, ClassParams, Side};
        let (mut state, boat) = deck_boat();
        state.tuning.external_reload = Some(crate::tuning::ExternalReload {
            speed_cap: Some(0.25),
            secure: (270.0, 781.0),
        });
        let ship_class = state.add_class(UnitClass {
            name: "Ship".into(),
            model: "ship.dat".into(),
            params: ClassParams::Ship(crate::physics::ShipParams::default()),
        });
        let ship = state.spawn(
            "ship",
            UnitKind::Ship,
            Side::Allies,
            ship_class,
            false,
            Body {
                position: glam::DVec3::new(0.0, 0.0, -2000.0),
                ..Body::default()
            },
        );
        state.sensors.force_hold(boat, ship);
        assert!(state.sensors.holds(boat, ship));
        // Faithful: an enemy 2 km off changes nothing.
        assert_eq!(deck_work_allowed(&state, boat), Ok(()));
        // OpenSH+ (the extra on): the crew stays below.
        state.fidelity = crate::fidelity::Fidelity::new(Profile::OpenShPlus);
        assert_eq!(
            deck_work_allowed(&state, boat),
            Err(TransferRefusal::EnemyNear)
        );
        state.fidelity.set(Switch::DeckWorkEnemyWatch, false);
        assert_eq!(deck_work_allowed(&state, boat), Ok(()));
    }

    #[test]
    fn auto_loading_waits_for_the_sea() {
        let (mut state, boat) = boat();
        let l = launcher(&mut state, boat);
        l.auto_loading = true;
        // In port the empty tube I is not loaded by itself.
        l.in_port = true;
        l.auto_reload(false);
        assert!(l.tubes[0].reloading.is_none());
        // At sea it takes the store's last torpedo.
        l.in_port = false;
        l.auto_reload(false);
        assert_eq!(
            l.tubes[0].reloading.map(|(_, left)| left),
            Some(l.fore_reload_seconds)
        );
        assert_eq!(l.fore_reserve, vec![Some(0), None, None]);
    }
}
