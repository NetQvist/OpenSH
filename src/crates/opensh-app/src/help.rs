//! The F1 controls panel and the overlay colours shared by the executables.

use opensh_render::overlay::{GLYPH, OverlayCanvas};

/// Normal text.
pub const TEXT: [u8; 4] = [235, 235, 235, 255];
/// Secondary text.
pub const DIM: [u8; 4] = [160, 170, 180, 255];
/// Titles and highlights.
pub const TITLE: [u8; 4] = [130, 190, 255, 255];
/// Warnings.
pub const WARN: [u8; 4] = [255, 170, 60, 255];

/// A controls list: `(key, action)` rows; an empty key with text is a section title.
pub type Controls<'a> = &'a [(&'a str, &'a str)];

/// Panel geometry at one text scale: `(cell, line, pad, width, height)` in pixels.
fn layout(controls: Controls, cols_all: usize, s: u32) -> (i32, i32, i32, i32, i32) {
    let cell = (GLYPH * s) as i32;
    let line = cell + 3 * s as i32;
    let pad = 6 * s as i32;
    let w = cols_all as i32 * cell + 2 * pad;
    let h = (controls.len() as i32 + 2) * line + 2 * pad;
    (cell, line, pad, w, h)
}

/// Draws the controls panel centred in the area above `bottom` (pixels from the top), on a
/// `panel` coloured background, at the largest text scale up to `max_scale` that fits.
pub fn draw_help(
    c: &mut OverlayCanvas,
    controls: Controls,
    max_scale: u32,
    bottom: i32,
    panel: [u8; 4],
) {
    let cols_key = controls.iter().map(|(k, _)| k.len()).max().unwrap_or(0) + 3;
    let cols_all = controls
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
    // Largest scale at which the panel fits the window (else the smallest).
    let scale = (1..=max_scale.max(1))
        .rev()
        .find(|&s| {
            let (_, _, _, w, h) = layout(controls, cols_all, s);
            w <= c.width() as i32 && h <= bottom
        })
        .unwrap_or(1);
    let (cell, line, pad, w, h) = layout(controls, cols_all, scale);
    let x = ((c.width() as i32 - w) / 2).max(0);
    let y = ((bottom - h) / 2).max(0);
    c.fill_rect(x, y, w as u32, h as u32, panel);
    let mut ty = y + pad;
    c.text(x + pad, ty, "Controls (F1 to close)", TITLE, scale);
    ty += line * 2;
    for (key, action) in controls {
        if key.is_empty() {
            c.text(x + pad, ty, action, TITLE, scale);
        } else {
            c.text(x + pad, ty, key, TEXT, scale);
            c.text(x + pad + cols_key as i32 * cell, ty, action, DIM, scale);
        }
        ty += line;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTROLS: Controls = &[("", "General"), ("F1", "help"), ("R", "reset")];
    const PANEL: [u8; 4] = [8, 12, 18, 225];

    #[test]
    fn panel_is_drawn_centred() {
        let mut c = OverlayCanvas::new(400, 300);
        draw_help(&mut c, CONTROLS, 2, 300, PANEL);
        let img = c.image();
        let px = |x: usize, y: usize| &img.pixels[(y * img.width as usize + x) * 4..][..4];
        assert_eq!(px(0, 0)[3], 0, "corner untouched");
        assert!(px(200, 150).iter().any(|&v| v != 0), "centre painted");
    }

    #[test]
    fn falls_back_to_scale_one_when_too_small() {
        let mut c = OverlayCanvas::new(50, 30);
        draw_help(&mut c, CONTROLS, 2, 30, PANEL); // must not panic
    }
}
