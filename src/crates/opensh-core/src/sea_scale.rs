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

/// Step between two wave-length levels, as a power of two: levels at 2^(k/4). *Our
/// choice*: neighbouring levels about 19 % apart, so the cross-fade between two of them
/// is gentle and short.
pub const LEVEL_STEP_LOG2: f64 = 0.25;
/// The lowest and highest level index `k` (lengths 2^(k/4): 1/4 to 4 times the field's).
/// *Our choice*: beyond them the lengths stay at the end level and only the height scales.
pub const LEVEL_RANGE: (i32, i32) = (-8, 8);
/// The part of the step between two levels over which they are cross-faded (a smoothstep
/// from the first to the second number); nearer a level than that, only that level is
/// drawn (one sample, and the field's own sea, unchanged, for scales within about ±4 % of
/// 1). *Our choice*.
pub const LEVEL_BLEND: (f64, f64) = (0.25, 0.75);

/// The length of level `k`: 2^(k × [`LEVEL_STEP_LOG2`]).
pub fn level_length(k: i32) -> f64 {
    (f64::from(k) * LEVEL_STEP_LOG2).exp2()
}

/// The sea of scale `scale` as the field drawn at two wave-length levels
/// (`documentation/rendering/ocean.md`, "Sea by position"): a fully developed sea of
/// another wind is, to a good approximation, the field scaled uniformly in height and
/// length (Pierson–Moskowitz: the significant height and the peak wave length both go
/// with the wind speed squared), so where the scale is `s` the waves are about `s` times
/// longer as well as higher. The lengths are quantised to the levels 2^(k/4) (`k` in
/// [`LEVEL_RANGE`]); the two levels round `s` are cross-faded ([`LEVEL_BLEND`]).
///
/// Contract: returns `[(length, amplitude); 2]`. The surface at world `p` (x, z; metres,
/// the world's own origin, never the camera's) is
/// `Σ amplitude_i × D(p / length_i)`, where `D` is the field's displacement `(Dx, h, Dz)`
/// at the same time (the field's own clock: the phase speed is then off by √length, a
/// simplification); its slopes and the Jacobian's derivative terms are
/// `Σ (amplitude_i / length_i) × ∇D(p / length_i)`, slope variances `(amplitude_i /
/// length_i)²` times the field's at the level. The two fields are treated as independent,
/// so the amplitudes are normalised to keep the RMS height `s` times the field's:
/// `amplitude_i = s × w_i × length_i / √((w_0 length_0)² + (w_1 length_1)²)` for the
/// cross-fade weights `w_i`. Entry 0 has the larger weight; entry 1's amplitude is 0 where
/// one level is drawn alone (skip its sample). At `s = 1` the result is exactly `[(1, 1),
/// (2^(1/4), 0)]`: the field as it is. `s ≤ 0` or not finite: amplitude 0 (a flat sea for
/// `s ≤ 0`; NaN as 1).
pub fn length_levels(scale: f64) -> [(f64, f64); 2] {
    let s = if scale.is_nan() { 1.0 } else { scale };
    if s <= 0.0 {
        return [(1.0, 0.0), (level_length(1), 0.0)];
    }
    let (lo, hi) = (f64::from(LEVEL_RANGE.0), f64::from(LEVEL_RANGE.1));
    let x = (s.log2() / LEVEL_STEP_LOG2).clamp(lo, hi);
    let k0 = x.floor().min(hi - 1.0);
    let t = x - k0;
    let (a, b) = LEVEL_BLEND;
    let u = ((t - a) / (b - a)).clamp(0.0, 1.0);
    let w1 = u * u * (3.0 - 2.0 * u);
    let (l0, l1) = (level_length(k0 as i32), level_length(k0 as i32 + 1));
    if w1 <= 0.0 {
        return [(l0, s), (l1, 0.0)];
    }
    if w1 >= 1.0 {
        return [(l1, s), (l0, 0.0)];
    }
    let w0 = 1.0 - w1;
    let n = ((w0 * l0).powi(2) + (w1 * l1).powi(2)).sqrt();
    let (e0, e1) = ((l0, s * w0 * l0 / n), (l1, s * w1 * l1 / n));
    if w0 >= w1 { [e0, e1] } else { [e1, e0] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_levels_keep_the_field_at_one_and_scale_lengths_with_the_sea() {
        // Scale 1: the field as it is, exactly.
        assert_eq!(length_levels(1.0), [(1.0, 1.0), (level_length(1), 0.0)]);
        // Within the dead zone round a level: that level alone, the height scaled.
        let [(l, a), (_, b)] = length_levels(1.03);
        assert_eq!((l, a, b), (1.0, 1.03, 0.0));
        // Exactly on another level: that level alone.
        let [(l, a), (_, b)] = length_levels(2.0);
        assert!(
            (l - 2.0).abs() < 1e-12 && a == 2.0 && b == 0.0,
            "{l} {a} {b}"
        );
        // Between levels: both, the lengths bracketing the scale, RMS height kept.
        for s in [0.3, 0.55, 0.9, 1.1, 1.3, 1.7, 2.6, 3.3] {
            let [(l0, a0), (l1, a1)] = length_levels(s);
            let (lo, hi) = (l0.min(l1), l0.max(l1));
            assert!(lo <= s * 1.0001 && hi >= s * 0.9999, "{s}: {l0} {l1}");
            assert!(a0 >= a1, "{s}: the first entry carries the larger weight");
            if a1 > 0.0 {
                // a_i = s w_i L_i / n with w0 + w1 = 1: recover the weights and check the RMS.
                let (w0, w1) = (a0 / l0, a1 / l1);
                let n = s / (w0 + w1);
                let rms = (a0 * a0 + a1 * a1).sqrt();
                assert!((rms - s).abs() < 1e-9 * s.max(1.0), "{s}: rms {rms}, n {n}");
            } else {
                assert!((a0 - s).abs() < 1e-12);
            }
        }
        // Continuous in the scale, through the level changes.
        let height = |s: f64| {
            let [(l0, a0), (l1, a1)] = length_levels(s);
            (a0 + a1, a0 * l0 + a1 * l1)
        };
        let mut s = 0.2;
        while s < 5.0 {
            let (h0, m0) = height(s);
            let (h1, m1) = height(s * 1.001);
            assert!(
                (h1 - h0).abs() < 0.02 * h0 && (m1 - m0).abs() < 0.02 * m0,
                "{s}"
            );
            s *= 1.001;
        }
        // Beyond the range only the height scales.
        let [(l, a), (_, b)] = length_levels(100.0);
        assert_eq!((l, a, b), (level_length(LEVEL_RANGE.1), 100.0, 0.0));
        assert_eq!(length_levels(0.0)[0].1, 0.0);
        assert_eq!(length_levels(f64::NAN), length_levels(1.0));
    }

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
