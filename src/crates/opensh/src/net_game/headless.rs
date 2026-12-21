//! A battle without the window (`--host`, `--join`; the tests): the lobby taken care of
//! (every client ready at once, the host starting when the players are in), each machine's
//! simulation thread in lockstep with its pump, scripted orders for the machine's own boat.
//! `run` prints the end state's hashes, so two processes can be compared.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use opensh_net::client::{Client, ClientEvent};
use opensh_net::host::{Host, HostConfig};
use opensh_net::{GameMode, SessionSettings, Start, ToClient, ToHost};
use opensh_sim::{Command, Order, Snapshot, Tick, UnitId};

use super::battle::{self, BattleSpec, Player, Prep};
use super::lockstep::{Lockstep, NetControl, NetStatus, SharedHost, lock};
use super::pump::{self, Inbox, Pump};
use crate::sim_thread::{ReplayMode, SimControl, SimThread};

/// How long a lobby waits for players, the start or an answer.
pub const LOBBY_WAIT: Duration = Duration::from_secs(120);
/// How long the host waits after its end for the clients to reach it.
const END_WAIT: Duration = Duration::from_secs(30);

/// The host's session before the battle.
#[derive(Debug)]
pub struct HostLobby {
    /// The session.
    pub host: SharedHost,
    /// What the battle is prepared with.
    pub prep: Prep,
}

impl HostLobby {
    /// Opens a session on `bind` (`0.0.0.0:<port>`; port 0: any) with `settings`.
    pub fn open(prep: Prep, bind: &str, settings: SessionSettings, name: &str) -> Result<Self> {
        let check = super::lobby::hello(&prep.vfs, &prep.rules, prep.floor.is_none(), "", "");
        let host = Host::open(HostConfig {
            bind: bind
                .parse()
                .with_context(|| format!("the address `{bind}`"))?,
            settings,
            host_name: name.to_string(),
            check,
        })
        .with_context(|| format!("opening a session on {bind}"))?;
        tracing::info!("multiplayer: hosting on {}", host.local_addr());
        Ok(Self {
            host: Arc::new(std::sync::Mutex::new(host)),
            prep,
        })
    }

    /// The port listened on.
    pub fn port(&self) -> u16 {
        lock(&self.host).local_addr().port()
    }

    /// Waits until `players` (the host included) are in and every client is ready.
    pub fn wait_ready(&self, players: usize, timeout: Duration) -> Result<()> {
        let end = Instant::now() + timeout;
        loop {
            let (all, ready) = {
                let h = lock(&self.host);
                let _ = h.try_events();
                let list = h.players();
                let ready = list.iter().skip(1).all(|p| p.ready);
                (list.len(), ready)
            };
            if all >= players && ready {
                return Ok(());
            }
            if Instant::now() > end {
                bail!("{all} of {players} players in after {timeout:?}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Locks the session, builds the battle from the lobby (players in lobby order, their
    /// boat and crew choices where the settings allow them) and sends its start.
    pub fn start(&self, lang: &str, seed: u64, lock_secs: u8) -> Result<Start> {
        let (players, settings) = {
            let h = lock(&self.host);
            h.lock(lock_secs);
            (h.players(), h.settings())
        };
        let spec = BattleSpec {
            mode: settings.mode.clone(),
            difficulty: settings.difficulty,
            lang: lang.to_string(),
            seed,
            players: players
                .iter()
                .map(|p| Player {
                    id: p.id,
                    class: settings
                        .boat_choice
                        .then(|| p.boat.clone())
                        .filter(|b| !b.is_empty()),
                    crew: settings.crew_choice.then_some(p.crew),
                })
                .collect(),
            unlimited_torpedoes: settings.unlimited_torpedoes,
            rules: settings.rules,
        };
        let start = battle::build(&self.prep.vfs, &self.prep.rules, &spec)?;
        lock(&self.host).broadcast(&ToClient::Start(start.clone()));
        Ok(start)
    }

    /// The host's machine in the battle `start`, at `compression`.
    pub fn machine(self, start: &Start, compression: u32) -> Result<Machine> {
        let loaded = battle::rebuild_prepared(&self.prep, &start.mission, &start.save)?;
        let profile =
            crate::campaign::career::save_profile(&self.prep.vfs, self.prep.rules.profile);
        let lockstep = Lockstep::lead(
            Arc::clone(&self.host),
            start.seats.clone(),
            profile,
            Tick(start.tick),
        );
        let me = lockstep.viewer();
        let sim = SimThread::spawn_with(
            loaded.scenario.state,
            compression,
            false,
            None,
            ReplayMode::Net(Box::new(lockstep)),
        )?;
        let inbox = Inbox::default();
        let pump = pump::host(
            Arc::clone(&self.host),
            sim.sender(),
            start.seats.clone(),
            inbox.clone(),
        )?;
        Ok(Machine {
            pump: Some(pump),
            sim: Some(sim),
            session: Some(Session::Host(self.host)),
            me,
            start: Tick(start.tick),
            inbox,
            latest: None,
            compression: 0,
        })
    }
}

/// A client's connection before the battle.
#[derive(Debug)]
pub struct ClientLobby {
    /// The connection.
    pub client: Client,
    /// What the battle is prepared with.
    pub prep: Prep,
}

impl ClientLobby {
    /// Joins the host at `address` as `name`.
    pub fn join(prep: Prep, address: &str, name: &str, password: &str) -> Result<Self> {
        let hello =
            super::lobby::hello(&prep.vfs, &prep.rules, prep.floor.is_none(), name, password);
        let client = Client::connect(address, hello, Duration::from_secs(10))
            .map_err(|e| anyhow!("joining {address}: {e}"))?;
        Ok(Self { client, prep })
    }

    /// Says ready and waits for the battle's start.
    pub fn wait_start(&self, timeout: Duration) -> Result<Start> {
        self.client.send(&ToHost::Ready(true));
        let end = Instant::now() + timeout;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                bail!("no start after {timeout:?}");
            }
            match self.client.events().recv_timeout(left) {
                Ok(ClientEvent::Message(ToClient::Start(s))) => return Ok(s),
                Ok(ClientEvent::Message(ToClient::Closed)) => bail!("the host closed"),
                Ok(ClientEvent::Message(ToClient::Kicked)) => bail!("kicked"),
                Ok(ClientEvent::Lost(why)) => bail!("connection lost: {why}"),
                Ok(_) => {}
                Err(_) => bail!("no start after {timeout:?}"),
            }
        }
    }

    /// The client's machine in the battle `start`, asking for `compression`.
    pub fn machine(mut self, start: &Start, compression: u32) -> Result<Machine> {
        let loaded = battle::rebuild_prepared(&self.prep, &start.mission, &start.save)?;
        let you = self.client.you();
        let lockstep = Lockstep::follow(
            self.client.sender(),
            start.seats.clone(),
            you,
            Tick(start.tick),
        );
        let me = lockstep.viewer();
        let sim = SimThread::spawn_with(
            loaded.scenario.state,
            compression,
            false,
            None,
            ReplayMode::Net(Box::new(lockstep)),
        )?;
        sim.send(SimControl::Compression(compression));
        let inbox = Inbox::default();
        let pump = pump::client(
            self.client.take_events(),
            sim.sender(),
            self.prep.clone(),
            start.mission.clone(),
            inbox.clone(),
        )?;
        Ok(Machine {
            pump: Some(pump),
            sim: Some(sim),
            session: Some(Session::Client(Box::new(self.client))),
            me,
            start: Tick(start.tick),
            inbox,
            latest: None,
            compression: 0,
        })
    }
}

/// The machine's session.
#[derive(Debug)]
enum Session {
    Host(SharedHost),
    Client(Box<Client>),
}

/// One machine in a battle without the window.
#[derive(Debug)]
pub struct Machine {
    pump: Option<Pump>,
    sim: Option<SimThread>,
    session: Option<Session>,
    /// This machine's boat.
    pub me: Option<UnitId>,
    /// The start's tick.
    pub start: Tick,
    /// The battle's news.
    pub inbox: Inbox,
    latest: Option<Arc<Snapshot>>,
    /// The compression of the last publish taken (0: paused).
    compression: u32,
}

impl Machine {
    fn sim(&self) -> &SimThread {
        self.sim
            .as_ref()
            .expect("the simulation runs until the machine leaves or drops")
    }

    /// Sends a message to the simulation thread.
    pub fn send(&self, m: SimControl) {
        self.sim().send(m);
    }

    /// Gives a command to this machine's boat.
    pub fn order(&self, command: Command) {
        if let Some(unit) = self.me {
            self.send(SimControl::Order(Order { unit, command }));
        }
    }

    /// The lockstep's status.
    pub fn status(&self) -> Result<NetStatus> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.send(SimControl::Net(NetControl::Status(tx)));
        rx.recv_timeout(Duration::from_secs(10))
            .map_err(|_| anyhow!("the simulation thread does not answer"))
    }

    /// Every seat's results.
    pub fn results(&self) -> Result<Vec<super::results::SeatResult>> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.send(SimControl::Net(NetControl::Results(tx)));
        rx.recv_timeout(Duration::from_secs(10))
            .map_err(|_| anyhow!("the simulation thread does not answer"))
    }

    /// The newest snapshot (the publishes are taken).
    pub fn latest(&mut self) -> Option<Arc<Snapshot>> {
        if let Some(p) = self.sim().drain() {
            self.latest = Some(p.snapshot);
            self.compression = if p.paused { 0 } else { p.compression };
        }
        self.latest.clone()
    }

    /// The compression this machine ran at its last publish taken by [`Machine::latest`]
    /// (a client: the host's; 0: paused).
    pub fn compression(&self) -> u32 {
        self.compression
    }

    /// Runs until the simulation reaches `end` (it holds there), calling `each` with every
    /// new snapshot (to give orders). A client also ends when the host is gone and every
    /// tick it allowed has run.
    pub fn run_to(
        &mut self,
        end: Tick,
        timeout: Duration,
        mut each: impl FnMut(&Machine, &Snapshot),
    ) -> Result<NetStatus> {
        self.send(SimControl::Net(NetControl::StopAt(end)));
        let deadline = Instant::now() + timeout;
        let mut seen = None;
        loop {
            if let Some(s) = self.latest()
                && seen != Some(s.tick)
            {
                seen = Some(s.tick);
                each(self, &s);
            }
            let st = self.status()?;
            if st.tick >= end.0 || (st.ended && st.tick >= st.allowed) {
                return Ok(st);
            }
            if Instant::now() > deadline {
                bail!("tick {} of {} after {timeout:?}", st.tick, end.0);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// A chat line from this machine's player (cut to `opensh_net::MAX_CHAT_BYTES` on the
    /// wire): the host's goes to every client, a client's through the host to all (its own
    /// comes back to it).
    pub fn chat(&self, text: &str) {
        match &self.session {
            Some(Session::Host(h)) => lock(h).chat(text),
            Some(Session::Client(c)) => c.send(&ToHost::Chat(text.to_string())),
            None => {}
        }
    }

    /// This machine leaves the battle: its pump and simulation stop, then a client says
    /// Leave (the host tells the others; the boat stays under no orders) and the host
    /// closes the session for all (each client's battle ends, `NetStatus::ended`).
    pub fn leave(&mut self) {
        self.pump = None;
        self.sim = None;
        match self.session.take() {
            Some(Session::Host(h)) => match Arc::try_unwrap(h) {
                Ok(m) => m
                    .into_inner()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .close(),
                Err(h) => lock(&h).broadcast(&ToClient::Closed),
            },
            Some(Session::Client(c)) => c.close(),
            None => {}
        }
    }

    /// Whether this machine has left ([`Machine::leave`]).
    pub fn has_left(&self) -> bool {
        self.session.is_none()
    }

    /// Host: waits until every client acknowledged `tick` (or `timeout`).
    pub fn wait_clients(&self, tick: Tick, timeout: Duration) {
        let Some(Session::Host(h)) = &self.session else {
            return;
        };
        let end = Instant::now() + timeout;
        while Instant::now() < end && lock(h).slowest_ack().is_some_and(|a| a < tick.0) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        // The pump first (it feeds the thread), then the thread, then the session.
        self.pump = None;
        self.sim = None;
        if let Some(Session::Client(c)) = self.session.take() {
            c.close();
        }
    }
}

/// `--host [port] --mp-players N` or `--join <address>` with `--seconds`: plays a battle
/// headless (the host waits for N − 1 players, every client ready at once; scripted orders
/// for the machine's own boat) and prints the end state's hashes.
pub fn run(args: &crate::cli::Args, ticks: u64) -> Result<()> {
    let (vfs, profile) = crate::session::open_data(args)?;
    let rules = crate::profile::SetRules::of(&vfs, &profile);
    let floor = if args.no_land {
        None
    } else {
        crate::land::LandData::open(&vfs)
    };
    let prep = Prep {
        vfs,
        rules,
        profile,
        floor,
    };
    let script = match &args.script {
        Some(s) => crate::script::parse(s)?,
        None => Vec::new(),
    };
    let lang = opensh_formats::language::ENGLISH;
    let compression = crate::sim_thread::level_at_least(args.compression);
    let mut machine = match (&args.host, &args.join) {
        (Some(port), _) => {
            let mode = match &args.mp_mission {
                Some(m) => GameMode::Mission(m.clone()),
                None => GameMode::Generated(super::lobby::default_generated(args.seed)),
            };
            let settings = SessionSettings {
                name: "OpenSH".into(),
                max_players: args.mp_players.clamp(1, opensh_net::MAX_PLAYERS),
                mode,
                rules: super::lobby::args_rules(args)?,
                ..SessionSettings::default()
            };
            let lobby = HostLobby::open(
                prep,
                &format!("0.0.0.0:{}", port.unwrap_or(opensh_net::DEFAULT_PORT)),
                settings,
                &args.mp_name,
            )?;
            println!("multiplayer: hosting on port {}", lobby.port());
            lobby.wait_ready(usize::from(args.mp_players.max(1)), LOBBY_WAIT)?;
            let start = lobby.start(lang, args.seed, 0)?;
            lobby.machine(&start, compression)?
        }
        (None, Some(address)) => {
            let lobby = ClientLobby::join(prep, address, &args.mp_name, "")?;
            let start = lobby.wait_start(LOBBY_WAIT)?;
            lobby.machine(&start, compression)?
        }
        (None, None) => bail!("--host or --join"),
    };
    let end = Tick(machine.start.0 + ticks);
    let wall = Duration::from_secs_f64(
        crate::session::ticks_to_seconds(ticks) / f64::from(compression) * 4.0 + 60.0,
    );
    let mut next = 0;
    let status = machine.run_to(end, wall, |m, snap| {
        while next < script.len() && script[next].at <= snap.tick {
            match script[next].action.player() {
                Some(action) => {
                    for c in script_commands(snap, action) {
                        m.order(c);
                    }
                }
                None => tracing::warn!("multiplayer: a world order is not given in a battle"),
            }
            next += 1;
        }
    })?;
    machine.wait_clients(end, END_WAIT);
    println!(
        "multiplayer: tick {} state hash {:08x} full hash {:016x}, {} hashes checked, \
         {} out of step, {} resyncs",
        status.tick,
        status.state_hash,
        status.full_hash,
        status.checked,
        status.mismatches,
        status.resyncs
    );
    Ok(())
}

/// The commands of a scripted action for the snapshot's own boat (as keys would give them;
/// the attack stations' and the guns' actions are not scripted in a battle).
pub fn script_commands(snap: &Snapshot, action: crate::controls::Action) -> Vec<Command> {
    use crate::controls::{Action, FireControl, Instruments};
    let Some(player) = snap.player.as_ref() else {
        return Vec::new();
    };
    let Some(boat) = snap.unit(player.id) else {
        return Vec::new();
    };
    let at = Instruments {
        player,
        heading: boat.heading,
        depth: player.keel_depth,
        periscope_depth: opensh_sim::orders::periscope_depth(player),
        view_bearing: boat.heading,
    };
    // The torpedo settings are the TDC's own.
    let tdc = player.tdc.as_ref().map(|t| &t.tdc);
    let fire = &tdc.map_or_else(FireControl::default, FireControl::from_tdc);
    match action {
        Action::Attack(_) | Action::Gun(_) => {
            tracing::warn!("multiplayer: scripted {action:?} is not given in a battle");
            Vec::new()
        }
        Action::Fire(spec) => crate::controls::fire_through_tdc(&spec, &at, fire)
            .unwrap_or_else(|| crate::controls::to_commands(action, &at, fire)),
        _ => crate::controls::to_commands(action, &at, fire),
    }
}
