//! Keeping a moving eye inside a room: the room's triangles in a uniform grid, a sphere
//! that may not come closer to any of them than its radius, sliding along what it meets
//! (`documentation/rendering/interiors.md`, "Free camera"). The data gives the interior
//! free cameras no collision of their own in stock; OpenSH's choice.

use glam::Vec3;
use opensh_core::bounds::Aabb;

use super::Interior;

/// Grid cell edge in metres (a room is a few metres across: some thousand cells).
const CELL: f32 = 0.5;
/// Longest step tested at once, as a share of the radius (no passing through a thin wall).
const STEP_SHARE: f32 = 0.5;

/// The triangles of a room at rest, for keeping an eye inside it.
#[derive(Debug, Clone, Default)]
pub struct RoomCollider {
    triangles: Vec<[Vec3; 3]>,
    /// Lowest corner of the grid.
    min: Vec3,
    /// Highest corner of the room's triangles.
    max: Vec3,
    dims: [usize; 3],
    /// Start of each cell's run in `items` (CSR; one more entry than cells).
    starts: Vec<u32>,
    /// Triangle indices, cell by cell.
    items: Vec<u32>,
}

impl RoomCollider {
    /// The collider of a room: every drawn part at rest except the glows that turn to the
    /// eye ([`Interior::billboards`]).
    pub fn of(room: &Interior) -> RoomCollider {
        let mut triangles = Vec::new();
        for (i, part) in room.model.parts.iter().enumerate() {
            if room.billboards.contains(&i) {
                continue;
            }
            let m = &part.mesh;
            for t in m.indices.chunks_exact(3) {
                let v = |k: usize| {
                    m.positions
                        .get(t[k] as usize)
                        .map(|&p| part.transform.transform_point3(p))
                };
                if let (Some(a), Some(b), Some(c)) = (v(0), v(1), v(2)) {
                    triangles.push([a, b, c]);
                }
            }
        }
        RoomCollider::new(triangles)
    }

    /// A collider over these triangles.
    pub fn new(triangles: Vec<[Vec3; 3]>) -> RoomCollider {
        let (min, max) = triangles.iter().flatten().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(lo, hi), &p| (lo.min(p), hi.max(p)),
        );
        if triangles.is_empty() || !(min.is_finite() && max.is_finite()) {
            return RoomCollider::default();
        }
        let size = ((max - min) / CELL).floor();
        let dims = [
            size.x as usize + 1,
            size.y as usize + 1,
            size.z as usize + 1,
        ];
        let mut c = RoomCollider {
            triangles,
            min,
            max,
            dims,
            starts: Vec::new(),
            items: Vec::new(),
        };
        let cells = dims[0] * dims[1] * dims[2];
        let mut counts = vec![0u32; cells + 1];
        for t in &c.triangles {
            c.for_cells(tri_min(t), tri_max(t), |i| counts[i] += 1);
        }
        let mut acc = 0u32;
        for n in &mut counts {
            let here = *n;
            *n = acc;
            acc += here;
        }
        let mut fill = counts.clone();
        let mut items = vec![0u32; acc as usize];
        for (ti, t) in c.triangles.iter().enumerate() {
            c.for_cells(tri_min(t), tri_max(t), |i| {
                items[fill[i] as usize] = ti as u32;
                fill[i] += 1;
            });
        }
        c.starts = counts;
        c.items = items;
        c
    }

    /// Number of triangles.
    pub fn len(&self) -> usize {
        self.triangles.len()
    }

    /// Whether there is nothing to collide with.
    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// The box of the room's triangles.
    pub fn bounds(&self) -> Aabb {
        Aabb {
            min: self.min,
            max: self.max,
        }
    }

    /// The distance from `p` to the nearest triangle, or `radius` when none is closer.
    pub fn clearance(&self, p: Vec3, radius: f32) -> f32 {
        let mut best = radius;
        let r = Vec3::splat(radius);
        self.for_cells(p - r, p + r, |cell| {
            let (a, b) = (self.starts[cell] as usize, self.starts[cell + 1] as usize);
            for &ti in &self.items[a..b] {
                let d = closest_on_triangle(p, &self.triangles[ti as usize]).distance(p);
                best = best.min(d);
            }
        });
        best
    }

    /// Moves a sphere of `radius` from `from` towards `to`: in steps of at most half the
    /// radius, each step whole if the sphere stays clear of the triangles, else along each
    /// axis alone (sliding along a wall), else not at all. A sphere that starts too close
    /// may still move where it gets no closer. The result stays inside the room's box.
    pub fn slide(&self, from: Vec3, to: Vec3, radius: f32) -> Vec3 {
        if self.is_empty() || !(from.is_finite() && to.is_finite()) || radius <= 0.0 {
            return if to.is_finite() { to } else { from };
        }
        let delta = to - from;
        let steps = (delta.length() / (radius * STEP_SHARE)).ceil().max(1.0) as usize;
        let step = delta / steps as f32;
        let mut at = from;
        let ok = |from: Vec3, p: Vec3| {
            let there = self.clearance(p, radius);
            there >= radius || there >= self.clearance(from, radius)
        };
        for _ in 0..steps {
            let whole = at + step;
            if ok(at, whole) {
                at = whole;
                continue;
            }
            let mut moved = false;
            for axis in [Vec3::X, Vec3::Z, Vec3::Y] {
                let p = at + step * axis;
                if step.dot(axis) != 0.0 && ok(at, p) {
                    at = p;
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
        at.clamp(self.min, self.max)
    }

    /// Calls `f` with every grid cell the box `lo`..`hi` touches.
    fn for_cells(&self, lo: Vec3, hi: Vec3, mut f: impl FnMut(usize)) {
        if self.dims[0] == 0 {
            return;
        }
        let cell = |p: Vec3| {
            let c = ((p - self.min) / CELL).floor();
            [
                (c.x.max(0.0) as usize).min(self.dims[0] - 1),
                (c.y.max(0.0) as usize).min(self.dims[1] - 1),
                (c.z.max(0.0) as usize).min(self.dims[2] - 1),
            ]
        };
        if hi.cmplt(self.min).any() || lo.cmpgt(self.max).any() {
            return;
        }
        let (a, b) = (cell(lo), cell(hi));
        for z in a[2]..=b[2] {
            for y in a[1]..=b[1] {
                for x in a[0]..=b[0] {
                    f((z * self.dims[1] + y) * self.dims[0] + x);
                }
            }
        }
    }
}

fn tri_min(t: &[Vec3; 3]) -> Vec3 {
    t[0].min(t[1]).min(t[2])
}

fn tri_max(t: &[Vec3; 3]) -> Vec3 {
    t[0].max(t[1]).max(t[2])
}

/// The point of triangle `t` nearest to `p` (Ericson, Real-Time Collision Detection 5.1.5).
fn closest_on_triangle(p: Vec3, t: &[Vec3; 3]) -> Vec3 {
    let [a, b, c] = *t;
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = va + vb + vc;
    if denom.abs() < f32::EPSILON {
        return a;
    }
    a + ab * (vb / denom) + ac * (vc / denom)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A closed box room from -1 to 1 on every axis (two triangles per side).
    fn box_room() -> RoomCollider {
        let mut tris = Vec::new();
        for axis in 0..3 {
            for side in [-1.0f32, 1.0] {
                let corner = |u: f32, v: f32| {
                    let mut p = [0.0f32; 3];
                    p[axis] = side;
                    p[(axis + 1) % 3] = u;
                    p[(axis + 2) % 3] = v;
                    Vec3::from(p)
                };
                let (a, b, c, d) = (
                    corner(-1.0, -1.0),
                    corner(1.0, -1.0),
                    corner(1.0, 1.0),
                    corner(-1.0, 1.0),
                );
                tris.push([a, b, c]);
                tris.push([a, c, d]);
            }
        }
        RoomCollider::new(tris)
    }

    #[test]
    fn the_eye_stays_inside_and_slides_along_walls() {
        let room = box_room();
        assert_eq!(room.len(), 12);
        // Free inside.
        let p = room.slide(Vec3::ZERO, Vec3::new(0.3, 0.0, 0.0), 0.2);
        assert!((p - Vec3::new(0.3, 0.0, 0.0)).length() < 1e-5);
        // Stopped short of the +X wall.
        let p = room.slide(Vec3::ZERO, Vec3::new(5.0, 0.0, 0.0), 0.2);
        assert!(p.x <= 0.8 + 1e-4 && p.x > 0.6, "{p}");
        // Diagonally into the wall: slides along it in Z.
        let p = room.slide(Vec3::new(0.7, 0.0, 0.0), Vec3::new(1.2, 0.0, 0.5), 0.2);
        assert!(p.x <= 0.8 + 1e-4 && (p.z - 0.5).abs() < 1e-4, "{p}");
        assert!((room.clearance(Vec3::ZERO, 2.0) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn nearest_point_of_a_triangle() {
        let t = [Vec3::ZERO, Vec3::X, Vec3::Y];
        let inside = closest_on_triangle(Vec3::new(0.2, 0.2, 1.0), &t);
        assert!((inside - Vec3::new(0.2, 0.2, 0.0)).length() < 1e-6);
        assert_eq!(
            closest_on_triangle(Vec3::new(-1.0, -1.0, 0.0), &t),
            Vec3::ZERO
        );
        let e = closest_on_triangle(Vec3::new(1.0, 1.0, 0.0), &t);
        assert!((e - Vec3::new(0.5, 0.5, 0.0)).length() < 1e-6);
    }
}
