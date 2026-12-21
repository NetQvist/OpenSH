//! The Advanced realism page (OpenSH's own): the fidelity setting new missions, patrols and
//! careers start with (`documentation/game/front-end.md`, "Advanced realism";
//! `documentation/game/settings.md`, "Game rules"). On top the profile (Faithful, OpenSH+)
//! and the escort doctrine (Faithful, Hard); then the switches in two groups, the data set's
//! pack options ("Data set options", only those the active data profile carries) and
//! OpenSH's own extras. Each switch row reads "label:  on/off (pack default: on/off)" (an
//! extra's default is the profile's); selecting a row shows its one-line note. Built on the
//! options page like the graphics page ([`super::graphics`]): copies of the page's buttons
//! step the selected row (Previous, Next), clear every override ("Pack defaults") and apply.
//! Stepping a switch back to its default drops the player's choice of it. Apply emits
//! `SettingsChanged` with the choice in [`crate::settings::FidelityOptions`] (the game keeps
//! the pack options per data profile); a running game keeps the setting it started with.
//! Bug fixes never appear here: they have no switch.

use opensh_formats::menu::ItemId;

use super::controls::{ListPage, VISIBLE_ROWS, add_list_page};
use super::fidelity::{self, FidelityData, FidelitySwitch};
use super::frontend::{strings, text_of};
use super::own;
use super::{Action, Nav, Screen, ScreenCtx};
use crate::format::{Arg, format};
use crate::settings::FidelityOptions;
use crate::state::UiEvent;

/// The added items: the ids the game rules page had (free in the three data sets), whose
/// place this page takes on the options page.
mod ids {
    /// The rows list.
    pub const LIST: u32 = 0x6C01_00C0;
    /// "Previous" value.
    pub const PREV: u32 = 0x6C01_00C1;
    /// "Next" value.
    pub const NEXT: u32 = 0x6C01_00C2;
    /// "Pack defaults".
    pub const DEFAULTS: u32 = 0x6C01_00C3;
    /// "Apply changes".
    pub const APPLY: u32 = 0x6C01_00C4;
    /// The status line.
    pub const STATUS: u32 = 0x6C01_00C5;
    /// Every added item of the page.
    pub const PAGE: [u32; 6] = [LIST, PREV, NEXT, DEFAULTS, APPLY, STATUS];
}

/// The options page's "Advanced realism" button id: the game rules page's button, which
/// leads here.
pub const OPEN_BUTTON: u32 = fidelity::OPEN_BUTTON;

/// Adds the options page's "Advanced realism" button (the game rules page's place: a copy
/// of "Video settings", right of the "Mod options" button; once per interface), labelled
/// for this page.
pub(crate) fn add_open_button(cx: &mut ScreenCtx<'_>) {
    fidelity::add_open_button(cx);
    let label = cx.string(own::ADVANCED_BUTTON);
    cx.state.set_text(ItemId(OPEN_BUTTON), label);
}

/// Shows or hides the page's items (the options page hides them).
pub(crate) fn show_items(cx: &mut ScreenCtx<'_>, on: bool) {
    for id in ids::PAGE {
        cx.state.set_visible(ItemId(id), on);
    }
}

/// A group of switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// The data set's pack options.
    Pack,
    /// OpenSH's own extras.
    Extras,
}

/// One row of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    /// The profile.
    Profile,
    /// The escort doctrine.
    Escorts,
    /// A group's heading.
    Group(Group),
    /// A switch, by its place in [`FidelityData::switches`].
    Switch(usize),
}

/// The page's rows for `data`: the profile, the escorts, the pack options' heading and
/// rows, the extras' heading and rows (each group in the registry's order).
pub fn rows(data: &FidelityData) -> Vec<Row> {
    let of = |pack: bool| {
        data.switches
            .iter()
            .enumerate()
            .filter(move |(_, s)| s.pack_option == pack)
            .map(|(i, _)| Row::Switch(i))
    };
    let mut out = vec![Row::Profile, Row::Escorts, Row::Group(Group::Pack)];
    out.extend(of(true));
    out.push(Row::Group(Group::Extras));
    out.extend(of(false));
    out
}

/// `o` with `row` stepped (Next: OpenSH+, Hard escorts, a switch on; Previous the other
/// way; a heading does nothing). A switch stepped to its default drops the player's choice.
pub fn step(o: &FidelityOptions, data: &FidelityData, row: Row, dir: i32) -> FidelityOptions {
    let row = match row {
        Row::Profile => fidelity::Row::Profile,
        Row::Escorts => fidelity::Row::Escorts,
        Row::Switch(i) => fidelity::Row::Switch(i),
        Row::Group(_) => return o.clone(),
    };
    fidelity::step(o, data, row, dir)
}

/// `o` with every override cleared ("Pack defaults"): each pack option at the data set's
/// shipped state, each extra at the profile's; the profile, the escorts and the other data
/// profiles' pack options stay.
pub fn pack_defaults(o: &FidelityOptions) -> FidelityOptions {
    FidelityOptions {
        overrides: Default::default(),
        ..o.clone()
    }
}

/// The value text of switch `s` in `o`: "on/off (pack default: on/off)" for a pack option,
/// "on/off (default: on/off)" for an extra (`line` resolves a menu line).
fn switch_value(s: &FidelitySwitch, o: &FidelityOptions, line: &dyn Fn(u32) -> String) -> String {
    let word = |on: bool| line(if on { own::ON } else { own::OFF });
    let pattern = if s.pack_option {
        own::PACK_DEFAULT_VALUE
    } else {
        own::EXTRA_DEFAULT_VALUE
    };
    let value = word(fidelity::switch_on(o, s));
    let default = word(s.default_in(o.profile));
    format(&line(pattern), &[Arg::from(&value), Arg::from(&default)])
}

/// The text of `row` in the list (`line` resolves a menu line).
pub fn row_text(
    row: Row,
    o: &FidelityOptions,
    data: &FidelityData,
    line: &dyn Fn(u32) -> String,
) -> String {
    match row {
        Row::Profile => format!(
            "{}:  {}",
            fidelity::label_text(fidelity::Row::Profile, data, line),
            fidelity::value_text(fidelity::Row::Profile, o, data, line)
        ),
        Row::Escorts => format!(
            "{}:  {}",
            fidelity::label_text(fidelity::Row::Escorts, data, line),
            fidelity::value_text(fidelity::Row::Escorts, o, data, line)
        ),
        Row::Group(Group::Pack) if !data.switches.iter().any(|s| s.pack_option) => format!(
            "-- {} --  {}",
            line(own::PACK_GROUP),
            line(own::NO_PACK_OPTIONS)
        ),
        Row::Group(g) => format!(
            "-- {} --",
            line(match g {
                Group::Pack => own::PACK_GROUP,
                Group::Extras => own::EXTRA_GROUP,
            })
        ),
        Row::Switch(i) => data.switches.get(i).map_or_else(String::new, |s| {
            format!(
                "{}:  {}",
                fidelity::label_text(fidelity::Row::Switch(i), data, line),
                switch_value(s, o, line)
            )
        }),
    }
}

/// The note of `row` (a switch's says whether it is a pack option or an extra).
pub fn note_text(row: Row, data: &FidelityData, line: &dyn Fn(u32) -> String) -> String {
    match row {
        Row::Profile => fidelity::note_text(fidelity::Row::Profile, data, line),
        Row::Escorts => fidelity::note_text(fidelity::Row::Escorts, data, line),
        Row::Group(Group::Pack) => line(own::PACK_GROUP_NOTE),
        Row::Group(Group::Extras) => line(own::EXTRA_GROUP_NOTE),
        Row::Switch(i) => fidelity::note_text(fidelity::Row::Switch(i), data, line),
    }
}

/// The Advanced realism page.
#[derive(Debug, Default)]
pub struct AdvancedRealism {
    edit: FidelityOptions,
    selected: Option<usize>,
}

impl AdvancedRealism {
    fn refresh(&self, cx: &mut ScreenCtx<'_>) {
        let data = &cx.data.fidelity;
        let line = |id: u32| cx.string(id);
        let rows = rows(data)
            .into_iter()
            .map(|r| row_text(r, &self.edit, data, &line))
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

impl Screen for AdvancedRealism {
    fn name(&self) -> &'static str {
        "advanced realism"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "Page settings"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        add_list_page(
            cx,
            &ListPage {
                list: (ids::LIST, "Realism list"),
                status: (ids::STATUS, "Realism status"),
                buttons: &[
                    (ids::PREV, "Realism previous", None, (88.0, 250.0)),
                    (ids::NEXT, "Realism next", None, (330.0, 250.0)),
                    (ids::DEFAULTS, "Realism pack defaults", None, (330.0, 205.0)),
                    (
                        ids::APPLY,
                        "Realism apply",
                        Some(strings::APPLY),
                        (88.0, 205.0),
                    ),
                ],
            },
        );
        let title = cx.string(own::ADVANCED_TITLE);
        super::controls::enter_list_page(cx, &ids::PAGE, &title);
        for (id, label) in [
            (ids::PREV, format!("< {}", cx.string(strings::PREVIOUS))),
            (ids::NEXT, format!("{} >", cx.string(strings::NEXT))),
            (ids::DEFAULTS, cx.string(own::PACK_DEFAULTS)),
        ] {
            cx.state.set_text(ItemId(id), label);
        }
        self.edit = cx.data.settings.fidelity.clone();
        self.refresh(cx);
        Self::status_line(cx, own::ADVANCED_SELECT);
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
                self.edit = pack_defaults(&self.edit);
                self.refresh(cx);
                Self::status_line(cx, own::ADVANCED_DEFAULTS);
            }
            UiEvent::Clicked(id)
                if id.0 == ids::APPLY || text_of(cx, id) == Some(strings::APPLY) =>
            {
                cx.data.settings.fidelity = self.edit.clone();
                cx.emit(Action::SettingsChanged(cx.data.settings.clone()));
                Self::status_line(cx, own::ADVANCED_APPLIED);
            }
            _ => {}
        }
        Nav::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{EscortChoice, FidelityProfile};

    /// An extra, a pack option shipped on and one shipped off.
    fn data() -> FidelityData {
        let switch = |name: &str, pack_option, defaults| FidelitySwitch {
            name: name.into(),
            label: 1,
            note: 2,
            pack_option,
            defaults,
        };
        FidelityData {
            switches: vec![
                switch("charge_deafening", false, [false, true]),
                switch("pack_repair_time", true, [true, true]),
                switch("pack_diesel_overload", true, [false, false]),
            ],
        }
    }

    fn line(id: u32) -> String {
        match id {
            own::PACK_DEFAULT_VALUE => "%s (pack default: %s)".into(),
            own::EXTRA_DEFAULT_VALUE => "%s (default: %s)".into(),
            own::ON => "on".into(),
            own::OFF => "off".into(),
            own::RULE_SET => "%s (set)".into(),
            own::PACK_OPTION_NOTE => "Pack option: %s".into(),
            own::EXTRA_NOTE => "OpenSH extra: %s".into(),
            1 => "Label".into(),
            2 => "Note".into(),
            id => id.to_string(),
        }
    }

    #[test]
    fn rows_put_the_pack_options_before_the_extras() {
        let d = data();
        assert_eq!(
            rows(&d),
            [
                Row::Profile,
                Row::Escorts,
                Row::Group(Group::Pack),
                Row::Switch(1),
                Row::Switch(2),
                Row::Group(Group::Extras),
                Row::Switch(0),
            ]
        );
        // A data set that carries no option: its heading says so.
        let stock = FidelityData {
            switches: vec![d.switches[0].clone()],
        };
        assert_eq!(rows(&stock)[3], Row::Group(Group::Extras));
        let o = FidelityOptions::default();
        let heading = row_text(Row::Group(Group::Pack), &o, &stock, &line);
        assert!(
            heading.contains(&own::NO_PACK_OPTIONS.to_string()),
            "{heading}"
        );
    }

    #[test]
    fn a_row_shows_its_value_and_its_default() {
        let d = data();
        let o = FidelityOptions::default();
        assert_eq!(
            row_text(Row::Switch(1), &o, &d, &line),
            "Label:  on (pack default: on)"
        );
        assert_eq!(
            row_text(Row::Switch(2), &o, &d, &line),
            "Label:  off (pack default: off)"
        );
        assert_eq!(
            row_text(Row::Switch(0), &o, &d, &line),
            "Label:  off (default: off)"
        );
        let set = step(&o, &d, Row::Switch(1), -1);
        assert_eq!(
            row_text(Row::Switch(1), &set, &d, &line),
            "Label:  off (pack default: on)"
        );
        let plus = step(&o, &d, Row::Profile, 1);
        assert_eq!(
            row_text(Row::Switch(0), &plus, &d, &line),
            "Label:  on (default: on)"
        );
    }

    #[test]
    fn steps_and_the_reset_restore_the_defaults() {
        let d = data();
        let mut o = FidelityOptions {
            data_profile: "oae".into(),
            ..FidelityOptions::default()
        };
        o.other_packs
            .entry("gwx".into())
            .or_default()
            .insert("pack_snorkel_rule".into(), true);
        // A shipped-on option turned off, a shipped-off one on, an extra on.
        let mut set = step(&o, &d, Row::Switch(1), -1);
        set = step(&set, &d, Row::Switch(2), 1);
        set = step(&set, &d, Row::Switch(0), 1);
        set = step(&set, &d, Row::Escorts, 1);
        assert_eq!(set.overrides.len(), 3);
        assert_eq!(set.overrides.get("pack_repair_time"), Some(&false));
        assert_eq!(set.overrides.get("pack_diesel_overload"), Some(&true));
        // Stepping back to the default drops the choice; a heading does nothing.
        assert!(
            !step(&set, &d, Row::Switch(1), 1)
                .overrides
                .contains_key("pack_repair_time")
        );
        assert_eq!(step(&set, &d, Row::Group(Group::Pack), 1), set);
        // Pack defaults: every override cleared, the rest kept.
        let reset = pack_defaults(&set);
        assert!(reset.overrides.is_empty());
        assert_eq!(reset.escorts, EscortChoice::Hard);
        assert_eq!(reset.profile, FidelityProfile::Faithful);
        assert_eq!(reset.other_packs, o.other_packs);
        assert_eq!(reset.data_profile, "oae");
        for (i, s) in d.switches.iter().enumerate() {
            assert_eq!(
                fidelity::switch_on(&reset, s),
                s.default_in(reset.profile),
                "row {i}"
            );
        }
    }

    #[test]
    fn notes_come_from_the_switch_and_the_groups() {
        let d = data();
        assert_eq!(
            note_text(Row::Group(Group::Pack), &d, &line),
            own::PACK_GROUP_NOTE.to_string()
        );
        assert_eq!(
            note_text(Row::Group(Group::Extras), &d, &line),
            own::EXTRA_GROUP_NOTE.to_string()
        );
        assert_eq!(note_text(Row::Switch(1), &d, &line), "Pack option: Note");
        assert_eq!(note_text(Row::Switch(0), &d, &line), "OpenSH extra: Note");
        assert!(!note_text(Row::Profile, &d, &line).is_empty());
    }
}
