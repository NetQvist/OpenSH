use super::*;

/// The data's whitecap foam constants (`EnvSim.SeaFoam`; `notes/formats/env.md`,
/// "`SeaFoam`") as the ocean shader reads them, with the set's wind for whitecaps. The
/// default leaves the whitecaps as the wave folds alone make them (no slope gate, no foam
/// texture, no wind gate, foam that comes and goes with the folds at once).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WhitecapFoam {
    /// Foam builds with the wave face's slope angle between `angle_min` and `angle_max`.
    pub use_slope: bool,
    /// Slope angle (rad) below which no foam builds.
    pub angle_min: f32,
    /// Slope angle (rad) from which foam builds fully.
    pub angle_max: f32,
    /// Metres one tile of the foam frames covers on the sea (0: no foam texture).
    pub texture_scale: f32,
    /// Foam frames a second (0: the first frame stays).
    pub frame_rate: f32,
    /// Wind (m/s) up to which there are no whitecaps (0: the coverage table's own onset,
    /// [`super::WHITECAP_ONSET`]); above it they ramp in over
    /// [`super::WHITECAP_ONSET_RAMP`] ([`super::whitecap_coverage_above`]).
    pub onset: f32,
    /// Foam level gained a second where the waves fold (`SeaFoam.IncreaseSpeed`; 0 with
    /// `fall` 0: the foam follows the folds at once).
    pub rise: f32,
    /// Foam level lost a second after the fold has passed (`SeaFoam.DecreaseSpeed`).
    pub fall: f32,
}

impl Default for WhitecapFoam {
    fn default() -> Self {
        Self {
            use_slope: false,
            angle_min: 0.0,
            angle_max: 0.0,
            texture_scale: 0.0,
            frame_rate: 0.0,
            onset: 0.0,
            rise: 0.0,
            fall: 0.0,
        }
    }
}

impl WhitecapFoam {
    /// Clamped to usable values (non-finite numbers become 0; `angle_max >= angle_min`).
    pub fn sanitized(self) -> Self {
        let f = |v: f32, hi: f32| if v.is_finite() { v.clamp(0.0, hi) } else { 0.0 };
        let angle_min = f(self.angle_min, 1.5);
        Self {
            use_slope: self.use_slope,
            angle_min,
            angle_max: f(self.angle_max, 1.5).max(angle_min),
            texture_scale: f(self.texture_scale, 10_000.0),
            frame_rate: f(self.frame_rate, 120.0),
            onset: f(self.onset, 50.0),
            rise: f(self.rise, 1000.0),
            fall: f(self.fall, 1000.0),
        }
    }

    /// Whether the foam builds and fades over time ([`Self::rise`] or [`Self::fall`] set):
    /// the ocean pass keeps a foam history round the camera (`pass::ocean::foam_history`).
    pub fn lingers(self) -> bool {
        let s = self.sanitized();
        s.rise > 0.0 || s.fall > 0.0
    }

    /// The uniform rows: [0] x = slope gate on (1) or off, y = angle min, z = angle max,
    /// w = 1 / tile size (1/m, 0: no texture); [1] x = frame rate.
    pub(crate) fn uniform(self) -> [[f32; 4]; 2] {
        let s = self.sanitized();
        let inv = if s.texture_scale > 0.0 {
            1.0 / s.texture_scale
        } else {
            0.0
        };
        [
            [
                f32::from(u8::from(s.use_slope)),
                s.angle_min,
                s.angle_max,
                inv,
            ],
            [s.frame_rate, 0.0, 0.0, 0.0],
        ]
    }
}

/// Sample points per side for [`foam_threshold`].
const FOAM_SAMPLES: usize = 64;

/// Bilinear sample of a periodic row-major `n²` grid at cell coordinates `(x, z)`.
fn sample_periodic(grid: &[[f32; 4]], n: usize, x: f64, z: f64) -> [f32; 4] {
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

/// The Jacobian below which the fraction `coverage` of the surface lies, so that whitecaps
/// (foam where the Jacobian is lower) cover that fraction. The Jacobian is that of the
/// [`foam_cascades`] (whitecaps break on the larger waves, not on the shortest ripples).
/// Estimated from a fixed set of points over the largest patch (deterministic).
///
/// The ramp is [`FOAM_EDGE`] wide, narrowed to the Jacobian's standard deviation over the
/// samples: on a calm sea the Jacobian hardly varies, and a fixed ramp would spread foam
/// over most of the surface. Without coverage the threshold lies far below every sample.
#[cfg(test)]
pub(crate) fn foam_ramp(frame: &OceanFrame<'_>, coverage: f32) -> FoamRamp {
    if coverage <= 0.0 {
        return NO_FOAM;
    }
    foam_ramp_of(&foam_samples(frame), None, coverage, &mut Vec::new())
}

/// No whitecaps: a threshold far below every Jacobian.
const NO_FOAM: FoamRamp = FoamRamp {
    threshold: -1000.0,
    edge: FOAM_EDGE,
    axis: [1.0, 0.0],
};

/// The displacement derivatives `(∂Dx/∂z, ∂Dx/∂x, ∂Dz/∂z)` of the [`foam_cascades`],
/// summed, at [`foam_ramp`]'s fixed points (linear in the grids, so the samples of two
/// grid sets blend into those of the blended grids).
pub(crate) fn foam_samples(frame: &OceanFrame<'_>) -> Vec<[f32; 3]> {
    let Some(first) = frame.cascades.first() else {
        return Vec::new();
    };
    let k = FOAM_SAMPLES;
    let mut samples = Vec::with_capacity(k * k);
    for i in 0..k {
        for j in 0..k {
            // A lattice skewed by irrational steps, so it does not line up with the grids.
            let x = (i as f64 + 0.618_034 * j as f64 / k as f64) / k as f64 * first.patch_size;
            let z = (j as f64 + 0.414_214 * i as f64 / k as f64) / k as f64 * first.patch_size;
            let (mut dxz, mut dxx, mut dzz) = (0.0f32, 0.0f32, 0.0f32);
            for c in &frame.cascades[..foam_cascades(frame.cascades.len())] {
                let n = c.resolution as usize;
                let cell = c.patch_size / n as f64;
                let (cx, cz) = (x / cell, z / cell);
                // The shader reads the folds no finer than WHITECAP_TEXEL: a box of `b`
                // cells, as its mip level of that texel.
                let b = whitecap_box(cell);
                let w = 1.0 / (b * b) as f32;
                for (u, v) in (0..b * b).map(|i| (i % b, i / b)) {
                    let ox = u as f64 - 0.5 * (b - 1) as f64;
                    let oz = v as f64 - 0.5 * (b - 1) as f64;
                    dxz += w * sample_periodic(c.displacement, n, cx + ox, cz + oz)[3];
                    let g = sample_periodic(c.derivatives, n, cx + ox, cz + oz);
                    dxx += w * g[2];
                    dzz += w * g[3];
                }
            }
            samples.push([dxz, dxx, dzz]);
        }
    }
    samples
}

/// Finest texel (m) whitecaps read the folds at (`ocean.wgsl` `WHITECAP_TEXEL`): the folds
/// of the larger waves, which break, not of every short wave (read at full resolution,
/// whitecaps sat in rows on the crests of the 8–15 m waves).
pub(crate) const WHITECAP_TEXEL: f64 = 4.0;

/// Cells per side of the box [`foam_samples`] averages a cascade of cell size `cell` over:
/// its mip level whose texels are about [`WHITECAP_TEXEL`] (as the shader rounds it).
fn whitecap_box(cell: f64) -> usize {
    1 << ((WHITECAP_TEXEL / cell).log2().round().max(0.0) as u32)
}

/// [`foam_ramp`] from [`foam_samples`], blended towards `other`'s by its weight when given
/// (`scratch` holds the Jacobians).
pub(crate) fn foam_ramp_of(
    samples: &[[f32; 3]],
    other: Option<(&[[f32; 3]], f32)>,
    coverage: f32,
    scratch: &mut Vec<f32>,
) -> FoamRamp {
    if coverage <= 0.0 || samples.is_empty() {
        return NO_FOAM;
    }
    let jacobian = |[dxz, dxx, dzz]: [f32; 3]| (1.0 + dxx) * (1.0 + dzz) - dxz * dxz;
    // The axis: for one wave along (cos θ, sin θ), ∂Dx/∂x ∝ cos²θ, ∂Dz/∂z ∝ sin²θ and
    // ∂Dx/∂z ∝ cos θ sin θ, so ⟨dxx² − dzz²⟩ ∝ cos 2θ and ⟨2 dxz (dxx + dzz)⟩ ∝ sin 2θ.
    let (mut c2, mut s2) = (0.0f64, 0.0f64);
    let mut take = |[dxz, dxx, dzz]: [f32; 3]| {
        c2 += f64::from(dxx * dxx - dzz * dzz);
        s2 += f64::from(2.0 * dxz * (dxx + dzz));
        jacobian([dxz, dxx, dzz])
    };
    scratch.clear();
    match other {
        Some((b, w)) if b.len() == samples.len() => {
            scratch.extend(
                samples
                    .iter()
                    .zip(b)
                    .map(|(p, q)| take(std::array::from_fn(|i| p[i] + (q[i] - p[i]) * w))),
            );
        }
        _ => scratch.extend(samples.iter().map(|&p| take(p))),
    }
    let theta = 0.5 * s2.atan2(c2);
    let axis = [theta.cos() as f32, theta.sin() as f32];
    let jacobians = &mut scratch[..];
    let count = jacobians.len() as f32;
    let mean = jacobians.iter().sum::<f32>() / count;
    let std = (jacobians.iter().map(|j| (j - mean).powi(2)).sum::<f32>() / count).sqrt();
    let edge = std.clamp(1e-4, FOAM_EDGE);
    let threshold = quantile(jacobians, coverage);
    FoamRamp {
        threshold,
        edge,
        axis,
    }
}

/// The `coverage` quantile of `jacobians` (reordered), interpolated; below the lowest
/// sample it is extrapolated downwards.
fn quantile(jacobians: &mut [f32], coverage: f32) -> f32 {
    let rank = coverage.clamp(0.0, 1.0) * jacobians.len() as f32;
    let i = rank.floor() as usize;
    if i + 1 >= jacobians.len() {
        return jacobians.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    }
    // The `i`-th and `i + 1`-th smallest (a selection, not a full sort).
    let (_, &mut lo, rest) = jacobians.select_nth_unstable_by(i, f32::total_cmp);
    let hi = rest.iter().copied().fold(f32::INFINITY, f32::min);
    // Interpolated quantile; below the lowest sample, extrapolate (no foam at coverage 0).
    let f = rank - i as f32;
    if i == 0 {
        lo - (hi - lo) * (1.0 - f) * 4.0
    } else {
        lo + (hi - lo) * f
    }
}
