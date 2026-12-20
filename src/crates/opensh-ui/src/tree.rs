//! The item tree of the layout file in canvas coordinates (`notes/formats/menu-ini/items.md`).
//!
//! Turns the file-level [`MenuLayout`] into a tree (ItemID/ParentID are authoritative, the
//! section headers are ignored), reads the layout's canvas from its full-screen items
//! ([`layout_canvas`]) and converts the stored y-up, parent-relative `Pos` into absolute
//! top-down rectangles on that canvas. Pages a data set left at stock coordinates can be
//! put back on the stock canvas by name ([`UiTree::recentre_stock_pages`]).

use std::collections::HashMap;

use opensh_formats::menu::{ItemId, ItemKind, MenuLayout};

/// An axis-aligned rectangle, top-left origin, y down.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

impl Rect {
    /// A rectangle from its top-left corner and size.
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    /// Right edge.
    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    /// Bottom edge.
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    /// True if the point lies inside (left/top edges inclusive).
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px < self.right() && py < self.bottom()
    }

    /// The overlap of two rectangles (`None` if empty).
    pub fn intersect(&self, o: &Rect) -> Option<Rect> {
        let x0 = self.x.max(o.x);
        let y0 = self.y.max(o.y);
        let x1 = self.right().min(o.right());
        let y1 = self.bottom().min(o.bottom());
        (x1 > x0 && y1 > y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
    }
}

/// A page's reference canvas: the size its coordinates are authored for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Canvas {
    /// Width in canvas pixels.
    pub width: f32,
    /// Height in canvas pixels.
    pub height: f32,
}

impl Canvas {
    /// The stock 4:3 canvas.
    pub const STOCK: Canvas = Canvas {
        width: 1024.0,
        height: 768.0,
    };
    /// The 16:9 canvas the mod packs author their layouts for.
    pub const WIDE: Canvas = Canvas {
        width: 1920.0,
        height: 1080.0,
    };

    /// A canvas of `width` x `height` layout pixels.
    pub const fn new(width: f32, height: f32) -> Canvas {
        Canvas { width, height }
    }

    /// The whole canvas as a rectangle.
    pub fn rect(&self) -> Rect {
        Rect::new(0.0, 0.0, self.width, self.height)
    }

    /// True if `r` (top-down, on this canvas) lies on the canvas, within half a pixel.
    pub fn holds(&self, r: &Rect) -> bool {
        const SLACK: f32 = 0.5;
        r.x >= -SLACK
            && r.y >= -SLACK
            && r.right() <= self.width + SLACK
            && r.bottom() <= self.height + SLACK
    }
}

/// Index of an item in [`UiTree`] (equal to its index in [`MenuLayout::items`]).
pub type NodeIndex = usize;

/// One item in the tree.
#[derive(Debug, Clone)]
pub struct Node {
    /// Parent node (`None` for roots: pages and top-level groups).
    pub parent: Option<NodeIndex>,
    /// Children in file order (front-most first; draw in reverse).
    pub children: Vec<NodeIndex>,
    /// The root (page) this node belongs to.
    pub root: NodeIndex,
    /// Absolute rectangle on the page's canvas, top-down; `None` when the item has no
    /// usable `Pos` (mod stubs).
    pub rect: Option<Rect>,
}

/// Canvas choice for a data set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CanvasPolicy {
    /// The layout's own canvas, read from its full-screen items ([`layout_canvas`]; the
    /// stock 1024x768 when it has none).
    #[default]
    Auto,
    /// Every page on the stock 1024x768 canvas.
    Stock,
    /// Every page on the 1920x1080 canvas.
    Wide,
    /// Every page on a canvas of this size (layout pixels), e.g. a layout authored for
    /// 1366x768.
    Sized {
        /// Width in layout pixels.
        width: u32,
        /// Height in layout pixels.
        height: u32,
    },
}

impl CanvasPolicy {
    /// The canvas this policy puts every page on, `found` being the layout's own
    /// ([`layout_canvas`]).
    pub fn canvas(self, found: Option<Canvas>) -> Canvas {
        match self {
            CanvasPolicy::Auto => found.unwrap_or(Canvas::STOCK),
            CanvasPolicy::Stock => Canvas::STOCK,
            CanvasPolicy::Wide => Canvas::WIDE,
            CanvasPolicy::Sized { width, height } => {
                Canvas::new(width.max(1) as f32, height.max(1) as f32)
            }
        }
    }
}

/// Why a page of the stock-page list ([`UiTree::recentre_stock_pages`]) stays on the
/// layout's canvas.
#[derive(Debug, Clone, PartialEq)]
pub enum StockPageIssue {
    /// The layout has no page of that name.
    Missing(String),
    /// Its items reach outside 1024x768 (the extent on the stock canvas, top-down): it is
    /// not laid out at stock coordinates.
    DoesNotFit {
        /// The page's name as listed.
        page: String,
        /// The bounding box of its items on the stock canvas.
        extent: Rect,
    },
}

/// The layout as a tree with absolute canvas rectangles.
#[derive(Debug, Clone)]
pub struct UiTree {
    /// The parsed file.
    pub layout: MenuLayout,
    /// One node per item (same index as `layout.items`).
    pub nodes: Vec<Node>,
    /// The canvas the whole layout is on.
    layout_canvas: Canvas,
    /// The size of the layout's full-screen items ([`layout_canvas`]).
    found_canvas: Option<Canvas>,
    /// Canvas per root node (the layout's, or the stock canvas for a page put back there).
    canvases: HashMap<NodeIndex, Canvas>,
    by_id: HashMap<ItemId, NodeIndex>,
}

/// Smallest full-screen item that counts as evidence of the canvas size (layout pixels;
/// *ours*: smaller full-height pieces are panels, not screens).
const MIN_SCREEN: (f32, f32) = (320.0, 240.0);

/// The canvas a layout is authored for: the size of its full-screen items, those whose
/// absolute `Pos` is `0,H,W,H` (x 0, y-up top at the canvas top, so they cover the canvas
/// exactly: backdrops, night filters, click-capture layers), at least
/// [`MIN_SCREEN`]. The size most of them share wins, a tie the larger one (*ours*). Any
/// size is allowed (the stock data's is 1024x768, the packs' 1920x1080; a layout for
/// 1366x768 is read as such). `None` when the layout has no full-screen item.
pub fn layout_canvas(layout: &MenuLayout) -> Option<Canvas> {
    UiTree::new(layout.clone(), CanvasPolicy::Auto).found_canvas
}

/// The winning size of `sizes` ([`layout_canvas`]).
fn vote_canvas(sizes: impl IntoIterator<Item = (u32, u32)>) -> Option<Canvas> {
    let mut votes: HashMap<(u32, u32), usize> = HashMap::new();
    for s in sizes {
        *votes.entry(s).or_default() += 1;
    }
    votes
        .into_iter()
        .max_by_key(|&((w, h), n)| (n, u64::from(w) * u64::from(h), w))
        .map(|((w, h), _)| Canvas::new(w as f32, h as f32))
}

impl UiTree {
    /// Builds the tree. Parents come from `ParentID`; an item without one hangs under its
    /// group (`ItemID & 0xFFFF0000`) or page (`ItemID & 0xFF000000`) if those exist.
    ///
    /// Every page is on one canvas, the layout's ([`CanvasPolicy::Auto`]: read from its
    /// full-screen items, [`layout_canvas`]): the file is drawn in its own pixels, y up from
    /// the bottom-left, so a page a pack left at stock coordinates lies in the lower-left
    /// 1024x768 of a larger canvas ([`Self::recentre_stock_pages`] puts listed ones back on
    /// the stock canvas).
    pub fn new(layout: MenuLayout, policy: CanvasPolicy) -> UiTree {
        let by_id = layout.index_by_id();
        let n = layout.items.len();
        let mut parent: Vec<Option<NodeIndex>> = vec![None; n];
        for (i, item) in layout.items.iter().enumerate() {
            let p = match item.parent {
                Some(ItemId(0)) => None,
                Some(pid) => by_id.get(&pid).copied(),
                None => {
                    let id = item.id.0;
                    [id & 0xFFFF_0000, id & 0xFF00_0000]
                        .into_iter()
                        .filter(|&g| g != id)
                        .find_map(|g| by_id.get(&ItemId(g)).copied())
                }
            };
            parent[i] = p.filter(|&p| p != i);
        }
        // Break any cycle: a node whose ancestor chain returns to itself becomes a root.
        for i in 0..n {
            let mut cur = parent[i];
            let mut steps = 0;
            while let Some(c) = cur {
                if c == i || steps > 64 {
                    tracing::warn!(item = %layout.items[i].id, "layout: parent cycle broken");
                    parent[i] = None;
                    break;
                }
                cur = parent[c];
                steps += 1;
            }
        }
        let mut nodes: Vec<Node> = (0..n)
            .map(|i| Node {
                parent: parent[i],
                children: Vec::new(),
                root: i,
                rect: None,
            })
            .collect();
        for (i, p) in parent.iter().enumerate() {
            if let Some(p) = *p {
                nodes[p].children.push(i);
            }
        }
        // Absolute x and y-up top, in file order of a depth-first walk from each root.
        let roots: Vec<NodeIndex> = (0..n).filter(|&i| parent[i].is_none()).collect();
        let mut abs: Vec<Option<(f32, f32)>> = vec![None; n];
        let mut screens = Vec::new();
        for &root in &roots {
            let mut order = Vec::new();
            collect(&nodes, root, &mut order);
            for &i in &order {
                nodes[i].root = root;
                let (px, py) = nodes[i].parent.and_then(|p| abs[p]).unwrap_or((0.0, 0.0));
                let pos = layout.items[i].pos;
                let (x, y) = pos.map_or((px, py), |p| (px + p.x, py + p.y));
                abs[i] = Some((x, y));
                if let Some(p) = pos
                    && x.abs() < 0.5
                    && (y - p.h).abs() < 0.5
                    && p.w >= MIN_SCREEN.0
                    && p.h >= MIN_SCREEN.1
                {
                    screens.push((p.w.round() as u32, p.h.round() as u32));
                }
            }
        }
        let found_canvas = vote_canvas(screens);
        let canvas = policy.canvas(found_canvas);
        let mut canvases = HashMap::new();
        for &root in &roots {
            canvases.insert(root, canvas);
        }
        for (i, item) in layout.items.iter().enumerate() {
            if let (Some(p), Some((x, y))) = (item.pos, abs[i])
                && item.kind != ItemKind::Page
            {
                nodes[i].rect = Some(Rect::new(x, canvas.height - y, p.w, p.h));
            }
        }
        UiTree {
            layout,
            nodes,
            layout_canvas: canvas,
            found_canvas,
            canvases,
            by_id,
        }
    }

    /// The canvas the whole layout is on (pages put back on the stock canvas aside).
    pub fn layout_canvas(&self) -> Canvas {
        self.layout_canvas
    }

    /// Puts the listed pages (names as [`Self::find_page`] takes them) on the stock
    /// 1024x768 canvas, where they are placed (centred) on their own instead of sitting in
    /// the lower-left corner of a larger layout canvas: pages a data set left at stock
    /// coordinates (the profile's `[UI] StockPages`, *ours*). Each page is checked at
    /// load: one the layout lacks, or whose items reach outside 1024x768, stays on the
    /// layout's canvas with a warning. Items lying wholly off the layout's canvas (parked
    /// out of sight by a pack, e.g. at x -2000) do not count. Returns those issues. A
    /// layout already on the stock canvas changes nothing.
    pub fn recentre_stock_pages<S: AsRef<str>>(&mut self, pages: &[S]) -> Vec<StockPageIssue> {
        let mut issues = Vec::new();
        for name in pages {
            let name = name.as_ref();
            let Some(page) = self.find_page(name) else {
                tracing::warn!("layout: stock page `{name}` not in the layout");
                issues.push(StockPageIssue::Missing(name.to_string()));
                continue;
            };
            let root = self.nodes[page].root;
            let on = self.canvas(root);
            // The page's items moved to the stock canvas keep their y-up positions.
            let dy = Canvas::STOCK.height - on.height;
            let extent = self
                .nodes
                .iter()
                .filter(|n| n.root == root)
                .filter_map(|n| n.rect)
                .filter(|r| r.intersect(&on.rect()).is_some())
                .map(|r| Rect::new(r.x, r.y + dy, r.w, r.h))
                .reduce(|a, b| {
                    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                    Rect::new(
                        x,
                        y,
                        a.right().max(b.right()) - x,
                        a.bottom().max(b.bottom()) - y,
                    )
                });
            if let Some(extent) = extent.filter(|e| !Canvas::STOCK.holds(e)) {
                tracing::warn!(
                    "layout: stock page `{name}` reaches outside 1024x768 ({extent:?}); \
                     left on the layout's canvas"
                );
                issues.push(StockPageIssue::DoesNotFit {
                    page: name.to_string(),
                    extent,
                });
                continue;
            }
            self.set_canvas(root, Canvas::STOCK);
        }
        issues
    }

    /// Adds an item OpenSH needs that the layout lacks, under an existing parent
    /// (`item.parent`), behind its siblings; its `Pos` is read like the file's
    /// (parent-relative, y up; under a page, from the page's canvas). Returns its node;
    /// `None` (nothing added) when the id is taken or the parent is missing or unplaced. Existing node indices stay valid.
    pub fn push_item(&mut self, item: opensh_formats::menu::Item) -> Option<NodeIndex> {
        if self.by_id.contains_key(&item.id) {
            return None;
        }
        let parent = self.node(item.parent?)?;
        // Under a page (no rectangle of its own): from the page's canvas.
        let (px, py) = match self.nodes[parent].rect {
            Some(pr) => (pr.x, pr.y),
            None if self.layout.items[parent].kind == ItemKind::Page => {
                let canvas = self.canvases.get(&self.nodes[parent].root)?;
                let at = self.layout.items[parent].pos;
                let (x, y) = at.map_or((0.0, 0.0), |p| (p.x, p.y));
                (x, canvas.height - y)
            }
            None => return None,
        };
        let rect = item.pos.map(|p| Rect::new(px + p.x, py - p.y, p.w, p.h));
        let i = self.nodes.len();
        self.nodes.push(Node {
            parent: Some(parent),
            children: Vec::new(),
            root: self.nodes[parent].root,
            rect,
        });
        self.nodes[parent].children.push(i);
        self.by_id.insert(item.id, i);
        self.layout.items.push(item);
        Some(i)
    }

    /// Moves `node` in front of its siblings (first in file order, drawn last), e.g. an
    /// item added by [`Self::push_item`] over a sibling picture.
    pub fn bring_to_front(&mut self, node: NodeIndex) {
        let Some(parent) = self.nodes.get(node).and_then(|n| n.parent) else {
            return;
        };
        let children = &mut self.nodes[parent].children;
        if let Some(at) = children.iter().position(|&c| c == node) {
            children.remove(at);
            children.insert(0, node);
        }
    }

    /// The node of an item id.
    pub fn node(&self, id: ItemId) -> Option<NodeIndex> {
        self.by_id.get(&id).copied()
    }

    /// The canvas of the page (root) that `node` belongs to.
    pub fn canvas(&self, node: NodeIndex) -> Canvas {
        let root = self.nodes.get(node).map_or(node, |n| n.root);
        self.canvases.get(&root).copied().unwrap_or(Canvas::STOCK)
    }

    /// Puts the page (root) of `node` on `canvas`: its items keep their y-up positions, so
    /// their top-down rectangles move by the change in canvas height
    /// ([`Self::recentre_stock_pages`]; a page follows another's canvas, `event_cam`).
    pub fn set_canvas(&mut self, node: NodeIndex, canvas: Canvas) {
        let root = self.nodes.get(node).map_or(node, |n| n.root);
        let old = self.canvas(root);
        if old == canvas {
            return;
        }
        let dy = canvas.height - old.height;
        for n in self.nodes.iter_mut().filter(|n| n.root == root) {
            if let Some(r) = n.rect.as_mut() {
                r.y += dy;
            }
        }
        self.canvases.insert(root, canvas);
    }

    /// Finds a page by id (`63`, `0x63`) or by name, case-insensitively: the full name
    /// (`Page main`), the name without the `Page` prefix (`main`, `attack periscope`), or
    /// a unique substring of a name.
    pub fn find_page(&self, query: &str) -> Option<NodeIndex> {
        let q = query.trim();
        let hex = q.strip_prefix("0x").or_else(|| q.strip_prefix("0X"));
        if let Some(Ok(id)) = hex.map(|h| u8::from_str_radix(h, 16))
            && let Some(n) = self.page_node(id)
        {
            return Some(n);
        }
        if q.len() <= 2
            && let Ok(id) = u8::from_str_radix(q, 16)
            && let Some(n) = self.page_node(id)
        {
            return Some(n);
        }
        let norm = crate::placement::normalise_page_name;
        let want = norm(q);
        let names: Vec<(NodeIndex, String)> =
            self.page_list().map(|(n, name)| (n, norm(name))).collect();
        if let Some((n, _)) = names.iter().find(|(_, name)| *name == want) {
            return Some(*n);
        }
        let hits: Vec<NodeIndex> = names
            .iter()
            .filter(|(_, name)| name.contains(&want))
            .map(|(n, _)| *n)
            .collect();
        (hits.len() == 1).then(|| hits[0])
    }

    /// The root node of a page id.
    pub fn page_node(&self, page: u8) -> Option<NodeIndex> {
        self.node(ItemId(u32::from(page) << 24))
    }

    /// The pages of `[Main groups and pages]` that exist as items: (node, listed name).
    pub fn page_list(&self) -> impl Iterator<Item = (NodeIndex, &str)> {
        self.layout
            .pages
            .iter()
            .filter_map(|p| Some((self.page_node(p.page)?, p.name.as_str())))
    }

    /// The node and its descendants in draw order (back to front: depth first, siblings
    /// in reverse file order).
    pub fn subtree(&self, node: NodeIndex) -> Vec<NodeIndex> {
        let mut out = Vec::new();
        collect(&self.nodes, node, &mut out);
        out
    }
}

/// Depth-first, parents before children, siblings in **reverse file order**: the file lists
/// a group's front-most item first and its background last (e.g. `Bkgr` items close every
/// group; the background page lists its frame before the movie it frames), so drawing
/// back to front means last sibling first.
fn collect(nodes: &[Node], node: NodeIndex, out: &mut Vec<NodeIndex>) {
    // Iterative to stay safe on deep or odd data.
    let mut stack = vec![node];
    while let Some(i) = stack.pop() {
        out.push(i);
        stack.extend(nodes[i].children.iter().copied());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYOUT: &str = "[Main groups and pages]\r\n1=0A;Page alpha\r\n2=0B;Page beta wide\r\n\r\n\
        [G0A I1]\r\nType=1027\r\nItemID=0xA000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G0A I2]\r\nType=1026\r\nItemID=0xA010000\r\nParentID=0xA000000\r\nPos=100,700,200,100\r\n\
        [G0A I3]\r\nType=1030\r\nItemID=0xA010001\r\nParentID=0xA010000\r\nPos=10,-20,30,40\r\n\
        [G0A I4]\r\nType=1030\r\nItemID=0xA010002\r\n\
        [G0B I1]\r\nType=1027\r\nItemID=0xB000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
        [G0B I2]\r\nType=1030\r\nItemID=0xB000001\r\nParentID=0xB000000\r\nPos=0,1080,1920,1080\r\n";

    fn tree() -> UiTree {
        UiTree::new(MenuLayout::parse(LAYOUT.as_bytes()), CanvasPolicy::Auto)
    }

    /// A layout of `pages` small pages and one full-screen backdrop of `w` x `h` (a page
    /// `Back` at `0,h,w,h`), plus a 1024x768 panel nested in a group (not at the canvas top).
    fn screen_layout(w: u32, h: u32) -> String {
        format!(
            "[Main groups and pages]\r\n1=0A;Page alpha\r\n2=0B;Page back\r\n\
             [G0A I1]\r\nType=1027\r\nItemID=0xA000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
             [G0A I2]\r\nType=1026\r\nItemID=0xA010000\r\nParentID=0xA000000\r\nPos=0,600,1024,500\r\n\
             [G0A I3]\r\nType=1030\r\nItemID=0xA010001\r\nParentID=0xA010000\r\nPos=0,0,1024,768\r\n\
             [G0B I1]\r\nType=1027\r\nItemID=0xB000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
             [G0B I2]\r\nType=1030\r\nItemID=0xB000001\r\nParentID=0xB000000\r\nPos=0,{h},{w},{h}\r\n\
             [G0B I3]\r\nType=1030\r\nItemID=0xB000002\r\nParentID=0xB000000\r\nPos=0,{h},{w},{h}\r\n"
        )
    }

    #[test]
    fn y_up_parent_relative_rects() {
        // No full-screen item: the stock canvas.
        let l = LAYOUT.replace("Pos=0,1080,1920,1080", "Pos=0,50,50,50");
        let t = UiTree::new(MenuLayout::parse(l.as_bytes()), CanvasPolicy::Auto);
        assert_eq!(t.layout_canvas(), Canvas::STOCK);
        let g = t.node(ItemId(0x0A01_0000)).unwrap();
        assert_eq!(t.nodes[g].rect, Some(Rect::new(100.0, 68.0, 200.0, 100.0)));
        let c = t.node(ItemId(0x0A01_0001)).unwrap();
        // x 100+10, y-up top 700-20 = 680 -> top-down 768-680 = 88.
        assert_eq!(t.nodes[c].rect, Some(Rect::new(110.0, 88.0, 30.0, 40.0)));
        let page = t.page_node(0x0A).unwrap();
        assert_eq!(t.nodes[page].rect, None);
        assert_eq!(t.subtree(page).len(), 4);
        // Missing ParentID: hangs under its group.
        let stub = t.node(ItemId(0x0A01_0002)).unwrap();
        assert_eq!(t.nodes[stub].parent, Some(g));
        assert_eq!(t.nodes[stub].rect, None);
    }

    #[test]
    fn one_canvas_per_layout_and_lookup() {
        let t = tree();
        let a = t.find_page("alpha").unwrap();
        let b = t.find_page("Page beta wide").unwrap();
        // The full-screen item sets the canvas of every page, the small one's too.
        assert_eq!(t.canvas(a), Canvas::WIDE);
        assert_eq!(t.canvas(b), Canvas::WIDE);
        assert_eq!(t.find_page("0x0B"), Some(b));
        assert_eq!(t.find_page("0a"), Some(a));
        assert_eq!(t.find_page("beta"), Some(b));
        assert_eq!(t.find_page("page"), None, "ambiguous substring");
        let full = t.node(ItemId(0x0B00_0001)).unwrap();
        assert_eq!(t.nodes[full].rect, Some(Canvas::WIDE.rect()));
        // y-up top 680 on the 1080-high canvas.
        let c = t.node(ItemId(0x0A01_0001)).unwrap();
        assert_eq!(t.nodes[c].rect, Some(Rect::new(110.0, 400.0, 30.0, 40.0)));
        let forced = UiTree::new(t.layout.clone(), CanvasPolicy::Stock);
        assert_eq!(forced.canvas(b), Canvas::STOCK);
        let sized = UiTree::new(
            t.layout,
            CanvasPolicy::Sized {
                width: 1280,
                height: 1024,
            },
        );
        assert_eq!(sized.canvas(a), Canvas::new(1280.0, 1024.0));
    }

    #[test]
    fn canvas_read_from_full_screen_items() {
        for (w, h) in [
            (1024, 768),
            (1280, 1024),
            (1360, 768),
            (1366, 768),
            (1920, 1080),
        ] {
            let layout = MenuLayout::parse(screen_layout(w, h).as_bytes());
            let want = Canvas::new(w as f32, h as f32);
            assert_eq!(layout_canvas(&layout), Some(want), "{w}x{h}");
            let t = UiTree::new(layout, CanvasPolicy::Auto);
            assert_eq!(t.layout_canvas(), want);
            let a = t.find_page("alpha").unwrap();
            assert_eq!(t.canvas(a), want, "{w}x{h}: every page on it");
            // The nested panel (y-up top 600) lies `h - 600` from the top.
            let panel = t.node(ItemId(0x0A01_0001)).unwrap();
            assert_eq!(t.nodes[panel].rect.unwrap().y, h as f32 - 600.0);
        }
        // The size most full-screen items share wins.
        let mixed =
            screen_layout(1366, 768).replacen("Pos=0,768,1366,768", "Pos=0,768,1024,768", 1);
        let extra = "[G0B I4]\r\nType=1030\r\nItemID=0xB000003\r\nParentID=0xB000000\r\nPos=0,768,1366,768\r\n";
        let layout = MenuLayout::parse(format!("{mixed}{extra}").as_bytes());
        assert_eq!(layout_canvas(&layout), Some(Canvas::new(1366.0, 768.0)));
        // A tie goes to the larger size.
        assert_eq!(vote_canvas([(1024, 768), (1920, 1080)]), Some(Canvas::WIDE));
        assert_eq!(layout_canvas(&MenuLayout::parse(b"")), None);
    }

    #[test]
    fn stock_pages_are_put_back_on_the_stock_canvas_when_they_fit() {
        // A 1920x1080 layout with a page left at stock coordinates (alpha: its group at
        // 100,700 fits 1024x768) and one that reaches beyond it (wide).
        const L: &str = "[Main groups and pages]\r\n1=0A;Page alpha\r\n2=0B;Page back\r\n3=0C;Page wide\r\n\
            [G0A I1]\r\nType=1027\r\nItemID=0xA000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
            [G0A I2]\r\nType=1026\r\nItemID=0xA010000\r\nParentID=0xA000000\r\nPos=100,700,200,100\r\n\
            [G0A I3]\r\nType=1026\r\nItemID=0xA020000\r\nParentID=0xA000000\r\nPos=-2000,700,200,100\r\n\
            [G0B I1]\r\nType=1027\r\nItemID=0xB000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
            [G0B I2]\r\nType=1030\r\nItemID=0xB000001\r\nParentID=0xB000000\r\nPos=0,1080,1920,1080\r\n\
            [G0C I1]\r\nType=1027\r\nItemID=0xC000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
            [G0C I2]\r\nType=1026\r\nItemID=0xC010000\r\nParentID=0xC000000\r\nPos=900,500,200,100\r\n";
        let mut t = UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto);
        let issues = t.recentre_stock_pages(&["Page alpha", "wide", "Page missing"]);
        let a = t.find_page("alpha").unwrap();
        assert_eq!(t.canvas(a), Canvas::STOCK);
        let g = t.node(ItemId(0x0A01_0000)).unwrap();
        assert_eq!(t.nodes[g].rect, Some(Rect::new(100.0, 68.0, 200.0, 100.0)));
        let w = t.find_page("wide").unwrap();
        assert_eq!(t.canvas(w), Canvas::WIDE, "reaches x 1100: stays");
        assert_eq!(t.layout_canvas(), Canvas::WIDE);
        assert_eq!(
            issues,
            vec![
                StockPageIssue::DoesNotFit {
                    page: "wide".into(),
                    extent: Rect::new(900.0, 268.0, 200.0, 100.0),
                },
                StockPageIssue::Missing("Page missing".into()),
            ]
        );
        // On a stock layout the list changes nothing.
        let l = L.replace("Pos=0,1080,1920,1080", "Pos=0,768,1024,768");
        let mut t = UiTree::new(MenuLayout::parse(l.as_bytes()), CanvasPolicy::Auto);
        let before = t.nodes[g].rect;
        assert!(t.recentre_stock_pages(&["alpha"]).is_empty());
        assert_eq!(t.nodes[g].rect, before);
    }

    #[test]
    fn a_page_moved_to_another_canvas_keeps_its_y_up_positions() {
        let l = LAYOUT.replace("Pos=0,1080,1920,1080", "Pos=0,50,50,50");
        let mut t = UiTree::new(MenuLayout::parse(l.as_bytes()), CanvasPolicy::Auto);
        let a = t.find_page("alpha").unwrap();
        let c = t.node(ItemId(0x0A01_0001)).unwrap();
        t.set_canvas(c, Canvas::WIDE);
        assert_eq!(t.canvas(a), Canvas::WIDE);
        // y-up top 680 on the 1080-high canvas.
        assert_eq!(t.nodes[c].rect, Some(Rect::new(110.0, 400.0, 30.0, 40.0)));
        let b = t.find_page("beta").unwrap();
        assert_eq!(t.canvas(b), Canvas::STOCK, "other pages untouched");
    }
}
