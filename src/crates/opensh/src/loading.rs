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
//! stock (59, 690, 555, 14), OAE (59, 378, 532, 36), GWX (57, 686, 535, 21); the bar is a
//! thin outlined frame with a dark red fill growing from the left, no text. OpenSH fills the
//! inside of the frame; the picture fills a page of the data layout's own shape, centred, its
//! sides extended ([`screen_canvas`], [`picture_rect`]): 4:3 in stock, 16:9 in the packs, whose
//! art is squeezed sideways into the 4:3 part of the texture (OAE's seal is round at 16:9).
//!
//! The progress is a route ([`route_spec`], [`curve_dots`]): a smooth curve through the
//! points filled with one `point.tga` dot per screen unit, revealed from the first point with
//! the progress, tinted by `Color`, with `endzone.tga` at `EndZone`. The picture is drawn at
//! its own size with its bottom-left corner in the screen's, while the route counts in screen
//! pixels from the screen's top: on a screen `H` lines high a route point at `y` lies
//! `y − (H − h)` lines down the picture's screen part `h` lines high. OpenSH scales the
//! picture, so it lays the route on the picture as it would lie on the screen the data set's
//! art is made for: `H` is the tallest page canvas of the data's layout (stock 768, the packs
//! 1080; [`screen_canvas`]). A picture wider than 1024 is reduced to 1024 when loaded (a power
//! of two), so its screen part is 768 lines of the reduced picture and the route lies on that
//! 1024 × 768 canvas, scaled with the picture: so stock's default line (690) lies on stock's frame, OAE's (690 at 1080 lines) 378
//! down the picture inside OAE's frame, and GWX's (999, its museum's 1001) at about 966 and
//! 969 of its 1440-line pictures, inside their frames (964-993, 966-995), x 59 and 211 at 83
//! and 297 against the frames' 80 and 295. A route still outside the frame found in the
//! picture would be fitted to it ([`lay_route`], [`frame_offset`]; ours),
//! which no set's route needs. The
//! dots keep their picture size (each dot's top-left corner on the curve); the end marker
//! stands with its top-left corner `y` lines below the top of the picture, at its own 64 × 64
//! size in the top-left corner of its 76 × 76 box, not stretched. Without a `Path` the
//! built-in default route is used ([`default_path`]): stock and OAE
//! `59,690 250,690 550,690`, GWX `59,999 250,999 550,999`; GWX's museum `Path` is at 1001.

use opensh_formats::ini::{Comments, Ini};
use opensh_formats::tga;

use opensh_ui::Ui;
use opensh_ui::assets::{Texture, TextureId};
use opensh_ui::draw::{DrawCmd, DrawList, TEXT_WRAP, TextStyle, layout_text};
use opensh_ui::tree::{Canvas, Rect};
use opensh_vfs::Vfs;

/// Folder of the loading pictures.
pub const LOADING_DIR: &str = "data/Menu/Loading";
/// The picture when a mission names none (the single missions' own choice in every data
/// set).
pub const DEFAULT_PICTURE: &str = "SingleMissions.tga";

/// The canvas the picture's texels count on: the top 4:3 part of its square texture, whatever
/// the shape of the page it is drawn on ([`picture_rect`]).
const CANVAS: (f32, f32) = (1024.0, 768.0);
/// The inside of the stock pictures' bar frame on the 1024×768 canvas (data; module docs),
/// the fallback when a picture shows no frame.
const BAR: Bar = (59.0, 690.0, 555.0, 14.0);
/// A bar rectangle (x, y, w, h) in texels of the 1024×768 canvas.
pub type Bar = (f32, f32, f32, f32);

/// A loaded loading picture: its texture and the bar frame found in its pixels (once, when
/// the picture is loaded).
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    /// The picture's texture.
    pub texture: TextureId,
    /// The bar's rectangle on the 1024x768 canvas ([`detect_frame`], else the stock `BAR`).
    pub bar: Bar,
    /// The route drawn instead of the bar's fill when the data's `Media.cfg` has an active
    /// `Path` ([`route_spec`]).
    pub route: Option<Route>,
    /// The data's screen the picture is made for ([`screen_canvas`]); its shape is the page's.
    pub screen: Canvas,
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

/// The museum's `Media.cfg`, the one picture config whose `[Loading] Path` is used (no
/// mission folder's file has an active one).
const MUSEUM_CFG: &str = "data/Museum/Media.cfg";

/// The route a `Media.cfg` `[Loading]` section describes (`documentation/game/front-end.md`): the
/// points of `Path` (pairs "x,y" on the 1024×768 canvas, x from the left, y down from the top
/// edge), the tint of `Color` (`r,g,b,a`, white when missing) and the end marker's spot of
/// `EndZone` (`x,y`; none when empty or missing).
#[derive(Debug, Clone, PartialEq)]
pub struct RouteSpec {
    /// The listed points.
    pub points: Vec<(f32, f32)>,
    /// The dots' tint.
    pub color: [u8; 4],
    /// Where the end marker stands.
    pub end_zone: Option<(f32, f32)>,
}

/// One "x,y" pair.
fn pair(v: &str) -> Option<(f32, f32)> {
    let (x, y) = v.split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// The points of a `Path` value (at least two "x,y" pairs).
fn path_points(value: &str) -> Option<Vec<(f32, f32)>> {
    let points: Vec<(f32, f32)> = value.split_whitespace().map(pair).collect::<Option<_>>()?;
    (points.len() >= 2).then_some(points)
}

/// The route the original draws when a `Media.cfg` has no active `Path` (the built-in
/// default; no data file carries it; `documentation/open-values/audio-ui-campaign/ui-screens.md`):
/// stock's and OAE's lies 690 down from the screen's top; GWX changes it to y 999 (as read; the
/// pack's own change of stock's 690, its museum `Media.cfg` comment naming 690 repeats stock's
/// wording, *data*), which only a screen
/// over about 1000 lines shows, there inside GWX's frame (A?).
pub fn default_path(profile: opensh_app::profile::ProfileId) -> &'static str {
    match profile {
        opensh_app::profile::ProfileId::Gwx => "59,999 250,999 550,999",
        _ => "59,690 250,690 550,690",
    }
}

/// Reads a `Media.cfg`'s `[Loading]` route (`bytes` is the file): `None` without an active
/// `Path` of at least two points (the line commented out or missing).
pub fn route_spec(bytes: &[u8]) -> Option<RouteSpec> {
    let ini = Ini::parse(bytes, Comments::Inline);
    let points = path_points(ini.get("Loading", "Path")?)?;
    let mut color = [255u8; 4];
    if let Some(c) = ini.get("Loading", "Color") {
        let v: Vec<u8> = c
            .split(',')
            .filter_map(|n| n.trim().parse::<f32>().ok())
            .map(|n| n.clamp(0.0, 255.0) as u8)
            .collect();
        if v.len() >= 3 {
            color[..v.len().min(4)].copy_from_slice(&v[..v.len().min(4)]);
        }
    }
    let end_zone = ini.get("Loading", "EndZone").and_then(pair);
    Some(RouteSpec {
        points,
        color,
        end_zone,
    })
}

/// The smooth curve through the route's points as one position per screen unit of length,
/// from the first point on (`documentation/game/front-end.md`; one leg per pair of
/// neighbours, the bends taken from the neighbouring points; here a Catmull-Rom spline, the
/// shape of the bends being ours). The positions are on the canvas, y from the top, as listed.
pub fn curve_dots(points: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let at = |i: isize| points[i.clamp(0, points.len() as isize - 1) as usize];
    // The curve as a fine polyline first.
    let mut line: Vec<(f32, f32)> = Vec::new();
    for leg in 0..points.len().saturating_sub(1) {
        let (p0, p1, p2, p3) = (
            at(leg as isize - 1),
            at(leg as isize),
            at(leg as isize + 1),
            at(leg as isize + 2),
        );
        let len = ((p2.0 - p1.0).powi(2) + (p2.1 - p1.1).powi(2)).sqrt();
        let steps = (len * 8.0).ceil().max(1.0) as usize;
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            let (t2, t3) = (t * t, t * t * t);
            let f = |a: f32, b: f32, c: f32, d: f32| {
                0.5 * (2.0 * b
                    + (c - a) * t
                    + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2
                    + (3.0 * b - a - 3.0 * c + d) * t3)
            };
            line.push((f(p0.0, p1.0, p2.0, p3.0), f(p0.1, p1.1, p2.1, p3.1)));
        }
    }
    // One dot per unit of length along it, from the first point.
    let mut dots = Vec::new();
    let Some(&first) = line.first() else {
        return dots;
    };
    dots.push(first);
    let mut carry = 0.0f32;
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        let d = (b.0 - a.0).hypot(b.1 - a.1);
        let mut walked = 0.0f32;
        while d > 0.0 && carry + (d - walked) >= 1.0 {
            walked += 1.0 - carry;
            carry = 0.0;
            let f = walked / d;
            dots.push((a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f));
        }
        carry += d - walked;
    }
    dots
}

/// A route ready to draw: its dots on the picture and the pictures of the dot and the end
/// marker.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    /// One position per screen unit of the curve ([`curve_dots`]), in the picture's own
    /// pixels from its top-left corner ([`route_on_picture`]).
    pub dots: Vec<(f32, f32)>,
    /// The canvas units (of the 1024-wide page) per picture pixel: 1 for the 1024-wide
    /// pictures, 1024 / 1440 for GWX's.
    pub scale: f32,
    /// The dots' tint.
    pub color: [u8; 4],
    /// The dot picture (`data/menu/loading/point.tga`) and its size in texels.
    pub dot: (TextureId, (f32, f32)),
    /// The end marker (`endzone.tga`), its size and spot, when `EndZone` names one.
    pub end: Option<EndMarker>,
}

/// The end marker of a route: its picture, size and spot (picture pixels, y from the top of
/// the picture; its top-left corner stands on the spot, like the dots).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EndMarker {
    /// The picture.
    pub texture: TextureId,
    /// Its size in texels.
    pub size: (f32, f32),
    /// Where it stands.
    pub at: (f32, f32),
}

/// The loaded picture of a loading folder file, with its size.
fn load_small(ui: &mut Ui, name: &str) -> Option<(TextureId, (f32, f32))> {
    let path = format!("{LOADING_DIR}/{name}");
    let img = tga::decode(&ui.vfs.read(&path).ok()?).ok()?;
    let size = (img.width as f32, img.height as f32);
    let t = Texture::from_rgba(&path, img.width, img.height, img.rgba);
    Some((ui.textures.insert(t), size))
}

/// The screen the data set's loading art is made for: the tallest page canvas of the data's
/// layout (stock 1024 × 768, the packs 1920 × 1080).
pub fn screen_canvas(ui: &Ui) -> Canvas {
    (0..ui.tree.nodes.len())
        .map(|n| ui.tree.canvas(n))
        .fold(
            Canvas::STOCK,
            |a, c| if c.height > a.height { c } else { a },
        )
}

/// A route point `(x, y)` (screen pixels from the screen's top-left corner) on the picture:
/// the picture's screen part (`picture_h` lines) is drawn at its own size with its bottom-left
/// corner in the bottom-left corner of a screen `screen_h` lines high, so the point lies
/// `y − (screen_h − picture_h)` lines down the picture and `x` across it
/// (`documentation/game/front-end.md`).
pub fn route_on_picture((x, y): (f32, f32), screen_h: f32, picture_h: f32) -> (f32, f32) {
    (x, y - (screen_h - picture_h))
}

/// How far (texels of the picture) a route may reach past its frame's sides before it is
/// moved (ours: the curve's own rounding stays put).
const FRAME_SLACK: f32 = 2.0;

/// The route's dots on a loading picture `picture_w` pixels wide, for the data's screen
/// `screen_h` lines high, each dot `dot` texels: the curve through `points` laid by
/// [`route_on_picture`] on the picture reduced to the 1024 × 768 canvas (a 1440 picture is
/// reduced to 1024 when loaded; `documentation/game/front-end.md`; A?), scaled
/// with the picture (so the data's first x, 59 or GWX's museum 211, is its frame's left edge
/// in every set); then fitted to the picture's frame `frame` (its inside on the 1024 × 768
/// canvas, [`detect_frame`]) by [`frame_offset`], a move no set's route needs. One dot per
/// picture pixel along the curve.
pub fn lay_route(
    points: &[(f32, f32)],
    (picture_w, screen_h): (f32, f32),
    dot: (f32, f32),
    frame: Option<Bar>,
) -> Vec<(f32, f32)> {
    let k = picture_w.max(1.0) / CANVAS.0;
    // The reduced picture's screen part is its top 1024 × 768.
    let on: Vec<(f32, f32)> = points
        .iter()
        .map(|&p| {
            let (x, y) = route_on_picture(p, screen_h, CANVAS.1);
            (x * k, y * k)
        })
        .collect();
    let mut dots = curve_dots(&on);
    if let Some((fx, fy, fw, fh)) = frame {
        let (dx, dy) = frame_offset(&dots, dot, (fx * k, fy * k, fw * k, fh * k));
        for d in &mut dots {
            d.0 += dx;
            d.1 += dy;
        }
    }
    dots
}

/// The move (dx, dy, picture texels) that puts a route's dots (`dot` texels each, top-left
/// corners at `dots`) into the picture's frame `frame` (its inside, x, y, w, h in texels):
/// none where the dots' band has its middle inside the frame's rows and its ends within the
/// frame's sides (stock's and OAE's routes); else the band's middle onto the frame's middle
/// row, and the band moved sideways only as far as it takes to lie between the sides (its
/// left end on the left side when it is wider). Presentation, our choice: by the rule alone
/// GWX's routes lie under and left of its frames.
pub fn frame_offset(dots: &[(f32, f32)], dot: (f32, f32), (fx, fy, fw, fh): Bar) -> (f32, f32) {
    if dots.is_empty() {
        return (0.0, 0.0);
    }
    let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for &(x, y) in dots {
        x0 = x0.min(x);
        x1 = x1.max(x + dot.0);
        y0 = y0.min(y);
        y1 = y1.max(y + dot.1);
    }
    let mid = (y0 + y1) * 0.5;
    let dy = if (fy..=fy + fh).contains(&mid) {
        0.0
    } else {
        fy + fh * 0.5 - mid
    };
    let dx = if x0 < fx - FRAME_SLACK {
        fx - x0
    } else if x1 > fx + fw + FRAME_SLACK {
        (fx + fw - x1).max(fx - x0)
    } else {
        0.0
    };
    (dx, dy)
}

/// The route of a loading picture `picture_w` pixels wide on a screen `screen_h` lines high
/// ([`screen_canvas`]) with its frame `frame` ([`lay_route`]): the museum's `Media.cfg` `Path`
/// when that file names `picture` and has an active one (GWX), else the built-in default
/// `default` (white, no end marker), with its pictures loaded. `None` when the dot picture is
/// missing.
fn cfg_route(
    ui: &mut Ui,
    picture: &str,
    default: &str,
    (picture_w, screen_h): (f32, f32),
    frame: Option<Bar>,
) -> Option<Route> {
    let from_cfg = ui.vfs.read(MUSEUM_CFG).ok().and_then(|bytes| {
        let named = Ini::parse(&bytes, Comments::Inline)
            .get("Loading", "Map")
            .map(|m| format!("{LOADING_DIR}/{}", m.trim()))?;
        named
            .eq_ignore_ascii_case(picture)
            .then(|| route_spec(&bytes))?
    });
    let spec = from_cfg.or_else(|| {
        Some(RouteSpec {
            points: path_points(default)?,
            color: [255; 4],
            end_zone: None,
        })
    })?;
    let dot = load_small(ui, "Point.tga")?;
    let end = spec.end_zone.and_then(|(x, y)| {
        let (t, size) = load_small(ui, "EndZone.tga")?;
        Some(EndMarker {
            texture: t,
            size,
            at: (x, y),
        })
    });
    Some(Route {
        dots: lay_route(&spec.points, (picture_w, screen_h), dot.1, frame),
        scale: CANVAS.0 / picture_w.max(1.0),
        color: spec.color,
        dot,
        end,
    })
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

/// Loads a loading picture as an opaque texture: `tga::decode` already gives a 16-bit
/// picture opaque (its one alpha bit is ignored), and the alpha of any 24- or 32-bit
/// loading picture is ignored too (ours). `None` (logged) when it does not load.
pub fn load_picture(ui: &mut Ui, path: &str, default_route: &str) -> Option<Picture> {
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
            let found = detect_frame(&img.rgba, img.width, img.height);
            let screen = screen_canvas(ui);
            let size = (img.width as f32, screen.height);
            let route = cfg_route(ui, path, default_route, size, found);
            let frame = found.unwrap_or(BAR);
            let texture = Texture::from_rgba(path, img.width, img.height, img.rgba);
            Some(Picture {
                texture: ui.textures.insert(texture),
                bar: frame,
                route,
                screen,
            })
        }
        Err(e) => {
            tracing::warn!(path, error = %e, "loading picture not loaded");
            None
        }
    }
}

/// The rectangle of the picture on a `w`×`h` screen: the largest of the shape of `screen` (the
/// data's own, [`screen_canvas`]), centred.
pub fn picture_rect(screen: Canvas, w: f32, h: f32) -> Rect {
    let s = (h / screen.height).min(w / screen.width);
    let (pw, ph) = (screen.width * s, screen.height * s);
    Rect::new((w - pw) * 0.5, (h - ph) * 0.5, pw, ph)
}

/// The page of `picture` ([`picture_rect`]; the stock shape without one) and its screen pixels
/// per unit of the 1024×768 canvas, across and down.
fn page_of(picture: Option<&Picture>, w: f32, h: f32) -> (Rect, (f32, f32)) {
    let page = picture_rect(picture.map_or(Canvas::STOCK, |p| p.screen), w, h);
    (page, (page.w / CANVAS.0, page.h / CANVAS.1))
}

/// The loading screen: `picture` (from [`load_picture`]; black without one) and
/// the bar at `progress` (0..1), for a `w`×`h` screen.
pub fn draw(ui: &Ui, picture: Option<&Picture>, progress: f32, (w, h): (u32, u32)) -> DrawList {
    let (w, h) = (w as f32, h as f32);
    let (page, (sx, sy)) = page_of(picture, w, h);
    let mut bar = BAR;
    let mut list = DrawList::default();
    list.cmds.push(DrawCmd::Fill {
        dst: Rect::new(0.0, 0.0, w, h),
        color: [0, 0, 0, 255],
    });
    if let Some(Picture {
        texture: id,
        bar: found,
        ..
    }) = picture
        && let Some(t) = ui.textures.get(*id)
    {
        // The screen is the top 4:3 part of the texture.
        bar = *found;
        let (tw, th) = (t.width() as f32, t.height() as f32);
        list.cmds.push(DrawCmd::Image {
            texture: *id,
            src: Rect::new(0.0, 0.0, tw, th.min(tw * CANVAS.1 / CANVAS.0)),
            dst: page,
            tint: [255; 4],
            clip: None,
        });
        list.cmds.push(DrawCmd::ExtendEdges { content: page });
    }
    let p = progress.clamp(0.0, 1.0);
    if let Some(route) = picture.and_then(|p| p.route.as_ref()) {
        draw_route(&mut list, route, page, (w, h), p);
    } else if p > 0.0 {
        list.cmds.push(DrawCmd::Fill {
            dst: Rect::new(
                page.x + bar.0 * sx,
                page.y + bar.1 * sy,
                bar.2 * sx * p,
                bar.3 * sy,
            ),
            color: FILL,
        });
    }
    list
}

/// The route's dots revealed from the first point on with the progress, tinted, and the end
/// marker. Dots and marker are laid on
/// the picture in its own pixels and scaled with it (across and down, as the page's shape
/// asks): a dot's top-left corner on its
/// spot at its picture's own size; the marker's top-left corner on its spot at its own size
/// (not stretched into its 76 × 76 box). What falls outside the screen (`screen` is its width
/// and height) is not drawn.
fn draw_route(list: &mut DrawList, route: &Route, page: Rect, screen: (f32, f32), progress: f32) {
    let sx = page.w / CANVAS.0 * route.scale;
    let sy = page.h / CANVAS.1 * route.scale;
    let mut put = |texture: TextureId, src: (f32, f32), dst: Rect, tint: [u8; 4]| {
        if dst.x < screen.0 && dst.y < screen.1 && dst.x + dst.w > 0.0 && dst.y + dst.h > 0.0 {
            list.cmds.push(DrawCmd::Image {
                texture,
                src: Rect::new(0.0, 0.0, src.0, src.1),
                dst,
                tint,
                clip: None,
            });
        }
    };
    let shown = (route.dots.len() as f32 * progress).floor() as usize;
    for &d in route.dots.iter().take(shown) {
        let (w, h) = route.dot.1;
        put(
            route.dot.0,
            route.dot.1,
            Rect::new(page.x + d.0 * sx, page.y + d.1 * sy, w * sx, h * sy),
            route.color,
        );
    }
    if let Some(m) = route.end {
        let (x, y) = (page.x + m.at.0 * sx, page.y + m.at.1 * sy);
        put(
            m.texture,
            m.size,
            Rect::new(x, y, m.size.0 * sx, m.size.1 * sy),
            [255; 4],
        );
    }
}

/// The orders' box on the picture's paper, on the 1024×768 canvas (*reference*; no data file
/// carries it).
const ORDERS_BOX: Rect = Rect::new(648.0, 188.0, 344.0, 340.0);
/// The layout font of the orders (*reference*; the in-game orders page's font too, data).
const ORDERS_FONT: u32 = 5;

/// The orders typed on the picture's paper (`LoadingView::orders`: a mission's `Briefing`, a
/// career patrol's orders): black, word-wrapped in [`ORDERS_BOX`], laid out on the canvas and
/// stretched with the picture, so its lines break alike on every page shape. Nothing without
/// a picture.
pub fn draw_orders(
    ui: &mut Ui,
    list: &mut DrawList,
    picture: Option<&Picture>,
    text: &str,
    (w, h): (u32, u32),
) {
    if picture.is_none() {
        return;
    }
    let (page, (sx, sy)) = page_of(picture, w as f32, h as f32);
    let Some(font) = ui
        .fonts
        .load(&ui.vfs, &ui.tree.layout, &mut ui.textures, ORDERS_FONT)
        .cloned()
    else {
        return;
    };
    let style = TextStyle::new(TEXT_WRAP, 1.0, [0, 0, 0, 255]);
    let mut glyphs = Vec::new();
    layout_text(&font, text, ORDERS_BOX, &style, &mut glyphs);
    for cmd in &mut glyphs {
        if let DrawCmd::Image { dst, .. } = cmd {
            *dst = Rect::new(
                page.x + dst.x * sx,
                page.y + dst.y * sy,
                dst.w * sx,
                dst.h * sy,
            );
        }
    }
    list.cmds.append(&mut glyphs);
}

/// The caption under the loading bar (a multiplayer battle's "Synchronizing", "Changing
/// Files" or "Generating" line, `LoadingView::caption`): `text` centred on the picture's
/// page just below the bar, in the first font the layout has, as tall as the bar's frame
/// allows (at least one text line of the page's canvas).
pub fn draw_caption(
    ui: &mut Ui,
    list: &mut DrawList,
    picture: Option<&Picture>,
    text: &str,
    (w, h): (u32, u32),
) {
    // The text keeps its shape: scaled by the page's height alone.
    let (page, (_, s)) = page_of(picture, w as f32, h as f32);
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
    let style = TextStyle::new(1 | 4, s, [220, 220, 220, 255]);
    layout_text(&font, text, rect, &style, &mut list.cmds);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_fills_the_shape_of_the_datas_screen() {
        let r = picture_rect(Canvas::STOCK, 1920.0, 1080.0);
        assert_eq!((r.x, r.w, r.h), (240.0, 1440.0, 1080.0));
        let r = picture_rect(Canvas::STOCK, 1024.0, 1024.0);
        assert_eq!((r.w, r.h, r.y), (1024.0, 768.0, 128.0));
        // The packs' 16:9 layouts: the whole of a 16:9 screen, centred on a wider one.
        let r = picture_rect(Canvas::WIDE, 1920.0, 1080.0);
        assert_eq!((r.x, r.y, r.w, r.h), (0.0, 0.0, 1920.0, 1080.0));
        let r = picture_rect(Canvas::WIDE, 3440.0, 1440.0);
        assert_eq!((r.x, r.w, r.h), (440.0, 2560.0, 1440.0));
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
    fn route_is_read_from_the_cfg() {
        let cfg = b"[Loading]\nMap=a.tga\nPath=100,600 300,600 500,600\nColor=255,128,0,200\nEndZone=500,600\n";
        let spec = route_spec(cfg).unwrap();
        assert_eq!(
            spec.points,
            [(100.0, 600.0), (300.0, 600.0), (500.0, 600.0)]
        );
        assert_eq!(spec.color, [255, 128, 0, 200]);
        assert_eq!(spec.end_zone, Some((500.0, 600.0)));
        // Commented out or missing: no route; no colour: white; empty marker: none.
        assert_eq!(route_spec(b"[Loading]\n;Path=100,600 300,600\n"), None);
        let plain = route_spec(b"[Loading]\nPath=1,1 9,1\nEndZone=\n").unwrap();
        assert_eq!((plain.color, plain.end_zone), ([255; 4], None));
    }

    #[test]
    fn default_route_is_690_down_and_gwx_lies_below_the_frame() {
        use opensh_app::profile::ProfileId;
        let stock = path_points(default_path(ProfileId::Stock)).unwrap();
        assert_eq!(stock, [(59.0, 690.0), (250.0, 690.0), (550.0, 690.0)]);
        assert_eq!(default_path(ProfileId::Oae), default_path(ProfileId::Stock));
        let gwx = path_points(default_path(ProfileId::Gwx)).unwrap();
        assert!(gwx.iter().all(|p| p.1 > CANVAS.1));
    }

    #[test]
    fn the_route_lies_on_the_picture_by_the_screen_height() {
        // Stock's 768-line screen: the default line on stock's frame (690).
        assert_eq!(route_on_picture((59.0, 690.0), 768.0, 768.0), (59.0, 690.0));
        // OAE's 1080-line screen, a 1024-wide picture: 378 down, inside OAE's frame (376-416).
        assert_eq!(
            route_on_picture((59.0, 690.0), 1080.0, 768.0),
            (59.0, 378.0)
        );
        // GWX's 1440-wide picture reduced to 1024 on a 1080-line screen: its default (999)
        // 687 down the reduced picture, about 966 of the 1440 one, inside its frame (964-993; A?).
        let (_, y) = route_on_picture((59.0, 999.0), 1080.0, 768.0);
        assert!((y * 1440.0 / 1024.0 - 966.1).abs() < 0.1);
    }

    #[test]
    fn the_dots_lie_centred_in_each_sets_frame() {
        use opensh_app::profile::ProfileId;
        // Each set's loading picture width, screen lines, dot size and the frame's inside
        // measured in the pictures' texels (x, y, w, h; mission, career map and museum
        // pictures share theirs except GWX's museum), with the route the set draws there.
        let gwx_museum = "211,1001 500,1001 749,1001";
        let cases = [
            (
                "stock",
                1024.0,
                768.0,
                (16.0, 16.0),
                (59.0, 690.0, 555.0, 14.0),
                default_path(ProfileId::Stock),
            ),
            (
                "oae",
                1024.0,
                1080.0,
                (41.0, 36.0),
                (59.0, 378.0, 532.0, 36.0),
                default_path(ProfileId::Oae),
            ),
            (
                "gwx",
                1440.0,
                1080.0,
                (41.0, 18.0),
                (80.0, 964.0, 753.0, 30.0),
                default_path(ProfileId::Gwx),
            ),
            (
                "gwx museum",
                1440.0,
                1080.0,
                (41.0, 18.0),
                (295.0, 966.0, 817.0, 30.0),
                gwx_museum,
            ),
        ];
        for (set, pw, lines, dot, (fx, fy, fw, fh), path) in cases {
            let k = pw / CANVAS.0;
            let frame = (fx / k, fy / k, fw / k, fh / k);
            let dots = lay_route(&path_points(path).unwrap(), (pw, lines), dot, Some(frame));
            let top = dots.iter().map(|d| d.1).fold(f32::MAX, f32::min);
            let bottom = dots.iter().map(|d| d.1 + dot.1).fold(f32::MIN, f32::max);
            let left = dots.iter().map(|d| d.0).fold(f32::MAX, f32::min);
            let right = dots.iter().map(|d| d.0 + dot.0).fold(f32::MIN, f32::max);
            assert!(
                top >= fy - 2.0 && bottom <= fy + fh + 2.0,
                "{set}: dots' rows {top}..{bottom}"
            );
            // The rule puts every set's route in its frame: the fit moves nothing.
            assert_eq!(
                dots,
                lay_route(&path_points(path).unwrap(), (pw, lines), dot, None),
                "{set}"
            );
            assert!(
                left >= fx - 2.0 && right <= fx + fw + 2.0,
                "{set}: {left}..{right}"
            );
        }
        // Stock's and OAE's routes stay where the rule puts them.
        let at = |lines, dot, frame| {
            lay_route(
                &path_points(default_path(ProfileId::Stock)).unwrap(),
                (1024.0, lines),
                dot,
                Some(frame),
            )[0]
        };
        let stock = at(768.0, (16.0, 16.0), (59.0, 690.0, 555.0, 14.0));
        assert_eq!(stock, (59.0, 690.0));
        let oae = at(1080.0, (41.0, 36.0), (59.0, 378.0, 532.0, 36.0));
        assert_eq!(oae, (59.0, 378.0));
        // GWX's first dot where the reduced picture puts it.
        let gwx = lay_route(
            &path_points(default_path(ProfileId::Gwx)).unwrap(),
            (1440.0, 1080.0),
            (41.0, 18.0),
            None,
        )[0];
        assert!(
            (gwx.0 - 83.0).abs() < 0.1 && (gwx.1 - 966.1).abs() < 0.1,
            "{gwx:?}"
        );
    }

    #[test]
    fn curve_has_one_dot_per_unit_from_the_first_point() {
        // A straight route of 400 units, y 100 down from the top.
        let dots = curve_dots(&[(100.0, 100.0), (300.0, 100.0), (500.0, 100.0)]);
        assert_eq!(dots[0], (100.0, 100.0));
        assert!((dots.len() as i32 - 401).abs() <= 1, "{}", dots.len());
        assert!(dots.windows(2).all(|w| w[1].0 > w[0].0));
        assert!((dots.last().unwrap().0 - 500.0).abs() < 1.5);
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
