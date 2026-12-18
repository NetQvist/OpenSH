//! Keys, mouse and the tool buttons of the maps.

use crate::text_ids as tx;
use std::time::Instant;

use glam::DVec2;
use opensh_player::messages::Messages;
use opensh_sim::Command;
use opensh_sim::tdc::TdcCommand;
use opensh_ui::hud::MapTool;
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

use super::draw::Canvas;
use super::text::aob_text;
use super::tools::{Measurement, Tool, ToolAction, nearest};
use super::view::distance_text;
use super::{
    DRAG_THRESHOLD, FROM_BOAT, MapOutput, MapScreen, MapState, PICK_PX, Press, STRIP_PAD,
    STRIP_SCALE, WHEEL_ZOOM,
};
use opensh_core::angle::{compass_degrees, wrap_pi};
use opensh_core::units::MS_TO_KNOTS;

/// A key press scrolls the view by this share of the screen's shorter side (*ours*).
const KEY_SCROLL_SHARE: f64 = 0.1;
/// The width of the screen edge that scrolls the map, in screen pixels (*ours*).
const EDGE_PX: f64 = 3.0;
/// Edge scrolling speed, screen pixels per second (*ours*).
const EDGE_SCROLL_PX_S: f64 = 500.0;

/// A button of the tool strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Button {
    ZoomIn,
    ZoomOut,
    Centre,
    Tool(Tool),
    SendToTdc,
}

impl Button {
    pub(super) fn label(self, m: &Messages) -> &str {
        match self {
            Button::ZoomIn => "+",
            Button::ZoomOut => "-",
            Button::Centre => m.text(tx::BOAT),
            Button::Tool(t) => m.text(t.text_id()),
            Button::SendToTdc => m.text(tx::TO_TDC),
        }
    }
}

impl MapState {
    /// A key while a map is open (or F5/F6 at any time). Returns `None` if the key is not
    /// the map's (the window handles it as usual).
    pub fn key(&mut self, code: KeyCode, ctrl: bool, shift: bool) -> Option<MapOutput> {
        let toggle = |s: &mut Self, screen| {
            if s.screen == Some(screen) {
                s.close()
            } else {
                let out = if s.screen.is_some() {
                    s.finish_plot()
                } else {
                    MapOutput::default()
                };
                s.open(screen);
                out
            }
        };
        match code {
            KeyCode::F5 => return Some(toggle(self, MapScreen::Navigation)),
            KeyCode::F6 => return Some(toggle(self, MapScreen::Attack)),
            _ => {}
        }
        let screen = self.screen?;
        if ctrl {
            let tool = |t| Some(Button::Tool(t));
            let button = match code {
                KeyCode::KeyM => tool(Tool::Mark),
                KeyCode::KeyL => tool(Tool::Ruler),
                KeyCode::KeyK => tool(Tool::Compass),
                KeyCode::KeyW if screen == MapScreen::Navigation => tool(Tool::Course),
                KeyCode::KeyP => tool(Tool::Protractor),
                KeyCode::KeyT => tool(Tool::Speed),
                KeyCode::KeyE => tool(Tool::Delete),
                KeyCode::KeyC => Some(Button::Centre),
                KeyCode::KeyS => Some(Button::SendToTdc),
                _ => None,
            };
            if let Some(b) = button {
                return Some(self.press_button(b));
            }
            return match code {
                KeyCode::KeyR => {
                    let report = self.course.resume();
                    Some(MapOutput::report(self.say(report)))
                }
                KeyCode::KeyZ => {
                    if self.tools.tool == Tool::Course {
                        self.course.remove_last();
                    } else {
                        self.drawings.pop();
                    }
                    Some(MapOutput::default())
                }
                KeyCode::KeyX => {
                    self.clear_map();
                    Some(MapOutput::default())
                }
                _ => None,
            };
        }
        match code {
            // The data's help: "Del: Delete Object", "Shift+Del: Delete all objects for
            // selected tool". On the navigation map they act on the plotted course.
            KeyCode::Delete if screen == MapScreen::Navigation => Some(self.delete_key(shift)),
            KeyCode::Tab => {
                self.zoom_step(shift);
                Some(MapOutput::default())
            }
            // The map scrolls with the arrow keys (twoteam/behaviour_spec_two_team.md 8.10).
            KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::ArrowUp | KeyCode::ArrowDown => {
                let step = KEY_SCROLL_SHARE * self.size.x.min(self.size.y);
                let (dx, dy) = match code {
                    KeyCode::ArrowLeft => (-step, 0.0),
                    KeyCode::ArrowRight => (step, 0.0),
                    KeyCode::ArrowUp => (0.0, -step),
                    _ => (0.0, step),
                };
                self.scroll_view(DVec2::new(dx, dy));
                Some(MapOutput::default())
            }
            KeyCode::Escape => Some(self.back()),
            _ => None,
        }
    }

    /// Moves the open map's view by `px` screen pixels (right and down positive).
    pub(super) fn scroll_view(&mut self, px: DVec2) {
        if self.screen.is_none() {
            return;
        }
        self.fresh_open = false;
        let delta = -px;
        match self.screen {
            Some(MapScreen::Attack) => {
                self.attack_offset += DVec2::new(-delta.x, delta.y) * self.attack_mpp();
            }
            _ => self.nav.drag(delta),
        }
    }

    /// Scrolls the open map while the pointer rests at the screen's edge ([`EDGE_PX`] wide;
    /// twoteam/behaviour_spec_two_team.md 8.10): the view moves that way at
    /// [`EDGE_SCROLL_PX_S`]. Called for every redraw; true when the view moved.
    pub(super) fn edge_scroll(&mut self) -> bool {
        let now = Instant::now();
        let dt = self
            .last_scroll
            .replace(now)
            .map_or(0.0, |t| now.duration_since(t).as_secs_f64().min(0.1));
        let (Some(at), true) = (self.cursor, self.press.is_none()) else {
            return false;
        };
        let size = self.size;
        let axis = |v: f64, len: f64| {
            if v < EDGE_PX {
                -1.0
            } else if v > len - EDGE_PX {
                1.0
            } else {
                0.0
            }
        };
        let dir = DVec2::new(axis(at.x, size.x), axis(at.y, size.y));
        if dir == DVec2::ZERO || dt <= 0.0 {
            return false;
        }
        self.scroll_view(dir * EDGE_SCROLL_PX_S * dt);
        true
    }

    /// The pointer left the window: edge scrolling stops.
    pub fn cursor_left(&mut self) {
        self.cursor = None;
    }

    /// Del removes the selected waypoint; Shift+Del clears the route (the boat's own start
    /// stays: it is not a waypoint) while the plot tool is in hand.
    fn delete_key(&mut self, shift: bool) -> MapOutput {
        if shift {
            if self.tools.tool == Tool::Course {
                self.course.clear();
                self.tools.cancel();
            }
        } else {
            self.course.delete_selected();
        }
        MapOutput::default()
    }

    /// Whether Ctrl is held; the window sets it before the mouse buttons (Ctrl+click inserts
    /// a waypoint after the selected one).
    pub fn set_ctrl(&mut self, ctrl: bool) {
        self.ctrl = ctrl;
    }

    /// Esc / right button: cancel the drawing in progress, else put the tool down (ending
    /// a course being plotted: the navigator then follows it), else leave the map.
    pub(super) fn back(&mut self) -> MapOutput {
        if self.tools.cancel() {
            return MapOutput::default();
        }
        if self.tools.tool != Tool::Pan {
            self.select_tool(Tool::Pan)
        } else {
            self.close()
        }
    }

    /// A tool button of the original's map page (resolved from its layout name when the
    /// page bound, [`MapTool::from_layout_name`]).
    pub fn press_tool(&mut self, tool: MapTool) -> MapOutput {
        let button = match tool {
            MapTool::ClearMap => {
                self.clear_map();
                return MapOutput::default();
            }
            MapTool::Help => {
                self.tool_help = !self.tool_help;
                return MapOutput::default();
            }
            MapTool::ZoomIn => Button::ZoomIn,
            MapTool::ZoomOut => Button::ZoomOut,
            MapTool::Centre => Button::Centre,
            MapTool::Pointer => Button::Tool(Tool::Pan),
            MapTool::Mark => Button::Tool(Tool::Mark),
            // The attack map's bearing tool: a line with its range and bearing (*ours*:
            // the original's behaviour is not observed).
            MapTool::Ruler | MapTool::Bearing => Button::Tool(Tool::Ruler),
            MapTool::Compass => Button::Tool(Tool::Compass),
            MapTool::Protractor => Button::Tool(Tool::Protractor),
            MapTool::Erase => Button::Tool(Tool::Delete),
            MapTool::Course => Button::Tool(Tool::Course),
            MapTool::Speed => Button::Tool(Tool::Speed),
        };
        self.press_button(button)
    }

    /// [`Self::press_tool`] by a button's layout name (`Zoom in`, `Ruler`, ...); `None` for
    /// a name without a tool here.
    pub fn tool_named(&mut self, name: &str) -> Option<MapOutput> {
        MapTool::from_layout_name(name).map(|t| self.press_tool(t))
    }

    /// "Clear map": removes the marks, lines and circles and the finished torpedo tracks;
    /// the plotted course stays (observed: its flags and legs still drawn after it).
    pub fn clear_map(&mut self) {
        self.drawings.clear();
        self.torpedoes.retain(|t| t.alive);
        self.last_measurement = None;
        self.tools.cancel();
    }

    /// Sets the original page's map view (`Hud::map_view`): its tool buttons and chart.
    pub fn set_page(&mut self, view: Option<&opensh_ui::hud::MapView>) {
        self.original_tools = view.is_some_and(|v| !v.tools.is_empty());
        self.night_filter = view.and_then(|v| v.night_filter.clone());
        let rect = view.map(|v| {
            [
                f64::from(v.chart.x),
                f64::from(v.chart.y),
                f64::from(v.chart.w),
                f64::from(v.chart.h),
            ]
        });
        if rect != self.chart_rect {
            self.chart_rect = rect;
            if self.fresh_open && self.screen == Some(MapScreen::Navigation) {
                self.nav.mpp = self.nav_zoom() / self.layout_scale();
                self.centre_on_chart();
            }
        }
    }

    /// The navigator's "return to course" order (also off the map).
    pub fn resume_course(&mut self) -> MapOutput {
        let report = self.course.resume();
        MapOutput::report(self.say(report))
    }

    pub(super) fn press_button(&mut self, b: Button) -> MapOutput {
        match b {
            Button::ZoomIn => self.zoom(2.0, None),
            Button::ZoomOut => self.zoom(0.5, None),
            Button::Centre => self.centre_on_boat(),
            Button::Tool(t) => return self.select_tool(t),
            Button::SendToTdc => return self.send_to_tdc(),
        }
        MapOutput::default()
    }

    /// TDC orders for the newest measurement (manual: data must reach the TDC; here a
    /// button instead of the notepad's tick).
    pub(super) fn send_to_tdc(&mut self) -> MapOutput {
        let Some(m) = self.last_measurement else {
            return MapOutput::report(self.messages.text(tx::NOTHING_MEASURED).into());
        };
        let near_boat = |from: DVec2| {
            self.own
                .is_some_and(|o| (o.pos - from).length() <= FROM_BOAT)
        };
        let (commands, text) = match m {
            Measurement::RangeBearing {
                from,
                range,
                bearing,
            } if near_boat(from) => (
                vec![TdcCommand::Bearing(bearing), TdcCommand::Range(range)],
                self.messages.line(
                    tx::TDC_RANGE_BEARING,
                    &[
                        &format!("{:03.0}", compass_degrees(bearing)),
                        &distance_text(range),
                    ],
                ),
            ),
            Measurement::AngleOnBow(a) => (
                vec![TdcCommand::AngleOnBow(a)],
                self.messages.line(tx::TDC_AOB_SENT, &[&aob_text(a)]),
            ),
            Measurement::Speed { speed, course } => {
                // The measured course becomes the TDC's target course through the AOB at
                // the TDC's bearing (the TDC keeps the course internally:
                // AOB = bearing + 180 - course).
                let mut orders = vec![TdcCommand::TargetSpeed(speed)];
                if let Some(bearing) = self.tdc_bearing {
                    orders.push(TdcCommand::AngleOnBow(wrap_pi(
                        bearing + std::f64::consts::PI - course,
                    )));
                }
                (
                    orders,
                    self.messages.line(
                        tx::TDC_SPEED_SENT,
                        &[
                            &format!("{:.1}", speed * MS_TO_KNOTS),
                            &format!("{:03.0}", compass_degrees(course)),
                        ],
                    ),
                )
            }
            _ => {
                return MapOutput::report(self.messages.text(tx::CANNOT_SEND).into());
            }
        };
        MapOutput {
            commands: commands.into_iter().map(Command::Tdc).collect(),
            reports: vec![text],
        }
    }

    /// A mouse button pressed at screen position `pos`.
    pub fn mouse_down(&mut self, button: MouseButton, pos: DVec2) -> MapOutput {
        let Some(screen) = self.screen else {
            return MapOutput::default();
        };
        self.cursor = Some(pos);
        match button {
            MouseButton::Left => {
                if let Some(b) = self.button_at(screen, pos) {
                    return self.press_button(b);
                }
                // A press on a waypoint with the course tool in hand drags it; with no tool
                // in hand a drag pans the chart, waypoints and all (as observed).
                if screen == MapScreen::Navigation
                    && self.tools.tool == Tool::Course
                    && self.tools.pending.is_empty()
                {
                    let cam = self.camera(screen);
                    let at = cam.to_plane(pos, self.size);
                    self.drag_waypoint = self.course.nearest(at, PICK_PX * cam.mpp);
                    if let Some(i) = self.drag_waypoint {
                        self.course.select(i);
                    } else if let Some(own) = self.own
                        && (own.pos - at).length() <= PICK_PX * cam.mpp
                    {
                        // A click on the boat selects her own mark, as any waypoint; it
                        // lays no point.
                        self.course.select_start();
                        self.boat_press = true;
                    }
                }
                self.press = Some(Press {
                    start: pos,
                    last: pos,
                    travelled: 0.0,
                });
            }
            // The original: the right button cancels the drawing or puts the tool down;
            // with no tool in hand it does nothing (observed).
            MouseButton::Right => {
                if self.tools.cancel() {
                    return MapOutput::default();
                }
                if self.tools.tool != Tool::Pan {
                    return self.select_tool(Tool::Pan);
                }
            }
            _ => {}
        }
        MapOutput::default()
    }

    /// A mouse button released at `pos`: a click if the mouse hardly moved.
    pub fn mouse_up(&mut self, button: MouseButton, pos: DVec2) -> MapOutput {
        if button != MouseButton::Left {
            return MapOutput::default();
        }
        let (Some(press), Some(screen)) = (self.press.take(), self.screen) else {
            return MapOutput::default();
        };
        if self.drag_waypoint.take().is_some() || std::mem::take(&mut self.boat_press) {
            return MapOutput::default();
        }
        let cam = self.camera(screen);
        if press.travelled > DRAG_THRESHOLD {
            // With no tool in hand a drag pans (done while moving). With a tool in hand it
            // never pans (observed): the ruler and the dividers start at the press and the
            // ruler's far end then follows the cursor until the next click; the other tools
            // act where the button is released (a marker dragged leaves its mark there, an
            // eraser dragged over a mark removes nothing unless it ends on it).
            if self.tools.tool == Tool::Pan {
                return MapOutput::default();
            }
            if drag_draws(self.tools.tool) && self.tools.pending.is_empty() {
                let start = cam.to_plane(press.start, self.size);
                let _ = self.click(screen, start);
                if self.tools.tool == Tool::Ruler {
                    return MapOutput::default();
                }
            }
        }
        let p = cam.to_plane(pos, self.size);
        // No tool in hand: a click on a contact picks it (its info shows, spec 8.9), a click
        // on a land site designates it for the deck gun, a click elsewhere puts the pick
        // down.
        if self.tools.tool == Tool::Pan && screen == MapScreen::Navigation {
            self.selected = self.contact_at(p, PICK_PX * cam.mpp);
            if self.selected.is_some() {
                return MapOutput::default();
            }
        }
        if self.tools.tool == Tool::Pan
            && let Some(out) = self.pick_site(p, cam.mpp)
        {
            return out;
        }
        self.click(screen, p)
    }

    pub(super) fn click(&mut self, screen: MapScreen, p: DVec2) -> MapOutput {
        let Some(action) = self.tools.click(p, self.time) else {
            return MapOutput::default();
        };
        match action {
            ToolAction::Placed => MapOutput::default(),
            ToolAction::Drew(d) => {
                if let Some(m) = d.measurement() {
                    self.last_measurement = Some(m);
                }
                self.drawings.push(d);
                MapOutput::default()
            }
            ToolAction::Waypoint(w) => {
                self.course.add_after_selected(w, self.ctrl);
                MapOutput::default()
            }
            ToolAction::Erase(at) => {
                let radius = PICK_PX * self.camera(screen).mpp;
                if screen == MapScreen::Navigation
                    && let Some(i) = self.course.nearest(at, radius)
                {
                    self.course.remove(i);
                } else if let Some(i) = nearest(&self.drawings, at, radius) {
                    self.drawings.remove(i);
                }
                MapOutput::default()
            }
        }
    }

    /// The mouse moved to `pos`; true if the map should be redrawn (something drawn moved:
    /// the chart or a waypoint dragged, or what follows the pointer).
    pub fn mouse_move(&mut self, pos: DVec2) -> bool {
        let Some(screen) = self.screen else {
            return false;
        };
        let moved = self.cursor != Some(pos);
        self.cursor = Some(pos);
        // Only what follows the pointer needs a redraw for a bare move.
        let pointer = moved && self.pointer_drawn();
        let Some(press) = self.press.as_mut() else {
            return pointer;
        };
        let delta = pos - press.last;
        press.travelled += delta.length();
        press.last = pos;
        let travelled = press.travelled;
        if let Some(i) = self.drag_waypoint {
            let p = self.camera(screen).to_plane(pos, self.size);
            if let Some(w) = self.course.waypoints.get_mut(i) {
                *w = p;
            }
            true
        } else if travelled > DRAG_THRESHOLD && self.tools.tool == Tool::Pan {
            self.fresh_open = false;
            match screen {
                MapScreen::Navigation => self.nav.drag(delta),
                MapScreen::Attack => {
                    self.attack_offset += DVec2::new(-delta.x, delta.y) * self.attack_mpp();
                }
            }
            pointer || delta != DVec2::ZERO
        } else {
            pointer
        }
    }

    /// Whether the open map draws anything at the pointer: the tool's picture, the drawing
    /// in progress, the tool helper, or OpenSH's info panel with the pointer's position.
    fn pointer_drawn(&self) -> bool {
        self.tool_cursor().is_some()
            || !self.tools.pending.is_empty()
            || self.tool_help
            || !self.original_tools
            || self.reveal.is_some()
    }

    /// Mouse wheel: zoom around the cursor (`lines` > 0 = closer).
    pub fn wheel(&mut self, lines: f64) {
        self.fresh_open = false;
        self.zoom(WHEEL_ZOOM.powf(lines), self.cursor);
    }

    /// The tool strip: buttons and their rectangles (x, y, w, h), right-aligned at the top.
    pub(super) fn strip(
        &self,
        screen: MapScreen,
        width: f64,
        scale: u32,
    ) -> Vec<(Button, [i32; 4])> {
        let mut buttons = vec![Button::ZoomIn, Button::ZoomOut, Button::Centre];
        let tools: &[Tool] = match screen {
            MapScreen::Navigation => &[
                Tool::Pan,
                Tool::Mark,
                Tool::Ruler,
                Tool::Compass,
                Tool::Course,
                Tool::Protractor,
                Tool::Speed,
                Tool::Delete,
            ],
            MapScreen::Attack => &[
                Tool::Pan,
                Tool::Mark,
                Tool::Ruler,
                Tool::Compass,
                Tool::Protractor,
                Tool::Speed,
                Tool::Delete,
            ],
        };
        buttons.extend(tools.iter().map(|&t| Button::Tool(t)));
        buttons.push(Button::SendToTdc);
        let pad = STRIP_PAD;
        let h = Canvas::text_height(scale) + 2 * pad;
        let widths: Vec<i32> = buttons
            .iter()
            .map(|b| Canvas::text_width(b.label(&self.messages), scale) + 2 * pad)
            .collect();
        let total: i32 = widths.iter().sum::<i32>() + (buttons.len() as i32 - 1) * 2;
        let mut x = width as i32 - total - 4;
        let mut out = Vec::with_capacity(buttons.len());
        for (b, w) in buttons.into_iter().zip(widths) {
            out.push((b, [x, 4, w, h]));
            x += w + 2;
        }
        out
    }

    pub(super) fn button_at(&self, screen: MapScreen, pos: DVec2) -> Option<Button> {
        if self.original_tools {
            return None;
        }
        self.strip(screen, self.size.x, STRIP_SCALE)
            .into_iter()
            .find(|(_, [x, y, w, h])| {
                pos.x >= f64::from(*x)
                    && pos.x < f64::from(x + w)
                    && pos.y >= f64::from(*y)
                    && pos.y < f64::from(y + h)
            })
            .map(|(b, _)| b)
    }

    /// Sets the radio contacts the navigation map shows (the window feeds the reports
    /// heard, with their game times).
    pub fn set_radio_contacts(&mut self, contacts: Vec<crate::contacts::RadioContact>) {
        self.radio = contacts;
    }

    /// Sets the radio contacts from the campaign's reports: each placed on the map's plane
    /// at its reported latitude and longitude ([`Self::set_radio_contacts`]).
    pub fn set_radio_reports(&mut self, reports: &[crate::contacts::RadioReport]) {
        let contacts = reports
            .iter()
            .map(|r| crate::contacts::RadioContact {
                pos: self.frame.plane(r.at),
                heard_at: r.heard_at,
                important: r.important,
                ships: r.ships,
            })
            .collect();
        self.set_radio_contacts(contacts);
    }

    /// The radio contacts the navigation map shows (on its plane).
    pub fn radio_contacts(&self) -> &[crate::contacts::RadioContact] {
        &self.radio
    }

    /// The attack plot to draw on the attack map (`crate::combat::CombatView::attack`).
    pub fn set_attack_plot(&mut self, plot: Option<opensh_sim::tdc::plot::AttackPlot>) {
        self.plot = plot;
    }
}

/// Whether a drag with `tool` starts a drawing at the press (ruler, dividers).
pub(super) fn drag_draws(tool: Tool) -> bool {
    matches!(tool, Tool::Ruler | Tool::Compass)
}
