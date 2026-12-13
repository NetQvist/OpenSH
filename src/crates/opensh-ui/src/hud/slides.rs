//! Slide-out panels: groups with `HorizSlide` / `VertSlide` (`notes/formats/menu-ini/README.md`,
//! "Slide-out panels"). The layout places such a group where it shows when open; closed,
//! it is pushed by the key's value (canvas px; `HorizSlide` + = right, `VertSlide` + = up)
//! so that only a sliver (stock stations column, map tool strips) or nothing (the mods'
//! big instrument panels) stays on screen. Hovering the sliver, or the screen edge in
//! front of a hidden panel, slides it in; leaving it slides it back out, at the layout's
//! `SlidingSpeed` (pixels per second) when the game passes time with [`Slides::tick`],
//! else at once.

use opensh_formats::menu::ItemId;

use crate::state::{Placed, UiState};
use crate::tree::{NodeIndex, Rect, UiTree};

/// Width of the strip at the screen edge that opens a panel slid completely off screen
/// (screen pixels; our choice).
const EDGE: f32 = 6.0;
/// Margin around an open panel before it closes (screen pixels; our choice).
const KEEP: f32 = 4.0;

/// One slide-out group.
#[derive(Debug, Clone)]
pub struct Slide {
    /// The group.
    pub id: ItemId,
    /// Its node.
    pub node: NodeIndex,
    /// Its page.
    pub page: NodeIndex,
    /// Canvas shift when closed (top-down: `(HorizSlide, -VertSlide)`).
    pub travel: (f32, f32),
    /// 0 closed .. 1 open.
    pub open: f32,
    /// Wanted state.
    pub target: bool,
}

/// The slide-out groups of the bound pages.
#[derive(Debug, Clone, Default)]
pub struct Slides {
    /// The groups.
    pub list: Vec<Slide>,
    /// Canvas pixels per second (`[Settings] SlidingSpeed`).
    pub speed: f32,
    /// [`Slides::tick`] was called: move at `speed` instead of at once.
    animated: bool,
}

/// The `HorizSlide` / `VertSlide` travel of an item, if it has one.
pub fn travel_of(tree: &UiTree, node: NodeIndex) -> Option<(f32, f32)> {
    let item = &tree.layout.items[node];
    let num = |k: &str| {
        item.get(k)
            .and_then(|v| {
                crate::format::first_alternative(v)
                    .trim()
                    .parse::<f32>()
                    .ok()
            })
            .unwrap_or(0.0)
    };
    let (h, v) = (num("HorizSlide"), num("VertSlide"));
    (h != 0.0 || v != 0.0).then_some((h, -v))
}

impl Slides {
    /// Collects the slide-out groups under `pages`.
    pub fn bind(tree: &UiTree, pages: &[NodeIndex]) -> Slides {
        let mut list = Vec::new();
        for &page in pages {
            for node in tree.subtree(page) {
                if let Some(travel) = travel_of(tree, node) {
                    list.push(Slide {
                        id: tree.layout.items[node].id,
                        node,
                        page,
                        travel,
                        open: 0.0,
                        target: false,
                    });
                }
            }
        }
        Slides {
            list,
            speed: tree.layout.sliding_speed.unwrap_or(200.0) as f32,
            animated: false,
        }
    }

    /// Writes the groups' shifts into `state`.
    pub fn apply(&self, state: &mut UiState) {
        for s in &self.list {
            let k = 1.0 - s.open;
            state.set_offset(s.id, Some((s.travel.0 * k, s.travel.1 * k)));
        }
    }

    /// Moves the panels towards their wanted state by `dt` seconds.
    pub fn tick(&mut self, dt: f32) {
        self.animated = true;
        for s in &mut self.list {
            let dist = s.travel.0.abs().max(s.travel.1.abs()).max(1.0);
            let step = (self.speed * dt.max(0.0) / dist).max(0.0);
            let goal = if s.target { 1.0 } else { 0.0 };
            s.open = if s.open < goal {
                (s.open + step).min(goal)
            } else {
                (s.open - step).max(goal)
            };
        }
    }

    /// Opens the panel under the pointer and closes those it left; `pages` are the pages
    /// drawn last, `placed` their items, `screen` the viewport size. True when a panel
    /// changed its wanted state.
    pub fn pointer(
        &mut self,
        tree: &UiTree,
        pages: &[NodeIndex],
        placed: &[Placed],
        screen: (f32, f32),
        (x, y): (f32, f32),
    ) -> bool {
        let mut changed = false;
        for s in &mut self.list {
            let want = pages.contains(&s.page)
                && extent(tree, s.node, placed).is_some_and(|r| {
                    if s.target {
                        inflate(r, KEEP).contains(x, y)
                    } else {
                        zone(r, screen).is_some_and(|z| z.contains(x, y))
                    }
                });
            if want != s.target {
                s.target = want;
                changed = true;
            }
            if !self.animated {
                s.open = if s.target { 1.0 } else { 0.0 };
            }
        }
        changed
    }

    /// Closes every panel of pages not in `pages` (a station change).
    pub fn close_others(&mut self, pages: &[NodeIndex]) {
        for s in &mut self.list {
            if !pages.contains(&s.page) {
                s.target = false;
                s.open = 0.0;
            }
        }
    }
}

/// The screen extent of what a group drew: the union of its descendants' placed
/// rectangles (groups' own rectangles often do not cover their children).
fn extent(tree: &UiTree, group: NodeIndex, placed: &[Placed]) -> Option<Rect> {
    let mut out: Option<Rect> = None;
    for p in placed {
        if p.node == group || !is_under(tree, p.node, group) {
            continue;
        }
        if tree.layout.items[p.node].kind == opensh_formats::menu::ItemKind::Group {
            continue;
        }
        let r = p.rect;
        if r.w <= 0.0 || r.h <= 0.0 {
            continue;
        }
        out = Some(match out {
            None => r,
            Some(o) => {
                let (x0, y0) = (o.x.min(r.x), o.y.min(r.y));
                let (x1, y1) = (o.right().max(r.right()), o.bottom().max(r.bottom()));
                Rect::new(x0, y0, x1 - x0, y1 - y0)
            }
        });
    }
    out
}

fn is_under(tree: &UiTree, mut n: NodeIndex, ancestor: NodeIndex) -> bool {
    while let Some(p) = tree.nodes[n].parent {
        if p == ancestor {
            return true;
        }
        n = p;
    }
    false
}

fn inflate(r: Rect, by: f32) -> Rect {
    Rect::new(r.x - by, r.y - by, r.w + 2.0 * by, r.h + 2.0 * by)
}

/// Where the pointer opens a closed panel: its part on screen, at least [`EDGE`] deep
/// from the screen edge it was pushed past (also when nothing of it is left on screen).
pub fn zone(r: Rect, (w, h): (f32, f32)) -> Option<Rect> {
    // Along the edge: the panel's extent clipped to the screen.
    let (x0, x1) = (r.x.max(0.0), r.right().min(w));
    let (y0, y1) = (r.y.max(0.0), r.bottom().min(h));
    if r.right() <= EDGE || r.x < 0.0 && r.right() < w * 0.5 && x1 - x0 < EDGE {
        // Pushed off the left edge.
        return (y1 > y0).then(|| Rect::new(0.0, y0, EDGE.max(x1), y1 - y0));
    }
    if r.x >= w - EDGE || r.right() > w && r.x > w * 0.5 && x1 - x0 < EDGE {
        let left = (w - EDGE).min(x0);
        return (y1 > y0).then(|| Rect::new(left, y0, w - left, y1 - y0));
    }
    if r.bottom() <= EDGE || r.y < 0.0 && r.bottom() < h * 0.5 && y1 - y0 < EDGE {
        return (x1 > x0).then(|| Rect::new(x0, 0.0, x1 - x0, EDGE.max(y1)));
    }
    if r.y >= h - EDGE || r.bottom() > h && r.y > h * 0.5 && y1 - y0 < EDGE {
        let top = (h - EDGE).min(y0);
        return (x1 > x0).then(|| Rect::new(x0, top, x1 - x0, h - top));
    }
    r.intersect(&Rect::new(0.0, 0.0, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zones_at_the_edges() {
        let s = (1000.0, 800.0);
        // A sliver left on screen at the left edge: the sliver, at least EDGE wide.
        let z = zone(Rect::new(-30.0, 10.0, 42.0, 400.0), s).unwrap();
        assert_eq!((z.x, z.w, z.y, z.h), (0.0, 12.0, 10.0, 400.0));
        // Completely above the screen: a strip at the top edge.
        let z = zone(Rect::new(600.0, -600.0, 400.0, 600.0), s).unwrap();
        assert_eq!((z.x, z.y, z.w, z.h), (600.0, 0.0, 400.0, EDGE));
        // Completely below.
        let z = zone(Rect::new(300.0, 800.0, 300.0, 300.0), s).unwrap();
        assert_eq!((z.y, z.h), (800.0 - EDGE, EDGE));
        // Completely off the right edge.
        let z = zone(Rect::new(1000.0, 0.0, 500.0, 500.0), s).unwrap();
        assert_eq!((z.x, z.w), (1000.0 - EDGE, EDGE));
        // On screen: itself.
        let z = zone(Rect::new(100.0, 100.0, 50.0, 50.0), s).unwrap();
        assert_eq!(z, Rect::new(100.0, 100.0, 50.0, 50.0));
    }
}
