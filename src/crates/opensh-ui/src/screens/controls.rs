//! The controls page (OpenSH's own; the original's options have no key remapping, only
//! the keyboard language): every command OpenSH implements with its keys, a key changed
//! by selecting the command, "Change key" and pressing the new key, written to the key
//! overrides file (`keys.ini`) by the game. Built on the options page (`Page settings`) in
//! its style: the page's language selectors and buttons are hidden, a copy of the saved
//! careers list (`ListCareer`) holds the commands, copies of the page's buttons the
//! actions; the button labels are ours (English; the data has no strings for them).

use opensh_formats::menu::{ItemId, ItemKind};

use super::frontend::{profile_line, strings, text_of};
use super::own;
use super::{Action, Nav, Screen, ScreenCtx};
use crate::format::{Arg, format};
use crate::hud::find;
use crate::state::UiEvent;

/// One command on the controls page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyRow {
    /// The command's name as in the data (`Rise_periscope`).
    pub command: String,
    /// The menu string of the command's text, if the data gives one.
    pub text: Option<u32>,
    /// Its keys now (names as in the overrides file: `Shift+F5`).
    pub keys: Vec<String>,
    /// The data set's own keys.
    pub defaults: Vec<String>,
}

impl KeyRow {
    /// The row's label: the data's text, else the command's name with spaces.
    fn label(&self, cx: &ScreenCtx<'_>) -> String {
        self.text
            .map(|t| cx.string(t))
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| self.command.replace('_', " "))
    }
}

/// The added items (ids free in the three data sets).
mod ids {
    /// The commands list.
    pub const LIST: u32 = 0x6C01_00F0;
    /// "Change key".
    pub const CHANGE: u32 = 0x6C01_00F1;
    /// "Clear".
    pub const CLEAR: u32 = 0x6C01_00F2;
    /// "Defaults".
    pub const DEFAULTS: u32 = 0x6C01_00F3;
    /// "Apply changes".
    pub const APPLY: u32 = 0x6C01_00F4;
    /// The status line.
    pub const STATUS: u32 = 0x6C01_00F5;
    /// The options page's button to this page.
    pub const OPEN: u32 = 0x6C01_00F6;
    /// Every added item of the controls page.
    pub const PAGE: [u32; 6] = [LIST, CHANGE, CLEAR, DEFAULTS, APPLY, STATUS];
}

/// The options page's "Controls" button id.
pub const OPEN_BUTTON: u32 = ids::OPEN;

/// Rows the list shows at once.
pub(super) const VISIBLE_ROWS: usize = 12;

/// The template button of the options page (its "Video settings").
pub(super) fn template_button(cx: &ScreenCtx<'_>) -> Option<opensh_formats::menu::Item> {
    let id = cx.item_by_text(strings::VIDEO, Some(ItemKind::Button))?;
    let node = cx.ui.tree.node(id)?;
    Some(cx.ui.tree.layout.items[node].clone())
}

/// A copy of `template` as item `id` at `(x, y, w)` (layout units of the page).
pub(super) fn placed(
    template: &opensh_formats::menu::Item,
    id: u32,
    name: &str,
    text: Option<u32>,
    (x, y, w): (f32, f32, f32),
) -> opensh_formats::menu::Item {
    let mut item = template.clone();
    item.id = ItemId(id);
    item.name = Some(name.into());
    item.text = text;
    item.tooltip_text = None;
    if let Some(p) = item.pos.as_mut() {
        p.x = x;
        p.y = y;
        p.w = w;
    }
    item
}

/// Width of the options page's added buttons (layout units): "Controls" and "Graphics"
/// side by side under "Video settings".
pub(super) const OPEN_BUTTON_WIDTH: f32 = 150.0;

/// Adds the options page's "Controls" button (a copy of its "Video settings" button,
/// under it; once per interface).
pub(crate) fn add_open_button(cx: &mut ScreenCtx<'_>) {
    add_button_under_video(cx, ids::OPEN, "Controls", 0.0);
}

/// Adds a copy of the options page's "Video settings" button one row under it and
/// `right` layout units to the right, [`OPEN_BUTTON_WIDTH`] wide, as item `id` (once per
/// interface).
pub(super) fn add_button_under_video(cx: &mut ScreenCtx<'_>, id: u32, name: &str, right: f32) {
    if cx.ui.tree.node(ItemId(id)).is_some() {
        return;
    }
    let Some(t) = template_button(cx) else {
        return;
    };
    let (x, y) = t.pos.map_or((88.0, 252.0), |p| (p.x, p.y - 40.0));
    cx.ui.tree.push_item(placed(
        &t,
        id,
        name,
        None,
        (x + right, y, OPEN_BUTTON_WIDTH),
    ));
}

/// A button of a list page: id, name, menu string of its label, position `(x, y)`.
pub(super) type PageButton<'a> = (u32, &'a str, Option<u32>, (f32, f32));

/// The items of a page built on the options page: a list, a status line and buttons.
pub(super) struct ListPage<'a> {
    /// The list's id and name.
    pub list: (u32, &'a str),
    /// The status line's id and name.
    pub status: (u32, &'a str),
    /// The buttons.
    pub buttons: &'a [PageButton<'a>],
}

/// Adds a list page's items to the options page (once per interface): the saved careers'
/// list box moved here with [`VISIBLE_ROWS`] left-aligned rows, the page's top-left text
/// as the status line, copies of its "Video settings" button.
pub(super) fn add_list_page(cx: &mut ScreenCtx<'_>, page: &ListPage<'_>) {
    if cx.ui.tree.node(ItemId(page.list.0)).is_some() {
        return;
    }
    let Some(button) = template_button(cx) else {
        return;
    };
    let Some(page_id) = button.parent else {
        return;
    };
    let tree = &cx.ui.tree;
    // The list: the saved careers' list box, moved here.
    let list = tree
        .find_page("Page LoadCareer")
        .and_then(|p| find::in_pages(tree, &[p], "ListCareer").next())
        .map(|n| tree.layout.items[n].clone());
    // The status line: the page's top-left static text, moved.
    let status = cx
        .pages
        .iter()
        .flat_map(|&p| tree.subtree(p))
        .map(|n| &tree.layout.items[n])
        .find(|i| i.kind == ItemKind::StaticText && i.text == Some(0))
        .cloned();
    if let Some(mut l) = list {
        l.id = ItemId(page.list.0);
        l.parent = Some(page_id);
        l.name = Some(page.list.1.into());
        // Left-aligned rows, centred in their height (the careers list centres them).
        l.text_flags = Some(0x4);
        if let Some(p) = l.pos.as_mut() {
            (p.x, p.y, p.w, p.h) = (60.0, 700.0, 520.0, 400.0);
        }
        for (k, v) in l.keys.iter_mut() {
            if k.eq_ignore_ascii_case("VisibleItems") {
                *v = VISIBLE_ROWS.to_string();
            }
        }
        cx.ui.tree.push_item(l);
    }
    if let Some(mut s) = status {
        s.id = ItemId(page.status.0);
        s.parent = Some(page_id);
        s.name = Some(page.status.1.into());
        if let Some(p) = s.pos.as_mut() {
            (p.x, p.y, p.w, p.h) = (88.0, 290.0, 480.0, 30.0);
        }
        cx.ui.tree.push_item(s);
    }
    for &(id, name, text, (x, y)) in page.buttons {
        cx.ui
            .tree
            .push_item(placed(&button, id, name, text, (x, y, 230.0)));
    }
}

/// Opens a list page on the options page: the page's own selectors and buttons and the
/// other list pages' items give way to `own` (shown), the title reads `title`.
pub(super) fn enter_list_page(cx: &mut ScreenCtx<'_>, own: &[u32], title: &str) {
    profile_line(cx);
    show_items(cx, false);
    super::graphics::show_items(cx, false);
    super::mod_options::show_items(cx, false);
    super::fidelity::show_items(cx, false);
    let hide: Vec<ItemId> = cx
        .pages
        .iter()
        .flat_map(|&p| cx.ui.tree.subtree(p))
        .map(|n| &cx.ui.tree.layout.items[n])
        .filter(|i| {
            matches!(i.kind, ItemKind::Button | ItemKind::HorizListBox) && !own.contains(&i.id.0)
        })
        .map(|i| i.id)
        .collect();
    for id in hide {
        cx.state.set_visible(id, false);
    }
    for &id in own {
        cx.state.set_visible(ItemId(id), true);
    }
    if let Some(t) = cx.item_by_text(strings::OPTIONS, Some(ItemKind::StaticText)) {
        cx.state.set_text(t, title);
    }
}

/// Adds the controls page's items to the options page (once per interface).
fn add_items(cx: &mut ScreenCtx<'_>) {
    add_list_page(
        cx,
        &ListPage {
            list: (ids::LIST, "Controls list"),
            status: (ids::STATUS, "Controls status"),
            buttons: &[
                (ids::CHANGE, "Change key", None, (88.0, 250.0)),
                (ids::CLEAR, "Clear", None, (330.0, 250.0)),
                (ids::DEFAULTS, "Defaults", None, (330.0, 205.0)),
                (ids::APPLY, "Apply", Some(strings::APPLY), (88.0, 205.0)),
            ],
        },
    );
}

/// Shows or hides the controls page's items (the options page hides them).
pub(crate) fn show_items(cx: &mut ScreenCtx<'_>, on: bool) {
    for id in ids::PAGE {
        cx.state.set_visible(ItemId(id), on);
    }
}

/// Makes `name` row `i`'s only key; the rows that had it lose it (returned).
fn take_key(rows: &mut [KeyRow], i: usize, name: &str) -> Vec<usize> {
    let mut taken = Vec::new();
    for (j, r) in rows.iter_mut().enumerate() {
        if j != i && r.keys.iter().any(|k| k.eq_ignore_ascii_case(name)) {
            r.keys.retain(|k| !k.eq_ignore_ascii_case(name));
            taken.push(j);
        }
    }
    rows[i].keys = vec![name.to_string()];
    taken
}

/// The controls page.
#[derive(Debug, Default)]
pub struct Controls {
    rows: Vec<KeyRow>,
    selected: Option<usize>,
    /// Waiting for the new key of the selected row.
    capturing: bool,
}

impl Controls {
    fn refresh(&self, cx: &mut ScreenCtx<'_>) {
        let rows = self
            .rows
            .iter()
            .map(|r| {
                let keys = if r.keys.is_empty() {
                    "-".to_string()
                } else {
                    r.keys.join(", ")
                };
                format!("{}:  {keys}", r.label(cx))
            })
            .collect();
        let list = ItemId(ids::LIST);
        cx.state.set_rows(list, rows);
        cx.state.select_row(list, self.selected, VISIBLE_ROWS);
    }

    fn status(&self, cx: &mut ScreenCtx<'_>, text: String) {
        cx.state.set_text(ItemId(ids::STATUS), text);
    }

    /// Takes `name` as the selected command's only key; another command with it loses it.
    fn assign(&mut self, cx: &mut ScreenCtx<'_>, name: &str) {
        let Some(i) = self.selected else {
            return;
        };
        let taken = take_key(&mut self.rows, i, name);
        let label = self.rows[i].label(cx);
        let mut text = format!("{label}: {name}");
        for j in taken {
            let other = self.rows[j].label(cx);
            text += &format(&cx.string(own::TAKEN_FROM), &[Arg::from(&other)]);
        }
        self.status(cx, text);
        self.refresh(cx);
    }
}

impl Screen for Controls {
    fn name(&self) -> &'static str {
        "controls"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "Page settings"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        add_items(cx);
        let title = cx.string(own::CONTROLS_TITLE);
        enter_list_page(cx, &ids::PAGE, &title);
        for (id, label) in [
            (ids::CHANGE, own::CHANGE_KEY),
            (ids::CLEAR, own::CLEAR),
            (ids::DEFAULTS, own::DEFAULTS),
        ] {
            let text = cx.string(label);
            cx.state.set_text(ItemId(id), text);
        }
        self.rows = cx.data.keys.clone();
        self.refresh(cx);
        let text = cx.string(own::SELECT_COMMAND);
        self.status(cx, text);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } if item.0 == ids::LIST => {
                self.selected = (row < self.rows.len()).then_some(row);
                self.capturing = false;
            }
            UiEvent::Clicked(id) if id.0 == ids::CHANGE => {
                if let Some(i) = self.selected {
                    self.capturing = true;
                    let label = self.rows[i].label(cx);
                    let text = format(&cx.string(own::PRESS_KEY), &[Arg::from(&label)]);
                    self.status(cx, text);
                }
            }
            UiEvent::Clicked(id) if id.0 == ids::CLEAR => {
                if let Some(i) = self.selected {
                    self.rows[i].keys.clear();
                    self.capturing = false;
                    self.refresh(cx);
                }
            }
            UiEvent::Clicked(id) if id.0 == ids::DEFAULTS => {
                for r in &mut self.rows {
                    r.keys = r.defaults.clone();
                }
                self.capturing = false;
                self.refresh(cx);
                let text = cx.string(own::DATA_KEYS);
                self.status(cx, text);
            }
            UiEvent::Clicked(id)
                if id.0 == ids::APPLY || text_of(cx, id) == Some(strings::APPLY) =>
            {
                let changed: Vec<(String, Option<Vec<String>>)> = self
                    .rows
                    .iter()
                    .zip(&cx.data.keys)
                    .filter(|(r, old)| r.keys != old.keys)
                    .map(|(r, _)| {
                        let keys = (r.keys != r.defaults).then(|| r.keys.clone());
                        (r.command.clone(), keys)
                    })
                    .collect();
                cx.data.keys = self.rows.clone();
                if !changed.is_empty() {
                    cx.emit(Action::KeysChanged(changed));
                }
                let text = cx.string(own::KEYS_SAVED);
                self.status(cx, text);
            }
            _ => {}
        }
        Nav::Stay
    }

    fn chord(&mut self, cx: &mut ScreenCtx<'_>, name: &str) -> Option<Nav> {
        if !self.capturing {
            return None;
        }
        self.capturing = false;
        self.assign(cx, name);
        Some(Nav::Stay)
    }

    fn back(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        if self.capturing {
            self.capturing = false;
            let text = cx.string(own::CANCELLED);
            self.status(cx, text);
            return Nav::Stay;
        }
        Nav::Pop
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_key_moves_from_its_old_command() {
        let row = |c: &str, k: &str| KeyRow {
            command: c.into(),
            text: None,
            keys: vec![k.into()],
            defaults: vec![k.into()],
        };
        let mut rows = vec![row("Dive", "D"), row("Surface", "S")];
        assert_eq!(take_key(&mut rows, 0, "S"), vec![1]);
        assert_eq!(rows[0].keys, vec!["S"]);
        assert!(rows[1].keys.is_empty());
    }
}
