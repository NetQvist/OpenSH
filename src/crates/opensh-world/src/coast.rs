//! Coastlines from a land mask: marching squares over a sample grid.
//!
//! Samples are points on a grid (`x` east, `y` = row, north row first). A contour passes
//! through the midpoint of every grid edge whose two samples differ (land vs not land).
//! Contours are directed with **land on the left** when viewed with north up (so islands run
//! counter-clockwise, lakes clockwise). At a saddle (two diagonal land samples) the land
//! samples are kept apart, so diagonal water channels stay open. Output is deterministic.

use glam::DVec2;

/// One contour in grid coordinates (`x` = column, `y` = row, both may be half-integers).
#[derive(Debug, Clone, PartialEq)]
pub struct Contour {
    /// The points; collinear interior points are removed.
    pub points: Vec<DVec2>,
    /// True for a closed ring (the last point connects to the first, which is not
    /// repeated); false for a line that starts and ends on the grid border.
    pub closed: bool,
}

/// A coastline in geographic coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Coastline {
    /// Points as (longitude, latitude) in degrees; land on the left.
    pub points: Vec<DVec2>,
    /// See [`Contour::closed`]. Open lines continue in the neighbouring cell.
    pub closed: bool,
}

const NONE: u32 = u32::MAX;

/// Extracts the contours between `inside` and outside samples of a `width × height` grid.
/// `inside(x, y)` is called for every sample once per adjacent square.
pub fn contours(
    width: usize,
    height: usize,
    inside: impl Fn(usize, usize) -> bool,
) -> Vec<Contour> {
    if width < 2 || height < 2 {
        return Vec::new();
    }
    // Point ids: horizontal edge (x,y)-(x+1,y) = 2(y·w + x), vertical (x,y)-(x,y+1) = +1.
    let h_edge = |x: usize, y: usize| (2 * (y * width + x)) as u32;
    let v_edge = |x: usize, y: usize| (2 * (y * width + x) + 1) as u32;
    let n_points = 2 * width * height;
    let mut next = vec![NONE; n_points];
    let mut has_incoming = vec![false; n_points];
    let mut any = false;
    for y in 0..height - 1 {
        for x in 0..width - 1 {
            // Corners counter-clockwise with north up: bl, br, tr, tl.
            let c = [
                inside(x, y + 1),
                inside(x + 1, y + 1),
                inside(x + 1, y),
                inside(x, y),
            ];
            if c.iter().all(|&v| v == c[0]) {
                continue;
            }
            any = true;
            // Edge i runs from corner i to corner i+1: bottom, right, top, left.
            let edges = [
                h_edge(x, y + 1),
                v_edge(x + 1, y),
                h_edge(x, y),
                v_edge(x, y),
            ];
            for i in 0..4 {
                if !c[i] || c[(i + 1) % 4] {
                    continue; // not a land→sea edge: no segment starts here
                }
                // Pair with the nearest preceding sea→land edge.
                for k in 1..4 {
                    let j = (i + 4 - k) % 4;
                    if !c[j] && c[(j + 1) % 4] {
                        next[edges[i] as usize] = edges[j];
                        has_incoming[edges[j] as usize] = true;
                        break;
                    }
                }
            }
        }
    }
    if !any {
        return Vec::new();
    }
    let position = |id: u32| {
        let cell = (id / 2) as usize;
        let (x, y) = ((cell % width) as f64, (cell / width) as f64);
        if id.is_multiple_of(2) {
            DVec2::new(x + 0.5, y)
        } else {
            DVec2::new(x, y + 0.5)
        }
    };
    let mut out = Vec::new();
    // Open lines first (they start where nothing leads in), then the remaining rings.
    for open in [true, false] {
        for start in 0..n_points {
            if next[start] == NONE || (open && has_incoming[start]) {
                continue;
            }
            let mut ids = Vec::new();
            let mut at = start as u32;
            while at != NONE && next[at as usize] != NONE {
                ids.push(at);
                let n = next[at as usize];
                next[at as usize] = NONE; // consume
                at = n;
                if at as usize == start {
                    break;
                }
            }
            if open {
                ids.push(at);
            }
            let points = simplify(ids.into_iter().map(position).collect(), !open);
            out.push(Contour {
                points,
                closed: !open,
            });
        }
    }
    out
}

/// Removes points that lie on the straight line between their neighbours (exact test: all
/// coordinates are half-integers).
fn simplify(points: Vec<DVec2>, closed: bool) -> Vec<DVec2> {
    let n = points.len();
    if n < 3 {
        return points;
    }
    let straight = |a: DVec2, b: DVec2, c: DVec2| (b - a).perp_dot(c - b) == 0.0;
    let keep = |i: usize| {
        if !closed && (i == 0 || i == n - 1) {
            return true;
        }
        let a = points[(i + n - 1) % n];
        let c = points[(i + 1) % n];
        !straight(a, points[i], c)
    };
    (0..n).filter(|&i| keep(i)).map(|i| points[i]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid<'a>(rows: &'a [&'a str]) -> impl Fn(usize, usize) -> bool + 'a {
        move |x, y| rows[y].as_bytes()[x] == b'#'
    }

    /// Twice the signed area (shoelace) with y pointing north (rows flipped).
    fn signed_area(p: &[DVec2]) -> f64 {
        (0..p.len())
            .map(|i| {
                let (a, b) = (p[i], p[(i + 1) % p.len()]);
                a.x * (-b.y) - b.x * (-a.y)
            })
            .sum()
    }

    #[test]
    fn island_is_counter_clockwise_ring() {
        let rows = ["....", ".##.", ".##.", "...."];
        let c = contours(4, 4, grid(&rows));
        assert_eq!(c.len(), 1);
        assert!(c[0].closed);
        // A diamond around the 2x2 block: midpoints of the 8 crossed edges, collinear removed.
        assert_eq!(c[0].points.len(), 8);
        assert!(signed_area(&c[0].points) > 0.0, "land on the left = CCW");
    }

    #[test]
    fn lake_is_clockwise() {
        let rows = ["####", "#..#", "#..#", "####"];
        let c = contours(4, 4, grid(&rows));
        assert_eq!(c.len(), 1);
        assert!(c[0].closed && signed_area(&c[0].points) < 0.0);
    }

    #[test]
    fn open_line_across_the_grid() {
        // Land in the west half: one line from the south border to the north border.
        let rows = ["##..", "##..", "##.."];
        let c = contours(4, 3, grid(&rows));
        assert_eq!(c.len(), 1);
        assert!(!c[0].closed);
        assert_eq!(c[0].points, [DVec2::new(1.5, 2.0), DVec2::new(1.5, 0.0)]);
        // Walking south→north (decreasing row = north) with land to the west: land on the left.
    }

    #[test]
    fn saddle_keeps_land_apart() {
        let rows = ["#.", ".#"];
        let c = contours(2, 2, grid(&rows));
        assert_eq!(c.len(), 2, "two separate corner pieces");
        assert!(c.iter().all(|c| !c.closed && c.points.len() == 2));
    }

    #[test]
    fn trivial_grids() {
        assert!(contours(1, 5, |_, _| true).is_empty());
        assert!(contours(3, 3, |_, _| true).is_empty());
        assert!(contours(3, 3, |_, _| false).is_empty());
        let single = contours(3, 3, |x, y| x == 1 && y == 1);
        assert_eq!(single.len(), 1);
        assert_eq!(single[0].points.len(), 4);
        // Every crossing point is used exactly once over the whole output.
        let rows = ["#.#.#", ".#.#.", "#.#.#", "..#.."];
        let mut seen = std::collections::HashSet::new();
        for c in contours(5, 4, grid(&rows)) {
            for p in c.points {
                assert!(seen.insert((p.x.to_bits(), p.y.to_bits())), "{p}");
            }
        }
    }
}
