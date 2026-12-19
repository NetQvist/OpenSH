use super::*;

impl BarracksPage {
    pub(super) fn show(&mut self, cx: &mut ScreenCtx<'_>) {
        let listed: Vec<ManView> = self.listed().into_iter().cloned().collect();
        self.top = self.top.min(listed.len().saturating_sub(ROWS));
        self.show_pictures(cx);
        self.show_base(cx);
        let list = self.awards.is_none();
        for r in 0..ROWS {
            self.show_row(cx, r, listed.get(self.top + r).filter(|_| list));
        }
        if let Some(bar) = cx.item(LIST_BAR) {
            let f = if listed.len() > ROWS {
                self.top as f32 / (listed.len() - ROWS) as f32
            } else {
                0.0
            };
            cx.state.set_slider(bar, f);
        }
        for k in LIST_COLUMNS {
            let id = cx.item(k);
            cx.show(id, false);
        }
        for (k, g) in desk_strings::GROUPS.iter().enumerate() {
            let id = cx.item_by_text(*g, Some(ItemKind::Radio));
            if let Some(id) = id {
                cx.state.set_selected(id, 2 - k == self.group);
            }
        }
        self.show_file(cx);
        let renown = format(&cx.string(RENOWN_FORMAT), &[Arg::from(self.view.renown)]);
        let id = cx.item(RENOWN_ITEM);
        cx.set_text(id, renown);
        // Enlist a chosen recruit, dismiss a chosen man of the boat (greyed otherwise,
        // observed with nobody chosen).
        let chosen = self.selected().cloned();
        for (name, on) in [
            ("Enlist", chosen.as_ref().is_some_and(|m| m.price.is_some())),
            (
                "Dissmis",
                chosen.as_ref().is_some_and(|m| m.price.is_none()),
            ),
        ] {
            if let Some(id) = cx.item_named(name) {
                cx.state.set_enabled(id, on);
            }
        }
        self.show_awards(cx);
    }

    /// The page in base: its backdrop, the header, without the items of its use at sea.
    pub(super) fn show_base(&self, cx: &mut ScreenCtx<'_>) {
        if let Some(id) = cx.item(BACKDROP) {
            let v = if self.awards.is_some() {
                BACKDROP_AWARDS
            } else {
                BACKDROP_BASE
            };
            cx.state.set_value(id, v);
        }
        for k in SEA_ONLY {
            let id = cx.item(k);
            cx.show(id, false);
        }
        for base in SEA_OVERLAYS {
            for low in 1..=0x40 {
                let id = cx.item(base | low);
                cx.show(id, false);
            }
        }
        let date = date_text(cx, self.view.date);
        let id = cx.item(INFO);
        cx.set_text(id, date);
        // `%s %s%s`: the name, "Type" (OpenSH's own line), the version (observed
        // `U-2 TypeIIA`).
        let word = cx.string(super::super::super::own::BOAT_TYPE);
        let line = format(
            &cx.string(BOAT_FORMAT),
            &[
                Arg::from(&self.view.hull),
                Arg::from(&word),
                Arg::from(&self.view.boat),
            ],
        );
        let id = cx.item(HEADER_BOAT);
        cx.set_text(id, line.trim().to_string());
        // Officers, petty officers, sailors: label lines over the bars, counts beside.
        let order = [2usize, 1, 0];
        let labels: Vec<String> = order
            .iter()
            .map(|&g| cx.string(desk_strings::GROUPS[2 - g]))
            .collect();
        let id = cx.item(HEADER_LABELS);
        cx.set_text(id, labels.join("||"));
        let counts: Vec<String> = order
            .iter()
            .map(|&g| {
                let (n, _, max) = self.view.counts[g];
                format!("{n}/{max}")
            })
            .collect();
        let id = cx.item(HEADER_COUNTS);
        cx.set_text(id, format!("|{}", counts.join("||")));
        if let Some(id) = id {
            cx.state.set_canvas_rect(id, Some(HEADER_COUNTS_RECT));
        }
        for (k, &g) in order.iter().enumerate() {
            let (n, _, max) = self.view.counts[g];
            if let Some(id) = cx.item(HEADER_BARS[k]) {
                cx.state.set_slider(id, n as f32 / max.max(1) as f32);
            }
        }
    }

    /// Row `r` of the list: `man`'s name, rank, board, figure or portrait, badges, value.
    pub(super) fn show_row(&self, cx: &mut ScreenCtx<'_>, r: usize, man: Option<&ManView>) {
        let ids = |k: u32| cx.item(k);
        let (name, rank, low, high, figure, value) = (
            ids(ROW_NAME[r]),
            ids(ROW_RANK[r]),
            ids(ROW_GRADE_LOW[r]),
            ids(ROW_GRADE_HIGH[r]),
            ids(ROW_FIGURE[r]),
            ids(ROW_VALUE[r]),
        );
        let badges: Vec<Option<ItemId>> = ROW_BADGES[r].iter().map(|&b| cx.item(b)).collect();
        let Some(m) = man else {
            for id in [name, rank, low, high, figure, value]
                .into_iter()
                .chain(badges)
            {
                cx.show(id, false);
            }
            return;
        };
        let lit = self.chosen == Some(m.id);
        cx.set_text(name, m.name.clone());
        cx.set_text(rank, cx.string(m.rank_string));
        cx.show(name, true);
        cx.show(rank, true);
        let grade = m.rank_string.saturating_sub(RANK_STRING) as usize;
        cx.show(low, grade < GRADE_HIGH_FIRST);
        cx.show(high, grade >= GRADE_HIGH_FIRST);
        if let Some(id) = low {
            cx.state.set_value(id, grade.min(GRADE_HIGH_FIRST - 1));
        }
        if let Some(id) = high {
            cx.state
                .set_value(id, grade.saturating_sub(GRADE_HIGH_FIRST).min(4));
        }
        if let Some(id) = figure {
            cx.state.set_visible(id, true);
            let rect = cx.ui.tree.node(id).and_then(|n| cx.ui.tree.nodes[n].rect);
            match m.portrait {
                // Officers: the face (observed), 32 × 40 left of the board.
                Some(p) => {
                    cx.state.set_image(id, Some(portrait_strip(p)));
                    let cell = f32::from(u8::from(lit));
                    cx.state.set_image_crop(
                        id,
                        Some([cell * SEAT_CELL.0, 0.0, SEAT_CELL.0, SEAT_CELL.1]),
                    );
                    cx.state
                        .set_canvas_rect(id, rect.map(|r| Rect::new(r.x - 10.0, r.y, 32.0, 40.0)));
                }
                None => {
                    cx.state.set_image(id, None);
                    cx.state.set_image_crop(id, None);
                    cx.state.set_canvas_rect(id, None);
                    cx.state.set_value(
                        id,
                        crew_look(m.group >= 1, m.wounded, false) + usize::from(lit),
                    );
                }
            }
        }
        for (k, b) in badges.into_iter().enumerate() {
            let q = m.qualifications.get(k).copied();
            cx.show(b, q.is_some());
            if let (Some(b), Some(q)) = (b, q) {
                cx.state
                    .set_value(b, q.saturating_sub(QUALIFICATION_STRING) as usize);
            }
        }
        cx.show(value, true);
        cx.set_text(value, format!("{:.0}", m.price.unwrap_or(m.experience)));
        if let Some(id) = value {
            let y = cx
                .item(ROW_NAME[r])
                .and_then(|n| cx.ui.tree.node(n))
                .and_then(|n| cx.ui.tree.nodes[n].rect)
                .map_or(0.0, |r| r.y);
            cx.state.set_canvas_rect(
                id,
                Some(Rect::new(
                    ROW_VALUE_RIGHT - ROW_VALUE_W,
                    y,
                    ROW_VALUE_W,
                    32.0,
                )),
            );
        }
    }

    /// The chosen man's file (empty with nobody chosen, observed).
    pub(super) fn show_file(&self, cx: &mut ScreenCtx<'_>) {
        let m = self.selected().cloned().filter(|_| self.awards.is_none());
        let on = m.is_some();
        for k in FILE_LABELS {
            let id = cx.item(k);
            cx.show(id, on);
        }
        for k in FILE_UNFILLED {
            let id = cx.item(k);
            cx.show(id, false);
        }
        let text = |m: &ManView, k: u32| -> String {
            match k {
                FILE_NAME => m.name.clone(),
                FILE_RANK => String::new(),
                FILE_EXPERIENCE => format!("{:.0}", m.experience),
                FILE_PATROLS => m.patrols.to_string(),
                FILE_RENOWN => format!("{:.0}", m.price.unwrap_or(m.experience)),
                _ => String::new(),
            }
        };
        for k in [
            FILE_NAME,
            FILE_RANK,
            FILE_EXPERIENCE,
            FILE_PATROLS,
            FILE_RENOWN,
        ] {
            let id = cx.item(k);
            cx.show(id, on);
            let t = match &m {
                Some(m) if k == FILE_RANK => cx.string(m.rank_string),
                Some(m) => text(m, k),
                None => String::new(),
            };
            cx.set_text(id, t);
        }
        let id = cx.item(FILE_WOUNDED);
        cx.show(
            id,
            m.as_ref()
                .is_some_and(|m| m.wounded || m.wounded_last_patrol),
        );
        self.show_file_pictures(cx, m.as_ref());
        self.show_file_decorations(cx, m.as_ref());
        for (k, (icon, label)) in FILE_QUALS.into_iter().enumerate() {
            let q = m.as_ref().and_then(|m| m.qualifications.get(k).copied());
            let (icon, label) = (cx.item(icon), cx.item(label));
            cx.show(icon, q.is_some());
            cx.show(label, q.is_some());
            if let Some(q) = q {
                if let Some(i) = icon {
                    cx.state
                        .set_value(i, q.saturating_sub(QUALIFICATION_STRING) as usize);
                }
                cx.set_text(label, cx.string(q));
            }
        }
    }

    /// The file's decorations and bars of the chosen man (all hidden with nobody chosen):
    /// every decoration place shows, with the medal's picture where he holds it and the
    /// empty place where not; of the three grades of the Knight's Cross only the one he
    /// holds shows, else only the first. The Morale, Endurance and Resilience labels sit
    /// over their bars, the experience bar toward the next rank over the file's top.
    pub(super) fn show_file_decorations(&self, cx: &mut ScreenCtx<'_>, m: Option<&ManView>) {
        let on = m.is_some();
        let label = cx.item(FILE_DECORATIONS_LABEL);
        cx.show(label, on);
        let places = decoration_places(m.map_or(&[][..], |m| &m.medal_icons));
        for (k, item) in FILE_DECORATIONS.into_iter().enumerate() {
            let id = cx.item(item);
            cx.show(id, on && places[k]);
            if let (Some(id), Some(m)) = (id, m) {
                let held = m.medal_icons.contains(&k);
                cx.state.set_value(id, usize::from(!held));
            }
        }
        for item in FILE_BAR_LABELS {
            let id = cx.item(item);
            cx.show(id, on);
        }
        for (k, item) in FILE_BARS.into_iter().enumerate() {
            let id = cx.item(item);
            cx.show(id, on);
            if let (Some(id), Some(m)) = (id, m) {
                cx.state.set_slider(id, m.bars[k] as f32);
            }
        }
    }

    /// The file's pictures of the chosen man (all hidden with nobody chosen): an
    /// officer's photograph (`0x2707_0001`, 64 × 80, its materials left to the engine: the
    /// top of his `Off0<a><b>` face), a petty officer's or a sailor's large figure
    /// (`0x2750_0001`, `petsea00`: cell 0 the brown jacket, 1 the grey leathers, as the
    /// small figures), and the latter's rank board: grades below [`GRADE_HIGH_FIRST`] on the board
    /// array of the first cells (`0x2708_0001`), the others on the one from the fourth
    /// (`0x2755_0001`), the list rows' split (*ours*: the pictures are not observed on a
    /// chosen man).
    pub(super) fn show_file_pictures(&self, cx: &mut ScreenCtx<'_>, m: Option<&ManView>) {
        let (photo, figure, low, high) = (
            cx.item(FILE_PHOTO),
            cx.item(FILE_FIGURE),
            cx.item(FILE_BOARD_LOW),
            cx.item(FILE_BOARD_HIGH),
        );
        let portrait = m.and_then(|m| m.portrait);
        cx.show(photo, portrait.is_some());
        if let (Some(id), Some(k)) = (photo, portrait) {
            cx.state.set_image(id, Some(portrait_photo(k)));
            cx.state
                .set_image_crop(id, Some([0.0, 0.0, 1.0, PHOTO.1 / 128.0]));
        }
        cx.show(figure, m.is_some() && portrait.is_none());
        if let (Some(id), Some(m)) = (figure, m) {
            cx.state.set_value(id, usize::from(m.group == 0));
        }
        // The boards lie where the photograph goes: an officer's file shows his photograph.
        let grade = m
            .filter(|_| portrait.is_none())
            .map(|m| m.rank_string.saturating_sub(RANK_STRING) as usize);
        cx.show(low, grade.is_some_and(|g| g < GRADE_HIGH_FIRST));
        cx.show(high, grade.is_some_and(|g| g >= GRADE_HIGH_FIRST));
        if let Some(g) = grade {
            if let Some(id) = low {
                cx.state.set_value(id, g.min(GRADE_HIGH_FIRST - 1));
            }
            if let Some(id) = high {
                cx.state
                    .set_value(id, g.saturating_sub(GRADE_HIGH_FIRST).min(5));
            }
        }
    }

    /// The compartment pictures: the men's figures, the officers' portraits in the seats.
    pub(super) fn show_pictures(&mut self, cx: &mut ScreenCtx<'_>) {
        let Some(crew) = self.crew.as_ref() else {
            return;
        };
        let lit = self
            .drag
            .map(|d| d.man)
            .or_else(|| self.selected().and_then(|m| self.place_of(m.id)));
        crew.show(cx.ui, cx.state, &self.model, lit, None, false);
        for id in self.portrayed.drain(..) {
            cx.state.set_image(id, None);
            cx.state.set_image_crop(id, None);
        }
        for (item, c, k) in crew.seats(&self.model) {
            let Some(m) = self.man_at((c, k)) else {
                continue;
            };
            let Some(p) = m.portrait else { continue };
            let cell = if m.wounded { 2.0 } else { 0.0 } + f32::from(u8::from(lit == Some((c, k))));
            cx.state.set_image(item, Some(portrait_strip(p)));
            cx.state.set_image_crop(
                item,
                Some([cell * SEAT_CELL.0, 0.0, SEAT_CELL.0, SEAT_CELL.1]),
            );
            self.portrayed.push(item);
        }
    }

    /// The awards mode's items: shown only in it, the chosen tab's choices.
    pub(super) fn show_awards(&self, cx: &mut ScreenCtx<'_>) {
        let tab = self.awards;
        for (k, t) in AWARD_TABS.iter().enumerate() {
            let id = cx.item(*t);
            cx.show(id, tab.is_some());
            if let Some(id) = id {
                cx.state.set_selected(id, tab == Some(AwardTab::ALL[k]));
            }
        }
        let medals = tab == Some(AwardTab::Medals);
        for (choice, count) in MEDAL_CHOICES.zip(MEDAL_COUNTS) {
            let (choice, count) = (cx.item(choice), cx.item(count));
            let medal = choice.and_then(|c| {
                let text = cx
                    .ui
                    .tree
                    .node(c)
                    .and_then(|n| cx.ui.tree.layout.items[n].text)?;
                self.view.medals.iter().find(|m| m.choice == text)
            });
            cx.show(choice, medals && medal.is_some());
            // The first counts are the list's values outside the awards mode.
            if tab.is_some() {
                cx.show(count, medals && medal.is_some());
                if let Some(c) = count {
                    cx.state.set_canvas_rect(c, None);
                }
            } else if !ROW_VALUE.contains(&count.map_or(0, |c| c.0)) {
                cx.show(count, false);
            }
            if let Some(m) = medal {
                if let Some(c) = choice {
                    cx.state.set_selected(c, self.medal == Some(m.code));
                }
                if tab.is_some() {
                    cx.set_text(count, m.pending.to_string());
                }
            }
        }
        let quals = tab == Some(AwardTab::Qualifications);
        for c in QUALIFICATION_CHOICES {
            let id = cx.item(c);
            cx.show(id, quals);
            let s = QUALIFICATION_STRING + (c - QUALIFICATION_CHOICES.start());
            if let Some(id) = id {
                cx.state.set_selected(id, self.qualification == Some(s));
            }
        }
        let count = cx.item(PROMOTIONS_COUNT);
        cx.show(count, tab == Some(AwardTab::Promotions));
        cx.set_text(count, self.view.promotions.to_string());
        // The tabs' pictures: the medals (7), the insignia, the qualifications (9).
        for (k, &p) in AWARD_PICTURES.iter().enumerate() {
            let on = match k {
                0..=6 => medals,
                7 => tab == Some(AwardTab::Promotions),
                _ => quals,
            };
            let id = cx.item(p);
            cx.show(id, on);
        }
    }
}
