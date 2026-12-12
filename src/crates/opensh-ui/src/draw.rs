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
use crate::state::{Interaction, Placed, UiState, is_interactive};
use crate::tree::{NodeIndex, Rect};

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

/// Clips a source rectangle to the texture and shrinks the destination by the same
/// proportions (a crop running off the image is cut, not stretched). A negative source
/// width or height mirrors the image (crops like `u, v, -1.0, 1.0` reuse one corner piece
/// for the opposite corner); the result keeps the sign.
fn clip_source(src: Rect, dst: Rect, tw: f32, th: f32) -> Option<(Rect, Rect)> {
    fn axis(s0: f32, sw: f32, limit: f32) -> Option<(f32, f32, f32, f32)> {
        if sw == 0.0 {
            return None;
        }
        let (lo, hi) = if sw > 0.0 {
            (s0, s0 + sw)
        } else {
            (s0 + sw, s0)
        };
        let (c0, c1) = (lo.max(0.0), hi.min(limit));
        if c1 <= c0 {
            return None;
        }
        let f0 = (c0 - s0) / sw;
        let f1 = (c1 - s0) / sw;
        let (fmin, fmax) = (f0.min(f1), f0.max(f1));
        // New signed start/size and the destination fractions.
        Some((s0 + fmin * sw, (fmax - fmin) * sw, fmin, fmax))
    }
    let (sx, sw, fx0, fx1) = axis(src.x, src.w, tw)?;
    let (sy, sh, fy0, fy1) = axis(src.y, src.h, th)?;
    Some((
        Rect::new(sx, sy, sw, sh),
        Rect::new(
            dst.x + fx0 * dst.w,
            dst.y + fy0 * dst.h,
            (fx1 - fx0) * dst.w,
            (fy1 - fy0) * dst.h,
        ),
    ))
}

/// Horizontal text alignment from `TextFlags` (our reading, Likely: bit 0 centre, bit 1
/// right, bit 2 vertical centre; see `documentation/ui.md`).
fn text_align(flags: u32) -> (f32, f32) {
    let h = if flags & 2 != 0 {
        1.0
    } else if flags & 1 != 0 {
        0.5
    } else {
        0.0
    };
    let v = if flags & 4 != 0 { 0.5 } else { 0.0 };
    (h, v)
}

/// Splits menu text into lines of cp1252 codes: `|` breaks lines (markup after `|` is
/// not decoded yet), characters outside cp1252 become `?`.
pub fn text_lines(text: &str) -> Vec<Vec<u8>> {
    text.split('|')
        .map(|line| {
            line.chars()
                .map(|c| encode_cp1252_char(c).unwrap_or(b'?'))
                .collect()
        })
        .collect()
}

/// Emits glyph quads for `text` inside `rect` (screen pixels, font scaled by `scale`).
pub fn layout_text(
    font: &BitmapFont,
    text: &str,
    rect: Rect,
    flags: u32,
    scale: f32,
    tint: [u8; 4],
    out: &mut Vec<DrawCmd>,
) {
    let lines = text_lines(text);
    let lh = font.line_height * scale;
    let (ha, va) = text_align(flags);
    let total_h = lh * lines.len() as f32;
    let mut y = rect.y + (rect.h - total_h) * va;
    for codes in &lines {
        let width = font.line_width(codes) * scale;
        let mut pen = rect.x + (rect.w - width) * ha;
        for &c in codes {
            if let Some(g) = font.glyph(c) {
                out.push(DrawCmd::Image {
                    texture: font.texture,
                    src: Rect::new(g.x, g.y, g.w, g.h),
                    dst: Rect::new(pen, y, g.w * scale, g.h * scale),
                    tint,
                    clip: None,
                });
            }
            pen += font.advance(c) * scale;
        }
        y += lh;
    }
}

impl Ui {
    /// Lays out and draws `pages` (bottom to top) for `viewport`, loading textures and
    /// fonts on first use. `overrides` replace derived anchors of HUD pieces.
    pub fn draw(
        &mut self,
        pages: &[NodeIndex],
        viewport: Viewport,
        state: &UiState,
        overrides: &HashMap<ItemId, Anchor>,
    ) -> DrawList {
        let mut list = DrawList::default();
        for &page in pages {
            let placement = PagePlacement::new(&self.tree, page, viewport, overrides);
            let backdrop = (placement.mode == PageMode::Screen)
                .then(|| backdrop(&self.tree, page))
                .flatten();
            let order = self.tree.subtree(page);
            let mut hidden: Vec<bool> = vec![false; self.tree.nodes.len()];
            for node in order {
                let parent_hidden = self.tree.nodes[node].parent.is_some_and(|p| hidden[p]);
                let id = self.tree.layout.items[node].id;
                if parent_hidden || !state.is_visible(id) {
                    hidden[node] = true;
                    continue;
                }
                let Some(canvas_rect) = self.tree.nodes[node].rect else {
                    continue;
                };
                let anchor = placement.anchor_of(&self.tree, node);
                let rect = placement.to_screen(&canvas_rect, anchor);
                list.placed.push(Placed { node, rect });
                self.draw_item(
                    node,
                    canvas_rect,
                    rect,
                    placement.scale,
                    state,
                    &mut list.cmds,
                );
                if Some(node) == backdrop {
                    list.cmds.push(DrawCmd::ExtendEdges {
                        content: placement.content,
                    });
                }
            }
        }
        list
    }

    /// Text colour: `Color` times the state colour (`StatesColors`, for interactive
    /// items falling back to `CmdStatesColors`). Bitmaps use `Color` alone: the state
    /// colours of icon buttons are black for "selectable" (`0xFF`), which only makes
    /// sense for text on paper; the original shows those icons untinted (observed HUD).
    fn text_tint(&self, item: &Item, interaction: Interaction, stateful: bool) -> [u8; 4] {
        let base = item.color.unwrap_or(Rgba::WHITE).to_bytes();
        let states = item.states_colors.or(if stateful {
            self.tree.layout.cmd_states_colors
        } else {
            None
        });
        match states {
            Some(s) => mul(base, s[interaction as usize].to_bytes()),
            None => base,
        }
    }

    fn draw_item(
        &mut self,
        node: NodeIndex,
        canvas_rect: Rect,
        rect: Rect,
        scale: f32,
        state: &UiState,
        out: &mut Vec<DrawCmd>,
    ) {
        let item = &self.tree.layout.items[node];
        let interactive = is_interactive(&self.tree, node);
        let interaction = if interactive {
            state.interaction(item.id)
        } else {
            Interaction::Normal
        };
        let tint = item.color.unwrap_or(Rgba::WHITE).to_bytes();
        let text_tint = self.text_tint(item, interaction, interactive);
        // Which material slot shows.
        let slot = match item.kind {
            ItemKind::Group | ItemKind::Page => return,
            ItemKind::BitmapArray => Some(state.value(item.id)),
            ItemKind::Button => [interaction as usize, 1, 0]
                .into_iter()
                .find(|&i| item.materials.get(i).is_some_and(Option::is_some)),
            ItemKind::CheckBox | ItemKind::Radio => Some(usize::from(state.is_selected(item.id))),
            _ => Some(0),
        };
        let material = slot
            .and_then(|i| item.materials.get(i))
            .and_then(Option::as_ref)
            .cloned();
        if item.kind == ItemKind::Movie
            || material
                .as_ref()
                .is_some_and(|m| m.path.to_ascii_lowercase().ends_with(".bik"))
        {
            // Videos are not decoded: leave the area to what lies beneath.
        } else if let Some(mat) = material
            && let Some(tex) = self.textures.load(&self.vfs, &mat.path)
            && let Some(t) = self.textures.get(tex)
        {
            let (tw, th) = (t.width() as f32, t.height() as f32);
            let (u, v, w, h) = mat
                .crop
                .map_or((0.0, 0.0, 1.0, 1.0), |c| (c[0], c[1], c[2], c[3]));
            let src = if item.display == Some(0) {
                // "No stretch": texels 1:1 with canvas pixels from the crop origin; the
                // crop's size fields are then mostly 1.0 (`documentation/ui.md`).
                Rect::new(u * tw, v * th, canvas_rect.w, canvas_rect.h)
            } else {
                Rect::new(u * tw, v * th, w * tw, h * th)
            };
            if let Some((src, dst)) = clip_source(src, rect, tw, th) {
                out.push(DrawCmd::Image {
                    texture: tex,
                    src,
                    dst,
                    tint,
                    clip: None,
                });
            }
        }
        // Text.
        let item = &self.tree.layout.items[node];
        let text = item
            .text
            .and_then(|id| self.strings.get(id))
            // `;` separates alternatives inside a value (`Kts;knots`, `M;Medium`); which
            // one the original shows is open, we take the first (fits the small boxes).
            .map(|s| s.split(';').next().unwrap_or(s))
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string);
        if let (Some(text), Some(font_id)) = (text, item.font) {
            let flags = item.text_flags.unwrap_or(0);
            if let Some(font) =
                self.fonts
                    .load(&self.vfs, &self.tree.layout, &mut self.textures, font_id)
            {
                // Trailing blanks count: right-aligned titles end short of their box (observed).
                layout_text(font, &text, rect, flags, scale, text_tint, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::off::{Font, Glyph};

    #[test]
    fn text_alignment_and_lines() {
        let glyphs = vec![Glyph {
            code: b'A',
            x: 0,
            y: 0,
            width: 4,
            height: 6,
        }];
        let font = BitmapFont::new(&Font { flag: 0, glyphs }, TextureId(0), 8, 8);
        let mut out = Vec::new();
        // Right aligned + vertical centre, two lines, scale 2.
        layout_text(
            &font,
            "A|AA",
            Rect::new(0.0, 0.0, 100.0, 40.0),
            0x6,
            2.0,
            [255; 4],
            &mut out,
        );
        let dst: Vec<Rect> = out
            .iter()
            .map(|c| match c {
                DrawCmd::Image { dst, .. } => *dst,
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(dst.len(), 3);
        // Line height 12, two lines = 24 in a 40 box -> top 8.
        assert_eq!(dst[0], Rect::new(92.0, 8.0, 8.0, 12.0));
        // One glyph width only, so the face counts as fixed pitch (no letter spacing):
        // "AA" is 8 font px = 16 -> starts at 84.
        assert_eq!(dst[1].x, 84.0);
        assert_eq!(dst[1].y, 20.0);
        assert_eq!(text_align(0x1), (0.5, 0.0));
        assert_eq!(text_align(0x0), (0.0, 0.0));
        assert_eq!(text_lines("a€|b"), vec![vec![b'a', 0x80], vec![b'b']]);
    }

    #[test]
    fn source_clipping_keeps_scale() {
        let (s, d) = clip_source(
            Rect::new(96.0, 0.0, 64.0, 32.0),
            Rect::new(10.0, 10.0, 128.0, 64.0),
            128.0,
            128.0,
        )
        .unwrap();
        assert_eq!(s, Rect::new(96.0, 0.0, 32.0, 32.0));
        assert_eq!(d, Rect::new(10.0, 10.0, 64.0, 64.0));
        assert!(clip_source(Rect::new(200.0, 0.0, 8.0, 8.0), d, 128.0, 128.0).is_none());
        // Mirrored: starts at 32 and runs left past 0; the visible half maps to the
        // destination's left half and stays mirrored.
        let (s, d) = clip_source(
            Rect::new(32.0, 0.0, -64.0, 8.0),
            Rect::new(0.0, 0.0, 64.0, 8.0),
            128.0,
            128.0,
        )
        .unwrap();
        assert_eq!(s, Rect::new(32.0, 0.0, -32.0, 8.0));
        assert_eq!(d, Rect::new(0.0, 0.0, 32.0, 8.0));
    }

    #[test]
    fn tint_multiplies() {
        assert_eq!(
            mul([255, 128, 0, 255], [255, 255, 255, 128]),
            [255, 128, 0, 128]
        );
    }
}
