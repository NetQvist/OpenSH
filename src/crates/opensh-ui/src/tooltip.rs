//! The pointer tooltip of the menu controls. A control (a picture array, button, check
//! box, slider, edit box or list) with `ToolTipText` and no `ToolTipBox` of its own shows
//! its text beside the pointer, and so does a static picture the layout gives a
//! `ToolTipText` (such as a weather meter's level pictures), on the HUD and on every
//! screen alike: once the pointer has rested on it for [`TIP_DELAY`] seconds the box
//! fades in over [`TIP_FADE`] seconds where the pointer is, stays there while the pointer
//! stays on the control, and fades out to be gone [`TIP_END`] seconds after the pointer came. A control with a
//! `ToolTipBox` shows its text in that box at once instead.
//!
//! The box is the layout's `Tool tip` group ([`TipLook`]): its `Tip box` picture and its
//! `Tip text` line, sized to the text and placed beside the pointer.

use opensh_formats::menu::{Item, ItemId, ItemKind, Rgba};

use crate::hud::find;
use crate::tree::{NodeIndex, Rect, UiTree};

/// The tooltip box's width beyond its text's measured width (layout pixels; *reference*).
pub const TIP_BOX_MARGIN: f32 = 8.0;

/// The pointer tooltip's look, read from the layout's top-level `Tool tip` group (*data*,
/// `menu_1024_768.ini` group `0x11000000`): the `Tip box` picture (its material,
/// `Display` mode and colour; stock, OAE and GWX `border.tga` nine-sliced, colour
/// `0xC8C8C8C8`) and the `Tip text` line (its font, colour and `TextFlags`; stock and OAE
/// font 1 in 170 × 22, GWX font 18 in 180 × 32).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TipLook {
    /// The `Tip box` picture (`None`: the group has none; the text is drawn alone).
    pub box_node: Option<NodeIndex>,
    /// The box's offset from the pointer, right and down (layout pixels).
    pub box_at: (f32, f32),
    /// The box's height (layout pixels; its width follows the text).
    pub box_height: f32,
    /// The text's offset from the pointer, right and down (layout pixels).
    pub text_at: (f32, f32),
    /// The text's height (layout pixels).
    pub text_height: f32,
    /// The text's font (layout font id).
    pub font: u32,
    /// The text's colour (`0xRRGGBBAA` as bytes).
    pub text_color: [u8; 4],
    /// The text's `TextFlags`.
    pub text_flags: u32,
}

impl TipLook {
    /// The `Tool tip` group of the layout (`None`: the layout has no such group, or it has
    /// no `Tip text`: no pointer tooltip is drawn). The items sit at their `Pos` from the
    /// pointer, x to the right and y downwards (*our reading* of the group's offsets: 0
    /// across and 32 down in all three sets, just under the 32-pixel cursor pictures); the
    /// group's own `Pos` is where it waits on the canvas and moves nothing.
    pub fn read(tree: &UiTree) -> Option<TipLook> {
        let group = (0..tree.nodes.len()).find(|&n| {
            tree.nodes[n].parent.is_none()
                && tree.layout.items[n].kind == ItemKind::Group
                && find::is_named(tree, n, "Tool tip")
        })?;
        let text = find::child(tree, group, "Tip text")?;
        let box_node = find::child(tree, group, "Tip box")
            .filter(|&b| tree.layout.items[b].materials.iter().any(Option::is_some));
        let place = |n: NodeIndex| {
            tree.layout.items[n]
                .pos
                .map_or(((0.0, 0.0), 0.0), |p| ((p.x, p.y), p.h))
        };
        let (text_at, text_height) = place(text);
        let (box_at, box_height) = box_node.map_or((text_at, text_height), place);
        let item = &tree.layout.items[text];
        Some(TipLook {
            box_node,
            box_at,
            box_height,
            text_at,
            text_height,
            font: item.font.unwrap_or(1),
            text_color: item.color.unwrap_or(Rgba::WHITE).to_bytes(),
            text_flags: item.text_flags.unwrap_or(0),
        })
    }

    /// The box and the text rectangles (screen pixels) for a text `text_width` font pixels
    /// wide shown for the pointer at `at` (screen pixels) on a page drawn at `scale`
    /// (canvas → screen): the box is the text's width plus [`TIP_BOX_MARGIN`] wide, the
    /// text as wide as the box; both move together to stay inside `screen` (w, h).
    pub fn rects(
        &self,
        text_width: f32,
        at: (f32, f32),
        scale: f32,
        screen: (f32, f32),
    ) -> (Rect, Rect) {
        let w = (text_width + TIP_BOX_MARGIN) * scale;
        let place = |off: (f32, f32), h: f32| {
            Rect::new(at.0 + off.0 * scale, at.1 + off.1 * scale, w, h * scale)
        };
        let (bx, tx) = (
            place(self.box_at, self.box_height),
            place(self.text_at, self.text_height),
        );
        let right = bx.right().max(tx.right());
        let bottom = bx.bottom().max(tx.bottom());
        let left = bx.x.min(tx.x);
        let top = bx.y.min(tx.y);
        let dx = (screen.0 - right).min(0.0).max(-left);
        let dy = (screen.1 - bottom).min(0.0).max(-top);
        let shift = |r: Rect| Rect::new(r.x + dx, r.y + dy, r.w, r.h);
        (shift(bx), shift(tx))
    }
}

/// Seconds the pointer rests on a control before its tooltip starts to show.
pub const TIP_DELAY: f32 = 0.5;
/// Seconds of the fade in (and of the fade out).
pub const TIP_FADE: f32 = 0.2;
/// Seconds after the pointer came by which the tooltip is gone.
pub const TIP_END: f32 = 7.5;

/// The tooltip's opacity `t` seconds after the pointer came onto the control.
pub fn tip_alpha(t: f32) -> f32 {
    if t <= TIP_DELAY || t >= TIP_END {
        0.0
    } else if t < TIP_DELAY + TIP_FADE {
        (t - TIP_DELAY) / TIP_FADE
    } else if t > TIP_END - TIP_FADE {
        (TIP_END - t) / TIP_FADE
    } else {
        1.0
    }
}

/// Whether an item of this kind is a control (static texts and pictures, groups, movies
/// and bars take no tooltip).
pub fn is_control(kind: ItemKind) -> bool {
    matches!(
        kind,
        ItemKind::BitmapArray
            | ItemKind::Button
            | ItemKind::CheckBox
            | ItemKind::Slider
            | ItemKind::EditBox
            | ItemKind::Radio
            | ItemKind::ListBox
            | ItemKind::ScrollText
            | ItemKind::HorizListBox
    )
}

/// Whether an item may show a pointer tooltip: a control, or a static picture whose
/// layout gives it a `ToolTipText` (a picture without one never hides a control's tip).
pub fn has_pointer_tip(item: &Item) -> bool {
    is_control(item.kind)
        || (item.kind == ItemKind::StaticBitmap && item.tooltip_text.is_some_and(|t| t > 0))
}

/// The string id of a node's pointer tooltip: the `ToolTipText` of a control, or of a
/// static picture that has one ([`has_pointer_tip`]), when it names no `ToolTipBox`.
pub fn pointer_text(tree: &UiTree, n: NodeIndex) -> Option<u32> {
    let item = &tree.layout.items[n];
    if !has_pointer_tip(item) || find::tooltip_box(tree, n).is_some() {
        return None;
    }
    item.tooltip_text.filter(|&t| t > 0)
}

/// The control under the pointer and how long it has been there.
#[derive(Debug, Clone, Default)]
pub struct PointerTip {
    item: Option<ItemId>,
    time: f32,
    at: Option<(f32, f32)>,
}

impl PointerTip {
    /// The control under the pointer (`None`: none with a pointer tooltip); a new one
    /// starts the wait again.
    pub fn hover(&mut self, item: Option<ItemId>) {
        if self.item != item {
            self.item = item;
            self.time = 0.0;
            self.at = None;
        }
    }

    /// Advances the wait by `dt` seconds.
    pub fn tick(&mut self, dt: f32) {
        if self.item.is_some() {
            self.time += dt.max(0.0);
        }
    }

    /// The control whose tooltip may show.
    pub fn item(&self) -> Option<ItemId> {
        self.item
    }

    /// Where the box goes (the pointer when it started to show) and its opacity; `None`
    /// while nothing shows.
    pub fn show(&mut self, pointer: (f32, f32)) -> Option<((f32, f32), f32)> {
        let alpha = tip_alpha(self.time);
        if self.item.is_none() || alpha <= 0.0 {
            self.at = None;
            return None;
        }
        Some((*self.at.get_or_insert(pointer), alpha))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltip_waits_fades_and_ends() {
        assert_eq!(tip_alpha(0.0), 0.0);
        assert_eq!(tip_alpha(0.5), 0.0);
        assert!((tip_alpha(0.6) - 0.5).abs() < 1e-4);
        assert_eq!(tip_alpha(1.0), 1.0);
        assert_eq!(tip_alpha(7.0), 1.0);
        assert!((tip_alpha(7.4) - 0.5).abs() < 1e-4);
        assert_eq!(tip_alpha(7.5), 0.0);
        assert_eq!(tip_alpha(20.0), 0.0);
    }

    #[test]
    fn tooltip_stays_where_it_appeared() {
        let mut tip = PointerTip::default();
        tip.hover(Some(ItemId(7)));
        tip.tick(0.4);
        assert!(tip.show((10.0, 10.0)).is_none());
        tip.tick(0.4);
        let (at, a) = tip.show((20.0, 20.0)).unwrap();
        assert_eq!(at, (20.0, 20.0));
        assert!(a > 0.9);
        assert_eq!(tip.show((30.0, 30.0)).unwrap().0, (20.0, 20.0));
        tip.hover(Some(ItemId(8)));
        assert!(tip.show((30.0, 30.0)).is_none());
        // The same control again keeps its wait; leaving it ends the tooltip.
        tip.tick(1.0);
        tip.hover(Some(ItemId(8)));
        assert!(tip.show((30.0, 30.0)).is_some());
        tip.hover(None);
        tip.tick(1.0);
        assert_eq!(tip.item(), None);
        assert!(tip.show((30.0, 30.0)).is_none());
    }

    #[test]
    fn controls_and_titled_pictures_without_a_box_take_a_pointer_tooltip() {
        use crate::tree::CanvasPolicy;
        use opensh_formats::menu::MenuLayout;
        const L: &str = "[G31 I1]\r\nType=1027\r\nItemID=0x31000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
            [G31 I2]\r\nType=1032\r\nItemID=0x31000001\r\nParentID=0x31000000\r\nPos=0,700,50,20\r\nToolTipText=5\r\n\
            [G31 I3]\r\nType=1032\r\nItemID=0x31000002\r\nParentID=0x31000000\r\nPos=0,600,50,20\r\nToolTipText=6\r\nToolTipBox=0x31000005\r\n\
            [G31 I4]\r\nType=1030\r\nItemID=0x31000003\r\nParentID=0x31000000\r\nPos=0,500,50,20\r\nToolTipText=7\r\n\
            [G31 I5]\r\nType=1031\r\nItemID=0x31000004\r\nParentID=0x31000000\r\nPos=0,400,50,20\r\nToolTipText=0\r\n\
            [G31 I6]\r\nType=1029\r\nItemID=0x31000005\r\nParentID=0x31000000\r\nPos=0,300,50,20\r\n\
            [G31 I7]\r\nType=1030\r\nItemID=0x31000006\r\nParentID=0x31000000\r\nPos=0,200,50,20\r\n";
        let tree = UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto);
        let text = |id: u32| pointer_text(&tree, tree.node(ItemId(id)).expect("item"));
        assert_eq!(text(0x3100_0001), Some(5), "a button");
        assert_eq!(text(0x3100_0002), None, "its own box shows it");
        assert_eq!(
            text(0x3100_0003),
            Some(7),
            "a picture with a text of its own"
        );
        assert_eq!(text(0x3100_0004), None, "no text");
        assert_eq!(text(0x3100_0005), None);
        assert_eq!(text(0x3100_0006), None, "a picture without a text");
        let item = |id: u32| &tree.layout.items[tree.node(ItemId(id)).expect("item")];
        assert!(has_pointer_tip(item(0x3100_0003)));
        assert!(
            !has_pointer_tip(item(0x3100_0006)),
            "never hides a control's tip"
        );
        for kind in [
            ItemKind::BitmapArray,
            ItemKind::Button,
            ItemKind::CheckBox,
            ItemKind::Slider,
            ItemKind::EditBox,
            ItemKind::Radio,
            ItemKind::ListBox,
            ItemKind::ScrollText,
            ItemKind::HorizListBox,
        ] {
            assert!(is_control(kind), "{kind:?}");
        }
        for kind in [
            ItemKind::Page,
            ItemKind::Group,
            ItemKind::StaticText,
            ItemKind::StaticBitmap,
            ItemKind::Movie,
            ItemKind::ProgressBar,
        ] {
            assert!(!is_control(kind), "{kind:?}");
        }
    }
}
