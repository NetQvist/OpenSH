//! The window's multiplayer flow without a window (`opensh::net_game::controller`,
//! `documentation/game/multiplayer.md`): two front ends on the stock data's pages, each with
//! its session controller, as `window/shell/net.rs` wires them: the pages' clicks give
//! their `NetAction`s to the controller, its `Out`s open, refresh and close the pages. Two
//! sessions over loopback: a refused password, the room filling, lobby chat, a client
//! leaving, the host cancelling; then a battle: Start, both sides loading their seat boats,
//! in-battle chat (blocked while submerged), a client leaving, the results pages.
//! Ignored by default; run from `src/` with `OPENSH_DATA`:
//! `cargo test -p opensh --profile realtest --test it -- --ignored real_multiplayer_flow`.

use std::net::{IpAddr, Ipv4Addr};
use std::time::{Duration, Instant};

use opensh::menu::{FrontEnd, MenuStep, MenuTarget, realism_model};
use opensh::net_game::NetControl;
use opensh::net_game::battle::Prep;
use opensh::net_game::controller::{NetGame, Out};
use opensh::session::{Loaded, MissionInfo, open_vfs};
use opensh::sim_thread::{ReplayMode, SimControl, SimThread};
use opensh_formats::menu::ItemKind;
use opensh_ui::screens::Action;
use opensh_ui::screens::frontend::net::{
    self as netui, ChatRule, NetAction, NetNotice, NetPage, strings,
};
use opensh_ui::state::Key;

/// The front end's screen size for the clicks.
const SIZE: (u32, u32) = (1600, 900);
/// The session's password.
const PASSWORD: &str = "pw";

/// One machine: its menus, its session controller and what the controller asked of the
/// window that the pages do not show.
struct Side {
    front: FrontEnd,
    net: NetGame,
    /// Battles to load.
    loads: Vec<Box<Loaded>>,
    /// Lines for the message log.
    log: Vec<String>,
    /// Notices for the message log.
    notices: Vec<NetNotice>,
    /// Back to the game asked.
    resumed: usize,
    /// The game's end asked.
    ended: usize,
    /// The battle's simulation.
    sim: Option<SimThread>,
    /// The battle's mission clock (the window's `Game::info`).
    clock: Option<MissionInfo>,
}

impl Side {
    fn open(root: &std::path::Path, prep: &Prep) -> Side {
        let vfs = open_vfs(&[root.to_path_buf()]).unwrap();
        let model = realism_model(&vfs);
        let settings = opensh::config::defaults(&model);
        let lang = settings.languages.text.clone();
        let front = FrontEnd::open(
            &[root.to_path_buf()],
            settings,
            model,
            false,
            prep.rules.profile,
        )
        .unwrap();
        // Port 0: any free port; loopback only (no firewall question in a test).
        let mut net = NetGame::new(prep.clone(), &lang, 0, 7);
        net.listen_on(IpAddr::V4(Ipv4Addr::LOCALHOST));
        Side {
            front,
            net,
            loads: Vec::new(),
            log: Vec::new(),
            notices: Vec::new(),
            resumed: 0,
            ended: 0,
            sim: None,
            clock: None,
        }
    }

    fn screen(&self) -> &'static str {
        self.front.stack.current()
    }

    fn data(&self) -> &netui::NetData {
        &self.front.stack.data.net
    }

    /// A scripted step on the menus; their multiplayer actions go to the controller.
    fn step(&mut self, step: MenuStep) {
        let actions = self.front.step(&step, SIZE.0, SIZE.1).unwrap();
        self.actions(actions);
    }

    fn click(&mut self, string: u32) {
        self.step(MenuStep::Click(MenuTarget::Text(string)));
    }

    /// Clicks the edit box called `name` on the screen's pages (a label may share the
    /// name).
    fn click_edit(&mut self, name: &str) {
        let ui = &self.front.ui;
        let id = self
            .front
            .stack
            .pages(ui)
            .into_iter()
            .flat_map(|p| ui.tree.subtree(p))
            .map(|n| &ui.tree.layout.items[n])
            .find(|i| {
                i.kind == ItemKind::EditBox
                    && i.name
                        .as_deref()
                        .is_some_and(|n| n.eq_ignore_ascii_case(name))
            })
            .map(|i| i.id.0)
            .unwrap_or_else(|| panic!("no edit box `{name}` on {}", self.screen()));
        self.step(MenuStep::Click(MenuTarget::Id(id)));
    }

    fn type_text(&mut self, text: &str) {
        self.step(MenuStep::Text(text.into()));
    }

    fn key(&mut self, key: Key) {
        self.step(MenuStep::Key(key));
    }

    /// Back (Escape; a focused box lets go first).
    fn back(&mut self) {
        if self.front.stack.state().is_some_and(|s| s.focus.is_some()) {
            self.key(Key::Escape);
        }
        self.key(Key::Escape);
    }

    fn actions(&mut self, actions: Vec<Action>) {
        for a in actions {
            if let Action::Net(n) = a {
                self.act(n);
            }
        }
    }

    /// A page's action on the controller (`Shell::net_action`).
    fn act(&mut self, a: NetAction) {
        let mut data = std::mem::take(&mut self.front.stack.data.net);
        let out = self.net.action(a, &mut data);
        self.front.stack.data.net = data;
        self.out(out);
    }

    /// The session's news (`Shell::net_poll`, once a frame).
    fn poll(&mut self) {
        if let Some(sim) = self.sim.as_ref() {
            self.net.attach(sim.sender());
        }
        let mut data = std::mem::take(&mut self.front.stack.data.net);
        let out = self.net.poll(&mut data);
        self.front.stack.data.net = data;
        self.out(out);
    }

    /// What the controller asks of the window (`Shell::net_out`; the menus are up).
    fn out(&mut self, out: Vec<Out>) {
        for o in out {
            let (stack, ui) = (&mut self.front.stack, &mut self.front.ui);
            let actions = match o {
                Out::Refresh => netui::refresh(stack, ui),
                Out::Open(page) => netui::open(stack, ui, page),
                Out::Close => netui::close(stack, ui),
                Out::Load(l) => {
                    self.loads.push(l);
                    Vec::new()
                }
                Out::Log(line) => {
                    self.log.push(line);
                    Vec::new()
                }
                Out::Notice(n) => {
                    self.notices.push(n);
                    Vec::new()
                }
                Out::Resume => {
                    self.resumed += 1;
                    Vec::new()
                }
                Out::EndGame => {
                    self.ended += 1;
                    Vec::new()
                }
            };
            self.actions(actions);
        }
    }

    /// MULTIPLAYER, the name, LAN GAME: the join page.
    fn open_join_page(&mut self, name: &str) {
        self.click(5);
        assert_eq!(self.screen(), "net name");
        self.type_text(name);
        self.click(strings::OK);
        assert_eq!(self.data().name.name, name);
        self.click(strings::LAN_GAME);
        assert_eq!(self.screen(), "net join");
    }

    /// Create game, the settings with the password (and `chat`), the first mission: the
    /// session room. The port hosted on.
    fn create(&mut self, chat: ChatRule) -> u16 {
        self.click(strings::CREATE);
        assert_eq!(self.screen(), "net session settings");
        let s = &self.data().settings;
        assert!(!s.missions.is_empty(), "the stock multiplayer missions");
        assert_eq!(s.draft.mission, Some(0));
        self.click_edit("Password");
        self.type_text(PASSWORD);
        // The chat selector as its row would set it.
        self.front.stack.data.net.settings.draft.chat = chat;
        self.click(strings::OK);
        assert_eq!(self.screen(), "net missions");
        assert_eq!(self.data().settings.draft.password, PASSWORD);
        self.click(strings::OK);
        assert_eq!(self.screen(), "net session");
        let r = &self.data().room;
        assert!(r.is_host);
        assert_eq!(r.players.len(), 1);
        assert!(r.players[0].host);
        assert!(!r.mission.is_empty(), "the mission's title");
        self.net.hosting_port().expect("hosting")
    }

    /// Types `address` into the join page's box and clicks Join: the controller returns
    /// at once (the connection runs on a worker), the page says it connects.
    fn click_join(&mut self, address: &str) {
        self.step(MenuStep::Click(MenuTarget::Id(netui::join_ids::ADDRESS)));
        for _ in 0..netui::ADDRESS_MAX {
            self.key(Key::Backspace);
        }
        self.type_text(address);
        let at = Instant::now();
        self.click(strings::JOIN);
        assert!(at.elapsed() < Duration::from_secs(2), "the join blocked");
        assert_eq!(self.screen(), "net join", "no answer before the poll");
        assert_eq!(
            self.data().join.notice,
            Some(NetNotice::Connecting(address.to_string()))
        );
    }

    /// Polls this side alone until `done` (at most 30 s).
    fn settle(&mut self, what: &str, done: impl Fn(&Side) -> bool) {
        let end = Instant::now() + Duration::from_secs(30);
        while !done(self) {
            assert!(Instant::now() < end, "waiting for {what}");
            self.poll();
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Joins `port` on loopback: the password question, the password, the answer (the
    /// room, or a refusal on the join page).
    fn join(&mut self, port: u16, password: &str) {
        self.click_join(&format!("127.0.0.1:{port}"));
        self.settle("the password question", |s| s.screen() == "net password");
        self.type_text(password);
        self.click(strings::OK);
        self.settle("the host's answer", |s| {
            s.screen() == "net session"
                || s.data().join.notice != Some(NetNotice::Connecting(format!("127.0.0.1:{port}")))
        });
    }

    /// A chat line typed into the room's box.
    fn room_chat(&mut self, line: &str) {
        self.click_edit("Chat Edit");
        self.type_text(line);
        self.key(Key::Enter);
    }
}

/// Polls both sides until `done` (at most 30 s).
fn until(a: &mut Side, b: &mut Side, what: &str, mut done: impl FnMut(&Side, &Side) -> bool) {
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        a.poll();
        b.poll();
        if done(a, b) {
            return;
        }
        assert!(Instant::now() < end, "waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn prep(root: &std::path::Path) -> Prep {
    let vfs = open_vfs(&[root.to_path_buf()]).unwrap();
    Prep {
        rules: opensh::profile::SetRules::detect(&vfs),
        profile: opensh::profile::GameProfile::choose(&vfs, None, None),
        floor: None,
        vfs,
    }
}

/// The lobby: a wrong password refused, the room filling on both sides, ready flags,
/// lobby chat, a client leaving and joining again, the host cancelling ("Server closed"
/// on the client's join page).
#[test]
#[ignore]
fn real_multiplayer_flow_lobby() {
    let Some(root) = opensh_testkit::stock_root() else {
        return;
    };
    let prep = prep(&root);
    let (mut host, mut guest) = (Side::open(&root, &prep), Side::open(&root, &prep));
    host.open_join_page("Hostcap");
    guest.open_join_page("Guestcap");
    let port = host.create(ChatRule::Restricted);

    // A host that never answers: joining does not block the window; the page keeps
    // saying it connects, and leaving cancels it.
    let silent = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    guest.click_join(&format!(
        "127.0.0.1:{}",
        silent.local_addr().unwrap().port()
    ));
    for _ in 0..20 {
        guest.poll();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(guest.screen(), "net join");
    assert!(matches!(
        guest.data().join.notice,
        Some(NetNotice::Connecting(_))
    ));
    // The wait for its answer ends with the data's line once the join's limit passes.
    let end = Instant::now() + opensh::net_game::controller::JOIN_TIMEOUT * 3;
    while matches!(guest.data().join.notice, Some(NetNotice::Connecting(_))) && Instant::now() < end
    {
        guest.poll();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(guest.data().join.notice, Some(NetNotice::CannotJoin));
    assert_eq!(guest.screen(), "net join");

    // A wrong password: the join page says so.
    guest.join(port, "wrong");
    assert_eq!(guest.screen(), "net join");
    assert_eq!(guest.data().join.notice, Some(NetNotice::WrongPassword));
    // The right one: the room, on both sides.
    guest.join(port, PASSWORD);
    assert_eq!(guest.screen(), "net session");
    until(
        &mut host,
        &mut guest,
        "both rooms with two players",
        |h, g| h.data().room.players.len() == 2 && g.data().room.players.len() == 2,
    );
    let g = &guest.data().room;
    assert!(!g.is_host);
    assert_eq!(g.me, 1);
    assert_eq!(g.players[0].name, "Hostcap");
    assert_eq!(g.players[1].name, "Guestcap");
    assert_eq!(
        guest.data().join.recent.first().map(String::as_str),
        Some(&*format!("127.0.0.1:{port}"))
    );

    // Start before the guest is ready: the room says to wait.
    host.click(strings::START);
    assert_eq!(host.data().room.notice, Some(NetNotice::WaitForReady));
    // Ready: the flag on both sides.
    guest.click(strings::READY);
    assert!(guest.data().room.ready, "the own Ready shows at once");
    until(&mut host, &mut guest, "the ready flag", |h, g| {
        h.data().room.players[1].ready && g.data().room.players[1].ready
    });

    // Lobby chat both ways (the host relays; a client's own line comes back).
    host.room_chat("hello from the host");
    guest.room_chat("hello from the guest");
    until(&mut host, &mut guest, "the chat lines", |h, g| {
        [h, g].iter().all(|s| {
            let chat = &s.data().room.chat;
            chat.iter().any(|l| l == "Hostcap: hello from the host")
                && chat.iter().any(|l| l == "Guestcap: hello from the guest")
        })
    });

    // The guest leaves the room: back on the join page; the host's room has one player.
    guest.back();
    assert_eq!(guest.screen(), "net join");
    until(
        &mut host,
        &mut guest,
        "the host's room after the leave",
        |h, _| h.data().room.players.len() == 1,
    );

    // The guest joins again; the host cancels the server: "Server closed" on the
    // guest's join page.
    guest.join(port, PASSWORD);
    until(&mut host, &mut guest, "the second join", |h, g| {
        h.data().room.players.len() == 2 && g.screen() == "net session"
    });
    assert!(
        !guest.data().room.ready,
        "a new session starts not ready: {:?}",
        guest.data().room
    );
    host.back();
    host.step(MenuStep::Answer(0));
    assert_eq!(host.screen(), "net join");
    assert_eq!(host.net.hosting_port(), None, "the session is closed");
    until(&mut host, &mut guest, "the guest told", |_, g| {
        g.screen() == "net join"
    });
    assert_eq!(guest.data().join.notice, Some(NetNotice::ServerClosed));

    // A new session: nothing of the last room's notices or chat stays.
    let port = host.create(ChatRule::Restricted);
    assert_eq!(host.data().room.notice, None, "{:?}", host.data().room);
    assert!(host.data().room.chat.is_empty());
    guest.join(port, PASSWORD);
    until(&mut host, &mut guest, "the third join", |h, g| {
        h.data().room.players.len() == 2 && g.data().room.players.len() == 2
    });
    assert!(guest.data().join.notice.is_none());
    // The host kicks the guest (its row selected in the players table).
    host.act(NetAction::Kick(1));
    until(&mut host, &mut guest, "the kick", |h, g| {
        h.data().room.players.len() == 1 && g.screen() == "net join"
    });
    assert_eq!(guest.data().join.notice, Some(NetNotice::Kicked));
}

/// A battle: Start, the countdown, both sides loading the battle with their seat boats,
/// the lockstep running, in-battle chat (allowed by Free chat, blocked while submerged),
/// the guest leaving (the host told), the results pages on both sides.
#[test]
#[ignore]
fn real_multiplayer_flow_battle() {
    let Some(root) = opensh_testkit::stock_root() else {
        return;
    };
    let prep = prep(&root);
    let (mut host, mut guest) = (Side::open(&root, &prep), Side::open(&root, &prep));
    host.open_join_page("Hostcap");
    guest.open_join_page("Guestcap");
    let port = host.create(ChatRule::Free);
    guest.join(port, PASSWORD);
    until(&mut host, &mut guest, "the join", |h, _| {
        h.data().room.players.len() == 2
    });
    // The mission line reaches the client: the same title in its room as in the host's.
    until(&mut host, &mut guest, "the guest's mission line", |_, g| {
        !g.data().room.mission.is_empty()
    });
    assert_eq!(guest.data().room.mission, host.data().room.mission);
    guest.click(strings::READY);
    until(&mut host, &mut guest, "the ready flag", |h, _| {
        h.data().room.players[1].ready
    });
    host.click(strings::START);
    assert_eq!(host.data().room.notice, Some(NetNotice::Synchronizing));
    until(&mut host, &mut guest, "the guest's lock", |_, g| {
        g.data().room.notice == Some(NetNotice::Synchronizing)
    });
    // The countdown, the build, the start on both sides.
    until(&mut host, &mut guest, "both loads", |h, g| {
        !h.loads.is_empty() && !g.loads.is_empty()
    });
    assert!(host.net.in_battle() && guest.net.in_battle());
    assert_eq!(guest.notices.last(), Some(&NetNotice::ChangingFiles));
    let seats = host.net.seats();
    assert_eq!(seats.len(), 2);
    assert_eq!(guest.net.seats(), seats);

    // The window's load: the simulation thread with the controller's lockstep; the pump
    // attaches at the next poll.
    let mut clock: Option<MissionInfo> = None;
    for side in [&mut host, &mut guest] {
        let loaded = side.loads.pop().unwrap();
        if clock.is_none() {
            clock = Some(MissionInfo::of(&loaded.scenario).unwrap());
        }
        let lockstep = side.net.take_lockstep().expect("the lockstep");
        side.sim = Some(
            SimThread::spawn_with(
                loaded.scenario.state,
                8,
                false,
                None,
                ReplayMode::Net(lockstep),
            )
            .unwrap(),
        );
        side.sim.as_ref().unwrap().send(SimControl::Compression(8));
    }
    for side in [&mut host, &mut guest] {
        side.clock = clock;
    }
    // Each sees from its own seat's boat, and both run on.
    let mut views = [None, None];
    until(&mut host, &mut guest, "both running", |h, g| {
        for (i, s) in [h, g].into_iter().enumerate() {
            if let Some(p) = s.sim.as_ref().unwrap().drain() {
                views[i] = Some((
                    p.snapshot.tick.0,
                    p.snapshot.player.as_ref().map(|p| p.id.0),
                ));
            }
        }
        views.iter().all(|v| v.is_some_and(|(t, _)| t >= 200))
    });
    assert_eq!(views[0].unwrap().1, Some(seats[0].unit), "the host's boat");
    assert_eq!(views[1].unwrap().1, Some(seats[1].unit), "the guest's boat");

    // In-battle chat: Free chat allows it; the chat page over the battle.
    for side in [&mut host, &mut guest] {
        assert_eq!(side.net.chat_allowed(), Ok(()));
    }
    open_chat(&mut guest, false);
    guest.type_text("contact bearing two seven zero");
    guest.key(Key::Enter);
    until(&mut host, &mut guest, "the battle chat", |h, g| {
        [h, g].iter().all(|s| {
            s.log
                .iter()
                .any(|l| l == "Guestcap: contact bearing two seven zero")
        })
    });
    // Submerged (as the window reads it from the boat): the page sends nothing.
    open_chat(&mut host, true);
    host.type_text("not sent");
    host.key(Key::Enter);
    std::thread::sleep(Duration::from_millis(300));
    until(&mut host, &mut guest, "a quiet moment", |_, _| true);
    assert!(
        !guest.log.iter().any(|l| l.contains("not sent")),
        "{:?}",
        guest.log
    );
    host.back();
    assert_eq!(host.resumed, 1, "back to the game");

    // The guest returns to base: its results (from its state) and the session closed.
    leave_battle(&mut guest);
    until(&mut host, &mut guest, "the host told", |h, _| {
        h.notices
            .iter()
            .any(|n| *n == NetNotice::Left("Guestcap".into()))
    });
    // The host leaves too: its results.
    leave_battle(&mut host);
    for side in [&host, &guest] {
        assert_eq!(side.screen(), "net results");
        let rows = &side.data().results.rows;
        assert!(rows.iter().any(|r| r.captain == "Hostcap"), "{rows:?}");
        assert!(rows.iter().any(|r| r.captain == "Guestcap"), "{rows:?}");
        assert_eq!(side.data().ranking.rows.len(), 2);
        // A kill's time is the mission clock's (`HH:MM`), not the elapsed time.
        for r in rows.iter().filter(|r| r.ship.is_some()) {
            assert_eq!(r.time.len(), 5, "{r:?}");
        }
        assert!(!side.net.in_battle());
    }
    // Back: the join page.
    guest.back();
    assert_eq!(guest.screen(), "net join");
}

/// The chat page over the battle (`Shell::net_page_over_game`).
fn open_chat(side: &mut Side, submerged: bool) {
    let mut data = std::mem::take(&mut side.front.stack.data.net);
    side.net.chat_model(submerged, &mut data);
    side.front.stack.data.net = data;
    side.front.main_menu(true, None);
    let actions = netui::open(&mut side.front.stack, &mut side.front.ui, NetPage::Chat);
    side.actions(actions);
    assert_eq!(side.screen(), "net chat");
}

/// Return to base from the final page, then what `Shell::leave_game` and the next
/// `net_poll` do: the results from the state, the session closed, the results page.
fn leave_battle(side: &mut Side) {
    side.front.main_menu(true, None);
    let actions = netui::open(&mut side.front.stack, &mut side.front.ui, NetPage::Final);
    side.actions(actions);
    side.click(strings::RETURN_TO_BASE);
    assert_eq!(side.ended, 1, "the game ends");
    let sim = side.sim.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    sim.send(SimControl::Net(NetControl::Results(tx)));
    let results = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    drop(sim);
    side.net
        .hold_results(results, side.clock.expect("the battle's clock"));
    side.front.main_menu(false, None);
    let table = opensh_formats::lines::LineTable::new(
        side.front.ui.strings.clone(),
        side.front.ui.own.clone(),
    );
    let string = |id: u32| table.text(id).to_string();
    let mut data = std::mem::take(&mut side.front.stack.data.net);
    let out = side.net.left_battle(&string, &mut data);
    side.front.stack.data.net = data;
    side.out(out);
}

/// The generated battle's line in every set: the data's selectors give every field of the
/// session's choices its text in each machine's language, so a joined player's room words
/// the host's battle (`lobby::generated_rows`, `lobby::generated_ui`).
#[test]
#[ignore]
fn real_multiplayer_flow_generated_line_in_every_set() {
    use opensh::net_game::lobby::{default_generated, generated_rows, generated_ui};
    use opensh_ui::screens::frontend::net::GeneratedField;
    for (set, vfs) in opensh_testkit::data_sets() {
        for lang in ["en", "de"] {
            let rows = generated_rows(&vfs, lang);
            for f in GeneratedField::ALL {
                assert!(
                    !rows[f as usize].is_empty(),
                    "{set} {lang}: no rows for {f:?}"
                );
            }
            let g = generated_ui(&default_generated(1), &rows);
            assert_eq!(g.year(), Some(1942), "{set} {lang}");
            for f in GeneratedField::ALL {
                assert!(!g.label(f).is_empty(), "{set} {lang}: {f:?} unworded");
            }
            println!("{set} {lang}: {:?}", g.labels);
        }
    }
}
