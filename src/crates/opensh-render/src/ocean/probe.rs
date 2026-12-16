use super::*;

/// The wave displacement of the last [`OceanFrame`], kept on the CPU to find the height of
/// the sea surface above a point (the camera: above or under water).
#[derive(Debug, Clone, Default)]
pub(crate) struct HeightProbe {
    /// Per cascade: patch size, cells per side, `(Dx, h, Dz)` per cell.
    pub(super) cascades: Vec<(f64, usize, Vec<[f32; 3]>)>,
}

impl HeightProbe {
    /// Copies the displacement of `frame`'s cascades (reusing the buffers).
    pub(crate) fn update(&mut self, frame: &OceanFrame<'_>) {
        self.cascades
            .resize_with(frame.cascades.len(), Default::default);
        for (dst, c) in self.cascades.iter_mut().zip(&frame.cascades) {
            dst.0 = c.patch_size;
            dst.1 = c.resolution as usize;
            dst.2.clear();
            dst.2
                .extend(c.displacement.iter().map(|d| [d[0], d[1], d[2]]));
        }
    }

    /// Displacement `(Dx, h, Dz)` of the surface point whose undisplaced reference point is
    /// world `(x, z)` (metres, relative to the frame's origin is fine: patches tile).
    pub(crate) fn displacement(&self, world: DVec2) -> [f32; 3] {
        let mut d = [0.0f32; 3];
        for (patch, n, grid) in &self.cascades {
            let cell = patch / *n as f64;
            let s = sample_periodic3(grid, *n, world.x / cell, world.y / cell);
            for i in 0..3 {
                d[i] += s[i];
            }
        }
        d
    }

    /// Height of the displaced surface above the mean sea level at world `(x, z)`: finds the
    /// reference point whose horizontal displacement lands on `(x, z)` by fixed-point
    /// iteration (the choppy waves move points sideways by less than their spacing).
    pub(crate) fn height_at(&self, world: DVec2) -> f32 {
        if self.cascades.is_empty() {
            return 0.0;
        }
        solve_height(world, |p| self.displacement(p))
    }

    /// [`Self::height_at`] of the surface blended from `a` towards `b` by `w` (the
    /// displacements blended at each sample: the same as a probe of blended grids, up to
    /// rounding).
    pub(crate) fn height_at_mix(a: &Self, b: &Self, w: f32, world: DVec2) -> f32 {
        if a.cascades.is_empty() {
            return b.height_at(world);
        }
        solve_height(world, |p| {
            let (x, y) = (a.displacement(p), b.displacement(p));
            std::array::from_fn(|i| x[i] + (y[i] - x[i]) * w)
        })
    }
}

/// The height of the displaced surface over `world`, by fixed-point iteration on the
/// reference point (`displacement` gives `(Dx, h, Dz)` at a reference point).
fn solve_height(world: DVec2, displacement: impl Fn(DVec2) -> [f32; 3]) -> f32 {
    let mut reference = world;
    for _ in 0..4 {
        let d = displacement(reference);
        reference = world - DVec2::new(f64::from(d[0]), f64::from(d[2]));
    }
    displacement(reference)[1]
}

/// Bilinear sample of a periodic row-major `n²` grid of 3-vectors at cell coordinates.
fn sample_periodic3(grid: &[[f32; 3]], n: usize, x: f64, z: f64) -> [f32; 3] {
    if grid.len() < n * n || n == 0 {
        return [0.0; 3];
    }
    let (x0, z0) = (x.floor(), z.floor());
    let (fx, fz) = ((x - x0) as f32, (z - z0) as f32);
    let wrap = |v: f64| (v as i64).rem_euclid(n as i64) as usize;
    let (x0, z0) = (wrap(x0), wrap(z0));
    let (x1, z1) = ((x0 + 1) % n, (z0 + 1) % n);
    let at = |x: usize, z: usize| grid[z * n + x];
    let (a, b, c, d) = (at(x0, z0), at(x1, z0), at(x0, z1), at(x1, z1));
    std::array::from_fn(|i| {
        let top = a[i] + (b[i] - a[i]) * fx;
        let bottom = c[i] + (d[i] - c[i]) * fx;
        top + (bottom - top) * fz
    })
}
