//! `opensh-map`: the navigation map (F5) and the attack map (F6): 2D plots of the player's
//! boat, its contacts, the plotted course, torpedo tracks and the TDC's solution, with the plotting
//! tools (`documentation/game/maps.md`, "Maps").
//!
//! The navigation map has its tools; the attack map shows contacts, the solution as a red
//! line, pans by drag and zooms by Tab or wheel. Chart look: pale sea,
//! cream land, blocky coasts, scale bar lower left, compass rose lower right, a tool strip
//! along the top right; the attack map as pale blue paper without a grid, a red solution
//! line and a green time-stamped line. Layout and symbols are ours (a styled UI
//! comes later).
//!
//! - [`MapState::update`] runs for every new snapshot, map open or not: it records the
//!   tracks and lets the navigator follow the plotted course ([`course`]).
//! - [`MapState::render`] renders the open map as a full-screen image into the map's own
//!   buffer (reused from draw to draw); [`MapState::draw`] hands the image over (stills).
//!   The window draws the HUD over it.
//! - [`after_action`]: the after-action map of a played replay (every unit's track, the
//!   torpedo runs and charge drops, a time slider), drawn on its own canvas.
//! - Input: [`MapState::key`], [`MapState::mouse_down`] / [`MapState::mouse_up`] /
//!   [`MapState::mouse_move`] (true only when something drawn moved) / [`MapState::wheel`],
//!   and the original page's tool buttons ([`MapState::press_tool`]).
//!
//! Layout: `state` (life cycle, snapshot update, cameras, zoom), `input` (keys, mouse,
//! tool strip), `render` (the layers in order, title, scale bar, strip and info panel),
//! `chart` (the navigation map's tinted paper and cached marks layer), `overlays` (contacts,
//! tracks, course, TDC, own boat), `drawings` (the tools' drawings), `symbols`, `text`,
//! `palette` (colours), `places` (ports), `sites` (land sites and their designation as the
//! deck gun's target), `reveal` (the debug map reveal of every unit, `documentation/game/debug.md`). The public submodules: [`course`] the navigator,
//! [`tools`] the plotting tools, [`view`] map geometry, [`terrain`] the chart's land and
//! relief, [`grid`] the naval grid, [`contacts`] the crew's contacts, [`style`] `Maps.cfg`
//! and the map art, [`font`] the bitmap fonts, [`draw`] the 2D raster, [`text_ids`] the
//! ids of the lines the maps show (`opensh_player::text_ids`; the game's `opensh::map` is this
//! crate).

#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod after_action;
mod chart;
pub mod contacts;
pub mod course;
pub mod draw;
mod drawings;
pub mod font;
pub mod grid;
mod input;
mod overlays;
mod palette;
mod places;
mod render;
mod reports;
mod reveal;
mod sensor_rings;
mod sites;
mod state;
pub mod style;
mod symbols;
pub mod terrain;
mod text;
pub use opensh_player::text_ids;
pub mod tools;
pub mod view;

pub use palette::{MapColours, parse_colour};
pub use reports::{NavAsk, load_patterns};
pub use reveal::BANNER as REVEAL_BANNER;
pub use sensor_rings::{SensorKind, SensorRing};

use std::time::Instant;

use glam::DVec2;
use opensh_campaign::grid::GridSquare;
use opensh_render::RgbaImage;
use opensh_sim::{Command, Tick, UnitId};

use self::chart::{Background, Marks, ScaledPaper};
use self::contacts::ContactBook;
use self::course::PlottedCourse;
use self::draw::Canvas;
use self::grid::GridScratch;
use self::places::Place;
use self::style::{MapArt, MapSettings};
use self::terrain::Chart;
use self::tools::{Drawing, Measurement, ToolState};
use self::view::{MapCamera, MapFrame};
use opensh_player::messages::Messages;

/// Which map is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapScreen {
    /// The navigation map (F5).
    Navigation,
    /// The attack map (F6, the TDC station's chart).
    Attack,
}

impl MapScreen {
    /// Title as the screen label: the data's line.
    pub fn title_id(self) -> u32 {
        match self {
            MapScreen::Navigation => crate::text_ids::NAVIGATION_MAP,
            MapScreen::Attack => crate::text_ids::ATTACK_MAP,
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

/// How many decimals the plotting tools write, whether the ruler marks its line, and the
/// chart's inks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolStyle {
    /// Decimals of: the ruler's start label, the marks along the ruler (km), the ruler's
    /// length (km), the dividers' radius (km), the protractor's angle (degrees).
    pub decimals: [usize; 5],
    /// The ruler carries a labelled dot every scale-bar length.
    pub ruler_marks: bool,
    /// The tools', drawings' and course's colours, the equator and meridian and the degree
    /// labels.
    pub colours: MapColours,
}

impl Default for ToolStyle {
    fn default() -> Self {
        Self {
            decimals: [1, 1, 1, 1, 0],
            ruler_marks: true,
            colours: MapColours::default(),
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
/// The fallback when the data lists no zoom levels; else the levels' range
/// (`MapState::attack_limits`).
pub const ATTACK_LIMITS: (f64, f64) = (0.25, 200.0);
/// Zoom factor of one wheel notch.
const WHEEL_ZOOM: f64 = 1.25;

/// A night filter and the canvas size it was scaled to, with the R G B factors per pixel.
type NightFactors = ((opensh_ui::hud::NightFilter, (u32, u32)), Vec<u8>);
/// Text scale of the tool strip and the info panel (kept small so the chart shows).
const STRIP_SCALE: u32 = 1;
/// Padding around a tool strip label (pixels).
const STRIP_PAD: i32 = 6;
/// Widest HUD drawn over a map: the HUD picks its large text from 1100 px on, which would
/// cover the chart.
const HUD_WIDTH_ON_MAP: u32 = 1099;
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
    /// The press has become a drag (it stays one until released).
    dragged: bool,
}

impl Press {
    /// A press at `pos` (screen pixels).
    fn new(pos: DVec2) -> Press {
        Press {
            start: pos,
            last: pos,
            dragged: false,
        }
    }

    /// The pointer moved to `pos` on a chart drawn at `layout_scale` screen pixels per
    /// layout pixel: whether the press is a drag now, by the interface's shared rule
    /// (`opensh_ui::placement::drag_started`, in the chart's layout pixels).
    fn track(&mut self, pos: DVec2, layout_scale: f64) -> bool {
        let d = pos - self.start;
        self.last = pos;
        self.dragged |=
            opensh_ui::placement::drag_started(d.x as f32, d.y as f32, layout_scale as f32);
        self.dragged
    }
}

/// The player's boat as the maps see it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct OwnBoat {
    pos: DVec2,
    heading: f64,
    speed: f64,
    telegraph: opensh_sim::EngineOrder,
}

/// Both maps: cameras, plotted course, drawings, tracks and the chart.
#[derive(Debug)]
pub struct MapState {
    /// The open map, if any.
    pub screen: Option<MapScreen>,
    /// Navigation map camera.
    pub nav: MapCamera,
    /// Attack map scale in metres per layout pixel of its page (`Maps.cfg` `[Map1]`: starts
    /// at `InitialZoom`, Tab steps through `ZoomLevels`, the wheel zooms freely); it is
    /// centred on the boat plus `attack_offset`.
    pub attack_zoom: f64,
    /// Draw the attack map's plotting aids the original does not (`[Maps] AttackAids`,
    /// `opensh_ui::settings::MapOptions`; off by default).
    pub attack_aids: bool,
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
    /// The plotting tools' digits and marks (a data set's own, see [`ToolStyle`]).
    pub tool_style: ToolStyle,
    /// The original HUD's map page shows its own tool buttons (`Hud::map_view`): the
    /// chart then leaves out OpenSH's tool strip and info panel.
    pub original_tools: bool,
    /// Where the original page shows the chart (screen x, y, w, h; `None`: the whole
    /// screen): the paper, scale bar and zoom scale follow it.
    pub chart_rect: Option<[f64; 4]>,
    /// The page's night filter that the map multiplies in, while it is on
    /// (`opensh_ui::hud::MapView::night_filter`).
    pub night_filter: Option<opensh_ui::hud::NightFilter>,
    /// The night filter scaled to the canvas: (filter, canvas size) and R G B factors per
    /// pixel ([`crate::draw::Canvas::multiply`]), made again when either changes.
    night_factors: Option<NightFactors>,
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
    /// The contact picked by a click on the navigation map (its info lines show).
    selected: Option<UnitId>,
    /// The radio contact picked by a click (its group; its lines show while it stands).
    selected_radio: Option<u64>,
    /// The map's identification of contacts: whether the class the player identified each as is her
    /// true class ([`MapState::set_identification`]; the sensor shapes).
    identified: std::collections::HashMap<UnitId, bool>,
    /// The radio contacts to show on the navigation map ([`MapState::set_radio_contacts`]).
    radio: Vec<contacts::RadioContact>,
    /// When the map last scrolled at the screen edge (the pace of [`MapState::edge_scroll`]).
    last_scroll: Option<Instant>,
    /// The land sites of the latest snapshot (`sites`).
    sites: Vec<sites::MapSite>,
    /// The land site last designated on the map for the deck gun.
    target_site: Option<u32>,
    no_map_update: bool,
    paper: Option<ScaledPaper>,
    /// The attack map's chart (paper, land, grid) for the camera and size it was made for.
    attack_chart: Option<Background>,
    drag_waypoint: Option<usize>,
    /// Ctrl is held (set by the window before a click: Ctrl+click inserts a waypoint).
    ctrl: bool,
    /// The press in progress is on the boat's mark (selects it; lays no waypoint).
    boat_press: bool,
    frame: MapFrame,
    chart: Chart,
    messages: Messages,
    background: Option<Background>,
    marks: Option<Marks>,
    /// The page's border round the drawn chart, kept per layout (`chart::Border`).
    border: Option<chart::Border>,
    grid_scratch: GridScratch,
    own: Option<OwnBoat>,
    own_track: Vec<DVec2>,
    torpedoes: Vec<TorpedoTrack>,
    last_tick: Option<Tick>,
    time: f64,
    tdc_bearing: Option<f64>,
    /// The navigator's search patterns (`reports::load_patterns`).
    patterns: Vec<reports::Pattern>,
    centred_once: bool,
    /// The map was opened (or its page set) before the boat or the screen size was
    /// known: centre on the boat at the next render.
    centre_pending: bool,
    /// Opened and not moved by the player yet: keep the boat at the chart's centre when the
    /// page's chart rectangle arrives or changes.
    fresh_open: bool,
    /// When the navigation map was opened (its title shows for [`TITLE_SECONDS`]).
    opened_at: Option<Instant>,
    cursor: Option<DVec2>,
    press: Option<Press>,
    size: DVec2,
    /// The simulation's attack plot (shot paths, running torpedoes), set with each
    /// snapshot ([`MapState::set_attack_plot`]).
    plot: Option<opensh_sim::tdc::plot::AttackPlot>,
    /// The last rendered map, its buffer reused by the next render ([`MapState::render`]).
    out: Option<Canvas>,
    /// The map reveal's debug view (`reveal`; `None`: off): every unit in play, drawn
    /// whatever the crew knows.
    reveal: Option<std::sync::Arc<opensh_sim::debug_view::DebugView>>,
}

/// A mission-frame position as a plane point.
fn plane(p: glam::DVec3) -> DVec2 {
    opensh_sim::tdc::solve::plane(p)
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
mod tests;

#[cfg(test)]
mod press_tests {
    use super::*;

    /// The map's presses follow the interface's drag rule in the chart's layout pixels:
    /// more than 4 across or 3 down, and a drag stays one.
    #[test]
    fn a_press_becomes_a_drag_in_chart_layout_pixels() {
        let at = DVec2::new(100.0, 100.0);
        let mut p = Press::new(at);
        assert!(
            !p.track(at + DVec2::new(4.0, 3.0), 1.0),
            "inside the box: a click"
        );
        assert!(p.track(at + DVec2::new(0.0, 3.5), 1.0));
        assert!(p.track(at, 1.0), "back at the press point: still a drag");
        // A chart drawn at two screen pixels per layout pixel needs twice the travel.
        let mut p = Press::new(at);
        assert!(!p.track(at + DVec2::new(8.0, -6.0), 2.0));
        assert!(p.track(at + DVec2::new(-8.5, 0.0), 2.0));
    }
}
