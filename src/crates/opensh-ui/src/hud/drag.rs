//! Pictures pulled over the pages: the chart sheets and map tools (`Drag=true` items) and
//! the torpedoes of the weapons page (a drop on another place moves the torpedo).

use opensh_formats::menu::{ItemId, ItemKind};

use super::instruments::{
    DiscPart, Instrument, NomoScale, Nomograph, disc_part, nomo, protractor_reading,
    protractor_turn,
};
use super::{Hot, Hud, PageCommand, weapons};
use crate::Ui;
use crate::draw::{DrawCmd, TextStyle, layout_text};
use crate::state::Placed;
use crate::tree::{NodeIndex, Rect};

/// A torpedo being dragged on the weapons page.
#[derive(Debug, Clone, Copy)]
pub(super) struct WeaponDrag {
    group: weapons::WeaponGroup,
    slot: u8,
    /// The torpedo's picture (it follows the pointer).
    pict: ItemId,
    /// Pointer at the press (screen pixels) and the page's canvas → screen scale.
    start: (f32, f32),
    scale: f32,
    /// Moved far enough to be a drag rather than a click.
    moved: bool,
}

/// Pages whose `Drag=true` pictures are not sheets: the weapons page's torpedoes and the
/// crew page's men have drags of their own.
const NOT_SHEET_PAGES: [u8; 3] = [0x27, 0x40, 0x67];

/// A chart sheet or map tool (the layout's `Drag=true` pictures: the packs' chart sheets,
/// protractor and nomograph on the map pages) in hand.
#[derive(Debug, Clone, Copy)]
pub(super) enum SheetDrag {
    /// Pulled over the page.
    Move {
        /// The node that moves (the sheet, or the handle carrying a tool's parts).
        unit: NodeIndex,
        /// Pointer at the press (screen pixels), the unit's shift then (canvas pixels)
        /// and the canvas -> screen scale.
        start: (f32, f32),
        base: (f32, f32),
        scale: f32,
        /// The press has become a drag ([`drag_started`]); until then the unit stays.
        moved: bool,
    },
    /// A protractor disc turned by its degree ring.
    Turn {
        disc: NodeIndex,
        /// The disc's centre and the pointer at the press (screen pixels), its turn then.
        centre: (f32, f32),
        start: (f32, f32),
        base: f32,
        /// The canvas -> screen scale and whether the press has become a drag
        /// ([`drag_started`]); until then the disc stays.
        scale: f32,
        moved: bool,
    },
    /// The nomograph's index line slid along a scale.
    Slide {
        scale: NomoScale,
        /// The picture's screen rectangle (it stays put meanwhile).
        rect: Rect,
    },
}

/// Pixels (picture) beyond a nomograph scale's printed ends that still take its index.
const SCALE_MARGIN: f32 = 6.0;

/// The red of the index line and readings (the map's newest drawing is red, observed).
const INK: [u8; 4] = [190, 25, 25, 255];

/// Whether a press moved `(dx, dy)` screen pixels on a page drawn at `scale` is a drag:
/// the interface's shared rule in layout pixels ([`crate::placement::drag_started`]).
pub(super) fn drag_started(dx: f32, dy: f32, scale: f32) -> bool {
    crate::placement::drag_started(dx, dy, scale)
}

impl Hud {
    /// A press on a draggable picture of the layout (`Drag=true`: the packs' chart sheets,
    /// protractor and nomograph) that nothing clickable lies over. A sheet, or a tool's
    /// handle (a `Drag=true` item without a picture carrying `Drag=true` parts), is picked
    /// up, comes to the front and follows the pointer until let go. A protractor's degree
    /// ring turns the disc; a press on one of the nomograph's scales slides its index line
    /// there. A tool's static picture much larger than its handle (the disc's middle, the
    /// nomograph beside its scales, OAE's templates) lets the press through to the map,
    /// so the map tools draw over it (OAE's layout says so in its comments).
    pub(super) fn sheet_drag_start(&mut self, ui: &Ui, x: f32, y: f32) -> bool {
        self.sheet_drag = None;
        let tree = &ui.tree;
        let items = &tree.layout.items;
        let drags = |i: usize| {
            items[i]
                .get("Drag")
                .is_some_and(|v| v.eq_ignore_ascii_case("true"))
        };
        for p in self.placed.iter().rev().filter(|p| p.rect.contains(x, y)) {
            let item = &items[p.node];
            if self.hot.contains_key(&item.id) {
                return false;
            }
            if !drags(p.node) || NOT_SHEET_PAGES.contains(&item.id.page()) {
                continue;
            }
            let picture = item.materials.iter().any(Option::is_some);
            let handle = !picture && tree.nodes[p.node].children.iter().any(|&c| drags(c));
            if !picture && !handle {
                continue;
            }
            let grip = tree.nodes[p.node].parent.filter(|&q| drags(q));
            let unit = grip.unwrap_or(p.node);
            match Instrument::of(item) {
                Some(Instrument::Protractor) => {
                    let r = p.rect;
                    let centre = (r.x + r.w * 0.5, r.y + r.h * 0.5);
                    match disc_part(centre, r.w.min(r.h) * 0.5, (x, y)) {
                        DiscPart::Outside => continue,
                        DiscPart::Ring => {
                            self.state.raise(unit);
                            self.sheet_drag = Some(SheetDrag::Turn {
                                disc: p.node,
                                centre,
                                start: (x, y),
                                base: self.state.turn(p.node),
                                scale: p.scale.max(1e-3),
                                moved: false,
                            });
                            return true;
                        }
                        DiscPart::Inside => {}
                    }
                }
                Some(Instrument::Nomograph) => {
                    let k = (p.rect.w / nomo::WIDTH).max(1e-3);
                    let (px, py) = ((x - p.rect.x) / k, (y - p.rect.y) / k);
                    if let Some(scale) = Nomograph::scale_near(px)
                        && on_scale(scale, py)
                    {
                        self.state.raise(unit);
                        self.nomograph.slide(scale, py);
                        self.sheet_drag = Some(SheetDrag::Slide {
                            scale,
                            rect: p.rect,
                        });
                        return true;
                    }
                }
                None => {}
            }
            if let Some(g) = grip
                && item.kind == ItemKind::StaticBitmap
                && self.lets_through(g, p.rect, (x, y))
            {
                return false;
            }
            self.state.raise(unit);
            self.sheet_drag = Some(SheetDrag::Move {
                unit,
                start: (x, y),
                base: self.state.node_offset(unit).unwrap_or((0.0, 0.0)),
                scale: p.scale.max(1e-3),
                moved: false,
            });
            return true;
        }
        false
    }

    /// A tool's static picture under its handle `grip` lets a press at `at` through to the
    /// map when it is the tool itself (at least twice the handle's area: not the handle's
    /// own wood) and the press is off the handle.
    fn lets_through(&self, grip: NodeIndex, rect: Rect, at: (f32, f32)) -> bool {
        let Some(g) = self.placed.iter().find(|q| q.node == grip).map(|q| q.rect) else {
            return true;
        };
        rect.w * rect.h >= 2.0 * g.w * g.h && !g.contains(at.0, at.1)
    }

    /// Moves, turns or slides what is in hand with the pointer; true while one is held.
    /// A sheet or disc moves only once the press has become a drag ([`drag_started`]).
    pub(super) fn sheet_drag_moved(&mut self, x: f32, y: f32) -> bool {
        let Some(d) = self.sheet_drag.as_mut() else {
            return false;
        };
        match *d {
            SheetDrag::Move {
                unit,
                start,
                base,
                scale,
                ref mut moved,
            } => {
                let (dx, dy) = (x - start.0, y - start.1);
                *moved |= drag_started(dx, dy, scale);
                if *moved {
                    let shift = (base.0 + dx / scale, base.1 + dy / scale);
                    self.state.set_node_offset(unit, Some(shift));
                }
            }
            SheetDrag::Turn {
                disc,
                centre,
                start,
                base,
                scale,
                ref mut moved,
            } => {
                *moved |= drag_started(x - start.0, y - start.1, scale);
                if *moved {
                    let turn = protractor_turn(centre, base, start, (x, y));
                    self.state.set_turn(disc, turn);
                }
            }
            SheetDrag::Slide { scale, rect } => {
                let k = (rect.w / nomo::WIDTH).max(1e-3);
                self.nomograph.slide(scale, (y - rect.y) / k);
            }
        }
        true
    }

    /// The nomograph's index line: speed, time and the distance it crosses.
    pub fn nomograph(&self) -> Nomograph {
        self.nomograph
    }

    /// What the protractor disc of `id` reads at its top index (degrees; 0 unturned), if
    /// it is drawn.
    pub fn protractor_reading(&self, ui: &Ui, id: ItemId) -> Option<f32> {
        let node = self
            .placed
            .iter()
            .find(|p| ui.tree.layout.items[p.node].id == id)?
            .node;
        Some(protractor_reading(self.state.turn(node)))
    }

    /// Draws the nomograph's index line with its three values beside the picture, and the
    /// protractor's reading above its disc while it turns; not over a sheet lying on top.
    pub(super) fn instrument_overlay(
        &self,
        ui: &mut Ui,
        placed: &[Placed],
        out: &mut Vec<DrawCmd>,
    ) {
        let turning = match self.sheet_drag {
            Some(SheetDrag::Turn { disc, .. }) => Some(disc),
            _ => None,
        };
        let mut texts: Vec<(String, Rect, f32)> = Vec::new();
        for (i, p) in placed.iter().enumerate() {
            let item = &ui.tree.layout.items[p.node];
            let kind = Instrument::of(item);
            if kind.is_none() || NOT_SHEET_PAGES.contains(&item.id.page()) {
                continue;
            }
            let covered = placed[i + 1..].iter().any(|q| {
                let it = &ui.tree.layout.items[q.node];
                it.get("Drag")
                    .is_some_and(|v| v.eq_ignore_ascii_case("true"))
                    && it.materials.iter().any(Option::is_some)
                    // Not the tool's own parts (its wood).
                    && (ui.tree.nodes[q.node].parent.is_none()
                        || ui.tree.nodes[q.node].parent != ui.tree.nodes[p.node].parent)
                    && q.rect.intersect(&p.rect).is_some()
            });
            if covered {
                continue;
            }
            let r = p.rect;
            match kind {
                Some(Instrument::Nomograph) => {
                    let k = r.w / nomo::WIDTH;
                    let ((x0, y0), (x1, y1)) = self.nomograph.ends();
                    let a = (r.x + x0 * k, r.y + y0 * k);
                    let b = (r.x + x1 * k, r.y + y1 * k);
                    pencil_line(a, b, (1.5 * k).max(1.0), out);
                    let n = self.nomograph;
                    let text = format!(
                        "{} kn|{} min|{} km",
                        figure(n.knots),
                        figure(n.minutes),
                        figure(n.km())
                    );
                    let y_mid = a.1 + (b.1 - a.1) * (nomo::X_KM - x0) / (x1 - x0);
                    let w = 70.0 * k.max(0.5);
                    let x = if r.right() + w < self.viewport.map_or(f32::MAX, |v| v.width) {
                        r.right() + 4.0
                    } else {
                        r.x - w - 4.0
                    };
                    texts.push((text, Rect::new(x, y_mid - 20.0 * k, w, 48.0 * k), k));
                }
                Some(Instrument::Protractor) if turning == Some(p.node) => {
                    let reading = protractor_reading(self.state.turn(p.node));
                    let k = r.w / 388.0;
                    texts.push((
                        format!("{reading:.0}"),
                        Rect::new(r.x, r.y - 18.0 * k.max(0.5), r.w, 16.0 * k.max(0.5)),
                        k,
                    ));
                }
                _ => {}
            }
        }
        if texts.is_empty() {
            return;
        }
        let font_id = ui
            .tree
            .layout
            .fonts
            .iter()
            .find(|f| f.path.to_ascii_lowercase().contains("pencil"))
            .or(ui.tree.layout.fonts.first())
            .map(|f| f.id);
        let Some(font) = font_id.and_then(|id| {
            ui.fonts
                .load(&ui.vfs, &ui.tree.layout, &mut ui.textures, id)
                .cloned()
        }) else {
            return;
        };
        for (text, rect, k) in texts {
            // Centred (flag 0x1) for the protractor's one figure, left for the readout.
            let flags = u32::from(!text.contains('|'));
            layout_text(
                &font,
                &text,
                rect,
                &TextStyle::new(flags | crate::draw::TEXT_NO_CLIP, k.clamp(0.5, 2.0), INK),
                out,
            );
        }
    }

    /// A press on a torpedo of the weapons page may start a drag.
    pub(super) fn weapon_drag_start(&mut self, ui: &Ui, hit: ItemId, x: f32, y: f32) {
        self.weapon_drag = None;
        let Some(&Hot::Weapon(group, slot)) = self.hot.get(&hit) else {
            return;
        };
        let Some(w) = self.model.weapons.as_ref() else {
            return;
        };
        if group.torpedo(w, usize::from(slot)).is_none() {
            return;
        }
        let Some(pict) = self.weapons_view.pict(group, usize::from(slot)) else {
            return;
        };
        let scale = self
            .placed
            .iter()
            .find(|p| ui.tree.layout.items[p.node].id == hit)
            .map_or(1.0, |p| p.scale)
            .max(1e-3);
        self.weapon_drag = Some(WeaponDrag {
            group,
            slot,
            pict,
            start: (x, y),
            scale,
            moved: false,
        });
    }

    /// Moves the dragged torpedo's picture with the pointer; true while a drag runs.
    pub(super) fn weapon_drag_moved(&mut self, x: f32, y: f32) -> bool {
        let Some(mut d) = self.weapon_drag else {
            return false;
        };
        let (dx, dy) = (x - d.start.0, y - d.start.1);
        d.moved |= drag_started(dx, dy, d.scale);
        if d.moved {
            self.state
                .set_offset(d.pict, Some((dx / d.scale, dy / d.scale)));
        }
        self.weapon_drag = Some(d);
        d.moved
    }

    /// Drops a dragged torpedo: a drop on another place sends
    /// [`PageCommand::MoveTorpedo`] (by store places); the picture springs back either way
    /// (the simulation moves the torpedo). False when no drag ran (a click).
    pub(super) fn weapon_drag_end(&mut self, ui: &Ui, x: f32, y: f32) -> bool {
        let Some(d) = self.weapon_drag.take() else {
            return false;
        };
        self.state.set_offset(d.pict, None);
        if !d.moved {
            return false;
        }
        let target = self
            .placed
            .iter()
            .rev()
            .filter(|p| p.rect.contains(x, y))
            .map(|p| ui.tree.layout.items[p.node].id)
            .filter(|&id| id != d.pict)
            .find_map(|id| match self.hot.get(&id) {
                Some(&Hot::Weapon(g, s)) => Some((g, s)),
                _ => None,
            });
        if let (Some((g, s)), Some(w)) = (target, self.model.weapons.as_ref()) {
            let from = d.group.place(w, usize::from(d.slot));
            let to = g.place(w, usize::from(s));
            if let (Some(from), Some(to)) = (from, to)
                && (d.group, from) != (g, to)
            {
                self.page_commands.push(PageCommand::MoveTorpedo {
                    from: (d.group, from as u8),
                    to: (g, to as u8),
                });
            }
        }
        true
    }

    /// The torpedo being dragged on the weapons page: (group, screen slot) and where the
    /// pointer went down (screen pixels), for tests and headless renders.
    pub fn weapon_drag(&self) -> Option<(weapons::WeaponGroup, u8, (f32, f32))> {
        self.weapon_drag
            .filter(|d| d.moved)
            .map(|d| (d.group, d.slot, d.start))
    }

    /// Whether something is being dragged: a chart sheet or map tool (moved, its disc
    /// turned or its index slid), a torpedo or a man of the crew page, once the press has
    /// become a drag (the window shows the data's `Drag` cursor meanwhile).
    pub fn dragging(&self) -> bool {
        let sheet = match self.sheet_drag {
            Some(SheetDrag::Move { moved, .. } | SheetDrag::Turn { moved, .. }) => moved,
            Some(SheetDrag::Slide { .. }) => true,
            None => false,
        };
        sheet || self.weapon_drag().is_some() || self.crew_drag.is_some_and(|d| d.moved)
    }
}

/// True when y (nomograph picture pixels) lies on a scale's printed span.
fn on_scale(scale: NomoScale, y: f32) -> bool {
    let (lo, hi) = match scale {
        NomoScale::Knots => nomo::KNOTS,
        NomoScale::Minutes => nomo::MINUTES,
        NomoScale::Km => nomo::KM,
    };
    let (a, b) = (Nomograph::y_of(scale, lo), Nomograph::y_of(scale, hi));
    (a - SCALE_MARGIN..=b + SCALE_MARGIN).contains(&y)
}

/// A figure as read off a log scale: two significant digits below 10, whole above.
fn figure(v: f32) -> String {
    if v < 1.0 {
        format!("{v:.2}")
    } else if v < 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.0}")
    }
}

/// A straight pencil line from `a` to `b` (screen pixels) as small squares.
fn pencil_line(a: (f32, f32), b: (f32, f32), width: f32, out: &mut Vec<DrawCmd>) {
    let len = (b.0 - a.0).hypot(b.1 - a.1);
    let steps = (len / (width * 0.5).max(0.5)).ceil().max(1.0) as usize;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        out.push(DrawCmd::Fill {
            dst: Rect::new(x - width * 0.5, y - width * 0.5, width, width),
            color: INK,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::placement::Viewport;
    use crate::screens::Input;
    use crate::tree::{CanvasPolicy, UiTree};
    use opensh_formats::menu::MenuLayout;

    /// A chart sheet follows the pointer only once the press has become a drag by the
    /// interface's rule (more than 4 layout pixels across or 3 down).
    #[test]
    fn a_sheet_moves_only_once_the_press_is_a_drag() {
        const L: &str = "[Main groups and pages]\r\n1=3F;Page layout\r\n\r\n\
            [G3F I1]\r\nType=1027\r\nItemID=0x3F000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\nName=Page layout\r\n\
            [G3F I2]\r\nType=1031\r\nItemID=0x3F000001\r\nParentID=0x3F000000\r\nPos=100,600,200,200\r\nName=Sheet\r\nDrag=true\r\nMat 0=sheet.tga\r\n";
        let mut ui = Ui {
            vfs: opensh_vfs::Vfs::default(),
            tree: UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto),
            strings: opensh_formats::menu::StringTable::default(),
            own: opensh_formats::menu::StringTable::default(),
            textures: crate::assets::TextureStore::default(),
            fonts: crate::assets::FontStore::default(),
            help: Default::default(),
        };
        let sheet = ui.tree.node(ItemId(0x3F00_0001)).unwrap();
        let mut hud = Hud::new(&ui);
        hud.update(&ui, super::super::HudModel::default());
        // Stock canvas at 768 lines: one screen pixel per layout pixel.
        hud.draw(&mut ui, Viewport::new(1024, 768));
        assert!(!hud.dragging());
        assert!(hud.handle(&ui, &Input::PointerDown { x: 150.0, y: 250.0 }));
        hud.handle(&ui, &Input::PointerMoved { x: 154.0, y: 253.0 });
        assert_eq!(hud.state.node_offset(sheet), None, "inside the box: stays");
        assert!(!hud.dragging(), "a press is no drag yet");
        hud.handle(&ui, &Input::PointerMoved { x: 150.0, y: 253.5 });
        assert_eq!(hud.state.node_offset(sheet), Some((0.0, 3.5)));
        assert!(hud.dragging(), "the drag cursor's state");
        hud.handle(&ui, &Input::PointerMoved { x: 151.0, y: 250.0 });
        assert_eq!(
            hud.state.node_offset(sheet),
            Some((1.0, 0.0)),
            "a drag stays one"
        );
        hud.handle(&ui, &Input::PointerUp { x: 151.0, y: 250.0 });
        assert!(!hud.dragging(), "let go");
    }
}
