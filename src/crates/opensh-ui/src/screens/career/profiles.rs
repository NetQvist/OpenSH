use super::*;

/// Menu strings of the profiles page.
pub mod profile_strings {
    /// Profiles list (label).
    pub const LIST: u32 = 154;
    /// Delete profile.
    pub const DELETE: u32 = 156;
    /// Enter new profile (label).
    pub const NEW: u32 = 206;
    /// Accept.
    pub const ACCEPT: u32 = 212;
}

/// Stock ids of the profiles page (`Page SetPlayerName`).
pub(super) mod profile_ids {
    /// The profiles list.
    pub const LIST: u32 = 0x6500_000A;
    /// The name box.
    pub const NAME: u32 = 0x6500_0002;
    /// An unlabelled button (string 155 is empty).
    pub const EMPTY: u32 = 0x6500_0004;
}

/// Longest profile name kept.
pub(super) const PROFILE_NAME_MAX: usize = 24;

/// PROFILES (`Page SetPlayerName`, opened by CAREER; observed): the profiles list, Delete
/// profile, Enter new profile with Accept. Accept makes the typed name the current profile
/// (adding it to the list) and opens the career page; a row of the list puts its name in
/// the box. The profiles live in the settings file (`[Profile] Names`).
#[derive(Debug, Default)]
pub struct Profiles {
    pub(super) selected: usize,
}

impl Profiles {
    pub(super) fn names(cx: &ScreenCtx<'_>) -> Vec<String> {
        let p = &cx.data.settings.profile;
        let mut names = p.names.clone();
        if !p.name.is_empty() && !names.contains(&p.name) {
            names.push(p.name.clone());
        }
        names
    }

    pub(super) fn list(&mut self, cx: &mut ScreenCtx<'_>) {
        let names = Self::names(cx);
        let current = &cx.data.settings.profile.name;
        self.selected = names.iter().position(|n| n == current).unwrap_or(0);
        let n = names.len();
        if let Some(list) = cx.item(profile_ids::LIST) {
            cx.state.set_rows(list, names.clone());
            cx.state
                .select_row(list, (n > 0).then_some(self.selected), 1);
        }
        let name = names.get(self.selected).cloned().unwrap_or_default();
        let edit = cx.item(profile_ids::NAME);
        cx.set_text(edit, name);
        profile_line(cx);
    }

    /// Makes `name` the current profile (added to the list) and saves the settings.
    pub(super) fn choose(cx: &mut ScreenCtx<'_>, name: &str) {
        let p = &mut cx.data.settings.profile;
        if p.name != name {
            // Another captain: the first rank until a career promotes him (ours).
            p.rank.clear();
        }
        p.name = name.to_string();
        if !p.names.iter().any(|n| n == name) {
            p.names.push(name.to_string());
        }
        cx.emit(Action::SettingsChanged(cx.data.settings.clone()));
    }

    pub(super) fn accept(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        let typed = cx
            .item(profile_ids::NAME)
            .and_then(|id| cx.state.text(id))
            .unwrap_or("")
            .replace(['|', '\r', '\n'], " ");
        let name: String = typed.trim().chars().take(PROFILE_NAME_MAX).collect();
        if name.is_empty() {
            return Nav::Stay;
        }
        Self::choose(cx, &name);
        Nav::Push(Box::new(CareerMenu))
    }
}

impl Screen for Profiles {
    fn name(&self) -> &'static str {
        "profiles"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["background", "SetPlayerName"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        let empty = cx.item(profile_ids::EMPTY);
        cx.show(empty, false);
        self.list(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } if Some(item) == cx.item(profile_ids::LIST) => {
                let names = Self::names(cx);
                if let Some(n) = names.get(row) {
                    self.selected = row;
                    let edit = cx.item(profile_ids::NAME);
                    cx.set_text(edit, n.clone());
                }
                Nav::Stay
            }
            UiEvent::TextSubmitted(id) if Some(id) == cx.item(profile_ids::NAME) => self.accept(cx),
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(profile_strings::ACCEPT) => self.accept(cx),
                Some(profile_strings::DELETE) if !Self::names(cx).is_empty() => Nav::Ask(Dialog {
                    tag: "delete profile",
                    title: cx.string(profile_strings::DELETE),
                    text: cx.string(office_strings::SURE),
                    buttons: vec![
                        cx.string(super::super::frontend::strings::YES),
                        cx.string(super::super::frontend::strings::NO),
                    ],
                }),
                _ => Nav::Stay,
            },
            _ => Nav::Stay,
        }
    }

    fn dialog(&mut self, cx: &mut ScreenCtx<'_>, tag: &'static str, button: usize) -> Nav {
        if tag == "delete profile" && button == 0 {
            let names = Self::names(cx);
            if let Some(gone) = names.get(self.selected).cloned() {
                let p = &mut cx.data.settings.profile;
                p.names.retain(|n| *n != gone);
                if p.name == gone {
                    p.name = p.names.first().cloned().unwrap_or_default();
                    p.rank.clear();
                }
                cx.emit(Action::SettingsChanged(cx.data.settings.clone()));
                self.list(cx);
            }
        }
        Nav::Stay
    }
}
