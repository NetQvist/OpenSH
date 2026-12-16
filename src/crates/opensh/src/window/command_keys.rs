//! The key table's commands that were last without a function (`documentation/game/
//! controls.md`, "The rest of the key table"): the officers' root menus, the dials' value
//! commands as a typed value on the dial, the ship camera on a unit and its tight toggle,
//! the rooms' free cameras and the console.

use super::*;
use crate::text_ids as tx;
use opensh_assets::interior::Room;

impl Game {
    /// An officer's category row opened as a click on his portrait does (`None`: closed);
    /// nothing for an officer off his post (his button is disabled).
    pub(super) fn open_officer_menu(&mut self, officer: Option<opensh_ui::hud::Officer>) {
        let Some(g) = self.hud.ghud.as_mut() else {
            return;
        };
        match officer {
            Some(o) if g.hud.model().officers_away.contains(&o) => {}
            o => g.hud.select_officer(o),
        }
        self.hud.dirty = true;
    }

    /// The typed value of the shown dial that sends data command `command` (`Set_course`,
    /// `Set_depth`, ...): its box opens over the dial; nothing where no such dial is shown.
    pub(super) fn open_dial_entry(&mut self, command: &str) {
        let Some(g) = self.hud.ghud.as_mut() else {
            return;
        };
        if !g.hud.open_dial_entry_for(&g.ui, command) {
            tracing::info!("{command}: no dial with it on this station");
        }
        self.hud.dirty = true;
    }

    /// The ship camera on a unit (the data's `Camera_on_unit`): the TDC's locked target,
    /// else the external camera's unit, else the player's boat; with "No external view"
    /// only the boat (*ours*: the data names the command only).
    pub(super) fn camera_on_unit(&mut self) {
        let Some(snap) = self.link.latest() else {
            return;
        };
        let player = self.link.player_id();
        let alive = |id: opensh_sim::UnitId| {
            snap.units
                .get(id.index())
                .is_some_and(|u| u.alive && !u.removed)
        };
        let lock = snap
            .player
            .as_ref()
            .and_then(|p| p.tdc.as_ref())
            .and_then(|t| t.tdc.lock);
        let unit = if self.external_view_restricted() {
            None
        } else {
            lock.or(self.view.focus)
                .filter(|&id| alive(id) && Some(id) != player)
        };
        if self.view.mode != ViewMode::Ship {
            self.key_pressed(KeyCode::F12, None);
            self.view.enter_ship();
        }
        self.view.ship_on(unit);
        self.hud.dirty = true;
    }

    /// The data's `Replay_camera` (its `Replay` context: a playback only): the ship camera
    /// on the next ship or boat afloat, the player's first ([`crate::replay::next_watched`]).
    /// A playback is watched freely: no realism switch bars it (`game/replays.md`).
    pub(super) fn replay_camera(&mut self) {
        if !self.link.sim.is_playing() {
            return;
        }
        let Some(snap) = self.link.latest() else {
            return;
        };
        let player = self.link.player_id();
        let shown = (self.view.mode == ViewMode::Ship).then(|| self.view.ship_focus.or(player));
        let afloat: Vec<opensh_sim::UnitId> = snap
            .units
            .iter()
            .enumerate()
            .filter(|(_, u)| {
                u.alive
                    && !u.removed
                    && matches!(
                        u.kind,
                        opensh_sim::UnitKind::Ship | opensh_sim::UnitKind::Submarine
                    )
            })
            .map(|(i, _)| opensh_sim::UnitId(i as u32))
            .collect();
        let Some(next) = crate::replay::next_watched(&afloat, player, shown.flatten()) else {
            return;
        };
        if self.view.mode != ViewMode::Ship {
            self.key_pressed(KeyCode::F12, None);
            self.view.enter_ship();
        }
        self.view.ship_on((Some(next) != player).then_some(next));
        self.hud.dirty = true;
    }

    /// The ship camera between riding with its unit's heading and holding its compass
    /// bearing (the data's `Cam_tight_toggle`; *our reading* of "tight"), keeping the
    /// picture where it is at the switch.
    pub(super) fn toggle_tight_camera(&mut self) {
        if self.view.mode != ViewMode::Ship {
            return;
        }
        let Some(snap) = self.link.latest() else {
            return;
        };
        let unit = self.view.ship_focus.or(self.link.player_id());
        let heading = unit
            .and_then(|id| snap.units.get(id.index()))
            .map_or(0.0, |u| u.heading);
        self.view.toggle_ship_tight(heading);
    }

    /// A room's free camera (the data's `Radio_room_free_camera`,
    /// `Conning_tower_free_camera`; the command room's is Shift+F2): it starts at the
    /// room's eye point and flies with the free-camera keys.
    pub(super) fn room_free_camera(&mut self, room: Room) {
        if self.hud.ghud.is_none() {
            return;
        }
        let (station, place) = match room {
            Room::Radio => (Station::RadioRoom, crate::interior::Place::RadioFree),
            Room::ConningTower => (Station::CommandRoom, crate::interior::Place::TowerFree),
            Room::Command => (Station::CommandRoom, crate::interior::Place::CommandFree),
        };
        self.set_station(station);
        self.scene.want_interior = Some(Some(place));
    }

    /// The data's help page shown or hidden (the key table's `Help`, F1;
    /// `opensh_ui::hud::help`); without the page (no layout HUD, or a layout lacking it)
    /// OpenSH's own list of controls instead.
    pub(super) fn toggle_help(&mut self) {
        match self.hud.ghud.as_mut() {
            Some(g) if g.hud.has_help() => {
                let open = !g.hud.help_open();
                g.hud.set_help(&g.ui, open);
            }
            _ => self.hud.help = !self.hud.help,
        }
        self.hud.dirty = true;
    }

    /// The data's help page is open.
    pub(super) fn help_page_open(&self) -> bool {
        self.hud.ghud.as_ref().is_some_and(|g| g.hud.help_open())
    }

    /// The console shown or hidden (the data's `Console`, Scroll Lock).
    pub(super) fn toggle_console(&mut self) {
        let help = self.log.messages().text(tx::CONSOLE_HELP).to_string();
        let Some(g) = self.hud.ghud.as_mut() else {
            return;
        };
        let open = !g.hud.console_open();
        if open && !g.hud.has_console() {
            tracing::info!("console: the layout has no console page");
            return;
        }
        g.hud.set_console(open);
        if open {
            g.hud.console_print(&help);
        }
        self.hud.dirty = true;
    }

    /// A key while the console is open: the console's own key (the table's `Console`,
    /// Scroll Lock) closes it, the rest go to its edit box (Enter runs the line, Escape
    /// closes); `None` when the console is closed or the event is no key.
    pub(super) fn console_key(
        &mut self,
        event: &WindowEvent,
        sound: Option<&mut GameAudio>,
    ) -> Option<GameSignal> {
        use opensh_ui::screens::Input;
        use opensh_ui::state::Key as UiKey;
        let WindowEvent::KeyboardInput { event: key, .. } = event else {
            return None;
        };
        if !self.hud.ghud.as_ref().is_some_and(|g| g.hud.console_open()) {
            return None;
        }
        if key.state != ElementState::Pressed {
            // Releases go on to the held-key tracking.
            return None;
        }
        if let PhysicalKey::Code(code) = key.physical_key
            && self
                .input
                .keymap
                .resolve(code, self.input.shift, self.input.ctrl, false)
                == crate::keymap::Resolved::Op(crate::keymap::KeyOp::Console)
        {
            self.toggle_console();
            return Some(GameSignal::None);
        }
        // The table's `Help` has the console in its contexts: the help page opens over it
        // (and closes again; its own buttons take the pointer).
        if let PhysicalKey::Code(code) = key.physical_key
            && let crate::keymap::Resolved::Key(c) =
                self.input
                    .keymap
                    .resolve(code, self.input.shift, self.input.ctrl, false)
            && c == crate::keymap::chord(KeyCode::F1, false, false)
        {
            self.toggle_help();
            self.hud.dirty = true;
            return Some(GameSignal::None);
        }
        let input = match &key.logical_key {
            WKey::Named(NamedKey::Escape) => Some(Input::Key(UiKey::Escape)),
            WKey::Named(NamedKey::Enter) => Some(Input::Key(UiKey::Enter)),
            WKey::Named(NamedKey::Backspace) => Some(Input::Key(UiKey::Backspace)),
            _ => key
                .text
                .as_ref()
                .filter(|t| !t.chars().any(char::is_control))
                .map(|t| Input::Text(t.to_string())),
        };
        if let Some(input) = input {
            self.hud_input(input);
        }
        self.hud.dirty = true;
        Some(self.run_console_lines(sound))
    }

    /// Runs the lines typed into the console: `help`, `commands`, `time <n>`, `clear`, or
    /// a command of the key table by its name (done as its key does).
    pub(super) fn run_console_lines(&mut self, sound: Option<&mut GameAudio>) -> GameSignal {
        let mut signal = GameSignal::None;
        let mut sound = sound;
        loop {
            let Some(line) = self
                .hud
                .ghud
                .as_mut()
                .and_then(|g| g.hud.take_console_line())
            else {
                return signal;
            };
            let mut words = line.split_whitespace();
            let first = words.next().unwrap_or("").to_ascii_lowercase();
            let answer: Option<String> = match first.as_str() {
                "help" => Some(self.log.messages().text(tx::CONSOLE_HELP).to_string()),
                "commands" => {
                    let names: Vec<String> = self
                        .input
                        .keymap
                        .commands()
                        .iter()
                        .map(|c| c.display.clone())
                        .collect();
                    Some(names.join(", "))
                }
                "clear" => {
                    if let Some(g) = self.hud.ghud.as_mut() {
                        g.hud.console_clear();
                    }
                    None
                }
                "time" => {
                    let want: u32 = words.next().and_then(|w| w.parse().ok()).unwrap_or(1);
                    self.link.set_compression(1);
                    while self.link.compression < want {
                        let before = self.link.compression;
                        self.set_compression(true);
                        if self.link.compression == before {
                            break;
                        }
                    }
                    let now = self.link.compression.to_string();
                    Some(self.log.messages().line(tx::CONSOLE_COMPRESSION, &[&now]))
                }
                name => match crate::keymap::command_resolved(name) {
                    // The console's own key closes it instead.
                    Some(crate::keymap::Resolved::Op(crate::keymap::KeyOp::Console)) => {
                        self.toggle_console();
                        None
                    }
                    Some(r) => {
                        signal = self.resolved_key(r, sound.as_deref_mut());
                        None
                    }
                    None => Some(self.log.messages().line(tx::CONSOLE_UNKNOWN, &[&line])),
                },
            };
            if let (Some(a), Some(g)) = (answer, self.hud.ghud.as_mut()) {
                g.hud.console_print(&a);
            }
            self.hud.dirty = true;
        }
    }
}
