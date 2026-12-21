//! The mod options page (OpenSH's own; elsewhere a pack's optional mods are enabled by a
//! separate launcher): the data set's optional mods with their descriptions, one per
//! exclusive group, in the player's layer order, saved in the settings file and laid over
//! the data at the next start (`documentation/game/front-end.md`, "Mod options"). Built on
//! the options page like the graphics page ([`super::graphics`]): one row per option
//! ("`[x]` name", with the files it replaces once known), buttons that turn the selected
//! row on or off, clear the choice, move its layer (Previous / Next), Apply; a conflicts
//! view (the files more than one chosen mod supplies and which wins) and a mod sets view
//! (named choices with their data fingerprints). The layers are worked out off the
//! interface thread by the game's [`LayerInspector`]. Apply emits `SettingsChanged` with
//! the choice in [`crate::settings::ModSelection`].

use std::sync::Arc;

use opensh_formats::menu::{ItemId, ItemKind};

use super::controls::{
    ListPage, OPEN_BUTTON_WIDTH, VISIBLE_ROWS, add_button_under_video, add_list_page,
};
use super::frontend::{strings, text_of};
use super::own;
use super::{Action, Dialog, Nav, Screen, ScreenCtx};
use crate::format::{Arg, format};
use crate::hud::find;
use crate::state::UiEvent;

/// One optional mod as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModOptionRow {
    /// The name (saved in the settings file).
    pub name: String,
    /// A short description (may be empty).
    pub description: String,
    /// Exclusive group (at most one of a group is on).
    pub group: Option<String>,
    /// The options this one must be laid above (the catalogue's `after` field).
    pub after: Vec<String>,
    /// Its folder exists (an option not installed cannot be turned on).
    pub installed: bool,
}

/// A file more than one chosen mod supplies ([`LayerReport::conflicts`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LayerConflict {
    /// The file's path in the data.
    pub path: String,
    /// The mod whose copy is read (the highest layer).
    pub winner: String,
    /// The chosen mods whose copies it hides, bottom first.
    pub hidden: Vec<String>,
}

/// What the data looks like with a list of mods laid over it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LayerReport {
    /// Per mod laid over the data, bottom first: how many files of the layers below it
    /// replaces.
    pub overrides: Vec<(String, usize)>,
    /// The files more than one of the mods supplies, by path.
    pub conflicts: Vec<LayerConflict>,
    /// The data's fingerprint with these layers (the one multiplayer and replays compare).
    pub fingerprint: u64,
}

/// Works out a [`LayerReport`] for mods laid over the data in the given order (option
/// names, bottom first). Called off the interface thread; the game implements it.
pub trait LayerInspector: Send + Sync {
    /// The report, or why the layers could not be read.
    fn inspect(&self, layers: &[String]) -> Result<LayerReport, String>;
}

/// The game's [`LayerInspector`] as the page data holds it.
#[derive(Clone)]
pub struct InspectorRef(pub Arc<dyn LayerInspector>);

impl std::fmt::Debug for InspectorRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("InspectorRef")
    }
}

impl PartialEq for InspectorRef {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for InspectorRef {}

/// What the game hands the page: the data profile, its options in catalogue order, those
/// applied in this run and the inspector of layers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModOptionsData {
    /// The data profile's id (`gwx`): the settings file keeps one choice per profile.
    pub profile: String,
    /// The options in catalogue order.
    pub options: Vec<ModOptionRow>,
    /// The options laid over the data in this run, bottom layer first.
    pub applied: Vec<String>,
    /// Works out conflicts, replaced files and fingerprints (`None`: not offered).
    pub inspector: Option<InspectorRef>,
}

mod order;
mod sets;
mod worker;
pub use order::{Blocked, layer_order, layered, step, toggle};
use order::{count, fingerprint_text};
use worker::{Job, Worker};

/// The added items (ids free in the three data sets).
mod ids {
    /// The options list.
    pub const LIST: u32 = 0x6C01_00D0;
    /// "On / Off".
    pub const TOGGLE: u32 = 0x6C01_00D1;
    /// "None".
    pub const NONE: u32 = 0x6C01_00D2;
    /// "< Previous": the selected layer one place towards the bottom.
    pub const UP: u32 = 0x6C01_00D3;
    /// "Apply changes".
    pub const APPLY: u32 = 0x6C01_00D4;
    /// The status line.
    pub const STATUS: u32 = 0x6C01_00D5;
    /// The options page's button to this page.
    pub const OPEN: u32 = 0x6C01_00D6;
    /// "Next >": the selected layer one place towards the top.
    pub const DOWN: u32 = 0x6C01_00D7;
    /// "Conflicts".
    pub const CONFLICTS: u32 = 0x6C01_00D8;
    /// "Mod sets".
    pub const SETS: u32 = 0x6C01_00D9;
    /// "Save set".
    pub const SET_SAVE: u32 = 0x6C01_00DA;
    /// "Load set".
    pub const SET_LOAD: u32 = 0x6C01_00DB;
    /// "Delete set".
    pub const SET_DELETE: u32 = 0x6C01_00DC;
    /// The set name box (a copy of the save page's name box).
    pub const NAME: u32 = 0x6C01_00DD;
    /// "Mod list": back to the options.
    pub const BACK: u32 = 0x6C01_00DE;
    /// Every added item of the page.
    pub const PAGE: [u32; 14] = [
        LIST, TOGGLE, NONE, UP, APPLY, STATUS, DOWN, CONFLICTS, SETS, SET_SAVE, SET_LOAD,
        SET_DELETE, NAME, BACK,
    ];
    /// The options view's items.
    pub const OPTIONS: [u32; 9] = [LIST, STATUS, TOGGLE, NONE, APPLY, CONFLICTS, UP, DOWN, SETS];
    /// The conflicts view's items.
    pub const CONFLICTS_VIEW: [u32; 3] = [LIST, STATUS, BACK];
    /// The mod sets view's items.
    pub const SETS_VIEW: [u32; 7] = [LIST, STATUS, SET_LOAD, SET_DELETE, SET_SAVE, NAME, BACK];
}

/// The options page's "Mod options" button id.
pub const OPEN_BUTTON: u32 = ids::OPEN;

/// Adds the options page's "Mod options" button (a copy of "Video settings", right of the
/// "Graphics" button; once per interface) and shows it only when the data set has
/// optional mods.
pub(crate) fn add_open_button(cx: &mut ScreenCtx<'_>) {
    add_button_under_video(
        cx,
        ids::OPEN,
        "Mod options",
        2.0 * (OPEN_BUTTON_WIDTH + 10.0),
    );
    let label = cx.string(own::MOD_OPTIONS);
    cx.state.set_text(ItemId(ids::OPEN), label);
    let any = !cx.data.mod_options.options.is_empty();
    cx.state.set_visible(ItemId(ids::OPEN), any);
}

/// Shows or hides the page's items (the options page hides them).
pub(crate) fn show_items(cx: &mut ScreenCtx<'_>, on: bool) {
    for id in ids::PAGE {
        cx.state.set_visible(ItemId(id), on);
    }
}

/// Adds the set name box: a copy of the save page's name box (`NameEdit`), right of
/// "Save set" (once per interface; none when the layout has no such box).
fn add_name_box(cx: &mut ScreenCtx<'_>) {
    if cx.ui.tree.node(ItemId(ids::NAME)).is_some() {
        return;
    }
    let Some(page) = super::controls::template_button(cx).and_then(|b| b.parent) else {
        return;
    };
    let tree = &cx.ui.tree;
    let edit = tree
        .find_page("Page SaveInGame")
        .and_then(|p| find::in_pages(tree, &[p], "NameEdit").next())
        .map(|n| tree.layout.items[n].clone());
    let Some(mut e) = edit else {
        return;
    };
    e.id = ItemId(ids::NAME);
    e.parent = Some(page);
    e.name = Some("Mod set name".into());
    e.tooltip_text = None;
    if let Some(p) = e.pos.as_mut() {
        (p.x, p.y, p.w) = (330.0, 205.0, 230.0);
    }
    cx.ui.tree.push_item(e);
}

/// Which list the page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum View {
    /// The options in layer order.
    #[default]
    Options,
    /// The files more than one chosen mod supplies.
    Conflicts,
    /// The named mod sets of this data profile.
    Sets,
}

/// The mod options page.
#[derive(Debug, Default)]
pub struct ModOptions {
    view: View,
    /// The chosen options, bottom layer first.
    chosen: Vec<String>,
    /// Every option, bottom layer first.
    order: Vec<String>,
    /// The selected row of the options view.
    selected: Option<usize>,
    /// The selected row of the sets view.
    set_selected: Option<usize>,
    worker: Option<Worker>,
    /// The report of the layers it was worked out for.
    report: Option<(Vec<String>, Result<LayerReport, String>)>,
    /// The layers last asked for (their report not in yet).
    asked: Option<Vec<String>>,
    /// The sets' fingerprints: name, the layers they were worked out for, the result.
    fingerprints: Vec<(String, Vec<String>, Result<u64, String>)>,
}

impl ModOptions {
    fn option<'c>(cx: &'c ScreenCtx<'_>, name: &str) -> Option<&'c ModOptionRow> {
        cx.data
            .mod_options
            .options
            .iter()
            .find(|o| o.name.eq_ignore_ascii_case(name))
    }

    /// The report of the current layers, once worked out.
    fn current(&self) -> Option<&Result<LayerReport, String>> {
        self.report
            .as_ref()
            .filter(|(layers, _)| *layers == self.chosen)
            .map(|(_, r)| r)
    }

    /// Asks the worker for the current layers' report (unless it has it or asked).
    fn ask_current(&mut self) {
        if self.current().is_some() || self.asked.as_ref() == Some(&self.chosen) {
            return;
        }
        if let Some(w) = &self.worker {
            w.ask(Job::Current(self.chosen.clone()));
            self.asked = Some(self.chosen.clone());
        }
    }

    fn refresh(&self, cx: &mut ScreenCtx<'_>) {
        let rows = match self.view {
            View::Options => self.option_rows(cx),
            View::Conflicts => self.conflict_rows(cx),
            View::Sets => self.set_rows(cx),
        };
        let selected = match self.view {
            View::Options => self.selected,
            View::Conflicts => None,
            View::Sets => self.set_selected,
        };
        let list = ItemId(ids::LIST);
        cx.state.set_rows(list, rows);
        cx.state.select_row(list, selected, VISIBLE_ROWS);
    }

    fn option_rows(&self, cx: &ScreenCtx<'_>) -> Vec<String> {
        let report = self.current().and_then(|r| r.as_ref().ok());
        self.order
            .iter()
            .filter_map(|n| Self::option(cx, n))
            .map(|o| {
                let on = self.chosen.iter().any(|c| c.eq_ignore_ascii_case(&o.name));
                match (o.installed, on) {
                    (false, _) => {
                        let name =
                            format(&cx.string(own::NOT_INSTALLED_ROW), &[Arg::from(&o.name)]);
                        format!("[-]  {name}")
                    }
                    (true, true) => {
                        let replaced = report
                            .and_then(|r| r.overrides.iter().find(|(n, _)| *n == o.name))
                            .map(|&(_, k)| k);
                        match replaced {
                            Some(k) => {
                                let row = format(
                                    &cx.string(own::MOD_REPLACED_ROW),
                                    &[Arg::from(&o.name), count(k)],
                                );
                                format!("[x]  {row}")
                            }
                            None => format!("[x]  {}", o.name),
                        }
                    }
                    (true, false) => format!("[  ]  {}", o.name),
                }
            })
            .collect()
    }

    fn conflict_rows(&self, cx: &ScreenCtx<'_>) -> Vec<String> {
        let Some(Ok(r)) = self.current() else {
            return Vec::new();
        };
        let f = fingerprint_text(r.fingerprint);
        let first = format(&cx.string(own::MOD_FINGERPRINT_ROW), &[Arg::from(&f)]);
        let template = cx.string(own::MOD_CONFLICT_ROW);
        std::iter::once(first)
            .chain(r.conflicts.iter().map(|c| {
                let hidden = c.hidden.join(", ");
                format(
                    &template,
                    &[Arg::from(&c.path), Arg::from(&c.winner), Arg::from(&hidden)],
                )
            }))
            .collect()
    }

    fn status(cx: &mut ScreenCtx<'_>, text: &str) {
        cx.state.set_text(ItemId(ids::STATUS), text);
    }

    /// Shows menu line `id` on the status line.
    fn status_line(cx: &mut ScreenCtx<'_>, id: u32) {
        let text = cx.string(id);
        Self::status(cx, &text);
    }

    /// Shows menu line `id` with `args` on the status line.
    fn status_args(cx: &mut ScreenCtx<'_>, id: u32, args: &[Arg<'_>]) {
        let text = format(&cx.string(id), args);
        Self::status(cx, &text);
    }

    fn row(&self, cx: &ScreenCtx<'_>) -> Option<ModOptionRow> {
        self.selected
            .and_then(|i| self.order.get(i))
            .and_then(|n| Self::option(cx, n))
            .cloned()
    }

    fn describe(cx: &ScreenCtx<'_>, o: &ModOptionRow) -> String {
        let s = if o.description.is_empty() {
            cx.string(own::MOD_FOLDER)
        } else {
            o.description.clone()
        };
        if o.installed {
            s
        } else {
            format(&cx.string(own::NOT_INSTALLED), &[Arg::from(&s)])
        }
    }

    /// The conflicts view's status line: working, the count and the fingerprint, or why
    /// the layers could not be read.
    fn conflicts_status(&self, cx: &mut ScreenCtx<'_>) {
        if self.worker.is_none() {
            return Self::status_args(cx, own::MOD_LAYERS_FAILED, &[Arg::from("-")]);
        }
        match self.current() {
            None => Self::status_line(cx, own::MOD_WORKING),
            Some(Err(e)) => {
                let e = e.clone();
                Self::status_args(cx, own::MOD_LAYERS_FAILED, &[Arg::from(&e)]);
            }
            Some(Ok(r)) if r.conflicts.is_empty() => Self::status_line(cx, own::MOD_NO_CONFLICTS),
            Some(Ok(r)) => {
                let n = r.conflicts.len();
                Self::status_args(cx, own::MOD_CONFLICTS_FOUND, &[count(n)]);
            }
        }
    }

    /// Shows `view`: its items, title, rows and status line.
    fn show(&mut self, cx: &mut ScreenCtx<'_>, view: View) {
        self.view = view;
        let (items, title): (&[u32], String) = match view {
            View::Options => (&ids::OPTIONS, cx.string(own::MOD_OPTIONS_TITLE)),
            View::Conflicts => (
                &ids::CONFLICTS_VIEW,
                cx.string(own::MOD_CONFLICTS).to_uppercase(),
            ),
            View::Sets => (&ids::SETS_VIEW, cx.string(own::MOD_SETS).to_uppercase()),
        };
        for id in ids::PAGE {
            cx.state.set_visible(ItemId(id), items.contains(&id));
        }
        if let Some(t) = cx.item_by_text(strings::OPTIONS, Some(ItemKind::StaticText)) {
            cx.state.set_text(t, title);
        }
        match view {
            View::Options => {
                self.ask_current();
                let installed = cx.data.mod_options.options.iter().any(|o| o.installed);
                Self::status_line(
                    cx,
                    if installed {
                        own::SELECT_MOD
                    } else {
                        own::NO_MOD_FOLDERS
                    },
                );
            }
            View::Conflicts => {
                self.ask_current();
                self.conflicts_status(cx);
            }
            View::Sets => {
                self.set_selected = None;
                let sets = Self::sets(cx);
                if let Some(w) = &self.worker {
                    for s in &sets {
                        let layers = Self::set_layers(cx, s);
                        let known = self
                            .fingerprints
                            .iter()
                            .any(|(n, l, _)| *n == s.name && *l == layers);
                        if !known {
                            w.ask(Job::Set(s.name.clone(), layers));
                        }
                    }
                }
                let name = Self::free_name(cx);
                cx.state.set_text(ItemId(ids::NAME), name);
                Self::status_line(
                    cx,
                    if sets.is_empty() {
                        own::MOD_NO_SETS
                    } else {
                        own::MOD_SETS_HELP
                    },
                );
            }
        }
        self.refresh(cx);
    }

    /// The chosen options or the order changed: the main list and the next report.
    fn changed(&mut self, cx: &mut ScreenCtx<'_>) {
        self.ask_current();
        self.refresh(cx);
    }

    fn move_layer(&mut self, cx: &mut ScreenCtx<'_>, down: bool) {
        let Some(o) = self.row(cx) else {
            Self::status_line(cx, own::SELECT_MOD_FIRST);
            return;
        };
        match step(&cx.data.mod_options.options, &self.order, &o.name, down) {
            Ok(order) => {
                self.order = order;
                self.chosen = layered(&self.order, &self.chosen);
                let at = self.order.iter().position(|n| *n == o.name);
                self.selected = at;
                self.changed(cx);
                let n = self.order.len();
                Self::status_args(
                    cx,
                    own::MOD_MOVED,
                    &[Arg::from(&o.name), count(at.map_or(0, |i| i + 1)), count(n)],
                );
            }
            Err(Blocked::Edge) => Self::status_line(cx, own::MOD_CANNOT_MOVE),
            Err(Blocked::Requires { later, earlier }) => Self::status_args(
                cx,
                own::MOD_MUST_FOLLOW,
                &[Arg::from(&later), Arg::from(&earlier)],
            ),
        }
    }

    fn apply(&mut self, cx: &mut ScreenCtx<'_>) {
        let profile = cx.data.mod_options.profile.clone();
        let catalogue: Vec<String> = cx
            .data
            .mod_options
            .options
            .iter()
            .map(|o| o.name.clone())
            .collect();
        let m = &mut cx.data.settings.mod_options;
        if self.chosen.is_empty() {
            m.chosen.remove(&profile);
        } else {
            m.chosen.insert(profile.clone(), self.chosen.clone());
        }
        if self.order == catalogue {
            m.order.remove(&profile);
        } else {
            m.order.insert(profile, self.order.clone());
        }
        cx.emit(Action::SettingsChanged(cx.data.settings.clone()));
        let applied = &cx.data.mod_options.applied;
        let same = applied.len() == self.chosen.len()
            && applied
                .iter()
                .zip(&self.chosen)
                .all(|(a, b)| a.eq_ignore_ascii_case(b));
        Self::status_line(
            cx,
            if same {
                own::SAVED_IN_EFFECT
            } else {
                own::SAVED_NEXT_START
            },
        );
    }
}

impl Screen for ModOptions {
    fn name(&self) -> &'static str {
        "mod options"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "Page settings"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        add_list_page(
            cx,
            &ListPage {
                list: (ids::LIST, "Mod options list"),
                status: (ids::STATUS, "Mod options status"),
                buttons: &[
                    (ids::TOGGLE, "Mod on off", None, (88.0, 250.0)),
                    (ids::NONE, "Mod none", None, (330.0, 250.0)),
                    (ids::APPLY, "Mod apply", Some(strings::APPLY), (88.0, 205.0)),
                    (ids::CONFLICTS, "Mod conflicts", None, (330.0, 205.0)),
                    (ids::UP, "Mod previous", None, (88.0, 160.0)),
                    (ids::DOWN, "Mod next", None, (330.0, 160.0)),
                    (ids::SETS, "Mod sets", None, (88.0, 115.0)),
                    (ids::BACK, "Mod list", None, (330.0, 115.0)),
                    (ids::SET_LOAD, "Mod set load", None, (88.0, 250.0)),
                    (ids::SET_DELETE, "Mod set delete", None, (330.0, 250.0)),
                    (ids::SET_SAVE, "Mod set save", None, (88.0, 205.0)),
                ],
            },
        );
        add_name_box(cx);
        let title = cx.string(own::MOD_OPTIONS_TITLE);
        super::controls::enter_list_page(cx, &ids::PAGE, &title);
        let labels = [
            (ids::TOGGLE, cx.string(own::ON_OFF)),
            (ids::NONE, cx.string(own::NO_MOD)),
            (ids::UP, format!("< {}", cx.string(strings::PREVIOUS))),
            (ids::DOWN, format!("{} >", cx.string(strings::NEXT))),
            (ids::CONFLICTS, cx.string(own::MOD_CONFLICTS)),
            (ids::SETS, cx.string(own::MOD_SETS)),
            (ids::BACK, cx.string(own::MOD_LIST)),
            (ids::SET_SAVE, cx.string(own::MOD_SET_SAVE)),
            (ids::SET_LOAD, cx.string(own::MOD_SET_LOAD)),
            (ids::SET_DELETE, cx.string(own::MOD_SET_DELETE)),
        ];
        for (id, label) in labels {
            cx.state.set_text(ItemId(id), label);
        }
        let data = &cx.data.mod_options;
        let settings = &cx.data.settings.mod_options;
        let saved = settings
            .order
            .get(&data.profile)
            .cloned()
            .unwrap_or_default();
        self.order = layer_order(&data.options, &saved);
        let chosen = settings
            .chosen
            .get(&data.profile)
            .cloned()
            .unwrap_or_default();
        self.chosen = layered(&self.order, &chosen);
        if self.worker.is_none() {
            self.worker = data.inspector.clone().and_then(Worker::start);
        }
        self.show(cx, View::Options);
    }

    fn tick(&mut self, cx: &mut ScreenCtx<'_>) {
        let Some(w) = &self.worker else { return };
        let finished = w.finished();
        if finished.is_empty() {
            return;
        }
        for (job, result) in finished {
            match job {
                Job::Current(layers) => {
                    if let Err(e) = &result {
                        tracing::warn!("mod options: layers {layers:?}: {e}");
                    }
                    if self.asked.as_ref() == Some(&layers) {
                        self.asked = None;
                    }
                    self.report = Some((layers, result));
                }
                Job::Set(name, layers) => {
                    self.fingerprints.retain(|(n, ..)| *n != name);
                    let f = result.map(|r| r.fingerprint);
                    self.fingerprints.push((name, layers, f));
                }
            }
        }
        self.refresh(cx);
        if self.view == View::Conflicts {
            self.conflicts_status(cx);
        }
    }

    fn back(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        if self.view == View::Options {
            return Nav::Pop;
        }
        self.show(cx, View::Options);
        Nav::Stay
    }

    fn dialog(&mut self, cx: &mut ScreenCtx<'_>, tag: &'static str, button: usize) -> Nav {
        if tag == "delete mod set" && button == 0 {
            self.delete_set(cx);
        }
        Nav::Stay
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match (self.view, event) {
            (View::Options, UiEvent::Selected { item, row }) if item.0 == ids::LIST => {
                self.selected = (*row < self.order.len()).then_some(*row);
                if let Some(o) = self.row(cx) {
                    let text = Self::describe(cx, &o);
                    Self::status(cx, &text);
                }
            }
            (View::Sets, UiEvent::Selected { item, row }) if item.0 == ids::LIST => {
                let sets = Self::sets(cx);
                self.set_selected = (*row < sets.len()).then_some(*row);
                if let Some(s) = self.set_selected.and_then(|i| sets.get(i)) {
                    cx.state.set_text(ItemId(ids::NAME), s.name.clone());
                    let mods = if s.chosen.is_empty() {
                        "-".to_string()
                    } else {
                        s.chosen.join(", ")
                    };
                    Self::status_args(cx, own::MOD_SET_DETAIL, &[Arg::from(&mods)]);
                }
            }
            (_, UiEvent::Clicked(id)) => return self.clicked(cx, *id),
            (View::Sets, UiEvent::TextSubmitted(id)) if id.0 == ids::NAME => self.save_set(cx),
            _ => {}
        }
        Nav::Stay
    }
}

impl ModOptions {
    fn clicked(&mut self, cx: &mut ScreenCtx<'_>, id: ItemId) -> Nav {
        match id.0 {
            ids::TOGGLE => {
                let Some(o) = self.row(cx) else {
                    Self::status_line(cx, own::SELECT_MOD_FIRST);
                    return Nav::Stay;
                };
                if !o.installed {
                    let text = Self::describe(cx, &o);
                    Self::status(cx, &text);
                    return Nav::Stay;
                }
                let (on, off) = toggle(&cx.data.mod_options.options, &self.chosen, &o.name);
                self.chosen = layered(&self.order, &on);
                self.changed(cx);
                let text = match off.first() {
                    Some(first) => format(&cx.string(own::TURNED_OFF), &[Arg::from(first)]),
                    None => Self::describe(cx, &o),
                };
                Self::status(cx, &text);
            }
            ids::NONE => {
                self.chosen.clear();
                self.changed(cx);
                Self::status_line(cx, own::NO_MODS_CHOSEN);
            }
            ids::UP => self.move_layer(cx, false),
            ids::DOWN => self.move_layer(cx, true),
            ids::CONFLICTS => self.show(cx, View::Conflicts),
            ids::SETS => self.show(cx, View::Sets),
            ids::BACK => self.show(cx, View::Options),
            ids::SET_SAVE => self.save_set(cx),
            ids::SET_LOAD => self.load_set(cx),
            ids::SET_DELETE => {
                let Some(set) = self.selected_set(cx) else {
                    Self::status_line(cx, own::MOD_SELECT_SET);
                    return Nav::Stay;
                };
                return Nav::Ask(Dialog {
                    tag: "delete mod set",
                    title: String::new(),
                    text: format(&cx.string(own::MOD_DELETE_ASK), &[Arg::from(&set.name)]),
                    buttons: vec![cx.string(strings::YES), cx.string(strings::NO)],
                });
            }
            _ if self.view == View::Options
                && (id.0 == ids::APPLY || text_of(cx, id) == Some(strings::APPLY)) =>
            {
                self.apply(cx);
            }
            _ => {}
        }
        Nav::Stay
    }
}

#[cfg(test)]
mod tests;
