//! The window's multiplayer session (`documentation/game/multiplayer.md`): the pages'
//! actions ([`NetAction`]) on the session, the lobby's news into the pages' models
//! ([`NetData`]), the battle's start, chat, the boat's loss and the results.
//!
//! [`NetGame`] knows nothing of the window: it changes the models and answers with
//! [`Out`]s the window carries out (refresh or open a page, load the battle, a line for the
//! message log, back to the game, end it).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use opensh_net::client::{Client, ClientEvent, JoinError};
use opensh_net::host::{Host, HostConfig, HostEvent};
use opensh_net::{PlayerId, PlayerInfo, Refusal, Seat, SessionSettings, Start, ToClient, ToHost};
use opensh_sim::Tick;
use opensh_ui::screens::frontend::net::{
    NetAction, NetChatModel, NetData, NetMission, NetNotice, NetPage, SessionSettingsModel,
};

use super::battle::{self, BattleSpec, MultiMission, Player, Prep};
use super::lobby::{self, BoatClass};
use super::lockstep::{Lockstep, SharedHost, lock};
use super::pump::{self, Ended, Inbox, News, Pump};
use super::results::{self, SeatResult, Words};
use crate::session::{Loaded, MissionInfo};
use crate::sim_thread::SimControl;

mod in_battle;

/// The host's countdown between Start and the battle (*our choice*: the clients see the
/// session locked, "Synchronizing", before the start arrives).
pub const LOCK_SECONDS: u8 = 3;
/// How long joining waits for the host's answer (*our choice*).
pub const JOIN_TIMEOUT: Duration = Duration::from_secs(5);
/// The in-battle chat key: the data binds none (*our choice*: `\`, free in every set's
/// key table).
pub const CHAT_KEY: &str = "Backslash";

/// What the window does for the session.
#[derive(Debug)]
pub enum Out {
    /// The page on top shows the models again.
    Refresh,
    /// Opens a page.
    Open(NetPage),
    /// Closes the multiplayer page on top.
    Close,
    /// Loads the battle (the session's own start: no save source).
    Load(Box<Loaded>),
    /// A line for the game's message log.
    Log(String),
    /// A notice for the game's message log (the data's line).
    Notice(NetNotice),
    /// Back to the game (the chat or the final page closed).
    Resume,
    /// Leaves the game (return to base, the session gone).
    EndGame,
}

/// The session's phase.
enum Phase {
    /// No session.
    Idle,
    /// Hosting the lobby; `starting`: the countdown's end.
    Hosting {
        host: SharedHost,
        starting: Option<Instant>,
    },
    /// Joined a lobby.
    Joined {
        client: Box<Client>,
        players: Vec<PlayerInfo>,
        settings: SessionSettings,
    },
    /// In battle.
    Battle(Box<Battle>),
}

/// The machine's session in battle.
enum Session {
    Host(SharedHost),
    Client(Box<Client>),
}

/// What a worker thread does for the session while the pages keep drawing: the result
/// comes back as a message the next [`NetGame::poll`] takes.
enum Pending {
    /// Connecting to a host and waiting for its answer.
    Join(JoinJob),
    /// The host building the battle (mission, generated compose, start save, rebuild).
    Host(HostJob),
    /// A client rebuilding the battle from the host's start.
    Client(ClientJob),
}

/// A join in progress.
struct JoinJob {
    rx: Receiver<Result<Client, JoinError>>,
    address: String,
    full: String,
    /// The join came with a password (a second refusal for it is a wrong password).
    password_given: bool,
}

/// The host's battle being built.
struct HostJob {
    rx: Receiver<anyhow::Result<(Start, Loaded)>>,
    players: Vec<PlayerInfo>,
}

/// A client's battle being rebuilt.
struct ClientJob {
    rx: Receiver<anyhow::Result<Loaded>>,
    start: Start,
}

/// A worker's answer: `None` while it works, `Some(None)` when it ended without one.
fn answer<T>(rx: &Receiver<T>) -> Option<Option<T>> {
    match rx.try_recv() {
        Ok(v) => Some(Some(v)),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(None),
    }
}

/// A battle running.
struct Battle {
    session: Session,
    seats: Vec<Seat>,
    names: BTreeMap<PlayerId, String>,
    free_chat: bool,
    mission: String,
    inbox: Inbox,
    /// The lockstep until the simulation thread takes it.
    lockstep: Option<Box<Lockstep>>,
    /// The client's session events until the pump takes them.
    events: Option<std::sync::mpsc::Receiver<ClientEvent>>,
    pump: Option<Pump>,
    /// The session ended under the battle.
    ended: bool,
}

/// The window's multiplayer session.
pub struct NetGame {
    prep: Prep,
    lang: String,
    port: u16,
    /// The address Create game listens on (all interfaces; the tests: loopback).
    bind: std::net::IpAddr,
    seed: u64,
    name: String,
    missions: Vec<MultiMission>,
    boats: Vec<BoatClass>,
    phase: Phase,
    /// The host's own choices in the lobby.
    own: (String, u8),
    chat: Vec<String>,
    /// The last lobby shown (players), to refresh only on change.
    shown: Vec<PlayerInfo>,
    /// The results of the battle this machine left, until the pages show them.
    results: Option<Vec<SeatResult>>,
    /// The mission clock of the battle this machine left (the results' times).
    clock: Option<MissionInfo>,
    /// Work a worker thread does for the session.
    pending: Option<Pending>,
    /// The game rules this machine hosts with (the window's settings, [`NetGame::set_rules`]).
    rules: opensh_net::GameRules,
}

impl std::fmt::Debug for NetGame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NetGame")
            .field("name", &self.name)
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

impl NetGame {
    /// A session controller: the data, the text language, the port Create game listens
    /// on and the battles' seed.
    pub fn new(prep: Prep, lang: &str, port: u16, seed: u64) -> Self {
        let missions = battle::list_missions(&prep.vfs, lang);
        let boats = lobby::boat_classes(&prep.vfs);
        Self {
            prep,
            lang: lang.to_string(),
            port,
            bind: std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED),
            seed,
            name: String::new(),
            missions,
            boats,
            phase: Phase::Idle,
            own: (String::new(), 1),
            chat: Vec::new(),
            shown: Vec::new(),
            results: None,
            clock: None,
            pending: None,
            rules: opensh_net::GameRules::default(),
        }
    }

    /// The game rules this machine hosts with (the window's fidelity setting); a lobby
    /// hosted now takes them at once and tells everyone.
    pub fn set_rules(&mut self, rules: opensh_net::GameRules) {
        if rules == self.rules {
            return;
        }
        if let Phase::Hosting { host, .. } = &self.phase {
            let h = lock(host);
            let settings = SessionSettings {
                rules: rules.clone(),
                ..h.settings()
            };
            h.set_settings(settings);
        }
        self.rules = rules;
    }

    /// Create game listens on `ip` instead of every interface (the tests: loopback).
    pub fn listen_on(&mut self, ip: std::net::IpAddr) {
        self.bind = ip;
    }

    /// The port this machine's session listens on while it hosts.
    pub fn hosting_port(&self) -> Option<u16> {
        match &self.phase {
            Phase::Hosting { host, .. } => Some(lock(host).local_addr().port()),
            Phase::Battle(b) => match &b.session {
                Session::Host(h) => Some(lock(h).local_addr().port()),
                Session::Client(_) => None,
            },
            _ => None,
        }
    }

    /// Acts on a page's action.
    pub fn action(&mut self, a: NetAction, data: &mut NetData) -> Vec<Out> {
        match a {
            NetAction::SetName(n) => {
                self.name = n.clone();
                data.name.name = n;
                vec![Out::Refresh]
            }
            NetAction::Create => {
                self.settings_model(data);
                vec![Out::Refresh]
            }
            NetAction::Join { address, password } => self.join(&address, password, data),
            NetAction::ApplySettings(s) => self.create(&s, data),
            NetAction::Ready(r) => {
                self.send_own(Some(r), None, None);
                self.room(data);
                vec![Out::Refresh]
            }
            NetAction::Start => self.start(data),
            NetAction::Kick(row) => {
                if let Phase::Hosting { host, .. } = &self.phase {
                    let h = lock(host);
                    if let Some(p) = h.players().get(row).filter(|p| p.id != PlayerId(0)) {
                        h.kick(p.id);
                    }
                }
                Vec::new()
            }
            NetAction::PickBoat(row) => {
                let class = self.boats.get(row).map(|b| b.class.clone());
                self.send_own(None, class, None);
                Vec::new()
            }
            NetAction::PickCrew(g) => {
                let n = opensh_ui::screens::frontend::net::CrewGrade::ALL
                    .iter()
                    .position(|&x| x == g)
                    .unwrap_or(1);
                self.send_own(None, None, u8::try_from(n).ok());
                Vec::new()
            }
            NetAction::Chat(text) => self.say(text, data),
            NetAction::Leave | NetAction::ConfirmCancelServer => {
                self.close_session();
                vec![Out::Open(NetPage::Join)]
            }
            NetAction::ResultsDone => vec![Out::Open(NetPage::Join)],
            NetAction::ContinueAsObserver | NetAction::ChatClosed => {
                vec![Out::Close, Out::Resume]
            }
            NetAction::ReturnToBase => vec![Out::Close, Out::EndGame],
        }
    }

    /// The host's settings pages: the data's missions, the session's limits.
    fn settings_model(&self, data: &mut NetData) {
        let defaults = opensh_ui::screens::frontend::net::SessionSettings {
            server_name: self.name.clone(),
            players: 2,
            mission: (!self.missions.is_empty()).then_some(0),
            ..Default::default()
        };
        data.settings = SessionSettingsModel {
            draft: defaults.clone(),
            defaults,
            missions: self
                .missions
                .iter()
                .map(|m| NetMission {
                    name: m.title.clone(),
                    description: m.briefing.clone(),
                })
                .collect(),
            max_players: u32::from(opensh_net::MAX_PLAYERS),
        };
    }

    /// Hosts a session with the settings pages' choices.
    fn create(
        &mut self,
        s: &opensh_ui::screens::frontend::net::SessionSettings,
        data: &mut NetData,
    ) -> Vec<Out> {
        self.close_session();
        let settings = lobby::net_settings(s, &self.missions, self.seed, &self.rules);
        let check = lobby::hello(
            &self.prep.vfs,
            &self.prep.rules,
            self.prep.floor.is_none(),
            "",
            "",
        );
        let bind = std::net::SocketAddr::new(self.bind, self.port);
        match Host::open(HostConfig {
            bind,
            settings,
            host_name: self.name.clone(),
            check,
        }) {
            Ok(h) => {
                tracing::info!("multiplayer: hosting on {}", h.local_addr());
                self.own = (String::new(), 1);
                self.chat.clear();
                // A new room: nothing of the last one's status stays.
                data.room.notice = None;
                data.status = None;
                self.phase = Phase::Hosting {
                    host: Arc::new(std::sync::Mutex::new(h)),
                    starting: None,
                };
                self.room(data);
                vec![Out::Refresh]
            }
            Err(e) => {
                tracing::error!("multiplayer: hosting on {bind}: {e}");
                data.join.notice = Some(NetNotice::Other(format!("{bind}: {e}")));
                vec![Out::Open(NetPage::Join)]
            }
        }
    }

    /// Joins the host at `address` (`host[:port]`, the default port without one): the
    /// connection and the host's answer come on a worker thread, the join page shows
    /// "Connecting to ..." meanwhile; the answer is taken by [`NetGame::poll`].
    fn join(&mut self, address: &str, password: Option<String>, data: &mut NetData) -> Vec<Out> {
        self.close_session();
        let address = address.trim();
        if address.is_empty() || address.contains(char::is_whitespace) {
            data.join.notice = Some(NetNotice::BadAddress(address.to_string()));
            return vec![Out::Refresh];
        }
        let full = with_port(address);
        data.join.address = address.to_string();
        data.join.notice = Some(NetNotice::Connecting(address.to_string()));
        let (tx, rx) = mpsc::channel();
        let (prep, name, target) = (self.prep.clone(), self.name.clone(), full.clone());
        let word = password.clone().unwrap_or_default();
        let spawned = std::thread::Builder::new()
            .name("net-join".into())
            .spawn(move || {
                let hello =
                    lobby::hello(&prep.vfs, &prep.rules, prep.floor.is_none(), &name, &word);
                let _ = tx.send(Client::connect(&target, hello, JOIN_TIMEOUT));
            });
        if let Err(e) = spawned {
            tracing::error!("multiplayer: the join thread: {e}");
            data.join.notice = Some(NetNotice::CannotJoin);
            return vec![Out::Refresh];
        }
        self.pending = Some(Pending::Join(JoinJob {
            rx,
            address: address.to_string(),
            full,
            password_given: password.is_some(),
        }));
        vec![Out::Refresh]
    }

    /// The host's answer to a join.
    fn joined(
        &mut self,
        job: JoinJob,
        result: Result<Client, JoinError>,
        data: &mut NetData,
    ) -> Vec<Out> {
        let JoinJob {
            address,
            full,
            password_given,
            ..
        } = job;
        match result {
            Ok(c) => {
                tracing::info!("multiplayer: joined {full} as player {}", c.you().0);
                data.join.recent.retain(|a| *a != address);
                data.join.recent.insert(0, address);
                data.join.notice = None;
                data.room.notice = None;
                data.status = None;
                self.chat.clear();
                let settings = c.settings();
                self.phase = Phase::Joined {
                    client: Box::new(c),
                    players: Vec::new(),
                    settings,
                };
                self.room(data);
                vec![Out::Open(NetPage::Room)]
            }
            Err(JoinError::Refused(Refusal::Password)) if !password_given => {
                vec![Out::Open(NetPage::Password)]
            }
            Err(e) => {
                tracing::warn!("multiplayer: joining {full}: {e}");
                data.join.notice = Some(refusal_notice(&e));
                vec![Out::Open(NetPage::Join)]
            }
        }
    }

    /// The answer of the worker thread the session waits for, if it came.
    fn poll_pending(&mut self, data: &mut NetData) -> Option<Vec<Out>> {
        match self.pending.take()? {
            Pending::Join(job) => match answer(&job.rx) {
                None => {
                    self.pending = Some(Pending::Join(job));
                    None
                }
                Some(r) => {
                    let r = r.unwrap_or(Err(JoinError::Timeout));
                    Some(self.joined(job, r, data))
                }
            },
            Pending::Host(job) => match answer(&job.rx) {
                None => {
                    self.pending = Some(Pending::Host(job));
                    None
                }
                Some(r) => {
                    let r = r.unwrap_or_else(|| Err(anyhow::anyhow!("the build stopped")));
                    Some(self.host_built(job.players, r, data))
                }
            },
            Pending::Client(job) => match answer(&job.rx) {
                None => {
                    self.pending = Some(Pending::Client(job));
                    None
                }
                Some(r) => {
                    let r = r.unwrap_or_else(|| Err(anyhow::anyhow!("the rebuild stopped")));
                    Some(self.client_built(&job.start, r, data))
                }
            },
        }
    }

    /// This player's ready, boat or crew changed.
    fn send_own(&mut self, ready: Option<bool>, boat: Option<String>, crew: Option<u8>) {
        match &mut self.phase {
            Phase::Hosting { host, .. } => {
                if let Some(b) = boat {
                    self.own.0 = b;
                }
                if let Some(c) = crew {
                    self.own.1 = c;
                }
                lock(host).set_own(true, self.own.0.clone(), self.own.1);
            }
            Phase::Joined {
                client, players, ..
            } => {
                // The own row shows the choice at once (the host's lobby confirms it).
                let me = client.you();
                if let Some(own) = players.iter_mut().find(|p| p.id == me) {
                    own.ready = ready.unwrap_or(own.ready);
                    if let Some(b) = &boat {
                        own.boat.clone_from(b);
                    }
                    own.crew = crew.unwrap_or(own.crew);
                }
                if let Some(r) = ready {
                    client.send(&ToHost::Ready(r));
                }
                if let Some(b) = boat {
                    client.send(&ToHost::Boat(b));
                }
                if let Some(c) = crew {
                    client.send(&ToHost::Crew(c));
                }
            }
            _ => {}
        }
    }

    /// A chat line from this player.
    fn say(&mut self, text: String, data: &mut NetData) -> Vec<Out> {
        let text = text.trim().to_string();
        if text.is_empty() {
            return Vec::new();
        }
        match &self.phase {
            Phase::Hosting { host, .. } => lock(host).chat(&text),
            Phase::Joined { client, .. } => client.send(&ToHost::Chat(text.clone())),
            Phase::Battle(b) => match &b.session {
                Session::Host(h) => lock(h).chat(&text),
                Session::Client(c) => c.send(&ToHost::Chat(text.clone())),
            },
            Phase::Idle => return Vec::new(),
        }
        // A client's own line comes back from the host; the host's is its own.
        let mut out = Vec::new();
        if matches!(self.phase, Phase::Hosting { .. }) || self.hosting_battle() {
            let line = format!("{}: {text}", self.name);
            self.chat.push(line.clone());
            if self.in_battle() {
                out.push(Out::Log(line));
            }
        }
        self.room(data);
        data.chat.lines = self.chat.clone();
        out.push(Out::Refresh);
        out
    }

    fn hosting_battle(&self) -> bool {
        matches!(&self.phase, Phase::Battle(b) if matches!(b.session, Session::Host(_)))
    }

    /// The host's Start: every client ready, then the countdown.
    fn start(&mut self, data: &mut NetData) -> Vec<Out> {
        if self.pending.is_some() {
            return Vec::new();
        }
        let Phase::Hosting { host, starting } = &mut self.phase else {
            return Vec::new();
        };
        let h = lock(host);
        if h.players().iter().skip(1).any(|p| !p.ready) {
            data.room.notice = Some(NetNotice::WaitForReady);
            return vec![Out::Refresh];
        }
        h.lock(LOCK_SECONDS);
        *starting = Some(Instant::now() + Duration::from_secs(u64::from(LOCK_SECONDS)));
        data.room.notice = Some(NetNotice::Synchronizing);
        data.status = Some(NetNotice::Synchronizing);
        vec![Out::Refresh]
    }

    /// Ends the session this machine is in (a client leaves; the host closes it for all).
    pub fn close_session(&mut self) {
        // A worker still running ends on its own; its answer has no one to take it.
        self.pending = None;
        match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Idle => {}
            Phase::Hosting { host, .. } => close_host(host),
            Phase::Joined { client, .. } => client.close(),
            Phase::Battle(b) => {
                let Battle { session, pump, .. } = *b;
                drop(pump);
                match session {
                    Session::Host(h) => close_host(h),
                    Session::Client(c) => c.close(),
                }
            }
        }
        self.shown.clear();
    }

    /// The session's news: once a frame.
    pub fn poll(&mut self, data: &mut NetData) -> Vec<Out> {
        if let Some(out) = self.poll_pending(data) {
            return out;
        }
        match &mut self.phase {
            Phase::Idle => Vec::new(),
            Phase::Hosting { .. } => self.poll_host(data),
            Phase::Joined { .. } => self.poll_client(data),
            Phase::Battle(_) => self.poll_battle(data),
        }
    }

    fn poll_host(&mut self, data: &mut NetData) -> Vec<Out> {
        let Phase::Hosting { host, starting } = &self.phase else {
            return Vec::new();
        };
        let (events, players) = {
            let h = lock(host);
            (h.try_events(), h.players())
        };
        let mut changed = players != self.shown;
        for e in events {
            match e {
                HostEvent::Message(from, ToHost::Chat(text)) => {
                    let who = name_of(&players, from);
                    self.chat.push(format!("{who}: {text}"));
                    changed = true;
                }
                HostEvent::Left(p, _) => {
                    tracing::info!("multiplayer: player {} left the lobby", p.0);
                    changed = true;
                }
                _ => {}
            }
        }
        let due = starting.is_some_and(|t| Instant::now() >= t);
        if due && self.pending.is_none() {
            return self.host_battle(players, data);
        }
        if !changed {
            return Vec::new();
        }
        self.shown = players;
        self.room(data);
        vec![Out::Refresh]
    }

    fn poll_client(&mut self, data: &mut NetData) -> Vec<Out> {
        let Phase::Joined {
            client,
            players,
            settings,
        } = &mut self.phase
        else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut changed = false;
        while let Ok(e) = client.events().try_recv() {
            match e {
                ClientEvent::Message(ToClient::Lobby {
                    players: p,
                    settings: s,
                }) => {
                    *players = p;
                    *settings = s;
                    changed = true;
                }
                ClientEvent::Message(ToClient::Chat { from, text }) => {
                    self.chat
                        .push(format!("{}: {text}", name_of(players, from)));
                    changed = true;
                }
                ClientEvent::Message(ToClient::Locked(_)) => {
                    data.room.notice = Some(NetNotice::Synchronizing);
                    data.status = Some(NetNotice::Synchronizing);
                    changed = true;
                }
                ClientEvent::Message(ToClient::Start(start)) if self.pending.is_none() => {
                    return self.client_battle(&start, data);
                }
                ClientEvent::Message(ToClient::Kicked) => {
                    return self.dropped(NetNotice::Kicked, data);
                }
                ClientEvent::Message(ToClient::Closed) => {
                    return self.dropped(NetNotice::ServerClosed, data);
                }
                ClientEvent::Lost(why) => {
                    tracing::warn!("multiplayer: connection lost: {why}");
                    return self.dropped(NetNotice::ConnectionLost, data);
                }
                ClientEvent::Message(_) => {}
            }
        }
        if changed {
            self.room(data);
            out.push(Out::Refresh);
        }
        out
    }

    /// The lobby ended for this client: the join page with why.
    fn dropped(&mut self, why: NetNotice, data: &mut NetData) -> Vec<Out> {
        self.close_session();
        data.status = None;
        data.join.notice = Some(why);
        vec![Out::Open(NetPage::Join)]
    }

    /// The session room's model of the lobby.
    fn room(&self, data: &mut NetData) {
        let (players, settings, is_host, me) = match &self.phase {
            Phase::Hosting { host, .. } => {
                let h = lock(host);
                (h.players(), h.settings(), true, PlayerId(0))
            }
            Phase::Joined {
                client,
                players,
                settings,
            } => (players.clone(), settings.clone(), false, client.you()),
            _ => return,
        };
        let r = &mut data.room;
        r.players = lobby::room_players(&players, &self.boats);
        r.me = players.iter().position(|p| p.id == me).unwrap_or(0);
        r.is_host = is_host;
        r.boats = self.boats.iter().map(|b| b.label.clone()).collect();
        let own = players.iter().find(|p| p.id == me);
        r.boat = own.and_then(|p| {
            self.boats
                .iter()
                .position(|b| b.class.eq_ignore_ascii_case(&p.boat))
        });
        r.crew = lobby::grade(own.map_or(1, |p| p.crew));
        r.ready = own.is_some_and(|p| p.ready);
        r.chat = self.chat.clone();
        r.settings = lobby::ui_settings(&settings);
        r.rules = lobby::rules_lines(&settings.rules, &|id| lobby::own_word(&self.lang, id));
        r.mission = match &settings.mode {
            opensh_net::GameMode::Mission(name) => self
                .missions
                .iter()
                .find(|m| m.name.eq_ignore_ascii_case(name))
                .map_or_else(|| name.clone(), |m| m.title.clone()),
            opensh_net::GameMode::Generated(_) => String::new(),
        };
    }
}

impl Drop for NetGame {
    fn drop(&mut self) {
        self.close_session();
    }
}

/// Closes a host's session (it tells the clients).
fn close_host(host: SharedHost) {
    match Arc::try_unwrap(host) {
        Ok(m) => m
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .close(),
        // A pump still holds it: dropping the last one closes it.
        Err(h) => lock(&h).broadcast(&ToClient::Closed),
    }
}

/// `address` with the default port when it names none.
pub fn with_port(address: &str) -> String {
    let has_port = match address.rsplit_once(':') {
        // `[v6]:port` or `host:port`; a bare IPv6 address has several colons.
        Some((h, p)) => p.parse::<u16>().is_ok() && (h.ends_with(']') || !h.contains(':')),
        None => false,
    };
    if has_port {
        address.to_string()
    } else if address.contains(':') && !address.starts_with('[') {
        format!("[{address}]:{}", opensh_net::DEFAULT_PORT)
    } else {
        format!("{address}:{}", opensh_net::DEFAULT_PORT)
    }
}

/// The join page's line of a failed join.
fn refusal_notice(e: &JoinError) -> NetNotice {
    match e {
        JoinError::Refused(r) => match r {
            Refusal::Protocol | Refusal::Build | Refusal::Data => NetNotice::WrongVersion,
            Refusal::Password => NetNotice::WrongPassword,
            Refusal::Full => NetNotice::Full,
            Refusal::Started => NetNotice::SessionLocked,
        },
        JoinError::Io(_) | JoinError::Timeout | JoinError::Protocol(_) => NetNotice::CannotJoin,
    }
}

fn name_of(players: &[PlayerInfo], id: PlayerId) -> String {
    players
        .iter()
        .find(|p| p.id == id)
        .map_or_else(|| format!("#{}", id.0), |p| p.name.clone())
}

fn captain(names: &BTreeMap<PlayerId, String>, id: PlayerId) -> String {
    names
        .get(&id)
        .cloned()
        .unwrap_or_else(|| format!("#{}", id.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_get_the_default_port() {
        let d = opensh_net::DEFAULT_PORT;
        assert_eq!(with_port("10.0.0.2"), format!("10.0.0.2:{d}"));
        assert_eq!(with_port("10.0.0.2:5000"), "10.0.0.2:5000");
        assert_eq!(with_port("host.example"), format!("host.example:{d}"));
        assert_eq!(with_port("::1"), format!("[::1]:{d}"));
        assert_eq!(with_port("[::1]:7000"), "[::1]:7000");
    }

    #[test]
    fn refusals_become_notices() {
        assert_eq!(
            refusal_notice(&JoinError::Refused(Refusal::Data)),
            NetNotice::WrongVersion
        );
        assert_eq!(
            refusal_notice(&JoinError::Refused(Refusal::Started)),
            NetNotice::SessionLocked
        );
        assert_eq!(refusal_notice(&JoinError::Timeout), NetNotice::CannotJoin);
    }
}
