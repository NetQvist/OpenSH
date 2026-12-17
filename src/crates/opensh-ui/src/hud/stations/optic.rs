use super::*;

/// The items of an optics page (periscopes, UZO, binoculars).
#[derive(Debug, Default)]
pub(crate) struct Optic {
    pub(super) cover: Option<ItemId>,
    /// The periscope pages' sliding cover ([`super::super::scope`]).
    pub(super) scope_cover: Option<super::super::scope::ScopeCover>,
    /// The periscope lever's handle (frames: level, up, down).
    pub(super) lever: Option<ItemId>,
    pub(super) day: Option<ItemId>,
    /// The day surround's pictures on a page that draws its own frame (stock periscopes:
    /// `Black` under `Periscope.tga`; UZO: `Filter` under `uzo.tga`): kept placed for the
    /// opening but not drawn, as the observed lens rims are the frame's alone.
    pub(super) veiled: Vec<ItemId>,
    pub(super) night: Option<ItemId>,
    pub(super) zoom: Option<ItemId>,
    pub(super) notepad_modes: Vec<ItemId>,
    pub(super) sol_params: Option<ItemId>,
    pub(super) sheet_range: [Option<ItemId>; 5],
    pub(super) sheet_aob: Option<(ItemId, Option<ItemId>)>,
    pub(super) sheet_speed: [Option<ItemId>; 3],
    pub(super) get_angle: Option<ItemId>,
    pub(super) markers: Vec<ItemId>,
    pub(super) ship: Option<ItemId>,
    pub(super) range: Option<ItemId>,
    pub(super) aob: Option<ItemId>,
    pub(super) speed: Option<ItemId>,
    pub(super) expert: Option<ItemId>,
    pub(super) digits: Vec<ItemId>,
    /// The counter's last solved gyro angle (degrees), held while there is no solution.
    pub(super) held_gyro: std::cell::Cell<Option<i64>>,
    /// Launched-torpedo icons top first, with their material slot.
    pub(super) launched: Vec<(ItemId, usize)>,
    pub(super) sub_level: Option<(ItemId, Rect)>,
    pub(super) scope_level: Option<(ItemId, Rect)>,
    pub(super) glass: Option<ItemId>,
    pub(super) gradation: Option<(Rect, Vec<(f32, f32)>)>,
    pub(super) tubes: Tubes,
    pub(super) mark: Option<ItemId>,
    /// The card's tick and cross (`Accept/Reject`).
    pub(super) accept: Option<ItemId>,
    pub(super) reject: Option<ItemId>,
    /// Surround pieces: left, right, top, bottom (or one viewport item).
    pub(super) edges: [Option<ItemId>; 4],
    pub(super) viewport: Option<ItemId>,
    pub(super) circular: bool,
    /// The page's full-screen `Background` and the see-through hole in its art: the mods
    /// draw the optics frame as one picture.
    pub(super) hole: Option<(ItemId, Hole)>,
    /// The reticle bitmap (OAE): its square is the lens, the last fallback.
    pub(super) reticle: Option<ItemId>,
}

/// Six tube lamps, each with its "selected" twin, and the row labels.
#[derive(Debug, Default)]
pub(crate) struct Tubes {
    pub(super) lamps: Vec<(ItemId, Option<ItemId>)>,
    pub(super) aft_label: Option<ItemId>,
}

pub(super) const ROMAN: [&str; 8] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII"];

impl Tubes {
    pub(super) fn bind(tree: &UiTree, under: NodeIndex, hot: &mut HashMap<ItemId, Hot>) -> Tubes {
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
    pub(super) fn update(&self, state: &mut UiState, model: &HudModel) {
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
    pub(super) fn bind(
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
            Self::bind_solution(&mut o, tree, sol, hot);
        }
        Self::bind_levels(&mut o, tree, page);
        // The page's expert / casual targeting button, the chronometer's face (start, stop,
        // reset) and the launched-torpedo icons (select the torpedo the red needle times).
        if let Some(e) = o.expert {
            hot.insert(e, Hot::Page(PageCommand::ExpertTargeting));
        }
        if let Some(d) = find::node(tree, page, "Chrono").and_then(|c| find::id(tree, c, "Dial")) {
            hot.insert(d, Hot::Page(PageCommand::Chronometer));
        }
        for (i, &(icon, _)) in o.launched.iter().enumerate() {
            hot.insert(icon, Hot::Page(PageCommand::SelectTorpedo(i)));
        }
        // The torpedo panel: `Torpedoes` (OAE: `TorpedoesAttPer`, `TorpedoesUZO`, ...);
        // GWX keeps the buttons beside the group, so they are looked up page-wide.
        let torpedoes = find::children(tree, page)
            .into_iter()
            .find(|c| c.2.starts_with("torpedoes"))
            .map(|c| c.0);
        o.tubes = Tubes::bind(tree, torpedoes.unwrap_or(page), hot);
        // The periscope lever is held, not clicked ([`super::super::scope`]).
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
        o.scope_cover = super::super::scope::ScopeCover::bind(tree, page);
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

    /// The notepad's measuring sheets, the solution values, the gyro digits and Accept /
    /// Reject of the `Solution` group `sol`.
    fn bind_solution(o: &mut Optic, tree: &UiTree, sol: NodeIndex, hot: &mut HashMap<ItemId, Hot>) {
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

    /// The launched-torpedo icons and the periscope depth gauge.
    fn bind_levels(o: &mut Optic, tree: &UiTree, page: NodeIndex) {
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
    }

    pub(super) fn update(&self, ui: &Ui, state: &mut UiState, model: &HudModel, ps: &PageState) {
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
            state.set_value(l, super::super::scope::lever_frame(ps.scope_lever));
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
        // The targeting button names the mode in force: strings 2044 "Expert targeting"
        // (the player measures) and 2045 "Casual targeting" (the crew's estimate).
        if let Some(e) = self.expert {
            state.set_visible(e, true);
            state.set_text(
                e,
                ui.menu_string(if model.expert_targeting { 2044 } else { 2045 }),
            );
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
            state.set_tint(
                t,
                (model.torpedo_selected == Some(i)).then_some(SELECTED_TORPEDO),
            );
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
    pub(super) fn update_sheets(&self, ui: &Ui, state: &mut UiState, model: &HudModel) {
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

/// The tint of the launched-torpedo icon whose time the red needle shows.
const SELECTED_TORPEDO: [u8; 4] = [255, 150, 110, 255];

/// `%.0f` without a trailing `.0` for whole numbers.
pub(super) fn trim_float(v: f32) -> String {
    if (v - v.round()).abs() < 1e-3 {
        format!("{:.0}", v)
    } else {
        format!("{v:.1}")
    }
}

/// An angle on bow with its side word (`Port`/`Stb`, strings 2704/2705).
pub(super) fn aob_text(ui: &Ui, aob: f32) -> String {
    let side = if aob < 0.0 {
        super::super::PORT_STRING
    } else {
        super::super::STARBOARD_STRING
    };
    let word = ui.strings.get(side).unwrap_or("");
    format!(
        "{:.0} {}",
        aob.abs(),
        crate::format::first_alternative(word)
    )
}
