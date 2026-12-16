//! The multi-channel distance field of traced outlines (after Chlumský's MSDF: the outline
//! is split at its corners into edges coloured with two of the three channels each, so
//! that the two edges at a corner share one channel; each channel holds the signed
//! distance to its own edges, extended past a corner along the edge's line, and the median
//! of the three gives back the sharp corner when the field is magnified). Texels where the
//! channels disagree with the outline (a wrong inside/outside, or a clash between
//! neighbours) fall back to the plain signed distance, which is always right but rounds
//! the corner there.

use super::contour::{P, Vertex, cross, dot, len, sub};

const RED: u8 = 1;
const GREEN: u8 = 2;
const BLUE: u8 = 4;
const WHITE: u8 = RED | GREEN | BLUE;
const YELLOW: u8 = RED | GREEN;
const MAGENTA: u8 = RED | BLUE;
const CYAN: u8 = GREEN | BLUE;

/// One straight piece of an outline, inside on its left, with its channels.
#[derive(Debug, Clone, Copy)]
pub(super) struct Segment {
    a: P,
    b: P,
    colour: u8,
    /// `a` is a corner that ends this segment's edge.
    start_corner: bool,
    /// `b` is a corner that ends this segment's edge.
    end_corner: bool,
}

/// The coloured segments of closed outlines.
pub(super) fn segments(loops: &[Vec<Vertex>]) -> Vec<Segment> {
    let mut out = Vec::new();
    for v in loops {
        let n = v.len();
        if n < 3 {
            continue;
        }
        let corners: Vec<usize> = (0..n).filter(|&i| v[i].corner).collect();
        let seg = |i: usize, colour: u8, sc: bool, ec: bool| Segment {
            a: v[i % n].p,
            b: v[(i + 1) % n].p,
            colour,
            start_corner: sc,
            end_corner: ec,
        };
        match corners.len() {
            0 => out.extend((0..n).map(|i| seg(i, WHITE, false, false))),
            1 => {
                // A teardrop: three edges from the one corner, the two at the corner
                // sharing red.
                let c = corners[0];
                for k in 0..n {
                    let colour = if k * 3 < n {
                        MAGENTA
                    } else if k * 3 < 2 * n {
                        WHITE
                    } else {
                        YELLOW
                    };
                    out.push(seg(c + k, colour, k == 0, k == n - 1));
                }
            }
            count => {
                let palette = [YELLOW, MAGENTA, CYAN];
                for t in 0..count {
                    let mut colour = palette[t % 3];
                    if t == count - 1 && count % 3 == 1 {
                        colour = palette[1];
                    }
                    let (from, to) = (corners[t], corners[(t + 1) % count]);
                    let steps = (to + n - from) % n;
                    let steps = if steps == 0 { n } else { steps };
                    for k in 0..steps {
                        out.push(seg(from + k, colour, k == 0, k == steps - 1));
                    }
                }
            }
        }
    }
    out.retain(|s| len(sub(s.b, s.a)) > 1e-6);
    out
}

/// Where the field's texels lie: texel (i, j) at `origin + (i, j) · step` (grid
/// coordinates).
#[derive(Debug, Clone, Copy)]
pub(super) struct Lattice {
    pub origin: P,
    pub step: f32,
    pub w: usize,
    pub h: usize,
}

impl Lattice {
    fn at(&self, i: usize, j: usize) -> P {
        [
            self.origin[0] + i as f32 * self.step,
            self.origin[1] + j as f32 * self.step,
        ]
    }
}

/// Inside (even–odd) at the points `origin + (i, j) · step` of a `w`×`h` lattice, by
/// scanlines: one pass over the segments per row.
fn inside_lattice(segs: &[Segment], l: &Lattice) -> Vec<bool> {
    let mut out = vec![false; l.w * l.h];
    let mut xs: Vec<f32> = Vec::new();
    for j in 0..l.h {
        let y = l.origin[1] + j as f32 * l.step;
        xs.clear();
        for s in segs {
            let (a, b) = (s.a, s.b);
            if (a[1] > y) != (b[1] > y) {
                let t = (y - a[1]) / (b[1] - a[1]);
                xs.push(a[0] + t * (b[0] - a[0]));
            }
        }
        xs.sort_by(f32::total_cmp);
        // Crossings right of x: inside when odd.
        let mut k = 0;
        for i in 0..l.w {
            let x = l.origin[0] + i as f32 * l.step;
            while k < xs.len() && xs[k] <= x {
                k += 1;
            }
            out[j * l.w + i] = (xs.len() - k) % 2 == 1;
        }
    }
    out
}

/// Segments by square cell, each listed in every cell within `reach` of it.
struct Buckets {
    origin: P,
    cell: f32,
    cols: usize,
    rows: usize,
    lists: Vec<Vec<u32>>,
}

impl Buckets {
    fn new(segs: &[Segment], l: &Lattice, reach: f32) -> Buckets {
        let cell = 2.0f32;
        let span_x = l.step * l.w as f32 + 2.0 * cell;
        let span_y = l.step * l.h as f32 + 2.0 * cell;
        let origin = [l.origin[0] - cell, l.origin[1] - cell];
        let cols = (span_x / cell).ceil() as usize + 1;
        let rows = (span_y / cell).ceil() as usize + 1;
        let mut lists = vec![Vec::new(); cols * rows];
        let clampc = |v: f32, n: usize| (v.floor().max(0.0) as usize).min(n - 1);
        for (k, s) in segs.iter().enumerate() {
            let x0 = (s.a[0].min(s.b[0]) - reach - origin[0]) / cell;
            let x1 = (s.a[0].max(s.b[0]) + reach - origin[0]) / cell;
            let y0 = (s.a[1].min(s.b[1]) - reach - origin[1]) / cell;
            let y1 = (s.a[1].max(s.b[1]) + reach - origin[1]) / cell;
            if x1 < 0.0 || y1 < 0.0 {
                continue;
            }
            for r in clampc(y0, rows)..=clampc(y1, rows) {
                for c in clampc(x0, cols)..=clampc(x1, cols) {
                    lists[r * cols + c].push(k as u32);
                }
            }
        }
        Buckets {
            origin,
            cell,
            cols,
            rows,
            lists,
        }
    }

    fn near(&self, x: P) -> &[u32] {
        let c = ((x[0] - self.origin[0]) / self.cell).floor();
        let r = ((x[1] - self.origin[1]) / self.cell).floor();
        if c < 0.0 || r < 0.0 || c as usize >= self.cols || r as usize >= self.rows {
            return &[];
        }
        &self.lists[r as usize * self.cols + c as usize]
    }
}

/// Signed distances of the three channels and the plain one at `x` (texels, positive
/// inside), from the segments `near` it. A channel with no segment near gets `far` with
/// the inside's sign.
fn distances(segs: &[Segment], near: &[u32], x: P, inside: bool, far: f32) -> ([f32; 3], f32) {
    // Per channel: (distance, orthogonality, segment, raw parameter).
    let mut best = [(f32::MAX, 0.0f32, usize::MAX, 0.0f32); 3];
    let mut nearest = far;
    for &k in near {
        let k = k as usize;
        let s = &segs[k];
        let d = sub(s.b, s.a);
        let l2 = dot(d, d);
        let raw = dot(sub(x, s.a), d) / l2;
        let t = raw.clamp(0.0, 1.0);
        let v = sub(x, [s.a[0] + d[0] * t, s.a[1] + d[1] * t]);
        let dist = len(v);
        nearest = nearest.min(dist);
        let ortho = if dist > 1e-9 {
            (cross(d, v) / (l2.sqrt() * dist)).abs()
        } else {
            1.0
        };
        for (ch, b) in best.iter_mut().enumerate() {
            if s.colour & (1 << ch) == 0 {
                continue;
            }
            if dist < b.0 - 1e-6 || ((dist - b.0).abs() <= 1e-6 && ortho > b.1) {
                *b = (dist, ortho, k, raw);
            }
        }
    }
    let sign = if inside { 1.0 } else { -1.0 };
    let channels = best.map(|(dist, _, k, raw)| {
        let Some(s) = segs.get(k) else {
            return sign * far;
        };
        if (raw < 0.0 && s.start_corner) || (raw > 1.0 && s.end_corner) {
            let d = sub(s.b, s.a);
            cross(d, sub(x, s.a)) / len(d)
        } else {
            sign * dist
        }
    });
    (channels, sign * nearest)
}

/// The median of three.
pub(super) fn median(c: [f32; 3]) -> f32 {
    c[0].min(c[1]).max(c[0].max(c[1]).min(c[2]))
}

/// Builds the field (per texel the three channel distances, row-major) on the lattice
/// `l`, saturating at `range`, then replaces the texels whose channels disagree with the
/// outline by the plain distance. Returns the field and the number of texels replaced.
pub(super) fn build(segs: &[Segment], l: &Lattice, range: f32) -> (Vec<[f32; 3]>, usize) {
    let far = range + 1.0;
    let buckets = Buckets::new(segs, l, far + l.step);
    // Inside on the lattice at half steps: the texels and the points halfway between them.
    let half = Lattice {
        origin: l.origin,
        step: l.step * 0.5,
        w: 2 * l.w - 1,
        h: 2 * l.h - 1,
    };
    let inside = inside_lattice(segs, &half);
    let inside_at = |i2: usize, j2: usize| inside[j2 * half.w + i2];
    let (w, h) = (l.w, l.h);
    let mut channels = Vec::with_capacity(w * h);
    let mut plain = Vec::with_capacity(w * h);
    for j in 0..h {
        for i in 0..w {
            let x = l.at(i, j);
            let (c, t) = distances(segs, buckets.near(x), x, inside_at(2 * i, 2 * j), far);
            channels.push(c.map(|v| v.clamp(-far, far)));
            plain.push(t);
        }
    }
    // Texels whose median has the wrong side.
    let tiny = 0.02;
    let mut bad = vec![false; w * h];
    for k in 0..w * h {
        let m = median(channels[k]);
        if (m > 0.0) != (plain[k] > 0.0) && plain[k].abs() > tiny {
            bad[k] = true;
        }
    }
    // Neighbours whose interpolated channels give a median on the wrong side halfway.
    let plain_at = |x: P, inside: bool| distances(segs, buckets.near(x), x, inside, far).1;
    for j in 0..h {
        for i in 0..w {
            let k = j * w + i;
            for (di, dj) in [(1usize, 0usize), (0, 1), (1, 1)] {
                if i + di >= w || j + dj >= h {
                    continue;
                }
                let k1 = (j + dj) * w + i + di;
                let c: [f32; 3] =
                    std::array::from_fn(|ch| (channels[k][ch] + channels[k1][ch]) * 0.5);
                let m = median(c);
                let lin = (median(channels[k]) + median(channels[k1])) * 0.5;
                if (m - lin).abs() < 0.25 * l.step {
                    continue;
                }
                let p = l.at(i, j);
                let mid = [
                    p[0] + 0.5 * l.step * di as f32,
                    p[1] + 0.5 * l.step * dj as f32,
                ];
                let t = plain_at(mid, inside_at(2 * i + di, 2 * j + dj));
                if (m > 0.0) != (t > 0.0) && t.abs() > tiny {
                    bad[k] = true;
                    bad[k1] = true;
                }
            }
        }
    }
    let mut replaced = 0;
    for k in 0..w * h {
        if bad[k] {
            channels[k] = [plain[k]; 3];
            replaced += 1;
        }
    }
    (channels, replaced)
}
