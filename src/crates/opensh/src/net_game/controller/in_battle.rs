//! The battle part of the window's session: the start built (host) or received (client),
//! the lockstep and the pump handed to the simulation thread, the battle's news, the
//! boat's loss and the results.

use super::*;

impl NetGame {
    /// Keeps the results of the battle being left (the game's state goes with it).
    pub fn hold_results(&mut self, results: Vec<SeatResult>) {
        self.results = Some(results);
    }

    /// Results wait to be shown.
    pub fn has_results(&self) -> bool {
        self.results.is_some()
    }

    /// A battle runs.
    pub fn in_battle(&self) -> bool {
        matches!(self.phase, Phase::Battle(_))
    }

    /// The lockstep for the battle's simulation thread (once).
    pub fn take_lockstep(&mut self) -> Option<Box<Lockstep>> {
        match &mut self.phase {
            Phase::Battle(b) => b.lockstep.take(),
            _ => None,
        }
    }

    /// The battle's simulation thread runs: the network pump starts feeding it.
    pub fn attach(&mut self, sim: Sender<SimControl>) {
        let Phase::Battle(b) = &mut self.phase else {
            return;
        };
        if b.pump.is_some() || b.lockstep.is_some() {
            return;
        }
        let started = match &b.session {
            Session::Host(h) => pump::host(Arc::clone(h), sim, b.seats.clone(), b.inbox.clone()),
            Session::Client(_) => match b.events.take() {
                Some(events) => pump::client(
                    events,
                    sim,
                    self.prep.clone(),
                    b.mission.clone(),
                    b.inbox.clone(),
                ),
                None => return,
            },
        };
        match started {
            Ok(p) => b.pump = Some(p),
            Err(e) => tracing::error!("multiplayer: starting the pump: {e}"),
        }
    }

    /// Whether the in-battle chat page may open; `Err`: the line for the message log.
    pub fn chat_allowed(&self) -> Result<(), NetNotice> {
        match &self.phase {
            Phase::Battle(b) if !b.ended && lobby::chat_allowed(b.free_chat, true) => Ok(()),
            Phase::Battle(_) => Err(NetNotice::NotAllowed),
            _ => Err(NetNotice::Disconnected),
        }
    }

    /// The chat page's model: the lines, blocked while the own boat is submerged.
    pub fn chat_model(&self, submerged: bool, data: &mut NetData) {
        data.chat = NetChatModel {
            lines: self.chat.clone(),
            blocked: submerged,
        };
    }

    /// The countdown is over: the battle is built, sent and loaded here.
    pub(super) fn host_battle(&mut self, players: Vec<PlayerInfo>, data: &mut NetData) -> Vec<Out> {
        let Phase::Hosting { host, .. } = &self.phase else {
            return Vec::new();
        };
        let host = Arc::clone(host);
        let settings = lock(&host).settings();
        let spec = BattleSpec {
            mode: settings.mode.clone(),
            difficulty: settings.difficulty,
            lang: self.lang.clone(),
            seed: self.seed,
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
        };
        let built = battle::build(&self.prep.vfs, &self.prep.rules, &spec).and_then(|start| {
            let loaded = battle::rebuild(
                &self.prep.vfs,
                &self.prep.rules,
                &start.mission,
                &start.save,
            )?;
            Ok((start, loaded))
        });
        let (start, loaded) = match built {
            Ok(b) => b,
            Err(e) => {
                tracing::error!("multiplayer: building the battle: {e:#}");
                lock(&host).broadcast(&ToClient::Closed);
                self.close_session();
                data.status = None;
                data.join.notice = Some(NetNotice::Other(format!("{e:#}")));
                return vec![Out::Open(NetPage::Join)];
            }
        };
        lock(&host).broadcast(&ToClient::Start(start.clone()));
        let profile =
            crate::campaign::career::save_profile(&self.prep.vfs, self.prep.rules.profile);
        let lockstep = Lockstep::lead(
            Arc::clone(&host),
            start.seats.clone(),
            profile,
            Tick(start.tick),
        );
        self.begin(
            Session::Host(host),
            &start,
            &players,
            settings.free_chat,
            lockstep,
            None,
        );
        data.status = None;
        // The loading screen's line: the generated battle was built here.
        let mut out = Vec::new();
        if matches!(settings.mode, opensh_net::GameMode::Generated(_)) {
            out.push(Out::Notice(NetNotice::Generating));
        }
        out.push(Out::Load(Box::new(loaded)));
        out
    }

    /// The host's start arrived: the battle is rebuilt and loaded here.
    pub(super) fn client_battle(&mut self, start: &Start, data: &mut NetData) -> Vec<Out> {
        let Phase::Joined {
            players, settings, ..
        } = &self.phase
        else {
            return Vec::new();
        };
        let (players, free_chat) = (players.clone(), settings.free_chat);
        data.status = None;
        let loaded = match battle::rebuild(
            &self.prep.vfs,
            &self.prep.rules,
            &start.mission,
            &start.save,
        ) {
            Ok(l) => l,
            Err(e) => {
                tracing::error!("multiplayer: the battle's start: {e:#}");
                return self.dropped(NetNotice::CannotJoin, data);
            }
        };
        let Phase::Joined { mut client, .. } = std::mem::replace(&mut self.phase, Phase::Idle)
        else {
            return Vec::new();
        };
        let events = client.take_events();
        let lockstep = Lockstep::follow(
            client.sender(),
            start.seats.clone(),
            client.you(),
            Tick(start.tick),
        );
        self.begin(
            Session::Client(client),
            start,
            &players,
            free_chat,
            lockstep,
            Some(events),
        );
        // The loading screen's line: the host's mission and save taken in.
        vec![
            Out::Notice(NetNotice::ChangingFiles),
            Out::Load(Box::new(loaded)),
        ]
    }

    fn begin(
        &mut self,
        session: Session,
        start: &Start,
        players: &[PlayerInfo],
        free_chat: bool,
        lockstep: Lockstep,
        events: Option<std::sync::mpsc::Receiver<ClientEvent>>,
    ) {
        tracing::info!(
            "multiplayer: battle starts at tick {}, {} seats",
            start.tick,
            start.seats.len()
        );
        self.phase = Phase::Battle(Box::new(Battle {
            session,
            seats: start.seats.clone(),
            names: players.iter().map(|p| (p.id, p.name.clone())).collect(),
            free_chat,
            mission: start.mission.clone(),
            start: start.tick,
            inbox: Inbox::default(),
            lockstep: Some(Box::new(lockstep)),
            events,
            pump: None,
            ended: false,
        }));
    }

    pub(super) fn poll_battle(&mut self, data: &mut NetData) -> Vec<Out> {
        let Phase::Battle(b) = &mut self.phase else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for n in b.inbox.take() {
            match n {
                News::Chat { from, text } => {
                    let line = format!("{}: {text}", captain(&b.names, from));
                    self.chat.push(line.clone());
                    data.chat.lines = self.chat.clone();
                    out.push(Out::Log(line));
                    out.push(Out::Refresh);
                }
                News::Left(p) => out.push(Out::Notice(NetNotice::Left(captain(&b.names, p)))),
                News::Ended(why) => {
                    tracing::info!("multiplayer: the session ended: {why:?}");
                    b.ended = true;
                    out.push(Out::Notice(match why {
                        Ended::Closed => NetNotice::ServerQuit,
                        Ended::Kicked => NetNotice::Kicked,
                        Ended::Lost(_) => NetNotice::ConnectionLost,
                    }));
                }
            }
        }
        out
    }

    /// The own boat was lost: observer or return to base.
    pub fn boat_lost(&self) -> Vec<Out> {
        vec![Out::Open(NetPage::Final)]
    }

    /// The seats of the battle (for the results).
    pub fn seats(&self) -> Vec<Seat> {
        match &self.phase {
            Phase::Battle(b) => b.seats.clone(),
            _ => Vec::new(),
        }
    }

    /// This machine left the battle: the results and ranking from its state (`results`),
    /// the session closed (the host's closes it for all); the results page opens.
    pub fn left_battle(&mut self, string: &dyn Fn(u32) -> String, data: &mut NetData) -> Vec<Out> {
        let results = self.results.take().unwrap_or_default();
        let Phase::Battle(b) = &self.phase else {
            return Vec::new();
        };
        let (names, start) = (b.names.clone(), b.start);
        let captain_of = |p: PlayerId| captain(&names, p);
        let time = |t: Tick| {
            let s = (t.0.saturating_sub(start)) / 20;
            format!("{:02}:{:02}", s / 3600, s / 60 % 60)
        };
        let words = Words {
            string,
            captain: &captain_of,
            time: &time,
        };
        data.results = results::results_model(&results, &words);
        data.ranking = results::ranking_model(&results, &words);
        self.close_session();
        vec![Out::Open(NetPage::Join), Out::Open(NetPage::Results)]
    }
}
