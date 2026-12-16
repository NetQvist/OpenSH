//! `Page Net Lobby` as the join-by-address page.

use super::*;

/// Ids of the items OpenSH adds to `Page Net Lobby` (free in the three data sets).
pub mod join_ids {
    /// The address box (a copy of the name page's box).
    pub const ADDRESS: u32 = 0x5100_0050;
    /// The status line (a copy of the page's `Sort by` text).
    pub const STATUS: u32 = 0x5100_0051;
}

/// The longest address typed (characters; *ours*: a host name with a port).
pub const ADDRESS_MAX: usize = 64;

/// The join page (`Page Net Lobby`, "Available games"): OpenSH has no discovery, so the
/// sort row gives way to an address box (IP or name, optional `:port`, *ours*) and a status
/// line; the server list lists the addresses joined before (a row fills the box). Join
/// game (or Enter in the box) sends [`NetAction::Join`]; Create game sends
/// [`NetAction::Create`] and opens the host's settings.
#[derive(Debug, Default)]
pub struct NetJoin;

impl NetJoin {
    fn list(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        named(cx, "Servers List", ItemKind::ListBox)
    }

    fn address(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        cx.item(join_ids::ADDRESS)
    }

    /// Adds the address box and the status line (once per interface).
    fn add_items(cx: &mut ScreenCtx<'_>) {
        let label = named(cx, "Sort by", ItemKind::StaticText);
        let first = named(cx, "GameMode", ItemKind::Button);
        let second = named(cx, "Difficulty", ItemKind::Button);
        let (Some(label), Some(first), Some(second)) = (label, first, second) else {
            return;
        };
        let (Some(l), Some(r), Some(s)) =
            (rect_of(cx, label), rect_of(cx, first), rect_of(cx, second))
        else {
            return;
        };
        let end = Self::list(cx)
            .and_then(|id| rect_of(cx, id))
            .map_or(r.right(), |list| list.right());
        let tree = &cx.ui.tree;
        let Some(at) = tree.node(label).map(|n| tree.layout.items[n].clone()) else {
            return;
        };
        let (Some(parent), Some(pos)) = (at.parent, at.pos) else {
            return;
        };
        // The box: the name page's box at the first sort button's place, to the list's
        // right edge (positions in the label's parent frame).
        let edit = tree.find_page("Page Net Main").and_then(|p| {
            tree.subtree(p).into_iter().find_map(|n| {
                let item = &tree.layout.items[n];
                (item.kind == ItemKind::EditBox && crate::hud::find::is_named(tree, n, "Name"))
                    .then_some(item.id)
            })
        });
        if let Some(edit) = edit {
            add_copy(cx, edit, join_ids::ADDRESS, |item| {
                item.name = Some("Address".into());
                item.parent = Some(parent);
                item.text = None;
                item.pos = Some(opensh_formats::menu::Pos {
                    x: pos.x + (r.x - l.x),
                    y: pos.y,
                    w: end - r.x,
                    h: item.pos.map_or(pos.h, |p| p.h),
                });
                item.keys
                    .retain(|(k, _)| !k.eq_ignore_ascii_case("TextMaxLen"));
                item.keys
                    .push(("TextMaxLen".into(), ADDRESS_MAX.to_string()));
            });
        }
        // The status line: the label's copy at the second sort button's height.
        add_copy(cx, label, join_ids::STATUS, |item| {
            item.name = Some("Status".into());
            item.text = None;
            if let Some(p) = item.pos.as_mut() {
                p.y -= s.y - l.y;
                p.w = end - l.x;
            }
        });
    }

    fn join(cx: &mut ScreenCtx<'_>) -> Nav {
        let address = typed(cx, Self::address(cx));
        if address.is_empty() || address.contains(char::is_whitespace) {
            cx.data.net.join.notice = Some(NetNotice::BadAddress(address));
            Self::show_status(cx);
            return Nav::Stay;
        }
        cx.data.net.join.address = address.clone();
        cx.data.net.join.notice = Some(NetNotice::Connecting(address.clone()));
        Self::show_status(cx);
        emit(
            cx,
            NetAction::Join {
                address,
                password: None,
            },
        );
        Nav::Stay
    }

    fn show_status(cx: &mut ScreenCtx<'_>) {
        let text = match &net(cx).join.notice {
            Some(n) => n.text(cx.ui),
            None => cx.string(own::JOIN_HINT),
        };
        let id = cx.item(join_ids::STATUS);
        cx.set_text(id, text);
    }
}

impl Screen for NetJoin {
    fn name(&self) -> &'static str {
        "net join"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Page Net Lobby"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, again: bool) {
        Self::add_items(cx);
        for name in ["GameMode", "Difficulty", "Ping"] {
            let id = named(cx, name, ItemKind::Button);
            cx.show(id, false);
        }
        let label = named(cx, "Sort by", ItemKind::StaticText);
        let text = cx.string(own::ADDRESS);
        cx.set_text(label, text);
        let heading = named(cx, "Server List", ItemKind::StaticText);
        let text = cx.string(own::RECENT);
        cx.set_text(heading, text);
        if let Some(list) = Self::list(cx) {
            let rows = net(cx).join.recent.iter().map(|r| clean(r)).collect();
            cx.state.set_rows(list, rows);
        }
        if !again {
            let address = net(cx).join.address.clone();
            let id = Self::address(cx);
            cx.set_text(id, address);
            focus(cx, id);
        }
        Self::show_status(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } if Some(item) == Self::list(cx) => {
                if let Some(a) = net(cx).join.recent.get(row).cloned() {
                    let id = Self::address(cx);
                    cx.set_text(id, a);
                }
                Nav::Stay
            }
            UiEvent::TextSubmitted(id) if Some(id) == Self::address(cx) => Self::join(cx),
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(strings::JOIN) => Self::join(cx),
                Some(strings::CREATE) => {
                    cx.data.net.join.notice = None;
                    emit(cx, NetAction::Create);
                    Nav::Push(Box::new(NetSessionSettings))
                }
                _ => Nav::Stay,
            },
            _ => Nav::Stay,
        }
    }
}
