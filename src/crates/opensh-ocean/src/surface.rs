//! Direct point queries for the simulation (ADR 0015).
//!
//! The simulation needs the surface at a few points per unit (buoyancy, deck wash, periscope
//! and sensor checks), at any tick, without running FFTs: at high time compression that
//! would cost a full field evaluation per tick. [`SurfaceSampler`] sums the strongest
//! components of the same [`WaveField`] directly. With every component kept it equals the
//! FFT grids at the grid nodes (to `f32` rounding) and is their exact trigonometric
//! interpolation between nodes; pruned, the RMS height error is
//! `√(dropped variance)` ([`SurfaceSampler::kept_fraction`]).
//!
//! Positions are world `f64` `(x, z)`; each cascade reduces them exactly into its periodic
//! patch, so far-from-origin queries are as precise as near ones (ADR 0013).

use crate::fft::Complex;
use crate::field::{MAX_CASCADES, WaveField};
use crate::trig::{frac, frac_nonneg, sincos_turns, sincos_turns4};
use glam::{DVec2, Vec2, Vec3, Vec4};
use std::f64::consts::TAU;

/// The surface at one point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceSample {
    /// Reference (undisplaced) point `x₀`, world `(x, z)`.
    pub reference: DVec2,
    /// Horizontal displacement `D`: the surface point is `(x₀ + D, h)`.
    pub displacement: Vec2,
    /// Surface height `h` above mean sea level, m (engine +Y).
    pub height: f32,
    /// Height slopes `(∂h/∂x₀, ∂h/∂z₀)` in reference coordinates.
    pub slope: Vec2,
    /// Unit surface normal (engine frame, +Y up) including the choppy displacement.
    pub normal: Vec3,
    /// Velocity of the surface particle `(∂Dx/∂t, ∂h/∂t, ∂Dz/∂t)`, m/s (zero from grids).
    pub velocity: Vec3,
    /// Jacobian of `x₀ ↦ x₀ + D`; below 0 the surface folds (breaking crest, foam).
    pub jacobian: f32,
}

impl SurfaceSample {
    /// From texels `(Dx, h, Dz, Dxz)` and `(hx, hz, Dxx, Dzz)` plus a velocity.
    pub(crate) fn from_parts(reference: DVec2, d: [f32; 4], g: [f32; 4], velocity: Vec3) -> Self {
        let [dx, h, dz, dxz] = d;
        let [hx, hz, dxx, dzz] = g;
        // Tangents of P(x₀) = (x₀ + Dx, h, z₀ + Dz) along x₀ and z₀; normal = T_z × T_x.
        let tx = Vec3::new(1.0 + dxx, hx, dxz);
        let tz = Vec3::new(dxz, hz, 1.0 + dzz);
        Self {
            reference,
            displacement: Vec2::new(dx, dz),
            height: h,
            slope: Vec2::new(hx, hz),
            normal: tz.cross(tx).normalize_or(Vec3::Y),
            velocity,
            jacobian: (1.0 + dxx) * (1.0 + dzz) - dxz * dxz,
        }
    }

    /// World `(x, z)` of the displaced surface point.
    pub fn surface_position(&self) -> DVec2 {
        self.reference + self.displacement.as_dvec2()
    }
}

/// `G` groups of four SIMD lanes of `T`.
pub type Lanes<T, const G: usize> = [[T; 4]; G];

/// How many components the direct sampler keeps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SamplerBudget {
    /// Stop once this fraction of the field's variance is kept (0..=1).
    pub variance_fraction: f64,
    /// Never keep more than this many components.
    pub max_components: usize,
}

impl SamplerBudget {
    /// Every component (exactly the FFT field).
    pub const ALL: Self = Self {
        variance_fraction: 1.0,
        max_components: usize::MAX,
    };
}

impl Default for SamplerBudget {
    /// 99 % of the variance, at most 2048 components. With the default cascades this keeps
    /// 97–99 % of the variance for winds of 3–15 m/s, an RMS height error of 2–5 % of `H_s`
    /// (`stress_ocean_sampler_budget_table`).
    fn default() -> Self {
        Self {
            variance_fraction: 0.99,
            max_components: 2048,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Component {
    cascade: u16,
    mx: f32,
    mz: f32,
    kx: f32,
    kz: f32,
    k: f32,
    omega: f32,
    omega_steps: u32,
    /// `2 h₀(k)`: the wave is `Re[amp e^{i(k·x − ωt)}]`.
    amp: Complex,
}

/// A pruned list of wave components for point queries.
#[derive(Debug, Clone)]
pub struct SurfaceSampler {
    components: Vec<Component>,
    patch_sizes: Vec<f64>,
    choppiness: f32,
    loop_period: f64,
    kept_variance: f64,
    total_variance: f64,
}

impl SurfaceSampler {
    /// Picks components of `field` by decreasing amplitude until the budget is reached
    /// (ties by cascade and cell, so the choice is deterministic).
    pub fn new(field: &WaveField, budget: SamplerBudget) -> Self {
        let params = field.params();
        let mut all = Vec::new();
        for (ci, cs) in field.cascades.iter().enumerate() {
            let dk = TAU / cs.patch_size;
            for iz in 0..cs.n {
                for ix in 0..cs.n {
                    let i = iz * cs.n + ix;
                    let h0 = cs.h0[i];
                    let (Some(mx), Some(mz)) = (cs.wave_index(ix), cs.wave_index(iz)) else {
                        continue;
                    };
                    if h0 == Complex::ZERO {
                        continue;
                    }
                    let (kx, kz) = (f64::from(mx) * dk, f64::from(mz) * dk);
                    let steps = cs.omega_steps[i];
                    all.push(Component {
                        cascade: ci as u16,
                        mx: mx as f32,
                        mz: mz as f32,
                        kx: kx as f32,
                        kz: kz as f32,
                        k: kx.hypot(kz) as f32,
                        omega: (f64::from(steps) * TAU / params.loop_period) as f32,
                        omega_steps: steps,
                        amp: h0.scale(2.0),
                    });
                }
            }
        }
        let var = |c: &Component| 0.5 * f64::from(c.amp.norm_sqr());
        // Stable sort on amplitude keeps the (cascade, cell) order among equals.
        all.sort_by(|a, b| var(b).total_cmp(&var(a)));
        let total_variance: f64 = all.iter().map(var).sum();
        let mut kept_variance = 0.0;
        let mut keep = 0;
        for c in &all {
            if keep >= budget.max_components
                || kept_variance >= budget.variance_fraction * total_variance
            {
                break;
            }
            kept_variance += var(c);
            keep += 1;
        }
        all.truncate(keep);
        Self {
            components: all,
            patch_sizes: field.cascades.iter().map(|c| c.patch_size).collect(),
            choppiness: params.choppiness,
            loop_period: params.loop_period,
            kept_variance,
            total_variance,
        }
    }

    /// Number of kept components (cost per sample is linear in it).
    pub fn len(&self) -> usize {
        self.components.len()
    }

    /// True for a calm sea.
    pub fn is_empty(&self) -> bool {
        self.components.is_empty()
    }

    /// Fraction of the field's variance the kept components carry (1 for a calm sea).
    pub fn kept_fraction(&self) -> f64 {
        if self.total_variance > 0.0 {
            self.kept_variance / self.total_variance
        } else {
            1.0
        }
    }

    /// RMS height error against the full field, m: `√(dropped variance)`.
    pub fn rms_height_error(&self) -> f64 {
        (self.total_variance - self.kept_variance).max(0.0).sqrt()
    }

    /// The surface at `time` seconds: rotates every component once, then samples cheaply.
    pub fn at(&self, time: f64) -> SurfaceAt<'_> {
        let t_frac = frac(time / self.loop_period);
        // Four components at a time (bit-identical to the scalar `sincos_turns`); the
        // phase steps are non-negative, so `frac_nonneg` equals `frac`.
        let mut amps = Vec::with_capacity(self.components.len());
        for chunk in self.components.chunks(4) {
            let mut turns = [0.0f32; 4];
            for (t, c) in turns.iter_mut().zip(chunk) {
                *t = frac_nonneg(f64::from(c.omega_steps) * t_frac) as f32;
            }
            let (s, co) = sincos_turns4(Vec4::from_array(turns));
            let (s, co) = (s.to_array(), co.to_array());
            for (k, c) in chunk.iter().enumerate() {
                amps.push(c.amp * Complex::new(co[k], -s[k]));
            }
        }
        SurfaceAt {
            sampler: self,
            amps,
        }
    }
}

/// The direct sampler frozen at one time.
#[derive(Debug, Clone)]
pub struct SurfaceAt<'a> {
    sampler: &'a SurfaceSampler,
    /// `amp · e^{−iωt}` per component.
    amps: Vec<Complex>,
}

/// Smallest orbital decay [`SurfaceAt::height_slope4_below`] still sums (a component
/// decayed further contributes less than this share of its surface amplitude).
pub const DEPTH_CUTOFF: f64 = 1.0e-4;

/// Fixed-point iterations used to find the reference point under a world position.
pub const INVERSION_ITERATIONS: usize = 4;

impl SurfaceAt<'_> {
    /// Patch-relative coordinates `x₀ / L` in `[0, 1)` per cascade (exact `f64` reduction).
    fn turns(&self, reference: DVec2) -> [(f32, f32); MAX_CASCADES] {
        let mut out = [(0.0, 0.0); MAX_CASCADES];
        for (o, &l) in out.iter_mut().zip(&self.sampler.patch_sizes) {
            let r = reference.rem_euclid(DVec2::splat(l)) / l;
            *o = (r.x as f32, r.y as f32);
        }
        out
    }

    /// [`SurfaceAt::turns`] of four points, one per SIMD lane: `(u, v)` per cascade.
    fn turns4(&self, points: [DVec2; 4]) -> ([Vec4; MAX_CASCADES], [Vec4; MAX_CASCADES]) {
        let uv = points.map(|p| self.turns(p));
        let lanes = |ci: usize, f: fn((f32, f32)) -> f32| {
            Vec4::new(f(uv[0][ci]), f(uv[1][ci]), f(uv[2][ci]), f(uv[3][ci]))
        };
        let mut u = [Vec4::ZERO; MAX_CASCADES];
        let mut v = [Vec4::ZERO; MAX_CASCADES];
        for ci in 0..MAX_CASCADES {
            u[ci] = lanes(ci, |p| p.0);
            v[ci] = lanes(ci, |p| p.1);
        }
        (u, v)
    }

    /// Horizontal displacement only (cheap; used by the inversion).
    pub fn displacement(&self, reference: DVec2) -> Vec2 {
        let uv = self.turns(reference);
        let mut d = Vec2::ZERO;
        for (c, a) in self.sampler.components.iter().zip(&self.amps) {
            let (u, v) = uv[usize::from(c.cascade)];
            let (s, co) = sincos_turns(c.mx * u + c.mz * v);
            let wi = a.re * s + a.im * co;
            d -= Vec2::new(c.kx, c.kz) * (wi / c.k);
        }
        d * self.sampler.choppiness
    }

    /// The full sample at the reference (undisplaced) point `x₀`.
    pub fn sample_reference(&self, reference: DVec2) -> SurfaceSample {
        let (d, g, vel) = self.texels(reference);
        SurfaceSample::from_parts(reference, d, g, vel)
    }

    /// Height `h` and height slope `(∂h/∂x₀, ∂h/∂z₀)` at four reference points at once
    /// (one per SIMD lane; repeat a point to fill the lanes). Bit-identical to
    /// [`SurfaceAt::sample_reference`]'s `height` and `slope` at each point (same operations
    /// in the same order per lane), at a fraction of the cost of four full samples: what the
    /// simulation's hull motion needs.
    pub fn height_slope4(&self, points: [DVec2; 4]) -> [(f32, Vec2); 4] {
        let (u, v) = self.turns4(points);
        let (mut h, mut gx, mut gz) = (Vec4::ZERO, Vec4::ZERO, Vec4::ZERO);
        for (c, a) in self.sampler.components.iter().zip(&self.amps) {
            let ci = usize::from(c.cascade);
            let (s, co) = sincos_turns4(u[ci] * c.mx + v[ci] * c.mz);
            let wr = co * a.re - s * a.im;
            let wi = s * a.re + co * a.im;
            h += wr;
            gx -= wi * c.kx;
            gz -= wi * c.kz;
        }
        let (h, gx, gz) = (h.to_array(), gx.to_array(), gz.to_array());
        [0, 1, 2, 3].map(|k| (h[k], Vec2::new(gx[k], gz[k])))
    }

    /// Horizontal displacement at four reference points at once (one per SIMD lane): what
    /// [`SurfaceAt::displacement`] gives at each, up to rounding.
    pub fn displacement4(&self, points: [DVec2; 4]) -> [Vec2; 4] {
        let (u, v) = self.turns4(points);
        let (mut dx, mut dz) = (Vec4::ZERO, Vec4::ZERO);
        for (c, a) in self.sampler.components.iter().zip(&self.amps) {
            let ci = usize::from(c.cascade);
            let (s, co) = sincos_turns4(u[ci] * c.mx + v[ci] * c.mz);
            let wi = (s * a.re + co * a.im) / c.k;
            dx -= wi * c.kx;
            dz -= wi * c.kz;
        }
        let lambda = self.sampler.choppiness;
        let (dx, dz) = ((dx * lambda).to_array(), (dz * lambda).to_array());
        [0, 1, 2, 3].map(|k| Vec2::new(dx[k], dz[k]))
    }

    /// [`SurfaceAt::height_slope4`] of the displaced surface over four world points: the
    /// height the drawn sea has there, the slope along the reference coordinates. Finds the
    /// reference points by `iterations` fixed-point steps of `x₀ = x − D(x₀)` (as
    /// [`SurfaceAt::sample`], four lanes at once; 0 samples the world points as reference
    /// points).
    pub fn height_slope4_drawn(&self, points: [DVec2; 4], iterations: usize) -> [(f32, Vec2); 4] {
        let mut reference = points;
        for _ in 0..iterations {
            let d = self.displacement4(reference);
            reference = [0, 1, 2, 3].map(|k| points[k] - d[k].as_dvec2());
        }
        self.height_slope4(reference)
    }

    /// [`SurfaceAt::height_slope4`] of `G` groups of four points in one pass over the
    /// components: every lane gives to the bit what `height_slope4` gives for its point
    /// (the same operations per lane), while each component is read once for all groups.
    pub fn height_slope4xg<const G: usize>(
        &self,
        points: [[DVec2; 4]; G],
    ) -> [[(f32, Vec2); 4]; G] {
        let uv = points.map(|p| self.turns4(p));
        let (mut h, mut gx, mut gz) = ([Vec4::ZERO; G], [Vec4::ZERO; G], [Vec4::ZERO; G]);
        for (c, a) in self.sampler.components.iter().zip(&self.amps) {
            let ci = usize::from(c.cascade);
            for g in 0..G {
                let (u, v) = (&uv[g].0, &uv[g].1);
                let (s, co) = sincos_turns4(u[ci] * c.mx + v[ci] * c.mz);
                let wr = co * a.re - s * a.im;
                let wi = s * a.re + co * a.im;
                h[g] += wr;
                gx[g] -= wi * c.kx;
                gz[g] -= wi * c.kz;
            }
        }
        std::array::from_fn(|g| {
            let (h, gx, gz) = (h[g].to_array(), gx[g].to_array(), gz[g].to_array());
            [0, 1, 2, 3].map(|k| (h[k], Vec2::new(gx[k], gz[k])))
        })
    }

    /// [`SurfaceAt::displacement4`] of `G` groups of four points in one pass over the
    /// components (to the bit, as [`SurfaceAt::height_slope4xg`]).
    pub fn displacement4xg<const G: usize>(&self, points: [[DVec2; 4]; G]) -> [[Vec2; 4]; G] {
        let uv = points.map(|p| self.turns4(p));
        let (mut dx, mut dz) = ([Vec4::ZERO; G], [Vec4::ZERO; G]);
        for (c, a) in self.sampler.components.iter().zip(&self.amps) {
            let ci = usize::from(c.cascade);
            for g in 0..G {
                let (u, v) = (&uv[g].0, &uv[g].1);
                let (s, co) = sincos_turns4(u[ci] * c.mx + v[ci] * c.mz);
                let wi = (s * a.re + co * a.im) / c.k;
                dx[g] -= wi * c.kx;
                dz[g] -= wi * c.kz;
            }
        }
        let lambda = self.sampler.choppiness;
        std::array::from_fn(|g| {
            let (dx, dz) = ((dx[g] * lambda).to_array(), (dz[g] * lambda).to_array());
            [0, 1, 2, 3].map(|k| Vec2::new(dx[k], dz[k]))
        })
    }

    /// [`SurfaceAt::height_slope4_drawn`] of `G` groups of four world points in one pass
    /// over the components per step (to the bit, as [`SurfaceAt::height_slope4xg`]).
    pub fn height_slope4xg_drawn<const G: usize>(
        &self,
        points: [[DVec2; 4]; G],
        iterations: usize,
    ) -> [[(f32, Vec2); 4]; G] {
        self.height_slope4xg_drawn_from(points, [[Vec2::ZERO; 4]; G], iterations)
            .0
    }

    /// [`SurfaceAt::height_slope4xg_drawn`] with the fixed-point steps started from the
    /// reference points `x − start` instead of `x` (a warm start: `start` is a guess of the
    /// displacement there, such as the one found at the same hull station a moment
    /// before). Also gives the displacement of the last step (`start` with no steps), the
    /// next warm start. A zero `start` gives to the bit what `height_slope4xg_drawn` gives.
    pub fn height_slope4xg_drawn_from<const G: usize>(
        &self,
        points: [[DVec2; 4]; G],
        start: [[Vec2; 4]; G],
        iterations: usize,
    ) -> (Lanes<(f32, Vec2), G>, Lanes<Vec2, G>) {
        let offset = |p: &[[DVec2; 4]; G], d: &[[Vec2; 4]; G]| -> [[DVec2; 4]; G] {
            std::array::from_fn(|g| [0, 1, 2, 3].map(|k| p[g][k] - d[g][k].as_dvec2()))
        };
        let mut d = start;
        let mut reference = offset(&points, &d);
        for _ in 0..iterations {
            d = self.displacement4xg(reference);
            reference = offset(&points, &d);
        }
        (self.height_slope4xg(reference), d)
    }

    /// [`SurfaceAt::height_slope4`] of the wave motion `depth` metres below mean sea level:
    /// each component scaled by its orbital decay `exp(−max(k, floor)·depth)` (linear deep
    /// water waves; `floor` (1/m) is a smallest decay rate, 0 for the physical one). The
    /// height is the vertical particle displacement at that depth, the slope its gradient
    /// along `(x₀, z₀)`. Components decayed below [`DEPTH_CUTOFF`] are skipped. `depth` ≤ 0
    /// gives exactly [`SurfaceAt::height_slope4`].
    pub fn height_slope4_below(
        &self,
        points: [DVec2; 4],
        depth: f64,
        floor: f64,
    ) -> [(f32, Vec2); 4] {
        if depth.is_nan() || depth <= 0.0 {
            return self.height_slope4(points);
        }
        let (u, v) = self.turns4(points);
        let floor = floor.max(0.0);
        let (mut h, mut gx, mut gz) = (Vec4::ZERO, Vec4::ZERO, Vec4::ZERO);
        for (c, a) in self.sampler.components.iter().zip(&self.amps) {
            let decay = (-f64::from(c.k).max(floor) * depth).exp();
            if decay < DEPTH_CUTOFF {
                continue;
            }
            let decay = decay as f32;
            let ci = usize::from(c.cascade);
            let (s, co) = sincos_turns4(u[ci] * c.mx + v[ci] * c.mz);
            let wr = (co * a.re - s * a.im) * decay;
            let wi = (s * a.re + co * a.im) * decay;
            h += wr;
            gx -= wi * c.kx;
            gz -= wi * c.kz;
        }
        let (h, gx, gz) = (h.to_array(), gx.to_array(), gz.to_array());
        [0, 1, 2, 3].map(|k| (h[k], Vec2::new(gx[k], gz[k])))
    }

    /// Raw values at `x₀` in the grid texel layout, `(Dx, h, Dz, ∂Dx/∂z)` and
    /// `(∂h/∂x, ∂h/∂z, ∂Dx/∂x, ∂Dz/∂z)`, plus the particle velocity.
    pub fn texels(&self, reference: DVec2) -> ([f32; 4], [f32; 4], Vec3) {
        let lambda = self.sampler.choppiness;
        let uv = self.turns(reference);
        let (mut d, mut g) = ([0.0f32; 4], [0.0f32; 4]);
        let mut vel = Vec3::ZERO;
        for (c, a) in self.sampler.components.iter().zip(&self.amps) {
            let (u, v) = uv[usize::from(c.cascade)];
            let (s, co) = sincos_turns(c.mx * u + c.mz * v);
            // w = amp e^{−iωt} e^{ik·x}
            let wr = a.re * co - a.im * s;
            let wi = a.re * s + a.im * co;
            let (ux, uz) = (c.kx / c.k, c.kz / c.k);
            d[0] -= lambda * ux * wi;
            d[1] += wr;
            d[2] -= lambda * uz * wi;
            d[3] -= lambda * c.kx * uz * wr;
            g[0] -= c.kx * wi;
            g[1] -= c.kz * wi;
            g[2] -= lambda * c.kx * ux * wr;
            g[3] -= lambda * c.kz * uz * wr;
            vel += Vec3::new(lambda * ux * wr, wi, lambda * uz * wr) * c.omega;
        }
        (d, g, vel)
    }

    /// The sample whose displaced surface point lies above world `position`: solves
    /// `x₀ + D(x₀) = position` by [`INVERSION_ITERATIONS`] fixed-point steps (converges
    /// while the surface does not fold, i.e. Jacobian > 0).
    pub fn sample(&self, position: DVec2) -> SurfaceSample {
        let mut reference = position;
        for _ in 0..INVERSION_ITERATIONS {
            reference = position - self.displacement(reference).as_dvec2();
        }
        self.sample_reference(reference)
    }

    /// Surface height above world `position`, m.
    pub fn height(&self, position: DVec2) -> f32 {
        self.sample(position).height
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{OceanParams, SeaState};

    #[test]
    fn rotation_matches_the_scalar_bit_for_bit() {
        let field = WaveField::new(OceanParams::new(SeaState::wind(9.0, DVec2::X)), 3).unwrap();
        let sampler = SurfaceSampler::new(&field, SamplerBudget::default());
        assert!(sampler.len() > 4);
        for time in [0.0, 0.05, 17.3, 3600.0, 123_456.75] {
            let at = sampler.at(time);
            let t_frac = frac(time / sampler.loop_period);
            for (c, a) in sampler.components.iter().zip(&at.amps) {
                let turns = frac(f64::from(c.omega_steps) * t_frac) as f32;
                let (s, co) = sincos_turns(turns);
                let want = c.amp * Complex::new(co, -s);
                assert_eq!(want.re.to_bits(), a.re.to_bits(), "{time}");
                assert_eq!(want.im.to_bits(), a.im.to_bits(), "{time}");
            }
            assert_eq!(at.amps.len(), sampler.len());
        }
    }

    #[test]
    fn four_lane_drawn_heights_match_the_inverted_sample() {
        let field = WaveField::new(OceanParams::new(SeaState::wind(15.0, DVec2::X)), 5).unwrap();
        let sampler = SurfaceSampler::new(&field, SamplerBudget::default());
        let at = sampler.at(12.25);
        let points = [0.0, 13.0, 77.0, 300.0].map(|x| DVec2::new(x, 0.5 * x - 20.0));
        let d = at.displacement4(points);
        let drawn = at.height_slope4_drawn(points, INVERSION_ITERATIONS);
        for k in 0..4 {
            let one = at.displacement(points[k]);
            assert!((d[k] - one).length() < 1e-3, "{:?} {one:?}", d[k]);
            let h = at.height(points[k]);
            assert!((drawn[k].0 - h).abs() < 1e-3, "{} {h}", drawn[k].0);
        }
        assert_eq!(at.height_slope4_drawn(points, 0), at.height_slope4(points));
    }

    #[test]
    fn grouped_lanes_match_four_lanes_to_the_bit() {
        let field = WaveField::new(OceanParams::new(SeaState::wind(15.0, DVec2::X)), 5).unwrap();
        let sampler = SurfaceSampler::new(&field, SamplerBudget::default());
        let at = sampler.at(12.25);
        let a = [0.0, 13.0, 77.0, 300.0].map(|x| DVec2::new(x, 0.5 * x - 20.0));
        let b = [-9.5, 1e5, 3.25, -4e4].map(|x| DVec2::new(0.3 * x + 7.0, x));
        let bits =
            |v: [(f32, Vec2); 4]| v.map(|(h, s)| (h.to_bits(), s.x.to_bits(), s.y.to_bits()));
        for iterations in [0, 2] {
            let [ga, gb] = at.height_slope4xg_drawn([a, b], iterations);
            assert_eq!(bits(ga), bits(at.height_slope4_drawn(a, iterations)));
            assert_eq!(bits(gb), bits(at.height_slope4_drawn(b, iterations)));
        }
        let [da, db] = at.displacement4xg([a, b]);
        assert_eq!(da, at.displacement4(a));
        assert_eq!(db, at.displacement4(b));
    }

    #[test]
    fn motion_below_the_surface_decays_per_component() {
        let field = WaveField::new(OceanParams::new(SeaState::wind(12.0, DVec2::X)), 5).unwrap();
        let sampler = SurfaceSampler::new(&field, SamplerBudget::default());
        let at = sampler.at(41.5);
        let points = [0.0, 13.0, 77.0, 300.0].map(|x| DVec2::new(x, 0.5 * x - 20.0));
        let surface = at.height_slope4(points);
        // At the surface: exactly the surface query.
        for (a, b) in at
            .height_slope4_below(points, 0.0, 0.0)
            .iter()
            .zip(&surface)
        {
            assert_eq!(a.0.to_bits(), b.0.to_bits());
            assert_eq!(a.1, b.1);
        }
        // A floor above every wavenumber decays every component alike.
        let k_max = sampler
            .components
            .iter()
            .map(|c| c.k)
            .fold(0.0f32, f32::max);
        let floor = f64::from(k_max) * 2.0;
        let scale = (-floor * 3.0).exp() as f32;
        for (a, b) in at
            .height_slope4_below(points, 3.0, floor)
            .iter()
            .zip(&surface)
        {
            assert!(
                (a.0 - b.0 * scale).abs() < 1e-4 * b.0.abs().max(1e-3),
                "{a:?} {b:?}"
            );
        }
        // The physical decay: short waves go first, so the slope falls faster than the
        // height; at 300 m nothing is left.
        let rms = |d: f64| {
            let v = at.height_slope4_below(points, d, 0.0);
            let h: f32 = v.iter().map(|x| x.0 * x.0).sum();
            let g: f32 = v.iter().map(|x| x.1.length_squared()).sum();
            (h.sqrt(), g.sqrt())
        };
        let (h0, g0) = rms(0.0);
        let (h10, g10) = rms(10.0);
        let (h300, g300) = rms(300.0);
        assert!(h10 < h0 && g10 / g0 < h10 / h0, "{h0} {h10} {g0} {g10}");
        assert!(h300 < 1e-3 * h0 && g300 < 1e-3 * g0, "{h300} {g300}");
    }

    /// A warm start from the displacement found a sample before (a hull's station moving
    /// at 10 m/s, sampled every 0.25 s in a 15 m/s wind) with one step lands closer to
    /// the drawn height than two steps from the world point.
    #[test]
    fn warm_one_step_beats_cold_two_steps_along_a_track() {
        let field = WaveField::new(OceanParams::new(SeaState::wind(15.0, DVec2::X)), 5).unwrap();
        let sampler = SurfaceSampler::new(&field, SamplerBudget::default());
        let track = |i: usize| {
            let x = 2.5 * i as f64;
            [0, 1, 2, 3].map(|k| DVec2::new(x + 40.0 * k as f64, 0.3 * x - 25.0 * k as f64))
        };
        let mut warm = [[Vec2::ZERO; 4]; 1];
        let (mut e_warm, mut e_cold, mut e_cold1) = (0.0f64, 0.0f64, 0.0f64);
        let mut n = 0usize;
        for i in 0..400 {
            let at = sampler.at(100.0 + 0.25 * i as f64);
            let points = [track(i)];
            let truth = at.height_slope4xg_drawn(points, 12)[0];
            let cold = at.height_slope4xg_drawn(points, 2)[0];
            let cold1 = at.height_slope4xg_drawn(points, 1)[0];
            let iterations = if i == 0 { 2 } else { 1 };
            let (got, d) = at.height_slope4xg_drawn_from(points, warm, iterations);
            warm = d;
            if i == 0 {
                continue;
            }
            for k in 0..4 {
                e_warm += f64::from(got[0][k].0 - truth[k].0).powi(2);
                e_cold += f64::from(cold[k].0 - truth[k].0).powi(2);
                e_cold1 += f64::from(cold1[k].0 - truth[k].0).powi(2);
                n += 1;
            }
        }
        let rms = |e: f64| (e / n as f64).sqrt();
        println!(
            "rms height error: warm 1 step {:.4} m, cold 2 steps {:.4} m, cold 1 step {:.4} m",
            rms(e_warm),
            rms(e_cold),
            rms(e_cold1)
        );
        assert!(e_warm < e_cold, "{} {}", rms(e_warm), rms(e_cold));
    }
}
