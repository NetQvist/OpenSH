//! `Page Net Session`: the session room.

use super::*;

/// Ids of the session room's items: the stock header line over the players list (no name,
/// no string) and the items OpenSH adds (free in the three data sets).
pub mod room_ids {
    /// The header line over the players list (stock).
    pub const HEADER: u32 = 0x5200_0002;
    /// The players table's first column list (then one per column).
    pub const COLUMNS: u32 = 0x5200_0050;
    /// The first column heading (then one per column).
    pub const HEADINGS: u32 = 0x5200_0058;
}

/// The players table's columns: their headings (data strings) and where they are cut, in
/// fractions of the list's width (*ours*: the page has one list and one empty header line).
const COLUMNS: [u32; 5] = [
    strings::CAPTAIN,
    strings::BOAT,
    strings::CREW_HEADING,
    strings::READY,
    strings::PING,
];
const CUTS: [f32; 6] = [0.0, 0.36, 0.62, 0.8, 0.9, 1.0];

/// The session room (`Page Net Session`): the players (captain, boat, crew, ready, ping),
/// the chat, the U-boat list and the crew grade (when the host allows choosing them), the
/// rules panel (`Game Settings`, from [`SessionRoomModel::settings`]), Ready for a joined
/// player, Start and Kick for the host, and the status line. Leaving asks the host "You
/// are hosting this server. Cancel server?" ([`NetAction::ConfirmCancelServer`]); a joined
/// player leaves at once ([`NetAction::Leave`]).
#[derive(Debug, Default)]
pub struct NetSession {
    columns: Vec<ItemId>,
    selected: Option<usize>,
}

impl NetSession {
    fn item(cx: &ScreenCtx<'_>, name: &str, kind: ItemKind) -> Option<ItemId> {
        named(cx, name, kind)
    }

    fn boats(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        Self::item(cx, "Subs List", ItemKind::ListBox)
    }

    fn crew(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        Self::item(cx, "Crew Selection", ItemKind::HorizListBox)
    }

    fn chat_edit(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        Self::item(cx, "Chat Edit", ItemKind::EditBox)
    }

    /// The players table: column lists over the players list, headings over them.
    fn bind_table(&mut self, cx: &mut ScreenCtx<'_>) {
        let Some(list) = Self::item(cx, "Sessions List", ItemKind::ListBox) else {
            return;
        };
        let spans = spans_at(cx, list, &CUTS);
        self.columns = columns(cx, list, &spans, room_ids::COLUMNS);
        let Some(header) = cx.item(room_ids::HEADER) else {
            return;
        };
        let Some(h) = rect_of(cx, header) else { return };
        for (i, &(x0, x1)) in spans.iter().enumerate() {
            let id = add_copy(cx, header, room_ids::HEADINGS + i as u32, |item| {
                item.name = Some(format!("Heading {i}"));
                if let Some(p) = item.pos.as_mut() {
                    p.x += x0 - h.x;
                    p.w = x1 - x0;
                }
            });
            let text = cx.string(COLUMNS[i]);
            cx.set_text(id, text);
        }
        cx.show(Some(header), false);
    }

    fn show_players(&mut self, cx: &mut ScreenCtx<'_>) {
        let ready = cx.string(strings::READY);
        let rows: Vec<Vec<String>> = net(cx)
            .room
            .players
            .iter()
            .map(|p| {
                vec![
                    clean(&p.name),
                    clean(&p.boat),
                    cx.string(p.crew.string()),
                    if p.ready || p.host {
                        ready.clone()
                    } else {
                        String::new()
                    },
                    p.ping_ms.map(|ms| ms.to_string()).unwrap_or_default(),
                ]
            })
            .collect();
        let n = rows.len();
        set_table(cx, &self.columns, &rows);
        self.selected = self.selected.filter(|&s| s < n);
        let cols = self.columns.clone();
        select_table_row(cx, &cols, self.selected);
    }

    /// The rules panel: the session's settings in the data's words.
    fn rules(cx: &ScreenCtx<'_>) -> Vec<String> {
        let r = &net(cx).room;
        let s = &r.settings;
        let yes_no = |b: bool| cx.string(if b { strings::YES } else { strings::NO });
        let line = |label: u32, value: String| format!("{}: {value}", cx.string(label));
        let mut out = vec![
            line(
                strings::DIFFICULTY,
                cx.string(difficulty_string(s.difficulty)),
            ),
            line(
                strings::GAME_MODE,
                cx.string(match s.mode {
                    GameMode::Normal => strings::MODE_NORMAL,
                    GameMode::Generated => strings::GENERATED,
                }),
            ),
            line(strings::PLAYERS, s.players.to_string()),
            line(
                strings::IN_GAME_CHAT,
                cx.string(match s.chat {
                    ChatRule::Restricted => strings::RESTRICTED,
                    ChatRule::Free => strings::FREE,
                }),
            ),
            line(strings::ALLOW_BOAT, yes_no(s.allow_boat_choice)),
            line(strings::ALLOW_CREW, yes_no(s.allow_crew_choice)),
            line(strings::UNLIMITED, yes_no(s.unlimited_torpedoes)),
            String::new(),
        ];
        match s.mode {
            GameMode::Normal => out.push(r.mission.clone()),
            GameMode::Generated => {
                let g = &s.generated;
                let label = |f: GeneratedField| Arg::Str(g.label(f));
                let summary = format(
                    &cx.string(strings::GENERATED_SUMMARY),
                    &[
                        Arg::Int(i64::from(g.year().unwrap_or(0))),
                        label(GeneratedField::Month),
                        label(GeneratedField::TimeOfDay),
                        label(GeneratedField::Sea),
                        label(GeneratedField::Precipitation),
                        label(GeneratedField::TargetType),
                        label(GeneratedField::TargetSize),
                        label(GeneratedField::EscortSize),
                        label(GeneratedField::EscortExperience),
                        label(GeneratedField::AirCover),
                    ],
                );
                out.extend(summary.split('|').map(str::to_string));
                out.push(line(
                    strings::RANGE,
                    g.label(GeneratedField::Range).to_string(),
                ));
            }
        }
        out.extend(r.rules.iter().cloned());
        out
    }

    fn show(&mut self, cx: &mut ScreenCtx<'_>) {
        let r = net(cx).room.clone();
        // Host: Start and Kick; a joined player: Ready (the two share a place).
        let master = Self::item(cx, "Master Actions", ItemKind::Group);
        cx.show(master, r.is_host);
        let ready = Self::item(cx, "Ready", ItemKind::Button);
        cx.show(ready, !r.is_host);
        if let Some(id) = ready {
            cx.state.set_lit(id, r.ready);
        }
        self.show_players(cx);
        if let Some(list) = Self::boats(cx) {
            let rows = r.boats.iter().map(|b| clean(b)).collect();
            cx.state.set_rows(list, rows);
            let v = visible_rows(cx, list);
            cx.state.select_row(list, r.boat, v);
            cx.state.set_enabled(list, r.settings.allow_boat_choice);
        }
        let crew = Self::crew(cx);
        let row = row_of(cx, crew, r.crew.string()).unwrap_or(0);
        fill_selector(cx, crew, row);
        if let Some(id) = crew {
            cx.state.set_enabled(id, r.settings.allow_crew_choice);
        }
        let rules = Self::rules(cx);
        let panel = Self::item(cx, "Game Settings", ItemKind::ScrollText);
        cx.set_text(
            panel,
            rules.iter().map(|l| clean(l)).collect::<Vec<_>>().join("|"),
        );
        let window = Self::item(cx, "Chat Window", ItemKind::ScrollText);
        show_newest(cx, window, &r.chat);
        let status = match &r.notice {
            Some(n) => n.text(cx.ui),
            None if r.is_host => cx.string(strings::HOST_STATUS),
            None => cx.string(strings::CLIENT_STATUS),
        };
        let line = Self::item(cx, "Status", ItemKind::StaticText);
        cx.set_text(line, status);
    }

    fn start(cx: &mut ScreenCtx<'_>) {
        let r = &net(cx).room;
        if r.players.iter().all(|p| p.ready || p.host) {
            cx.data.net.room.notice = None;
            emit(cx, NetAction::Start);
        } else {
            cx.data.net.room.notice = Some(NetNotice::WaitForReady);
        }
    }
}

impl Screen for NetSession {
    fn name(&self) -> &'static str {
        "net session"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Page Net Session"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, again: bool) {
        if !again || self.columns.is_empty() {
            self.bind_table(cx);
        }
        self.show(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let is_host = net(cx).room.is_host;
        match *event {
            UiEvent::Selected { item, row } if self.columns.contains(&item) => {
                self.selected = Some(row);
                let cols = self.columns.clone();
                select_table_row(cx, &cols, self.selected);
            }
            UiEvent::Scrolled { item, first } if self.columns.contains(&item) => {
                let cols = self.columns.clone();
                scroll_table(cx, &cols, first);
            }
            UiEvent::Selected { item, row } if Some(item) == Self::boats(cx) => {
                if net(cx).room.settings.allow_boat_choice {
                    cx.data.net.room.boat = Some(row);
                    emit(cx, NetAction::PickBoat(row));
                }
                self.show(cx);
            }
            UiEvent::Selected { item, row } if Some(item) == Self::crew(cx) => {
                let grade = string_at(cx, item, row).and_then(CrewGrade::from_string);
                if let Some(g) = grade.filter(|_| net(cx).room.settings.allow_crew_choice) {
                    cx.data.net.room.crew = g;
                    emit(cx, NetAction::PickCrew(g));
                }
                self.show(cx);
            }
            UiEvent::TextSubmitted(id) if Some(id) == Self::chat_edit(cx) => {
                let line = clean(&typed(cx, Some(id)));
                cx.state.clear_text(id);
                if !line.is_empty() {
                    emit(cx, NetAction::Chat(line));
                }
            }
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(strings::READY) if !is_host => {
                    let on = !net(cx).room.ready;
                    cx.data.net.room.ready = on;
                    emit(cx, NetAction::Ready(on));
                    self.show(cx);
                }
                Some(strings::START) if is_host => {
                    Self::start(cx);
                    self.show(cx);
                }
                Some(strings::KICK) if is_host => {
                    let me = net(cx).room.me;
                    if let Some(row) = self.selected.filter(|&r| r != me) {
                        emit(cx, NetAction::Kick(row));
                    }
                }
                _ => {}
            },
            _ => {}
        }
        Nav::Stay
    }

    fn back(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        if net(cx).room.is_host {
            return Nav::Ask(Dialog {
                tag: "net cancel server",
                title: String::new(),
                text: cx.string(strings::CANCEL_SERVER),
                buttons: vec![cx.string(strings::YES), cx.string(strings::NO)],
            });
        }
        emit(cx, NetAction::Leave);
        Nav::Pop
    }

    fn dialog(&mut self, cx: &mut ScreenCtx<'_>, tag: &'static str, button: usize) -> Nav {
        if tag == "net cancel server" && button == 0 {
            emit(cx, NetAction::ConfirmCancelServer);
            return Nav::Pop;
        }
        Nav::Stay
    }
}
