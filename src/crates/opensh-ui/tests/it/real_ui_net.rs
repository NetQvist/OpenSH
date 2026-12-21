//! The multiplayer pages on real data (`documentation/ui/multiplayer-pages.md`):
//! scripted clicks from MULTIPLAYER through the name, the join page, the host's settings
//! (mission list and generated battle) to the session room, then the results, the ranking
//! and the battle pages, in every set, with sample models. One still per page in
//! `tools/local/net/<set>-NN-<page>.jpg` (repository root).

use crate::common::data;

use opensh_formats::menu::ItemId;
use opensh_ui::placement::Viewport;
use opensh_ui::screens::frontend::net::{
    self, CrewGrade, NetAction, NetMission, NetNotice, NetPage, RankRow, ResultRow, RoomPlayer,
    join_ids, strings,
};
use opensh_ui::screens::frontend::{MainMenu, strings as menu};
use opensh_ui::screens::{Action, Input, ScreenStack};
use opensh_ui::state::Key;
use opensh_ui::tree::CanvasPolicy;
use opensh_ui::{Ui, raster};

const W: u32 = 1920;
const H: u32 = 1080;

struct Run {
    label: &'static str,
    ui: Ui,
    stack: ScreenStack,
    step: usize,
    actions: Vec<NetAction>,
}

impl Run {
    fn shot(&mut self, name: &str) {
        let list = self.stack.draw(&mut self.ui, Viewport::new(W, H));
        let img = raster::rasterize(&list, &self.ui.textures, W, H, [0, 0, 0, 255]);
        let dir = data::repo_root().join("tools/local/net");
        std::fs::create_dir_all(&dir).expect("output folder");
        self.step += 1;
        let path = dir.join(format!("{}-{:02}-{name}.jpg", self.label, self.step));
        crate::common::save_image(&path, &img).expect("still");
    }

    fn take(&mut self, out: Vec<Action>) {
        self.actions.extend(out.into_iter().filter_map(|a| match a {
            Action::Net(n) => Some(n),
            _ => None,
        }));
    }

    fn click(&mut self, id: ItemId, what: &str) {
        self.stack.draw(&mut self.ui, Viewport::new(W, H));
        let out = self
            .stack
            .click_item(&mut self.ui, id)
            .unwrap_or_else(|| panic!("[{}] {what} not on screen", self.label));
        self.take(out);
    }

    fn click_text(&mut self, text: u32, what: &str) {
        self.stack.draw(&mut self.ui, Viewport::new(W, H));
        let id = self
            .stack
            .item_by_text(&self.ui, text)
            .unwrap_or_else(|| panic!("[{}] no item with string {text} ({what})", self.label));
        self.click(id, what);
    }

    fn named(&mut self, name: &str) -> ItemId {
        self.stack.draw(&mut self.ui, Viewport::new(W, H));
        self.stack
            .item_named(&self.ui, name)
            .unwrap_or_else(|| panic!("[{}] no item {name}", self.label))
    }

    fn input(&mut self, input: Input) {
        let out = self.stack.handle(&mut self.ui, input);
        self.take(out);
    }

    fn open(&mut self, page: NetPage) {
        let out = net::open(&mut self.stack, &mut self.ui, page);
        self.take(out);
    }

    fn expect(&mut self, screen: &str) {
        assert_eq!(self.stack.current(), screen, "[{}]", self.label);
    }
}

fn sample_room(run: &mut Run) {
    let room = &mut run.stack.data.net.room;
    let p = |name: &str, ready: bool, host: bool, crew| RoomPlayer {
        name: name.into(),
        ready,
        boat: "Type VIIC".into(),
        crew,
        ping_ms: (!host).then_some(38),
        host,
    };
    room.players = vec![
        p("Prien", false, true, CrewGrade::Veteran),
        p("Kretschmer", true, false, CrewGrade::Regular),
        p("Schepke", false, false, CrewGrade::Recruit),
    ];
    room.boats = vec!["Type VIIB".into(), "Type VIIC".into(), "Type IXB".into()];
    room.boat = Some(1);
    room.chat = vec![
        "Prien: Convoy reported in AN15.".into(),
        "Kretschmer: On my way.".into(),
    ];
    room.mission = "MorningWolfpack".into();
    room.settings.allow_boat_choice = true;
}

#[test]
#[ignore]
fn real_ui_net_pages() {
    data::par_data_sets(|label, vfs| {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut fe = data::front_end_data(&ui.vfs, "en");
        fe.net.name.name = "Prien".into();
        fe.net.join.recent = vec!["192.168.1.20".into(), "wolfpack.example:47624".into()];
        fe.net.settings.max_players = 8;
        fe.net.settings.draft.server_name = "Wolfpack".into();
        fe.net.settings.draft.players = 4;
        fe.net.settings.missions = vec![NetMission {
            name: "MorningWolfpack".into(),
            description: "A convoy at dawn.||Eight boats wait in line.".into(),
        }];
        let stack = ScreenStack::new(&mut ui, fe, Box::new(MainMenu));
        let mut run = Run {
            label,
            ui,
            stack,
            step: 0,
            actions: Vec::new(),
        };
        run.click_text(menu::MULTIPLAYER, "MULTIPLAYER");
        run.expect("net name");
        run.shot("name");
        run.input(Input::Key(Key::Enter));
        assert_eq!(
            run.actions,
            vec![NetAction::SetName("Prien".into())],
            "[{label}]"
        );
        run.click_text(strings::LAN_GAME, "LAN GAME");
        run.expect("net join");
        run.input(Input::Text("10.0.0.7:47624".into()));
        run.input(Input::Key(Key::Enter));
        assert_eq!(
            run.actions.last(),
            Some(&NetAction::Join {
                address: "10.0.0.7:47624".into(),
                password: None
            }),
            "[{label}]"
        );
        let edit = run.stack.state().unwrap().text(ItemId(join_ids::ADDRESS));
        assert!(edit.is_some(), "[{label}] the address box");
        run.shot("join");
        run.open(NetPage::Password);
        run.expect("net password");
        run.shot("password");
        run.input(Input::Key(Key::Escape));
        run.input(Input::Key(Key::Escape));
        run.expect("net join");
        run.click_text(strings::CREATE, "Create game");
        run.expect("net session settings");
        run.shot("session-settings");
        let ok = run.stack.item_by_text(&run.ui, strings::OK).expect("OK");
        run.click(ok, "OK");
        run.expect("net missions");
        run.shot("missions");
        run.input(Input::Key(Key::Escape));
        run.expect("net session settings");
        run.stack.data.net.settings.draft.mode = net::GameMode::Generated;
        net::refresh(&mut run.stack, &mut run.ui);
        run.click(ok, "OK");
        run.expect("net generated");
        run.shot("generated");
        let ok = run.stack.item_by_text(&run.ui, strings::OK).expect("OK");
        run.click(ok, "OK");
        run.expect("net session");
        assert!(
            matches!(run.actions.last(), Some(NetAction::ApplySettings(s)) if s.generated.year().is_some()),
            "[{label}] {:?}",
            run.actions.last()
        );
        sample_room(&mut run);
        net::refresh(&mut run.stack, &mut run.ui);
        run.shot("session-room");
        run.named("Kick");
        // A joined player's room on the host's generated battle: the rules panel words the
        // battle from the session's choices (the summary line, its year and month, and the
        // range), as every machine's room does.
        {
            use net::GeneratedField as F;
            let room = &mut run.stack.data.net.room;
            room.is_host = false;
            room.me = 1;
            room.settings.mode = net::GameMode::Generated;
            let g = &mut room.settings.generated;
            for (f, text) in [(F::Year, "1942"), (F::Month, "June"), (F::Range, "Long")] {
                g.labels[f as usize] = text.into();
            }
        }
        net::refresh(&mut run.stack, &mut run.ui);
        run.named("Ready");
        run.shot("session-room-client-generated");
        run.stack.data.net.room.is_host = true;
        run.stack.data.net.room.me = 0;
        // Results and ranking.
        let r = |captain: &str, ship: Option<&str>, kind: &str, tonnage, renown| ResultRow {
            captain: captain.into(),
            boat: "U-47".into(),
            ship: ship.map(Into::into),
            ship_type: kind.into(),
            tonnage,
            renown,
            allegiance: "British".into(),
            time: "05:42".into(),
        };
        run.stack.data.net.results.rows = vec![
            r("Prien", Some("Empire Wind"), "Freighter", 7400, 74),
            r("Prien", Some("HMS Gale"), "Destroyer", 1350, 135),
            r("Kretschmer", Some("Norse Star"), "Tanker", 9100, 91),
            r("Schepke", None, "", 0, 0),
        ];
        run.stack.data.net.ranking.rows = vec![
            RankRow {
                captain: "Kretschmer".into(),
                boat: "U-99".into(),
                merchant_tons: 9100,
                warship_tons: 0,
                renown: 91,
            },
            RankRow {
                captain: "Prien".into(),
                boat: "U-47".into(),
                merchant_tons: 7400,
                warship_tons: 1350,
                renown: 209,
            },
        ];
        run.open(NetPage::Results);
        run.expect("net results");
        run.shot("results");
        run.click_text(strings::TO_RANKING, "RANKING");
        run.expect("net ranking");
        run.shot("ranking");
        run.input(Input::Key(Key::Escape));
        assert_eq!(
            run.actions.last(),
            Some(&NetAction::ResultsDone),
            "[{label}]"
        );
        // The battle pages.
        run.stack.data.net.chat.lines = vec!["Prien: Destroyer bearing 040.".into()];
        run.open(NetPage::Chat);
        run.expect("net chat");
        run.shot("chat");
        // One Escape closes the chat from its focused box.
        run.input(Input::Key(Key::Escape));
        assert_eq!(
            run.actions.last(),
            Some(&NetAction::ChatClosed),
            "[{label}]"
        );
        run.open(NetPage::Final);
        run.expect("net final");
        run.shot("final");
        run.click_text(strings::RETURN_TO_BASE, "Return to base");
        assert_eq!(
            run.actions.last(),
            Some(&NetAction::ReturnToBase),
            "[{label}]"
        );
        run.stack.data.net.status = Some(NetNotice::Synchronizing);
        run.open(NetPage::Status);
        run.expect("net status");
        run.shot("status");
    });
}
