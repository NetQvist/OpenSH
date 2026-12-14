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
    /// The places the layout lays out in the box (crew figures), in reading order.
    places: Vec<ItemId>,
}

/// Where a compartment box goes for a crew model (canvas).
#[derive(Debug, Clone, Copy, PartialEq)]
struct BoxPlace {
    /// The box.
    frame: Rect,
    /// Placed by the engine (the layout's own places do not fit): its items move with
    /// it and its figures flow in rows.
    moved: bool,
}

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
    /// The page's dark panels (`bb00` swatches: boxes, the team's panel, the panels
    /// below the row) with their picture, stretched over the item.
    swatches: Vec<(ItemId, String)>,
    /// The panel text below the row that shows a compartment's title and description,
    /// with its rect (canvas): the panel's first scroll text, widened over the second and
    /// moved in by [`DESCRIPTION_INSET`] (*guess*, fitted to the observer's screenshots,
    /// 2026-12-13: the text starts 10 px in and wraps as there).
    description: Option<(ItemId, Rect)>,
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
                })
            })
            .collect();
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
            });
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
            if !c.places.is_empty() && !b.moved {
                for (&p, &man) in c.places.iter().zip(&men) {
                    used.push(p);
                    out.push(Slot {
                        item: p,
                        compartment: mi,
                        man,
                        rect: None,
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
            let x0 = fr.x
                + if c.leader.is_some() {
                    9.0 + 34.0
                } else {
                    GUN_BOX_INSET
                };
            let first = if c.leader.is_some() {
                9.0
            } else {
                GUN_BOX_INSET
            };
            let (mut x, mut y) = (x0, fr.y + 8.0);
            for man in men {
                let own = c.places.iter().position(|p| spare.contains(p));
                let Some(f) = own
                    .map(|i| c.places[i])
                    .or_else(|| (!spare.is_empty()).then(|| spare[0]))
                else {
                    break;
                };
                spare.retain(|&s| s != f);
                if x + FIGURE.0 > fr.right() - 4.0 {
                    x = fr.x + first;
                    y += FIGURE.1 + 4.0;
                }
                out.push(Slot {
                    item: f,
                    compartment: mi,
                    man,
                    rect: Some(Rect::new(x, y, FIGURE.0, FIGURE.1)),
                    seat: false,
                });
                x += FIGURE_STEP;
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
