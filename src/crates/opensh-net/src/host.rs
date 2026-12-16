//! The host's session (ADR 0025): listens, takes hellos, keeps the lobby, broadcasts.
//!
//! Threads: one accepts; one per connection reads (it first takes the hello); one per
//! connection writes from a queue, so a slow client never blocks the game's thread; one
//! watches for clients gone silent. Everything the game needs arrives as [`HostEvent`]s.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::codec::{self, FrameReader, decode_to_host, encode_to_client, framed, read_frame};
use crate::msg::{
    Hello, MAX_PLAYERS, PROTOCOL_VERSION, PlayerId, PlayerInfo, Refusal, SessionSettings, ToClient,
    ToHost,
};

/// A client silent this long is dropped.
pub const KEEP_ALIVE: Duration = Duration::from_secs(30);

/// Bytes one client's queue may hold before the client is dropped.
pub const QUEUE_LIMIT: usize = 64 * 1024 * 1024;

/// How long a new connection has to say hello.
const HELLO_WAIT: Duration = Duration::from_secs(5);

/// How often a reader looks up from its socket.
const POLL: Duration = Duration::from_millis(250);

/// How long a closing connection waits for the peer to close first.
const LINGER: Duration = Duration::from_secs(2);

/// How a player left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaveReason {
    /// The player sent Leave.
    Left,
    /// The connection broke or sent bad bytes.
    Disconnected,
    /// Silent for [`KEEP_ALIVE`].
    Timeout,
    /// The host kicked them.
    Kicked,
    /// Their queue passed [`QUEUE_LIMIT`]: too slow to follow.
    Overflow,
}

/// What the game hears from the session.
#[derive(Debug, Clone, PartialEq)]
pub enum HostEvent {
    /// A client was admitted (the hello was taken and the lobby sent).
    Joined(PlayerId),
    /// A client is gone.
    Left(PlayerId, LeaveReason),
    /// A client's message: everything but Hello, Ping (the host answers it) and Leave
    /// (that is [`HostEvent::Left`]). Lobby messages (Ready, Boat, Crew, Chat) are already
    /// applied when the game sees them.
    Message(PlayerId, ToHost),
}

/// What opens a session.
#[derive(Debug, Clone)]
pub struct HostConfig {
    /// Address and port to listen on (port 0: any).
    pub bind: SocketAddr,
    /// The first settings.
    pub settings: SessionSettings,
    /// The host's player name.
    pub host_name: String,
    /// The host's own build, profile, layers and fingerprint; a joiner's must equal them
    /// (name and password are ignored).
    pub check: Hello,
}

struct Conn {
    info: PlayerInfo,
    tx: Sender<Arc<Vec<u8>>>,
    queued: Arc<AtomicUsize>,
    last_seen: Arc<AtomicU64>,
    stream: TcpStream,
    last_ack: Option<u64>,
}

struct State {
    settings: SessionSettings,
    own: PlayerInfo,
    conns: BTreeMap<u8, Conn>,
    next_id: u16,
    locked: bool,
}

struct Shared {
    state: Mutex<State>,
    events: Sender<HostEvent>,
    stop: AtomicBool,
    start: Instant,
    timeout: Duration,
    check: Hello,
    local: SocketAddr,
    threads: Mutex<Vec<JoinHandle<()>>>,
}

/// A session other machines join.
pub struct Host {
    shared: Arc<Shared>,
    events: Receiver<HostEvent>,
}

fn clamp_settings(mut s: SessionSettings) -> SessionSettings {
    s.max_players = s.max_players.clamp(1, MAX_PLAYERS);
    s
}

impl Shared {
    fn st(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn now_ms(&self) -> u64 {
        u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn event(&self, e: HostEvent) {
        let _ = self.events.send(e);
    }

    fn lobby(st: &State) -> ToClient {
        ToClient::Lobby {
            players: Self::players(st),
            settings: st.settings.clone(),
        }
    }

    fn players(st: &State) -> Vec<PlayerInfo> {
        let mut v = vec![st.own.clone()];
        v.extend(st.conns.values().map(|c| c.info.clone()));
        v
    }

    /// Queues a frame for one client; false when its queue is over the limit.
    fn push(conn: &Conn, frame: &Arc<Vec<u8>>) -> bool {
        let n = conn.queued.fetch_add(frame.len(), Ordering::SeqCst) + frame.len();
        if n > QUEUE_LIMIT {
            return false;
        }
        let _ = conn.tx.send(Arc::clone(frame));
        true
    }

    fn frame(m: &ToClient) -> Arc<Vec<u8>> {
        Arc::new(framed(&encode_to_client(m)))
    }

    fn send_to(&self, st: &mut State, id: u8, m: &ToClient) {
        let frame = Self::frame(m);
        let ok = st.conns.get(&id).is_none_or(|c| Self::push(c, &frame));
        if !ok {
            self.remove_locked(st, id, LeaveReason::Overflow, None);
        }
    }

    fn send_all(&self, st: &mut State, m: &ToClient) {
        let frame = Self::frame(m);
        let over: Vec<u8> = st
            .conns
            .iter()
            .filter(|(_, c)| !Self::push(c, &frame))
            .map(|(id, _)| *id)
            .collect();
        for id in over {
            self.remove_locked(st, id, LeaveReason::Overflow, None);
        }
    }

    /// Removes a client; `last` is a message it still gets (the writer drains the queue
    /// before closing). Hard reasons cut the socket at once. Tells the others.
    fn remove_locked(&self, st: &mut State, id: u8, reason: LeaveReason, last: Option<&ToClient>) {
        let Some(conn) = st.conns.remove(&id) else {
            return;
        };
        let graceful = matches!(reason, LeaveReason::Left | LeaveReason::Kicked);
        if graceful {
            if let Some(m) = last {
                let _ = Self::push(&conn, &Self::frame(m));
            }
        } else {
            let _ = conn.stream.shutdown(Shutdown::Both);
        }
        drop(conn);
        tracing::debug!(player = id, ?reason, "player left");
        self.event(HostEvent::Left(PlayerId(id), reason));
        let lobby = Self::lobby(st);
        self.send_all(st, &lobby);
    }

    fn remove(&self, id: u8, reason: LeaveReason) {
        let mut st = self.st();
        self.remove_locked(&mut st, id, reason, None);
    }

    /// Checks a hello against the host's; the refusal, if any.
    fn judge(&self, st: &State, h: &Hello) -> Option<Refusal> {
        let c = &self.check;
        if h.protocol != PROTOCOL_VERSION {
            Some(Refusal::Protocol)
        } else if h.build != c.build {
            Some(Refusal::Build)
        } else if h.profile != c.profile || h.layers != c.layers || h.fingerprint != c.fingerprint {
            Some(Refusal::Data)
        } else if st.locked {
            Some(Refusal::Started)
        } else if !st.settings.password.is_empty() && h.password != st.settings.password {
            Some(Refusal::Password)
        } else if st.conns.len() + 1 >= usize::from(st.settings.max_players)
            || st.next_id > u16::from(u8::MAX)
        {
            Some(Refusal::Full)
        } else {
            None
        }
    }

    /// One message from a joined client; false when the connection should end.
    fn handle(&self, id: u8, msg: ToHost) -> bool {
        let mut st = self.st();
        if !st.conns.contains_key(&id) {
            return false;
        }
        match msg {
            ToHost::Hello(_) => return true,
            ToHost::Leave => {
                self.remove_locked(&mut st, id, LeaveReason::Left, None);
                return false;
            }
            ToHost::Ping(v) => {
                // The client packs its last measured round trip into the top 16 bits.
                if let Some(c) = st.conns.get_mut(&id) {
                    c.info.ping_ms = (v >> 48) as u16;
                }
                self.send_to(&mut st, id, &ToClient::Pong(v));
                return true;
            }
            ToHost::Ready(b) => {
                if let Some(c) = st.conns.get_mut(&id) {
                    c.info.ready = b;
                }
                let l = Self::lobby(&st);
                self.send_all(&mut st, &l);
            }
            ToHost::Boat(ref s) => {
                if let Some(c) = st.conns.get_mut(&id) {
                    c.info.boat.clone_from(s);
                }
                let l = Self::lobby(&st);
                self.send_all(&mut st, &l);
            }
            ToHost::Crew(n) => {
                if let Some(c) = st.conns.get_mut(&id) {
                    c.info.crew = n.min(2);
                }
                let l = Self::lobby(&st);
                self.send_all(&mut st, &l);
            }
            ToHost::Chat(ref text) => {
                let m = ToClient::Chat {
                    from: PlayerId(id),
                    text: text.clone(),
                };
                self.send_all(&mut st, &m);
            }
            ToHost::Ack(n) => {
                if let Some(c) = st.conns.get_mut(&id) {
                    c.last_ack = Some(n);
                }
            }
            _ => {}
        }
        self.event(HostEvent::Message(PlayerId(id), msg));
        true
    }
}

fn writer(
    mut stream: TcpStream,
    rx: Receiver<Arc<Vec<u8>>>,
    queued: Arc<AtomicUsize>,
    done: Arc<AtomicBool>,
) {
    while let Ok(frame) = rx.recv() {
        if stream.write_all(&frame).is_err() {
            break;
        }
        queued.fetch_sub(frame.len(), Ordering::SeqCst);
    }
    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Write);
    // Let the peer close first, so what we sent is not lost to a reset.
    let until = Instant::now() + LINGER;
    while !done.load(Ordering::SeqCst) && Instant::now() < until {
        thread::sleep(Duration::from_millis(10));
    }
    let _ = stream.shutdown(Shutdown::Both);
}

fn handle_connection(shared: &Arc<Shared>, mut stream: TcpStream) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(HELLO_WAIT));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let hello = match read_frame(&mut stream).and_then(|p| decode_to_host(&p)) {
        Ok(ToHost::Hello(h)) => h,
        _ => return,
    };
    let (tx, rx) = mpsc::channel();
    let queued = Arc::new(AtomicUsize::new(0));
    let done = Arc::new(AtomicBool::new(false));
    let last_seen = Arc::new(AtomicU64::new(shared.now_ms()));
    let (Ok(wstream), Ok(kept)) = (stream.try_clone(), stream.try_clone()) else {
        return;
    };
    let id;
    {
        let mut st = shared.st();
        if let Some(why) = shared.judge(&st, &hello) {
            drop(st);
            let _ = codec::write_frame(&mut stream, &encode_to_client(&ToClient::Refused(why)));
            let _ = stream.shutdown(Shutdown::Write);
            // Wait for the peer to read it and close.
            let _ = stream.set_read_timeout(Some(LINGER));
            let _ = read_frame(&mut stream);
            return;
        }
        id = u8::try_from(st.next_id).unwrap_or(u8::MAX);
        st.next_id += 1;
        let conn = Conn {
            info: PlayerInfo {
                id: PlayerId(id),
                name: hello.name.clone(),
                ready: false,
                boat: String::new(),
                crew: 1,
                ping_ms: 0,
            },
            tx,
            queued: Arc::clone(&queued),
            last_seen: Arc::clone(&last_seen),
            stream: kept,
            last_ack: None,
        };
        let welcome = ToClient::Welcome {
            you: PlayerId(id),
            settings: st.settings.clone(),
        };
        Shared::push(&conn, &Shared::frame(&welcome));
        st.conns.insert(id, conn);
        let lobby = Shared::lobby(&st);
        shared.send_all(&mut st, &lobby);
        shared.event(HostEvent::Joined(PlayerId(id)));
    }
    tracing::debug!(player = id, name = %hello.name, "player joined");
    let wdone = Arc::clone(&done);
    let wq = Arc::clone(&queued);
    let wh = thread::spawn(move || writer(wstream, rx, wq, wdone));
    shared
        .threads
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(wh);

    let _ = stream.set_read_timeout(Some(POLL));
    let mut frames = FrameReader::new();
    let mut gone_since: Option<Instant> = None;
    loop {
        let payload = match frames.poll(&mut stream) {
            Ok(Some(p)) => p,
            Ok(None) => {
                // Removed (kicked, timed out, host closed): give the peer a moment to close.
                if gone_since.is_none() && !shared.st().conns.contains_key(&id) {
                    gone_since = Some(Instant::now());
                }
                if gone_since.is_some_and(|t| t.elapsed() > LINGER) {
                    break;
                }
                continue;
            }
            Err(e) => {
                tracing::debug!(player = id, error = %e, "read ended");
                shared.remove(id, LeaveReason::Disconnected);
                break;
            }
        };
        last_seen.store(shared.now_ms(), Ordering::SeqCst);
        match decode_to_host(&payload) {
            Ok(m) => {
                if !shared.handle(id, m) {
                    break;
                }
            }
            Err(e) => {
                tracing::warn!(player = id, error = %e, "bad message");
                shared.remove(id, LeaveReason::Disconnected);
                break;
            }
        }
    }
    done.store(true, Ordering::SeqCst);
}

fn accept_loop(shared: &Arc<Shared>, listener: &TcpListener) {
    loop {
        let accepted = listener.accept();
        if shared.stop.load(Ordering::SeqCst) {
            return;
        }
        match accepted {
            Ok((stream, _)) => {
                let s = Arc::clone(shared);
                let h = thread::spawn(move || handle_connection(&s, stream));
                let mut threads = shared.threads.lock().unwrap_or_else(|e| e.into_inner());
                threads.retain(|t| !t.is_finished());
                threads.push(h);
            }
            Err(e) => {
                tracing::debug!(error = %e, "accept failed");
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

fn watchdog(shared: &Arc<Shared>) {
    while !shared.stop.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(50));
        let now = shared.now_ms();
        let limit = u64::try_from(shared.timeout.as_millis()).unwrap_or(u64::MAX);
        let mut st = shared.st();
        let stale: Vec<u8> = st
            .conns
            .iter()
            .filter(|(_, c)| now.saturating_sub(c.last_seen.load(Ordering::SeqCst)) > limit)
            .map(|(id, _)| *id)
            .collect();
        for id in stale {
            shared.remove_locked(&mut st, id, LeaveReason::Timeout, None);
        }
    }
}

impl Host {
    /// Binds and starts listening.
    ///
    /// # Errors
    /// The bind's.
    pub fn open(config: HostConfig) -> io::Result<Host> {
        Self::open_with(config, KEEP_ALIVE)
    }

    fn open_with(config: HostConfig, timeout: Duration) -> io::Result<Host> {
        let listener = TcpListener::bind(config.bind)?;
        let local = listener.local_addr()?;
        let (etx, erx) = mpsc::channel();
        let settings = clamp_settings(config.settings);
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                own: PlayerInfo {
                    id: PlayerId(0),
                    name: config.host_name,
                    ready: false,
                    boat: String::new(),
                    crew: 1,
                    ping_ms: 0,
                },
                settings,
                conns: BTreeMap::new(),
                next_id: 1,
                locked: false,
            }),
            events: etx,
            stop: AtomicBool::new(false),
            start: Instant::now(),
            timeout,
            check: config.check,
            local,
            threads: Mutex::new(Vec::new()),
        });
        let a = Arc::clone(&shared);
        let w = Arc::clone(&shared);
        let ah = thread::spawn(move || accept_loop(&a, &listener));
        let wh = thread::spawn(move || watchdog(&w));
        shared
            .threads
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .extend([ah, wh]);
        Ok(Host {
            shared,
            events: erx,
        })
    }

    /// The address listened on (with the port chosen for port 0).
    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.shared.local
    }

    /// The event channel.
    #[must_use]
    pub fn events(&self) -> &Receiver<HostEvent> {
        &self.events
    }

    /// Every event waiting.
    #[must_use]
    pub fn try_events(&self) -> Vec<HostEvent> {
        self.events.try_iter().collect()
    }

    /// The players, the host (id 0) first.
    #[must_use]
    pub fn players(&self) -> Vec<PlayerInfo> {
        Shared::players(&self.shared.st())
    }

    /// The settings now.
    #[must_use]
    pub fn settings(&self) -> SessionSettings {
        self.shared.st().settings.clone()
    }

    /// Changes the settings (max players clamped to 1 ..= 8) and tells everyone.
    pub fn set_settings(&self, s: SessionSettings) {
        let mut st = self.shared.st();
        st.settings = clamp_settings(s);
        let l = Shared::lobby(&st);
        self.shared.send_all(&mut st, &l);
    }

    /// The host's own line in the lobby; tells everyone.
    pub fn set_own(&self, ready: bool, boat: String, crew: u8) {
        let mut st = self.shared.st();
        st.own.ready = ready;
        st.own.boat = boat;
        st.own.crew = crew.min(2);
        let l = Shared::lobby(&st);
        self.shared.send_all(&mut st, &l);
    }

    /// A chat line from the host to all.
    pub fn chat(&self, text: &str) {
        let mut st = self.shared.st();
        let m = ToClient::Chat {
            from: PlayerId(0),
            text: text.to_owned(),
        };
        self.shared.send_all(&mut st, &m);
    }

    /// Removes a player (they get Kicked first). Id 0 and unknown ids do nothing.
    pub fn kick(&self, p: PlayerId) {
        let mut st = self.shared.st();
        self.shared
            .remove_locked(&mut st, p.0, LeaveReason::Kicked, Some(&ToClient::Kicked));
    }

    /// Refuses joins from now on and tells the clients the battle starts in `seconds`.
    pub fn lock(&self, seconds: u8) {
        let mut st = self.shared.st();
        st.locked = true;
        self.shared.send_all(&mut st, &ToClient::Locked(seconds));
    }

    /// Sends one message (dropped for an unknown player).
    pub fn send(&self, to: PlayerId, m: &ToClient) {
        let mut st = self.shared.st();
        if st.conns.contains_key(&to.0) {
            self.shared.send_to(&mut st, to.0, m);
        }
    }

    /// Sends a message to every client.
    pub fn broadcast(&self, m: &ToClient) {
        let mut st = self.shared.st();
        self.shared.send_all(&mut st, m);
    }

    /// The lowest tick any connected client has acknowledged (0 for one that has not yet);
    /// `None` with no clients.
    #[must_use]
    pub fn slowest_ack(&self) -> Option<u64> {
        self.shared
            .st()
            .conns
            .values()
            .map(|c| c.last_ack.unwrap_or(0))
            .min()
    }

    fn shutdown(&self) -> bool {
        if self.shared.stop.swap(true, Ordering::SeqCst) {
            return false;
        }
        {
            let mut st = self.shared.st();
            self.shared.send_all(&mut st, &ToClient::Closed);
            // Dropping the queues lets each writer drain, then close.
            st.conns.clear();
        }
        // Wake the accept thread.
        let ip = match self.shared.local.ip() {
            IpAddr::V4(a) if a.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
            IpAddr::V6(a) if a.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
            ip => ip,
        };
        let _ = TcpStream::connect_timeout(
            &SocketAddr::new(ip, self.shared.local.port()),
            Duration::from_secs(1),
        );
        true
    }

    /// Tells the clients the session is closed, shuts the sockets and joins the threads.
    pub fn close(self) {
        if self.shutdown() {
            loop {
                let h = self
                    .shared
                    .threads
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .pop();
                match h {
                    Some(h) => {
                        let _ = h.join();
                    }
                    None => break,
                }
            }
        }
    }
}

impl std::fmt::Debug for Host {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Host")
            .field("local", &self.shared.local)
            .finish_non_exhaustive()
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::{encode_to_host, write_frame};
    use crate::msg::GameMode;

    pub(crate) fn check() -> Hello {
        Hello {
            protocol: PROTOCOL_VERSION,
            build: "t".into(),
            profile: "stock".into(),
            layers: vec![],
            fingerprint: 1,
            name: String::new(),
            password: String::new(),
        }
    }

    #[test]
    fn silent_client_times_out() {
        let host = Host::open_with(
            HostConfig {
                bind: "127.0.0.1:0".parse().unwrap(),
                settings: SessionSettings {
                    max_players: 4,
                    mode: GameMode::default(),
                    ..SessionSettings::default()
                },
                host_name: "h".into(),
                check: check(),
            },
            Duration::from_millis(300),
        )
        .unwrap();
        let mut s = TcpStream::connect(host.local_addr()).unwrap();
        let mut hello = check();
        hello.name = "quiet".into();
        write_frame(&mut s, &encode_to_host(&ToHost::Hello(hello))).unwrap();
        let w = decode_welcome(&mut s);
        assert!(matches!(w, ToClient::Welcome { .. }));
        let ev = host.events().recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(ev, HostEvent::Joined(PlayerId(1)));
        let ev = host.events().recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(ev, HostEvent::Left(PlayerId(1), LeaveReason::Timeout));
        host.close();
    }

    fn decode_welcome(s: &mut TcpStream) -> ToClient {
        let p = read_frame(s).unwrap();
        crate::codec::decode_to_client(&p).unwrap()
    }
}
