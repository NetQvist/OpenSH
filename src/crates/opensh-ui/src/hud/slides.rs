//! Slide-out panels: groups with `HorizSlide` / `VertSlide` (`notes/formats/menu-ini/README.md`,
//! "Slide-out panels"). The layout places such a group where it shows when open; closed,
//! it is pushed by the key's value (canvas px; `HorizSlide` + = right, `VertSlide` + = up)
//! so that only a sliver (stock stations column, map tool strips) or nothing (the mods'
//! big instrument panels) stays on screen. Hovering the sliver, or the screen edge in
//! front of a hidden panel, slides it in; leaving it slides it back out, at the layout's
//! `SlidingSpeed` (pixels per second) when the game passes time with [`Slides::tick`],
//! else at once.
//!
//! Pull-out handles ([`pull_out`], bound on the navigation map's pages with
//! [`Slides::bind_pull_outs`]): an invisible `Drag=true` handle whose `Drag=true` sheets lie
//! almost wholly beyond the canvas edge, only a sliver showing. A click on the handle (a
//! press let go without a drag) pulls its group onto the canvas, the next one pushes it
//! back, at the same `SlidingSpeed`; hovering does nothing, and a drag still moves it freely.

use opensh_formats::menu::ItemId;

use crate::state::{Placed, UiState};
use crate::tree::{NodeIndex, Rect, UiTree};

/// Width of the strip at the screen edge that opens a panel slid completely off screen
/// (screen pixels; our choice).
const EDGE: f32 = 6.0;
/// Margin around an open panel before it closes (screen pixels; our choice).
const KEEP: f32 = 4.0;
/// A pull-out's group shows at most this share of its area on the canvas, and each of its
/// sheets less than [`PULL_OUT_SHEET_SHOWN`] of its own (*ours*: OAE's map templates show
/// 1 to 23 %, a tool's grip picture lies wholly on the canvas).
const PULL_OUT_SHOWN: f32 = 0.25;
/// See [`PULL_OUT_SHOWN`].
const PULL_OUT_SHEET_SHOWN: f32 = 0.5;

/// How a group opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlideKind {
    /// While the pointer is over its sliver or the open panel (`HorizSlide`/`VertSlide`).
    Hover,
    /// A click on its handle toggles it (a pull-out handle, [`pull_out`]).
    Click,
}

/// One slide-out group.
#[derive(Debug, Clone)]
pub struct Slide {
    /// The group.
    pub id: ItemId,
    /// Its node.
    pub node: NodeIndex,
    /// Its page.
    pub page: NodeIndex,
    /// Canvas shift when closed (top-down: `(HorizSlide, -VertSlide)`; zero for a
    /// pull-out, which is closed where the layout puts it).
    pub travel: (f32, f32),
    /// Canvas shift when open (zero for a slide-out group; a pull-out's pull onto the
    /// canvas).
    pub pull: (f32, f32),
    /// 0 closed .. 1 open.
    pub open: f32,
    /// Wanted state.
    pub target: bool,
    /// How it opens.
    pub kind: SlideKind,
}

impl Slide {
    /// The group's canvas shift now: between [`Slide::travel`] (closed) and
    /// [`Slide::pull`] (open), eased ([`crate::widgets::ease`]) over the move's time.
    pub fn shift(&self) -> (f32, f32) {
        let k = crate::widgets::ease(self.open);
        (
            self.travel.0 + (self.pull.0 - self.travel.0) * k,
            self.travel.1 + (self.pull.1 - self.travel.1) * k,
        )
    }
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
                        pull: (0.0, 0.0),
                        open: 0.0,
                        target: false,
                        kind: SlideKind::Hover,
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

    /// Adds the pull-out handles of `pages` ([`pull_out`]).
    pub fn bind_pull_outs(&mut self, tree: &UiTree, pages: &[NodeIndex]) {
        for &page in pages {
            for node in tree.subtree(page) {
                if self.list.iter().any(|s| s.node == node) {
                    continue;
                }
                if let Some(pull) = pull_out(tree, node) {
                    self.list.push(Slide {
                        id: tree.layout.items[node].id,
                        node,
                        page,
                        travel: (0.0, 0.0),
                        pull,
                        open: 0.0,
                        target: false,
                        kind: SlideKind::Click,
                    });
                }
            }
        }
    }

    /// A click on `node`: when it is a pull-out's handle, its wanted state flips (true).
    pub fn click(&mut self, node: NodeIndex) -> bool {
        let animated = self.animated;
        let Some(s) = self
            .list
            .iter_mut()
            .find(|s| s.kind == SlideKind::Click && s.node == node)
        else {
            return false;
        };
        s.target = !s.target;
        if !animated {
            s.open = if s.target { 1.0 } else { 0.0 };
        }
        true
    }

    /// Writes the groups' shifts into `state`.
    pub fn apply(&self, state: &mut UiState) {
        for s in &self.list {
            state.set_offset(s.id, Some(s.shift()));
        }
    }

    /// Moves the panels towards their wanted state by `dt` seconds.
    pub fn tick(&mut self, dt: f32) {
        self.animated = true;
        for s in &mut self.list {
            let (dx, dy) = (s.pull.0 - s.travel.0, s.pull.1 - s.travel.1);
            let dist = dx.abs().max(dy.abs()).max(1.0);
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
            if s.kind == SlideKind::Click {
                continue;
            }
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

    /// Closes every slide-out panel of pages not in `pages` (a station change); pull-outs
    /// stay as the player left them.
    pub fn close_others(&mut self, pages: &[NodeIndex]) {
        for s in &mut self.list {
            if s.kind == SlideKind::Hover && !pages.contains(&s.page) {
                s.target = false;
                s.open = 0.0;
            }
        }
    }
}

/// The pull of a pull-out handle onto its canvas, if `node` is one: a `Drag=true` item
/// without a picture of its own whose direct children include `Drag=true` sheets, every one
/// of them showing less than half its area on the canvas, the handle and everything under
/// it showing at most a quarter of theirs (the layout's shape, never its names). The pull
/// is the least move that brings the group onto the canvas on each axis; on an axis where
/// the group is longer than the canvas, the move that brings its far end to the canvas edge
/// (so the handle, which shows at that end, stays on the canvas).
pub fn pull_out(tree: &UiTree, node: NodeIndex) -> Option<(f32, f32)> {
    let items = &tree.layout.items;
    let drags = |i: NodeIndex| {
        items[i]
            .get("Drag")
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("true"))
    };
    let item = &items[node];
    if !drags(node) || item.materials.iter().any(Option::is_some) {
        return None;
    }
    let canvas = tree.canvas(node).rect();
    let shown = |r: Rect| {
        let area = r.w * r.h;
        let on = r.intersect(&canvas).map_or(0.0, |i| i.w * i.h);
        if area > 0.0 { on / area } else { 1.0 }
    };
    let sheets: Vec<Rect> = tree.nodes[node]
        .children
        .iter()
        .filter(|&&c| drags(c) && items[c].materials.iter().any(Option::is_some))
        .filter_map(|&c| tree.nodes[c].rect)
        .collect();
    if sheets.is_empty() || sheets.iter().any(|&r| shown(r) >= PULL_OUT_SHEET_SHOWN) {
        return None;
    }
    let unit = tree
        .subtree(node)
        .into_iter()
        .filter_map(|n| tree.nodes[n].rect)
        .filter(|r| r.w > 0.0 && r.h > 0.0)
        .reduce(|a, b| {
            let (x0, y0) = (a.x.min(b.x), a.y.min(b.y));
            let (x1, y1) = (a.right().max(b.right()), a.bottom().max(b.bottom()));
            Rect::new(x0, y0, x1 - x0, y1 - y0)
        })?;
    if shown(unit) > PULL_OUT_SHOWN {
        return None;
    }
    let fit = |lo: f32, hi: f32, len: f32| {
        if hi - lo <= len {
            if lo < 0.0 {
                -lo
            } else if hi > len {
                len - hi
            } else {
                0.0
            }
        } else if lo > 0.0 {
            -lo
        } else if hi < len {
            len - hi
        } else {
            0.0
        }
    };
    Some((
        fit(unit.x, unit.right(), canvas.w),
        fit(unit.y, unit.bottom(), canvas.h),
    ))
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

/// Where the pointer opens a closed panel: its part on screen, at least `EDGE` deep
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
    use crate::Ui;
    use crate::hud::Hud;
    use crate::placement::Viewport;
    use crate::screens::Input;
    use crate::tree::CanvasPolicy;
    use opensh_formats::menu::MenuLayout;

    /// A navigation map page on the stock canvas: a pull-out (an invisible handle at
    /// x 400..440 whose template shows its lowest 18 px at the top edge), a tool with a grip
    /// picture on the canvas, and a loose sheet off the left edge.
    const MAP: &str = "[Main groups and pages]\r\n1=31;Page navigation map\r\n\r\n\
        [G31 I1]\r\nType=1027\r\nItemID=0x31000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\nName=Page navigation map\r\n\
        [G31 I2]\r\nType=1031\r\nItemID=0x31000100\r\nParentID=0x31000000\r\nPos=400,1200,40,450\r\nName=Handle\r\nMaterials=1\r\nDrag=true\r\n\
        [G31 I3]\r\nType=1030\r\nItemID=0x31000101\r\nParentID=0x31000100\r\nPos=-300,0,340,450\r\nName=Template\r\nDrag=true\r\nMat 0=template.tga\r\n\
        [G31 I4]\r\nType=1031\r\nItemID=0x31000200\r\nParentID=0x31000000\r\nPos=700,768,128,20\r\nName=Tool\r\nMaterials=1\r\nDrag=true\r\n\
        [G31 I5]\r\nType=1030\r\nItemID=0x31000201\r\nParentID=0x31000200\r\nPos=-10,0,140,40\r\nName=Grip\r\nDrag=true\r\nMat 0=wood.tga\r\n\
        [G31 I6]\r\nType=1030\r\nItemID=0x31000202\r\nParentID=0x31000200\r\nPos=0,720,128,738\r\nName=Sheet\r\nDrag=true\r\nMat 0=sheet.tga\r\n\
        [G31 I7]\r\nType=1031\r\nItemID=0x31000300\r\nParentID=0x31000000\r\nPos=-500,600,520,300\r\nName=Loose\r\nDrag=true\r\nMat 0=loose.tga\r\n";

    const HANDLE: ItemId = ItemId(0x3100_0100);

    fn map_ui() -> Ui {
        Ui {
            vfs: opensh_vfs::Vfs::default(),
            tree: UiTree::new(MenuLayout::parse(MAP.as_bytes()), CanvasPolicy::Auto),
            strings: opensh_formats::menu::StringTable::default(),
            own: opensh_formats::menu::StringTable::default(),
            textures: crate::assets::TextureStore::default(),
            fonts: crate::assets::FontStore::default(),
            help: Default::default(),
        }
    }

    /// Only the invisible handle whose template lies almost wholly off the canvas is a
    /// pull-out: not the tool whose grip lies on the canvas, nor a loose sheet. Its pull
    /// brings the template down onto the canvas.
    #[test]
    fn pull_outs_are_found_from_the_layout() {
        let ui = map_ui();
        let tree = &ui.tree;
        let page = tree.node(ItemId(0x3100_0000)).unwrap();
        let handle = tree.node(HANDLE).unwrap();
        assert_eq!(pull_out(tree, handle), Some((0.0, 432.0)));
        for id in [0x3100_0200, 0x3100_0202, 0x3100_0300, 0x3100_0101] {
            assert_eq!(
                pull_out(tree, tree.node(ItemId(id)).unwrap()),
                None,
                "{id:#x}"
            );
        }
        let mut slides = Slides::bind(tree, &[page]);
        assert!(slides.list.is_empty(), "no slide keys on the page");
        slides.bind_pull_outs(tree, &[page]);
        slides.bind_pull_outs(tree, &[page]);
        assert_eq!(slides.list.len(), 1, "bound once");
        let s = &slides.list[0];
        assert_eq!(
            (s.node, s.kind, s.travel, s.pull),
            (handle, SlideKind::Click, (0.0, 0.0), (0.0, 432.0))
        );
    }

    /// A group longer than the canvas on an axis is pulled until its far end (where the
    /// handle shows) meets the canvas edge; one past the side edge comes in by its overhang.
    #[test]
    fn a_long_pull_out_keeps_its_handle_on_the_canvas() {
        const L: &str = "[Main groups and pages]\r\n1=31;Page navigation map\r\n\r\n\
            [G31 I1]\r\nType=1027\r\nItemID=0x31000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\nName=Page navigation map\r\n\
            [G31 I2]\r\nType=1031\r\nItemID=0x31000100\r\nParentID=0x31000000\r\nPos=900,1700,40,950\r\nName=Handle\r\nDrag=true\r\n\
            [G31 I3]\r\nType=1030\r\nItemID=0x31000101\r\nParentID=0x31000100\r\nPos=0,0,300,950\r\nName=Template\r\nDrag=true\r\nMat 0=t.tga\r\n";
        let tree = UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto);
        // x 900..1200 on a 1024 canvas: 176 left; y -932..18, 950 tall: bottom to 768.
        assert_eq!(
            pull_out(&tree, tree.node(HANDLE).unwrap()),
            Some((-176.0, 750.0))
        );
    }

    /// A click (no drag) on the handle pulls the group to its open place and the next pushes
    /// it back, at the layout's sliding speed once the game passes time; hovering does
    /// nothing, and a drag moves the group without toggling it.
    #[test]
    fn a_click_on_a_handle_toggles_its_pull_out() {
        let mut ui = map_ui();
        let handle = ui.tree.node(HANDLE).unwrap();
        let mut hud = Hud::new(&ui);
        let model = super::super::HudModel {
            station: super::super::Station::NavigationMap,
            ..Default::default()
        };
        hud.update(&ui, model);
        let view = Viewport::new(1024, 768);
        hud.draw(&mut ui, view);
        let click = |hud: &mut Hud, ui: &mut Ui, x: f32, y: f32| {
            hud.handle(ui, &Input::PointerDown { x, y });
            hud.handle(ui, &Input::PointerUp { x, y });
            hud.draw(ui, view);
        };
        hud.handle(&ui, &Input::PointerMoved { x: 420.0, y: 8.0 });
        assert_eq!(hud.state.offset(HANDLE), None, "hover: stays");
        click(&mut hud, &mut ui, 420.0, 8.0);
        assert_eq!(
            hud.state.offset(HANDLE),
            Some((0.0, 432.0)),
            "pulled in at once"
        );
        assert_eq!(hud.state.node_offset(handle), None, "not dragged");
        // The handle now shows 432 px lower; at 216 px/s the way back takes two seconds.
        hud.slides.speed = 216.0;
        hud.tick(0.0);
        click(&mut hud, &mut ui, 420.0, 440.0);
        hud.tick(1.0);
        assert_eq!(hud.state.offset(HANDLE), Some((0.0, 216.0)), "half way");
        hud.tick(1.5);
        assert_eq!(hud.state.offset(HANDLE), None, "back at the layout's place");
        hud.draw(&mut ui, view);
        // A drag moves it without a toggle.
        hud.handle(&ui, &Input::PointerDown { x: 420.0, y: 8.0 });
        hud.handle(&ui, &Input::PointerMoved { x: 420.0, y: 60.0 });
        hud.handle(&ui, &Input::PointerUp { x: 420.0, y: 60.0 });
        assert_eq!(hud.state.node_offset(handle), Some((0.0, 52.0)));
        assert!(!hud.slides.list[0].target, "a drag is no click");
    }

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
