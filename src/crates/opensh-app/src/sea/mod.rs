//! The sea for executables: a wave field (`opensh-ocean`) evaluated into grids
//! for the renderer's ocean pass (`documentation/rendering/ocean/README.md`, "Ocean").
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
//! [`WaterLook`] (`documentation/rendering/ocean/water-look.md`, "Ocean", "Water look").

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use glam::{DVec2, DVec3};
use opensh_core::sea_scale::{SeaScale, length_levels};
use opensh_ocean::{FieldGrids, OceanParams, SeaState, WaveField};
use opensh_render::{
    OceanBlend, OceanCascade, OceanFrame, OceanSet, OceanTexels, Renderer, UnderwaterLook,
    WaterLook,
};
use opensh_vfs::Vfs;
use opensh_world::{EnvColorSet, EnvColors, SeaConstants, SeaRegion};

mod worker;

pub use worker::*;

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
    /// `origin` (world, engine axes). For a blend use [`SeaUpload`].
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
    /// - reflectance: the wind band's `ReflIntensity` scales the reflection's rise towards
    ///   grazing angles and `EnvData.ReflBias` (scaled, [`REFLECT_BIAS_SCALE`]) is added on
    ///   top at every angle, not a floor (`documentation/rendering/ocean/water-look.md`);
    ///   `EnvData.FresnelCoef` is the rise's exponent (our reading of the names; the band's
    ///   own `FresnelCoef`, about half, gave far too bright a sea at mid distance against
    ///   the observations). Without the sea constants, the renderer's default;
    /// - under water: `UnderwaterFogColor` as the far water's colour, the fade by distance
    ///   of `EnvData.Underwater.Fog`'s start and end, and `UnderwaterUpColor` /
    ///   `UnderwaterDownColor` as the tint ([`UnderwaterLook::from_fog`],
    ///   [`UnderwaterLook::with_fade`], [`UnderwaterLook::with_tint`]).
    pub fn look(&self, weather: usize, sun_elevation_deg: f32, wind_speed: f32) -> WaterLook {
        self.look_of(&self.colors.sample(weather, sun_elevation_deg), wind_speed)
    }

    /// [`Self::look`] of a colour set of the table (as sampled, or darkened by the rain,
    /// `storm_look::storm_colors`).
    pub fn look_of(&self, set: &EnvColorSet, wind_speed: f32) -> WaterLook {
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
        // Under water (`documentation/rendering/under-water/water-volume.md`): the set's fog colour
        // as the far water, the fade by distance from the sky scene's `Underwater.Fog` start
        // and end (tens of metres; A), the set's up and down colours as the tint (A?). The
        // fog's third value is a packed colour, not a density, and like `UpLight` and
        // `DownLight` only a start value the tables replace (A?): not used.
        let mut underwater = UnderwaterLook::from_fog(set.underwater_fog, UNDERWATER_EXTINCTION)
            .with_tint(set.underwater_up, set.underwater_down);
        if let Some(fog) = self.sea.as_ref().map(|s| s.underwater.fog)
            && fog[0].is_finite()
            && fog[1] > fog[0]
        {
            underwater = underwater.with_fade(fog[0], fog[1]);
        }
        look.underwater = underwater;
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

/// How much of `EnvData.ReflBias` is the reflectance added at every angle (our fit: 0 stock,
/// 0.027 GWX, 0.5 OAE). Read as the reflectance itself, OAE's 0.5 turns the whole sea into a
/// pale mirror of the sky; as a tenth of it the sea keeps its dark body colour looking down
/// and still brightens a little (0.05 straight down, water's own is about 0.02). OpenSH
/// adds `ReflBias` as it stands (`documentation/rendering/ocean/water-look.md`); its scale
/// against our reflectance is unknown, so this fit stays until an OAE sea is observed.
pub const REFLECT_BIAS_SCALE: f32 = 0.1;

/// Under-water extinction (1/m): only the shape of the glow along a ray that meets the
/// surface (*our choice*, the value once read from `Underwater.Fog`'s third value, which is a
/// packed colour; A?).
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

#[cfg(test)]
mod tests;
