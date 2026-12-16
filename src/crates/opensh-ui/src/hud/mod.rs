//! The in-game HUD and the station pages, bound to game state (`documentation/ui/hud/README.md`,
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
//!
//! The `Hud` is one struct whose `impl` is spread over the submodules by concern:
//! [`layout`] (the HUD page: binding and the strip's items), [`dials`] (the
//! instruments and their drags), `input` (pointer and keys, clicks), `drag` (chart
//! sheets and torpedoes), `crew_page` (the crew page's men and titles), `log` (message
//! log and captain's log) and `modal` (the contact dialog and the burial question).

mod console;
mod crew_page;
pub mod damage;
mod dial_entry;
mod dials;
mod drag;
pub mod find;
pub mod help;
mod hydrophone;
mod input;
pub mod instruments;
mod layout;
mod log;
mod map_tool;
mod modal;
pub mod model;
pub(crate) mod pages;
pub(crate) mod scope;
mod shared_list;
pub mod slides;
pub mod spotting;
pub mod stations;
pub mod weapons;

use std::collections::HashMap;

use opensh_formats::menu::ItemId;

pub use map_tool::MapTool;
pub use model::{
    AttackCommand, AttackModel, AttackTarget, CompartmentModel, CrewModel, DamageClock,
    DamageCommand, DamageCompartmentModel, DamageModel, DamageSystemModel, GunPanel, HudCommand,
    HudModel, HydrophoneNotes, LogLine, Officer, OrdersModel, PageCommand, PatternModel,
    RecognitionEntry, RecognitionModel, SharedList, StadimeterModel, Station, TargetCard, TdcModel,
    TdcSetting, Telegraph, TubeLamp, TubeModel, WeaponsModel, WeaponsTube,
};
pub use model::{
    LOOK_DEAD, LOOK_EMPTY, LOOK_HIGHLIGHT, LOOK_OFFICER, LOOK_SAILOR, LOOK_WOUNDED, crew_look,
};
pub use spotting::{SpottedKind, SpottingAnswer, SpottingChoice};
pub use stations::ViewArea;

pub use dials::{DialKind, telegraph_at, telegraph_value};
pub use layout::{HIGH_WINDS, fog_level, report_level};

use crate::Ui;
use crate::draw::DrawList;
use crate::placement::Viewport;
use crate::state::{Placed, UiState};
use crate::tree::{NodeIndex, Rect};

use crew_page::CrewDrag;
use dials::{BoundDial, Drag};
use drag::{SheetDrag, WeaponDrag};
use layout::Items;
use slides::Slides;
use stations::StationView;

/// Menu strings of the side words: port, starboard (`Side` beside the rudder readout,
/// the notepad's angle on bow).
pub(crate) const PORT_STRING: u32 = 2704;
pub(crate) const STARBOARD_STRING: u32 = 2705;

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
    /// The page's night filter while it is on, when the map draws it
    /// ([`NightFilter`]); `None` by day and when the page draws it itself.
    pub night_filter: Option<NightFilter>,
}

/// A navigation map's night filter whose picture has no alpha (stock, OAE): it multiplies
/// the chart under it, which the map does on its own image (Likely: an opaque picture over
/// the whole chart can only light it; GWX's filter has alpha and the page draws it).
#[derive(Debug, Clone)]
pub struct NightFilter {
    /// The picture (decoded when the page is bound, at mission load).
    pub image: std::sync::Arc<opensh_formats::tga::Image>,
    /// Where it lies (screen pixels of the last draw).
    pub rect: Rect,
    /// The item's colour (RGBA).
    pub tint: [u8; 4],
}

impl PartialEq for NightFilter {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.image, &other.image)
            && self.rect == other.rect
            && self.tint == other.tint
    }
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
    /// Damage page: the location (crew compartment id) last clicked, whose parts the
    /// description area lists.
    pub damage_sel: Option<u8>,
    /// The periscope lever held up (1) or down (-1), or at rest (0).
    pub scope_lever: i8,
}

/// The HUD page.
pub const HUD_PAGE: &str = "Page layout";
/// The recognition manual page (over the optics).
pub const MANUAL_PAGE: &str = "Page recognition manual";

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
    /// A location's picture on the damage page: selects it (no order).
    DamageSelect(u8),
    /// The contact dialog ([`spotting`]).
    Spotting(spotting::SpottingHot),
    /// Weapons screen: a torpedo slot (opens its card).
    Weapon(weapons::WeaponGroup, u8),
    /// The periscope lever: held on its upper half it raises, on its lower half it lowers;
    /// a click does nothing ([`scope::lever_direction`]).
    ScopeLever,
    /// A gun page's range dial: a press or drag sets the range laid (`true`: flak page).
    GunRange(bool),
    /// The help page ([`help`]).
    Help(help::HelpHot),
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
    /// A typed value being entered on a TDC dial ([`dial_entry`]).
    dial_entry: Option<dial_entry::DialEntry>,
    /// The last press on a dial: (dial, [`Self::clock`]) (double clicks).
    dial_click: Option<(usize, f64)>,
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
    /// The sound station's notepad (`Page interior`).
    hydrophone_view: hydrophone::HydrophonePage,
    /// The console (`Page Console`).
    console: console::ConsolePage,
    /// The help page (`Page help`).
    help: help::HelpView,
    /// A torpedo being dragged on it.
    weapon_drag: Option<WeaponDrag>,
    /// A chart sheet or map tool being dragged (moved, its disc turned, its index slid).
    sheet_drag: Option<SheetDrag>,
    /// The nomograph's index line (the packs' map pages).
    nomograph: instruments::Nomograph,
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
    /// What the strip's readouts and message log show, to set their text only on change.
    shown: layout::Shown,
    /// The tooltip of the 3D object under the mouse (a string id; [`Hud::set_object_tooltip`]).
    object_tip: Option<u32>,
    /// The box that shows it: the one most of the HUD's buttons use (the officers' strip).
    object_tip_box: Option<ItemId>,
}

/// How long the station title stays up after a change of station (seconds). Observed in
/// the observer's screenshots of the original stock game (2026-12-11, `notes/observed/ui/hud.md`):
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
        let dials = dials::bind(ui);
        let items = match layout {
            Some(page) => layout::bind(ui, page, &dials, &mut hot, &mut state),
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
        let hydrophone_view = hydrophone::HydrophonePage::bind(tree, &mut hot);
        let console = console::ConsolePage::bind(tree);
        let help = help::HelpView::bind(tree, &mut hot);
        layout::bind_supply_gauges(tree, &mut hot);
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
            dial_entry: None,
            dial_click: None,
            weapon_drag: None,
            sheet_drag: None,
            nomograph: instruments::Nomograph::default(),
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
            hydrophone_view,
            console,
            help,
            captains_first: None,
            captains_lines: (0, 0),
            spotting,
            title_shown: None,
            title_age: 0.0,
            shown: layout::Shown::default(),
            object_tip: None,
            object_tip_box: None,
        };
        hud.items.tooltip_boxes = hud.tooltip.values().map(|v| v.0).collect();
        hud.items.tooltip_boxes.sort_by_key(|i| i.0);
        hud.items.tooltip_boxes.dedup();
        hud.object_tip_box = hud.items.tooltip_boxes.iter().copied().max_by_key(|b| {
            let users = hud.tooltip.values().filter(|v| v.0 == *b).count();
            (users, std::cmp::Reverse(b.0))
        });
        hud.clear_tooltips(ui);
        hud.update(ui, HudModel::default());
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

    /// The tooltip of the 3D object under the mouse (a clickable object of a room or the
    /// bridge; a string id of the menu text), shown in the box most of the HUD's buttons
    /// show theirs in (the strip above the officers) while no HUD button with a tooltip is
    /// hovered; `None`: none.
    pub fn set_object_tooltip(&mut self, ui: &Ui, text: Option<u32>) {
        if self.object_tip != text {
            self.object_tip = text;
            self.show_tooltip(ui);
        }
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
        if self.model.hydrophone.is_some()
            && let Some(h) = self.hydrophone_view.page
        {
            pages.push(h);
        }
        pages.extend(self.layout);
        if self.help.open
            && let Some(h) = self.help.page
        {
            pages.push(h);
        }
        if self.console.open
            && let Some(c) = self.console.page
        {
            pages.push(c);
        }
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
            .chain(self.weapons_view.page)
            .chain(self.hydrophone_view.page)
            .chain(self.help.page)
            .chain(self.console.page);
        for p in station_pages.chain(rest) {
            if !out.contains(&p) {
                out.push(p);
            }
        }
        out
    }

    /// The textures not loaded yet that the pages of `stations` show ([`Self::pages_of`],
    /// [`Ui::preload_paths`]), with the damage sprites of boat type `boat_type` when the
    /// crew page is among them (and its seat portraits, named by the man): once they are
    /// added ([`Ui::add_preloaded`]), drawing those stations loads nothing.
    pub fn preload_paths(&self, ui: &Ui, stations: &[Station], boat_type: usize) -> Vec<String> {
        let pages = self.pages_of(stations);
        let damage: Vec<_> = stations
            .iter()
            .filter_map(|s| self.stations.get(s))
            .filter_map(|v| v.damage.as_ref())
            .collect();
        // The crew page's seat portraits and the fitted tower's and guns' pictures.
        let portraits = if damage.is_empty() {
            Vec::new()
        } else {
            let mut p = pages::seat_portrait_paths();
            p.extend(crate::screens::career_desk::tower_picture_paths(&ui.vfs));
            p
        };
        let extra = damage
            .into_iter()
            .flat_map(|d| d.picture_paths(boat_type))
            .chain(portraits.iter().map(String::as_str));
        ui.preload_paths(&pages, extra)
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
    /// Also ages the station title ([`TITLE_SECONDS`]) and swings the crew page's team
    /// hammer while the team works.
    pub fn tick(&mut self, dt: f32) {
        self.clock += f64::from(dt.max(0.0));
        self.slides.tick(dt);
        self.slides.apply(&mut self.state);
        self.title_age += dt.max(0.0);
        if let Some(d) = self
            .stations
            .get(&self.model.station)
            .and_then(|v| v.damage.as_ref())
        {
            d.swing(&mut self.state, self.clock);
        }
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
                let night_filter = nav.multiply.as_ref().filter(|_| self.model.night).and_then(
                    |(image, node, tint)| {
                        Some(NightFilter {
                            image: image.clone(),
                            rect: screen(*node)?,
                            tint: *tint,
                        })
                    },
                );
                Some(MapView {
                    chart,
                    night_filter,
                    tools: nav
                        .tools
                        .iter()
                        .map(|&n| (find::name(tree, n).to_string(), drawn(n)))
                        .collect(),
                })
            }
            Station::AttackMap => Some(MapView {
                chart: placement.content,
                night_filter: None,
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

    /// Sets every item from `model` (once per frame, before [`Hud::draw`]). The model is
    /// kept as it is (no copy); its shared lists ([`SharedList`]) are laid out again only
    /// when their revision changed, readouts only when their value did.
    pub fn update(&mut self, ui: &Ui, model: HudModel) {
        let station_changed = model.station != self.model.station;
        self.model = model;
        if station_changed {
            self.popup = None;
            if self.page_state.scope_lever != 0 {
                self.commands.push(HudCommand::PeriscopeLever(0));
            }
            self.page_state = PageState::default();
            self.captains_first = None;
        }
        self.refresh(ui);
    }

    /// Sets every item again from the model of the last update (after the HUD's own state
    /// changed: a click, a dialog).
    fn refresh(&mut self, ui: &Ui) {
        // The model is taken out while the items are set (the steps borrow the HUD).
        let model = std::mem::take(&mut self.model);
        self.update_bar(ui, &model);
        self.update_readouts(ui, &model);
        // Station pages.
        if let Some(view) = self.stations.get(&model.station) {
            view.update(ui, &mut self.state, &model, &self.page_state);
        }
        if let Some(m) = &self.manual_view {
            m.update(ui, &mut self.state, &model);
        }
        self.weapons_view.update(ui, &mut self.state, &model);
        self.hydrophone_view.update(ui, &mut self.state, &model);
        self.spotting.apply(ui, &mut self.state);
        self.model = model;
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
        self.place_attack_target(ui, viewport);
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
        self.instrument_overlay(ui, &list.placed, &mut list.cmds);
        self.dial_entry_overlay(ui, &mut list.cmds);
        list
    }

    /// Puts the attack map's target symbol centred on the TDC's target (screen pixels of
    /// the model) at the layout's size; the turn is set by the page's update.
    fn place_attack_target(&mut self, ui: &Ui, viewport: Viewport) {
        let Some(view) = self.stations.get(&self.model.station) else {
            return;
        };
        let (Some(id), Some(t)) = (view.attack_target_item(), self.model.attack_target) else {
            return;
        };
        let tree = &ui.tree;
        let Some(node) = tree.node(id) else { return };
        let Some(r) = tree.nodes[node].rect else {
            return;
        };
        let mut page = node;
        while let Some(p) = tree.nodes[page].parent {
            page = p;
        }
        let placement = crate::placement::PagePlacement::new(tree, page, viewport, &HashMap::new());
        let (cx, cy) = placement.to_canvas(t.x, t.y, placement.anchor_of(tree, node));
        self.state.set_canvas_rect(
            id,
            Some(Rect::new(cx - r.w * 0.5, cy - r.h * 0.5, r.w, r.h)),
        );
    }

    /// An officer's portrait button in the bottom bar.
    pub fn officer_button(&self, officer: Officer) -> Option<ItemId> {
        self.items
            .officers
            .iter()
            .find(|e| e.0 == officer)
            .map(|e| e.1)
    }

    /// The buttons of the selected officer's category row (the layout's children of his
    /// `<officer> orders` group), empty with none selected.
    pub fn officer_orders(&self, ui: &Ui) -> Vec<ItemId> {
        let Some(menu) = self
            .officer
            .and_then(|o| self.items.officers.iter().find(|e| e.0 == o))
            .and_then(|e| e.2)
        else {
            return Vec::new();
        };
        let Some(n) = ui.tree.node(menu) else {
            return Vec::new();
        };
        find::children(&ui.tree, n)
            .into_iter()
            .map(|(_, id, _)| id)
            .collect()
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
}
