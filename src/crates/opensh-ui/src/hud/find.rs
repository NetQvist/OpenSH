//! Item lookup by layout name: the one place that compares names (trimmed,
//! case-insensitive), for the HUD, the station pages and the front-end screens. The mods
//! renumber and add items but keep the names of the stock items, so the interface binds by
//! name (and the dials by `cfg/Dials.cfg` type).
//!
//! Two walk orders: [`node`] (under a node, file order) and [`in_pages`] (each page and
//! its subtree in [`UiTree::subtree`] order, the screens' order).

use opensh_formats::menu::ItemId;

use crate::tree::{NodeIndex, UiTree};

/// A layout name without the order prefix (`&`, `&>`), trimmed and lower case.
pub fn plain(name: &str) -> String {
    name.trim()
        .trim_start_matches('&')
        .trim_start_matches('>')
        .trim()
        .to_ascii_lowercase()
}

/// True when two names are the same (both trimmed, case-insensitive): the compare for names
/// held as text (a page a command opens, a box's name against a message line).
pub fn same_name(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// True when the node's layout name equals `name` (trimmed, case-insensitive).
pub fn is_named(tree: &UiTree, n: NodeIndex, name: &str) -> bool {
    tree.layout.items[n]
        .name
        .as_deref()
        .is_some_and(|s| s.trim().eq_ignore_ascii_case(name))
}

/// The first node under `under` (depth first, file order; `under` itself excluded) whose
/// name equals `name` (case-insensitive, trimmed).
pub fn node(tree: &UiTree, under: NodeIndex, name: &str) -> Option<NodeIndex> {
    let mut stack: Vec<NodeIndex> = tree.nodes[under].children.iter().rev().copied().collect();
    while let Some(n) = stack.pop() {
        if is_named(tree, n, name) {
            return Some(n);
        }
        stack.extend(tree.nodes[n].children.iter().rev().copied());
    }
    None
}

/// [`node`] as an item id.
pub fn id(tree: &UiTree, under: NodeIndex, name: &str) -> Option<ItemId> {
    node(tree, under, name).map(|n| tree.layout.items[n].id)
}

/// Follows a path of names (each looked up under the previous match).
pub fn path(tree: &UiTree, under: NodeIndex, names: &[&str]) -> Option<NodeIndex> {
    names.iter().try_fold(under, |n, name| node(tree, n, name))
}

/// The direct child of `of` called `name`.
pub fn child(tree: &UiTree, of: NodeIndex, name: &str) -> Option<NodeIndex> {
    tree.nodes[of]
        .children
        .iter()
        .copied()
        .find(|&c| is_named(tree, c, name))
}

/// The nodes of `pages` called `name`: each page with its subtree, in page order and
/// [`UiTree::subtree`] order within a page.
pub fn in_pages<'a>(
    tree: &'a UiTree,
    pages: &'a [NodeIndex],
    name: &'a str,
) -> impl Iterator<Item = NodeIndex> + 'a {
    pages
        .iter()
        .flat_map(|&p| tree.subtree(p))
        .filter(move |&n| is_named(tree, n, name))
}

/// The direct children of a node as (node, id, plain name).
pub fn children(tree: &UiTree, of: NodeIndex) -> Vec<(NodeIndex, ItemId, String)> {
    tree.nodes[of]
        .children
        .iter()
        .map(|&c| {
            let item = &tree.layout.items[c];
            (c, item.id, plain(item.name.as_deref().unwrap_or("")))
        })
        .collect()
}

/// The raw name of a node (trimmed, as written).
pub fn name(tree: &UiTree, n: NodeIndex) -> &str {
    tree.layout.items[n].name.as_deref().unwrap_or("").trim()
}

/// True when the item's `Color` is fully transparent (the layout's way of parking unused
/// buttons, e.g. the officer menu entries without an order behind them).
pub fn transparent(tree: &UiTree, n: NodeIndex) -> bool {
    tree.layout.items[n].color.is_some_and(|c| c.0 & 0xFF == 0)
}

/// `ToolTipBox` of an item: the item that shows its tooltip.
pub fn tooltip_box(tree: &UiTree, n: NodeIndex) -> Option<ItemId> {
    let v = tree.layout.items[n].get("ToolTipBox")?;
    let first = v.split(',').next()?.trim();
    let hex = first
        .strip_prefix("0x")
        .or_else(|| first.strip_prefix("0X"))?;
    u32::from_str_radix(hex, 16)
        .ok()
        .filter(|&v| v != 0)
        .map(ItemId)
}
