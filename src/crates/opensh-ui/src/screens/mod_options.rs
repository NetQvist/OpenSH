//! The mod options page (OpenSH's own; the original install has a separate launcher for
//! a pack's optional mods): the data set's optional mods with their descriptions, one per
//! exclusive group, saved in the settings file and laid over the data at the next start
//! (`documentation/game/front-end.md`, "Mod options"). Built on the options page like the
//! graphics page ([`super::graphics`]): one row per option ("`[x]` name"), a button that
//! turns the selected row on or off, one that clears the choice, Apply. The labels are
//! English (the data has no strings for them). Apply emits `SettingsChanged` with the
//! choice in [`crate::settings::ModSelection`].

use opensh_formats::menu::ItemId;

use super::controls::{
    ListPage, OPEN_BUTTON_WIDTH, VISIBLE_ROWS, add_button_under_video, add_list_page,
};
use super::frontend::{strings, text_of};
use super::own;
use super::{Action, Nav, Screen, ScreenCtx};
use crate::format::{Arg, format};
use crate::state::UiEvent;

/// One optional mod as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModOptionRow {
    /// The name (saved in the settings file).
    pub name: String,
    /// A short description (may be empty).
    pub description: String,
    /// Exclusive group (at most one of a group is on).
    pub group: Option<String>,
    /// Its folder exists (an option not installed cannot be turned on).
    pub installed: bool,
}

/// What the game hands the page: the data profile, its options in layer order and those
/// applied in this run.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModOptionsData {
    /// The data profile's id (`gwx`): the settings file keeps one choice per profile.
    pub profile: String,
    /// The options, bottom layer first.
    pub options: Vec<ModOptionRow>,
    /// The options laid over the data in this run.
    pub applied: Vec<String>,
}

/// `chosen` with `name` turned on or off: on turns the others of its group off (returned
/// as the second value); the result keeps the options' order. An option not installed or
/// unknown is never turned on.
pub fn toggle(
    options: &[ModOptionRow],
    chosen: &[String],
    name: &str,
) -> (Vec<String>, Vec<String>) {
    let is = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let mut on: Vec<String> = chosen.to_vec();
    let mut off = Vec::new();
    if on.iter().any(|c| is(c, name)) {
        on.retain(|c| !is(c, name));
    } else if let Some(o) = options.iter().find(|o| is(&o.name, name) && o.installed) {
        if let Some(g) = &o.group {
            let rivals: Vec<String> = options
                .iter()
                .filter(|r| r.group.as_ref() == Some(g) && !is(&r.name, name))
                .map(|r| r.name.clone())
                .collect();
            on.retain(|c| {
                let rival = rivals.iter().any(|r| is(r, c));
                if rival {
                    off.push(c.clone());
                }
                !rival
            });
        }
        on.push(o.name.clone());
    }
    let rank = |c: &String| options.iter().position(|o| is(&o.name, c));
    on.sort_by_key(rank);
    (on, off)
}

/// The added items (ids free in the three data sets).
mod ids {
    /// The options list.
    pub const LIST: u32 = 0x6C01_00D0;
    /// "On / Off".
    pub const TOGGLE: u32 = 0x6C01_00D1;
    /// "None".
    pub const NONE: u32 = 0x6C01_00D2;
    /// "Apply changes".
    pub const APPLY: u32 = 0x6C01_00D4;
    /// The status line.
    pub const STATUS: u32 = 0x6C01_00D5;
    /// The options page's button to this page.
    pub const OPEN: u32 = 0x6C01_00D6;
    /// Every added item of the page.
    pub const PAGE: [u32; 5] = [LIST, TOGGLE, NONE, APPLY, STATUS];
}

/// The options page's "Mod options" button id.
pub const OPEN_BUTTON: u32 = ids::OPEN;

/// Adds the options page's "Mod options" button (a copy of "Video settings", right of the
/// "Graphics" button; once per interface) and shows it only when the data set has
/// optional mods.
pub(crate) fn add_open_button(cx: &mut ScreenCtx<'_>) {
    add_button_under_video(
        cx,
        ids::OPEN,
        "Mod options",
        2.0 * (OPEN_BUTTON_WIDTH + 10.0),
    );
    let label = cx.string(own::MOD_OPTIONS);
    cx.state.set_text(ItemId(ids::OPEN), label);
    let any = !cx.data.mod_options.options.is_empty();
    cx.state.set_visible(ItemId(ids::OPEN), any);
}

/// Shows or hides the page's items (the options page hides them).
pub(crate) fn show_items(cx: &mut ScreenCtx<'_>, on: bool) {
    for id in ids::PAGE {
        cx.state.set_visible(ItemId(id), on);
    }
}

/// The mod options page.
#[derive(Debug, Default)]
pub struct ModOptions {
    chosen: Vec<String>,
    selected: Option<usize>,
}

impl ModOptions {
    fn refresh(&self, cx: &mut ScreenCtx<'_>) {
        let rows = cx
            .data
            .mod_options
            .options
            .iter()
            .map(|o| {
                let on = self.chosen.iter().any(|c| c.eq_ignore_ascii_case(&o.name));
                match (o.installed, on) {
                    (false, _) => {
                        let name =
                            format(&cx.string(own::NOT_INSTALLED_ROW), &[Arg::from(&o.name)]);
                        format!("[-]  {name}")
                    }
                    (true, true) => format!("[x]  {}", o.name),
                    (true, false) => format!("[  ]  {}", o.name),
                }
            })
            .collect();
        let list = ItemId(ids::LIST);
        cx.state.set_rows(list, rows);
        cx.state.select_row(list, self.selected, VISIBLE_ROWS);
    }

    fn status(cx: &mut ScreenCtx<'_>, text: &str) {
        cx.state.set_text(ItemId(ids::STATUS), text);
    }

    /// Shows menu line `id` on the status line.
    fn status_line(cx: &mut ScreenCtx<'_>, id: u32) {
        let text = cx.string(id);
        Self::status(cx, &text);
    }

    fn row(&self, cx: &ScreenCtx<'_>) -> Option<ModOptionRow> {
        self.selected
            .and_then(|i| cx.data.mod_options.options.get(i))
            .cloned()
    }

    fn describe(cx: &ScreenCtx<'_>, o: &ModOptionRow) -> String {
        let s = if o.description.is_empty() {
            cx.string(own::MOD_FOLDER)
        } else {
            o.description.clone()
        };
        if o.installed {
            s
        } else {
            format(&cx.string(own::NOT_INSTALLED), &[Arg::from(&s)])
        }
    }
}

impl Screen for ModOptions {
    fn name(&self) -> &'static str {
        "mod options"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "Page settings"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        add_list_page(
            cx,
            &ListPage {
                list: (ids::LIST, "Mod options list"),
                status: (ids::STATUS, "Mod options status"),
                buttons: &[
                    (ids::TOGGLE, "Mod on off", None, (88.0, 250.0)),
                    (ids::NONE, "Mod none", None, (330.0, 250.0)),
                    (ids::APPLY, "Mod apply", Some(strings::APPLY), (88.0, 205.0)),
                ],
            },
        );
        let title = cx.string(own::MOD_OPTIONS_TITLE);
        super::controls::enter_list_page(cx, &ids::PAGE, &title);
        let (toggle, none) = (cx.string(own::ON_OFF), cx.string(own::NO_MOD));
        cx.state.set_text(ItemId(ids::TOGGLE), toggle);
        cx.state.set_text(ItemId(ids::NONE), none);
        let data = &cx.data.mod_options;
        self.chosen = cx
            .data
            .settings
            .mod_options
            .chosen
            .get(&data.profile)
            .cloned()
            .unwrap_or_default();
        self.refresh(cx);
        let installed = cx.data.mod_options.options.iter().any(|o| o.installed);
        Self::status_line(
            cx,
            if installed {
                own::SELECT_MOD
            } else {
                own::NO_MOD_FOLDERS
            },
        );
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } if item.0 == ids::LIST => {
                self.selected = (row < cx.data.mod_options.options.len()).then_some(row);
                if let Some(o) = self.row(cx) {
                    let text = Self::describe(cx, &o);
                    Self::status(cx, &text);
                }
            }
            UiEvent::Clicked(id) if id.0 == ids::TOGGLE => {
                let Some(o) = self.row(cx) else {
                    Self::status_line(cx, own::SELECT_MOD_FIRST);
                    return Nav::Stay;
                };
                if !o.installed {
                    let text = Self::describe(cx, &o);
                    Self::status(cx, &text);
                    return Nav::Stay;
                }
                let (on, off) = toggle(&cx.data.mod_options.options, &self.chosen, &o.name);
                self.chosen = on;
                self.refresh(cx);
                let text = match off.first() {
                    Some(first) => format(&cx.string(own::TURNED_OFF), &[Arg::from(first)]),
                    None => Self::describe(cx, &o),
                };
                Self::status(cx, &text);
            }
            UiEvent::Clicked(id) if id.0 == ids::NONE => {
                self.chosen.clear();
                self.refresh(cx);
                Self::status_line(cx, own::NO_MODS_CHOSEN);
            }
            UiEvent::Clicked(id)
                if id.0 == ids::APPLY || text_of(cx, id) == Some(strings::APPLY) =>
            {
                let profile = cx.data.mod_options.profile.clone();
                let sel = &mut cx.data.settings.mod_options.chosen;
                if self.chosen.is_empty() {
                    sel.remove(&profile);
                } else {
                    sel.insert(profile, self.chosen.clone());
                }
                cx.emit(Action::SettingsChanged(cx.data.settings.clone()));
                let same = cx.data.mod_options.applied.len() == self.chosen.len()
                    && cx
                        .data
                        .mod_options
                        .applied
                        .iter()
                        .zip(&self.chosen)
                        .all(|(a, b)| a.eq_ignore_ascii_case(b));
                Self::status_line(
                    cx,
                    if same {
                        own::SAVED_IN_EFFECT
                    } else {
                        own::SAVED_NEXT_START
                    },
                );
            }
            _ => {}
        }
        Nav::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, group: Option<&str>, installed: bool) -> ModOptionRow {
        ModOptionRow {
            name: name.into(),
            description: String::new(),
            group: group.map(String::from),
            installed,
        }
    }

    #[test]
    fn a_group_keeps_one_and_order_follows_the_layers() {
        let opts = [
            row("A", None, true),
            row("Medals", Some("badges"), true),
            row("Medals and ranks", Some("badges"), true),
            row("Missing", None, false),
        ];
        let (on, off) = toggle(&opts, &[], "medals and ranks");
        assert_eq!(on, ["Medals and ranks"]);
        assert!(off.is_empty());
        let (on, off) = toggle(&opts, &on, "Medals");
        assert_eq!(on, ["Medals"]);
        assert_eq!(off, ["Medals and ranks"]);
        let (on, _) = toggle(&opts, &on, "A");
        assert_eq!(on, ["A", "Medals"]);
        let (on2, _) = toggle(&opts, &on, "Missing");
        assert_eq!(on2, on, "an option not installed stays off");
        let (on, _) = toggle(&opts, &on, "A");
        assert_eq!(on, ["Medals"]);
    }
}
