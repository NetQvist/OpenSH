use super::*;

/// The torpedo data computer page.
#[derive(Debug, Default)]
pub(crate) struct Tdc {
    pub(super) tubes: Tubes,
    pub(super) torp_settings: Option<ItemId>,
    pub(super) pattern_settings: Option<ItemId>,
    pub(super) single: Option<ItemId>,
    pub(super) salvo: Option<ItemId>,
    /// The knob faces' position labels (`Sel 1`..`Sel 8`): the single knob's tube numbers,
    /// the salvo knob's preset tubes.
    pub(super) single_marks: Vec<ItemId>,
    pub(super) salvo_marks: Vec<ItemId>,
    pub(super) pattern_switches: Option<ItemId>,
    /// The FaT/LuT buttons above the tube lamps (`Fat/Lut I`..), one per tube.
    pub(super) pattern_buttons: Vec<ItemId>,
    pub(super) auto_update: Option<ItemId>,
}

impl Tdc {
    pub(super) fn bind(tree: &UiTree, page: NodeIndex, hot: &mut HashMap<ItemId, Hot>) -> Tdc {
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
    pub(super) fn update(&self, state: &mut UiState, model: &HudModel, pattern_dials: bool) {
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
    pub(super) rows: Vec<(usize, bool, ItemId, ItemId)>,
    pub(super) target: Option<ItemId>,
    /// The `Scale` group's bar picture and its `Scale val` text, with their layout
    /// rectangles.
    pub(super) scale_bar: Option<(ItemId, Rect)>,
    pub(super) scale_text: Option<(ItemId, Rect)>,
}

impl AttackMap {
    pub(super) fn bind(
        tree: &UiTree,
        page: NodeIndex,
        hot: &mut HashMap<ItemId, Hot>,
    ) -> AttackMap {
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

    pub(super) fn update(&self, ui: &Ui, state: &mut UiState, model: &HudModel) {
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
                    .and_then(|k| super::super::weapons::torpedo_name(ui, k))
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
/// resolved from its layout name here, once ([`super::super::MapTool::from_layout_name`]).
pub(super) fn map_buttons(tree: &UiTree, page: NodeIndex, hot: &mut HashMap<ItemId, Hot>) {
    if let Some(b) = find::node(tree, page, "Buttons") {
        for (n, id, _) in find::children(tree, b) {
            let kind = tree.layout.items[n].kind;
            if matches!(
                kind,
                opensh_formats::menu::ItemKind::Button | opensh_formats::menu::ItemKind::CheckBox
            ) {
                let name = find::name(tree, n);
                let tip = tree.layout.items[n].tooltip_text;
                let cmd = match super::super::MapTool::from_button(name, tip) {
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
    pub(super) night: Option<ItemId>,
    /// The item whose rectangle is the chart (the night filter covers exactly it).
    pub chart: Option<NodeIndex>,
    /// Full-width art along the bottom (the mods' map table edge) that the chart ends at.
    pub table: Option<NodeIndex>,
    /// The tool buttons (`Buttons` group), in file order.
    pub tools: Vec<NodeIndex>,
    /// The night filter's picture, item and colour when the picture has no alpha: the map
    /// multiplies its chart by it and the page does not draw it ([`super::super::NightFilter`]).
    pub multiply: Option<(
        std::sync::Arc<opensh_formats::tga::Image>,
        NodeIndex,
        [u8; 4],
    )>,
}

/// The night filter's picture, when it has no alpha (an opaque picture: it multiplies the
/// chart), decoded for the map; `None` when it has alpha or cannot be read.
pub(super) fn multiply_filter(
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
    // A 16-bit picture decodes opaque whatever its alpha bit says
    // (`tga::Header::sixteen_bit_colour`).
    (header.alpha_bits() == 0 || header.sixteen_bit_colour())
        .then(|| (std::sync::Arc::new(image), node, tint))
}

/// The mission orders page.
#[derive(Debug, Default)]
pub(crate) struct Orders {
    pub(super) briefing: Option<ItemId>,
    pub(super) orders: Option<ItemId>,
    pub(super) states: Option<ItemId>,
}
