//! The mod options page's mod sets view: named choices of this data profile with their
//! data fingerprints; save, load, delete.

use opensh_formats::menu::ItemId;

use super::order::{clean_set_name, count, fingerprint_text, installed_choice};
use super::{ModOptions, View, ids, layer_order, layered, own};
use crate::format::{Arg, format};
use crate::screens::{Action, ScreenCtx};
use crate::settings::ModSet;

impl ModOptions {
    /// The sets of this data profile.
    pub(super) fn sets(cx: &ScreenCtx<'_>) -> Vec<ModSet> {
        let profile = &cx.data.mod_options.profile;
        cx.data
            .settings
            .mod_options
            .sets
            .iter()
            .filter(|s| s.profile.eq_ignore_ascii_case(profile))
            .cloned()
            .collect()
    }

    /// A set's layers as the data would get them.
    pub(super) fn set_layers(cx: &ScreenCtx<'_>, set: &ModSet) -> Vec<String> {
        let options = &cx.data.mod_options.options;
        let order = layer_order(options, &set.order);
        let (chosen, _) = installed_choice(options, &layered(&order, &set.chosen));
        chosen
    }

    /// A set's fingerprint text (worked out, or the placeholder).
    pub(super) fn set_fingerprint(&self, cx: &ScreenCtx<'_>, set: &ModSet) -> String {
        let layers = Self::set_layers(cx, set);
        match self
            .fingerprints
            .iter()
            .find(|(n, l, _)| *n == set.name && *l == layers)
        {
            Some((_, _, Ok(f))) => fingerprint_text(*f),
            Some((_, _, Err(_))) => "-".to_string(),
            None => cx.string(own::MOD_WORKING_OUT),
        }
    }

    pub(super) fn set_rows(&self, cx: &ScreenCtx<'_>) -> Vec<String> {
        let template = cx.string(own::MOD_SET_ROW);
        Self::sets(cx)
            .iter()
            .map(|s| {
                let f = self.set_fingerprint(cx, s);
                format(
                    &template,
                    &[Arg::from(&s.name), count(s.chosen.len()), Arg::from(&f)],
                )
            })
            .collect()
    }

    /// "Set N" with the lowest N no set of any profile has.
    pub(super) fn free_name(cx: &ScreenCtx<'_>) -> String {
        let template = cx.string(own::MOD_SET_NAME);
        let all = &cx.data.settings.mod_options.sets;
        (1..)
            .map(|n: i64| clean_set_name(&format(&template, &[Arg::from(n)])))
            .find(|n| !all.iter().any(|s| s.name.eq_ignore_ascii_case(n)))
            .unwrap_or_default()
    }

    pub(super) fn selected_set(&self, cx: &ScreenCtx<'_>) -> Option<ModSet> {
        self.set_selected
            .and_then(|i| Self::sets(cx).get(i).cloned())
    }

    pub(super) fn save_set(&mut self, cx: &mut ScreenCtx<'_>) {
        let profile = cx.data.mod_options.profile.clone();
        let typed = clean_set_name(cx.state.text(ItemId(ids::NAME)).unwrap_or_default());
        let name = if typed.is_empty() {
            Self::free_name(cx)
        } else {
            typed
        };
        let sets = &mut cx.data.settings.mod_options.sets;
        if sets.iter().any(|s| {
            s.name.eq_ignore_ascii_case(&name) && !s.profile.eq_ignore_ascii_case(&profile)
        }) {
            return Self::status_args(cx, own::MOD_SET_TAKEN, &[Arg::from(&name)]);
        }
        let set = ModSet {
            name: name.clone(),
            profile,
            chosen: self.chosen.clone(),
            order: self.order.clone(),
        };
        match sets.iter_mut().find(|s| s.name.eq_ignore_ascii_case(&name)) {
            Some(s) => *s = set,
            None => sets.push(set),
        }
        cx.emit(Action::SettingsChanged(cx.data.settings.clone()));
        self.show(cx, View::Sets);
        self.set_selected = Self::sets(cx).iter().position(|s| s.name == name);
        self.refresh(cx);
        Self::status_args(cx, own::MOD_SET_SAVED, &[Arg::from(&name)]);
    }

    pub(super) fn load_set(&mut self, cx: &mut ScreenCtx<'_>) {
        let Some(set) = self.selected_set(cx) else {
            return Self::status_line(cx, own::MOD_SELECT_SET);
        };
        let options = &cx.data.mod_options.options;
        self.order = layer_order(options, &set.order);
        let (chosen, missing) = installed_choice(options, &layered(&self.order, &set.chosen));
        self.chosen = chosen;
        // Names the set chose that this data set does not list at all count as missing.
        let unknown = set
            .chosen
            .iter()
            .filter(|n| !options.iter().any(|o| o.name.eq_ignore_ascii_case(n)))
            .count();
        let missing = missing + unknown;
        self.selected = None;
        self.show(cx, View::Options);
        if missing == 0 {
            Self::status_args(cx, own::MOD_SET_LOADED, &[Arg::from(&set.name)]);
        } else {
            Self::status_args(
                cx,
                own::MOD_SET_LOADED_MISSING,
                &[Arg::from(&set.name), count(missing)],
            );
        }
    }

    pub(super) fn delete_set(&mut self, cx: &mut ScreenCtx<'_>) {
        let Some(set) = self.selected_set(cx) else {
            return;
        };
        cx.data
            .settings
            .mod_options
            .sets
            .retain(|s| !s.name.eq_ignore_ascii_case(&set.name));
        self.fingerprints.retain(|(n, ..)| *n != set.name);
        cx.emit(Action::SettingsChanged(cx.data.settings.clone()));
        self.show(cx, View::Sets);
        Self::status_args(cx, own::MOD_SET_DELETED, &[Arg::from(&set.name)]);
    }
}
