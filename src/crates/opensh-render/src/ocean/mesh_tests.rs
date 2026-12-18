//! CPU mirror of the ocean mesh (`shaders/ocean.wgsl`, `vs_main`): the camera-centred
//! polar grid, each vertex reading the cascades' mips at the level of its spacing, and the
//! surface the rasteriser draws between the vertices. Checks that the sea drawn at a fixed
//! world point does not depend on where the camera stands beyond the level of detail
//! (`documentation/rendering/ocean/grids.md`, "Geometry").

use super::*;

/// One cascade's displacement grid and its mips (level 0 first).
struct Mips {
    patch: f64,
    n: usize,
    levels: Vec<Vec<[f32; 4]>>,
}

impl Mips {
    fn new(c: &opensh_ocean::CascadeGrids) -> Self {
        let mut prepared = PreparedCascade::default();
        prepared.prepare(&OceanCascade {
            patch_size: c.patch_size,
            resolution: c.resolution as u32,
            displacement: &c.displacement,
            derivatives: &c.derivatives,
        });
        let mut levels = vec![c.displacement.clone()];
        levels.extend(prepared.displacement_mips);
        Self {
            patch: c.patch_size,
            n: c.resolution,
            levels,
        }
    }

    /// Bilinear, wrapping sample of level `l` at world `(x, z)`, texel centres as the GPU
    /// places them (`cascade_offset`'s half texel: level 0's texel `i` sits at `i·cell`).
    fn level(&self, l: usize, x: f64, z: f64) -> [f64; 3] {
        let m = self.n >> l;
        let coord = |v: f64| (v / self.patch + 0.5 / self.n as f64) * m as f64 - 0.5;
        let (u, v) = (coord(x), coord(z));
        let (u0, v0) = (u.floor(), v.floor());
        let (fu, fv) = (u - u0, v - v0);
        let wrap = |i: f64| (i as i64).rem_euclid(m as i64) as usize;
        let (a, b) = (wrap(u0), wrap(u0 + 1.0));
        let (c, d) = (wrap(v0), wrap(v0 + 1.0));
        let g = &self.levels[l];
        let at = |x: usize, z: usize, k: usize| f64::from(g[z * m + x][k]);
        std::array::from_fn(|k| {
            let top = at(a, c, k) + (at(b, c, k) - at(a, c, k)) * fu;
            let bottom = at(a, d, k) + (at(b, d, k) - at(a, d, k)) * fu;
            top + (bottom - top) * fv
        })
    }

    /// Trilinear sample at mip level `lod`.
    fn sample(&self, lod: f64, x: f64, z: f64) -> [f64; 3] {
        let top = (self.levels.len() - 1) as f64;
        let l = lod.clamp(0.0, top);
        let i = l.floor() as usize;
        let j = (i + 1).min(self.levels.len() - 1);
        let (a, b) = (self.level(i, x, z), self.level(j, x, z));
        let w = l - i as f64;
        std::array::from_fn(|k| a[k] + (b[k] - a[k]) * w)
    }
}

/// The mesh as the vertex shader displaces it.
struct Mesh {
    cascades: Vec<Mips>,
    segments: usize,
    radii: Vec<f64>,
    /// Mip bias of the vertices' reads (`ocean.wgsl`, `VERTEX_LOD_BIAS`).
    bias: f64,
}

impl Mesh {
    fn new(grids: &opensh_ocean::FieldGrids, segments: u32, bias: f64) -> Self {
        let (v, _) = polar_grid(segments, 100_000.0);
        let a = segments as usize;
        let radii = (0..(v.len() - 1) / a)
            .map(|i| {
                let p = v[1 + i * a];
                f64::from(p[0]).hypot(f64::from(p[1]))
            })
            .collect();
        Self {
            cascades: grids.cascades.iter().map(Mips::new).collect(),
            segments: a,
            radii,
            bias,
        }
    }

    /// Grid point of ring `i` (−1: the centre), segment `j`, relative to the camera.
    fn grid(&self, i: isize, j: usize) -> (f64, f64) {
        if i < 0 {
            return (0.0, 0.0);
        }
        let step = std::f64::consts::TAU / self.segments as f64;
        let a = (j % self.segments) as f64 * step;
        // (The mesh's f32 vertices: the same points up to rounding.)
        let r = self.radii[i as usize];
        (r * a.cos(), r * a.sin())
    }

    /// The displacement a vertex at camera-relative grid point `g` gets with the camera at
    /// world `cam` (`vs_main`).
    fn vertex(&self, cam: (f64, f64), g: (f64, f64)) -> [f64; 3] {
        let spacing =
            (g.0.hypot(g.1) * 3.0 * std::f64::consts::TAU / self.segments as f64).max(1e-3);
        let mut d = [0.0; 3];
        for c in &self.cascades {
            let lod = (spacing / c.patch * c.n as f64).log2() + self.bias;
            let s = c.sample(lod.max(0.0), cam.0 + g.0, cam.1 + g.1);
            for (d, s) in d.iter_mut().zip(s) {
                *d += s;
            }
        }
        d
    }

    /// The displacement interpolated across the grid's triangle round camera-relative
    /// reference point `rel`.
    fn interpolated(&self, cam: (f64, f64), rel: (f64, f64)) -> [f64; 3] {
        let r = rel.0.hypot(rel.1);
        let step = std::f64::consts::TAU / self.segments as f64;
        let theta = rel.1.atan2(rel.0).rem_euclid(std::f64::consts::TAU);
        let j = ((theta / step).floor() as usize).min(self.segments - 1);
        let i = self.radii.partition_point(|&x| x <= r) as isize - 1;
        let tri: [(isize, usize); 3] = if i < 0 {
            [(-1, 0), (0, j + 1), (0, j)]
        } else {
            // Quad (p, q, r, s) = (i, j), (i, j+1), (i+1, j), (i+1, j+1): triangles
            // (p, q, r) and (q, s, r), as `polar_grid` builds them.
            let (p, q, rr, s) = ((i, j), (i, j + 1), (i + 1, j), (i + 1, j + 1));
            let bary = |t: [(isize, usize); 3]| {
                let [a, b, c] = t.map(|(i, j)| self.grid(i, j));
                let det = (b.1 - c.1) * (a.0 - c.0) + (c.0 - b.0) * (a.1 - c.1);
                let l1 = ((b.1 - c.1) * (rel.0 - c.0) + (c.0 - b.0) * (rel.1 - c.1)) / det;
                let l2 = ((c.1 - a.1) * (rel.0 - c.0) + (a.0 - c.0) * (rel.1 - c.1)) / det;
                [l1, l2, 1.0 - l1 - l2]
            };
            let first = [p, q, rr];
            if bary(first).iter().all(|&w| w >= -1e-9) {
                first
            } else {
                [q, s, rr]
            }
        };
        let [a, b, c] = tri.map(|(i, j)| self.grid(i, j));
        let det = (b.1 - c.1) * (a.0 - c.0) + (c.0 - b.0) * (a.1 - c.1);
        let l1 = ((b.1 - c.1) * (rel.0 - c.0) + (c.0 - b.0) * (rel.1 - c.1)) / det;
        let l2 = ((c.1 - a.1) * (rel.0 - c.0) + (a.0 - c.0) * (rel.1 - c.1)) / det;
        let w = [l1, l2, 1.0 - l1 - l2];
        let ds = tri.map(|(i, j)| self.vertex(cam, self.grid(i, j)));
        std::array::from_fn(|k| w[0] * ds[0][k] + w[1] * ds[1][k] + w[2] * ds[2][k])
    }

    /// Height of the drawn surface above world point `p` with the camera at world `cam`:
    /// the reference point whose interpolated horizontal displacement lands on `p`.
    fn drawn(&self, cam: (f64, f64), p: (f64, f64)) -> f64 {
        let mut rel = (p.0 - cam.0, p.1 - cam.1);
        let mut d = [0.0; 3];
        for _ in 0..8 {
            d = self.interpolated(cam, rel);
            rel = (p.0 - cam.0 - d[0], p.1 - cam.1 - d[2]);
        }
        d[1]
    }
}

fn sea(wind: f64) -> opensh_ocean::FieldGrids {
    let s = opensh_ocean::SeaState::wind(wind, DVec2::new(0.8, -0.6));
    let field = opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(s), 3).expect("field");
    field.evaluate(40.0, 4)
}

/// Spread (max − min, m) of the height drawn at world points `d` metres from the camera as
/// the camera walks round them on that circle (the level of detail stays the same), and the
/// height's standard deviation over the points (the scale of the waves drawn there).
fn swim(mesh: &Mesh, d: f64) -> (f64, f64) {
    let points = [
        (1234.5, -567.25),
        (-81.3, 402.9),
        (17.0, 9.0),
        (-640.0, -1203.7),
    ];
    let (mut spread, mut heights) = (0.0f64, Vec::new());
    for p in points {
        let hs: Vec<f64> = (0..48)
            .map(|k| {
                let a = k as f64 * std::f64::consts::TAU / 48.0 + 0.3;
                mesh.drawn((p.0 + d * a.cos(), p.1 + d * a.sin()), p)
            })
            .collect();
        let lo = hs.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = hs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        spread = spread.max(hi - lo);
        heights.extend(hs);
    }
    let mean = heights.iter().sum::<f64>() / heights.len() as f64;
    let var = heights.iter().map(|h| (h - mean).powi(2)).sum::<f64>() / heights.len() as f64;
    (spread, var.sqrt())
}

/// The vertices' mip bias over their spacing (`ocean.wgsl`, `vs_main`: `+ 0.5`).
const VERTEX_LOD_BIAS: f64 = 0.5;

#[test]
fn drawn_sea_at_a_world_point_hardly_moves_with_the_camera() {
    // A 10 m/s sea, the default 512 segments: walking the camera round a point at a fixed
    // distance (same level of detail) moves the height drawn there by a few centimetres,
    // about a tenth of the waves drawn there, and under a pixel at that distance
    // (measured 7 mm at 10 m, 14 mm at 30 m, 48 mm at 100 m, 45 mm at 300 m).
    let mesh = Mesh::new(&sea(10.0), 512, VERTEX_LOD_BIAS);
    for d in [10.0, 30.0, 100.0, 300.0] {
        let (spread, sd) = swim(&mesh, d);
        assert!(
            spread < 0.15 * sd && spread < 0.06,
            "{d} m: swim {spread} m, waves {sd} m"
        );
    }
}

#[test]
fn shading_reads_the_same_texel_for_a_world_point_from_any_camera() {
    // `cascade_uv` in the fragment shader: camera-relative reference point (f32) over the
    // patch plus the camera's reduced offset. A world point keeps its texture coordinate
    // (mod 1) wherever the camera is, near the origin or 2,500 km from it.
    let (patch, n) = (37.5f64, 256u32);
    let world = DVec2::new(2_500_123.375, -700_456.625);
    let uv = |camera: DVec2| {
        let [ox, oz] = cascade_offset(camera, patch, n);
        let rel = (world - camera).as_vec2();
        let u = rel / patch as f32 + glam::Vec2::new(ox, oz);
        u - u.floor()
    };
    let want = uv(world);
    for c in [
        DVec2::new(10.0, -3.0),
        DVec2::new(250.5, 80.25),
        DVec2::new(-1500.0, 900.0),
    ] {
        let got = uv(world + c);
        let d = got - want;
        let d = d - d.round();
        assert!(d.length() * (patch as f32) < 1e-3, "{c}: {got} vs {want}");
    }
}
