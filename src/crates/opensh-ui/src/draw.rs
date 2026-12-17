//! Turns pages into a renderer-neutral draw list: textured quads with crop rectangles and
//! tints, solid fills, and the screen rectangles of placed items for hit-testing.
//!
//! The list is in screen pixels; a backend (the CPU [`crate::raster`] today, a GPU pass
//! later) only has to draw quads in order with premultiplied alpha.

use std::collections::HashMap;

use opensh_formats::menu::{Item, ItemId, ItemKind, Rgba};
use opensh_formats::text::encode_cp1252_char;

use crate::Ui;
use crate::assets::{BitmapFont, TextureId};
use crate::placement::{Anchor, PageMode, PagePlacement, Viewport, backdrop};
use crate::state::{ButtonLook, Interaction, Placed, UiState, is_interactive};
use crate::tree::{NodeIndex, Rect};
use crate::widgets::{self, Display};

mod geometry;
mod item;
mod page;
mod text;

use geometry::*;
use page::*;
pub use text::*;

/// One drawing command. Colours are sRGB with straight alpha.
#[derive(Debug, Clone, PartialEq)]
pub enum DrawCmd {
    /// A textured quad: `src` in level-0 texels (top-left origin) is mapped onto `dst`
    /// and multiplied by `tint`. Samples never read outside `src`. A negative `src`
    /// width/height mirrors (`src.x` is then the texel edge drawn at `dst.x`).
    Image {
        /// Texture.
        texture: TextureId,
        /// Source rectangle in texels.
        src: Rect,
        /// Destination on screen.
        dst: Rect,
        /// Multiplier.
        tint: [u8; 4],
        /// Optional screen clip.
        clip: Option<Rect>,
    },
    /// A textured quad turned `degrees` clockwise about `pivot` (screen pixels): `src`
    /// mapped onto `dst` as [`DrawCmd::Image`], then turned (`Display=5` items: needles,
    /// bearing rings, knobs). Both backends turn it while drawing (the GPU per pixel,
    /// `opensh_gfx::ui2d::UiCommand::Rotated`); no rotated copy of the texture is made.
    Rotated {
        /// Texture.
        texture: TextureId,
        /// Source rectangle in texels.
        src: Rect,
        /// Destination on screen before the turn.
        dst: Rect,
        /// Centre of the turn on screen.
        pivot: [f32; 2],
        /// Clockwise turn in degrees.
        degrees: f32,
        /// Multiplier.
        tint: [u8; 4],
        /// Optional screen clip (applies after the turn).
        clip: Option<Rect>,
    },
    /// Fill the screen outside `content` with a darkened continuation of the pixels drawn
    /// so far at its edges (ADR 0008 side areas). Emitted right after a page's backdrop,
    /// so later items (markers, pop-ups) do not leak into the side areas.
    ExtendEdges {
        /// The page's screen rectangle.
        content: Rect,
    },
    /// A solid rectangle.
    Fill {
        /// Destination on screen.
        dst: Rect,
        /// Colour.
        color: [u8; 4],
    },
}

/// A frame of 2D interface: what to draw and where each item landed.
#[derive(Debug, Clone, Default)]
pub struct DrawList {
    /// Commands in draw order.
    pub cmds: Vec<DrawCmd>,
    /// Screen rectangles of every placed item, in draw order (for hit-testing).
    pub placed: Vec<Placed>,
}

fn mul(a: [u8; 4], b: [u8; 4]) -> [u8; 4] {
    std::array::from_fn(|i| ((u16::from(a[i]) * u16::from(b[i]) + 127) / 255) as u8)
}

/// The centre of a `Display=5` item's turn: the middle of its screen rectangle.
pub fn rotation_pivot(rect: Rect) -> [f32; 2] {
    [rect.x + rect.w * 0.5, rect.y + rect.h * 0.5]
}

/// A page's nodes in draw order: the tree's order with each raised node's subtree
/// (`UiState::raise`, back to front) moved to the end. Parents still come before their
/// children, so shifts and hiding inherit as before.
pub fn front_order(
    tree: &crate::tree::UiTree,
    page: NodeIndex,
    front: &[NodeIndex],
) -> Vec<NodeIndex> {
    let mut order = tree.subtree(page);
    for &raised in front {
        if raised == page || tree.nodes.get(raised).is_none_or(|n| n.root != page) {
            continue;
        }
        let Some(at) = order.iter().position(|&n| n == raised) else {
            continue;
        };
        // A subtree is contiguous in the depth-first order: the raised node and what
        // follows it while the nodes descend from it.
        let descends = |mut n: NodeIndex| loop {
            if n == raised {
                return true;
            }
            match tree.nodes[n].parent {
                Some(p) => n = p,
                None => return false,
            }
        };
        let len = order[at..].iter().take_while(|&&n| descends(n)).count();
        let moved: Vec<NodeIndex> = order.drain(at..at + len).collect();
        order.extend(moved);
    }
    order
}

/// Moves each lowered node's subtree (`UiState::lower`, in the order lowered) to just
/// after its parent in a page's draw order: drawn under its siblings, still after the
/// parent, so shifts and hiding inherit as before.
pub fn lower_in_order(
    tree: &crate::tree::UiTree,
    order: &mut Vec<NodeIndex>,
    page: NodeIndex,
    back: &[NodeIndex],
) {
    for &lowered in back {
        let Some(parent) = tree
            .nodes
            .get(lowered)
            .filter(|n| n.root == page)
            .and_then(|n| n.parent)
        else {
            continue;
        };
        let Some(at) = order.iter().position(|&n| n == lowered) else {
            continue;
        };
        let descends = |mut n: NodeIndex| loop {
            if n == lowered {
                return true;
            }
            match tree.nodes[n].parent {
                Some(p) => n = p,
                None => return false,
            }
        };
        let len = order[at..].iter().take_while(|&&n| descends(n)).count();
        let moved: Vec<NodeIndex> = order.drain(at..at + len).collect();
        let Some(p) = order.iter().position(|&n| n == parent) else {
            order.splice(at..at, moved);
            continue;
        };
        order.splice(p + 1..p + 1, moved);
    }
}

#[cfg(test)]
mod tests;
