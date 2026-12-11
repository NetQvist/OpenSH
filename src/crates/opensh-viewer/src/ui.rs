//! Viewer overlay UI: the F1 controls list, the model search box and the status bar, drawn
//! with `opensh_render::overlay` into an image the size of the window.

use opensh_render::RgbaImage;
use opensh_render::overlay::{GLYPH, OverlayCanvas};

/// Every control, shown by F1 (key, action). An empty key with text is a section title.
pub const CONTROLS: &[(&str, &str)] = &[
    ("", "General"),
    ("F1", "show / hide this list"),
    ("Ctrl+F or /", "search models (type any part of the path)"),
    (
        "  in the search",
        "Up/Down/PgUp/PgDn select, Enter loads, Esc closes",
    ),
    ("Tab or F", "switch orbit / fly (first person) camera"),
    ("R", "reset the view"),
    ("Esc", "release the mouse, close search or help, quit"),
    ("", "Light"),
    ("[ / ]", "turn the sun left / right (15 degrees)"),
    ("- / =", "lower / raise the sun (5 degrees)"),
    ("B", "sky / flat background"),
    ("H", "shadows on / off"),
    ("G", "glare (bloom) on / off"),
    ("X", "auto / manual exposure"),
    ("; / '", "exposure compensation -0.5 / +0.5 EV (auto mode)"),
    ("", "Animation (models with clips)"),
    ("P", "play / pause the current clip (loops)"),
    (", / .", "previous / next clip (rewinds)"),
    ("", "Orbit camera"),
    ("Left drag", "rotate around the model"),
    ("Mouse wheel", "zoom in / out"),
    ("", "Fly camera"),
    ("Right/left mouse", "hold to look around (mouse captured)"),
    ("W / S", "move forward / back along the view"),
    ("A / D", "move left / right"),
    ("E, Space, PgUp", "move up"),
    ("Q, C, PgDn", "move down"),
    ("Arrow keys", "turn left / right, look up / down"),
    ("Shift / Alt", "hold for 5x faster / 5x slower"),
    (
        "Mouse wheel",
        "change the base speed (shown in the title bar)",
    ),
];

const TEXT: [u8; 4] = [235, 235, 235, 255];
const DIM: [u8; 4] = [160, 170, 180, 255];
const TITLE: [u8; 4] = [130, 190, 255, 255];
const WARN: [u8; 4] = [255, 170, 60, 255];
const PANEL: [u8; 4] = [8, 12, 18, 210];
const SELECTED: [u8; 4] = [50, 100, 160, 230];

/// The open search box.
#[derive(Debug, Default)]
pub struct Search {
    pub query: String,
    pub results: Vec<String>,
    pub selected: usize,
    /// First visible result row.
    pub scroll: usize,
}

impl Search {
    /// Moves the selection by `delta` rows (clamped).
    pub fn move_selection(&mut self, delta: isize) {
        if self.results.is_empty() {
            self.selected = 0;
            return;
        }
        let last = self.results.len() as isize - 1;
        self.selected = (self.selected as isize + delta).clamp(0, last) as usize;
    }

    /// The selected path, if any.
    pub fn selection(&self) -> Option<&str> {
        self.results.get(self.selected).map(String::as_str)
    }
}

/// Overlay state.
#[derive(Debug, Default)]
pub struct Ui {
    pub help: bool,
    pub search: Option<Search>,
    /// Shown model (virtual path or "demo scene").
    pub model: String,
    /// Animation status of the shown model, if it has clips.
    pub anim: Option<String>,
    /// Exposure mode and compensation, e.g. "exposure auto -1.0 EV".
    pub exposure: String,
    /// One-line message (load result, errors); `warn` colours it.
    pub message: Option<(String, bool)>,
    /// Total number of searchable models (0 = no data roots).
    pub library_size: usize,
    /// The overlay must be redrawn.
    pub dirty: bool,
}

impl Ui {
    /// Draws the overlay for a `width` × `height` window.
    pub fn draw(&mut self, width: u32, height: u32) -> RgbaImage {
        let mut c = OverlayCanvas::new(width, height);
        let scale = if height >= 700 && width >= 1100 { 2 } else { 1 };
        let g = (GLYPH * scale) as i32;
        let line = g + 3 * scale as i32;
        let pad = 6 * scale as i32;

        // Status bar.
        let bar_h = line + pad;
        let bar_y = height as i32 - bar_h;
        c.fill_rect(0, bar_y, width, bar_h as u32, PANEL);
        let ty = bar_y + (bar_h - g) / 2;
        match &self.message {
            Some((m, warn)) => {
                c.text(pad, ty, m, if *warn { WARN } else { TEXT }, scale);
            }
            None => {
                let x = c.text(pad, ty, &self.model, TEXT, scale);
                let x = if self.exposure.is_empty() {
                    x
                } else {
                    c.text(x, ty, &format!("   {}", self.exposure), DIM, scale)
                };
                let x = match &self.anim {
                    Some(a) => c.text(x, ty, &format!("   {a}"), TITLE, scale),
                    None => x,
                };
                c.text(x, ty, "   F1 controls   Ctrl+F search", DIM, scale);
            }
        }

        if self.help {
            draw_help(&mut c, 2, bar_y);
        }
        if let Some(search) = self.search.as_mut() {
            draw_search(&mut c, search, self.library_size, scale, line, pad, bar_y);
        }
        self.dirty = false;
        c.image().clone()
    }
}

fn draw_help(c: &mut OverlayCanvas, max_scale: u32, bottom: i32) {
    let cols_key = CONTROLS.iter().map(|(k, _)| k.len()).max().unwrap_or(0) + 3;
    let cols_all = CONTROLS
        .iter()
        .map(|(k, a)| {
            if k.is_empty() {
                a.len()
            } else {
                cols_key + a.len()
            }
        })
        .max()
        .unwrap_or(0);
    let layout = |s: u32| {
        let cell = (GLYPH * s) as i32;
        let line = cell + 3 * s as i32;
        let pad = 6 * s as i32;
        let w = cols_all as i32 * cell + 2 * pad;
        let h = (CONTROLS.len() as i32 + 2) * line + 2 * pad;
        (cell, line, pad, w, h)
    };
    // Largest scale at which the panel fits the window (else the smallest).
    let scale = (1..=max_scale.max(1))
        .rev()
        .find(|&s| {
            let (_, _, _, w, h) = layout(s);
            w <= c.width() as i32 && h <= bottom
        })
        .unwrap_or(1);
    let (cell, line, pad, w, h) = layout(scale);
    let w = w as u32;
    let x = ((c.width() as i32 - w as i32) / 2).max(0);
    let y = ((bottom - h) / 2).max(0);
    c.fill_rect(x, y, w, h as u32, PANEL);
    let mut ty = y + pad;
    c.text(x + pad, ty, "Controls (F1 to close)", TITLE, scale);
    ty += line * 2;
    for (key, action) in CONTROLS {
        if key.is_empty() {
            c.text(x + pad, ty, action, TITLE, scale);
        } else {
            c.text(x + pad, ty, key, TEXT, scale);
            c.text(x + pad + cols_key as i32 * cell, ty, action, DIM, scale);
        }
        ty += line;
    }
}

fn draw_search(
    c: &mut OverlayCanvas,
    s: &mut Search,
    total: usize,
    scale: u32,
    line: i32,
    pad: i32,
    bottom: i32,
) {
    let cell = (GLYPH * scale) as i32;
    let margin = 2 * pad;
    let w = (c.width() as i32 - 2 * margin).clamp(0, 110 * cell) as u32;
    let x = (c.width() as i32 - w as i32) / 2;
    let y = margin;
    let rows = (((bottom - y - margin) - 3 * line - 2 * pad) / line).max(1) as usize;
    let shown = s.results.len().min(rows);
    // Keep the selection visible.
    if s.selected < s.scroll {
        s.scroll = s.selected;
    } else if s.selected >= s.scroll + rows {
        s.scroll = s.selected + 1 - rows;
    }
    let h = (shown as i32 + 2) * line + 2 * pad + line / 2;
    c.fill_rect(x, y, w, h as u32, PANEL);
    let mut ty = y + pad;
    let after = c.text(x + pad, ty, "Find model: ", TITLE, scale);
    let after = c.text(after, ty, &s.query, TEXT, scale);
    c.text(after, ty, "_", TITLE, scale);
    let count = format!("{} of {total}", s.results.len());
    let cx = x + w as i32 - pad - OverlayCanvas::text_width(&count, scale) as i32;
    c.text(cx, ty, &count, DIM, scale);
    ty += line + line / 2;
    if s.results.is_empty() {
        let msg = if total == 0 {
            "no data roots: start the viewer with --data <dir> or set OPENSH_DATA"
        } else {
            "no match"
        };
        c.text(x + pad, ty, msg, WARN, scale);
        return;
    }
    let max_cols = ((w as i32 - 2 * pad) / cell).max(4) as usize;
    for (i, path) in s.results.iter().enumerate().skip(s.scroll).take(rows) {
        if i == s.selected {
            c.fill_rect(
                x + pad / 2,
                ty - scale as i32,
                w - pad as u32,
                line as u32,
                SELECTED,
            );
        }
        // Long paths keep their end (the file name).
        let chars = path.chars().count();
        let text = if chars > max_cols {
            let tail: String = path.chars().skip(chars - (max_cols - 3)).collect();
            format!("...{tail}")
        } else {
            path.clone()
        };
        c.text(x + pad, ty, &text, TEXT, scale);
        ty += line;
    }
}
