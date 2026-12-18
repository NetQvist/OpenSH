use super::*;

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
pub(super) const SWATCH_MAX: f32 = 8.0;

/// Text alignment from `TextFlags` (our reading, Likely: bit 0 centre, bit 1 right, bit 2
/// vertical centre, bit 3 bottom; see `documentation/ui/README.md`).
pub(super) fn text_align(flags: u32) -> (f32, f32) {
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

pub(super) fn cp1252(text: &str) -> Vec<u8> {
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
    wrap_paragraphs_at(font, text, width, wrap, false)
}

/// [`wrap_paragraphs`], breaking also after a comma with `comma` (the question box's wrap:
/// after a space, a newline or a comma; twoteam/behaviour_spec_two_team.md 4.4 "The question
/// box" (A)).
pub fn wrap_paragraphs_at(
    font: &BitmapFont,
    text: &str,
    width: f32,
    wrap: bool,
    comma: bool,
) -> Vec<(usize, Vec<u8>)> {
    let mut out = Vec::new();
    for (p, para) in text_lines(text).into_iter().enumerate() {
        if !wrap || font.line_width(&para) <= width {
            out.push((p, para));
            continue;
        }
        // Words with whether a space parts each from the one before.
        let mut words: Vec<(bool, Vec<u8>)> = Vec::new();
        let mut word: Vec<u8> = Vec::new();
        let mut spaced = false;
        for &c in &para {
            if c == b' ' {
                words.push((spaced, std::mem::take(&mut word)));
                spaced = true;
            } else {
                word.push(c);
                if comma && c == b',' {
                    words.push((spaced, std::mem::take(&mut word)));
                    spaced = false;
                }
            }
        }
        words.push((spaced, word));
        let mut line: Vec<u8> = Vec::new();
        let mut first = true;
        for (spaced, word) in words {
            if first {
                line.extend_from_slice(&word);
                first = false;
                continue;
            }
            let mut candidate = line.clone();
            if spaced {
                candidate.push(b' ');
            }
            candidate.extend_from_slice(&word);
            if font.line_width(&candidate) <= width {
                line = candidate;
            } else {
                out.push((p, std::mem::take(&mut line)));
                line.extend_from_slice(&word);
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
    /// The question box's text rules ([`crate::state::UiState::set_text_boxed`]): the wrap
    /// also breaks after a comma, a line is drawn only while it fits whole above the box's
    /// bottom edge, and a letter that would end past the box's right edge is not drawn.
    pub boxed: bool,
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
            boxed: false,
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
    let lines = wrap_paragraphs_at(font, text, rect.w / scale.max(1e-3), wrap, style.boxed);
    let lh = font.line_height * scale;
    let (ha, va) = text_align(style.flags);
    let shown = &lines[style.first_line.min(lines.len())..];
    let total_h = lh * shown.len() as f32;
    // An overfull text starts at the top (the question box's too, wrapped or not).
    let mut y = if (wrap || style.boxed) && total_h > rect.h {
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
        // The question box: only whole lines above its bottom edge.
        if style.boxed && y + lh > rect.bottom() + 0.5 {
            break;
        }
        let (glyphs, width) = place_line(font, codes, style.tab, style.tab_second);
        let x0 = rect.x + (rect.w - width * scale) * ha + style.shift_x;
        for (at, c, colour) in glyphs {
            if let Some(g) = font.glyph(c) {
                if style.boxed && x0 + (at + g.w) * scale > rect.right() + 0.5 {
                    continue;
                }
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
pub(super) fn colour_tag(codes: &[u8]) -> Option<(Option<[u8; 4]>, usize)> {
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
pub(super) type PlacedGlyph = (f32, u8, Option<[u8; 4]>);

/// The glyphs of one line with their pen positions (font pixels from the line's start) and
/// colours (`None`: the text's own), and the line's width. Colour tags ([`colour_tag`])
/// draw nothing; a backtick that starts no tag is dropped (GWX's German help file misses
/// one; ours). With `tab`, a run of TABs puts the pen at the column `tab` from the line's
/// start (the observer: a fixed column, not an advance; consecutive TABs land on the same
/// column; text already past it is overdrawn by the next word, drawn back at the column).
pub(super) fn place_line(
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
