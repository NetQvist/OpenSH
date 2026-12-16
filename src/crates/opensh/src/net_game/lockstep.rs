//! Lockstep on the simulation thread (ADR 0025, "Model"; `documentation/game/multiplayer.md`):
//! the host's thread leads ([`Role::Lead`]: it runs at its pace, applies every player's
//! orders at its ticks and tells the clients after each batch how far it got, with the
//! orders of each tick and a state hash every [`HASH_EVERY`] ticks), a client's thread
//! follows ([`Role::Follow`]: it runs up to the tick the host reached and no further,
//! giving the received orders at their ticks, sending its own player's orders to the host
//! instead of applying them).
//!
//! The thread (`crate::sim_thread`) calls the hooks below at fixed points of its loop; the
//! network itself is the session's (`opensh_net`) and the pumps' (`super::pump`).

use std::collections::BTreeMap;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use opensh_net::client::ClientSender;
use opensh_net::host::Host;
use opensh_net::{PlayerId, Seat, TickOrders, Ticks, ToClient, ToHost};
use opensh_save::SaveProfile;
use opensh_sim::{Order, SimState, TICKS_PER_SECOND, Tick, UnitId};

pub use crate::replay::HASH_EVERY;

/// The host's session, shared by the window, the host's pump and the leading thread.
pub type SharedHost = Arc<Mutex<Host>>;

/// Locks the shared host (a poisoned lock is taken as it is: the session holds no
/// invariant a panic could break).
pub fn lock(host: &SharedHost) -> std::sync::MutexGuard<'_, Host> {
    host.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The host runs at most this many wall seconds of game time past the slowest client's
/// acknowledged tick (ADR 0025, "Time compression").
pub const LEAD_WINDOW_S: f64 = 2.0;
/// A client acknowledges the tick it reached this often.
pub const ACK_EVERY: Duration = Duration::from_millis(250);

/// Messages of the multiplayer pumps (and tests) to the simulation thread
/// (`SimControl::Net`).
#[derive(Debug, Clone)]
pub enum NetControl {
    /// Client: the host's progress (orders by tick, hashes, compression).
    Ticks(Ticks),
    /// Host: the compression a player asks for.
    Asked {
        /// The player.
        player: PlayerId,
        /// Asked compression (≥ 1).
        compression: u32,
    },
    /// Host: a client's hash differed; it gets a save of the current tick.
    Resync(PlayerId),
    /// Client: the host's save of a resync, rebuilt (the state replaces the running one).
    Replace(Box<SimState>),
    /// Host: a player left (its asked compression no longer counts; its boat stays, under
    /// no orders).
    Gone(PlayerId),
    /// Client: the session ended (closed, kicked, lost): no more ticks will come.
    HostGone,
    /// The lockstep's status now ([`NetStatus`]).
    Status(Sender<NetStatus>),
    /// Each seat's results now (`super::results`).
    Results(Sender<Vec<super::results::SeatResult>>),
    /// Run no tick past this one (headless runs and tests).
    StopAt(Tick),
    /// A testing aid: moves `unit` one metre north on this machine only (the next hash
    /// differs; a client then resyncs).
    Disturb(UnitId),
}

/// What [`NetControl::Status`] answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NetStatus {
    /// The state's tick.
    pub tick: u64,
    /// `replay::state_hash` now.
    pub state_hash: u32,
    /// `replay::full_hash` now (every saved field).
    pub full_hash: u64,
    /// Client: the host's hashes compared so far; host: hashes sent.
    pub checked: u32,
    /// Client: hashes that differed.
    pub mismatches: u32,
    /// Client: saves loaded in place; host: resyncs answered.
    pub resyncs: u32,
    /// Client: the last tick the host allowed; host: the tick reached.
    pub allowed: u64,
    /// The session ended (client: the host is gone).
    pub ended: bool,
}

/// The host's side of the lockstep.
#[derive(Debug)]
pub struct Lead {
    host: SharedHost,
    /// The compression each player asks for (the host is player 0).
    asked: BTreeMap<PlayerId, u32>,
    /// The first tick not yet sent in a [`Ticks`].
    sent_to: u64,
    /// Orders applied since the last [`Ticks`].
    orders: Vec<TickOrders>,
    /// Hashes since the last [`Ticks`].
    hashes: Vec<(u64, u32)>,
    /// The compression last sent (0: paused).
    sent_compression: Option<u32>,
    /// The saves of resyncs are made with this profile.
    profile: SaveProfile,
}

/// A client's side of the lockstep.
#[derive(Debug)]
pub struct Follow {
    sender: ClientSender,
    /// One past the last tick the host ran (the client runs ticks below it).
    allowed: u64,
    /// The host's compression (0: paused).
    compression: u32,
    /// Orders received, by tick.
    orders: BTreeMap<u64, Vec<Order>>,
    /// Hashes received, by tick.
    hashes: BTreeMap<u64, u32>,
    /// A resync was asked for: no tick runs until its save arrives.
    awaiting: bool,
    /// When the last acknowledgement went.
    last_ack: Option<Instant>,
    /// The session ended.
    gone: bool,
}

/// Leading or following.
#[derive(Debug)]
pub enum Role {
    /// The host.
    Lead(Lead),
    /// A client.
    Follow(Follow),
}

/// The lockstep of one machine: its role, the seats, its own boat.
#[derive(Debug)]
pub struct Lockstep {
    role: Role,
    /// Every player's boat.
    seats: Vec<Seat>,
    /// This machine's boat.
    me: Option<UnitId>,
    /// No tick runs past this one.
    stop_at: Option<u64>,
    checked: u32,
    mismatches: u32,
    resyncs: u32,
}

/// The lowest compression the players ask for (`None`: nobody asked).
pub fn lowest_asked(asked: &BTreeMap<PlayerId, u32>) -> Option<u32> {
    asked.values().copied().min()
}

/// The last tick the host may reach: [`LEAD_WINDOW_S`] of game time at `compression` past
/// the slowest acknowledged tick (`None`: no client, no limit).
pub fn lead_limit(slowest_ack: Option<u64>, compression: u32) -> Option<u64> {
    let window = LEAD_WINDOW_S * f64::from(TICKS_PER_SECOND) * f64::from(compression.max(1));
    slowest_ack.map(|a| a + window as u64)
}

/// Why a client's order was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderRefusal {
    /// The text is no order.
    Unreadable(String),
    /// The player has no seat.
    NoSeat,
    /// The order commands another unit than the player's boat.
    NotOwnBoat {
        /// The unit ordered.
        unit: u32,
        /// The player's boat.
        own: u32,
    },
}

/// Reads a client's order text and checks that it commands the sender's own boat
/// (ADR 0025, "Orders from clients").
pub fn check_order(text: &str, from: PlayerId, seats: &[Seat]) -> Result<Order, OrderRefusal> {
    let order =
        opensh_sim::order_text::read(text).map_err(|e| OrderRefusal::Unreadable(e.to_string()))?;
    let own = seats
        .iter()
        .find(|s| s.player == from)
        .ok_or(OrderRefusal::NoSeat)?
        .unit;
    if order.unit.0 != own {
        return Err(OrderRefusal::NotOwnBoat {
            unit: order.unit.0,
            own,
        });
    }
    Ok(order)
}

impl Lockstep {
    /// The host's lockstep: `host` the session, `seats` every player's boat, the host's
    /// own boat that of player 0; resync saves are made with `profile`.
    pub fn lead(host: SharedHost, seats: Vec<Seat>, profile: SaveProfile, start: Tick) -> Self {
        let me = seats
            .iter()
            .find(|s| s.player == PlayerId(0))
            .map(|s| UnitId(s.unit));
        Self {
            role: Role::Lead(Lead {
                host,
                asked: BTreeMap::new(),
                sent_to: start.0,
                orders: Vec::new(),
                hashes: Vec::new(),
                sent_compression: None,
                profile,
            }),
            seats,
            me,
            stop_at: None,
            checked: 0,
            mismatches: 0,
            resyncs: 0,
        }
    }

    /// A client's lockstep: `sender` to the host, `seats` every player's boat, `you` this
    /// player, `start` the tick of the start save.
    pub fn follow(sender: ClientSender, seats: Vec<Seat>, you: PlayerId, start: Tick) -> Self {
        let me = seats
            .iter()
            .find(|s| s.player == you)
            .map(|s| UnitId(s.unit));
        Self {
            role: Role::Follow(Follow {
                sender,
                allowed: start.0,
                compression: 1,
                orders: BTreeMap::new(),
                hashes: BTreeMap::new(),
                awaiting: false,
                last_ack: None,
                gone: false,
            }),
            seats,
            me,
            stop_at: None,
            checked: 0,
            mismatches: 0,
            resyncs: 0,
        }
    }

    /// The boat this machine's snapshots are seen from.
    pub fn viewer(&self) -> Option<UnitId> {
        self.me
    }

    /// Every player's boat.
    pub fn seats(&self) -> &[Seat] {
        &self.seats
    }

    /// A client (its ticks come from the host).
    pub fn is_follow(&self) -> bool {
        matches!(self.role, Role::Follow(_))
    }

    /// Client: an order of this machine goes to the host (true: taken, not applied here).
    pub fn forward_order(&self, order: &Order) -> bool {
        match &self.role {
            Role::Follow(f) => {
                f.sender
                    .send(&ToHost::Order(opensh_sim::order_text::write(order)));
                true
            }
            Role::Lead(_) => false,
        }
    }

    /// The compression `player` asks for: the host keeps it and gives the lowest asked
    /// (the one to run); a client sends its own to the host (`None`: nothing changes here).
    pub fn ask(&mut self, player: PlayerId, compression: u32) -> Option<u32> {
        match &mut self.role {
            Role::Lead(l) => {
                l.asked.insert(player, compression.max(1));
                lowest_asked(&l.asked)
            }
            Role::Follow(f) => {
                f.sender.send(&ToHost::Compression(compression.max(1)));
                None
            }
        }
    }

    /// Host: `player` left; the lowest compression asked by those still there.
    pub fn forget(&mut self, player: PlayerId) -> Option<u32> {
        match &mut self.role {
            Role::Lead(l) => {
                l.asked.remove(&player);
                lowest_asked(&l.asked)
            }
            Role::Follow(_) => None,
        }
    }

    /// Client: the host's compression (0 paused), shown on this machine.
    pub fn shown_compression(&self) -> Option<u32> {
        match &self.role {
            Role::Follow(f) => Some(f.compression),
            Role::Lead(_) => None,
        }
    }

    /// Client: the received orders for the step from `tick` (`None` on the host).
    pub fn orders_at(&mut self, tick: Tick) -> Option<Vec<Order>> {
        match &mut self.role {
            Role::Follow(f) => Some(f.orders.remove(&tick.0).unwrap_or_default()),
            Role::Lead(_) => None,
        }
    }

    /// Before the step from `tick` with `orders`: the host notes them for the clients.
    pub fn before_step(&mut self, tick: Tick, orders: &[Order]) {
        if let Role::Lead(l) = &mut self.role
            && !orders.is_empty()
        {
            l.orders.push(TickOrders {
                tick: tick.0,
                orders: orders.iter().map(opensh_sim::order_text::write).collect(),
            });
        }
    }

    /// After a step: the host notes the state hash when one is due; a client compares it
    /// with the host's and asks for a resync at the first difference.
    pub fn after_step(&mut self, state: &SimState) {
        let t = state.tick.0;
        match &mut self.role {
            Role::Lead(l) => {
                if t.is_multiple_of(HASH_EVERY) {
                    l.hashes.push((t, crate::replay::state_hash(state)));
                    self.checked += 1;
                }
            }
            Role::Follow(f) => {
                let Some(want) = f.hashes.remove(&t) else {
                    return;
                };
                self.checked += 1;
                let have = crate::replay::state_hash(state);
                if have != want && !f.awaiting {
                    self.mismatches += 1;
                    tracing::warn!(
                        "multiplayer: out of step at tick {t} ({have:08x}, the host's \
                         {want:08x}): resync asked"
                    );
                    f.awaiting = true;
                    f.sender.send(&ToHost::Resync);
                }
            }
        }
    }

    /// The last tick this machine may run to now (`None`: no limit): the host's lead
    /// window, a client's allowed tick (none while a resync is awaited), the stop tick.
    pub fn tick_limit(&self, tick: u64, compression: u32) -> Option<u64> {
        let limit = match &self.role {
            Role::Lead(l) => lead_limit(lock(&l.host).slowest_ack(), compression),
            Role::Follow(f) if f.awaiting => Some(tick),
            Role::Follow(f) => Some(f.allowed),
        };
        match (limit, self.stop_at) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// A client has ticks to run up to its allowed tick.
    pub fn has_work(&self, tick: u64) -> bool {
        self.tick_limit(tick, 1).is_some_and(|l| l > tick) && self.is_follow()
    }

    /// After a batch: the host sends the clients how far it got (`Ticks`, also when only
    /// the pause or the compression changed); a client acknowledges its tick every
    /// [`ACK_EVERY`].
    pub fn flush(&mut self, state: &SimState, compression: u32, paused: bool) {
        let tick = state.tick.0;
        match &mut self.role {
            Role::Lead(l) => {
                let shown = if paused { 0 } else { compression };
                if tick <= l.sent_to && l.sent_compression == Some(shown) {
                    return;
                }
                let ticks = Ticks {
                    from: l.sent_to,
                    to: tick.max(l.sent_to),
                    orders: std::mem::take(&mut l.orders),
                    hashes: std::mem::take(&mut l.hashes),
                    compression: shown,
                };
                l.sent_to = ticks.to;
                l.sent_compression = Some(shown);
                lock(&l.host).broadcast(&ToClient::Ticks(ticks));
            }
            Role::Follow(f) => {
                let now = Instant::now();
                if f.last_ack.is_none_or(|t| now - t >= ACK_EVERY) {
                    f.last_ack = Some(now);
                    f.sender.send(&ToHost::Ack(tick));
                }
            }
        }
    }

    /// Client: the host's progress. Returns the compression to show when it changed.
    pub fn take_ticks(&mut self, ticks: Ticks) -> Option<u32> {
        let Role::Follow(f) = &mut self.role else {
            return None;
        };
        for t in ticks.orders {
            let list = f.orders.entry(t.tick).or_default();
            for text in t.orders {
                match opensh_sim::order_text::read(&text) {
                    Ok(o) => list.push(o),
                    Err(e) => tracing::warn!("multiplayer: the host's order `{text}`: {e}"),
                }
            }
        }
        f.hashes.extend(ticks.hashes);
        f.allowed = f.allowed.max(ticks.to);
        (f.compression != ticks.compression).then(|| {
            f.compression = ticks.compression;
            ticks.compression
        })
    }

    /// Client: the session ended; the ticks already allowed still run.
    pub fn host_gone(&mut self) {
        if let Role::Follow(f) = &mut self.role {
            f.gone = true;
        }
    }

    /// Client: the resync's state is in place at `tick`: what the host sent for earlier
    /// ticks is dropped, the ticks go on from there.
    pub fn replaced(&mut self, tick: Tick) {
        if let Role::Follow(f) = &mut self.role {
            f.orders = f.orders.split_off(&tick.0);
            f.hashes = f.hashes.split_off(&(tick.0 + 1));
            f.allowed = f.allowed.max(tick.0);
            f.awaiting = false;
            f.last_ack = None;
            self.resyncs += 1;
        }
    }

    /// Host: the resync's answer for `player`: the save of `state` now (the clients have
    /// every tick up to it: flushed first).
    pub fn answer_resync(&mut self, state: &SimState, player: PlayerId, compression: u32) {
        self.flush(state, compression, false);
        let Role::Lead(l) = &mut self.role else {
            return;
        };
        let body = match crate::saves::capture(state, None, true) {
            Ok(b) => b,
            Err(e) => {
                tracing::warn!("multiplayer: no resync for player {}: {e}", player.0);
                return;
            }
        };
        let save = crate::saves::compose(
            &crate::saves::Source::Multiplayer(String::new()),
            "",
            &body,
            &l.profile,
        );
        tracing::info!(
            "multiplayer: resync of player {} at tick {}",
            player.0,
            state.tick.0
        );
        lock(&l.host).send(
            player,
            &ToClient::Resync {
                save,
                tick: state.tick.0,
            },
        );
        self.resyncs += 1;
    }

    /// Run no tick past `tick`.
    pub fn stop_at(&mut self, tick: Tick) {
        self.stop_at = Some(tick.0);
    }

    /// The status now.
    pub fn status(&self, state: &SimState) -> NetStatus {
        let (allowed, ended) = match &self.role {
            Role::Lead(_) => (state.tick.0, false),
            Role::Follow(f) => (f.allowed, f.gone),
        };
        NetStatus {
            tick: state.tick.0,
            state_hash: crate::replay::state_hash(state),
            full_hash: crate::replay::full_hash(state, None),
            checked: self.checked,
            mismatches: self.mismatches,
            resyncs: self.resyncs,
            allowed,
            ended,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lowest_asked_compression_runs() {
        let mut asked = BTreeMap::new();
        assert_eq!(lowest_asked(&asked), None);
        asked.insert(PlayerId(0), 8);
        asked.insert(PlayerId(1), 2);
        asked.insert(PlayerId(2), 64);
        assert_eq!(lowest_asked(&asked), Some(2));
        asked.remove(&PlayerId(1));
        assert_eq!(lowest_asked(&asked), Some(8));
    }

    #[test]
    fn the_lead_window_is_two_seconds_of_game_time() {
        assert_eq!(lead_limit(None, 8), None);
        // ×1: 40 ticks past the slowest acknowledgement; ×8: 320.
        assert_eq!(lead_limit(Some(100), 1), Some(140));
        assert_eq!(lead_limit(Some(100), 8), Some(420));
        // Paused (0) counts as ×1.
        assert_eq!(lead_limit(Some(0), 0), Some(40));
    }

    #[test]
    fn orders_are_checked_against_the_senders_boat() {
        let seats = [
            Seat {
                player: PlayerId(0),
                unit: 7,
            },
            Seat {
                player: PlayerId(1),
                unit: 9,
            },
        ];
        let own = Order {
            unit: UnitId(9),
            command: opensh_sim::Command::Telegraph(opensh_sim::EngineOrder::Full),
        };
        let text = opensh_sim::order_text::write(&own);
        assert_eq!(check_order(&text, PlayerId(1), &seats), Ok(own));
        let other = Order {
            unit: UnitId(7),
            ..own
        };
        assert_eq!(
            check_order(&opensh_sim::order_text::write(&other), PlayerId(1), &seats),
            Err(OrderRefusal::NotOwnBoat { unit: 7, own: 9 })
        );
        assert_eq!(
            check_order(&text, PlayerId(3), &seats),
            Err(OrderRefusal::NoSeat)
        );
        assert!(matches!(
            check_order("nonsense words", PlayerId(1), &seats),
            Err(OrderRefusal::Unreadable(_))
        ));
    }
}
