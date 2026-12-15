//! The ocean wave model shared by simulation and rendering (ADR 0015,
//! `documentation/ocean.md`).
//!
//! A directional wave spectrum (Pierson–Moskowitz / JONSWAP with Mitsuyasu spreading, plus
//! optional swell) is sampled on a few periodic cascades with seeded random phases. The
//! renderer evaluates the cascades by inverse FFT into GPU-ready grids
//! ([`WaveField::evaluate_into`]); the simulation queries points directly from the same
//! components ([`SurfaceSampler`]). Both are deterministic in `(params, seed, time)`, use no
//! platform transcendentals in the time evolution, and do not depend on thread count.
//!
//! | Module | Content |
//! |--------|---------|
//! | [`spectrum`] | Sea state, spectra, `H_s` / `T_p` helpers |
//! | [`field`] | Cascades, FFT evaluation, grids |
//! | [`surface`] | Direct point queries for the simulation |
//! | [`fft`] | Radix-2 complex FFT (`f32`, fixed order) |
//! | `rng`, `trig` | Counter-based Gaussian numbers; reproducible `sin`/`cos` in turns |
//!
//! Frame: engine frame (ADR 0011), +Y up; the wave plane is `(x, z)`.
#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod fft;
pub mod field;
mod rng;
pub mod spectrum;
pub mod surface;
mod trig;

pub use field::{CascadeConfig, CascadeGrids, FieldGrids, OceanError, OceanParams, WaveField};
pub use spectrum::{
    DirectionalSpectrum, Fetch, SeaState, Swell, WindSea, observed_hs, observed_peak_wavelength,
};
pub use surface::{SamplerBudget, SurfaceAt, SurfaceSample, SurfaceSampler};

#[cfg(test)]
mod tests;
