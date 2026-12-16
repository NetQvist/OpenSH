//! The network during the battle (ADR 0025): one thread per machine between the session
//! (`opensh_net`) and the simulation thread, so the lockstep never waits for a frame.
//!
//! - Host ([`host`]): the clients' orders (checked against the sender's boat,
//!   `lockstep::check_order`), asked compressions and resync requests go to the leading
//!   thread; a player who leaves is told to everyone (`ToClient::Gone`), their boat stays
//!   under no orders.
//! - Client ([`client`]): the host's progress goes to the following thread; a resync's save
//!   is rebuilt here (it reads data) and replaces the state; the session's end is noted.
//!
//! Chat lines and the comings and goings reach the window through an [`Inbox`].

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use opensh_net::client::ClientEvent;
use opensh_net::host::HostEvent;
use opensh_net::{PlayerId, Seat, ToClient, ToHost};

use super::battle::Prep;
use super::lockstep::{NetControl, SharedHost, check_order, lock};
use crate::sim_thread::SimControl;

/// How often the host's pump looks at the session.
const HOST_POLL: Duration = Duration::from_millis(5);
/// How long the client's pump waits for a message before looking at its stop flag.
const CLIENT_POLL: Duration = Duration::from_millis(100);

/// Why the session ended for this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// The host closed the session.
    Closed,
    /// The host kicked this player.
    Kicked,
    /// The connection broke.
    Lost(String),
}

/// What the battle tells the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum News {
    /// A chat line.
    Chat {
        /// From.
        from: PlayerId,
        /// The text.
        text: String,
    },
    /// A player left the battle.
    Left(PlayerId),
    /// The session ended.
    Ended(Ended),
}

/// News waiting for the window.
#[derive(Debug, Clone, Default)]
pub struct Inbox(Arc<Mutex<Vec<News>>>);

impl Inbox {
    /// Adds news.
    pub fn push(&self, n: News) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(n);
    }

    /// Takes the news waiting.
    pub fn take(&self) -> Vec<News> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// A running pump; dropping it stops the thread.
#[derive(Debug)]
pub struct Pump {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Drop for Pump {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take()
            && h.join().is_err()
        {
            tracing::error!("the multiplayer pump panicked");
        }
    }
}

/// The host's pump.
pub fn host(
    host: SharedHost,
    sim: Sender<SimControl>,
    seats: Vec<Seat>,
    inbox: Inbox,
) -> std::io::Result<Pump> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let handle = std::thread::Builder::new()
        .name("net host".into())
        .spawn(move || {
            while !flag.load(Ordering::SeqCst) {
                let events = lock(&host).try_events();
                for e in events {
                    host_event(&host, &sim, &seats, &inbox, e);
                }
                std::thread::sleep(HOST_POLL);
            }
        })?;
    Ok(Pump {
        stop,
        handle: Some(handle),
    })
}

/// One event of the host's session in battle.
fn host_event(
    host: &SharedHost,
    sim: &Sender<SimControl>,
    seats: &[Seat],
    inbox: &Inbox,
    e: HostEvent,
) {
    let net = |c: NetControl| {
        let _ = sim.send(SimControl::Net(c));
    };
    match e {
        HostEvent::Message(from, ToHost::Order(text)) => match check_order(&text, from, seats) {
            Ok(order) => {
                let _ = sim.send(SimControl::Order(order));
            }
            Err(why) => tracing::warn!("multiplayer: order of player {} refused: {why:?}", from.0),
        },
        HostEvent::Message(from, ToHost::Compression(c)) => net(NetControl::Asked {
            player: from,
            compression: c,
        }),
        HostEvent::Message(from, ToHost::Resync) => net(NetControl::Resync(from)),
        HostEvent::Message(from, ToHost::Chat(text)) => inbox.push(News::Chat { from, text }),
        HostEvent::Left(p, reason) => {
            tracing::info!("multiplayer: player {} left ({reason:?})", p.0);
            net(NetControl::Gone(p));
            lock(host).broadcast(&ToClient::Gone(p));
            inbox.push(News::Left(p));
        }
        // Acknowledgements are the session's (`Host::slowest_ack`); lobby messages and
        // late joins do not count in battle.
        HostEvent::Message(..) | HostEvent::Joined(_) => {}
    }
}

/// The client's pump: `events` the session's (taken from the client), the battle's
/// `mission` text and what a resync's save is prepared with.
pub fn client(
    events: Receiver<ClientEvent>,
    sim: Sender<SimControl>,
    prep: Prep,
    mission: String,
    inbox: Inbox,
) -> std::io::Result<Pump> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let handle = std::thread::Builder::new()
        .name("net client".into())
        .spawn(move || {
            let net = |c: NetControl| {
                let _ = sim.send(SimControl::Net(c));
            };
            let end = |why: Ended| {
                inbox.push(News::Ended(why));
                net(NetControl::HostGone);
            };
            while !flag.load(Ordering::SeqCst) {
                let m = match events.recv_timeout(CLIENT_POLL) {
                    Ok(ClientEvent::Message(m)) => m,
                    Ok(ClientEvent::Lost(why)) => {
                        end(Ended::Lost(why));
                        return;
                    }
                    Err(RecvTimeoutError::Timeout) => continue,
                    Err(RecvTimeoutError::Disconnected) => return,
                };
                match m {
                    ToClient::Ticks(t) => net(NetControl::Ticks(t)),
                    ToClient::Resync { save, tick } => {
                        match super::battle::rebuild_prepared(&prep, &mission, &save) {
                            Ok(loaded) => {
                                tracing::info!("multiplayer: resynced at tick {tick}");
                                net(NetControl::Replace(Box::new(loaded.scenario.state)));
                            }
                            Err(e) => {
                                tracing::error!("multiplayer: the resync's save: {e:#}");
                                end(Ended::Lost(format!("{e:#}")));
                                return;
                            }
                        }
                    }
                    ToClient::Chat { from, text } => inbox.push(News::Chat { from, text }),
                    ToClient::Gone(p) => inbox.push(News::Left(p)),
                    ToClient::Closed => end(Ended::Closed),
                    ToClient::Kicked => end(Ended::Kicked),
                    _ => {}
                }
            }
        })?;
    Ok(Pump {
        stop,
        handle: Some(handle),
    })
}
