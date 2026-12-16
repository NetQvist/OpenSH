//! Binding the multiplayer pages' items: by name and kind (the pages reuse a name for a
//! label and its box), selectors by the string ids of their values, list columns and
//! items OpenSH adds (`opensh_ui::tree::UiTree::push_item`).

use super::*;

/// The item of the screen's pages called `name` of `kind`.
pub(super) fn named(cx: &ScreenCtx<'_>, name: &str, kind: ItemKind) -> Option<ItemId> {
    cx.items_named(name)
        .find(|&id| kind_of(cx, id) == Some(kind))
}

/// The kind of an item.
pub(super) fn kind_of(cx: &ScreenCtx<'_>, id: ItemId) -> Option<ItemKind> {
    let tree = &cx.ui.tree;
    tree.node(id).map(|n| tree.layout.items[n].kind)
}

/// The text an edit box holds (trimmed).
pub(super) fn typed(cx: &ScreenCtx<'_>, id: Option<ItemId>) -> String {
    id.and_then(|i| cx.state.text(i))
        .unwrap_or("")
        .trim()
        .to_string()
}

/// A line for a text item: no `|` (it breaks lines) and no control characters.
pub(super) fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c == '|' { '/' } else { c })
        .filter(|c| !c.is_control())
        .collect()
}

/// The string ids of a selector's values (`TextID<n>`).
pub(super) fn values(cx: &ScreenCtx<'_>, id: ItemId) -> Vec<u32> {
    let tree = &cx.ui.tree;
    tree.node(id)
        .map(|n| tree.layout.items[n].text_ids.clone())
        .unwrap_or_default()
}

/// Fills a selector with its own values (the data's strings) and selects `row`.
pub(super) fn fill_selector(cx: &mut ScreenCtx<'_>, id: Option<ItemId>, row: usize) {
    let Some(id) = id else { return };
    let rows: Vec<String> = values(cx, id).into_iter().map(|t| cx.string(t)).collect();
    let row = row.min(rows.len().saturating_sub(1));
    let any = !rows.is_empty();
    cx.state.set_rows(id, rows);
    cx.state.select_row(id, any.then_some(row), 1);
}

/// The row of a selector showing string `string`.
pub(super) fn row_of(cx: &ScreenCtx<'_>, id: Option<ItemId>, string: u32) -> Option<usize> {
    values(cx, id?).iter().position(|&t| t == string)
}

/// The string id a selector's row shows.
pub(super) fn string_at(cx: &ScreenCtx<'_>, id: ItemId, row: usize) -> Option<u32> {
    values(cx, id).get(row).copied()
}

/// The visible rows of a list (`VisibleItems`).
pub(super) fn visible_rows(cx: &ScreenCtx<'_>, id: ItemId) -> usize {
    cx.ui
        .tree
        .node(id)
        .and_then(|n| crate::widgets::key_f32(&cx.ui.tree.layout.items[n], "VisibleItems"))
        .unwrap_or(1.0)
        .max(1.0) as usize
}

/// Adds a copy of item `of` with id `id` (once per interface), changed by `edit`; its
/// `Pos` is in the frame of `of`'s parent. `None` when `of` is missing or `id` is taken
/// by another item.
pub(super) fn add_copy(
    cx: &mut ScreenCtx<'_>,
    of: ItemId,
    id: u32,
    edit: impl FnOnce(&mut opensh_formats::menu::Item),
) -> Option<ItemId> {
    let tree = &cx.ui.tree;
    if let Some(n) = tree.node(ItemId(id)) {
        // Added before (the same interface): only when it is our copy.
        return (tree.layout.items[n].section == ADDED).then_some(ItemId(id));
    }
    let node = tree.node(of)?;
    let mut item = tree.layout.items[node].clone();
    item.id = ItemId(id);
    item.section = ADDED.to_string();
    item.tooltip_text = None;
    edit(&mut item);
    // In front of its siblings: the pages' backgrounds are siblings too.
    let node = cx.ui.tree.push_item(item)?;
    cx.ui.tree.bring_to_front(node);
    Some(ItemId(id))
}

/// The section name of the items OpenSH adds to the multiplayer pages.
pub(super) const ADDED: &str = "OpenSH net";

/// The canvas rectangle of an item.
pub(super) fn rect_of(cx: &ScreenCtx<'_>, id: ItemId) -> Option<crate::tree::Rect> {
    let tree = &cx.ui.tree;
    tree.nodes[tree.node(id)?].rect
}

/// Splits list `list` into column lists (ids from `first_id`), each from canvas x `x0` to
/// `x1`: a list row has one text, so a table is a row of lists. The list itself is hidden;
/// only the last column keeps the scroll arrows.
pub(super) fn columns(
    cx: &mut ScreenCtx<'_>,
    list: ItemId,
    spans: &[(f32, f32)],
    first_id: u32,
) -> Vec<ItemId> {
    let Some(at) = rect_of(cx, list) else {
        return Vec::new();
    };
    let n = spans.len();
    let mut out = Vec::new();
    for (i, &(x0, x1)) in spans.iter().enumerate() {
        let added = add_copy(cx, list, first_id + i as u32, |item| {
            item.name = Some(format!("Column {i}"));
            if let Some(p) = item.pos.as_mut() {
                p.x += x0 - at.x;
                p.w = (x1 - x0).max(1.0);
            }
            if i + 1 < n {
                for m in item.materials.iter_mut().skip(8) {
                    *m = None;
                }
            }
        });
        out.extend(added);
    }
    cx.show(Some(list), out.is_empty());
    out
}

/// Spans between the left edges of the `heads` (canvas), the last to the list's right
/// edge.
pub(super) fn spans_under(cx: &ScreenCtx<'_>, list: ItemId, heads: &[ItemId]) -> Vec<(f32, f32)> {
    let Some(at) = rect_of(cx, list) else {
        return Vec::new();
    };
    let xs: Vec<f32> = heads
        .iter()
        .filter_map(|&h| rect_of(cx, h))
        .map(|r| r.x.max(at.x))
        .collect();
    xs.iter()
        .enumerate()
        .map(|(i, &x)| (x, xs.get(i + 1).copied().unwrap_or(at.right())))
        .collect()
}

/// Spans of a list cut at fractions of its width.
pub(super) fn spans_at(cx: &ScreenCtx<'_>, list: ItemId, cuts: &[f32]) -> Vec<(f32, f32)> {
    let Some(at) = rect_of(cx, list) else {
        return Vec::new();
    };
    cuts.windows(2)
        .map(|w| (at.x + at.w * w[0], at.x + at.w * w[1]))
        .collect()
}

/// Puts a table's cells in the column lists: `rows[r][c]`.
pub(super) fn set_table(cx: &mut ScreenCtx<'_>, cols: &[ItemId], rows: &[Vec<String>]) {
    for (c, &id) in cols.iter().enumerate() {
        let cells = rows
            .iter()
            .map(|r| r.get(c).cloned().unwrap_or_default())
            .collect();
        cx.state.set_rows(id, cells);
    }
}

/// Selects `row` in every column (one list's click selects the table's row).
pub(super) fn select_table_row(cx: &mut ScreenCtx<'_>, cols: &[ItemId], row: Option<usize>) {
    for &id in cols {
        let v = visible_rows(cx, id);
        cx.state.select_row(id, row, v);
    }
}

/// Scrolls every column to first row `first` (one list scrolled, the table follows); the
/// selection stays where it is still shown.
pub(super) fn scroll_table(cx: &mut ScreenCtx<'_>, cols: &[ItemId], first: usize) {
    for &id in cols {
        let v = visible_rows(cx, id);
        let Some(l) = cx.state.list(id) else { continue };
        let (n, now, sel) = (l.rows.len(), l.first, l.selected);
        if n == 0 || now == first {
            continue;
        }
        let target = if first < now {
            first
        } else {
            (first + v - 1).min(n - 1)
        };
        cx.state.select_row(id, Some(target), v);
        let kept = sel.filter(|&s| s >= first && s < first + v);
        cx.state.select_row(id, kept, v);
    }
}

/// Shows `lines` in a text item scrolled to the newest (the last lines that fit).
pub(super) fn show_newest(cx: &mut ScreenCtx<'_>, id: Option<ItemId>, lines: &[String]) {
    let Some(id) = id else { return };
    let text = lines.iter().map(|l| clean(l)).collect::<Vec<_>>().join("|");
    cx.state.set_text(id, text.clone());
    let ui = &mut *cx.ui;
    let Some(node) = ui.tree.node(id) else { return };
    let (Some(font), Some(rect)) = (ui.tree.layout.items[node].font, ui.tree.nodes[node].rect)
    else {
        return;
    };
    let Some(font) = ui
        .fonts
        .load(&ui.vfs, &ui.tree.layout, &mut ui.textures, font)
        .cloned()
    else {
        return;
    };
    let total = if text.is_empty() {
        0
    } else {
        crate::draw::wrap_lines(&font, &text, rect.w, true).len()
    };
    let visible = ((rect.h / font.line_height.max(1.0)).floor() as usize).max(1);
    cx.state.set_scroll(id, total.saturating_sub(visible));
}

/// Puts the keyboard focus in an edit box.
pub(super) fn focus(cx: &mut ScreenCtx<'_>, id: Option<ItemId>) {
    if id.is_some() {
        cx.state.focus = id;
    }
}

/// Hides every item of the screen's first page but its `Background` (a page used only
/// as the backdrop of the page over it).
pub(super) fn backdrop_only(cx: &mut ScreenCtx<'_>) {
    let Some(&page) = cx.pages.first() else {
        return;
    };
    let tree = &cx.ui.tree;
    let hide: Vec<ItemId> = tree.nodes[page]
        .children
        .iter()
        .filter(|&&c| !crate::hud::find::is_named(tree, c, "Background"))
        .map(|&c| tree.layout.items[c].id)
        .collect();
    for id in hide {
        cx.state.set_visible(id, false);
    }
}
