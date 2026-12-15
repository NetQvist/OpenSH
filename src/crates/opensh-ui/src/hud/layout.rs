//! The HUD page (`Page layout`): its binding by layout name and the strip's items set from
//! the model each frame (stations column, officers and order rows, title, instrument
//! pairs, readouts, clock and compression, silent running, stealth meter or visibility
//! report, message log).

use std::collections::HashMap;

use opensh_formats::menu::{ItemId, ItemKind};

use super::dials::{BoundDial, DialKind, angle_diff, set_dial};
use super::{
    Hot, Hud, HudCommand, HudModel, LogLine, Officer, PORT_STRING, STARBOARD_STRING, Station,
    TITLE_SECONDS, find, stations,
};
use crate::Ui;
use crate::format::{Arg, format};
use crate::state::UiState;
use crate::tree::{NodeIndex, Rect, UiTree};

/// Orange of the newest log line and of changing readouts (the layout's highlight
/// orange `0xE26522`, `notes/formats/menu-ini/README.md`).
const ORANGE: [u8; 4] = [0xE2, 0x65, 0x22, 0xFF];

/// The HUD page's items.
#[derive(Debug, Default)]
pub(super) struct Items {
    pub officers: Vec<(Officer, ItemId, Option<ItemId>)>,
    /// The chief engineer's second slot: (Maneuvers, Dive modes) buttons at one place
    /// ([`dive_slot`]); one shows at a time ([`dive_modes_shown`]).
    pub dive_slot: Option<(ItemId, ItemId)>,
    /// The stations column's station buttons.
    pub station_buttons: Vec<(ItemId, Station)>,
    pub popups: Vec<ItemId>,
    pub hidden: Vec<ItemId>,
    pub selection: Option<ItemId>,
    pub highlight: Option<ItemId>,
    /// The station title's group (`Title`: its dark box and text) and its text.
    pub title_group: Option<ItemId>,
    pub title: Option<ItemId>,
    /// The title's dark box, sized to the text ([`TitleBox::fit`]).
    pub title_box: Option<TitleBox>,
    pub messages: Option<NodeIndex>,
    pub msg_slider: Option<ItemId>,
    pub knots: Option<ItemId>,
    pub degrees: Option<ItemId>,
    pub side: Option<ItemId>,
    pub meters: Option<ItemId>,
    pub x_green: Option<ItemId>,
    pub x_red: Option<ItemId>,
    pub hour: Option<ItemId>,
    pub minute: Option<ItemId>,
    /// Instrument pairs sharing a place: (default, alternative) groups.
    pub pairs: [(Option<ItemId>, Option<ItemId>); 3],
    pub silent: Option<ItemId>,
    /// The stealth meter's levels, most urgent first, each with the minutes to detection
    /// it stands for (its name's number, data).
    pub stealth: Vec<(ItemId, f32)>,
    /// The mods' visibility report in the stealth meter's place (`Fog_*` levels): no fog,
    /// light, medium, medium with high winds, heavy.
    pub fog: [Option<ItemId>; 5],
    /// The bottom strip's groups (hidden on screens without it).
    pub strip: Vec<ItemId>,
    /// Items that show tooltips.
    pub tooltip_boxes: Vec<ItemId>,
}

/// Shows or hides an item if the layout has it.
fn show(st: &mut UiState, id: Option<ItemId>, on: bool) {
    if let Some(id) = id {
        st.set_visible(id, on);
    }
}

/// The stealth meter changes about twice a second (the observer's account), seconds.
const STEALTH_PERIOD: f64 = 0.5;

/// The level still held from the last update, if it is younger than [`STEALTH_PERIOD`].
fn stealth_held(last: Option<(f64, usize)>, now: f64) -> Option<usize> {
    last.filter(|&(at, _)| (0.0..STEALTH_PERIOD).contains(&(now - at)))
        .map(|(_, level)| level)
}

/// What the strip's texts were last made from, so each is formatted only when its value
/// changed: the value of each readout (as bits) and the message log's revision.
#[derive(Debug, Default)]
pub(super) struct Shown {
    values: HashMap<ItemId, u64>,
    log: Option<u64>,
    /// The stealth meter's level and the clock it was taken at ([`STEALTH_PERIOD`]).
    stealth: Option<(f64, usize)>,
}

impl Shown {
    /// Records `value` for `id`; whether it differs from the last one.
    fn changed(&mut self, id: ItemId, value: u64) -> bool {
        self.values.insert(id, value) != Some(value)
    }
}

/// Sets a readout's text (made by `text` only when `value` changed), orange while the
/// value is changing (observed).
fn readout(
    st: &mut UiState,
    shown: &mut Shown,
    id: Option<ItemId>,
    value: u64,
    text: impl FnOnce() -> String,
    moving: bool,
) {
    if let Some(id) = id {
        if shown.changed(id, value) {
            st.set_text(id, text());
        }
        st.set_text_highlight(id, moving.then_some((0, ORANGE)));
    }
}

/// The station title's dark box (`Title`'s `Bkgr`): the layout gives it 200 of 1024
/// canvas pixels whatever the title; the original draws it as wide as the text with the
/// text's inset on both sides (observed: "NAVIGATION MAP" in a box from x 0.045 to 0.17
/// of the screen, `notes/observed/ui/hud.md`, "Station title label").
#[derive(Debug, Clone, Copy)]
pub(super) struct TitleBox {
    /// The box item.
    pub id: ItemId,
    /// Its layout rectangle (canvas).
    pub rect: Rect,
    /// The text's left inset in the box (canvas pixels).
    pub inset: f32,
    /// The widest box: the text item's own width plus the inset.
    pub max_w: f32,
    /// The text's font (layout id).
    pub font: Option<u32>,
}

impl TitleBox {
    /// The box rectangle for a title `width` font pixels wide: inset, text, inset (the
    /// layout's own width while the font is not loaded).
    pub fn fit(&self, width: Option<f32>) -> Rect {
        let w = width.map_or(self.rect.w, |w| (w + 2.0 * self.inset).min(self.max_w));
        Rect { w, ..self.rect }
    }
}

/// The bits of a readout's value.
fn bits(v: f32) -> u64 {
    u64::from(v.to_bits())
}

impl Hud {
    /// The strip's frame from the model: hidden items, the strip itself, the stations
    /// column, officers and order rows, the station title and the instrument pairs.
    pub(super) fn update_bar(&mut self, ui: &Ui, model: &HudModel) {
        let st = &mut self.state;
        let it = &self.items;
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
        if let Some((maneuvers, dive)) = it.dive_slot {
            let dive_on = dive_modes_shown(model);
            st.set_visible(maneuvers, !dive_on);
            st.set_visible(dive, dive_on);
            // The layout parks the twin transparent: drawn at full colour when shown.
            st.set_tint(dive, dive_on.then_some([255; 4]));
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
            st.set_text(t, ui.menu_string(title));
        }
        if let Some(b) = it.title_box
            && self.title_age < TITLE_SECONDS
        {
            let text = ui.menu_string(title);
            let width = b.font.and_then(|f| ui.fonts.get(f)).map(|f| {
                crate::draw::text_lines(&text)
                    .iter()
                    .map(|l| f.line_width(l))
                    .fold(0.0, f32::max)
            });
            st.set_canvas_rect(b.id, Some(b.fit(width)));
        }
        if let Some(g) = it.title_group {
            st.set_visible(g, self.title_age < TITLE_SECONDS);
        }
        // Instrument pairs.
        for (i, &(a, b)) in it.pairs.iter().enumerate() {
            show(st, a, !self.alternative[i]);
            show(st, b, self.alternative[i]);
        }
    }

    /// The strip's values from the model: readouts, clock, compression, silent running,
    /// stealth meter or visibility report, message log and the dials' needles.
    pub(super) fn update_readouts(&mut self, ui: &Ui, model: &HudModel) {
        let st = &mut self.state;
        let shown = &mut self.shown;
        let it = &self.items;
        let target_speed = model.ordered_speed;
        let speed = model.speed.abs();
        readout(
            st,
            shown,
            it.knots,
            bits(speed),
            || format("%.0f", &[Arg::Float(f64::from(speed))]),
            target_speed.is_some_and(|t| (t - model.speed).abs() > 0.5),
        );
        let rudder = model.rudder.abs();
        readout(
            st,
            shown,
            it.degrees,
            bits(rudder),
            || format("%.0f", &[Arg::Float(f64::from(rudder))]),
            model
                .ordered_course
                .is_some_and(|c| angle_diff(c, model.heading).abs() > 1.0),
        );
        if let Some(side) = it.side {
            let starboard = model.rudder > 0.5;
            if shown.changed(side, u64::from(starboard)) {
                let id = if starboard {
                    STARBOARD_STRING
                } else {
                    PORT_STRING
                };
                let s = ui.strings.get(id).unwrap_or("");
                st.set_text(side, crate::format::first_alternative(s).to_string());
            }
        }
        let depth = model.depth.max(0.0);
        readout(
            st,
            shown,
            it.meters,
            bits(depth),
            || format("%.0f", &[Arg::Float(f64::from(depth))]),
            (model.ordered_depth - model.depth).abs() > 0.5,
        );
        if model.crush_warning()
            && let Some(m) = it.meters
        {
            st.set_text_highlight(m, Some((0, [0xFF, 0x20, 0x20, 0xFF])));
        }
        // Clock and compression.
        let minutes = (model.clock.rem_euclid(86_400.0) / 60.0) as i64;
        let (hour, minute) = (minutes / 60, minutes % 60);
        readout(
            st,
            shown,
            it.hour,
            hour as u64,
            || format("%02d", &[Arg::Int(hour)]),
            false,
        );
        readout(
            st,
            shown,
            it.minute,
            minute as u64,
            || format("%02d", &[Arg::Int(minute)]),
            false,
        );
        let x = model.compression;
        let red = compression_red(model.compression_at_max);
        for item in [it.x_green, it.x_red] {
            readout(st, shown, item, u64::from(x), || x.to_string(), false);
        }
        show(st, it.x_green, !red);
        show(st, it.x_red, red);
        // Silent running sign and stealth meter (levels listed loudest first).
        show(st, it.silent, model.silent_running);
        if it.fog.iter().any(Option::is_some) {
            // The packs rename the realism switch `NoNoiseMeter` "No visibility report"
            // (string 2325, data); GWX hides it deep (`HudModel::visibility_hidden`).
            let on = !model.noise_meter_hidden && !model.visibility_hidden;
            let shown = report_level(model.visibility, model.wind_speed);
            for (i, f) in it.fog.iter().enumerate() {
                if let Some(f) = *f {
                    st.set_visible(f, on && i == shown);
                }
            }
        }
        if !it.stealth.is_empty() {
            let level = match stealth_held(shown.stealth, self.clock) {
                Some(level) => level,
                None => {
                    let level = stealth_level(&it.stealth, model.detection_time);
                    shown.stealth = Some((self.clock, level));
                    level
                }
            };
            for (i, &(s, _)) in it.stealth.iter().enumerate() {
                st.set_visible(s, i == level && !model.noise_meter_hidden);
            }
        }
        // Message log (laid out again only on a new revision).
        if let Some(m) = it.messages
            && shown.log != Some(model.log.revision())
        {
            shown.log = Some(model.log.revision());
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
    }
}

/// One message log line: `hh:mm RO: text` (single spaces: the original's role and text
/// columns start about 12 and 24 px left of where double spaces put them, observed),
/// without the role column when the line has no role.
fn log_line(l: &LogLine) -> String {
    let text = l.text.replace('|', " ");
    if l.role.trim().is_empty() {
        format!("{:02}:{:02} {}", l.time.0, l.time.1, text)
    } else {
        format!("{:02}:{:02} {}: {}", l.time.0, l.time.1, l.role, text)
    }
}

/// Binds the HUD page.
pub(super) fn bind(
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
    bind_stations_column(tree, page, hot, &mut it);
    bind_order_rows(tree, page, hot, &mut it);
    bind_officers(tree, page, hot, &mut it);
    let title = find::path(tree, page, &["Title", "Title"]);
    it.title = title.map(|n| tree.layout.items[n].id);
    it.title_group = title
        .and_then(|n| tree.nodes[n].parent)
        .filter(|&g| g != page)
        .map(|g| tree.layout.items[g].id);
    it.title_box = title.and_then(|t| {
        let g = tree.nodes[t].parent.filter(|&g| g != page)?;
        let b = find::child(tree, g, "Bkgr")?;
        let (rect, text) = (tree.nodes[b].rect?, tree.nodes[t].rect?);
        let inset = (text.x - rect.x).max(0.0);
        Some(TitleBox {
            id: tree.layout.items[b].id,
            rect,
            inset,
            max_w: text.w + inset,
            font: tree.layout.items[t].font,
        })
    });
    bind_messages(tree, page, hot, &mut it);
    let feedback = bind_feedback(tree, page, dials, hot, &mut it);
    bind_stealth(tree, page, &mut it);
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

/// The stations column (`Group shortcuts`): station buttons, other buttons as shortcuts.
fn bind_stations_column(
    tree: &UiTree,
    page: NodeIndex,
    hot: &mut HashMap<ItemId, Hot>,
    it: &mut Items,
) {
    let Some(col) = find::node(tree, page, "Group shortcuts") else {
        return;
    };
    for (n, id, name) in find::children(tree, col) {
        if tree.layout.items[n].kind != ItemKind::Button {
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

/// Order rows: the groups under `Group orders`.
fn bind_order_rows(tree: &UiTree, page: NodeIndex, hot: &mut HashMap<ItemId, Hot>, it: &mut Items) {
    let Some(g) = find::node(tree, page, "Group orders") else {
        return;
    };
    for (n, id, _) in find::children(tree, g) {
        it.popups.push(id);
        for (c, cid, _) in find::children(tree, n) {
            bind_menu_button(tree, page, c, cid, hot, &mut it.hidden);
            bind_supply_report(tree, c, cid, hot);
        }
    }
}

/// Officers (`Group officers`) and their category rows.
fn bind_officers(tree: &UiTree, page: NodeIndex, hot: &mut HashMap<ItemId, Hot>, it: &mut Items) {
    let Some(g) = find::node(tree, page, "Group officers") else {
        return;
    };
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
            if let Some(slot) = dive_slot(tree, m, hot) {
                it.dive_slot = Some(slot);
            }
        }
        hot.insert(id, Hot::Officer(o));
        it.officers
            .push((o, id, menu.map(|m| tree.layout.items[m].id)));
    }
}

/// The message log (`Group messages`) with its slider and scroll buttons.
fn bind_messages(tree: &UiTree, page: NodeIndex, hot: &mut HashMap<ItemId, Hot>, it: &mut Items) {
    let Some(g) = find::node(tree, page, "Group messages") else {
        return;
    };
    it.messages = find::node(tree, g, "Messages");
    it.msg_slider = find::id(tree, g, "MsgSlider");
    if let Some(u) = find::id(tree, g, "UpBtnSlider") {
        hot.insert(u, Hot::LogScroll(-1));
    }
    if let Some(d) = find::id(tree, g, "DownBtnSlider") {
        hot.insert(d, Hot::LogScroll(1));
    }
}

/// The quick controls (`Group feedback`): readouts, compression buttons, instrument pairs
/// and their toggles. Returns the group.
fn bind_feedback(
    tree: &UiTree,
    page: NodeIndex,
    dials: &[BoundDial],
    hot: &mut HashMap<ItemId, Hot>,
    it: &mut Items,
) -> Option<NodeIndex> {
    // OAE has two groups of that name: a slide-out compass panel first, then the quick
    // controls (the one with the readouts).
    let fb = tree
        .subtree(page)
        .into_iter()
        .filter(|&n| find::name(tree, n).eq_ignore_ascii_case("Group feedback"))
        .min_by_key(|&n| find::node(tree, n, "Knots val").is_none())?;
    // GWX nests big compass dials (640x640, `Group feedback`, `Large Compass`) in the
    // strip's group, far above it: overlays the strip opens on demand (Likely), hidden
    // by default.
    if let Some(strip) = tree.nodes[fb].rect {
        for &c in &tree.nodes[fb].children {
            if tree.layout.items[c].kind == ItemKind::Group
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
    it.pairs = instrument_pairs(tree, page, fb, dials);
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
    Some(fb)
}

/// Instrument pairs: dial groups of the quick controls `fb` that share a place; the
/// first of each pair is the observed default (telegraph, compass, fine depth).
fn instrument_pairs(
    tree: &UiTree,
    page: NodeIndex,
    fb: NodeIndex,
    dials: &[BoundDial],
) -> [(Option<ItemId>, Option<ItemId>); 3] {
    let group_of = |kind: DialKind, deep: Option<bool>| {
        dials
            .iter()
            .filter(|d| d.kind == kind)
            .filter(|d| deep.is_none_or(|deep| (d.def.values.1 > 100.0) == deep))
            .filter_map(|d| d.group)
            .find(|&g| tree.nodes[g].root == page && is_under(tree, g, fb))
            .map(|g| tree.layout.items[g].id)
    };
    let mut pairs = [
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
    // compass (its own place in the strip, both shown in the observer's side-by-side
    // screenshot with GWX, 2026-12-12).
    for pair in &mut pairs {
        if let (Some(a), Some(b)) = *pair
            && !same_place(tree, a, b)
        {
            *pair = (None, None);
        }
    }
    pairs
}

/// Silent running sign, stealth meter or the mods' visibility report (GWX moves both into
/// `Group messages` and renames the bar group).
fn bind_stealth(tree: &UiTree, page: NodeIndex, it: &mut Items) {
    let bar = find::node(tree, page, "Group msg top bar").unwrap_or(page);
    it.silent = ["Sillent running", "Silent running"]
        .iter()
        .find_map(|n| find::id(tree, bar, n));
    let meter = find::node(tree, bar, "Stealthmeter");
    // The mods' visibility report: levels named `Fog_*` (OAE adds `;` to the names).
    let fog_name = |n: &str| crate::format::first_alternative(n).trim().to_string();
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
        let numbered = levels.iter().all(|l| l.0.is_some());
        if numbered {
            levels.sort_by_key(|l| l.0);
        }
        let n = levels.len();
        it.stealth = levels
            .into_iter()
            .enumerate()
            .map(|(i, (minutes, id))| {
                let minutes = match minutes.filter(|_| numbered) {
                    Some(m) => m as f32,
                    None => STOCK_STEALTH_MINUTES
                        .get(i + STOCK_STEALTH_MINUTES.len().saturating_sub(n))
                        .copied()
                        .unwrap_or(f32::INFINITY),
                };
                (id, minutes)
            })
            .collect();
    }
}

/// The stock stealth meter's levels in minutes to detection, most urgent first (their
/// names, `3 min - highest` .. `1000 min - lowest`): the fallback for a meter whose levels
/// carry no numbers (OAE renames them), by position from the quiet end.
const STOCK_STEALTH_MINUTES: [f32; 5] = [3.0, 5.0, 15.0, 30.0, 1000.0];

/// The stealth meter's level for `detection` seconds until an enemy detects the boat:
/// the first (most urgent) level whose minutes reach it; with no enemy in reach, or a
/// longer time, the last (quietest). Levels as [`Items::stealth`].
pub(super) fn stealth_level(levels: &[(ItemId, f32)], detection: Option<f32>) -> usize {
    let last = levels.len().saturating_sub(1);
    let Some(minutes) = detection.map(|s| s.max(0.0) / 60.0) else {
        return last;
    };
    levels
        .iter()
        .position(|&(_, m)| minutes <= m)
        .unwrap_or(last)
}

/// True if the groups `a` and `b` overlap by more than half of the smaller one's width
/// (an instrument pair drawn in one place).
fn same_place(tree: &UiTree, a: ItemId, b: ItemId) -> bool {
    let rect = |id| tree.node(id).and_then(|n| tree.nodes[n].rect);
    let (Some(ra), Some(rb)) = (rect(a), rect(b)) else {
        return true;
    };
    let overlap = ra.right().min(rb.right()) - ra.x.max(rb.x);
    overlap > 0.5 * ra.w.min(rb.w)
}

/// The visibility report's level for a visibility (metres; unknown: no fog): the mission
/// fog level the visibility is nearest to (`opensh_core::visibility::nearest_fog_level`,
/// the weather's and the sensors' table), so each mission level reads as its own name.
/// GWX's strings 5014–5017 name them no fog, haze, medium fog, heavy fog. The high-winds
/// variant (same text in both mods) comes from [`report_level`]. Levels: 0 no fog, 1 haze,
/// 2 medium, 3 medium with high winds, 4 heavy.
pub fn fog_level(visibility: Option<f32>) -> usize {
    /// The report level of each mission fog level (none, light, moderate, heavy).
    const REPORT: [usize; 4] = [0, 1, 2, 4];
    visibility.map_or(0, |v| {
        REPORT[opensh_core::visibility::nearest_fog_level(f64::from(v)).min(REPORT.len() - 1)]
    })
}

/// From this wind (m/s) a medium fog shows the report's high-winds level
/// (`Fog_Medium_High_Winds`; mod-pack documentation, clean-room rewrite,
/// `oae/stiebler-4c-patch`: medium fog "wind 9+ m/s", GWX's report derived from it).
pub const HIGH_WINDS: f32 = 9.0;

/// The visibility report's level with the wind: [`fog_level`], medium fog in a wind of
/// [`HIGH_WINDS`] or more the high-winds level (3).
pub fn report_level(visibility: Option<f32>, wind_speed: Option<f32>) -> usize {
    match fog_level(visibility) {
        2 if wind_speed.is_some_and(|w| w >= HIGH_WINDS) => 3,
        level => level,
    }
}

fn is_under(tree: &UiTree, mut n: NodeIndex, ancestor: NodeIndex) -> bool {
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

/// GWX's bottled-oxygen dial's tooltip (*data*: string 4989 "Non-renewable bottled oxygen
/// supply"), asked as the chief's "CO2 Level".
const BOTTLED_OXYGEN_TIP: u32 = 4989;

/// The supply gauges outside the order rows (GWX's `Gauges` groups on its station pages:
/// `Fuel gauge` 2819, `CA dial` 2822, `O2 dial` 4989): a click on a gauge, or on its needle,
/// asks the chief engineer for that report, whoever's menu is open. Items already bound
/// (the stock and OAE report row) keep their binding.
pub(super) fn bind_supply_gauges(tree: &UiTree, hot: &mut HashMap<ItemId, Hot>) {
    for (n, item) in tree.layout.items.iter().enumerate() {
        if item.kind != ItemKind::BitmapArray || hot.contains_key(&item.id) {
            continue;
        }
        let order = match item.tooltip_text {
            Some(BOTTLED_OXYGEN_TIP) => "CO2 Level",
            Some(t) => match SUPPLY_REPORTS.iter().find(|(id, _)| *id == t) {
                Some((_, o)) => o,
                None => continue,
            },
            None => continue,
        };
        let ask = Hot::Cmd(HudCommand::OfficerOrder {
            officer: Officer::ChiefEngineer,
            order: order.to_string(),
        });
        for &c in &tree.nodes[n].children {
            hot.entry(tree.layout.items[c].id)
                .or_insert_with(|| ask.clone());
        }
        hot.insert(item.id, ask);
    }
}

/// Binds an order row's item with a [`SUPPLY_REPORTS`] tooltip as that order.
fn bind_supply_report(tree: &UiTree, n: NodeIndex, id: ItemId, hot: &mut HashMap<ItemId, Hot>) {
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
    tree: &UiTree,
    page: NodeIndex,
    n: NodeIndex,
    id: ItemId,
    hot: &mut HashMap<ItemId, Hot>,
    hidden: &mut Vec<ItemId>,
) {
    if tree.layout.items[n].kind != ItemKind::Button {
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

/// The chief engineer's "or" slot: the layout's transparent "Dive modes" button (string
/// 2802) shares its place with the "Maneuvers" button (2803) and has no order row of its
/// own in any set. The pair is returned and the twin made to open the Maneuvers row.
fn dive_slot(
    tree: &UiTree,
    menu: NodeIndex,
    hot: &mut HashMap<ItemId, Hot>,
) -> Option<(ItemId, ItemId)> {
    let kids = find::children(tree, menu);
    let (twin, twin_id, _) = kids.iter().find(|&&(n, _, _)| {
        find::transparent(tree, n)
            && find::name(tree, n)
                .to_ascii_lowercase()
                .ends_with("dive modes")
    })?;
    let place = tree.nodes[*twin].rect?;
    let (_, sib_id, _) = kids.iter().find(|&&(n, _, _)| {
        n != *twin && !find::transparent(tree, n) && tree.nodes[n].rect == Some(place)
    })?;
    let row = hot.get(sib_id).cloned()?;
    hot.insert(*twin_id, row);
    Some((*sib_id, *twin_id))
}

/// Which of the slot's two icons shows: "Dive modes" while the boat is surfaced (the bridge
/// can be manned), "Maneuvers" submerged (*ours*, the observer names the switch, not the
/// sides).
fn dive_modes_shown(model: &HudModel) -> bool {
    !model.unavailable.contains(&Station::Bridge)
}

/// The time compression readout is green while the factor can still go up and in the
/// layout's second colour (the data's red item, orange to the observer) at the highest
/// allowed. Paused shows the factor as it is (*ours*; the original's is unknown).
fn compression_red(at_max: bool) -> bool {
    at_max
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dive_modes_icon_follows_the_state() {
        let mut m = HudModel::default();
        assert!(dive_modes_shown(&m));
        m.unavailable.push(Station::Bridge);
        assert!(!dive_modes_shown(&m));
    }

    #[test]
    fn stealth_level_holds_for_half_a_second() {
        assert_eq!(stealth_held(None, 1.0), None);
        assert_eq!(stealth_held(Some((1.0, 2)), 1.4), Some(2));
        assert_eq!(stealth_held(Some((1.0, 2)), 1.5), None);
        assert_eq!(stealth_held(Some((1.0, 2)), 0.5), None, "clock went back");
    }

    #[test]
    fn compression_colour() {
        assert!(!compression_red(false));
        assert!(compression_red(true));
    }

    #[test]
    fn station_gauges_ask_the_chief() {
        use crate::tree::CanvasPolicy;
        use opensh_formats::menu::MenuLayout;
        // GWX's gauges group on a station page: the fuel gauge, the HP-air dial with its
        // needle, the bottled-oxygen dial, and a bitmap without a report.
        const L: &str = "[Main groups and pages]\r\nGroupsNo=1\r\n1=40;Page torpedo\r\n\r\n\
            [G40 I1]\r\nType=1027\r\nItemID=0x40000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\nName=Page torpedo\r\n\
            [G40 I2]\r\nType=1026\r\nItemID=0x40070000\r\nParentID=0x40000000\r\nPos=0,0,0,0\r\nName=Gauges\r\n\
            [G40 I3]\r\nType=1031\r\nItemID=0x40070003\r\nParentID=0x40070000\r\nPos=126,0,65,433\r\nName=Fuel gauge\r\nToolTipText=2819\r\n\
            [G40 I4]\r\nType=1031\r\nItemID=0x40070004\r\nParentID=0x40070000\r\nPos=78,-442,162,203\r\nName=CA dial\r\nToolTipText=2822\r\n\
            [G40 I5]\r\nType=1031\r\nItemID=0x3F420002\r\nParentID=0x40070004\r\nPos=72,-45,16,124\r\nName=CA level\r\n\
            [G40 I6]\r\nType=1031\r\nItemID=0x40070010\r\nParentID=0x40070000\r\nPos=78,-667,162,203\r\nName=O2 dial\r\nToolTipText=4989\r\n\
            [G40 I7]\r\nType=1031\r\nItemID=0x40070011\r\nParentID=0x40070000\r\nPos=0,0,10,10\r\nName=Bkgnd\r\n";
        let tree = UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto);
        let mut hot = HashMap::new();
        bind_supply_gauges(&tree, &mut hot);
        let ask = |order: &str| {
            Some(Hot::Cmd(HudCommand::OfficerOrder {
                officer: Officer::ChiefEngineer,
                order: order.into(),
            }))
        };
        let at = |id: u32| hot.get(&ItemId(id)).cloned();
        assert_eq!(at(0x40070003), ask("Fuel Level"));
        assert_eq!(at(0x40070004), ask("Compressed Air Level"));
        assert_eq!(at(0x3F420002), ask("Compressed Air Level"));
        assert_eq!(at(0x40070010), ask("CO2 Level"));
        assert_eq!(at(0x40070011), None);
    }

    #[test]
    fn stealth_meter_reads_minutes_to_detection() {
        let levels: Vec<(ItemId, f32)> = [3.0, 5.0, 15.0, 30.0, 1000.0]
            .iter()
            .enumerate()
            .map(|(i, &m)| (ItemId(i as u32), m))
            .collect();
        // No enemy in reach, however loud the boat: the quietest level (green).
        assert_eq!(stealth_level(&levels, None), 4);
        assert_eq!(stealth_level(&levels, Some(0.0)), 0);
        assert_eq!(stealth_level(&levels, Some(4.0 * 60.0)), 1);
        assert_eq!(stealth_level(&levels, Some(20.0 * 60.0)), 3);
        assert_eq!(stealth_level(&levels, Some(2000.0 * 60.0)), 4);
    }

    #[test]
    fn log_line_without_role() {
        let l = |role: &str| LogLine {
            time: (9, 5),
            role: role.into(),
            text: "Ship|spotted".into(),
        };
        assert_eq!(log_line(&l("WO")), "09:05 WO: Ship spotted");
        assert_eq!(log_line(&l("")), "09:05 Ship spotted");
    }

    #[test]
    fn fog_levels_follow_visibility() {
        assert_eq!(fog_level(None), 0);
        assert_eq!(fog_level(Some(30_000.0)), 0);
        assert_eq!(fog_level(Some(2_000.0)), 4);
    }

    #[test]
    fn each_mission_fog_level_reads_as_its_own_name() {
        let table = opensh_core::visibility::FOG_LEVEL_VISIBILITY_M;
        let want = [0, 1, 2, 4];
        for (level, v) in table.iter().enumerate() {
            assert_eq!(
                fog_level(Some(*v as f32)),
                want[level],
                "mission fog {level}"
            );
            let v = opensh_core::visibility::mission_visibility_m(level as i64, 0, 5.0, None, None);
            assert_eq!(
                fog_level(Some(v as f32)),
                want[level],
                "mission fog {level}, {v} m"
            );
        }
    }

    #[test]
    fn medium_fog_in_high_winds() {
        assert_eq!(report_level(Some(10_000.0), Some(HIGH_WINDS)), 3);
        assert_eq!(report_level(Some(10_000.0), Some(5.0)), 2);
        assert_eq!(report_level(Some(2_000.0), Some(15.0)), 4);
        assert_eq!(report_level(None, Some(15.0)), 0);
    }
}
