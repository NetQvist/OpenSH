//! The crew and damage screen (`Page barracks` in its in-game use): the compartment boxes
//! laid out for a crew model, the men's figures and portrait seats, the description panel
//! and the hull block. The binding is in `bind`.

mod bind;
mod layout;
mod placing;

use opensh_formats::menu::ItemId;

use crate::Ui;
use crate::hud::model::{CrewModel, HudModel, LOOK_EMPTY, LOOK_HIGHLIGHT, LOOK_WOUNDED};
use crate::state::UiState;
use crate::tree::Rect;

/// Title string id minus description string id (245 `bridge` → 180 "When surfaced, the
/// watch crew ..."; `notes/content/rules/crew.md`).
const DESCRIPTION_OFFSET: u32 = 65;

/// The description text's left margin in its panel (canvas px; observed 10).
const DESCRIPTION_INSET: f32 = 10.0;

/// One compartment box of the crew screen.
#[derive(Debug, Clone)]
struct Compartment {
    /// Name (the check box's string, lower case).
    name: String,
    /// The title's string (245 `bridge` .. 256 `damage control team`).
    text: u32,
    /// Title check box, its icon, frame and leader seat (shown with the box).
    items: Vec<ItemId>,
    /// The title, icon, bar and leader seat with their layout rects (canvas).
    title: (ItemId, Rect),
    icon: Option<(ItemId, Rect)>,
    bar: Option<(ItemId, Rect)>,
    /// The box frame (canvas rect) the figures stand in; zero wide where the engine
    /// sizes the box (flak, deck casing, stern torpedo).
    frame: Option<(ItemId, Rect)>,
    /// The frame's picture (a dark swatch, stretched over the box).
    frame_image: Option<String>,
    /// The leader's portrait slot.
    leader: Option<(ItemId, Rect)>,
    /// Every portrait seat of the box, left to right (the leader's; the command room's
    /// CE, NO and WP posts).
    seats: Vec<ItemId>,
    /// The seats' layout rects (canvas), as [`Compartment::seats`].
    seat_rects: Vec<Rect>,
    /// The places the layout lays out in the box (crew figures), in reading order.
    places: Vec<ItemId>,
    /// The places' layout rects (canvas), as [`Compartment::places`].
    place_rects: Vec<Rect>,
    /// The box's other items with their layout rects (labels, icons).
    inner: Vec<(ItemId, Rect)>,
}

/// The figure grid of a lower-row box the engine sizes (canvas px from the box's top left,
/// read from the layout's places: `bind::grid`).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Grid {
    /// The first row's first place (right of the leader seat).
    first: f32,
    /// The later rows' first place.
    rest: f32,
    /// Step between places in a row.
    step: f32,
    /// The rows' tops.
    rows: Vec<f32>,
}

/// Where a compartment box goes for a crew model (canvas).
#[derive(Debug, Clone, Copy, PartialEq)]
struct BoxPlace {
    /// The box.
    frame: Rect,
    /// Placed by the engine (the layout's own places do not fit): its items move with
    /// it and its figures flow in rows.
    moved: bool,
    /// Moved with the layout's own places kept, moved with the box (the command room's
    /// posts, the radio room's operators).
    shift: bool,
}

/// The lower row's boxes per boat type (0 Type II, 1 VII, 2 IX; by title string: canvas x
/// and width), as on the original's crew screens of the eight stock boats (the observer,
/// 2026-12-15: IIA and IID alike, VIIB and VIIC, IXB, IXC and IXD2). Not in the data: the
/// layout holds one arrangement, the Type XXI's (type 3 keeps it). The boxes' heights
/// follow the rows their places need ([`Crew::boxes`]).
const ROW_SPANS: [&[(u32, f32, f32)]; 3] = [
    &[
        (249, 181.0, 97.0),
        (248, 280.0, 97.0),
        (252, 379.0, 97.0),
        (247, 478.0, 124.0),
        (246, 604.0, 80.0),
        (251, 686.0, 169.0),
        (250, 857.0, 133.0),
    ],
    &[
        (253, 56.0, 113.0),
        (249, 171.0, 111.0),
        (248, 284.0, 113.0),
        (252, 399.0, 113.0),
        (247, 514.0, 124.0),
        (246, 640.0, 80.0),
        (251, 722.0, 133.0),
        (250, 857.0, 133.0),
    ],
    &[
        (253, 55.0, 113.0),
        (249, 170.0, 109.0),
        (248, 281.0, 111.0),
        (252, 394.0, 147.0),
        (247, 543.0, 114.0),
        (246, 659.0, 61.0),
        (251, 722.0, 133.0),
        (250, 857.0, 133.0),
    ],
];
/// The fit (tower, guns) and its pictures (`Crew::show_tower`).
type TowerCache = (
    (Option<u32>, Vec<(String, u32)>),
    Vec<Option<crate::screens::career_desk::TowerPicture>>,
);

/// Margin kept between a moved item and its box's right edge (canvas px; the layout's
/// command-room posts end 6 px inside).
const BOX_INNER_MARGIN: f32 = 6.0;

/// Title strings of the stern compartments sharing the lower row's left part with the
/// stern torpedo room (diesel, electric, stern quarters), of the stern torpedo room and of
/// the command room that ends the share.
const STERN_SHARE: [u32; 3] = [248, 249, 252];
const STERN_TORPEDO: u32 = 253;
const COMMAND_ROOM: u32 = 247;
/// Gap between boxes in a row (canvas px; the layout's boxes are 2 px apart).
const BOX_GAP: f32 = 2.0;
/// Width of a box the engine sizes by its places (flak, deck casing): margin plus one
/// figure step per place (observed on the original's crew page, an agent playing the
/// original stock game: flak 1 place 40 px, deck casing 3 places 80 px; Likely).
const GUN_BOX_MARGIN: f32 = 20.0;
/// First figure's offset in a box without a leader seat (observed 8 px).
const GUN_BOX_INSET: f32 = 8.0;
/// Tints of an occupied seat: the man under the pointer (the layout's highlighted state
/// colour, `CmdStatesColors`' fourth; this for a layout without it, stock's value) and a
/// dead man (ours).
const SEAT_HIGHLIGHT: [u8; 4] = [0xFF, 0xEE, 0xAA, 0xFF];
/// The highlighted state colour of the layout (`CmdStatesColors`, the fourth).
fn seat_highlight(ui: &Ui) -> [u8; 4] {
    ui.tree
        .layout
        .cmd_states_colors
        .map_or(SEAT_HIGHLIGHT, |c| c[3].to_bytes())
}
const SEAT_DEAD: [u8; 4] = [0xFF, 0x50, 0x50, 0xFF];

/// The seat portraits (`Menu/Data/ofaces/Off0<a><b>_0`, 256 × 64): 32 × 40 cells, read from
/// the pictures (Likely): 0 the man, +1 lit (light frame), 2 framed red (wounded), 4 all
/// red (dead), 6 a blue frame (unused here).
const SEAT_CELL_SIZE: (f32, f32) = (32.0 / 256.0, 40.0 / 64.0);
const SEAT_CELL_WOUNDED: usize = 2;
const SEAT_CELL_DEAD: usize = 4;

/// The portrait strip of a man at sea: one of the data's twelve faces (`a` 1..3 the face,
/// `b` 1..4: brown or blue jacket, without or with the peaked cap; read from the pictures).
/// The simulation's men carry no looks, so the face follows the man's number and officers
/// wear the cap (*our choice*).
fn seat_portrait(man: usize, officer: bool) -> String {
    let face = man % 3 + 1;
    let kind = 1 + usize::from(officer) + 2 * ((man / 3) % 2);
    format!("{}_0.tga", crate::assets::officer_face_stem(face, kind))
}

/// Every strip [`seat_portrait`] can name (the twelve faces), for preloading.
pub(crate) fn seat_portrait_paths() -> Vec<String> {
    (1..=3)
        .flat_map(|face| (1..=4).map(move |kind| (face, kind)))
        .map(|(face, kind)| format!("{}_0.tga", crate::assets::officer_face_stem(face, kind)))
        .collect()
}

/// The crop of seat-portrait cell `cell` (fractions of the strip).
fn seat_cell(cell: usize) -> [f32; 4] {
    let (w, h) = SEAT_CELL_SIZE;
    [cell as f32 * w, 0.0, w, h]
}

/// Whether a figure look is an officer's (the sheet's officer cells: 0, 1, 4, 5, 8, 9).
fn is_officer(look: usize) -> bool {
    look < LOOK_EMPTY && look & 2 == 0
}

/// Item rect `r` of a box laid out at `from`, moved into the box at `to`: the same offset
/// from the top left, the horizontal offset shrunk with a narrower box and kept
/// [`BOX_INNER_MARGIN`] inside its right edge.
fn map_into(r: Rect, from: Rect, to: Rect) -> Rect {
    let scale = if to.w < from.w && from.w > 0.0 {
        to.w / from.w
    } else {
        1.0
    };
    let x = (to.x + (r.x - from.x) * scale)
        .min(to.right() - BOX_INNER_MARGIN - r.w)
        .max(to.x + 1.0);
    Rect::new(x, to.y + r.y - from.y, r.w, r.h)
}

/// Height of a progress bar the layout parks at zero size (the other bars' 8 px).
const BAR_HEIGHT: f32 = 8.0;

/// One figure place of the crew page for a crew model.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Slot {
    /// The figure item.
    item: ItemId,
    /// The model compartment (index into [`CrewModel::compartments`]).
    compartment: usize,
    /// The man (index into its crew); `None`: an empty place.
    man: Option<usize>,
    /// Where a pool figure goes (canvas); `None` for the layout's own places.
    rect: Option<Rect>,
    /// A portrait seat (the leader's, an officer's post), not a figure.
    seat: bool,
}

/// Crew figure size and spacing (canvas px; the figures are 16x40 cells of the
/// `petsea01` sheet, one sized slot in the layout).
const FIGURE: (f32, f32) = (16.0, 40.0);
/// Figure step in a row (observed 20 px on the original's crew page).
const FIGURE_STEP: f32 = 20.0;
/// A figure's badge item id is the figure's less this (`0x277…` → `0x276…`).
const BADGE_ID_STEP: u32 = 0x0010_0000;
/// Where a figure's badge sits: from the figure's top left (canvas px; the layout's pairs:
/// 8 right, 29.3..30 down, at his feet as observed) and its size.
const BADGE_OFFSET: (f32, f32) = (8.0, 29.5);
const BADGE_SIZE: f32 = 16.0;

/// The crew and damage screen (`Page barracks` in its in-game use).
#[derive(Debug, Default)]
pub(crate) struct Crew {
    compartments: Vec<Compartment>,
    figures: Vec<ItemId>,
    /// (figure, its qualification badge) for every figure item that has one.
    badges: Vec<(ItemId, ItemId)>,
    hidden: Vec<ItemId>,
    /// Items of the page's other uses (the barracks in base: enlisting, awards, crewman
    /// details), hidden at sea.
    base_only: Vec<ItemId>,
    info: Option<ItemId>,
    hull: Option<ItemId>,
    /// A layout's hull-integrity ring (GWX: a paper mask over the hull text with a ring cut
    /// out of it, item `0x…0406`); with it the hull text shows the ring's colour band
    /// ([`hull_ring_colour`]).
    ring: Option<ItemId>,
    cutaway: Option<ItemId>,
    /// The figure grid of the boxes the engine sizes (`None`: the fixed steps).
    grid: Option<Grid>,
    /// The pictures of the fitted tower and its guns (the tower first, then the gun
    /// positions in `career_desk::gun_pictures` order).
    tower_items: Vec<ItemId>,
    /// The pictures of the last fit shown (tower, guns) for [`Crew::show_tower`].
    tower_cache: std::cell::RefCell<Option<TowerCache>>,
    /// The page's dark panels (`bb00` swatches: boxes, the team's panel, the panels
    /// below the row) with their picture, stretched over the item.
    swatches: Vec<(ItemId, String)>,
    /// The panel text below the row that shows a compartment's title and description,
    /// with its rect (canvas): the panel's first scroll text, widened over the second and
    /// moved in by [`DESCRIPTION_INSET`] (*guess*, fitted to the observer's screenshots,
    /// 2026-12-13: the text starts 10 px in and wraps as there).
    description: Option<(ItemId, Rect)>,
    /// The six squares at the bottom right (`CrewIcon.tga`, four looks each) with their
    /// tooltip strings (423 Damage Control .. 428 Surface Anti-Air Cruise Mode).
    presets: Vec<(ItemId, u32)>,
}

/// The hull-integrity ring's colour (GWX's later edition, mod-pack documentation): grey
/// from 90 %, yellow from 60 %, red below. The shades are our choice.
pub fn hull_ring_colour(integrity: f32) -> [u8; 4] {
    let pct = (integrity.clamp(0.0, 1.0) * 100.0).round();
    if pct >= 90.0 {
        [170, 170, 170, 255]
    } else if pct >= 60.0 {
        [230, 200, 40, 255]
    } else {
        [210, 40, 30, 255]
    }
}

impl Crew {
    /// The man shown by item `item` (index into [`CrewModel`] compartment `.0`'s crew).
    pub fn man_at(&self, crew: &CrewModel, item: ItemId) -> Option<(usize, usize)> {
        self.slots(crew)
            .into_iter()
            .find(|s| s.item == item)
            .and_then(|s| Some((s.compartment, s.man?)))
    }

    /// The six squares at the bottom right with their tooltip strings.
    pub fn presets(&self) -> &[(ItemId, u32)] {
        &self.presets
    }

    /// Whether the square with tooltip string `tip` (423..428) is enabled: on the eight
    /// stock boats' crew screens, surfaced, the two submerged squares (424, 425) show their
    /// disabled look and the others their normal look (the observer, 2026-12-15); dived the
    /// three surfaced ones (426..428) are disabled (not observed); Damage Control always
    /// works. The same rule as `opensh_sim::crew::Arrangement::available`.
    pub fn preset_enabled(tip: u32, surfaced: bool) -> bool {
        match tip {
            424 | 425 => !surfaced,
            426..=428 => surfaced,
            _ => true,
        }
    }

    /// The items of the fitted tower's and guns' pictures.
    pub fn tower_items(&self) -> &[ItemId] {
        &self.tower_items
    }

    /// The figure item whose qualification badge is item `badge`.
    pub fn figure_of_badge(&self, badge: ItemId) -> Option<ItemId> {
        self.badges.iter().find(|b| b.1 == badge).map(|b| b.0)
    }

    /// The boxes shown for `crew`: (model compartment, frame item).
    pub fn frames(&self, crew: &CrewModel) -> Vec<(usize, ItemId)> {
        self.compartments
            .iter()
            .zip(self.boxes(crew))
            .filter_map(|(c, b)| Some((Self::model_of(crew, c)?, b.and(c.frame)?.0)))
            .collect()
    }

    /// The model compartment whose box holds item `item` (its title, bar, frame, leader
    /// seat or a figure in it).
    /// The description panel's text item.
    pub fn description(&self) -> Option<ItemId> {
        self.description.map(|d| d.0)
    }

    /// The description panel's text item with its rect (canvas), which the damage page
    /// fills with a location's parts.
    pub fn description_place(&self) -> Option<(ItemId, Rect)> {
        self.description
    }

    /// The model compartment whose title is item `item`.
    pub fn title_at(&self, crew: &CrewModel, item: ItemId) -> Option<usize> {
        let c = self.compartments.iter().find(|c| c.title.0 == item)?;
        Self::model_of(crew, c)
    }

    pub fn compartment_at(&self, crew: &CrewModel, item: ItemId) -> Option<usize> {
        if let Some(s) = self.slots(crew).into_iter().find(|s| s.item == item) {
            return Some(s.compartment);
        }
        let c = self
            .compartments
            .iter()
            .find(|c| c.items.contains(&item) || c.bar.is_some_and(|b| b.0 == item))?;
        Self::model_of(crew, c)
    }
}
