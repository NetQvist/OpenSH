//! The multiplayer pages over the battle: `Page Net Chat`, `Page Net Final` and
//! `Group Net Status`. (`Page Net Spectator` has no items: the observer watches with the
//! ordinary views.)

use super::*;

/// The first item of `kind` on the screen's pages.
fn first_of(cx: &ScreenCtx<'_>, kind: ItemKind) -> Option<ItemId> {
    let tree = &cx.ui.tree;
    cx.pages.iter().find_map(|&p| {
        tree.subtree(p).into_iter().find_map(|n| {
            let item = &tree.layout.items[n];
            (item.kind == kind).then_some(item.id)
        })
    })
}

/// The full-screen chat in battle (`Page Net Chat`: the lines over the screen, the box
/// under them): Enter sends the box ([`NetAction::Chat`]), Escape closes the page at once; while
/// [`NetChatModel::blocked`] (submerged) nothing is sent and the page says "Cannot send
/// messages while underwater!". Back closes it ([`NetAction::ChatClosed`]).
#[derive(Debug, Default)]
pub struct NetChat;

impl NetChat {
    fn lines(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        first_of(cx, ItemKind::StaticText)
    }

    fn edit(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        first_of(cx, ItemKind::EditBox)
    }

    fn show(cx: &mut ScreenCtx<'_>, extra: Option<String>) {
        let mut lines = net(cx).chat.lines.clone();
        lines.extend(extra);
        let id = Self::lines(cx);
        show_newest(cx, id, &lines);
    }
}

impl Screen for NetChat {
    fn name(&self) -> &'static str {
        "net chat"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Page Net Chat"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        Self::show(cx, None);
        let edit = Self::edit(cx);
        focus(cx, edit);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        if let UiEvent::TextSubmitted(id) = *event
            && Some(id) == Self::edit(cx)
        {
            let line = clean(&typed(cx, Some(id)));
            cx.state.clear_text(id);
            if net(cx).chat.blocked {
                let why = NetNotice::Underwater.text(cx.ui);
                Self::show(cx, Some(why));
            } else if !line.is_empty() {
                emit(cx, NetAction::Chat(line));
            }
            cx.state.focus = Some(id);
        }
        Nav::Stay
    }

    /// One Escape closes the page from the focused box (Enter sends, Escape leaves).
    fn escape_goes_back(&self) -> bool {
        true
    }

    fn back(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        emit(cx, NetAction::ChatClosed);
        Nav::Pop
    }
}

/// After the boat's loss, or when done (`Page Net Final`): Continue as an observer
/// ([`NetAction::ContinueAsObserver`]) or Return to base ([`NetAction::ReturnToBase`]);
/// either closes the page. Back does nothing: one of the two is chosen.
#[derive(Debug, Default)]
pub struct NetFinal;

impl Screen for NetFinal {
    fn name(&self) -> &'static str {
        "net final"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Page Net Final"]
    }

    fn enter(&mut self, _cx: &mut ScreenCtx<'_>, _again: bool) {}

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let UiEvent::Clicked(id) = *event else {
            return Nav::Stay;
        };
        match text_of(cx, id) {
            Some(strings::OBSERVER) => {
                emit(cx, NetAction::ContinueAsObserver);
                Nav::Pop
            }
            Some(strings::RETURN_TO_BASE) => {
                emit(cx, NetAction::ReturnToBase);
                Nav::Pop
            }
            _ => Nav::Stay,
        }
    }

    fn back(&mut self, _cx: &mut ScreenCtx<'_>) -> Nav {
        Nav::Stay
    }
}

/// The status overlay (`Group Net Status`: a sheet with one text over the screen) showing
/// [`NetData::status`] ("Synchronizing", "Changing Files", "Leaving Server ...", a
/// refusal); the game closes it ([`close`]). Back does nothing.
#[derive(Debug, Default)]
pub struct NetStatus;

impl Screen for NetStatus {
    fn name(&self) -> &'static str {
        "net status"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Group Net Status"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        let text = net(cx)
            .status
            .as_ref()
            .map(|n| n.text(cx.ui))
            .unwrap_or_default();
        let id = named(cx, "Status Text", ItemKind::StaticText);
        cx.set_text(id, text);
    }

    fn event(&mut self, _cx: &mut ScreenCtx<'_>, _event: &UiEvent) -> Nav {
        Nav::Stay
    }

    fn back(&mut self, _cx: &mut ScreenCtx<'_>) -> Nav {
        Nav::Stay
    }
}
