use super::*;

/// The patrol history page's "View Captain's Log" button (menu string 34).
const VIEW_LOG: u32 = 34;

/// Patrol history (`Page_patrolHist`): the patrols and the selected one's report. Opened
/// by the game after a patrol (`office_after`: Back then opens the office).
#[derive(Debug)]
pub struct PatrolHistory {
    pub(super) career: SavedCareer,
    pub(super) office_after: bool,
    pub(super) selected: usize,
}

impl PatrolHistory {
    /// The history of `career`, the last patrol selected.
    pub fn new(career: SavedCareer, office_after: bool) -> Self {
        let selected = career.patrols.len().saturating_sub(1);
        PatrolHistory {
            career,
            office_after,
            selected,
        }
    }

    /// The report text of patrol `i` from the data's templates.
    pub(super) fn report(cx: &ScreenCtx<'_>, c: &SavedCareer, i: usize) -> String {
        let Some(p) = c.patrols.get(i) else {
            return String::new();
        };
        let head = cx.ui.strings.get(office_strings::PATROL_HEAD).unwrap_or("");
        let sunk = cx.ui.strings.get(office_strings::PATROL_SUNK).unwrap_or("");
        let tail = cx.ui.strings.get(office_strings::PATROL_TAIL).unwrap_or("");
        let flotilla = cx.string(c.flotilla_string);
        let mut args: Vec<Arg> = vec![
            Arg::from(p.number as i64),
            Arg::from(p.start.2 as i64),
            Arg::from(p.start.1 as i64),
            Arg::from(p.start.0 as i64),
            Arg::from(&p.base),
            Arg::from(p.end.2 as i64),
            Arg::from(p.end.1 as i64),
            Arg::from(p.end.0 as i64),
            Arg::from(&p.base),
            Arg::from(&p.boat),
            Arg::from(&flotilla),
            Arg::from("-"),
        ];
        let mut text = format(head, &args);
        args = vec![
            Arg::from(i64::from(p.merchants.0)),
            Arg::from(p.merchants.1),
            Arg::from(i64::from(p.warships.0)),
            Arg::from(p.warships.1),
        ];
        // The warship classes, counted from the saved kills (no length limit on the text).
        args.extend(p.warship_types.iter().map(|&n| Arg::from(i64::from(n))));
        text.push_str(&format(sunk, &args));
        text.push_str(&format(
            tail,
            &[
                Arg::from(0i64),
                Arg::from(p.hull * 100.0),
                Arg::from(p.renown),
            ],
        ));
        let mark = |b: bool| {
            if b { cx.string(4221) } else { cx.string(4220) }
        };
        let grid = [Arg::from(&p.grid)];
        text.push_str(&format!(
            "|{}: {}|{}: {}",
            format(&cx.string(strings::REACH_GRID), &grid),
            mark(p.objectives.0),
            format(&cx.string(own::PATROL_GRID), &grid),
            mark(p.objectives.1)
        ));
        text
    }

    pub(super) fn show(&self, cx: &mut ScreenCtx<'_>) {
        let text = Self::report(cx, &self.career, self.selected);
        let id = cx.item_named("Hist");
        cx.set_text(id, text);
        if let Some(i) = id {
            cx.state.set_scroll(i, 0);
        }
    }
}

impl Screen for PatrolHistory {
    fn name(&self) -> &'static str {
        "patrol history"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Page_patrolHist"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        let template = cx.string(office_strings::PATROL_ROW);
        let rows: Vec<String> = self
            .career
            .patrols
            .iter()
            .map(|p| {
                format(&template, &[Arg::from(i64::from(p.number))])
                    .trim()
                    .to_string()
            })
            .collect();
        if let Some(list) = cx.item_named("Patrols") {
            let n = rows.len();
            cx.state.set_rows(list, rows);
            cx.state
                .select_row(list, (n > 0).then_some(self.selected), 1);
        }
        // "View Captain's Log" opens the career's history page when the game has a career
        // desk to read it from.
        let log = cx.item_by_text(VIEW_LOG, Some(ItemKind::Button));
        cx.show(log, career_desk(cx.data).is_some());
        self.show(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        if let UiEvent::Clicked(id) = *event
            && text_of(cx, id) == Some(VIEW_LOG)
            && career_desk(cx.data).is_some()
        {
            return Nav::Push(Box::new(super::super::career_desk::LogPageScreen::new(
                self.career.path.clone(),
                super::super::career_desk::LogPage::History,
            )));
        }
        if let UiEvent::Selected { item, row } = *event
            && cx.is_named(item, "Patrols")
        {
            self.selected = row.min(self.career.patrols.len().saturating_sub(1));
            self.show(cx);
        }
        Nav::Stay
    }

    fn back(&mut self, _cx: &mut ScreenCtx<'_>) -> Nav {
        if self.office_after {
            Nav::Replace(Box::new(CareerOffice::new(self.career.clone(), true)))
        } else {
            Nav::Pop
        }
    }
}
