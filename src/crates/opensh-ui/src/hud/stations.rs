//! The station pages under the HUD: which layout pages a
//! station shows and how their items follow the [`HudModel`]. Bound by item names, which
//! the mods keep.
//!
//! | Station | Pages (bottom to top) |
//! |---------|------------------------|
//! | attack / observation periscope | `Page attack periscope` / `Page obs periscope` |
//! | UZO, binoculars | `Page UZO`, `Page binocular` |
//! | navigation map | `Page navigation map` (the game draws the chart beneath) |
//! | attack map | `Page attack map`, `Page TDC` |
//! | crew, orders, log, radio messages | `Page barracks`, `Page mission order`, `Page captain log`, `Page radio messages` |
//! | deck gun, flak | `Page deckgun`; `Page 20mm gun` or `Page 37mm gun` by the flak gun |
//! | command room, bridge, radio room, free camera | none: the 3D view with the HUD |
//!
//! The recognition manual (`Page recognition manual`) opens over the optics.

use std::collections::HashMap;

use opensh_formats::menu::ItemId;

use super::model::{GunPanel, HudCommand, HudModel, PageCommand, Station, TubeLamp};
use super::pages::{CaptainLog, Crew, Radio};
use super::{Hot, PageState, find};
use crate::Ui;
use crate::draw::DrawCmd;
use crate::format::{Arg, format};
use crate::state::UiState;
use crate::tree::{NodeIndex, Rect, UiTree};

mod gun;
mod optic;
mod target_mark;
mod tdc;
mod uzo;

pub(crate) use gun::*;
pub(crate) use optic::*;
pub(crate) use tdc::*;
pub(crate) use uzo::*;

/// The layout pages of a station, bottom to top.
pub fn page_names(station: Station) -> &'static [&'static str] {
    match station {
        Station::AttackPeriscope => &["Page attack periscope"],
        // GWX renames the page (same id 0x2B, `notes/formats/menu-ini/README.md`).
        Station::ObsPeriscope => &["Page obs periscope", "Page night periscope"],
        Station::Uzo => &["Page UZO"],
        Station::Binoculars => &["Page binocular"],
        Station::NavigationMap => &["Page navigation map"],
        Station::AttackMap => &["Page attack map", "Page TDC"],
        Station::Crew => &["Page barracks"],
        Station::MissionOrders => &["Page mission order"],
        Station::CaptainsLog => &["Page captain log"],
        Station::RadioMessages => &["Page radio messages"],
        Station::DeckGun => &["Page deckgun"],
        Station::FlakGun => &["Page 20mm gun", "Page 37mm gun"],
        Station::CommandRoom | Station::Bridge | Station::RadioRoom | Station::FreeCamera => &[],
    }
}

/// Stations whose screen has no bottom strip (observed: the mission orders show only the
/// stations column and the title).
pub fn without_strip(station: Station) -> bool {
    matches!(station, Station::MissionOrders)
}

/// Where the 3D view shows through a station page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewArea {
    /// Screen rectangle of the opening (pixels of the last draw).
    pub rect: Rect,
    /// The opening is a circle inscribed in `rect` (periscopes); else the whole rectangle
    /// (UZO lens pair, binoculars).
    pub circular: bool,
    /// Radius (screen pixels) of the circle the optic's field fills: half the opening's
    /// height, or half its width for a round lens cut flat at the top and bottom (the
    /// mods' observation periscopes, whose reticle marks fit the width).
    pub field: f32,
}

/// One station's pages and bound items.
#[derive(Debug, Default)]
pub(crate) struct StationView {
    pub pages: Vec<NodeIndex>,
    optic: Option<Optic>,
    uzo: Option<UzoPage>,
    /// The stock periscope pages' engine-drawn reticle.
    scope_reticle: Option<super::scope::ScopeReticle>,
    /// The optic page's bearing strip (`Compass`) when the UZO's own look does not draw it.
    bearing_strip: Option<ItemId>,
    /// A periscope's or the UZO's page: it shows the locked target's mark.
    marks_target: bool,
    guns: Vec<GunPage>,
    tdc: Option<Tdc>,
    attack_map: Option<AttackMap>,
    pub nav: Option<NavMap>,
    orders: Option<Orders>,
    log: Option<CaptainLog>,
    pub radio: Option<Radio>,
    pub crew: Option<Crew>,
    /// The damage overlays on the crew page.
    pub(crate) damage: Option<super::damage::DamagePage>,
    /// Orders page: the briefing tab is shown (else the orders).
    pub briefing_tab: bool,
    pub briefing_button: Option<ItemId>,
    pub orders_button: Option<ItemId>,
    /// The optic page's stopwatch items ([`super::Hud::bind_stopwatch_items`]).
    stopwatch: Vec<ItemId>,
}

impl StationView {
    pub fn bind(ui: &Ui, station: Station, hot: &mut HashMap<ItemId, Hot>) -> StationView {
        let tree = &ui.tree;
        let mut v = StationView {
            pages: page_names(station)
                .iter()
                .filter_map(|p| {
                    let n = tree.find_page(p);
                    if n.is_none() {
                        tracing::debug!(page = p, "hud: station page missing");
                    }
                    n
                })
                .collect(),
            ..Default::default()
        };
        for &p in &v.pages.clone() {
            let name = find::plain(find::name(tree, p));
            match name.as_str() {
                "page attack periscope"
                | "page obs periscope"
                | "page night periscope"
                | "page uzo"
                | "page binocular" => {
                    v.optic = Some(Optic::bind(&ui.vfs, tree, p, hot));
                    v.marks_target = name != "page binocular";
                    if name == "page uzo" {
                        v.uzo = UzoPage::bind(tree, p);
                    }
                    v.scope_reticle = super::scope::ScopeReticle::bind(tree, p);
                    // Every set's optic pages carry a `Compass` strip (stock, OAE, GWX);
                    // the stock UZO draws its own (black, faded), the others scroll it
                    // in the layout's colour.
                    if v.uzo.is_none() {
                        v.bearing_strip = find::id(tree, p, "Compass");
                    }
                }
                "page tdc" => v.tdc = Some(Tdc::bind(tree, p, hot)),
                "page deckgun" | "page 37mm gun" | "page 20mm gun" => {
                    v.guns.push(GunPage::bind(tree, p, &name, hot));
                }
                "page attack map" => v.attack_map = Some(AttackMap::bind(tree, p, hot)),
                "page navigation map" => {
                    map_buttons(tree, p, hot);
                    let night = find::children(tree, p)
                        .into_iter()
                        .find(|c| c.2.ends_with("night filter"));
                    let canvas = tree.canvas(p);
                    let table = find::children(tree, p).into_iter().find(|&(n, _, _)| {
                        tree.nodes[n].rect.is_some_and(|r| {
                            r.w >= canvas.width * 0.9
                                && r.y > canvas.height * 0.75
                                && r.h < canvas.height * 0.25
                        })
                    });
                    let multiply = night.as_ref().and_then(|c| multiply_filter(ui, c.0));
                    v.nav = Some(NavMap {
                        multiply,
                        night: night.as_ref().map(|c| c.1),
                        chart: night.map(|c| c.0),
                        table: table.map(|c| c.0),
                        tools: find::node(tree, p, "Buttons")
                            .map(|b| {
                                find::children(tree, b)
                                    .into_iter()
                                    .filter(|&(n, _, _)| {
                                        matches!(
                                            tree.layout.items[n].kind,
                                            opensh_formats::menu::ItemKind::Button
                                                | opensh_formats::menu::ItemKind::CheckBox
                                        )
                                    })
                                    .map(|c| c.0)
                                    .collect()
                            })
                            .unwrap_or_default(),
                    });
                }
                "page captain log" => v.log = Some(CaptainLog::bind(tree, p, hot)),
                "page radio messages" => v.radio = Some(Radio::bind(tree, p, hot)),
                "page barracks" => {
                    v.crew = Some(Crew::bind(ui, p));
                    v.damage = Some(super::damage::DamagePage::bind(ui, p, hot));
                }
                "page mission order" => {
                    v.orders = Some(Orders {
                        briefing: find::id(tree, p, "Briefing text"),
                        orders: find::id(tree, p, "Orders text"),
                        states: find::id(tree, p, "Orders State text"),
                    });
                    v.briefing_button = find::id(tree, p, "Briefing");
                    v.orders_button = find::id(tree, p, "Orders");
                    for b in [v.briefing_button, v.orders_button].into_iter().flatten() {
                        hot.insert(b, Hot::OrdersTab(Some(b) == v.briefing_button));
                    }
                }
                _ => {}
            }
        }
        v
    }

    /// The attack map's target symbol (`Target`), if the station has the page.
    pub(crate) fn attack_target_item(&self) -> Option<ItemId> {
        self.attack_map.as_ref().and_then(|a| a.target)
    }

    pub fn update(&self, ui: &Ui, state: &mut UiState, model: &HudModel, ps: &PageState) {
        if let Some(o) = &self.optic {
            o.update(ui, state, model, ps);
        }
        // A stopwatch item shows its second frame while the stopwatch runs.
        for &id in &self.stopwatch {
            state.set_value(id, usize::from(model.stopwatch_running));
        }
        for g in &self.guns {
            g.update(state, model.gun.as_ref());
        }
        if let Some(l) = &self.log {
            l.update(ui, state, model, ps.log_entry);
        }
        if let Some(r) = &self.radio {
            r.update(state, model, ps.radio_open);
        }
        if let Some(c) = &self.crew {
            c.update(
                ui,
                state,
                model,
                ps.crew_highlight,
                ps.crew_info,
                ps.crew_selected,
            );
            c.update_men(ui, state, model, ps.crew_man);
        }
        // After the crew page, which hides the overlays' templates.
        if let Some(d) = &self.damage {
            let desc = self.crew.as_ref().and_then(|c| c.description_place());
            d.update(ui, state, model, desc, ps.damage_sel);
        }
        if let Some(t) = &self.tdc {
            t.update(state, model, ps.pattern_dials);
        }
        if let Some(a) = &self.attack_map {
            a.update(ui, state, model);
        }
        if let Some(n) = &self.nav
            && let Some(f) = n.night
        {
            // A filter the map multiplies in is not drawn on the page.
            state.set_visible(f, model.night && n.multiply.is_none());
        }
        if let Some(o) = &self.orders {
            let orders = model.orders.clone().unwrap_or_default();
            let show = |state: &mut UiState, id: Option<ItemId>, on: bool, text: String| {
                if let Some(id) = id {
                    state.set_visible(id, on);
                    state.set_text(id, text);
                }
            };
            show(
                state,
                o.briefing,
                self.briefing_tab,
                orders.briefing.clone(),
            );
            show(
                state,
                o.orders,
                !self.briefing_tab,
                orders.objectives.join("||"),
            );
            show(
                state,
                o.states,
                !self.briefing_tab,
                orders.states.join("||"),
            );
        }
    }

    /// What the engine draws over the layout: the UZO's reticle, bearing strip and lock
    /// mark; the stock periscope pages' reticle; the other optic pages' bearing strips
    /// scrolled to the look; the gun pages' loading bar, counts and the deck gun's aim mark
    /// (`marks`: the engine-drawn reticle parts the data set shows; `screen`: the screen's
    /// size).
    pub fn engine_overlay(
        &self,
        ui: &mut Ui,
        placed: &[crate::state::Placed],
        model: &HudModel,
        marks: super::engine_reticle::EngineReticle,
        screen: (f32, f32),
        out: &mut Vec<DrawCmd>,
    ) {
        if let Some(u) = &self.uzo {
            u.overlay(ui, placed, model, marks, out);
        }
        if let Some(r) = &self.scope_reticle {
            let cover = self.optic.as_ref().and_then(|o| o.scope_cover.as_ref());
            r.overlay(ui, placed, cover, marks, out);
        }
        if let (Some(id), Some(look)) = (self.bearing_strip, model.optic_look) {
            scroll_bearing_strip(ui, placed, id, look, StripInk::Layout, out);
        }
        if let (Some(mark), true) = (model.target_mark, self.marks_target)
            && let Some(area) = self.view_area(ui, placed)
        {
            let scale = placed.last().map_or(1.0, |p| p.scale);
            target_mark::draw(mark, &area, scale, out);
        }
        let Some(gun) = model.gun.as_ref() else {
            return;
        };
        if gun.aim_mark && !gun.sight {
            aim_mark(screen.0, screen.1, out);
        }
        for g in &self.guns {
            g.overlay(ui, placed, gun, out);
        }
    }

    /// The captain's log text item.
    pub fn captains_text(&self) -> Option<NodeIndex> {
        self.log.as_ref()?.text
    }

    /// The captain's log entry edit box.
    pub fn captains_edit(&self) -> Option<ItemId> {
        self.log.as_ref()?.edit
    }

    /// The opening of an optics page from the last draw's placed items.
    pub fn view_area(&self, ui: &Ui, placed: &[crate::state::Placed]) -> Option<ViewArea> {
        let o = self.optic.as_ref()?;
        let rect_of = |id: ItemId| {
            placed
                .iter()
                .rev()
                .find(|p| ui.tree.layout.items[p.node].id == id)
                .map(|p| p.rect)
        };
        if let Some(r) = o.viewport.and_then(rect_of) {
            return Some(ViewArea {
                rect: r,
                circular: false,
                field: r.h / 2.0,
            });
        }
        // The page's own extent: the background, else the union of what was drawn.
        let page = o.hole.and_then(|h| rect_of(h.0));
        let inside = |r: Rect| {
            r.w > 0.0
                && r.h > 0.0
                && page.is_none_or(|p| {
                    r.x >= p.x - 1.0
                        && r.y >= p.y - 1.0
                        && r.right() <= p.right() + 1.0
                        && r.bottom() <= p.bottom() + 1.0
                })
        };
        // Stock: the surround pieces (the mods keep the groups off-canvas, unused).
        let [l, r, t, b] = o.edges.map(|e| e.and_then(rect_of));
        if let (Some(l), Some(r), Some(t), Some(b)) = (l, r, t, b) {
            let rect = Rect::new(l.right(), t.bottom(), r.x - l.right(), b.y - t.bottom());
            if inside(rect) {
                let field = if o.circular {
                    rect.w.min(rect.h)
                } else {
                    rect.h
                } / 2.0;
                return Some(ViewArea {
                    rect,
                    circular: o.circular,
                    field,
                });
            }
        }
        if let (Some((_, h)), Some(p)) = (o.hole, page) {
            let f = h.rect;
            let rect = Rect::new(p.x + f.x * p.w, p.y + f.y * p.h, f.w * p.w, f.h * p.h);
            let field = match h.shape {
                HoleShape::Round => rect.w.min(rect.h),
                HoleShape::FlatCut => rect.w,
                HoleShape::Other => rect.h,
            } / 2.0;
            return Some(ViewArea {
                rect,
                circular: h.shape == HoleShape::Round,
                field,
            });
        }
        o.reticle.and_then(rect_of).map(|rect| ViewArea {
            rect,
            circular: true,
            field: rect.w.min(rect.h) / 2.0,
        })
    }
}

impl super::Hud {
    /// The engine-drawn reticle parts the data set shows on the optic pages (profile
    /// `[OPTICS] EngineReticle`): the centre lines (`centre`), the rulers and their ticks
    /// (`graduations`) of the stock periscope and UZO pages' reticle and the UZO's lock
    /// mark (`lock`). The layout pages draw no stadimeter line or bearing scale of the
    /// engine's, so those parts change nothing here. Default: every part.
    pub fn set_engine_reticle(&mut self, marks: super::engine_reticle::EngineReticle) {
        self.engine_reticle = marks;
    }

    /// Binds the data set's stopwatch items (profile `[OPTICS] StopwatchItem`): each id
    /// that names an item of an optic station's page works the chronometer's stopwatch as
    /// a click on its face does ([`PageCommand::Chronometer`]: start, stop, reset) and shows
    /// its second frame while the stopwatch runs. Ids on no optic page are skipped with a
    /// warning. Returns how many were bound.
    pub fn bind_stopwatch_items(&mut self, ui: &Ui, ids: &[ItemId]) -> usize {
        let tree = &ui.tree;
        let mut bound = 0;
        for &id in ids {
            let view = tree.node(id).and_then(|_| {
                self.stations.values_mut().find(|v| {
                    v.optic.is_some()
                        && v.pages
                            .iter()
                            .any(|&p| tree.layout.items[p].id.page() == id.page())
                })
            });
            let Some(view) = view else {
                tracing::warn!("hud: stopwatch item {:#010X} is on no optic page", id.0);
                continue;
            };
            if !view.stopwatch.contains(&id) {
                view.stopwatch.push(id);
            }
            self.hot.insert(id, Hot::Page(PageCommand::Chronometer));
            bound += 1;
        }
        bound
    }
}

/// A tint that draws nothing (the item stays placed).
const CLEAR: [u8; 4] = [0, 0, 0, 0];

/// The see-through hole of a frame picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Hole {
    /// Its box, as a fraction of the item.
    rect: Rect,
    shape: HoleShape,
}

/// The outline of a frame picture's hole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HoleShape {
    /// A circle (its box about square).
    Round,
    /// A circle cut flat at the top and bottom: its box is wider than tall and its top and
    /// bottom rows are long chords about the middle (OAE's and GWX's observation
    /// periscopes). The circle's diameter is the box's width.
    FlatCut,
    /// Anything else (two lenses side by side, a rectangle).
    Other,
}

/// The largest see-through region of an item's first material, as a fraction of the item,
/// and its shape ([`hole_in`]). Measured once per picture, crop and item size: the result is
/// kept for the process ([`HOLES`], keyed by the file on disk, so each data set its own).
fn hole_of(vfs: &opensh_vfs::Vfs, tree: &UiTree, node: NodeIndex) -> Option<Hole> {
    let mat = tree.layout.items[node].materials.first()?.as_ref()?;
    let path = opensh_vfs::normalise(crate::assets::material_file(&mat.path));
    let crop = mat
        .crop
        .map_or((0.0, 0.0, 1.0, 1.0), |c| (c[0], c[1], c[2], c[3]));
    let item = tree.nodes[node].rect.map(|r| (r.w, r.h));
    let key = vfs.entry(&path).map(|e| HoleKey {
        file: e.real.clone(),
        size: e.size,
        crop: [crop.0, crop.1, crop.2, crop.3].map(f32::to_bits),
        item: item.map(|(w, h)| [w.to_bits(), h.to_bits()]),
    });
    let cached = |k: &HoleKey| {
        HOLES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .and_then(|m| m.get(k).copied())
    };
    if let Some(hole) = key.as_ref().and_then(cached) {
        return hole;
    }
    let hole = vfs
        .read(&path)
        .ok()
        .and_then(|bytes| opensh_formats::tga::decode(&bytes).ok())
        .and_then(|img| hole_in(&img.rgba, img.width, img.height, crop, item));
    if let Some(k) = key {
        let mut holes = HOLES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let map = holes.get_or_insert_with(HashMap::new);
        // A handful of frame pictures per data set; a full cache starts again.
        if map.len() >= HOLE_CACHE_LIMIT {
            map.clear();
        }
        map.insert(k, hole);
    }
    hole
}

/// A frame picture measured by [`hole_of`]: the file on disk (with its size), the crop and
/// the item's size (the shape depends on how the picture is stretched).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct HoleKey {
    file: std::path::PathBuf,
    size: u64,
    crop: [u32; 4],
    item: Option<[u32; 2]>,
}

/// The frame pictures' holes measured so far (bind time only; never on a frame's path).
static HOLES: std::sync::Mutex<Option<HashMap<HoleKey, Option<Hole>>>> =
    std::sync::Mutex::new(None);

/// Most pictures [`HOLES`] keeps (each a few dozen bytes; the three sets' optic frames
/// are about a dozen).
const HOLE_CACHE_LIMIT: usize = 256;

/// The largest see-through region (alpha below 192: GWX tints its periscope lens with a
/// half-transparent dark glass, alpha 129) of an RGBA picture `width` × `height`, within
/// `crop` (u, v, w, h as fractions of the picture), as a fraction of the crop, and its shape
/// ([`HoleShape`]); `item` is the item's size on its canvas (the crop's size if unknown).
/// Found on a coarse grid (4 texels), so good to a few pixels. This is how an optic page
/// without a lens item gets its opening: from its frame picture's alpha.
fn hole_in(
    rgba: &[u8],
    width: u32,
    height: u32,
    crop: (f32, f32, f32, f32),
    item: Option<(f32, f32)>,
) -> Option<Hole> {
    let (tw, th) = (width as f32, height as f32);
    let (u, v, w, h) = crop;
    let (x0, y0, cw, ch) = (u * tw, v * th, (w * tw).abs(), (h * th).abs());
    const STEP: f32 = 4.0;
    let (gw, gh) = ((cw / STEP) as usize, (ch / STEP) as usize);
    if gw < 4 || gh < 4 || width == 0 || height == 0 {
        return None;
    }
    let clear: Vec<bool> = (0..gw * gh)
        .map(|i| {
            let x = (x0 + (i % gw) as f32 * STEP) as usize;
            let y = (y0 + (i / gw) as f32 * STEP) as usize;
            let k = (y.min(height as usize - 1) * width as usize + x.min(width as usize - 1)) * 4;
            rgba.get(k + 3).is_some_and(|&a| a < 192)
        })
        .collect();
    // The region of each cell (`usize::MAX`: not clear or not reached yet).
    let mut region = vec![usize::MAX; gw * gh];
    let mut best: Option<(usize, usize, [usize; 4])> = None;
    for start in 0..gw * gh {
        if !clear[start] || region[start] != usize::MAX {
            continue;
        }
        region[start] = start;
        let (mut count, mut bb) = (0, [gw, gh, 0, 0]);
        let mut stack = vec![start];
        while let Some(i) = stack.pop() {
            let (x, y) = (i % gw, i / gw);
            count += 1;
            bb = [bb[0].min(x), bb[1].min(y), bb[2].max(x), bb[3].max(y)];
            let mut push = |j: usize| {
                if clear[j] && region[j] == usize::MAX {
                    region[j] = start;
                    stack.push(j);
                }
            };
            if x > 0 {
                push(i - 1);
            }
            if x + 1 < gw {
                push(i + 1);
            }
            if y > 0 {
                push(i - gw);
            }
            if y + 1 < gh {
                push(i + gw);
            }
        }
        if best.is_none_or(|b| count > b.0) {
            best = Some((count, start, bb));
        }
    }
    let (count, label, [bx0, by0, bx1, by1]) = best?;
    let (bw, bh) = (bx1 - bx0 + 1, by1 - by0 + 1);
    // Too small to be the lens (stray clear texels).
    if count * 20 < gw * gh {
        return None;
    }
    let fill = count as f32 / (bw * bh) as f32;
    // A circle's box is square on the canvas (the art may be stretched); the binoculars'
    // two lenses side by side are not one circle.
    let (iw, ih) = item.unwrap_or((cw, ch));
    let square = (bw as f32 / gw as f32 * iw) / (bh as f32 / gh as f32 * ih).max(1.0);
    // A flat cut: the top and bottom rows of the hole are each one long chord centred in
    // the box (thin reticle lines aside); two lenses side by side leave two short runs.
    let chord = |y: usize| {
        let cells: Vec<usize> = (bx0..=bx1)
            .filter(|&x| region[y * gw + x] == label)
            .collect();
        let (Some(&a), Some(&b)) = (cells.first(), cells.last()) else {
            return false;
        };
        let span = b - a + 1;
        let centred = (a + b).abs_diff(bx0 + bx1) * 10 <= bw * 2;
        span * 10 >= bw * 3 && cells.len() * 10 >= span * 8 && centred
    };
    let shape = if fill < 0.86 && (0.85..1.0 / 0.85).contains(&square) {
        HoleShape::Round
    } else if square >= 1.0 / 0.85 && chord(by0) && chord(by1) {
        HoleShape::FlatCut
    } else {
        HoleShape::Other
    };
    Some(Hole {
        rect: Rect::new(
            bx0 as f32 / gw as f32,
            by0 as f32 / gh as f32,
            bw as f32 / gw as f32,
            bh as f32 / gh as f32,
        ),
        shape,
    })
}

#[cfg(test)]
mod tests;
