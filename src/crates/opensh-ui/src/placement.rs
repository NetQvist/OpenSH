//! Canvas → screen mapping for modern displays.
//!
//! The layout data is absolute pixels on one canvas per layout (read from its full-screen
//! items, `tree::layout_canvas`: 1024x768 stock, 1920x1080 in the mod packs, any size
//! allowed) with no anchors. OpenSH places it on any screen from 4:3 to 21:9:
//!
//! - **Uniform scale** `s = min(screen_h / canvas_h, screen_w / canvas_w)`; nothing is
//!   stretched non-uniformly. On screens wider than the canvas this is the height ratio.
//! - **Screen pages** (all but [`HUD_PAGES`]: menus, TDC, periscopes, crew screens) are
//!   centred as a whole at their canvas aspect; when the page has its own full-canvas
//!   backdrop ([`has_backdrop`]) the bars left and right (or above and below) are filled
//!   with a darkened continuation of its edges (`raster::extend_edges`).
//! - **HUD pages** ([`HUD_PAGES`], OpenSH data: the in-game HUD and camera overlays) are
//!   split into their top-level pieces (direct children of the page); each piece gets an
//!   [`Anchor`] from where it sits on the canvas and keeps its scaled distance to that
//!   screen edge or corner. Descendants move with their top-level piece. The HUD scale
//!   ([`Viewport::ui_scale`]) multiplies `s` for HUD pages; each piece then grows from its
//!   anchor up to the size that still fits the window and is moved back onto the screen
//!   where it would leave it (see "Interface scale" below).
//! - **Menu scale** ([`Viewport::menu_scale`]) multiplies `s` for screen pages, at most 1:
//!   a screen page already fills the window along one axis, so it never grows past it, and
//!   it stays centred.
//!
//! Anchor rule (derived from position; per-screen overrides may replace it): per axis, a
//! piece at least 60 % of the canvas size is centred; otherwise a piece that reaches a
//! canvas edge (within 1 % of the canvas size, or beyond it) is anchored to that edge, and
//! every other piece moves with the centred canvas. A group nested in a piece that reaches
//! an edge its piece does not reach gets that edge on that axis (the other axis follows its
//! piece). Fitted to the observer's side-by-side screenshot with GWX (2026-12-12) at about
//! 2576 px wide: the bottom strip (log, dials, time box) and the station title sit at the
//! centred canvas's offset, the stations column at the left edge, and the chart tabs
//! nested in the log group and the chronometer at the right edge.
//!
//! Interface scale (ours): at HUD scale `k` the page scale is `s = fit · k`. Each anchored
//! piece (top-level piece, or nested group with an edge of its own) takes `min(s, cap)`,
//! where `cap` is the scale at which its extent just fits the window (never below `fit`,
//! so the data's look at 100 % is unchanged), a nested group at most its piece's. Its
//! extent is the union of its own and its descendants' rectangles on the canvas, without
//! nested pieces and without rectangles covering 90 % of the canvas both ways (a modal
//! dialog's click-capture layer: the dialog counts). It keeps its anchor point (screen
//! edge, corner or centre) and its scaled distance to it; where its extent would then
//! leave the window it is moved back by the overrun. Draw and
//! hit tests use the same per-piece mapping ([`PagePlacement::screen_rect`],
//! [`PagePlacement::canvas_point`], [`PagePlacement::scale_of`]).

use std::collections::HashMap;

use opensh_formats::menu::{ItemId, ItemKind};

use crate::tree::{Canvas, NodeIndex, Rect, UiTree};

/// The output surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    /// Width in pixels.
    pub width: f32,
    /// Height in pixels.
    pub height: f32,
    /// HUD scale for HUD pages (1.0 = the data's look: the canvas fills the window like
    /// a screen page; `[Interface] HudScale`).
    pub ui_scale: f32,
    /// Menu scale for screen pages (1.0 = the data's look, the page filling the window
    /// along one axis; at most 1 takes effect, `[Interface] MenuScale`).
    pub menu_scale: f32,
}

impl Viewport {
    /// A viewport with HUD and menu scale 1.
    pub fn new(width: u32, height: u32) -> Viewport {
        Viewport {
            width: width as f32,
            height: height as f32,
            ui_scale: 1.0,
            menu_scale: 1.0,
        }
    }
}

/// The mapping of one anchored HUD piece: `screen = (x, y) + canvas · scale`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Piece {
    scale: f32,
    x: f32,
    y: f32,
}

impl Piece {
    /// Places a piece anchored `anchor` whose extent on the canvas is `extent`
    /// ([`extent_on_canvas`]), at the page scale or its enclosing piece's, `limit` (module
    /// docs, "Interface scale").
    fn new(
        extent: Option<Rect>,
        anchor: Anchor,
        (canvas, viewport, fit): (Canvas, Viewport, f32),
        limit: f32,
    ) -> Piece {
        let cap = extent.map_or(f32::INFINITY, |e| {
            (viewport.width / e.w.max(1.0)).min(viewport.height / e.h.max(1.0))
        });
        let s = limit.min(cap.max(fit));
        let origin = |a: Align, total: f32, screen: f32| match a {
            Align::Start => 0.0,
            Align::Center => (screen - total * s) * 0.5,
            Align::End => screen - total * s,
        };
        let mut x = origin(anchor.x, canvas.width, viewport.width);
        let mut y = origin(anchor.y, canvas.height, viewport.height);
        if let Some(e) = extent {
            x += back_inside(x + e.x * s, e.w * s, viewport.width);
            y += back_inside(y + e.y * s, e.h * s, viewport.height);
        }
        Piece { scale: s, x, y }
    }

    fn place(&self, r: &Rect) -> Rect {
        let s = self.scale;
        Rect::new(self.x + r.x * s, self.y + r.y * s, r.w * s, r.h * s)
    }

    fn back(&self, x: f32, y: f32) -> (f32, f32) {
        let s = self.scale.max(1e-6);
        ((x - self.x) / s, (y - self.y) / s)
    }
}

/// The move that brings a span `start..start + size` back inside `0..total` (none when it
/// is inside to a hundredth of a pixel, or larger than `total`).
fn back_inside(start: f32, size: f32, total: f32) -> f32 {
    const SLACK: f32 = 0.01;
    if size > total + SLACK {
        0.0
    } else if start < -SLACK {
        -start
    } else if start + size > total + SLACK {
        total - start - size
    } else {
        0.0
    }
}

/// True if `r` covers 90 % of the canvas both ways (a modal pop-up's layer).
fn covers_canvas(r: &Rect, canvas: Canvas) -> bool {
    r.w >= 0.9 * canvas.width && r.h >= 0.9 * canvas.height
}

/// The extent of a piece that has to fit the window: the union of its own and its
/// descendants' rectangles, each cut to the canvas (a slide-out panel's hidden part does
/// not count), without rectangles that cover the canvas (a dialog's click-capture layer)
/// and without nested pieces of their own (`anchored`, which keep their own extent).
fn extent_on_canvas(
    tree: &UiTree,
    node: NodeIndex,
    canvas: Canvas,
    anchored: &HashMap<NodeIndex, Anchor>,
) -> Option<Rect> {
    let whole = Rect::new(0.0, 0.0, canvas.width, canvas.height);
    let mut out: Option<Rect> = None;
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        if n != node && anchored.contains_key(&n) {
            continue;
        }
        if let Some(r) = tree.nodes[n].rect
            && !covers_canvas(&r, canvas)
            && let Some(c) = r.intersect(&whole)
        {
            out = Some(out.map_or(c, |o| union(&o, &c)));
        }
        stack.extend(tree.nodes[n].children.iter().copied());
    }
    out
}

/// The smallest rectangle holding `a` and `b`.
fn union(a: &Rect, b: &Rect) -> Rect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    Rect::new(
        x,
        y,
        a.right().max(b.right()) - x,
        a.bottom().max(b.bottom()) - y,
    )
}

/// Where a piece is attached, per axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Align {
    /// Left or top edge.
    Start,
    /// Screen centre.
    Center,
    /// Right or bottom edge.
    End,
}

/// A screen anchor: horizontal and vertical attachment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Anchor {
    /// Horizontal.
    pub x: Align,
    /// Vertical.
    pub y: Align,
}

impl Anchor {
    /// The centre anchor (whole-page placement).
    pub const CENTER: Anchor = Anchor {
        x: Align::Center,
        y: Align::Center,
    };

    /// The anchor our rule derives for a piece at `rect` on `canvas` (module docs).
    pub fn derive(rect: &Rect, canvas: Canvas) -> Anchor {
        fn axis(start: f32, size: f32, total: f32) -> Align {
            if size >= 0.6 * total {
                return Align::Center;
            }
            edge(start, size, total).unwrap_or(Align::Center)
        }
        Anchor {
            x: axis(rect.x, rect.w, canvas.width),
            y: axis(rect.y, rect.h, canvas.height),
        }
    }
}

/// The canvas edge a span `start..start + size` reaches on an axis of `total` (within 1 %
/// of `total`, or beyond it); `None` for neither or both.
fn edge(start: f32, size: f32, total: f32) -> Option<Align> {
    let margin = 0.01 * total;
    let starts = start <= margin;
    let ends = start + size >= total - margin;
    match (starts, ends) {
        (true, false) => Some(Align::Start),
        (false, true) => Some(Align::End),
        _ => None,
    }
}

/// The anchor of a group nested in a piece anchored `parent`: per axis, the edge the group
/// reaches when the piece is not already attached to it and the group is small, else the
/// piece's.
fn nested_anchor(rect: &Rect, canvas: Canvas, parent: Anchor) -> Anchor {
    let axis = |start: f32, size: f32, total: f32, inherited: Align| {
        if size >= 0.6 * total {
            return inherited;
        }
        edge(start, size, total).unwrap_or(inherited)
    };
    Anchor {
        x: axis(rect.x, rect.w, canvas.width, parent.x),
        y: axis(rect.y, rect.h, canvas.height, parent.y),
    }
}

/// How a page is placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageMode {
    /// Full-screen page, centred whole.
    Screen,
    /// Overlay page, pieces anchored to screen edges.
    Hud,
}

/// Pages placed as HUD overlays (anchored pieces), by listed name without the `Page`
/// prefix. Everything else is a screen page, centred whole. This is OpenSH layout data
/// (the anchoring of each element is data in OpenSH), not from the
/// game's files: the always-present in-game HUD and the camera/console overlays.
pub const HUD_PAGES: &[&str] = &[
    "layout",
    "console",
    "event camera",
    "gui event camera",
    "gui replay",
    "interior",
    "exterior",
    "effects",
];

impl PageMode {
    /// [`PageMode::Hud`] for the pages in [`HUD_PAGES`], else [`PageMode::Screen`].
    pub fn for_page(tree: &UiTree, page: NodeIndex) -> PageMode {
        let id = tree.layout.items[page].id.page();
        let hud = tree
            .layout
            .pages
            .iter()
            .filter(|p| p.page == id)
            .any(|p| HUD_PAGES.contains(&normalise_page_name(&p.name).as_str()));
        if hud { PageMode::Hud } else { PageMode::Screen }
    }
}

/// Lower case, `_` as blank, without a leading `page`, single blanks.
pub fn normalise_page_name(name: &str) -> String {
    let s = name.trim().to_ascii_lowercase().replace('_', " ");
    let s = s.strip_prefix("page").unwrap_or(&s);
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// True if a bitmap directly under the page covers 90 % of its canvas in both directions:
/// the page brings its own backdrop, so the areas beside it are filled with a continuation
/// of its edges. (Full-canvas bitmaps inside groups are click-capture layers of modal
/// pop-ups, not backdrops.)
pub fn has_backdrop(tree: &UiTree, page: NodeIndex) -> bool {
    backdrop(tree, page).is_some()
}

/// The backdrop item of a page (see [`has_backdrop`]); the last one in file order, i.e.
/// the one drawn first.
pub fn backdrop(tree: &UiTree, page: NodeIndex) -> Option<NodeIndex> {
    let canvas = tree.canvas(page);
    tree.nodes[page].children.iter().rev().copied().find(|&i| {
        let item = &tree.layout.items[i];
        let bitmap = matches!(
            item.kind,
            ItemKind::StaticBitmap | ItemKind::BitmapArray | ItemKind::Movie
        ) && item.materials.iter().any(Option::is_some);
        bitmap
            && tree.nodes[i].rect.is_some_and(|r| {
                r.w >= 0.9 * canvas.width
                    && r.h >= 0.9 * canvas.height
                    && r.x <= 0.05 * canvas.width
                    && r.y <= 0.05 * canvas.height
            })
    })
}

/// The mapping of one page onto the viewport.
#[derive(Debug, Clone)]
pub struct PagePlacement {
    /// The page's root node.
    pub page: NodeIndex,
    /// Its canvas.
    pub canvas: Canvas,
    /// Screen or HUD.
    pub mode: PageMode,
    /// Canvas pixels → screen pixels.
    pub scale: f32,
    /// Screen rectangle of the whole canvas when centred.
    pub content: Rect,
    /// Anchor per top-level piece (HUD pages; empty for screen pages).
    anchors: HashMap<NodeIndex, Anchor>,
    /// Scale and offset per anchored node (the same keys as `anchors`).
    pieces: HashMap<NodeIndex, Piece>,
    viewport: Viewport,
    /// Set for a corner overlay ([`PagePlacement::in_corner_of`]): the page's top-left on
    /// the screen; positions are then `origin + pos * scale` on both axes.
    origin: Option<(f32, f32)>,
}

impl PagePlacement {
    /// Places `page` on `viewport`; `overrides` replace derived anchors of top-level
    /// pieces by item id.
    pub fn new(
        tree: &UiTree,
        page: NodeIndex,
        viewport: Viewport,
        overrides: &HashMap<ItemId, Anchor>,
    ) -> PagePlacement {
        Self::with_mode(
            tree,
            page,
            viewport,
            overrides,
            PageMode::for_page(tree, page),
        )
    }

    /// Like [`PagePlacement::new`] with a given mode (e.g. a menu page drawn over a
    /// full-screen background page follows that page's centred placement).
    pub fn with_mode(
        tree: &UiTree,
        page: NodeIndex,
        viewport: Viewport,
        overrides: &HashMap<ItemId, Anchor>,
        mode: PageMode,
    ) -> PagePlacement {
        let canvas = tree.canvas(page);
        let fit = (viewport.height / canvas.height).min(viewport.width / canvas.width);
        let scale = match mode {
            // Never past the window, which the page already fills along one axis.
            PageMode::Screen => fit * viewport.menu_scale.clamp(0.1, 1.0),
            PageMode::Hud => fit * viewport.ui_scale.max(0.1),
        };
        let content = Rect::new(
            (viewport.width - canvas.width * scale) * 0.5,
            (viewport.height - canvas.height * scale) * 0.5,
            canvas.width * scale,
            canvas.height * scale,
        );
        let mut anchors = HashMap::new();
        // Anchored nodes, each after the piece it is nested in (`None`: top level).
        let mut order: Vec<(NodeIndex, Option<NodeIndex>)> = Vec::new();
        if mode == PageMode::Hud {
            for &child in &tree.nodes[page].children {
                let id = tree.layout.items[child].id;
                let anchor = overrides.get(&id).copied().or_else(|| {
                    let rect = piece_rect(tree, child)?;
                    Some(Anchor::derive(&rect, canvas))
                });
                if let Some(a) = anchor {
                    anchors.insert(child, a);
                    order.push((child, None));
                    // Nested groups reaching an edge of their own (GWX chart tabs).
                    let mut stack: Vec<(NodeIndex, Anchor, NodeIndex)> = tree.nodes[child]
                        .children
                        .iter()
                        .map(|&c| (c, a, child))
                        .collect();
                    while let Some((n, parent, piece)) = stack.pop() {
                        let (mut own, mut own_piece) = (parent, piece);
                        if tree.layout.items[n].kind == ItemKind::Group
                            && let Some(r) = tree.nodes[n].rect
                        {
                            own = nested_anchor(&r, canvas, parent);
                            if own != parent {
                                anchors.insert(n, own);
                                order.push((n, Some(piece)));
                                own_piece = n;
                            }
                        }
                        stack.extend(tree.nodes[n].children.iter().map(|&c| (c, own, own_piece)));
                    }
                }
            }
        }
        let mut pieces: HashMap<NodeIndex, Piece> = HashMap::new();
        for (node, nested_in) in order {
            let limit = nested_in
                .and_then(|p| pieces.get(&p))
                .map_or(scale, |p| p.scale);
            let extent = extent_on_canvas(tree, node, canvas, &anchors);
            let piece = Piece::new(extent, anchors[&node], (canvas, viewport, fit), limit);
            pieces.insert(node, piece);
        }
        PagePlacement {
            page,
            canvas,
            mode,
            scale,
            content,
            anchors,
            pieces,
            viewport,
            origin: None,
        }
    }

    /// Places a screen page whose canvas is smaller than `stage`'s (a strip or caption page
    /// stacked over a larger page and put on the stock 1024x768 canvas by the layout's
    /// stock-page list, `UiTree::recentre_stock_pages`, while the page below is
    /// 1920x1080): at the stage's scale, in the stage's bottom-left corner, where the
    /// layout canvas puts it too. Ours; observed: the main menu's text line then lies on
    /// the paper strip of the mods' backgrounds, whose right end is the line's x.
    pub fn in_corner_of(tree: &UiTree, page: NodeIndex, stage: &PagePlacement) -> PagePlacement {
        let canvas = tree.canvas(page);
        let scale = stage.scale;
        let (w, h) = (canvas.width * scale, canvas.height * scale);
        let content = Rect::new(stage.content.x, stage.content.bottom() - h, w, h);
        PagePlacement {
            page,
            canvas,
            mode: PageMode::Screen,
            scale,
            content,
            anchors: HashMap::new(),
            pieces: HashMap::new(),
            viewport: stage.viewport,
            origin: Some((content.x, content.y)),
        }
    }

    /// The anchor that moves `node` (its nearest anchored group's, else its top-level
    /// piece's), centre for screen pages.
    pub fn anchor_of(&self, tree: &UiTree, node: NodeIndex) -> Anchor {
        self.anchored(tree, node)
            .and_then(|n| self.anchors.get(&n).copied())
            .unwrap_or(Anchor::CENTER)
    }

    /// The nearest anchored node at or above `node` (below the page).
    fn anchored(&self, tree: &UiTree, node: NodeIndex) -> Option<NodeIndex> {
        let mut cur = node;
        while let Some(p) = tree.nodes[cur].parent {
            if self.anchors.contains_key(&cur) {
                return Some(cur);
            }
            if p == self.page {
                return None;
            }
            cur = p;
        }
        None
    }

    /// The mapping of the piece that moves `node` (HUD pages; `None` for screen pages and
    /// corner overlays).
    fn piece_of(&self, tree: &UiTree, node: NodeIndex) -> Option<&Piece> {
        if self.origin.is_some() {
            return None;
        }
        self.anchored(tree, node).and_then(|n| self.pieces.get(&n))
    }

    /// Maps a canvas rectangle of `node` to the screen: through its piece on HUD pages
    /// (the HUD scale's per-piece size and move), else [`PagePlacement::to_screen`] with
    /// its anchor. Draws and hit tests use this.
    pub fn screen_rect(&self, tree: &UiTree, node: NodeIndex, rect: &Rect) -> Rect {
        match self.piece_of(tree, node) {
            Some(p) => p.place(rect),
            None => self.to_screen(rect, self.anchor_of(tree, node)),
        }
    }

    /// Maps a screen point back to canvas pixels of `node` (the inverse of
    /// [`PagePlacement::screen_rect`]).
    pub fn canvas_point(&self, tree: &UiTree, node: NodeIndex, x: f32, y: f32) -> (f32, f32) {
        match self.piece_of(tree, node) {
            Some(p) => p.back(x, y),
            None => self.to_canvas(x, y, self.anchor_of(tree, node)),
        }
    }

    /// Screen pixels per canvas pixel for `node`: its piece's scale on HUD pages (a large
    /// piece stops growing at the window), else the page's.
    pub fn scale_of(&self, tree: &UiTree, node: NodeIndex) -> f32 {
        self.piece_of(tree, node).map_or(self.scale, |p| p.scale)
    }

    /// Maps a screen point back to canvas pixels of a node moved by `anchor` at the page
    /// scale (the inverse of [`PagePlacement::to_screen`]; per node, with the HUD scale's
    /// per-piece mapping: [`PagePlacement::canvas_point`]).
    pub fn to_canvas(&self, x: f32, y: f32, anchor: Anchor) -> (f32, f32) {
        let s = self.scale.max(1e-6);
        if let Some((ox, oy)) = self.origin {
            return ((x - ox) / s, (y - oy) / s);
        }
        let back = |p: f32, total: f32, screen: f32, a: Align| match a {
            Align::Start => p / s,
            Align::End => total - (screen - p) / s,
            Align::Center => (p - (screen - total * s) * 0.5) / s,
        };
        (
            back(x, self.canvas.width, self.viewport.width, anchor.x),
            back(y, self.canvas.height, self.viewport.height, anchor.y),
        )
    }

    /// Maps a canvas rectangle moved by `anchor` to the screen at the page scale (per node,
    /// with the HUD scale's per-piece mapping: [`PagePlacement::screen_rect`]).
    pub fn to_screen(&self, rect: &Rect, anchor: Anchor) -> Rect {
        let s = self.scale;
        if let Some((ox, oy)) = self.origin {
            return Rect::new(ox + rect.x * s, oy + rect.y * s, rect.w * s, rect.h * s);
        }
        let place = |pos: f32, total: f32, screen: f32, a: Align| match a {
            Align::Start => pos * s,
            Align::End => screen - (total - pos) * s,
            Align::Center => (screen - total * s) * 0.5 + pos * s,
        };
        Rect::new(
            place(rect.x, self.canvas.width, self.viewport.width, anchor.x),
            place(rect.y, self.canvas.height, self.viewport.height, anchor.y),
            rect.w * s,
            rect.h * s,
        )
    }
}

/// Pointer travel that turns a press into a drag, in layout pixels: more than 4 across or
/// more than 3 down or up from the press point (*reference*; checked per axis).
pub const DRAG_START: (f32, f32) = (4.0, 3.0);

/// The shared drag rule of every press in the interface (HUD pieces, crew pictures, the
/// maps): true once the pointer has moved `(dx, dy)` screen pixels from the press point
/// on a page drawn at `scale` screen pixels per layout pixel
/// ([`PagePlacement::scale`], the UI scale included) beyond [`DRAG_START`]. A press that
/// stays inside is a click.
pub fn drag_started(dx: f32, dy: f32, scale: f32) -> bool {
    let s = scale.max(1e-3);
    (dx / s).abs() > DRAG_START.0 || (dy / s).abs() > DRAG_START.1
}

/// The bounding box of a top-level piece: its own rect, or the union of its descendants'
/// rects when it has none (groups always have one in the data).
fn piece_rect(tree: &UiTree, node: NodeIndex) -> Option<Rect> {
    if let Some(r) = tree.nodes[node].rect {
        return Some(r);
    }
    tree.subtree(node)
        .into_iter()
        .filter_map(|i| tree.nodes[i].rect)
        .reduce(|a, b| union(&a, &b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::CanvasPolicy;
    use opensh_formats::menu::MenuLayout;

    const HUD: &str = "[Main groups and pages]\r\n1=0A;Page layout\r\n2=0B;Page main\r\n\
        [G0A I1]\r\nType=1027\r\nItemID=0xA000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G0A I2]\r\nType=1030\r\nItemID=0xA000001\r\nParentID=0xA000000\r\nPos=0,768,100,50\r\nMat 0=a.tga\r\n\
        [G0A I3]\r\nType=1030\r\nItemID=0xA000002\r\nParentID=0xA000000\r\nPos=924,50,100,50\r\nMat 0=a.tga\r\n\
        [G0A I4]\r\nType=1030\r\nItemID=0xA000003\r\nParentID=0xA000000\r\nPos=0,100,1024,100\r\nMat 0=a.tga\r\n\
        [G0B I1]\r\nType=1027\r\nItemID=0xB000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G0B I2]\r\nType=1030\r\nItemID=0xB000001\r\nParentID=0xB000000\r\nPos=0,768,1024,768\r\nMat 0=a.tga\r\n";

    #[test]
    fn hud_pieces_stick_to_edges() {
        let t = UiTree::new(MenuLayout::parse(HUD.as_bytes()), CanvasPolicy::Auto);
        let page = t.page_node(0x0A).unwrap();
        // 21:9 at 1080 lines: scale 1080/768.
        let p = PagePlacement::new(&t, page, Viewport::new(2520, 1080), &HashMap::new());
        assert_eq!(p.mode, PageMode::Hud);
        let s = 1080.0 / 768.0;
        let tl = t.node(ItemId(0x0A00_0001)).unwrap();
        let a = p.anchor_of(&t, tl);
        assert_eq!((a.x, a.y), (Align::Start, Align::Start));
        let r = p.to_screen(&t.nodes[tl].rect.unwrap(), a);
        assert_eq!((r.x, r.y), (0.0, 0.0));
        let br = t.node(ItemId(0x0A00_0002)).unwrap();
        let a = p.anchor_of(&t, br);
        assert_eq!((a.x, a.y), (Align::End, Align::End));
        let r = p.to_screen(&t.nodes[br].rect.unwrap(), a);
        assert!((r.right() - 2520.0).abs() < 1e-3 && (r.bottom() - 1080.0).abs() < 1e-3);
        assert!((r.w - 100.0 * s).abs() < 1e-3);
        let strip = t.node(ItemId(0x0A00_0003)).unwrap();
        assert_eq!(p.anchor_of(&t, strip).x, Align::Center);
    }

    /// A strip off both edges moves with the centred canvas; a group nested in it that
    /// reaches the right edge sticks to that edge, its items with it.
    #[test]
    fn inner_pieces_centre_and_nested_edge_groups_stick() {
        const STRIP: &str = "[Main groups and pages]\r\n1=0A;Page layout\r\n\
            [G0A I1]\r\nType=1027\r\nItemID=0xA000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
            [G0A I2]\r\nType=1026\r\nItemID=0xA000001\r\nParentID=0xA000000\r\nPos=300,130,500,130\r\n\
            [G0A I3]\r\nType=1026\r\nItemID=0xA000002\r\nParentID=0xA000001\r\nPos=700,40,30,40\r\n\
            [G0A I4]\r\nType=1030\r\nItemID=0xA000003\r\nParentID=0xA000002\r\nPos=0,0,20,20\r\nMat 0=a.tga\r\n\
            [G0A I5]\r\nType=1030\r\nItemID=0xA000004\r\nParentID=0xA000001\r\nPos=10,0,100,100\r\nMat 0=a.tga\r\n\
            [G0A I6]\r\nType=1026\r\nItemID=0xA000005\r\nParentID=0xA000000\r\nPos=700,500,320,100\r\n";
        let t = UiTree::new(MenuLayout::parse(STRIP.as_bytes()), CanvasPolicy::Auto);
        let page = t.page_node(0x0A).unwrap();
        let p = PagePlacement::new(&t, page, Viewport::new(2560, 768), &HashMap::new());
        let at = |id: u32| t.node(ItemId(id)).unwrap();
        // The strip (300..800, bottom; children are parent-relative): centred, at the bottom.
        let a = p.anchor_of(&t, at(0x0A00_0004));
        assert_eq!((a.x, a.y), (Align::Center, Align::End));
        let r = p.to_screen(&t.nodes[at(0x0A00_0004)].rect.unwrap(), a);
        assert!((r.x - (768.0 + 310.0)).abs() < 1e-3, "{r:?}");
        // Its nested group (canvas 1000..1030) reaches the right edge: right, still at the bottom.
        let a = p.anchor_of(&t, at(0x0A00_0003));
        assert_eq!((a.x, a.y), (Align::End, Align::End));
        let r = p.to_screen(&t.nodes[at(0x0A00_0003)].rect.unwrap(), a);
        assert!((r.x - (2560.0 - 24.0)).abs() < 1e-3, "{r:?}");
        // A piece 4 px short of the right edge counts as touching it.
        let a = p.anchor_of(&t, at(0x0A00_0005));
        assert_eq!(a.x, Align::End);
    }

    #[test]
    fn drags_start_beyond_four_across_or_three_down_in_layout_pixels() {
        // UI scale 1 on a stock layout at 768 lines: one screen pixel per layout pixel.
        let t = UiTree::new(MenuLayout::parse(HUD.as_bytes()), CanvasPolicy::Auto);
        let page = t.page_node(0x0A).unwrap();
        let s1 = PagePlacement::new(&t, page, Viewport::new(1024, 768), &HashMap::new()).scale;
        assert!((s1 - 1.0).abs() < 1e-6);
        assert!(!drag_started(4.0, 0.0, s1), "4 across is a click");
        assert!(drag_started(4.5, 0.0, s1));
        assert!(!drag_started(0.0, -3.0, s1), "3 up is a click");
        assert!(drag_started(0.0, -3.5, s1));
        assert!(
            !drag_started(4.0, 3.0, s1),
            "per axis, not the distance (5)"
        );
        // UI scale 2: the same hand travel in layout pixels is twice the screen pixels.
        let vp = Viewport {
            ui_scale: 2.0,
            ..Viewport::new(1024, 768)
        };
        let s2 = PagePlacement::new(&t, page, vp, &HashMap::new()).scale;
        assert!((s2 - 2.0).abs() < 1e-6);
        assert!(!drag_started(8.0, 6.0, s2));
        assert!(drag_started(8.5, 0.0, s2));
        assert!(drag_started(-1.0, 6.5, s2));
    }

    /// A HUD page for the interface scale: a 1024 x 768 canvas (from `main`) with a small
    /// group at the left edge and the middle height holding a button, a tall menu in the
    /// middle (600 high), a strip across the canvas, a full-canvas layer holding a
    /// 300 x 200 dialog with its capture layer, a piece in the bottom-right corner, and a
    /// small group in the middle with a picture far right of its box.
    const SCALED: &str = "[Main groups and pages]\r\n1=0A;Page layout\r\n2=0B;Page main\r\n\
        [G0A I1]\r\nType=1027\r\nItemID=0xA000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G0A I2]\r\nType=1026\r\nItemID=0xA000001\r\nParentID=0xA000000\r\nPos=10,468,200,40\r\n\
        [G0A I3]\r\nType=1032\r\nItemID=0xA000002\r\nParentID=0xA000001\r\nPos=20,-10,50,20\r\n\
        [G0A I4]\r\nType=1026\r\nItemID=0xA000003\r\nParentID=0xA000000\r\nPos=300,746,400,600\r\n\
        [G0A I5]\r\nType=1026\r\nItemID=0xA000004\r\nParentID=0xA000000\r\nPos=0,100,1024,100\r\n\
        [G0A I6]\r\nType=1026\r\nItemID=0xA000005\r\nParentID=0xA000000\r\nPos=0,768,1024,768\r\n\
        [G0A I7]\r\nType=1026\r\nItemID=0xA000006\r\nParentID=0xA000005\r\nPos=362,-284,300,200\r\n\
        [G0A I8]\r\nType=1030\r\nItemID=0xA000007\r\nParentID=0xA000005\r\nPos=0,0,1024,768\r\nMat 0=a.tga\r\n\
        [G0A I9]\r\nType=1026\r\nItemID=0xA000008\r\nParentID=0xA000000\r\nPos=924,50,100,50\r\n\
        [G0A I10]\r\nType=1026\r\nItemID=0xA000009\r\nParentID=0xA000000\r\nPos=600,400,100,40\r\n\
        [G0A I11]\r\nType=1030\r\nItemID=0xA00000A\r\nParentID=0xA000009\r\nPos=300,0,100,40\r\nMat 0=a.tga\r\n\
        [G0B I1]\r\nType=1027\r\nItemID=0xB000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G0B I2]\r\nType=1030\r\nItemID=0xB000001\r\nParentID=0xB000000\r\nPos=0,768,1024,768\r\nMat 0=a.tga\r\n";

    fn scaled_tree() -> (UiTree, NodeIndex) {
        let t = UiTree::new(MenuLayout::parse(SCALED.as_bytes()), CanvasPolicy::Auto);
        let page = t.page_node(0x0A).unwrap();
        (t, page)
    }

    fn hud_scale(k: f32) -> Viewport {
        Viewport {
            ui_scale: k,
            ..Viewport::new(1024, 768)
        }
    }

    fn close(a: Rect, b: Rect) -> bool {
        [(a.x, b.x), (a.y, b.y), (a.w, b.w), (a.h, b.h)]
            .iter()
            .all(|(p, q)| (p - q).abs() < 1e-3)
    }

    /// At HUD scale 150 % a piece keeps 1.5 times its distance to its anchor (the left
    /// edge, the middle height) at 1.5 times its size, and the draw's placed rectangle is
    /// where the hit test finds its button.
    #[test]
    fn hud_scale_moves_a_piece_from_its_anchor_and_hits_follow() {
        let (t, page) = scaled_tree();
        let p = PagePlacement::new(&t, page, hud_scale(1.5), &HashMap::new());
        assert!((p.scale - 1.5).abs() < 1e-6);
        let g = t.node(ItemId(0x0A00_0001)).unwrap();
        let canvas = t.nodes[g].rect.unwrap();
        assert_eq!((canvas.x, canvas.y), (10.0, 300.0));
        let a = p.anchor_of(&t, g);
        assert_eq!((a.x, a.y), (Align::Start, Align::Center));
        let r = p.screen_rect(&t, g, &canvas);
        // 10 from the left edge, 84 above the middle (384), 200 x 40: all times 1.5.
        assert!(
            close(r, Rect::new(15.0, 384.0 - 126.0, 300.0, 60.0)),
            "{r:?}"
        );
        let button = t.node(ItemId(0x0A00_0002)).unwrap();
        let br = t.nodes[button].rect.unwrap();
        let on_screen = p.screen_rect(&t, button, &br);
        assert!((p.scale_of(&t, button) - 1.5).abs() < 1e-6);
        // The inverse gives the canvas point back.
        let (cx, cy) = p.canvas_point(
            &t,
            button,
            on_screen.x + on_screen.w * 0.5,
            on_screen.y + on_screen.h * 0.5,
        );
        assert!((cx - (br.x + br.w * 0.5)).abs() < 1e-3 && (cy - (br.y + br.h * 0.5)).abs() < 1e-3);
        // The draw places the button there, and a click there hits it.
        let mut ui = crate::Ui {
            vfs: opensh_vfs::Vfs::default(),
            tree: t,
            strings: opensh_formats::menu::StringTable::default(),
            own: opensh_formats::menu::StringTable::default(),
            textures: crate::assets::TextureStore::default(),
            fonts: crate::assets::FontStore::default(),
            help: Default::default(),
        };
        let state = crate::state::UiState::default();
        let list = ui.draw(&[page], hud_scale(1.5), &state, &HashMap::new());
        let placed = list.placed.iter().find(|q| q.node == button).unwrap();
        assert!(close(placed.rect, on_screen), "{:?}", placed.rect);
        assert!((placed.scale - 1.5).abs() < 1e-6);
        let (x, y) = (on_screen.x + 2.0, on_screen.bottom() - 2.0);
        assert_eq!(
            state.hit_test(&ui.tree, &list.placed, x, y),
            Some(ItemId(0x0A00_0002))
        );
        // Where the button is at 100 %, outside it at 150 %, nothing is hit.
        let at_100 = PagePlacement::new(&ui.tree, page, hud_scale(1.0), &HashMap::new())
            .screen_rect(&ui.tree, button, &br);
        assert_eq!(
            state.hit_test(&ui.tree, &list.placed, at_100.x + 1.0, at_100.y + 1.0),
            None
        );
    }

    /// At 100 % every piece is where the page scale and its anchor put it (the data's
    /// look); at 75 % every piece shrinks towards its anchor.
    #[test]
    fn hud_scale_100_is_the_data_look() {
        let (t, page) = scaled_tree();
        for k in [1.0, 0.75] {
            let p = PagePlacement::new(&t, page, hud_scale(k), &HashMap::new());
            for n in t.subtree(page).into_iter().skip(1) {
                let Some(r) = t.nodes[n].rect else { continue };
                let by_anchor = p.to_screen(&r, p.anchor_of(&t, n));
                assert!(close(p.screen_rect(&t, n, &r), by_anchor), "{k} {n}");
                assert!((p.scale_of(&t, n) - k).abs() < 1e-6);
            }
        }
    }

    /// At 200 % a piece grows until it fills the window and stays on it: the tall menu
    /// stops at the window's height (1.28) and is moved down onto it, the strip across the
    /// canvas stays at 100 %, the full-canvas layer grows by its dialog (200 %), the corner
    /// piece keeps its corner, a group whose picture lies right of its box is moved left
    /// so the picture stays on; nothing but the capture layer leaves the screen.
    #[test]
    fn large_pieces_stop_at_the_window_and_stay_on_it() {
        let (t, page) = scaled_tree();
        let p = PagePlacement::new(&t, page, hud_scale(2.0), &HashMap::new());
        let at = |id: u32| t.node(ItemId(id)).unwrap();
        let menu = at(0x0A00_0003);
        assert!((p.scale_of(&t, menu) - 768.0 / 600.0).abs() < 1e-4);
        let r = p.screen_rect(&t, menu, &t.nodes[menu].rect.unwrap());
        assert!(
            r.y.abs() < 1e-3 && (r.bottom() - 768.0).abs() < 1e-3,
            "{r:?}"
        );
        let strip = at(0x0A00_0004);
        assert!((p.scale_of(&t, strip) - 1.0).abs() < 1e-6);
        let dialog = at(0x0A00_0006);
        assert!((p.scale_of(&t, dialog) - 2.0).abs() < 1e-6);
        let d = p.screen_rect(&t, dialog, &t.nodes[dialog].rect.unwrap());
        // Centred: 362..662 around 512 doubled.
        assert!(close(d, Rect::new(212.0, 184.0, 600.0, 400.0)), "{d:?}");
        let corner = at(0x0A00_0008);
        let c = p.screen_rect(&t, corner, &t.nodes[corner].rect.unwrap());
        assert!(close(c, Rect::new(824.0, 668.0, 200.0, 100.0)), "{c:?}");
        // The middle group (600..700) with its picture (900..1000), centred and doubled,
        // would reach 1488: moved left by the overrun of 464.
        let group = at(0x0A00_0009);
        let picture = at(0x0A00_000A);
        assert_eq!(t.nodes[picture].rect.unwrap().x, 900.0);
        let g = p.screen_rect(&t, group, &t.nodes[group].rect.unwrap());
        let pic = p.screen_rect(&t, picture, &t.nodes[picture].rect.unwrap());
        assert!((g.x - (688.0 - 464.0)).abs() < 1e-3, "{g:?}");
        assert!((pic.right() - 1024.0).abs() < 1e-3, "{pic:?}");
        let capture = at(0x0A00_0007);
        let screen = Rect::new(0.0, 0.0, 1024.0, 768.0);
        for n in t.subtree(page).into_iter().skip(1) {
            let Some(cr) = t.nodes[n].rect else { continue };
            if n == capture || n == at(0x0A00_0005) {
                continue;
            }
            let r = p.screen_rect(&t, n, &cr);
            assert!(
                r.x >= -1e-3
                    && r.y >= -1e-3
                    && r.right() <= screen.w + 1e-3
                    && r.bottom() <= screen.h + 1e-3,
                "{n}: {r:?}"
            );
        }
    }

    /// The menu scale shrinks a screen page around the window's centre; above 100 % it is
    /// clamped: the page never exceeds the window.
    #[test]
    fn menu_scale_shrinks_and_never_exceeds_the_window() {
        let t = UiTree::new(MenuLayout::parse(HUD.as_bytes()), CanvasPolicy::Auto);
        let page = t.page_node(0x0B).unwrap();
        let fit = 1080.0 / 768.0;
        for (k, want) in [(0.75, 0.75 * fit), (1.0, fit), (2.0, fit)] {
            let vp = Viewport {
                menu_scale: k,
                ..Viewport::new(1920, 1080)
            };
            let p = PagePlacement::new(&t, page, vp, &HashMap::new());
            assert!((p.scale - want).abs() < 1e-4, "{k}: {}", p.scale);
            let c = p.content;
            assert!(c.w <= 1920.0 + 1e-3 && c.h <= 1080.0 + 1e-3, "{k}: {c:?}");
            assert!((c.x + c.w * 0.5 - 960.0).abs() < 1e-3);
            assert!((c.y + c.h * 0.5 - 540.0).abs() < 1e-3);
        }
        // The HUD scale leaves screen pages alone, the menu scale HUD pages.
        let hud = Viewport {
            ui_scale: 1.5,
            menu_scale: 0.75,
            ..Viewport::new(1920, 1080)
        };
        assert!(
            (PagePlacement::new(&t, page, hud, &HashMap::new()).scale - 0.75 * fit).abs() < 1e-4
        );
        let layout = t.page_node(0x0A).unwrap();
        assert!(
            (PagePlacement::new(&t, layout, hud, &HashMap::new()).scale - 1.5 * fit).abs() < 1e-4
        );
    }

    #[test]
    fn screen_pages_centre_and_fit() {
        let t = UiTree::new(MenuLayout::parse(HUD.as_bytes()), CanvasPolicy::Auto);
        let page = t.page_node(0x0B).unwrap();
        let p = PagePlacement::new(&t, page, Viewport::new(1920, 1080), &HashMap::new());
        assert_eq!(p.mode, PageMode::Screen);
        assert!(has_backdrop(&t, page));
        assert!(!has_backdrop(&t, t.page_node(0x0A).unwrap()));
        assert_eq!(normalise_page_name(" Page_Career  main"), "career main");
        assert!((p.content.x - 240.0).abs() < 1e-3 && p.content.w == 1440.0);
        // A wide canvas on a 4:3 screen fits the width (bars above and below).
        let wide = UiTree::new(t.layout, CanvasPolicy::Wide);
        let p = PagePlacement::new(&wide, page, Viewport::new(1024, 768), &HashMap::new());
        assert!((p.content.w - 1024.0).abs() < 1e-3 && p.content.y > 0.0);
    }
}
