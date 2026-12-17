//! The host's settings: `Page Net SessionSettings`, then `Page Net GameSettings` (Normal:
//! the mission list) or `Page Net Mission Settings` (Generated).

use super::*;

/// The Yes/No selectors of the settings page and the setting each sets.
const SWITCHES: [&str; 3] = ["Allow Sub Sel", "Allow Crew Sel", "Allow Wepon Sel"];

fn switch(s: &mut SessionSettings, i: usize) -> &mut bool {
    match i {
        0 => &mut s.allow_boat_choice,
        1 => &mut s.allow_crew_choice,
        _ => &mut s.unlimited_torpedoes,
    }
}

/// The session settings page (`Page Net SessionSettings`): server name, password, number
/// of players, difficulty, game mode, in-game chat and the three Yes/No switches, edited in
/// [`SessionSettingsModel::draft`]; Default restores [`SessionSettingsModel::defaults`]; OK
/// opens the mission list (Normal) or the generated battle's page (Generated).
#[derive(Debug, Default)]
pub struct NetSessionSettings;

impl NetSessionSettings {
    fn edit(cx: &ScreenCtx<'_>, name: &str) -> Option<ItemId> {
        named(cx, name, ItemKind::EditBox)
    }

    fn selector(cx: &ScreenCtx<'_>, name: &str) -> Option<ItemId> {
        named(cx, name, ItemKind::HorizListBox)
    }

    fn show(cx: &mut ScreenCtx<'_>) {
        let d = net(cx).settings.draft.clone();
        let texts = [
            ("Server Name", d.server_name.clone()),
            ("Password", d.password.clone()),
            ("Players Number", d.players.to_string()),
        ];
        for (name, text) in texts {
            let id = Self::edit(cx, name);
            cx.set_text(id, text);
            // The password box draws stars (the data's box has no such flag: *ours*).
            if let (Some(id), "Password") = (id, name) {
                cx.state.set_masked(id, true);
            }
        }
        let picks = [
            ("Game Difficulty", difficulty_string(d.difficulty)),
            (
                "Game Mode",
                match d.mode {
                    GameMode::Normal => strings::MODE_NORMAL,
                    GameMode::Generated => strings::GENERATED,
                },
            ),
            (
                "In Game Chat",
                match d.chat {
                    ChatRule::Restricted => strings::RESTRICTED,
                    ChatRule::Free => strings::FREE,
                },
            ),
        ];
        for (name, string) in picks {
            let id = Self::selector(cx, name);
            let row = row_of(cx, id, string).unwrap_or(0);
            fill_selector(cx, id, row);
        }
        let mut d = d;
        for (i, name) in SWITCHES.iter().enumerate() {
            let id = Self::selector(cx, name);
            let on = if *switch(&mut d, i) {
                strings::YES
            } else {
                strings::NO
            };
            let row = row_of(cx, id, on).unwrap_or(0);
            fill_selector(cx, id, row);
        }
    }

    /// Reads the boxes into the draft (the number of players within 1 and the most).
    fn read_boxes(cx: &mut ScreenCtx<'_>) {
        let name = typed(cx, Self::edit(cx, "Server Name"));
        let password = typed(cx, Self::edit(cx, "Password"));
        let players = typed(cx, Self::edit(cx, "Players Number"));
        let s = &mut cx.data.net.settings;
        let max = s.max_players.max(1);
        let d = &mut s.draft;
        d.server_name = clean(&name);
        d.password = password;
        d.players = players.parse::<u32>().unwrap_or(d.players).clamp(1, max);
    }

    fn select(cx: &mut ScreenCtx<'_>, item: ItemId, row: usize) {
        let Some(string) = string_at(cx, item, row) else {
            return;
        };
        let is = |name: &str| Self::selector(cx, name) == Some(item);
        let (difficulty, mode, chat) = (is("Game Difficulty"), is("Game Mode"), is("In Game Chat"));
        let which = SWITCHES.iter().position(|n| is(n));
        let d = &mut cx.data.net.settings.draft;
        if difficulty {
            d.difficulty = difficulty_of(string).unwrap_or(d.difficulty);
        } else if mode {
            d.mode = if string == strings::GENERATED {
                GameMode::Generated
            } else {
                GameMode::Normal
            };
        } else if chat {
            d.chat = if string == strings::FREE {
                ChatRule::Free
            } else {
                ChatRule::Restricted
            };
        } else if let Some(i) = which {
            *switch(d, i) = string == strings::YES;
        }
    }
}

impl Screen for NetSessionSettings {
    fn name(&self) -> &'static str {
        "net session settings"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Page Net SessionSettings"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        Self::show(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } => {
                Self::select(cx, item, row);
                Nav::Stay
            }
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(strings::DEFAULT) => {
                    let s = &mut cx.data.net.settings;
                    s.draft = s.defaults.clone();
                    Self::show(cx);
                    Nav::Stay
                }
                Some(strings::OK) => {
                    Self::read_boxes(cx);
                    match net(cx).settings.draft.mode {
                        GameMode::Normal => Nav::Replace(Box::new(NetMissions)),
                        GameMode::Generated => Nav::Replace(Box::new(NetGenerated)),
                    }
                }
                _ => Nav::Stay,
            },
            _ => Nav::Stay,
        }
    }

    fn back(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        Self::read_boxes(cx);
        Nav::Pop
    }
}

/// Hosts with the draft: [`NetAction::ApplySettings`], then the session room.
fn host(cx: &mut ScreenCtx<'_>) -> Nav {
    let settings = net(cx).settings.draft.clone();
    cx.data.net.room.is_host = true;
    cx.data.net.room.settings = settings.clone();
    emit(cx, NetAction::ApplySettings(Box::new(settings)));
    Nav::Replace(Box::new(NetSession::default()))
}

/// The Normal mode's mission list (`Page Net GameSettings`): the missions of
/// [`SessionSettingsModel::missions`] with the chosen one's description; OK hosts
/// ([`NetAction::ApplySettings`]) and opens the session room; back returns to the
/// settings page.
#[derive(Debug, Default)]
pub struct NetMissions;

impl NetMissions {
    fn list(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        named(cx, "Mission List", ItemKind::ListBox)
    }

    fn show_mission(cx: &mut ScreenCtx<'_>) {
        let s = &net(cx).settings;
        let m = s.draft.mission.and_then(|i| s.missions.get(i)).cloned();
        let (title, text) = match (m, s.missions.is_empty()) {
            (Some(m), _) => (m.name, m.description),
            (None, true) => (String::new(), cx.string(own::NO_MISSIONS)),
            (None, false) => Default::default(),
        };
        let description = named(cx, "Mission Description", ItemKind::ScrollText);
        cx.set_text(description, text);
        if let Some(d) = description {
            cx.state.set_scroll(d, 0);
        }
        // The text under the description (empty in the data): the mission's title.
        let line = cx.items_named("Mission Description").find(|&id| {
            kind_of(cx, id) == Some(ItemKind::StaticText) && text_of(cx, id).is_none_or(|t| t == 0)
        });
        cx.set_text(line, title);
    }
}

impl Screen for NetMissions {
    fn name(&self) -> &'static str {
        "net missions"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Page Net GameSettings"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        // A second list over the mission list's place (empty in the data): hidden.
        let twin = named(cx, "Mission Description", ItemKind::ListBox);
        cx.show(twin, false);
        let n = net(cx).settings.missions.len();
        let pick = net(cx).settings.draft.mission.filter(|&m| m < n);
        let pick = pick.or((n > 0).then_some(0));
        cx.data.net.settings.draft.mission = pick;
        if let Some(list) = Self::list(cx) {
            let rows = net(cx)
                .settings
                .missions
                .iter()
                .map(|m| clean(&m.name))
                .collect();
            cx.state.set_rows(list, rows);
            let v = visible_rows(cx, list);
            cx.state.select_row(list, pick, v);
        }
        Self::show_mission(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } if Some(item) == Self::list(cx) => {
                cx.data.net.settings.draft.mission = Some(row);
                Self::show_mission(cx);
                Nav::Stay
            }
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(strings::OK) if net(cx).settings.draft.mission.is_some() => host(cx),
                Some(strings::DEFAULT) => {
                    let m = net(cx).settings.defaults.mission;
                    cx.data.net.settings.draft.mission = m;
                    self.enter(cx, true);
                    Nav::Stay
                }
                _ => Nav::Stay,
            },
            _ => Nav::Stay,
        }
    }

    fn back(&mut self, _cx: &mut ScreenCtx<'_>) -> Nav {
        Nav::Replace(Box::new(NetSessionSettings))
    }
}

/// The generated battle's page (`Page Net Mission Settings`): one selector per
/// [`GeneratedField`] with the data's values; OK hosts ([`NetAction::ApplySettings`], each
/// choice with its text) and opens the session room; back returns to the settings page.
#[derive(Debug, Default)]
pub struct NetGenerated;

impl NetGenerated {
    fn selector(cx: &ScreenCtx<'_>, f: GeneratedField) -> Option<ItemId> {
        named(cx, f.layout_name(), ItemKind::HorizListBox)
    }

    fn show(cx: &mut ScreenCtx<'_>) {
        let g = net(cx).settings.draft.generated.clone();
        for f in GeneratedField::ALL {
            let id = Self::selector(cx, f);
            fill_selector(cx, id, g.pick(f));
        }
        Self::label(cx);
    }

    /// Writes each field's chosen text into the draft.
    fn label(cx: &mut ScreenCtx<'_>) {
        for f in GeneratedField::ALL {
            let text = Self::selector(cx, f)
                .and_then(|id| {
                    let row = cx.state.selected_row(id)?;
                    Some(cx.state.list(id)?.rows.get(row)?.clone())
                })
                .unwrap_or_default();
            cx.data.net.settings.draft.generated.labels[f as usize] = text;
        }
    }
}

impl Screen for NetGenerated {
    fn name(&self) -> &'static str {
        "net generated"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Page Net Mission Settings"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        Self::show(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } => {
                let field = GeneratedField::ALL
                    .into_iter()
                    .find(|&f| Self::selector(cx, f) == Some(item));
                if let Some(f) = field {
                    cx.data.net.settings.draft.generated.picks[f as usize] = row;
                    Self::label(cx);
                }
                Nav::Stay
            }
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(strings::OK) => {
                    Self::label(cx);
                    host(cx)
                }
                Some(strings::DEFAULT) => {
                    let g = net(cx).settings.defaults.generated.clone();
                    cx.data.net.settings.draft.generated = g;
                    Self::show(cx);
                    Nav::Stay
                }
                _ => Nav::Stay,
            },
            _ => Nav::Stay,
        }
    }

    fn back(&mut self, _cx: &mut ScreenCtx<'_>) -> Nav {
        Nav::Replace(Box::new(NetSessionSettings))
    }
}
