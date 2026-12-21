//! Pointer and key input on the HUD and its pages: hit tests, hover (highlight frame,
//! tooltips), presses and drags handed to their owners, and what a click on a bound item
//! ([`Hot`]) does.

use opensh_formats::menu::ItemId;

use super::dials::Drag;
use super::{
    DamageCommand, Hot, Hud, HudCommand, PageCommand, SheetDrag, Station, TdcSetting, find, scope,
    stations,
};
use crate::Ui;
use crate::screens::Input;

impl Hud {
    /// Feeds one pointer input (screen pixels of the last draw). Returns true when the
    /// HUD used it (the game then does not pass it to the 3D view).
    pub fn handle(&mut self, ui: &Ui, input: &Input) -> bool {
        // The console takes the keys while it is open.
        if self.console.open && matches!(input, Input::Text(_) | Input::Key(_)) {
            return self.console_input(ui, input);
        }
        if self.bury_question {
            return self.handle_bury_question(ui, input);
        }
        if self.help.open {
            return self.handle_help(ui, input);
        }
        if self.spotting.open().is_some() {
            return self.handle_modal(ui, input);
        }
        // A TDC dial's typed value: keys go to it; a press elsewhere cancels it.
        if self.dial_entry.is_some() {
            match input {
                Input::Text(_) | Input::Key(_) => return self.dial_entry_input(input),
                Input::PointerDown { .. } => self.dial_entry = None,
                _ => {}
            }
        }
        match *input {
            Input::PointerMoved { x, y } => self.pointer_moved(ui, x, y),
            Input::PointerDown { x, y } => self.pointer_down(ui, x, y),
            Input::PointerUp { x, y } => self.pointer_up(ui, x, y),
            Input::SecondaryDown { x, y } => self.crew_secondary(ui, x, y),
            Input::Tick(dt) => {
                self.tick(dt);
                false
            }
            Input::Text(ref t) if self.page_state.log_entry => {
                self.state.text_input(&ui.tree, t);
                true
            }
            Input::Key(k) if self.page_state.log_entry => {
                match k {
                    crate::state::Key::Escape => self.log_entry(ui, Some(false)),
                    crate::state::Key::Enter => {}
                    _ => {
                        self.state.key(k);
                    }
                }
                true
            }
            Input::Wheel { x, y, lines } => {
                if let Some(dial) = self.dial_at(ui, x, y)
                    && self.wheel_dial(dial, lines)
                {
                    return true;
                }
                let Some(m) = self.items.messages else {
                    return false;
                };
                let over = self
                    .placed
                    .iter()
                    .any(|p| p.node == m && p.rect.contains(x, y));
                if over {
                    self.scroll_by(lines);
                }
                over
            }
            _ => false,
        }
    }

    /// The pointer moved: slide-out panels, hover, and whatever is held follows.
    fn pointer_moved(&mut self, ui: &Ui, x: f32, y: f32) -> bool {
        let screen = self.viewport.map_or((0.0, 0.0), |v| (v.width, v.height));
        let slid = self
            .slides
            .pointer(&ui.tree, &self.pages, &self.placed, screen, (x, y));
        self.slides.apply(&mut self.state);
        let hovered = self
            .hit(ui, x, y)
            .or_else(|| self.crew_title_hover(ui, x, y));
        self.hover(ui, hovered);
        self.pointer = Some((x, y));
        let tip = self.pointer_tip_item(ui, x, y);
        self.pointer_tip.hover(tip);
        if slid && hovered.is_none() {
            return true;
        }
        if let Some(h) = self.pressed
            && self.gun_range_set(ui, h, y)
        {
            return true;
        }
        if let Some(mut drag) = self.drag {
            drag.value = self.dial_value_at(ui, &drag, x, y);
            self.drag = Some(drag);
            self.drag_moved();
            return true;
        }
        if self.sheet_drag_moved(x, y) || self.weapon_drag_moved(x, y) || self.crew_drag_moved(x, y)
        {
            return true;
        }
        hovered.is_some()
    }

    /// A press: picks up a sheet, presses an item (the lever, a gun range dial, a
    /// torpedo), a man or title of the crew page, or a dial; closes an open order row.
    fn pointer_down(&mut self, ui: &Ui, x: f32, y: f32) -> bool {
        if self.sheet_drag_start(ui, x, y) {
            self.pressed = None;
            self.state.pressed = None;
            return true;
        }
        let hit = self.hit(ui, x, y);
        self.pressed = hit;
        self.state.pressed = hit;
        if let Some(h) = hit {
            if self.hot.get(&h) == Some(&Hot::ScopeLever) {
                self.lever_press(ui, h, y);
                return true;
            }
            if self.gun_range_set(ui, h, y) {
                return true;
            }
            self.weapon_drag_start(ui, h, x, y);
            return true;
        }
        if self.crew_drag_start(ui, x, y)
            || self.crew_title_press(ui, x, y)
            || self.crew_preset_press(ui, x, y)
        {
            return true;
        }
        if let Some(dial) = self.dial_at(ui, x, y) {
            // The two-position switches (salvo, pistol, the input switch): a press throws
            // the switch over (read as a drag, a press on the lever gave the lever's own
            // position back).
            if matches!(
                self.dials[dial].kind,
                super::DialKind::SalvoMode | super::DialKind::Pistol | super::DialKind::InputSwitch
            ) {
                let on = self.dial_current(dial) >= 0.5;
                if let Some(name) = self.dials[dial].def.sound.at(if on { 0.0 } else { 1.0 }) {
                    self.sounds
                        .push(crate::sound::UiSound::Dial(name.to_string()));
                }
                self.dial_command(dial, if on { 0.0 } else { 1.0 });
                return true;
            }
            // A double-click on a TDC dial opens its typed entry (`dial_entry`).
            if self.dial_press(dial) {
                return true;
            }
            let start_angle = self.pointer_angle(ui, dial, x, y).unwrap_or(0.0);
            let start_value = self.dial_current(dial);
            let mut drag = Drag {
                dial,
                start_value,
                start_angle,
                value: start_value,
                sent: None,
                sounded: start_value,
            };
            drag.value = self.dial_value_at(ui, &drag, x, y);
            self.drag = Some(drag);
            self.drag_moved();
            self.press_send();
            return true;
        }
        // A click beside an open order row closes it.
        if self.popup.take().is_some() {
            return true;
        }
        false
    }

    /// A release: lets go of what is held, or clicks the item pressed.
    fn pointer_up(&mut self, ui: &Ui, x: f32, y: f32) -> bool {
        let pressed = self.pressed.take();
        self.state.pressed = None;
        if self.page_state.scope_lever != 0 {
            // Let go anywhere: the handle springs back, the periscope stops.
            self.page_state.scope_lever = 0;
            self.commands.push(HudCommand::PeriscopeLever(0));
            return true;
        }
        if let Some(held) = self.sheet_drag.take() {
            // A click on a pull-out's handle (let go without a drag) pulls it in or out.
            if let SheetDrag::Move {
                unit, moved: false, ..
            } = held
                && self.slides.click(unit)
            {
                self.slides.apply(&mut self.state);
            }
            return true;
        }
        if self.weapon_drag_end(ui, x, y) || self.crew_drag_end(ui, x, y) {
            return true;
        }
        if let Some(drag) = self.drag.take() {
            if drag.sent != Some(drag.value) {
                self.dial_command(drag.dial, drag.value);
            }
            return true;
        }
        let hit = self.hit(ui, x, y);
        match (hit, pressed) {
            (Some(h), Some(p)) if h == p => {
                if self.hot.get(&h) == Some(&Hot::RadioList) {
                    self.radio_click(ui, x, y);
                } else {
                    self.click(ui, h);
                }
                true
            }
            _ => hit.is_some(),
        }
    }

    /// The topmost clickable item at a point (from the last draw).
    pub(super) fn hit(&self, ui: &Ui, x: f32, y: f32) -> Option<ItemId> {
        self.placed
            .iter()
            .rev()
            .filter(|p| p.rect.contains(x, y))
            .map(|p| ui.tree.layout.items[p.node].id)
            .find(|id| self.hot.contains_key(id))
    }

    /// A press or drag on a gun page's range dial: sends the range under the pointer
    /// ([`PageCommand::GunRange`]); false when `hit` is not a range dial.
    fn gun_range_set(&mut self, ui: &Ui, hit: ItemId, y: f32) -> bool {
        let Some(&Hot::GunRange(flak)) = self.hot.get(&hit) else {
            return false;
        };
        // The deck gun's scale is shown (and set) only in its sight.
        if !flak && !self.model.gun.as_ref().is_some_and(|g| g.sight) {
            return false;
        }
        let rect = self.item_rect(ui, hit);
        if let Some(r) = rect {
            let range = stations::range_at(r, y);
            if self.model.gun.as_ref().and_then(|g| g.range) != Some(range) {
                self.page_commands
                    .push(PageCommand::GunRange { flak, range });
            }
        }
        true
    }

    /// A press on the periscope lever: held on the upper half of the item it raises the
    /// periscope until let go, on the lower half it lowers it.
    fn lever_press(&mut self, ui: &Ui, hit: ItemId, y: f32) {
        let rect = self.item_rect(ui, hit);
        let dir = rect.map_or(0, |r| scope::lever_direction(r, y));
        self.page_state.scope_lever = dir;
        if dir != 0 {
            self.commands.push(HudCommand::PeriscopeLever(dir));
        }
    }

    /// Tooltip boxes back to their own text (labels that double as boxes keep it); boxes
    /// without text of their own go blank.
    pub(super) fn clear_tooltips(&mut self, ui: &Ui) {
        for &b in &self.items.tooltip_boxes {
            let own = ui
                .tree
                .node(b)
                .and_then(|n| ui.tree.layout.items[n].text)
                .is_some_and(|t| t != 0);
            if own {
                self.state.clear_text(b);
            } else {
                self.state.set_text(b, "");
            }
        }
    }

    fn hover(&mut self, ui: &Ui, hovered: Option<ItemId>) {
        if self.state.hovered == hovered {
            return;
        }
        self.state.hovered = hovered;
        if let Some(h) = self.items.highlight {
            let on = hovered.is_some_and(|id| {
                matches!(
                    self.hot.get(&id),
                    Some(Hot::Station(_) | Hot::Submenu(_) | Hot::Order(_) | Hot::Shortcut(_))
                )
            });
            self.state.set_visible(h, on);
            self.state.set_follow(h, hovered.filter(|_| on));
        }
        self.show_tooltip(ui);
    }

    /// The tooltip to show: the hovered button's, else the 3D object's under the mouse
    /// (`Hud::set_object_tooltip`): its box and string id.
    pub(super) fn tooltip_now(&self) -> Option<(ItemId, u32)> {
        let button = self
            .state
            .hovered
            .and_then(|h| self.tooltip.get(&h).copied());
        button.or_else(|| Some((self.object_tip_box?, self.object_tip?)))
    }

    /// Tooltip boxes cleared, then the tooltip of [`Self::tooltip_now`] shown.
    pub(super) fn show_tooltip(&mut self, ui: &Ui) {
        self.clear_tooltips(ui);
        if let Some((b, text)) = self.tooltip_now() {
            let s = ui.strings.get(text).unwrap_or("");
            self.state
                .set_text(b, crate::format::first_alternative(s).to_string());
        }
    }

    pub(super) fn click(&mut self, ui: &Ui, id: ItemId) {
        let Some(hot) = self.hot.get(&id).cloned() else {
            return;
        };
        let officer = self.officer;
        // A button click sounds (the scope lever and the gun range dials have their own).
        if !matches!(hot, Hot::ScopeLever | Hot::GunRange(_) | Hot::RadioList) {
            self.sounds.push(crate::sound::UiSound::Click);
        }
        let mut out = |c: HudCommand| self.commands.push(c);
        match hot {
            Hot::Station(s) => out(HudCommand::Station(s)),
            Hot::Shortcut(s) => out(HudCommand::Shortcut(s)),
            // Off his post: the button is disabled, nothing opens.
            Hot::Officer(o) if self.model.officers_away.contains(&o) => {}
            Hot::Officer(o) => {
                self.popup = None;
                self.officer = (self.officer != Some(o)).then_some(o);
            }
            Hot::Submenu(g) => {
                self.popup = (self.popup != Some(g)).then_some(g);
            }
            Hot::Order(name) => {
                self.popup = None;
                if let Some(page) = name.split_once('>').map(|(_, p)| p.trim().to_string()) {
                    self.commands.push(HudCommand::OpenPage(page));
                } else if let Some(c) = order_command(&name) {
                    self.commands.push(c);
                } else if let Some(o) = officer {
                    self.commands.push(HudCommand::OfficerOrder {
                        officer: o,
                        order: name,
                    });
                }
            }
            Hot::Toggle(i) => self.alternative[i] = !self.alternative[i],
            Hot::LogScroll(d) => self.scroll_by(d),
            Hot::Cmd(c) => out(c),
            Hot::Tube(t) => out(HudCommand::SelectTube(t)),
            Hot::AutoUpdate => {
                let on = !self.model.tdc.as_ref().is_some_and(|t| t.auto_update);
                out(HudCommand::Tdc(TdcSetting::AutoUpdate(on)));
            }
            Hot::OrdersTab(briefing) => {
                if let Some(v) = self.stations.get_mut(&Station::MissionOrders) {
                    v.briefing_tab = briefing;
                }
            }
            Hot::Page(c) => self.page_commands.push(c),
            Hot::Spotting(h) => self.spotting.click(h, &mut self.state),
            Hot::Help(h) => self.help_click(ui, h),
            // Held, not clicked (`Hud::lever_press`): a click does nothing.
            Hot::ScopeLever | Hot::GunRange(_) => {}
            Hot::Weapon(g, i) => {
                // Only a torpedo shown with its own picture opens its card (an empty place
                // or a stand-in does nothing); a second click closes it.
                // The card closes by itself once the place it came from is empty.
                if let Some(w) = self.model.weapons.as_ref()
                    && let Some(t) = g.card(w, usize::from(i))
                {
                    let card = (self.weapons_view.card_open(w) != Some(t)).then_some(t);
                    self.weapons_view.card_place = card.map(|t| (g, i, t));
                    self.page_commands.push(PageCommand::TorpedoCard(card));
                }
            }
            Hot::DamageSelect(k) => {
                self.page_state.damage_sel = Some(k);
                self.page_state.crew_info = None;
            }
            Hot::RepairTeam(k) => {
                // A second click on the same icon clears the detail.
                let sel = self.page_state.damage_sel;
                self.page_state.damage_sel = (sel != Some(k)).then_some(k);
                self.page_state.crew_info = None;
                let order = self.model.damage.as_ref().and_then(|d| d.team_order);
                let target = (order != Some(k)).then_some(k);
                self.damage_commands.push(DamageCommand::AssignTeam(target));
            }
            Hot::LogNav(i) => {
                let (total, visible) = self.captains_lines;
                let v = visible.max(1);
                let last = total.saturating_sub(1) / v * v;
                let cur = self.captains_first.unwrap_or(last).min(last);
                let first = match i {
                    0 => 0,
                    1 => cur.saturating_sub(v),
                    2 => (cur + v).min(last),
                    _ => last,
                };
                self.captains_first = (first < last).then_some(first);
            }
            Hot::LogEntry(a) => self.log_entry(ui, a),
            Hot::RadioBack => self.page_state.radio_open = None,
            Hot::RadioList => {}
            Hot::Sheet(s) => self.page_state.sheet = s,
            Hot::PatternDials(tube) => {
                let selected = self.model.selected_tube == usize::from(tube);
                self.page_state.pattern_dials = !(self.page_state.pattern_dials && selected);
                if !selected {
                    out(HudCommand::SelectTube(tube));
                }
            }
            Hot::Notepad(accept) => {
                self.page_state.sheet = None;
                out(if accept {
                    HudCommand::NotepadAccept
                } else {
                    HudCommand::NotepadReject
                });
            }
        }
        self.refresh(ui);
    }

    /// A click on the radio messages' list: open the message of the row.
    fn radio_click(&mut self, ui: &Ui, x: f32, y: f32) {
        let Some(radio) = self
            .stations
            .get(&Station::RadioMessages)
            .and_then(|v| v.radio.as_ref())
        else {
            return;
        };
        if let Some(i) = radio.row_at(ui, &self.state, &self.placed, &self.model, x, y) {
            self.page_state.radio_open = Some(i);
            self.refresh(ui);
        }
    }
}

/// The orders with their own command (by layout name without `&`).
fn order_command(name: &str) -> Option<HudCommand> {
    Some(match find::plain(name).as_str() {
        "crash dive" => HudCommand::CrashDive,
        "blow balast" | "blow ballast" => HudCommand::EmergencySurface,
        "ce periscope depth" | "periscope depth" => HudCommand::PeriscopeDepth,
        "surface" => HudCommand::Surface,
        "rig for silent running" => HudCommand::SilentRunning(true),
        "secure from silent running" => HudCommand::SilentRunning(false),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::{DialKind, Officer};

    #[test]
    fn known_orders() {
        assert_eq!(order_command("Crash dive"), Some(HudCommand::CrashDive));
        assert_eq!(
            order_command("&CE Periscope depth"),
            Some(HudCommand::PeriscopeDepth)
        );
        assert_eq!(
            order_command("Rig for silent running"),
            Some(HudCommand::SilentRunning(true))
        );
        assert_eq!(order_command("Rise snorkel"), None);
        assert_eq!(DialKind::of(12), DialKind::Compass);
        assert_eq!(Station::from_button("Crew control"), Some(Station::Crew));
        // Both namings of the periscope buttons.
        for (name, station) in [
            ("Periscope", Station::AttackPeriscope),
            ("AtkScope", Station::AttackPeriscope),
            ("ObsScope", Station::ObsPeriscope),
            (" NightScope ", Station::ObsPeriscope),
        ] {
            assert_eq!(Station::from_button(name), Some(station), "{name}");
        }
        assert_eq!(
            Station::from_button("UZO"),
            Some(Station::Uzo),
            "the UZO station; its up and down buttons are orders"
        );
        assert_eq!(Station::from_button("UZO Up"), None);
        assert_eq!(
            Officer::from_button("&>Helmsman orders"),
            Some(Officer::ChiefEngineer)
        );
    }
}
