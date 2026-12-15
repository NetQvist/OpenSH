//! The sea's height scale by position (`documentation/simulation/sensors.md`, "Weather",
//! Sea by position).
//!
//! The whole scene has one wave field: the sea of the wind at the player's boat. Where the
//! weather's fronts give another sea wind, the waves are that field scaled in height by
//! the ratio of the two seas' significant heights. The ratio is known exactly at the
//! corners of a square world lattice of [`SPACING_M`] cells and blended bilinearly between
//! them; the simulation (hulls riding the waves) and the renderer (the drawn sea) read the
//! same lattice, so a ship rides the water drawn round it. The lattice is anchored to the
//! world, never to the camera or the render origin.

use glam::DVec2;

/// Side of one lattice cell (m). *Our choice*: the fronts vary over 60 km cells, so a
/// bilinear blend over 5 km is within a percent of the exact ratio.
pub const SPACING_M: f64 = 5_000.0;
/// Lattice corners per side of a [`SeaScale`] grid: 55 km across, ±27 km round its centre
/// (past the sea drawn and past the range in which hulls ride the waves).
pub const SIDE: usize = 12;

/// A block of [`SIDE`] × [`SIDE`] lattice values round a centre. The default is uniform
/// (1 everywhere: one sea for the whole scene).
#[derive(Debug, Clone, PartialEq)]
pub struct SeaScale {
    /// Lattice index (x, z) of the block's first corner.
    corner: [i64; 2],
    /// Row-major (z rows of x), [`SIDE`]².
    values: [f32; SIDE * SIDE],
}

impl Default for SeaScale {
    fn default() -> Self {
        Self {
            corner: [0, 0],
            values: [1.0; SIDE * SIDE],
        }
    }
}

/// The lattice index of the cell holding `p` (m).
fn cell_of(p: DVec2) -> [i64; 2] {
    let q = p / SPACING_M;
    [q.x.floor() as i64, q.y.floor() as i64]
}

/// The world position of lattice corner (`i`, `j`).
fn corner_position(i: i64, j: i64) -> DVec2 {
    DVec2::new(i as f64, j as f64) * SPACING_M
}

/// The value at `p` blended bilinearly from `f` at the four lattice corners round it
/// (exact: no grid needed; [`SeaScale::at`] gives the same inside its block).
pub fn interpolate(p: DVec2, f: impl Fn(DVec2) -> f64) -> f64 {
    let [i, j] = cell_of(p);
    let t = p / SPACING_M - DVec2::new(i as f64, j as f64);
    let v = |di: i64, dj: i64| f(corner_position(i + di, j + dj));
    let a = v(0, 0) + (v(1, 0) - v(0, 0)) * t.x;
    let b = v(0, 1) + (v(1, 1) - v(0, 1)) * t.x;
    a + (b - a) * t.y
}

impl SeaScale {
    /// The block centred on the cell holding `centre` (m), `f` at every corner.
    pub fn around(centre: DVec2, f: impl Fn(DVec2) -> f64) -> Self {
        let [ci, cj] = cell_of(centre);
        let half = (SIDE / 2) as i64 - 1;
        let corner = [ci - half, cj - half];
        let mut values = [1.0; SIDE * SIDE];
        for (k, v) in values.iter_mut().enumerate() {
            let (i, j) = ((k % SIDE) as i64, (k / SIDE) as i64);
            *v = f(corner_position(corner[0] + i, corner[1] + j)) as f32;
        }
        Self { corner, values }
    }

    /// True if every value is 1 (one sea everywhere).
    #[expect(
        clippy::float_cmp,
        reason = "exactly the neutral value, as read or defaulted"
    )]
    pub fn is_uniform(&self) -> bool {
        self.values.iter().all(|&v| v == 1.0)
    }

    /// The values, row-major (rows along z of [`SIDE`] values along x).
    pub fn values(&self) -> &[f32; SIDE * SIDE] {
        &self.values
    }

    /// Position of world `p` in the block's lattice units (0 at the first corner, `SIDE −
    /// 1` at the last), computed in `f64` (the renderer hands the camera's to the shader).
    pub fn lattice_position(&self, p: DVec2) -> DVec2 {
        p / SPACING_M - DVec2::new(self.corner[0] as f64, self.corner[1] as f64)
    }

    /// The scale at world `p`: bilinear between the block's corners, the edge's value
    /// beyond it.
    pub fn at(&self, p: DVec2) -> f64 {
        let top = (SIDE - 1) as f64;
        let q = self
            .lattice_position(p)
            .clamp(DVec2::ZERO, DVec2::splat(top));
        let (i, j) = (
            (q.x.floor() as usize).min(SIDE - 2),
            (q.y.floor() as usize).min(SIDE - 2),
        );
        let t = q - DVec2::new(i as f64, j as f64);
        let v = |di: usize, dj: usize| f64::from(self.values[(j + dj) * SIDE + i + di]);
        let a = v(0, 0) + (v(1, 0) - v(0, 0)) * t.x;
        let b = v(0, 1) + (v(1, 1) - v(0, 1)) * t.x;
        a + (b - a) * t.y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(p: DVec2) -> f64 {
        1.0 + 0.3 * (p.x / 40_000.0).sin() * (p.y / 25_000.0).cos()
    }

    #[test]
    fn the_block_matches_the_exact_blend_inside_and_holds_its_edge_beyond() {
        let centre = DVec2::new(123_456.0, -98_765.0);
        let s = SeaScale::around(centre, field);
        for k in 0..50 {
            let p = centre + DVec2::new(k as f64 * 997.0 - 24_000.0, 20_000.0 - k as f64 * 811.0);
            let exact = interpolate(p, field);
            assert!((s.at(p) - exact).abs() < 1e-6, "{p} {} {exact}", s.at(p));
        }
        // Far outside: the edge value, still finite.
        assert!(s.at(centre + DVec2::splat(1.0e6)).is_finite());
        assert!(SeaScale::default().is_uniform());
        assert_eq!(SeaScale::default().at(centre), 1.0);
    }

    #[test]
    fn the_lattice_is_anchored_to_the_world() {
        // Two blocks round different centres agree where they overlap.
        let a = SeaScale::around(DVec2::new(0.0, 0.0), field);
        let b = SeaScale::around(DVec2::new(9_000.0, -7_000.0), field);
        let p = DVec2::new(4_321.0, -1_234.0);
        assert!((a.at(p) - b.at(p)).abs() < 1e-6);
    }
}
