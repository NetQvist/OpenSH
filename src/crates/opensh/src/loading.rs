//! The loading screen between the menus and a mission (`documentation/game/loading.md`, "The
//! loading steps"): the mission's loading picture with the progress bar filling, drawn with the 2D
//! interface.
//!
//! The layout file has no loading page. The picture comes from the mission folder's
//! `Media.cfg` (`[Loading] Map=<file>` in `data/Menu/Loading/`, `notes/formats/cfg.md`).
//! The pictures are 1024×1024 textures (GWX: 1440×1440, the same layout scaled) whose top
//! 4:3 part is the screen, the empty bar frame included. Its place differs per data set, so
//! [`detect_frame`] finds it in the pixels (a dark rectangle with a thin lighter outline,
//! wide and short) and the result is cached per picture; the stock position is the fallback.
//! Frames on the 1024×768 canvas, inside rectangle x, y, w, h (`notes/formats/cfg.md`):
//! stock (59, 690, 555, 14), OAE (59, 378, 532, 36), GWX (57, 686, 535, 21); the observed
//! loading screens (`notes/observed/ui/loading-screens.md`) show a thin outlined bar with a
//! dark red fill growing from the left, no text. OpenSH fills the inside of the frame; the
//! picture is placed like a stock screen page
//! (ADR 0008: uniform scale, centred, sides extended).

use opensh_formats::ini::{Comments, Ini};
use opensh_formats::tga;

use opensh_ui::Ui;
use opensh_ui::assets::{Texture, TextureId};
use opensh_ui::draw::{DrawCmd, DrawList};
use opensh_ui::tree::Rect;
use opensh_vfs::Vfs;

/// Folder of the loading pictures.
pub const LOADING_DIR: &str = "data/Menu/Loading";
/// The picture when a mission names none (the single missions' own choice in every data
/// set).
pub const DEFAULT_PICTURE: &str = "SingleMissions.tga";

/// The stock canvas the picture fills (4:3).
const CANVAS: (f32, f32) = (1024.0, 768.0);
/// The inside of the stock pictures' bar frame on the 1024×768 canvas (data; module docs),
/// the fallback when a picture shows no frame.
const BAR: Bar = (59.0, 690.0, 555.0, 14.0);
/// A bar rectangle (x, y, w, h) in texels of the 1024×768 canvas.
pub type Bar = (f32, f32, f32, f32);

/// A loaded loading picture: its texture and the bar frame found in its pixels (once, when
/// the picture is loaded).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Picture {
    /// The picture's texture.
    pub texture: TextureId,
    /// The bar's rectangle on the 1024x768 canvas ([`detect_frame`], else the stock `BAR`).
    pub bar: Bar,
}

/// Luma (0..255) of an RGBA pixel.
fn luma(px: &[u8]) -> u32 {
    (px[0] as u32 * 77 + px[1] as u32 * 150 + px[2] as u32 * 29) >> 8
}

/// Finds the empty bar frame in a picture's pixels (ours): a dark rectangle, wide and short,
/// enclosed by a thin light outline. Dark runs per row are chained into candidates; a
/// candidate scores by the share of its four sides that has a light texel within two texels
/// of the dark area. Returns the dark inside (x, y, w, h) of the best candidate on the
/// 1024×768 canvas (larger pictures are scaled down), or `None`.
pub fn detect_frame(rgba: &[u8], width: u32, height: u32) -> Option<Bar> {
    // The second pass bridges single noisy texels inside the bar (GWX museum picture); it is
    // not the first because it would bridge a faint outline into the surroundings.
    detect_pass(rgba, width, height, false).or_else(|| detect_pass(rgba, width, height, true))
}

/// One detection pass of [`detect_frame`]; `bridge` lets a dark run cross a single lighter texel.
fn detect_pass(rgba: &[u8], width: u32, height: u32, bridge: bool) -> Option<Bar> {
    // Thresholds are on luma: the inside is black (stock, GWX) or dark grey (OAE, about 29);
    // the outline is white (stock, OAE) or faint (GWX, about 45), so it only has to be a
    // clear step above the inside.
    const DARK: u32 = 40;
    const STEP: u32 = 25;
    let (w, h) = (width as usize, height as usize);
    // Pictures are 1024 wide or scaled copies of that canvas (1440).
    let k = w as f32 / CANVAS.0;
    let min_run = (64.0 * k) as usize;
    let max_h = (80.0 * k) as usize;
    // Only the 4:3 screen part of the picture.
    let rows = h.min(w * 3 / 4);
    let at = |x: usize, y: usize| luma(&rgba[(y * w + x) * 4..]);
    // Candidate: (x0, x1, y0, y1) with inclusive extents.
    let mut cands: Vec<(usize, usize, usize, usize)> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for y in 0..rows {
        let mut now = Vec::new();
        let mut x = 0;
        while x < w {
            if at(x, y) >= DARK {
                x += 1;
                continue;
            }
            let x0 = x;
            // A single lighter texel (noise) does not end a run.
            while x < w && (at(x, y) < DARK || (bridge && x + 1 < w && at(x + 1, y) < DARK)) {
                x += 1;
            }
            let x1 = x - 1;
            if x1 + 1 - x0 < min_run {
                continue;
            }
            let hit = open.iter().copied().find(|&i| {
                let c = &cands[i];
                c.0.abs_diff(x0) <= 2 && c.1.abs_diff(x1) <= 2
            });
            match hit {
                Some(i) => {
                    cands[i].3 = y;
                    now.push(i);
                }
                None => {
                    cands.push((x0, x1, y, y));
                    now.push(cands.len() - 1);
                }
            }
        }
        open = now;
    }
    // Pieces of one bar that a few noisy rows split are joined again.
    let mut i = 0;
    while i < cands.len() {
        let a = cands[i];
        let joined = (0..cands.len()).find(|&j| {
            let b = cands[j];
            j != i
                && a.0.abs_diff(b.0) <= 2
                && a.1.abs_diff(b.1) <= 2
                && b.2 > a.3
                && b.2 - a.3 <= 3
        });
        match joined {
            Some(j) => {
                cands[i].3 = cands[j].3;
                cands.remove(j);
                i = 0;
            }
            None => i += 1,
        }
    }
    let side = |n: usize, f: &dyn Fn(usize) -> bool| -> f32 {
        (0..n).filter(|&i| f(i)).count() as f32 / n as f32
    };
    let mut best: Option<(f32, usize, Bar)> = None;
    for &(x0, x1, y0, y1) in &cands {
        let (cw, ch) = (x1 + 1 - x0, y1 + 1 - y0);
        if ch < 4 || ch > max_h || cw < 6 * ch || y0 < 2 || x0 < 2 || x1 + 3 >= w || y1 + 3 >= rows
        {
            continue;
        }
        let mid = y0 + ch / 2;
        let inside = (x0..=x1).map(|x| at(x, mid)).sum::<u32>() / cw as u32;
        let light = |x: usize, y: usize| at(x, y) >= inside + STEP;
        let top = side(cw, &|i| (1..=2).any(|d| light(x0 + i, y0 - d)));
        let bottom = side(cw, &|i| (1..=2).any(|d| light(x0 + i, y1 + d)));
        let left = side(ch, &|i| (1..=2).any(|d| light(x0 - d, y0 + i)));
        let right = side(ch, &|i| (1..=2).any(|d| light(x1 + d, y0 + i)));
        let score = top.min(bottom).min(left).min(right);
        if score < 0.8 {
            continue;
        }
        if best.is_none_or(|(s, a, _)| (score, cw * ch) > (s, a)) {
            best = Some((
                score,
                cw * ch,
                (x0 as f32 / k, y0 as f32 / k, cw as f32 / k, ch as f32 / k),
            ));
        }
    }
    best.map(|b| b.2)
}

/// Folder of the museum's `Media.cfg`, the one picture config whose `[Loading] Path` is used
/// (no mission folder's file has an active one).
const MUSEUM_CFG: &str = "data/Museum/Media.cfg";

/// The bar from a `Media.cfg` `[Loading] Path=x,y x,y ...` line (`bytes` is the file), given
/// the `frame` found in the picture. The points are on the 1024×768 canvas; the data's default
/// is `59,690 250,690 550,690`, whose first point is the stock frame's top-left corner (our
/// reading, medium confidence). So the bar starts at the first point, runs to the last
/// point's x and keeps the frame's height. A path with a point outside the canvas (GWX's
/// active line has y 1001, which fits neither the canvas nor the frame drawn in its picture)
/// or with fewer than two points is ignored: `None`.
pub fn path_bar(bytes: &[u8], frame: Bar) -> Option<Bar> {
    let ini = Ini::parse(bytes, Comments::Inline);
    let line = ini.get("Loading", "Path")?;
    let pts: Vec<(f32, f32)> = line
        .split_whitespace()
        .map(|p| {
            let (x, y) = p.split_once(',')?;
            Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
        })
        .collect::<Option<_>>()?;
    let (first, last) = (*pts.first()?, *pts.last()?);
    let inside =
        |&(x, y): &(f32, f32)| (0.0..=CANVAS.0).contains(&x) && (0.0..CANVAS.1).contains(&y);
    if pts.len() < 2 || !pts.iter().all(inside) || last.0 <= first.0 {
        return None;
    }
    Some((first.0, first.1, last.0 - first.0, frame.3))
}

/// The bar of the picture at `picture` when the museum's `Media.cfg` names it and has a usable
/// `Path` ([`path_bar`]), else `frame`.
fn cfg_path_bar(vfs: &Vfs, picture: &str, frame: Bar) -> Bar {
    let Ok(bytes) = vfs.read(MUSEUM_CFG) else {
        return frame;
    };
    let named = Ini::parse(&bytes, Comments::Inline)
        .get("Loading", "Map")
        .map(|m| format!("{LOADING_DIR}/{}", m.trim()));
    if named.is_some_and(|n| n.eq_ignore_ascii_case(picture)) {
        path_bar(&bytes, frame).unwrap_or(frame)
    } else {
        frame
    }
}

/// Fill colour (ours: the observed dark red, by eye).
const FILL: [u8; 4] = [122, 18, 14, 255];

/// The loading picture of a mission file (virtual path of the `.mis`): the `Map` of the
/// `Media.cfg` next to it, else [`DEFAULT_PICTURE`]; `None` when that file is missing too.
pub fn picture_for(vfs: &Vfs, mission: Option<&str>) -> Option<String> {
    let named = mission
        .and_then(|m| m.rsplit_once('/'))
        .and_then(|(dir, _)| vfs.read(&format!("{dir}/Media.cfg")).ok())
        .and_then(|bytes| {
            Ini::parse(&bytes, Comments::Inline)
                .get("Loading", "Map")
                .map(|m| m.trim().to_string())
        })
        .filter(|m| !m.is_empty());
    [named.as_deref(), Some(DEFAULT_PICTURE)]
        .into_iter()
        .flatten()
        .map(|m| format!("{LOADING_DIR}/{m}"))
        .find(|p| vfs.exists(p))
}

/// Loads a loading picture as an opaque texture: the 16-bit pictures carry a one-bit
/// alpha channel that is clear everywhere (stock `SingleMissions.tga`, `museum.tga`), so
/// alpha is ignored (ours). `None` (logged) when it does not load.
pub fn load_picture(ui: &mut Ui, path: &str) -> Option<Picture> {
    let image = ui
        .vfs
        .read(path)
        .map_err(|e| e.to_string())
        .and_then(|b| tga::decode(&b).map_err(|e| e.to_string()));
    match image {
        Ok(mut img) => {
            for px in img.rgba.chunks_exact_mut(4) {
                px[3] = 255;
            }
            let frame = detect_frame(&img.rgba, img.width, img.height).unwrap_or(BAR);
            let bar = cfg_path_bar(&ui.vfs, path, frame);
            let texture = Texture::from_rgba(path, img.width, img.height, img.rgba);
            Some(Picture {
                texture: ui.textures.insert(texture),
                bar,
            })
        }
        Err(e) => {
            tracing::warn!(path, error = %e, "loading picture not loaded");
            None
        }
    }
}

/// The screen rectangle of the 4:3 picture on a `w`×`h` screen.
pub fn picture_rect(w: f32, h: f32) -> Rect {
    let s = (h / CANVAS.1).min(w / CANVAS.0);
    let (pw, ph) = (CANVAS.0 * s, CANVAS.1 * s);
    Rect::new((w - pw) * 0.5, (h - ph) * 0.5, pw, ph)
}

/// The loading screen: `picture` (from [`load_picture`]; black without one) and
/// the bar at `progress` (0..1), for a `w`×`h` screen.
pub fn draw(ui: &Ui, picture: Option<Picture>, progress: f32, (w, h): (u32, u32)) -> DrawList {
    let (w, h) = (w as f32, h as f32);
    let page = picture_rect(w, h);
    let mut bar = BAR;
    let mut list = DrawList::default();
    list.cmds.push(DrawCmd::Fill {
        dst: Rect::new(0.0, 0.0, w, h),
        color: [0, 0, 0, 255],
    });
    if let Some(Picture {
        texture: id,
        bar: found,
    }) = picture
        && let Some(t) = ui.textures.get(id)
    {
        // The screen is the top 4:3 part of the texture.
        bar = found;
        let (tw, th) = (t.width() as f32, t.height() as f32);
        list.cmds.push(DrawCmd::Image {
            texture: id,
            src: Rect::new(0.0, 0.0, tw, th.min(tw * CANVAS.1 / CANVAS.0)),
            dst: page,
            tint: [255; 4],
            clip: None,
        });
        list.cmds.push(DrawCmd::ExtendEdges { content: page });
    }
    let s = page.w / CANVAS.0;
    let p = progress.clamp(0.0, 1.0);
    if p > 0.0 {
        list.cmds.push(DrawCmd::Fill {
            dst: Rect::new(
                page.x + bar.0 * s,
                page.y + bar.1 * s,
                bar.2 * s * p,
                bar.3 * s,
            ),
            color: FILL,
        });
    }
    list
}

/// The caption under the loading bar (a multiplayer battle's "Synchronizing", "Changing
/// Files" or "Generating" line, `LoadingView::caption`): `text` centred on the picture's
/// page just below the bar, in the first font the layout has, as tall as the bar's frame
/// allows (at least one text line of the page's canvas).
pub fn draw_caption(
    ui: &mut Ui,
    list: &mut DrawList,
    picture: Option<Picture>,
    text: &str,
    (w, h): (u32, u32),
) {
    let page = picture_rect(w as f32, h as f32);
    let s = page.w / CANVAS.0;
    let bar = picture.map_or(BAR, |p| p.bar);
    let ids: Vec<u32> = ui.tree.layout.items.iter().filter_map(|i| i.font).collect();
    let font = ids.into_iter().find_map(|id| {
        ui.fonts
            .load(&ui.vfs, &ui.tree.layout, &mut ui.textures, id)
            .cloned()
    });
    let Some(font) = font else {
        return;
    };
    let line = font.line_height.max(1.0);
    let rect = Rect::new(
        page.x,
        page.y + (bar.1 + bar.3) * s + 6.0 * s,
        page.w,
        line * s * 1.5,
    );
    // Centred both ways (`TextFlags` bits 0 and 2); light grey is *our choice* (the data's
    // loading page has no caption item to take a colour from).
    let style = opensh_ui::draw::TextStyle::new(1 | 4, s, [220, 220, 220, 255]);
    opensh_ui::draw::layout_text(&font, text, rect, &style, &mut list.cmds);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_fits_four_by_three() {
        let r = picture_rect(1920.0, 1080.0);
        assert_eq!((r.w, r.h), (1440.0, 1080.0));
        assert_eq!(r.x, 240.0);
        let r = picture_rect(1024.0, 1024.0);
        assert_eq!((r.w, r.h, r.y), (1024.0, 768.0, 128.0));
    }

    /// A grey picture with a light-outlined black frame (inside x 100..400, y 300..312).
    fn synthetic(frame: (usize, usize, usize, usize)) -> Vec<u8> {
        let (w, h) = (1024usize, 1024usize);
        let mut px = vec![60u8; w * h * 4];
        let (x0, y0, x1, y1) = frame;
        for y in y0 - 2..=y1 + 2 {
            for x in x0 - 2..=x1 + 2 {
                let inside = (x0..=x1).contains(&x) && (y0..=y1).contains(&y);
                let v = if inside { 0 } else { 220 };
                px[(y * w + x) * 4..][..3].fill(v);
            }
        }
        // Rows below the 4:3 screen are black and must not count.
        px[768 * w * 4..].fill(0);
        px
    }

    #[test]
    fn path_places_the_bar() {
        let frame = (59.0, 690.0, 555.0, 14.0);
        let cfg = b"[Loading]\nMap=a.tga\nPath=100,600 300,600 500,600\n";
        assert_eq!(path_bar(cfg, frame), Some((100.0, 600.0, 400.0, 14.0)));
        // Off the canvas, commented out or missing: no path.
        let off = b"[Loading]\nPath=211,1001 500,1001 749,1001\n";
        assert_eq!(path_bar(off, frame), None);
        let none = b"[Loading]\n;Path=100,600 300,600\n";
        assert_eq!(path_bar(none, frame), None);
    }

    #[test]
    fn detects_outlined_frame() {
        let px = synthetic((100, 300, 399, 311));
        assert_eq!(
            detect_frame(&px, 1024, 1024),
            Some((100.0, 300.0, 300.0, 12.0))
        );
        // No frame: a plain picture finds none.
        assert_eq!(detect_frame(&vec![60; 1024 * 1024 * 4], 1024, 1024), None);
    }
}
