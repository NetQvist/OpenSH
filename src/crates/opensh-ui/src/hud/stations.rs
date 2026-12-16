//! The station pages under the HUD (`notes/observed/ui/stations.md`): which layout pages a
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

/// The items of an optics page (periscopes, UZO, binoculars).
#[derive(Debug, Default)]
pub(crate) struct Optic {
    cover: Option<ItemId>,
    /// The periscope pages' sliding cover ([`super::scope`]).
    scope_cover: Option<super::scope::ScopeCover>,
    /// The periscope lever's handle (frames: level, up, down).
    lever: Option<ItemId>,
    day: Option<ItemId>,
    /// The day surround's pictures on a page that draws its own frame (stock periscopes:
    /// `Black` under `Periscope.tga`; UZO: `Filter` under `uzo.tga`): kept placed for the
    /// opening but not drawn, as the observed lens rims are the frame's alone.
    veiled: Vec<ItemId>,
    night: Option<ItemId>,
    zoom: Option<ItemId>,
    notepad_modes: Vec<ItemId>,
    sol_params: Option<ItemId>,
    sheet_range: [Option<ItemId>; 5],
    sheet_aob: Option<(ItemId, Option<ItemId>)>,
    sheet_speed: [Option<ItemId>; 3],
    get_angle: Option<ItemId>,
    markers: Vec<ItemId>,
    ship: Option<ItemId>,
    range: Option<ItemId>,
    aob: Option<ItemId>,
    speed: Option<ItemId>,
    expert: Option<ItemId>,
    digits: Vec<ItemId>,
    /// The counter's last solved gyro angle (degrees), held while there is no solution.
    held_gyro: std::cell::Cell<Option<i64>>,
    /// Launched-torpedo icons top first, with their material slot.
    launched: Vec<(ItemId, usize)>,
    sub_level: Option<(ItemId, Rect)>,
    scope_level: Option<(ItemId, Rect)>,
    glass: Option<ItemId>,
    gradation: Option<(Rect, Vec<(f32, f32)>)>,
    tubes: Tubes,
    mark: Option<ItemId>,
    /// The card's tick and cross (`Accept/Reject`).
    accept: Option<ItemId>,
    reject: Option<ItemId>,
    /// Surround pieces: left, right, top, bottom (or one viewport item).
    edges: [Option<ItemId>; 4],
    viewport: Option<ItemId>,
    circular: bool,
    /// The page's full-screen `Background` and the see-through hole in its art: the mods
    /// draw the optics frame as one picture.
    hole: Option<(ItemId, Hole)>,
    /// The reticle bitmap (OAE): its square is the lens, the last fallback.
    reticle: Option<ItemId>,
}

/// Six tube lamps, each with its "selected" twin, and the row labels.
#[derive(Debug, Default)]
pub(crate) struct Tubes {
    lamps: Vec<(ItemId, Option<ItemId>)>,
    aft_label: Option<ItemId>,
}

const ROMAN: [&str; 8] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII"];

impl Tubes {
    fn bind(tree: &UiTree, under: NodeIndex, hot: &mut HashMap<ItemId, Hot>) -> Tubes {
        let mut lamps = Vec::new();
        for (i, r) in ROMAN.iter().enumerate() {
            let Some(lamp) = find::id(tree, under, &format!("Tube {r}")) else {
                break;
            };
            let sel = find::id(tree, under, &format!("Tube {r} sel"));
            hot.insert(lamp, Hot::Tube(i as u8));
            if let Some(s) = sel {
                hot.insert(s, Hot::Tube(i as u8));
            }
            lamps.push((lamp, sel));
        }
        Tubes {
            lamps,
            aft_label: find::id(tree, under, "Aft tubes label"),
        }
    }

    /// Lamp bitmap per state: the lamp sheet's three cells are grey (slot 0), red (1) and
    /// green (2) (read from the bitmap). Observed (an agent playing the original stock
    /// game, 2026-12-12): a loaded tube's lamp is green, red after firing; grey for an empty
    /// tube (a mission without torpedoes, observed 2026-12-13; `notes/observed/ui/stations.md`).
    fn update(&self, state: &mut UiState, model: &HudModel) {
        for (i, &(lamp, sel)) in self.lamps.iter().enumerate() {
            let tube = model.tubes.get(i);
            let slot = match tube.map(|t| t.lamp) {
                Some(TubeLamp::Ready) => 2,
                Some(TubeLamp::Loading) => 1,
                Some(TubeLamp::Empty) | None => 0,
            };
            // In salvo mode the rings mark the salvo's tubes, in single mode the selected tube
            // (observed by an agent playing the original stock game, 2026-12-13, the observer's
            // screenshots: white rings on the TDC page's lamps I–IV of a four-tube salvo).
            let selected = tube.is_some()
                && match model.tdc.as_ref().filter(|t| t.salvo) {
                    Some(t) => i < 16 && t.salvo_tubes & (1 << i) != 0,
                    None => model.selected_tube == i,
                };
            // The "sel" twin is a ring drawn over the lamp (observed: a yellow ring around
            // a green lamp).
            state.set_visible(lamp, tube.is_some());
            state.set_value(lamp, slot);
            if let Some(s) = sel {
                state.set_visible(s, selected);
                state.set_value(s, slot);
            }
        }
        if let Some(a) = self.aft_label {
            state.set_visible(a, model.tubes.iter().any(|t| t.stern));
        }
    }
}

/// Calibration points `(value, px above the bottom)` in a name like
/// `Gradation (4,33)(10,228)(20,412)` (the periscope depth scale).
pub(crate) fn calibration(name: &str) -> Vec<(f32, f32)> {
    name.split('(')
        .skip(1)
        .filter_map(|p| {
            let inner = p.split(')').next()?;
            let mut it = inner.split(',');
            let v = it.next()?.trim().parse().ok()?;
            let y = it.next()?.trim().parse().ok()?;
            Some((v, y))
        })
        .collect()
}

/// Piecewise linear through the points (extrapolated from the end segments).
pub(crate) fn interpolate(points: &[(f32, f32)], v: f32) -> Option<f32> {
    let n = points.len();
    if n < 2 {
        return None;
    }
    let i = points.windows(2).position(|w| v <= w[1].0).unwrap_or(n - 2);
    let ((v0, y0), (v1, y1)) = (points[i], points[i + 1]);
    if (v1 - v0).abs() < f32::EPSILON {
        return Some(y0);
    }
    Some(y0 + (v - v0) * (y1 - y0) / (v1 - v0))
}

impl Optic {
    fn bind(
        vfs: &opensh_vfs::Vfs,
        tree: &UiTree,
        page: NodeIndex,
        hot: &mut HashMap<ItemId, Hot>,
    ) -> Optic {
        let f = |name: &str| find::id(tree, page, name);
        let mut o = Optic {
            // A periscope cover group; GWX's UZO has a `Cover` picture instead (a plate on
            // its panel where the periscope pages have the lever), always shown.
            cover: find::node(tree, page, "Cover")
                .filter(|&n| tree.layout.items[n].kind == opensh_formats::menu::ItemKind::Group)
                .map(|n| tree.layout.items[n].id),
            zoom: f("Zoom"),
            expert: f("Expert targeting"),
            mark: f("Mark"),
            // Target markers (`target.tga`: a sea and an air symbol) that the engine
            // puts over the designated target; the layout parks them inside the view
            // (they showed as a stray gun-like icon on the binoculars).
            markers: ["SeaTarget", "AirTarget"]
                .iter()
                .filter_map(|n| f(n))
                .collect(),
            ..Default::default()
        };
        // Day surround (`Black`, UZO `Filter`, binocular `Bkgr`) and the night one.
        let day = ["Black", "Filter", "Bkgr"]
            .iter()
            .find_map(|n| find::node(tree, page, n));
        o.day = day.map(|n| tree.layout.items[n].id);
        // GWX calls the night lighting `DimmedLight`.
        o.night = f("RedLight").or_else(|| f("DimmedLight"));
        if let Some(d) = day {
            let edge = |names: &[&str]| names.iter().find_map(|n| find::id(tree, d, n));
            o.edges = [
                edge(&["Left", "Background left"]),
                edge(&["Right", "Background right"]),
                edge(&["Top", "Background top"]),
                edge(&["Bottom", "Background bottom"]),
            ];
            o.circular = find::node(tree, d, "TopLeft").is_some();
            // A frame picture of the page's own over the surround (`MatFlags` alpha on
            // both): the observed rim is `1 - alpha` of the frame alone (stock attack
            // periscope, `notes/observed/ui/ui-blending.md`; the UZO likewise), so the
            // surround's own soft rim would darken it a second time.
            let framed = find::children(tree, page).into_iter().any(|(n, _, name)| {
                name == "background"
                    && n != d
                    && tree.layout.items[n].materials.iter().any(Option::is_some)
            });
            if framed {
                o.veiled = find::children(tree, d)
                    .into_iter()
                    .filter(|(n, _, _)| tree.layout.items[*n].materials.iter().any(Option::is_some))
                    .map(|(_, id, _)| id)
                    .collect();
            }
        }
        o.viewport = f("Viewport");
        o.reticle = f("Reticule");
        // The mods' frame art: the page's `Background`, else the day surround itself when
        // it is a picture (OAE binoculars: `Bkgr`), else a `Background` inside it (GWX
        // binoculars: `Bkgr` group).
        let background = |n: NodeIndex| {
            find::children(tree, n)
                .into_iter()
                .find(|c| c.2 == "background")
                .map(|(n, id, _)| (n, id))
        };
        o.hole = background(page)
            .into_iter()
            .chain(day.map(|d| (d, tree.layout.items[d].id)))
            .chain(day.and_then(background))
            .find_map(|(n, id)| Some((id, hole_of(vfs, tree, n)?)));
        if let Some(sol) = find::node(tree, page, "Solution") {
            for mode in ["Range", "Angle on bow", "Speed"] {
                // The notepad's measuring sheets: direct children groups of `Solution`.
                if let Some((n, id, _)) = find::children(tree, sol)
                    .into_iter()
                    .find(|(_, _, n)| n == &mode.to_ascii_lowercase())
                {
                    o.notepad_modes.push(id);
                    let g = |name: &str| find::id(tree, n, name);
                    match mode {
                        "Range" => {
                            o.sheet_range = [
                                g("Ship val"),
                                g("Mast val"),
                                g("Angle val"),
                                g("Range val"),
                                None,
                            ];
                            o.get_angle = g("Get angle");
                            if let Some(id) = o.get_angle {
                                hot.insert(id, Hot::Page(PageCommand::Stadimeter));
                            }
                        }
                        "Angle on bow" => {
                            o.sheet_aob = g("AOB crt val").map(|n| (n, g("Angle on bow val")));
                        }
                        _ => {
                            o.sheet_speed = [g("Ship val"), g("Time val"), g("Speed val")];
                        }
                    }
                }
            }
            if let Some(params) = find::node(tree, sol, "SolParams") {
                o.sol_params = Some(tree.layout.items[params].id);
                o.ship = find::id(tree, params, "Ship val");
                o.range = find::id(tree, params, "Range val");
                o.aob = find::id(tree, params, "Angle on bow val");
                o.speed = find::id(tree, params, "Speed val");
                // The transparent buttons over the rows open the measuring sheets.
                for (i, name) in ["Range", "Angle on bow", "Speed"].iter().enumerate() {
                    if let Some((n, id, _)) = find::children(tree, params)
                        .into_iter()
                        .find(|c| c.2 == name.to_ascii_lowercase())
                        && tree.layout.items[n].kind == opensh_formats::menu::ItemKind::Button
                    {
                        hot.insert(id, Hot::Sheet(Some(i as u8)));
                    }
                }
            }
            if let Some(g) = find::node(tree, sol, "Gyroangle") {
                o.digits = (1..=3)
                    .filter_map(|i| find::id(tree, g, &format!("Digit {i}")))
                    .collect();
            }
            if let Some(a) = find::node(tree, sol, "Accept/Reject") {
                if let Some(id) = find::id(tree, a, "Accept") {
                    hot.insert(id, Hot::Notepad(true));
                    o.accept = Some(id);
                }
                if let Some(id) = find::id(tree, a, "Reject") {
                    hot.insert(id, Hot::Notepad(false));
                    o.reject = Some(id);
                }
            }
        }
        // Launched-torpedo icons, top first (the file lists `Torp6` first, at the bottom):
        // the first torpedo shows `Torp1` at the group's top, where the original showed it
        // (stock canvas 52,7; observed x 60-175, y 10-20 at 1024x768). Each shows its
        // `BmpState` material: slot 1, the whole sprite sheet 1:1 from its corner, i.e. the
        // silvery first row as observed (slot 0 crops a dark row).
        if let Some(l) = find::node(tree, page, "Launched torp") {
            let mut icons: Vec<_> = find::children(tree, l)
                .into_iter()
                .map(|(n, id, _)| {
                    let item = &tree.layout.items[n];
                    let slot = item.bmp_state.and_then(|s| usize::try_from(s).ok());
                    let slot = slot.filter(|&s| item.materials.get(s).is_some_and(Option::is_some));
                    let top = tree.nodes[n].rect.map_or(f32::MAX, |r| r.y);
                    (top, id, slot.unwrap_or(0))
                })
                .collect();
            icons.sort_by(|a, b| a.0.total_cmp(&b.0));
            o.launched = icons.into_iter().map(|(_, id, slot)| (id, slot)).collect();
        }
        if let Some(w) = find::node(tree, page, "Water level") {
            for (n, id, name) in find::children(tree, w) {
                let r = tree.nodes[n].rect;
                if name.starts_with("gradation") {
                    o.gradation = r.map(|r| (r, calibration(find::name(tree, n))));
                } else if name == "sub level" {
                    o.sub_level = r.map(|r| (id, r));
                } else if name == "periscope level" {
                    o.scope_level = r.map(|r| (id, r));
                } else if name == "glass" {
                    o.glass = Some(id);
                }
            }
        }
        // The torpedo panel: `Torpedoes` (OAE: `TorpedoesAttPer`, `TorpedoesUZO`, ...);
        // GWX keeps the buttons beside the group, so they are looked up page-wide.
        let torpedoes = find::children(tree, page)
            .into_iter()
            .find(|c| c.2.starts_with("torpedoes"))
            .map(|c| c.0);
        o.tubes = Tubes::bind(tree, torpedoes.unwrap_or(page), hot);
        // The periscope lever is held, not clicked ([`super::scope`]).
        for name in ["Periscope btn", "Periscope move"] {
            let id = torpedoes
                .and_then(|t| find::id(tree, t, name))
                .or_else(|| f(name));
            if let Some(id) = id {
                hot.insert(id, Hot::ScopeLever);
            }
        }
        o.lever = torpedoes
            .and_then(|t| find::id(tree, t, "Periscope btn"))
            .or_else(|| f("Periscope btn"));
        o.scope_cover = super::scope::ScopeCover::bind(tree, page);
        for (name, cmd) in [
            ("Torp launch", HudCommand::Fire),
            ("Mark", HudCommand::ToggleLock),
        ] {
            let id = torpedoes
                .and_then(|t| find::id(tree, t, name))
                .or_else(|| f(name));
            if let Some(id) = id {
                hot.insert(id, Hot::Cmd(cmd));
            }
        }
        if let Some(id) = f("Rec manual") {
            hot.insert(id, Hot::Cmd(HudCommand::ToggleRecognitionManual));
        }
        o
    }

    fn update(&self, ui: &Ui, state: &mut UiState, model: &HudModel, ps: &PageState) {
        let sheet = ps.sheet;
        for &m in &self.markers {
            state.set_visible(m, false);
        }
        if let Some(c) = &self.scope_cover {
            c.update(state, model);
        } else if let Some(c) = self.cover {
            state.set_visible(c, !model.periscope_raised);
        }
        if let Some(l) = self.lever {
            state.set_value(l, super::scope::lever_frame(ps.scope_lever));
        }
        if let (Some(day), Some(night)) = (self.day, self.night) {
            state.set_visible(day, !model.night);
            state.set_visible(night, model.night);
        }
        for &p in &self.veiled {
            state.set_tint(p, Some(CLEAR));
        }
        if let Some(z) = self.zoom {
            state.set_text(z, format!("X{}", trim_float(model.zoom)));
        }
        // The notepad: the solution rows, or one measuring sheet over them.
        for (i, &m) in self.notepad_modes.iter().enumerate() {
            state.set_visible(m, sheet == Some(i as u8));
        }
        if let Some(p) = self.sol_params {
            state.set_visible(p, sheet.is_none() || self.notepad_modes.is_empty());
        }
        self.update_sheets(ui, state, model);
        if let Some(e) = self.expert {
            state.set_visible(e, false);
        }
        let tdc = model.tdc.as_ref();
        // The card: the crew's estimate (or the notepad), in the observed form `501m`,
        // `99Stb`, `6Kts` (strings 2027, 2704/2705, 2700).
        let card = &model.card;
        let dash = || "-".to_string();
        let set = |state: &mut UiState, id: Option<ItemId>, s: String| {
            if let Some(id) = id {
                state.set_text(id, s);
            }
        };
        let metres = ui.menu_string(2027);
        let knots = ui.menu_string(2700);
        set(state, self.ship, card.ship.clone().unwrap_or_else(dash));
        set(
            state,
            self.range,
            card.range.map_or_else(dash, |r| format!("{r:.0}{metres}")),
        );
        set(
            state,
            self.aob,
            card.angle_on_bow
                .map_or_else(dash, |a| aob_text(ui, a).replace(' ', "")),
        );
        set(
            state,
            self.speed,
            card.speed.map_or_else(dash, |v| format!("{v:.0}{knots}")),
        );
        // The counter follows the TDC's solution (the card's tick feeds the TDC); without one
        // (the selected tube fired and empty) it keeps its last reading (observed: after the
        // shot the counter still showed about the shot's gyro angle, not 000).
        let solved = tdc
            .filter(|t| !t.unsolved)
            .map(|t| t.gyro_angle.rem_euclid(360.0).round() as i64 % 360);
        if solved.is_some() {
            self.held_gyro.set(solved);
        }
        let gyro = solved.or(self.held_gyro.get()).unwrap_or(0);
        let digits = format("%03d", &[Arg::Int(gyro)]);
        for (id, c) in self.digits.iter().zip(digits.chars()) {
            state.set_text(*id, c.to_string());
        }
        for (i, &(t, slot)) in self.launched.iter().enumerate() {
            state.set_visible(t, i < model.torpedoes_running);
            state.set_value(t, slot);
        }
        // Depth scale: the yellow column rises to the keel depth, the red marker sits at
        // the periscope depth (Likely, observed: the column followed the depth readout).
        if let Some((r, points)) = &self.gradation {
            let y_at = |v: f32| interpolate(points, v).map(|up| r.bottom() - up);
            if let (Some((id, base)), Some(top)) = (self.sub_level, y_at(model.depth)) {
                let top = top.clamp(r.y, base.bottom());
                state.set_canvas_rect(
                    id,
                    Some(Rect::new(base.x, top, base.w, base.bottom() - top)),
                );
            }
            if let (Some((id, base)), Some(y)) = (self.scope_level, y_at(model.periscope_depth)) {
                let y = y.clamp(r.y, r.bottom());
                state.set_canvas_rect(
                    id,
                    Some(Rect::new(base.x, y - base.h * 0.5, base.w, base.h)),
                );
            }
        }
        // The glass tube lies across the page in the layout; turned upright it covers the
        // scale exactly (centres agree within 3 px; Likely).
        if let Some(g) = self.glass {
            state.set_angle(g, 90.0);
        }
        let locked = tdc.is_some_and(|t| t.locked);
        if let Some(m) = self.mark {
            state.set_value(m, usize::from(locked));
        }
        // The card's tick lit orange while locked, else the cross (observed: the cross
        // orange before the lock, the tick orange from the lock on and after the shot).
        if let Some(a) = self.accept {
            state.set_lit(a, locked);
        }
        if let Some(r) = self.reject {
            state.set_lit(r, !locked);
        }
        self.tubes.update(state, model);
    }
}

impl Optic {
    /// The measuring sheets' readouts (range: stadimeter; angle on bow; speed).
    fn update_sheets(&self, ui: &Ui, state: &mut UiState, model: &HudModel) {
        let tdc = model.tdc.as_ref();
        let ship = model
            .card
            .ship
            .clone()
            .or_else(|| tdc.and_then(|t| t.target_name.clone()))
            .unwrap_or("-".into());
        let st = model.stadimeter.clone().unwrap_or_default();
        let m = ui.menu_string(2027);
        let texts = [
            Some(ship.clone()),
            Some(st.mast.map_or("-".into(), |v| format!("{v:.1} {m}"))),
            Some(st.angle.map_or("-".into(), |v| format!("{v:.1}"))),
            Some(st.range.map_or("-".into(), |v| format!("{v:.0} {m}"))),
            None,
        ];
        for (id, t) in self.sheet_range.iter().zip(texts) {
            if let (Some(id), Some(t)) = (id, t) {
                state.set_text(*id, t);
            }
        }
        if let Some(g) = self.get_angle {
            state.set_value(g, usize::from(st.measuring));
        }
        if let Some((needle, text)) = self.sheet_aob {
            let aob = tdc.map_or(0.0, |t| t.angle_on_bow);
            // The sheet's dial: 0 at the top, port to the left (Likely).
            state.set_angle(needle, aob);
            if let Some(t) = text {
                state.set_text(t, tdc.map_or("-".into(), |t| aob_text(ui, t.angle_on_bow)));
            }
        }
        let [ship_id, time_id, speed_id] = self.sheet_speed;
        if let Some(id) = ship_id {
            state.set_text(id, ship);
        }
        if let Some(id) = time_id {
            let s = model.chronometer.max(0.0) as u32;
            state.set_text(id, format!("{:02}:{:02}", s / 60, s % 60));
        }
        if let Some(id) = speed_id {
            state.set_text(
                id,
                tdc.map_or("-".into(), |t| format!("{:.0} kn", t.target_speed)),
            );
        }
    }
}

/// `%.0f` without a trailing `.0` for whole numbers.
fn trim_float(v: f32) -> String {
    if (v - v.round()).abs() < 1e-3 {
        format!("{:.0}", v)
    } else {
        format!("{v:.1}")
    }
}

/// An angle on bow with its side word (`Port`/`Stb`, strings 2704/2705).
fn aob_text(ui: &Ui, aob: f32) -> String {
    let side = if aob < 0.0 {
        super::PORT_STRING
    } else {
        super::STARBOARD_STRING
    };
    let word = ui.strings.get(side).unwrap_or("");
    format!(
        "{:.0} {}",
        aob.abs(),
        crate::format::first_alternative(word)
    )
}

/// The torpedo data computer page.
#[derive(Debug, Default)]
pub(crate) struct Tdc {
    tubes: Tubes,
    torp_settings: Option<ItemId>,
    pattern_settings: Option<ItemId>,
    single: Option<ItemId>,
    salvo: Option<ItemId>,
    /// The knob faces' position labels (`Sel 1`..`Sel 8`): the single knob's tube numbers,
    /// the salvo knob's preset tubes.
    single_marks: Vec<ItemId>,
    salvo_marks: Vec<ItemId>,
    pattern_switches: Option<ItemId>,
    /// The FaT/LuT buttons above the tube lamps (`Fat/Lut I`..), one per tube.
    pattern_buttons: Vec<ItemId>,
    auto_update: Option<ItemId>,
}

impl Tdc {
    fn bind(tree: &UiTree, page: NodeIndex, hot: &mut HashMap<ItemId, Hot>) -> Tdc {
        let f = |name: &str| find::id(tree, page, name);
        if let Some(fire) = find::node(tree, page, "Fire") {
            for (n, id, _) in find::children(tree, fire) {
                if tree.layout.items[n].kind == opensh_formats::menu::ItemKind::Button {
                    hot.insert(id, Hot::Cmd(HudCommand::Fire));
                }
            }
        }
        let auto_update = f("Autoupdate");
        if let Some(a) = auto_update {
            hot.insert(a, Hot::AutoUpdate);
        }
        let pattern_switches = f("Fat and Lut");
        let mut pattern_buttons = Vec::new();
        if let Some(g) = pattern_switches.and_then(|id| tree.node(id)) {
            for (i, r) in ROMAN.iter().enumerate() {
                let Some(b) = find::id(tree, g, &format!("Fat/Lut {r}")) else {
                    break;
                };
                hot.insert(b, Hot::PatternDials(i as u8));
                pattern_buttons.push(b);
            }
        }
        // The two tube knobs are siblings; GWX has a second `Tubes single sel` inside its
        // FaT/LuT settings, so the single knob is looked up beside the salvo knob first.
        let salvo = f("Tubes salvo sel");
        let single = salvo
            .and_then(|id| tree.node(id))
            .and_then(|n| tree.nodes[n].parent)
            .and_then(|p| find::id(tree, p, "Tubes single sel"))
            .or_else(|| f("Tubes single sel"));
        let marks = |group: Option<ItemId>| -> Vec<ItemId> {
            let Some(g) = group.and_then(|id| tree.node(id)) else {
                return Vec::new();
            };
            (1..=8)
                .map_while(|n| find::id(tree, g, &format!("Sel {n}")))
                .collect()
        };
        Tdc {
            single_marks: marks(single),
            salvo_marks: marks(salvo),
            tubes: find::node(tree, page, "Tubes")
                .map(|t| Tubes::bind(tree, t, hot))
                .unwrap_or_default(),
            torp_settings: f("Torp settings"),
            pattern_settings: f("FaT/LuT settings"),
            single,
            salvo,
            pattern_switches,
            pattern_buttons,
            auto_update,
        }
    }

    /// `pattern_dials`: the player swapped to the pattern dials (shown while the selected
    /// tube holds a pattern torpedo).
    fn update(&self, state: &mut UiState, model: &HudModel, pattern_dials: bool) {
        let tdc = model.tdc.clone().unwrap_or_default();
        let show = |state: &mut UiState, id: Option<ItemId>, on: bool| {
            if let Some(id) = id {
                state.set_visible(id, on);
            }
        };
        // A tube with a FaT/LuT torpedo shows its green button above the lamp; pressing it
        // swaps the torpedo dials for the pattern dials (manual p. 20).
        let tubes = model
            .attack
            .as_ref()
            .map(|a| a.pattern_tubes.clone())
            .unwrap_or_default();
        let any = tubes.iter().any(|&t| t);
        let pattern = pattern_dials && tubes.get(model.selected_tube).copied().unwrap_or(false);
        show(state, self.torp_settings, !pattern);
        show(state, self.pattern_settings, pattern);
        show(state, self.pattern_switches, any);
        for (i, &b) in self.pattern_buttons.iter().enumerate() {
            let on = tubes.get(i).copied().unwrap_or(false);
            state.set_visible(b, on);
            state.set_selected(b, on && pattern && model.selected_tube == i);
        }
        show(state, self.single, !tdc.salvo);
        show(state, self.salvo, tdc.salvo);
        // The single knob marks the boat's tubes (I..V on a VIIC), the salvo knob each
        // position's preset ("I, III, II, IV"), as observed by an agent playing the
        // original stock game (2026-12-13, the observer's screenshots).
        for (i, &m) in self.single_marks.iter().enumerate() {
            state.set_visible(m, i < model.tubes.len());
        }
        for (i, &m) in self.salvo_marks.iter().enumerate() {
            let label = tdc.salvo_labels.get(i).map_or("", String::as_str);
            state.set_visible(m, !label.is_empty());
            state.set_text(m, label);
        }
        if let Some(a) = self.auto_update {
            state.set_selected(a, tdc.auto_update);
        }
        self.tubes.update(state, model);
    }
}

/// The attack map page (over the game's chart).
#[derive(Debug, Default)]
pub(crate) struct AttackMap {
    rows: Vec<(usize, bool, ItemId, ItemId)>,
    target: Option<ItemId>,
    /// The `Scale` group's bar picture and its `Scale val` text, with their layout
    /// rectangles.
    scale_bar: Option<(ItemId, Rect)>,
    scale_text: Option<(ItemId, Rect)>,
}

impl AttackMap {
    fn bind(tree: &UiTree, page: NodeIndex, hot: &mut HashMap<ItemId, Hot>) -> AttackMap {
        let mut rows = Vec::new();
        for (group, aft) in [("Fore torp", false), ("Aft torp", true)] {
            if let Some(g) = find::node(tree, page, group) {
                for (i, r) in ROMAN.iter().enumerate().take(6) {
                    if let (Some(l), Some(t)) = (
                        find::id(tree, g, r),
                        find::id(tree, g, &format!("Torp {r}")),
                    ) {
                        rows.push((i, aft, l, t));
                    }
                }
            }
        }
        map_buttons(tree, page, hot);
        let (mut scale_bar, mut scale_text) = (None, None);
        if let Some(g) = find::node(tree, page, "Scale") {
            for (n, id, name) in find::children(tree, g) {
                let r = tree.nodes[n].rect;
                match name.as_str() {
                    "scale" => scale_bar = r.map(|r| (id, r)),
                    "scale val" => scale_text = r.map(|r| (id, r)),
                    _ => {}
                }
            }
        }
        AttackMap {
            rows,
            // The page's own `Target` (OAE names a compass part under a group so too).
            target: find::child(tree, page, "Target")
                .map(|n| tree.layout.items[n].id)
                .or_else(|| find::id(tree, page, "Target")),
            scale_bar,
            scale_text,
        }
    }

    fn update(&self, ui: &Ui, state: &mut UiState, model: &HudModel) {
        // A row per tube: the fore list for bow tubes, the aft list for stern tubes
        // (observed `I: T I (G7a)`: the weapons card's name).
        for &(i, aft, label, text) in &self.rows {
            let tube = model.tubes.get(i);
            let on = tube.is_some_and(|t| t.stern == aft);
            state.set_visible(label, on);
            state.set_visible(text, on);
            if let Some(t) = tube {
                let name = t
                    .torpedo_type
                    .and_then(|k| super::weapons::torpedo_name(ui, k))
                    .map(str::to_string)
                    .or_else(|| t.torpedo.clone());
                state.set_text(text, name.unwrap_or_else(|| "-".into()));
            }
        }
        if let Some(t) = self.target {
            // The TDC's target: the rose's 0 mark along its believed course (Likely: the
            // picture's marks 0..345 read as the angle off the target's bow); placed on
            // the chart at each draw (`Hud::place_attack_target`).
            state.set_visible(t, model.attack_target.is_some());
            if let Some(a) = model.attack_target {
                state.set_angle(t, a.course);
            }
        }
        // The scale bar: one map unit long, its metres centred over it (observed `100 m`
        // over a 50 px bar at the start; the layout's text is only the unit, string 2027).
        if let (Some((px, metres)), Some((bar, base))) = (model.attack_scale, self.scale_bar) {
            let px = px.clamp(1.0, base.w.max(1.0) * 4.0);
            state.set_canvas_rect(bar, Some(Rect::new(base.x, base.y, px, base.h)));
            if let Some((text, t)) = self.scale_text {
                let unit = ui.menu_string(2027);
                state.set_text(text, format!("{metres:.0} {unit}"));
                let centre = base.x + px * 0.5;
                state.set_canvas_rect(text, Some(Rect::new(centre - t.w * 0.5, t.y, t.w, t.h)));
            }
        }
    }
}

/// Tool buttons of a map page (`Buttons` group) → [`HudCommand::MapTool`], each tool
/// resolved from its layout name here, once ([`super::MapTool::from_layout_name`]).
fn map_buttons(tree: &UiTree, page: NodeIndex, hot: &mut HashMap<ItemId, Hot>) {
    if let Some(b) = find::node(tree, page, "Buttons") {
        for (n, id, _) in find::children(tree, b) {
            let kind = tree.layout.items[n].kind;
            if matches!(
                kind,
                opensh_formats::menu::ItemKind::Button | opensh_formats::menu::ItemKind::CheckBox
            ) {
                let name = find::name(tree, n);
                let cmd = match super::MapTool::from_layout_name(name) {
                    Some(tool) => HudCommand::MapTool(tool),
                    None => HudCommand::UnknownMapButton(name.to_string()),
                };
                hot.insert(id, Hot::Cmd(cmd));
            }
        }
    }
}

/// The navigation map page (over the game's chart).
#[derive(Debug, Default)]
pub(crate) struct NavMap {
    night: Option<ItemId>,
    /// The item whose rectangle is the chart (the night filter covers exactly it).
    pub chart: Option<NodeIndex>,
    /// Full-width art along the bottom (the mods' map table edge) that the chart ends at.
    pub table: Option<NodeIndex>,
    /// The tool buttons (`Buttons` group), in file order.
    pub tools: Vec<NodeIndex>,
    /// The night filter's picture, item and colour when the picture has no alpha: the map
    /// multiplies its chart by it and the page does not draw it ([`super::NightFilter`]).
    pub multiply: Option<(
        std::sync::Arc<opensh_formats::tga::Image>,
        NodeIndex,
        [u8; 4],
    )>,
}

/// The night filter's picture, when it has no alpha (an opaque picture: it multiplies the
/// chart), decoded for the map; `None` when it has alpha or cannot be read.
fn multiply_filter(
    ui: &Ui,
    node: NodeIndex,
) -> Option<(
    std::sync::Arc<opensh_formats::tga::Image>,
    NodeIndex,
    [u8; 4],
)> {
    let item = &ui.tree.layout.items[node];
    let m = item.materials.first()?.as_ref()?;
    let bytes = ui.vfs.read(crate::assets::material_file(&m.path)).ok()?;
    let (header, image) = opensh_formats::tga::decode_with_header(&bytes)
        .inspect_err(|e| tracing::warn!(path = m.path, "hud: night filter: {e}"))
        .ok()?;
    let tint = item
        .color
        .unwrap_or(opensh_formats::menu::Rgba::WHITE)
        .to_bytes();
    (header.alpha_bits() == 0).then(|| (std::sync::Arc::new(image), node, tint))
}

/// The mission orders page.
#[derive(Debug, Default)]
pub(crate) struct Orders {
    briefing: Option<ItemId>,
    orders: Option<ItemId>,
    states: Option<ItemId>,
}

/// A gun page (`Page deckgun`, `Page 37mm gun`, `Page 20mm gun`): the shells, the sight's
/// frame and the loading bar's place (`notes/observed/ui/stations.md`, "Surfaced stations").
#[derive(Debug, Default)]
pub(crate) struct GunPage {
    page: Option<ItemId>,
    /// The 3.7 cm flak page.
    heavy: bool,
    /// A flak page (shown only for its calibre).
    flak: bool,
    /// AP, HE, AA, SS shell sheets.
    shells: [Option<ItemId>; 4],
    /// The deck gun's full-screen frame (the sight's).
    frame: Option<ItemId>,
    /// The invisible box under the shells where the loading bar and the counts go.
    bar: Option<ItemId>,
    /// The deck gun page's `Range` box (left edge, tooltip "Range"): the laid range.
    range: Option<ItemId>,
}

/// Top of the deck gun's range scale (m): our choice, the original's scale is not observed
/// (the crews' own ranges are the data's, `opensh_sim::guns::CrewGunnery`).
const RANGE_SCALE_MAX: f32 = 5000.0;
/// The range scale's colours: ticks light grey, the laid range orange (the layout's
/// highlight orange).
const RANGE_TICK: [u8; 4] = [210, 210, 210, 200];
const RANGE_MARK: [u8; 4] = [0xE2, 0x65, 0x22, 0xFF];

/// The loading bar's white (observed: a light grey bar across the shells).
const BAR_COLOUR: [u8; 4] = [228, 228, 228, 255];
/// The ready count's white and the stock count's grey (observed).
const READY_COLOUR: [u8; 4] = [236, 236, 236, 255];
const STOCK_COLOUR: [u8; 4] = [150, 150, 150, 255];
/// The deck gun page's range scale in the `Range` box: a vertical rule from 0 m at the
/// bottom to [`RANGE_SCALE_MAX`] at the top, a tick every 500 m (long every 1000 m), and
/// the laid range as an orange bar from the bottom (our drawing: the layout gives only
/// the box and its "Range" tooltip).
fn range_scale(r: Rect, range: Option<f32>, out: &mut Vec<DrawCmd>) {
    let x = r.x + r.w * 0.5;
    let w = (r.w / 64.0).max(1.0);
    out.push(DrawCmd::Fill {
        dst: Rect::new(x - w * 0.5, r.y, w, r.h),
        color: RANGE_TICK,
    });
    for k in 0..=10 {
        let y = r.bottom() - r.h * k as f32 / 10.0;
        let len = if k % 2 == 0 { r.w * 0.35 } else { r.w * 0.18 };
        out.push(DrawCmd::Fill {
            dst: Rect::new(x - len, y - w * 0.5, len, w),
            color: RANGE_TICK,
        });
    }
    if let Some(m) = range {
        let h = r.h * (m / RANGE_SCALE_MAX).clamp(0.0, 1.0);
        out.push(DrawCmd::Fill {
            dst: Rect::new(x + w, r.bottom() - h, (r.w * 0.12).max(2.0), h),
            color: RANGE_MARK,
        });
    }
}

/// The range a press at screen height `y` sets on the range dial's box `r` (m, to 50 m;
/// the scale of [`range_scale`]: 0 at the bottom).
pub(crate) fn range_at(r: Rect, y: f32) -> f32 {
    let k = ((r.bottom() - y) / r.h.max(1.0)).clamp(0.0, 1.0);
    (k * RANGE_SCALE_MAX / 50.0).round() * 50.0
}

/// The deck gun's centre mark (observed: a thin translucent red cross).
const AIM_COLOUR: [u8; 4] = [235, 60, 70, 180];

impl GunPage {
    fn bind(tree: &UiTree, page: NodeIndex, name: &str, hot: &mut HashMap<ItemId, Hot>) -> GunPage {
        let flak = !name.contains("deckgun");
        let page = GunPage::bind_items(tree, page, name, flak);
        for (i, id) in page.shells.iter().enumerate() {
            if let Some(id) = id {
                hot.insert(
                    *id,
                    Hot::Page(PageCommand::GunShell {
                        flak,
                        shell: i as u8,
                    }),
                );
            }
        }
        if let Some(id) = page.range {
            hot.insert(id, Hot::GunRange(flak));
        }
        page
    }

    fn bind_items(tree: &UiTree, page: NodeIndex, name: &str, flak: bool) -> GunPage {
        let f = |n: &str| find::id(tree, page, n);
        GunPage {
            page: Some(tree.layout.items[page].id),
            heavy: name.contains("37mm"),
            flak,
            shells: [f("AP_shell"), f("HE_shell"), f("AA_shell"), f("SS_shell")],
            frame: (!name.contains("37mm") && !name.contains("20mm"))
                .then(|| f("Background"))
                .flatten(),
            bar: f("Bkgr Tooltip Loading bar"),
            range: (!name.contains("37mm") && !name.contains("20mm"))
                .then(|| f("Range"))
                .flatten(),
        }
    }

    fn update(&self, state: &mut UiState, gun: Option<&GunPanel>) {
        if self.flak
            && let Some(p) = self.page
        {
            state.set_visible(p, gun.is_none_or(|g| g.heavy == self.heavy));
        }
        if let Some(f) = self.frame {
            state.set_visible(f, gun.is_some_and(|g| g.sight));
        }
        if let Some(g) = gun {
            for (id, &cell) in self.shells.iter().zip(&g.shells) {
                if let Some(id) = id {
                    state.set_value(*id, usize::from(cell.min(2)));
                }
            }
        }
    }

    /// The loading bar, the two counts and the aim mark, drawn over the page (the layout
    /// has only an invisible box for them). Placed in the box: the bar along its top
    /// 5/47 under the shells' span (x 5..101 of 109), the counts below it (left: ready,
    /// white; right: aboard, grey), in the layout's shell-number font (`ShellsNr`) (fitted
    /// to the observed 1024 × 768 screen).
    fn overlay(
        &self,
        ui: &mut Ui,
        placed: &[crate::state::Placed],
        gun: &GunPanel,
        out: &mut Vec<DrawCmd>,
    ) {
        let rect_of = |id: ItemId| {
            placed
                .iter()
                .rev()
                .find(|p| ui.tree.layout.items[p.node].id == id)
                .map(|p| p.rect)
        };
        if self.flak && gun.heavy != self.heavy {
            return;
        }
        // The deck gun's scale only in its sight: the observed open view at 1x shows
        // nothing but the red aim mark.
        if let Some(r) = self
            .range
            .and_then(rect_of)
            .filter(|_| self.flak || gun.sight)
        {
            range_scale(r, gun.range, out);
        }
        let Some(r) = self.bar.and_then(rect_of) else {
            return;
        };
        let sx = r.w / 109.0;
        let sy = r.h / 47.0;
        let (x0, x1) = (r.x + 5.0 * sx, r.x + 101.0 * sx);
        let bar_h = (8.0 * sy).max(2.0);
        out.push(DrawCmd::Fill {
            dst: Rect::new(x0, r.y, (x1 - x0) * gun.loaded.clamp(0.0, 1.0), bar_h),
            color: BAR_COLOUR,
        });
        let font_id = ui
            .tree
            .layout
            .fonts
            .iter()
            .find(|f| f.path.to_ascii_lowercase().contains("shellsnr"))
            .map(|f| f.id);
        let Some(font) = font_id.and_then(|id| {
            ui.fonts
                .load(&ui.vfs, &ui.tree.layout, &mut ui.textures, id)
                .cloned()
        }) else {
            return;
        };
        let text = Rect::new(x0, r.y + bar_h + 1.0 * sy, x1 - x0, r.h - bar_h - 1.0 * sy);
        let scale = sy.max(0.25);
        if let (Some(range), Some(rr)) = (gun.range, self.range.and_then(rect_of)) {
            // The laid range in metres above the scale.
            let t = Rect::new(rr.x, rr.y - 14.0 * sy, rr.w, 12.0 * sy);
            crate::draw::layout_text(
                &font,
                &format!("{range:.0}"),
                t,
                &crate::draw::TextStyle::new(0x1, scale, RANGE_MARK),
                out,
            );
        }
        // Left / right aligned, top.
        for (value, flags, colour) in [
            (gun.ready, 0x0, READY_COLOUR),
            (gun.stock, 0x2, STOCK_COLOUR),
        ] {
            crate::draw::layout_text(
                &font,
                &value.to_string(),
                text,
                &crate::draw::TextStyle::new(flags, scale, colour),
                out,
            );
        }
    }
}

/// The deck gun's aim mark at the centre of a `width` × `height` screen: four 1-pixel arms
/// 12 px long starting 8 px from the centre at 768 lines (observed), scaled with the height.
pub(crate) fn aim_mark(width: f32, height: f32, out: &mut Vec<DrawCmd>) {
    let k = height / 768.0;
    let (cx, cy) = ((width * 0.5).floor(), (height * 0.5).floor());
    let (gap, len, t) = (8.0 * k, 12.0 * k, k.max(1.0).round());
    for dst in [
        Rect::new(cx, cy - gap - len, t, len),
        Rect::new(cx, cy + gap, t, len),
        Rect::new(cx - gap - len, cy, len, t),
        Rect::new(cx + gap, cy, len, t),
    ] {
        out.push(DrawCmd::Fill {
            dst,
            color: AIM_COLOUR,
        });
    }
}

/// The UZO page's engine-drawn parts: the reticle, the scrolling bearing strip and the
/// lock mark. Observed (an agent playing the original stock game, 2026-12-12, 1024 × 768):
/// a dark reticle in the lens (a horizontal ruler at y 176 across the whole lens with ticks
/// down every 11.45 px, long every tenth; the centre line at x 388 from top to bottom; a
/// vertical ruler at x 216 with ticks to the right every 11.45 px, long every 25th from
/// y 176); the `Compass` strip in black, fading out towards its ends, centred on the aim's
/// bearing; after locking (L) a small green triangle under the crosshair. The reticle's
/// angular meaning is unobserved: it is drawn in layout pixels (fitted), like the strip.
#[derive(Debug, Default)]
pub(crate) struct UzoPage {
    compass: Option<ItemId>,
    background: Option<ItemId>,
}

/// UZO reticle geometry in layout pixels (1024 × 768), fitted to the observation.
mod uzo_fit {
    pub const CX: f32 = 388.0;
    pub const RULER_Y: f32 = 176.0;
    pub const LEFT_X: f32 = 216.0;
    pub const STEP: f32 = 11.45;
    pub const LENS: (f32, f32, f32, f32) = (30.0, 120.0, 745.0, 580.0);
    pub const INK: [u8; 4] = [8, 8, 8, 235];
    pub const LOCK: [u8; 4] = [40, 190, 40, 255];
    /// The lock mark once a torpedo is running (observed: orange and pointing down after
    /// the shot; that it follows the running torpedo rather than the empty tube is *our
    /// reading*).
    pub const LOCK_FIRED: [u8; 4] = [230, 140, 30, 255];
}

impl UzoPage {
    /// Binds only the stock page's look (the `Compass` strip and the binocular picture
    /// `uzo.tga`); the mods' UZO pages bring their own reticle and scale.
    fn bind(tree: &UiTree, page: NodeIndex) -> Option<UzoPage> {
        let background = find::node(tree, page, "Background")?;
        let stock = tree.layout.items[background]
            .materials
            .iter()
            .flatten()
            .any(|m| {
                m.path
                    .to_ascii_lowercase()
                    .replace('\\', "/")
                    .ends_with("/uzo.tga")
            });
        stock.then(|| UzoPage {
            compass: find::id(tree, page, "Compass"),
            background: Some(tree.layout.items[background].id),
        })
    }

    /// Adds the reticle under the page's frame (so the frame cuts it at the lens edge),
    /// scrolls and darkens the bearing strip, and draws the lock mark.
    fn overlay(
        &self,
        ui: &Ui,
        placed: &[crate::state::Placed],
        model: &HudModel,
        out: &mut Vec<DrawCmd>,
    ) {
        use uzo_fit::*;
        let place = |id: ItemId| {
            placed
                .iter()
                .rev()
                .find(|p| ui.tree.layout.items[p.node].id == id)
        };
        let Some(bg) = self.background.and_then(place) else {
            return;
        };
        let (x0, y0, k) = (bg.rect.x, bg.rect.y, bg.scale);
        let t = k.max(1.0).round();
        let px = |x: f32, y: f32, w: f32, h: f32| Rect::new(x0 + x * k, y0 + y * k, w * k, h * k);
        let mut reticle = Vec::new();
        let mut fill = |dst: Rect| reticle.push(DrawCmd::Fill { dst, color: INK });
        let (lx0, ly0, lx1, ly1) = LENS;
        // Horizontal ruler with ticks below, long every tenth (from the centre line).
        fill(Rect::new(
            x0 + lx0 * k,
            y0 + RULER_Y * k,
            (lx1 - lx0) * k,
            t,
        ));
        let n = ((CX - lx0) / STEP) as i32;
        for i in -n..=n {
            let x = CX + i as f32 * STEP;
            let long = i % 10 == 0;
            let r = px(x, RULER_Y, 0.0, if long { 8.0 } else { 6.0 });
            fill(Rect::new(r.x, r.y, if long { 2.0 * t } else { t }, r.h));
        }
        // Centre line, top to bottom.
        let r = px(CX, ly0, 0.0, ly1 - ly0);
        fill(Rect::new(r.x, r.y, t, r.h));
        // Vertical ruler with ticks to the right, long every 25th from the ruler's row.
        let r = px(LEFT_X, ly0, 0.0, ly1 - ly0);
        fill(Rect::new(r.x, r.y, t, r.h));
        let m = ((ly1 - ly0) / STEP) as i32;
        for i in -m..=m {
            let y = RULER_Y + i as f32 * STEP;
            if !(ly0..=ly1).contains(&y) {
                continue;
            }
            let long = i % 25 == 0;
            let r = px(LEFT_X, y, if long { 8.0 } else { 6.0 }, 0.0);
            fill(Rect::new(r.x, r.y, r.w, if long { 2.0 * t } else { t }));
        }
        // Under the frame: before the background's picture.
        let bg_at = out.iter().position(|c| {
            matches!(c, DrawCmd::Image { dst, .. } if (dst.x - bg.rect.x).abs() < 1.0
                && (dst.y - bg.rect.y).abs() < 1.0
                && (dst.w - bg.rect.w).abs() < 1.0)
        });
        let at = bg_at.unwrap_or(out.len());
        out.splice(at..at, reticle);
        // The bearing strip: the aim's bearing at its centre, black, fading to the ends.
        if let (Some(look), Some(id)) = (model.optic_look, self.compass) {
            scroll_bearing_strip(ui, placed, id, look, StripInk::FadedBlack, out);
        }
        // Lock mark, tip at the crosshair (observed): locked, a small green triangle under
        // it pointing up; with a torpedo running, an orange one over it pointing down.
        if model.tdc.as_ref().is_some_and(|t| t.locked) {
            let fired = model.torpedoes_running > 0;
            let colour = if fired { LOCK_FIRED } else { LOCK };
            let (cx, cy) = (x0 + CX * k, y0 + ((ly0 + ly1) / 2.0 - 2.0) * k);
            for row in 0..7 {
                let half = (7 - row) as f32 * 0.6 * k;
                let y = if fired {
                    cy - (7 - row) as f32 * k
                } else {
                    cy + (6 - row) as f32 * k
                };
                out.push(DrawCmd::Fill {
                    dst: Rect::new(cx - half, y, 2.0 * half + t, k.max(1.0)),
                    color: colour,
                });
            }
        }
    }
}

/// How a scrolled bearing strip is inked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StripInk {
    /// The layout's own tint (`Color`), unchanged along the strip.
    Layout,
    /// Black, fading out towards both ends (the stock UZO, observed).
    FadedBlack,
}

/// Number of pieces the faded strip is cut into (each with its own alpha).
const STRIP_FADE_PIECES: usize = 13;

/// Replaces the layout's draw of bearing strip item `id` (a `Compass` static bitmap whose
/// texture spans 0–360° from its left edge, wrapping; all three sets) by the strip scrolled
/// so that `look` (degrees) sits at the item's centre.
fn scroll_bearing_strip(
    ui: &Ui,
    placed: &[crate::state::Placed],
    id: ItemId,
    look: f32,
    ink: StripInk,
    out: &mut Vec<DrawCmd>,
) {
    let Some(c) = placed
        .iter()
        .rev()
        .find(|p| ui.tree.layout.items[p.node].id == id)
    else {
        return;
    };
    let found = out.iter().position(|cmd| {
        matches!(cmd, DrawCmd::Image { dst, .. } if (dst.x - c.rect.x).abs() < 1.0
            && (dst.y - c.rect.y).abs() < 1.0)
    });
    let Some(i) = found else {
        return;
    };
    let DrawCmd::Image {
        texture,
        src,
        dst,
        tint,
        clip,
    } = out[i]
    else {
        return;
    };
    let Some(tex) = ui.textures.get(texture) else {
        return;
    };
    let full = tex.levels[0].width as f32;
    let parts = match ink {
        StripInk::Layout => 1,
        StripInk::FadedBlack => STRIP_FADE_PIECES,
    };
    let strip = bearing_strip_pieces(full, src, dst, look, parts)
        .into_iter()
        .map(|(src, dst, (a, b))| DrawCmd::Image {
            texture,
            src,
            dst,
            tint: match ink {
                StripInk::Layout => tint,
                StripInk::FadedBlack => {
                    let d = ((a + b) - 1.0).abs();
                    [0, 0, 0, ((1.0 - d * d).clamp(0.0, 1.0) * 255.0) as u8]
                }
            },
            clip,
        })
        .collect::<Vec<_>>();
    out.splice(i..=i, strip);
}

/// The pieces (source texels, screen rectangle, the fractions `a..b` of the strip they
/// belong to) that draw a wrapping 360° strip of `full` texels into `dst` with `look`
/// (degrees) at the centre; `src` is the layout's window (its width is the span shown, its
/// rows are kept). The strip is cut into `parts` equal parts (for an ink that varies
/// along it), each split again where the texture wraps.
fn bearing_strip_pieces(
    full: f32,
    src: Rect,
    dst: Rect,
    look: f32,
    parts: usize,
) -> Vec<(Rect, Rect, (f32, f32))> {
    let full = full.max(1.0);
    let sw = src.w.abs().max(1.0);
    let n = parts.max(1);
    let start = look.rem_euclid(360.0) / 360.0 * full - sw / 2.0;
    let mut pieces = Vec::new();
    for j in 0..n {
        let (a, b) = (j as f32 / n as f32, (j + 1) as f32 / n as f32);
        let mut s0 = (start + a * sw).rem_euclid(full);
        let mut left = (b - a) * sw;
        let mut x = dst.x + a * dst.w;
        while left > 0.01 {
            let piece = left.min(full - s0);
            let w = piece / sw * dst.w;
            pieces.push((
                Rect::new(s0, src.y, piece, src.h),
                Rect::new(x, dst.y, w, dst.h),
                (a, b),
            ));
            x += w;
            left -= piece;
            s0 = 0.0;
        }
    }
    pieces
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
            c.update(ui, state, model, ps.crew_highlight, ps.crew_info);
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
    /// mark; the other optic pages' bearing strips scrolled to the look; the gun pages' loading bar, counts and the deck gun's aim mark (`screen`: the
    /// screen's size).
    pub fn engine_overlay(
        &self,
        ui: &mut Ui,
        placed: &[crate::state::Placed],
        model: &HudModel,
        screen: (f32, f32),
        out: &mut Vec<DrawCmd>,
    ) {
        if let Some(u) = &self.uzo {
            u.overlay(ui, placed, model, out);
        }
        if let Some(r) = &self.scope_reticle {
            let cover = self.optic.as_ref().and_then(|o| o.scope_cover.as_ref());
            r.overlay(ui, placed, cover, out);
        }
        if let (Some(id), Some(look)) = (self.bearing_strip, model.optic_look) {
            scroll_bearing_strip(ui, placed, id, look, StripInk::Layout, out);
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

/// The largest see-through region (alpha below 192: GWX tints its periscope lens with a
/// half-transparent dark glass, alpha 129) of an item's first material,
/// as a fraction of the item, and its shape ([`HoleShape`]). Found on a coarse grid (4
/// texels), so good to a few pixels.
fn hole_of(vfs: &opensh_vfs::Vfs, tree: &UiTree, node: NodeIndex) -> Option<Hole> {
    let mat = tree.layout.items[node].materials.first()?.as_ref()?;
    let file = crate::assets::material_file(&mat.path);
    let bytes = vfs.read(&opensh_vfs::normalise(file)).ok()?;
    let img = opensh_formats::tga::decode(&bytes).ok()?;
    let (tw, th) = (img.width as f32, img.height as f32);
    let (u, v, w, h) = mat
        .crop
        .map_or((0.0, 0.0, 1.0, 1.0), |c| (c[0], c[1], c[2], c[3]));
    let (x0, y0, cw, ch) = (u * tw, v * th, (w * tw).abs(), (h * th).abs());
    const STEP: f32 = 4.0;
    let (gw, gh) = ((cw / STEP) as usize, (ch / STEP) as usize);
    if gw < 4 || gh < 4 {
        return None;
    }
    let clear: Vec<bool> = (0..gw * gh)
        .map(|i| {
            let x = (x0 + (i % gw) as f32 * STEP) as usize;
            let y = (y0 + (i / gw) as f32 * STEP) as usize;
            let k = (y.min(img.height as usize - 1) * img.width as usize
                + x.min(img.width as usize - 1))
                * 4;
            img.rgba.get(k + 3).is_some_and(|&a| a < 192)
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
    let (iw, ih) = tree.nodes[node].rect.map_or((cw, ch), |r| (r.w, r.h));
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
mod tests {
    use super::*;

    #[test]
    fn depth_scale_calibration() {
        let p = calibration("Gradation (4,33)(10,228)(20,412)");
        assert_eq!(p, vec![(4.0, 33.0), (10.0, 228.0), (20.0, 412.0)]);
        assert_eq!(interpolate(&p, 10.0), Some(228.0));
        assert_eq!(interpolate(&p, 15.0), Some(320.0));
        assert_eq!(interpolate(&p, 7.0), Some(130.5));
        assert!(interpolate(&p, 2.0).unwrap() < 33.0, "extrapolated");
        assert!(calibration("Gradation").is_empty());
    }

    /// The bearing strip follows the look: the centre of the shown window is the look's
    /// texel on a 0–360° strip, and the window wraps past 360° into 0°.
    #[test]
    fn bearing_strip_scrolls_to_the_look() {
        // A 1024-texel strip shown 180 texels wide (stock attack periscope) at 2× scale.
        let src = Rect::new(0.0, 0.0, 180.0, 16.0);
        let dst = Rect::new(546.0, 136.0, 360.0, 32.0);
        let centre_deg = |pieces: &[(Rect, Rect, (f32, f32))]| {
            // The texel under the screen centre, as degrees.
            let cx = dst.x + dst.w / 2.0;
            let (s, d, _) = pieces
                .iter()
                .find(|(_, d, _)| d.x <= cx && cx <= d.x + d.w)
                .expect("a piece under the centre");
            (s.x + (cx - d.x) / d.w * s.w) / 1024.0 * 360.0
        };
        for look in [0.0_f32, 45.0, 170.0, 300.0] {
            let p = bearing_strip_pieces(1024.0, src, dst, look, 1);
            let got = centre_deg(&p);
            let err = (got - look + 540.0).rem_euclid(360.0) - 180.0;
            assert!(err.abs() < 0.1, "look {look}: centre at {got}");
            let width: f32 = p.iter().map(|(_, d, _)| d.w).sum();
            assert!((width - dst.w).abs() < 0.01, "covers the item");
            assert!(p.iter().all(|(s, _, _)| s.x >= 0.0 && s.x + s.w <= 1024.01));
        }
        // At 0° the window straddles the wrap: two pieces, the right end of the texture
        // then its left end.
        let p = bearing_strip_pieces(1024.0, src, dst, 0.0, 1);
        assert_eq!(p.len(), 2);
        assert!((p[0].0.x - (1024.0 - 90.0)).abs() < 0.01);
        assert!(p[1].0.x.abs() < 0.01);
        // At 170° one piece, not the texture's start (the bug: a static 0–60° window).
        let p = bearing_strip_pieces(1024.0, src, dst, 170.0, 1);
        assert_eq!(p.len(), 1);
        assert!(p[0].0.x > 300.0);
        // The faded ink cuts it into parts, each knowing its share of the strip.
        let p = bearing_strip_pieces(1024.0, src, dst, 170.0, STRIP_FADE_PIECES);
        assert_eq!(p.len(), STRIP_FADE_PIECES);
        assert_eq!(p[0].2.0, 0.0);
        assert_eq!(p[STRIP_FADE_PIECES - 1].2.1, 1.0);
    }
}
