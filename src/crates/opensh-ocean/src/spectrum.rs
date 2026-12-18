//! Directional wave spectra from wind and swell (ADR 0015, `documentation/ocean.md`).
//!
//! Public physical-oceanography literature only:
//! - Pierson & Moskowitz (1964), fully developed sea: `S(ω) = α g² ω⁻⁵ exp(−β (ω₀/ω)⁴)`,
//!   `α = 0.0081`, `β = 0.74`, `ω₀ = g / U₁₉.₅`; peak `ω_p = (4β/5)^¼ ω₀ ≈ 0.877 g / U₁₉.₅`.
//!   `U₁₉.₅ ≈ 1.026 U₁₀` (wind at 19.5 m vs 10 m, as given e.g. in Stewart, *Introduction to
//!   Physical Oceanography*, ch. 16).
//! - Hasselmann et al. (1973), JONSWAP, fetch-limited: the PM shape times the peak
//!   enhancement `γ^r`, `r = exp(−(ω − ω_p)² / (2σ²ω_p²))`, `γ = 3.3`, `σ = 0.07 / 0.09`;
//!   peak `ω_p = 22 (g² / (U₁₀ F))^⅓`, energy `g² E / U₁₀⁴ = 1.6·10⁻⁷ gF/U₁₀²` (the same fits
//!   as the coastal-engineering design formulas `H_s = 1.6·10⁻³ √(gF/U²) U²/g`,
//!   `T_p = 0.286 (gF/U²)^⅓ U/g`). `α` is set so the spectrum carries that energy.
//! - Directional spreading `D(θ) = N(s) cos^{2s}(θ/2)` (Longuet-Higgins et al. 1963) with
//!   Mitsuyasu et al. (1975) `s(ω) = s_p (ω/ω_p)^5` below and `s_p (ω/ω_p)^{−2.5}` above the
//!   peak, `s_p = 11.5 (ω_p U₁₀ / g)^{−2.5}`; `N(s) = Γ(s+1) / (2√π Γ(s+½))`.
//! - Deep-water dispersion `ω² = g k` (shallow water is deferred).
//!
//! All spectral maths runs in `f64` once per sea state; only the wave synthesis is `f32`.

use glam::DVec2;
use std::f64::consts::{PI, TAU};

/// Gravitational acceleration used by the wave model, m/s².
pub const GRAVITY: f64 = 9.81;

const PM_ALPHA: f64 = 0.0081;
const PM_BETA: f64 = 0.74;
const U195_PER_U10: f64 = 1.026;
const JONSWAP_GAMMA: f64 = 3.3;

/// How far the wind has blown over open water.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Fetch {
    /// Fully developed sea (Pierson–Moskowitz). The default for the open ocean.
    FullyDeveloped,
    /// Fetch-limited sea (JONSWAP) over this many metres; becomes `FullyDeveloped` once the
    /// fetch is long enough for the peak to reach the Pierson–Moskowitz peak.
    Limited {
        /// Fetch in metres (> 0).
        metres: f64,
    },
    /// The sea of the original's look at this wind (fitted to observations of the original,
    /// `notes/observed/presentation/sea-state.md`): `H_s` and peak wavelength from
    /// [`observed_hs`] and [`observed_peak_wavelength`], JONSWAP shape (`γ = 3.3`). A young,
    /// steep sea: shorter and higher waves than a fully developed sea of the same wind.
    Observed,
}

/// The locally generated wind sea.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WindSea {
    /// Wind speed 10 m above the sea (`U₁₀`), m/s. 0 = no wind sea.
    pub speed: f64,
    /// Direction the wind blows **towards** (and the waves travel), engine horizontal plane
    /// `(x, z)`. Normalised internally; a zero vector means +x.
    pub direction: DVec2,
    /// Fetch.
    pub fetch: Fetch,
}

/// Swell: long waves generated elsewhere, given by their bulk parameters.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Swell {
    /// Significant wave height `H_s = 4√m₀` of the swell alone, m.
    pub significant_height: f64,
    /// Peak period `T_p`, s.
    pub peak_period: f64,
    /// Direction of travel `(x, z)`.
    pub direction: DVec2,
    /// JONSWAP peak enhancement (swell is narrow: 3.3–7 typical).
    pub gamma: f64,
    /// Constant spreading exponent `s` of `cos^{2s}(θ/2)` (swell: 15–75 typical).
    pub spreading: f64,
}

impl Swell {
    /// A swell with typical shape (`γ = 5`, `s = 25`).
    pub fn new(significant_height: f64, peak_period: f64, direction: DVec2) -> Self {
        Self {
            significant_height,
            peak_period,
            direction,
            gamma: 5.0,
            spreading: 25.0,
        }
    }
}

/// The sea state: what the simulation decides (from mission weather) and the ocean turns
/// into a spectrum.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SeaState {
    /// Wind sea.
    pub wind: WindSea,
    /// Optional swell.
    pub swell: Option<Swell>,
}

impl SeaState {
    /// Fully developed wind sea, no swell.
    pub fn wind(speed: f64, direction: DVec2) -> Self {
        Self {
            wind: WindSea {
                speed,
                direction,
                fetch: Fetch::FullyDeveloped,
            },
            swell: None,
        }
    }
}

impl SeaState {
    /// The wind sea of the original's look ([`Fetch::Observed`]), no swell: the game's sea.
    pub fn observed(speed: f64, direction: DVec2) -> Self {
        Self {
            wind: WindSea {
                speed,
                direction,
                fetch: Fetch::Observed,
            },
            swell: None,
        }
    }
}

impl Default for SeaState {
    /// 5 m/s towards +x: the mission editor's default wind speed
    /// (`notes/manual/mission-editor/mission-parameters.md`).
    fn default() -> Self {
        Self::wind(5.0, DVec2::X)
    }
}

/// Significant wave height of a fully developed sea for `U₁₀` (m/s), closed form
/// `4 √(α / 4β) U₁₉.₅² / g ≈ 0.209 U₁₉.₅² / g`.
pub fn pierson_moskowitz_hs(u10: f64) -> f64 {
    let u = U195_PER_U10 * u10;
    4.0 * (PM_ALPHA / (4.0 * PM_BETA)).sqrt() * u * u / GRAVITY
}

/// Peak angular frequency of a fully developed sea, rad/s.
fn pm_peak_omega(u10: f64) -> f64 {
    (0.8 * PM_BETA).powf(0.25) * GRAVITY / (U195_PER_U10 * u10)
}

/// Peak period of a fully developed sea for `U₁₀` (m/s), s.
pub fn pierson_moskowitz_peak_period(u10: f64) -> f64 {
    TAU / pm_peak_omega(u10)
}

/// Fetch-limited significant wave height (JONSWAP energy fit), m. Not capped; see
/// [`Fetch::Limited`] for the switch to a fully developed sea.
pub fn jonswap_hs(u10: f64, fetch_m: f64) -> f64 {
    1.6e-3 * (GRAVITY * fetch_m / (u10 * u10)).sqrt() * u10 * u10 / GRAVITY
}

/// Fetch-limited peak period (JONSWAP peak fit), s.
pub fn jonswap_peak_period(u10: f64, fetch_m: f64) -> f64 {
    TAU / jonswap_peak_omega(u10, fetch_m)
}

fn jonswap_peak_omega(u10: f64, fetch_m: f64) -> f64 {
    22.0 * (GRAVITY * GRAVITY / (u10 * fetch_m)).cbrt()
}

/// The observed sea per wind speed: `(U₁₀ m/s, H_s m, peak wavelength m)`, fitted to the
/// original's sea at the observed wind steps (3, 10 and 15 m/s; between them interpolated,
/// *our fit*; `notes/observed/presentation/sea-state.md`, `documentation/open-values.md`).
const OBSERVED_SEA: [(f64, f64, f64); 8] = [
    (1.0, 0.08, 10.0),
    (3.0, 0.45, 18.0),
    (5.0, 1.1, 32.0),
    (8.0, 2.2, 50.0),
    (10.0, 3.0, 65.0),
    (12.0, 3.8, 76.0),
    (15.0, 5.0, 95.0),
    (20.0, 7.5, 130.0),
];

/// Linear interpolation in [`OBSERVED_SEA`]; below the first row `H_s ∝ U²` at its
/// wavelength, above the last `H_s ∝ U²` and the wavelength `∝ U`.
fn observed_row(u10: f64) -> (f64, f64) {
    let u = u10.max(0.0);
    let (u0, h0, l0) = OBSERVED_SEA[0];
    if u <= u0 {
        return (h0 * (u / u0).powi(2), l0);
    }
    for w in OBSERVED_SEA.windows(2) {
        let ((ua, ha, la), (ub, hb, lb)) = (w[0], w[1]);
        if u <= ub {
            let t = (u - ua) / (ub - ua);
            return (ha + t * (hb - ha), la + t * (lb - la));
        }
    }
    let (un, hn, ln) = OBSERVED_SEA[OBSERVED_SEA.len() - 1];
    (hn * (u / un).powi(2), ln * u / un)
}

/// Significant wave height of the observed sea ([`Fetch::Observed`]) at `U₁₀` (m/s), m.
pub fn observed_hs(u10: f64) -> f64 {
    observed_row(u10).0
}

/// Peak wavelength of the observed sea ([`Fetch::Observed`]) at `U₁₀` (m/s), m.
pub fn observed_peak_wavelength(u10: f64) -> f64 {
    observed_row(u10).1
}

/// Upper limit of the Mitsuyasu peak spreading exponent: the light winds' observed sea is
/// older than its wind, and its crests do not get longer than a swell's.
const OBSERVED_MAX_SPREADING: f64 = 25.0;

/// Wavelength of a deep-water wave of period `t` seconds, m (`g T² / 2π`).
pub fn deep_water_wavelength(period: f64) -> f64 {
    GRAVITY * period * period / TAU
}

#[derive(Debug, Clone, Copy)]
enum Spreading {
    /// Mitsuyasu, frequency dependent, `s_p` at the peak.
    Mitsuyasu { s_peak: f64 },
    /// Constant exponent.
    Constant(f64),
}

/// One peaked part of the spectrum (wind sea or swell).
#[derive(Debug, Clone, Copy)]
struct Part {
    alpha: f64,
    omega_p: f64,
    gamma: f64,
    direction: DVec2,
    spreading: Spreading,
}

impl Part {
    /// `S(ω)`, m²·s.
    fn frequency_density(&self, omega: f64) -> f64 {
        if omega <= 0.0 {
            return 0.0;
        }
        let x = omega / self.omega_p;
        self.alpha * GRAVITY * GRAVITY * self.omega_p.powi(-5) * shape(x, self.gamma)
    }

    fn spreading_exponent(&self, omega: f64) -> f64 {
        match self.spreading {
            Spreading::Constant(s) => s,
            Spreading::Mitsuyasu { s_peak } => {
                let x = omega / self.omega_p;
                if x <= 1.0 {
                    s_peak * x.powi(5)
                } else {
                    s_peak * x.powf(-2.5)
                }
            }
        }
    }

    /// `D(θ)` with `cos θ = k̂ · d`, normalised so `∫ D dθ = 1` over a full turn.
    fn direction_density(&self, cos_theta: f64, omega: f64) -> f64 {
        let s = self.spreading_exponent(omega);
        let half = (0.5 * (1.0 + cos_theta)).max(0.0); // cos²(θ/2)
        spreading_norm(s) * half.powf(s)
    }
}

/// Normalised spectral shape `x⁻⁵ exp(−1.25 x⁻⁴) γ^r(x)` with `x = ω/ω_p`.
fn shape(x: f64, gamma: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    let x4 = x.powi(4);
    let pm = (-1.25 / x4).exp() / (x4 * x);
    // γ = 1: `γ^r` is exactly 1, the Pierson-Moskowitz shape alone.
    let sigma = if x <= 1.0 { 0.07 } else { 0.09 };
    let r = (-(x - 1.0).powi(2) / (2.0 * sigma * sigma)).exp();
    pm * gamma.powf(r)
}

/// `∫₀^∞ shape(x, γ) dx` by Simpson's rule (fixed grid; `γ = 1` gives exactly 1/5).
fn shape_integral(gamma: f64) -> f64 {
    const LO: f64 = 0.2;
    const HI: f64 = 60.0;
    const STEPS: usize = 40_000;
    let h = (HI - LO) / STEPS as f64;
    let mut sum = shape(LO, gamma) + shape(HI, gamma);
    for i in 1..STEPS {
        let w = if i % 2 == 1 { 4.0 } else { 2.0 };
        sum += w * shape(LO + i as f64 * h, gamma);
    }
    sum * h / 3.0
}

/// `N(s) = Γ(s+1) / (2√π Γ(s+½))`, the normaliser of `cos^{2s}(θ/2)` over a full turn.
fn spreading_norm(s: f64) -> f64 {
    (ln_gamma(s + 1.0) - ln_gamma(s + 0.5)).exp() / (2.0 * PI.sqrt())
}

/// `ln Γ(x)` for `x > 0` (Lanczos approximation, g = 7, 9 terms; ~1e-15 relative).
fn ln_gamma(x: f64) -> f64 {
    const G: f64 = 7.0;
    const C: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if x < 0.5 {
        // Reflection: Γ(x) Γ(1−x) = π / sin(πx).
        return (PI / (PI * x).sin()).ln() - ln_gamma(1.0 - x);
    }
    let x = x - 1.0;
    let mut a = C[0];
    for (i, c) in C.iter().enumerate().skip(1) {
        a += c / (x + i as f64);
    }
    let t = x + G + 0.5;
    0.5 * TAU.ln() + (x + 0.5) * t.ln() - t + a.ln()
}

fn unit(v: DVec2) -> DVec2 {
    v.try_normalize().unwrap_or(DVec2::X)
}

/// The directional spectrum of a [`SeaState`]: a sum of peaked parts.
#[derive(Debug, Clone)]
pub struct DirectionalSpectrum {
    parts: Vec<Part>,
}

impl DirectionalSpectrum {
    /// Builds the spectrum. Wind below 0.1 m/s and swell with zero height or period add
    /// nothing; a calm sea is flat.
    pub fn new(sea: &SeaState) -> Self {
        let mut parts = Vec::new();
        let w = &sea.wind;
        if w.speed >= 0.1 {
            let u = w.speed;
            let pm = pm_peak_omega(u);
            let limited = match w.fetch {
                Fetch::Limited { metres } if metres > 0.0 => {
                    let wp = jonswap_peak_omega(u, metres);
                    (wp > pm).then(|| (wp, jonswap_hs(u, metres)))
                }
                Fetch::Observed => {
                    let (hs, wavelength) = observed_row(u);
                    Some(((GRAVITY * TAU / wavelength).sqrt(), hs))
                }
                _ => None,
            };
            let (omega_p, gamma, alpha) = match limited {
                Some((wp, hs)) => {
                    let m0 = (hs / 4.0).powi(2);
                    let alpha = m0 * wp.powi(4) / (GRAVITY * GRAVITY * shape_integral(3.3));
                    (wp, JONSWAP_GAMMA, alpha)
                }
                None => (pm, 1.0, PM_ALPHA),
            };
            parts.push(Part {
                alpha,
                omega_p,
                gamma,
                direction: unit(w.direction),
                spreading: Spreading::Mitsuyasu {
                    s_peak: {
                        let s = 11.5 * (omega_p * u / GRAVITY).powf(-2.5);
                        if w.fetch == Fetch::Observed {
                            s.min(OBSERVED_MAX_SPREADING)
                        } else {
                            s
                        }
                    },
                },
            });
        }
        if let Some(s) = sea.swell
            && s.significant_height > 0.0
            && s.peak_period > 0.0
        {
            let omega_p = TAU / s.peak_period;
            let gamma = s.gamma.max(1.0);
            let m0 = (s.significant_height / 4.0).powi(2);
            parts.push(Part {
                alpha: m0 * omega_p.powi(4) / (GRAVITY * GRAVITY * shape_integral(gamma)),
                omega_p,
                gamma,
                direction: unit(s.direction),
                spreading: Spreading::Constant(s.spreading.max(0.0)),
            });
        }
        Self { parts }
    }

    /// One-dimensional frequency spectrum `S(ω)`, m²·s.
    pub fn frequency_density(&self, omega: f64) -> f64 {
        self.parts.iter().map(|p| p.frequency_density(omega)).sum()
    }

    /// Directional wavenumber spectrum `Ψ(k)` (m⁴) such that the surface variance is
    /// `∫∫ Ψ dk_x dk_z`. `Ψ = S(ω) (dω/dk) D(θ) / k` with deep-water `ω = √(gk)`.
    pub fn wavenumber_density(&self, k: DVec2) -> f64 {
        let kl = k.length();
        if kl <= 0.0 {
            return 0.0;
        }
        let omega = (GRAVITY * kl).sqrt();
        let dw_dk = GRAVITY / (2.0 * omega);
        let dir = k / kl;
        self.parts
            .iter()
            .map(|p| {
                p.frequency_density(omega)
                    * dw_dk
                    * p.direction_density(dir.dot(p.direction), omega)
                    / kl
            })
            .sum()
    }

    /// Zeroth moment `m₀ = ∫ S(ω) dω` (surface variance), m².
    pub fn variance(&self) -> f64 {
        self.parts
            .iter()
            .map(|p| p.alpha * GRAVITY * GRAVITY * p.omega_p.powi(-4) * shape_integral(p.gamma))
            .sum()
    }

    /// Significant wave height `H_s = 4 √m₀`, m.
    pub fn significant_height(&self) -> f64 {
        4.0 * self.variance().sqrt()
    }

    /// Period of the highest peak of `S(ω)`, s; `None` for a calm sea.
    pub fn peak_period(&self) -> Option<f64> {
        let best = self
            .parts
            .iter()
            .map(|p| (self.frequency_density(p.omega_p), p.omega_p))
            .max_by(|a, b| a.0.total_cmp(&b.0))?;
        Some(TAU / best.1)
    }

    /// True if the spectrum has no energy.
    pub fn is_calm(&self) -> bool {
        self.parts.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(a: f64, b: f64) -> f64 {
        (a - b).abs() / b.abs()
    }

    #[test]
    fn ln_gamma_known_values() {
        assert!(ln_gamma(1.0).abs() < 1e-13);
        assert!(ln_gamma(2.0).abs() < 1e-13);
        assert!(rel(ln_gamma(0.5), PI.sqrt().ln()) < 1e-12);
        assert!(rel(ln_gamma(10.0), 362_880f64.ln()) < 1e-12);
    }

    #[test]
    fn shape_integral_of_pm_is_one_fifth() {
        assert!(rel(shape_integral(1.0), 0.2) < 1e-6);
        // JONSWAP's γ = 3.3 adds roughly half the energy again (Goda's
        // approximation 1/(1 − 0.287 ln γ) ≈ 1.52 is within a few per cent).
        let r = shape_integral(3.3) / 0.2;
        assert!((1.45..1.6).contains(&r), "{r}");
    }

    #[test]
    fn spreading_integrates_to_one() {
        for s in [0.3, 1.0, 4.0, 17.0, 80.0] {
            let part = Part {
                alpha: 1.0,
                omega_p: 1.0,
                gamma: 1.0,
                direction: DVec2::X,
                spreading: Spreading::Constant(s),
            };
            let n = 20_000;
            let sum: f64 = (0..n)
                .map(|i| {
                    let th = TAU * (i as f64 + 0.5) / n as f64;
                    part.direction_density(th.cos(), 1.0) * TAU / n as f64
                })
                .sum();
            assert!(rel(sum, 1.0) < 1e-6, "s {s}: {sum}");
        }
    }

    /// Textbook fully developed values: 10 m/s → H_s ≈ 2.2–2.3 m, T_p ≈ 7.5 s;
    /// 20 m/s → H_s ≈ 9 m, T_p ≈ 15 s.
    #[test]
    fn fully_developed_sea_matches_textbook() {
        assert!(rel(pierson_moskowitz_hs(10.0), 2.25) < 0.02);
        assert!(rel(pierson_moskowitz_peak_period(10.0), 7.5) < 0.02);
        assert!(rel(pierson_moskowitz_hs(20.0), 9.0) < 0.02);
        assert!(rel(pierson_moskowitz_peak_period(20.0), 15.0) < 0.02);
        for u in [3.0, 5.0, 10.0, 15.0] {
            let s = DirectionalSpectrum::new(&SeaState::wind(u, DVec2::X));
            assert!(rel(s.significant_height(), pierson_moskowitz_hs(u)) < 1e-5);
            assert!(rel(s.peak_period().unwrap(), pierson_moskowitz_peak_period(u)) < 1e-9);
        }
    }

    /// Design-formula values for U = 10 m/s over 100 km: H_s ≈ 1.62 m, T_p ≈ 6.2 s.
    #[test]
    fn fetch_limited_sea_matches_design_formulas() {
        let mut sea = SeaState::wind(10.0, DVec2::X);
        sea.wind.fetch = Fetch::Limited { metres: 100_000.0 };
        let s = DirectionalSpectrum::new(&sea);
        assert!(rel(s.significant_height(), 1.62) < 0.01);
        assert!(rel(s.peak_period().unwrap(), 6.23) < 0.01);
        // Very long fetch becomes fully developed.
        sea.wind.fetch = Fetch::Limited { metres: 5.0e7 };
        let s = DirectionalSpectrum::new(&sea);
        assert!(rel(s.significant_height(), pierson_moskowitz_hs(10.0)) < 1e-5);
    }

    #[test]
    fn swell_has_requested_height_and_period() {
        let mut sea = SeaState::wind(0.0, DVec2::X);
        sea.swell = Some(Swell::new(2.0, 12.0, DVec2::new(0.0, 1.0)));
        let s = DirectionalSpectrum::new(&sea);
        assert!(rel(s.significant_height(), 2.0) < 1e-6);
        assert!(rel(s.peak_period().unwrap(), 12.0) < 1e-9);
        assert!(DirectionalSpectrum::new(&SeaState::wind(0.0, DVec2::X)).is_calm());
    }

    /// The 2D wavenumber density integrates back to the variance.
    #[test]
    fn wavenumber_density_integrates_to_variance() {
        let s = DirectionalSpectrum::new(&SeaState::wind(10.0, DVec2::new(1.0, 1.0)));
        let (nk, nt) = (4_000, 720);
        let (k0, k1) = (0.005f64, 3.0f64);
        let mut sum = 0.0;
        for i in 0..nk {
            // Log-spaced radial grid: dk = k d(ln k).
            let lk = k0.ln() + (k1 / k0).ln() * (i as f64 + 0.5) / nk as f64;
            let k = lk.exp();
            let dk = k * (k1 / k0).ln() / nk as f64;
            for j in 0..nt {
                let th = TAU * (j as f64 + 0.5) / nt as f64;
                let kv = DVec2::new(th.cos(), th.sin()) * k;
                sum += s.wavenumber_density(kv) * k * dk * TAU / nt as f64;
            }
        }
        assert!(rel(sum, s.variance()) < 0.01, "{sum} vs {}", s.variance());
    }
}
