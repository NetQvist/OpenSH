//! The crew and damage screen (`Page barracks` in its in-game use): the compartment boxes
//! laid out for a crew model, the men's figures and portrait seats, the description panel
//! and the hull block. The binding is in `bind`.

mod bind;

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
    /// The model compartment shown by box `c` (index into [`CrewModel::compartments`]).
    fn model_of(crew: &CrewModel, c: &Compartment) -> Option<usize> {
        crew.compartments
            .iter()
            .position(|m| m.name.trim().eq_ignore_ascii_case(&c.name))
    }

    /// Where each box goes for `crew` (`None`: the boat has no such compartment or the
    /// layout no frame). The layout lays the boxes out for a boat without a stern torpedo
    /// room and parks the boxes the engine sizes at zero width: with a stern torpedo room
    /// the stern compartments share the lower row's left part with it in equal boxes
    /// (stern torpedo first; observed on a Type VIIC by an agent playing the original
    /// stock game); the flak and deck casing boxes are as wide as their places.
    fn boxes(&self, crew: &CrewModel) -> Vec<Option<BoxPlace>> {
        let present = |c: &Compartment| Self::model_of(crew, c);
        let mut out: Vec<Option<BoxPlace>> = self
            .compartments
            .iter()
            .map(|c| {
                let m = &crew.compartments[present(c)?];
                let (_, fr) = c.frame?;
                if fr.w >= 1.0 {
                    return Some(BoxPlace {
                        frame: fr,
                        moved: false,
                        shift: false,
                    });
                }
                if fr.h >= 100.0 {
                    // Placed with the row below.
                    return None;
                }
                let n = m.crew.len().max(m.capacity);
                Some(BoxPlace {
                    frame: Rect::new(fr.x, fr.y, GUN_BOX_MARGIN + FIGURE_STEP * n as f32, fr.h),
                    moved: true,
                    shift: false,
                })
            })
            .collect();
        if let Some(spans) = ROW_SPANS.get(crew.boat_type) {
            self.row_spans(crew, spans, &mut out);
            return out;
        }
        let find = |text: u32| self.compartments.iter().position(|c| c.text == text);
        let (Some(st), Some(cmd)) = (find(STERN_TORPEDO), find(COMMAND_ROOM)) else {
            return out;
        };
        let c = &self.compartments[st];
        let (Some(_), Some((_, fr))) = (present(c), c.frame) else {
            return out;
        };
        let Some(end) = out[cmd].map(|b| b.frame.x - BOX_GAP) else {
            return out;
        };
        let mut share: Vec<usize> = STERN_SHARE
            .iter()
            .filter_map(|&t| find(t))
            .filter(|&i| out[i].is_some_and(|b| !b.moved))
            .collect();
        let Some(row) = share.first().and_then(|&i| out[i]).map(|b| b.frame) else {
            return out;
        };
        share.sort_by(|&a, &b| {
            let x = |i: usize| out[i].map_or(0.0, |b| b.frame.x);
            x(a).total_cmp(&x(b))
        });
        share.insert(0, st);
        let k = share.len() as f32;
        let w = (end - fr.x - BOX_GAP * (k - 1.0)) / k;
        for (j, &i) in share.iter().enumerate() {
            out[i] = Some(BoxPlace {
                frame: Rect::new(fr.x + j as f32 * (w + BOX_GAP), row.y, w, row.h),
                moved: true,
                shift: false,
            });
        }
        out
    }

    /// Lays the lower row out as `spans` gives (title string, x, width) for the boat's
    /// type: a box with a leader seat and its figures in rows is as tall as its rows need
    /// (the layout's short or tall box), the command room and the radio room keep their
    /// height and move their own places with them.
    fn row_spans(&self, crew: &CrewModel, spans: &[(u32, f32, f32)], out: &mut [Option<BoxPlace>]) {
        let row: Vec<Rect> = self
            .compartments
            .iter()
            .filter_map(|c| c.frame.map(|f| f.1))
            .filter(|f| f.w >= 1.0 && f.h >= 100.0)
            .collect();
        let Some(top) = row.iter().map(|f| f.y).min_by(f32::total_cmp) else {
            return;
        };
        let short = row.iter().map(|f| f.h).fold(f32::MAX, f32::min);
        let tall = row.iter().map(|f| f.h).fold(0.0, f32::max);
        for (i, c) in self.compartments.iter().enumerate() {
            let Some(&(_, x, w)) = spans.iter().find(|s| s.0 == c.text) else {
                // A lower-row box the type does not show.
                if c.frame.is_some_and(|f| f.1.h >= 100.0) {
                    out[i] = None;
                }
                continue;
            };
            let Some(m) = Self::model_of(crew, c).map(|k| &crew.compartments[k]) else {
                continue;
            };
            let Some((_, fr)) = c.frame else { continue };
            let shift = c.leader.is_none() || c.seats.len() > 1;
            let h = if shift && fr.w >= 1.0 {
                fr.h
            } else {
                let places = m.crew.len().max(m.capacity).saturating_sub(c.seats.len());
                let flow = self.flow_positions(w, places, c.leader.is_some());
                let needed = flow.iter().map(|p| p.1).fold(0.0, f32::max);
                if flow.is_empty() || needed + FIGURE.1 <= short {
                    short
                } else {
                    tall
                }
            };
            let frame = Rect::new(x, top, w, h);
            let same = fr.w >= 1.0
                && (frame.x - fr.x).abs() < 0.5
                && (frame.w - fr.w).abs() < 0.5
                && (frame.h - fr.h).abs() < 0.5;
            out[i] = Some(BoxPlace {
                frame,
                moved: !same,
                shift: shift && !same,
            });
        }
    }

    /// Where `n` figures go in a box `w` wide (offsets from its top left): in rows, the
    /// first right of the leader seat (`leader`), wrapping at the box's right edge, by the
    /// layout's grid ([`Grid`]; without one the fixed steps).
    fn flow_positions(&self, w: f32, n: usize, leader: bool) -> Vec<(f32, f32)> {
        let (first, rest, step, rows) = match (&self.grid, leader) {
            (Some(g), true) => (g.first, g.rest, g.step, g.rows.clone()),
            _ if leader => (9.0 + 34.0, 9.0, FIGURE_STEP, vec![8.0]),
            _ => (GUN_BOX_INSET, GUN_BOX_INSET, FIGURE_STEP, vec![8.0]),
        };
        let pitch = rows
            .windows(2)
            .last()
            .map_or(FIGURE.1 + 4.0, |p| p[1] - p[0]);
        let row_top = |k: usize| {
            rows.get(k)
                .copied()
                .unwrap_or_else(|| rows[rows.len() - 1] + pitch * (k + 1 - rows.len()) as f32)
        };
        let mut out = Vec::with_capacity(n);
        let (mut x, mut k) = (first, 0);
        while out.len() < n {
            if x + FIGURE.0 > w {
                if x <= rest {
                    break;
                }
                k += 1;
                x = rest;
                continue;
            }
            out.push((x, row_top(k)));
            x += step;
        }
        out
    }

    /// Where every figure of the page goes for `crew`: the layout's places of a box (men
    /// first, then empty places up to the box's capacity) or, for boxes the engine places
    /// and boxes without places, figures in rows from the leader's seat on (the box's own
    /// places first, then the parked pool, then places other boxes leave unused).
    fn slots(&self, crew: &CrewModel) -> Vec<Slot> {
        let boxes = self.boxes(crew);
        let mut out = Vec::new();
        let mut flow = Vec::new();
        let mut used: Vec<ItemId> = Vec::new();
        for (c, b) in self.compartments.iter().zip(&boxes) {
            let (Some(mi), Some(b)) = (Self::model_of(crew, c), b) else {
                continue;
            };
            let m = &crew.compartments[mi];
            // The seats take the officers (without `officers`: the officer looks first,
            // then anyone), the small places the rest up to the box's capacity less the
            // seats (observed: a leader seat or the officers' posts and small places).
            let mut order: Vec<usize> = (0..m.crew.len()).collect();
            let seats_him = |k: usize| match m.officers.get(k) {
                Some(&o) => o,
                None if m.officers.is_empty() => is_officer(m.crew[k]),
                None => false,
            };
            order.sort_by_key(|&k| !seats_him(k));
            // Only officers sit in the seats; a room without one shows the empty seat
            // (observed: the working rooms' leader seats empty, the petty officers among
            // the figures).
            let seated = if m.officers.is_empty() {
                order.len()
            } else {
                order.iter().take_while(|&&k| seats_him(k)).count()
            }
            .min(c.seats.len());
            for (&seat, &k) in c.seats.iter().zip(&order[..seated]) {
                out.push(Slot {
                    item: seat,
                    compartment: mi,
                    man: Some(k),
                    rect: None,
                    seat: true,
                });
            }
            let mut rest: Vec<usize> = order[seated..].to_vec();
            rest.sort_unstable();
            let places = m.capacity.saturating_sub(c.seats.len());
            let count = rest.len().max(places);
            let men: Vec<Option<usize>> = (0..count).map(|j| rest.get(j).copied()).collect();
            if !c.places.is_empty() && (!b.moved || b.shift) {
                let from = c.frame.map(|f| f.1);
                for ((&p, &man), &r) in c.places.iter().zip(&men).zip(&c.place_rects) {
                    used.push(p);
                    out.push(Slot {
                        item: p,
                        compartment: mi,
                        man,
                        rect: from.filter(|_| b.shift).map(|f| map_into(r, f, b.frame)),
                        seat: false,
                    });
                }
                continue;
            }
            flow.push((c, mi, b.frame, men));
        }
        let mut spare: Vec<ItemId> = self
            .figures
            .iter()
            .copied()
            .chain(
                self.compartments
                    .iter()
                    .flat_map(|c| c.places.iter().copied())
                    .filter(|p| !used.contains(p)),
            )
            .collect();
        for (c, mi, fr, men) in flow {
            // Figures in rows from the leader's seat on, inside the box (the engine
            // places them at run time).
            let at = self.flow_positions(fr.w, men.len(), c.leader.is_some());
            for (man, (dx, dy)) in men.into_iter().zip(at) {
                let own = c.places.iter().position(|p| spare.contains(p));
                let Some(f) = own
                    .map(|i| c.places[i])
                    .or_else(|| (!spare.is_empty()).then(|| spare[0]))
                else {
                    break;
                };
                spare.retain(|&s| s != f);
                out.push(Slot {
                    item: f,
                    compartment: mi,
                    man,
                    rect: Some(Rect::new(fr.x + dx, fr.y + dy, FIGURE.0, FIGURE.1)),
                    seat: false,
                });
            }
        }
        out
    }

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

    /// Moves a box's title, icon, bar, frame and leader seat where [`Crew::boxes`]
    /// puts it (back to the layout when it is not moved) and stretches the frame's dark
    /// swatch over it (the layout's `No stretch` frames are 2x2 texels; observed: dark
    /// boxes).
    fn place_box(&self, state: &mut UiState, c: &Compartment, b: Option<BoxPlace>) {
        let mut items: Vec<ItemId> = vec![c.title.0];
        items.extend(c.icon.map(|i| i.0));
        items.extend(c.bar.map(|i| i.0));
        items.extend(c.frame.map(|i| i.0));
        items.extend(c.leader.map(|i| i.0));
        items.extend(c.seats.iter().copied());
        items.extend(c.inner.iter().map(|i| i.0));
        for i in items {
            state.set_canvas_rect(i, None);
        }
        let Some((fid, fr)) = c.frame else { return };
        state.set_image(fid, c.frame_image.clone());
        let Some(b) = b.filter(|b| b.moved) else {
            return;
        };
        let to = b.frame;
        state.set_canvas_rect(fid, Some(to));
        // A box the layout parks off the page takes its offsets from a placed box of
        // the row (the diesel engines' first); a laid-out box moves sideways.
        let reference = if fr.w >= 1.0 {
            Some((
                fr,
                c.title.1,
                c.icon.map(|i| i.1),
                c.bar.map(|i| i.1),
                c.leader.map(|i| i.1),
            ))
        } else {
            self.compartments
                .iter()
                .filter(|o| STERN_SHARE.contains(&o.text))
                .find_map(|o| {
                    let (_, of) = o.frame.filter(|f| f.1.w >= 1.0 && f.1.h >= 100.0)?;
                    Some((
                        of,
                        o.title.1,
                        o.icon.map(|i| i.1),
                        o.bar.map(|i| i.1),
                        o.leader.map(|i| i.1),
                    ))
                })
        };
        let moved =
            |r: Rect, from: Rect| Rect::new(to.x + r.x - from.x, to.y + r.y - from.y, r.w, r.h);
        match reference {
            // A gun box: its title and icon stay; the bar runs over the box.
            _ if fr.h < 100.0 => {
                if let Some((bar, r)) = c.bar {
                    let h = if r.h >= 1.0 { r.h } else { BAR_HEIGHT };
                    state.set_canvas_rect(bar, Some(Rect::new(to.x, r.y, to.w, h)));
                }
            }
            Some((rf, title, icon, bar, leader)) => {
                state.set_canvas_rect(
                    c.title.0,
                    Some(Rect::new(
                        to.x + title.x - rf.x,
                        to.y + title.y - rf.y,
                        c.title.1.w,
                        c.title.1.h,
                    )),
                );
                if let (Some((id, own)), Some(r)) = (c.icon, icon) {
                    state.set_canvas_rect(
                        id,
                        Some(Rect::new(
                            to.x + r.x - rf.x,
                            to.y + r.y - rf.y,
                            own.w,
                            own.h,
                        )),
                    );
                }
                if let (Some((id, _)), Some(r)) = (c.bar, bar) {
                    let r = moved(r, rf);
                    state.set_canvas_rect(id, Some(Rect::new(to.x, r.y, to.w, r.h)));
                }
                if let (Some((id, own)), Some(r)) = (c.leader, leader) {
                    state.set_canvas_rect(
                        id,
                        Some(Rect::new(
                            to.x + r.x - rf.x,
                            to.y + r.y - rf.y,
                            own.w,
                            own.h,
                        )),
                    );
                }
            }
            None => {}
        }
        // A laid-out box's seats and other items move into the new box.
        if fr.w >= 1.0 && fr.h >= 100.0 {
            for (&seat, &r) in c.seats.iter().zip(&c.seat_rects) {
                state.set_canvas_rect(seat, Some(map_into(r, fr, to)));
            }
            for &(id, r) in &c.inner {
                state.set_canvas_rect(id, Some(map_into(r, fr, to)));
            }
        }
    }

    /// The fitted tower and its guns over the cutaway (observed on the eight stock boats'
    /// crew screens: the tower and the guns of the boat's fit): the pictures of the tower's
    /// `conning_barracks_<i>.cfg` (`[CT]`, the guns' positions), as the dockyard draws them.
    fn show_tower(&self, ui: &Ui, state: &mut UiState, crew: &CrewModel) {
        use crate::screens::career_desk::{gun_pictures, tower_picture_in};
        let key = (crew.tower, crew.guns.clone());
        let mut cache = self.tower_cache.borrow_mut();
        if cache.as_ref().is_none_or(|c| c.0 != key) {
            // Read once per fit (the files are not read every frame).
            let tower = crew.tower.and_then(|t| tower_picture_in(&ui.vfs, t));
            let guns = gun_pictures(&ui.vfs, crew.tower, &crew.guns);
            let pictures = std::iter::once(tower)
                .chain(guns.into_iter().map(|g| g.1))
                .collect();
            *cache = Some((key, pictures));
        }
        let pictures = cache.as_ref().map_or(&[][..], |c| &c.1[..]);
        // The files' positions are y-up on the 768-high canvas; a mod's page on a taller
        // canvas keeps them y-up (as `Tree::set_canvas` moves its items).
        let dy = self
            .tower_items
            .first()
            .and_then(|&id| ui.tree.node(id))
            .map_or(0.0, |n| {
                ui.tree.canvas(n).height - crate::tree::Canvas::STOCK.height
            });
        let mut items = self.tower_items.iter();
        for (pic, &id) in pictures.iter().cloned().zip(items.by_ref()) {
            state.set_visible(id, pic.is_some());
            if let Some((path, crop, mut rect)) = pic {
                rect.y += dy;
                state.set_image(id, Some(path));
                state.set_image_crop(id, Some(crop));
                state.set_canvas_rect(id, Some(rect));
            }
        }
        for &id in items {
            state.set_visible(id, false);
        }
    }

    /// Shows the crew at sea; `highlight` is the man under the pointer or being dragged
    /// ((compartment, man) as [`Crew::man_at`] gives).
    pub fn update(
        &self,
        ui: &Ui,
        state: &mut UiState,
        model: &HudModel,
        highlight: Option<(usize, usize)>,
        info: Option<usize>,
    ) {
        let Some(crew) = model.crew.as_ref() else {
            return;
        };
        self.show(ui, state, crew, highlight, info, true);
        let surfaced = !model
            .unavailable
            .contains(&crate::hud::model::Station::Bridge);
        self.show_presets(state, surfaced);
    }

    /// The six squares at sea: the arrangements of the other state (surfaced or dived)
    /// disabled, the rest in their normal or, under the pointer, hover look (the layout's
    /// material slot by [`crate::state::ButtonLook`]). A click on an enabled one rearranges
    /// the crew ([`Hud::crew_preset_press`](crate::hud::Hud)).
    fn show_presets(&self, state: &mut UiState, surfaced: bool) {
        for &(id, tip) in &self.presets {
            state.set_visible(id, true);
            state.set_enabled(id, Self::preset_enabled(tip, surfaced));
            state.set_value(id, state.button_look(id).slots()[0]);
        }
    }

    /// The portrait seats shown for `crew`: (seat item, model compartment, man).
    pub fn seats(&self, crew: &CrewModel) -> Vec<(ItemId, usize, usize)> {
        self.slots(crew)
            .into_iter()
            .filter(|s| s.seat)
            .filter_map(|s| Some((s.item, s.compartment, s.man?)))
            .collect()
    }

    /// Shows `crew` on the page: at sea ([`Crew::update`]) the base's items are hidden and
    /// the panel below the row describes compartment `info`; in base (the barracks,
    /// `screens::career_desk`) the base's items stay and the panel is left alone.
    pub fn show(
        &self,
        ui: &Ui,
        state: &mut UiState,
        crew: &CrewModel,
        highlight: Option<(usize, usize)>,
        info: Option<usize>,
        at_sea: bool,
    ) {
        for &h in &self.hidden {
            state.set_visible(h, false);
        }
        // In base the squares are not shown (observed on the barracks page).
        for &(id, _) in &self.presets {
            state.set_visible(id, at_sea);
        }
        self.show_tower(ui, state, crew);
        let lit = seat_highlight(ui);
        if at_sea {
            for &h in &self.base_only {
                state.set_visible(h, false);
            }
        }
        // The panel below the row: the title and description (strings 180.., in the
        // titles' order 245..) of the compartment last under the pointer.
        if let Some((d, r)) = self.description.filter(|_| at_sea) {
            let shown = info.and_then(|k| {
                self.compartments
                    .iter()
                    .find(|c| Self::model_of(crew, c) == Some(k))
            });
            state.set_visible(d, shown.is_some());
            if let Some(c) = shown {
                state.set_canvas_rect(d, Some(r));
                let text = ui.strings.get(c.text - DESCRIPTION_OFFSET).unwrap_or("");
                state.set_text(
                    d,
                    format!("{}||{}", ui.menu_string(c.text), text.trim_end()),
                );
            }
        }
        // The layout's `No stretch` dark swatches are 2x2 texels: stretched over their
        // items (observed: dark boxes and panels).
        for (id, path) in &self.swatches {
            state.set_image(*id, Some(path.clone()));
        }
        let boxes = self.boxes(crew);
        for (c, b) in self.compartments.iter().zip(&boxes) {
            let m = Self::model_of(crew, c).map(|i| &crew.compartments[i]);
            let shown = m.is_some() && b.is_some();
            for &i in &c.items {
                state.set_visible(i, shown);
            }
            // A compartment the boat lists without places: its title and icon alone.
            if !shown
                && crew
                    .labels
                    .iter()
                    .any(|l| l.trim().eq_ignore_ascii_case(&c.name))
            {
                state.set_visible(c.title.0, true);
                if let Some((icon, _)) = c.icon {
                    state.set_visible(icon, true);
                }
            }
            if let Some((bar, _)) = c.bar {
                state.set_visible(bar, shown);
                state.set_slider(bar, m.map_or(0.0, |m| m.efficiency));
            }
            for &p in &c.places {
                state.set_visible(p, false);
            }
            self.place_box(state, c, *b);
        }
        for &f in &self.figures {
            state.set_visible(f, false);
        }
        for &s in self.compartments.iter().flat_map(|c| &c.seats) {
            state.set_tint(s, None);
            if at_sea {
                state.set_image(s, None);
                state.set_image_crop(s, None);
            }
        }
        for slot in self.slots(crew) {
            let m = &crew.compartments[slot.compartment];
            if slot.seat && at_sea {
                // At sea the man's portrait: a cell of the data's portrait strips, lit
                // under the pointer, framed red when wounded, all red when dead.
                let k = slot.man.unwrap_or(0);
                let look = m.crew.get(k).copied().unwrap_or(LOOK_EMPTY);
                let id = m.members.get(k).map_or(k, |&i| usize::from(i));
                let cell = if m.dead.get(k).copied().unwrap_or(false) {
                    SEAT_CELL_DEAD
                } else if look < LOOK_EMPTY && look & LOOK_WOUNDED != 0 {
                    SEAT_CELL_WOUNDED
                } else {
                    0
                } + usize::from(highlight == Some((slot.compartment, k)));
                state.set_image(slot.item, Some(seat_portrait(id, is_officer(look))));
                state.set_image_crop(slot.item, Some(seat_cell(cell)));
                continue;
            }
            if slot.seat {
                // The seat's silhouette stays; the man under the pointer lights it, a dead
                // one shows red.
                let k = slot.man.unwrap_or(0);
                let tint = if highlight == Some((slot.compartment, k)) {
                    Some(lit)
                } else if m.dead.get(k).copied().unwrap_or(false) {
                    Some(SEAT_DEAD)
                } else {
                    None
                };
                state.set_tint(slot.item, tint);
                continue;
            }
            let look = match slot.man {
                Some(k) => {
                    let lit = highlight == Some((slot.compartment, k));
                    m.crew[k] + if lit { LOOK_HIGHLIGHT } else { 0 }
                }
                None => LOOK_EMPTY,
            };
            state.set_visible(slot.item, true);
            state.set_value(slot.item, look);
            state.set_canvas_rect(slot.item, slot.rect);
            // His qualification badge at his feet (hidden with the page's badges above).
            let badge = slot
                .man
                .and_then(|k| m.badges.get(k).copied().flatten())
                .zip(self.badges.iter().find(|b| b.0 == slot.item).map(|b| b.1));
            if let Some((cell, b)) = badge {
                state.set_visible(b, true);
                state.set_value(b, cell);
                state.set_canvas_rect(
                    b,
                    slot.rect.map(|r| {
                        Rect::new(
                            r.x + BADGE_OFFSET.0,
                            r.y + BADGE_OFFSET.1,
                            BADGE_SIZE,
                            BADGE_SIZE,
                        )
                    }),
                );
            }
        }
        if let Some(i) = self.info {
            // At sea the boat line alone (observed `U-99 TypeVIIC`, no date).
            let text = if at_sea {
                crew.boat.clone()
            } else {
                format!("{}|{}", crew.date, crew.boat)
            };
            state.set_text(i, text);
        }
        if let Some(h) = self.hull {
            let pct = format!("{:.0}", crew.hull_integrity.clamp(0.0, 1.0) * 100.0);
            let s = ui.menu_string(589);
            state.set_text(h, s.replacen("%s", &pct, 1));
            let band = self
                .ring
                .map(|_| (0, hull_ring_colour(crew.hull_integrity)));
            state.set_text_highlight(h, band);
        }
        if let Some(c) = self.cutaway {
            state.set_value(c, crew.boat_type);
        }
    }
}
