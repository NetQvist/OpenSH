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
//!   screen edge or corner. Descendants move with their top-level piece. The user's UI
//!   scale multiplies `s` for HUD pages only.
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
    /// User UI scale for HUD pages (1.0 = fill the height like the original).
    pub ui_scale: f32,
}

impl Viewport {
    /// A viewport with UI scale 1.
    pub fn new(width: u32, height: u32) -> Viewport {
        Viewport {
            width: width as f32,
            height: height as f32,
            ui_scale: 1.0,
        }
    }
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
            PageMode::Screen => fit,
            PageMode::Hud => fit * viewport.ui_scale.max(0.1),
        };
        let content = Rect::new(
            (viewport.width - canvas.width * scale) * 0.5,
            (viewport.height - canvas.height * scale) * 0.5,
            canvas.width * scale,
            canvas.height * scale,
        );
        let mut anchors = HashMap::new();
        if mode == PageMode::Hud {
            for &child in &tree.nodes[page].children {
                let id = tree.layout.items[child].id;
                let anchor = overrides.get(&id).copied().or_else(|| {
                    let rect = piece_rect(tree, child)?;
                    Some(Anchor::derive(&rect, canvas))
                });
                if let Some(a) = anchor {
                    anchors.insert(child, a);
                    // Nested groups reaching an edge of their own (GWX chart tabs).
                    let mut stack: Vec<(NodeIndex, Anchor)> =
                        tree.nodes[child].children.iter().map(|&c| (c, a)).collect();
                    while let Some((n, parent)) = stack.pop() {
                        let mut own = parent;
                        if tree.layout.items[n].kind == ItemKind::Group
                            && let Some(r) = tree.nodes[n].rect
                        {
                            own = nested_anchor(&r, canvas, parent);
                            if own != parent {
                                anchors.insert(n, own);
                            }
                        }
                        stack.extend(tree.nodes[n].children.iter().map(|&c| (c, own)));
                    }
                }
            }
        }
        PagePlacement {
            page,
            canvas,
            mode,
            scale,
            content,
            anchors,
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
            viewport: stage.viewport,
            origin: Some((content.x, content.y)),
        }
    }

    /// The anchor that moves `node` (its nearest anchored group's, else its top-level
    /// piece's), centre for screen pages.
    pub fn anchor_of(&self, tree: &UiTree, node: NodeIndex) -> Anchor {
        let mut cur = node;
        while let Some(p) = tree.nodes[cur].parent {
            if let Some(a) = self.anchors.get(&cur) {
                return *a;
            }
            if p == self.page {
                return Anchor::CENTER;
            }
            cur = p;
        }
        Anchor::CENTER
    }

    /// Maps a screen point back to canvas pixels of a node moved by `anchor` (the inverse
    /// of [`PagePlacement::to_screen`]).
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

    /// Maps a canvas rectangle of `node` to the screen.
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
        .reduce(|a, b| {
            let x = a.x.min(b.x);
            let y = a.y.min(b.y);
            Rect::new(
                x,
                y,
                a.right().max(b.right()) - x,
                a.bottom().max(b.bottom()) - y,
            )
        })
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
