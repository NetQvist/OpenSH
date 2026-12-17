//! Unit symbols, hulls, tails and tinted art blits on the map canvas.

use glam::DVec2;
use opensh_sim::{Side, UnitKind};

use super::draw::{Canvas, Rgba};
use super::palette::{PAPER_MEAN, SIDE_ENEMY, SIDE_NEUTRAL, SIDE_OWN, SIDE_UNKNOWN};
use super::style::Art;
use super::tools::direction;

/// A contact symbol: ships a diamond, submarines a flat hexagon, wrecks a cross.
pub(super) fn symbol(
    c: &mut Canvas,
    s: DVec2,
    kind: UnitKind,
    alive: bool,
    color: Rgba,
    scale: u32,
) {
    let k = 5.0 * f64::from(scale);
    if !alive {
        c.line(s - DVec2::splat(k), s + DVec2::splat(k), 2.0, color);
        c.line(s + DVec2::new(-k, k), s + DVec2::new(k, -k), 2.0, color);
        return;
    }
    let pts: Vec<DVec2> = match kind {
        // An aircraft: a cross of wings and fuselage.
        UnitKind::Aircraft => {
            c.line(
                s + DVec2::new(-k * 1.4, 0.0),
                s + DVec2::new(k * 1.4, 0.0),
                3.0,
                color,
            );
            c.line(
                s + DVec2::new(0.0, -k),
                s + DVec2::new(0.0, k * 1.2),
                3.0,
                color,
            );
            c.line(
                s + DVec2::new(-k * 0.5, k * 1.1),
                s + DVec2::new(k * 0.5, k * 1.1),
                2.5,
                color,
            );
            return;
        }
        UnitKind::Submarine => vec![
            s + DVec2::new(-k * 1.3, 0.0),
            s + DVec2::new(-k * 0.6, -k * 0.6),
            s + DVec2::new(k * 0.6, -k * 0.6),
            s + DVec2::new(k * 1.3, 0.0),
            s + DVec2::new(k * 0.6, k * 0.6),
            s + DVec2::new(-k * 0.6, k * 0.6),
        ],
        _ => vec![
            s + DVec2::new(0.0, -k),
            s + DVec2::new(k, 0.0),
            s + DVec2::new(0.0, k),
            s + DVec2::new(-k, 0.0),
        ],
    };
    c.fill_convex(&pts, color);
    c.polyline(
        &[pts.as_slice(), &pts[..1]].concat(),
        1.0,
        [255, 255, 255, 200],
    );
}

/// A short line from `from` along the unit vector `dir`, fading out over `length` pixels (the
/// trail behind a moving unit on the navigation map, as observed). The alpha of `color` is
/// the start strength.
pub(super) fn fading_tail(c: &mut Canvas, from: DVec2, dir: DVec2, length: f64, color: Rgba) {
    for j in 0..6 {
        let (t0, t1) = (f64::from(j) / 6.0, f64::from(j + 1) / 6.0);
        let a = (f64::from(color[3]) * (1.0 - t0)) as u8;
        c.line(
            from + dir * length * t0,
            from + dir * length * t1,
            2.0,
            [color[0], color[1], color[2], a],
        );
    }
}

/// Bilinear RGBA sample of an image at texture coordinates `u`, `v` (0..1).
pub(super) fn sample_bilinear(img: &Art, u: f64, v: f64) -> [u8; 4] {
    let (w, h) = (img.width as usize, img.height as usize);
    if w == 0 || h == 0 {
        return PAPER_MEAN;
    }
    let fx = (u * w as f64 - 0.5).clamp(0.0, (w - 1) as f64);
    let fy = (v * h as f64 - 0.5).clamp(0.0, (h - 1) as f64);
    let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (tx, ty) = (fx - x0 as f64, fy - y0 as f64);
    let px = |x: usize, y: usize, k: usize| f64::from(img.pixels[(y * w + x) * 4 + k]);
    let mut out = [0u8; 4];
    for (k, o) in out.iter_mut().enumerate() {
        let top = px(x0, y0, k) * (1.0 - tx) + px(x1, y0, k) * tx;
        let bottom = px(x0, y1, k) * (1.0 - tx) + px(x1, y1, k) * tx;
        *o = (top * (1.0 - ty) + bottom * ty).round() as u8;
    }
    out
}

/// Draws `img` centred on `centre`, scaled by `scale`, multiplied by `tint` (the data's
/// symbols are white outlines with alpha).
pub(super) fn blit_tinted(c: &mut Canvas, img: &Art, centre: DVec2, scale: f64, tint: Rgba) {
    let (w, h) = (f64::from(img.width) * scale, f64::from(img.height) * scale);
    if w < 1.0 || h < 1.0 {
        return;
    }
    let x0 = (centre.x - w * 0.5).floor() as i32;
    let y0 = (centre.y - h * 0.5).floor() as i32;
    let (x1, y1) = (x0 + w.ceil() as i32, y0 + h.ceil() as i32);
    for y in y0..y1 {
        for x in x0..x1 {
            let u = (f64::from(x) + 0.5 - (centre.x - w * 0.5)) / w;
            let v = (f64::from(y) + 0.5 - (centre.y - h * 0.5)) / h;
            if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                continue;
            }
            let s = sample_bilinear(img, u, v);
            let k = |i: usize| ((u32::from(s[i]) * u32::from(tint[i])) / 255) as u8;
            let a = f64::from(s[3]) / 255.0;
            c.blend(x, y, [k(0), k(1), k(2), tint[3]], a);
        }
    }
}

/// Symbol colour of a side; grey when the crew does not know it (`known` false).
pub(super) fn side_color(side: Side, known: bool) -> Rgba {
    if !known {
        return SIDE_UNKNOWN;
    }
    match side {
        Side::Allies => SIDE_ENEMY,
        Side::Axis => SIDE_OWN,
        Side::Neutral => SIDE_NEUTRAL,
    }
}

/// A colour faded for an out-of-date fix.
pub(super) fn fade(color: Rgba, fresh: bool) -> Rgba {
    if fresh {
        color
    } else {
        [
            color[0],
            color[1],
            color[2],
            (u32::from(color[3]) * 11 / 20) as u8,
        ]
    }
}

/// A colour at `alpha` (0..1) of its own strength.
pub(super) fn faded(color: Rgba, alpha: f64) -> Rgba {
    [
        color[0],
        color[1],
        color[2],
        (f64::from(color[3]) * alpha.clamp(0.0, 1.0)).round() as u8,
    ]
}

/// A hull outline of `len` × `beam` pixels heading `heading` (compass radians).
pub(super) fn hull(c: &mut Canvas, s: DVec2, heading: f64, len: f64, beam: f64, color: Rgba) {
    let fwd = direction(heading);
    let fwd = DVec2::new(fwd.x, -fwd.y);
    let side = DVec2::new(-fwd.y, fwd.x);
    let (l, b) = (len * 0.5, beam * 0.5);
    let pts = [
        s + fwd * l,
        s + fwd * (l * 0.55) + side * b,
        s - fwd * (l * 0.85) + side * b * 0.85,
        s - fwd * l,
        s - fwd * (l * 0.85) - side * b * 0.85,
        s + fwd * (l * 0.55) - side * b,
    ];
    c.fill_convex(&pts, color);
}
