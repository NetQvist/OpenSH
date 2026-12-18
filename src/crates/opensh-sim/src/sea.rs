//! The simulation's sea (owner: physics; model in `documentation/simulation/sea.md`, "Sea";
//! wave model ADR 0015, `documentation/ocean.md`).
//!
//! [`Sea`] holds the sea state of the scenario (wind from the mission weather) and the seed
//! of its wave field. The field is the same `opensh_ocean::WaveField` the renderer draws:
//! both build it from `(OceanParams::new(sea_state), seed)`, so the hulls ride the waves the
//! player sees. The simulation only needs point queries; it keeps two pruned
//! [`SurfaceSampler`]s, built once on first use and shared read-only between clones of the
//! state (`Arc`): a cheap one ([`SIM_SAMPLER_BUDGET`]) for hulls far from the player and a
//! detailed one ([`DETAIL_SAMPLER_BUDGET`]) for the hulls the player sees up close and for
//! the water over his periscopes.
//!
//! Data: `Sim.cfg [Mech]` `Waves amplitude` (stock 0.5) and `Waves attenuation` (stock 0.03)
//! ([`WaveConfig`], `notes/content/rules/sim.md`).

mod save;

use std::sync::{Arc, OnceLock};

use glam::DVec2;
use opensh_formats::ini::{Comments, Ini};
use opensh_ocean::{
    DirectionalSpectrum, OceanParams, SamplerBudget, SeaState, SurfaceAt, SurfaceSampler, WaveField,
};
use opensh_vfs::Vfs;

use crate::mission::Weather;

/// The simulation's component budget for point queries. Hull motion is driven by the long,
/// high waves, which are the strongest components and are kept first; the dropped ones are
/// short waves that the hull response filters out anyway. 512 components keep 85–89 % of
/// the variance at 3–15 m/s (`documentation/ocean.md`) at a quarter of the default cost.
pub const SIM_SAMPLER_BUDGET: SamplerBudget = SamplerBudget {
    variance_fraction: 0.99,
    max_components: 512,
};

/// The detailed sampler's budget: the sampler's default, 97–99 % of the variance at
/// 3–15 m/s (`documentation/ocean.md`), so the hulls near the player ride and his periscope
/// meets nearly the very waves that are drawn (the cheap one's dropped 11–16 % are an RMS
/// height error of a third of the waves').
pub const DETAIL_SAMPLER_BUDGET: SamplerBudget = SamplerBudget {
    variance_fraction: 0.99,
    max_components: 2048,
};

/// `Sim.cfg [Mech]` wave keys. Defaults are the stock values.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WaveConfig {
    /// `Waves amplitude` (\[0,1\]; stock 0.5, OAE 0.7, GWX 0.5): loaded but not applied. Its
    /// meaning is not known; read as a gain on the hull's response it halved the motion, so
    /// that the hulls no longer rode the waves that are drawn. The hull follows the drawn
    /// sea in full (`documentation/simulation/sea.md`, "Sea").
    pub amplitude: f64,
    /// `Waves attenuation` (>= 0; stock 0.03, OAE 0.06, GWX 0.03): read as an exponential
    /// decay of the wave motion with depth, per metre of the hull's reference-point depth
    /// (`exp(−a·d)`). Assumption: the file gives no unit; 0.03 /m is the wavenumber of a
    /// 210 m wave, the longest waves of the strongest mission wind (15 m/s), whose orbital
    /// motion decays exactly so (`documentation/simulation/sea.md`, "Sea").
    pub attenuation: f64,
}

impl Default for WaveConfig {
    fn default() -> Self {
        Self {
            amplitude: 0.5,
            attenuation: 0.03,
        }
    }
}

impl WaveConfig {
    /// Reads `data/Cfg/Sim.cfg` `[Mech]`; a missing file or key keeps the stock default
    /// (logged). Values are clamped to the file's ranges (`[0,1]`, `>= 0`).
    pub fn load(vfs: &Vfs) -> Self {
        let mut c = Self::default();
        let ini = match vfs.read("data/Cfg/Sim.cfg") {
            Ok(bytes) => Some(Ini::parse(&bytes, Comments::Inline)),
            Err(e) => {
                tracing::warn!("data/Cfg/Sim.cfg: {e}; wave defaults used");
                None
            }
        };
        let set = |key: &str, field: &mut f64| match ini
            .as_ref()
            .and_then(|i| i.section("Mech")?.get_f64(key))
        {
            Some(v) if v.is_finite() => *field = v,
            _ => tracing::warn!("[Mech] {key} missing; default {field} used"),
        };
        set("Waves amplitude", &mut c.amplitude);
        set("Waves attenuation", &mut c.attenuation);
        c.amplitude = c.amplitude.clamp(0.0, 1.0);
        c.attenuation = c.attenuation.max(0.0);
        c
    }

    /// Share of the surface motion that reaches a hull whose reference point is `depth`
    /// metres down (1 at the surface).
    pub fn depth_factor(&self, depth: f64) -> f64 {
        (-self.attenuation * depth.max(0.0)).exp()
    }

    /// [`depth_factor`](Self::depth_factor) in a sea with peak period `peak_period`: each
    /// sea decays at least with its own peak wavenumber `k_p = (2π/T_p)²/g`, so moderate
    /// seas (short waves) lose their motion faster at depth; storms keep the data's value
    /// (`documentation/simulation/physics-review-submarine.md` item 7).
    pub fn depth_factor_in(&self, depth: f64, peak_period: Option<f64>) -> f64 {
        let a = self.attenuation.max(peak_wavenumber(peak_period));
        (-a * depth.max(0.0)).exp()
    }
}

/// Deep-water wavenumber of the peak period, `(2π/T_p)²/g` (1/m; 0 without a period).
pub fn peak_wavenumber(peak_period: Option<f64>) -> f64 {
    match peak_period {
        Some(t) if t > 0.0 => {
            let w = std::f64::consts::TAU / t;
            w * w / 9.81
        }
        _ => 0.0,
    }
}

/// The direction the wind blows towards for a mission `WindHeading` (compass degrees), as a
/// world `(x, z)` unit vector (`x` east, `z` south; ADR 0014). Whether the files' heading is
/// where the wind comes from or where it goes is not known (ADR 0015); it is taken as the
/// direction of travel, the wave model's convention. The game's renderer uses the same
/// mapping (it must, or the hulls ride other waves than the drawn ones).
pub fn wind_direction(heading_deg: f64) -> DVec2 {
    let b = heading_deg.to_radians();
    DVec2::new(b.sin(), -b.cos())
}

/// The sea state for a mission's weather: the observed wind sea (`SeaState::observed`: the
/// original's young, steep sea, `documentation/ocean.md` "Spectrum") at `U₁₀` = `WindSpeed`
/// (m/s; negative or non-finite values become calm), blowing towards [`wind_direction`] of
/// `WindHeading`.
pub fn sea_state(weather: &Weather) -> SeaState {
    let speed = if weather.wind_speed.is_finite() {
        weather.wind_speed.max(0.0)
    } else {
        0.0
    };
    let heading = if weather.wind_heading_deg.is_finite() {
        weather.wind_heading_deg
    } else {
        0.0
    };
    SeaState::observed(speed, wind_direction(heading))
}

/// WMO (Douglas) sea state 0..9 for a significant wave height in metres, interpolated
/// linearly between the code boundaries (0.1, 0.5, 1.25, 2.5, 4, 6, 9, 14 m; 9 from 20 m).
pub fn douglas_sea_state(significant_height: f64) -> f64 {
    const BOUNDS: [f64; 10] = [0.0, 0.1, 0.5, 1.25, 2.5, 4.0, 6.0, 9.0, 14.0, 20.0];
    let h = significant_height.max(0.0);
    for i in 1..BOUNDS.len() {
        if h <= BOUNDS[i] {
            return (i - 1) as f64 + (h - BOUNDS[i - 1]) / (BOUNDS[i] - BOUNDS[i - 1]);
        }
    }
    9.0
}

/// The modelled sea (shared read-only by clones of the state).
struct SeaModel {
    sea_state: SeaState,
    seed: u64,
    significant_height: f64,
    peak_period: Option<f64>,
    /// The cheap and the detailed sampler.
    samplers: OnceLock<Option<[SurfaceSampler; 2]>>,
}

impl SeaModel {
    fn samplers(&self) -> Option<&[SurfaceSampler; 2]> {
        self.samplers
            .get_or_init(|| {
                match WaveField::new(OceanParams::new(self.sea_state), self.seed) {
                    Ok(field) => Some(
                        [SIM_SAMPLER_BUDGET, DETAIL_SAMPLER_BUDGET]
                            .map(|b| SurfaceSampler::new(&field, b)),
                    ),
                    Err(e) => {
                        tracing::warn!("no wave field for the simulation: {e}; calm sea used");
                        None
                    }
                }
                .filter(|s| !s[0].is_empty())
            })
            .as_ref()
    }
}

/// The scenario's sea: sea state, field seed and the wave keys of the data. The default is
/// "not modelled": no wave motion, and sensors keep the game's
/// `SensorEnvironment::sea_state`.
#[derive(Clone, Default)]
pub struct Sea {
    model: Option<Arc<SeaModel>>,
    config: WaveConfig,
}

impl std::fmt::Debug for Sea {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sea")
            .field("sea_state", &self.sea_state())
            .field("seed", &self.seed())
            .field("config", &self.config)
            .finish()
    }
}

impl Sea {
    /// A modelled sea of `sea_state` whose wave field has `seed` (the scenario's
    /// `SimState::seed`, which the renderer uses too). Cheap: the field is built on first
    /// use ([`Sea::prepare`]).
    pub fn new(sea_state: SeaState, seed: u64, config: WaveConfig) -> Self {
        let spectrum = DirectionalSpectrum::new(&sea_state);
        Self {
            model: Some(Arc::new(SeaModel {
                sea_state,
                seed,
                significant_height: spectrum.significant_height(),
                peak_period: spectrum.peak_period(),
                samplers: OnceLock::new(),
            })),
            config,
        }
    }

    /// The sea of a mission's weather ([`sea_state`]).
    pub fn from_weather(weather: &Weather, seed: u64, config: WaveConfig) -> Self {
        Self::new(sea_state(weather), seed, config)
    }

    /// True if a sea state was set (otherwise nothing moves with waves).
    pub fn is_modelled(&self) -> bool {
        self.model.is_some()
    }

    /// The sea state (`None` if not modelled). The renderer builds its field from this and
    /// [`Sea::seed`] with `OceanParams::new`.
    pub fn sea_state(&self) -> Option<SeaState> {
        self.model.as_ref().map(|m| m.sea_state)
    }

    /// Seed of the wave field (`None` if not modelled).
    pub fn seed(&self) -> Option<u64> {
        self.model.as_ref().map(|m| m.seed)
    }

    /// The data's wave keys.
    pub fn config(&self) -> WaveConfig {
        self.config
    }

    /// Replaces the data's wave keys (keeps the field).
    pub fn set_config(&mut self, config: WaveConfig) {
        self.config = config;
    }

    /// Significant wave height `H_s` in metres (0 if not modelled).
    pub fn significant_height(&self) -> f64 {
        self.model.as_ref().map_or(0.0, |m| m.significant_height)
    }

    /// Peak period in seconds (`None` for a calm or unmodelled sea).
    pub fn peak_period(&self) -> Option<f64> {
        self.model.as_ref().and_then(|m| m.peak_period)
    }

    /// WMO sea state 0..9 from `H_s` (`None` if not modelled).
    pub fn douglas_sea_state(&self) -> Option<f64> {
        self.model
            .as_ref()
            .map(|m| douglas_sea_state(m.significant_height))
    }

    /// Unit `(x, z)` vector the dominant waves travel along: the wind's, else the swell's,
    /// else zero.
    pub fn wave_direction(&self) -> DVec2 {
        let Some(m) = &self.model else {
            return DVec2::ZERO;
        };
        let s = m.sea_state;
        if s.wind.speed > 0.0 {
            s.wind.direction.normalize_or_zero()
        } else {
            s.swell
                .map_or(DVec2::ZERO, |w| w.direction.normalize_or_zero())
        }
    }

    /// True if there are waves to ride (modelled, not calm, and the field could be built).
    pub fn has_waves(&self) -> bool {
        self.significant_height() > 0.0 && self.sampler().is_some()
    }

    /// Builds the field now (about 20 ms in a release build) instead of at the first tick
    /// that needs it.
    pub fn prepare(&self) {
        let _ = self.sampler();
    }

    /// The cheap point sampler (`None` for a calm or unmodelled sea).
    pub fn sampler(&self) -> Option<&SurfaceSampler> {
        Some(&self.model.as_ref()?.samplers()?[0])
    }

    /// The detailed point sampler ([`DETAIL_SAMPLER_BUDGET`]; `None` for a calm or
    /// unmodelled sea).
    pub fn detail_sampler(&self) -> Option<&SurfaceSampler> {
        Some(&self.model.as_ref()?.samplers()?[1])
    }

    /// The surface frozen at `time` seconds, cheap sampler (`None` for a calm or unmodelled
    /// sea).
    pub fn surface_at(&self, time: f64) -> Option<SurfaceAt<'_>> {
        Some(self.sampler()?.at(time))
    }

    /// [`Sea::surface_at`] of the detailed sampler.
    pub fn detail_at(&self, time: f64) -> Option<SurfaceAt<'_>> {
        Some(self.detail_sampler()?.at(time))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn douglas_scale() {
        assert_eq!(douglas_sea_state(0.0), 0.0);
        assert!((douglas_sea_state(0.5) - 2.0).abs() < 1e-12);
        assert!((douglas_sea_state(5.0) - 5.5).abs() < 1e-12);
        assert_eq!(douglas_sea_state(30.0), 9.0);
    }

    #[test]
    fn wind_towards_heading() {
        let east = wind_direction(90.0);
        assert!((east.x - 1.0).abs() < 1e-12 && east.y.abs() < 1e-12);
        let north = wind_direction(0.0);
        assert!((north.y + 1.0).abs() < 1e-12);
    }

    #[test]
    fn missions_get_the_observed_sea() {
        // One field for the hulls and the drawn sea: the observed wind sea of the wind.
        let weather = Weather {
            wind_speed: 10.0,
            ..Weather::default()
        };
        let sea = Sea::from_weather(&weather, 3, WaveConfig::default());
        let st = sea.sea_state().unwrap();
        assert_eq!(st.wind.fetch, opensh_ocean::Fetch::Observed);
        assert!((sea.significant_height() - 3.0).abs() < 0.01);
    }

    #[test]
    fn attenuation_per_metre() {
        let c = WaveConfig::default();
        assert_eq!(c.depth_factor(-3.0), 1.0);
        assert!((c.depth_factor(100.0) - (-3.0f64).exp()).abs() < 1e-12);
    }
}
