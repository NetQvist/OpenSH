//! Outlines of a coverage grid: the half-coverage line of the texels' alpha, traced by
//! marching squares between texel centres (crossings placed by linear interpolation), as
//! closed polylines with the inside on their left (`cross(b - a, p - a) > 0` for a point
//! `p` just inside); then the outline's corners, which the anti-aliased art shows cut off
//! by about half a texel, restored where two straight runs meet (`restore_corners`).

/// A point in grid coordinates (texel centres at `i + 0.5`).
pub(super) type P = [f32; 2];

pub(super) fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

pub(super) fn dot(a: P, b: P) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

pub(super) fn cross(a: P, b: P) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}

pub(super) fn len(a: P) -> f32 {
    dot(a, a).sqrt()
}

fn unit(a: P) -> P {
    let l = len(a).max(1e-9);
    [a[0] / l, a[1] / l]
}

/// A coverage grid: `w`×`h` alpha values in 0..=1, row-major. Its outermost ring must be
/// empty (0) so that every outline closes inside it.
pub(super) struct Grid<'a> {
    pub w: usize,
    pub h: usize,
    pub a: &'a [f32],
}

impl Grid<'_> {
    fn at(&self, i: usize, j: usize) -> f32 {
        self.a[j * self.w + i]
    }

    fn inside(&self, i: usize, j: usize) -> bool {
        self.at(i, j) > 0.5
    }

    /// The crossing on a cell edge, by key: `2 (j w + i)` the edge from texel (i, j) to
    /// (i + 1, j), `+ 1` the edge from (i, j) to (i, j + 1).
    fn point(&self, key: usize) -> P {
        let (cell, vertical) = (key / 2, key % 2 == 1);
        let (i, j) = (cell % self.w, cell / self.w);
        let (i1, j1) = if vertical { (i, j + 1) } else { (i + 1, j) };
        let (a0, a1) = (self.at(i, j), self.at(i1, j1));
        let t = if (a1 - a0).abs() < 1e-9 {
            0.5
        } else {
            ((0.5 - a0) / (a1 - a0)).clamp(0.0, 1.0)
        };
        let (x0, y0) = (i as f32 + 0.5, j as f32 + 0.5);
        if vertical {
            [x0, y0 + t]
        } else {
            [x0 + t, y0]
        }
    }
}

/// The closed outlines of `grid` at half coverage, each with the inside on its left.
pub(super) fn trace(grid: &Grid<'_>) -> Vec<Vec<P>> {
    let w = grid.w;
    let h_key = |i: usize, j: usize| 2 * (j * w + i);
    let v_key = |i: usize, j: usize| 2 * (j * w + i) + 1;
    // Oriented segments as (from key, to key).
    let mut next: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for j in 0..grid.h.saturating_sub(1) {
        for i in 0..w.saturating_sub(1) {
            // Corners TL, TR, BR, BL; edges top, right, bottom, left.
            let c = [
                grid.inside(i, j),
                grid.inside(i + 1, j),
                grid.inside(i + 1, j + 1),
                grid.inside(i, j + 1),
            ];
            let edges = [h_key(i, j), v_key(i + 1, j), h_key(i, j + 1), v_key(i, j)];
            let corner_pos = |k: usize| -> P {
                let (di, dj) = [(0, 0), (1, 0), (1, 1), (0, 1)][k];
                [(i + di) as f32 + 0.5, (j + dj) as f32 + 0.5]
            };
            let crossing = [c[0] != c[1], c[1] != c[2], c[2] != c[3], c[3] != c[0]];
            let n = crossing.iter().filter(|&&x| x).count();
            let mut add = |e0: usize, e1: usize, reference: P, ref_inside: bool| {
                let (p, q) = (grid.point(e0), grid.point(e1));
                let left = cross(sub(q, p), sub(reference, p)) > 0.0;
                if left == ref_inside {
                    next.insert(e0, e1);
                } else {
                    next.insert(e1, e0);
                }
            };
            if n == 2 {
                let mut it = (0..4).filter(|&k| crossing[k]);
                let (a, b) = (it.next().unwrap_or(0), it.next().unwrap_or(0));
                let k = (0..4).find(|&k| c[k]).unwrap_or(0);
                add(edges[a], edges[b], corner_pos(k), true);
            } else if n == 4 {
                // A saddle: the cell's mean decides which diagonal pair is joined.
                let mean =
                    (grid.at(i, j) + grid.at(i + 1, j) + grid.at(i + 1, j + 1) + grid.at(i, j + 1))
                        / 4.0;
                let joined_inside = mean > 0.5;
                // Cut off the corners that are not joined: those whose state differs
                // from the centre's.
                for k in 0..4 {
                    if c[k] != joined_inside {
                        // Edges next to corner k: the one before it and the one after.
                        let before = (k + 3) % 4;
                        add(edges[before], edges[k], corner_pos(k), c[k]);
                    }
                }
            }
        }
    }
    let mut loops = Vec::new();
    while let Some(&start) = next.keys().min() {
        let mut points = Vec::new();
        let mut key = start;
        while let Some(to) = next.remove(&key) {
            points.push(grid.point(key));
            key = to;
            if key == start {
                break;
            }
        }
        // Drop repeated points (a crossing exactly on a texel centre).
        points.dedup_by(|a, b| len(sub(*a, *b)) < 1e-5);
        while points.len() > 1 && len(sub(points[0], points[points.len() - 1])) < 1e-5 {
            points.pop();
        }
        if points.len() >= 3 {
            loops.push(points);
        }
    }
    loops
}

/// Tolerance of the simplification that finds the outline's straight runs, in texels.
/// *Our choice*: above the wobble of the anti-aliased art's crossings (8-bit coverage), below
/// half a texel.
const RUN_TOLERANCE: f32 = 0.25;
/// A straight run that makes a corner is at least this long (texels). *Our choice.*
const MIN_RUN: f32 = 1.5;
/// A cut-off corner (the half-coverage line across a sharp corner of the art) is at most
/// this long (texels). *Our choice.*
const MAX_CUT: f32 = 1.5;
/// Turn between two runs that makes a corner, radians (35°). *Our choice.*
const CORNER_TURN: f32 = 0.61;
/// A restored corner lies at most this far from the middle of the cut (texels). *Our
/// choice.*
const MAX_RESTORE: f32 = 1.0;

/// Douglas–Peucker on an open run `pts[from..=to]`: marks kept points.
fn simplify(pts: &[P], from: usize, to: usize, keep: &mut [bool]) {
    if to <= from + 1 {
        return;
    }
    let (a, b) = (pts[from], pts[to]);
    let d = sub(b, a);
    let l = len(d);
    let mut best = (0.0f32, from);
    for (k, &p) in pts.iter().enumerate().take(to).skip(from + 1) {
        let dist = if l < 1e-6 {
            len(sub(p, a))
        } else {
            (cross(d, sub(p, a)) / l).abs()
        };
        if dist > best.0 {
            best = (dist, k);
        }
    }
    if best.0 > RUN_TOLERANCE {
        keep[best.1] = true;
        simplify(pts, from, best.1, keep);
        simplify(pts, best.1, to, keep);
    }
}

fn line_meet(p: P, d: P, q: P, e: P) -> Option<P> {
    let den = cross(d, e);
    if den.abs() < 1e-6 {
        return None;
    }
    let t = cross(sub(q, p), e) / den;
    Some([p[0] + d[0] * t, p[1] + d[1] * t])
}

/// One outline point; `corner` marks a corner of the shape (where the edge colouring of
/// the distance field may change).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Vertex {
    pub p: P,
    pub corner: bool,
}

/// Finds the corners of a closed outline and restores those the art's anti-aliasing cut
/// off: a short cut between two straight runs that turn by a corner's angle is replaced by
/// the point where the runs' lines meet.
pub(super) fn restore_corners(pts: &[P], restore: bool) -> Vec<Vertex> {
    let n = pts.len();
    let plain = || pts.iter().map(|&p| Vertex { p, corner: false }).collect();
    if n < 4 {
        return plain();
    }
    // Simplify the closed loop from point 0 and the point farthest from it.
    let far = (0..n)
        .max_by(|&a, &b| {
            len(sub(pts[a], pts[0]))
                .partial_cmp(&len(sub(pts[b], pts[0])))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or(0);
    if far == 0 {
        return plain();
    }
    let mut ring: Vec<P> = pts.to_vec();
    ring.push(pts[0]);
    let mut keep = vec![false; n + 1];
    keep[0] = true;
    keep[far] = true;
    keep[n] = true;
    simplify(&ring, 0, far, &mut keep);
    simplify(&ring, far, n, &mut keep);
    let key: Vec<usize> = (0..n).filter(|&k| keep[k]).collect();
    let m = key.len();
    if m < 3 {
        return plain();
    }
    let at = |i: usize| pts[key[i % m]];
    let seg_len = |i: usize| len(sub(at(i + 1), at(i)));
    // Per run i (key i → key i+1): replaced by a restored corner point.
    let mut cut: Vec<Option<P>> = vec![None; m];
    let mut corner_at: Vec<bool> = vec![false; m];
    for i in 0..m {
        let (prev, next) = ((i + m - 1) % m, (i + 1) % m);
        let (lp, li, ln) = (seg_len(prev), seg_len(i), seg_len(next));
        let d_prev = unit(sub(at(i), at(prev)));
        let d_next = unit(sub(at(next + 1), at(next)));
        let d_cut = unit(sub(at(i + 1), at(i)));
        let turn = dot(d_prev, d_next).clamp(-1.0, 1.0).acos();
        // A plain corner at key i: the runs on both sides long, the turn sharp.
        let d_here = unit(sub(at(i + 1), at(i)));
        let turn_here = dot(d_prev, d_here).clamp(-1.0, 1.0).acos();
        if lp >= MIN_RUN && li >= MIN_RUN && turn_here >= CORNER_TURN {
            corner_at[i] = true;
        }
        if !restore || li > MAX_CUT || lp < MIN_RUN || ln < MIN_RUN {
            continue;
        }
        // Both partial turns the same way, each a real part of the whole.
        let (t1, t2) = (cross(d_prev, d_cut), cross(d_cut, d_next));
        if t1 * t2 <= 0.0 || !(1.0..=2.62).contains(&turn) {
            continue;
        }
        if let Some(x) = line_meet(at(i), d_prev, at(i + 1), d_next) {
            let mid = [
                (at(i)[0] + at(i + 1)[0]) * 0.5,
                (at(i)[1] + at(i + 1)[1]) * 0.5,
            ];
            if len(sub(x, mid)) <= MAX_RESTORE {
                cut[i] = Some(x);
            }
        }
    }
    // Rebuild: a restored run's points and the key point ending it become the corner.
    let mut removed = vec![false; n];
    let mut insert: Vec<Option<P>> = vec![None; n];
    let mut corner = vec![false; n];
    for i in 0..m {
        corner[key[i]] = corner_at[i];
        if let Some(x) = cut[i] {
            let (k0, k1) = (key[i], if i + 1 < m { key[i + 1] } else { key[0] + n });
            for k in k0..=k1 {
                removed[k % n] = true;
            }
            insert[k0] = Some(x);
        }
    }
    let mut out: Vec<Vertex> = Vec::with_capacity(n);
    for k in 0..n {
        if let Some(x) = insert[k] {
            out.push(Vertex { p: x, corner: true });
        }
        if !removed[k] {
            out.push(Vertex {
                p: pts[k],
                corner: corner[k],
            });
        }
    }
    if out.len() < 3 { plain() } else { out }
}
