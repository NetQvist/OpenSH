//! The station pages under the HUD (`notes/observed/stations.md`): which layout pages a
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
//! | deck gun, flak | `Page deckgun`, `Page 20mm gun` |
//! | command room, bridge, radio room, free camera | none: the 3D view with the HUD |
//!
//! The recognition manual (`Page recognition manual`) opens over the optics.

use std::collections::HashMap;

use opensh_formats::menu::ItemId;

use super::model::{HudCommand, HudModel, PageCommand, Station, TubeLamp};
use super::pages::{CaptainLog, Crew, Radio};
use super::{Hot, PageState, find};
use crate::Ui;
use crate::format::{Arg, format};
use crate::state::UiState;
use crate::tree::{NodeIndex, Rect, UiTree};

/// The layout pages of a station, bottom to top.
pub fn page_names(station: Station) -> &'static [&'static str] {
    match station {
        Station::AttackPeriscope => &["Page attack periscope"],
        // GWX renames the page (same id 0x2B, `notes/formats/menu-ini.md`).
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
        Station::FlakGun => &["Page 20mm gun"],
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
}

/// The items of an optics page (periscopes, UZO, binoculars).
#[derive(Debug, Default)]
pub(crate) struct Optic {
    cover: Option<ItemId>,
    day: Option<ItemId>,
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
    launched: Vec<ItemId>,
    sub_level: Option<(ItemId, Rect)>,
    scope_level: Option<(ItemId, Rect)>,
    glass: Option<ItemId>,
    gradation: Option<(Rect, Vec<(f32, f32)>)>,
    tubes: Tubes,
    mark: Option<ItemId>,
    /// Surround pieces: left, right, top, bottom (or one viewport item).
    edges: [Option<ItemId>; 4],
    viewport: Option<ItemId>,
    circular: bool,
    /// The page's full-screen `Background` and the see-through hole in its art (fraction
    /// of the item, circular): the mods draw the optics frame as one picture.
    hole: Option<(ItemId, Rect, bool)>,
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

    /// Lamp bitmap per state: slot 0 green (ready), 1 red (loading), 2 dark (empty)
    /// (Likely: the three cells of the lamp sheet, compared with the observed lamps).
    fn update(&self, state: &mut UiState, model: &HudModel) {
        for (i, &(lamp, sel)) in self.lamps.iter().enumerate() {
            let tube = model.tubes.get(i);
            let slot = match tube.map(|t| t.lamp) {
                Some(TubeLamp::Ready) => 0,
                Some(TubeLamp::Loading) => 1,
                Some(TubeLamp::Empty) | None => 2,
            };
            let selected = tube.is_some() && model.selected_tube == i;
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
            cover: f("Cover"),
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
        }
        o.viewport = f("Viewport");
        o.reticle = f("Reticule");
        o.hole = find::children(tree, page)
            .into_iter()
            .find(|c| c.2 == "background")
            .and_then(|(n, id, _)| {
                let (r, circ) = hole_of(vfs, tree, n)?;
                Some((id, r, circ))
            });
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
                }
                if let Some(id) = find::id(tree, a, "Reject") {
                    hot.insert(id, Hot::Notepad(false));
                }
            }
        }
        if let Some(l) = find::node(tree, page, "Launched torp") {
            o.launched = find::children(tree, l).into_iter().map(|c| c.1).collect();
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
        for (name, cmd) in [
            ("Torp launch", HudCommand::Fire),
            ("Mark", HudCommand::ToggleLock),
            ("Periscope btn", HudCommand::TogglePeriscope),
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

    fn update(&self, ui: &Ui, state: &mut UiState, model: &HudModel, sheet: Option<u8>) {
        for &m in &self.markers {
            state.set_visible(m, false);
        }
        if let Some(c) = self.cover {
            state.set_visible(c, !model.periscope_raised);
        }
        if let (Some(day), Some(night)) = (self.day, self.night) {
            state.set_visible(day, !model.night);
            state.set_visible(night, model.night);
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
        let dash = || "-".to_string();
        let set = |state: &mut UiState, id: Option<ItemId>, s: String| {
            if let Some(id) = id {
                state.set_text(id, s);
            }
        };
        set(
            state,
            self.ship,
            tdc.and_then(|t| t.target_name.clone()).unwrap_or_else(dash),
        );
        set(
            state,
            self.range,
            tdc.filter(|t| t.range > 0.0)
                .map_or_else(dash, |t| format!("{:.0} m", t.range)),
        );
        set(
            state,
            self.aob,
            tdc.map_or_else(dash, |t| aob_text(ui, t.angle_on_bow)),
        );
        set(
            state,
            self.speed,
            tdc.map_or_else(dash, |t| format!("{:.0} kn", t.target_speed)),
        );
        let gyro = tdc.map_or(0.0, |t| t.gyro_angle).rem_euclid(360.0).round() as i64 % 360;
        let digits = format("%03d", &[Arg::Int(gyro)]);
        for (id, c) in self.digits.iter().zip(digits.chars()) {
            state.set_text(*id, c.to_string());
        }
        for (i, &t) in self.launched.iter().enumerate() {
            state.set_visible(t, i < model.torpedoes_running);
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
        if let Some(m) = self.mark {
            state.set_value(m, usize::from(tdc.is_some_and(|t| t.locked)));
        }
        self.tubes.update(state, model);
    }
}

impl Optic {
    /// The measuring sheets' readouts (range: stadimeter; angle on bow; speed).
    fn update_sheets(&self, ui: &Ui, state: &mut UiState, model: &HudModel) {
        let tdc = model.tdc.as_ref();
        let ship = tdc
            .and_then(|t| t.target_name.clone())
            .unwrap_or("-".into());
        let st = model.stadimeter.clone().unwrap_or_default();
        let m = super::pages::string(ui, 2027);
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
    let side = if aob < 0.0 { 2704 } else { 2705 };
    let word = ui.strings.get(side).unwrap_or("");
    format!(
        "{:.0} {}",
        aob.abs(),
        word.split(';').next().unwrap_or(word)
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
        Tdc {
            tubes: find::node(tree, page, "Tubes")
                .map(|t| Tubes::bind(tree, t, hot))
                .unwrap_or_default(),
            torp_settings: f("Torp settings"),
            pattern_settings: f("FaT/LuT settings"),
            single: f("Tubes single sel"),
            salvo: f("Tubes salvo sel"),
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
        AttackMap {
            rows,
            target: find::id(tree, page, "Target"),
        }
    }

    fn update(&self, state: &mut UiState, model: &HudModel) {
        // A row per tube: the fore list for bow tubes, the aft list for stern tubes
        // (observed `I: T I (G7a)`).
        for &(i, aft, label, text) in &self.rows {
            let tube = model.tubes.get(i);
            let on = tube.is_some_and(|t| t.stern == aft);
            state.set_visible(label, on);
            state.set_visible(text, on);
            if let Some(t) = tube {
                state.set_text(text, t.torpedo.clone().unwrap_or_else(|| "-".into()));
            }
        }
        if let Some(t) = self.target {
            // The target symbol is turned by the game's attack plot; not drawn yet.
            state.set_visible(t, false);
        }
    }
}

/// Tool buttons of a map page (`Buttons` group) → [`HudCommand::MapTool`].
fn map_buttons(tree: &UiTree, page: NodeIndex, hot: &mut HashMap<ItemId, Hot>) {
    if let Some(b) = find::node(tree, page, "Buttons") {
        for (n, id, _) in find::children(tree, b) {
            let kind = tree.layout.items[n].kind;
            if matches!(
                kind,
                opensh_formats::menu::ItemKind::Button | opensh_formats::menu::ItemKind::CheckBox
            ) {
                hot.insert(
                    id,
                    Hot::Cmd(HudCommand::MapTool(find::name(tree, n).to_string())),
                );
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
}

/// The mission orders page.
#[derive(Debug, Default)]
pub(crate) struct Orders {
    briefing: Option<ItemId>,
    orders: Option<ItemId>,
    states: Option<ItemId>,
}

/// One station's pages and bound items.
#[derive(Debug, Default)]
pub(crate) struct StationView {
    pub pages: Vec<NodeIndex>,
    optic: Option<Optic>,
    tdc: Option<Tdc>,
    attack_map: Option<AttackMap>,
    pub nav: Option<NavMap>,
    orders: Option<Orders>,
    log: Option<CaptainLog>,
    pub radio: Option<Radio>,
    crew: Option<Crew>,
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
                }
                "page tdc" => v.tdc = Some(Tdc::bind(tree, p, hot)),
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
                    v.nav = Some(NavMap {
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

    pub fn update(&self, ui: &Ui, state: &mut UiState, model: &HudModel, ps: &PageState) {
        if let Some(o) = &self.optic {
            o.update(ui, state, model, ps.sheet);
        }
        if let Some(l) = &self.log {
            l.update(ui, state, model, ps.log_entry);
        }
        if let Some(r) = &self.radio {
            r.update(state, model, ps.radio_open);
        }
        if let Some(c) = &self.crew {
            c.update(ui, state, model);
        }
        // After the crew page, which hides the overlays' templates.
        if let Some(d) = &self.damage {
            d.update(ui, state, model);
        }
        if let Some(t) = &self.tdc {
            t.update(state, model, ps.pattern_dials);
        }
        if let Some(a) = &self.attack_map {
            a.update(state, model);
        }
        if let Some(n) = &self.nav
            && let Some(f) = n.night
        {
            state.set_visible(f, model.night);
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
                return Some(ViewArea {
                    rect,
                    circular: o.circular,
                });
            }
        }
        if let (Some((_, f, circular)), Some(p)) = (o.hole, page) {
            return Some(ViewArea {
                rect: Rect::new(p.x + f.x * p.w, p.y + f.y * p.h, f.w * p.w, f.h * p.h),
                circular,
            });
        }
        o.reticle.and_then(rect_of).map(|rect| ViewArea {
            rect,
            circular: true,
        })
    }
}

/// The largest see-through region (alpha below 192: GWX tints its periscope lens with a
/// half-transparent dark glass, alpha 129) of an item's first material,
/// as a fraction of the item, and whether it is round (fills about π/4 of its box). Found
/// on a coarse grid (4 texels), so good to a few pixels.
fn hole_of(vfs: &opensh_vfs::Vfs, tree: &UiTree, node: NodeIndex) -> Option<(Rect, bool)> {
    let mat = tree.layout.items[node].materials.first()?.as_ref()?;
    let bytes = vfs.read(&opensh_vfs::normalise(&mat.path)).ok()?;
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
    let mut seen = vec![false; gw * gh];
    let mut best: Option<(usize, [usize; 4])> = None;
    for start in 0..gw * gh {
        if !clear[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        let (mut count, mut bb) = (0, [gw, gh, 0, 0]);
        let mut stack = vec![start];
        while let Some(i) = stack.pop() {
            let (x, y) = (i % gw, i / gw);
            count += 1;
            bb = [bb[0].min(x), bb[1].min(y), bb[2].max(x), bb[3].max(y)];
            let mut push = |j: usize| {
                if clear[j] && !seen[j] {
                    seen[j] = true;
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
            best = Some((count, bb));
        }
    }
    let (count, [bx0, by0, bx1, by1]) = best?;
    let (bw, bh) = (bx1 - bx0 + 1, by1 - by0 + 1);
    // Too small to be the lens (stray clear texels).
    if count * 20 < gw * gh {
        return None;
    }
    let fill = count as f32 / (bw * bh) as f32;
    Some((
        Rect::new(
            bx0 as f32 / gw as f32,
            by0 as f32 / gh as f32,
            bw as f32 / gw as f32,
            bh as f32 / gh as f32,
        ),
        fill < 0.86,
    ))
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
}
