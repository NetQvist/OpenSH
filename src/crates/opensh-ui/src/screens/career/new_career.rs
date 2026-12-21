use super::*;

/// NEW CAREER: starting year and flotilla with their texts, Start; the chart marks the
/// year's flotillas at their bases (observed: base circles with names, each flotilla's
/// short name and a boat; the chosen flotilla's base in orange). OpenSH adds the career's
/// saves on the page's unused selector: free saving or ironman (one save, chosen here
/// only; `documentation/game/saving.md`, "Ironman careers").
#[derive(Debug, Default)]
pub struct NewCareer {
    pub(super) starts: Vec<CareerStart>,
    pub(super) years: Vec<i32>,
    pub(super) year: usize,
    /// Starts of the chosen year (indexes into `starts`).
    pub(super) shown: Vec<usize>,
    pub(super) flotilla: usize,
    /// The chart's projection (the desk's; `None`: no markers).
    pub(super) chart: Option<ChartProjection>,
    pub(super) markers: ChartMarkers,
    /// The career is an ironman career (the save selector's second row).
    pub(super) ironman: bool,
}

impl NewCareer {
    /// The start chosen now.
    pub fn chosen(&self) -> Option<&CareerStart> {
        self.shown
            .get(self.flotilla)
            .and_then(|&i| self.starts.get(i))
    }

    pub(super) fn show_year(&mut self, cx: &mut ScreenCtx<'_>) {
        let Some(&year) = self.years.get(self.year) else {
            return;
        };
        let first = self.years.first().copied().unwrap_or(year);
        let info = cx.item_named("InfoYear");
        let text = cx
            .ui
            .strings
            .get(strings::YEAR_TEXT + (year - first).max(0) as u32);
        cx.set_text(info, text.unwrap_or("").to_string());
        if let Some(i) = info {
            cx.state.set_scroll(i, 0);
        }
        // One start per flotilla in this year (its first entry of the year).
        self.shown.clear();
        for (i, s) in self.starts.iter().enumerate() {
            if s.year == year
                && !self
                    .shown
                    .iter()
                    .any(|&j| self.starts[j].flotilla == s.flotilla)
            {
                self.shown.push(i);
            }
        }
        if let Some(list) = cx.item(ids::FLOTILLA) {
            let rows = self
                .shown
                .iter()
                .map(|&i| cx.string(self.starts[i].flotilla_string))
                .collect();
            cx.state.set_rows(list, rows);
            self.flotilla = self.flotilla.min(self.shown.len().saturating_sub(1));
            cx.state.select_row(list, Some(self.flotilla), 1);
        }
        self.show_flotilla(cx);
    }

    pub(super) fn show_flotilla(&self, cx: &mut ScreenCtx<'_>) {
        let info = cx.item_named("InfoFlotilla");
        let text = self
            .chosen()
            .map(|s| {
                cx.ui
                    .strings
                    .get(strings::FLOTILLA_TEXT + s.flotilla as u32)
                    .unwrap_or("")
                    .to_string()
            })
            .unwrap_or_default();
        cx.set_text(info, text);
        if let Some(i) = info {
            cx.state.set_scroll(i, 0);
        }
        self.show_markers(cx);
    }

    /// Marks the year's bases and flotillas on the chart ([`ChartProjection`]): a circle
    /// centred on the base's departure point with the base's name to its right, and per
    /// flotilla based there a row ending left of the circle: the boat silhouette and the
    /// flotilla's short name (string 1100 + flotilla). The chosen flotilla's base circle,
    /// base name and short name take the circle's third state colour (orange), the other
    /// labels their own third state colour (white).
    pub(super) fn show_markers(&self, cx: &mut ScreenCtx<'_>) {
        let m = self.markers.clone();
        for id in m.all() {
            cx.state.set_visible(id, false);
        }
        let Some(chart) = self.chart else {
            return;
        };
        let rect_of = |cx: &ScreenCtx<'_>, id: ItemId| {
            cx.ui.tree.node(id).and_then(|n| cx.ui.tree.nodes[n].rect)
        };
        let canvas = canvas_extent(cx);
        // The year's bases in the flotillas' order, each with its flotillas.
        let bases = self.chart_bases(chart);
        let chosen = self.flotilla;
        // An item's third state colour: the circles' orange (the chosen base), the
        // labels' white (observed: the other bases and flotillas in white).
        let orange = |cx: &ScreenCtx<'_>, id: ItemId| {
            cx.ui
                .tree
                .node(id)
                .and_then(|n| cx.ui.tree.layout.items[n].states_colors)
                .map(|c| c[2].to_bytes())
        };
        let selected = m.circles.first().and_then(|&c| orange(cx, c));
        let mut rows: Vec<ChartRow> = Vec::new();
        let mut slot = 0usize;
        for (b, (string, name, at, flotillas)) in bases.iter().enumerate() {
            let on_chart = at.0 >= 0.0 && at.1 >= 0.0 && at.0 <= canvas.0 && at.1 <= canvas.1;
            let (Some(&circle), Some(&label)) = (m.circles.get(b), m.bases.get(b)) else {
                break;
            };
            if !on_chart {
                continue;
            }
            let here = flotillas.contains(&chosen);
            let c = rect_of(cx, circle).unwrap_or(Rect::new(0.0, 0.0, 18.0, 18.0));
            cx.state.set_canvas_rect(
                circle,
                Some(Rect::new(at.0 - c.w / 2.0, at.1 - c.h / 2.0, c.w, c.h)),
            );
            cx.state.set_visible(circle, true);
            cx.state.set_tint(circle, selected.filter(|_| here));
            // A space before the name keeps it off the box's edge (observed inset).
            let text = format!(" {}", name_of(cx, *string, name));
            let font = font_of(cx, label);
            let w = cx.ui.text_width(font, &text) + LABEL_PAD;
            let l = rect_of(cx, label).unwrap_or(Rect::new(0.0, 0.0, 200.0, 20.0));
            cx.state.set_canvas_rect(
                label,
                Some(Rect::new(at.0 + c.w / 2.0 + 2.0, at.1 - l.h / 2.0, w, l.h)),
            );
            cx.state.set_text(label, text);
            let colour = if here { selected } else { orange(cx, label) };
            cx.state.set_text_highlight(label, colour.map(|s| (0, s)));
            cx.state.set_visible(label, true);
            for &k in flotillas {
                let (Some(&fl), Some(&sub)) = (m.flotillas.get(slot), m.subs.get(slot)) else {
                    break;
                };
                slot += 1;
                let flotilla = self.starts[self.shown[k]].flotilla as u32;
                let short = format!(" {}", cx.string(strings::FLOTILLA_SHORT + flotilla));
                let fw = cx.ui.text_width(font_of(cx, fl), &short) + LABEL_PAD;
                let boat = rect_of(cx, sub).unwrap_or(Rect::new(0.0, 0.0, 127.0, 36.0));
                let right = at.0 - c.w / 2.0 - ROW_GAP;
                let row = ChartRow {
                    at: *at,
                    y: at.1,
                    x: (right - fw - boat.w, right),
                };
                cx.state.set_text(fl, short);
                let colour = if k == chosen {
                    selected
                } else {
                    orange(cx, fl)
                };
                cx.state.set_text_highlight(fl, colour.map(|s| (0, s)));
                rows.push(row);
            }
        }
        let mut placed = rows;
        let height = m
            .subs
            .first()
            .and_then(|&s| rect_of(cx, s))
            .map_or(36.0, |r| r.h);
        spread_rows(&mut placed, height);
        for (i, row) in placed.iter().enumerate() {
            let (Some(&fl), Some(&sub)) = (m.flotillas.get(i), m.subs.get(i)) else {
                break;
            };
            let f = rect_of(cx, fl).unwrap_or(Rect::new(0.0, 0.0, 200.0, 30.0));
            let boat = rect_of(cx, sub).unwrap_or(Rect::new(0.0, 0.0, 127.0, 36.0));
            let fh = f.h.min(LABEL_HEIGHT);
            let fx = row.x.0 + boat.w;
            cx.state
                .set_canvas_rect(fl, Some(Rect::new(fx, row.y - fh / 2.0, row.x.1 - fx, fh)));
            cx.state.set_canvas_rect(
                sub,
                Some(Rect::new(row.x.0, row.y - boat.h / 2.0, boat.w, boat.h)),
            );
            cx.state.set_visible(fl, true);
            cx.state.set_visible(sub, true);
        }
    }
}

/// The right and bottom edge of the page's items (the chart's canvas).
fn canvas_extent(cx: &ScreenCtx<'_>) -> (f32, f32) {
    cx.pages
        .first()
        .and_then(|&p| {
            cx.ui
                .tree
                .subtree(p)
                .into_iter()
                .filter_map(|n| cx.ui.tree.nodes[n].rect)
                .map(|r| (r.x + r.w, r.y + r.h))
                .reduce(|a, b| (a.0.max(b.0), a.1.max(b.1)))
        })
        .unwrap_or((1024.0, 768.0))
}

/// (base string, base name, chart position, the flotillas' places in `shown`).
type Base = (u32, String, (f32, f32), Vec<usize>);

impl NewCareer {
    /// The shown starts' bases in the flotillas' order, each with its flotillas.
    fn chart_bases(&self, chart: ChartProjection) -> Vec<Base> {
        let mut bases: Vec<Base> = Vec::new();
        for (k, &i) in self.shown.iter().enumerate() {
            let s = &self.starts[i];
            match bases
                .iter_mut()
                .find(|b| b.0 == s.base_string && b.1 == s.base_name)
            {
                Some(b) => b.3.push(k),
                None => {
                    let (lon, lat) = s.departure_degrees();
                    bases.push((
                        s.base_string,
                        s.base_name.clone(),
                        chart.place(lon, lat),
                        vec![k],
                    ));
                }
            }
        }
        bases
    }
}

/// Space inside a chart label's box after its text (the text starts with a space; canvas
/// units; observed boxes a few pixels wider than their names).
pub(super) const LABEL_PAD: f32 = 3.0;
/// Gap between a flotilla's short name and its base circle (canvas units; observed 0–17,
/// ours).
pub(super) const ROW_GAP: f32 = 6.0;
/// Height of a flotilla's name box (canvas units; observed about 18, the layout's 30 is
/// the button's).
pub(super) const LABEL_HEIGHT: f32 = 18.0;

pub(super) fn font_of(cx: &ScreenCtx<'_>, id: ItemId) -> u32 {
    cx.ui
        .tree
        .node(id)
        .and_then(|n| cx.ui.tree.layout.items[n].font)
        .unwrap_or(1)
}

pub(super) fn name_of(cx: &ScreenCtx<'_>, string: u32, name: &str) -> String {
    let s = cx.string(string);
    if s.trim().is_empty() {
        name.to_string()
    } else {
        s
    }
}

impl Screen for NewCareer {
    fn name(&self) -> &'static str {
        "new career"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["career main"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, again: bool) {
        if again {
            return;
        }
        let line = profile_text(cx).unwrap_or_default();
        let profile = cx.item(ids::PROFILE);
        cx.set_text(profile, line);
        // The captain's name box belongs to another variant of the page (the observed
        // set-up shows year and flotilla only).
        let name_box = cx.item(ids::NAME_BOX);
        cx.show(name_box, false);
        let captain = cx.item_by_text(strings::CAPTAIN, Some(ItemKind::Button));
        cx.show(captain, false);
        // The unused difficulty selector and its label offer OpenSH's career saves: free
        // saving, or ironman.
        let label = cx.item_by_text(strings::DIFFICULTY, Some(ItemKind::Button));
        let text = cx.string(own::CAREER_SAVES_LABEL);
        cx.set_text(label, text);
        if let Some(choice) = cx.item(ids::DIFFICULTY) {
            let rows = (0..2).map(|i| cx.string(own::CAREER_SAVES + i)).collect();
            cx.state.set_rows(choice, rows);
            cx.state
                .select_row(choice, Some(usize::from(self.ironman)), 1);
        }
        // The chart's markers are placed at run time from the bases' positions
        // ([`Self::show_markers`]).
        self.markers = ChartMarkers::bind(cx);
        self.chart = career_desk(cx.data).and_then(|d| d.chart());
        self.starts = career_desk(cx.data).map(|d| d.starts()).unwrap_or_default();
        self.years = self.starts.iter().map(|s| s.year).collect();
        self.years.sort_unstable();
        self.years.dedup();
        tracing::info!(
            "career: {} starts in {} years",
            self.starts.len(),
            self.years.len()
        );
        if let Some(list) = cx.item(ids::YEAR) {
            let rows = self.years.iter().map(|y| y.to_string()).collect();
            cx.state.set_rows(list, rows);
            cx.state
                .select_row(list, (!self.years.is_empty()).then_some(0), 1);
        }
        self.year = 0;
        self.flotilla = 0;
        self.show_year(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        match *event {
            UiEvent::Selected { item, row } if Some(item) == cx.item(ids::YEAR) => {
                self.year = row.min(self.years.len().saturating_sub(1));
                self.flotilla = 0;
                self.show_year(cx);
                Nav::Stay
            }
            UiEvent::Selected { item, row } if Some(item) == cx.item(ids::FLOTILLA) => {
                self.flotilla = row.min(self.shown.len().saturating_sub(1));
                self.show_flotilla(cx);
                Nav::Stay
            }
            UiEvent::Selected { item, row } if Some(item) == cx.item(ids::DIFFICULTY) => {
                self.ironman = row == 1;
                Nav::Stay
            }
            UiEvent::Clicked(id) if text_of(cx, id) == Some(strings::START) => {
                match self.chosen() {
                    // The office of the new career (observed after Start); its wall map
                    // opens the orders. The career is saved at once (with a careers folder
                    // and the game's desk), so the office's U-boat and crew pages work on
                    // it before the first patrol (observed).
                    Some(s) => {
                        let mut start = s.clone();
                        start.ironman = self.ironman;
                        let seed = fresh_seed();
                        start.draw_grid(seed);
                        start.renown += super::super::academy::career_bonus(cx);
                        let captain = cx.data.settings.profile.name.clone();
                        let saved = cx
                            .data
                            .careers_dir
                            .clone()
                            .zip(career_desk(cx.data))
                            .and_then(|(dir, desk)| {
                                let realism = cx.data.settings.realism;
                                let path =
                                    desk.new_career(&dir, &start, &captain, &realism, seed)?;
                                desk.saved_career(&path)
                            });
                        let career =
                            saved.unwrap_or_else(|| SavedCareer::new_career(start, captain));
                        Nav::Replace(Box::new(CareerOffice::new(career, false)))
                    }
                    None => {
                        cx.emit(Action::NotAvailable("career without flotilla data"));
                        Nav::Stay
                    }
                }
            }
            _ => Nav::Stay,
        }
    }
}
