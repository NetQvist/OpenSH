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
    /// `opensh_render::UiCommand::Rotated`); no rotated copy of the texture is made.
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

/// Clips a source rectangle to the texture and shrinks the destination by the same
/// proportions (a crop running off the image is cut, not stretched). A negative source
/// width or height mirrors the image (crops like `u, v, -1.0, 1.0` reuse one corner piece
/// for the opposite corner); the result keeps the sign. A mirrored span lying wholly
/// before the texture's start wraps round to its far edge (the weapons page's bow-facing
/// torpedo pictures crop `0, v, -1, h`: the whole row, mirrored).
fn clip_source(src: Rect, dst: Rect, tw: f32, th: f32) -> Option<(Rect, Rect)> {
    fn axis(s0: f32, sw: f32, limit: f32) -> Option<(f32, f32, f32, f32)> {
        if sw == 0.0 {
            return None;
        }
        let s0 = if sw < 0.0 && s0 <= 0.0 && s0 + sw < 0.0 {
            s0 + limit
        } else {
            s0
        };
        let (lo, hi) = if sw > 0.0 {
            (s0, s0 + sw)
        } else {
            (s0 + sw, s0)
        };
        // A span past an edge by less than a texel is the crop's rounding (the stock
        // binoculars' quarter pieces crop `0.00195313, 0, 1, 1` of a 256-texel picture):
        // it reads the edge texels and keeps its whole destination. Cut, the piece fell
        // short of its mirrored twin and left a seam between them.
        let (lo, hi) = (
            if (-1.0..0.0).contains(&lo) { 0.0 } else { lo },
            if hi > limit && hi < limit + 1.0 {
                limit
            } else {
                hi
            },
        );
        let (s0, sw) = if sw > 0.0 {
            (lo, hi - lo)
        } else {
            (hi, lo - hi)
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

/// A picture's destination with its edges on whole screen pixels, as the original's
/// pictures lay at its native resolution: pieces that meet on the canvas (the stock
/// binoculars' quarters, sliced frames) then meet on screen at any scale. With
/// fractional edges each covered part of the shared pixel and the two partial
/// coverages let the background show through a 1-px seam. Kept as it is when it would
/// round to nothing.
fn snap_to_pixels(dst: Rect) -> Rect {
    let (x0, y0) = (dst.x.round(), dst.y.round());
    let (x1, y1) = ((dst.x + dst.w).round(), (dst.y + dst.h).round());
    if x1 > x0 && y1 > y0 {
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    } else {
        dst
    }
}

/// Splits a 1:1 source that starts inside the texture and runs off its right or bottom
/// edge into pieces that continue at the opposite edge (texture wrap), with the matching
/// destination pieces. Sources inside the texture come back unchanged.
fn wrap_pieces(src: Rect, dst: Rect, tw: f32, th: f32) -> Vec<(Rect, Rect)> {
    fn axis(s0: f32, sw: f32, limit: f32) -> Vec<(f32, f32, f32, f32)> {
        // (source start, source length, destination fraction start, fraction length)
        if sw <= 0.0 || s0 < 0.0 || s0 >= limit || s0 + sw <= limit + 0.5 || sw > limit {
            return vec![(s0, sw, 0.0, 1.0)];
        }
        let first = limit - s0;
        vec![
            (s0, first, 0.0, first / sw),
            (0.0, sw - first, first / sw, (sw - first) / sw),
        ]
    }
    let mut out = Vec::new();
    for (sx, sw, fx, fw) in axis(src.x, src.w, tw) {
        for (sy, sh, fy, fh) in axis(src.y, src.h, th) {
            out.push((
                Rect::new(sx, sy, sw, sh),
                Rect::new(
                    dst.x + fx * dst.w,
                    dst.y + fy * dst.h,
                    fw * dst.w,
                    fh * dst.h,
                ),
            ));
        }
    }
    out
}

/// `TextFlags` bit: wrap words to the box (multi-line boxes: briefings, scroll texts,
/// dialog messages; Likely, `notes/formats/menu-ini/README.md`).
pub const TEXT_WRAP: u32 = 0x10;
/// `TextFlags` bit: bottom alignment (labels under tab icons; Likely).
pub const TEXT_BOTTOM: u32 = 0x8;
/// `TextFlags` bit seen on the main-menu ticker (a zero-width text at the right page
/// edge) and on some check boxes; OpenSH scrolls zero-width static texts with it from the
/// right (observed ticker). Meaning otherwise Unknown.
pub const TEXT_TICKER: u32 = 0x20;
/// Ticker speed in canvas pixels per second (ours; the observed ticker moves slowly).
pub const TICKER_SPEED: f32 = 60.0;
/// Seconds an animated scroll's text (`1043`, the credits page's `Scroll`) takes to rise
/// one line (the observer: about half a second per line); the speed follows the font's
/// line height.
pub const ANIM_SCROLL_LINE_SECONDS: f32 = 0.5;

/// Opacity (0..1) of a scrolling line whose centre is at `y`, in the box from `top` to
/// `bottom`: a ramp one `line` high up from nothing at the bottom edge and down to nothing
/// at the top edge (lines fade in at the bottom and out at the top).
pub fn scroll_fade(y: f32, top: f32, bottom: f32, line: f32) -> f32 {
    if line <= 0.0 {
        return 1.0;
    }
    (((bottom - y) / line).min((y - top) / line)).clamp(0.0, 1.0)
}
/// The largest one-colour swatch texture (texels a side): every interface texture this
/// small in the three data sets is a plain panel colour (`bkgr`, `bb00`, `bgr00`, GWX
/// `bg-d`), drawn over the whole item (`draw_bitmap`).
const SWATCH_MAX: f32 = 8.0;

/// Text alignment from `TextFlags` (our reading, Likely: bit 0 centre, bit 1 right, bit 2
/// vertical centre, bit 3 bottom; see `documentation/ui/README.md`).
fn text_align(flags: u32) -> (f32, f32) {
    let h = if flags & 2 != 0 {
        1.0
    } else if flags & 1 != 0 {
        0.5
    } else {
        0.0
    };
    let v = if flags & 4 != 0 {
        0.5
    } else if flags & TEXT_BOTTOM != 0 {
        1.0
    } else {
        0.0
    };
    (h, v)
}

fn cp1252(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| encode_cp1252_char(c).unwrap_or(b'?'))
        .collect()
}

/// Splits menu text into lines of cp1252 codes: `|` breaks lines, `||` leaves a blank
/// line (no other markup follows `|` in the string tables: the capitals seen after it
/// start words, e.g. `FORE|TUBES`); characters outside cp1252 become `?`.
pub fn text_lines(text: &str) -> Vec<Vec<u8>> {
    text.split('|').map(cp1252).collect()
}

/// Lines of `text` for a box `width` font pixels wide: `|` breaks, and with `wrap` words
/// move to the next line when they would cross the width (a word longer than the box
/// stays on its own line).
pub fn wrap_lines(font: &BitmapFont, text: &str, width: f32, wrap: bool) -> Vec<Vec<u8>> {
    wrap_paragraphs(font, text, width, wrap)
        .into_iter()
        .map(|(_, line)| line)
        .collect()
}

/// [`wrap_lines`] with the index of the `|`-separated paragraph each line comes from.
pub fn wrap_paragraphs(
    font: &BitmapFont,
    text: &str,
    width: f32,
    wrap: bool,
) -> Vec<(usize, Vec<u8>)> {
    let mut out = Vec::new();
    for (p, para) in text_lines(text).into_iter().enumerate() {
        if !wrap || font.line_width(&para) <= width {
            out.push((p, para));
            continue;
        }
        let mut line: Vec<u8> = Vec::new();
        for word in para.split(|&c| c == b' ') {
            if line.is_empty() {
                line.extend_from_slice(word);
                continue;
            }
            let mut candidate = line.clone();
            candidate.push(b' ');
            candidate.extend_from_slice(word);
            if font.line_width(&candidate) <= width {
                line = candidate;
            } else {
                out.push((p, std::mem::take(&mut line)));
                line.extend_from_slice(word);
            }
        }
        out.push((p, line));
    }
    out
}

/// How a text is laid out in its box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    /// `TextFlags` (alignment, wrap).
    pub flags: u32,
    /// Canvas → screen scale (the bitmap fonts are drawn at canvas size times this).
    pub scale: f32,
    /// Colour.
    pub tint: [u8; 4],
    /// Screen clip (wrapped texts clip to their box).
    pub clip: Option<Rect>,
    /// Lines scrolled off the top.
    pub first_line: usize,
    /// Horizontal shift in screen pixels (ticker).
    pub shift_x: f32,
    /// Paragraphs from this index on use the second colour (a log's newest message).
    pub highlight: Option<(usize, [u8; 4])>,
    /// Tab stops every this many font pixels: a run of TABs moves the pen to the next one
    /// (the help page's key column, [`crate::state::UiState::set_text_tab`]); `None`: a TAB
    /// is a code like any other.
    pub tab: Option<f32>,
    /// A second column for the line's second run of TABs (the damage page's time column);
    /// `None`: every run goes to `tab`.
    pub tab_second: Option<f32>,
}

impl TextStyle {
    /// A style with the given flags, scale and colour.
    pub fn new(flags: u32, scale: f32, tint: [u8; 4]) -> TextStyle {
        TextStyle {
            flags,
            scale,
            tint,
            clip: None,
            first_line: 0,
            shift_x: 0.0,
            highlight: None,
            tab: None,
            tab_second: None,
        }
    }
}

/// The front end's pointer tooltip ([`Ui::cursor_tooltip`]), measured on the observed
/// office screens (`notes/observed/career/career-menus.md`): the box's top-left corner from
/// the pointer's tip (canvas units of a 1024x768 page), the text's padding inside the box,
/// and the colours (a 1 px grey frame, a near-opaque black box, light grey text).
pub const TOOLTIP_OFFSET: (f32, f32) = (23.0, 8.0);
/// Padding of the tooltip's text (canvas units).
pub const TOOLTIP_PADDING: (f32, f32) = (4.0, 3.0);
/// The tooltip's frame colour (observed 156 grey).
pub const TOOLTIP_FRAME: [u8; 4] = [156, 156, 156, 255];
/// The tooltip's box (observed black, the background faintly through it).
pub const TOOLTIP_FILL: [u8; 4] = [0, 0, 0, 217];
/// The tooltip's text (observed 165 grey).
pub const TOOLTIP_TEXT: [u8; 4] = [165, 164, 163, 255];

/// Emits glyph quads for `text` inside `rect` (screen pixels); returns the number of
/// lines after wrapping.
pub fn layout_text(
    font: &BitmapFont,
    text: &str,
    rect: Rect,
    style: &TextStyle,
    out: &mut Vec<DrawCmd>,
) -> usize {
    let scale = style.scale;
    let wrap = style.flags & TEXT_WRAP != 0;
    let lines = wrap_paragraphs(font, text, rect.w / scale.max(1e-3), wrap);
    let lh = font.line_height * scale;
    let (ha, va) = text_align(style.flags);
    let shown = &lines[style.first_line.min(lines.len())..];
    let total_h = lh * shown.len() as f32;
    let mut y = if wrap && total_h > rect.h {
        rect.y
    } else {
        rect.y + (rect.h - total_h) * va
    };
    for (para, codes) in shown {
        let tint = match style.highlight {
            Some((from, tint)) if *para >= from => tint,
            _ => style.tint,
        };
        if let Some(c) = style.clip
            && y >= c.bottom()
        {
            break;
        }
        let (glyphs, width) = place_line(font, codes, style.tab, style.tab_second);
        let x0 = rect.x + (rect.w - width * scale) * ha + style.shift_x;
        for (at, c, colour) in glyphs {
            if let Some(g) = font.glyph(c) {
                out.push(DrawCmd::Image {
                    texture: font.texture,
                    src: Rect::new(g.x, g.y, g.w, g.h),
                    dst: Rect::new(x0 + at * scale, y, g.w * scale, g.h * scale),
                    tint: colour.unwrap_or(tint),
                    clip: style.clip,
                });
            }
        }
        y += lh;
    }
    lines.len()
}

/// A colour tag at the start of `codes` (the help files' `` `C0xRRGGBBAA` ``, colours as the
/// layout's `Color`; `` `C0x0` `` back to the item's colour, `None`): the colour and the
/// tag's length in codes.
fn colour_tag(codes: &[u8]) -> Option<(Option<[u8; 4]>, usize)> {
    let rest = codes.strip_prefix(b"`")?;
    let end = rest.iter().position(|&c| c == b'`')?;
    let tag = &rest[..end];
    let hex = tag
        .strip_prefix(b"C0x")
        .or_else(|| tag.strip_prefix(b"C0X"))?;
    let v = u32::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?;
    Some(((v != 0).then(|| v.to_be_bytes()), end + 2))
}

/// A glyph of a line: its pen position (font pixels from the line's start), code and colour
/// (`None`: the text's own).
type PlacedGlyph = (f32, u8, Option<[u8; 4]>);

/// The glyphs of one line with their pen positions (font pixels from the line's start) and
/// colours (`None`: the text's own), and the line's width. Colour tags ([`colour_tag`])
/// draw nothing; a backtick that starts no tag is dropped (GWX's German help file misses
/// one; ours). With `tab`, a run of TABs puts the pen at the column `tab` from the line's
/// start (the observer: a fixed column, not an advance; consecutive TABs land on the same
/// column; text already past it is overdrawn by the next word, drawn back at the column).
fn place_line(
    font: &BitmapFont,
    codes: &[u8],
    tab: Option<f32>,
    second: Option<f32>,
) -> (Vec<PlacedGlyph>, f32) {
    let mut out = Vec::with_capacity(codes.len());
    let (mut pen, mut colour, mut i, mut runs) = (0.0f32, None, 0, 0);
    while i < codes.len() {
        let c = codes[i];
        if c == b'`' {
            match colour_tag(&codes[i..]) {
                Some((tint, len)) => {
                    colour = tint;
                    i += len;
                }
                None => i += 1,
            }
            continue;
        }
        if c == b'\t'
            && let Some(t) = tab.filter(|t| *t > 0.0)
        {
            while codes.get(i) == Some(&b'\t') {
                i += 1;
            }
            // The second run goes to its own column where there is one.
            pen = if runs == 1 { second.unwrap_or(t) } else { t };
            runs += 1;
            continue;
        }
        out.push((pen, c, colour));
        pen += font.advance(c);
        i += 1;
    }
    (out, pen)
}

/// A progress bar (`1039`) at `fraction`: `RGB=<fill>, <background>` (colours as
/// `0xRRGGBBAA`), filled left to right when `Horizontal` (bottom up otherwise), from the
/// other end when `Dir=false` (Likely: the crew screen's green efficiency bars).
fn progress_bar(item: &Item, rect: Rect, fraction: f32, out: &mut Vec<DrawCmd>) {
    let colours: Vec<[u8; 4]> = item
        .get("RGB")
        .map(|v| {
            v.split(',')
                .filter_map(|c| {
                    let c = c.trim();
                    let hex = c.strip_prefix("0x").or_else(|| c.strip_prefix("0X"))?;
                    u32::from_str_radix(hex, 16).ok().map(u32::to_be_bytes)
                })
                .collect()
        })
        .unwrap_or_default();
    let fill = colours
        .first()
        .copied()
        .unwrap_or(item.color.unwrap_or(Rgba::WHITE).to_bytes());
    if let Some(&bg) = colours.get(1) {
        out.push(DrawCmd::Fill {
            dst: rect,
            color: bg,
        });
    }
    let f = fraction.clamp(0.0, 1.0);
    let flag = |k: &str| {
        item.get(k)
            .is_none_or(|v| v.trim().eq_ignore_ascii_case("true"))
    };
    let forward = flag("Dir");
    let dst = if flag("Horizontal") {
        let w = rect.w * f;
        let x = if forward { rect.x } else { rect.right() - w };
        Rect::new(x, rect.y, w, rect.h)
    } else {
        let h = rect.h * f;
        let y = if forward { rect.bottom() - h } else { rect.y };
        Rect::new(rect.x, y, rect.w, h)
    };
    if dst.w > 0.0 && dst.h > 0.0 {
        out.push(DrawCmd::Fill { dst, color: fill });
    }
}

/// Cuts the commands from `first` on to a screen page's canvas rectangle `content`: what
/// lies off the canvas was off the original's screen (its screen was the canvas), but a
/// screen wider or taller than the canvas would show it beside the centred page. The mods'
/// draggable chart sheets on the periscope pages lie mostly left of the canvas with only
/// their tabs on it (OAE: `Speed Chart VgII`, `Range Height Chart`, ... at x −1244 to
/// −67); on 21:9 their off-canvas parts showed as a pale band left of the page. Ours.
fn clip_to_page(cmds: &mut Vec<DrawCmd>, first: usize, content: Rect) {
    let mut page = cmds.split_off(first.min(cmds.len()));
    page.retain_mut(|cmd| match cmd {
        DrawCmd::Image { clip, dst, .. } => {
            *clip = clip.unwrap_or(content).intersect(&content);
            clip.is_some_and(|c| dst.intersect(&c).is_some())
        }
        // The turned quad may reach beyond `dst`: kept unless the clip is empty.
        DrawCmd::Rotated { clip, .. } => {
            *clip = clip.unwrap_or(content).intersect(&content);
            clip.is_some()
        }
        DrawCmd::Fill { dst, .. } => dst.intersect(&content).map(|r| *dst = r).is_some(),
        DrawCmd::ExtendEdges { .. } => true,
    });
    cmds.append(&mut page);
}

/// `r` moved by `(dx, dy)`.
fn shifted(r: Rect, (dx, dy): (f32, f32)) -> Rect {
    Rect::new(r.x + dx, r.y + dy, r.w, r.h)
}

/// Where one item is drawn.
#[derive(Debug, Clone, Copy)]
struct ItemPlace {
    node: NodeIndex,
    /// Canvas rectangle.
    canvas: Rect,
    /// Screen rectangle.
    rect: Rect,
    /// Canvas → screen.
    scale: f32,
    /// The page's screen rectangle (ticker clip).
    content: Rect,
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
        // The last full page below: a ticker page on a smaller canvas sits in its corner.
        let mut stage: Option<PagePlacement> = None;
        for &page in pages {
            let mut placement = PagePlacement::new(&self.tree, page, viewport, overrides);
            if let Some(st) = stage.as_ref().filter(|st| {
                placement.mode == PageMode::Screen
                    && placement.canvas.width < st.canvas.width
                    && placement.canvas.height < st.canvas.height
                    && self.has_ticker(page)
            }) {
                placement = PagePlacement::in_corner_of(&self.tree, page, st);
            } else if placement.mode == PageMode::Screen {
                stage = Some(placement.clone());
            }
            let backdrop = (placement.mode == PageMode::Screen)
                .then(|| backdrop(&self.tree, page))
                .flatten();
            let first_cmd = list.cmds.len();
            let mut order = front_order(&self.tree, page, state.front());
            lower_in_order(&self.tree, &mut order, page, state.back());
            let mut hidden: Vec<bool> = vec![false; self.tree.nodes.len()];
            // Accumulated shifts (`UiState::set_offset`) of each node's subtree.
            let mut shift: Vec<(f32, f32)> = vec![(0.0, 0.0); self.tree.nodes.len()];
            // Markers drawn over another item, after the page (`UiState::set_follow`).
            let mut markers: Vec<(NodeIndex, NodeIndex)> = Vec::new();
            for node in order {
                let parent_hidden = self.tree.nodes[node].parent.is_some_and(|p| hidden[p]);
                let id = self.tree.layout.items[node].id;
                if parent_hidden || !state.is_visible(id) {
                    hidden[node] = true;
                    continue;
                }
                let inherited = self.tree.nodes[node]
                    .parent
                    .map_or((0.0, 0.0), |p| shift[p]);
                let own = state.offset(id).unwrap_or((0.0, 0.0));
                let own = state
                    .node_offset(node)
                    .map_or(own, |n| (own.0 + n.0, own.1 + n.1));
                shift[node] = (inherited.0 + own.0, inherited.1 + own.1);
                if let Some(target) = state.follow(id).and_then(|t| self.tree.node(t))
                    && self.tree.nodes[target].root == self.tree.nodes[node].root
                {
                    markers.push((node, target));
                    continue;
                }
                let Some(canvas_rect) = state.canvas_rect(id).or(self.tree.nodes[node].rect) else {
                    continue;
                };
                let canvas_rect = shifted(canvas_rect, shift[node]);
                let anchor = placement.anchor_of(&self.tree, node);
                let rect = placement.to_screen(&canvas_rect, anchor);
                list.placed.push(Placed {
                    node,
                    rect,
                    scale: placement.scale,
                });
                let place = ItemPlace {
                    node,
                    canvas: canvas_rect,
                    rect,
                    scale: placement.scale,
                    content: placement.content,
                };
                self.draw_item(&place, state, &mut list.cmds);
                if Some(node) == backdrop {
                    list.cmds.push(DrawCmd::ExtendEdges {
                        content: placement.content,
                    });
                }
            }
            // Markers over their (visible) targets, on top of the page.
            for (marker, target) in markers {
                if hidden[target] {
                    continue;
                }
                let tid = self.tree.layout.items[target].id;
                let Some(r) = state.canvas_rect(tid).or(self.tree.nodes[target].rect) else {
                    continue;
                };
                let r = shifted(r, shift[target]);
                let rect = placement.to_screen(&r, placement.anchor_of(&self.tree, target));
                let place = ItemPlace {
                    node: marker,
                    canvas: r,
                    rect,
                    scale: placement.scale,
                    content: placement.content,
                };
                self.draw_item(&place, state, &mut list.cmds);
            }
            if placement.mode == PageMode::Screen {
                clip_to_page(&mut list.cmds, first_cmd, placement.content);
            }
        }
        list
    }

    /// True if the page has a ticker text ([`TEXT_TICKER`]).
    fn has_ticker(&self, page: NodeIndex) -> bool {
        self.tree.subtree(page).into_iter().any(|n| {
            let item = &self.tree.layout.items[n];
            item.kind == ItemKind::StaticText && item.text_flags.unwrap_or(0) & TEXT_TICKER != 0
        })
    }

    /// Text colour: `Color` times the state colour (`StatesColors`, for interactive
    /// items falling back to `CmdStatesColors`). Bitmaps use `Color` alone: the state
    /// colours of icon buttons are black for "selectable" (`0xFF`), which only makes
    /// sense for text on paper; the original shows those icons untinted (observed HUD).
    fn text_tint(&self, item: &Item, slot: usize, stateful: bool) -> [u8; 4] {
        let base = item.color.unwrap_or(Rgba::WHITE).to_bytes();
        let states = item.states_colors.or(if stateful {
            self.tree.layout.cmd_states_colors
        } else {
            None
        });
        match states {
            // A text button with no bitmap shown (`Display=0`), a fully transparent `Color`
            // and its own state colours: the colour hides only the bitmap. The optics'
            // notepad labels (`Ship`, `Range`, ... over the card's rows) are such buttons
            // and show their text (observed by an agent playing the original stock game,
            // 2026-12-12: SHIP:, RANGE:, ANGLE ON BOW:, SPEED: on the UZO card).
            //
            // More generally a button or scroll text with its own state colours keeps their
            // opacity for its text: `Color`'s alpha fades the bitmap only. The contact
            // dialog's answer lines (`Color` alpha 0x32 over a dark bar) and its title
            // (a transparent scroll text) are such items, and so are the HUD's
            // compression buttons `+`, `-`, `P` (observed legible on the time panel).
            Some(s)
                if base[3] < 255
                    && matches!(item.kind, ItemKind::Button | ItemKind::ScrollText)
                    && item.states_colors.is_some() =>
            {
                let s = s[slot.min(3)].to_bytes();
                let rgb = if base[3] == 0 { s } else { mul(base, s) };
                [rgb[0], rgb[1], rgb[2], s[3]]
            }
            Some(s) => mul(base, s[slot.min(3)].to_bytes()),
            None => base,
        }
    }

    /// The text an item shows: the run-time text, else its `Text` string (of
    /// `;`-separated alternatives the first: `Kts;knots`, `0;min`; our choice, open).
    fn item_text(&self, item: &Item, state: &UiState) -> Option<String> {
        if let Some(t) = state.text(item.id) {
            return Some(t.to_string());
        }
        item.text
            .and_then(|id| self.strings.get(id))
            .map(crate::format::first_alternative)
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
    }

    /// Width of `text` on one line in font `font_id`, in the font's pixels (canvas units);
    /// 0 when the layout has no such font.
    pub fn text_width(&mut self, font_id: u32, text: &str) -> f32 {
        let codes = cp1252(text);
        self.fonts
            .load(&self.vfs, &self.tree.layout, &mut self.textures, font_id)
            .map_or(0.0, |f| f.line_width(&codes))
    }

    /// The font of the HUD's tooltip line (`Tip text`, the data's tooltip font), else
    /// font 1.
    pub fn tooltip_font(&self) -> u32 {
        (0..self.tree.layout.items.len())
            .find(|&n| {
                self.tree.layout.items[n]
                    .name
                    .as_deref()
                    .is_some_and(|s| s.trim().eq_ignore_ascii_case("Tip text"))
            })
            .and_then(|n| self.tree.layout.items[n].font)
            .unwrap_or(1)
    }

    /// A tooltip beside the pointer as the front end's hotspots show theirs (observed: the
    /// office's MISSION and the desk's TRANSFER, `notes/observed/career/career-menus.md`):
    /// a dark box with a thin grey frame and the label in the tooltip font, its top-left
    /// corner `TOOLTIP_OFFSET` canvas units right of and below the pointer at `at` (screen
    /// pixels); `scale` is canvas → screen. Kept inside `screen` (w, h).
    pub fn cursor_tooltip(
        &mut self,
        text: &str,
        at: (f32, f32),
        scale: f32,
        screen: (f32, f32),
        out: &mut Vec<DrawCmd>,
    ) {
        let font = self.tooltip_font();
        let codes = cp1252(text);
        let Some(f) = self
            .fonts
            .load(&self.vfs, &self.tree.layout, &mut self.textures, font)
        else {
            return;
        };
        let (pad_x, pad_y) = TOOLTIP_PADDING;
        let w = (f.line_width(&codes) + 2.0 * pad_x) * scale;
        let h = (f.line_height + 2.0 * pad_y) * scale;
        let x = (at.0 + TOOLTIP_OFFSET.0 * scale).min(screen.0 - w).max(0.0);
        let y = (at.1 + TOOLTIP_OFFSET.1 * scale).min(screen.1 - h).max(0.0);
        let frame = Rect::new(x, y, w, h);
        let line = scale.max(1.0);
        out.push(DrawCmd::Fill {
            dst: frame,
            color: TOOLTIP_FRAME,
        });
        out.push(DrawCmd::Fill {
            dst: Rect::new(x + line, y + line, w - 2.0 * line, h - 2.0 * line),
            color: TOOLTIP_FILL,
        });
        let style = TextStyle::new(0x5, scale, TOOLTIP_TEXT);
        layout_text(f, text, frame, &style, out);
    }

    /// Draws `text` with the item's font.
    fn draw_text(
        &mut self,
        font_id: u32,
        text: &str,
        rect: Rect,
        style: &TextStyle,
        out: &mut Vec<DrawCmd>,
    ) -> usize {
        match self
            .fonts
            .load(&self.vfs, &self.tree.layout, &mut self.textures, font_id)
        {
            Some(font) => layout_text(font, text, rect, style, out),
            None => 0,
        }
    }

    /// Draws material `slot` of the item over `dst` with its `Display` mode.
    fn draw_bitmap(
        &mut self,
        item_node: NodeIndex,
        slot: usize,
        dst: Rect,
        scale: f32,
        angle: f32,
        out: &mut Vec<DrawCmd>,
    ) {
        let item = &self.tree.layout.items[item_node];
        let Some(mat) = item.materials.get(slot).and_then(Option::as_ref) else {
            return;
        };
        if item.kind == ItemKind::Movie || mat.path.to_ascii_lowercase().ends_with(".bik") {
            // Videos are not decoded: leave the area to what lies beneath.
            return;
        }
        let tint = item.color.unwrap_or(Rgba::WHITE).to_bytes();
        let display = Display::of(item);
        let (path, crop) = (mat.path.clone(), mat.crop);
        let Some(tex) = self.textures.load(&self.vfs, &path) else {
            return;
        };
        let Some(t) = self.textures.get(tex) else {
            return;
        };
        let (tw, th) = (t.width() as f32, t.height() as f32);
        let (u, v, w, h) = crop.map_or((0.0, 0.0, 1.0, 1.0), |c| (c[0], c[1], c[2], c[3]));
        let crop_px = Rect::new(u * tw, v * th, w * tw, h * th);
        // A crop of several whole images from the origin (`0,0,4,4`, `0,0,8,8`) repeats
        // the image. Every such crop in the three data sets is on a one-colour swatch of
        // 2×2 to 8×8 texels (`bkgr`, `bb00`, `bgr00`, GWX `bg-d`): the message boxes' dark
        // panels and button bars. Repeating a swatch is stretching it over the rect
        // (Likely; cut at the image edge instead, the contact dialog's panel showed as a
        // small square in its corner).
        //
        // A swatch drawn whole without stretching (`Display=0`, no crop) over a larger item
        // is the same panel: the HUD strip's backings (`Bkgr` of `Group officers`, `Group
        // messages`, `Group feedback`, `bkgr.tga` 4×4 at alpha 0x80) cover the whole bar
        // in the original (observed: one dark translucent panel from x 0 to 1024 with light
        // gaps between the groups), not a 4×4 corner.
        let tiny = tw <= SWATCH_MAX && th <= SWATCH_MAX;
        let swatch = u == 0.0
            && v == 0.0
            && ((w > 1.0 && h > 1.0)
                || (display == Display::NoStretch && tiny && w >= 1.0 && h >= 1.0));
        let image = |texture, src: Rect, dst: Rect, out: &mut Vec<DrawCmd>| {
            if let Some((src, dst)) = clip_source(src, dst, tw, th) {
                let dst = snap_to_pixels(dst);
                out.push(DrawCmd::Image {
                    texture,
                    src,
                    dst,
                    tint,
                    clip: None,
                });
            }
        };
        // A sliced mode whose crop runs past the texture from an inner origin (`u,v,1,1`)
        // names a cell by its corner as `No stretch` does: the sonar man's order buttons
        // (stock and OAE `&>SO Report`, `&>SO Hydrophone`, `&>SO Sonar`, `Display=3` on the
        // order-icon sheet) are the only such items in the three sets, and the original
        // draws them as 1:1 cells like every other order button (observed).
        let overruns = (u > 0.0 || v > 0.0) && (u + w > 1.0 + 1e-4 || v + h > 1.0 + 1e-4);
        let display = match display {
            Display::Middle | Display::AllDirections if overruns => Display::NoStretch,
            d => d,
        };
        match display {
            Display::NoStretch | Display::Linear if swatch => {
                image(tex, Rect::new(0.0, 0.0, tw, th), dst, out);
            }
            Display::NoStretch => {
                // Texels 1:1 with canvas pixels from the crop origin; the crop's size
                // fields are then mostly 1.0 (`documentation/ui/README.md`).
                // A source running off the right or bottom edge from inside the texture
                // continues at the opposite edge (Likely: the HUD's gauge panel starts at
                // u 0.79 of a 512-wide sheet and is 512 wide; wrapped, it shows the fuel
                // column followed by the three round gauges, as observed).
                let src = Rect::new(crop_px.x, crop_px.y, dst.w / scale, dst.h / scale);
                for (s, d) in wrap_pieces(src, dst, tw, th) {
                    image(tex, s, d, out);
                }
            }
            Display::Centered => {
                if let Some(s) = widgets::centered(crop_px, dst, scale) {
                    image(tex, s.src, s.dst, out);
                }
            }
            Display::Middle | Display::AllDirections if crop_px.w > 0.0 && crop_px.h > 0.0 => {
                let slices = if display == Display::Middle {
                    widgets::three_slice(crop_px, dst)
                } else {
                    widgets::nine_slice(crop_px, dst, scale)
                };
                for s in slices {
                    image(tex, s.src, s.dst, out);
                }
            }
            Display::Rotation | Display::Linear if angle.rem_euclid(360.0) > 1e-3 => {
                // The crop stretched over the item, turned about the item's centre (the
                // layout has no other pivot; the needles' art is centred on its hub).
                // Stretched pictures turn by `UiState::set_turn` (a protractor disc).
                // Cut like the unturned image, so 0 and 0.01 degrees look the same.
                if let Some((src, cut)) = clip_source(crop_px, dst, tw, th) {
                    out.push(DrawCmd::Rotated {
                        texture: tex,
                        src,
                        dst: cut,
                        pivot: rotation_pivot(dst),
                        degrees: angle.rem_euclid(360.0),
                        tint,
                        clip: None,
                    });
                }
            }
            _ => image(tex, crop_px, dst, out),
        }
    }

    fn draw_item(&mut self, at: &ItemPlace, state: &UiState, out: &mut Vec<DrawCmd>) {
        let node = at.node;
        let (rect, scale) = (at.rect, at.scale);
        let item = &self.tree.layout.items[node];
        let id = item.id;
        let kind = item.kind;
        let interactive = is_interactive(&self.tree, node);
        let interaction = if interactive {
            state.interaction(id)
        } else {
            Interaction::Normal
        };
        let has = |i: usize| item.materials.get(i).is_some_and(Option::is_some);
        let font = item.font;
        let flags = item.text_flags.unwrap_or(0);
        let text = self.item_text(item, state);
        match kind {
            ItemKind::Group | ItemKind::Page => {}
            ItemKind::CheckBox => {
                let layout = widgets::check_box(item, rect, scale);
                let checked = usize::from(state.is_selected(id));
                // Eight slots: (state, checked) pairs in the four-state order, e.g.
                // `nc_squarecheck0`/`ch_squarecheck0`, ... (file names: Likely).
                let slot = if has(4) || has(5) {
                    interaction as usize * 2 + checked
                } else {
                    checked
                };
                self.draw_bitmap(node, slot, layout.check, scale, 0.0, out);
                if let (Some(text), Some(f)) = (text, font) {
                    // The tick shows the check; the label keeps the normal colour when
                    // ticked and lights only under the pointer (observed difficulty page).
                    let label = match interaction {
                        Interaction::Selected => Interaction::Normal,
                        i => i,
                    };
                    let tint = self.text_tint(&self.tree.layout.items[node], label as usize, true);
                    self.draw_text(
                        f,
                        &text,
                        layout.label,
                        &TextStyle::new(flags, scale, tint),
                        out,
                    );
                }
            }
            ItemKind::ListBox => self.draw_list(at, state, out),
            ItemKind::ProgressBar => {
                // Only bars the game sets (`UiState::set_slider`): the menus' bars are
                // filled by screens OpenSH does not drive yet.
                if let Some(f) = state.slider(id) {
                    progress_bar(item, rect, f, out);
                }
            }
            ItemKind::HorizListBox => self.draw_selector(at, interaction, state, out),
            ItemKind::Slider => {
                let (steps, initial) = widgets::slider_steps(item);
                let f = state.slider(id).unwrap_or(initial as f32 / steps as f32);
                let layout = widgets::slider(item, rect, f);
                let i = interaction as usize;
                let track = if has(i) { i } else { 0 };
                let thumb = if has(4 + i) { 4 + i } else { 4 };
                self.draw_bitmap(node, track, layout.track, scale, 0.0, out);
                self.draw_thumb(node, thumb, layout.thumb, scale, out);
            }
            ItemKind::EditBox => {
                self.draw_bitmap(node, interaction as usize, rect, scale, 0.0, out);
                let mut shown = state.text(id).unwrap_or("").to_string();
                if state.focus == Some(id) {
                    shown.push('_');
                }
                if let Some(f) = font
                    && !shown.is_empty()
                {
                    let tint =
                        self.text_tint(&self.tree.layout.items[node], interaction as usize, true);
                    let mut style = TextStyle::new(flags, scale, tint);
                    style.clip = Some(rect);
                    self.draw_text(f, &shown, rect, &style, out);
                }
            }
            _ if state.image(id).is_some() => {
                let path = state.image(id).unwrap_or_default().to_string();
                let tint = item.color.unwrap_or(Rgba::WHITE).to_bytes();
                if let Some(tex) = self.textures.load(&self.vfs, &path)
                    && let Some(t) = self.textures.get(tex)
                {
                    let (tw, th) = (t.width() as f32, t.height() as f32);
                    let src = state
                        .image_crop(id)
                        .map_or(Rect::new(0.0, 0.0, tw, th), |c| {
                            Rect::new(c[0] * tw, c[1] * th, c[2] * tw, c[3] * th)
                        });
                    out.push(DrawCmd::Image {
                        texture: tex,
                        src,
                        dst: rect,
                        tint,
                        clip: None,
                    });
                }
            }
            _ => {
                // Which material slot shows.
                let slot = match kind {
                    ItemKind::BitmapArray => Some(state.value(id)),
                    ItemKind::Button => {
                        let look = if interactive {
                            state.button_look(id)
                        } else {
                            ButtonLook::Normal
                        };
                        look.slots().iter().copied().find(|&i| has(i))
                    }
                    ItemKind::Radio => Some(usize::from(state.is_selected(id))),
                    _ => Some(0),
                };
                if let Some(slot) = slot {
                    let first = out.len();
                    let angle = if Display::of(&self.tree.layout.items[node]) == Display::Rotation {
                        state.angle(id)
                    } else {
                        state.turn(node)
                    };
                    self.draw_bitmap(node, slot, rect, scale, angle, out);
                    if let Some(t) = state.tint(id) {
                        // A clear tint draws nothing; the item stays placed.
                        if t[3] == 0 {
                            out.truncate(first);
                        }
                        for c in &mut out[first..] {
                            if let DrawCmd::Image { tint, .. } | DrawCmd::Rotated { tint, .. } = c {
                                *tint = t;
                            }
                        }
                    }
                }
                let (Some(text), Some(f)) = (text, font) else {
                    return;
                };
                let item = &self.tree.layout.items[node];
                let tint = self.text_tint(item, interaction as usize, interactive);
                let mut style = TextStyle::new(flags, scale, tint);
                if flags & TEXT_TICKER != 0 && kind == ItemKind::StaticText && at.canvas.w < 1.0 {
                    // Zero-width text at the page's right edge: scroll in from the right
                    // and start again when it has left the page (observed main menu).
                    let width = self
                        .fonts
                        .load(&self.vfs, &self.tree.layout, &mut self.textures, f)
                        .map_or(0.0, |font| font.line_width(&cp1252(&text)));
                    let period = (at.content.w / scale + width) / TICKER_SPEED;
                    let t = state.ticker_time().rem_euclid(period.max(1e-3));
                    style.shift_x = -t * TICKER_SPEED * scale;
                    // The strip: the page's width, the line's own height.
                    style.clip = Some(Rect::new(at.content.x, at.rect.y, at.content.w, at.rect.h));
                    style.flags &= !3;
                } else if kind == ItemKind::AnimScroll {
                    // Rolls up from below the box through its top, then again (ours).
                    let lines = self
                        .fonts
                        .load(&self.vfs, &self.tree.layout, &mut self.textures, f)
                        .map_or(0.0, |font| {
                            wrap_lines(font, &text, rect.w / scale.max(1e-3), true).len() as f32
                                * font.line_height
                        });
                    let line = self
                        .fonts
                        .load(&self.vfs, &self.tree.layout, &mut self.textures, f)
                        .map_or(0.0, |font| font.line_height);
                    let speed = line / ANIM_SCROLL_LINE_SECONDS;
                    let period = (rect.h / scale.max(1e-3) + lines) / speed.max(1e-3);
                    let t = state.ticker_time().rem_euclid(period.max(1e-3));
                    let top = rect.bottom() - t * speed * scale;
                    style.flags |= TEXT_WRAP;
                    style.clip = Some(rect);
                    let rolled = Rect::new(rect.x, top, rect.w, lines * scale);
                    let first = out.len();
                    self.draw_text(f, &text, rolled, &style, out);
                    // Fade at both edges of the box, over one line height.
                    for c in &mut out[first..] {
                        if let DrawCmd::Image { dst, tint, .. } = c {
                            let a = scroll_fade(
                                dst.y + dst.h * 0.5,
                                rect.y,
                                rect.bottom(),
                                line * scale,
                            );
                            tint[3] = (f32::from(tint[3]) * a).round() as u8;
                        }
                    }
                    return;
                } else if flags & TEXT_WRAP != 0 || kind == ItemKind::ScrollText {
                    style.flags |= TEXT_WRAP;
                    style.clip = Some(rect);
                    style.first_line = state.scroll(id);
                }
                style.highlight = state.text_highlight(id);
                style.tab = state.text_tab(id);
                style.tab_second = state.text_tab_second(id);
                self.draw_text(f, &text, rect, &style, out);
            }
        }
    }

    /// The thumb of a slider: drawn 1:1 (scaled with the canvas) centred on the thumb
    /// position (the `S_slide` bitmap is a small square).
    fn draw_thumb(
        &mut self,
        node: NodeIndex,
        slot: usize,
        thumb: Rect,
        scale: f32,
        out: &mut Vec<DrawCmd>,
    ) {
        let item = &self.tree.layout.items[node];
        let Some(mat) = item.materials.get(slot).and_then(Option::as_ref) else {
            return;
        };
        let tint = item.color.unwrap_or(Rgba::WHITE).to_bytes();
        let path = mat.path.clone();
        let Some(tex) = self.textures.load(&self.vfs, &path) else {
            return;
        };
        let Some(t) = self.textures.get(tex) else {
            return;
        };
        let (w, h) = (t.width() as f32, t.height() as f32);
        let k = (thumb.h / (h * scale)).min(1.0) * scale;
        let (dw, dh) = (w * k, h * k);
        out.push(DrawCmd::Image {
            texture: tex,
            src: Rect::new(0.0, 0.0, w, h),
            dst: Rect::new(
                thumb.x + (thumb.w - dw) * 0.5,
                thumb.y + (thumb.h - dh) * 0.5,
                dw,
                dh,
            ),
            tint,
            clip: None,
        });
    }

    /// The rows of the list: run-time rows, else the item's own `TextID<n>` strings.
    fn list_rows(&self, item: &Item, state: &UiState) -> (Vec<String>, Option<usize>, usize) {
        match state.list(item.id) {
            Some(l) => (l.rows.clone(), l.selected, l.first),
            None => (
                item.text_ids
                    .iter()
                    .map(|&t| self.strings.get(t).unwrap_or("").to_string())
                    .collect(),
                None,
                0,
            ),
        }
    }

    /// A vertical list box: rows (unselected rows in `StatesColors` slot 1, the selected
    /// row in slot 2, as for other items; the single-mission lists then write black on
    /// their paper and the selection orange, Likely) and the arrows at the right edge,
    /// shown when there is more to scroll to (ours).
    fn draw_list(&mut self, at: &ItemPlace, state: &UiState, out: &mut Vec<DrawCmd>) {
        let item = self.tree.layout.items[at.node].clone();
        let layout = widgets::list(&item, at.rect, at.scale);
        let (rows, selected, first) = self.list_rows(&item, state);
        let flags = item.text_flags.unwrap_or(0);
        if let Some(f) = item.font {
            for (i, r) in layout.rows.iter().enumerate() {
                let row = first + i;
                let Some(text) = rows.get(row) else { break };
                let slot = if selected == Some(row) { 2 } else { 1 };
                let tint = self.text_tint(&item, slot, true);
                let mut style = TextStyle::new(flags & !TEXT_WRAP, at.scale, tint);
                style.clip = Some(*r);
                let pad = 4.0 * at.scale;
                let inner = Rect::new(r.x + pad, r.y, (r.w - 2.0 * pad).max(0.0), r.h);
                self.draw_text(f, text, inner, &style, out);
            }
        }
        let more_up = first > 0;
        let more_down = first + layout.rows.len() < rows.len();
        if let Some(r) = layout.prev
            && more_up
        {
            self.draw_bitmap(at.node, 8, r, at.scale, 0.0, out);
        }
        if let Some(r) = layout.next
            && more_down
        {
            self.draw_bitmap(at.node, 10, r, at.scale, 0.0, out);
        }
    }

    /// A horizontal list box (value selector): back (slots 4..7 by state) between the
    /// arrows (8, 10), the selected value centred.
    fn draw_selector(
        &mut self,
        at: &ItemPlace,
        interaction: Interaction,
        state: &UiState,
        out: &mut Vec<DrawCmd>,
    ) {
        let item = self.tree.layout.items[at.node].clone();
        let layout = widgets::list(&item, at.rect, at.scale);
        let i = interaction as usize;
        let has = |k: usize| item.materials.get(k).is_some_and(Option::is_some);
        let back = if has(4 + i) { 4 + i } else { 4 };
        self.draw_bitmap(at.node, back, layout.body, at.scale, 0.0, out);
        if let Some(r) = layout.prev {
            self.draw_bitmap(at.node, 8, r, at.scale, 0.0, out);
        }
        if let Some(r) = layout.next {
            self.draw_bitmap(at.node, 10, r, at.scale, 0.0, out);
        }
        let (rows, selected, _) = self.list_rows(&item, state);
        if let (Some(f), Some(text)) = (item.font, selected.and_then(|s| rows.get(s))) {
            let tint = self.text_tint(&item, i, true);
            let mut style =
                TextStyle::new(item.text_flags.unwrap_or(0x5) & !TEXT_WRAP, at.scale, tint);
            style.clip = Some(layout.body);
            self.draw_text(f, text, layout.body, &style, out);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn scroll_lines_fade_at_both_edges() {
        use super::scroll_fade;
        assert_eq!(scroll_fade(100.0, 0.0, 200.0, 20.0), 1.0);
        assert_eq!(scroll_fade(200.0, 0.0, 200.0, 20.0), 0.0);
        assert_eq!(scroll_fade(0.0, 0.0, 200.0, 20.0), 0.0);
        assert_eq!(scroll_fade(190.0, 0.0, 200.0, 20.0), 0.5);
        assert_eq!(scroll_fade(10.0, 0.0, 200.0, 20.0), 0.5);
        assert_eq!(scroll_fade(300.0, 0.0, 200.0, 20.0), 0.0);
    }
    use super::*;
    use opensh_formats::off::{Font, Glyph};

    #[test]
    fn raised_sheets_draw_last_with_their_parts() {
        use crate::tree::{CanvasPolicy, UiTree};
        use opensh_formats::menu::MenuLayout;
        // A page with a sheet, a tool handle with two parts, and a button.
        const L: &str = "[G31 I1]\r\nType=1027\r\nItemID=0x31000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
            [G31 I2]\r\nType=1031\r\nItemID=0x31000001\r\nParentID=0x31000000\r\nPos=0,768,100,100\r\nDrag=true\r\nMat 0=a.tga\r\n\
            [G31 I3]\r\nType=1031\r\nItemID=0x31000200\r\nParentID=0x31000000\r\nPos=50,700,100,20\r\nDrag=true\r\n\
            [G31 I4]\r\nType=1030\r\nItemID=0x31000201\r\nParentID=0x31000200\r\nPos=0,0,100,20\r\nDrag=true\r\nMat 0=w.tga\r\n\
            [G31 I5]\r\nType=1030\r\nItemID=0x31000202\r\nParentID=0x31000200\r\nPos=0,100,100,100\r\nDrag=true\r\nMat 0=k.tga\r\n\
            [G31 I6]\r\nType=1032\r\nItemID=0x31000003\r\nParentID=0x31000000\r\nPos=500,768,40,40\r\n";
        let t = UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto);
        let n = |id: u32| t.node(ItemId(id)).expect("node");
        let page = n(0x3100_0000);
        let plain = t.subtree(page);
        assert_eq!(front_order(&t, page, &[]), plain);
        let mut s = UiState::default();
        s.raise(n(0x3100_0200));
        s.raise(n(0x3100_0001));
        let order = front_order(&t, page, s.front());
        assert_eq!(order.len(), plain.len());
        let tail: Vec<u32> = order[order.len() - 4..]
            .iter()
            .map(|&i| t.layout.items[i].id.0)
            .collect();
        // The handle with its parts, then the sheet raised after it on top.
        assert_eq!(tail[0], 0x3100_0200);
        assert!(tail[1..3].contains(&0x3100_0201) && tail[1..3].contains(&0x3100_0202));
        assert_eq!(tail[3], 0x3100_0001);
        // Raising the handle again puts it back on top.
        s.raise(n(0x3100_0200));
        let order = front_order(&t, page, s.front());
        assert_eq!(t.layout.items[order[order.len() - 3]].id.0, 0x3100_0200);
    }

    #[test]
    fn lowered_items_draw_first_under_their_siblings() {
        use crate::tree::{CanvasPolicy, UiTree};
        use opensh_formats::menu::MenuLayout;
        // A page with a frame picture, a button, and a group of two (a periscope cover
        // listed after the frame, as on the GWX pages).
        const L: &str = "[G31 I1]\r\nType=1027\r\nItemID=0x31000000\r\nParentID=0x0\r\nPos=0,0,0,0\r\n\
            [G31 I2]\r\nType=1031\r\nItemID=0x31000001\r\nParentID=0x31000000\r\nPos=0,768,100,100\r\nMat 0=a.tga\r\n\
            [G31 I3]\r\nType=1032\r\nItemID=0x31000003\r\nParentID=0x31000000\r\nPos=500,768,40,40\r\n\
            [G31 I4]\r\nType=1027\r\nItemID=0x31000200\r\nParentID=0x31000000\r\nPos=0,768,100,100\r\n\
            [G31 I5]\r\nType=1031\r\nItemID=0x31000201\r\nParentID=0x31000200\r\nPos=0,768,100,20\r\nMat 0=w.tga\r\n\
            [G31 I6]\r\nType=1031\r\nItemID=0x31000202\r\nParentID=0x31000200\r\nPos=0,700,100,100\r\nMat 0=k.tga\r\n";
        let t = UiTree::new(MenuLayout::parse(L.as_bytes()), CanvasPolicy::Auto);
        let n = |id: u32| t.node(ItemId(id)).expect("node");
        let page = n(0x3100_0000);
        let mut s = UiState::default();
        s.lower(n(0x3100_0200));
        let mut order = front_order(&t, page, s.front());
        lower_in_order(&t, &mut order, page, s.back());
        let ids: Vec<u32> = order.iter().map(|&i| t.layout.items[i].id.0).collect();
        // The page, then the group with its parts, then the frame and the button.
        assert_eq!(ids.len(), 6);
        assert_eq!(&ids[..2], &[0x3100_0000, 0x3100_0200]);
        assert!(ids[2..4].contains(&0x3100_0201) && ids[2..4].contains(&0x3100_0202));
        assert!(ids[4..].contains(&0x3100_0001) && ids[4..].contains(&0x3100_0003));
    }

    #[test]
    fn screen_pages_are_cut_to_their_canvas() {
        let content = Rect::new(100.0, 0.0, 800.0, 600.0);
        let image = |dst: Rect, clip: Option<Rect>| DrawCmd::Image {
            texture: TextureId(0),
            src: Rect::new(0.0, 0.0, 1.0, 1.0),
            dst,
            tint: [255; 4],
            clip,
        };
        let below = image(Rect::new(0.0, 0.0, 50.0, 50.0), None);
        let mut cmds = vec![
            below.clone(),
            // A chart sheet running off the left edge, one wholly beside the page, a
            // clipped text box, a fill and the edge extension.
            image(Rect::new(-500.0, 0.0, 650.0, 40.0), None),
            image(Rect::new(0.0, 100.0, 90.0, 40.0), None),
            image(
                Rect::new(90.0, 10.0, 40.0, 20.0),
                Some(Rect::new(80.0, 10.0, 40.0, 20.0)),
            ),
            DrawCmd::Fill {
                dst: Rect::new(850.0, 500.0, 100.0, 200.0),
                color: [0; 4],
            },
            DrawCmd::ExtendEdges { content },
        ];
        clip_to_page(&mut cmds, 1, content);
        assert_eq!(cmds.len(), 5, "the command beside the page is dropped");
        assert_eq!(cmds[0], below, "earlier pages untouched");
        assert!(matches!(cmds[1], DrawCmd::Image { clip: Some(c), .. } if c == content));
        assert!(matches!(
            cmds[2],
            DrawCmd::Image { clip: Some(c), .. } if c == Rect::new(100.0, 10.0, 20.0, 20.0)
        ));
        assert!(matches!(
            cmds[3],
            DrawCmd::Fill { dst, .. } if dst == Rect::new(850.0, 500.0, 50.0, 100.0)
        ));
        assert!(matches!(cmds[4], DrawCmd::ExtendEdges { .. }));
    }

    #[test]
    fn sources_wrap_at_the_texture_edge() {
        let dst = Rect::new(0.0, 0.0, 512.0, 200.0);
        let p = wrap_pieces(Rect::new(404.0, 0.0, 512.0, 200.0), dst, 512.0, 256.0);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].0, Rect::new(404.0, 0.0, 108.0, 200.0));
        assert_eq!(p[0].1, Rect::new(0.0, 0.0, 108.0, 200.0));
        assert_eq!(p[1].0, Rect::new(0.0, 0.0, 404.0, 200.0));
        assert_eq!(p[1].1, Rect::new(108.0, 0.0, 404.0, 200.0));
        let inside = Rect::new(10.0, 10.0, 40.0, 40.0);
        assert_eq!(wrap_pieces(inside, dst, 512.0, 256.0), vec![(inside, dst)]);
    }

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
            &TextStyle::new(0x6, 2.0, [255; 4]),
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
        assert_eq!(text_align(0x9), (0.5, 1.0));
        // Wrapping: "A A A" in a box 9 font px wide (A = 4 px, space 4 px) -> "A A", "A".
        let lines = wrap_lines(&font, "A A A||A", 12.0, true);
        assert_eq!(
            lines,
            vec![b"A A".to_vec(), b"A".to_vec(), vec![], b"A".to_vec()]
        );
        assert_eq!(wrap_lines(&font, "A A A", 12.0, false).len(), 1);
        assert_eq!(text_lines("a€|b"), vec![vec![b'a', 0x80], vec![b'b']]);
    }

    #[test]
    fn tabs_put_the_pen_at_a_fixed_column() {
        let glyphs = vec![Glyph {
            code: b'A',
            x: 0,
            y: 0,
            width: 4,
            height: 6,
        }];
        let font = BitmapFont::new(&Font { flag: 0, glyphs }, TextureId(0), 8, 8);
        let at = |text: &[u8]| -> Vec<f32> {
            place_line(&font, text, Some(20.0), None)
                .0
                .iter()
                .map(|g| g.0)
                .collect()
        };
        assert_eq!(at(b"A\tA"), vec![0.0, 20.0]);
        assert_eq!(at(b"A\t\t\tA"), vec![0.0, 20.0]);
        // Text already past the column: the next word is drawn back at it.
        assert_eq!(at(b"AAAAAAA\tA")[7], 20.0);
        // With a second column the line's second run goes there (the damage page).
        let two: Vec<f32> = place_line(&font, b"A\tA\tA", Some(20.0), Some(50.0))
            .0
            .iter()
            .map(|g| g.0)
            .collect();
        assert_eq!(two, vec![0.0, 20.0, 50.0]);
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
        // Mirrored from 0 over the whole width: wraps to the far edge, the full row.
        let (s, d) = clip_source(
            Rect::new(0.0, 0.0, -128.0, 8.0),
            Rect::new(0.0, 0.0, 64.0, 8.0),
            128.0,
            128.0,
        )
        .unwrap();
        assert_eq!(s, Rect::new(128.0, 0.0, -128.0, 8.0));
        assert_eq!(d, Rect::new(0.0, 0.0, 64.0, 8.0));
    }

    /// The stock binoculars' quarter pieces: a crop half a texel past the picture's edge
    /// (`0.00195313, 0, 1, 1` of 256 texels) keeps its whole destination, so it meets its
    /// mirrored twin (`1, 0, -1, 1`); a crop past the edge by more is still cut.
    #[test]
    fn sub_texel_overrun_is_the_edge() {
        let dst = Rect::new(366.7, 0.0, 879.3, 573.6);
        let (s, d) = clip_source(Rect::new(0.5, 0.0, 256.0, 256.0), dst, 256.0, 256.0).unwrap();
        assert_eq!(s, Rect::new(0.5, 0.0, 255.5, 256.0));
        assert_eq!(d, dst);
        let (s, d) = clip_source(Rect::new(256.0, 0.0, -256.5, 256.0), dst, 256.0, 256.0).unwrap();
        assert_eq!(s, Rect::new(256.0, 0.0, -256.0, 256.0));
        assert_eq!(d, dst);
        let (_, d) = clip_source(Rect::new(8.0, 0.0, 256.0, 256.0), dst, 256.0, 256.0).unwrap();
        assert!(d.w < dst.w - 20.0, "{d:?}");
    }

    /// Pieces that meet on the canvas meet on screen: both sides of a fractional shared
    /// edge round to the same pixel.
    #[test]
    fn pictures_snap_to_whole_pixels() {
        let left = snap_to_pixels(Rect::new(366.7, 0.0, 879.3, 573.6));
        let right = snap_to_pixels(Rect::new(1246.0, 0.0, 879.3, 573.6));
        let below = snap_to_pixels(Rect::new(366.7, 573.6, 879.3, 659.5));
        assert_eq!(left, Rect::new(367.0, 0.0, 879.0, 574.0));
        assert_eq!(left.x + left.w, right.x);
        assert_eq!(left.y + left.h, below.y);
        // Too small to round to a pixel: kept.
        let dot = Rect::new(10.2, 10.2, 0.2, 0.2);
        assert_eq!(snap_to_pixels(dot), dot);
    }

    #[test]
    fn tint_multiplies() {
        assert_eq!(
            mul([255, 128, 0, 255], [255, 255, 255, 128]),
            [255, 128, 0, 128]
        );
    }
}
