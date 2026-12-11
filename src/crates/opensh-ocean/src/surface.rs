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
use crate::trig::{frac, sincos_turns};
use glam::{DVec2, Vec2, Vec3};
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
        let amps = self
            .components
            .iter()
            .map(|c| {
                let turns = frac(f64::from(c.omega_steps) * t_frac) as f32;
                let (s, co) = sincos_turns(turns);
                c.amp * Complex::new(co, -s)
            })
            .collect();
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
