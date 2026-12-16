//! The sea for executables: a wave field (`opensh-ocean`, ADR 0015) evaluated into grids
//! for the renderer's ocean pass (`documentation/rendering/ocean.md`, "Ocean").
//!
//! - **Window**: a [`SeaWorker`] thread runs the FFT (5–12 ms) off the render thread and
//!   prepares each grid set for the GPU ([`OceanSet`]: mips, texels in the GPU's format,
//!   variance tables). Each frame asks for grids ahead of the frame's time and shows the
//!   two sets around it blended: on the GPU for the drawn sea (only frames that draw it),
//!   per sample for the heights ([`SeaGrids::sample_reference`]).
//! - **Headless**: [`evaluate`] runs synchronously at the exact time, so screenshots are
//!   deterministic; the game's still shows those grids through [`SeaWorker::fixed`].
//!
//! Used by the viewer. The game's `sea.rs` carries the same worker next to its weather
//! mapping; it can switch to this module (candidate, not done yet).
//!
//! [`WaterTables`] turns the data's environment tables into the renderer's
//! [`WaterLook`] (`documentation/rendering/ocean.md`, "Ocean", "Water look").

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use glam::{DVec2, DVec3};
use opensh_core::sea_scale::{SeaScale, length_levels};
use opensh_ocean::{FieldGrids, OceanParams, SeaState, WaveField};
use opensh_render::{
    OceanBlend, OceanCascade, OceanFrame, OceanSet, OceanTexels, OceanUploader, Renderer,
    UnderwaterLook, WaterLook,
};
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

/// Wave grids at one time: one evaluated set, or the blend of two sets around it (the
/// worker's sets bracketing the shown time, [`SeaWorker::present`]).
#[derive(Debug, Clone)]
pub struct SeaGrids {
    /// Time (seconds on the caller's clock).
    pub time: f64,
    /// The sea state they were made for.
    pub sea: SeaState,
    /// Wall time the evaluation took.
    pub cost: Duration,
    /// The grids (world `(x, z)`), or the first of the two blended.
    grids: Arc<FieldGrids>,
    /// The second set's grids and its weight, when blended.
    toward: Option<(Arc<FieldGrids>, f32)>,
    /// The sets prepared for the GPU (`None`: not prepared; the second when blended).
    sets: Option<(Arc<OceanSet>, Option<Arc<OceanSet>>)>,
    /// The field's height scale by position (the weather's fronts, `opensh_core::sea_scale`;
    /// uniform by default): samples are scaled by it, and the renderer draws with it.
    scale: Arc<SeaScale>,
}

impl SeaGrids {
    /// One evaluated set.
    pub fn new(time: f64, sea: SeaState, grids: FieldGrids, cost: Duration) -> Self {
        Self {
            time,
            sea,
            cost,
            grids: Arc::new(grids),
            toward: None,
            sets: None,
            scale: Arc::default(),
        }
    }

    /// These grids with the height scale by position `scale`.
    pub fn with_scale(mut self, scale: Arc<SeaScale>) -> Self {
        self.scale = scale;
        self
    }

    /// The height scale by position the samples and the drawn sea follow.
    pub fn scale(&self) -> &Arc<SeaScale> {
        &self.scale
    }

    /// Surface height above mean sea level (metres) at world `(x, z)` (bilinear, at the
    /// reference point: horizontal displacement ignored, which is fine for cosmetics).
    pub fn height(&self, at: DVec2) -> f64 {
        f64::from(self.sample_reference(at).height)
    }

    /// The surface at a reference point ([`FieldGrids::sample_reference`]) of these grids,
    /// blended when they are a blend, as the sea of the scale there: the field at its
    /// wave-length levels (`opensh_core::sea_scale::length_levels`), as the renderer draws it.
    #[expect(
        clippy::float_cmp,
        reason = "the field's own level exactly, and an unused second level"
    )]
    pub fn sample_reference(&self, reference: DVec2) -> opensh_ocean::SurfaceSample {
        let sample = |p: DVec2| match &self.toward {
            Some((b, w)) => self.grids.sample_reference_mix(b, *w, p),
            None => self.grids.sample_reference(p),
        };
        let [(l0, a0), (l1, a1)] = length_levels(self.scale.at(reference));
        if a1 == 0.0 && l0 == 1.0 {
            return scaled(sample(reference), a0 as f32);
        }
        let first = level_sample(sample(reference / l0), l0, a0);
        let out = if a1 == 0.0 {
            first
        } else {
            sum_samples(first, level_sample(sample(reference / l1), l1, a1))
        };
        opensh_ocean::SurfaceSample { reference, ..out }
    }

    /// The surface's horizontal displacement `(Dx, Dz)` and height at a reference point:
    /// those of [`Self::sample_reference`] (the same to the bit) without its slopes and
    /// normal, at half the cost (finding the surface over a point, `surface()` in the
    /// game's effects, samples the grids four times a point).
    #[expect(
        clippy::float_cmp,
        reason = "the neutral scale exactly: nothing to scale"
    )]
    pub fn displacement_reference(&self, reference: DVec2) -> (glam::Vec2, f32) {
        let at = |p: DVec2| match &self.toward {
            Some((b, w)) => self.grids.displacement_reference_mix(b, *w, p),
            None => self.grids.displacement_reference(p),
        };
        let [(l0, a0), (l1, a1)] = length_levels(self.scale.at(reference));
        if a1 == 0.0 && l0 == 1.0 {
            let d = at(reference);
            let (shift, height) = (glam::Vec2::new(d[0], d[2]), d[1]);
            let k = a0 as f32;
            return if k == 1.0 {
                (shift, height)
            } else {
                (shift * k, height * k)
            };
        }
        let mut sum = (glam::Vec2::ZERO, 0.0);
        for (l, a) in [(l0, a0), (l1, a1)] {
            if a != 0.0 {
                let d = at(reference / l);
                let k = a as f32;
                sum.0 += glam::Vec2::new(d[0], d[2]) * k;
                sum.1 += d[1] * k;
            }
        }
        sum
    }

    /// Whether these are two sets blended.
    pub fn is_blend(&self) -> bool {
        self.toward.is_some()
    }

    /// The renderer input of the (first) grids for a render frame whose local origin is
    /// `origin` (world, engine axes; ADR 0014). For a blend use [`SeaUpload`].
    pub fn ocean_frame(&self, origin: DVec3) -> OceanFrame<'_> {
        frame_of(&self.grids, &self.sea, origin)
    }

    /// The GPU blend for a render frame at `origin`, when the sets were prepared in
    /// `texels`.
    fn ocean_blend(&self, origin: DVec3, texels: OceanTexels) -> Option<OceanBlend> {
        let (a, b) = self.sets.as_ref()?;
        let (b, w) = match (b, &self.toward) {
            (Some(b), Some((_, w))) => (Arc::clone(b), *w),
            (None, None) => (Arc::clone(a), 0.0),
            _ => return None,
        };
        (a.texels() == texels && b.texels() == texels).then(|| OceanBlend {
            a: Arc::clone(a),
            b,
            w,
            origin: DVec2::new(origin.x, origin.z),
            sea_level: (-origin.y) as f32,
        })
    }
}

/// `sample` with its heights and displacements scaled by `k` (the sea by position): the
/// slopes scale with them, the normal tilts by `k`, and the Jacobian's departure from 1
/// scales by `k` (exact to first order).
#[expect(
    clippy::float_cmp,
    reason = "the neutral scale exactly: nothing to scale"
)]
fn scaled(sample: opensh_ocean::SurfaceSample, k: f32) -> opensh_ocean::SurfaceSample {
    if k == 1.0 {
        return sample;
    }
    let n = sample.normal;
    opensh_ocean::SurfaceSample {
        displacement: sample.displacement * k,
        height: sample.height * k,
        slope: sample.slope * k,
        normal: glam::Vec3::new(n.x * k, n.y, n.z * k)
            .try_normalize()
            .unwrap_or(glam::Vec3::Y),
        velocity: sample.velocity * k,
        jacobian: 1.0 + (sample.jacobian - 1.0) * k,
        ..sample
    }
}

/// One wave-length level's share of the surface: `sample`, taken at the reference point /
/// `length`, with its heights and displacements times `amplitude` and its slopes, normal
/// tilt and the Jacobian's departure from 1 times `amplitude / length`
/// (`opensh_core::sea_scale::length_levels`).
fn level_sample(
    sample: opensh_ocean::SurfaceSample,
    length: f64,
    amplitude: f64,
) -> opensh_ocean::SurfaceSample {
    let (a, g) = (amplitude as f32, (amplitude / length) as f32);
    let n = sample.normal;
    opensh_ocean::SurfaceSample {
        displacement: sample.displacement * a,
        height: sample.height * a,
        slope: sample.slope * g,
        normal: glam::Vec3::new(n.x * g, n.y, n.z * g)
            .try_normalize()
            .unwrap_or(glam::Vec3::Y),
        velocity: sample.velocity * a,
        jacobian: 1.0 + (sample.jacobian - 1.0) * g,
        ..sample
    }
}

/// Two levels' shares ([`level_sample`]) added: heights, displacements, slopes and
/// velocities summed, the normals' tilts summed, the Jacobians' departures from 1 summed.
fn sum_samples(
    a: opensh_ocean::SurfaceSample,
    b: opensh_ocean::SurfaceSample,
) -> opensh_ocean::SurfaceSample {
    let tilt = |n: glam::Vec3| glam::Vec2::new(n.x, n.z) / n.y.max(1e-6);
    let t = tilt(a.normal) + tilt(b.normal);
    opensh_ocean::SurfaceSample {
        displacement: a.displacement + b.displacement,
        height: a.height + b.height,
        slope: a.slope + b.slope,
        normal: glam::Vec3::new(t.x, 1.0, t.y)
            .try_normalize()
            .unwrap_or(glam::Vec3::Y),
        velocity: a.velocity + b.velocity,
        jacobian: a.jacobian + b.jacobian - 1.0,
        ..a
    }
}

/// The renderer input of `grids` at `origin`.
fn frame_of<'a>(grids: &'a FieldGrids, sea: &SeaState, origin: DVec3) -> OceanFrame<'a> {
    OceanFrame {
        cascades: grids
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
        wind_speed: sea.wind.speed as f32,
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

    /// The region's colour table.
    pub fn colors(&self) -> &EnvColors {
        &self.colors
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
    /// - under water: `UnderwaterFogColor` as the far water's colour, with the extinction
    ///   of `EnvData.Underwater.Fog` ([`UnderwaterLook::from_fog`]).
    pub fn look(&self, weather: usize, sun_elevation_deg: f32, wind_speed: f32) -> WaterLook {
        let set = self.colors.sample(weather, sun_elevation_deg);
        let mut look = WaterLook {
            light: set.water_light,
            dark: set.water_dark,
            haze: set.fog,
            ambient: set.ambient_light,
            sun: set.sun_light,
            clouds: set.clouds,
            wake: set.wake_above,
            wake_under: set.wake_under,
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
        look.underwater = UnderwaterLook::from_fog(set.underwater_fog, extinction);
        if let Some(sea) = &self.sea {
            look.reflect_min = sea.refl_bias * REFLECT_BIAS_SCALE;
            look.reflect_max = sea.refl_intensity;
            look.fresnel_power = sea.fresnel_coef;
            if let Some(band) = sea.wave_band(wind_speed) {
                look.reflect_max = band.refl_intensity;
            }
        }
        look.sanitized()
    }
}

/// How much of `EnvData.ReflBias` is the reflectance straight down (our fit: 0 stock, 0.027
/// GWX, 0.5 OAE). Read as the reflectance itself, OAE's 0.5 turns the whole sea into a pale
/// mirror of the sky; as a tenth of it the sea keeps its dark body colour looking down and
/// still brightens a little (0.05 straight down, water's own is about 0.02).
pub const REFLECT_BIAS_SCALE: f32 = 0.1;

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
    Ok(SeaGrids::new(time, sea, grids, start.elapsed()))
}

/// Uploads grids for a frame at an origin unless that exact pair is already on the GPU.
#[derive(Debug, Default)]
pub struct SeaUpload {
    last: Option<(f64, DVec3)>,
    /// The grids blended here when a blend has no prepared sets (kept between frames).
    scratch: Option<FieldGrids>,
}

impl SeaUpload {
    /// Sets the renderer's ocean for this frame: the sets prepared on the worker (cheap;
    /// the renderer copies and blends them on the GPU when it draws the sea), else the
    /// grids prepared here. Returns the wall time spent (zero when skipped).
    pub fn apply(
        &mut self,
        renderer: &mut Renderer,
        grids: &SeaGrids,
        origin: DVec3,
    ) -> Result<Duration> {
        renderer.set_sea_scale(Arc::clone(&grids.scale));
        if self.last == Some((grids.time, origin)) {
            return Ok(Duration::ZERO);
        }
        let start = Instant::now();
        match grids.ocean_blend(origin, renderer.ocean_texels()) {
            Some(blend) => renderer.set_ocean_blend(Some(blend))?,
            None => match &grids.toward {
                // A blend without prepared sets: blended here.
                Some((b, w)) => {
                    let out = self.scratch.get_or_insert_with(|| (*grids.grids).clone());
                    if !blend_grids(out, &grids.grids, b, *w) {
                        *out = (*grids.grids).clone();
                        if !blend_grids(out, &grids.grids, b, *w) {
                            *out = (**b).clone();
                        }
                    }
                    renderer.set_ocean(Some(&frame_of(out, &grids.sea, origin)))?;
                }
                None => renderer.set_ocean(Some(&grids.ocean_frame(origin)))?,
            },
        }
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
    /// Prepare the set for this renderer's GPU.
    uploader: Option<OceanUploader>,
}

/// Most grid sets held for blending: those after the shown time and the last one before
/// it (more only when time stands still).
const SEA_SETS: usize = 8;
/// How far ahead of the shown time a request asks, in mean evaluation turnarounds (request
/// sent → grids taken by a frame). The newest set must stay ahead of the shown time until
/// the next one arrives, two turnarounds later at worst (frame quantisation makes them
/// uneven); 3 leaves a margin.
pub const LEAD_TURNAROUNDS: f64 = 3.0;
/// At least this many recent worst turnarounds ahead (uneven evaluation times under load).
pub const LEAD_PEAKS: f64 = 2.2;
/// The remembered worst turnaround decays over this time (seconds).
const PEAK_MEMORY: f64 = 30.0;
/// Weight of a new turnaround in its average.
const TURNAROUND_SMOOTHING: f64 = 0.2;
/// Longest turnaround taken into the average (seconds).
const MAX_TURNAROUND: f64 = 0.25;

/// When the window asks the sea worker for grids, on wall times in seconds (pure, so the
/// timing is testable on a fake clock).
#[derive(Debug, Clone, Default)]
pub struct SeaPacer {
    /// Wall time the running request was sent.
    sent: Option<f64>,
    /// Mean turnaround (seconds).
    turnaround: f64,
    /// Recent worst turnaround (seconds, decaying over [`PEAK_MEMORY`]) and when it was
    /// last updated.
    peak: (f64, f64),
}

impl SeaPacer {
    /// A request is running.
    pub fn busy(&self) -> bool {
        self.sent.is_some()
    }

    /// Mean turnaround of a request (seconds; 0 before the first).
    pub fn turnaround(&self) -> f64 {
        self.turnaround
    }

    /// The running request's grids were taken at wall time `wall`.
    pub fn arrived(&mut self, wall: f64) {
        if let Some(s) = self.sent.take() {
            let t = (wall - s).clamp(0.0, MAX_TURNAROUND);
            let (peak, at) = self.peak;
            self.peak = (
                (peak * (-(wall - at).max(0.0) / PEAK_MEMORY).exp()).max(t),
                wall,
            );
            self.turnaround = if self.turnaround > 0.0 {
                self.turnaround + TURNAROUND_SMOOTHING * (t - self.turnaround)
            } else {
                t
            };
        }
    }

    /// The running request is lost (the worker stopped).
    pub fn cancel(&mut self) {
        self.sent = None;
    }

    /// The time to ask for at wall time `wall` when the shown time is `time` at `rate`
    /// simulated seconds per wall second, unless a request runs or `newest` (the newest
    /// grids' time) already is that time. Marks the request sent. The lead is
    /// [`LEAD_TURNAROUNDS`] mean or [`LEAD_PEAKS`] worst recent turnarounds, the larger;
    /// the requested times are at least a fifth of the lead apart.
    #[expect(
        clippy::float_cmp,
        reason = "the very set already asked for (the same time value)"
    )]
    pub fn request(&mut self, wall: f64, time: f64, rate: f64, newest: Option<f64>) -> Option<f64> {
        if self.busy() {
            return None;
        }
        let ahead = if rate > 0.0 && rate.is_finite() {
            rate * (LEAD_TURNAROUNDS * self.turnaround).max(LEAD_PEAKS * self.peak.0)
        } else {
            0.0
        };
        let want = time + ahead;
        // Spread the sets over the lead so that those ahead fit in [`SEA_SETS`] (the
        // worker rests in between).
        let spacing = ahead / (SEA_SETS - 3) as f64;
        if newest.is_some_and(|n| n == want || (ahead > 0.0 && want - n < spacing)) {
            return None;
        }
        self.sent = Some(wall);
        Some(want)
    }
}

/// The grid sets to show at `time` from sets at `times` (ascending): `(i, j, w)` blends set
/// `i` with weight `1 − w` and set `j` with `w`. Outside the sets: the nearest one.
pub fn bracket(times: &[f64], time: f64) -> Option<(usize, usize, f32)> {
    let last = times.len().checked_sub(1)?;
    if time <= times[0] {
        return Some((0, 0, 0.0));
    }
    if time >= times[last] {
        return Some((last, last, 0.0));
    }
    let j = times.iter().position(|&t| t > time)?;
    let i = j - 1;
    let w = ((time - times[i]) / (times[j] - times[i])) as f32;
    Some((i, j, w))
}

/// Whether two grid sets have the same layout (cascades and their sizes).
fn same_layout(x: &FieldGrids, y: &FieldGrids) -> bool {
    x.cascades.len() == y.cascades.len()
        && x.cascades.iter().zip(&y.cascades).all(|(p, q)| {
            p.displacement.len() == q.displacement.len()
                && p.derivatives.len() == q.derivatives.len()
        })
}

/// Writes `a·(1 − w) + b·w` of every texel into `out` (same layout). Returns `false` (and
/// writes nothing) when the layouts differ.
pub fn blend_grids(out: &mut FieldGrids, a: &FieldGrids, b: &FieldGrids, w: f32) -> bool {
    if !same_layout(out, a) || !same_layout(a, b) {
        return false;
    }
    let mix = |o: &mut [[f32; 4]], x: &[[f32; 4]], y: &[[f32; 4]]| {
        for ((o, x), y) in o.iter_mut().zip(x).zip(y) {
            for k in 0..4 {
                o[k] = x[k] + (y[k] - x[k]) * w;
            }
        }
    };
    // One thread: about 1 ms for 3 × 256² (only a fallback now: the window blends on the
    // GPU and per sample).
    for ((o, x), y) in out.cascades.iter_mut().zip(&a.cascades).zip(&b.cascades) {
        mix(&mut o.displacement, &x.displacement, &y.displacement);
        mix(&mut o.derivatives, &x.derivatives, &y.derivatives);
    }
    true
}

/// The wave-grid worker thread (window mode).
#[derive(Debug)]
pub struct SeaWorker {
    requests: Option<Sender<Request>>,
    results: Receiver<SeaGrids>,
    thread: Option<JoinHandle<()>>,
    /// Wall-clock origin of the pacer's times.
    epoch: Instant,
    pacer: SeaPacer,
    /// Finished grids, ascending in time (at most [`SEA_SETS`]).
    sets: VecDeque<SeaGrids>,
    /// The blend shown ([`SeaWorker::present`]).
    shown: Option<SeaGrids>,
    spare: Vec<FieldGrids>,
    /// What the worker prepares the sets for the GPU with (`None`: no sets).
    uploader: Option<OceanUploader>,
    /// The height scale by position given to the grids shown ([`SeaWorker::set_scale`]).
    scale: Arc<SeaScale>,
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
            epoch: Instant::now(),
            pacer: SeaPacer::default(),
            sets: VecDeque::new(),
            shown: None,
            spare: Vec::new(),
            uploader: None,
            scale: Arc::default(),
        })
    }

    /// A worker without a thread holding `grids` only (a still: the game's headless
    /// screenshot evaluates its sea synchronously with [`evaluate`] and shows it through the
    /// same scene as the window): [`SeaWorker::present`] and [`SeaWorker::latest`] give
    /// those grids, nothing is ever asked for.
    pub fn fixed(grids: SeaGrids) -> Self {
        // The sender is dropped at once: polling finds the channel closed and stops asking.
        let (_, results) = mpsc::channel();
        Self {
            requests: None,
            results,
            thread: None,
            epoch: Instant::now(),
            pacer: SeaPacer::default(),
            sets: VecDeque::from([grids]),
            shown: None,
            spare: Vec::new(),
            uploader: None,
            scale: Arc::default(),
        }
    }

    /// Prepares the following sets for the GPU with `uploader` (the renderer's
    /// [`Renderer::ocean_uploader`]; `None`: not at all, the render thread then prepares
    /// the grids it shows).
    pub fn set_uploader(&mut self, uploader: Option<OceanUploader>) {
        self.uploader = uploader;
    }

    fn wall(&self) -> f64 {
        self.epoch.elapsed().as_secs_f64()
    }

    /// Takes a finished evaluation if there is one, then asks for `sea` at `time` unless a
    /// request is running or the newest grids are already for it. Returns `true` when new
    /// grids arrived. [`SeaWorker::latest`] is then the newest grids (the viewer).
    pub fn update(&mut self, sea: SeaState, time: f64) -> bool {
        let arrived = self.poll();
        while self.sets.len() > 1 {
            self.retire_oldest();
        }
        self.shown = None;
        self.ask(sea, time, 0.0);
        arrived
    }

    /// For a smoothly running clock (the game window): takes finished evaluations, asks
    /// for `sea` ahead of `time` by [`LEAD_TURNAROUNDS`] mean turnarounds at `rate`
    /// simulated seconds per wall second, and makes [`SeaWorker::latest`] the grids at
    /// exactly `time`, blended from the two finished sets around it (the nearest set when
    /// the worker is late). Returns `true` when new grids arrived.
    pub fn present(&mut self, sea: SeaState, time: f64, rate: f64) -> bool {
        let arrived = self.poll();
        self.ask(sea, time, rate);
        self.compose(time);
        if let Some(shown) = &mut self.shown {
            shown.scale = Arc::clone(&self.scale);
        }
        arrived
    }

    /// The height scale by position for the grids shown from the next
    /// [`SeaWorker::present`] on (the snapshot's, `opensh_sim` `weather::local_sea`).
    pub fn set_scale(&mut self, scale: Arc<SeaScale>) {
        self.scale = scale;
    }

    /// Sends a request when the pacer wants one.
    fn ask(&mut self, sea: SeaState, time: f64, rate: f64) {
        let wall = self.wall();
        let newest = self.sets.back().filter(|g| g.sea == sea).map(|g| g.time);
        let Some(tx) = &self.requests else { return };
        if let Some(want) = self.pacer.request(wall, time, rate, newest) {
            let recycle = self.spare.pop();
            if tx
                .send(Request {
                    time: want,
                    sea,
                    recycle,
                    uploader: self.uploader.clone(),
                })
                .is_err()
            {
                self.pacer.cancel();
            }
        }
    }

    /// Makes `shown` the grids at `time`: the two sets around it and the weight (nothing
    /// is blended here: the GPU blends the drawn sea, samples blend per query).
    #[expect(
        clippy::float_cmp,
        reason = "the set already shown (the same time value)"
    )]
    fn compose(&mut self, time: f64) {
        // Keep one set at or before the shown time (the blend shown lets go of its sets,
        // so their buffers can be recycled).
        if self.sets.len() > 2 && self.sets[1].time <= time {
            self.shown = None;
        }
        while self.sets.len() > 2 && self.sets[1].time <= time {
            self.retire_oldest();
        }
        let times: Vec<f64> = self.sets.iter().map(|g| g.time).collect();
        let Some((i, j, w)) = bracket(&times, time) else {
            return;
        };
        let (a, b) = (&self.sets[i], &self.sets[j]);
        let at = if i == j { a.time } else { time };
        if self
            .shown
            .as_ref()
            .is_some_and(|s| s.time == at && s.sea == b.sea)
        {
            return;
        }
        let cost = self.sets.back().map_or(Duration::ZERO, |g| g.cost);
        let set = |g: &SeaGrids| g.sets.as_ref().map(|(s, _)| Arc::clone(s));
        self.shown = Some(if i == j || !same_layout(&a.grids, &b.grids) {
            // One set (or sets that cannot blend: the newer one).
            let one = if i == j { a } else { b };
            SeaGrids {
                time: at,
                ..one.clone()
            }
        } else {
            SeaGrids {
                time: at,
                sea: b.sea,
                cost,
                grids: Arc::clone(&a.grids),
                toward: Some((Arc::clone(&b.grids), w)),
                sets: set(a).zip(set(b)).map(|(x, y)| (x, Some(y))),
                scale: Arc::clone(&self.scale),
            }
        });
    }

    /// Blocks up to `timeout` for the first grids (window start).
    pub fn wait_first(&mut self, timeout: Duration) {
        if !self.sets.is_empty() || !self.pacer.busy() {
            return;
        }
        if let Ok(g) = self.results.recv_timeout(timeout) {
            self.accept(g);
        }
    }

    /// The grids to show: after [`SeaWorker::present`] the blend at its time, else the
    /// newest grids.
    pub fn latest(&self) -> Option<&SeaGrids> {
        self.shown.as_ref().or(self.sets.back())
    }

    /// Mean wall time from a request to its grids being taken (seconds).
    pub fn turnaround(&self) -> f64 {
        self.pacer.turnaround()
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
                    self.pacer.cancel();
                    self.requests = None;
                    break;
                }
            }
        }
        arrived
    }

    fn accept(&mut self, g: SeaGrids) {
        self.pacer.arrived(self.wall());
        // Older than every set held: time went back (a new state), the others no longer
        // apply. Otherwise in time order (a shorter lead can ask for an earlier time).
        if self.sets.front().is_some_and(|f| g.time < f.time) {
            while !self.sets.is_empty() {
                self.retire_oldest();
            }
        }
        let at = self
            .sets
            .iter()
            .position(|s| s.time > g.time)
            .unwrap_or(self.sets.len());
        self.sets.insert(at, g);
        while self.sets.len() > SEA_SETS {
            self.retire_oldest();
        }
    }

    fn retire_oldest(&mut self) {
        if let Some(old) = self.sets.pop_front()
            && let Ok(grids) = Arc::try_unwrap(old.grids)
        {
            self.keep_spare(grids);
        }
    }

    fn keep_spare(&mut self, grids: FieldGrids) {
        if self.spare.len() < 2 {
            self.spare.push(grids);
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
    // The last set prepared: the next one carries its mixed moments (exact blends).
    let mut prev: Option<Arc<OceanSet>> = None;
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
        // The set for the GPU (mips, texels, variance tables), here rather than on the
        // render thread.
        let set = request.uploader.as_ref().and_then(|u| {
            let frame = frame_of(&grids, &request.sea, DVec3::ZERO);
            OceanSet::build(&frame, u, prev.as_deref())
                .inspect_err(|e| tracing::warn!("sea set: {e}"))
                .ok()
                .map(Arc::new)
        });
        prev.clone_from(&set);
        let mut out = SeaGrids::new(request.time, request.sea, grids, start.elapsed());
        out.sets = set.map(|s| (s, None));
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
            fog_distances: Vec::new(),
        };
        let t = WaterTables::new(colors.clone(), Some(sea));
        let look = t.look(2, 45.0, 10.0);
        assert!((look.haze.x - 0.6).abs() < 1e-5);
        assert!((look.light.x - 0.18).abs() < 1e-5);
        assert_eq!(look.reflect_max, 0.7);
        assert_eq!(look.fresnel_power, 10.0);
        assert_eq!(look.reflect_min, 0.0);
        // OAE's bias of 0.5 is a tenth of that straight down, not a half-mirror sea.
        let mut biased = t;
        biased.sea.as_mut().unwrap().refl_bias = 0.5;
        let look = biased.look(2, 45.0, 10.0);
        assert!((look.reflect_min - 0.05).abs() < 1e-6);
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
        assert!(!w.pacer.busy());
        w.update(sea, 13.0);
        assert!(w.pacer.busy());
    }

    #[test]
    fn fixed_worker_shows_its_grids_and_asks_for_nothing() {
        let mut params = OceanParams::new(SeaState::default());
        for c in &mut params.cascades {
            c.resolution = 16;
        }
        let field = WaveField::new(params, 7).unwrap();
        let grids = SeaGrids::new(
            4.0,
            SeaState::default(),
            field.evaluate(4.0, 1),
            Duration::ZERO,
        );
        let mut w = SeaWorker::fixed(grids);
        assert_eq!(w.latest().map(|g| g.time), Some(4.0));
        // Any shown time gives the one set (nothing to blend, nothing asked for).
        assert!(!w.present(SeaState::default(), 9.0, 1.0));
        assert_eq!(
            w.latest().map(|g| (g.time, g.is_blend())),
            Some((4.0, false))
        );
        assert!(!w.pacer.busy());
    }

    #[test]
    fn ocean_frame_follows_the_origin() {
        let mut params = OceanParams::new(SeaState::default());
        for c in &mut params.cascades {
            c.resolution = 16;
        }
        let field = WaveField::new(params, 7).unwrap();
        let sea = SeaGrids::new(
            0.0,
            SeaState::default(),
            field.evaluate(0.0, 1),
            Duration::ZERO,
        );
        let f = sea.ocean_frame(DVec3::new(1.0e6, -12.0, -3.0e5));
        assert_eq!(f.origin, DVec2::new(1.0e6, -3.0e5));
        assert_eq!(f.sea_level, 12.0);
        assert!(f.validate().is_ok());
        assert!(sea.height(DVec2::new(3.0, 4.0)).is_finite());
    }

    /// Fake clock: frames at `fps` ± 15 % (3 % hitches of 30 ms), evaluations taking
    /// `cost` ± 50 % (a loaded machine), the shown time running at `rate`. Returns the
    /// fraction of frames whose grids are blended at exactly the shown time, and the
    /// largest gap (wall seconds) between shown time and the grids' time.
    fn fake_sea(fps: f64, cost: f64, rate: f64) -> (f64, f64) {
        let mut seed = 7u64;
        let mut rnd = move || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut pacer = SeaPacer::default();
        let mut times: Vec<f64> = Vec::new();
        let mut running: Option<(f64, f64)> = None; // (done at, time)
        let (mut wall, mut exact, mut frames, mut worst) = (0.0, 0, 0, 0.0f64);
        while wall < 20.0 {
            let mut dt = (0.85 + 0.3 * rnd()) / fps;
            if rnd() < 0.03 {
                dt += 0.03;
            }
            wall += dt;
            let shown = 100.0 + rate * wall;
            if let Some((done, t)) = running
                && done <= wall
            {
                pacer.arrived(wall);
                let at = times.iter().position(|&s| s > t).unwrap_or(times.len());
                times.insert(at, t);
                if times.len() > SEA_SETS {
                    times.remove(0);
                }
                while times.len() > 2 && times[1] <= shown {
                    times.remove(0);
                }
                running = None;
            }
            if let Some(t) = pacer.request(wall, shown, rate, times.last().copied()) {
                running = Some((wall + cost * (0.5 + rnd()), t));
            }
            if wall < 2.0 {
                continue;
            }
            frames += 1;
            let (i, j, _) = bracket(&times, shown).expect("sets");
            if i != j || times[i] == shown {
                exact += 1;
            } else {
                worst = worst.max((shown - times[i]).abs() / rate);
            }
        }
        (f64::from(exact) / f64::from(frames), worst)
    }

    #[test]
    fn requests_ahead_keep_the_shown_time_between_sets() {
        for fps in [60.0, 144.0] {
            for cost in [0.008, 0.02] {
                for rate in [1.0, 8.0] {
                    let (exact, worst) = fake_sea(fps, cost, rate);
                    assert!(
                        exact > 0.97,
                        "{fps} Hz, {cost} s, ×{rate}: {exact} exact, worst {worst}"
                    );
                }
            }
        }
    }

    #[test]
    fn bracket_and_blend() {
        assert_eq!(bracket(&[], 1.0), None);
        assert_eq!(bracket(&[1.0, 2.0, 4.0], 0.5), Some((0, 0, 0.0)));
        assert_eq!(bracket(&[1.0, 2.0, 4.0], 3.0), Some((1, 2, 0.5)));
        assert_eq!(bracket(&[1.0, 2.0, 4.0], 9.0), Some((2, 2, 0.0)));
        let mut params = OceanParams::new(SeaState::default());
        for c in &mut params.cascades {
            c.resolution = 16;
        }
        let field = WaveField::new(params, 7).unwrap();
        let (a, b) = (field.evaluate(1.0, 1), field.evaluate(1.5, 1));
        let mut out = field.new_grids();
        assert!(blend_grids(&mut out, &a, &b, 0.25));
        let (x, y, o) = (
            a.cascades[1].displacement[5][1],
            b.cascades[1].displacement[5][1],
            out.cascades[1].displacement[5][1],
        );
        assert!((o - (0.75 * x + 0.25 * y)).abs() < 1e-5);
        // A blend shown without blending the grids samples like the blended grids.
        let (sa, sb) = (
            SeaGrids::new(1.0, SeaState::default(), a, Duration::ZERO),
            SeaGrids::new(1.5, SeaState::default(), b, Duration::ZERO),
        );
        let shown = SeaGrids {
            time: 1.125,
            toward: Some((Arc::clone(&sb.grids), 0.25)),
            ..sa.clone()
        };
        assert!(shown.is_blend() && !sa.is_blend());
        for p in [DVec2::new(3.0, 4.0), DVec2::new(-17.5, 260.25)] {
            let (got, want) = (shown.sample_reference(p), out.sample_reference(p));
            assert!((got.height - want.height).abs() < 1e-5);
            assert!((got.normal - want.normal).length() < 1e-5);
        }
        // The displacement and height alone are those of the full sample, to the bit:
        // one set, a blend, and scaled by position.
        let scale = Arc::new(opensh_core::sea_scale::SeaScale::around(
            DVec2::ZERO,
            |p: DVec2| 1.0 + 0.3 * (p.x / 400.0).sin(),
        ));
        let scaled = shown.clone().with_scale(scale);
        for g in [&sa, &shown, &scaled] {
            for p in [DVec2::new(3.0, 4.0), DVec2::new(-17.5, 260.25)] {
                let full = g.sample_reference(p);
                assert_eq!(
                    g.displacement_reference(p),
                    (full.displacement, full.height)
                );
            }
        }
    }
}
