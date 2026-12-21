//! Multiplayer in the window (`crate::net_game`, `documentation/game/multiplayer.md`): the
//! pages' actions to the session, its news to the pages and the game, the battle's load,
//! the in-battle chat key, the boat's loss and the results.

use super::*;
use crate::net_game::controller::{CHAT_KEY, Out};
use crate::net_game::{NetControl, NetGame};
use opensh_ui::screens::frontend::net::{self as netui, NetAction, NetNotice, NetPage};
use winit::keyboard::{KeyCode, PhysicalKey};

impl Shell {
    /// The session controller, made at the first multiplayer page.
    fn net_game(&mut self) -> &mut NetGame {
        let lang = self.settings.languages.text.clone();
        if self.net.is_none() {
            let land = self.land_data();
            let profile = crate::profile::GameProfile::choose(&self.vfs, None, None);
            let prep = crate::net_game::battle::Prep {
                vfs: self.vfs.clone(),
                rules: self.rules.clone(),
                profile,
                floor: land,
            };
            self.net = Some(Box::new(NetGame::new(
                prep,
                &lang,
                self.args.port,
                self.args.seed,
            )));
        }
        let rules = crate::net_game::lobby::settings_rules(&self.settings.fidelity);
        let net = self.net.as_mut().expect("made above");
        net.set_rules(rules);
        net
    }

    /// A multiplayer page's action.
    pub(in crate::window) fn net_action(&mut self, a: NetAction) -> Result<()> {
        let mut data = std::mem::take(&mut self.front()?.stack.data.net);
        let out = self.net_game().action(a, &mut data);
        self.front()?.stack.data.net = data;
        self.net_out(out)
    }

    /// The session's news, once a frame.
    pub(in crate::window) fn net_poll(&mut self) {
        if self.net.is_none() {
            return;
        }
        // The battle's game ended here: its results.
        if self.game.is_none()
            && self.mode == Mode::Menu
            && self.net.as_ref().is_some_and(|n| n.has_results())
            && let Err(e) = self.net_show_results()
        {
            tracing::error!("multiplayer: the results: {e:#}");
        }
        // The battle's simulation thread runs: the pump feeds it.
        if let (Some(n), Some(g)) = (self.net.as_mut(), self.game.as_ref())
            && n.in_battle()
        {
            n.attach(g.link.sim.sender());
        }
        let Some(front) = self.front.as_mut() else {
            return;
        };
        let mut data = std::mem::take(&mut front.stack.data.net);
        let out = self
            .net
            .as_mut()
            .map(|n| n.poll(&mut data))
            .unwrap_or_default();
        if let Some(f) = self.front.as_mut() {
            f.stack.data.net = data;
        }
        if let Err(e) = self.net_out(out) {
            tracing::error!("multiplayer: {e:#}");
        }
    }

    /// Carries out what the session asks for.
    fn net_out(&mut self, out: Vec<Out>) -> Result<()> {
        // The loading screen's line: the last Generating / Changing Files notice before
        // the load (the session gives them as it builds the battle), else Synchronizing
        // (the machines wait for each other's start).
        let mut caption: Option<NetNotice> = None;
        for o in out {
            match o {
                Out::Refresh => {
                    if self.mode == Mode::Menu {
                        let f = self.front()?;
                        let actions = netui::refresh(&mut f.stack, &mut f.ui);
                        self.net_ui_actions(actions)?;
                    }
                }
                Out::Open(page) => {
                    let f = self.front()?;
                    let actions = netui::open(&mut f.stack, &mut f.ui, page);
                    self.net_ui_actions(actions)?;
                }
                Out::Close => {
                    let f = self.front()?;
                    let actions = netui::close(&mut f.stack, &mut f.ui);
                    self.net_ui_actions(actions)?;
                }
                Out::Load(loaded) => {
                    self.start_loading(None, Some(*loaded))?;
                    let notice = caption.take().unwrap_or(NetNotice::Synchronizing);
                    if let Some(f) = self.front.as_mut() {
                        let line = notice.text(&f.ui);
                        if let Some(l) = f.loading.as_mut() {
                            l.caption = Some(line);
                        }
                    }
                    // A battle is no game to save: its start is the session's.
                    self.source = None;
                }
                Out::Log(line) => self.net_log(line),
                Out::Notice(n @ (NetNotice::Generating | NetNotice::ChangingFiles)) => {
                    caption = Some(n);
                }
                Out::Notice(n) => {
                    let line = self
                        .front
                        .as_ref()
                        .map(|f| n.text(&f.ui))
                        .unwrap_or_default();
                    self.net_log(line);
                }
                Out::Resume => self.resume_game(),
                Out::EndGame => {
                    self.end_mission();
                }
            }
        }
        Ok(())
    }

    /// The page actions a page's opening gives (only its entering: nothing to do).
    fn net_ui_actions(&mut self, actions: Vec<UiAction>) -> Result<()> {
        for a in actions {
            if let UiAction::Net(n) = a {
                self.net_action(n)?;
            }
        }
        Ok(())
    }

    /// A line in the game's message log.
    fn net_log(&mut self, line: String) {
        if let Some(g) = self.game.as_mut() {
            let tick = g.link.latest().map_or(opensh_sim::Tick(0), |s| s.tick);
            g.log.push(tick, line);
        } else {
            tracing::info!("multiplayer: {line}");
        }
    }

    /// The in-battle chat key (`CHAT_KEY`): the chat page over the running battle, or why
    /// not in the message log. True: the key was taken.
    pub(in crate::window) fn net_chat_key(&mut self, event: &WindowEvent) -> bool {
        let WindowEvent::KeyboardInput { event, .. } = event else {
            return false;
        };
        if event.physical_key != PhysicalKey::Code(KeyCode::Backslash)
            || event.state != ElementState::Pressed
            || event.repeat
        {
            return false;
        }
        let Some(n) = self.net.as_ref().filter(|n| n.in_battle()) else {
            return false;
        };
        tracing::debug!("multiplayer: chat key {CHAT_KEY}");
        if let Err(why) = n.chat_allowed() {
            let line = self
                .front
                .as_ref()
                .map(|f| why.text(&f.ui))
                .unwrap_or_default();
            self.net_log(line);
            return true;
        }
        let submerged = self
            .game
            .as_ref()
            .and_then(|g| g.link.latest())
            .and_then(|s| s.player.as_ref().map(|p| !p.surfaced))
            .unwrap_or(false);
        if let Err(e) = self.net_page_over_game(NetPage::Chat, submerged) {
            tracing::error!("multiplayer: the chat page: {e:#}");
        }
        true
    }

    /// The data's `Net_Final_page` (no key in any set; the remapping page binds one): the
    /// final page over a running multiplayer battle, Continue as an observer or Return to
    /// base. Outside a battle nothing.
    pub(in crate::window) fn net_final_key(&mut self) {
        if !self.net.as_ref().is_some_and(|n| n.in_battle()) {
            return;
        }
        if let Err(e) = self.net_page_over_game(NetPage::Final, false) {
            tracing::error!("multiplayer: the final page: {e:#}");
        }
    }

    /// The data's `Net_Spectator_page`: its page has no items (the observer uses the
    /// ordinary views), so the battle's views are already the page; nothing to open.
    pub(in crate::window) fn net_spectator_key(&mut self) {}

    /// A multiplayer page over the running battle (it runs on behind it).
    fn net_page_over_game(&mut self, page: NetPage, submerged: bool) -> Result<()> {
        if let Some(g) = self.game.as_mut() {
            g.input.end_drag();
            if let Some(r) = self.running.as_ref() {
                g.input.look.apply(&r.window);
                r.window.set_cursor_visible(true);
            }
        }
        let summary = self.game.as_ref().and_then(Game::mission_summary);
        let mut data = std::mem::take(&mut self.front()?.stack.data.net);
        if let Some(n) = self.net.as_ref() {
            n.chat_model(submerged, &mut data);
        }
        let f = self.front()?;
        f.stack.data.net = data;
        f.main_menu(true, summary);
        let actions = netui::open(&mut f.stack, &mut f.ui, page);
        self.net_ui_actions(actions)?;
        self.renderer.set_overlay(None);
        self.mode = Mode::Menu;
        Ok(())
    }

    /// The own boat was lost in a battle: the final page (observer or return to base)
    /// instead of the debriefing. False: no battle.
    pub(in crate::window) fn net_boat_lost(&mut self) -> Result<bool> {
        let Some(out) = self
            .net
            .as_ref()
            .filter(|n| n.in_battle())
            .map(|n| n.boat_lost())
        else {
            return Ok(false);
        };
        if let Some(g) = self.game.as_mut() {
            g.show_wreck();
        }
        self.net_page_over_game(NetPage::Final, false)?;
        // The final page is opened by `net_page_over_game`; the rest of `out` is nothing.
        drop(out);
        Ok(true)
    }

    /// The battle's game ends on this machine (`leave_game`): the results from its state,
    /// the session closed, the results page next.
    pub(in crate::window) fn net_left_game(&mut self, game: &Game) {
        let Some(n) = self.net.as_ref().filter(|n| n.in_battle()) else {
            return;
        };
        let seats = n.seats();
        let (tx, rx) = std::sync::mpsc::channel();
        game.link.sim.send(SimControl::Net(NetControl::Results(tx)));
        let results = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap_or_else(|_| {
                tracing::warn!("multiplayer: no results from the simulation");
                Vec::new()
            });
        tracing::info!("multiplayer: left the battle, {} seats", seats.len());
        if let Some(n) = self.net.as_mut() {
            n.hold_results(results, game.info);
        }
    }

    /// After the battle's game ended: the results page over the join page.
    fn net_show_results(&mut self) -> Result<()> {
        let f = self.front()?;
        let table = opensh_formats::lines::LineTable::new(f.ui.strings.clone(), f.ui.own.clone());
        let string = |id: u32| table.text(id).to_string();
        let mut data = std::mem::take(&mut f.stack.data.net);
        let out = match self.net.as_mut() {
            Some(n) => n.left_battle(&string, &mut data),
            None => Vec::new(),
        };
        self.front()?.stack.data.net = data;
        self.net_out(out)
    }
}
