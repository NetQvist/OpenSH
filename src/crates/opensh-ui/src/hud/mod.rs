//! The in-game HUD and the station pages, bound to game state (`documentation/ui/hud.md`,
//! "HUD and stations").
//!
//! The game fills a [`HudModel`] once per frame and hands it to [`Hud::update`], draws
//! with [`Hud::draw`] (the station's pages, then the HUD page `Page layout` on top), feeds
//! pointer input to [`Hud::handle`] and takes the player's orders with
//! [`Hud::take_commands`]. [`Hud::view_area`] tells where an optic's 3D view shows
//! through the station page.
//!
//! Bindings (by layout name and by `cfg/Dials.cfg` dial type, so the mods' rebuilt pages
//! bind too):
//! - stations column (`Group shortcuts`): buttons → [`HudCommand::Station`];
//! - officers (`Group officers`): a portrait opens its category row (`<officer> orders`);
//!   a category `&>X` opens the order row `X` (a group of `Group orders`), `&X` is an
//!   order, `&>Page X` opens a page; entries with a fully transparent `Color` are unused
//!   and hidden. The gold `Selection` frame follows the chosen officer, the orange
//!   `Highlight` the hovered button; tooltips go to the item named by `ToolTipBox`;
//! - quick controls (`Group feedback`): needles of the throttle, speed, rudder, compass
//!   and both depth dials; the green buttons swap telegraph/speed, compass/rudder and
//!   fine/coarse depth; drags on the dials order telegraph, speed, rudder, course, depth;
//! - readouts (`Knots val`, `Degrees` + `Side`, `Meters val`), the clock, compression
//!   (`X times val green/red`) with `Plus`/`Minus`/`Pause`, the message log with its
//!   scroll buttons, the silent-running sign and the stealth meter.

pub mod damage;
pub mod find;
pub mod model;
pub(crate) mod pages;
pub(crate) mod scope;
pub mod slides;
pub mod spotting;
pub mod stations;
pub mod weapons;

use std::collections::HashMap;

use opensh_formats::menu::ItemId;

pub use model::{
    AttackCommand, AttackModel, CompartmentModel, CrewModel, DamageClock, DamageCommand,
    DamageCompartmentModel, DamageModel, DamageSystemModel, GunPanel, HudCommand, HudModel,
    LogLine, Officer, OrdersModel, PageCommand, PatternModel, RecognitionEntry, RecognitionModel,
    StadimeterModel, Station, TargetCard, TdcModel, TdcSetting, Telegraph, TubeLamp, TubeModel,
    WeaponsModel, WeaponsTube,
};
pub use model::{
    LOOK_DEAD, LOOK_EMPTY, LOOK_HIGHLIGHT, LOOK_OFFICER, LOOK_SAILOR, LOOK_WOUNDED, crew_look,
};
pub use spotting::{SpottedKind, SpottingAnswer, SpottingChoice};
pub use stations::ViewArea;

use crate::Ui;
use crate::dials::DialDef;
use crate::draw::DrawList;
use crate::format::{Arg, format};
use crate::placement::Viewport;
use crate::screens::Input;
use crate::state::{Placed, UiState};
use crate::tree::{NodeIndex, Rect};

/// Menu strings of the burial question (`Bury dead crew?`) and its answers (Yes, No).
const BURY_QUESTION: u32 = 400;
const ANSWERS: [u32; 2] = [10, 11];
use slides::Slides;
use stations::StationView;

/// A map station's chart and tools on screen ([`Hud::map_view`]).
#[derive(Debug, Clone, PartialEq)]
pub struct MapView {
    /// Where the chart shows (screen pixels of the last draw): the game draws its chart
    /// here, under the page.
    pub chart: Rect,
    /// The original's tool buttons (layout name, screen rectangle of the last draw,
    /// `None` when the button was not drawn): clicks on them come as
    /// [`HudCommand::MapTool`].
    pub tools: Vec<(String, Option<Rect>)>,
}

/// Page state kept by the HUD between frames (not in the model).
#[derive(Debug, Clone, Default)]
pub(crate) struct PageState {
    /// The notepad's open measuring sheet (0 range, 1 angle on bow, 2 speed).
    pub sheet: Option<u8>,
    /// The captain's log entry editor is open.
    pub log_entry: bool,
    /// The radio message shown (index into `HudModel::radio_messages`).
    pub radio_open: Option<usize>,
    /// The TDC page shows the pattern dials (a FaT/LuT button was pressed).
    pub pattern_dials: bool,
    /// Crew page: the man being dragged ((compartment, man) of the crew model), drawn
    /// with the sheet's light outline.
    pub crew_highlight: Option<(usize, usize)>,
    /// Crew page: the compartment (of the crew model) whose title and description the
    /// panel below the row shows (the last title under the pointer).
    pub crew_info: Option<usize>,
    /// The periscope lever held up (1) or down (-1), or at rest (0).
    pub scope_lever: i8,
}

/// The HUD page.
pub const HUD_PAGE: &str = "Page layout";
/// The recognition manual page (over the optics).
pub const MANUAL_PAGE: &str = "Page recognition manual";

/// Orange of the newest log line and of changing readouts (the layout's highlight
/// orange `0xE26522`, `notes/formats/menu-ini/README.md`).
const ORANGE: [u8; 4] = [0xE2, 0x65, 0x22, 0xFF];

/// Metres per second in a knot. The speed dial's `RealVal=0,10.3` is in m/s: its face
/// reads 0–20 knots over the same sweep (Likely, rendered face).
const MS_PER_KNOT: f32 = opensh_core::units::KNOT_F32;

/// What a dial shows (`Type` in `cfg/Dials.cfg`; names from the file's comments).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialKind {
    /// 0 `DIAL_DEPTH` (fine 0–25 m and coarse 0–260 m).
    Depth,
    /// 1 `DIAL_SPEED` (value in m/s, face in knots).
    Speed,
    /// 4 `DIAL_THROTTLE` (engine telegraph).
    Throttle,
    /// 5 `DIAL_RUDDER`.
    Rudder,
    /// 12 `DIAL_GYROCOMPASS` (the card turns with the heading: `Dynamic`).
    Compass,
    /// 13 / 14 chronometer seconds / minutes.
    ChronoSec,
    /// 14.
    ChronoMin,
    /// 15 salvo switch.
    SalvoMode,
    /// 16 torpedo running depth.
    TorpDepth,
    /// 17 torpedo speed scale (knots).
    TorpSpeed,
    /// 18 torpedo speed setting (slow, medium, fast).
    TorpSpeedSetting,
    /// 19 pistol (impact, magnetic).
    Pistol,
    /// 24 target bearing.
    Bearing,
    /// 25 bearing units.
    BearingUnits,
    /// 26 target range.
    Range,
    /// 27 angle on bow (TDC).
    AngleOnBow,
    /// 28 target speed.
    TargetSpeed,
    /// 29 gyro angle.
    Gyro,
    /// 30 gyro angle units.
    GyroUnits,
    /// 31 / 32 tube selection (single / salvo).
    Tube,
    /// 33 spread angle.
    Spread,
    /// 34 fuel.
    Fuel,
    /// 35 compressed air.
    Air,
    /// 36 batteries.
    Battery,
    /// 39 CO₂.
    Co2,
    /// 40 / 41 estimated torpedo run, seconds / minutes.
    RunSec,
    /// 41.
    RunMin,
    /// 42 the notepad's angle on bow (periscope, UZO).
    NotepadAob,
    /// 20 `DIAL_TORP_STR_RUN`: pattern straight run (metres).
    StraightRun,
    /// 21 `DIAL_TORP_2ND_GYROANGLE`: second gyro angle (degrees).
    SecondGyro,
    /// 22 `DIAL_TORP_LEG`: pattern leg (metres).
    PatternLeg,
    /// 23 `DIAL_TORP_PATTERN_ANGLE`: pattern angle (degrees).
    PatternAngle,
    /// Unknown types: not driven.
    Other,
}

impl DialKind {
    /// The kind of a dial `Type`.
    pub fn of(kind: i64) -> DialKind {
        match kind {
            0 => DialKind::Depth,
            1 => DialKind::Speed,
            4 => DialKind::Throttle,
            5 => DialKind::Rudder,
            12 => DialKind::Compass,
            13 => DialKind::ChronoSec,
            14 => DialKind::ChronoMin,
            15 => DialKind::SalvoMode,
            16 => DialKind::TorpDepth,
            17 => DialKind::TorpSpeed,
            18 => DialKind::TorpSpeedSetting,
            19 => DialKind::Pistol,
            20 => DialKind::StraightRun,
            21 => DialKind::SecondGyro,
            22 => DialKind::PatternLeg,
            23 => DialKind::PatternAngle,
            24 => DialKind::Bearing,
            25 => DialKind::BearingUnits,
            26 => DialKind::Range,
            27 => DialKind::AngleOnBow,
            28 => DialKind::TargetSpeed,
            29 => DialKind::Gyro,
            30 => DialKind::GyroUnits,
            31 | 32 => DialKind::Tube,
            33 => DialKind::Spread,
            34 => DialKind::Fuel,
            35 => DialKind::Air,
            36 => DialKind::Battery,
            39 => DialKind::Co2,
            40 => DialKind::RunSec,
            41 => DialKind::RunMin,
            42 => DialKind::NotepadAob,
            _ => DialKind::Other,
        }
    }
}

/// Telegraph → throttle dial value. The face (`RealVal=0,10` over 45°..345° clockwise)
/// has ten 30° segments: four red astern segments on the right (60°..150°), `Stopp` at
/// the bottom (180°), five black ahead segments up the left side (210°..330°); a step is
/// a segment's centre, value `i + 0.5` (Likely: dividers measured at 45° + 30° k on the
/// rendered face; flank at the upper left as observed). The simulation's three astern
/// steps take the three red segments nearest stop (the outermost, `Äußerste Kraft`
/// astern, is the original's emergency astern, which the simulation lacks).
pub fn telegraph_value(t: Telegraph) -> f32 {
    match t {
        Telegraph::FullAstern => 1.5,
        Telegraph::HalfAstern => 2.5,
        Telegraph::SlowAstern => 3.5,
        Telegraph::Stop => 4.5,
        Telegraph::Slow => 5.5,
        Telegraph::OneThird => 6.5,
        Telegraph::Standard => 7.5,
        Telegraph::Full => 8.5,
        Telegraph::Flank => 9.5,
    }
}

/// The telegraph step nearest a throttle dial value.
pub fn telegraph_at(value: f32) -> Telegraph {
    Telegraph::ALL
        .into_iter()
        .min_by(|a, b| {
            (telegraph_value(*a) - value)
                .abs()
                .total_cmp(&(telegraph_value(*b) - value).abs())
        })
        .unwrap_or(Telegraph::Stop)
}

/// A dial of `cfg/Dials.cfg` whose needle exists in the layout.
#[derive(Debug, Clone)]
struct BoundDial {
    def: DialDef,
    kind: DialKind,
    /// The needle's group (the instrument).
    group: Option<NodeIndex>,
    /// The canvas rectangle of the needle in the layout (linear needles).
    needle_rect: Option<Rect>,
    /// The group's rectangle (linear needles are placed in it).
    group_rect: Option<Rect>,
}

/// What a click on an item does.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Hot {
    Station(Station),
    Shortcut(String),
    Officer(Officer),
    Submenu(ItemId),
    Order(String),
    Toggle(usize),
    LogScroll(i32),
    Cmd(HudCommand),
    Tube(u8),
    AutoUpdate,
    OrdersTab(bool),
    /// A page order out ([`PageCommand`]).
    Page(PageCommand),
    /// Captain's log: 0 first, 1 previous, 2 next, 3 last page.
    LogNav(u8),
    /// Captain's log entry: open (`Some(true)`), cancel (`Some(false)`), OK (`None`).
    LogEntry(Option<bool>),
    /// Radio messages: back from a message to the lists.
    RadioBack,
    /// Radio messages: a list (rows chosen by position).
    RadioList,
    /// Notepad: open a measuring sheet (`None`: back to the solution rows).
    Sheet(Option<u8>),
    /// Notepad: accept (true) or reject.
    Notepad(bool),
    /// TDC: a tube's FaT/LuT button (swaps the dials, selects the tube).
    PatternDials(u8),
    /// Damage page: a location of the small repair silhouette (crew compartment id; a
    /// click on the team's current order sets it back to automatic).
    RepairTeam(u8),
    /// The contact dialog ([`spotting`]).
    Spotting(spotting::SpottingHot),
    /// Weapons screen: a torpedo slot (opens its card).
    Weapon(weapons::WeaponGroup, u8),
    /// The periscope lever: held on its upper half it raises, on its lower half it lowers;
    /// a click does nothing ([`scope::lever_direction`]).
    ScopeLever,
    /// A gun page's range dial: a press or drag sets the range laid (`true`: flak page).
    GunRange(bool),
}

/// The HUD page's items.
#[derive(Debug, Default)]
struct Items {
    officers: Vec<(Officer, ItemId, Option<ItemId>)>,
    /// The stations column's station buttons.
    station_buttons: Vec<(ItemId, Station)>,
    popups: Vec<ItemId>,
    hidden: Vec<ItemId>,
    selection: Option<ItemId>,
    highlight: Option<ItemId>,
    /// The station title's group (`Title`: its dark box and text) and its text.
    title_group: Option<ItemId>,
    title: Option<ItemId>,
    messages: Option<NodeIndex>,
    msg_slider: Option<ItemId>,
    knots: Option<ItemId>,
    degrees: Option<ItemId>,
    side: Option<ItemId>,
    meters: Option<ItemId>,
    x_green: Option<ItemId>,
    x_red: Option<ItemId>,
    hour: Option<ItemId>,
    minute: Option<ItemId>,
    /// Instrument pairs sharing a place: (default, alternative) groups.
    pairs: [(Option<ItemId>, Option<ItemId>); 3],
    silent: Option<ItemId>,
    stealth: Vec<ItemId>,
    /// The mods' visibility report in the stealth meter's place (`Fog_*` levels): no fog,
    /// light, medium, medium with high winds, heavy.
    fog: [Option<ItemId>; 5],
    /// The bottom strip's groups (hidden on screens without it).
    strip: Vec<ItemId>,
    /// Items that show tooltips.
    tooltip_boxes: Vec<ItemId>,
}

/// A torpedo being dragged on the weapons page.
#[derive(Debug, Clone, Copy)]
struct WeaponDrag {
    group: weapons::WeaponGroup,
    slot: u8,
    /// The torpedo's picture (it follows the pointer).
    pict: ItemId,
    /// Pointer at the press (screen pixels) and the page's canvas → screen scale.
    start: (f32, f32),
    scale: f32,
    /// Moved far enough to be a drag rather than a click.
    moved: bool,
}

/// Pages whose `Drag=true` pictures are not sheets: the weapons page's torpedoes and the
/// crew page's men have drags of their own.
const NOT_SHEET_PAGES: [u8; 2] = [0x40, 0x67];

/// A chart sheet or map tool (the layout's `Drag=true` pictures: the packs' chart sheets,
/// protractor and nomograph on the map pages) being pulled over the page.
#[derive(Debug, Clone, Copy)]
struct SheetDrag {
    /// The item that moves (the sheet, or the group of a tool's parts).
    unit: ItemId,
    /// Pointer at the press (screen pixels), the unit's shift then (canvas pixels) and the
    /// canvas -> screen scale.
    start: (f32, f32),
    base: (f32, f32),
    scale: f32,
}

/// A man being dragged on the crew page.
#[derive(Debug, Clone, Copy)]
struct CrewDrag {
    /// (compartment, man) of the crew model.
    man: (usize, usize),
    /// His figure (it follows the pointer).
    item: ItemId,
    /// Pointer at the press (screen pixels) and the page's canvas → screen scale.
    start: (f32, f32),
    scale: f32,
    /// Moved far enough to be a drag rather than a click.
    moved: bool,
}

/// Longest time between two presses on a crew page title that makes a double click
/// (seconds; *guess*: the desktop's usual 0.5 s).
const DOUBLE_CLICK_SECONDS: f64 = 0.5;

/// Pointer travel (screen pixels) that turns a press on a torpedo into a drag.
const WEAPON_DRAG_START: f32 = 4.0;

/// An ongoing drag on a dial.
#[derive(Debug, Clone, Copy)]
struct Drag {
    dial: usize,
    /// Value at the press (relative dials).
    start_value: f32,
    start_angle: f32,
    value: f32,
    /// Value last sent (commands while dragging).
    sent: Option<f32>,
}

/// The in-game HUD with its station pages.
#[derive(Debug)]
pub struct Hud {
    layout: Option<NodeIndex>,
    manual: Option<NodeIndex>,
    items: Items,
    dials: Vec<BoundDial>,
    stations: HashMap<Station, StationView>,
    hot: HashMap<ItemId, Hot>,
    tooltip: HashMap<ItemId, (ItemId, u32)>,
    state: UiState,
    model: HudModel,
    placed: Vec<Placed>,
    pages: Vec<NodeIndex>,
    officer: Option<Officer>,
    popup: Option<ItemId>,
    alternative: [bool; 3],
    drag: Option<Drag>,
    pressed: Option<ItemId>,
    log_first: Option<usize>,
    log_lines: (usize, usize),
    commands: Vec<HudCommand>,
    page_commands: Vec<PageCommand>,
    attack_commands: Vec<AttackCommand>,
    damage_commands: Vec<DamageCommand>,
    slides: Slides,
    viewport: Option<Viewport>,
    page_state: PageState,
    manual_view: Option<pages::Manual>,
    /// The weapons screen (`Page torpedo`).
    weapons_view: weapons::WeaponsPage,
    /// A torpedo being dragged on it.
    weapon_drag: Option<WeaponDrag>,
    /// A chart sheet or map tool being dragged.
    sheet_drag: Option<SheetDrag>,
    /// A man being dragged on the crew page.
    crew_drag: Option<CrewDrag>,
    /// The last press on a crew page title: (model compartment, [`Self::clock`]).
    crew_title_click: Option<(usize, f64)>,
    /// Seconds of [`Hud::tick`]s (double clicks).
    clock: f64,
    /// The crew page's "Bury dead crew?" question is open (the message box over the HUD).
    bury_question: bool,
    /// Captain's log: first line shown (`None` = the last page) and (total, visible) lines.
    captains_first: Option<usize>,
    captains_lines: (usize, usize),
    /// The contact dialog (modal while open).
    spotting: spotting::SpottingDialog,
    /// The title string shown and the seconds since it changed ([`TITLE_SECONDS`]).
    title_shown: Option<u32>,
    title_age: f32,
}

/// How long the station title stays up after a change of station (seconds). Observed in
/// the owner's screenshots of the original stock game (2026-12-11, `notes/observed/ui/hud.md`):
/// the title is there on the first shot after each switch and gone 3 to 5 s later, on every
/// station; OpenSH takes 4 s and hides it at once (a fade was not seen; open). It shares
/// the top-left corner with the launched-torpedo icons and the mods' chart tabs.
pub const TITLE_SECONDS: f32 = 4.0;

impl Hud {
    /// Binds the HUD and station pages of the loaded layout and the dials of
    /// `cfg/Dials.cfg`.
    pub fn new(ui: &Ui) -> Hud {
        let tree = &ui.tree;
        let layout = tree.find_page(HUD_PAGE);
        let mut hot = HashMap::new();
        let mut state = UiState::default();
        let dials: Vec<BoundDial> = crate::dials::load(&ui.vfs)
            .into_iter()
            .filter_map(|def| {
                let needle = tree.node(def.needle)?;
                let group = tree.nodes[needle].parent;
                Some(BoundDial {
                    kind: DialKind::of(def.kind),
                    group,
                    needle_rect: tree.nodes[needle].rect,
                    group_rect: group.and_then(|g| tree.nodes[g].rect),
                    def,
                })
            })
            .collect();
        let items = match layout {
            Some(page) => bind_layout(ui, page, &dials, &mut hot, &mut state),
            None => {
                tracing::warn!("hud: no `{HUD_PAGE}` in the layout");
                Items::default()
            }
        };
        let stations: HashMap<Station, StationView> = Station::ALL
            .into_iter()
            .map(|s| (s, StationView::bind(ui, s, &mut hot)))
            .collect();
        let manual = tree.find_page(MANUAL_PAGE);
        if let Some(m) = manual
            && let Some(id) = find::id(tree, m, "Rec manual")
        {
            hot.insert(id, Hot::Cmd(HudCommand::ToggleRecognitionManual));
        }
        let manual_view = manual.map(|m| pages::Manual::bind(tree, m, &mut hot));
        let weapons_view = weapons::WeaponsPage::bind(tree, &mut hot);
        let spotting = layout
            .map(|p| spotting::SpottingDialog::bind(tree, p))
            .unwrap_or_default();
        for (id, h) in spotting.hot() {
            hot.insert(id, Hot::Spotting(h));
        }
        let mut slide_pages: Vec<NodeIndex> = layout.into_iter().chain(manual).collect();
        for v in stations.values() {
            for &p in &v.pages {
                if !slide_pages.contains(&p) {
                    slide_pages.push(p);
                }
            }
        }
        let slides = Slides::bind(tree, &slide_pages);
        // Tooltips: hovering an item with `ToolTipText` and `ToolTipBox` shows the text
        // in the box (observed: the category name above the officers).
        let mut tooltip = HashMap::new();
        for (n, item) in tree.layout.items.iter().enumerate() {
            if let (Some(text), Some(b)) = (item.tooltip_text, find::tooltip_box(tree, n)) {
                tooltip.insert(item.id, (b, text));
            }
        }
        let mut hud = Hud {
            layout,
            manual,
            items,
            dials,
            stations,
            hot,
            tooltip,
            state,
            model: HudModel::default(),
            placed: Vec::new(),
            pages: Vec::new(),
            officer: None,
            popup: None,
            alternative: [false; 3],
            drag: None,
            weapon_drag: None,
            sheet_drag: None,
            crew_drag: None,
            crew_title_click: None,
            clock: 0.0,
            bury_question: false,
            pressed: None,
            log_first: None,
            log_lines: (0, 0),
            commands: Vec::new(),
            page_commands: Vec::new(),
            attack_commands: Vec::new(),
            damage_commands: Vec::new(),
            slides,
            viewport: None,
            page_state: PageState::default(),
            manual_view,
            weapons_view,
            captains_first: None,
            captains_lines: (0, 0),
            spotting,
            title_shown: None,
            title_age: 0.0,
        };
        hud.items.tooltip_boxes = hud.tooltip.values().map(|v| v.0).collect();
        hud.items.tooltip_boxes.sort_by_key(|i| i.0);
        hud.items.tooltip_boxes.dedup();
        hud.clear_tooltips(ui);
        hud.update(ui, &HudModel::default());
        hud
    }

    /// The model of the last update.
    pub fn model(&self) -> &HudModel {
        &self.model
    }

    /// The item state (for tests and the game's debugging).
    pub fn state(&self) -> &UiState {
        &self.state
    }

    /// The officer whose orders are open.
    pub fn officer(&self) -> Option<Officer> {
        self.officer
    }

    /// The open order row (a group of `Group orders`).
    pub fn popup(&self) -> Option<ItemId> {
        self.popup
    }

    /// Opens an officer's category row (as a click on the portrait does); `None` closes.
    pub fn select_officer(&mut self, officer: Option<Officer>) {
        self.officer = officer;
        self.popup = None;
    }

    /// The pages drawn for the current station, bottom to top.
    pub fn pages(&self) -> Vec<NodeIndex> {
        let mut pages = self
            .stations
            .get(&self.model.station)
            .map(|s| s.pages.clone())
            .unwrap_or_default();
        if self.model.recognition_manual
            && let Some(m) = self.manual
        {
            pages.push(m);
        }
        if self.model.weapons.is_some()
            && let Some(w) = self.weapons_view.page
        {
            pages.push(w);
        }
        pages.extend(self.layout);
        pages
    }

    /// Every page the HUD can draw at `stations`: their pages, the HUD itself, the
    /// recognition manual and the weapons page (no duplicates).
    pub fn pages_of(&self, stations: &[Station]) -> Vec<NodeIndex> {
        let mut out: Vec<NodeIndex> = Vec::new();
        let station_pages = stations
            .iter()
            .filter_map(|s| self.stations.get(s))
            .flat_map(|v| v.pages.iter().copied());
        let rest = self
            .layout
            .into_iter()
            .chain(self.manual)
            .chain(self.weapons_view.page);
        for p in station_pages.chain(rest) {
            if !out.contains(&p) {
                out.push(p);
            }
        }
        out
    }

    /// The textures not loaded yet that the pages of `stations` show ([`Self::pages_of`],
    /// [`Ui::preload_paths`]), with the damage sprites of boat type `boat_type` when the
    /// crew page is among them: once they are added ([`Ui::add_preloaded`]), drawing those
    /// stations loads nothing.
    pub fn preload_paths(&self, ui: &Ui, stations: &[Station], boat_type: usize) -> Vec<String> {
        let pages = self.pages_of(stations);
        let damage = stations
            .iter()
            .filter_map(|s| self.stations.get(s))
            .filter_map(|v| v.damage.as_ref())
            .flat_map(|d| d.picture_paths(boat_type));
        ui.preload_paths(&pages, damage)
    }

    /// Takes the player's orders since the last call.
    pub fn take_commands(&mut self) -> Vec<HudCommand> {
        std::mem::take(&mut self.commands)
    }

    /// Takes the TDC page's pattern-dial orders since the last call ([`AttackCommand`]).
    pub fn take_attack_commands(&mut self) -> Vec<AttackCommand> {
        std::mem::take(&mut self.attack_commands)
    }

    /// Takes the damage page's orders since the last call ([`DamageCommand`]).
    pub fn take_damage_commands(&mut self) -> Vec<DamageCommand> {
        std::mem::take(&mut self.damage_commands)
    }

    /// The damage page's countdowns (repair and flooding clocks) at `viewport` (after
    /// [`Hud::draw`], which places the page), for the game to draw over the crew screen;
    /// empty on other stations or without [`HudModel::damage`].
    pub fn damage_clocks(&self, ui: &Ui, viewport: Viewport) -> Vec<DamageClock> {
        self.stations
            .get(&self.model.station)
            .and_then(|v| v.damage.as_ref())
            .map(|d| d.clocks(ui, &self.model, viewport, &self.placed))
            .unwrap_or_default()
    }

    /// Takes the 2D pages' orders since the last call (recognition manual, stadimeter,
    /// captain's log entries, radio reports).
    pub fn take_page_commands(&mut self) -> Vec<PageCommand> {
        std::mem::take(&mut self.page_commands)
    }

    /// Advances the slide-out panels by `dt` seconds (at the layout's `SlidingSpeed`).
    /// Without calls they open and close at once.
    /// Also ages the station title ([`TITLE_SECONDS`]).
    pub fn tick(&mut self, dt: f32) {
        self.clock += f64::from(dt.max(0.0));
        self.slides.tick(dt);
        self.slides.apply(&mut self.state);
        self.title_age += dt.max(0.0);
        if let Some(g) = self.items.title_group {
            self.state.set_visible(g, self.title_age < TITLE_SECONDS);
        }
    }

    /// The slide-out panels (tests and debugging).
    pub fn slides(&self) -> &Slides {
        &self.slides
    }

    /// The chart area and tool buttons of the map stations (navigation map; attack map:
    /// the whole page), from the last draw; `None` on other stations.
    pub fn map_view(&self, ui: &Ui) -> Option<MapView> {
        let viewport = self.viewport?;
        let view = self.stations.get(&self.model.station)?;
        let page = *view.pages.first()?;
        let tree = &ui.tree;
        let placement = crate::placement::PagePlacement::new(tree, page, viewport, &HashMap::new());
        let screen = |n: NodeIndex| {
            let r = tree.nodes[n].rect?;
            Some(placement.to_screen(&r, placement.anchor_of(tree, n)))
        };
        let drawn = |n: NodeIndex| {
            self.placed
                .iter()
                .rev()
                .find(|p| p.node == n)
                .map(|p| p.rect)
        };
        match self.model.station {
            Station::NavigationMap => {
                let nav = view.nav.as_ref()?;
                let mut chart = nav.chart.and_then(screen).unwrap_or(placement.content);
                if let Some(t) = nav.table.and_then(screen)
                    && t.y > chart.y
                {
                    chart.h = chart.h.min(t.y - chart.y);
                }
                Some(MapView {
                    chart,
                    tools: nav
                        .tools
                        .iter()
                        .map(|&n| (find::name(tree, n).to_string(), drawn(n)))
                        .collect(),
                })
            }
            Station::AttackMap => Some(MapView {
                chart: placement.content,
                tools: find::node(tree, page, "Buttons")
                    .map(|b| {
                        find::children(tree, b)
                            .into_iter()
                            .filter(|c| self.hot.contains_key(&c.1))
                            .map(|c| (find::name(tree, c.0).to_string(), drawn(c.0)))
                            .collect()
                    })
                    .unwrap_or_default(),
            }),
            _ => None,
        }
    }

    /// Where the 3D view shows through the station page (optics), from the last draw;
    /// `None` when the station is the plain 3D view or a 2D screen.
    pub fn view_area(&self, ui: &Ui) -> Option<ViewArea> {
        self.stations
            .get(&self.model.station)?
            .view_area(ui, &self.placed)
    }

    /// Sets every item from `model` (once per frame, before [`Hud::draw`]).
    pub fn update(&mut self, ui: &Ui, model: &HudModel) {
        let station_changed = model.station != self.model.station;
        self.model = model.clone();
        if station_changed {
            self.popup = None;
            if self.page_state.scope_lever != 0 {
                self.commands.push(HudCommand::PeriscopeLever(0));
            }
            self.page_state = PageState::default();
            self.captains_first = None;
        }
        let st = &mut self.state;
        let it = &self.items;
        let show = |st: &mut UiState, id: Option<ItemId>, on: bool| {
            if let Some(id) = id {
                st.set_visible(id, on);
            }
        };
        for &h in &it.hidden {
            st.set_visible(h, false);
        }
        let strip = !stations::without_strip(model.station);
        for &g in &it.strip {
            st.set_visible(g, strip);
        }
        // Stations that cannot be manned now: their buttons disabled.
        for &(id, s) in &it.station_buttons {
            st.set_enabled(id, !model.unavailable.contains(&s));
        }
        // Officers, their category rows and the open order row; an officer off his post
        // is disabled and his row closed.
        if self
            .officer
            .is_some_and(|o| model.officers_away.contains(&o))
        {
            self.officer = None;
        }
        for &(o, button, _) in &it.officers {
            st.set_enabled(button, !model.officers_away.contains(&o));
        }
        for &(o, button, menu) in &it.officers {
            let on = self.officer == Some(o);
            st.set_selected(button, on);
            show(st, menu, on);
        }
        for &p in &it.popups {
            st.set_visible(p, self.popup == Some(p));
        }
        let officer_button = self
            .officer
            .and_then(|o| it.officers.iter().find(|e| e.0 == o).map(|e| e.1));
        if let Some(s) = it.selection {
            st.set_visible(s, officer_button.is_some());
            st.set_follow(s, officer_button);
        }
        // Title: up for a few seconds after each change ([`TITLE_SECONDS`]).
        let title = model.title.unwrap_or(model.station.title_string());
        if self.title_shown != Some(title) {
            self.title_shown = Some(title);
            self.title_age = 0.0;
        }
        if let Some(t) = it.title {
            let s = ui.strings.get(title).unwrap_or("");
            st.set_text(t, s.split(';').next().unwrap_or(s).trim_end().to_string());
        }
        if let Some(g) = it.title_group {
            st.set_visible(g, self.title_age < TITLE_SECONDS);
        }
        // Instrument pairs.
        for (i, &(a, b)) in it.pairs.iter().enumerate() {
            show(st, a, !self.alternative[i]);
            show(st, b, self.alternative[i]);
        }
        // Readouts (orange while the value is changing, observed).
        let readout = |st: &mut UiState, id: Option<ItemId>, text: String, moving: bool| {
            if let Some(id) = id {
                st.set_text(id, text);
                st.set_text_highlight(id, moving.then_some((0, ORANGE)));
            }
        };
        let target_speed = model.ordered_speed;
        readout(
            st,
            it.knots,
            format("%.0f", &[Arg::Float(f64::from(model.speed.abs()))]),
            target_speed.is_some_and(|t| (t - model.speed).abs() > 0.5),
        );
        readout(
            st,
            it.degrees,
            format("%.0f", &[Arg::Float(f64::from(model.rudder.abs()))]),
            model
                .ordered_course
                .is_some_and(|c| angle_diff(c, model.heading).abs() > 1.0),
        );
        if let Some(side) = it.side {
            let id = if model.rudder > 0.5 { 2705 } else { 2704 };
            let s = ui.strings.get(id).unwrap_or("");
            st.set_text(side, s.split(';').next().unwrap_or(s).to_string());
        }
        readout(
            st,
            it.meters,
            format("%.0f", &[Arg::Float(f64::from(model.depth.max(0.0)))]),
            (model.ordered_depth - model.depth).abs() > 0.5,
        );
        if model.crush_warning()
            && let Some(m) = it.meters
        {
            st.set_text_highlight(m, Some((0, [0xFF, 0x20, 0x20, 0xFF])));
        }
        // Clock and compression.
        let minutes = (model.clock.rem_euclid(86_400.0) / 60.0) as i64;
        readout(
            st,
            it.hour,
            format("%02d", &[Arg::Int(minutes / 60)]),
            false,
        );
        readout(
            st,
            it.minute,
            format("%02d", &[Arg::Int(minutes % 60)]),
            false,
        );
        let x = if model.paused {
            "0".to_string()
        } else {
            model.compression.to_string()
        };
        let red = model.paused || model.compression_limited;
        readout(st, it.x_green, x.clone(), false);
        readout(st, it.x_red, x, false);
        show(st, it.x_green, !red);
        show(st, it.x_red, red);
        // Silent running sign and stealth meter (levels listed loudest first).
        show(st, it.silent, model.silent_running);
        if it.fog.iter().any(Option::is_some) {
            let shown = fog_level(model.visibility);
            for (i, f) in it.fog.iter().enumerate() {
                if let Some(f) = *f {
                    st.set_visible(f, i == shown);
                }
            }
        }
        let n = it.stealth.len();
        if n > 0 {
            let level = ((1.0 - model.noise.clamp(0.0, 1.0)) * (n - 1) as f32).round() as usize;
            for (i, &s) in it.stealth.iter().enumerate() {
                st.set_visible(s, i == level && !model.noise_meter_hidden);
            }
        }
        // Message log.
        if let Some(m) = it.messages {
            let id = ui.tree.layout.items[m].id;
            let text: Vec<String> = model.log.iter().map(log_line).collect();
            let newest = text.len().saturating_sub(1);
            st.set_text(id, text.join("|"));
            st.set_text_highlight(id, (!text.is_empty()).then_some((newest, ORANGE)));
        }
        // Dials.
        for d in &self.dials {
            set_dial(st, d, model);
        }
        if let Some(drag) = self.drag {
            let d = &self.dials[drag.dial];
            if let Some(new) = d.def.new_needle {
                st.set_angle(new, d.def.angle(drag.value));
                st.set_visible(new, true);
            }
        }
        // Station pages.
        if let Some(view) = self.stations.get(&model.station) {
            view.update(ui, &mut self.state, model, &self.page_state);
        }
        if let Some(m) = &self.manual_view {
            m.update(ui, &mut self.state, model);
        }
        self.weapons_view.update(ui, &mut self.state, model);
        self.spotting.apply(ui, &mut self.state);
        let pages = self.pages();
        self.slides.close_others(&pages);
        self.slides.apply(&mut self.state);
    }

    /// Draws the station's pages and the HUD for `viewport`; keeps the placed items for
    /// input.
    pub fn draw(&mut self, ui: &mut Ui, viewport: Viewport) -> DrawList {
        self.draw_except(ui, viewport, &[])
    }

    /// [`Hud::draw`] without the station pages named in `omit` (layout page names, any
    /// case; e.g. `["Page barracks"]` where the game draws its own crew screen). Hit
    /// tests use this draw.
    pub fn draw_except(&mut self, ui: &mut Ui, viewport: Viewport, omit: &[&str]) -> DrawList {
        self.scroll_log(ui);
        self.scroll_captains_log(ui);
        self.pages = self
            .pages()
            .into_iter()
            .filter(|&p| {
                let name = find::name(&ui.tree, p);
                !omit.iter().any(|o| o.trim().eq_ignore_ascii_case(name))
            })
            .collect();
        self.viewport = Some(viewport);
        let mut list = ui.draw(&self.pages, viewport, &self.state, &Default::default());
        // The burial question's message box on top, centred (as the front end's).
        if self.bury_question
            && let Some(n) = ui.tree.node(ItemId(crate::screens::message::GROUP))
        {
            let mut d = ui.draw(&[n], viewport, &self.state, &Default::default());
            crate::screens::centre_dialog(ui, &mut d, viewport);
            list.cmds.append(&mut d.cmds);
            list.placed.append(&mut d.placed);
        }
        self.placed = list.placed.clone();
        // The gun pages' bar, counts and aim mark and the UZO reticle (drawn by the engine).
        if let Some(view) = self.stations.get(&self.model.station) {
            view.engine_overlay(
                ui,
                &list.placed,
                &self.model,
                (viewport.width, viewport.height),
                &mut list.cmds,
            );
        }
        list
    }

    /// Pages the captain's log by whole screens of lines.
    fn scroll_captains_log(&mut self, ui: &mut Ui) {
        let Some(t) = self
            .stations
            .get(&Station::CaptainsLog)
            .and_then(|v| v.captains_text())
        else {
            return;
        };
        let Some((total, visible)) = self.wrapped_lines(ui, t) else {
            return;
        };
        self.captains_lines = (total, visible);
        let last = total.saturating_sub(1) / visible.max(1) * visible.max(1);
        let first = self.captains_first.map_or(last, |f| f.min(last));
        let id = ui.tree.layout.items[t].id;
        self.state.set_scroll(id, first);
    }

    /// (total wrapped lines, visible lines) of a text item's current text.
    fn wrapped_lines(&self, ui: &mut Ui, node: NodeIndex) -> Option<(usize, usize)> {
        let item = &ui.tree.layout.items[node];
        let (id, font) = (item.id, item.font?);
        let rect = ui.tree.nodes[node].rect?;
        let text = self.state.text(id).unwrap_or("").to_string();
        let font = ui
            .fonts
            .load(&ui.vfs, &ui.tree.layout, &mut ui.textures, font)
            .cloned()?;
        let total = if text.is_empty() {
            0
        } else {
            crate::draw::wrap_lines(&font, &text, rect.w, true).len()
        };
        let visible = ((rect.h / font.line_height.max(1.0)).floor() as usize).max(1);
        Some((total, visible))
    }

    /// Keeps the log at its newest lines unless the player scrolled back.
    fn scroll_log(&mut self, ui: &mut Ui) {
        let Some(m) = self.items.messages else {
            return;
        };
        let item = &ui.tree.layout.items[m];
        let (id, font) = (item.id, item.font);
        let Some(rect) = ui.tree.nodes[m].rect else {
            return;
        };
        let text = self.state.text(id).unwrap_or("").to_string();
        let Some(font) = font.and_then(|f| {
            ui.fonts
                .load(&ui.vfs, &ui.tree.layout, &mut ui.textures, f)
                .cloned()
        }) else {
            return;
        };
        let total = if text.is_empty() {
            0
        } else {
            crate::draw::wrap_lines(&font, &text, rect.w, true).len()
        };
        let visible = ((rect.h / font.line_height.max(1.0)).floor() as usize).max(1);
        let last = total.saturating_sub(visible);
        let first = self.log_first.map_or(last, |f| f.min(last));
        self.log_lines = (total, visible);
        self.state.set_scroll(id, first);
        if let Some(s) = self.items.msg_slider {
            let f = if last == 0 {
                1.0
            } else {
                first as f32 / last as f32
            };
            self.state.set_slider(s, f);
        }
    }

    /// Feeds one pointer input (screen pixels of the last draw). Returns true when the
    /// HUD used it (the game then does not pass it to the 3D view).
    pub fn handle(&mut self, ui: &Ui, input: &Input) -> bool {
        if self.bury_question {
            return self.handle_bury_question(ui, input);
        }
        if self.spotting.open().is_some() {
            return self.handle_modal(ui, input);
        }
        match *input {
            Input::PointerMoved { x, y } => {
                let screen = self.viewport.map_or((0.0, 0.0), |v| (v.width, v.height));
                let slid = self
                    .slides
                    .pointer(&ui.tree, &self.pages, &self.placed, screen, (x, y));
                self.slides.apply(&mut self.state);
                let hovered = self
                    .hit(ui, x, y)
                    .or_else(|| self.crew_title_hover(ui, x, y));
                self.hover(ui, hovered);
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
                if self.sheet_drag_moved(x, y)
                    || self.weapon_drag_moved(x, y)
                    || self.crew_drag_moved(x, y)
                {
                    return true;
                }
                hovered.is_some()
            }
            Input::PointerDown { x, y } => {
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
                if self.crew_drag_start(ui, x, y) || self.crew_title_press(ui, x, y) {
                    return true;
                }
                if let Some(dial) = self.dial_at(ui, x, y) {
                    let start_angle = self.pointer_angle(ui, dial, x, y).unwrap_or(0.0);
                    let start_value = self.dial_current(dial);
                    let mut drag = Drag {
                        dial,
                        start_value,
                        start_angle,
                        value: start_value,
                        sent: None,
                    };
                    drag.value = self.dial_value_at(ui, &drag, x, y);
                    self.drag = Some(drag);
                    self.drag_moved();
                    return true;
                }
                // A click beside an open order row closes it.
                if self.popup.take().is_some() {
                    return true;
                }
                false
            }
            Input::PointerUp { x, y } => {
                let pressed = self.pressed.take();
                self.state.pressed = None;
                if self.page_state.scope_lever != 0 {
                    // Let go anywhere: the handle springs back, the periscope stops.
                    self.page_state.scope_lever = 0;
                    self.commands.push(HudCommand::PeriscopeLever(0));
                    return true;
                }
                if self.sheet_drag.take().is_some() {
                    return true;
                }
                if self.weapon_drag_end(ui, x, y) || self.crew_drag_end(ui, x, y) {
                    return true;
                }
                if let Some(drag) = self.drag.take() {
                    let d = &self.dials[drag.dial];
                    if !d.def.drag || drag.sent != Some(drag.value) {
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

    /// Input while the contact dialog is open: only its lines and tick box react; every
    /// other input is swallowed (observed: no key works until a line is clicked).
    fn handle_modal(&mut self, ui: &Ui, input: &Input) -> bool {
        let hit = |hud: &Self, x: f32, y: f32| {
            hud.hit(ui, x, y)
                .filter(|id| matches!(hud.hot.get(id), Some(Hot::Spotting(_))))
        };
        match *input {
            Input::PointerMoved { x, y } => {
                self.state.hovered = hit(self, x, y);
            }
            Input::PointerDown { x, y } => {
                let h = hit(self, x, y);
                self.pressed = h;
                self.state.pressed = h;
            }
            Input::PointerUp { x, y } => {
                let pressed = self.pressed.take();
                self.state.pressed = None;
                if let (Some(h), Some(p)) = (hit(self, x, y), pressed)
                    && h == p
                {
                    self.click(ui, h);
                }
            }
            Input::Tick(dt) => {
                self.tick(dt);
                return false;
            }
            _ => {}
        }
        true
    }

    /// Opens the contact dialog for `kind` (modal until a line is clicked; a dialog already
    /// open is replaced). Does nothing when the layout has no dialog.
    pub fn show_spotting(&mut self, ui: &Ui, kind: SpottedKind) {
        if !self.spotting.bound() {
            return;
        }
        self.drag = None;
        self.popup = None;
        self.spotting.show(kind, &mut self.state);
        let model = self.model.clone();
        self.update(ui, &model);
    }

    /// The kind the open contact dialog is about (`None`: closed).
    pub fn spotting(&self) -> Option<SpottedKind> {
        self.spotting.open()
    }

    /// Whether the layout has the contact dialog.
    pub fn spotting_bound(&self) -> bool {
        self.spotting.bound()
    }

    /// Closes the contact dialog without an answer.
    pub fn close_spotting(&mut self, ui: &Ui) {
        self.spotting.close();
        let model = self.model.clone();
        self.update(ui, &model);
    }

    /// Takes the contact dialog's answers since the last call.
    pub fn take_spotting_answers(&mut self) -> Vec<SpottingAnswer> {
        self.spotting.take_answers()
    }

    fn scroll_by(&mut self, lines: i32) {
        let (total, visible) = self.log_lines;
        let last = total.saturating_sub(visible);
        let cur = self.log_first.unwrap_or(last) as i64;
        let first = (cur + i64::from(lines)).clamp(0, last as i64) as usize;
        self.log_first = (first < last).then_some(first);
    }

    /// The topmost clickable item at a point (from the last draw).
    fn hit(&self, ui: &Ui, x: f32, y: f32) -> Option<ItemId> {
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
        let rect = self
            .placed
            .iter()
            .rev()
            .find(|p| ui.tree.layout.items[p.node].id == hit)
            .map(|p| p.rect);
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
        let rect = self
            .placed
            .iter()
            .rev()
            .find(|p| ui.tree.layout.items[p.node].id == hit)
            .map(|p| p.rect);
        let dir = rect.map_or(0, |r| scope::lever_direction(r, y));
        self.page_state.scope_lever = dir;
        if dir != 0 {
            self.commands.push(HudCommand::PeriscopeLever(dir));
        }
    }

    /// A press on a draggable picture of the layout (`Drag=true`: the packs' chart sheets,
    /// protractor and nomograph) that nothing clickable lies over: it is picked up and
    /// follows the pointer until let go, and stays where it was put. The parts of a tool
    /// move together (the unit is the part's parent when that is `Drag=true` too).
    fn sheet_drag_start(&mut self, ui: &Ui, x: f32, y: f32) -> bool {
        self.sheet_drag = None;
        let items = &ui.tree.layout.items;
        let drags = |i: usize| {
            items[i]
                .get("Drag")
                .is_some_and(|v| v.eq_ignore_ascii_case("true"))
        };
        for p in self.placed.iter().rev().filter(|p| p.rect.contains(x, y)) {
            let item = &items[p.node];
            if self.hot.contains_key(&item.id) {
                return false;
            }
            if !drags(p.node)
                || NOT_SHEET_PAGES.contains(&item.id.page())
                || !item.materials.iter().any(Option::is_some)
            {
                continue;
            }
            let unit = ui.tree.nodes[p.node]
                .parent
                .filter(|&q| drags(q))
                .map_or(item.id, |q| items[q].id);
            self.sheet_drag = Some(SheetDrag {
                unit,
                start: (x, y),
                base: self.state.offset(unit).unwrap_or((0.0, 0.0)),
                scale: p.scale.max(1e-3),
            });
            return true;
        }
        false
    }

    /// Moves the picked-up sheet with the pointer; true while one is held.
    fn sheet_drag_moved(&mut self, x: f32, y: f32) -> bool {
        let Some(d) = self.sheet_drag else {
            return false;
        };
        let shift = (
            d.base.0 + (x - d.start.0) / d.scale,
            d.base.1 + (y - d.start.1) / d.scale,
        );
        self.state.set_offset(d.unit, Some(shift));
        true
    }

    /// A press on a torpedo of the weapons page may start a drag.
    fn weapon_drag_start(&mut self, ui: &Ui, hit: ItemId, x: f32, y: f32) {
        self.weapon_drag = None;
        let Some(&Hot::Weapon(group, slot)) = self.hot.get(&hit) else {
            return;
        };
        let Some(w) = self.model.weapons.as_ref() else {
            return;
        };
        if group.torpedo(w, usize::from(slot)).is_none() {
            return;
        }
        let Some(pict) = self.weapons_view.pict(group, usize::from(slot)) else {
            return;
        };
        let scale = self
            .placed
            .iter()
            .find(|p| ui.tree.layout.items[p.node].id == hit)
            .map_or(1.0, |p| p.scale)
            .max(1e-3);
        self.weapon_drag = Some(WeaponDrag {
            group,
            slot,
            pict,
            start: (x, y),
            scale,
            moved: false,
        });
    }

    /// Moves the dragged torpedo's picture with the pointer; true while a drag runs.
    fn weapon_drag_moved(&mut self, x: f32, y: f32) -> bool {
        let Some(mut d) = self.weapon_drag else {
            return false;
        };
        let (dx, dy) = (x - d.start.0, y - d.start.1);
        d.moved |= dx.hypot(dy) >= WEAPON_DRAG_START;
        if d.moved {
            self.state
                .set_offset(d.pict, Some((dx / d.scale, dy / d.scale)));
        }
        self.weapon_drag = Some(d);
        d.moved
    }

    /// Drops a dragged torpedo: a drop on another place sends
    /// [`PageCommand::MoveTorpedo`] (by store places); the picture springs back either way
    /// (the simulation moves the torpedo). False when no drag ran (a click).
    fn weapon_drag_end(&mut self, ui: &Ui, x: f32, y: f32) -> bool {
        let Some(d) = self.weapon_drag.take() else {
            return false;
        };
        self.state.set_offset(d.pict, None);
        if !d.moved {
            return false;
        }
        let target = self
            .placed
            .iter()
            .rev()
            .filter(|p| p.rect.contains(x, y))
            .map(|p| ui.tree.layout.items[p.node].id)
            .filter(|&id| id != d.pict)
            .find_map(|id| match self.hot.get(&id) {
                Some(&Hot::Weapon(g, s)) => Some((g, s)),
                _ => None,
            });
        if let (Some((g, s)), Some(w)) = (target, self.model.weapons.as_ref()) {
            let from = d.group.place(w, usize::from(d.slot));
            let to = g.place(w, usize::from(s));
            if let (Some(from), Some(to)) = (from, to)
                && (d.group, from) != (g, to)
            {
                self.page_commands.push(PageCommand::MoveTorpedo {
                    from: (d.group, from as u8),
                    to: (g, to as u8),
                });
            }
        }
        true
    }

    /// The crew page when it shows the crew model.
    fn crew_page(&self) -> Option<&pages::Crew> {
        if self.model.station != Station::Crew {
            return None;
        }
        self.stations.get(&Station::Crew)?.crew.as_ref()
    }

    /// A press on a man of the crew page starts a drag (or, without moving, a click).
    fn crew_drag_start(&mut self, ui: &Ui, x: f32, y: f32) -> bool {
        self.crew_drag = None;
        let (Some(crew), Some(page)) = (self.model.crew.as_ref(), self.crew_page()) else {
            return false;
        };
        let found = self
            .placed
            .iter()
            .rev()
            .filter(|p| p.rect.contains(x, y))
            .find_map(|p| {
                let id = ui.tree.layout.items[p.node].id;
                page.man_at(crew, id).map(|man| (man, id, p.scale))
            });
        let Some((man, item, scale)) = found else {
            return false;
        };
        let look = crew.compartments[man.0].crew[man.1];
        self.crew_drag = Some(CrewDrag {
            man,
            item,
            start: (x, y),
            scale: scale.max(1e-3),
            moved: false,
        });
        self.page_state.crew_highlight = Some(man);
        self.state.set_value(item, look + model::LOOK_HIGHLIGHT);
        true
    }

    /// Moves the dragged man's figure with the pointer; true while a drag runs.
    fn crew_drag_moved(&mut self, x: f32, y: f32) -> bool {
        let Some(mut d) = self.crew_drag else {
            return false;
        };
        let (dx, dy) = (x - d.start.0, y - d.start.1);
        d.moved |= dx.hypot(dy) >= WEAPON_DRAG_START;
        if d.moved {
            self.state
                .set_offset(d.item, Some((dx / d.scale, dy / d.scale)));
        }
        self.crew_drag = Some(d);
        true
    }

    /// Drops a dragged man: on another compartment's box [`PageCommand::MoveCrewman`]
    /// (the simulation checks the move: free slot, surfaced for the deck, …); a click
    /// without a drag on a dead man [`PageCommand::BuryDead`]. The figure springs back
    /// either way. False when no drag ran.
    fn crew_drag_end(&mut self, ui: &Ui, x: f32, y: f32) -> bool {
        let Some(d) = self.crew_drag.take() else {
            return false;
        };
        self.page_state.crew_highlight = None;
        self.state.set_offset(d.item, None);
        let Some(crew) = self.model.crew.as_ref() else {
            return true;
        };
        let Some(from) = crew.compartments.get(d.man.0) else {
            return true;
        };
        if let Some(&look) = from.crew.get(d.man.1) {
            self.state.set_value(d.item, look);
        }
        if !d.moved {
            if from.dead.get(d.man.1).copied().unwrap_or(false) {
                self.ask_bury(ui);
            }
            return true;
        }
        let Some(page) = self.crew_page() else {
            return true;
        };
        let target = self
            .placed
            .iter()
            .rev()
            .filter(|p| p.rect.contains(x, y))
            .map(|p| ui.tree.layout.items[p.node].id)
            .filter(|&id| id != d.item)
            .find_map(|id| page.compartment_at(crew, id));
        if let (Some(t), Some(&member)) = (target, from.members.get(d.man.1))
            && t != d.man.0
        {
            self.page_commands.push(PageCommand::MoveCrewman {
                member,
                to: crew.compartments[t].name.clone(),
            });
        }
        true
    }

    /// The crew page's compartment title under the pointer: (model compartment, title).
    fn crew_title_at(&self, ui: &Ui, x: f32, y: f32) -> Option<(usize, ItemId)> {
        let (crew, page) = (self.model.crew.as_ref()?, self.crew_page()?);
        self.placed
            .iter()
            .rev()
            .filter(|p| p.rect.contains(x, y))
            .find_map(|p| {
                let id = ui.tree.layout.items[p.node].id;
                page.title_at(crew, id).map(|k| (k, id))
            })
    }

    /// A compartment title under the pointer lights up (the check box's highlighted
    /// colour, orange) and the panel below shows its description (the owner, 2026-12-13,
    /// screenshots); the panel keeps the last one *(guess)*.
    fn crew_title_hover(&mut self, ui: &Ui, x: f32, y: f32) -> Option<ItemId> {
        let (k, id) = self.crew_title_at(ui, x, y)?;
        self.page_state.crew_info = Some(k);
        Some(id)
    }

    /// A press on a compartment title: the second within [`DOUBLE_CLICK_SECONDS`] mans
    /// the station from the quarters ([`PageCommand::ManStation`]).
    fn crew_title_press(&mut self, ui: &Ui, x: f32, y: f32) -> bool {
        let Some((k, _)) = self.crew_title_at(ui, x, y) else {
            self.crew_title_click = None;
            return false;
        };
        self.page_state.crew_info = Some(k);
        let double = self
            .crew_title_click
            .is_some_and(|(last, at)| last == k && self.clock - at <= DOUBLE_CLICK_SECONDS);
        if double {
            self.crew_title_click = None;
            if let Some(c) = self.model.crew.as_ref().and_then(|c| c.compartments.get(k)) {
                self.page_commands
                    .push(PageCommand::ManStation(c.name.clone()));
            }
        } else {
            self.crew_title_click = Some((k, self.clock));
        }
        true
    }

    /// The men shown on the crew page: (compartment, man) of the crew model and the
    /// figure's screen rectangle (after [`Hud::draw`]).
    pub fn crew_figures(&self, ui: &Ui) -> Vec<((usize, usize), Rect)> {
        let (Some(crew), Some(page)) = (self.model.crew.as_ref(), self.crew_page()) else {
            return Vec::new();
        };
        self.placed
            .iter()
            .filter_map(|p| {
                let id = ui.tree.layout.items[p.node].id;
                page.man_at(crew, id).map(|man| (man, p.rect))
            })
            .collect()
    }

    /// Opens "Bury dead crew?" (string 400) with Yes / No (strings 10, 11) in the layout's
    /// message box over the HUD (the owner, 2026-12-13: the crew page asks it; surfaced
    /// only, the simulation refusing submerged with string 405). Without the message box
    /// in the layout the order goes at once.
    fn ask_bury(&mut self, ui: &Ui) {
        use crate::screens::message;
        if ui.tree.node(ItemId(message::GROUP)).is_none() {
            self.page_commands.push(PageCommand::BuryDead);
            return;
        }
        let text = |id: u32| {
            let s = ui.strings.get(id).unwrap_or("");
            s.split(';').next().unwrap_or(s).trim_end().to_string()
        };
        self.state.set_text(ItemId(message::TITLE), String::new());
        self.state
            .set_text(ItemId(message::TEXT), text(BURY_QUESTION));
        let slots = crate::screens::dialog_slots(ui, 2);
        for (i, &b) in message::BUTTONS.iter().enumerate() {
            match slots.iter().position(|&s| s == i) {
                Some(k) => {
                    self.state.set_visible(ItemId(b), true);
                    self.state.set_text(ItemId(b), text(ANSWERS[k]));
                }
                None => self.state.set_visible(ItemId(b), false),
            }
        }
        self.bury_question = true;
    }

    /// Input while the burial question is open: Yes sends the order, No or Escape closes
    /// it; nothing else reaches the HUD.
    fn handle_bury_question(&mut self, ui: &Ui, input: &Input) -> bool {
        match *input {
            Input::PointerUp { x, y } => {
                if let Some(yes) = self.bury_answer_at(ui, x, y) {
                    if yes {
                        self.page_commands.push(PageCommand::BuryDead);
                    }
                    self.bury_question = false;
                }
            }
            Input::Key(crate::state::Key::Escape) => self.bury_question = false,
            Input::Tick(dt) => {
                self.tick(dt);
                return false;
            }
            _ => {}
        }
        true
    }

    /// Whether the point is on the question's Yes (`true`) or No (`false`) button.
    fn bury_answer_at(&self, ui: &Ui, x: f32, y: f32) -> Option<bool> {
        let slots = crate::screens::dialog_slots(ui, 2);
        let buttons: Vec<ItemId> = slots
            .iter()
            .map(|&s| ItemId(crate::screens::message::BUTTONS[s]))
            .collect();
        let id = self
            .placed
            .iter()
            .rev()
            .filter(|p| p.rect.contains(x, y))
            .map(|p| ui.tree.layout.items[p.node].id)
            .find(|id| buttons.contains(id))?;
        Some(Some(&id) == buttons.first())
    }

    /// The burial question's Yes and No buttons on screen (after [`Hud::draw`]); empty
    /// when it is not open.
    pub fn bury_question(&self, ui: &Ui) -> Vec<Rect> {
        if !self.bury_question {
            return Vec::new();
        }
        crate::screens::dialog_slots(ui, 2)
            .iter()
            .filter_map(|&s| {
                let id = ItemId(crate::screens::message::BUTTONS[s]);
                self.placed
                    .iter()
                    .rev()
                    .find(|p| ui.tree.layout.items[p.node].id == id)
                    .map(|p| p.rect)
            })
            .collect()
    }

    /// The crew page's boxes: model compartment and the frame's screen rectangle (after
    /// [`Hud::draw`]).
    pub fn crew_boxes(&self, ui: &Ui) -> Vec<(usize, Rect)> {
        let (Some(crew), Some(page)) = (self.model.crew.as_ref(), self.crew_page()) else {
            return Vec::new();
        };
        let frames = page.frames(crew);
        self.placed
            .iter()
            .filter_map(|p| {
                let id = ui.tree.layout.items[p.node].id;
                frames.iter().find(|f| f.1 == id).map(|f| (f.0, p.rect))
            })
            .collect()
    }

    /// An officer's portrait button in the bottom bar.
    pub fn officer_button(&self, officer: Officer) -> Option<ItemId> {
        self.items
            .officers
            .iter()
            .find(|e| e.0 == officer)
            .map(|e| e.1)
    }

    /// The crew page's compartment titles: (model compartment, screen rect, lit: under the
    /// pointer, drawn in the check box's highlighted colour), after [`Hud::draw`].
    pub fn crew_titles(&self, ui: &Ui) -> Vec<(usize, Rect, bool)> {
        let (Some(crew), Some(page)) = (self.model.crew.as_ref(), self.crew_page()) else {
            return Vec::new();
        };
        self.placed
            .iter()
            .filter_map(|p| {
                let id = ui.tree.layout.items[p.node].id;
                let k = page.title_at(crew, id)?;
                let lit = self.state.interaction(id) == crate::state::Interaction::Highlighted;
                Some((k, p.rect, lit))
            })
            .collect()
    }

    /// The crew page's description panel text, if shown.
    pub fn crew_description(&self) -> Option<String> {
        let id = self.crew_page()?.description()?;
        self.state
            .is_visible(id)
            .then(|| self.state.text(id).unwrap_or("").to_string())
    }

    /// The man being dragged on the crew page ((compartment, man) of the crew model) and
    /// where the pointer went down, for tests and headless renders.
    pub fn crew_drag(&self) -> Option<((usize, usize), (f32, f32))> {
        self.crew_drag.map(|d| (d.man, d.start))
    }

    /// The torpedo being dragged on the weapons page: (group, screen slot) and where the
    /// pointer went down (screen pixels), for tests and headless renders.
    pub fn weapon_drag(&self) -> Option<(weapons::WeaponGroup, u8, (f32, f32))> {
        self.weapon_drag
            .filter(|d| d.moved)
            .map(|d| (d.group, d.slot, d.start))
    }

    /// The draggable dial (one with a command) whose dial face is at a point.
    fn dial_at(&self, ui: &Ui, x: f32, y: f32) -> Option<usize> {
        self.placed.iter().rev().find_map(|p| {
            if !p.rect.contains(x, y) {
                return None;
            }
            let id = ui.tree.layout.items[p.node].id;
            self.dials.iter().position(|d| {
                !d.def.command.is_empty()
                    && d.kind != DialKind::Other
                    && (d.def.dial == id || d.def.needle == id)
            })
        })
    }

    /// Tooltip boxes back to their own text (labels that double as boxes keep it); boxes
    /// without text of their own go blank.
    fn clear_tooltips(&mut self, ui: &Ui) {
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
        self.clear_tooltips(ui);
        if let Some((b, text)) = hovered.and_then(|h| self.tooltip.get(&h)) {
            let s = ui.strings.get(*text).unwrap_or("");
            self.state
                .set_text(*b, s.split(';').next().unwrap_or(s).to_string());
        }
    }

    fn click(&mut self, ui: &Ui, id: ItemId) {
        let Some(hot) = self.hot.get(&id).cloned() else {
            return;
        };
        let officer = self.officer;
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
            // Held, not clicked (`Hud::lever_press`): a click does nothing.
            Hot::ScopeLever | Hot::GunRange(_) => {}
            Hot::Weapon(g, i) => {
                if let Some(w) = self.model.weapons.as_ref() {
                    let t = g.torpedo(w, usize::from(i));
                    let card = if t == w.card { None } else { t };
                    self.page_commands.push(PageCommand::TorpedoCard(card));
                }
            }
            Hot::RepairTeam(k) => {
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
        let model = self.model.clone();
        self.update(ui, &model);
    }

    /// The captain's log entry editor: open (`Some(true)`), cancel (`Some(false)`) or
    /// OK (`None`, sends the text as [`PageCommand::LogEntry`]).
    fn log_entry(&mut self, ui: &Ui, action: Option<bool>) {
        let edit = self
            .stations
            .get(&Station::CaptainsLog)
            .and_then(|v| v.captains_edit());
        match action {
            Some(true) => {
                self.page_state.log_entry = true;
                if let Some(e) = edit {
                    self.state.set_text(e, "");
                }
                self.state.focus = edit;
            }
            _ => {
                if action.is_none()
                    && let Some(e) = edit
                {
                    let text = self.state.text(e).unwrap_or("").trim().to_string();
                    if !text.is_empty() {
                        self.page_commands.push(PageCommand::LogEntry(text));
                    }
                }
                self.page_state.log_entry = false;
                self.state.focus = None;
            }
        }
        let model = self.model.clone();
        self.update(ui, &model);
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
            let model = self.model.clone();
            self.update(ui, &model);
        }
    }

    /// Pointer direction from a dial's centre (degrees clockwise from up).
    fn pointer_angle(&self, ui: &Ui, dial: usize, x: f32, y: f32) -> Option<f32> {
        let d = &self.dials[dial];
        let centre = |id: ItemId| {
            self.placed
                .iter()
                .rev()
                .find(|p| ui.tree.layout.items[p.node].id == id)
                .map(|p| (p.rect.x + p.rect.w * 0.5, p.rect.y + p.rect.h * 0.5))
        };
        let (cx, cy) = centre(d.def.needle).or_else(|| centre(d.def.dial))?;
        Some((x - cx).atan2(cy - y).to_degrees())
    }

    /// The value a dial shows now (start of a relative drag).
    fn dial_current(&self, dial: usize) -> f32 {
        dial_values(&self.dials[dial], &self.model)
            .1
            .or(dial_values(&self.dials[dial], &self.model).0)
            .unwrap_or(self.dials[dial].def.values.0)
    }

    /// The wheel over a TDC dial nudges its value (a line = 1 degree, 0.5 kn or m, 3% of
    /// the range), sent at once; false for the other dials.
    fn wheel_dial(&mut self, dial: usize, lines: i32) -> bool {
        let d = &self.dials[dial];
        let up = -lines as f32;
        let (lo, hi) = (
            d.def.values.0.min(d.def.values.1),
            d.def.values.0.max(d.def.values.1),
        );
        let now = self.dial_current(dial);
        let next = match d.kind {
            DialKind::Bearing | DialKind::AngleOnBow | DialKind::NotepadAob => now + up,
            DialKind::TargetSpeed | DialKind::TorpDepth | DialKind::Spread => now + 0.5 * up,
            DialKind::Range => (now * 1.03f32.powf(up) / 10.0).round() * 10.0,
            _ => return false,
        };
        let v = if d.kind == DialKind::Bearing {
            next
        } else {
            next.clamp(lo, hi)
        };
        self.dial_command(dial, v);
        true
    }

    fn dial_value_at(&self, ui: &Ui, drag: &Drag, x: f32, y: f32) -> f32 {
        let d = &self.dials[drag.dial];
        let Some(a) = self.pointer_angle(ui, drag.dial, x, y) else {
            return drag.value;
        };
        let (a0, a1) = d.def.sweep();
        let (v0, v1) = d.def.values;
        if d.kind == DialKind::Compass {
            // The card turns with the heading: the pointer gives a relative bearing.
            return (self.model.heading + a).rem_euclid(360.0);
        }
        if d.def.relative && (a1 - a0).abs() > f32::EPSILON {
            let turn = angle_diff(a, drag.start_angle);
            let v = to_face(d, drag.start_value) + turn * (v1 - v0) / (a1 - a0);
            return from_face(d, v.clamp(v0.min(v1), v0.max(v1)));
        }
        from_face(d, d.def.value(a))
    }

    fn drag_moved(&mut self) {
        let Some(mut drag) = self.drag else { return };
        let d = &self.dials[drag.dial];
        if let Some(new) = d.def.new_needle {
            let angle = if d.kind == DialKind::Compass {
                angle_diff(drag.value, self.model.heading)
            } else {
                d.def.angle(to_face(d, drag.value))
            };
            self.state.set_angle(new, angle);
            self.state.set_visible(new, true);
        }
        if d.def.drag && drag.sent != Some(drag.value) {
            drag.sent = Some(drag.value);
            self.drag = Some(drag);
            self.dial_command(drag.dial, drag.value);
        }
    }

    fn dial_command(&mut self, dial: usize, v: f32) {
        let d = &self.dials[dial];
        let pattern = match d.kind {
            DialKind::StraightRun => Some(AttackCommand::StraightRun(v.max(0.0))),
            DialKind::SecondGyro => Some(AttackCommand::SecondGyro(v)),
            DialKind::PatternLeg => Some(AttackCommand::PatternLeg(v.max(0.0))),
            DialKind::PatternAngle => Some(AttackCommand::PatternAngle(v)),
            _ => None,
        };
        if let Some(c) = pattern {
            self.attack_commands.push(c);
            return;
        }
        let c = match d.kind {
            DialKind::Throttle => HudCommand::Telegraph(telegraph_at(v)),
            DialKind::Speed => HudCommand::Speed(v / MS_PER_KNOT),
            // `RealVal=35,-35`: positive values are to port.
            DialKind::Rudder => HudCommand::Rudder(-v),
            DialKind::Compass => HudCommand::Course(v),
            DialKind::Depth => HudCommand::Depth(v.max(0.0)),
            DialKind::TorpDepth => HudCommand::Tdc(TdcSetting::TorpedoDepth(v)),
            DialKind::TorpSpeedSetting => {
                HudCommand::Tdc(TdcSetting::TorpedoSpeed(v.round().clamp(0.0, 2.0) as u8))
            }
            DialKind::Pistol => HudCommand::Tdc(TdcSetting::Magnetic(v >= 0.5)),
            DialKind::SalvoMode => HudCommand::Tdc(TdcSetting::Salvo(v >= 0.5)),
            DialKind::Bearing => HudCommand::Tdc(TdcSetting::Bearing(v.rem_euclid(360.0))),
            DialKind::Range => HudCommand::Tdc(TdcSetting::Range(v)),
            DialKind::AngleOnBow | DialKind::NotepadAob => {
                HudCommand::Tdc(TdcSetting::AngleOnBow(v))
            }
            DialKind::TargetSpeed => HudCommand::Tdc(TdcSetting::TargetSpeed(v)),
            DialKind::Tube => {
                HudCommand::Tdc(TdcSetting::Tube((v.round().max(1.0) - 1.0).min(7.0) as u8))
            }
            DialKind::Spread => HudCommand::Tdc(TdcSetting::Spread(v)),
            _ => return,
        };
        self.commands.push(c);
    }

    /// The screen rectangle of an item from the last draw (scripted input, tests).
    pub fn item_rect(&self, ui: &Ui, id: ItemId) -> Option<Rect> {
        self.placed
            .iter()
            .rev()
            .find(|p| ui.tree.layout.items[p.node].id == id)
            .map(|p| p.rect)
    }

    /// An item of the drawn pages by layout name (first in page order), for scripted input.
    pub fn item_named(&self, ui: &Ui, name: &str) -> Option<ItemId> {
        self.pages.iter().find_map(|&p| find::id(&ui.tree, p, name))
    }

    /// The needles of the dials of a kind that were drawn last (tests, scripted drags).
    pub fn dial_needles(&self, ui: &Ui, kind: DialKind) -> Vec<ItemId> {
        self.dials
            .iter()
            .filter(|d| d.kind == kind && self.item_rect(ui, d.def.needle).is_some())
            .map(|d| d.def.needle)
            .collect()
    }

    /// The dial definition behind a needle.
    pub fn dial_def(&self, needle: ItemId) -> Option<&DialDef> {
        self.dials
            .iter()
            .find(|d| d.def.needle == needle)
            .map(|d| &d.def)
    }
}

/// One message log line: `hh:mm  RO:  text`, without the role column when the line has
/// no role.
fn log_line(l: &LogLine) -> String {
    let text = l.text.replace('|', " ");
    if l.role.trim().is_empty() {
        format!("{:02}:{:02}  {}", l.time.0, l.time.1, text)
    } else {
        format!("{:02}:{:02}  {}:  {}", l.time.0, l.time.1, l.role, text)
    }
}

/// Signed difference `a - b` wrapped to -180..180.
fn angle_diff(a: f32, b: f32) -> f32 {
    (a - b + 180.0).rem_euclid(360.0) - 180.0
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

/// (current, ordered) values of a dial from the model; `None` hides the needle.
fn dial_values(d: &BoundDial, m: &HudModel) -> (Option<f32>, Option<f32>) {
    let tdc = m.tdc.as_ref();
    match d.kind {
        DialKind::Depth => (Some(m.depth.max(0.0)), Some(m.ordered_depth.max(0.0))),
        DialKind::Speed => (
            Some(m.speed.abs() * MS_PER_KNOT),
            m.ordered_speed.map(|s| s.abs() * MS_PER_KNOT),
        ),
        // The answering needle (`CrtVal`) at the engine room's answer, the order handle
        // (`NewVal`) at the order (`notes/observed/handling/orders.md`).
        DialKind::Throttle => (
            Some(telegraph_value(m.answered_telegraph)),
            Some(telegraph_value(m.telegraph)),
        ),
        // The dial's values are port-positive (`notes/formats/menu-ini/README.md`, Rudder).
        DialKind::Rudder => (Some(-m.rudder), m.ordered_rudder.map(|r| -r)),
        DialKind::Compass => (Some(m.heading), m.ordered_course),
        DialKind::ChronoSec => (Some(m.chronometer.rem_euclid(60.0)), None),
        DialKind::ChronoMin => (Some((m.chronometer / 60.0).rem_euclid(60.0)), None),
        DialKind::RunSec => (
            tdc.and_then(|t| t.run_time).map(|s| s.rem_euclid(60.0)),
            None,
        ),
        DialKind::RunMin => (
            tdc.and_then(|t| t.run_time)
                .map(|s| (s / 60.0).rem_euclid(60.0)),
            None,
        ),
        DialKind::SalvoMode => (tdc.map(|t| f32::from(u8::from(t.salvo))), None),
        DialKind::TorpDepth => (tdc.map(|t| t.torpedo_depth), None),
        DialKind::TorpSpeed => (tdc.map(|t| t.torpedo_speed), None),
        DialKind::TorpSpeedSetting => (tdc.map(|t| f32::from(t.torpedo_speed_setting)), None),
        DialKind::Pistol => (tdc.map(|t| f32::from(u8::from(t.magnetic))), None),
        DialKind::Bearing => (tdc.map(|t| t.bearing.rem_euclid(360.0)), None),
        DialKind::BearingUnits => (tdc.map(|t| t.bearing.rem_euclid(10.0)), None),
        DialKind::Range => (tdc.map(|t| t.range), None),
        DialKind::AngleOnBow | DialKind::NotepadAob => (tdc.map(|t| t.angle_on_bow), None),
        DialKind::TargetSpeed => (tdc.map(|t| t.target_speed), None),
        DialKind::Gyro => (tdc.map(|t| t.gyro_angle.rem_euclid(360.0)), None),
        DialKind::GyroUnits => (tdc.map(|t| t.gyro_angle.rem_euclid(10.0)), None),
        DialKind::Tube => (Some(m.selected_tube as f32 + 1.0), None),
        DialKind::Spread => (tdc.map(|t| t.spread), None),
        DialKind::Fuel => (m.fuel, None),
        // A share of the capacity on the dial's own scale (`RealVal`, kg/cm²: stock and
        // OAE 0–200, GWX 0–205).
        DialKind::Air => (
            m.compressed_air
                .map(|s| s * d.def.values.0.max(d.def.values.1)),
            None,
        ),
        DialKind::Battery => (m.battery, None),
        DialKind::Co2 => (m.co2, None),
        DialKind::StraightRun => (
            m.attack
                .as_ref()
                .map(|a| a.pattern.straight_run.unwrap_or(a.pattern.auto_run)),
            None,
        ),
        DialKind::SecondGyro => (m.attack.as_ref().map(|a| a.pattern.second_gyro), None),
        DialKind::PatternLeg => (m.attack.as_ref().map(|a| a.pattern.leg), None),
        DialKind::PatternAngle => (m.attack.as_ref().map(|a| a.pattern.angle), None),
        DialKind::Other => (None, None),
    }
}

/// A dial value → the value its face shows linearly. `Logarithmic` dials (the TDC range,
/// 300–10 000 m) have a logarithmic face: observed labels 3–10 hm over about a third of
/// the sweep and 20–100 hm over the rest (Likely: the angle is linear in ln(value); the
/// parameter's own meaning is Unknown).
fn to_face(d: &BoundDial, v: f32) -> f32 {
    let (v0, v1) = d.def.values;
    if d.def.logarithmic.is_none() || v0 <= 0.0 || v1 <= v0 {
        return v;
    }
    let v = v.clamp(v0, v1);
    v0 + (v1 - v0) * (v / v0).ln() / (v1 / v0).ln()
}

/// Inverse of [`to_face`].
fn from_face(d: &BoundDial, f: f32) -> f32 {
    let (v0, v1) = d.def.values;
    if d.def.logarithmic.is_none() || v0 <= 0.0 || v1 <= v0 {
        return f;
    }
    let t = ((f - v0) / (v1 - v0)).clamp(0.0, 1.0);
    v0 * (v1 / v0).powf(t)
}

/// Turns (or, for linear dials, moves) a dial's needles to the model's values.
fn set_dial(st: &mut UiState, d: &BoundDial, m: &HudModel) {
    let (cur, new) = dial_values(d, m);
    if d.kind == DialKind::Other {
        return;
    }
    let angle = |v: f32| {
        if d.kind == DialKind::Compass {
            // `Dynamic`: the card turns so that the heading is at the top; the course
            // pointer stands at the ordered course on the card (Likely).
            angle_diff(-v, 0.0)
        } else {
            d.def.angle(to_face(d, v))
        }
    };
    match cur {
        Some(v) if d.def.circular => {
            st.set_visible(d.def.needle, true);
            st.set_angle(d.def.needle, angle(v));
        }
        Some(v) => {
            // A linear needle: `DialVal` gives its bottom edge below the group's top.
            st.set_visible(d.def.needle, true);
            if let (Some(n), Some(g)) = (d.needle_rect, d.group_rect) {
                let bottom = g.y + d.def.angle(to_face(d, v));
                st.set_canvas_rect(d.def.needle, Some(Rect::new(n.x, bottom - n.h, n.w, n.h)));
            }
        }
        None => st.set_visible(d.def.needle, false),
    }
    if let Some(n) = d.def.new_needle {
        match new {
            Some(v) => {
                st.set_visible(n, true);
                let a = if d.kind == DialKind::Compass {
                    angle_diff(v, m.heading)
                } else {
                    angle(v)
                };
                st.set_angle(n, a);
            }
            None => st.set_visible(n, false),
        }
    }
}

/// Binds the HUD page.
fn bind_layout(
    ui: &Ui,
    page: NodeIndex,
    dials: &[BoundDial],
    hot: &mut HashMap<ItemId, Hot>,
    state: &mut UiState,
) -> Items {
    let tree = &ui.tree;
    let f = |name: &str| find::id(tree, page, name);
    let mut it = Items {
        selection: f("Selection"),
        highlight: f("Highlight"),
        ..Default::default()
    };
    state.hide_modal_groups(tree, page);
    for h in [it.selection, it.highlight].into_iter().flatten() {
        state.set_visible(h, false);
    }
    // Click-capture layers and the right-click group: not drawn (ours).
    it.hidden.extend(
        ["Capture mouse", "Group RClick back"]
            .iter()
            .filter_map(|n| f(n)),
    );
    // Stations column.
    if let Some(col) = find::node(tree, page, "Group shortcuts") {
        for (n, id, name) in find::children(tree, col) {
            if tree.layout.items[n].kind != opensh_formats::menu::ItemKind::Button {
                continue;
            }
            let h = match Station::from_button(&name) {
                Some(s) => {
                    it.station_buttons.push((id, s));
                    Hot::Station(s)
                }
                None => Hot::Shortcut(find::name(tree, n).trim_start_matches('&').to_string()),
            };
            hot.insert(id, h);
        }
    }
    // Order rows: the groups under `Group orders`.
    if let Some(g) = find::node(tree, page, "Group orders") {
        for (n, id, _) in find::children(tree, g) {
            it.popups.push(id);
            for (c, cid, _) in find::children(tree, n) {
                bind_menu_button(tree, page, c, cid, hot, &mut it.hidden);
                bind_supply_report(tree, c, cid, hot);
            }
        }
    }
    // Officers and their category rows.
    if let Some(g) = find::node(tree, page, "Group officers") {
        for (n, id, _) in find::children(tree, g) {
            let raw = find::name(tree, n);
            let Some(o) = Officer::from_button(raw) else {
                continue;
            };
            if !raw.starts_with("&>") {
                continue;
            }
            let menu = find::node(tree, page, raw.trim_start_matches("&>").trim());
            if let Some(m) = menu {
                for (c, cid, _) in find::children(tree, m) {
                    bind_menu_button(tree, page, c, cid, hot, &mut it.hidden);
                }
            }
            hot.insert(id, Hot::Officer(o));
            it.officers
                .push((o, id, menu.map(|m| tree.layout.items[m].id)));
        }
    }
    let title = find::path(tree, page, &["Title", "Title"]);
    it.title = title.map(|n| tree.layout.items[n].id);
    it.title_group = title
        .and_then(|n| tree.nodes[n].parent)
        .filter(|&g| g != page)
        .map(|g| tree.layout.items[g].id);
    // Messages.
    if let Some(g) = find::node(tree, page, "Group messages") {
        it.messages = find::node(tree, g, "Messages");
        it.msg_slider = find::id(tree, g, "MsgSlider");
        if let Some(u) = find::id(tree, g, "UpBtnSlider") {
            hot.insert(u, Hot::LogScroll(-1));
        }
        if let Some(d) = find::id(tree, g, "DownBtnSlider") {
            hot.insert(d, Hot::LogScroll(1));
        }
    }
    // Quick controls.
    // OAE has two groups of that name: a slide-out compass panel first, then the quick
    // controls (the one with the readouts).
    let feedback = tree
        .subtree(page)
        .into_iter()
        .filter(|&n| find::name(tree, n).eq_ignore_ascii_case("Group feedback"))
        .min_by_key(|&n| find::node(tree, n, "Knots val").is_none());
    if let Some(fb) = feedback {
        // GWX nests big compass dials (640x640, `Group feedback`, `Large Compass`) in the
        // strip's group, far above it: overlays the strip opens on demand (Likely), hidden
        // by default.
        if let Some(strip) = tree.nodes[fb].rect {
            for &c in &tree.nodes[fb].children {
                if tree.layout.items[c].kind == opensh_formats::menu::ItemKind::Group
                    && let Some(r) = tree.nodes[c].rect
                    && r.w >= 400.0
                    && r.h >= 400.0
                    && r.bottom() < strip.y
                {
                    it.hidden.push(tree.layout.items[c].id);
                }
            }
        }
        let t = |n: &str| find::id(tree, fb, n);
        it.knots = t("Knots val");
        it.degrees = t("Degrees");
        it.side = t("Side");
        it.meters = t("Meters val");
        it.x_green = t("X times val green");
        it.x_red = t("X times val red");
        it.hour = t("Time hour");
        it.minute = t("Time min");
        for (name, h) in [
            ("Plus", Hot::Cmd(HudCommand::TimeCompression(1))),
            ("Minus", Hot::Cmd(HudCommand::TimeCompression(-1))),
            ("Pause", Hot::Cmd(HudCommand::TogglePause)),
        ] {
            if let Some(id) = t(name) {
                hot.insert(id, h);
            }
        }
        // Instrument pairs: dial groups of the quick controls that share a place; the
        // first of each pair is the observed default (telegraph, compass, fine depth).
        let group_of = |kind: DialKind, deep: Option<bool>| {
            dials
                .iter()
                .filter(|d| d.kind == kind)
                .filter(|d| deep.is_none_or(|deep| (d.def.values.1 > 100.0) == deep))
                .filter_map(|d| d.group)
                .find(|&g| tree.nodes[g].root == page && is_under(tree, g, fb))
                .map(|g| tree.layout.items[g].id)
        };
        it.pairs = [
            (
                group_of(DialKind::Throttle, None),
                group_of(DialKind::Speed, None),
            ),
            (
                group_of(DialKind::Compass, None),
                group_of(DialKind::Rudder, None),
            ),
            (
                group_of(DialKind::Depth, Some(false)),
                group_of(DialKind::Depth, Some(true)),
            ),
        ];
        // Only groups that share a place alternate: GWX puts the rudder dial beside the
        // compass (its own place in the strip, both shown in the owner's side-by-side
        // screenshot with GWX, 2026-12-12).
        for pair in &mut it.pairs {
            if let (Some(a), Some(b)) = *pair
                && !same_place(tree, a, b)
            {
                *pair = (None, None);
            }
        }
        for (_, id, name) in find::children(tree, fb) {
            if !name.starts_with("toggle") {
                continue;
            }
            let i = if name.contains("throttle") {
                0
            } else if name.contains("heading") {
                1
            } else if name.contains("depth") {
                2
            } else {
                continue;
            };
            hot.insert(id, Hot::Toggle(i));
        }
    }
    // Silent running sign, stealth meter (GWX moves both into `Group messages` and renames
    // the bar group).
    let bar = find::node(tree, page, "Group msg top bar").unwrap_or(page);
    {
        it.silent = ["Sillent running", "Silent running"]
            .iter()
            .find_map(|n| find::id(tree, bar, n));
        let meter = find::node(tree, bar, "Stealthmeter");
        // The mods' visibility report: levels named `Fog_*` (OAE adds `;` to the names).
        let fog_name = |n: &str| n.split(';').next().unwrap_or(n).trim().to_string();
        if let Some(s) = meter {
            for (_, id, name) in find::children(tree, s) {
                let slot = match fog_name(&name).as_str() {
                    "fog_none" => 0,
                    "fog_light" => 1,
                    "fog_medium" => 2,
                    "fog_medium_high_winds" => 3,
                    "fog_heavy" => 4,
                    _ => continue,
                };
                it.fog[slot] = Some(id);
            }
        }
        if let Some(s) = meter.filter(|_| it.fog.iter().all(Option::is_none)) {
            // Levels named by the minutes to detection (`3 min - highest` ..
            // `1000 min - lowest`): loudest first. Without numbers (OAE renames them):
            // file order.
            let mut levels: Vec<(Option<u32>, ItemId)> = find::children(tree, s)
                .into_iter()
                .filter(|c| c.2 != "contour")
                .map(|c| {
                    (
                        c.2.split_whitespace().next().and_then(|w| w.parse().ok()),
                        c.1,
                    )
                })
                .collect();
            if levels.iter().all(|l| l.0.is_some()) {
                levels.sort_by_key(|l| l.0);
            }
            it.stealth = levels.into_iter().map(|l| l.1).collect();
        }
    }
    it.strip = [
        "Group messages",
        "Group msg top bar",
        "Group officers",
        "Group feedback",
        "Group orders",
    ]
    .iter()
    .filter_map(|n| f(n))
    .chain(feedback.map(|n| tree.layout.items[n].id))
    .collect();
    it
}

/// True if the groups `a` and `b` overlap by more than half of the smaller one's width
/// (an instrument pair drawn in one place).
fn same_place(tree: &crate::tree::UiTree, a: ItemId, b: ItemId) -> bool {
    let rect = |id| tree.node(id).and_then(|n| tree.nodes[n].rect);
    let (Some(ra), Some(rb)) = (rect(a), rect(b)) else {
        return true;
    };
    let overlap = ra.right().min(rb.right()) - ra.x.max(rb.x);
    overlap > 0.5 * ra.w.min(rb.w)
}

/// The visibility report's level for a visibility (metres; unknown: no fog). Bounds
/// between the ranges GWX's strings 5014–5017 name (no fog; haze 10–14 km; medium fog
/// 5–7 km; heavy fog 1.5–2.5 km), split halfway (ours). The high-winds variant (same text
/// in both mods) is not chosen. Levels: 0 no fog, 1 haze, 2 medium, 3 medium with high
/// winds, 4 heavy.
pub fn fog_level(visibility: Option<f32>) -> usize {
    match visibility {
        None => 0,
        Some(v) if v >= 14_000.0 => 0,
        Some(v) if v >= 8_500.0 => 1,
        Some(v) if v >= 3_750.0 => 2,
        Some(_) => 4,
    }
}

fn is_under(tree: &crate::tree::UiTree, mut n: NodeIndex, ancestor: NodeIndex) -> bool {
    while let Some(p) = tree.nodes[n].parent {
        if p == ancestor {
            return true;
        }
        n = p;
    }
    false
}

/// The chief engineer's supply questions (*data*: his menu strings 2819 "Fuel Level", 2821
/// "CO2 Level", 2822 "Compressed Air Level"): the report row's dials carry them as
/// tooltips (stock and OAE `CE Report dials`); a click on one is the order of that name.
const SUPPLY_REPORTS: [(u32, &str); 3] = [
    (2819, "Fuel Level"),
    (2821, "CO2 Level"),
    (2822, "Compressed Air Level"),
];

/// Binds an order row's item with a [`SUPPLY_REPORTS`] tooltip as that order.
fn bind_supply_report(
    tree: &crate::tree::UiTree,
    n: NodeIndex,
    id: ItemId,
    hot: &mut HashMap<ItemId, Hot>,
) {
    let tip = tree.layout.items[n].tooltip_text;
    if let Some((_, order)) = SUPPLY_REPORTS.iter().find(|(t, _)| Some(*t) == tip) {
        hot.entry(id)
            .or_insert_with(|| Hot::Order((*order).to_string()));
    }
}

/// A button of an officer's category row or of an order row: `&>X` opens the order row
/// `X` (or a page), `&X` is an order; unused entries (transparent, or opening a row the
/// layout lacks) are hidden.
fn bind_menu_button(
    tree: &crate::tree::UiTree,
    page: NodeIndex,
    n: NodeIndex,
    id: ItemId,
    hot: &mut HashMap<ItemId, Hot>,
    hidden: &mut Vec<ItemId>,
) {
    if tree.layout.items[n].kind != opensh_formats::menu::ItemKind::Button {
        return;
    }
    let raw = find::name(tree, n);
    if find::transparent(tree, n) {
        hidden.push(id);
        return;
    }
    let Some(rest) = raw.strip_prefix('&') else {
        // Not an order (stock: none besides the transparent ones).
        return;
    };
    if let Some(target) = rest.strip_prefix('>') {
        let target = target.trim();
        if target.to_ascii_lowercase().starts_with("page ") {
            hot.insert(id, Hot::Order(format!(">{target}")));
        } else if let Some(g) = find::node(tree, page, target) {
            hot.insert(id, Hot::Submenu(tree.layout.items[g].id));
        } else {
            hidden.push(id);
        }
    } else {
        hot.insert(id, Hot::Order(rest.trim().to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_line_without_role() {
        let l = |role: &str| LogLine {
            time: (9, 5),
            role: role.into(),
            text: "Ship|spotted".into(),
        };
        assert_eq!(log_line(&l("WO")), "09:05  WO:  Ship spotted");
        assert_eq!(log_line(&l("")), "09:05  Ship spotted");
    }

    #[test]
    fn fog_levels_follow_visibility() {
        assert_eq!(fog_level(None), 0);
        assert_eq!(fog_level(Some(20_000.0)), 0);
        assert_eq!(fog_level(Some(12_000.0)), 1);
        assert_eq!(fog_level(Some(6_000.0)), 2);
        assert_eq!(fog_level(Some(2_000.0)), 4);
    }

    #[test]
    fn telegraph_round_trip() {
        for t in Telegraph::ALL {
            assert_eq!(telegraph_at(telegraph_value(t)), t);
        }
        assert_eq!(telegraph_at(0.0), Telegraph::FullAstern);
        assert_eq!(telegraph_at(10.0), Telegraph::Flank);
    }

    #[test]
    fn logarithmic_range_face() {
        let def = crate::dials::DialDef {
            name: "Sol_Range".into(),
            kind: 26,
            command: "Set_TDC_target_range".into(),
            dial: ItemId(1),
            needle: ItemId(2),
            new_needle: None,
            angles: (0.0, 330.0),
            values: (300.0, 10_000.0),
            drag: true,
            relative: true,
            circular: true,
            logarithmic: Some(30.0),
        };
        let d = BoundDial {
            def,
            kind: DialKind::Range,
            group: None,
            needle_rect: None,
            group_rect: None,
        };
        // 1000 m sits a third of the way round (ln 3.33 / ln 33.3).
        let t = (to_face(&d, 1000.0) - 300.0) / 9700.0;
        assert!((t - 0.3434).abs() < 1e-3, "{t}");
        for v in [300.0, 1000.0, 2500.0, 10_000.0] {
            assert!((from_face(&d, to_face(&d, v)) - v).abs() < 0.5, "{v}");
        }
        let linear = BoundDial {
            def: crate::dials::DialDef {
                logarithmic: None,
                ..d.def.clone()
            },
            ..d
        };
        assert_eq!(to_face(&linear, 1000.0), 1000.0);
        assert_eq!(DialKind::of(20), DialKind::StraightRun);
        assert_eq!(DialKind::of(23), DialKind::PatternAngle);
    }

    #[test]
    fn angles() {
        assert_eq!(angle_diff(10.0, 350.0), 20.0);
        assert_eq!(angle_diff(350.0, 10.0), -20.0);
    }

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
        assert_eq!(
            Officer::from_button("&>Helmsman orders"),
            Some(Officer::ChiefEngineer)
        );
    }
}
