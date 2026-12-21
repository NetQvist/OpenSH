//! The window's mouse cursors: the data's pictures of `Menu/MouseCurs/Mouse.cfg`, made into
//! the window's own cursors at the interface's scale, and the one rule that picks the
//! cursor for what the pointer does (`documentation/game/controls.md`, "Mouse cursors").

use opensh_formats::ini::{Comments, Ini};
use opensh_formats::menu::MenuLayout;
use opensh_map::style::ToolCursor;
use opensh_ui::tree::Canvas;
use opensh_vfs::Vfs;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Cursor, CursorIcon, CustomCursor, Window};

/// The cursor pictures' folder.
const DIR: &str = "data/Menu/MouseCurs";
/// Most cursors read from the table (*reference*; every set lists 16).
const MAX_CURSORS: usize = 16;
/// Smallest scale the pictures are made at (a tiny window keeps them legible; *ours*).
const MIN_SCALE: f32 = 0.5;

/// What the pointer does, which names its cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::window) enum Pointer {
    /// `Default`: everywhere else.
    Default,
    /// `Drag`: a HUD or menu picture is being dragged (a chart sheet or map tool, a
    /// torpedo, a man of the crew).
    Drag,
    /// `Highlight`: over an object of the 3D view a click works on.
    Highlight,
    /// A map tool in hand: its picture, or its `Ext` picture while extended.
    Tool(ToolCursor),
}

impl Pointer {
    /// The cursor for the pointer's state: a drag first, then the map tool in hand, then a
    /// clickable object under the pointer, else the default (*ours*: the order).
    pub(in crate::window) fn of(dragging: bool, tool: Option<ToolCursor>, hover: bool) -> Pointer {
        match (dragging, tool, hover) {
            (true, _, _) => Pointer::Drag,
            (false, Some(t), _) => Pointer::Tool(t),
            (false, None, true) => Pointer::Highlight,
            (false, None, false) => Pointer::Default,
        }
    }

    /// The table names that show it, best first: an extended tool's `<name>Ext`, then its
    /// own picture.
    fn names(self) -> Vec<String> {
        match self {
            Pointer::Default => vec!["Default".into()],
            Pointer::Drag => vec!["Drag".into()],
            Pointer::Highlight => vec!["Highlight".into()],
            Pointer::Tool(t) if t.extended => vec![format!("{}Ext", t.name), t.name.into()],
            Pointer::Tool(t) => vec![t.name.into()],
        }
    }
}

/// One row of `Mouse.cfg`: the picture's name (its TGA's name) and its hot spot (`XO`,
/// `YO`: picture pixels from the top left).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    name: String,
    hot: (u32, u32),
}

/// The table's rows: `[Mouse] Cursors` sections `[Cursor 1]` … (at most
/// [`MAX_CURSORS`]; missing count: all of them), each with its `Name`, `XO` and `YO`
/// (*data*). Rows without a name are skipped; a missing or bad offset is 0.
fn read_table(bytes: &[u8]) -> Vec<Row> {
    let cfg = Ini::parse(bytes, Comments::Inline);
    let count = cfg
        .get("Mouse", "Cursors")
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(MAX_CURSORS)
        .min(MAX_CURSORS);
    (1..=count)
        .filter_map(|k| {
            let section = format!("Cursor {k}");
            let name = cfg.get(&section, "Name")?.trim();
            let num = |key: &str| {
                cfg.get(&section, key)
                    .and_then(|v| v.trim().parse::<u32>().ok())
                    .unwrap_or(0)
            };
            (!name.is_empty()).then(|| Row {
                name: name.to_string(),
                hot: (num("XO"), num("YO")),
            })
        })
        .collect()
}

/// A cursor picture of the data.
#[derive(Debug, Clone, PartialEq)]
struct Picture {
    name: String,
    width: u32,
    height: u32,
    /// RGBA8, straight alpha, top row first.
    rgba: Vec<u8>,
    hot: (u32, u32),
}

impl Picture {
    /// The picture `scale` times its size (bilinear on premultiplied alpha, at least one
    /// pixel), its hot spot scaled with it and kept on the picture.
    fn scaled(&self, scale: f32) -> Picture {
        let size = |n: u32| ((n as f32 * scale).round() as u32).max(1);
        let (w, h) = (size(self.width), size(self.height));
        let (src_w, src_h) = (self.width as usize, self.height as usize);
        let texel = |x: usize, y: usize| {
            let o = (y * src_w + x) * 4;
            let a = f32::from(self.rgba[o + 3]) / 255.0;
            [
                f32::from(self.rgba[o]) * a,
                f32::from(self.rgba[o + 1]) * a,
                f32::from(self.rgba[o + 2]) * a,
                a,
            ]
        };
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let v =
                ((y as f32 + 0.5) * src_h as f32 / h as f32 - 0.5).clamp(0.0, (src_h - 1) as f32);
            let (y0, fy) = (v.floor() as usize, v.fract());
            let y1 = (y0 + 1).min(src_h - 1);
            for x in 0..w {
                let u = ((x as f32 + 0.5) * src_w as f32 / w as f32 - 0.5)
                    .clamp(0.0, (src_w - 1) as f32);
                let (x0, fx) = (u.floor() as usize, u.fract());
                let x1 = (x0 + 1).min(src_w - 1);
                let (a, b, c, d) = (texel(x0, y0), texel(x1, y0), texel(x0, y1), texel(x1, y1));
                let mix = |i: usize| {
                    (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy)
                        + (c[i] * (1.0 - fx) + d[i] * fx) * fy
                };
                let alpha = mix(3);
                for i in 0..3 {
                    let straight = if alpha > 0.0 { mix(i) / alpha } else { 0.0 };
                    rgba.push(straight.round().clamp(0.0, 255.0) as u8);
                }
                rgba.push((alpha * 255.0).round().clamp(0.0, 255.0) as u8);
            }
        }
        let hot = |p: u32, n: u32| ((p as f32 * scale).round() as u32).min(n - 1);
        Picture {
            name: self.name.clone(),
            width: w,
            height: h,
            rgba,
            hot: (hot(self.hot.0, w), hot(self.hot.1, h)),
        }
    }
}

/// The scale the cursors are made at for a window of `size`: the fit of the data set's
/// layout `canvas` (stock 1024 x 768, the packs 1920 x 1080), the scale the interface's
/// layout pixels have (*ours*).
fn scale_for(canvas: Canvas, size: (u32, u32)) -> f32 {
    (size.0 as f32 / canvas.width)
        .min(size.1 as f32 / canvas.height)
        .max(MIN_SCALE)
}

/// The canvas the data set's layout is authored for (`menu_1024_768.ini`'s full-screen
/// items, [`opensh_ui::tree::layout_canvas`]); the stock canvas without it.
fn layout_canvas(vfs: &Vfs) -> Canvas {
    vfs.read(opensh_ui::LAYOUT_PATH)
        .ok()
        .and_then(|bytes| opensh_ui::tree::layout_canvas(&MenuLayout::parse(&bytes)))
        .unwrap_or(Canvas::STOCK)
}

/// The data set's cursors, made for the window at the current scale, and the one shown.
#[derive(Debug)]
pub(in crate::window) struct CursorSet {
    pictures: Vec<Picture>,
    /// The data set's layout canvas, which the cursors scale with.
    canvas: Canvas,
    /// The window's cursors made from `pictures` at `scale` (same order).
    made: Vec<Option<CustomCursor>>,
    scale: f32,
    /// The cursor last set on the window.
    shown: Option<Pointer>,
    /// A clickable object is under the pointer (the game's hover).
    pub(in crate::window) hover: bool,
}

impl Default for CursorSet {
    fn default() -> CursorSet {
        CursorSet {
            pictures: Vec::new(),
            canvas: Canvas::STOCK,
            made: Vec::new(),
            scale: 0.0,
            shown: None,
            hover: false,
        }
    }
}

impl CursorSet {
    /// Reads the data's cursor table and pictures (none without the table; a picture that
    /// does not decode is left out, logged).
    pub(in crate::window) fn load(vfs: &Vfs) -> CursorSet {
        let Ok(bytes) = vfs.read(&format!("{DIR}/Mouse.cfg")) else {
            tracing::info!("no Mouse.cfg: the system cursor");
            return CursorSet::default();
        };
        let pictures = read_table(&bytes)
            .into_iter()
            .filter_map(|row| {
                let path = format!("{DIR}/{}.tga", row.name);
                let img = opensh_formats::tga::decode(&vfs.read(&path).ok()?)
                    .inspect_err(|e| tracing::warn!("{path}: {e}"))
                    .ok()?;
                (img.width > 0 && img.height > 0).then(|| Picture {
                    hot: (row.hot.0.min(img.width - 1), row.hot.1.min(img.height - 1)),
                    name: row.name,
                    width: img.width,
                    height: img.height,
                    rgba: img.rgba,
                })
            })
            .collect();
        CursorSet {
            pictures,
            canvas: layout_canvas(vfs),
            ..CursorSet::default()
        }
    }

    /// The picture that shows `pointer` (`None`: the set lacks it; the system arrow).
    fn index(&self, pointer: Pointer) -> Option<usize> {
        pointer.names().iter().find_map(|name| {
            self.pictures
                .iter()
                .position(|p| p.name.eq_ignore_ascii_case(name))
        })
    }

    /// Makes the window's cursors for a window of `size` unless they are made at its scale
    /// already; the next [`CursorSet::show`] sets the cursor again.
    pub(in crate::window) fn make(&mut self, event_loop: &ActiveEventLoop, size: (u32, u32)) {
        let scale = scale_for(self.canvas, size);
        if (scale - self.scale).abs() < 1e-3 && self.made.len() == self.pictures.len() {
            return;
        }
        self.scale = scale;
        self.shown = None;
        self.made = self
            .pictures
            .iter()
            .map(|p| {
                let p = p.scaled(scale);
                let (w, h) = (u16::try_from(p.width).ok()?, u16::try_from(p.height).ok()?);
                let hot = (u16::try_from(p.hot.0).ok()?, u16::try_from(p.hot.1).ok()?);
                CustomCursor::from_rgba(p.rgba, w, h, hot.0, hot.1)
                    .inspect_err(|e| tracing::warn!("cursor {}: {e}", p.name))
                    .ok()
                    .map(|c| event_loop.create_custom_cursor(c))
            })
            .collect();
    }

    /// Shows `pointer`'s cursor on `window` if another one shows (the system arrow when
    /// the set lacks it or the cursors are not made yet).
    pub(in crate::window) fn show(&mut self, window: &Window, pointer: Pointer) {
        if self.shown == Some(pointer) {
            return;
        }
        self.shown = Some(pointer);
        let cursor: Cursor = match self
            .index(pointer)
            .and_then(|i| self.made.get(i).cloned().flatten())
        {
            Some(c) => c.into(),
            None => CursorIcon::Default.into(),
        };
        window.set_cursor(cursor);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "[Mouse]\r\nCursors=4\r\n;Name - tga file name\r\n\r\n\
        [Cursor 1]\r\nName=Default\r\nXO=8\r\nYO=3\r\n\
        [Cursor 2]\r\nName=Line\r\nXO=1\r\nYO=1\r\n\
        [Cursor 3]\r\nName=LineExt\r\nXO=127\r\nYO=129\r\n\
        [Cursor 4]\r\nName=Drag\r\nXO=0\r\nYO=0\r\n\
        [Cursor 5]\r\nName=Highlight\r\nXO=8\r\nYO=3\r\n";

    fn picture(name: &str, size: u32, hot: (u32, u32)) -> Picture {
        Picture {
            name: name.into(),
            width: size,
            height: size,
            rgba: vec![255; (size * size * 4) as usize],
            hot,
        }
    }

    fn set(names: &[&str]) -> CursorSet {
        CursorSet {
            pictures: names.iter().map(|n| picture(n, 2, (0, 0))).collect(),
            ..CursorSet::default()
        }
    }

    #[test]
    fn the_table_gives_names_and_hot_spots_up_to_its_count() {
        let rows = read_table(TABLE.as_bytes());
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Default", "Line", "LineExt", "Drag"], "Cursors=4");
        assert_eq!(rows[0].hot, (8, 3), "Default's hot spot");
        assert_eq!(rows[2].hot, (127, 129));
        assert_eq!(rows[3].hot, (0, 0), "Drag's hot spot");
        // Without a count every row up to the most there are.
        let rows = read_table(TABLE.replace("Cursors=4\r\n", "").as_bytes());
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[4].hot, (8, 3), "Highlight's hot spot");
        let many: String = (1..=20)
            .map(|k| format!("[Cursor {k}]\r\nName=C{k}\r\n"))
            .collect();
        assert_eq!(
            read_table(format!("[Mouse]\r\nCursors=20\r\n{many}").as_bytes()).len(),
            16
        );
    }

    #[test]
    fn the_cursor_follows_what_the_pointer_does() {
        let line = ToolCursor {
            name: "Line",
            extended: false,
        };
        assert_eq!(Pointer::of(false, None, false), Pointer::Default);
        assert_eq!(Pointer::of(false, None, true), Pointer::Highlight);
        assert_eq!(Pointer::of(true, None, true), Pointer::Drag, "a drag first");
        assert_eq!(Pointer::of(true, Some(line), false), Pointer::Drag);
        assert_eq!(Pointer::of(false, Some(line), true), Pointer::Tool(line));
    }

    #[test]
    fn each_state_shows_its_picture_and_a_missing_one_the_system_arrow() {
        let s = set(&["Default", "Line", "LineExt", "Drag", "Highlight", "Compass"]);
        let tool = |name, extended| Pointer::Tool(ToolCursor { name, extended });
        assert_eq!(s.index(Pointer::Default), Some(0));
        assert_eq!(s.index(Pointer::Drag), Some(3));
        assert_eq!(s.index(Pointer::Highlight), Some(4));
        assert_eq!(s.index(tool("Line", false)), Some(1));
        assert_eq!(
            s.index(tool("Line", true)),
            Some(2),
            "the Ext picture while extended"
        );
        // No `CompassExt`: the tool's own picture.
        assert_eq!(s.index(tool("Compass", true)), Some(5));
        // A set lacking a cursor: none (the system arrow).
        assert_eq!(s.index(tool("Eraser", false)), None);
        assert_eq!(set(&["Default"]).index(Pointer::Drag), None);
        assert_eq!(CursorSet::default().index(Pointer::Default), None);
        // Names compare without case.
        assert_eq!(set(&["default"]).index(Pointer::Default), Some(0));
    }

    #[test]
    fn pictures_scale_with_the_interface_and_keep_their_hot_spot() {
        let stock = Canvas::STOCK;
        assert_eq!(scale_for(stock, (1024, 768)), 1.0);
        assert_eq!(scale_for(stock, (1920, 1080)), 1080.0 / 768.0);
        assert_eq!(
            scale_for(stock, (2048, 768)),
            1.0,
            "the height decides on a wide window"
        );
        assert_eq!(scale_for(stock, (100, 100)), MIN_SCALE);
        // The packs' layouts are authored for 1920 x 1080: the pictures at their own size
        // there, as the interface's layout pixels.
        assert_eq!(scale_for(Canvas::WIDE, (1920, 1080)), 1.0);
        assert_eq!(scale_for(Canvas::WIDE, (2560, 1440)), 1440.0 / 1080.0);
        let p = picture("Default", 32, (8, 3)).scaled(1.5);
        assert_eq!((p.width, p.height, p.hot), (48, 48, (12, 5)));
        assert_eq!(p.rgba.len(), 48 * 48 * 4);
        assert!(
            p.rgba.iter().all(|&v| v == 255),
            "an even picture stays even"
        );
        let p = picture("LineExt", 256, (127, 129)).scaled(1.0);
        assert_eq!((p.width, p.hot), (256, (127, 129)));
        // A hot spot on the last pixel stays on the picture.
        let p = picture("Drag", 4, (3, 3)).scaled(2.0);
        assert_eq!(p.hot, (6, 6));
        let p = picture("Drag", 4, (3, 3)).scaled(1.9);
        assert!(p.hot.0 < p.width && p.hot.1 < p.height);
    }

    #[test]
    fn scaling_keeps_transparent_edges_clean() {
        // An opaque white texel beside a transparent black one: the blend keeps white.
        let p = Picture {
            name: "Default".into(),
            width: 2,
            height: 1,
            rgba: vec![255, 255, 255, 255, 0, 0, 0, 0],
            hot: (0, 0),
        };
        let s = p.scaled(2.0);
        for px in s.rgba.chunks(4).filter(|px| px[3] > 0) {
            assert_eq!(&px[..3], &[255, 255, 255], "{:?}", s.rgba);
        }
    }
}
