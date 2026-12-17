//! `Page Net Main` (the name, then the local game button) and `Page Net Login` (the
//! password question).

use super::*;

/// MULTIPLAYER's first page (`Page Net Main`): the `Player Name` box asks for the name
/// first (observed: the name, then the game choice); OK takes it ([`NetAction::SetName`])
/// and shows LAN GAME, which opens the join page. The online service's button is hidden
/// (the service is gone; ADR 0025). Cancel and back return to the main menu.
#[derive(Debug, Default)]
pub struct NetName {
    named: bool,
}

impl NetName {
    fn group(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        named(cx, "Player Name", ItemKind::Group)
    }

    fn edit(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        named(cx, "Name", ItemKind::EditBox)
    }

    /// Shows the name box or the game choice.
    fn show(&self, cx: &mut ScreenCtx<'_>) {
        let group = Self::group(cx);
        cx.show(group, !self.named);
        let lan = cx.item_by_text(strings::LAN_GAME, Some(ItemKind::Button));
        cx.show(lan, self.named);
        let online = cx.item_by_text(strings::ONLINE, Some(ItemKind::Button));
        cx.show(online, false);
        if !self.named {
            let edit = Self::edit(cx);
            focus(cx, edit);
        }
    }

    fn accept(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        let edit = Self::edit(cx);
        let name = clean(&typed(cx, edit));
        let min = net(cx).name.min_len.max(1);
        if name.chars().count() < min {
            return Nav::Ask(Dialog {
                tag: "net name",
                title: String::new(),
                text: NetNotice::InvalidName { name, min }.text(cx.ui),
                buttons: vec![cx.string(strings::OK)],
            });
        }
        cx.data.net.name.name = name.clone();
        emit(cx, NetAction::SetName(name));
        self.named = true;
        cx.state.focus = None;
        self.show(cx);
        Nav::Stay
    }
}

impl Screen for NetName {
    fn name(&self) -> &'static str {
        "net name"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Page Net Main"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, again: bool) {
        profile_line(cx);
        if !again {
            let name = net(cx).name.name.clone();
            let edit = Self::edit(cx);
            cx.set_text(edit, name);
        }
        self.show(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::TextSubmitted(id) if Some(id) == Self::edit(cx) => self.accept(cx),
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(strings::OK) if !self.named => self.accept(cx),
                Some(strings::CANCEL) if !self.named => Nav::Pop,
                Some(strings::LAN_GAME) => Nav::Push(Box::new(NetJoin)),
                _ => Nav::Stay,
            },
            _ => Nav::Stay,
        }
    }

    fn dialog(&mut self, cx: &mut ScreenCtx<'_>, _tag: &'static str, _button: usize) -> Nav {
        // Back to the box after a refused name.
        let edit = Self::edit(cx);
        focus(cx, edit);
        Nav::Stay
    }
}

/// The password question (`Page Net Login`, over the join page): OK joins the address
/// of the join page again with the password ([`NetAction::Join`]); Cancel closes it.
#[derive(Debug, Default)]
pub struct NetPassword;

impl NetPassword {
    fn edit(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        named(cx, "Password", ItemKind::EditBox)
    }

    fn accept(cx: &mut ScreenCtx<'_>) -> Nav {
        let edit = Self::edit(cx);
        let password = typed(cx, edit);
        let address = net(cx).join.address.clone();
        emit(
            cx,
            NetAction::Join {
                address,
                password: Some(password),
            },
        );
        Nav::Pop
    }
}

impl Screen for NetPassword {
    fn name(&self) -> &'static str {
        "net password"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Page Net Lobby", "Page Net Login"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        // The lobby page only as the backdrop.
        backdrop_only(cx);
        let edit = Self::edit(cx);
        // The password box draws stars (the data's box has no such flag: *ours*).
        if let Some(id) = edit {
            cx.state.set_masked(id, true);
        }
        focus(cx, edit);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::TextSubmitted(id) if Some(id) == Self::edit(cx) => Self::accept(cx),
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(strings::OK) => Self::accept(cx),
                Some(strings::CANCEL) => Nav::Pop,
                _ => Nav::Stay,
            },
            _ => Nav::Stay,
        }
    }
}
