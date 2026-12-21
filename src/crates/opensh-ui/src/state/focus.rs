//! Keyboard focus: the control the keys work on, the arrow keys' moves between controls by
//! their places on screen, the keys of a focused list, selector or slider, a list arrow held
//! down by the pointer, and the double click on a list row.
//!
//! The focus follows the control the pointer last came onto or clicked. The arrow keys move
//! it to the nearest focusable control in their direction, found from the controls' screen
//! rectangles of the last draw (*ours*: the layouts carry no links between controls), so it
//! works at every layout resolution and canvas. Each [`UiState`] keeps its own focus, so it
//! goes with its page: a screen closed takes its focus along.

use super::*;

/// Seconds between the repeated steps of a list arrow held down by the pointer
/// (*reference*).
pub const ARROW_REPEAT_SECONDS: f32 = 0.1;

/// Longest time between two clicks on one list row that makes a double click (*guess*: the
/// window of the HUD's crew page and dials).
pub const ROW_DOUBLE_CLICK_SECONDS: f32 = 0.5;

/// Weight of the gap across the direction against the distance along it when the arrow
/// keys pick the next control (*ours*).
const CROSS_WEIGHT: f32 = 2.0;

/// Smallest move along the direction, in screen pixels, for a control to lie in it
/// (*ours*).
const MIN_ALONG: f32 = 0.5;

/// A control this many times another's area or more that covers its centre is a backdrop
/// and takes no focus (*ours*).
const BACKDROP_AREA: f32 = 2.0;

/// A direction of the arrow keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Left.
    Left,
    /// Up.
    Up,
    /// Right.
    Right,
    /// Down.
    Down,
}

impl Direction {
    /// The direction of an arrow key.
    pub fn of(key: Key) -> Option<Direction> {
        match key {
            Key::Left => Some(Direction::Left),
            Key::Up => Some(Direction::Up),
            Key::Right => Some(Direction::Right),
            Key::Down => Some(Direction::Down),
            _ => None,
        }
    }

    /// The unit step on screen (y down).
    fn axis(self) -> (f32, f32) {
        match self {
            Direction::Left => (-1.0, 0.0),
            Direction::Up => (0.0, -1.0),
            Direction::Right => (1.0, 0.0),
            Direction::Down => (0.0, 1.0),
        }
    }
}

/// A list arrow held down by the pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ArrowHold {
    /// The list.
    item: ItemId,
    /// -1 the previous arrow, +1 the next.
    step: isize,
    /// A horizontal list (selector): the step changes its value.
    horizontal: bool,
    /// Rows a vertical list shows.
    visible: usize,
    /// The arrow on screen.
    rect: Rect,
    /// The pointer is still on the arrow (it repeats only then).
    on: bool,
    /// Seconds since the last step.
    timer: f32,
}

/// The last click on a list row (for the double click).
#[derive(Debug, Clone, Copy, PartialEq)]
struct RowClick {
    item: ItemId,
    row: usize,
    /// [`UiState::ticker_time`] of the click.
    at: f32,
}

/// The keyboard side of a [`UiState`].
#[derive(Debug, Clone, Default)]
pub(super) struct Keyboard {
    /// The control the keys work on.
    focus: Option<ItemId>,
    /// The focus was last moved by a key: the control draws in its hover look.
    shown: bool,
    /// A list arrow held down by the pointer.
    pub(super) hold: Option<ArrowHold>,
    last_row: Option<RowClick>,
    /// Selectors whose value wraps around at its ends.
    wrap: HashSet<ItemId>,
    /// Steps of the held arrow since the last [`UiState::take_repeats`].
    repeats: Vec<UiEvent>,
}

fn centre(r: &Rect) -> (f32, f32) {
    (r.x + r.w * 0.5, r.y + r.h * 0.5)
}

impl UiState {
    /// The control the keys work on (the last pointed at or clicked, or moved to by a key).
    pub fn key_focus(&self) -> Option<ItemId> {
        self.keyboard.focus
    }

    /// True when the focus was last moved by a key: the focused control then draws in its
    /// hover look.
    pub fn key_focus_shown(&self) -> bool {
        self.keyboard.shown && self.keyboard.focus.is_some()
    }

    /// Gives a control the keyboard focus (`None`: none), shown as hovered.
    pub fn set_key_focus(&mut self, id: Option<ItemId>) {
        self.keyboard.focus = id;
        self.keyboard.shown = id.is_some();
    }

    /// Lets a selector's value wrap around at its ends under its arrows and Left/Right
    /// (without it the value stops at the first and last entry).
    pub fn set_wrap(&mut self, id: ItemId, on: bool) {
        if on {
            self.keyboard.wrap.insert(id);
        } else {
            self.keyboard.wrap.remove(&id);
        }
    }

    /// True for a selector whose value wraps around ([`UiState::set_wrap`]).
    pub fn wraps(&self, id: ItemId) -> bool {
        self.keyboard.wrap.contains(&id)
    }

    /// True while a control takes the keys away from the game's own key commands: an edit
    /// box taking typed text, or a focused list or selector. Buttons, dials and other
    /// controls never hold the keyboard, so a click on them leaves the arrow keys to the
    /// game.
    pub fn holds_keyboard(&self, tree: &UiTree) -> bool {
        self.focus.is_some()
            || self
                .keyboard
                .focus
                .and_then(|id| tree.node(id))
                .is_some_and(|n| {
                    matches!(
                        tree.layout.items[n].kind,
                        ItemKind::ListBox | ItemKind::HorizListBox
                    )
                })
    }

    /// The steps a held list arrow made in [`UiState::tick`] since the last call, in order.
    pub fn take_repeats(&mut self) -> Vec<UiEvent> {
        std::mem::take(&mut self.keyboard.repeats)
    }

    /// The control is focused by a key and draws as hovered.
    pub(super) fn focus_lit(&self, id: ItemId) -> bool {
        self.keyboard.shown && self.keyboard.focus == Some(id)
    }

    /// The control is under the pointer and draws as hovered: not while a key has moved
    /// the focus to another control (one hover look at a time, the last input's).
    pub(super) fn pointer_lit(&self, id: ItemId) -> bool {
        self.hovered == Some(id)
            && !(self.keyboard.shown && self.keyboard.focus.is_some_and(|f| f != id))
    }

    /// Ends a list arrow held by the pointer (its release went elsewhere: a message box or
    /// the help page took it, or another screen came on top).
    pub fn end_arrow_hold(&mut self) {
        self.keyboard.hold = None;
    }

    /// The pointer moved to `(x, y)` with `before` hovered until now: the focus follows it
    /// onto a new control; a held arrow repeats only while the pointer stays on it.
    pub(super) fn pointer_over(&mut self, before: Option<ItemId>, x: f32, y: f32) {
        if self.hovered != before
            && let Some(h) = self.hovered
        {
            self.take_key_focus(h);
        }
        if let Some(hold) = self.keyboard.hold.as_mut() {
            hold.on = hold.rect.contains(x, y);
        }
    }

    /// A control takes the focus by the pointer (not shown: the pointer's hover look is
    /// enough).
    pub(super) fn take_key_focus(&mut self, id: ItemId) {
        self.keyboard.focus = Some(id);
        self.keyboard.shown = false;
    }

    /// A press on a list's arrow: the list steps at once and the arrow starts repeating.
    /// `None` when the press is not on a list arrow.
    pub(super) fn arrow_press(
        &mut self,
        tree: &UiTree,
        p: &Placed,
        x: f32,
        y: f32,
    ) -> Option<Option<UiEvent>> {
        let item = &tree.layout.items[p.node];
        if !matches!(item.kind, ItemKind::ListBox | ItemKind::HorizListBox) {
            return None;
        }
        let layout = widgets::list(item, p.rect, p.scale);
        let (step, rect) = if let Some(r) = layout.prev.filter(|r| r.contains(x, y)) {
            (-1, r)
        } else if let Some(r) = layout.next.filter(|r| r.contains(x, y)) {
            (1, r)
        } else {
            return None;
        };
        let id = item.id;
        let horizontal = item.kind == ItemKind::HorizListBox;
        let visible = layout.rows.len();
        self.keyboard.hold = Some(ArrowHold {
            item: id,
            step,
            horizontal,
            visible,
            rect,
            on: true,
            timer: 0.0,
        });
        self.take_key_focus(id);
        self.focus = None;
        Some(self.arrow_step(id, step, horizontal, visible, true))
    }

    /// One step of a list's arrow: a vertical list scrolls a row, a selector's value moves
    /// (wrapping when set). `always`: the event even when nothing moved (a click at the
    /// end), else only on a move.
    pub(super) fn arrow_step(
        &mut self,
        id: ItemId,
        step: isize,
        horizontal: bool,
        visible: usize,
        always: bool,
    ) -> Option<UiEvent> {
        if horizontal {
            return self.step_value(id, step, always);
        }
        let l = self.lists.entry(id).or_default();
        let n = l.rows.len();
        if n == 0 {
            return None;
        }
        let max_first = n.saturating_sub(visible);
        let first = (l.first as isize + step).clamp(0, max_first as isize) as usize;
        let moved = first != l.first;
        l.first = first;
        (moved || always).then_some(UiEvent::Scrolled { item: id, first })
    }

    /// A selector's value one `step` on, wrapping when [`UiState::set_wrap`] says so.
    fn step_value(&mut self, id: ItemId, step: isize, always: bool) -> Option<UiEvent> {
        let wrap = self.wraps(id);
        let l = self.lists.entry(id).or_default();
        let n = l.rows.len() as isize;
        if n == 0 {
            return None;
        }
        let next = l.selected.unwrap_or(0) as isize + step;
        let row = if wrap {
            next.rem_euclid(n)
        } else {
            next.clamp(0, n - 1)
        } as usize;
        let moved = l.selected != Some(row);
        l.selected = Some(row);
        (moved || always).then_some(UiEvent::Selected { item: id, row })
    }

    /// The held arrow's repeat over `dt` seconds: a step every [`ARROW_REPEAT_SECONDS`]
    /// while the pointer stays on it; the steps wait in [`UiState::take_repeats`].
    pub(super) fn repeat_arrow(&mut self, dt: f32) {
        let Some(mut h) = self.keyboard.hold else {
            return;
        };
        if !h.on {
            h.timer = 0.0;
            self.keyboard.hold = Some(h);
            return;
        }
        h.timer += dt;
        let mut steps = 0;
        // A thousandth of a step of slack: sums of frame times land just short.
        while h.timer >= ARROW_REPEAT_SECONDS * 0.999 {
            h.timer -= ARROW_REPEAT_SECONDS;
            steps += 1;
        }
        h.timer = h.timer.max(0.0);
        self.keyboard.hold = Some(h);
        for _ in 0..steps {
            if let Some(ev) = self.arrow_step(h.item, h.step, h.horizontal, h.visible, false) {
                self.keyboard.repeats.push(ev);
            }
        }
    }

    /// A click on row `row` of list `id`: the second click on the same row within
    /// [`ROW_DOUBLE_CLICK_SECONDS`] activates it, any other selects it.
    pub(super) fn row_clicked(&mut self, id: ItemId, row: usize) -> UiEvent {
        let now = self.ticker;
        let double = self.keyboard.last_row.is_some_and(|c| {
            c.item == id && c.row == row && now - c.at <= ROW_DOUBLE_CLICK_SECONDS
        });
        if double {
            self.keyboard.last_row = None;
            UiEvent::Activated { item: id, row }
        } else {
            self.keyboard.last_row = Some(RowClick {
                item: id,
                row,
                at: now,
            });
            UiEvent::Selected { item: id, row }
        }
    }

    /// A key for the interface (`placed`: the last draw's items). An edit box taking text
    /// keeps Backspace, Enter and Escape ([`UiState::key`]); Up, Down and Tab leave it.
    /// Otherwise the focused control takes its keys: a list Up/Down (a row, scrolled into
    /// view; past its first or last row they move the focus on), Page Up/Down (a page), Home/End (first and last row), Left/Right
    /// ([`UiEvent::Stepped`]) and Enter ([`UiEvent::Activated`]); a selector Left/Right
    /// (its value) and Enter (activated); a slider Left/Right (Up/Down when vertical) a
    /// step; any other control Enter as a click. The remaining arrow keys move the focus
    /// ([`UiState::move_focus`]), Tab to the next control in reading order.
    pub fn nav_key(&mut self, tree: &UiTree, placed: &[Placed], key: Key) -> Option<UiEvent> {
        if let Some(edit) = self.focus {
            match key {
                Key::Up | Key::Down | Key::Tab => {
                    self.focus = None;
                    self.keyboard.focus = Some(edit);
                }
                Key::Backspace | Key::Enter | Key::Escape => return self.key(key),
                _ => return None,
            }
        }
        let focusable = self.focusable(tree, placed);
        let current = self.keyboard.focus.and_then(|id| {
            focusable
                .iter()
                .rev()
                .find(|p| tree.layout.items[p.node].id == id)
                .copied()
        });
        let Some(cur) = current else {
            // Nothing focused: the first control (the last for Up and Left) takes it.
            let order = reading_order(&focusable);
            let pick = match key {
                Key::Down | Key::Right | Key::Tab => order.first(),
                Key::Up | Key::Left => order.last(),
                _ => return None,
            };
            let pick = pick.map(|p| tree.layout.items[p.node].id);
            self.set_key_focus(pick);
            return None;
        };
        if !matches!(key, Key::Escape | Key::Backspace) {
            self.keyboard.shown = true;
        }
        let item = &tree.layout.items[cur.node];
        let id = item.id;
        let forward = matches!(key, Key::Right | Key::Down);
        match (item.kind, key) {
            (
                ItemKind::ListBox,
                Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End,
            ) => {
                let ev = self.list_key(tree, &cur, key);
                // Up past the first row, Down past the last (or on an empty list) move the
                // focus on, so a list never traps the arrow keys (*ours*).
                if ev.is_some() || !matches!(key, Key::Up | Key::Down) {
                    return ev;
                }
            }
            (ItemKind::ListBox, Key::Left | Key::Right) => {
                return Some(UiEvent::Stepped { item: id, forward });
            }
            (ItemKind::ListBox | ItemKind::HorizListBox, Key::Enter) => {
                return self
                    .selected_row(id)
                    .map(|row| UiEvent::Activated { item: id, row });
            }
            (ItemKind::HorizListBox, Key::Left | Key::Right) => {
                return self.step_value(id, if forward { 1 } else { -1 }, false);
            }
            (ItemKind::Slider, _) => {
                if let Some(ev) = self.slider_key(tree, &cur, key) {
                    return Some(ev);
                }
            }
            (_, Key::Enter) => return self.activate_node(tree, cur.node),
            _ => {}
        }
        if let Some(dir) = Direction::of(key) {
            if let Some(next) = nearest(tree, &focusable, &cur, dir) {
                self.keyboard.focus = Some(next);
            }
        } else if key == Key::Tab {
            let order = reading_order(&focusable);
            if let Some(i) = order.iter().position(|p| p.node == cur.node) {
                let next = order[(i + 1) % order.len()];
                self.keyboard.focus = Some(tree.layout.items[next.node].id);
            }
        }
        None
    }

    /// Moves the keyboard focus to the nearest focusable control in `dir` from the focused
    /// one (`placed`: the last draw's items): only controls whose centre lies beyond the
    /// focused one's in that direction count, those whose centre lies past its far edge
    /// first; they are scored by the distance along the direction (centre to centre) plus
    /// twice the gap between the two rectangles across it, 0 where they overlap (*ours*);
    /// equal scores go to the smaller centre offset across, then to draw order. A control
    /// that covers the focused one (a page's click-capture layer) never takes it. Returns
    /// the new focus, `None` (the focus stays) when nothing lies that way. With nothing
    /// focused the first control in reading order takes it.
    pub fn move_focus(
        &mut self,
        tree: &UiTree,
        placed: &[Placed],
        dir: Direction,
    ) -> Option<ItemId> {
        let focusable = self.focusable(tree, placed);
        let current = self.keyboard.focus.and_then(|id| {
            focusable
                .iter()
                .rev()
                .find(|p| tree.layout.items[p.node].id == id)
                .copied()
        });
        let next = match current {
            Some(cur) => nearest(tree, &focusable, &cur, dir)?,
            None => tree.layout.items[reading_order(&focusable).first()?.node].id,
        };
        self.set_key_focus(Some(next));
        Some(next)
    }

    /// The controls the focus can rest on: visible, enabled, interactive, with an area and
    /// not wholly left of or above the screen (a control parked off screen), but no
    /// backdrop (a control over twice the size of another whose centre it covers: a page's
    /// click-capture layer; *ours*).
    fn focusable(&self, tree: &UiTree, placed: &[Placed]) -> Vec<Placed> {
        let controls: Vec<Placed> = placed
            .iter()
            .filter(|p| {
                let id = tree.layout.items[p.node].id;
                p.rect.w > 0.0
                    && p.rect.h > 0.0
                    && p.rect.x + p.rect.w > 0.0
                    && p.rect.y + p.rect.h > 0.0
                    && is_interactive(tree, p.node)
                    && !self.disabled.contains(&id)
                    && self.is_visible(id)
            })
            .copied()
            .collect();
        let area = |r: &Rect| r.w * r.h;
        controls
            .iter()
            .filter(|p| {
                !controls.iter().any(|o| {
                    let (x, y) = centre(&o.rect);
                    o.node != p.node
                        && area(&p.rect) > BACKDROP_AREA * area(&o.rect)
                        && p.rect.contains(x, y)
                })
            })
            .copied()
            .collect()
    }

    /// A focused list's row keys; the row is scrolled into view. An event only when the
    /// selection moved.
    fn list_key(&mut self, tree: &UiTree, p: &Placed, key: Key) -> Option<UiEvent> {
        let item = &tree.layout.items[p.node];
        let id = item.id;
        let visible = widgets::list(item, p.rect, p.scale).rows.len().max(1);
        let l = self.lists.get(&id)?;
        let last = l.rows.len().checked_sub(1)?;
        let cur = l.selected;
        let row = match (key, cur) {
            // No row chosen yet: the first shown row.
            (Key::Up | Key::Down | Key::PageUp | Key::PageDown, None) => l.first,
            (Key::Up, Some(r)) => r.saturating_sub(1),
            (Key::Down, Some(r)) => r + 1,
            (Key::PageUp, Some(r)) => r.saturating_sub(visible),
            (Key::PageDown, Some(r)) => r + visible,
            (Key::Home, _) => 0,
            (Key::End, _) => last,
            _ => return None,
        }
        .min(last);
        self.select_row(id, Some(row), visible);
        (cur != Some(row)).then_some(UiEvent::Selected { item: id, row })
    }

    /// A focused slider's step keys: Left/Right on a horizontal slider, Up/Down on a
    /// vertical one (up is more); `None` for any other key.
    fn slider_key(&mut self, tree: &UiTree, p: &Placed, key: Key) -> Option<UiEvent> {
        let item = &tree.layout.items[p.node];
        let (steps, initial) = widgets::slider_steps(item);
        let f = self
            .slider(item.id)
            .unwrap_or(initial as f32 / steps as f32);
        let vertical = widgets::slider(item, p.rect, f).vertical;
        let d = match (vertical, key) {
            (false, Key::Right) | (true, Key::Up) => 1.0,
            (false, Key::Left) | (true, Key::Down) => -1.0,
            _ => return None,
        };
        let steps = steps as f32;
        let fraction = (((f * steps).round() + d) / steps).clamp(0.0, 1.0);
        self.set_slider(item.id, fraction);
        Some(UiEvent::SliderChanged {
            item: item.id,
            fraction,
        })
    }
}

/// The controls top to bottom, left to right (by their top-left corners).
fn reading_order(focusable: &[Placed]) -> Vec<Placed> {
    let mut order = focusable.to_vec();
    order.sort_by(|a, b| {
        a.rect
            .y
            .total_cmp(&b.rect.y)
            .then(a.rect.x.total_cmp(&b.rect.x))
    });
    order
}

/// The nearest control in `dir` from `cur` ([`UiState::move_focus`]).
fn nearest(tree: &UiTree, focusable: &[Placed], cur: &Placed, dir: Direction) -> Option<ItemId> {
    let id = |p: &Placed| tree.layout.items[p.node].id;
    let (cx, cy) = centre(&cur.rect);
    let (ax, ay) = dir.axis();
    focusable
        .iter()
        .filter(|p| id(p) != id(cur) && !p.rect.contains(cx, cy))
        .filter_map(|p| {
            let (px, py) = centre(&p.rect);
            let (dx, dy) = (px - cx, py - cy);
            let along = dx * ax + dy * ay;
            // Across: the gap between the two rectangles (0 where they overlap), so a
            // column of buttons of mixed widths aligned on one edge is one column.
            let (c, r) = (&cur.rect, &p.rect);
            let gap = if ax != 0.0 {
                (r.y - (c.y + c.h)).max(c.y - (r.y + r.h))
            } else {
                (r.x - (c.x + c.w)).max(c.x - (r.x + r.w))
            }
            .max(0.0);
            // A control whose centre lies past the focused one's far edge comes first, so
            // a neighbour in the row a few pixels lower never takes Down.
            let half = (c.w * ax.abs() + c.h * ay.abs()) / 2.0;
            let beside = along <= half;
            let offset = (dx * ay - dy * ax).abs();
            (along >= MIN_ALONG).then_some((beside, along + CROSS_WEIGHT * gap, offset, p))
        })
        .min_by(|a, b| {
            a.0.cmp(&b.0)
                .then(a.1.total_cmp(&b.1))
                .then(a.2.total_cmp(&b.2))
        })
        .map(|(_, _, _, p)| id(p))
}
