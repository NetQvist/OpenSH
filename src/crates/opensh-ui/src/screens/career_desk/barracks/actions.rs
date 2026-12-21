use super::*;

impl BarracksPage {
    pub(super) fn order(&mut self, cx: &mut ScreenCtx<'_>, order: CrewOrder) -> Nav {
        let Some(desk) = career_desk(cx.data) else {
            return Nav::Stay;
        };
        if let Err(s) = desk.crew(&self.career, order) {
            self.show(cx);
            return refuse(cx, &s);
        }
        self.reload(cx);
        self.show(cx);
        Nav::Stay
    }

    /// Gives man `id` what the awards mode has chosen.
    pub(super) fn give(&mut self, cx: &mut ScreenCtx<'_>, id: u32) -> Nav {
        let order = match self.awards {
            Some(AwardTab::Promotions) => CrewOrder::Promote(id),
            Some(AwardTab::Medals) => match self.medal {
                Some(m) => CrewOrder::Award(id, m),
                None => return refuse(cx, &said_string(SELECT_FOR_MEDAL)),
            },
            Some(AwardTab::Qualifications) => match self.qualification {
                Some(q) => CrewOrder::Qualify(id, q),
                None => return Nav::Stay,
            },
            None => return Nav::Stay,
        };
        self.order(cx, order)
    }

    /// A click on a man in the pictures: selects him; in the awards mode gives him the
    /// chosen award.
    pub(super) fn man_clicked(&mut self, cx: &mut ScreenCtx<'_>, id: u32) -> Nav {
        self.select(id);
        if self.awards.is_some() {
            return self.give(cx, id);
        }
        self.show(cx);
        Nav::Stay
    }
}

pub(super) fn said_string(s: u32) -> Said {
    Said {
        string: Some(s),
        text: String::new(),
    }
}

impl Screen for BarracksPage {
    fn name(&self) -> &'static str {
        "barracks"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["barracks"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        if career_desk(cx.data).is_none() {
            cx.emit(Action::NotAvailable("barracks"));
        }
        self.crew = cx.pages.first().map(|&p| Crew::bind(cx.ui, p));
        self.drag = None;
        self.reload(cx);
        self.show(cx);
    }

    fn dragging(&self) -> bool {
        self.drag.is_some_and(|d| d.moved)
    }

    fn pointer(&mut self, cx: &mut ScreenCtx<'_>, ev: &PointerEvent) -> Option<Nav> {
        match ev.phase {
            PointerPhase::Down => {
                let crew = self.crew.as_ref()?;
                let (man, item, scale) = ev
                    .under
                    .iter()
                    .find_map(|&(id, s)| crew.man_at(&self.model, id).map(|m| (m, id, s)))?;
                self.drag = Some(ManDrag {
                    man,
                    item,
                    start: (ev.x, ev.y),
                    scale: scale.max(1e-3),
                    moved: false,
                });
                Some(Nav::Stay)
            }
            PointerPhase::Moved => {
                let d = self.drag.as_mut()?;
                let (dx, dy) = (ev.x - d.start.0, ev.y - d.start.1);
                d.moved |= drag_started(dx, dy, d.scale);
                if d.moved {
                    cx.state
                        .set_offset(d.item, Some((dx / d.scale, dy / d.scale)));
                }
                Some(Nav::Stay)
            }
            PointerPhase::Up => {
                let Some(d) = self.drag.take() else {
                    // A click on a row of the list chooses its man; in the awards mode a
                    // click on the chosen man's file gives him the award.
                    let row = ev.under.iter().find_map(|u| {
                        (0..ROWS).find(|&r| {
                            [ROW_NAME[r], ROW_RANK[r], ROW_FIGURE[r], ROW_VALUE[r]].contains(&u.0.0)
                        })
                    });
                    if let Some(r) = row.filter(|_| self.awards.is_none()) {
                        let id = self.listed().get(self.top + r)?.id;
                        self.chosen = Some(id);
                        self.show(cx);
                        return Some(Nav::Stay);
                    }
                    let on_file = ev.under.iter().any(|u| u.0.0 == FILE_NAME);
                    if self.awards.is_some() && on_file {
                        let id = self.selected().filter(|m| m.aboard)?.id;
                        return Some(self.give(cx, id));
                    }
                    return None;
                };
                cx.state.set_offset(d.item, None);
                let id = *self.berth_men.get(d.man.0)?.get(d.man.1)?;
                if !d.moved {
                    return Some(self.man_clicked(cx, id));
                }
                let crew = self.crew.as_ref()?;
                let target = ev
                    .under
                    .iter()
                    .map(|u| u.0)
                    .filter(|&i| i != d.item)
                    .find_map(|i| crew.compartment_at(&self.model, i));
                let nav = match target.and_then(|t| self.berth(t)) {
                    Some(b)
                        if Some(b.compartment) != self.berth(d.man.0).map(|o| o.compartment) =>
                    {
                        let to = b.compartment;
                        self.select(id);
                        self.order(cx, CrewOrder::Assign(id, to))
                    }
                    _ => {
                        self.show(cx);
                        Nav::Stay
                    }
                };
                Some(nav)
            }
        }
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let UiEvent::Clicked(id) = *event else {
            return Nav::Stay;
        };
        for (k, g) in desk_strings::GROUPS.iter().enumerate() {
            if cx.item_by_text(*g, Some(ItemKind::Radio)) == Some(id) {
                self.group = 2 - k;
                self.top = 0;
                self.show(cx);
                return Nav::Stay;
            }
        }
        if Some(id) == cx.item(LIST_UP) || Some(id) == cx.item(LIST_DOWN) {
            let n = self.listed().len();
            self.top = if Some(id) == cx.item(LIST_UP) {
                self.top.saturating_sub(1)
            } else {
                (self.top + 1).min(n.saturating_sub(ROWS))
            };
            self.show(cx);
            return Nav::Stay;
        }
        if let Some(k) = AWARD_TABS.iter().position(|t| Some(id) == cx.item(*t)) {
            self.awards = Some(AwardTab::ALL[k]);
            self.show(cx);
            return Nav::Stay;
        }
        if MEDAL_CHOICES.contains(&id.0) {
            let text = cx
                .ui
                .tree
                .node(id)
                .and_then(|n| cx.ui.tree.layout.items[n].text);
            self.medal = self
                .view
                .medals
                .iter()
                .find(|m| Some(m.choice) == text)
                .map(|m| m.code);
            self.show(cx);
            return Nav::Stay;
        }
        if QUALIFICATION_CHOICES.contains(&id.0) {
            self.qualification =
                Some(QUALIFICATION_STRING + (id.0 - QUALIFICATION_CHOICES.start()));
            self.show(cx);
            return Nav::Stay;
        }
        if cx.is_named(id, "Awards") {
            self.awards = match self.awards {
                Some(_) => None,
                None if self.view.promotions > 0 => Some(AwardTab::Promotions),
                None => Some(AwardTab::Medals),
            };
            self.show(cx);
            return Nav::Stay;
        }
        let Some(man) = self.selected().cloned() else {
            return Nav::Stay;
        };
        let order = if cx.is_named(id, "Enlist") {
            CrewOrder::Enlist(man.id)
        } else if cx.is_named(id, "Dissmis") {
            CrewOrder::Dismiss(man.id)
        } else {
            return Nav::Stay;
        };
        self.order(cx, order)
    }

    fn back(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        if self.awards.take().is_some() {
            self.show(cx);
            return Nav::Stay;
        }
        Nav::Pop
    }
}
