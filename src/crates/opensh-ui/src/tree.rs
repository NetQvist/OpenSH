//! The item tree of the layout file in canvas coordinates (`notes/formats/menu-ini/items.md`).
//!
//! Turns the file-level [`MenuLayout`] into a tree (ItemID/ParentID are authoritative, the
//! section headers are ignored), finds each page's reference canvas and converts the stored
//! y-up, parent-relative `Pos` into absolute top-down rectangles on that canvas.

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
    /// The 16:9 canvas of the mods' rebuilt pages.
    pub const WIDE: Canvas = Canvas {
        width: 1920.0,
        height: 1080.0,
    };

    /// The whole canvas as a rectangle.
    pub fn rect(&self) -> Rect {
        Rect::new(0.0, 0.0, self.width, self.height)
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
    /// Per page from the data (see [`UiTree::new`]).
    #[default]
    Auto,
    /// Every page on the stock 1024x768 canvas.
    Stock,
    /// Every page on the 1920x1080 canvas.
    Wide,
}

/// The layout as a tree with absolute canvas rectangles.
#[derive(Debug, Clone)]
pub struct UiTree {
    /// The parsed file.
    pub layout: MenuLayout,
    /// One node per item (same index as `layout.items`).
    pub nodes: Vec<Node>,
    /// Canvas per root node.
    canvases: HashMap<NodeIndex, Canvas>,
    by_id: HashMap<ItemId, NodeIndex>,
}

/// Right edges beyond this (canvas pixels) only occur on 1920-wide pages: stock's widest
/// item ends at 1115 (`notes/formats/menu-ini/README.md`).
const WIDE_RIGHT_EDGE: f32 = 1180.0;
/// Items wider than this only occur on 1920-wide pages (stock's widest is 1024).
const WIDE_WIDTH: f32 = 1100.0;

impl UiTree {
    /// Builds the tree. Parents come from `ParentID`; an item without one hangs under its
    /// group (`ItemID & 0xFFFF0000`) or page (`ItemID & 0xFF000000`) if those exist.
    ///
    /// The canvas of a page ([`CanvasPolicy::Auto`]) is 1920x1080 when any of its items
    /// reaches right of x 1180 or is wider than 1100, else 1024x768. Stock pages never do
    /// (widest right edge 1115), the mods' rebuilt pages do (their full-screen pieces are
    /// 1920 wide). Pages the mods left at stock positions stay 4:3. The y extent is no
    /// evidence: stock has slide-in covers whose top lies far above the canvas.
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
        let mut canvases = HashMap::new();
        for &root in &roots {
            let mut order = Vec::new();
            collect(&nodes, root, &mut order);
            let (mut max_right, mut max_w) = (0.0f32, 0.0f32);
            for &i in &order {
                nodes[i].root = root;
                let (px, py) = nodes[i].parent.and_then(|p| abs[p]).unwrap_or((0.0, 0.0));
                let pos = layout.items[i].pos;
                let (x, y) = pos.map_or((px, py), |p| (px + p.x, py + p.y));
                abs[i] = Some((x, y));
                if let Some(p) = pos {
                    max_right = max_right.max(x + p.w);
                    max_w = max_w.max(p.w);
                }
            }
            let wide = max_right > WIDE_RIGHT_EDGE || max_w > WIDE_WIDTH;
            let canvas = match policy {
                CanvasPolicy::Stock => Canvas::STOCK,
                CanvasPolicy::Wide => Canvas::WIDE,
                CanvasPolicy::Auto if wide => Canvas::WIDE,
                CanvasPolicy::Auto => Canvas::STOCK,
            };
            canvases.insert(root, canvas);
            for &i in &order {
                if let (Some(p), Some((x, y))) = (layout.items[i].pos, abs[i])
                    && layout.items[i].kind != ItemKind::Page
                {
                    nodes[i].rect = Some(Rect::new(x, canvas.height - y, p.w, p.h));
                }
            }
        }
        UiTree {
            layout,
            nodes,
            canvases,
            by_id,
        }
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
    /// their top-down rectangles move by the change in canvas height. For pages the
    /// [`CanvasPolicy::Auto`] rule cannot tell, e.g. a small HUD window a mod rebuilt for
    /// its 1920x1080 HUD without any wide item (`event_cam`).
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

    #[test]
    fn y_up_parent_relative_rects() {
        let t = tree();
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
    fn canvas_per_page_and_lookup() {
        let t = tree();
        let a = t.find_page("alpha").unwrap();
        let b = t.find_page("Page beta wide").unwrap();
        assert_eq!(t.canvas(a), Canvas::STOCK);
        assert_eq!(t.canvas(b), Canvas::WIDE);
        assert_eq!(t.find_page("0x0B"), Some(b));
        assert_eq!(t.find_page("0a"), Some(a));
        assert_eq!(t.find_page("beta"), Some(b));
        assert_eq!(t.find_page("page"), None, "ambiguous substring");
        let full = t.node(ItemId(0x0B00_0001)).unwrap();
        assert_eq!(t.nodes[full].rect, Some(Canvas::WIDE.rect()));
        let forced = UiTree::new(t.layout, CanvasPolicy::Wide);
        assert_eq!(forced.canvas(a), Canvas::WIDE);
    }

    #[test]
    fn a_page_moved_to_another_canvas_keeps_its_y_up_positions() {
        let mut t = tree();
        let a = t.find_page("alpha").unwrap();
        let c = t.node(ItemId(0x0A01_0001)).unwrap();
        t.set_canvas(c, Canvas::WIDE);
        assert_eq!(t.canvas(a), Canvas::WIDE);
        // y-up top 680 on the 1080-high canvas.
        assert_eq!(t.nodes[c].rect, Some(Rect::new(110.0, 400.0, 30.0, 40.0)));
        let b = t.find_page("beta").unwrap();
        assert_eq!(t.canvas(b), Canvas::WIDE, "other pages untouched");
        let full = t.node(ItemId(0x0B00_0001)).unwrap();
        assert_eq!(t.nodes[full].rect, Some(Canvas::WIDE.rect()));
    }
}
