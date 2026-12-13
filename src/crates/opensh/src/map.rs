//! The navigation map (F5) and the attack map (F6): 2D plots of the player's boat, its
//! contacts, the plotted course, torpedo tracks and the TDC's solution, with the plotting
//! tools (`documentation/game/maps.md`, "Maps").
//!
//! Sources: `notes/manual/sensors-and-radio.md` (navigation map, its tools),
//! `notes/manual/attack-stations.md` (attack map: contacts, the solution as a red line,
//! pan by drag, zoom by Tab or wheel), `notes/observed/ui/stations.md` (chart look: pale sea,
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

use std::time::{Duration, Instant};

use glam::DVec2;
use opensh_campaign::grid::GridSquare;
use opensh_core::coords::GeoPos;
use opensh_render::RgbaImage;
use opensh_sim::tdc::TdcCommand;
use opensh_sim::{Command, Side, Snapshot, Tick, UnitId, UnitKind};
use opensh_vfs::Vfs;
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

use crate::map_contacts::{ContactBook, KnownContact, group};
use crate::map_course::{NavReport, PlottedCourse};
use crate::map_draw::{Canvas, Rgba};
use crate::map_font::{ChartFont, chart_text, chart_text_height, chart_text_width};
use crate::map_grid::{GridDetail, GridScratch, draw_naval_grid};
use crate::map_style::{Art, MapArt, MapSettings, SymbolKind};
use crate::map_terrain::Chart;
use crate::map_tools::{
    Drawing, Measurement, Tool, ToolAction, ToolState, direction, nearest, range_bearing,
    speed_course, wrap_signed,
};
use crate::map_view::{MapCamera, MapFrame, distance_text, duration_text, scale_bar};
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
    /// Title as the original's screen label (`notes/observed/ui/hud.md`).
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

/// Menu string ids of the map (`data/Menu/en_menu.txt`).
mod menu_id {
    /// `Mark %d`.
    pub const MARK: u32 = 2254;
    /// `KM`.
    pub const KM: u32 = 2698;
    /// `N/A` (the course's time at a standstill).
    pub const NOT_AVAILABLE: u32 = 2046;
    /// `NAVIGATION MAP` (the title shown on opening).
    pub const TITLE: u32 = 2153;
}

// Colours (sRGB).
/// The chart paper's mean colour, used without the paper art (`StrTactMap.tga`, stock).
const PAPER_MEAN: Rgba = [204, 214, 199, 255];
/// Sea and land as factors on the paper, per channel: measured on the observed chart at
/// Wilhelmshaven (sea 140/186/196, land 228/231/206 over a paper of 195/205/190).
const SEA_TINT: [f64; 3] = [0.72, 0.905, 1.03];
const LAND_TINT: [f64; 3] = [1.12, 1.08, 1.035];
/// The deep sea's tint (observed: the open Atlantic 97/144/157 against the North Sea's
/// 145/190/200 over the same paper).
const DEEP_TINT: [f64; 3] = [0.50, 0.70, 0.83];
/// The hills' tint (observed: 189/186/148 on high ground against 216..232 on lowland).
const HILL_TINT: [f64; 3] = [0.97, 0.91, 0.78];
/// Relief bytes above sea level for the full hill tint (*ours*).
const HILL_RELIEF: f64 = 140.0;
/// Place names (blue, as observed: 57/60/252 at the letters' cores).
const PLACE: Rgba = [52, 55, 240, 255];
/// Enemy ports' names (red, as observed for the British ports).
const PLACE_ENEMY: Rgba = [160, 30, 30, 255];
/// The scale bar (black, as observed).
const SCALE_INK: Rgba = [8, 8, 8, 255];
/// The patrol area (*ours*: how the original marks it was not observed).
const GOAL_LINE: Rgba = [175, 40, 30, 220];
const GOAL_FILL: Rgba = [200, 60, 40, 32];
/// Contact symbols by side (*ours*): enemy, own side, neutral.
const SIDE_ENEMY: Rgba = [190, 25, 25, 255];
const SIDE_OWN: Rgba = [30, 60, 190, 255];
const SIDE_NEUTRAL: Rgba = [40, 120, 50, 255];
/// Sound bearings (*ours*).
const SOUND_LINE: Rgba = [120, 40, 140, 170];
/// The radar beam and blips on the map (*ours*).
const RADAR_BEAM: Rgba = [30, 120, 40, 150];
const RADAR_BLIP: Rgba = [20, 140, 40, 230];
const PAPER: Rgba = [200, 221, 234, 255];
const RING: Rgba = [90, 120, 150, 110];
const OWN: Rgba = [15, 25, 55, 255];
/// The own boat's blue ring on the navigation map (observed 60/60/250).
const OWN_MARK: Rgba = [60, 64, 245, 220];
const SHIP: Rgba = [170, 30, 30, 255];
const SUB: Rgba = [110, 40, 140, 255];
const DEAD: Rgba = [110, 110, 110, 255];
/// Aircraft contacts (*our colour*).
const AIRCRAFT: Rgba = [200, 110, 20, 255];
/// The plotted course: thin black legs, flags and text (observed 53/54/54 for the text).
const COURSE: Rgba = [30, 31, 31, 255];
const COURSE_DONE: Rgba = [30, 31, 31, 110];
/// The compass card around the newest waypoint (a translucent grey disc, observed).
const CARD: Rgba = [150, 150, 150, 70];
/// Below this speed (m/s) the course's times read "N/A" (observed at a standstill; a
/// boat barely moving got times of 90 hours and more).
const MOVING: f64 = 0.05;
/// How long the title shows after opening (observed: "for a moment"; *ours*).
const TITLE_SECONDS: f64 = 3.0;
/// Finished drawings: black lines (observed 17/17/17) and grey text (97/107/109).
const DRAW: Rgba = [17, 17, 17, 255];
const DRAW_TEXT: Rgba = [90, 98, 100, 255];
/// A drawing being made, a mark's label, the waypoint being laid: red (observed 136/18/18).
const PENDING: Rgba = [136, 18, 18, 255];
const SOLUTION: Rgba = [215, 20, 20, 255];
/// A shot without a valid solution (out of range or past the gyro limit; our colour).
const SOLUTION_INVALID: Rgba = [215, 120, 20, 220];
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
    start: DVec2,
    last: DVec2,
    travelled: f64,
}

/// What the cached chart image depends on.
#[derive(Debug, Clone, PartialEq)]
struct BackgroundKey {
    camera: MapCamera,
    size: (u32, u32),
    rect: [f64; 4],
    goal: Option<String>,
    labelled: Vec<String>,
}

/// The cached chart image of the navigation map.
#[derive(Debug)]
struct Background {
    key: BackgroundKey,
    image: RgbaImage,
    complete: bool,
}

/// What the chart's marks layer depends on besides the camera's centre.
#[derive(Debug, Clone, PartialEq)]
struct MarksKey {
    mpp: f64,
    zoom: f64,
    size: (u32, u32),
    rect: [f64; 4],
    goal: Option<String>,
    labelled: Vec<String>,
}

/// The chart's marks for one camera (naval grid, prime meridian and equator, their labels,
/// the patrol area, the places) on a transparent layer laid over the tinted paper. While
/// the chart is dragged the layer moves with it and is redrawn at most every
/// [`MARKS_REFRESH`], and once the drag ends (*our design*: the redraw of the whole
/// chart per mouse move made dragging lag).
#[derive(Debug)]
struct Marks {
    key: MarksKey,
    centre: DVec2,
    layer: RgbaImage,
    drawn: Instant,
}

/// How often the chart's marks are redrawn while the chart is being dragged.
const MARKS_REFRESH: Duration = Duration::from_millis(250);

/// The paper art scaled to the chart rectangle.
#[derive(Debug)]
struct ScaledPaper {
    rect: [f64; 4],
    size: (u32, u32),
    /// RGB per screen pixel.
    rgb: Vec<u8>,
}

/// A named place on the chart.
#[derive(Debug, Clone, PartialEq)]
struct Place {
    name: String,
    pos: GeoPos,
    /// An enemy port (its name in red).
    enemy: bool,
}

/// The campaign's land layer (naval bases and their sides).
const LAND_LAYER: &str = "data/Campaigns/Campaign/Campaign_LND.mis";
/// A naval base this close to a harbour of `Locations.cfg` gives the harbour its side
/// (degrees; *ours*).
const BASE_RADIUS_DEG: f64 = 0.3;

/// The naval bases active at `start` (name, place, enemy): the campaign's land layer bases,
/// those of side 0 being the enemy's (`Origin` British, American, Canadian, Russian ...;
/// German bases are side 2). As observed, the navigation map's ports are these bases, under
/// their names there: Dover and Southend in red, Wilhelmshaven, Hamburg, Kiel, Flensburg and
/// Kristiansand in blue.
fn naval_bases(vfs: &Vfs, start: opensh_core::astro::UtcDateTime) -> Vec<(String, GeoPos, bool)> {
    let Ok(bytes) = vfs.read(LAND_LAYER) else {
        return Vec::new();
    };
    let Ok(layer) = opensh_campaign::layers::parse_layer(&bytes, opensh_campaign::Layer::Land)
    else {
        return Vec::new();
    };
    let now = opensh_campaign::CampaignTime::from_ymd_hm(
        start.year,
        u32::from(start.month),
        u32::from(start.day),
        u32::from(start.hour),
        u32::from(start.minute),
    );
    let mpd = opensh_core::coords::METRES_PER_DEGREE;
    layer
        .groups
        .iter()
        .flat_map(|g| g.units.iter())
        .filter(|u| u.unit.class.eq_ignore_ascii_case("NavalBase"))
        .filter(|u| now.is_none_or(|t| u.extras.window.contains(t)))
        .map(|u| {
            (
                u.unit.name.clone(),
                GeoPos::new(u.unit.long / mpd, u.unit.lat / mpd, 0.0),
                u.unit.side == 0,
            )
        })
        .collect()
}

/// The harbours of `Locations.cfg` shown on the map (the fallback when the data has no
/// campaign land layer), one label per name; `bases` (name-less base places and sides) colour
/// the enemy's: the nearest base within [`BASE_RADIUS_DEG`].
fn location_places(vfs: &Vfs, bases: &[(GeoPos, bool)]) -> Vec<Place> {
    let Some(l) = opensh_world::Locations::open(vfs)
        .inspect_err(|e| tracing::warn!("map: no locations: {e}"))
        .ok()
    else {
        return Vec::new();
    };
    let mut seen = std::collections::HashSet::new();
    l.locations
        .into_iter()
        .filter(|l| l.show_on_map && !l.on_land)
        .filter_map(|l| {
            let name = l.name?;
            let enemy = bases
                .iter()
                .map(|(p, e)| ((p.lon - l.pos.lon).hypot(p.lat - l.pos.lat), *e))
                .filter(|(d, _)| *d < BASE_RADIUS_DEG)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .is_some_and(|(_, e)| e);
            seen.insert(name.to_ascii_lowercase()).then_some(Place {
                name,
                pos: l.pos,
                enemy,
            })
        })
        .collect()
}

/// The player's boat as the maps see it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct OwnBoat {
    pos: DVec2,
    heading: f64,
    speed: f64,
    telegraph: opensh_sim::EngineOrder,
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
    /// chart then leaves out OpenSH's tool strip and info panel.
    pub original_tools: bool,
    /// Where the original page shows the chart (screen x, y, w, h; `None`: the whole
    /// screen): the paper, scale bar and zoom scale follow it.
    pub chart_rect: Option<[f64; 4]>,
    /// The career patrol's grid square, marked on the navigation map.
    pub goal: Option<GridSquare>,
    /// The original's "tool helper" (the Help check box): hints beside the cursor.
    pub tool_help: bool,
    /// Index into the navigation map's zoom levels (`Maps.cfg` `[Map0]`).
    pub nav_level: usize,
    settings: MapSettings,
    art: MapArt,
    places: Vec<Place>,
    contacts: ContactBook,
    no_map_update: bool,
    paper: Option<ScaledPaper>,
    drag_waypoint: Option<usize>,
    frame: MapFrame,
    chart: Chart,
    messages: Messages,
    background: Option<Background>,
    marks: Option<Marks>,
    grid_scratch: GridScratch,
    own: Option<OwnBoat>,
    own_track: Vec<DVec2>,
    torpedoes: Vec<TorpedoTrack>,
    last_tick: Option<Tick>,
    time: f64,
    tdc_bearing: Option<f64>,
    centred_once: bool,
    /// Opened and not moved by the player yet: keep the boat at the chart's centre when the
    /// page's chart rectangle arrives or changes.
    fresh_open: bool,
    /// When the navigation map was opened (its title shows for [`TITLE_SECONDS`]).
    opened_at: Option<Instant>,
    /// Whether the window's own cursor was last asked hidden (a tool picture instead).
    cursor_hidden: bool,
    cursor: Option<DVec2>,
    press: Option<Press>,
    size: DVec2,
    /// The simulation's attack plot (shot paths, running torpedoes), set with each
    /// snapshot ([`MapState::set_attack_plot`]).
    plot: Option<opensh_sim::tdc::plot::AttackPlot>,
}

impl MapState {
    /// Map state for a mission whose frame origin is `info.origin_lat_lon`, with the chart
    /// of `vfs` (`None`: no terrain, open sea) and the navigator's message text.
    pub fn new(info: &MissionInfo, vfs: Option<&Vfs>, messages: Messages) -> Self {
        let settings = vfs.map(MapSettings::load).unwrap_or_default();
        let nav_level = settings.nav.nearest_level(settings.nav.initial_zoom);
        let bases = vfs.map(|v| naval_bases(v, info.start)).unwrap_or_default();
        let places = if bases.is_empty() {
            vfs.map(|v| location_places(v, &[])).unwrap_or_default()
        } else {
            // One dot per name (a base may have several units).
            let mut seen = std::collections::HashSet::new();
            bases
                .into_iter()
                .filter(|(name, ..)| !name.is_empty() && seen.insert(name.to_ascii_lowercase()))
                .map(|(name, pos, enemy)| Place { name, pos, enemy })
                .collect()
        };
        Self {
            screen: None,
            nav: MapCamera {
                centre: DVec2::ZERO,
                mpp: settings
                    .nav
                    .zoom_levels
                    .get(nav_level)
                    .copied()
                    .unwrap_or(500.0),
            },
            chart_rect: None,
            goal: None,
            tool_help: false,
            nav_level,
            art: vfs.map(MapArt::load).unwrap_or_default(),
            settings,
            places,
            contacts: ContactBook::default(),
            no_map_update: false,
            paper: None,
            drag_waypoint: None,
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
            marks: None,
            grid_scratch: GridScratch::default(),
            own: None,
            own_track: Vec::new(),
            torpedoes: Vec::new(),
            last_tick: None,
            time: 0.0,
            tdc_bearing: None,
            centred_once: false,
            fresh_open: false,
            opened_at: None,
            cursor_hidden: false,
            cursor: None,
            press: None,
            size: DVec2::new(1280.0, 720.0),
            plot: None,
        }
    }

    /// True while a map is shown.
    pub fn is_open(&self) -> bool {
        self.screen.is_some()
    }

    /// Opens a map. As observed, the navigation map opens centred on the boat in the
    /// chart's middle; the first time at the data's `InitialZoom` (the 125 km scale; *ours*:
    /// later openings keep the player's zoom).
    pub fn open(&mut self, screen: MapScreen) {
        if self.screen != Some(screen) {
            self.tools.cancel();
            if screen == MapScreen::Attack && self.tools.tool == Tool::Course {
                self.select_tool(Tool::Pan);
            }
            if screen == MapScreen::Navigation {
                self.fresh_open = true;
                self.opened_at = Some(Instant::now());
                if !self.centred_once {
                    self.nav_level = self
                        .settings
                        .nav
                        .nearest_level(self.settings.nav.initial_zoom);
                    self.nav.mpp = self.nav_zoom() / self.layout_scale();
                }
                self.centre_on_chart();
            }
        }
        self.screen = Some(screen);
    }

    /// Closes the map (ending a plot in progress: the navigator then follows it).
    pub fn close(&mut self) -> MapOutput {
        let out = self.finish_plot();
        self.screen = None;
        self.press = None;
        self.tools.cancel();
        // The grid's full-screen layers are only needed while the map is open.
        self.grid_scratch = GridScratch::default();
        out
    }

    /// Puts the boat at the chart's centre (the page's chart rectangle, not the screen's).
    fn centre_on_chart(&mut self) {
        let Some(own) = self.own else {
            return;
        };
        let r = self.chart_rect_now();
        let off = DVec2::new(r[0] + r[2] * 0.5, r[1] + r[3] * 0.5) - self.size * 0.5;
        self.nav.centre = own.pos - DVec2::new(off.x, -off.y) * self.nav.mpp;
        self.centred_once = true;
    }

    /// Takes the tool `tool` in hand; laying a course ends when another tool is taken.
    fn select_tool(&mut self, tool: Tool) -> MapOutput {
        let out = if tool != Tool::Course {
            self.finish_plot()
        } else {
            MapOutput::default()
        };
        self.tools.select(tool);
        out
    }

    /// Ends laying a course: "Following plotted course!", and with the engines stopped the
    /// order for ahead standard (observed: the navigator's line, then the CE's "Ahead
    /// standard").
    fn finish_plot(&mut self) -> MapOutput {
        let Some(report) = self.course.finish() else {
            return MapOutput::default();
        };
        let mut out = MapOutput::report(self.say(report));
        if self
            .own
            .is_some_and(|o| o.telegraph == opensh_sim::EngineOrder::Stop)
        {
            out.commands
                .push(Command::Telegraph(opensh_sim::EngineOrder::Standard));
        }
        out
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
        self.own = player.map(|(p, u)| OwnBoat {
            pos: plane(u.position),
            heading: u.heading,
            speed: u.speed,
            telegraph: p.telegraph,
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
        self.no_map_update = player.is_some_and(|(p, _)| p.realism.no_map_update);
        if let Some(own) = self.own {
            self.contacts.update(snap, own.pos, self.time, plane);
        }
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

    /// The chart rectangle (x, y, w, h) on the current screen.
    fn chart_rect_now(&self) -> [f64; 4] {
        self.chart_rect
            .filter(|r| r[2] > 1.0 && r[3] > 1.0)
            .unwrap_or([0.0, 0.0, self.size.x, self.size.y])
    }

    /// Screen pixels per layout pixel of the navigation map (`Maps.cfg` `Resolution`).
    fn layout_scale(&self) -> f64 {
        (self.chart_rect_now()[2] / self.settings.nav.resolution.0).max(1e-3)
    }

    /// The navigation map's zoom now, in metres per layout pixel (`Maps.cfg` levels).
    /// The ruler's dot spacing (m): the navigation map's scale bar, five parts of
    /// `nav_zoom() × 250 / 5` (`draw_scale`), so its full length.
    fn ruler_step(&self) -> f64 {
        self.nav_zoom() * 250.0
    }

    pub fn nav_zoom(&self) -> f64 {
        let levels = &self.settings.nav.zoom_levels;
        levels
            .get(self.nav_level.min(levels.len().saturating_sub(1)))
            .copied()
            .unwrap_or(500.0)
    }

    /// Sets the navigation map's zoom level, keeping the plane point under `at` (screen;
    /// default the centre) in place.
    pub fn set_nav_level(&mut self, level: usize, at: Option<DVec2>) {
        let max = self.settings.nav.zoom_levels.len().saturating_sub(1);
        self.nav_level = level.min(max);
        let mpp = self.nav_zoom() / self.layout_scale();
        let at = at.unwrap_or(self.size * 0.5);
        let factor = self.nav.mpp / mpp;
        self.nav.zoom_at(factor, at, self.size, (1e-6, 1e9));
        self.nav.mpp = mpp;
    }

    /// Sets the navigation map to the level nearest `zoom` metres per layout pixel.
    pub fn set_nav_zoom(&mut self, zoom: f64) {
        let level = self.settings.nav.nearest_level(zoom);
        self.set_nav_level(level, None);
    }

    /// The navigation map's settings from the data (`Maps.cfg`, `TerMaps.cfg`).
    pub fn settings(&self) -> &MapSettings {
        &self.settings
    }

    /// One zoom step of the navigation map (`closer`: a smaller level).
    fn nav_step(&mut self, closer: bool, at: Option<DVec2>) {
        let level = if closer {
            self.nav_level.saturating_sub(1)
        } else {
            self.nav_level + 1
        };
        self.set_nav_level(level, at);
    }

    fn zoom(&mut self, factor: f64, at: Option<DVec2>) {
        let Some(screen) = self.screen else {
            return;
        };
        let size = self.size;
        let at = at.unwrap_or(size * 0.5);
        match screen {
            MapScreen::Navigation => {
                if (factor - 1.0).abs() > 1e-9 {
                    self.nav_step(factor > 1.0, Some(at));
                }
            }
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
            Some(MapScreen::Navigation) => {
                // Through the data's levels, wrapping round at the ends.
                let last = self.settings.nav.zoom_levels.len().saturating_sub(1);
                let level = match (out, self.nav_level) {
                    (true, l) if l >= last => 0,
                    (true, l) => l + 1,
                    (false, 0) => last,
                    (false, l) => l - 1,
                };
                self.set_nav_level(level, None);
                return;
            }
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
            Some(MapScreen::Navigation) => self.centre_on_chart(),
            Some(MapScreen::Attack) => self.attack_offset = DVec2::ZERO,
            None => {}
        }
    }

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
            KeyCode::Tab => {
                self.zoom_step(shift);
                Some(MapOutput::default())
            }
            KeyCode::Escape => Some(self.back()),
            _ => None,
        }
    }

    /// Esc / right button: cancel the drawing in progress, else put the tool down (ending
    /// a course being plotted: the navigator then follows it), else leave the map.
    fn back(&mut self) -> MapOutput {
        if self.tools.cancel() {
            return MapOutput::default();
        }
        if self.tools.tool != Tool::Pan {
            self.select_tool(Tool::Pan)
        } else {
            self.close()
        }
    }

    /// A tool button of the original's map page, by its layout name (`Zoom in`, `Ruler`,
    /// ...; matched loosely, case-insensitive). `None` for a name without a tool here.
    pub fn tool_named(&mut self, name: &str) -> Option<MapOutput> {
        let n = name.trim_start_matches('&').to_ascii_lowercase();
        let has = |w: &str| n.contains(w);
        // The stock page's names (`menu_1024_768.ini`, page navigation map, `Buttons`;
        // tooltips 2242-2256): Zoom in, Zoom out, Waypoints (plot course), Ruler, Range
        // (compass), Marks (marker), Angle (protractor), Eraser, Clear map, Help (tool
        // helper).
        if has("clear") {
            self.clear_map();
            return Some(MapOutput::default());
        }
        if n == "help" || has("helper") {
            self.tool_help = !self.tool_help;
            return Some(MapOutput::default());
        }
        let button = if has("range") {
            Button::Tool(Tool::Compass)
        } else if has("zoom in") || n == "+" {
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

    fn press_button(&mut self, b: Button) -> MapOutput {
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
                // A press on a waypoint with the course tool in hand drags it; with no tool
                // in hand a drag pans the chart, waypoints and all (as observed).
                if screen == MapScreen::Navigation
                    && self.tools.tool == Tool::Course
                    && self.tools.pending.is_empty()
                {
                    let cam = self.camera(screen);
                    let at = cam.to_plane(pos, self.size);
                    self.drag_waypoint = self.course.nearest(at, PICK_PX * cam.mpp);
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
        if self.drag_waypoint.take().is_some() {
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
            ToolAction::Waypoint(w) => {
                self.course.add(w);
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

    /// The mouse moved to `pos`; true if the map should be redrawn.
    pub fn mouse_move(&mut self, pos: DVec2) -> bool {
        let Some(screen) = self.screen else {
            return false;
        };
        self.cursor = Some(pos);
        let Some(press) = self.press.as_mut() else {
            return true;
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
        } else if travelled > DRAG_THRESHOLD && self.tools.tool == Tool::Pan {
            self.fresh_open = false;
            match screen {
                MapScreen::Navigation => self.nav.drag(delta),
                MapScreen::Attack => {
                    self.attack_offset += DVec2::new(-delta.x, delta.y) * self.attack_mpp;
                }
            }
        }
        true
    }

    /// Mouse wheel: zoom around the cursor (`lines` > 0 = closer).
    pub fn wheel(&mut self, lines: f64) {
        self.fresh_open = false;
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

    /// The attack plot to draw on the attack map (`crate::combat::CombatView::attack`).
    pub fn set_attack_plot(&mut self, plot: Option<opensh_sim::tdc::plot::AttackPlot>) {
        self.plot = plot;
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
        if screen == MapScreen::Navigation {
            // Follow a resize (the level's metres per layout pixel stay).
            let mpp = self.nav_zoom() / self.layout_scale();
            if (self.nav.mpp - mpp).abs() > 1e-9 * mpp {
                self.nav.mpp = mpp;
            }
        }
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
            self.draw_sound_bearings(&mut c, &p, snap);
            self.draw_radar(&mut c, &p, snap);
            self.draw_nav_contacts(&mut c, &p, snap);
        } else {
            self.draw_contacts(&mut c, &p, snap, screen);
            self.draw_tdc(&mut c, &p, snap);
        }
        self.draw_own(&mut c, &p, screen);
        self.draw_drawings(&mut c, &p, info);
        self.draw_pending(&mut c, &p);
        if screen == MapScreen::Navigation {
            self.draw_scale(&mut c);
            self.draw_title(&mut c);
            self.draw_tool_help(&mut c);
        }
        self.draw_frame(&mut c, &p, screen, snap);
        self.draw_tool_cursor(&mut c);
        Some((c.into_image(), complete))
    }

    /// "NAVIGATION MAP" at the chart's top left for a moment after opening (observed).
    fn draw_title(&self, c: &mut Canvas) {
        if self
            .opened_at
            .is_none_or(|t| t.elapsed().as_secs_f64() > TITLE_SECONDS)
        {
            return;
        }
        let r = self.chart_rect_now();
        let ls = self.layout_scale();
        let text = self.messages.text(menu_id::TITLE, "NAVIGATION MAP");
        let text = text.split(';').next().unwrap_or(text).trim();
        let font = self.art.font.as_ref();
        let at = DVec2::new(r[0] + 24.0 * ls, r[1] + 18.0 * ls);
        chart_text(c, font, at, text, SCALE_INK, self.text_scale() * 1.5);
    }

    /// The picture of the tool in hand (`Menu/MouseCurs`), drawn at the cursor with its
    /// hot spot; the window's own cursor is hidden meanwhile ([`MapState::take_cursor_change`]).
    fn draw_tool_cursor(&self, c: &mut Canvas) {
        let (Some(cursor), Some((art, (xo, yo)))) = (self.cursor, self.tool_cursor()) else {
            return;
        };
        let centre = cursor - DVec2::new(*xo, *yo)
            + DVec2::new(f64::from(art.width), f64::from(art.height)) * 0.5;
        blit_tinted(c, art, centre, 1.0, [255, 255, 255, 255]);
    }

    /// The tool picture in hand, if any (no tool: the window's cursor).
    fn tool_cursor(&self) -> Option<&(Art, (f64, f64))> {
        self.screen?;
        let name = match self.tools.tool {
            Tool::Pan => return None,
            Tool::Mark => "Pencil",
            Tool::Ruler => "Line",
            Tool::Compass => "Compass",
            Tool::Course => "Course",
            Tool::Protractor => "Protractor",
            Tool::Speed => "Square",
            Tool::Delete => "Eraser",
        };
        self.art.cursors.get(name)
    }

    /// Whether the window's cursor should now be shown, if that changed since the last
    /// call (hidden while a tool picture stands in for it).
    pub fn take_cursor_change(&mut self) -> Option<bool> {
        let hide = self.tool_cursor().is_some();
        (hide != self.cursor_hidden).then(|| {
            self.cursor_hidden = hide;
            !hide
        })
    }

    /// The window's cursor was shown again from outside (the menu).
    pub fn reset_cursor(&mut self) {
        self.cursor_hidden = false;
    }

    /// Text scale of the navigation map: the layout's font size on screen.
    fn text_scale(&self) -> f64 {
        self.layout_scale().clamp(0.75, 4.0)
    }

    /// The large squares whose two-digit squares carry their numbers: the one the boat lies
    /// in (observed: its neighbours' nets show without numbers) and the patrol area's.
    fn labelled_squares(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(own) = self.own
            && let Some(name) = GridSquare::name_at(self.frame.geo(own.pos), 0)
        {
            out.push(name);
        }
        if let Some(g) = &self.goal
            && let Some(name) = g.name.get(..2)
            && !out.iter().any(|n| n == name)
        {
            out.push(name.to_string());
        }
        out
    }

    /// The chart (paper, sea, land, graticule, naval grid, patrol area, places), from the
    /// cache when nothing it shows changed.
    fn nav_background(
        &mut self,
        width: u32,
        height: u32,
        budget: Option<Duration>,
    ) -> (Canvas, bool) {
        let rect = self.chart_rect_now();
        let key = BackgroundKey {
            camera: self.nav,
            size: (width, height),
            rect,
            goal: self.goal.as_ref().map(|g| g.name.clone()),
            labelled: self.labelled_squares(),
        };
        if let Some(bg) = &self.background
            && bg.complete
            && bg.key == key
        {
            return (Canvas::from_image(bg.image.clone()), true);
        }
        let (w, h) = (width as usize, height as usize);
        let zoom = self.nav_zoom();
        let source = self.settings.terrain.source(zoom);
        let (cover, complete) = self
            .chart
            .coverage(&self.nav, &self.frame, (w, h), source, budget);
        self.scale_paper(rect, (width, height));
        let paper = self.paper.as_ref().map(|p| p.rgb.as_slice());
        let pixels = tint_chart(paper, &cover);
        let mut c = Canvas::from_image(RgbaImage {
            width,
            height,
            pixels,
        });
        let marks_key = MarksKey {
            mpp: self.nav.mpp,
            zoom,
            size: (width, height),
            rect,
            goal: key.goal.clone(),
            labelled: key.labelled.clone(),
        };
        // The layer drawn for another centre lies `shift` screen pixels off; it is used
        // moved while the chart is dragged and the shift is whole pixels.
        let dragging = self.press.is_some() && self.drag_waypoint.is_none();
        let shift = self
            .marks
            .as_ref()
            .filter(|m| m.key == marks_key)
            .and_then(|m| {
                let d = (m.centre - self.nav.centre) / self.nav.mpp;
                let d = DVec2::new(d.x, -d.y);
                let r = d.round();
                let whole = (d - r).abs().max_element() < 0.01;
                let fresh = r == DVec2::ZERO || (dragging && m.drawn.elapsed() < MARKS_REFRESH);
                (whole && fresh).then_some(r)
            });
        let shift = match shift {
            Some(d) => d,
            None => {
                let layer = self.draw_marks(width, height, zoom, &marks_key.labelled);
                self.marks = Some(Marks {
                    key: marks_key,
                    centre: self.nav.centre,
                    layer,
                    drawn: Instant::now(),
                });
                DVec2::ZERO
            }
        };
        if let Some(m) = &self.marks {
            c.composite_at(&m.layer, shift.x as i32, shift.y as i32);
        }
        // A moved layer stands in until it is redrawn: draw again soon.
        let complete = complete && shift == DVec2::ZERO;
        if complete {
            self.background = Some(Background {
                key,
                image: c.image().clone(),
                complete,
            });
        }
        (c, complete)
    }

    /// The chart's marks for the present camera on a transparent layer: the naval grid
    /// (no graticule: the observed chart shows the naval grid only, and the prime meridian
    /// and equator), the patrol area and, far enough in, the places.
    fn draw_marks(&mut self, width: u32, height: u32, zoom: f64, labelled: &[String]) -> RgbaImage {
        let mut c = Canvas::new(width, height, [0, 0, 0, 0]);
        let mut scratch = std::mem::take(&mut self.grid_scratch);
        let size = DVec2::new(f64::from(width), f64::from(height));
        let detail = GridDetail::at(zoom, self.settings.nav.krieg_zoom);
        draw_naval_grid(
            &mut c,
            &self.nav,
            &self.frame,
            size,
            detail,
            self.art.font.as_ref(),
            self.text_scale(),
            self.layout_scale(),
            labelled,
            &mut scratch,
        );
        self.grid_scratch = scratch;
        self.draw_goal(&mut c, size);
        if zoom < self.settings.nav.city_zoom * 0.99 {
            self.draw_places(&mut c, size);
        }
        c.into_image()
    }

    /// Scales the paper art to the chart rectangle (cached per rectangle and screen).
    fn scale_paper(&mut self, rect: [f64; 4], size: (u32, u32)) {
        if self
            .paper
            .as_ref()
            .is_some_and(|p| p.rect == rect && p.size == size)
        {
            return;
        }
        let Some(art) = self.art.paper.as_ref() else {
            self.paper = None;
            return;
        };
        let (w, h) = (size.0 as usize, size.1 as usize);
        let mut rgb = vec![0u8; w * h * 3];
        // Rows from `y0` into `out`; bands on up to 8 threads (the first open of the
        // chart at a desktop size took 70 ms on one).
        let band = |y0: usize, out: &mut [u8]| {
            for (dy, row) in out.chunks_exact_mut((w * 3).max(1)).enumerate() {
                let v = (((y0 + dy) as f64 + 0.5 - rect[1]) / rect[3]).clamp(0.0, 1.0);
                for (x, px) in row.chunks_exact_mut(3).enumerate() {
                    let u = ((x as f64 + 0.5 - rect[0]) / rect[2]).clamp(0.0, 1.0);
                    px.copy_from_slice(&sample_bilinear(art, u, v)[..3]);
                }
            }
        };
        let threads = std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .min(8);
        if threads < 2 || w * h < 256 * 1024 {
            band(0, &mut rgb);
        } else {
            let rows = h.div_ceil(threads);
            std::thread::scope(|scope| {
                for (n, out) in rgb.chunks_mut(rows * w * 3).enumerate() {
                    let band = &band;
                    scope.spawn(move || band(n * rows, out));
                }
            });
        }
        self.paper = Some(ScaledPaper { rect, size, rgb });
    }

    /// The career's patrol square: outlined and lightly filled, with its name.
    fn draw_goal(&self, c: &mut Canvas, size: DVec2) {
        let Some(g) = &self.goal else {
            return;
        };
        let to = |lon: f64, lat: f64| {
            self.nav
                .to_screen(self.frame.plane(GeoPos::new(lon, lat, 0.0)), size)
        };
        let corners = [
            to(g.west, g.north),
            to(g.east, g.north),
            to(g.east, g.south),
            to(g.west, g.south),
        ];
        c.fill_convex(&corners, GOAL_FILL);
        let w = 2.0 * self.layout_scale().max(1.0);
        for k in 0..4 {
            c.line(corners[k], corners[(k + 1) % 4], w, GOAL_LINE);
        }
        let ts = self.text_scale();
        let font = self.art.pencil.as_ref().or(self.art.font.as_ref());
        let at = corners[0] + DVec2::splat(4.0 * ts);
        chart_text(c, font, at, &g.name, GOAL_LINE, ts);
    }

    /// Harbours shown on the map (`Locations.cfg` `ShowOnMap`): the city dot and the name
    /// in blue, as observed.
    fn draw_places(&self, c: &mut Canvas, size: DVec2) {
        let ts = self.text_scale();
        let font = self.art.font.as_ref();
        let th = chart_text_height(font, ts);
        for place in &self.places {
            let s = self.nav.to_screen(self.frame.plane(place.pos), size);
            if s.x < -200.0 || s.y < -20.0 || s.x > size.x + 20.0 || s.y > size.y + 20.0 {
                continue;
            }
            let dot = 3.0 * ts;
            match &self.art.city {
                Some(img) => blit_tinted(c, img, s, ts, [20, 20, 40, 255]),
                None => c.disc(s, dot, [20, 20, 40, 255]),
            }
            chart_text(
                c,
                font,
                s + DVec2::new(dot + 1.0, -th * 0.5),
                &place.name,
                if place.enemy { PLACE_ENEMY } else { PLACE },
                ts,
            );
        }
    }

    /// The scale bar at the chart's lower left: 250 layout pixels (one large square of the
    /// fine net) in five parts, labelled in whole units: metres up to 10 km, else km
    /// (observed: `0 25 50 75 100 125 KM` at 500 m per layout pixel, `0 3 5 8 10 13 KM` at
    /// 50, `0 1000 2000 3000 4000 5000 M` at 20).
    fn draw_scale(&self, c: &mut Canvas) {
        let r = self.chart_rect_now();
        let ls = self.layout_scale();
        let ts = self.text_scale();
        let font = self.art.font.as_ref();
        let part = self.nav_zoom() * 250.0 / 5.0;
        let part_px = 50.0 * ls;
        let x0 = r[0] + 27.0 * ls;
        // Observed at 1024 × 768: the bar from x 27, y 605 (51 layout pixels above the
        // chart's bottom).
        // The chart's height by `Maps.cfg` `Resolution` when the page's area is taller
        // (GWX: 1920 × 950 over a full-height page).
        let (res_w, res_h) = self.settings.nav.resolution;
        let bottom = r[1] + r[3].min(r[2] * res_h / res_w);
        let y0 = bottom - 51.0 * ls;
        let thick = (2.0 * ls).max(2.0);
        c.fill_rect(
            x0 as i32,
            y0 as i32,
            (5.0 * part_px) as i32,
            thick as i32,
            SCALE_INK,
        );
        let (labels, unit) = scale_labels(part);
        let unit = if unit == "KM" {
            // The entry carries a comment after `;` ("KM;kilometers").
            let t = self.messages.text(menu_id::KM, "KM");
            t.split(';').next().unwrap_or(t).trim().to_string()
        } else {
            unit.to_string()
        };
        for (k, text) in labels.iter().enumerate() {
            let x = x0 + part_px * k as f64;
            let w = if k == 0 {
                0.0
            } else {
                chart_text_width(font, text, ts) * 0.5
            };
            let text = if k == 5 {
                format!("{text} {unit}")
            } else {
                text.clone()
            };
            chart_text(
                c,
                font,
                DVec2::new(x - w, y0 + thick + 2.0 * ls),
                &text,
                SCALE_INK,
                ts,
            );
        }
        if self.art.paper.is_none() {
            // The paper art carries the compass rose; without it, ours.
            let p = Plot {
                cam: self.nav,
                size: self.size,
                scale: ui_scale(self.size),
            };
            self.draw_rose(c, &p);
        }
    }

    /// The tool helper: what the selected tool does next, beside the cursor.
    fn draw_tool_help(&self, c: &mut Canvas) {
        let (true, Some(cursor)) = (self.tool_help, self.cursor) else {
            return;
        };
        let text = self.tools.tool.hint(self.tools.pending.len());
        let ts = self.text_scale();
        let font = self.art.font.as_ref();
        let w = chart_text_width(font, text, ts);
        let h = chart_text_height(font, ts);
        let at = cursor + DVec2::new(18.0, 18.0);
        c.fill_rect(
            at.x as i32 - 3,
            at.y as i32 - 2,
            (w + 6.0) as i32,
            (h + 4.0) as i32,
            LABEL_BACK,
        );
        chart_text(c, font, at, text, TEXT, ts);
    }

    /// Hydrophone bearings: a line from the boat along each sound contact's bearing, as
    /// long as its range word's band (`Contacts.cfg`), unless the contact is also held by
    /// sight (*ours*: the original's way is not observed).
    fn draw_sound_bearings(&self, c: &mut Canvas, p: &Plot, snap: &Snapshot) {
        let (Some(own), Some(player)) = (self.own, snap.player.as_ref()) else {
            return;
        };
        if self.no_map_update {
            return;
        }
        let s = p.cam.to_screen(own.pos, p.size);
        for sc in &player.sound_contacts {
            if snap.contacts.iter().any(|c| c.target == sc.target) {
                continue;
            }
            let reach: f64 = match sc.range {
                opensh_sim::sensors::acoustic::RangeClass::Short => 1000.0,
                opensh_sim::sensors::acoustic::RangeClass::Medium => 3000.0,
                opensh_sim::sensors::acoustic::RangeClass::Long => 8000.0,
            };
            let reach = reach.max(60.0 * p.cam.mpp);
            let end = p
                .cam
                .to_screen(own.pos + direction(sc.bearing) * reach, p.size);
            c.dashed_line(s, end, 1.5, 6.0, 4.0, SOUND_LINE);
        }
    }

    /// Radar: the beam as a line from the boat to the set's range while it is on and
    /// working, and each radar contact not also held by sight as a small square blip
    /// (*ours*: the original's radar plot is not observed).
    fn draw_radar(&self, c: &mut Canvas, p: &Plot, snap: &Snapshot) {
        let (Some(own), Some(player)) = (self.own, snap.player.as_ref()) else {
            return;
        };
        let Some(radar) = player.radar.as_ref().filter(|r| r.on && r.working) else {
            return;
        };
        if self.no_map_update {
            return;
        }
        let s = p.cam.to_screen(own.pos, p.size);
        let heading = snap
            .units
            .iter()
            .find(|u| u.id == player.id)
            .map_or(0.0, |u| u.heading);
        let end = p.cam.to_screen(
            own.pos + direction(heading + radar.beam) * radar.max_range,
            p.size,
        );
        c.line(s, end, 1.0, RADAR_BEAM);
        for rc in &radar.contacts {
            if snap.contacts.iter().any(|c| c.target == rc.target) {
                continue;
            }
            let at = p
                .cam
                .to_screen(own.pos + direction(rc.bearing) * rc.range, p.size);
            c.fill_rect(at.x as i32 - 3, at.y as i32 - 3, 7, 7, RADAR_BLIP);
        }
    }

    /// The navigation map's contacts: the crew's knowledge ([`ContactBook`]), as the
    /// data's symbols tinted by side, grouped from `GroupsZoom` up, as hulls below
    /// `SymbolZoom`; out-of-date fixes faded with their age; the TDC's target ringed.
    fn draw_nav_contacts(&self, c: &mut Canvas, p: &Plot, snap: &Snapshot) {
        if self.no_map_update {
            return;
        }
        let zoom = self.nav_zoom();
        let ls = self.layout_scale();
        let ts = self.text_scale();
        let font = self.art.pencil.as_ref().or(self.art.font.as_ref());
        let lock = snap
            .player
            .as_ref()
            .and_then(|pl| pl.tdc.as_ref())
            .and_then(|t| t.tdc.lock);
        let known = self.contacts.contacts();
        let fresh = |k: &KnownContact| k.age(self.time) < 1.0;
        // Wrecks: the destroyed marks.
        for k in known.iter().filter(|k| !k.alive) {
            let s = p.cam.to_screen(k.pos, p.size);
            let art = match k.kind {
                SymbolKind::Aircraft => self.art.air_destroyed.as_ref(),
                _ => self.art.ship_destroyed.as_ref(),
            };
            match art {
                Some(img) => blit_tinted(c, img, s, ls * 0.6, DEAD),
                None => symbol(c, s, UnitKind::Ship, false, DEAD, p.scale),
            }
        }
        let live: Vec<&KnownContact> = known.iter().copied().filter(|k| k.alive).collect();
        if zoom < self.settings.nav.symbol_zoom * 0.99 {
            // Close in: each contact as its hull, heading along its course.
            for k in &live {
                let s = p.cam.to_screen(k.pos, p.size);
                let len = (k.size.x.max(20.0) / p.cam.mpp).max(8.0);
                let beam = (k.size.y.max(4.0) / p.cam.mpp).max(3.0);
                let color = fade(side_color(k.side), fresh(k));
                hull(c, s, k.heading, len, beam, color);
            }
        } else {
            let radius = if zoom >= self.settings.nav.groups_zoom * 0.99 {
                16.0 * ls * p.cam.mpp
            } else {
                0.0
            };
            for g in group(&live, radius) {
                let s = p.cam.to_screen(g.pos, p.size);
                let members: Vec<&&KnownContact> =
                    live.iter().filter(|k| g.members.contains(&k.id)).collect();
                let all_fresh = members.iter().all(|k| fresh(k));
                let color = fade(side_color(g.side), all_fresh);
                // A single, current, moving contact carries a short fading line astern, as
                // observed (an enemy merchant: a red square with the line trailing behind it),
                // and no vector ahead.
                if let [k] = members.as_slice()
                    && all_fresh
                    && self.realism.contact_vectors
                    && k.kind != SymbolKind::Aircraft
                    && k.speed > 0.05
                {
                    let fwd = direction(k.heading);
                    let astern = DVec2::new(-fwd.x, fwd.y);
                    fading_tail(c, s + astern * 6.0 * ls, astern, 10.0 * ls, color);
                }
                match self.art.symbol(g.kind, g.members.len()) {
                    Some(img) => blit_tinted(c, img, s, ls, color),
                    None => {
                        let kind = match g.kind {
                            SymbolKind::Aircraft => UnitKind::Aircraft,
                            SymbolKind::Submarine => UnitKind::Submarine,
                            _ => UnitKind::Ship,
                        };
                        symbol(c, s, kind, true, color, p.scale);
                    }
                }
                if g.members.len() > 1 {
                    let text = format!("{}", g.members.len());
                    chart_text(
                        c,
                        font,
                        s + DVec2::new(10.0 * ls, -14.0 * ls),
                        &text,
                        color,
                        ts,
                    );
                }
                // Age of an out-of-date fix ("12 min").
                if !all_fresh {
                    let age = members.iter().map(|k| k.age(self.time)).fold(0.0, f64::max);
                    let text = age_text(age);
                    chart_text(
                        c,
                        font,
                        s + DVec2::new(10.0 * ls, 2.0 * ls),
                        &text,
                        color,
                        ts,
                    );
                }
            }
        }
        if let Some(k) = lock.and_then(|id| live.iter().find(|k| k.id == id)) {
            let s = p.cam.to_screen(k.pos, p.size);
            match &self.art.selection {
                Some(img) => blit_tinted(c, img, s, ls * 0.6, [255, 255, 255, 255]),
                None => c.circle(s, 12.0 * ls, 2.0, SOLUTION),
            }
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

    /// The plotted course, as observed: thin black legs, a small flag at each waypoint with
    /// two lines over it, the time still to go at the present speed (`hh:mm`, "N/A" while
    /// stopped) over the distance along the course (`204KM`); while plotting, the newest
    /// waypoint's text red and a compass card round it.
    fn draw_course(&self, c: &mut Canvas, p: &Plot) {
        let wps = &self.course.waypoints;
        if wps.is_empty() {
            return;
        }
        let to = |q: DVec2| p.cam.to_screen(q, p.size);
        let next = self.course.next.min(wps.len());
        for i in 1..next {
            c.line(to(wps[i - 1]), to(wps[i]), 1.0, COURSE_DONE);
        }
        let ts = self.text_scale();
        // The labels are written in the pencil face (observed).
        let font = self.art.pencil.as_ref().or(self.art.font.as_ref());
        let th = chart_text_height(font, ts);
        let km = {
            let t = self.messages.text(menu_id::KM, "KM");
            t.split(';').next().unwrap_or(t).trim().to_string()
        };
        let na = {
            let t = self.messages.text(menu_id::NOT_AVAILABLE, "N/A");
            t.split(';').next().unwrap_or(t).trim().to_string()
        };
        let mut from = self.own.map(|o| o.pos);
        let speed = self.own.map_or(0.0, |o| o.speed);
        let mut dist = 0.0;
        let newest = wps.len() - 1;
        for (i, w) in wps.iter().enumerate() {
            let s = to(*w);
            if i < next {
                c.circle(s, 3.0, 1.0, COURSE_DONE);
                continue;
            }
            if let Some(f) = from {
                c.line(to(f), s, 1.0, COURSE);
                dist += (*w - f).length();
            }
            from = Some(*w);
            let laying = self.course.plotting && i == newest;
            if laying {
                self.compass_card(c, s, ts);
            }
            // The flag at the point: a short staff and a pennant to the right; the
            // distance beside it, the time over that (observed).
            let k = ts.max(1.0);
            let top = s - DVec2::new(0.0, 7.0 * k);
            c.line(s, top, 1.0, COURSE);
            c.fill_convex(
                &[
                    top,
                    top + DVec2::new(6.0 * k, 2.5 * k),
                    top + DVec2::new(0.0, 5.0 * k),
                ],
                COURSE,
            );
            let time = if speed > MOVING {
                let minutes = (dist / speed / 60.0).round() as u64;
                format!("{:02}:{:02}", minutes / 60, minutes % 60)
            } else {
                na.clone()
            };
            // Red while laid, black while the plotting goes on, grey once it ended (observed).
            let color = if laying {
                PENDING
            } else if self.course.plotting {
                DRAW
            } else {
                DRAW_TEXT
            };
            let d = format!("{:.0}{km}", dist / 1000.0);
            let x = s.x + 7.0 * k;
            chart_text(c, font, DVec2::new(x, s.y - th), &d, color, ts);
            let tx = x + (chart_text_width(font, &d, ts) - chart_text_width(font, &time, ts)) * 0.5;
            chart_text(c, font, DVec2::new(tx, s.y - 2.0 * th), &time, color, ts);
        }
    }

    /// The compass card round the waypoint being laid: a translucent grey disc with the
    /// points written turned about (S at the top, N at the bottom, E left, W right), as
    /// observed.
    fn compass_card(&self, c: &mut Canvas, s: DVec2, ts: f64) {
        let r = 34.0 * ts.max(1.0);
        c.disc(s, r, CARD);
        c.circle(s, r, 1.0, [90, 90, 90, 120]);
        let font = self.art.font.as_ref();
        for (text, dir) in [
            ("S", DVec2::new(0.0, -1.0)),
            ("N", DVec2::new(0.0, 1.0)),
            ("E", DVec2::new(-1.0, 0.0)),
            ("W", DVec2::new(1.0, 0.0)),
        ] {
            let at = s + dir * (r - 7.0 * ts.max(1.0));
            let w = chart_text_width(font, text, ts);
            let h = chart_text_height(font, ts);
            chart_text(
                c,
                font,
                at - DVec2::new(w, h) * 0.5,
                text,
                [60, 60, 60, 200],
                ts,
            );
        }
        for k in 0..16 {
            let a = f64::from(k) * std::f64::consts::TAU / 16.0;
            let d = DVec2::new(a.sin(), a.cos());
            let inner = if k % 4 == 0 { r - 4.0 } else { r - 2.5 };
            c.line(s + d * inner, s + d * r, 1.0, [70, 70, 70, 160]);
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
        let plot = self.plot.as_ref();
        // Each firing tube's whole path as the simulation would run it (gyro turn, run,
        // FaT/LuT pattern): solid when the solution is valid, dashed when not.
        let shots = plot.map_or(&[][..], |p| &p.shots[..]);
        for shot in shots {
            for w in shot.path.windows(2) {
                if shot.valid {
                    c.line(to(w[0]), to(w[1]), 2.0, SOLUTION);
                } else {
                    c.dashed_line(to(w[0]), to(w[1]), 1.5, 5.0, 4.0, SOLUTION_INVALID);
                }
            }
        }
        // The boat's running torpedoes: the path still ahead (what the TDC expects).
        for r in plot.map_or(&[][..], |p| &p.running[..]) {
            let mut last = to(r.position);
            for &q in &r.ahead {
                let next = to(q);
                c.dashed_line(last, next, 1.5, 4.0, 4.0, TORPEDO);
                last = next;
            }
        }
        if let Some(s) = t.solution {
            let hit = to(s.hit);
            if shots.iter().all(|s| s.path.len() < 2) {
                c.line(to(own.pos), hit, 2.0, SOLUTION);
            }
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
        if length_px >= 14.0 && screen == MapScreen::Attack {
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
        } else if screen == MapScreen::Navigation {
            // As observed: a black ring with a short fading line astern, inside a blue
            // ring while zoomed out (from `Maps.cfg` `HarborZoom` up; *ours*).
            let k = self.layout_scale().max(1.0);
            fading_tail(c, s, -fwd_s, 9.0 * k, [60, 64, 66, 200]);
            if self.nav_zoom() >= self.settings.nav.harbor_zoom * 0.99 {
                c.circle(s, 7.0 * k, 1.5, OWN_MARK);
            }
            c.circle(s, 5.5 * k, 1.2, [20, 20, 24, 235]);
        } else {
            // Ringed dot (the attack map).
            let k = f64::from(p.scale);
            c.circle(s, 6.0 * k, 1.5, OWN);
            c.disc(s, 2.5 * k, OWN);
        }
        // Heading line: a fixed length ahead on the navigation map, to the edge on the
        // attack map.
        let start = s + fwd_s * (length_px * 0.5).max(6.0);
        match screen {
            // No heading line on the navigation map (observed; the course line leaves the
            // ring).
            MapScreen::Navigation => {}
            MapScreen::Attack => {
                c.dashed_line(start, start + fwd_s * p.size.length(), 1.5, 10.0, 6.0, OWN);
            }
        }
    }

    /// The tools' ink: the newest drawing red, as it was made; earlier ones black lines
    /// with grey writing (observed).
    fn ink(&self, newest: bool) -> Ink<'_> {
        Ink {
            font: self.art.pencil.as_ref().or(self.art.font.as_ref()),
            scale: self.text_scale(),
            line: if newest { PENDING } else { DRAW },
            text: if newest { PENDING } else { DRAW_TEXT },
        }
    }

    fn draw_drawings(&self, c: &mut Canvas, p: &Plot, _info: &MissionInfo) {
        let to = |q: DVec2| p.cam.to_screen(q, p.size);
        let mut marks = 0u32;
        let last = self.drawings.len().saturating_sub(1);
        for (i, d) in self.drawings.iter().enumerate() {
            let ink = self.ink(i == last && self.tools.pending.is_empty());
            match *d {
                Drawing::Mark(f) => {
                    // A small black X with `Mark <n>` (string 2254) beside it, no time (observed).
                    marks += 1;
                    let s = to(f.pos);
                    let k = 3.5 * ink.scale.max(1.0);
                    c.line(s - DVec2::splat(k), s + DVec2::splat(k), 1.5, DRAW);
                    c.line(s + DVec2::new(-k, k), s + DVec2::new(k, -k), 1.5, DRAW);
                    let n = marks.to_string();
                    let text = self.messages.line(menu_id::MARK, "Mark %d", &[n.as_str()]);
                    let at = s + DVec2::new(k + 3.0, -ink.height() * 0.5);
                    // The newest label is red, the older ones grey (observed).
                    chart_text(c, ink.font, at, &text, ink.text, ink.scale);
                }
                Drawing::Ruler(a, b) => ruler(c, ink, to(a), to(b), a, b, self.ruler_step()),
                Drawing::Circle(centre, edge) => {
                    let r = (edge - centre).length();
                    dividers(c, ink, to(centre), to(edge), r, p.cam.mpp);
                }
                Drawing::Protractor(t, a, o) => {
                    protractor(c, ink, ink.line, to(t), to(a), to(o));
                }
                Drawing::Speed(a, b) => {
                    let (sa, sb) = (to(a.pos), to(b.pos));
                    c.line(sa, sb, 1.0, ink.line);
                    c.disc(sa, 2.0, ink.line);
                    c.disc(sb, 2.0, ink.line);
                    if let Some((speed, course)) = speed_course(a, b) {
                        let text = format!(
                            "{:.1} kn {:03.0} ({})",
                            speed * MS_TO_KNOTS,
                            deg(course),
                            duration_text(b.time - a.time)
                        );
                        ink.write(c, sb + DVec2::new(8.0, 4.0), &text);
                    }
                }
            }
        }
    }

    /// The drawing in progress, rubber-banded to the cursor, in red.
    fn draw_pending(&self, c: &mut Canvas, p: &Plot) {
        let (Some(first), Some(cursor)) = (self.tools.pending.first(), self.cursor) else {
            return;
        };
        let to = |q: DVec2| p.cam.to_screen(q, p.size);
        let cur = p.cam.to_plane(cursor, p.size);
        let ink = self.ink(true);
        match self.tools.tool {
            Tool::Ruler => ruler(
                c,
                ink,
                to(first.pos),
                cursor,
                first.pos,
                cur,
                self.ruler_step(),
            ),
            Tool::Compass => {
                let r = (cur - first.pos).length();
                dividers(c, ink, to(first.pos), cursor, r, p.cam.mpp);
            }
            // The first arm, once placed, black; the arm being swung red (observed).
            Tool::Protractor => match self.tools.pending.get(1) {
                Some(ahead) => protractor(c, ink, DRAW, to(first.pos), to(ahead.pos), cursor),
                None => {
                    c.line(to(first.pos), cursor, 1.0, PENDING);
                    arrowhead(c, to(first.pos), cursor, 9.0, PENDING);
                }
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
        // The original page brings its own tool buttons (and, on the attack map, its
        // scale); the navigation map's scale bar is drawn by `draw_scale`.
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
        if screen == MapScreen::Navigation {
            // The navigation map's scale bar and rose: `draw_scale`.
            return;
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

/// A short line from `from` along the unit vector `dir`, fading out over `length` pixels (the
/// trail behind a moving unit on the navigation map, as observed). The alpha of `color` is
/// the start strength.
fn fading_tail(c: &mut Canvas, from: DVec2, dir: DVec2, length: f64, color: Rgba) {
    for j in 0..6 {
        let (t0, t1) = (f64::from(j) / 6.0, f64::from(j + 1) / 6.0);
        let a = (f64::from(color[3]) * (1.0 - t0)) as u8;
        c.line(
            from + dir * length * t0,
            from + dir * length * t1,
            2.0,
            [color[0], color[1], color[2], a],
        );
    }
}

/// Whether a drag with `tool` starts a drawing at the press (ruler, dividers).
fn drag_draws(tool: Tool) -> bool {
    matches!(tool, Tool::Ruler | Tool::Compass)
}

/// An open arrowhead at `tip`, pointing away from `from` (as observed on the dividers'
/// radius and the protractor's arms).
fn arrowhead(c: &mut Canvas, from: DVec2, tip: DVec2, len: f64, color: Rgba) {
    let d = (tip - from).normalize_or_zero();
    if d == DVec2::ZERO {
        return;
    }
    let side = DVec2::new(-d.y, d.x) * len * 0.45;
    let back = tip - d * len;
    c.line(tip, back + side, 1.0, color);
    c.line(tip, back - side, 1.0, color);
}

/// How the tools write: the face, its scale, the line and text colours.
#[derive(Clone, Copy)]
struct Ink<'a> {
    font: Option<&'a ChartFont>,
    scale: f64,
    line: Rgba,
    text: Rgba,
}

impl Ink<'_> {
    fn write(&self, c: &mut Canvas, at: DVec2, text: &str) {
        chart_text(c, self.font, at, text, self.text, self.scale);
    }

    fn width(&self, text: &str) -> f64 {
        chart_text_width(self.font, text, self.scale)
    }

    fn height(&self) -> f64 {
        chart_text_height(self.font, self.scale)
    }
}

/// Kilometres with one decimal, as the ruler writes them (`0.0`, `43.5`, `50.0`).
fn km_text(metres: f64) -> String {
    format!("{:.1}", metres / 1000.0)
}

/// The ruler, as observed: a thin line, `0.0` at the start, the length in km at the end, and
/// a small labelled dot every `step` metres along it, `step` being the scale bar's full length
/// (observed at four zooms: 125, 25, 5 and 500 km, always about 250 px apart; a line shorter
/// than one step has none, and no dot was seen falling right at the end).
fn ruler(c: &mut Canvas, ink: Ink, sa: DVec2, sb: DVec2, a: DVec2, b: DVec2, step: f64) {
    c.line(sa, sb, 1.0, ink.line);
    // A small cross at each end, the labels right-aligned over the points (observed: `0.0`
    // left of the start, the length left of the end).
    let h = ink.height();
    for s in [sa, sb] {
        c.line(s - DVec2::X * 3.0, s + DVec2::X * 3.0, 1.0, ink.line);
        c.line(s - DVec2::Y * 3.0, s + DVec2::Y * 3.0, 1.0, ink.line);
    }
    let label = |c: &mut Canvas, s: DVec2, text: &str| {
        ink.write(c, s - DVec2::new(ink.width(text) + 2.0, h + 1.0), text);
    };
    label(c, sa, "0.0");
    let length = (b - a).length();
    label(c, sb, &km_text(length));
    for d in ruler_dots(length, step) {
        let s = sa.lerp(sb, d / length);
        c.disc(s, 2.0, ink.line);
        label(c, s, &km_text(d));
    }
}

/// The distances along a ruler line of `length` metres at which the labelled dots sit: every
/// `step` metres, none at the start or right at the end.
fn ruler_dots(length: f64, step: f64) -> Vec<f64> {
    if !(step > 0.0 && length.is_finite()) {
        return Vec::new();
    }
    (1..)
        .map(|k| f64::from(k) * step)
        .take_while(|d| *d < length - 1e-6)
        .take(64)
        .collect()
}

/// The dividers, as observed: the circle, a radius line with an arrowhead at the rim, a
/// cross at the centre and the radius in km beside it.
fn dividers(c: &mut Canvas, ink: Ink, sc: DVec2, se: DVec2, radius: f64, mpp: f64) {
    c.circle(sc, radius / mpp, 1.0, ink.line);
    c.line(sc, se, 1.0, ink.line);
    arrowhead(c, sc, se, 8.0, ink.line);
    c.line(sc - DVec2::X * 3.0, sc + DVec2::X * 3.0, 1.0, ink.line);
    c.line(sc - DVec2::Y * 3.0, sc + DVec2::Y * 3.0, 1.0, ink.line);
    let text = km_text(radius);
    let at = sc - DVec2::new(ink.width(&text) + 6.0, ink.height() * 0.5);
    ink.write(c, at, &text);
}

/// The protractor, as observed: two arms from the corner (the first click) with open
/// arrowheads, and the angle between them at the corner with a small mark.
fn protractor(c: &mut Canvas, ink: Ink, first_arm: Rgba, st: DVec2, sa: DVec2, so: DVec2) {
    c.line(st, sa, 1.0, first_arm);
    arrowhead(c, st, sa, 9.0, first_arm);
    c.line(st, so, 1.0, ink.line);
    arrowhead(c, st, so, 9.0, ink.line);
    let (u, v) = ((sa - st).normalize_or_zero(), (so - st).normalize_or_zero());
    if u == DVec2::ZERO || v == DVec2::ZERO {
        return;
    }
    // The mark: a short chord between the arms near the corner.
    c.line(st + u * 7.0, st + v * 7.0, 1.0, ink.text);
    let angle = u.dot(v).clamp(-1.0, 1.0).acos().to_degrees();
    ink.write(c, st + DVec2::new(3.0, 2.0), &format!("{angle:.0}°"));
}

/// Bilinear RGBA sample of an image at texture coordinates `u`, `v` (0..1).
fn sample_bilinear(img: &Art, u: f64, v: f64) -> [u8; 4] {
    let (w, h) = (img.width as usize, img.height as usize);
    if w == 0 || h == 0 {
        return PAPER_MEAN;
    }
    let fx = (u * w as f64 - 0.5).clamp(0.0, (w - 1) as f64);
    let fy = (v * h as f64 - 0.5).clamp(0.0, (h - 1) as f64);
    let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (tx, ty) = (fx - x0 as f64, fy - y0 as f64);
    let px = |x: usize, y: usize, k: usize| f64::from(img.pixels[(y * w + x) * 4 + k]);
    let mut out = [0u8; 4];
    for (k, o) in out.iter_mut().enumerate() {
        let top = px(x0, y0, k) * (1.0 - tx) + px(x1, y0, k) * tx;
        let bottom = px(x0, y1, k) * (1.0 - tx) + px(x1, y1, k) * tx;
        *o = (top * (1.0 - ty) + bottom * ty).round() as u8;
    }
    out
}

/// Draws `img` centred on `centre`, scaled by `scale`, multiplied by `tint` (the data's
/// symbols are white outlines with alpha).
fn blit_tinted(c: &mut Canvas, img: &Art, centre: DVec2, scale: f64, tint: Rgba) {
    let (w, h) = (f64::from(img.width) * scale, f64::from(img.height) * scale);
    if w < 1.0 || h < 1.0 {
        return;
    }
    let x0 = (centre.x - w * 0.5).floor() as i32;
    let y0 = (centre.y - h * 0.5).floor() as i32;
    let (x1, y1) = (x0 + w.ceil() as i32, y0 + h.ceil() as i32);
    for y in y0..y1 {
        for x in x0..x1 {
            let u = (f64::from(x) + 0.5 - (centre.x - w * 0.5)) / w;
            let v = (f64::from(y) + 0.5 - (centre.y - h * 0.5)) / h;
            if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                continue;
            }
            let s = sample_bilinear(img, u, v);
            let k = |i: usize| ((u32::from(s[i]) * u32::from(tint[i])) / 255) as u8;
            let a = f64::from(s[3]) / 255.0;
            c.blend(x, y, [k(0), k(1), k(2), tint[3]], a);
        }
    }
}

/// The chart's sea and land over the paper (`None`: its mean colour), one RGBA pixel per
/// coverage pixel. Row bands run on several threads at full-screen sizes.
fn tint_chart(paper: Option<&[u8]>, cover: &crate::map_terrain::Coverage) -> Vec<u8> {
    let (w, h) = (cover.width, cover.height);
    let mut pixels = vec![0u8; w * h * 4];
    // The tints of each relief byte, worked out once instead of per pixel.
    let tints: Vec<([f64; 3], [f64; 3])> = (0..=255u8).map(relief_tints).collect();
    let band = |first: usize, out: &mut [u8]| {
        for (j, px) in out.chunks_exact_mut(4).enumerate() {
            let i = first + j;
            let base = match paper {
                Some(rgb) => [rgb[i * 3], rgb[i * 3 + 1], rgb[i * 3 + 2]],
                None => [PAPER_MEAN[0], PAPER_MEAN[1], PAPER_MEAN[2]],
            };
            let t = f64::from(cover.land[i]) / 255.0;
            let (sea, land) = tints[usize::from(cover.relief[i])];
            for k in 0..3 {
                let tint = sea[k] * (1.0 - t) + land[k] * t;
                // No coast line is drawn (observed: the land's edge is the colour change).
                px[k] = (f64::from(base[k]) * tint).min(255.0).round() as u8;
            }
            px[3] = 255;
        }
    };
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(8);
    if threads < 2 || w * h < 256 * 1024 {
        band(0, &mut pixels);
        return pixels;
    }
    let rows = h.div_ceil(threads);
    std::thread::scope(|scope| {
        for (n, out) in pixels.chunks_mut(rows * w * 4).enumerate() {
            let band = &band;
            scope.spawn(move || band(n * rows * w, out));
        }
    });
    pixels
}

/// The sea and land tints over the paper at relief byte `v` (`map_terrain`): the sea
/// darkens with depth, the land browns with height (observed on the original's chart;
/// the curves are ours).
fn relief_tints(v: u8) -> ([f64; 3], [f64; 3]) {
    let sea_level = f64::from(crate::map_terrain::SEA_LEVEL_RELIEF);
    let v = f64::from(v);
    let deep = ((sea_level - v) / sea_level).clamp(0.0, 1.0).powf(1.5);
    let high = ((v - sea_level) / HILL_RELIEF).clamp(0.0, 1.0);
    let mut sea = [0.0; 3];
    let mut land = [0.0; 3];
    for k in 0..3 {
        sea[k] = SEA_TINT[k] + (DEEP_TINT[k] - SEA_TINT[k]) * deep;
        land[k] = LAND_TINT[k] + (HILL_TINT[k] - LAND_TINT[k]) * high;
    }
    (sea, land)
}

/// The scale bar's six labels for parts of `part` metres and their unit (`M` below a
/// 10 km bar, else `KM`; whole numbers, halves rounded up as observed).
fn scale_labels(part: f64) -> ([String; 6], &'static str) {
    let metres = part * 5.0 < 10_000.0 - 1e-6;
    let (div, unit) = if metres { (1.0, "M") } else { (1000.0, "KM") };
    let labels = std::array::from_fn(|k| format!("{:.0}", (part * k as f64 / div).round()));
    (labels, unit)
}

/// Symbol colour of a side.
fn side_color(side: Side) -> Rgba {
    match side {
        Side::Allies => SIDE_ENEMY,
        Side::Axis => SIDE_OWN,
        Side::Neutral => SIDE_NEUTRAL,
    }
}

/// A colour faded for an out-of-date fix.
fn fade(color: Rgba, fresh: bool) -> Rgba {
    if fresh {
        color
    } else {
        [
            color[0],
            color[1],
            color[2],
            (u32::from(color[3]) * 11 / 20) as u8,
        ]
    }
}

/// Age of a fix as `40 s`, `12 min` or `2 h 05`.
fn age_text(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    if s < 60 {
        format!("{s} s")
    } else if s < 3600 {
        format!("{} min", s / 60)
    } else {
        format!("{} h {:02}", s / 3600, (s / 60) % 60)
    }
}

/// A hull outline of `len` × `beam` pixels heading `heading` (compass radians).
fn hull(c: &mut Canvas, s: DVec2, heading: f64, len: f64, beam: f64, color: Rgba) {
    let fwd = direction(heading);
    let fwd = DVec2::new(fwd.x, -fwd.y);
    let side = DVec2::new(-fwd.y, fwd.x);
    let (l, b) = (len * 0.5, beam * 0.5);
    let pts = [
        s + fwd * l,
        s + fwd * (l * 0.55) + side * b,
        s - fwd * (l * 0.85) + side * b * 0.85,
        s - fwd * l,
        s - fwd * (l * 0.85) - side * b * 0.85,
        s + fwd * (l * 0.55) - side * b,
    ];
    c.fill_convex(&pts, color);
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
        assert_eq!(out, MapOutput::default(), "laying does not report yet");
        assert!(m.update(&snapshot(10)).commands.is_empty(), "nor steer");
        // The right click ends the plotting.
        let out = m.mouse_down(MouseButton::Right, DVec2::new(10.0, 10.0));
        assert_eq!(
            out.reports,
            vec!["NA: Following plotted course!".to_string()]
        );
        assert_eq!(m.tools.tool, Tool::Pan);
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
    fn a_drag_moves_the_chart_marks_and_redraws_them_when_it_ends() {
        let mut m = MapState::new(&info(), None, Messages::default());
        let snap = snapshot(40);
        m.update(&snap);
        m.open(MapScreen::Navigation);
        let (w, h) = (640, 400);
        assert!(m.draw(&snap, &info(), w, h, None).unwrap().1);
        let drawn = m.marks.as_ref().map(|k| k.drawn).unwrap();
        let start = DVec2::new(300.0, 200.0);
        let end = start + DVec2::new(40.0, 25.0);
        m.mouse_down(MouseButton::Left, start);
        m.mouse_move(start + DVec2::new(20.0, 10.0));
        m.mouse_move(end);
        let (_, complete) = m.draw(&snap, &info(), w, h, None).unwrap();
        assert!(!complete, "the moved layer stands in: draw again soon");
        assert_eq!(
            m.marks.as_ref().map(|k| k.drawn),
            Some(drawn),
            "not redrawn"
        );
        m.mouse_up(MouseButton::Left, end);
        let (img, complete) = m.draw(&snap, &info(), w, h, None).unwrap();
        assert!(complete);
        assert!(m.marks.as_ref().is_some_and(|k| k.drawn > drawn), "redrawn");
        // The settled chart is the one drawn afresh at that camera.
        let mut fresh = MapState::new(&info(), None, Messages::default());
        fresh.update(&snap);
        fresh.open(MapScreen::Navigation);
        fresh.nav = m.nav;
        fresh.cursor = m.cursor;
        let (again, _) = fresh.draw(&snap, &info(), w, h, None).unwrap();
        assert!(img == again, "the settled chart matches a fresh one");
    }

    #[test]
    fn ruler_dots_every_scale_bar_length() {
        // Observed: a 452.8 km line at the 125 km scale has dots at 125, 250 and 375 km; a
        // 43.5 km line at the same scale has none.
        assert_eq!(
            ruler_dots(452_800.0, 125_000.0),
            vec![125_000.0, 250_000.0, 375_000.0]
        );
        assert!(ruler_dots(43_500.0, 125_000.0).is_empty());
        assert_eq!(
            ruler_dots(18_100.0, 5_000.0),
            vec![5_000.0, 10_000.0, 15_000.0]
        );
        // None right at the end.
        assert_eq!(ruler_dots(250_000.0, 125_000.0), vec![125_000.0]);
        assert!(ruler_dots(1000.0, 0.0).is_empty());
    }

    #[test]
    fn scale_bar_labels_follow_the_observed_rule() {
        let labels = |zoom: f64| {
            let (l, unit) = scale_labels(zoom * 250.0 / 5.0);
            format!("{} {unit}", l.join(" "))
        };
        assert_eq!(labels(500.0), "0 25 50 75 100 125 KM");
        assert_eq!(labels(50.0), "0 3 5 8 10 13 KM");
        assert_eq!(labels(40.0), "0 2 4 6 8 10 KM");
        assert_eq!(labels(20.0), "0 1000 2000 3000 4000 5000 M");
        assert_eq!(labels(5.0), "0 250 500 750 1000 1250 M");
        assert_eq!(labels(1.0), "0 50 100 150 200 250 M");
        assert_eq!(labels(40000.0), "0 2000 4000 6000 8000 10000 KM");
    }

    #[test]
    fn relief_shades_the_sea_by_depth_and_the_land_by_height() {
        let (shallow, low) = relief_tints(46);
        let (deep, _) = relief_tints(0);
        let (_, high) = relief_tints(200);
        assert_eq!(shallow, SEA_TINT);
        assert_eq!(low, LAND_TINT);
        assert_eq!(deep, DEEP_TINT);
        assert_eq!(high, HILL_TINT);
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
