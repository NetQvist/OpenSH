//! Compares scaling filters for the 2D interface art and the bitmap fonts at today's
//! screen heights (`documentation/rendering/ui-scaling.md`).
//!
//! ```text
//! cargo run --release -p opensh-ui --example ui_scaling -- --data ../assets/stock \
//!     --out ../tools/local/upscale
//! ```
//! For each sample (a crop of an interface image, or a line of text in a data font) and each
//! screen height (1080, 1440, 2160: scale = height / 768) it writes one PNG with a labelled
//! tile per filter at 1:1, and prints per filter: fidelity (PSNR of the result box-filtered
//! back to the source size against the source, over the backdrop colour), sharpness (mean
//! luma gradient per source pixel) and the CPU time per output megapixel. `--cache` also
//! times a 2× edge-directed pass over every interface image (the load-time cache proposal).
//! `--dump <file>` writes one data image as PNG.

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result};
use clap::Parser;
use opensh_render::RgbaImage;
use opensh_render::overlay::OverlayCanvas;

#[derive(Parser, Debug)]
struct Args {
    /// Data root (else `OPENSH_DATA`).
    #[arg(long)]
    data: Option<PathBuf>,
    /// Output folder.
    #[arg(long, default_value = "../tools/local/upscale")]
    out: PathBuf,
    /// Also time the load-time cache candidates over every interface image.
    #[arg(long)]
    cache: bool,
    /// Writes this data image (path under the data root) as PNG and exits.
    #[arg(long)]
    dump: Option<String>,
}

/// Backdrop the tiles are composited over (linear).
const BACKDROP: [f32; 3] = [0.03, 0.035, 0.04];

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// A premultiplied linear RGBA image.
#[derive(Clone)]
struct Img {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
}

impl Img {
    fn new(w: usize, h: usize) -> Img {
        Img {
            w,
            h,
            px: vec![[0.0; 4]; w * h],
        }
    }

    fn from_rgba8(w: usize, h: usize, rgba: &[u8]) -> Img {
        let px = rgba
            .chunks_exact(4)
            .map(|c| {
                let a = f32::from(c[3]) / 255.0;
                let l = |v: u8| srgb_to_linear(f32::from(v) / 255.0) * a;
                [l(c[0]), l(c[1]), l(c[2]), a]
            })
            .collect();
        Img { w, h, px }
    }

    fn crop(&self, x: usize, y: usize, w: usize, h: usize) -> Img {
        let mut out = Img::new(w, h);
        for j in 0..h {
            for i in 0..w {
                out.px[j * w + i] =
                    self.px[(y + j).min(self.h - 1) * self.w + (x + i).min(self.w - 1)];
            }
        }
        out
    }

    /// Clamped texel.
    fn at(&self, x: i64, y: i64) -> [f32; 4] {
        let x = x.clamp(0, self.w as i64 - 1) as usize;
        let y = y.clamp(0, self.h as i64 - 1) as usize;
        self.px[y * self.w + x]
    }

    /// Composited over the backdrop, display-encoded 0..1 per channel.
    fn over_backdrop(&self) -> Vec<[f32; 3]> {
        self.px
            .iter()
            .map(|p| {
                let c = |k: usize| linear_to_srgb(p[k] + BACKDROP[k] * (1.0 - p[3]));
                [c(0), c(1), c(2)]
            })
            .collect()
    }
}

fn add(a: [f32; 4], b: [f32; 4], w: f32) -> [f32; 4] {
    [
        a[0] + b[0] * w,
        a[1] + b[1] * w,
        a[2] + b[2] * w,
        a[3] + b[3] * w,
    ]
}

/// Clamps to the valid premultiplied range.
fn clamp_premul(p: [f32; 4]) -> [f32; 4] {
    let a = p[3].clamp(0.0, 1.0);
    [
        p[0].clamp(0.0, a),
        p[1].clamp(0.0, a),
        p[2].clamp(0.0, a),
        a,
    ]
}

/// Perceptual luma of a premultiplied texel over mid grey (edges of colour and of alpha).
fn luma(p: [f32; 4]) -> f32 {
    let g = 0.214; // linear mid grey
    let c = |k: usize| linear_to_srgb(p[k] + g * (1.0 - p[3]));
    0.299 * c(0) + 0.587 * c(1) + 0.114 * c(2)
}

// ---- separable kernels ------------------------------------------------------------------

fn cubic_bc(x: f32, b: f32, c: f32) -> f32 {
    let x = x.abs();
    if x < 1.0 {
        ((12.0 - 9.0 * b - 6.0 * c) * x * x * x
            + (-18.0 + 12.0 * b + 6.0 * c) * x * x
            + (6.0 - 2.0 * b))
            / 6.0
    } else if x < 2.0 {
        ((-b - 6.0 * c) * x * x * x
            + (6.0 * b + 30.0 * c) * x * x
            + (-12.0 * b - 48.0 * c) * x
            + (8.0 * b + 24.0 * c))
            / 6.0
    } else {
        0.0
    }
}

fn sinc(x: f32) -> f32 {
    if x.abs() < 1e-6 {
        1.0
    } else {
        let p = std::f32::consts::PI * x;
        p.sin() / p
    }
}

fn lanczos(x: f32, a: f32) -> f32 {
    if x.abs() < a {
        sinc(x) * sinc(x / a)
    } else {
        0.0
    }
}

/// Separable resample at continuous texel coordinates with a kernel of `radius`.
fn separable(src: &Img, u: f32, v: f32, radius: i64, k: &dyn Fn(f32) -> f32) -> [f32; 4] {
    let fx = u - 0.5;
    let fy = v - 0.5;
    let bx = fx.floor() as i64;
    let by = fy.floor() as i64;
    let mut acc = [0.0; 4];
    let mut wsum = 0.0;
    for j in (by - radius + 1)..=(by + radius) {
        let wy = k(fy - j as f32);
        if wy == 0.0 {
            continue;
        }
        for i in (bx - radius + 1)..=(bx + radius) {
            let w = wy * k(fx - i as f32);
            acc = add(acc, src.at(i, j), w);
            wsum += w;
        }
    }
    let n = if wsum.abs() > 1e-6 { 1.0 / wsum } else { 0.0 };
    clamp_premul([acc[0] * n, acc[1] * n, acc[2] * n, acc[3] * n])
}

fn nearest(src: &Img, u: f32, v: f32) -> [f32; 4] {
    src.at(u.floor() as i64, v.floor() as i64)
}

fn bilinear(src: &Img, u: f32, v: f32) -> [f32; 4] {
    separable(src, u, v, 1, &|x| (1.0 - x.abs()).max(0.0))
}

/// Bilinear with the texel's flat middle widened to `scale - 1` output pixels: nearest
/// inside a texel, one output pixel of blend at its edges ("sharp bilinear").
fn sharp_bilinear(src: &Img, u: f32, v: f32, scale: f32) -> [f32; 4] {
    let f = |t: f32| {
        let c = t - 0.5;
        let b = c.floor();
        let fr = c - b;
        let region = 0.5 - 0.5 / scale;
        let g = ((fr - region) / (1.0 - 2.0 * region).max(1e-4)).clamp(0.0, 1.0);
        b + g + 0.5
    };
    bilinear(src, f(u), f(v))
}

// ---- edge-directed: EASU-style (after AMD FidelityFX FSR 1, MIT) ------------------------

/// Edge-adaptive spatial upsampling after the published FSR 1 EASU: 12 taps, the local
/// gradient's direction and length from four bilinear-weighted crosses, an anisotropic
/// Lanczos-2 approximation stretched along the edge, clamped to the 2×2 neighbourhood.
fn easu(src: &Img, u: f32, v: f32) -> [f32; 4] {
    let pp = [u - 0.5, v - 0.5];
    let fp = [pp[0].floor(), pp[1].floor()];
    let t = [pp[0] - fp[0], pp[1] - fp[1]];
    let (x, y) = (fp[0] as i64, fp[1] as i64);
    let tap = |dx: i64, dy: i64| src.at(x + dx, y + dy);
    let l = |dx: i64, dy: i64| luma(tap(dx, dy));
    // Direction and length from the crosses round f (0,0), g (1,0), j (0,1), k (1,1).
    let mut dir = [0.0f32; 2];
    let mut len = 0.0f32;
    for (cx, cy, w) in [
        (0, 0, (1.0 - t[0]) * (1.0 - t[1])),
        (1, 0, t[0] * (1.0 - t[1])),
        (0, 1, (1.0 - t[0]) * t[1]),
        (1, 1, t[0] * t[1]),
    ] {
        let (la, lb, lc, ld, le) = (
            l(cx, cy - 1),
            l(cx - 1, cy),
            l(cx, cy),
            l(cx + 1, cy),
            l(cx, cy + 1),
        );
        let dc = ld - lc;
        let cb = lc - lb;
        let dir_x = ld - lb;
        let lx = (dir_x.abs() / dc.abs().max(cb.abs()).max(1e-5)).clamp(0.0, 1.0);
        dir[0] += dir_x * w;
        len += lx * lx * w;
        let ec = le - lc;
        let ca = lc - la;
        let dir_y = le - la;
        let ly = (dir_y.abs() / ec.abs().max(ca.abs()).max(1e-5)).clamp(0.0, 1.0);
        dir[1] += dir_y * w;
        len += ly * ly * w;
    }
    let d2 = dir[0] * dir[0] + dir[1] * dir[1];
    if d2 < 1.0 / 32768.0 {
        dir = [1.0, 0.0];
    } else {
        let r = d2.sqrt().recip();
        dir = [dir[0] * r, dir[1] * r];
    }
    let len = (len * 0.5) * (len * 0.5);
    let stretch = (dir[0] * dir[0] + dir[1] * dir[1]) / dir[0].abs().max(dir[1].abs());
    let len2 = [1.0 + (stretch - 1.0) * len, 1.0 - 0.5 * len];
    let lob = 0.5 + ((1.0 / 4.0 - 0.04) - 0.5) * len;
    let clp = lob.recip();
    let mut acc = [0.0f32; 4];
    let mut wsum = 0.0;
    let mut lo = [f32::MAX; 4];
    let mut hi = [f32::MIN; 4];
    for (dx, dy) in [
        (0, -1),
        (1, -1),
        (-1, 0),
        (0, 0),
        (1, 0),
        (2, 0),
        (-1, 1),
        (0, 1),
        (1, 1),
        (2, 1),
        (0, 2),
        (1, 2),
    ] {
        let c = tap(dx, dy);
        let off = [dx as f32 - t[0], dy as f32 - t[1]];
        let vx = (off[0] * dir[0] + off[1] * dir[1]) * len2[0];
        let vy = (off[0] * -dir[1] + off[1] * dir[0]) * len2[1];
        let d2 = (vx * vx + vy * vy).min(clp);
        let mut wb = 2.0 / 5.0 * d2 - 1.0;
        let mut wa = lob * d2 - 1.0;
        wb *= wb;
        wa *= wa;
        wb = 25.0 / 16.0 * wb - (25.0 / 16.0 - 1.0);
        let w = wb * wa;
        acc = add(acc, c, w);
        wsum += w;
        if (0..=1).contains(&dx) && (0..=1).contains(&dy) {
            for k in 0..4 {
                lo[k] = lo[k].min(c[k]);
                hi[k] = hi[k].max(c[k]);
            }
        }
    }
    let mut out = [0.0; 4];
    for k in 0..4 {
        out[k] = (acc[k] / wsum).clamp(lo[k], hi[k]);
    }
    out
}

/// Robust contrast-adaptive sharpening after the published FSR 1 RCAS (MIT): a negative
/// cross lobe limited so the result stays within the cross's range, on display-encoded
/// values. `sharpness` 0 = strongest; each step of 1 halves it.
fn rcas(img: &Img, sharpness: f32) -> Img {
    let limit = 0.25 - 1.0 / 16.0;
    let s = (-sharpness).exp2();
    // Work on display-encoded colour (premultiplied over transparency kept as is).
    let enc: Vec<[f32; 4]> = img
        .px
        .iter()
        .map(|p| {
            [
                linear_to_srgb(p[0]),
                linear_to_srgb(p[1]),
                linear_to_srgb(p[2]),
                p[3],
            ]
        })
        .collect();
    let at = |x: i64, y: i64| {
        enc[y.clamp(0, img.h as i64 - 1) as usize * img.w + x.clamp(0, img.w as i64 - 1) as usize]
    };
    let mut out = Img::new(img.w, img.h);
    for y in 0..img.h as i64 {
        for x in 0..img.w as i64 {
            let (b, d, e, f, h) = (
                at(x, y - 1),
                at(x - 1, y),
                at(x, y),
                at(x + 1, y),
                at(x, y + 1),
            );
            let mut lobe = f32::MIN;
            // Colour channels only (alpha would pin the lobe at 0).
            for k in 0..3 {
                let mn = b[k].min(d[k]).min(f[k]).min(h[k]);
                let mx = b[k].max(d[k]).max(f[k]).max(h[k]);
                let hit_min = mn.min(e[k]) / (4.0 * mx).max(1e-5);
                let hit_max = (1.0 - mx.max(e[k])) / (4.0 * mn - 4.0).min(-1e-5);
                lobe = lobe.max((-hit_min).max(hit_max));
            }
            let lobe = lobe.clamp(-limit, 0.0) * s;
            let mut c = [0.0; 4];
            for k in 0..4 {
                c[k] = (lobe * (b[k] + d[k] + f[k] + h[k]) + e[k]) / (4.0 * lobe + 1.0);
            }
            let a = c[3].clamp(0.0, 1.0);
            let lin = |v: f32| srgb_to_linear(v.clamp(0.0, 1.0)).min(a);
            out.px[y as usize * img.w + x as usize] = [lin(c[0]), lin(c[1]), lin(c[2]), a];
        }
    }
    out
}

// ---- pixel-art family: xBR 2× (after Hyllian's xBR, MIT) --------------------------------

/// xBR level-1 2×: per corner, the weighted colour distances across the two diagonals of
/// a 5×5 neighbourhood decide whether an edge cuts it; if so the corner takes the nearer
/// neighbour's colour. Works on the display-encoded YUV distance (threshold-free).
fn xbr2x(src: &Img) -> Img {
    let yuv = |p: [f32; 4]| {
        let g = 0.214;
        let c = |k: usize| linear_to_srgb(p[k] + g * (1.0 - p[3]));
        let (r, gg, b) = (c(0), c(1), c(2));
        [
            0.299 * r + 0.587 * gg + 0.114 * b,
            -0.169 * r - 0.331 * gg + 0.5 * b,
            0.5 * r - 0.419 * gg - 0.081 * b,
        ]
    };
    let dist = |a: [f32; 4], b: [f32; 4]| {
        let (x, y) = (yuv(a), yuv(b));
        48.0 * (x[0] - y[0]).abs() + 7.0 * (x[1] - y[1]).abs() + 6.0 * (x[2] - y[2]).abs()
    };
    let mut out = Img::new(src.w * 2, src.h * 2);
    for y in 0..src.h as i64 {
        for x in 0..src.w as i64 {
            let e = src.at(x, y);
            // Each output corner: (sx, sy) the direction of the corner.
            for (sx, sy) in [(1i64, 1i64), (-1, 1), (1, -1), (-1, -1)] {
                // Rotated naming for the bottom-right corner case.
                let p = |dx: i64, dy: i64| src.at(x + dx * sx, y + dy * sy);
                let (f, h, i) = (p(1, 0), p(0, 1), p(1, 1));
                let (c, g) = (p(1, -1), p(-1, 1));
                let (f4, h5, i4, i5) = (p(2, 0), p(0, 2), p(2, 1), p(1, 2));
                let (b, d) = (p(0, -1), p(-1, 0));
                let wd_edge =
                    dist(e, c) + dist(e, g) + dist(i, f4) + dist(i, h5) + 4.0 * dist(h, f);
                let wd_other =
                    dist(h, d) + dist(h, i5) + dist(f, i4) + dist(f, b) + 4.0 * dist(e, i);
                let px = if wd_edge < wd_other {
                    let near = if dist(e, f) <= dist(e, h) { f } else { h };
                    let mut m = [0.0; 4];
                    for k in 0..4 {
                        m[k] = 0.5 * (e[k] + near[k]);
                    }
                    m
                } else {
                    e
                };
                let ox = (2 * x + i64::from(sx > 0)) as usize;
                let oy = (2 * y + i64::from(sy > 0)) as usize;
                out.px[oy * out.w + ox] = px;
            }
        }
    }
    out
}

// ---- fonts: coverage sharpening and a distance field ------------------------------------

/// Felzenszwalb–Huttenlocher squared distance transform of one row/column in place.
fn edt_1d(f: &mut [f32]) {
    let n = f.len();
    let mut d = vec![0.0f32; n];
    let mut v = vec![0usize; n];
    let mut z = vec![0.0f32; n + 1];
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    for q in 1..n {
        loop {
            let p = v[k];
            let s =
                ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2.0 * (q as f32 - p as f32));
            if s <= z[k] && k > 0 {
                k -= 1;
                continue;
            }
            if s <= z[k] {
                // k == 0 and s at -inf: replace.
                v[0] = q;
                z[1] = f32::INFINITY;
                break;
            }
            k += 1;
            v[k] = q;
            z[k] = s;
            z[k + 1] = f32::INFINITY;
            break;
        }
    }
    k = 0;
    for (q, out) in d.iter_mut().enumerate() {
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let p = v[k];
        *out = (q as f32 - p as f32).powi(2) + f[p];
    }
    f.copy_from_slice(&d);
}

/// Euclidean distance (pixels) from every pixel to the nearest `true` pixel.
fn edt(mask: &[bool], w: usize, h: usize) -> Vec<f32> {
    let big = 1e10;
    let mut g: Vec<f32> = mask.iter().map(|&m| if m { 0.0 } else { big }).collect();
    let mut col = vec![0.0; h];
    for x in 0..w {
        for y in 0..h {
            col[y] = g[y * w + x];
        }
        edt_1d(&mut col);
        for y in 0..h {
            g[y * w + x] = col[y];
        }
    }
    for y in 0..h {
        edt_1d(&mut g[y * w..(y + 1) * w]);
    }
    g.into_iter().map(f32::sqrt).collect()
}

/// A signed distance field of `src`'s alpha (positive inside, in source pixels) at
/// `res`× the source: the alpha is Catmull-Rom upsampled `res`×, cut at 0.5, and both
/// sides distance-transformed.
fn alpha_sdf(src: &Img, res: usize) -> (usize, usize, Vec<f32>) {
    let (w, h) = (src.w * res, src.h * res);
    let r = res as f32;
    let mut inside = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let a = separable(src, (x as f32 + 0.5) / r, (y as f32 + 0.5) / r, 2, &|t| {
                cubic_bc(t, 0.0, 0.5)
            })[3];
            inside[y * w + x] = a >= 0.5;
        }
    }
    let outside: Vec<bool> = inside.iter().map(|b| !b).collect();
    let d_out = edt(&inside, w, h);
    let d_in = edt(&outside, w, h);
    let sdf = d_out
        .iter()
        .zip(&d_in)
        .map(|(o, i)| {
            if *o > 0.0 {
                -(o - 0.5) / r
            } else {
                (i - 0.5) / r
            }
        })
        .collect();
    (w, h, sdf)
}

// ---- filters ----------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum Filter {
    Nearest,
    Bilinear,
    SharpBilinear,
    CatmullRom,
    Mitchell,
    Lanczos2,
    Lanczos3,
    CatmullRomRcas,
    Easu,
    EasuRcas,
    Xbr,
    // Text only (alpha only; colour kept from Catmull-Rom).
    TextCrisp,
    TextSdf,
}

impl Filter {
    fn name(self) -> &'static str {
        match self {
            Filter::Nearest => "nearest",
            Filter::Bilinear => "bilinear",
            Filter::SharpBilinear => "sharp bilinear",
            Filter::CatmullRom => "catmull-rom (current)",
            Filter::Mitchell => "mitchell",
            Filter::Lanczos2 => "lanczos-2",
            Filter::Lanczos3 => "lanczos-3",
            Filter::CatmullRomRcas => "catmull-rom + rcas",
            Filter::Easu => "easu",
            Filter::EasuRcas => "easu + rcas",
            Filter::Xbr => "xbr 2x + catmull-rom",
            Filter::TextCrisp => "crisp coverage",
            Filter::TextSdf => "sdf (4x field)",
        }
    }
}

const ART_FILTERS: [Filter; 11] = [
    Filter::Nearest,
    Filter::Bilinear,
    Filter::SharpBilinear,
    Filter::CatmullRom,
    Filter::Mitchell,
    Filter::Lanczos2,
    Filter::Lanczos3,
    Filter::CatmullRomRcas,
    Filter::Easu,
    Filter::EasuRcas,
    Filter::Xbr,
];

const TEXT_FILTERS: [Filter; 7] = [
    Filter::Nearest,
    Filter::Bilinear,
    Filter::SharpBilinear,
    Filter::CatmullRom,
    Filter::CatmullRomRcas,
    Filter::TextCrisp,
    Filter::TextSdf,
];

fn resample(src: &Img, ow: usize, oh: usize, f: &dyn Fn(f32, f32) -> [f32; 4]) -> Img {
    let mut out = Img::new(ow, oh);
    let sx = src.w as f32 / ow as f32;
    let sy = src.h as f32 / oh as f32;
    for y in 0..oh {
        for x in 0..ow {
            out.px[y * ow + x] = f((x as f32 + 0.5) * sx, (y as f32 + 0.5) * sy);
        }
    }
    out
}

fn catmull_rom(src: &Img, u: f32, v: f32) -> [f32; 4] {
    separable(src, u, v, 2, &|t| cubic_bc(t, 0.0, 0.5))
}

fn scale_with(src: &Img, filter: Filter, scale: f32) -> Img {
    let ow = (src.w as f32 * scale).round() as usize;
    let oh = (src.h as f32 * scale).round() as usize;
    match filter {
        Filter::Nearest => resample(src, ow, oh, &|u, v| nearest(src, u, v)),
        Filter::Bilinear => resample(src, ow, oh, &|u, v| bilinear(src, u, v)),
        Filter::SharpBilinear => resample(src, ow, oh, &|u, v| sharp_bilinear(src, u, v, scale)),
        Filter::CatmullRom => resample(src, ow, oh, &|u, v| catmull_rom(src, u, v)),
        Filter::Mitchell => resample(src, ow, oh, &|u, v| {
            separable(src, u, v, 2, &|t| cubic_bc(t, 1.0 / 3.0, 1.0 / 3.0))
        }),
        Filter::Lanczos2 => resample(src, ow, oh, &|u, v| {
            separable(src, u, v, 2, &|t| lanczos(t, 2.0))
        }),
        Filter::Lanczos3 => resample(src, ow, oh, &|u, v| {
            separable(src, u, v, 3, &|t| lanczos(t, 3.0))
        }),
        Filter::CatmullRomRcas => rcas(&scale_with(src, Filter::CatmullRom, scale), 0.5),
        Filter::Easu => resample(src, ow, oh, &|u, v| easu(src, u, v)),
        Filter::EasuRcas => rcas(&scale_with(src, Filter::Easu, scale), 0.5),
        Filter::Xbr => {
            let x2 = xbr2x(src);
            resample(&x2, ow, oh, &|u, v| catmull_rom(&x2, u, v))
        }
        Filter::TextCrisp => {
            // Colour from Catmull-Rom; alpha re-cut at 0.5 with a one-pixel ramp: the
            // anti-aliased coverage changes about 1 per source pixel, so (a - 0.5) * scale
            // is roughly the distance to the edge in screen pixels.
            resample(src, ow, oh, &|u, v| {
                let p = catmull_rom(src, u, v);
                let a = p[3];
                let na = ((a - 0.5) * scale + 0.5).clamp(0.0, 1.0);
                let k = if a > 1e-4 { na / a } else { 0.0 };
                clamp_premul([p[0] * k, p[1] * k, p[2] * k, na])
            })
        }
        Filter::TextSdf => {
            let res = 4;
            let (fw, fh, sdf) = alpha_sdf(src, res);
            let field = Img {
                w: fw,
                h: fh,
                px: sdf.iter().map(|d| [*d, 0.0, 0.0, 0.0]).collect(),
            };
            resample(src, ow, oh, &|u, v| {
                // The field bilinear (raw: no premultiplied clamp), source pixels.
                let raw = {
                    let fx = u * res as f32 - 0.5;
                    let fy = v * res as f32 - 0.5;
                    let (bx, by) = (fx.floor(), fy.floor());
                    let (tx, ty) = (fx - bx, fy - by);
                    let g = |i: i64, j: i64| field.at(i, j)[0];
                    let (bx, by) = (bx as i64, by as i64);
                    let top = g(bx, by) * (1.0 - tx) + g(bx + 1, by) * tx;
                    let bot = g(bx, by + 1) * (1.0 - tx) + g(bx + 1, by + 1) * tx;
                    top * (1.0 - ty) + bot * ty
                };
                // Distance in screen pixels; a one-pixel ramp.
                let na = (raw * scale + 0.5).clamp(0.0, 1.0);
                let p = catmull_rom(src, u, v);
                // Colour: the glyph's own (straight) colour, from the bicubic sample.
                let straight = if p[3] > 1e-4 {
                    [p[0] / p[3], p[1] / p[3], p[2] / p[3]]
                } else {
                    let n = nearest(src, u, v);
                    if n[3] > 0.0 {
                        [n[0] / n[3], n[1] / n[3], n[2] / n[3]]
                    } else {
                        [1.0; 3]
                    }
                };
                clamp_premul([straight[0] * na, straight[1] * na, straight[2] * na, na])
            })
        }
    }
}

// ---- metrics ----------------------------------------------------------------------------

/// The scaled image box-filtered back to `w`×`h` (area weights), then PSNR against the
/// source, both over the backdrop and display-encoded.
fn fidelity(src: &Img, out: &Img) -> f32 {
    let a = src.over_backdrop();
    let b = out.over_backdrop();
    let sx = out.w as f32 / src.w as f32;
    let sy = out.h as f32 / src.h as f32;
    let mut err = 0.0f64;
    for y in 0..src.h {
        for x in 0..src.w {
            let (x0, x1) = (x as f32 * sx, (x + 1) as f32 * sx);
            let (y0, y1) = (y as f32 * sy, (y + 1) as f32 * sy);
            let mut acc = [0.0f32; 3];
            let mut wsum = 0.0;
            for oy in y0.floor() as usize..(y1.ceil() as usize).min(out.h) {
                let wy = (y1.min(oy as f32 + 1.0) - y0.max(oy as f32)).max(0.0);
                for ox in x0.floor() as usize..(x1.ceil() as usize).min(out.w) {
                    let w = wy * (x1.min(ox as f32 + 1.0) - x0.max(ox as f32)).max(0.0);
                    let p = b[oy * out.w + ox];
                    for k in 0..3 {
                        acc[k] += p[k] * w;
                    }
                    wsum += w;
                }
            }
            let s = a[y * src.w + x];
            for k in 0..3 {
                let d = f64::from(acc[k] / wsum - s[k]);
                err += d * d;
            }
        }
    }
    let mse = err / (src.w * src.h * 3) as f64;
    (10.0 * (1.0 / mse.max(1e-12)).log10()) as f32
}

/// Mean gradient magnitude of the display-encoded luma, per source pixel.
fn sharpness(out: &Img, scale: f32) -> f32 {
    let c = out.over_backdrop();
    let l: Vec<f32> = c
        .iter()
        .map(|p| 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2])
        .collect();
    let mut sum = 0.0;
    let mut n = 0;
    for y in 0..out.h - 1 {
        for x in 0..out.w - 1 {
            let i = y * out.w + x;
            let gx = l[i + 1] - l[i];
            let gy = l[i + out.w] - l[i];
            sum += (gx * gx + gy * gy).sqrt();
            n += 1;
        }
    }
    sum / n.max(1) as f32 * scale
}

// ---- output -----------------------------------------------------------------------------

fn to_rgba8(img: &Img) -> Vec<u8> {
    img.over_backdrop()
        .iter()
        .flat_map(|c| {
            [c[0], c[1], c[2]]
                .map(|v| (v * 255.0 + 0.5) as u8)
                .into_iter()
                .chain([255])
        })
        .collect()
}

/// Lays tiles out in a grid with a label above each, at 1:1.
fn sheet(title: &str, tiles: &[(String, Img)], columns: usize) -> RgbaImage {
    let tw = tiles.iter().map(|t| t.1.w).max().unwrap_or(1);
    let th = tiles.iter().map(|t| t.1.h).max().unwrap_or(1);
    let pad = 6;
    let label = 12;
    let rows = tiles.len().div_ceil(columns);
    let w = columns * (tw + pad) + pad;
    let h = 16 + rows * (th + label + pad) + pad;
    let mut canvas = OverlayCanvas::new(w as u32, h as u32);
    canvas.fill_rect(0, 0, w as u32, h as u32, [24, 26, 28, 255]);
    canvas.text(pad as i32, 4, title, [255, 255, 255, 255], 1);
    let mut image = canvas.image().clone();
    for (n, (_, tile)) in tiles.iter().enumerate() {
        let x0 = pad + (n % columns) * (tw + pad);
        let y0 = 16 + (n / columns) * (th + label + pad);
        let px = to_rgba8(tile);
        for y in 0..tile.h {
            let row = (y0 + label + y) * w;
            for x in 0..tile.w {
                let o = (row + x0 + x) * 4;
                let i = (y * tile.w + x) * 4;
                image.pixels[o..o + 4].copy_from_slice(&px[i..i + 4]);
            }
        }
    }
    // Labels: draw on a canvas holding the composed image.
    let mut canvas = OverlayCanvas::new(w as u32, h as u32);
    for (n, (name, _)) in tiles.iter().enumerate() {
        let x0 = pad + (n % columns) * (tw + pad);
        let y0 = 16 + (n / columns) * (th + label + pad);
        canvas.text(x0 as i32, y0 as i32 + 1, name, [230, 220, 120, 255], 1);
    }
    let labels = canvas.image();
    for (o, l) in image
        .pixels
        .chunks_exact_mut(4)
        .zip(labels.pixels.chunks_exact(4))
    {
        if l[3] > 0 {
            o.copy_from_slice(l);
        }
    }
    image
}

/// The middle `w/2`×`h/2` (at most 110×70) of `img`, enlarged `k`× (nearest).
fn zoom(img: &Img, k: usize) -> Img {
    let cw = (img.w / 2).min(110);
    let ch = (img.h / 2).min(70);
    let part = img.crop((img.w - cw) / 2, (img.h - ch) / 2, cw, ch);
    let mut out = Img::new(cw * k, ch * k);
    for y in 0..ch * k {
        for x in 0..cw * k {
            out.px[y * cw * k + x] = part.px[(y / k) * cw + x / k];
        }
    }
    out
}

fn load(data: &Path, rel: &str) -> Result<Img> {
    let bytes = std::fs::read(data.join(rel)).with_context(|| format!("reading {rel}"))?;
    let img = opensh_ui::assets::decode_tga(bytes).map_err(|e| anyhow::anyhow!("{rel}: {e}"))?;
    Ok(Img::from_rgba8(
        img.width as usize,
        img.height as usize,
        &img.rgba,
    ))
}

/// A line of text in a data font (`.off` table + atlas), white glyphs at 1:1.
fn text_image(data: &Path, font: &str, text: &str) -> Result<Img> {
    let table = std::fs::read(data.join(format!("{font}.off")))?;
    let table = opensh_formats::off::Font::parse(&table).map_err(|e| anyhow::anyhow!("{e}"))?;
    let atlas = load(data, &format!("{font}.tga"))?;
    let f = opensh_ui::assets::BitmapFont::new(
        &table,
        opensh_ui::assets::TextureId(0),
        atlas.w as u32,
        atlas.h as u32,
    );
    let codes: Vec<u8> = text.bytes().collect();
    let pad = 4;
    let w = f.line_width(&codes).ceil() as usize + 2 * pad;
    let h = f.line_height as usize + 2 * pad;
    let mut out = Img::new(w, h);
    let mut pen = pad as f32;
    for &c in &codes {
        if let Some(g) = f.glyph(c) {
            for y in 0..g.h as usize {
                for x in 0..g.w as usize {
                    let p = atlas.at(g.x as i64 + x as i64, g.y as i64 + y as i64);
                    let o = (pad + y) * w + pen as usize + x;
                    if o < out.px.len() {
                        out.px[o] = p;
                    }
                }
            }
        }
        pen += f.advance(c);
    }
    Ok(out)
}

struct Sample {
    name: &'static str,
    image: Img,
    text: bool,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let data = args
        .data
        .clone()
        .or_else(|| std::env::var_os("OPENSH_DATA").map(PathBuf::from))
        .context("no data root (--data or OPENSH_DATA)")?;
    std::fs::create_dir_all(&args.out)?;
    if let Some(rel) = &args.dump {
        let img = load(&data, rel)?;
        let out = args.out.join("dump.png");
        let rgba = RgbaImage {
            width: img.w as u32,
            height: img.h as u32,
            pixels: to_rgba8(&img),
        };
        opensh_app::image_io::save_image(&out, &rgba)?;
        println!("{}", out.display());
        return Ok(());
    }
    if args.cache {
        return cache_costs(&data);
    }
    let menu = data.join("data/Menu");
    let samples = vec![
        Sample {
            name: "dials",
            image: load(&menu, "Gui/Layout/Dials1.tga")?.crop(0, 0, 160, 110),
            text: false,
        },
        Sample {
            name: "gauge-face",
            image: load(&menu, "Gui/TDC/TDC.tga")?.crop(135, 135, 130, 100),
            text: false,
        },
        Sample {
            name: "backdrop",
            image: load(&menu, "Data/career.tga")?.crop(190, 20, 160, 100),
            text: false,
        },
        Sample {
            name: "map",
            image: load(&menu, "Gui/StrTactMap.tga")?.crop(850, 380, 150, 100),
            text: false,
        },
        Sample {
            name: "text-small",
            image: text_image(
                &menu,
                "Fonts/FPCond12",
                "Course 270  Speed 12 kn  Depth 40 m",
            )?,
            text: true,
        },
        Sample {
            name: "text-large",
            image: text_image(&menu, "Fonts/FPHunt15", "Torpedo tube 1: loaded")?,
            text: true,
        },
    ];
    println!("sample        height filter                  psnr  sharp  cpu ns/px");
    for s in &samples {
        for height in [1080u32, 1440, 2160] {
            let scale = height as f32 / 768.0;
            let filters: &[Filter] = if s.text { &TEXT_FILTERS } else { &ART_FILTERS };
            let mut tiles = Vec::new();
            for &f in filters {
                let t0 = Instant::now();
                let out = scale_with(&s.image, f, scale);
                let ns = t0.elapsed().as_nanos() as f32 / (out.w * out.h) as f32;
                let psnr = fidelity(&s.image, &out);
                let sharp = sharpness(&out, scale);
                println!(
                    "{:<13} {height:>6} {:<22} {psnr:>6.2} {sharp:>6.3} {ns:>9.0}",
                    s.name,
                    f.name()
                );
                tiles.push((f.name().to_string(), out));
            }
            let columns = if s.text { 2 } else { 3 };
            let img = sheet(
                &format!("{} at {height}p (scale {scale:.3}), 1:1", s.name),
                &tiles,
                columns,
            );
            let path = args.out.join(format!("{}_{height}.png", s.name));
            opensh_app::image_io::save_image(&path, &img)?;
            // Detail: the middle of each tile enlarged 3× (nearest) for close comparison.
            let zoomed: Vec<(String, Img)> =
                tiles.iter().map(|(n, t)| (n.clone(), zoom(t, 3))).collect();
            let img = sheet(
                &format!("{} at {height}p, middle of each tile enlarged 3x", s.name),
                &zoomed,
                columns,
            );
            let path = args.out.join(format!("{}_{height}_zoom.png", s.name));
            opensh_app::image_io::save_image(&path, &img)?;
        }
    }
    Ok(())
}

/// Times the load-time cache candidates (xBR 2×, EASU 2×, EASU 4×) over every interface
/// image under `data/Menu` and reports the cache's raw size.
fn cache_costs(data: &Path) -> Result<()> {
    let mut files = Vec::new();
    let mut stack = vec![data.join("data/Menu")];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir)? {
            let p = e?.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("tga")) {
                files.push(p);
            }
        }
    }
    let mut src_px = 0usize;
    let mut times = [0.0f64; 3];
    let mut count = 0;
    for p in &files {
        let bytes = std::fs::read(p)?;
        let Ok(img) = opensh_ui::assets::decode_tga(bytes) else {
            continue;
        };
        let img = Img::from_rgba8(img.width as usize, img.height as usize, &img.rgba);
        src_px += img.w * img.h;
        count += 1;
        let t = Instant::now();
        std::hint::black_box(xbr2x(&img));
        times[0] += t.elapsed().as_secs_f64();
        let t = Instant::now();
        std::hint::black_box(scale_with(&img, Filter::Easu, 2.0));
        times[1] += t.elapsed().as_secs_f64();
        let t = Instant::now();
        std::hint::black_box(scale_with(&img, Filter::Easu, 4.0));
        times[2] += t.elapsed().as_secs_f64();
    }
    let mb = |px: usize| px as f64 * 4.0 / 1048576.0;
    println!(
        "{count} images, {:.1} Mpx, {:.0} MB RGBA8 at 1x",
        src_px as f64 / 1e6,
        mb(src_px)
    );
    println!(
        "xbr 2x: {:.1} s single-threaded, {:.0} MB raw at 2x",
        times[0],
        mb(src_px * 4)
    );
    println!(
        "easu 2x: {:.1} s, {:.0} MB raw; easu 4x: {:.1} s, {:.0} MB raw",
        times[1],
        mb(src_px * 4),
        times[2],
        mb(src_px * 16)
    );
    Ok(())
}
