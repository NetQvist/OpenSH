//! The sea for executables: a wave field (`opensh-ocean`, ADR 0015) evaluated into grids
//! for the renderer's ocean pass (`documentation/rendering.md`, "Ocean").
//!
//! - **Window**: a [`SeaWorker`] thread runs the FFT (5–12 ms) off the render thread. Each
//!   frame asks for the grids at the frame's time and draws the newest grids available, at
//!   most one request behind.
//! - **Headless**: [`evaluate`] runs synchronously at the exact time, so screenshots are
//!   deterministic.
//!
//! Used by the viewer. The game's `sea.rs` carries the same worker next to its weather
//! mapping; it can switch to this module (candidate, not done yet).
//!
//! [`WaterTables`] turns the data's environment tables into the renderer's
//! [`WaterLook`] (`documentation/rendering.md`, "Ocean", "Water look").

use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use glam::{DVec2, DVec3};
use opensh_ocean::{FieldGrids, OceanParams, SeaState, WaveField};
use opensh_render::{OceanCascade, OceanFrame, Renderer, UnderwaterLook, WaterLook};
use opensh_vfs::Vfs;
use opensh_world::{EnvColors, SeaConstants, SeaRegion};

/// World `(x, z)` unit vector of a compass bearing in radians (north = −z, east = +x).
pub fn compass_xz(bearing: f64) -> DVec2 {
    DVec2::new(bearing.sin(), -bearing.cos())
}

/// Threads for one grid evaluation: half the cores, 1–8 (the render thread keeps the
/// rest). The result does not depend on it.
pub fn field_threads() -> usize {
    std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 8))
}

/// Wave grids at one time.
#[derive(Debug, Clone)]
pub struct SeaGrids {
    /// Time (seconds on the caller's clock).
    pub time: f64,
    /// The sea state they were made for.
    pub sea: SeaState,
    /// The grids (world `(x, z)`).
    pub grids: FieldGrids,
    /// Wall time the evaluation took.
    pub cost: Duration,
}

impl SeaGrids {
    /// Surface height above mean sea level (metres) at world `(x, z)` (bilinear, at the
    /// reference point: horizontal displacement ignored, which is fine for cosmetics).
    pub fn height(&self, at: DVec2) -> f64 {
        f64::from(self.grids.sample_reference(at).height)
    }

    /// The renderer input for a render frame whose local origin is `origin` (world, engine
    /// axes; ADR 0014).
    pub fn ocean_frame(&self, origin: DVec3) -> OceanFrame<'_> {
        OceanFrame {
            cascades: self
                .grids
                .cascades
                .iter()
                .map(|c| OceanCascade {
                    patch_size: c.patch_size,
                    resolution: c.resolution as u32,
                    displacement: &c.displacement,
                    derivatives: &c.derivatives,
                })
                .collect(),
            origin: DVec2::new(origin.x, origin.z),
            sea_level: (-origin.y) as f32,
            wind_speed: self.sea.wind.speed as f32,
        }
    }
}

/// The data's water colours and reflection constants for one sea region: the region's
/// `EnvColors` table and the sky scene's `EnvData`/`EnvSim` (`notes/formats/env.md`).
#[derive(Debug, Clone)]
pub struct WaterTables {
    colors: EnvColors,
    sea: Option<SeaConstants>,
}

impl WaterTables {
    /// Loads the tables of a sea region (land and unknown ids: the default sea). The sea
    /// constants are optional (logged when missing).
    pub fn load(vfs: &Vfs, region: SeaRegion) -> Result<Self> {
        let colors = EnvColors::load(vfs, region).context("environment colours")?;
        let sea = SeaConstants::load(vfs)
            .inspect_err(|e| tracing::warn!("sea constants: {e}"))
            .ok();
        Ok(Self { colors, sea })
    }

    /// From loaded tables.
    pub fn new(colors: EnvColors, sea: Option<SeaConstants>) -> Self {
        Self { colors, sea }
    }

    /// The renderer's water look for weather type `weather` (0..2; the mission's `Clouds`)
    /// at a sun elevation (degrees) and wind speed (m/s):
    /// - colours: `WaterLightColor`, `WaterDarkColor` and `FogColor` of the colour sets
    ///   around the sun's altitude, blended;
    /// - reflectance: `EnvData.ReflBias` straight down, the wind band's `ReflIntensity` at
    ///   grazing angles and `EnvData.FresnelCoef` as the exponent (our reading of the
    ///   names; the band's own `FresnelCoef`, about half, gave far too bright a sea at
    ///   mid distance against the observations). Without the sea constants, the
    ///   renderer's default;
    /// - under water: `UnderwaterFogColor` as the far water's colour relative to the haze,
    ///   with the extinction of `EnvData.Underwater.Fog` ([`UnderwaterLook::from_fog`]).
    pub fn look(&self, weather: usize, sun_elevation_deg: f32, wind_speed: f32) -> WaterLook {
        let set = self.colors.sample(weather, sun_elevation_deg);
        let mut look = WaterLook {
            light: set.water_light,
            dark: set.water_dark,
            haze: set.fog,
            ..WaterLook::default()
        };
        // Under water: the fog colour of the set, the extinction from the sky scene's
        // `Underwater.Fog` density (its third value read as 1/m; Low), else the default.
        let extinction = self
            .sea
            .as_ref()
            .map(|s| s.underwater.fog[2])
            .filter(|c| c.is_finite() && *c > 0.0)
            .unwrap_or(UNDERWATER_EXTINCTION);
        look.underwater = UnderwaterLook::from_fog(set.underwater_fog, set.fog, extinction);
        if let Some(sea) = &self.sea {
            look.reflect_min = sea.refl_bias;
            look.reflect_max = sea.refl_intensity;
            look.fresnel_power = sea.fresnel_coef;
            if let Some(band) = sea.wave_band(wind_speed) {
                look.reflect_max = band.refl_intensity;
            }
        }
        look.sanitized()
    }
}

/// Under-water extinction (1/m) when the sky scene gives none: the stock `Underwater.Fog`
/// density (`notes/formats/env.md`).
pub const UNDERWATER_EXTINCTION: f32 = 0.0121;

/// The colour tables' weather type for the renderer's weather: 0 clear (none, or few
/// clouds), 1 broken cloud, 2 overcast or storm (our mapping; the tables' own selection is
/// not known, `notes/formats/env.md`).
pub fn weather_type(weather: Option<&opensh_render::Weather>) -> usize {
    match weather {
        None => 0,
        Some(w)
            if matches!(
                w.cloud_kind,
                opensh_render::CloudKind::Overcast | opensh_render::CloudKind::Storm
            ) && w.cloud_cover > 0.0 =>
        {
            2
        }
        Some(w) if w.cloud_cover > 0.3 => 1,
        Some(_) => 0,
    }
}

/// Evaluates the sea synchronously at `time` (headless; deterministic).
pub fn evaluate(sea: SeaState, seed: u64, time: f64) -> Result<SeaGrids> {
    let start = Instant::now();
    let field = WaveField::new(OceanParams::new(sea), seed).context("building the wave field")?;
    let grids = field.evaluate(time, field_threads());
    Ok(SeaGrids {
        time,
        sea,
        grids,
        cost: start.elapsed(),
    })
}

/// Uploads grids for a frame at an origin unless that exact pair is already on the GPU.
#[derive(Debug, Default)]
pub struct SeaUpload {
    last: Option<(f64, DVec3)>,
}

impl SeaUpload {
    /// Sets the renderer's ocean for this frame. Returns the wall time spent in
    /// `set_ocean` (zero when skipped).
    pub fn apply(
        &mut self,
        renderer: &mut Renderer,
        grids: &SeaGrids,
        origin: DVec3,
    ) -> Result<Duration> {
        if self.last == Some((grids.time, origin)) {
            return Ok(Duration::ZERO);
        }
        let start = Instant::now();
        renderer.set_ocean(Some(&grids.ocean_frame(origin)))?;
        self.last = Some((grids.time, origin));
        Ok(start.elapsed())
    }

    /// Forgets what was uploaded (after `set_ocean(None)`), so the next `apply` uploads.
    pub fn reset(&mut self) {
        self.last = None;
    }
}

struct Request {
    time: f64,
    sea: SeaState,
    recycle: Option<FieldGrids>,
}

/// The wave-grid worker thread (window mode).
#[derive(Debug)]
pub struct SeaWorker {
    requests: Option<Sender<Request>>,
    results: Receiver<SeaGrids>,
    thread: Option<JoinHandle<()>>,
    in_flight: bool,
    latest: Option<SeaGrids>,
    spare: Option<FieldGrids>,
}

impl SeaWorker {
    /// Starts the thread; the field is built on the first request.
    pub fn spawn(seed: u64) -> Result<Self> {
        let (requests, worker_requests) = mpsc::channel::<Request>();
        let (worker_results, results) = mpsc::channel();
        let threads = field_threads();
        let thread = std::thread::Builder::new()
            .name("sea".into())
            .spawn(move || {
                let _tag = opensh_memtrack::scope(opensh_memtrack::Tag::SEA);
                worker(seed, threads, &worker_requests, &worker_results)
            })
            .context("starting the sea thread")?;
        Ok(Self {
            requests: Some(requests),
            results,
            thread: Some(thread),
            in_flight: false,
            latest: None,
            spare: None,
        })
    }

    /// Takes a finished evaluation if there is one, then asks for `sea` at `time` unless a
    /// request is running or the newest grids are already for it. Returns `true` when new
    /// grids arrived.
    pub fn update(&mut self, sea: SeaState, time: f64) -> bool {
        let arrived = self.poll();
        let current = self
            .latest
            .as_ref()
            .is_some_and(|g| g.time == time && g.sea == sea);
        if !self.in_flight
            && !current
            && let Some(tx) = &self.requests
        {
            let recycle = self.spare.take();
            self.in_flight = tx.send(Request { time, sea, recycle }).is_ok();
        }
        arrived
    }

    /// Blocks up to `timeout` for the first grids (window start).
    pub fn wait_first(&mut self, timeout: Duration) {
        if self.latest.is_some() || !self.in_flight {
            return;
        }
        if let Ok(g) = self.results.recv_timeout(timeout) {
            self.accept(g);
        }
    }

    /// The newest grids.
    pub fn latest(&self) -> Option<&SeaGrids> {
        self.latest.as_ref()
    }

    fn poll(&mut self) -> bool {
        let mut arrived = false;
        loop {
            match self.results.try_recv() {
                Ok(g) => {
                    self.accept(g);
                    arrived = true;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.in_flight = false;
                    self.requests = None;
                    break;
                }
            }
        }
        arrived
    }

    fn accept(&mut self, g: SeaGrids) {
        self.in_flight = false;
        if let Some(old) = self.latest.replace(g) {
            self.spare = Some(old.grids);
        }
    }
}

impl Drop for SeaWorker {
    fn drop(&mut self) {
        self.requests = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn worker(seed: u64, threads: usize, requests: &Receiver<Request>, results: &Sender<SeaGrids>) {
    let mut field: Option<WaveField> = None;
    let mut spare: Option<FieldGrids> = None;
    while let Ok(mut request) = requests.recv() {
        // Only the newest request matters.
        while let Ok(newer) = requests.try_recv() {
            spare = request.recycle.take().or(spare);
            request = newer;
        }
        let start = Instant::now();
        if field.is_none() {
            match WaveField::new(OceanParams::new(request.sea), seed) {
                Ok(f) => field = Some(f),
                Err(e) => {
                    tracing::warn!("no sea: {e}");
                    return;
                }
            }
        }
        let Some(field) = field.as_mut() else { return };
        if field.params().sea != request.sea {
            // Keeps every cell's random numbers: the same surface as a fresh field.
            field.set_sea_state(request.sea);
        }
        let mut grids = request
            .recycle
            .or_else(|| spare.take())
            .unwrap_or_else(|| field.new_grids());
        field.evaluate_into(request.time, &mut grids, threads);
        let out = SeaGrids {
            time: request.time,
            sea: request.sea,
            grids,
            cost: start.elapsed(),
        };
        if results.send(out).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn water_tables_give_the_look() {
        use glam::Vec3;
        use opensh_world::{EnvColorSet, WaveBand};
        let set = |alt: f32, v: f32| EnvColorSet {
            sun_altitude_deg: alt,
            clouds: Vec3::splat(v),
            fog: Vec3::splat(v),
            underwater_fog: Vec3::ZERO,
            sun: Vec3::ONE,
            sun_halo: Vec3::ONE,
            sun_light: Vec3::ONE,
            sun_reflect: Vec3::ONE,
            ambient_light: Vec3::ONE,
            water_light: Vec3::splat(v * 0.3),
            water_dark: Vec3::splat(v * 0.1),
            underwater_up: (Vec3::ZERO, 1.0),
            underwater_down: (Vec3::ZERO, 1.0),
            wake_above: Vec3::ONE,
            wake_under: Vec3::ONE,
            sun_light_multiplication: 1.0,
        };
        let colors = EnvColors {
            weathers: vec![vec![set(90.0, 0.8), set(0.0, 0.4)]],
        };
        let band = |w: f32, refl: f32| WaveBand {
            wind_speed: w,
            scale: [0.0; 4],
            bump_scale: [0.0; 3],
            fresnel_coef: 5.0,
            refl_intensity: refl,
            sea_speed: 0.0,
            wind_coef: 0.0,
        };
        let sea = SeaConstants {
            light_color: Vec3::ONE,
            dark_color: Vec3::ZERO,
            water_opacity: 255,
            fresnel_coef: 10.0,
            refl_intensity: 1.0,
            refl_bias: 0.0,
            fog: [0.0; 3],
            wave_bands: vec![band(0.0, 0.9), band(8.0, 0.7)],
            underwater: Default::default(),
            underwater_fog_z: Vec::new(),
        };
        let t = WaterTables::new(colors.clone(), Some(sea));
        let look = t.look(2, 45.0, 10.0);
        assert!((look.haze.x - 0.6).abs() < 1e-5);
        assert!((look.light.x - 0.18).abs() < 1e-5);
        assert_eq!(look.reflect_max, 0.7);
        assert_eq!(look.fresnel_power, 10.0);
        assert_eq!(look.reflect_min, 0.0);
        // Under water: the fallback extinction in every channel, a black fog colour gives
        // no in-scattering.
        assert_eq!(
            look.underwater.extinction,
            Vec3::splat(UNDERWATER_EXTINCTION)
        );
        assert_eq!(look.underwater.albedo, Vec3::ZERO);
        // Without the sea constants: the renderer's default reflectance.
        let plain = WaterTables::new(colors, None).look(0, 90.0, 3.0);
        assert_eq!(plain.fresnel_power, WaterLook::default().fresnel_power);
        assert_eq!(weather_type(None), 0);
    }

    #[test]
    fn compass_bearings() {
        assert!((compass_xz(0.0) - DVec2::new(0.0, -1.0)).length() < 1e-12);
        assert!((compass_xz(std::f64::consts::FRAC_PI_2) - DVec2::X).length() < 1e-12);
    }

    #[test]
    fn worker_matches_synchronous_evaluation() {
        let sea = SeaState::wind(8.0, compass_xz(0.5));
        let direct = evaluate(sea, 7, 12.5).unwrap();
        let mut w = SeaWorker::spawn(7).unwrap();
        w.update(sea, 12.5);
        w.wait_first(Duration::from_secs(30));
        let got = w.latest().expect("grids");
        assert_eq!(got.time, 12.5);
        for (a, b) in got.grids.cascades.iter().zip(&direct.grids.cascades) {
            assert!(a.displacement == b.displacement && a.derivatives == b.derivatives);
        }
        // Asking again for the same time sends nothing; a new time does.
        assert!(!w.update(sea, 12.5));
        assert!(!w.in_flight);
        w.update(sea, 13.0);
        assert!(w.in_flight);
    }

    #[test]
    fn ocean_frame_follows_the_origin() {
        let mut params = OceanParams::new(SeaState::default());
        for c in &mut params.cascades {
            c.resolution = 16;
        }
        let field = WaveField::new(params, 7).unwrap();
        let sea = SeaGrids {
            time: 0.0,
            sea: SeaState::default(),
            grids: field.evaluate(0.0, 1),
            cost: Duration::ZERO,
        };
        let f = sea.ocean_frame(DVec3::new(1.0e6, -12.0, -3.0e5));
        assert_eq!(f.origin, DVec2::new(1.0e6, -3.0e5));
        assert_eq!(f.sea_level, 12.0);
        assert!(f.validate().is_ok());
        assert!(sea.height(DVec2::new(3.0, 4.0)).is_finite());
    }
}
