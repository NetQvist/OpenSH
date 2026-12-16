//! `Page Net Results` ("WOLFPACK RESULTS") and `Page Net Clasament` (the ranking).

use super::*;

/// First ids of the column lists OpenSH adds under the headings (free in the three data
/// sets).
pub mod results_ids {
    /// The results table's first column.
    pub const RESULTS: u32 = 0x2D00_0050;
    /// The ranking table's first column.
    pub const RANKING: u32 = 0x2E00_0050;
}

/// A table under heading buttons: a click on a heading sorts by its column (numbers
/// largest first, words A to Z; again: the other way).
#[derive(Debug, Default)]
struct Table {
    heads: Vec<ItemId>,
    columns: Vec<ItemId>,
    sort: Option<(usize, bool)>,
}

impl Table {
    /// Binds the headings (by string) and splits `list` under them.
    fn bind(&mut self, cx: &mut ScreenCtx<'_>, list: Option<ItemId>, heads: &[u32], first: u32) {
        let Some(list) = list else { return };
        self.heads = heads
            .iter()
            .filter_map(|&t| cx.item_by_text(t, Some(ItemKind::Button)))
            .collect();
        let spans = spans_under(cx, list, &self.heads);
        self.columns = columns(cx, list, &spans, first);
    }

    fn show(&self, cx: &mut ScreenCtx<'_>, mut rows: Vec<Vec<String>>) {
        if let Some((c, reverse)) = self.sort {
            rows.sort_by(|a, b| {
                let (x, y) = (a.get(c), b.get(c));
                let num = |s: Option<&String>| s.and_then(|s| s.trim().parse::<i64>().ok());
                let o = match (num(x), num(y)) {
                    (Some(p), Some(q)) => q.cmp(&p),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => x.cmp(&y),
                };
                if reverse { o.reverse() } else { o }
            });
        }
        set_table(cx, &self.columns, &rows);
    }

    /// Reacts to a heading click or a scrolled column; true when the table changed.
    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> bool {
        match *event {
            UiEvent::Clicked(id) => {
                let Some(c) = self.heads.iter().position(|&h| h == id) else {
                    return false;
                };
                self.sort = match self.sort {
                    Some((s, r)) if s == c => Some((c, !r)),
                    _ => Some((c, false)),
                };
                true
            }
            UiEvent::Scrolled { item, first } if self.columns.contains(&item) => {
                scroll_table(cx, &self.columns, first);
                false
            }
            UiEvent::Selected { item, row } if self.columns.contains(&item) => {
                select_table_row(cx, &self.columns, Some(row));
                false
            }
            _ => false,
        }
    }
}

/// Results and ranking close with back: [`NetAction::ResultsDone`].
fn done(cx: &mut ScreenCtx<'_>) -> Nav {
    emit(cx, NetAction::ResultsDone);
    Nav::Pop
}

/// The battle results (`Page Net Results`, "WOLFPACK RESULTS"): one row per sinking under
/// the page's headings (captain, U-boat, ship sunk, ship type, tonnage, renown, allegiance,
/// time; a captain without a kill shows "No sinking"); RANKING switches to the ranking.
#[derive(Debug, Default)]
pub struct NetResults {
    table: Table,
}

impl NetResults {
    fn rows(cx: &ScreenCtx<'_>) -> Vec<Vec<String>> {
        let none = cx.string(strings::NO_SINKING);
        net(cx)
            .results
            .rows
            .iter()
            .map(|r| {
                let sunk = r.ship.is_some();
                let num = |v: String| if sunk { v } else { String::new() };
                vec![
                    clean(&r.captain),
                    clean(&r.boat),
                    clean(r.ship.as_deref().unwrap_or(&none)),
                    clean(&r.ship_type),
                    num(r.tonnage.to_string()),
                    num(r.renown.to_string()),
                    clean(&r.allegiance),
                    clean(&r.time),
                ]
            })
            .collect()
    }
}

impl Screen for NetResults {
    fn name(&self) -> &'static str {
        "net results"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Page Net Results"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, again: bool) {
        if !again || self.table.columns.is_empty() {
            let list = named(cx, "BATTLE RESULTS", ItemKind::ListBox);
            let mut heads = vec![strings::CAPTAIN, strings::BOAT];
            heads.extend(strings::RESULT_HEADINGS);
            self.table.bind(cx, list, &heads, results_ids::RESULTS);
        }
        let rows = Self::rows(cx);
        self.table.show(cx, rows);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        if self.table.event(cx, event) {
            let rows = Self::rows(cx);
            self.table.show(cx, rows);
            return Nav::Stay;
        }
        match *event {
            UiEvent::Clicked(id) if text_of(cx, id) == Some(strings::TO_RANKING) => {
                Nav::Replace(Box::new(NetRanking::default()))
            }
            _ => Nav::Stay,
        }
    }

    fn back(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        done(cx)
    }
}

/// The ranking (`Page Net Clasament`): per captain the U-boat, total merchant tonnage,
/// total warship tonnage and total renown; DETAILED RESULTS switches to the results.
#[derive(Debug, Default)]
pub struct NetRanking {
    table: Table,
}

impl NetRanking {
    fn rows(cx: &ScreenCtx<'_>) -> Vec<Vec<String>> {
        net(cx)
            .ranking
            .rows
            .iter()
            .map(|r| {
                vec![
                    clean(&r.captain),
                    clean(&r.boat),
                    r.merchant_tons.to_string(),
                    r.warship_tons.to_string(),
                    r.renown.to_string(),
                ]
            })
            .collect()
    }

    /// The page's one list (it has no name).
    fn list(cx: &ScreenCtx<'_>) -> Option<ItemId> {
        let tree = &cx.ui.tree;
        cx.pages.iter().find_map(|&p| {
            tree.subtree(p).into_iter().find_map(|n| {
                let item = &tree.layout.items[n];
                (item.kind == ItemKind::ListBox && item.section != ADDED).then_some(item.id)
            })
        })
    }
}

impl Screen for NetRanking {
    fn name(&self) -> &'static str {
        "net ranking"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec!["Page Net Clasament"]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, again: bool) {
        if !again || self.table.columns.is_empty() {
            let list = Self::list(cx);
            let mut heads = vec![strings::CAPTAIN, strings::BOAT];
            heads.extend(strings::RANK_HEADINGS);
            self.table.bind(cx, list, &heads, results_ids::RANKING);
        }
        let rows = Self::rows(cx);
        self.table.show(cx, rows);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        if self.table.event(cx, event) {
            let rows = Self::rows(cx);
            self.table.show(cx, rows);
            return Nav::Stay;
        }
        match *event {
            UiEvent::Clicked(id) if text_of(cx, id) == Some(strings::TO_RESULTS) => {
                Nav::Replace(Box::new(NetResults::default()))
            }
            _ => Nav::Stay,
        }
    }

    fn back(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        done(cx)
    }
}
