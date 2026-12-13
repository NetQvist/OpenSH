//! The controls page (OpenSH's own; the original's options have no key remapping, only
//! the keyboard language): every command OpenSH implements with its keys, a key changed
//! by selecting the command, "Change key" and pressing the new key, written to the key
//! overrides file (`keys.ini`) by the game. Built on the options page (`Page settings`) in
//! its style: the page's language selectors and buttons are hidden, a copy of the saved
//! careers list (`ListCareer`) holds the commands, copies of the page's buttons the
//! actions; the button labels are ours (English; the data has no strings for them).

use opensh_formats::menu::{ItemId, ItemKind};

use super::frontend::{profile_line, strings, text_of};
use super::{Action, Nav, Screen, ScreenCtx};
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
const VISIBLE_ROWS: usize = 12;

/// The template button of the options page (its "Video settings").
fn template_button(cx: &ScreenCtx<'_>) -> Option<opensh_formats::menu::Item> {
    let id = cx.item_by_text(strings::VIDEO, Some(ItemKind::Button))?;
    let node = cx.ui.tree.node(id)?;
    Some(cx.ui.tree.layout.items[node].clone())
}

/// A copy of `template` as item `id` at `(x, y, w)` (layout units of the page).
fn placed(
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

/// Adds the options page's "Controls" button (a copy of its "Sound settings" button,
/// under "Video settings"; once per interface).
pub(crate) fn add_open_button(cx: &mut ScreenCtx<'_>) {
    if cx.ui.tree.node(ItemId(ids::OPEN)).is_some() {
        return;
    }
    let Some(t) = template_button(cx) else {
        return;
    };
    let (x, y, w) = t
        .pos
        .map_or((88.0, 252.0, 292.0), |p| (p.x, p.y - 40.0, p.w));
    cx.ui
        .tree
        .push_item(placed(&t, ids::OPEN, "Controls", None, (x, y, w)));
}

/// Adds the controls page's items to the options page (once per interface).
fn add_items(cx: &mut ScreenCtx<'_>) {
    if cx.ui.tree.node(ItemId(ids::LIST)).is_some() {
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
        l.id = ItemId(ids::LIST);
        l.parent = Some(page_id);
        l.name = Some("Controls list".into());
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
        s.id = ItemId(ids::STATUS);
        s.parent = Some(page_id);
        s.name = Some("Controls status".into());
        if let Some(p) = s.pos.as_mut() {
            (p.x, p.y, p.w, p.h) = (88.0, 290.0, 480.0, 30.0);
        }
        cx.ui.tree.push_item(s);
    }
    let buttons = [
        (ids::CHANGE, "Change key", None, (88.0, 250.0)),
        (ids::CLEAR, "Clear", None, (330.0, 250.0)),
        (ids::DEFAULTS, "Defaults", None, (330.0, 205.0)),
        (ids::APPLY, "Apply", Some(strings::APPLY), (88.0, 205.0)),
    ];
    for (id, name, text, (x, y)) in buttons {
        cx.ui
            .tree
            .push_item(placed(&button, id, name, text, (x, y, 230.0)));
    }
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
            text += &format!(" (taken from {})", self.rows[j].label(cx));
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
        profile_line(cx);
        add_items(cx);
        // The options page's own selectors and buttons give way to ours.
        let hide: Vec<ItemId> = cx
            .pages
            .iter()
            .flat_map(|&p| cx.ui.tree.subtree(p))
            .map(|n| &cx.ui.tree.layout.items[n])
            .filter(|i| {
                matches!(i.kind, ItemKind::Button | ItemKind::HorizListBox)
                    && !ids::PAGE.contains(&i.id.0)
            })
            .map(|i| i.id)
            .collect();
        for id in hide {
            cx.state.set_visible(id, false);
        }
        show_items(cx, true);
        if let Some(title) = cx.item_by_text(strings::OPTIONS, Some(ItemKind::StaticText)) {
            cx.state.set_text(title, "CONTROLS");
        }
        for (id, label) in [
            (ids::CHANGE, "Change key"),
            (ids::CLEAR, "Clear"),
            (ids::DEFAULTS, "Defaults"),
        ] {
            cx.state.set_text(ItemId(id), label);
        }
        self.rows = cx.data.keys.clone();
        self.refresh(cx);
        self.status(cx, "Select a command, then Change key".into());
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
                    self.status(cx, format!("Press the new key for {label} (Esc: cancel)"));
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
                self.status(cx, "The data set's keys".into());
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
                self.status(cx, "Keys saved".into());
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
            self.status(cx, "Cancelled".into());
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
