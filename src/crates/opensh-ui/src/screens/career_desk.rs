//! The career between patrols (`documentation/ui/screens/front-end.md`, "Screens and the front end"):
//! the dockyard (`Page Uboat`), the barracks (`Page barracks`) and the log pages (`Page_CareerHist`,
//! `Page_Awards`, `Page_UboatAces`, `Page_PersFiles`, `Page_Transfer`).
//!
//! The interface does not know the career's rules or files (`opensh-campaign` is beside
//! it, not below): the game registers a [`CareerDesk`] ([`super::FrontEndData::career_desk`]) that lists
//! the career starts and the saved careers, reads a career save, answers with plain view
//! models and carries out the player's choices (buy, enlist, transfer), writing the save.
//! Without a desk the pages are shown as laid out, with no starts and no saved careers.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use opensh_formats::menu::{ItemId, ItemKind};

use super::career::{CareerStart, SavedCareer};
use super::{Action, FrontEndData, Nav, PointerEvent, PointerPhase, Screen, ScreenCtx};
use crate::format::{Arg, format};
use crate::hud::model::{CompartmentModel, CrewModel, crew_look};
use crate::hud::pages::Crew;
use crate::state::UiEvent;
use crate::tree::Rect;

mod barracks;
mod dockyard;
mod logs;
#[cfg(test)]
mod tests;
mod towers;
mod view;

pub use barracks::*;
pub use dockyard::*;
pub use logs::*;
pub use towers::*;
pub use view::*;

fn set_named(cx: &mut ScreenCtx<'_>, name: &str, text: impl Into<String>) {
    let id = cx.item_named(name);
    cx.set_text(id, text);
}

fn name_of(cx: &ScreenCtx<'_>, string: Option<u32>, name: &str) -> String {
    match string.map(|s| title(cx, s)) {
        Some(s) if !s.is_empty() => s,
        _ => name.to_string(),
    }
}

/// A menu string's first line (a card's title; the whole of a one-line string).
fn title(cx: &ScreenCtx<'_>, string: u32) -> String {
    let s = cx.string(string);
    s.split("||").next().unwrap_or("").trim().to_string()
}

/// Tells the player why.
pub(super) fn refuse(cx: &mut ScreenCtx<'_>, said: &Said) -> Nav {
    let text = said.show(cx);
    cx.emit(Action::NotAvailable("career: refused"));
    tracing::info!("career: refused: {text}");
    Nav::Ask(super::Dialog {
        tag: "career refusal",
        title: String::new(),
        text,
        buttons: vec!["OK".to_string()],
    })
}
