//! A connection to a host (ADR 0025): connects, says hello, then receives on a thread.

use std::io::{self, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::codec::{
    FrameReader, decode_to_client, encode_to_host, framed, read_frame, write_frame,
};
use crate::msg::{DEFAULT_PORT, Hello, PlayerId, Refusal, SessionSettings, ToClient, ToHost};

/// How often the client pings (keeps the host's keep-alive and measures the round trip).
pub const PING_EVERY: Duration = Duration::from_secs(2);

/// How often the reader looks up from its socket.
const POLL: Duration = Duration::from_millis(100);

/// Low 48 bits of a ping's value: the client's send time in milliseconds; the top 16 bits
/// carry the last round trip it measured (the host reads that as the player's ping).
const PING_TIME_MASK: u64 = (1 << 48) - 1;

/// What the client hears.
#[derive(Debug, Clone, PartialEq)]
pub enum ClientEvent {
    /// A host message (Pong is taken here and never shown).
    Message(ToClient),
    /// The connection is gone, with the reason (not sent after Closed or Kicked).
    Lost(String),
}

/// Why joining failed.
#[derive(Debug, thiserror::Error)]
pub enum JoinError {
    /// The connection failed.
    #[error("connection failed: {0}")]
    Io(#[from] io::Error),
    /// The host refused the hello.
    #[error("the host refused: {0:?}")]
    Refused(Refusal),
    /// The host sent something unexpected.
    #[error("protocol error: {0}")]
    Protocol(String),
    /// No answer in time.
    #[error("timed out")]
    Timeout,
}

/// A handle that sends to the host from any thread.
#[derive(Debug, Clone)]
pub struct ClientSender {
    tx: Sender<Arc<Vec<u8>>>,
}

impl ClientSender {
    /// Queues a message (dropped when the connection is gone).
    pub fn send(&self, m: &ToHost) {
        let _ = self.tx.send(Arc::new(framed(&encode_to_host(m))));
    }
}

/// A joined session, from the client's side.
pub struct Client {
    you: PlayerId,
    settings: SessionSettings,
    events: Receiver<ClientEvent>,
    sender: Option<ClientSender>,
    stream: TcpStream,
    stop: Arc<AtomicBool>,
    stop_tx: Sender<()>,
    ping_ms: Arc<AtomicU64>,
    threads: Mutex<Vec<JoinHandle<()>>>,
}

/// Turns "host:port", "host", "1.2.3.4" or "[::1]:5" into addresses (default port when
/// none is given).
fn resolve(addr: &str) -> io::Result<Vec<SocketAddr>> {
    let addr = addr.trim();
    if let Ok(a) = addr.parse::<SocketAddr>() {
        return Ok(vec![a]);
    }
    if let Ok(ip) = addr.trim_matches(['[', ']']).parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(ip, DEFAULT_PORT)]);
    }
    let found: Vec<SocketAddr> = if let Some((host, port)) = addr.rsplit_once(':')
        && let Ok(port) = port.parse::<u16>()
    {
        (host, port).to_socket_addrs()?.collect()
    } else {
        (addr, DEFAULT_PORT).to_socket_addrs()?.collect()
    };
    if found.is_empty() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "no address found"));
    }
    Ok(found)
}

fn is_timeout(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}

impl Client {
    /// Connects and says hello; blocks until the host's Welcome or refusal.
    ///
    /// # Errors
    /// [`JoinError`]: the connection, a refusal, an odd answer or no answer in `timeout`.
    pub fn connect(addr: &str, hello: Hello, timeout: Duration) -> Result<Client, JoinError> {
        let timeout = timeout.max(Duration::from_millis(1));
        let mut last = io::Error::new(io::ErrorKind::NotFound, "no address");
        let mut found = None;
        for a in resolve(addr)? {
            match TcpStream::connect_timeout(&a, timeout) {
                Ok(s) => {
                    found = Some(s);
                    break;
                }
                Err(e) => last = e,
            }
        }
        let Some(mut stream) = found else {
            return Err(if is_timeout(&last) {
                JoinError::Timeout
            } else {
                JoinError::Io(last)
            });
        };
        let _ = stream.set_nodelay(true);
        stream.set_write_timeout(Some(timeout.max(Duration::from_secs(5))))?;
        write_frame(&mut stream, &encode_to_host(&ToHost::Hello(hello)))?;
        stream.set_read_timeout(Some(timeout))?;
        let first = match read_frame(&mut stream) {
            Ok(p) => decode_to_client(&p).map_err(|e| JoinError::Protocol(e.to_string()))?,
            Err(crate::codec::CodecError::Io(e)) if is_timeout(&e) => {
                return Err(JoinError::Timeout);
            }
            Err(crate::codec::CodecError::Io(e)) => return Err(JoinError::Io(e)),
            Err(e) => return Err(JoinError::Protocol(e.to_string())),
        };
        let (you, settings) = match first {
            ToClient::Welcome { you, settings } => (you, settings),
            ToClient::Refused(r) => return Err(JoinError::Refused(r)),
            other => return Err(JoinError::Protocol(format!("unexpected {other:?}"))),
        };
        stream.set_read_timeout(None)?;

        let (etx, erx) = mpsc::channel();
        let (wtx, wrx) = mpsc::channel::<Arc<Vec<u8>>>();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let stop = Arc::new(AtomicBool::new(false));
        let ping_ms = Arc::new(AtomicU64::new(0));
        let start = Instant::now();

        let mut threads = Vec::new();
        // Reader.
        let mut rs = stream.try_clone()?;
        let (rstop, rping, rtx) = (Arc::clone(&stop), Arc::clone(&ping_ms), etx);
        threads.push(thread::spawn(move || {
            let mut ended = false;
            let mut frames = FrameReader::new();
            let _ = rs.set_read_timeout(Some(POLL));
            let why = loop {
                let payload = match frames.poll(&mut rs) {
                    Ok(Some(p)) => p,
                    Ok(None) => {
                        if rstop.load(Ordering::SeqCst) {
                            break String::from("closed");
                        }
                        continue;
                    }
                    Err(e) => break e.to_string(),
                };
                match decode_to_client(&payload) {
                    Ok(ToClient::Pong(v)) => {
                        let now = u64::try_from(start.elapsed().as_millis()).unwrap_or(0);
                        let rtt = now.saturating_sub(v & PING_TIME_MASK);
                        rping.store(rtt.min(u64::from(u16::MAX)), Ordering::SeqCst);
                    }
                    Ok(m) => {
                        ended |= matches!(m, ToClient::Closed | ToClient::Kicked);
                        if rtx.send(ClientEvent::Message(m)).is_err() {
                            return;
                        }
                    }
                    Err(e) => break format!("bad message: {e}"),
                }
            };
            if !ended && !rstop.load(Ordering::SeqCst) {
                let _ = rtx.send(ClientEvent::Lost(why));
            }
            let _ = rs.shutdown(Shutdown::Both);
        }));
        // Writer: drains its queue, then closes the socket.
        let mut ws = stream.try_clone()?;
        threads.push(thread::spawn(move || {
            while let Ok(f) = wrx.recv() {
                if ws.write_all(&f).is_err() {
                    break;
                }
            }
            let _ = ws.flush();
            let _ = ws.shutdown(Shutdown::Both);
        }));
        // Pinger.
        let ptx = ClientSender { tx: wtx.clone() };
        let pping = Arc::clone(&ping_ms);
        threads.push(thread::spawn(move || {
            loop {
                let now = u64::try_from(start.elapsed().as_millis()).unwrap_or(0);
                let v = (pping.load(Ordering::SeqCst) << 48) | (now & PING_TIME_MASK);
                ptx.send(&ToHost::Ping(v));
                match stop_rx.recv_timeout(PING_EVERY) {
                    Err(RecvTimeoutError::Timeout) => {}
                    _ => return,
                }
            }
        }));

        Ok(Client {
            you,
            settings,
            events: erx,
            sender: Some(ClientSender { tx: wtx }),
            stream,
            stop,
            stop_tx,
            ping_ms,
            threads: Mutex::new(threads),
        })
    }

    /// This player's number.
    #[must_use]
    pub fn you(&self) -> PlayerId {
        self.you
    }

    /// The settings from the Welcome (later ones arrive in Lobby messages).
    #[must_use]
    pub fn settings(&self) -> SessionSettings {
        self.settings.clone()
    }

    /// A sending handle that can go to another thread.
    #[must_use]
    pub fn sender(&self) -> ClientSender {
        self.sender.clone().unwrap_or_else(|| ClientSender {
            tx: mpsc::channel().0,
        })
    }

    /// Sends a message to the host.
    pub fn send(&self, m: &ToHost) {
        if let Some(s) = &self.sender {
            s.send(m);
        }
    }

    /// The event channel.
    #[must_use]
    pub fn events(&self) -> &Receiver<ClientEvent> {
        &self.events
    }

    /// Takes the event receiver (for another thread to block on); afterwards
    /// [`Client::events`] is an empty channel.
    pub fn take_events(&mut self) -> Receiver<ClientEvent> {
        std::mem::replace(&mut self.events, mpsc::channel().1)
    }

    /// The last round trip measured, in milliseconds.
    #[must_use]
    pub fn ping_ms(&self) -> u16 {
        u16::try_from(self.ping_ms.load(Ordering::SeqCst)).unwrap_or(u16::MAX)
    }

    fn shutdown(&mut self, leave: bool) {
        if self.stop.swap(true, Ordering::SeqCst) {
            return;
        }
        if leave {
            self.send(&ToHost::Leave);
        }
        let _ = self.stop_tx.send(());
        // Dropping our sender lets the writer drain (Leave included), then close.
        self.sender = None;
        if !leave {
            let _ = self.stream.shutdown(Shutdown::Both);
        }
    }

    /// Sends Leave and shuts the connection down.
    pub fn close(mut self) {
        self.shutdown(true);
        let threads = std::mem::take(&mut *self.threads.lock().unwrap_or_else(|e| e.into_inner()));
        // The pinger holds a sender too; it ends on the stop signal, then the writer follows.
        for t in threads {
            let _ = t.join();
        }
    }
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("you", &self.you)
            .finish_non_exhaustive()
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.shutdown(true);
    }
}
