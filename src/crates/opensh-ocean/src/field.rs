//! The FFT wave field: spectrum cascades and their evaluation into grids (ADR 0015).
//!
//! Each cascade is a square periodic patch of `n × n` cells over `patch_size` metres. Its
//! wavevectors `k = 2π m / L` (`m` integer, `|m| < n/2`) carry the spectrum only inside the
//! cascade's band `[k_min, k_max)`, so cascades never count a wave twice. Every wavevector is
//! one travelling wave `2 Re[h₀(k) e^{i(k·x − ωt)}]` with a seeded complex Gaussian `h₀`
//! (Tessendorf 2001, *Simulating Ocean Water*, with the sign chosen so waves travel along
//! `k`). The horizontal (choppy) displacement is the linear Lagrangian (Gerstner) one,
//! `D = λ Re Σ i k̂ h̃ e^{ik·x}`; `λ = 1` is the physical value.
//!
//! Frequencies are quantised to multiples of `2π / loop_period`, so the field repeats
//! exactly after `loop_period` seconds and a phase is `frac(n · frac(t / T))` turns: exact
//! in `f64`, and computable in `f32` on the GPU from one reduced time.

use crate::fft::{Complex, FftPlan};
use crate::rng::gaussian_pair;
use crate::spectrum::{DirectionalSpectrum, GRAVITY, SeaState};
use crate::trig::{frac, sincos_turns};
use glam::DVec2;
use std::f64::consts::TAU;

/// Most cascades a field may have.
pub const MAX_CASCADES: usize = 8;

/// Errors from invalid ocean parameters.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum OceanError {
    /// No cascade, or more than [`MAX_CASCADES`], was given.
    #[error("between 1 and {MAX_CASCADES} cascades are required, got {0}")]
    CascadeCount(usize),
    /// Resolution is not a power of two between 4 and 4096.
    #[error("cascade {index}: resolution {resolution} is not a power of two in 4..=4096")]
    BadResolution {
        /// Cascade index.
        index: usize,
        /// The rejected resolution.
        resolution: usize,
    },
    /// Patch sizes must be positive, finite and strictly decreasing.
    #[error(
        "cascade {index}: patch size {size} m must be finite, > 0 and smaller than the previous cascade's"
    )]
    BadPatchSize {
        /// Cascade index.
        index: usize,
        /// The rejected size.
        size: f64,
    },
    /// A scalar parameter is out of range.
    #[error("parameter {name} = {value} is out of range")]
    BadParameter {
        /// Parameter name.
        name: &'static str,
        /// The rejected value.
        value: f64,
    },
}

/// One cascade's patch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CascadeConfig {
    /// Patch side length, metres.
    pub patch_size: f64,
    /// Cells per side (power of two).
    pub resolution: usize,
}

/// Everything that defines a wave field besides the seed.
#[derive(Debug, Clone, PartialEq)]
pub struct OceanParams {
    /// Wind and swell.
    pub sea: SeaState,
    /// Cascades from the largest patch to the smallest.
    pub cascades: Vec<CascadeConfig>,
    /// Horizontal displacement factor `λ` (1 = linear Lagrangian waves, 0 = heights only).
    pub choppiness: f32,
    /// The field repeats after this many seconds (frequency quantisation).
    pub loop_period: f64,
    /// Grid cells per wavelength at a cascade's upper band edge (except the last cascade,
    /// which runs to its grid's Nyquist limit). 8 keeps bilinear sampling within a few
    /// per cent for every wave that carries energy.
    pub samples_per_wavelength: f64,
}

impl OceanParams {
    /// Default cascades: 2000 m, 270 m and 37.5 m patches of 256² cells (band edges at
    /// 62.5 m and 8.4 m wavelength; the smallest waves are 0.29 m). Every size divides the
    /// world's 43,200 km east-west circumference (ADR 0014), so the surface is continuous
    /// across the date-line wrap; keep that property when changing them.
    pub fn new(sea: SeaState) -> Self {
        Self {
            sea,
            cascades: [2000.0, 270.0, 37.5]
                .map(|patch_size| CascadeConfig {
                    patch_size,
                    resolution: 256,
                })
                .to_vec(),
            choppiness: 1.0,
            loop_period: 3600.0,
            samples_per_wavelength: 8.0,
        }
    }

    fn validate(&self) -> Result<(), OceanError> {
        if !(1..=MAX_CASCADES).contains(&self.cascades.len()) {
            return Err(OceanError::CascadeCount(self.cascades.len()));
        }
        let mut prev = f64::INFINITY;
        for (index, c) in self.cascades.iter().enumerate() {
            if !(4..=4096).contains(&c.resolution) || !c.resolution.is_power_of_two() {
                return Err(OceanError::BadResolution {
                    index,
                    resolution: c.resolution,
                });
            }
            if !(c.patch_size.is_finite() && c.patch_size > 0.0 && c.patch_size < prev) {
                return Err(OceanError::BadPatchSize {
                    index,
                    size: c.patch_size,
                });
            }
            prev = c.patch_size;
        }
        let checks = [
            ("choppiness", f64::from(self.choppiness), 0.0, 4.0),
            ("loop_period", self.loop_period, 1.0, 1.0e7),
            (
                "samples_per_wavelength",
                self.samples_per_wavelength,
                2.0,
                1.0e3,
            ),
        ];
        for (name, value, lo, hi) in checks {
            if !(value >= lo && value <= hi) {
                return Err(OceanError::BadParameter { name, value });
            }
        }
        Ok(())
    }
}

impl Default for OceanParams {
    fn default() -> Self {
        Self::new(SeaState::default())
    }
}

/// Spectrum of one cascade (crate-internal; read by the direct sampler).
#[derive(Debug, Clone)]
pub(crate) struct CascadeSpectrum {
    pub patch_size: f64,
    pub n: usize,
    pub k_min: f64,
    pub k_max: f64,
    /// `h₀(k)` per cell, row-major `(iz, ix)`; zero outside the band.
    pub h0: Vec<Complex>,
    /// Quantised `ω = steps · 2π / loop_period` per cell.
    pub omega_steps: Vec<u32>,
    plan: FftPlan,
}

impl CascadeSpectrum {
    /// Signed wave index of grid index `i` (`None` for the Nyquist index `n/2`).
    pub fn wave_index(&self, i: usize) -> Option<i32> {
        let half = self.n / 2;
        match i {
            _ if i < half => Some(i as i32),
            _ if i == half => None,
            _ => Some(i as i32 - self.n as i32),
        }
    }

    /// Wavevector of cell `(ix, iz)`, rad/m (`None` at Nyquist).
    pub fn wavevector(&self, ix: usize, iz: usize) -> Option<DVec2> {
        let (mx, mz) = (self.wave_index(ix)?, self.wave_index(iz)?);
        Some(DVec2::new(f64::from(mx), f64::from(mz)) * (TAU / self.patch_size))
    }
}

/// The wave model for one sea state and seed: shared by simulation and rendering.
///
/// Building it is deterministic in `(params, seed)`; evaluating it is deterministic in
/// `time` (and independent of the thread count).
#[derive(Debug, Clone)]
pub struct WaveField {
    params: OceanParams,
    seed: u64,
    spectrum: DirectionalSpectrum,
    pub(crate) cascades: Vec<CascadeSpectrum>,
}

impl WaveField {
    /// Builds the spectra of all cascades.
    pub fn new(params: OceanParams, seed: u64) -> Result<Self, OceanError> {
        params.validate()?;
        let spectrum = DirectionalSpectrum::new(&params.sea);
        let count = params.cascades.len();
        let mut cascades = Vec::with_capacity(count);
        let mut k_min = 0.0;
        for (i, c) in params.cascades.iter().enumerate() {
            let k_max = if i + 1 == count {
                f64::INFINITY
            } else {
                TAU * c.resolution as f64 / (params.samples_per_wavelength * c.patch_size)
            };
            let n = c.resolution;
            let mut cs = CascadeSpectrum {
                patch_size: c.patch_size,
                n,
                k_min,
                k_max,
                h0: vec![Complex::ZERO; n * n],
                omega_steps: vec![0; n * n],
                plan: FftPlan::new(n).ok_or(OceanError::BadResolution {
                    index: i,
                    resolution: n,
                })?,
            };
            for iz in 0..n {
                for ix in 0..n {
                    if let Some(k) = cs.wavevector(ix, iz) {
                        let omega = (GRAVITY * k.length()).sqrt();
                        cs.omega_steps[iz * n + ix] =
                            (omega * params.loop_period / TAU).round() as u32;
                    }
                }
            }
            cascades.push(cs);
            k_min = k_max;
        }
        let mut field = Self {
            params,
            seed,
            spectrum,
            cascades,
        };
        field.fill_amplitudes();
        Ok(field)
    }

    /// Changes wind and swell, keeping seed, cascades and every cell's random numbers, so a
    /// gradual change of sea state changes the surface gradually.
    pub fn set_sea_state(&mut self, sea: SeaState) {
        self.params.sea = sea;
        self.spectrum = DirectionalSpectrum::new(&sea);
        self.fill_amplitudes();
    }

    fn fill_amplitudes(&mut self) {
        for (ci, cs) in self.cascades.iter_mut().enumerate() {
            let n = cs.n;
            let dk = TAU / cs.patch_size;
            for iz in 0..n {
                for ix in 0..n {
                    let i = iz * n + ix;
                    cs.h0[i] = match cs.wavevector(ix, iz) {
                        Some(k) if (cs.k_min..cs.k_max).contains(&k.length()) => {
                            // E|h₀|² = Ψ Δk² / 2, so the wave 2 Re[h₀ e^{iθ}] has variance Ψ Δk².
                            let sigma =
                                (self.spectrum.wavenumber_density(k) * dk * dk).sqrt() / 2.0;
                            let (a, b) = gaussian_pair(self.seed, ci as u64, i as u64);
                            Complex::new((sigma * a) as f32, (sigma * b) as f32)
                        }
                        _ => Complex::ZERO,
                    };
                }
            }
        }
    }

    /// The parameters.
    pub fn params(&self) -> &OceanParams {
        &self.params
    }

    /// The seed.
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// The directional spectrum (sea-state queries: `H_s`, `T_p`).
    pub fn spectrum(&self) -> &DirectionalSpectrum {
        &self.spectrum
    }

    /// Initial spectrum of cascade `i` for a GPU evaluation: `h₀(k)` per cell and the
    /// quantised frequency `ω = steps · 2π / loop_period`, row-major like the grids (cell
    /// `(ix, iz)` holds wave index `m = ix` for `ix < n/2`, `ix − n` above; the Nyquist row
    /// and column are zero). `h̃(k,t) = h₀(k) e^{−iωt} + conj(h₀(−k)) e^{iωt}` with the
    /// phase `frac(steps · frac(t / loop_period))` turns. Changes only with the sea state.
    pub fn initial_spectrum(&self, i: usize) -> Option<(&[Complex], &[u32])> {
        self.cascades
            .get(i)
            .map(|c| (&c.h0[..], &c.omega_steps[..]))
    }

    /// Wavenumber band `[k_min, k_max)` of cascade `i`, rad/m.
    pub fn cascade_band(&self, i: usize) -> Option<(f64, f64)> {
        self.cascades.get(i).map(|c| (c.k_min, c.k_max))
    }

    /// Expected surface variance represented by cascade `i` (`Σ Ψ Δk²` over its cells), m².
    pub fn cascade_expected_variance(&self, i: usize) -> f64 {
        let Some(cs) = self.cascades.get(i) else {
            return 0.0;
        };
        let dk = TAU / cs.patch_size;
        let mut sum = 0.0;
        for iz in 0..cs.n {
            for ix in 0..cs.n {
                if let Some(k) = cs.wavevector(ix, iz)
                    && (cs.k_min..cs.k_max).contains(&k.length())
                {
                    sum += self.spectrum.wavenumber_density(k) * dk * dk;
                }
            }
        }
        sum
    }

    /// Variance of this seed's realisation in cascade `i` (`Σ 2|h₀|²`), m²: the time mean
    /// of the patch's mean `h²` (the instantaneous value fluctuates slightly because the
    /// waves at `k` and `−k` interfere).
    pub fn cascade_realized_variance(&self, i: usize) -> f64 {
        self.cascades.get(i).map_or(0.0, |cs| {
            cs.h0.iter().map(|h| 2.0 * f64::from(h.norm_sqr())).sum()
        })
    }

    /// Empty grids matching this field's cascades (for [`Self::evaluate_into`]).
    pub fn new_grids(&self) -> FieldGrids {
        FieldGrids {
            cascades: self
                .cascades
                .iter()
                .map(|c| CascadeGrids {
                    resolution: c.n,
                    patch_size: c.patch_size,
                    displacement: vec![[0.0; 4]; c.n * c.n],
                    derivatives: vec![[0.0; 4]; c.n * c.n],
                    scratch: std::array::from_fn(|_| vec![Complex::ZERO; c.n * c.n]),
                })
                .collect(),
        }
    }

    /// Evaluates all cascades at `time` seconds into new grids.
    pub fn evaluate(&self, time: f64, threads: usize) -> FieldGrids {
        let mut grids = self.new_grids();
        self.evaluate_into(time, &mut grids, threads);
        grids
    }

    /// Evaluates all cascades at `time` seconds (any real value; pass exact simulation time
    /// derived from integer ticks) into `grids`, using up to `threads` threads. The work is
    /// split into independent jobs (spectrum per cascade, one 2D FFT per packed field pair
    /// and cascade), so the result is bit-identical for every thread count.
    ///
    /// # Panics
    /// If `grids` was not made by [`Self::new_grids`] of a field with the same cascades.
    pub fn evaluate_into(&self, time: f64, grids: &mut FieldGrids, threads: usize) {
        assert_eq!(
            grids.cascades.len(),
            self.cascades.len(),
            "grid/cascade mismatch"
        );
        for (cs, g) in self.cascades.iter().zip(&grids.cascades) {
            assert_eq!(g.resolution, cs.n, "grid/cascade resolution mismatch");
        }
        let t_frac = frac(time / self.params.loop_period);
        let lambda = self.params.choppiness;
        let cascades = &self.cascades;
        opensh_core::parallel::run(
            threads,
            cascades
                .iter()
                .zip(grids.cascades.iter_mut())
                .map(|(cs, g)| move || cs.build_spectra(t_frac, lambda, &mut g.scratch)),
        );
        opensh_core::parallel::run(
            threads,
            cascades
                .iter()
                .zip(grids.cascades.iter_mut())
                .flat_map(|(cs, g)| {
                    g.scratch
                        .iter_mut()
                        .map(move |z| move || cs.plan.inverse_2d(z, 1))
                }),
        );
        opensh_core::parallel::run(
            threads,
            grids.cascades.iter_mut().map(|g| move || g.unpack()),
        );
    }
}

impl CascadeSpectrum {
    /// Fills the four packed spectra at time `t_frac` (turns of the loop period).
    fn build_spectra(&self, t_frac: f64, lambda: f32, scratch: &mut [Vec<Complex>; 4]) {
        let n = self.n;
        let dk = (TAU / self.patch_size) as f32;
        let [z1, z2, z3, z4] = scratch;
        for iz in 0..n {
            for ix in 0..n {
                let i = iz * n + ix;
                let packed = self.packed_cell(ix, iz, t_frac, lambda, dk);
                [z1[i], z2[i], z3[i], z4[i]] = packed;
            }
        }
    }

    fn packed_cell(&self, ix: usize, iz: usize, t_frac: f64, lambda: f32, dk: f32) -> [Complex; 4] {
        let n = self.n;
        let (Some(mx), Some(mz)) = (self.wave_index(ix), self.wave_index(iz)) else {
            return [Complex::ZERO; 4];
        };
        let (kx, kz) = (mx as f32 * dk, mz as f32 * dk);
        let k = (kx * kx + kz * kz).sqrt();
        if k == 0.0 {
            return [Complex::ZERO; 4];
        }
        let i = iz * n + ix;
        let j = ((n - iz) % n) * n + (n - ix) % n;
        let turns = frac(f64::from(self.omega_steps[i]) * t_frac) as f32;
        let (s, c) = sincos_turns(turns);
        // h̃(k,t) = h₀(k) e^{−iωt} + conj(h₀(−k)) e^{+iωt}: Hermitian, so the field is real.
        let h = self.h0[i] * Complex::new(c, -s) + self.h0[j].conj() * Complex::new(c, s);
        let (ux, uz) = (kx / k, kz / k);
        // Two real fields per complex transform: Z = A + iB → z = a + ib.
        [
            // (Dx, h):     Dx = iλk̂ₓh̃, h = h̃
            h.mul_i().scale(1.0 + lambda * ux),
            // (Dz, Dxz):   Dz = iλk̂_z h̃, ∂Dx/∂z = −λ kₓk_z/k h̃
            h.mul_i().scale(lambda * (uz - kx * uz)),
            // (hx, hz):    ∂h/∂x = ikₓh̃, ∂h/∂z = ik_z h̃
            h * Complex::new(-kz, kx),
            // (Dxx, Dzz):  −λ kₓ²/k h̃, −λ k_z²/k h̃
            h * Complex::new(-lambda * kx * ux, -lambda * kz * uz),
        ]
    }
}

/// Evaluated grids of all cascades: the renderer's upload source.
#[derive(Debug, Clone)]
pub struct FieldGrids {
    /// One entry per cascade, largest patch first.
    pub cascades: Vec<CascadeGrids>,
}

/// One cascade evaluated at one time. Row-major, cell `(ix, iz)` at index `iz · n + ix` is
/// the reference point `(ix, iz) · patch_size / n` (engine `x`, `z`); the patch tiles.
#[derive(Debug, Clone)]
pub struct CascadeGrids {
    /// Cells per side.
    pub resolution: usize,
    /// Patch side, metres.
    pub patch_size: f64,
    /// `(Dx, h, Dz, ∂Dx/∂z)` per cell, metres / dimensionless: an `Rgba32Float` texel.
    /// The surface point of reference `x₀` is `(x₀ + Dx, h, z₀ + Dz)`.
    pub displacement: Vec<[f32; 4]>,
    /// `(∂h/∂x, ∂h/∂z, ∂Dx/∂x, ∂Dz/∂z)` per cell: an `Rgba32Float` texel.
    pub derivatives: Vec<[f32; 4]>,
    scratch: [Vec<Complex>; 4],
}

impl CascadeGrids {
    /// Copies the transformed packed fields into the texel arrays.
    fn unpack(&mut self) {
        let [z1, z2, z3, z4] = &self.scratch;
        for (i, (d, g)) in self
            .displacement
            .iter_mut()
            .zip(&mut self.derivatives)
            .enumerate()
        {
            *d = [z1[i].re, z1[i].im, z2[i].re, z2[i].im];
            *g = [z3[i].re, z3[i].im, z4[i].re, z4[i].im];
        }
    }

    /// Bilinear sample at a reference point (wraps; world `f64` coordinates are reduced to
    /// the patch exactly). Returns `(displacement, derivatives)` texels.
    pub fn sample(&self, reference: DVec2) -> ([f32; 4], [f32; 4]) {
        let cell = self.cell(reference);
        (
            cell.lerp(&self.displacement, self.resolution),
            cell.lerp(&self.derivatives, self.resolution),
        )
    }

    /// The displacement texel of [`Self::sample`] alone.
    pub fn sample_displacement(&self, reference: DVec2) -> [f32; 4] {
        self.cell(reference)
            .lerp(&self.displacement, self.resolution)
    }

    /// The cell round a reference point and the place in it.
    fn cell(&self, reference: DVec2) -> Bilinear {
        let n = self.resolution;
        let cell = self.patch_size / n as f64;
        let p = reference.rem_euclid(DVec2::splat(self.patch_size)) / cell;
        let (x0, z0) = (p.x.floor(), p.y.floor());
        let (fx, fz) = ((p.x - x0) as f32, (p.y - z0) as f32);
        let (x0, z0) = (x0 as usize % n, z0 as usize % n);
        Bilinear {
            x: (x0, (x0 + 1) % n),
            z: (z0, (z0 + 1) % n),
            f: (fx, fz),
        }
    }

    /// Mean of `h²` over the patch, m².
    pub fn height_variance(&self) -> f64 {
        let sum: f64 = self
            .displacement
            .iter()
            .map(|d| f64::from(d[1]).powi(2))
            .sum();
        sum / self.displacement.len() as f64
    }
}

/// A bilinear lookup in a cascade's grid: the cell's columns and rows and the place in it.
struct Bilinear {
    x: (usize, usize),
    z: (usize, usize),
    f: (f32, f32),
}

impl Bilinear {
    fn lerp(&self, grid: &[[f32; 4]], n: usize) -> [f32; 4] {
        let ((x0, x1), (z0, z1), (fx, fz)) = (self.x, self.z, self.f);
        let at = |x: usize, z: usize| grid[z * n + x];
        let (a, b, c, d) = (at(x0, z0), at(x1, z0), at(x0, z1), at(x1, z1));
        std::array::from_fn(|ch| {
            let top = a[ch] + (b[ch] - a[ch]) * fx;
            let bottom = c[ch] + (d[ch] - c[ch]) * fx;
            top + (bottom - top) * fz
        })
    }
}

impl FieldGrids {
    /// The displacement texel `(Dx, h, Dz, ∂Dx/∂z)` summed over the cascades at a
    /// reference point: [`Self::sample_reference`]'s displacement and height (the same to
    /// the bit) without the slopes, at half the cost.
    pub fn displacement_reference(&self, reference: DVec2) -> [f32; 4] {
        let mut d = [0.0f32; 4];
        for c in &self.cascades {
            let a = c.sample_displacement(reference);
            for ch in 0..4 {
                d[ch] += a[ch];
            }
        }
        d
    }

    /// [`Self::displacement_reference`] of the texel blend `self·(1 − w) + other·w`, as
    /// [`Self::sample_reference_mix`] blends it.
    pub fn displacement_reference_mix(
        &self,
        other: &FieldGrids,
        w: f32,
        reference: DVec2,
    ) -> [f32; 4] {
        let mut d = [0.0f32; 4];
        for (c, o) in self.cascades.iter().zip(&other.cascades) {
            let (a, x) = (
                c.sample_displacement(reference),
                o.sample_displacement(reference),
            );
            for ch in 0..4 {
                d[ch] += a[ch] + (x[ch] - a[ch]) * w;
            }
        }
        d
    }

    /// Sum of all cascades at a reference point (bilinear), as a surface sample without
    /// velocity (grids carry no time derivative).
    pub fn sample_reference(&self, reference: DVec2) -> crate::SurfaceSample {
        let mut d = [0.0f32; 4];
        let mut g = [0.0f32; 4];
        for c in &self.cascades {
            let (a, b) = c.sample(reference);
            for ch in 0..4 {
                d[ch] += a[ch];
                g[ch] += b[ch];
            }
        }
        crate::SurfaceSample::from_parts(reference, d, g, glam::Vec3::ZERO)
    }

    /// [`Self::sample_reference`] of the texel blend `self·(1 − w) + other·w` (same
    /// layout), without blending the grids: the bilinear samples are blended, which is the
    /// same up to rounding.
    pub fn sample_reference_mix(
        &self,
        other: &FieldGrids,
        w: f32,
        reference: DVec2,
    ) -> crate::SurfaceSample {
        let mut d = [0.0f32; 4];
        let mut g = [0.0f32; 4];
        for (c, o) in self.cascades.iter().zip(&other.cascades) {
            let (a, b) = c.sample(reference);
            let (x, y) = o.sample(reference);
            for ch in 0..4 {
                d[ch] += a[ch] + (x[ch] - a[ch]) * w;
                g[ch] += b[ch] + (y[ch] - b[ch]) * w;
            }
        }
        crate::SurfaceSample::from_parts(reference, d, g, glam::Vec3::ZERO)
    }
}
