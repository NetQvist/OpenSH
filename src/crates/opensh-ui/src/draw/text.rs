//! Text layout: the `TextFlags` bits, line breaking and the one layout of every text box
//! (`documentation/ui/pipeline.md`, "Text"). The flags' meanings and the layout rules are
//! *reference* unless marked ours.

use super::*;

/// `TextFlags` bit: centred.
pub const TEXT_CENTRE: u32 = 0x1;
/// `TextFlags` bit: right-aligned (wins over [`TEXT_CENTRE`]).
pub const TEXT_RIGHT: u32 = 0x2;
/// `TextFlags` bit: centred vertically, only when the text fits the box's height.
pub const TEXT_VCENTRE: u32 = 0x4;
/// `TextFlags` bit: bottom-aligned (wins over [`TEXT_VCENTRE`]).
pub const TEXT_BOTTOM: u32 = 0x8;
/// `TextFlags` bit: word wrap; a line breaks before a word that does not fit, after a
/// space, a line break or a comma, and a word wider than the box is split between its
/// letters. Without it a line breaks before the first letter that does not fit.
pub const TEXT_WRAP: u32 = 0x10;
/// `TextFlags` bit: a single line, never broken (only the text's own `|` breaks start a
/// new line, ours).
pub const TEXT_SINGLE_LINE: u32 = 0x20;
/// `TextFlags` bit: no clipping and no breaking: letters past the box's right edge and
/// lines past its bottom are drawn.
pub const TEXT_NO_CLIP: u32 = 0x100;
/// Most lines holding a glyph a text is laid out in; the rest is dropped (*reference*). A
/// safety bound on real content only: lines without a glyph (a `||` blank line) never count
/// towards it, and breaking never makes such lines (ours).
pub const MAX_LINES: usize = 1024;
/// The main menu's ticker page (*data*: the layout's `Page fore`, whose one text, a
/// zero-width static text at the canvas's right edge, scrolls in from the right).
pub const TICKER_PAGE: &str = "fore";
/// Ticker speed in canvas pixels per second (ours; the observed ticker moves slowly).
pub const TICKER_SPEED: f32 = 60.0;
/// Seconds an animated scroll's text (`1043`, the credits page's `Scroll`) takes to rise
/// one line (the observer: about half a second per line); the speed follows the font's
/// line height.
pub const ANIM_SCROLL_LINE_SECONDS: f32 = 0.5;
/// Screen pixels a glyph or a line may reach past its box and still count as inside (the
/// canvas-to-screen scale's rounding; ours).
const CLIP_SLACK: f32 = 0.5;
/// Font pixels a line may reach past the box's width and still fit (float rounding; ours).
const FIT_SLACK: f32 = 0.01;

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

/// Text alignment from `TextFlags`: (horizontal, vertical) fractions of the free space
/// (right over centre, bottom over vertical centre).
pub(super) fn text_align(flags: u32) -> (f32, f32) {
    let h = if flags & TEXT_RIGHT != 0 {
        1.0
    } else if flags & TEXT_CENTRE != 0 {
        0.5
    } else {
        0.0
    };
    let v = if flags & TEXT_BOTTOM != 0 {
        1.0
    } else if flags & TEXT_VCENTRE != 0 {
        0.5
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

/// Lines of `text` for a box `width` font pixels wide ([`break_text`] with no tab stops):
/// with `wrap` by words ([`TEXT_WRAP`]), without it between letters.
pub fn wrap_lines(font: &BitmapFont, text: &str, width: f32, wrap: bool) -> Vec<Vec<u8>> {
    let flags = if wrap { TEXT_WRAP } else { 0 };
    break_text(font, text, width, flags, None, None)
        .into_iter()
        .map(|(_, line)| line)
        .collect()
}

/// One laid-out line: the index of the `|`-separated paragraph it comes from and its
/// cp1252 codes.
pub type TextLine = (usize, Vec<u8>);

/// Breaks `text` into the lines of a box `width` font pixels wide, by `flags`: `|` always
/// ends a line; with [`TEXT_SINGLE_LINE`] or [`TEXT_NO_CLIP`] nothing else does, and such a
/// line is kept whole however long it is; else a line that does not fit breaks by words
/// with [`TEXT_WRAP`], between letters without it. A glyph wider than the box takes a line
/// of its own, so a box narrower than every glyph holds one glyph a line; breaking never
/// makes a line without a glyph. At most [`MAX_LINES`] lines with glyphs. `tab`, `second`:
/// the tab stops of [`place_line`].
pub fn break_text(
    font: &BitmapFont,
    text: &str,
    width: f32,
    flags: u32,
    tab: Option<f32>,
    second: Option<f32>,
) -> Vec<TextLine> {
    let m = Measure { font, tab, second };
    let width = width + FIT_SLACK;
    let breaks = flags & (TEXT_SINGLE_LINE | TEXT_NO_CLIP) == 0;
    let mut lines = Lines::default();
    for (p, para) in text_lines(text).into_iter().enumerate() {
        if lines.full() {
            break;
        }
        if !breaks || m.extent(&para) <= width {
            lines.push(&m, p, para);
        } else if flags & TEXT_WRAP != 0 {
            m.break_words(p, &para, width, &mut lines);
        } else {
            m.break_letters(p, &para, width, &mut lines);
        }
    }
    lines.out
}

/// The lines laid out so far and how many of them hold a glyph ([`MAX_LINES`]).
#[derive(Default)]
struct Lines {
    out: Vec<TextLine>,
    inked: usize,
}

impl Lines {
    /// Whether [`MAX_LINES`] lines with glyphs are laid out.
    fn full(&self) -> bool {
        self.inked >= MAX_LINES
    }

    /// Adds a line of paragraph `p` unless the text is full.
    fn push(&mut self, m: &Measure, p: usize, codes: Vec<u8>) {
        if self.full() {
            return;
        }
        if m.inked(&codes) {
            self.inked += 1;
        }
        self.out.push((p, codes));
    }
}

/// A font with its tab stops, measuring lines as [`place_line`] places them.
struct Measure<'a> {
    font: &'a BitmapFont,
    tab: Option<f32>,
    second: Option<f32>,
}

impl Measure<'_> {
    /// The right edge of a line's rightmost glyph in font pixels (0 without glyphs).
    fn extent(&self, codes: &[u8]) -> f32 {
        let mut right = 0.0f32;
        walk(self.font, codes, self.tab, self.second, |_, pen, c, _| {
            right = right.max(pen + self.font.ink(c));
            true
        });
        right
    }

    /// Whether a line draws a glyph: a code other than the space that the font has.
    fn inked(&self, codes: &[u8]) -> bool {
        let mut inked = false;
        walk(self.font, codes, self.tab, self.second, |_, _, c, _| {
            inked = c != b' ' && self.font.glyph(c).is_some();
            !inked
        });
        inked
    }

    /// Index of the first code of `codes` that does not fit `width` after at least one
    /// that is drawn before it (the first code always fits: a glyph wider than the box
    /// takes a line of its own).
    fn first_over(&self, codes: &[u8], width: f32) -> Option<usize> {
        let (mut cut, mut placed) = (None, false);
        walk(self.font, codes, self.tab, self.second, |i, pen, c, _| {
            if placed && pen + self.font.ink(c) > width {
                cut = Some(i);
                return false;
            }
            placed = true;
            true
        });
        cut
    }

    /// Breaks paragraph `p` before each letter that would pass `width`. A run of blanks
    /// cut off at a break is dropped, never left as a line of its own (ours).
    fn break_letters(&self, p: usize, codes: &[u8], width: f32, lines: &mut Lines) {
        let start = lines.out.len();
        let mut rest = codes;
        while let Some(i) = self.first_over(rest, width) {
            if lines.full() {
                return;
            }
            if self.inked(&rest[..i]) {
                lines.push(self, p, rest[..i].to_vec());
            }
            rest = &rest[i..];
        }
        // The paragraph keeps at least one line.
        if self.inked(rest) || lines.out.len() == start {
            lines.push(self, p, rest.to_vec());
        }
    }

    /// Breaks paragraph `p` before each word that would pass `width`; words end after a
    /// space or a comma; a word wider than `width` is split between its letters. The
    /// spaces at a break, before or after it, are dropped (ours); the paragraph's own
    /// trailing blanks stay.
    fn break_words(&self, p: usize, codes: &[u8], width: f32, lines: &mut Lines) {
        let start = lines.out.len();
        let mut line: Vec<u8> = Vec::new();
        for word in words(codes) {
            if lines.full() {
                return;
            }
            // Blanks after a break (a comma's space) do not start the next line.
            if line.is_empty() && lines.out.len() > start && trim_spaces(word).is_empty() {
                continue;
            }
            let mut candidate = line.clone();
            candidate.extend_from_slice(word);
            if self.extent(trim_spaces(&candidate)) <= width {
                line = candidate;
                continue;
            }
            // A line of blanks alone is dropped, not left as an empty line.
            if self.inked(&line) {
                lines.push(self, p, trim_spaces(&line).to_vec());
            }
            line.clear();
            let core = trim_spaces(word);
            if self.extent(core) <= width {
                line.extend_from_slice(word);
                continue;
            }
            // Split between the letters; the last piece goes on with the word's blank. A
            // piece of codes the font has no glyph for draws nothing and is dropped.
            let mut rest = core;
            while let Some(i) = self.first_over(rest, width) {
                if lines.full() {
                    return;
                }
                if self.inked(&rest[..i]) {
                    lines.push(self, p, rest[..i].to_vec());
                }
                rest = &rest[i..];
            }
            line.extend_from_slice(rest);
            line.extend_from_slice(&word[core.len()..]);
        }
        if self.inked(&line) || lines.out.len() == start {
            lines.push(self, p, line);
        }
    }
}

/// The words of a paragraph, each with the space or comma that ends it.
fn words(codes: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, &c) in codes.iter().enumerate() {
        if c == b' ' || c == b',' {
            out.push(&codes[start..=i]);
            start = i + 1;
        }
    }
    out.push(&codes[start..]);
    out
}

/// `codes` without its trailing spaces.
fn trim_spaces(codes: &[u8]) -> &[u8] {
    let end = codes.iter().rposition(|&c| c != b' ').map_or(0, |i| i + 1);
    &codes[..end]
}

/// How a text is laid out in its box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    /// `TextFlags` (alignment, breaking, clipping: the `TEXT_*` bits).
    pub flags: u32,
    /// Canvas → screen scale (the bitmap fonts are drawn at canvas size times this).
    pub scale: f32,
    /// Colour.
    pub tint: [u8; 4],
    /// Screen scissor (scrolling texts clip to their box), on top of the box's own
    /// clipping.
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

/// The front end's pointer tooltip ([`Ui::cursor_tooltip`]), tuned on the
/// office screens: the box's top-left corner from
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

/// Lays out `text` in `rect` (screen pixels) by `style` and emits its glyph quads; returns
/// the number of lines. The one text layout of every box:
/// - lines from [`break_text`] for the box's width, shown from `style.first_line` on;
/// - centred or right-aligned by the line's advances less one letter spacing; a line
///   wider than the box starts at its left edge instead;
/// - centred vertically or bottom-aligned only when all the text's lines fit the box's
///   height (their height: lines × line height, less the line gap for a single line,
///   *reference*), else from the top;
/// - unless [`TEXT_NO_CLIP`]: a glyph whose right edge passes the box's is dropped with
///   the rest of its line (never a line's first glyph: one wider than the box has its own
///   line and is drawn from the box's left edge), and only whole lines within the box's
///   height are drawn.
pub fn layout_text(
    font: &BitmapFont,
    text: &str,
    rect: Rect,
    style: &TextStyle,
    out: &mut Vec<DrawCmd>,
) -> usize {
    let scale = style.scale.max(1e-3);
    let clips = style.flags & TEXT_NO_CLIP == 0;
    let lines = break_text(
        font,
        text,
        rect.w / scale,
        style.flags,
        style.tab,
        style.tab_second,
    );
    let lh = font.line_height * scale;
    let (ha, va) = text_align(style.flags);
    let shown = &lines[style.first_line.min(lines.len())..];
    // Whether the text fits counts all its lines, not only those from the scroll position:
    // a scrolled overfull text stays at the top.
    let total_h = match lines.len() {
        0 => 0.0,
        1 => lh - font.line_gap * scale,
        n => lh * n as f32,
    };
    let mut y = if total_h <= rect.h + CLIP_SLACK {
        rect.y + (rect.h - total_h) * va
    } else {
        rect.y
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
        if clips && y + lh - font.line_gap * scale > rect.bottom() + CLIP_SLACK {
            break;
        }
        let (glyphs, pen) = place_line(font, codes, style.tab, style.tab_second);
        let width = if glyphs.is_empty() {
            0.0
        } else {
            (pen - font.spacing) * scale
        };
        let x0 = if width > rect.w + CLIP_SLACK {
            rect.x
        } else {
            rect.x + (rect.w - width) * ha
        } + style.shift_x;
        let right = rect.right() + CLIP_SLACK;
        for (k, (at, c, colour)) in glyphs.into_iter().enumerate() {
            // A line's first glyph is drawn even when wider than the box (its own line).
            if clips && k > 0 && x0 + (at + font.ink(c)) * scale > right {
                break;
            }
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
    let pen = walk(font, codes, tab, second, |_, at, c, colour| {
        out.push((at, c, colour));
        true
    });
    (out, pen)
}

/// Walks a line as [`place_line`] places it: `f(index, pen, code, colour)` for each code
/// drawn (its index in `codes`) until `f` returns `false`; returns the pen's end. Every
/// code advances by its width plus the font's letter spacing.
fn walk(
    font: &BitmapFont,
    codes: &[u8],
    tab: Option<f32>,
    second: Option<f32>,
    mut f: impl FnMut(usize, f32, u8, Option<[u8; 4]>) -> bool,
) -> f32 {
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
        if !f(i, pen, c, colour) {
            break;
        }
        pen += font.advance(c);
        i += 1;
    }
    pen
}
