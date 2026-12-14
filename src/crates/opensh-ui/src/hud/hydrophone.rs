//! The sound station's notepad (`Page interior`'s `Bloc notes`, every set's layout): the
//! contact type the player picks (`Type val`, stepped by `Next type`), the dial's bearing
//! (`Bearing val`) and `Accept`, which plots the bearing on the map
//! (`documentation/ui/hud.md`, "Hydrophone station"). Shown while
//! [`HudModel::hydrophone`] is set (the player at the hydrophone's eye point).

use std::collections::HashMap;

use opensh_formats::menu::ItemId;

use super::model::{HudModel, PageCommand};
use super::{Hot, find};
use crate::Ui;
use crate::state::UiState;
use crate::tree::{NodeIndex, UiTree};

/// The layout page with the notepad (the interior views' page).
pub const PAGE: &str = "Page interior";

/// The notepad's items.
#[derive(Debug, Default)]
pub(crate) struct HydrophonePage {
    /// The page, if the layout has it.
    pub page: Option<NodeIndex>,
    type_val: Option<ItemId>,
    bearing_val: Option<ItemId>,
}

impl HydrophonePage {
    /// Binds the notepad by its items' names; `Next type` and `Accept` become page orders.
    pub fn bind(tree: &UiTree, hot: &mut HashMap<ItemId, Hot>) -> HydrophonePage {
        let Some(page) = tree.find_page(PAGE) else {
            tracing::debug!("hud: no `{PAGE}` in the layout");
            return HydrophonePage::default();
        };
        if let Some(id) = find::id(tree, page, "Next type") {
            hot.insert(id, Hot::Page(PageCommand::HydrophoneNextType));
        }
        if let Some(id) = find::id(tree, page, "Accept") {
            hot.insert(id, Hot::Page(PageCommand::HydrophoneAccept));
        }
        HydrophonePage {
            page: Some(page),
            type_val: find::id(tree, page, "Type val"),
            bearing_val: find::id(tree, page, "Bearing val"),
        }
    }

    /// Sets the type's word and the bearing (three digits, as the reports read them).
    pub fn update(&self, ui: &Ui, state: &mut UiState, model: &HudModel) {
        let Some(h) = model.hydrophone.as_ref() else {
            return;
        };
        if let Some(t) = self.type_val {
            let word = ui.strings.get(h.type_string).unwrap_or("");
            state.set_text(t, word.trim().to_string());
        }
        if let Some(b) = self.bearing_val {
            state.set_text(b, format!("{:03}", h.bearing_deg.rem_euclid(360)));
        }
    }
}
