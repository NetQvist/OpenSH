//! Keys and pointer ([`Input`]): window events of the game, the key chord through the data
//! set's key table, mouse clicks, drags and the wheel. The keys' orders: `keys.rs`.
//!
//! Every key press is an event, handled as it comes: an order of the key table goes to the
//! simulation's queue at once, so a key pressed and let go inside one frame, or inside one
//! simulation step at a high time compression, still gives its order exactly once. The
//! keys that work while held (the free cameras, an optic's turning, a gun's trigger) are
//! read once a frame from [`Input::held`]; a key let go in the frame it went down stays in
//! it until that frame has read it ([`Input::frame_read`]), so a tap is seen once there too.

use super::*;

/// The interface key of a window key (the menus, the console, a typed dial value and every
/// other interface input path), `None` for keys the interface has no use for.
pub(super) fn ui_key(key: &WKey) -> Option<UiKey> {
    Some(match key {
        WKey::Named(NamedKey::Escape) => UiKey::Escape,
        WKey::Named(NamedKey::Enter) => UiKey::Enter,
        WKey::Named(NamedKey::Backspace) => UiKey::Backspace,
        WKey::Named(NamedKey::ArrowUp) => UiKey::Up,
        WKey::Named(NamedKey::ArrowDown) => UiKey::Down,
        WKey::Named(NamedKey::ArrowLeft) => UiKey::Left,
        WKey::Named(NamedKey::ArrowRight) => UiKey::Right,
        WKey::Named(NamedKey::PageUp) => UiKey::PageUp,
        WKey::Named(NamedKey::PageDown) => UiKey::PageDown,
        WKey::Named(NamedKey::Home) => UiKey::Home,
        WKey::Named(NamedKey::End) => UiKey::End,
        WKey::Named(NamedKey::Tab) => UiKey::Tab,
        _ => return None,
    })
}

/// The interface input of a key press: its interface key ([`ui_key`]), else the text it
/// types (no control characters).
pub(super) fn ui_input(key: &WKey, text: Option<&str>) -> Option<opensh_ui::screens::Input> {
    use opensh_ui::screens::Input;
    match ui_key(key) {
        Some(k) => Some(Input::Key(k)),
        None => text
            .filter(|t| !t.chars().any(char::is_control))
            .map(|t| Input::Text(t.to_string())),
    }
}

/// A key press in game goes to the interface only while one of its controls holds the
/// keyboard (`held`: a typed dial value, the console; `opensh_ui::state::UiState::
/// holds_keyboard`); otherwise (`None`) the data set's key table gets it, so a click on a
/// HUD button, dial or station control never takes the arrow keys from the game's
/// commands.
pub(super) fn key_to_interface(
    held: bool,
    key: &WKey,
    text: Option<&str>,
) -> Option<opensh_ui::screens::Input> {
    held.then(|| ui_input(key, text)).flatten()
}

/// The key presses of the frame not read yet: the keys pressed since the last
/// [`Input::frame_read`], and those of them already let go (they leave [`Input::held`] only
/// once the frame has read them).
#[derive(Debug, Default)]
pub(super) struct KeyEdges {
    fresh: std::collections::HashSet<KeyCode>,
    let_go: std::collections::HashSet<KeyCode>,
}

impl KeyEdges {
    /// A key went down (`pressed`) or up; `held` the keys held. True for a fresh press (not
    /// a release or the system's repeat).
    pub(super) fn note(
        &mut self,
        held: &mut std::collections::HashSet<KeyCode>,
        code: KeyCode,
        pressed: bool,
        repeat: bool,
    ) -> bool {
        if pressed {
            held.insert(code);
            if !repeat {
                self.fresh.insert(code);
                self.let_go.remove(&code);
            }
        } else if self.fresh.contains(&code) {
            // Down and up inside one frame: the frame still reads it once.
            self.let_go.insert(code);
        } else {
            held.remove(&code);
        }
        pressed && !repeat
    }

    /// The frame has read the held keys: the keys let go meanwhile leave them.
    pub(super) fn frame_read(&mut self, held: &mut std::collections::HashSet<KeyCode>) {
        for code in self.let_go.drain() {
            held.remove(&code);
        }
        self.fresh.clear();
    }
}

/// The keyboard and pointer state of the game.
pub(super) struct Input {
    /// The left button drags the view.
    pub(super) dragging: bool,
    /// The cursor of a mouse-look drag: hidden and held at the drag's start, the view
    /// turned by raw motion (`opensh_app::drag_look`).
    pub(super) look: opensh_app::drag_look::DragLook,
    pub(super) last_cursor: Option<PhysicalPosition<f64>>,
    pub(super) shift: bool,
    pub(super) ctrl: bool,
    /// The data set's key bindings (and the user's overrides): `crate::keymap`.
    pub(super) keymap: crate::keymap::KeyMap,
    /// Keys held down (the free camera moves while they are), read once a frame.
    pub(super) held: std::collections::HashSet<KeyCode>,
    /// The frame's key presses not read yet ([`KeyEdges`]).
    edges: KeyEdges,
    /// A screenshot is wanted after this frame (the Print Screen key).
    pub(super) screenshot: bool,
    /// The interface is hidden (NumPad Del, the help page's "Hide/show interface").
    pub(super) hide_interface: bool,
    /// The mark on the sea over the own dived boat is switched off (Ctrl+NumPad Del).
    pub(super) hide_mark: bool,
    /// Where the left button went down off the HUD (a release near it is a click).
    pub(super) press_at: Option<PhysicalPosition<f64>>,
    /// The object under the mouse: what a click would do and its tooltip
    /// (`crate::bridge_pick`, `crate::room_pick`).
    pub(super) hover: Option<crate::room_pick::Hover>,
    /// Whether the window shows the hover cursor, and whether that changed unseen by the
    /// shell (`Game::take_pointer_change`).
    pub(super) hover_cursor: (bool, bool),
    /// The sound station's dial or knob held by the left button (`crate::hydrophone`).
    pub(super) grip: Option<crate::hydrophone::Grip>,
    /// The key that set the periscope going (the data's `Rise_periscope` /
    /// `Lower_periscope`, `Rise_obs_periscope` / `Lower_obs_periscope`, repeat flag `R`):
    /// letting it go stops the scope (`None`: the station's own scope, else that one).
    pub(super) periscope_hold: Option<(KeyCode, Option<Scope>)>,
}

impl Input {
    /// No key held, with the key bindings `keymap`; `hold_cursor` false (quiet mode): a
    /// drag never hides or holds the cursor.
    pub(super) fn new(keymap: crate::keymap::KeyMap, hold_cursor: bool) -> Self {
        Self {
            dragging: false,
            look: opensh_app::drag_look::DragLook::new(hold_cursor),
            last_cursor: None,
            shift: false,
            ctrl: false,
            keymap,
            held: std::collections::HashSet::new(),
            edges: KeyEdges::default(),
            screenshot: false,
            hide_interface: false,
            hide_mark: false,
            press_at: None,
            hover: None,
            hover_cursor: (false, false),
            grip: None,
            periscope_hold: None,
        }
    }

    /// The window lost the focus: no drag, no modifier, no key held.
    fn lose_focus(&mut self) {
        self.end_drag();
        self.shift = false;
        self.ctrl = false;
        self.held.clear();
        self.edges = KeyEdges::default();
    }

    /// Notes a key going down or up; true for a fresh press (not a release or a repeat).
    fn track(&mut self, code: KeyCode, event: &KeyEvent) -> bool {
        let pressed = event.state == ElementState::Pressed;
        if matches!(code, KeyCode::ShiftLeft | KeyCode::ShiftRight) {
            self.shift = pressed;
        }
        self.edges.note(&mut self.held, code, pressed, event.repeat)
    }

    /// The frame has read the held keys (after the cameras moved): a key tapped inside
    /// the frame leaves them now.
    pub(super) fn frame_read(&mut self) {
        self.edges.frame_read(&mut self.held);
    }

    /// The view's drag stops (focus lost, Escape, the cursor left, a menu opened): the
    /// cursor shows again where the drag started.
    pub(super) fn end_drag(&mut self) {
        self.dragging = false;
        self.press_at = None;
        self.grip = None;
        self.look.cancel();
    }
}
impl Game {
    /// Left click: a panel button, the stadimeter's reading, else start dragging the view.
    pub(super) fn left_press(&mut self) {
        self.input.press_at = None;
        let Some(at) = self.input.last_cursor else {
            self.input.dragging = true;
            self.input.look.press(None);
            return;
        };
        if self.crew.open {
            if let Some(action) = opensh_hud::crew_ui::hit(&self.hud.crew_buttons, at.x, at.y) {
                self.crew_action(action);
            }
            return;
        }
        if self.attack.stadimeter.is_some() {
            let alpha = self.attack.stadimeter;
            self.attack_action(AttackAction::Stadimeter(alpha));
            return;
        }
        match hit(&self.hud.buttons, at.x, at.y) {
            Some(action) => {
                let action = if self.input.shift {
                    action.coarse()
                } else {
                    action
                };
                self.attack_action(action);
            }
            None => {
                self.input.dragging = true;
                // On the sound station's dial or knob: the drag turns it.
                if let Some(crate::room_pick::Target::Hydrophone(grip)) =
                    self.input.hover.as_ref().and_then(|h| h.target.clone())
                {
                    self.input.grip = Some(grip);
                    return;
                }
                self.input.press_at = Some(at);
                self.input.look.press(Some((at.x, at.y)));
            }
        }
    }

    /// Left button up: a press and release without a drag (`bridge_pick::CLICK_SLOP`) on
    /// a clickable object of the bridge or a room does what it leads to.
    fn left_release(&mut self) {
        self.input.dragging = false;
        self.input.grip = None;
        // The mouse's travel while the cursor was held (else the cursor's own way).
        let travel = self.input.look.release().map(|r| r.travel);
        let (Some(from), Some(at)) = (self.input.press_at.take(), self.input.last_cursor) else {
            return;
        };
        let travel = travel.unwrap_or_else(|| (at.x - from.x).hypot(at.y - from.y));
        if travel > crate::bridge_pick::CLICK_SLOP {
            return;
        }
        // The click is where the button went down (the cursor is back there).
        let at = from;
        let poses = self.link.interp.poses();
        if let Some(t) = self.pick_at(&poses, None, at).and_then(|h| h.target) {
            self.click_target(t);
            self.set_hover(None);
            self.hud.dirty = true;
        }
    }

    /// A click on a clickable object of the bridge or a room (`crate::room_pick`): its
    /// station, another eye point of the rooms (with the command room's or radio room's
    /// station), the officer's orders, the recognition manual, a tube's door, or the
    /// command as its key gives it.
    fn click_target(&mut self, target: crate::room_pick::Target) {
        use crate::room_pick::Target;
        match target {
            Target::Station(s) => self.pick_station(s),
            Target::Camera(c) => self.go_to_eye_point(c),
            Target::Officer(o) => {
                if let Some(h) = self.hud.ghud.as_mut() {
                    h.hud.select_officer(Some(o));
                }
            }
            Target::Command(name) => {
                if let Some(r) = crate::keymap::command_resolved(&name) {
                    self.resolved_key(r, None);
                }
            }
            Target::RecognitionManual => self.attack_action(AttackAction::BookOpen(true)),
            Target::TubeDoor(tube) => self.order(Action::TubeDoorToggle(tube)),
            // The station's dial and knob turn by a drag (`left_press`), not a click.
            Target::Hydrophone(_) => {}
        }
    }

    /// Moves to a fixed eye point of the boat's rooms by its library camera, with the
    /// command room's station (the radio room's for its eyes; `crate::room_pick`).
    pub(super) fn go_to_eye_point(&mut self, camera: i32) {
        self.set_station(if crate::room_pick::RADIO_ROOM_CAMERAS.contains(&camera) {
            Station::RadioRoom
        } else {
            Station::CommandRoom
        });
        self.scene.want_interior = Some(Some(crate::interior::Place::Camera(camera)));
    }

    /// What a click at the window point `at` would do: a clickable object of the bridge
    /// ([`Self::bridge_pick_at`]) or of the room shown (`crate::room_pick`, nothing over a
    /// map, page or the crew screen).
    pub(super) fn pick_at(
        &self,
        poses: &[opensh_sim::pose::UnitPose],
        frame: Option<&crate::view::ViewFrame>,
        at: PhysicalPosition<f64>,
    ) -> Option<crate::room_pick::Hover> {
        if self.scene.interiors.place().is_some() {
            if self.map.is_open() || self.crew.open || self.hud.page.is_some() {
                return None;
            }
            let size = (self.size.width, self.size.height);
            return self.scene.interiors.pick((at.x, at.y), size);
        }
        self.bridge_pick_at(poses, frame, at)
    }

    /// The bridge's clickable object under the window point `at` (the tower's UZO), in the
    /// unzoomed bridge view only; `frame` the view of `poses` if known.
    pub(super) fn bridge_pick_at(
        &self,
        poses: &[opensh_sim::pose::UnitPose],
        frame: Option<&crate::view::ViewFrame>,
        at: PhysicalPosition<f64>,
    ) -> Option<crate::room_pick::Hover> {
        if self.view.mode != ViewMode::Bridge
            || self.view.zoomed
            || self.map.is_open()
            || self.crew.open
            || self.hud.page.is_some()
            || self.scene.interiors.place().is_some()
        {
            return None;
        }
        let snap = self.link.latest()?;
        let player = snap.player.as_ref()?;
        let boat = snap.unit(player.id)?;
        let shape = self.scene.world.shape(boat);
        if shape.clicks.is_empty() {
            return None;
        }
        let pose = poses.iter().find(|p| p.id == player.id)?;
        let own;
        let frame = match frame {
            Some(f) => f,
            None => {
                own = self.view.frame(poses, Some(player.id));
                &own
            }
        };
        let size = (self.size.width, self.size.height);
        crate::bridge_pick::pick(&shape.clicks, frame, pose, (at.x, at.y), size)
    }

    /// The object under the mouse, from the frame's view (it rides the waves under a
    /// still mouse); none while dragging.
    pub(super) fn update_hover(
        &mut self,
        poses: &[opensh_sim::pose::UnitPose],
        frame: &crate::view::ViewFrame,
    ) {
        let hover = match self.input.last_cursor {
            Some(at) if !self.input.dragging => self.pick_at(poses, Some(frame), at),
            _ => None,
        };
        self.set_hover(hover);
    }

    /// Nothing under the mouse any more (the menu opens over the game).
    pub(super) fn clear_hover(&mut self) {
        self.set_hover(None);
    }

    /// The object under the mouse: the hover cursor over one a click works on, its tooltip
    /// in the HUD's tooltip box (`opensh_ui::hud::Hud::set_object_tooltip`).
    fn set_hover(&mut self, hover: Option<crate::room_pick::Hover>) {
        let shown = hover.as_ref().is_some_and(|h| h.target.is_some());
        let tip = hover.as_ref().map(|h| h.tooltip).filter(|&t| t != 0);
        if tip
            != self
                .input
                .hover
                .as_ref()
                .map(|h| h.tooltip)
                .filter(|&t| t != 0)
            && let Some(g) = self.hud.ghud.as_mut()
        {
            g.hud.set_object_tooltip(&g.ui, tip);
            self.hud.dirty = true;
        }
        self.input.hover = hover;
        if shown != self.input.hover_cursor.0 {
            self.input.hover_cursor = (shown, true);
        }
    }

    /// Whether the window should now show the hover cursor (`true`) or the normal one, if
    /// that changed since the last call.
    pub(super) fn take_pointer_change(&mut self) -> Option<bool> {
        let (shown, changed) = self.input.hover_cursor;
        self.input.hover_cursor.1 = false;
        changed.then_some(shown)
    }

    /// The stadimeter line follows the mouse.
    pub(super) fn stadimeter_to(&mut self, y: f64) {
        let Some(optic) = self.view.optic() else {
            return;
        };
        let size = self.size;
        let g = OpticGeometry::new(size.width, size.height, optic, self.view.magnification());
        self.attack.stadimeter = Some(g.elevation_at(y).max(0.0));
        self.hud.dirty = true;
    }

    /// Sends a crew screen action's order.
    pub(super) fn crew_action(&mut self, action: CrewAction) {
        if let Some(command) = self.crew.apply(action)
            && let Some(id) = self.link.player_id()
        {
            self.link.order(id, command);
        }
        self.hud.dirty = true;
    }

    /// Keys of the crew screen (F7 toggles it; while open it takes Up/Down, Enter, Delete
    /// and Esc); true if used.
    pub(super) fn crew_key(&mut self, code: KeyCode) -> bool {
        if code == KeyCode::F7 {
            self.crew.open = !self.crew.open;
            if self.crew.open {
                let out = self.map.close();
                self.apply_map(out);
                self.limit_compression_off_map();
            }
            return true;
        }
        if !self.crew.open {
            return false;
        }
        let crew = self
            .link
            .latest()
            .and_then(|s| s.player.as_ref().and_then(|p| p.crew.clone()));
        match (code, crew) {
            (KeyCode::Escape, _) => self.crew.open = false,
            (KeyCode::ArrowUp, Some(c)) => self.crew.step(&c, -1),
            (KeyCode::ArrowDown, Some(c)) => self.crew.step(&c, 1),
            (KeyCode::Enter | KeyCode::NumpadEnter, _) => {
                if let Some(c) = self.crew.selected {
                    self.crew_action(CrewAction::Man(c));
                }
            }
            (KeyCode::Delete | KeyCode::KeyR, _) => {
                if let Some(c) = self.crew.selected {
                    self.crew_action(CrewAction::ToQuarters(c));
                }
            }
            // Views and maps close the screen; everything else stays with the boat.
            (
                KeyCode::F2 | KeyCode::F3 | KeyCode::F4 | KeyCode::F5 | KeyCode::F6 | KeyCode::F12,
                _,
            ) => {
                self.crew.open = false;
                return false;
            }
            _ => return false,
        }
        true
    }
    /// A key event of the game: held keys, then the data set's key table, then
    /// [`Game::key_pressed`].
    pub(super) fn key(&mut self, event: KeyEvent, sound: Option<&mut GameAudio>) -> GameSignal {
        let PhysicalKey::Code(code) = event.physical_key else {
            return GameSignal::None;
        };
        // Letting go of the key that raises or lowers the periscope stops it.
        if event.state == ElementState::Released
            && let Some((held, scope)) = self.input.periscope_hold
            && held == code
        {
            self.input.periscope_hold = None;
            match scope {
                Some(scope) => self.order(Action::PeriscopeStop(scope)),
                None => self.stop_periscope(),
            }
        }
        if !self.input.track(code, &event) {
            return GameSignal::None;
        }
        // The debug panel (`--debug`, Ctrl+F9) takes its keys before the key table.
        if self.debug_panel_key(code) {
            return GameSignal::None;
        }
        // The units' debug views (`--debug` or `[Debug] Enabled`: Ctrl+F10, Ctrl+Shift+F10,
        // Ctrl+Shift+F9).
        if self.unit_debug_key(code) {
            return GameSignal::None;
        }
        // Screenshot (ours; the data has no command for it and binds Print Screen nowhere).
        // The help page's keys outside the key table: NumPad Del hides / shows the
        // interface, Ctrl+F11 takes a screenshot (Ctrl+F8, the frame rate, is the
        // performance overlay's: `perf.rs`). Ctrl+NumPad Del, on no page and in no table,
        // switches the mark on the sea over the own dived boat.
        if code == KeyCode::NumpadDecimal && !self.input.shift && !self.input.ctrl {
            self.input.hide_interface = !self.input.hide_interface;
            self.hud.dirty = true;
            return GameSignal::None;
        }
        if code == KeyCode::NumpadDecimal && self.input.ctrl {
            self.input.hide_mark = !self.input.hide_mark;
            return GameSignal::None;
        }
        if code == KeyCode::F11 && self.input.ctrl && !self.input.shift {
            self.input.screenshot = true;
            return GameSignal::None;
        }
        if code == KeyCode::PrintScreen {
            self.input.screenshot = true;
            return GameSignal::None;
        }
        // The free cameras' movement keys (the data's movement commands) move them every
        // frame while held (`frame.rs`); they give no other order meanwhile.
        if (self.view.mode == ViewMode::Free || self.scene.interiors.is_free())
            && !self.map.is_open()
            && self.input.keymap.free_camera_key(
                code,
                self.input.shift,
                self.input.ctrl,
                self.input.dragging,
            )
        {
            return GameSignal::None;
        }
        // The ship camera turns, tilts and moves away with the same keys' turn, tilt and
        // up/down commands (`View::ship_keys`); they give no other order meanwhile (the
        // arrows' course steps).
        if self.view.mode == ViewMode::Ship
            && !self.map.is_open()
            && self.input.keymap.ship_camera_key(
                code,
                self.input.shift,
                self.input.ctrl,
                self.input.dragging,
            )
        {
            return GameSignal::None;
        }
        // At an optic the data's `To_*` keys (the arrows: plain, Shift fast, Ctrl slow) turn
        // the view every frame while held (`frame.rs`); no other order meanwhile.
        if self.optic_turning()
            && self
                .input
                .keymap
                .optic_key(code, self.input.shift, self.input.ctrl)
        {
            return GameSignal::None;
        }
        // The data set's own keys: the key becomes the chord the handler below knows.
        let resolved =
            self.input
                .keymap
                .resolve(code, self.input.shift, self.input.ctrl, self.input.dragging);
        // PgUp / PgDn without modifiers move the scope only while held (Ctrl: all the way).
        if let crate::keymap::Resolved::Key(c) = &resolved
            && matches!(c.code, KeyCode::PageUp | KeyCode::PageDown)
            && !c.shift
            && !c.ctrl
        {
            self.input.periscope_hold = Some((code, None));
        }
        // The observation periscope's own keys hold the same way.
        if let crate::keymap::Resolved::Op(crate::keymap::KeyOp::ObsPeriscope(_)) = &resolved {
            self.input.periscope_hold = Some((code, Some(Scope::Observation)));
        }
        self.resolved_key(resolved, sound)
    }

    /// Does what the key table made of a key press.
    pub(super) fn resolved_key(
        &mut self,
        resolved: crate::keymap::Resolved,
        sound: Option<&mut GameAudio>,
    ) -> GameSignal {
        use crate::keymap::Resolved;
        match resolved {
            Resolved::Key(c) => self.chord_pressed(c, sound),
            Resolved::Orders(list) => {
                for a in list {
                    self.key_order(a);
                }
                GameSignal::None
            }
            Resolved::Then(list, c) => {
                for a in list {
                    self.key_order(a);
                }
                self.chord_pressed(c, sound)
            }
            Resolved::Drop => GameSignal::None,
            Resolved::Op(crate::keymap::KeyOp::FinalPage) => GameSignal::Debrief,
            Resolved::Op(crate::keymap::KeyOp::NetFinalPage) => GameSignal::NetFinal,
            Resolved::Op(crate::keymap::KeyOp::NetSpectatorPage) => GameSignal::NetSpectator,
            Resolved::Op(crate::keymap::KeyOp::QuickSave) => GameSignal::QuickSave,
            Resolved::Op(crate::keymap::KeyOp::QuickLoad) => GameSignal::QuickLoad,
            Resolved::Op(op) => {
                self.key_op(op);
                GameSignal::None
            }
            Resolved::Screen(c, otherwise) => {
                if self.screen_takes(c.code) {
                    GameSignal::None
                } else {
                    self.resolved_key(*otherwise, sound)
                }
            }
        }
    }

    /// An open screen's use of Enter or Space (the contact dialog, the stadimeter, the
    /// recognition manual, the crew screen); true if taken.
    fn screen_takes(&mut self, code: KeyCode) -> bool {
        self.hud.dirty = true;
        if self
            .hud
            .ghud
            .as_ref()
            .is_some_and(|h| h.hud.spotting().is_some())
        {
            return true;
        }
        if self.crew.open && self.crew_key(code) {
            return true;
        }
        (self.attack.stadimeter.is_some() || self.attack.book.open)
            && !self.map.is_open()
            && self.attack_key(code)
    }

    /// The handler's chord, with its modifiers for the handler.
    fn chord_pressed(
        &mut self,
        c: crate::keymap::Chord,
        sound: Option<&mut GameAudio>,
    ) -> GameSignal {
        let saved = (self.input.shift, self.input.ctrl);
        (self.input.shift, self.input.ctrl) = (c.shift, c.ctrl);
        let signal = self.key_pressed(c.code, sound);
        (self.input.shift, self.input.ctrl) = saved;
        signal
    }

    /// An order of the key table: the attack stations' own through the attack station.
    fn key_order(&mut self, action: crate::controls::Action) {
        match action {
            crate::controls::Action::Attack(a) => self.attack_action(a),
            a => self.order(a),
        }
    }

    /// A game operation of the key table.
    fn key_op(&mut self, op: crate::keymap::KeyOp) {
        use crate::keymap::KeyOp;
        use opensh_hud::game_hud::GameOp;
        if let Some((officer, order)) = op.officer_order()
            && self.officer_refused(officer, order)
        {
            return;
        }
        match op {
            KeyOp::ObsPeriscope(up) => self.order(Action::Periscope {
                scope: Scope::Observation,
                step: if up { 1.0 } else { -1.0 },
            }),
            KeyOp::Report(ask) => self.game_op(GameOp::EngineerReport(ask)),
            KeyOp::DepthUnderKeel => self.game_op(GameOp::DepthUnderKeel),
            KeyOp::WeatherReport => self.game_op(GameOp::WeatherReport),
            KeyOp::OfficerSolution => self.game_op(GameOp::OfficerSolution),
            KeyOp::CompressionNormal => {
                self.link.set_compression(1);
                self.hud.dirty = true;
            }
            KeyOp::Sonar(order) => self.game_op(GameOp::Sonar(order)),
            KeyOp::RadarRange => {
                let scale = self
                    .hud
                    .radar_page
                    .map_or(0, opensh_hud::radar_page::next_scale);
                self.hud.radar_page = Some(scale);
                self.hud.dirty = true;
            }
            KeyOp::Camera(c) => self.go_to_eye_point(c),
            KeyOp::Hydrophone(turn) => self.hydrophone_turn(turn),
            KeyOp::NewGrid => {
                // The packs' line for the request, else OpenSH's own (stock has none).
                use crate::text_ids as tx;
                let m = self.log.messages();
                let id = if m.has(tx::REQUEST_GRID) {
                    tx::REQUEST_GRID
                } else {
                    tx::OWN_REQUEST_GRID
                };
                let order = m.text(id);
                self.game_op(GameOp::Request {
                    request: opensh_hud::game_hud::PatrolRequest::NewGrid,
                    order: order.to_string(),
                })
            }
            KeyOp::MinimumCompression => self.toggle_minimum(),
            KeyOp::Pennants => self.toggle_pennants(),
            KeyOp::Zoom(step) => {
                if self.scene.interiors.place().is_some() {
                    self.scene.interiors.step_zoom(step.into());
                } else {
                    self.view.zoom_step(step.into());
                }
            }
            KeyOp::ViewToHeading => {
                let heading = self.link.latest().and_then(|s| {
                    let id = s.player.as_ref()?.id;
                    s.unit(id).map(|u| u.heading)
                });
                if let Some(h) = heading {
                    self.view.look_ahead(h);
                }
            }
            KeyOp::ReturnToCourse => self.game_op(GameOp::ReturnToCourse),
            KeyOp::Propulsion(recharge) => self.game_op(GameOp::Propulsion(recharge)),
            KeyOp::ReportWeather => self.game_op(GameOp::ReportWeather),
            KeyOp::NearestVisual => self.game_op(GameOp::NearestVisual),
            KeyOp::IdentifyTarget => self.game_op(GameOp::IdentifyTarget),
            KeyOp::PreviousCamera => self.previous_station(),
            KeyOp::Status(ask) => {
                if let Some(snap) = self.link.latest() {
                    self.log.status_report(&snap, ask);
                    self.hud.dirty = true;
                }
            }
            KeyOp::ComputeSolution => self.compute_solution(),
            KeyOp::Gun(k) => self.gun_command(k),
            KeyOp::HydrophoneStation(want) => self.hydrophone_station(want),
            KeyOp::SelectedTubeDoor => self.order(Action::TubeDoorToggle(self.fire.tube)),
            KeyOp::SonarRange(precise) => self.game_op(GameOp::SonarRange { precise }),
            KeyOp::ActivateEventCam => self.scene.event_cam.activate(),
            KeyOp::DeactivateEventCam => self.scene.event_cam.close(),
            KeyOp::RemoteCamera => self.enter_remote_camera(),
            KeyOp::ReplayCamera => self.replay_camera(),
            KeyOp::OfficerMenu(o) => self.open_officer_menu(o),
            KeyOp::DialEntry(command) => self.open_dial_entry(command),
            KeyOp::NearestRadioContact => self.patrol_request(
                opensh_hud::game_hud::PatrolRequest::NearestContact,
                "Report contacts",
            ),
            KeyOp::CameraOnUnit => self.camera_on_unit(),
            KeyOp::TightCamera => self.toggle_tight_camera(),
            KeyOp::Console => self.toggle_console(),
            KeyOp::FinalPage
            | KeyOp::NetFinalPage
            | KeyOp::NetSpectatorPage
            | KeyOp::MuseumCamera
            | KeyOp::QuickSave
            | KeyOp::QuickLoad => {}
            KeyOp::RoomFreeCamera(room) => self.room_free_camera(room),
            KeyOp::Officer(officer, order) => {
                self.apply_hud(vec![opensh_ui::hud::HudCommand::OfficerOrder {
                    officer,
                    order: order.to_string(),
                }]);
            }
        }
    }

    /// The sound keys: mute toggle (`None`) or a master volume step; the result goes to the
    /// message log.
    pub(super) fn sound_key(&mut self, step: Option<f32>, sound: Option<&mut GameAudio>) {
        let Some(sound) = sound else {
            return;
        };
        use crate::text_ids as tx;
        let m = self.log.messages();
        let text = match step {
            None if sound.toggle_mute() => m.text(tx::SOUND_OFF).to_string(),
            None => m.text(tx::SOUND_ON).to_string(),
            Some(d) => m.line(
                tx::VOLUME,
                &[&format!("{:.0} %", sound.step_volume(d) * 100.0)],
            ),
        };
        if let Some(snap) = self.link.latest() {
            self.log.push(snap.tick, text);
        }
    }

    /// Raw mouse motion (`DeviceEvent::MouseMotion`): turns the view of a held drag.
    pub(super) fn raw_motion(&mut self, dx: f64, dy: f64) {
        if !self.input.dragging || self.input.grip.is_some() {
            return;
        }
        if let Some((dx, dy)) = self.input.look.raw_motion(dx, dy) {
            self.look_drag(dx, dy);
        }
    }

    /// A mouse-look drag by pixels (+x right, +y down; never inverted): the room's eye, a
    /// gun laid by hand, else the view.
    fn look_drag(&mut self, dx: f32, dy: f32) {
        if self.scene.interiors.place().is_some() {
            self.scene.interiors.drag(dx, dy);
        } else if !self.gun_hand_drag(dx, dy) {
            self.view.drag(dx, dy);
        }
        self.hud.dirty = true;
    }

    /// A window event while the game shows (the shell handles close, resize and redraw).
    pub(super) fn window_event(
        &mut self,
        event: WindowEvent,
        mut sound: Option<&mut GameAudio>,
    ) -> GameSignal {
        if let Some(signal) = self.console_key(&event, sound.as_deref_mut()) {
            return signal;
        }
        if self.hud.ghud.is_some() && !self.input.hide_interface && self.hud_pointer(&event) {
            return GameSignal::None;
        }
        if matches!(event, WindowEvent::CursorLeft { .. }) && self.map.is_open() {
            // Edge scrolling stops once the pointer is gone.
            self.map.cursor_left();
        }
        match event {
            WindowEvent::Focused(false) => self.input.lose_focus(),
            WindowEvent::CursorLeft { .. } if self.input.look.active() => self.input.end_drag(),
            WindowEvent::KeyboardInput { event, .. }
                if self.input.look.active()
                    && event.state == ElementState::Pressed
                    && event.physical_key == PhysicalKey::Code(KeyCode::Escape) =>
            {
                // Escape ends a drag (the cursor back at its start) and does nothing else.
                self.input.end_drag();
            }
            WindowEvent::ModifiersChanged(m) => {
                self.input.shift = m.state().shift_key();
                self.input.ctrl = m.state().control_key();
            }
            WindowEvent::KeyboardInput { event, .. } => return self.key(event, sound),
            WindowEvent::MouseInput { state, button, .. } if self.map.is_open() => {
                let at = self
                    .input
                    .last_cursor
                    .map_or(glam::DVec2::ZERO, |p| glam::DVec2::new(p.x, p.y));
                self.map.set_ctrl(self.input.ctrl);
                let out = match state {
                    ElementState::Pressed => self.map.mouse_down(button, at),
                    ElementState::Released => self.map.mouse_up(button, at),
                };
                self.apply_map(out);
                self.limit_compression_off_map();
                self.input.end_drag();
                self.hud.dirty = true;
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } if self.crew.open => {
                // Right click on a compartment: its crew to the quarters (manual p. 23).
                if let Some(at) = self.input.last_cursor
                    && let Some(
                        CrewAction::Select(c) | CrewAction::Man(c) | CrewAction::ToQuarters(c),
                    ) = opensh_hud::crew_ui::hit(&self.hud.crew_buttons, at.x, at.y)
                {
                    self.crew_action(CrewAction::ToQuarters(c));
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } if self.hud.page.is_none() && !self.input.look.active() => {
                // The help page: "Right Mouse Button: Return to Previous View".
                self.go_back_view(sound);
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => self.left_press(),
                ElementState::Released => self.left_release(),
            },
            WindowEvent::CursorMoved { position, .. } if self.map.is_open() => {
                if self
                    .map
                    .mouse_move(glam::DVec2::new(position.x, position.y))
                {
                    self.hud.dirty = true;
                }
                self.input.last_cursor = Some(position);
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.attack.stadimeter.is_some() {
                    self.stadimeter_to(position.y);
                }
                if let Some(grip) = self.input.grip
                    && let Some(last) = self.input.last_cursor
                {
                    // The sound station's dial follows the cursor (no held cursor).
                    let (dx, dy) = (position.x - last.x, position.y - last.y);
                    self.hydrophone_drag(grip, dx, dy);
                    self.hud.dirty = true;
                } else if let Some((dx, dy)) =
                    self.input.look.cursor_moved((position.x, position.y))
                {
                    // No raw motion (quiet mode, a tablet): the cursor's own moves.
                    self.look_drag(dx, dy);
                }
                self.input.last_cursor = Some(position);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                if self.map.is_open() {
                    self.map.wheel(f64::from(lines));
                } else if self.radar_wheel(lines) || self.hydrophone_wheel(lines) {
                } else if self.scene.interiors.place().is_some() {
                    self.scene.interiors.wheel(lines);
                } else {
                    self.view.wheel(lines);
                }
                self.hud.dirty = true;
            }
            _ => {}
        }
        GameSignal::None
    }
}

#[cfg(test)]
mod key_edge_tests {
    use super::*;
    use std::collections::HashSet;

    /// A key pressed and let go inside one frame is a fresh press once, and the frame's
    /// read of the held keys still sees it, once.
    #[test]
    fn a_tap_inside_one_frame_is_seen_once() {
        let (mut held, mut e) = (HashSet::new(), KeyEdges::default());
        assert!(e.note(&mut held, KeyCode::ArrowLeft, true, false));
        assert!(!e.note(&mut held, KeyCode::ArrowLeft, false, false));
        // The frame reads it ...
        assert!(held.contains(&KeyCode::ArrowLeft));
        e.frame_read(&mut held);
        // ... and the next frame no more.
        assert!(!held.contains(&KeyCode::ArrowLeft));
        e.frame_read(&mut held);
        assert!(held.is_empty());
    }

    /// A key held over frames stays until it is let go; the system's repeats are no fresh
    /// presses; a press, release and press inside one frame stays held.
    #[test]
    fn held_keys_and_repeats() {
        let (mut held, mut e) = (HashSet::new(), KeyEdges::default());
        assert!(e.note(&mut held, KeyCode::KeyW, true, false));
        e.frame_read(&mut held);
        assert!(!e.note(&mut held, KeyCode::KeyW, true, true), "repeat");
        e.frame_read(&mut held);
        assert!(held.contains(&KeyCode::KeyW));
        e.note(&mut held, KeyCode::KeyW, false, false);
        assert!(
            !held.contains(&KeyCode::KeyW),
            "let go after a read: at once"
        );
        e.note(&mut held, KeyCode::KeyS, true, false);
        e.note(&mut held, KeyCode::KeyS, false, false);
        assert!(e.note(&mut held, KeyCode::KeyS, true, false));
        e.frame_read(&mut held);
        assert!(held.contains(&KeyCode::KeyS), "pressed again: still held");
    }

    /// The interface's keys from the window's, and where a key goes in game: an arrow key
    /// reaches the key table (the rudder, the optic's turning) unless an interface control
    /// holds the keyboard; a click on a HUD button never makes one hold it
    /// (`opensh_ui::state::UiState::holds_keyboard`).
    #[test]
    fn arrow_keys_reach_the_game_unless_a_control_holds_the_keyboard() {
        use opensh_ui::screens::Input;
        let up = WKey::Named(NamedKey::ArrowUp);
        assert_eq!(ui_key(&up), Some(UiKey::Up));
        assert_eq!(ui_key(&WKey::Named(NamedKey::Tab)), Some(UiKey::Tab));
        assert_eq!(ui_key(&WKey::Named(NamedKey::F1)), None);
        assert_eq!(key_to_interface(false, &up, None), None);
        assert_eq!(
            key_to_interface(true, &up, None),
            Some(Input::Key(UiKey::Up))
        );
        let a = WKey::Character("a".into());
        assert_eq!(
            key_to_interface(true, &a, Some("a")),
            Some(Input::Text("a".into()))
        );
        assert_eq!(key_to_interface(true, &a, Some("\u{8}")), None);
        // A HUD-like page: a button and a list; clicking the button holds nothing.
        use opensh_formats::menu::{ItemId, MenuLayout};
        use opensh_ui::state::{Placed, UiState};
        use opensh_ui::tree::{CanvasPolicy, UiTree};
        let layout = "[G0A I1]\r\nType=1027\r\nItemID=0xA000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
            [G0A I2]\r\nType=1032\r\nItemID=0xA000001\r\nParentID=0xA000000\r\nPos=0,768,100,50\r\n\
            [G0A I3]\r\nType=1037\r\nItemID=0xA000002\r\nParentID=0xA000000\r\nPos=0,600,300,100\r\nVisibleItems=4\r\n";
        let tree = UiTree::new(MenuLayout::parse(layout.as_bytes()), CanvasPolicy::Auto);
        let placed: Vec<Placed> = (1..tree.nodes.len())
            .map(|n| Placed {
                node: n,
                rect: tree.nodes[n].rect.unwrap(),
                scale: 1.0,
            })
            .collect();
        let mut s = UiState::default();
        s.pointer_pressed(&tree, &placed, 10.0, 10.0);
        s.pointer_released(&tree, &placed, 10.0, 10.0);
        assert_eq!(s.key_focus(), Some(ItemId(0x0A00_0001)));
        let held = s.holds_keyboard(&tree);
        assert!(!held, "a button never holds the keyboard");
        assert_eq!(key_to_interface(held, &up, None), None);
        s.set_rows(ItemId(0x0A00_0002), vec!["a".into(), "b".into()]);
        s.pointer_pressed(&tree, &placed, 10.0, 180.0);
        s.pointer_released(&tree, &placed, 10.0, 180.0);
        assert!(s.holds_keyboard(&tree), "a focused list does");
    }
}
