//! The game rules page (OpenSH's own): the fidelity setting new missions, patrols and
//! careers start with (`documentation/game/settings.md`, "Game rules"). One row for the
//! profile (Faithful, OpenSH+), one for the escort doctrine (Faithful, Hard), then one per
//! switch the game offers: OpenSH's own extras, and the data set's pack options where the
//! active data profile carries their values ([`FidelityData`]). Built on the options page
//! like the graphics page ([`super::graphics`]): a list of "label:  value" rows, copies of
//! the page's buttons step the selected row's value (Previous, Next), restore the
//! defaults and apply. A switch row reads its value as the profile sets it, or the player's
//! own choice marked as such; stepping a switch back to the profile's value drops the
//! choice. Apply emits `SettingsChanged` with the choice in
//! [`crate::settings::FidelityOptions`]; a running game keeps the setting it started with.

use opensh_formats::menu::ItemId;

use super::controls::{
    ListPage, OPEN_BUTTON_WIDTH, VISIBLE_ROWS, add_button_under_video, add_list_page,
};
use super::frontend::{strings, text_of};
use super::own;
use super::{Action, Nav, Screen, ScreenCtx};
use crate::format::{Arg, format};
use crate::settings::{EscortChoice, FidelityOptions, FidelityProfile};
use crate::state::UiEvent;

/// One switch as the page offers it (the game fills them from the simulation's switch
/// registry).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FidelitySwitch {
    /// The switch's name (`charge_deafening`; the settings file's key).
    pub name: String,
    /// Menu line of its label.
    pub label: u32,
    /// Menu line of its note.
    pub note: u32,
    /// A data set's pack option (else one of OpenSH's own extras).
    pub pack_option: bool,
    /// Whether it is on in each profile, by [`FidelityProfile::ALL`].
    pub defaults: [bool; 2],
}

impl FidelitySwitch {
    /// Whether the switch is on in `profile` without a choice of the player's.
    pub fn default_in(&self, profile: FidelityProfile) -> bool {
        self.defaults[profile as usize]
    }
}

/// What the game hands the page: the switches it offers, in the registry's order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FidelityData {
    /// The switches.
    pub switches: Vec<FidelitySwitch>,
}

/// The added items (ids free in the three data sets).
mod ids {
    /// The rules list.
    pub const LIST: u32 = 0x6C01_00C0;
    /// "Previous" value.
    pub const PREV: u32 = 0x6C01_00C1;
    /// "Next" value.
    pub const NEXT: u32 = 0x6C01_00C2;
    /// "Defaults".
    pub const DEFAULTS: u32 = 0x6C01_00C3;
    /// "Apply changes".
    pub const APPLY: u32 = 0x6C01_00C4;
    /// The status line.
    pub const STATUS: u32 = 0x6C01_00C5;
    /// The options page's button to this page.
    pub const OPEN: u32 = 0x6C01_00C6;
    /// Every added item of the page.
    pub const PAGE: [u32; 6] = [LIST, PREV, NEXT, DEFAULTS, APPLY, STATUS];
}

/// The options page's "Game rules" button id.
pub const OPEN_BUTTON: u32 = ids::OPEN;

/// Adds the options page's "Game rules" button (a copy of "Video settings", right of the
/// "Mod options" button; once per interface).
pub(crate) fn add_open_button(cx: &mut ScreenCtx<'_>) {
    add_button_under_video(
        cx,
        ids::OPEN,
        "Game rules",
        3.0 * (OPEN_BUTTON_WIDTH + 10.0),
    );
    let label = cx.string(own::RULES_BUTTON);
    cx.state.set_text(ItemId(ids::OPEN), label);
}

/// Shows or hides the page's items (the options page hides them).
pub(crate) fn show_items(cx: &mut ScreenCtx<'_>, on: bool) {
    for id in ids::PAGE {
        cx.state.set_visible(ItemId(id), on);
    }
}

/// One row of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    /// The profile.
    Profile,
    /// The escort doctrine.
    Escorts,
    /// A switch, by its place in [`FidelityData::switches`].
    Switch(usize),
}

/// The page's rows for `data`: the profile, the escorts, the switches.
pub fn rows(data: &FidelityData) -> Vec<Row> {
    [Row::Profile, Row::Escorts]
        .into_iter()
        .chain((0..data.switches.len()).map(Row::Switch))
        .collect()
}

/// Whether switch `s` is on in `o`: the player's choice, else the profile's.
pub fn switch_on(o: &FidelityOptions, s: &FidelitySwitch) -> bool {
    o.overrides
        .get(&s.name)
        .copied()
        .unwrap_or_else(|| s.default_in(o.profile))
}

/// `o` with `row` stepped: Next turns the profile to OpenSH+, the escorts to Hard and a
/// switch on; Previous the other way. A switch stepped to the profile's value drops the
/// player's choice of it.
pub fn step(o: &FidelityOptions, data: &FidelityData, row: Row, dir: i32) -> FidelityOptions {
    let mut o = o.clone();
    let up = dir > 0;
    match row {
        Row::Profile => {
            o.profile = if up {
                FidelityProfile::OpenShPlus
            } else {
                FidelityProfile::Faithful
            };
        }
        Row::Escorts => {
            o.escorts = if up {
                EscortChoice::Hard
            } else {
                EscortChoice::Faithful
            };
        }
        Row::Switch(i) => {
            if let Some(s) = data.switches.get(i) {
                if s.default_in(o.profile) == up {
                    o.overrides.remove(&s.name);
                } else {
                    o.overrides.insert(s.name.clone(), up);
                }
            }
        }
    }
    o
}

/// The value text of `row` (`line` resolves a menu line).
pub fn value_text(
    row: Row,
    o: &FidelityOptions,
    data: &FidelityData,
    line: &dyn Fn(u32) -> String,
) -> String {
    match row {
        Row::Profile => line(match o.profile {
            FidelityProfile::Faithful => own::FAITHFUL,
            FidelityProfile::OpenShPlus => own::OPENSH_PLUS,
        }),
        Row::Escorts => line(match o.escorts {
            EscortChoice::Faithful => own::FAITHFUL,
            EscortChoice::Hard => own::HARD,
        }),
        Row::Switch(i) => {
            let Some(s) = data.switches.get(i) else {
                return String::new();
            };
            let value = line(if switch_on(o, s) { own::ON } else { own::OFF });
            if o.overrides.contains_key(&s.name) {
                format(&line(own::RULE_SET), &[Arg::from(&value)])
            } else {
                value
            }
        }
    }
}

/// The label text of `row` (a switch without a line of its own shows its name).
pub fn label_text(row: Row, data: &FidelityData, line: &dyn Fn(u32) -> String) -> String {
    match row {
        Row::Profile => line(own::RULES_PROFILE),
        Row::Escorts => line(own::RULES_ESCORTS),
        Row::Switch(i) => data.switches.get(i).map_or_else(String::new, |s| {
            let l = line(s.label);
            if l.trim().is_empty() {
                s.name.replace('_', " ")
            } else {
                l
            }
        }),
    }
}

/// The note of `row` (a switch's says whether it is an extra or a pack option).
pub fn note_text(row: Row, data: &FidelityData, line: &dyn Fn(u32) -> String) -> String {
    match row {
        Row::Profile => line(own::RULES_PROFILE_NOTE),
        Row::Escorts => line(own::RULES_ESCORTS_NOTE),
        Row::Switch(i) => data.switches.get(i).map_or_else(String::new, |s| {
            let kind = if s.pack_option {
                own::PACK_OPTION_NOTE
            } else {
                own::EXTRA_NOTE
            };
            format(&line(kind), &[Arg::from(&line(s.note))])
        }),
    }
}

/// The game rules page.
#[derive(Debug, Default)]
pub struct Rules {
    edit: FidelityOptions,
    selected: Option<usize>,
}

impl Rules {
    fn refresh(&self, cx: &mut ScreenCtx<'_>) {
        let data = &cx.data.fidelity;
        let line = |id: u32| cx.string(id);
        let rows = rows(data)
            .into_iter()
            .map(|r| {
                format!(
                    "{}:  {}",
                    label_text(r, data, &line),
                    value_text(r, &self.edit, data, &line)
                )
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

    fn row(&self, cx: &ScreenCtx<'_>) -> Option<Row> {
        self.selected
            .and_then(|i| rows(&cx.data.fidelity).get(i).copied())
    }

    fn step(&mut self, cx: &mut ScreenCtx<'_>, dir: i32) {
        let Some(row) = self.row(cx) else {
            Self::status_line(cx, own::SELECT_SETTING_FIRST);
            return;
        };
        self.edit = step(&self.edit, &cx.data.fidelity, row, dir);
        self.refresh(cx);
    }
}

impl Screen for Rules {
    fn name(&self) -> &'static str {
        "game rules"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "Page settings"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        add_list_page(
            cx,
            &ListPage {
                list: (ids::LIST, "Rules list"),
                status: (ids::STATUS, "Rules status"),
                buttons: &[
                    (ids::PREV, "Rules previous", None, (88.0, 250.0)),
                    (ids::NEXT, "Rules next", None, (330.0, 250.0)),
                    (ids::DEFAULTS, "Rules defaults", None, (330.0, 205.0)),
                    (
                        ids::APPLY,
                        "Rules apply",
                        Some(strings::APPLY),
                        (88.0, 205.0),
                    ),
                ],
            },
        );
        let title = cx.string(own::RULES_TITLE);
        super::controls::enter_list_page(cx, &ids::PAGE, &title);
        for (id, label) in [
            (ids::PREV, format!("< {}", cx.string(strings::PREVIOUS))),
            (ids::NEXT, format!("{} >", cx.string(strings::NEXT))),
            (ids::DEFAULTS, cx.string(own::DEFAULTS)),
        ] {
            cx.state.set_text(ItemId(id), label);
        }
        self.edit = cx.data.settings.fidelity.clone();
        self.refresh(cx);
        Self::status_line(cx, own::SELECT_RULE);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } if item.0 == ids::LIST => {
                let all = rows(&cx.data.fidelity);
                self.selected = (row < all.len()).then_some(row);
                if let Some(r) = self.selected.map(|i| all[i]) {
                    let text = note_text(r, &cx.data.fidelity, &|id| cx.string(id));
                    Self::status(cx, &text);
                }
            }
            UiEvent::Clicked(id) if id.0 == ids::PREV => self.step(cx, -1),
            UiEvent::Clicked(id) if id.0 == ids::NEXT => self.step(cx, 1),
            UiEvent::Clicked(id) if id.0 == ids::DEFAULTS => {
                self.edit = FidelityOptions::default();
                self.refresh(cx);
                Self::status_line(cx, own::RULES_DEFAULTS);
            }
            UiEvent::Clicked(id)
                if id.0 == ids::APPLY || text_of(cx, id) == Some(strings::APPLY) =>
            {
                cx.data.settings.fidelity = self.edit.clone();
                cx.emit(Action::SettingsChanged(cx.data.settings.clone()));
                Self::status_line(cx, own::RULES_APPLIED);
            }
            _ => {}
        }
        Nav::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> FidelityData {
        FidelityData {
            switches: vec![
                FidelitySwitch {
                    name: "charge_deafening".into(),
                    label: 1,
                    note: 2,
                    pack_option: false,
                    defaults: [false, true],
                },
                FidelitySwitch {
                    name: "pack_night_vision_cut".into(),
                    label: 3,
                    note: 4,
                    pack_option: true,
                    defaults: [false, false],
                },
            ],
        }
    }

    #[test]
    fn rows_step_and_a_choice_equal_to_the_profile_is_dropped() {
        let d = data();
        assert_eq!(
            rows(&d),
            [Row::Profile, Row::Escorts, Row::Switch(0), Row::Switch(1)]
        );
        let o = FidelityOptions::default();
        let plus = step(&o, &d, Row::Profile, 1);
        assert_eq!(plus.profile, FidelityProfile::OpenShPlus);
        assert!(switch_on(&plus, &d.switches[0]), "an extra in OpenSH+");
        assert!(!switch_on(&plus, &d.switches[1]), "a pack option stays off");
        assert_eq!(step(&plus, &d, Row::Profile, -1), o);
        assert_eq!(step(&o, &d, Row::Escorts, 1).escorts, EscortChoice::Hard);
        // A choice against the profile is kept; stepping back to it drops it.
        let off = step(&plus, &d, Row::Switch(0), -1);
        assert_eq!(off.overrides.get("charge_deafening"), Some(&false));
        assert!(!switch_on(&off, &d.switches[0]));
        assert!(step(&off, &d, Row::Switch(0), 1).overrides.is_empty());
        let pack = step(&o, &d, Row::Switch(1), 1);
        assert!(switch_on(&pack, &d.switches[1]));
        assert_eq!(step(&pack, &d, Row::Switch(9), 1), pack, "no such row");
    }

    #[test]
    fn values_read_the_profile_or_the_players_choice() {
        let d = data();
        let line = |id: u32| match id {
            own::RULE_SET => "%s (set)".to_string(),
            id => id.to_string(),
        };
        let o = FidelityOptions::default();
        assert_eq!(
            value_text(Row::Profile, &o, &d, &line),
            own::FAITHFUL.to_string()
        );
        assert_eq!(
            value_text(Row::Switch(0), &o, &d, &line),
            own::OFF.to_string()
        );
        let set = step(&o, &d, Row::Switch(0), 1);
        assert_eq!(
            value_text(Row::Switch(0), &set, &d, &line),
            format!("{} (set)", own::ON)
        );
        assert_eq!(label_text(Row::Switch(1), &d, &line), "3");
        let blank = |_: u32| String::new();
        assert_eq!(
            label_text(Row::Switch(1), &d, &blank),
            "pack night vision cut"
        );
    }
}
