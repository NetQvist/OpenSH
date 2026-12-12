//! The navigation map (F5) and the attack map (F6): 2D plots of the player's boat, its
//! contacts, the plotted course, torpedo tracks and the TDC's solution, with the plotting
//! tools (`documentation/game.md`, "Maps").
//!
//! Sources: `notes/manual/sensors-and-radio.md` (navigation map, its tools),
//! `notes/manual/attack-stations.md` (attack map: contacts, the solution as a red line,
//! pan by drag, zoom by Tab or wheel), `notes/observed/stations.md` (chart look: pale sea,
//! cream land, blocky coasts, scale bar lower left, compass rose lower right, a tool strip
//! along the top right; the attack map as pale blue paper without a grid, a red solution
//! line and a green time-stamped line). Layout and symbols are ours (ADR 0008's styled UI
//! comes later).
//!
//! - [`MapState::update`] runs for every new snapshot, map open or not: it records the
//!   tracks and lets the navigator follow the plotted course ([`crate::map_course`]).
//! - [`MapState::draw`] renders the open map as a full-screen image; the window draws the
//!   HUD over it.
//! - Input: [`MapState::key`], [`MapState::mouse_down`] / [`MapState::mouse_up`] /
//!   [`MapState::mouse_move`] / [`MapState::wheel`].

use std::time::Duration;

use glam::DVec2;
use opensh_render::RgbaImage;
use opensh_sim::tdc::TdcCommand;
use opensh_sim::{Command, Snapshot, Tick, UnitId, UnitKind};
use opensh_vfs::Vfs;
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

use crate::map_course::{NavReport, PlottedCourse};
use crate::map_draw::{Canvas, Rgba};
use crate::map_terrain::{Chart, ChartStyle};
use crate::map_tools::{
    Drawing, Measurement, Tool, ToolAction, ToolState, angle_on_bow, direction, nearest,
    range_bearing, speed_course, wrap_signed,
};
use crate::map_view::{
    MapCamera, MapFrame, angle_label, distance_text, duration_text, grid_step, scale_bar,
};
use crate::messages::Messages;
use crate::session::{MS_TO_KNOTS, MissionInfo};

/// Which map is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapScreen {
    /// The navigation map (F5).
    Navigation,
    /// The attack map (F6, the TDC station's chart).
    Attack,
}

impl MapScreen {
    /// Title as the original's screen label (`notes/observed/hud.md`).
    pub fn title(self) -> &'static str {
        match self {
            MapScreen::Navigation => "NAVIGATION MAP",
            MapScreen::Attack => "ATTACK MAP",
        }
    }
}

/// What the realism settings allow the maps to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapRealism {
    /// Contacts carry their true heading and speed as a vector (the manual: realism
    /// changes how information is presented on the map; details unknown). Off with manual
    /// targeting. The game sets it until the simulation publishes its realism settings.
    pub contact_vectors: bool,
}

impl Default for MapRealism {
    fn default() -> Self {
        Self {
            contact_vectors: true,
        }
    }
}

/// Orders and log lines a map action produced (for the player's boat).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MapOutput {
    /// Commands for the player's boat.
    pub commands: Vec<Command>,
    /// Lines for the event log (with their role prefix).
    pub reports: Vec<String>,
}

impl MapOutput {
    fn report(text: String) -> Self {
        Self {
            commands: Vec::new(),
            reports: vec![text],
        }
    }
}

/// Navigation map scale limits (metres per pixel).
pub const NAV_LIMITS: (f64, f64) = (5.0, 20_000.0);
/// Attack map scale limits (metres per pixel).
pub const ATTACK_LIMITS: (f64, f64) = (0.25, 200.0);
/// Navigation map zoom steps for Tab.
const NAV_ZOOMS: [f64; 6] = [20.0, 60.0, 200.0, 600.0, 2000.0, 6000.0];
/// Attack map zoom steps for Tab.
const ATTACK_ZOOMS: [f64; 6] = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0];
/// Zoom factor of one wheel notch.
const WHEEL_ZOOM: f64 = 1.25;
/// Text scale of the tool strip and the info panel (kept small so the chart shows).
const STRIP_SCALE: u32 = 1;
/// Padding around a tool strip label (pixels).
const STRIP_PAD: i32 = 6;
/// Widest HUD drawn over a map: the HUD picks its large text from 1100 px on, which would
/// cover the chart.
const HUD_WIDTH_ON_MAP: u32 = 1099;
/// Mouse movement (pixels) that turns a click into a drag.
const DRAG_THRESHOLD: f64 = 4.0;
/// Pick radius for the eraser (pixels).
const PICK_PX: f64 = 8.0;
/// Contact vector length on the attack map / navigation map (seconds of travel).
const VECTOR_SECONDS: (f64, f64) = (60.0, 600.0);
/// Hull length drawn for the player's boat (metres; the class's length is not in the
/// snapshot, a medium boat's).
const OWN_LENGTH: f64 = 67.0;
/// Own track: minimum spacing (metres) and most points kept.
const OWN_TRACK: (f64, usize) = (100.0, 20_000);
/// Torpedo tracks: minimum spacing (metres), most points per track, most tracks kept.
const TORPEDO_TRACK: (f64, usize, usize) = (5.0, 4_000, 64);
/// A torpedo first seen this close to the player's boat is the player's (metres).
const OWN_TORPEDO_RADIUS: f64 = 300.0;
/// Measurements starting this close to the boat count as taken from it (metres).
const FROM_BOAT: f64 = 150.0;

/// String ids of the navigator's reports in the English string table.
mod id {
    pub const RETURNING: u32 = 4712;
    pub const NO_COURSE: u32 = 4713;
    pub const FOLLOWING: u32 = 4722;
    pub const LAST_WAYPOINT: u32 = 4723;
}

// Colours (sRGB).
const SEA: Rgba = [192, 214, 226, 255];
const LAND: Rgba = [232, 222, 188, 255];
const COAST: Rgba = [118, 100, 72, 255];
const PAPER: Rgba = [200, 221, 234, 255];
const GRID: Rgba = [60, 140, 90, 150];
const GRID_TEXT: Rgba = [50, 80, 70, 255];
const RING: Rgba = [90, 120, 150, 110];
const OWN: Rgba = [15, 25, 55, 255];
const SHIP: Rgba = [170, 30, 30, 255];
const SUB: Rgba = [110, 40, 140, 255];
const DEAD: Rgba = [110, 110, 110, 255];
/// Aircraft contacts (*our colour*).
const AIRCRAFT: Rgba = [200, 110, 20, 255];
const COURSE: Rgba = [25, 60, 170, 255];
const COURSE_DONE: Rgba = [25, 60, 170, 110];
const DRAW: Rgba = [30, 30, 30, 255];
const PENDING: Rgba = [30, 30, 30, 150];
const SOLUTION: Rgba = [215, 20, 20, 255];
const TDC_TARGET: Rgba = [20, 120, 50, 255];
const TORPEDO: Rgba = [10, 130, 60, 255];
const TORPEDO_OLD: Rgba = [10, 130, 60, 120];
const TEXT: Rgba = [20, 25, 35, 255];
const LABEL_BACK: Rgba = [245, 245, 240, 190];
const PANEL: Rgba = [8, 12, 18, 190];
const PANEL_TEXT: Rgba = [235, 235, 235, 255];
const PANEL_SELECTED: Rgba = [130, 190, 255, 255];

/// A running or finished torpedo's track.
#[derive(Debug, Clone, PartialEq)]
struct TorpedoTrack {
    id: UnitId,
    points: Vec<DVec2>,
    launched: f64,
    last_time: f64,
    alive: bool,
}

/// A mouse press being tracked.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Press {
    last: DVec2,
    travelled: f64,
}

/// The cached chart image of the navigation map.
#[derive(Debug)]
struct Background {
    camera: MapCamera,
    size: (u32, u32),
    image: RgbaImage,
    complete: bool,
}

/// The player's boat as the maps see it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct OwnBoat {
    pos: DVec2,
    heading: f64,
    speed: f64,
}

/// A button of the tool strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Button {
    ZoomIn,
    ZoomOut,
    Centre,
    Tool(Tool),
    SendToTdc,
}

impl Button {
    fn label(self) -> &'static str {
        match self {
            Button::ZoomIn => "+",
            Button::ZoomOut => "-",
            Button::Centre => "Boat",
            Button::Tool(t) => t.name(),
            Button::SendToTdc => "To TDC",
        }
    }
}

/// Both maps: cameras, plotted course, drawings, tracks and the chart.
#[derive(Debug)]
pub struct MapState {
    /// The open map, if any.
    pub screen: Option<MapScreen>,
    /// Navigation map camera.
    pub nav: MapCamera,
    /// Attack map scale (metres per pixel); it is centred on the boat plus `attack_offset`.
    pub attack_mpp: f64,
    /// Attack map pan from the boat (metres).
    pub attack_offset: DVec2,
    /// The plotted course.
    pub course: PlottedCourse,
    /// Tool selection and the drawing in progress.
    pub tools: ToolState,
    /// Finished drawings (shared by both maps).
    pub drawings: Vec<Drawing>,
    /// The newest measurement, for "send to TDC".
    pub last_measurement: Option<Measurement>,
    /// What the realism settings allow.
    pub realism: MapRealism,
    /// The original HUD's map page shows its own tool buttons (`Hud::map_view`): the
    /// chart then leaves out OpenSH's tool strip, info panel and scale bar.
    pub original_tools: bool,
    frame: MapFrame,
    chart: Chart,
    messages: Messages,
    background: Option<Background>,
    own: Option<OwnBoat>,
    own_track: Vec<DVec2>,
    torpedoes: Vec<TorpedoTrack>,
    last_tick: Option<Tick>,
    time: f64,
    tdc_bearing: Option<f64>,
    centred_once: bool,
    cursor: Option<DVec2>,
    press: Option<Press>,
    size: DVec2,
}

impl MapState {
    /// Map state for a mission whose frame origin is `info.origin_lat_lon`, with the chart
    /// of `vfs` (`None`: no terrain, open sea) and the navigator's message text.
    pub fn new(info: &MissionInfo, vfs: Option<&Vfs>, messages: Messages) -> Self {
        Self {
            screen: None,
            nav: MapCamera {
                centre: DVec2::ZERO,
                mpp: NAV_ZOOMS[2],
            },
            attack_mpp: ATTACK_ZOOMS[2],
            attack_offset: DVec2::ZERO,
            course: PlottedCourse::default(),
            tools: ToolState::default(),
            drawings: Vec::new(),
            last_measurement: None,
            realism: MapRealism::default(),
            original_tools: false,
            frame: MapFrame::new(info.origin_lat_lon),
            chart: vfs.map(Chart::open).unwrap_or_default(),
            messages,
            background: None,
            own: None,
            own_track: Vec::new(),
            torpedoes: Vec::new(),
            last_tick: None,
            time: 0.0,
            tdc_bearing: None,
            centred_once: false,
            cursor: None,
            press: None,
            size: DVec2::new(1280.0, 720.0),
        }
    }

    /// True while a map is shown.
    pub fn is_open(&self) -> bool {
        self.screen.is_some()
    }

    /// Opens a map (the first time centred on the boat).
    pub fn open(&mut self, screen: MapScreen) {
        if !self.centred_once
            && let Some(own) = self.own
        {
            self.nav.centre = own.pos;
            self.centred_once = true;
        }
        if self.screen != Some(screen) {
            self.tools.cancel();
            if screen == MapScreen::Attack && self.tools.tool == Tool::Course {
                self.tools.select(Tool::Pan);
            }
        }
        self.screen = Some(screen);
    }

    /// Closes the map.
    pub fn close(&mut self) {
        self.screen = None;
        self.press = None;
        self.tools.cancel();
    }

    /// The plane position of the player's boat, if known.
    pub fn own_position(&self) -> Option<DVec2> {
        self.own.map(|o| o.pos)
    }

    fn say(&self, report: NavReport) -> String {
        let (id, fallback) = match report {
            NavReport::Following => (id::FOLLOWING, "Following plotted course!"),
            NavReport::Returning => (id::RETURNING, "Returning to course, sir!"),
            NavReport::NoCourse => (id::NO_COURSE, "No course plotted, sir!"),
            NavReport::LastWaypoint => (id::LAST_WAYPOINT, "Last waypoint reached!"),
        };
        format!("NA: {}", self.messages.text(id, fallback))
    }

    /// Takes a new snapshot: records the tracks and runs the navigator. Call it for every
    /// published snapshot (or at least regularly), map open or not.
    pub fn update(&mut self, snap: &Snapshot) -> MapOutput {
        let mut out = MapOutput::default();
        if self.last_tick == Some(snap.tick) {
            return out;
        }
        self.last_tick = Some(snap.tick);
        self.time = snap.tick.seconds();
        let player = snap
            .player
            .as_ref()
            .and_then(|p| Some((p, snap.units.get(p.id.index())?)));
        self.tdc_bearing = player
            .and_then(|(p, _)| p.tdc.as_ref())
            .map(|t| t.tdc.bearing);
        self.own = player.map(|(_, u)| OwnBoat {
            pos: plane(u.position),
            heading: u.heading,
            speed: u.speed,
        });
        if let Some(own) = self.own {
            if self
                .own_track
                .last()
                .is_none_or(|l| (*l - own.pos).length() >= OWN_TRACK.0)
            {
                if self.own_track.len() >= OWN_TRACK.1 {
                    self.own_track.drain(..OWN_TRACK.1 / 10);
                }
                self.own_track.push(own.pos);
            }
            if !self.centred_once {
                self.nav.centre = own.pos;
                self.centred_once = true;
            }
        }
        self.record_torpedoes(snap);
        if let Some((p, u)) = player.filter(|(_, u)| u.alive) {
            let (command, report) =
                self.course
                    .update(plane(u.position), u.heading, p.ordered_course);
            out.commands.extend(command);
            if let Some(r) = report {
                out.reports.push(self.say(r));
            }
        }
        out
    }

    fn record_torpedoes(&mut self, snap: &Snapshot) {
        for t in &mut self.torpedoes {
            t.alive = false;
        }
        for u in snap.units.iter().filter(|u| u.kind == UnitKind::Torpedo) {
            let pos = plane(u.position);
            match self.torpedoes.iter_mut().find(|t| t.id == u.id) {
                Some(t) => {
                    t.alive = u.alive;
                    if u.alive {
                        t.last_time = self.time;
                    }
                    if u.alive
                        && t.points.len() < TORPEDO_TRACK.1
                        && t.points
                            .last()
                            .is_none_or(|l| (*l - pos).length() >= TORPEDO_TRACK.0)
                    {
                        t.points.push(pos);
                    }
                }
                None if u.alive => {
                    // Only the player's own torpedoes: by the snapshot's launcher, else
                    // (older snapshots) launched next to the boat.
                    let ours = match (u.launcher, snap.player.as_ref()) {
                        (Some(l), Some(p)) => l == p.id,
                        _ => self
                            .own
                            .is_some_and(|o| (o.pos - pos).length() <= OWN_TORPEDO_RADIUS),
                    };
                    if ours {
                        if self.torpedoes.len() >= TORPEDO_TRACK.2
                            && let Some(i) = self.torpedoes.iter().position(|t| !t.alive)
                        {
                            self.torpedoes.remove(i);
                        }
                        self.torpedoes.push(TorpedoTrack {
                            id: u.id,
                            points: vec![pos],
                            launched: self.time,
                            last_time: self.time,
                            alive: true,
                        });
                    }
                }
                None => {}
            }
        }
    }

    /// The camera of `screen`.
    fn camera(&self, screen: MapScreen) -> MapCamera {
        match screen {
            MapScreen::Navigation => self.nav,
            MapScreen::Attack => MapCamera {
                centre: self.own.map_or(DVec2::ZERO, |o| o.pos) + self.attack_offset,
                mpp: self.attack_mpp,
            },
        }
    }

    fn zoom(&mut self, factor: f64, at: Option<DVec2>) {
        let Some(screen) = self.screen else {
            return;
        };
        let size = self.size;
        let at = at.unwrap_or(size * 0.5);
        match screen {
            MapScreen::Navigation => self.nav.zoom_at(factor, at, size, NAV_LIMITS),
            MapScreen::Attack => {
                let mut cam = self.camera(screen);
                cam.zoom_at(factor, at, size, ATTACK_LIMITS);
                self.attack_mpp = cam.mpp;
                self.attack_offset = cam.centre - self.own.map_or(DVec2::ZERO, |o| o.pos);
            }
        }
    }

    /// Steps through the zoom presets (Tab; `out` = Shift+Tab).
    fn zoom_step(&mut self, out: bool) {
        let (steps, current) = match self.screen {
            Some(MapScreen::Navigation) => (&NAV_ZOOMS, self.nav.mpp),
            Some(MapScreen::Attack) => (&ATTACK_ZOOMS, self.attack_mpp),
            None => return,
        };
        let next = if out {
            steps.iter().copied().find(|&s| s > current * 1.01)
        } else {
            steps.iter().rev().copied().find(|&s| s < current * 0.99)
        };
        // Wrap round at the ends.
        let next = next.unwrap_or(if out {
            steps[0]
        } else {
            steps[steps.len() - 1]
        });
        self.zoom(current / next, None);
    }

    fn centre_on_boat(&mut self) {
        match self.screen {
            Some(MapScreen::Navigation) => {
                if let Some(o) = self.own {
                    self.nav.centre = o.pos;
                }
            }
            Some(MapScreen::Attack) => self.attack_offset = DVec2::ZERO,
            None => {}
        }
    }

    /// A key while a map is open (or F5/F6 at any time). Returns `None` if the key is not
    /// the map's (the window handles it as usual).
    pub fn key(&mut self, code: KeyCode, ctrl: bool, shift: bool) -> Option<MapOutput> {
        let toggle = |s: &mut Self, screen| {
            if s.screen == Some(screen) {
                s.close();
            } else {
                s.open(screen);
            }
        };
        match code {
            KeyCode::F5 => {
                toggle(self, MapScreen::Navigation);
                return Some(MapOutput::default());
            }
            KeyCode::F6 => {
                toggle(self, MapScreen::Attack);
                return Some(MapOutput::default());
            }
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
                    self.drawings.clear();
                    self.torpedoes.retain(|t| t.alive);
                    self.last_measurement = None;
                    Some(MapOutput::default())
                }
                _ => None,
            };
        }
        match code {
            KeyCode::Tab => {
                self.zoom_step(shift);
                Some(MapOutput::default())
            }
            KeyCode::Escape => {
                self.back();
                Some(MapOutput::default())
            }
            _ => None,
        }
    }

    /// Esc / right button: cancel the drawing in progress, else drop the tool, else leave
    /// the map.
    fn back(&mut self) {
        if self.tools.cancel() {
            return;
        }
        if self.tools.tool != Tool::Pan {
            self.tools.select(Tool::Pan);
        } else {
            self.close();
        }
    }

    /// A tool button of the original's map page, by its layout name (`Zoom in`, `Ruler`,
    /// ...; matched loosely, case-insensitive). `None` for a name without a tool here.
    pub fn tool_named(&mut self, name: &str) -> Option<MapOutput> {
        let n = name.trim_start_matches('&').to_ascii_lowercase();
        let has = |w: &str| n.contains(w);
        let button = if has("zoom in") || n == "+" {
            Button::ZoomIn
        } else if has("zoom out") || n == "-" {
            Button::ZoomOut
        } else if has("centre") || has("center") {
            Button::Centre
        } else if has("ruler") || has("line") {
            Button::Tool(Tool::Ruler)
        } else if has("compass") || has("circle") {
            Button::Tool(Tool::Compass)
        } else if has("protractor") || has("angle") {
            Button::Tool(Tool::Protractor)
        } else if has("erase") || has("delete") {
            Button::Tool(Tool::Delete)
        } else if has("mark") || has("pencil") {
            Button::Tool(Tool::Mark)
        } else if has("course") || has("waypoint") {
            Button::Tool(Tool::Course)
        } else if has("speed") || has("time") {
            Button::Tool(Tool::Speed)
        } else if has("pointer") || has("select") || has("pan") {
            Button::Tool(Tool::Pan)
        } else {
            return None;
        };
        Some(self.press_button(button))
    }

    /// The navigator's "return to course" order (also off the map).
    pub fn resume_course(&mut self) -> MapOutput {
        let report = self.course.resume();
        MapOutput::report(self.say(report))
    }

    fn press_button(&mut self, b: Button) -> MapOutput {
        match b {
            Button::ZoomIn => self.zoom(2.0, None),
            Button::ZoomOut => self.zoom(0.5, None),
            Button::Centre => self.centre_on_boat(),
            Button::Tool(t) => self.tools.select(t),
            Button::SendToTdc => return self.send_to_tdc(),
        }
        MapOutput::default()
    }

    /// TDC orders for the newest measurement (manual: data must reach the TDC; here a
    /// button instead of the notepad's tick).
    fn send_to_tdc(&mut self) -> MapOutput {
        let Some(m) = self.last_measurement else {
            return MapOutput::report("Nothing measured to send to the TDC".into());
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
                format!(
                    "TDC: bearing {:03.0}, range {}",
                    deg(bearing),
                    distance_text(range)
                ),
            ),
            Measurement::AngleOnBow(a) => (
                vec![TdcCommand::AngleOnBow(a)],
                format!("TDC: angle on bow {}", aob_text(a)),
            ),
            Measurement::Speed { speed, course } => {
                // The measured course becomes the TDC's target course through the AOB at
                // the TDC's bearing (the TDC keeps the course internally:
                // AOB = bearing + 180 - course).
                let mut orders = vec![TdcCommand::TargetSpeed(speed)];
                if let Some(bearing) = self.tdc_bearing {
                    orders.push(TdcCommand::AngleOnBow(wrap_signed(
                        bearing + std::f64::consts::PI - course,
                    )));
                }
                (
                    orders,
                    format!(
                        "TDC: target speed {:.1} kn, course {:03.0}",
                        speed * MS_TO_KNOTS,
                        deg(course)
                    ),
                )
            }
            _ => {
                return MapOutput::report(
                    "Only a line from the boat, an angle on bow or a speed can go to the TDC"
                        .into(),
                );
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
                self.press = Some(Press {
                    last: pos,
                    travelled: 0.0,
                });
            }
            // The original: the right button leaves the station.
            MouseButton::Right => self.back(),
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
        if press.travelled > DRAG_THRESHOLD {
            return MapOutput::default();
        }
        let p = self.camera(screen).to_plane(pos, self.size);
        self.click(screen, p)
    }

    fn click(&mut self, screen: MapScreen, p: DVec2) -> MapOutput {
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
            ToolAction::Waypoint(w) => match self.course.add(w) {
                Some(r) => MapOutput::report(self.say(r)),
                None => MapOutput::default(),
            },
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

    /// The mouse moved to `pos`; true if the map should be redrawn.
    pub fn mouse_move(&mut self, pos: DVec2) -> bool {
        let Some(screen) = self.screen else {
            return false;
        };
        self.cursor = Some(pos);
        if let Some(press) = self.press.as_mut() {
            let delta = pos - press.last;
            press.travelled += delta.length();
            press.last = pos;
            if press.travelled > DRAG_THRESHOLD {
                match screen {
                    MapScreen::Navigation => self.nav.drag(delta),
                    MapScreen::Attack => {
                        self.attack_offset += DVec2::new(-delta.x, delta.y) * self.attack_mpp;
                    }
                }
            }
        }
        true
    }

    /// Mouse wheel: zoom around the cursor (`lines` > 0 = closer).
    pub fn wheel(&mut self, lines: f64) {
        self.zoom(WHEEL_ZOOM.powf(lines), self.cursor);
    }

    /// The tool strip: buttons and their rectangles (x, y, w, h), right-aligned at the top.
    fn strip(&self, screen: MapScreen, width: f64, scale: u32) -> Vec<(Button, [i32; 4])> {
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
            .map(|b| Canvas::text_width(b.label(), scale) + 2 * pad)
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

    fn button_at(&self, screen: MapScreen, pos: DVec2) -> Option<Button> {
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

    /// Renders the open map for `snap` at `width` × `height`. Loads chart cells for at most
    /// `budget` (`None`: everything). Returns the image and whether the chart is complete
    /// (if not, draw again soon). `None` if no map is open.
    pub fn draw(
        &mut self,
        snap: &Snapshot,
        info: &MissionInfo,
        width: u32,
        height: u32,
        budget: Option<Duration>,
    ) -> Option<(RgbaImage, bool)> {
        let screen = self.screen?;
        self.size = DVec2::new(f64::from(width), f64::from(height));
        let cam = self.camera(screen);
        let mut complete = true;
        let mut c = match screen {
            MapScreen::Navigation => {
                let (canvas, done) = self.nav_background(width, height, budget);
                complete = done;
                canvas
            }
            MapScreen::Attack => Canvas::new(width, height, PAPER),
        };
        let p = Plot {
            cam,
            size: self.size,
            scale: ui_scale(self.size),
        };
        if screen == MapScreen::Attack {
            self.draw_rings(&mut c, &p);
        }
        self.draw_tracks(&mut c, &p, screen);
        if screen == MapScreen::Navigation {
            self.draw_course(&mut c, &p);
        }
        self.draw_contacts(&mut c, &p, snap, screen);
        if screen == MapScreen::Attack {
            self.draw_tdc(&mut c, &p, snap);
        }
        self.draw_own(&mut c, &p, screen);
        self.draw_drawings(&mut c, &p, info);
        self.draw_pending(&mut c, &p);
        self.draw_frame(&mut c, &p, screen, snap);
        Some((c.into_image(), complete))
    }

    /// The chart with the lat/long grid, from the cache when the view did not change.
    fn nav_background(
        &mut self,
        width: u32,
        height: u32,
        budget: Option<Duration>,
    ) -> (Canvas, bool) {
        if let Some(bg) = &self.background
            && bg.complete
            && bg.size == (width, height)
            && bg.camera == self.nav
        {
            return (Canvas::from_image(bg.image.clone()), true);
        }
        let mut c = Canvas::new(width, height, SEA);
        let style = ChartStyle {
            sea: SEA,
            land: LAND,
            coast: COAST,
        };
        let complete = self
            .chart
            .draw(&mut c, &self.nav, &self.frame, &style, budget);
        let p = Plot {
            cam: self.nav,
            size: DVec2::new(f64::from(width), f64::from(height)),
            scale: ui_scale(DVec2::new(f64::from(width), f64::from(height))),
        };
        self.draw_grid(&mut c, &p);
        self.background = Some(Background {
            camera: self.nav,
            size: (width, height),
            image: c.image().clone(),
            complete,
        });
        (c, complete)
    }

    /// Latitude/longitude lines with labels at the right and bottom edges.
    fn draw_grid(&self, c: &mut Canvas, p: &Plot) {
        let step = grid_step(p.cam.mpp, 140.0);
        let (sw, ne) = p.cam.bounds(p.size);
        let (gsw, gne) = (self.frame.geo(sw), self.frame.geo(ne));
        let s = 1;
        let th = Canvas::text_height(s);
        let mut lat = (gsw.lat / step).floor() * step;
        while lat <= gne.lat + step {
            let y = p
                .cam
                .to_screen(
                    self.frame
                        .plane(opensh_core::coords::GeoPos::new(gsw.lon, lat, 0.0)),
                    p.size,
                )
                .y;
            c.line(DVec2::new(0.0, y), DVec2::new(p.size.x, y), 1.0, GRID);
            let text = angle_label(lat, ['N', 'S']);
            let x = p.size.x as i32 - Canvas::text_width(&text, s) - 4;
            c.text(x, y as i32 - th - 2, &text, GRID_TEXT, s);
            lat += step;
        }
        let mut lon = (gsw.lon / step).floor() * step;
        while lon <= gne.lon + step {
            let x = p
                .cam
                .to_screen(
                    self.frame
                        .plane(opensh_core::coords::GeoPos::new(lon, gsw.lat, 0.0)),
                    p.size,
                )
                .x;
            c.line(DVec2::new(x, 0.0), DVec2::new(x, p.size.y), 1.0, GRID);
            let text = angle_label(opensh_core::coords::wrap_lon(lon), ['E', 'W']);
            c.text(x as i32 + 3, p.size.y as i32 - th - 4, &text, GRID_TEXT, s);
            lon += step;
        }
    }

    /// Attack map: range rings and a bearing fan around the boat (the original's chart
    /// shows a fan of lines and arcs, `notes/manual/attack-stations.md`).
    fn draw_rings(&self, c: &mut Canvas, p: &Plot) {
        let Some(own) = self.own else {
            return;
        };
        let centre = p.cam.to_screen(own.pos, p.size);
        let step = crate::map_view::nice_step(160.0 * p.cam.mpp);
        let reach = p.size.length() * p.cam.mpp;
        let mut r = step;
        while r <= reach {
            c.circle(centre, r / p.cam.mpp, 1.0, RING);
            let at = centre + DVec2::new(3.0, -r / p.cam.mpp - 10.0);
            c.text(at.x as i32, at.y as i32, &distance_text(r), RING, 1);
            r += step;
        }
        for k in 0..12 {
            let b = f64::from(k) * 30f64.to_radians();
            let end = p.cam.to_screen(own.pos + direction(b) * reach, p.size);
            c.line(centre, end, 1.0, RING);
        }
    }

    fn draw_tracks(&self, c: &mut Canvas, p: &Plot, screen: MapScreen) {
        if screen == MapScreen::Navigation && self.own_track.len() > 1 {
            let pts: Vec<DVec2> = self
                .own_track
                .iter()
                .chain(self.own.as_ref().map(|o| &o.pos))
                .map(|q| p.cam.to_screen(*q, p.size))
                .collect();
            for w in pts.windows(2) {
                c.dashed_line(w[0], w[1], 1.0, 3.0, 3.0, [15, 25, 55, 140]);
            }
        }
        for t in &self.torpedoes {
            let pts: Vec<DVec2> = t
                .points
                .iter()
                .map(|q| p.cam.to_screen(*q, p.size))
                .collect();
            let color = if t.alive { TORPEDO } else { TORPEDO_OLD };
            c.polyline(&pts, 2.0, color);
            if let Some(&head) = pts.last() {
                c.disc(head, 3.0, color);
                if t.alive {
                    // Run time since launch (the original's green line carries a time).
                    let text = duration_text(t.last_time - t.launched);
                    c.label(
                        head.x as i32 + 6,
                        head.y as i32 - 4,
                        &text,
                        TORPEDO,
                        LABEL_BACK,
                        1,
                    );
                }
            }
        }
    }

    fn draw_course(&self, c: &mut Canvas, p: &Plot) {
        let wps = &self.course.waypoints;
        if wps.is_empty() {
            return;
        }
        let to = |q: DVec2| p.cam.to_screen(q, p.size);
        let next = self.course.next.min(wps.len());
        // Passed legs dim, the leg from the boat and the remaining legs solid.
        for i in 1..next {
            c.line(to(wps[i - 1]), to(wps[i]), 1.5, COURSE_DONE);
        }
        let mut from = self.own.map(|o| o.pos);
        let speed = self.own.map_or(0.0, |o| o.speed);
        let mut dist = 0.0;
        for (i, w) in wps.iter().enumerate() {
            let s = to(*w);
            if i >= next {
                if let Some(f) = from {
                    if i == next && !self.course.following {
                        c.dashed_line(to(f), s, 2.0, 8.0, 5.0, COURSE);
                    } else {
                        c.line(to(f), s, 2.0, COURSE);
                    }
                    dist += (*w - f).length();
                }
                from = Some(*w);
                c.circle(s, 5.0, 2.0, COURSE);
                let eta = if speed > 0.3 {
                    duration_text(dist / speed)
                } else {
                    "-".into()
                };
                let text = format!("{} {} {eta}", i + 1, distance_text(dist));
                c.label(s.x as i32 + 8, s.y as i32 - 4, &text, COURSE, LABEL_BACK, 1);
            } else {
                c.circle(s, 4.0, 1.0, COURSE_DONE);
            }
        }
    }

    fn draw_contacts(&self, c: &mut Canvas, p: &Plot, snap: &Snapshot, screen: MapScreen) {
        let Some(own) = self.own else {
            return;
        };
        let lock = snap
            .player
            .as_ref()
            .and_then(|pl| pl.tdc.as_ref())
            .and_then(|t| t.tdc.lock);
        let vector_seconds = match screen {
            MapScreen::Attack => VECTOR_SECONDS.0,
            MapScreen::Navigation => VECTOR_SECONDS.1,
        };
        for contact in &snap.contacts {
            let Some(u) = snap.units.get(contact.target.index()) else {
                continue;
            };
            if u.kind == UnitKind::Torpedo {
                continue;
            }
            let pos = own.pos + direction(contact.bearing) * contact.range;
            let s = p.cam.to_screen(pos, p.size);
            let color = match (u.alive, u.kind) {
                (false, _) => DEAD,
                (_, UnitKind::Submarine) => SUB,
                (_, UnitKind::Aircraft) => AIRCRAFT,
                _ => SHIP,
            };
            // Aircraft move too fast for a course vector at the map's time scale.
            let vector = u.kind != UnitKind::Aircraft;
            if self.realism.contact_vectors && vector && u.alive && u.speed > 0.05 {
                let end = p.cam.to_screen(
                    pos + direction(u.heading) * u.speed * vector_seconds,
                    p.size,
                );
                let end = if (end - s).length() < 12.0 {
                    s + (end - s).normalize_or_zero() * 12.0
                } else {
                    end
                };
                c.line(s, end, 1.5, color);
            }
            symbol(c, s, u.kind, u.alive, color, p.scale);
            if lock == Some(u.id) {
                let r = 9.0 * f64::from(p.scale);
                c.rect_outline(
                    (s.x - r) as i32,
                    (s.y - r) as i32,
                    (2.0 * r) as i32,
                    (2.0 * r) as i32,
                    SOLUTION,
                );
            }
            if screen == MapScreen::Attack {
                let kind = match u.kind {
                    UnitKind::Submarine => "Sub",
                    UnitKind::Aircraft => "Aircraft",
                    _ => "Ship",
                };
                let mut text = format!(
                    "{kind} {:03.0} {}",
                    deg(contact.bearing),
                    distance_text(contact.range)
                );
                if self.realism.contact_vectors && u.alive {
                    text.push_str(&format!(" {:.0} kn", u.speed * MS_TO_KNOTS));
                }
                c.label(s.x as i32 + 10, s.y as i32 + 6, &text, color, LABEL_BACK, 1);
            }
        }
    }

    /// The TDC's picture: its target (bearing, range, course, speed as entered), the
    /// bearing line and the solution as a red line to the predicted hit point.
    fn draw_tdc(&self, c: &mut Canvas, p: &Plot, snap: &Snapshot) {
        let (Some(own), Some(t)) = (
            self.own,
            snap.player.as_ref().and_then(|pl| pl.tdc.as_ref()),
        ) else {
            return;
        };
        let to = |q: DVec2| p.cam.to_screen(q, p.size);
        let tdc = &t.tdc;
        if tdc.range > 0.0 {
            let target = own.pos + direction(tdc.bearing) * tdc.range;
            c.dashed_line(to(own.pos), to(target), 1.0, 6.0, 4.0, TDC_TARGET);
            c.circle(to(target), 7.0, 2.0, TDC_TARGET);
            if let Some(s) = t.solution {
                c.dashed_line(to(target), to(s.hit), 1.5, 6.0, 4.0, TDC_TARGET);
            } else if tdc.target_speed > 0.0 {
                let ahead =
                    target + direction(tdc.target_course) * tdc.target_speed * VECTOR_SECONDS.0;
                c.line(to(target), to(ahead), 1.5, TDC_TARGET);
            }
        }
        if let Some(s) = t.solution {
            let hit = to(s.hit);
            c.line(to(own.pos), hit, 2.0, SOLUTION);
            let x = 5.0;
            c.line(hit - DVec2::splat(x), hit + DVec2::splat(x), 2.0, SOLUTION);
            c.line(
                hit + DVec2::new(-x, x),
                hit + DVec2::new(x, -x),
                2.0,
                SOLUTION,
            );
            let mut text = format!(
                "gyro {:+.0}  run {}",
                s.gyro.to_degrees(),
                duration_text(s.run_time)
            );
            if !s.gyro_ok {
                text.push_str("  GYRO LIMIT");
            }
            if !s.range_ok {
                text.push_str("  OUT OF RANGE");
            }
            c.label(
                hit.x as i32 + 10,
                hit.y as i32 - 14,
                &text,
                SOLUTION,
                LABEL_BACK,
                1,
            );
        }
    }

    fn draw_own(&self, c: &mut Canvas, p: &Plot, screen: MapScreen) {
        let Some(own) = self.own else {
            return;
        };
        let s = p.cam.to_screen(own.pos, p.size);
        let fwd = direction(own.heading);
        let fwd_s = DVec2::new(fwd.x, -fwd.y);
        let length_px = OWN_LENGTH / p.cam.mpp;
        if length_px >= 14.0 {
            // Hull outline: pointed bow, rounded-off stern, beam 1/9 of the length.
            let side = DVec2::new(-fwd_s.y, fwd_s.x);
            let (l, b) = (length_px * 0.5, length_px / 18.0);
            let hull = [
                s + fwd_s * l,
                s + fwd_s * (l * 0.55) + side * b,
                s - fwd_s * (l * 0.8) + side * b * 0.8,
                s - fwd_s * l,
                s - fwd_s * (l * 0.8) - side * b * 0.8,
                s + fwd_s * (l * 0.55) - side * b,
            ];
            c.fill_convex(&hull, OWN);
        } else {
            // Ringed dot with an arrow (as on the original's chart).
            let k = f64::from(p.scale);
            c.circle(s, 6.0 * k, 1.5, OWN);
            c.disc(s, 2.5 * k, OWN);
        }
        // Heading line: a fixed length ahead on the navigation map, to the edge on the
        // attack map.
        let reach = match screen {
            MapScreen::Navigation => 40.0 * f64::from(p.scale),
            MapScreen::Attack => p.size.length(),
        };
        let start = s + fwd_s * (length_px * 0.5).max(6.0);
        c.dashed_line(start, start + fwd_s * reach, 1.5, 10.0, 6.0, OWN);
    }

    fn draw_drawings(&self, c: &mut Canvas, p: &Plot, info: &MissionInfo) {
        let to = |q: DVec2| p.cam.to_screen(q, p.size);
        for d in &self.drawings {
            match *d {
                Drawing::Mark(f) => {
                    let s = to(f.pos);
                    c.line(s - DVec2::splat(5.0), s + DVec2::splat(5.0), 2.0, DRAW);
                    c.line(
                        s + DVec2::new(-5.0, 5.0),
                        s + DVec2::new(5.0, -5.0),
                        2.0,
                        DRAW,
                    );
                    let t = info.time_at(f.time);
                    let text = format!("{:02}:{:02}", t.hour, t.minute);
                    c.label(s.x as i32 + 8, s.y as i32 - 12, &text, DRAW, LABEL_BACK, 1);
                }
                Drawing::Ruler(a, b) => ruler(c, to(a), to(b), a, b, DRAW),
                Drawing::Circle(centre, edge) => {
                    let r = (edge - centre).length();
                    c.circle(to(centre), r / p.cam.mpp, 1.5, DRAW);
                    c.line(to(centre), to(edge), 1.0, DRAW);
                    let m = (to(centre) + to(edge)) * 0.5;
                    c.label(
                        m.x as i32 + 4,
                        m.y as i32 + 4,
                        &distance_text(r),
                        DRAW,
                        LABEL_BACK,
                        1,
                    );
                }
                Drawing::Protractor(t, a, o) => protractor(c, to(t), to(a), to(o), t, a, o, DRAW),
                Drawing::Speed(a, b) => {
                    let (sa, sb) = (to(a.pos), to(b.pos));
                    c.line(sa, sb, 2.0, DRAW);
                    c.disc(sa, 3.0, DRAW);
                    c.disc(sb, 3.0, DRAW);
                    if let Some((speed, course)) = speed_course(a, b) {
                        let text = format!(
                            "{:.1} kn {:03.0} ({})",
                            speed * MS_TO_KNOTS,
                            deg(course),
                            duration_text(b.time - a.time)
                        );
                        c.label(sb.x as i32 + 8, sb.y as i32 + 4, &text, DRAW, LABEL_BACK, 1);
                    }
                }
            }
        }
    }

    /// The drawing in progress, rubber-banded to the cursor.
    fn draw_pending(&self, c: &mut Canvas, p: &Plot) {
        let (Some(first), Some(cursor)) = (self.tools.pending.first(), self.cursor) else {
            return;
        };
        let to = |q: DVec2| p.cam.to_screen(q, p.size);
        let cur = p.cam.to_plane(cursor, p.size);
        match self.tools.tool {
            Tool::Ruler => ruler(c, to(first.pos), cursor, first.pos, cur, PENDING),
            Tool::Compass => {
                let r = (cur - first.pos).length();
                c.circle(to(first.pos), r / p.cam.mpp, 1.0, PENDING);
                c.line(to(first.pos), cursor, 1.0, PENDING);
                c.label(
                    cursor.x as i32 + 10,
                    cursor.y as i32,
                    &distance_text(r),
                    DRAW,
                    LABEL_BACK,
                    1,
                );
            }
            Tool::Protractor => match self.tools.pending.get(1) {
                Some(ahead) => protractor(
                    c,
                    to(first.pos),
                    to(ahead.pos),
                    cursor,
                    first.pos,
                    ahead.pos,
                    cur,
                    PENDING,
                ),
                None => c.line(to(first.pos), cursor, 1.5, PENDING),
            },
            Tool::Speed => {
                c.line(to(first.pos), cursor, 1.5, PENDING);
                let elapsed = self.time - first.time;
                let mut text = format!("timer {}", duration_text(elapsed));
                if elapsed > 0.0 {
                    let speed = (cur - first.pos).length() / elapsed;
                    text.push_str(&format!("  {:.1} kn", speed * MS_TO_KNOTS));
                }
                c.label(
                    cursor.x as i32 + 10,
                    cursor.y as i32,
                    &text,
                    DRAW,
                    LABEL_BACK,
                    1,
                );
            }
            _ => {}
        }
    }

    /// Title, tool strip, info panel, scale bar and compass rose.
    fn draw_frame(&self, c: &mut Canvas, p: &Plot, screen: MapScreen, snap: &Snapshot) {
        let s = p.scale;
        let th = Canvas::text_height(s);
        // The original page has its own compass and scale (under the gauges here).
        if self.original_tools {
            return;
        }
        // Tool strip.
        let strip = self.strip(screen, p.size.x, STRIP_SCALE);
        let strip_bottom = strip.first().map_or(0, |(_, r)| r[1] + r[3]);
        for (b, [x, y, w, h]) in strip {
            let selected = matches!(b, Button::Tool(t) if t == self.tools.tool);
            c.fill_rect(x, y, w, h, PANEL);
            if selected {
                c.rect_outline(x, y, w, h, PANEL_SELECTED);
            }
            let color = if selected { PANEL_SELECTED } else { PANEL_TEXT };
            c.text(x + STRIP_PAD, y + STRIP_PAD, b.label(), color, STRIP_SCALE);
        }
        // Info panel under the strip, right-aligned.
        let mut lines = vec![format!("{}  ({})", screen.title(), self.tools.tool.name())];
        lines.push(self.tools.tool.hint(self.tools.pending.len()).to_string());
        if let Some(cursor) = self.cursor {
            let q = p.cam.to_plane(cursor, p.size);
            let g = self.frame.geo(q);
            let mut line = format!(
                "{} {}",
                angle_minutes(g.lat, ['N', 'S']),
                angle_minutes(opensh_core::coords::wrap_lon(g.lon), ['E', 'W'])
            );
            if let Some(own) = self.own {
                let (r, b) = range_bearing(own.pos, q);
                line.push_str(&format!("  brg {:03.0} rng {}", deg(b), distance_text(r)));
            }
            lines.push(line);
        }
        if screen == MapScreen::Navigation && !self.course.remaining().is_empty() {
            let own = self.own.map_or(DVec2::ZERO, |o| o.pos);
            let dist = self.course.distance_to_end(own);
            let speed = self.own.map_or(0.0, |o| o.speed);
            lines.push(format!(
                "Course: {} waypoints, {} to the end{}{}",
                self.course.remaining().len(),
                distance_text(dist),
                if speed > 0.3 {
                    format!(", {}", duration_text(dist / speed))
                } else {
                    String::new()
                },
                if self.course.following {
                    ", following"
                } else {
                    ", not following (Ctrl+R)"
                }
            ));
        }
        if screen == MapScreen::Attack
            && let Some(t) = snap.player.as_ref().and_then(|pl| pl.tdc.as_ref())
        {
            lines.push(format!(
                "TDC brg {:03.0} rng {} AOB {} spd {:.1} kn",
                deg(t.tdc.bearing),
                distance_text(t.tdc.range),
                aob_text(t.aob),
                t.tdc.target_speed * MS_TO_KNOTS
            ));
        }
        if let Some(m) = self.last_measurement {
            lines.push(format!(
                "Measured: {}  (Ctrl+S: to TDC)",
                measurement_text(m)
            ));
        }
        let width = lines
            .iter()
            .map(|l| Canvas::text_width(l, 1))
            .max()
            .unwrap_or(0)
            + 12;
        let x = p.size.x as i32 - width - 4;
        let y = strip_bottom + 6;
        let lh = Canvas::text_height(1) + 4;
        c.fill_rect(x, y, width, lines.len() as i32 * lh + 8, PANEL);
        for (i, l) in lines.iter().enumerate() {
            let color = if i == 0 { PANEL_SELECTED } else { PANEL_TEXT };
            c.text(x + 6, y + 4 + i as i32 * lh, l, color, 1);
        }
        // Scale bar, bottom centre (the HUD's log takes the bottom left).
        let (_, px, label) = scale_bar(p.cam.mpp, 0.2 * p.size.x);
        let bx = (p.size.x * 0.42) as i32;
        let by = p.size.y as i32 - 3 * th - 10;
        let bar = px.round() as i32;
        c.fill_rect(
            bx - 6,
            by - th - 8,
            bar + 12 + Canvas::text_width(&label, s),
            2 * th + 14,
            LABEL_BACK,
        );
        c.fill_rect(bx, by, bar, 3, TEXT);
        for k in 0..=4 {
            c.fill_rect(bx + bar * k / 4, by - 4, 1, 7, TEXT);
        }
        c.text(bx, by - th - 8, "0", TEXT, s);
        c.text(bx + bar + 6, by - th / 2, &label, TEXT, s);
        self.draw_rose(c, p);
    }

    /// The compass rose, bottom right.
    fn draw_rose(&self, c: &mut Canvas, p: &Plot) {
        let s = p.scale;
        let th = Canvas::text_height(s);
        let r = 22.0 * f64::from(s);
        let centre = DVec2::new(
            p.size.x - r - 16.0,
            p.size.y - r - 3.0 * f64::from(th) - 10.0,
        );
        c.circle(centre, r, 1.0, [60, 70, 90, 160]);
        for k in 0..4 {
            let d = direction(f64::from(k) * std::f64::consts::FRAC_PI_2);
            let d = DVec2::new(d.x, -d.y);
            c.line(centre - d * r * 0.3, centre + d * r, 1.0, [60, 70, 90, 200]);
        }
        c.fill_convex(
            &[
                centre + DVec2::new(0.0, -r),
                centre + DVec2::new(4.0, -r * 0.3),
                centre + DVec2::new(-4.0, -r * 0.3),
            ],
            [60, 70, 90, 230],
        );
        c.text(
            centre.x as i32 - 4 * s as i32,
            (centre.y - r) as i32 - th - 3,
            "N",
            TEXT,
            s,
        );
    }
}

/// Screen mapping of one draw call.
#[derive(Debug, Clone, Copy)]
struct Plot {
    cam: MapCamera,
    size: DVec2,
    scale: u32,
}

/// Text scale for a screen size (as the HUD: 2 from 1100 × 700).
fn ui_scale(size: DVec2) -> u32 {
    if size.y >= 700.0 && size.x >= 1100.0 {
        2
    } else {
        1
    }
}

/// A mission-frame position as a plane point.
fn plane(p: glam::DVec3) -> DVec2 {
    opensh_sim::tdc::solve::plane(p)
}

fn deg(radians: f64) -> f64 {
    radians.to_degrees().rem_euclid(360.0)
}

/// Signed AOB as the TDC dial shows it: `60 S` / `60 P`.
fn aob_text(aob: f64) -> String {
    let a = wrap_signed(aob);
    format!(
        "{:.0} {}",
        a.abs().to_degrees(),
        if a >= 0.0 { "S" } else { "P" }
    )
}

/// Degrees and decimal minutes: `47o30.2'N`.
fn angle_minutes(deg: f64, ns: [char; 2]) -> String {
    let hemi = if deg < 0.0 { ns[1] } else { ns[0] };
    let m = deg.abs() * 60.0;
    format!("{}o{:04.1}'{hemi}", (m / 60.0).floor(), m % 60.0)
}

fn measurement_text(m: Measurement) -> String {
    match m {
        Measurement::RangeBearing { range, bearing, .. } => {
            format!("{} at {:03.0}", distance_text(range), deg(bearing))
        }
        Measurement::Radius(r) => format!("radius {}", distance_text(r)),
        Measurement::AngleOnBow(a) => format!("AOB {}", aob_text(a)),
        Measurement::Speed { speed, course } => {
            format!("{:.1} kn on {:03.0}", speed * MS_TO_KNOTS, deg(course))
        }
    }
}

/// A contact symbol: ships a diamond, submarines a flat hexagon, wrecks a cross.
fn symbol(c: &mut Canvas, s: DVec2, kind: UnitKind, alive: bool, color: Rgba, scale: u32) {
    let k = 5.0 * f64::from(scale);
    if !alive {
        c.line(s - DVec2::splat(k), s + DVec2::splat(k), 2.0, color);
        c.line(s + DVec2::new(-k, k), s + DVec2::new(k, -k), 2.0, color);
        return;
    }
    let pts: Vec<DVec2> = match kind {
        // An aircraft: a cross of wings and fuselage.
        UnitKind::Aircraft => {
            c.line(
                s + DVec2::new(-k * 1.4, 0.0),
                s + DVec2::new(k * 1.4, 0.0),
                3.0,
                color,
            );
            c.line(
                s + DVec2::new(0.0, -k),
                s + DVec2::new(0.0, k * 1.2),
                3.0,
                color,
            );
            c.line(
                s + DVec2::new(-k * 0.5, k * 1.1),
                s + DVec2::new(k * 0.5, k * 1.1),
                2.5,
                color,
            );
            return;
        }
        UnitKind::Submarine => vec![
            s + DVec2::new(-k * 1.3, 0.0),
            s + DVec2::new(-k * 0.6, -k * 0.6),
            s + DVec2::new(k * 0.6, -k * 0.6),
            s + DVec2::new(k * 1.3, 0.0),
            s + DVec2::new(k * 0.6, k * 0.6),
            s + DVec2::new(-k * 0.6, k * 0.6),
        ],
        _ => vec![
            s + DVec2::new(0.0, -k),
            s + DVec2::new(k, 0.0),
            s + DVec2::new(0.0, k),
            s + DVec2::new(-k, 0.0),
        ],
    };
    c.fill_convex(&pts, color);
    c.polyline(
        &[pts.as_slice(), &pts[..1]].concat(),
        1.0,
        [255, 255, 255, 200],
    );
}

/// A line with its length and bearing at the middle.
fn ruler(c: &mut Canvas, sa: DVec2, sb: DVec2, a: DVec2, b: DVec2, color: Rgba) {
    c.line(sa, sb, 1.5, color);
    c.disc(sa, 2.5, color);
    let (r, brg) = range_bearing(a, b);
    let m = (sa + sb) * 0.5;
    let text = format!("{} {:03.0}", distance_text(r), deg(brg));
    c.label(m.x as i32 + 6, m.y as i32 + 6, &text, DRAW, LABEL_BACK, 1);
}

/// The protractor: target → ahead (its course) and target → observer, with the AOB.
#[allow(clippy::too_many_arguments)]
fn protractor(
    c: &mut Canvas,
    st: DVec2,
    sa: DVec2,
    so: DVec2,
    t: DVec2,
    a: DVec2,
    o: DVec2,
    color: Rgba,
) {
    c.line(st, sa, 2.0, color);
    c.dashed_line(st, so, 1.5, 6.0, 4.0, color);
    c.disc(st, 3.0, color);
    let aob = angle_on_bow(t, a, o);
    let text = format!("AOB {}", aob_text(aob));
    c.label(st.x as i32 + 8, st.y as i32 + 8, &text, DRAW, LABEL_BACK, 1);
}

/// The size to draw the HUD at over a map of `width` × `height` (small text; its event
/// log still at the bottom left).
pub fn hud_size(width: u32, height: u32) -> (u32, u32) {
    (width.min(HUD_WIDTH_ON_MAP), height)
}

/// Blends `top` (the HUD) over `base` (the map).
pub fn compose(base: RgbaImage, top: &RgbaImage) -> RgbaImage {
    let mut c = Canvas::from_image(base);
    c.composite_at(top, 0, 0);
    c.into_image()
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_core::astro::UtcDateTime;
    use opensh_sim::snapshot::{PlayerView, UnitView};
    use opensh_sim::{EngineOrder, Side};

    fn info() -> MissionInfo {
        MissionInfo {
            start: UtcDateTime::new(1941, 6, 1, 12, 0, 0.0).unwrap(),
            origin_lat_lon: (50.0, -20.0),
        }
    }

    fn unit(id: u32, kind: UnitKind, pos: glam::DVec3, heading: f64) -> UnitView {
        UnitView {
            id: UnitId(id),
            kind,
            side: Side::Allies,
            name: format!("u{id}"),
            class: String::new(),
            model: String::new(),
            position: pos,
            heading,
            pitch: 0.0,
            roll: 0.0,
            speed: 4.0,
            alive: true,
            integrity: 1.0,
            ..UnitView::default()
        }
    }

    fn snapshot(tick: u64) -> Snapshot {
        let t = tick as f64 / 20.0;
        // From an empty state, so fields added to the snapshot later keep their defaults.
        let mut snap = Snapshot::capture(&opensh_sim::SimState::new(1));
        snap.tick = Tick(tick);
        snap.units = vec![
            unit(
                0,
                UnitKind::Submarine,
                glam::DVec3::new(0.0, 0.0, -4.0 * t),
                0.0,
            ),
            unit(
                1,
                UnitKind::Ship,
                glam::DVec3::new(2000.0, 0.0, -3000.0),
                4.7,
            ),
        ];
        snap.player = Some(PlayerView {
            telegraph: EngineOrder::Standard,
            ..PlayerView::default()
        });
        snap.contacts = vec![opensh_sim::sensors::ContactView {
            target: UnitId(1),
            bearing: 2000f64.atan2(3000.0),
            range: 2000f64.hypot(3000.0),
        }];
        snap
    }

    #[test]
    fn plotted_course_is_followed_with_course_orders() {
        let mut m = MapState::new(&info(), None, Messages::default());
        m.update(&snapshot(0));
        m.open(MapScreen::Navigation);
        m.tools.select(Tool::Course);
        let out = m.click(MapScreen::Navigation, DVec2::new(1000.0, 1000.0));
        assert_eq!(
            out.reports,
            vec!["NA: Following plotted course!".to_string()]
        );
        let out = m.update(&snapshot(20));
        assert!(
            matches!(out.commands.as_slice(), [Command::Course(b)] if (b.to_degrees() - 45.0).abs() < 1.0)
        );
        // A repeated snapshot does nothing.
        assert_eq!(m.update(&snapshot(20)), MapOutput::default());
    }

    #[test]
    fn both_maps_draw_without_data() {
        let mut m = MapState::new(&info(), None, Messages::default());
        let snap = snapshot(40);
        m.update(&snap);
        assert!(m.draw(&snap, &info(), 320, 200, None).is_none(), "closed");
        for screen in [MapScreen::Navigation, MapScreen::Attack] {
            m.open(screen);
            m.tools.select(Tool::Ruler);
            m.click(screen, DVec2::ZERO);
            m.cursor = Some(DVec2::new(10.0, 10.0));
            let (img, complete) = m.draw(&snap, &info(), 640, 400, None).unwrap();
            assert!(complete);
            assert_eq!((img.width, img.height), (640, 400));
        }
    }

    #[test]
    fn keys_open_switch_and_close() {
        let mut m = MapState::new(&info(), None, Messages::default());
        assert!(
            m.key(KeyCode::Tab, false, false).is_none(),
            "closed: not ours"
        );
        m.key(KeyCode::F5, false, false);
        assert_eq!(m.screen, Some(MapScreen::Navigation));
        m.key(KeyCode::F6, false, false);
        assert_eq!(m.screen, Some(MapScreen::Attack));
        let before = m.attack_mpp;
        m.key(KeyCode::Tab, false, false);
        assert!(m.attack_mpp < before);
        m.key(KeyCode::KeyL, true, false);
        assert_eq!(m.tools.tool, Tool::Ruler);
        m.key(KeyCode::Escape, false, false);
        assert_eq!(m.tools.tool, Tool::Pan);
        m.key(KeyCode::Escape, false, false);
        assert!(!m.is_open());
    }

    #[test]
    fn measurements_go_to_the_tdc() {
        let mut m = MapState::new(&info(), None, Messages::default());
        m.update(&snapshot(0));
        m.open(MapScreen::Attack);
        m.tools.select(Tool::Ruler);
        m.click(MapScreen::Attack, DVec2::ZERO);
        m.click(MapScreen::Attack, DVec2::new(0.0, 1500.0));
        let out = m.key(KeyCode::KeyS, true, false).unwrap();
        assert_eq!(
            out.commands,
            vec![
                Command::Tdc(TdcCommand::Bearing(0.0)),
                Command::Tdc(TdcCommand::Range(1500.0))
            ]
        );
    }
}
