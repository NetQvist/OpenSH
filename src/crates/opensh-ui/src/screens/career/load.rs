use super::*;

/// SAVED CAREER's added Import button (an item id free in the three data sets).
pub(super) const IMPORT_BUTTON: u32 = 0x1700_00F0;
/// The button whose place Import takes: View Captain's Log (hidden, not implemented).
pub(super) const IMPORT_PLACE: u32 = 34;
/// The most report lines the import message shows.
pub(super) const IMPORT_LINES: usize = 8;

/// SAVED CAREER (`Page LoadCareer`): the saves, their summary, load and delete, and the
/// import of a career of the original game (`documentation/campaign/career-import.md`):
/// Import asks for each career folder found in turn (Import, Next, Cancel), imports the
/// one chosen into the careers folder, selects it and shows what was not carried over.
#[derive(Debug, Default)]
pub struct LoadCareerPage {
    pub(super) saves: Vec<SavedCareer>,
    pub(super) selected: usize,
    /// The original's career folders found by Import, and the one asked about.
    pub(super) found: Vec<PathBuf>,
    pub(super) found_at: usize,
}

impl LoadCareerPage {
    /// Adds the Import button in View Captain's Log's place (once per interface); shown
    /// when the game has a career desk and a careers folder.
    pub(super) fn add_import(cx: &mut ScreenCtx<'_>) {
        let id = ItemId(IMPORT_BUTTON);
        if cx.ui.tree.node(id).is_none()
            && let Some(place) = cx.item_by_text(IMPORT_PLACE, Some(ItemKind::Button))
            && let Some(node) = cx.ui.tree.node(place)
        {
            let mut item = cx.ui.tree.layout.items[node].clone();
            item.id = id;
            item.name = Some("Import".into());
            item.text = None;
            item.tooltip_text = None;
            cx.ui.tree.push_item(item);
        }
        let text = cx.string(own::IMPORT);
        cx.state.set_text(id, text);
        let on = career_desk(cx.data).is_some() && cx.data.careers_dir.is_some();
        cx.state.set_visible(id, on);
    }

    /// The question about the career folder found at `found_at`.
    pub(super) fn ask_import(&self, cx: &ScreenCtx<'_>) -> Nav {
        let Some(folder) = self.found.get(self.found_at) else {
            return Nav::Stay;
        };
        let name = folder
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut buttons = vec![cx.string(own::IMPORT)];
        if self.found.len() > 1 {
            buttons.push(cx.string(own::IMPORT_NEXT));
        }
        buttons.push(cx.string(own::IMPORT_CANCEL));
        Nav::Ask(Dialog {
            tag: "import career",
            title: cx.string(own::IMPORT_TITLE),
            text: format(
                &cx.string(own::IMPORT_ASK),
                &[
                    Arg::from(name.as_str()),
                    Arg::from((self.found_at + 1) as i64),
                    Arg::from(self.found.len() as i64),
                ],
            ),
            buttons,
        })
    }

    /// A message after Import (one button).
    pub(super) fn import_message(cx: &ScreenCtx<'_>, text: String) -> Nav {
        Nav::Ask(Dialog {
            tag: "import done",
            title: cx.string(own::IMPORT_TITLE),
            text,
            buttons: vec![cx.string(own::IMPORT_OK)],
        })
    }

    /// Imports the career folder asked about; selects the new save and reports.
    pub(super) fn import(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        let (Some(desk), Some(dir), Some(folder)) = (
            career_desk(cx.data),
            cx.data.careers_dir.clone(),
            self.found.get(self.found_at).cloned(),
        ) else {
            return Nav::Stay;
        };
        let realism = cx.data.settings.realism;
        match desk.import_career(&dir, &folder, &realism) {
            Ok((path, lines)) => {
                self.list(cx);
                if let Some(i) = self.saves.iter().position(|c| c.path == path) {
                    self.selected = i;
                    self.list(cx);
                }
                let captain = self
                    .saves
                    .get(self.selected)
                    .map(|c| c.captain.clone())
                    .unwrap_or_default();
                let mut text = format(&cx.string(own::IMPORTED), &[Arg::from(captain.as_str())]);
                if !lines.is_empty() {
                    text.push('|');
                    text.push_str(&cx.string(own::NOT_CARRIED_OVER));
                    for l in lines.iter().take(IMPORT_LINES) {
                        text.push('|');
                        text.push_str(l);
                    }
                    if lines.len() > IMPORT_LINES {
                        text.push_str("|...");
                    }
                }
                Self::import_message(cx, text)
            }
            Err(e) => {
                let text = format(&cx.string(own::IMPORT_FAILED), &[Arg::from(e.as_str())]);
                Self::import_message(cx, text)
            }
        }
    }

    pub(super) fn list(&mut self, cx: &mut ScreenCtx<'_>) {
        self.saves = saved_careers(cx.data);
        self.selected = self.selected.min(self.saves.len().saturating_sub(1));
        let rows = self.saves.iter().map(|c| c.line(cx)).collect();
        if let Some(list) = cx.item_named("ListCareer") {
            cx.state.set_rows(list, rows);
            cx.state
                .select_row(list, (!self.saves.is_empty()).then_some(self.selected), 1);
        }
        self.show(cx);
    }

    pub(super) fn show(&self, cx: &mut ScreenCtx<'_>) {
        let text = match self.saves.get(self.selected) {
            Some(c) => {
                let (y, m, d) = c.date;
                let mut t = format!(
                    "{}: {} {}|{} {:.2}|{}|{}|{d:02}/{m:02}/{y}",
                    cx.string(strings::CAPTAIN),
                    rank_name(cx, c.rank),
                    c.captain,
                    cx.string(49),
                    c.renown,
                    cx.string(c.flotilla_string),
                    c.boat,
                );
                let patrol = cx.string(own::CAREER_PATROL);
                for p in &c.patrols {
                    t.push('|');
                    t.push_str(&format(
                        &patrol,
                        &[
                            Arg::from(i64::from(p.number)),
                            Arg::from(&p.grid),
                            Arg::from(i64::from(p.end.1)),
                            Arg::from(i64::from(p.end.0)),
                            Arg::from(i64::from(p.merchants.0 + p.warships.0)),
                            Arg::from(p.merchants.1 + p.warships.1),
                            Arg::from(p.renown),
                        ],
                    ));
                }
                if let Some(n) = &c.next {
                    t.push('|');
                    t.push_str(&format(
                        &cx.string(own::NEXT_PATROL),
                        &[
                            Arg::from(n.grid.as_deref().unwrap_or("-")),
                            Arg::from(&n.base_name),
                        ],
                    ));
                }
                t
            }
            None => String::new(),
        };
        let id = cx.item_named("InfoCareers");
        cx.set_text(id, text);
    }
}

impl Screen for LoadCareerPage {
    fn name(&self) -> &'static str {
        "load career"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Page LoadCareer"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        // View Awards and View Captain's Log are not implemented.
        for t in [1713, 34] {
            let b = cx.item_by_text(t, Some(ItemKind::Button));
            cx.show(b, false);
        }
        Self::add_import(cx);
        self.list(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } if cx.is_named(item, "ListCareer") => {
                self.selected = row.min(self.saves.len().saturating_sub(1));
                self.show(cx);
                Nav::Stay
            }
            // A double click on a career (or Enter on the list) loads it, as Load does.
            UiEvent::Activated { item, row } if cx.is_named(item, "ListCareer") => {
                self.selected = row.min(self.saves.len().saturating_sub(1));
                self.show(cx);
                match self.saves.get(self.selected) {
                    Some(c) => Nav::Push(Box::new(CareerOffice::new(c.clone(), false))),
                    None => Nav::Stay,
                }
            }
            UiEvent::Clicked(id) if id.0 == IMPORT_BUTTON => {
                self.found = career_desk(cx.data)
                    .map(|d| d.original_careers())
                    .unwrap_or_default();
                self.found_at = 0;
                if self.found.is_empty() {
                    Self::import_message(cx, cx.string(own::IMPORT_NONE))
                } else {
                    self.ask_import(cx)
                }
            }
            UiEvent::Clicked(id) => match text_of(cx, id) {
                Some(office_strings::LOAD) => match self.saves.get(self.selected) {
                    Some(c) => Nav::Push(Box::new(CareerOffice::new(c.clone(), false))),
                    None => Nav::Stay,
                },
                Some(office_strings::DELETE) if !self.saves.is_empty() => Nav::Ask(Dialog {
                    tag: "delete career",
                    title: cx.string(office_strings::DELETE),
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
        if tag == "import career" {
            let next = self.found.len() > 1 && button == 1;
            return match button {
                0 => self.import(cx),
                _ if next => {
                    self.found_at = (self.found_at + 1) % self.found.len();
                    self.ask_import(cx)
                }
                _ => Nav::Stay,
            };
        }
        if tag == "delete career"
            && button == 0
            && let Some(c) = self.saves.get(self.selected)
        {
            if let Err(e) = std::fs::remove_file(&c.path) {
                tracing::warn!("deleting {}: {e}", c.path.display());
            }
            self.list(cx);
        }
        Nav::Stay
    }
}
