//! Exposure settings and the auto-exposure math (`documentation/rendering/lighting.md`, "Exposure").
//!
//! The GPU passes (`shaders/exposure.wgsl`) build a luminance histogram of the resolved HDR
//! image, meter it with a trimmed average of log2 luminance and adapt the exposure over
//! time; the tonemap pass reads the result from a small GPU buffer (no CPU readback). The
//! functions here are the CPU copies of that math: they must stay in step with the shader
//! and are what the unit tests check. The renderer's light unit and the scene kinds with
//! their metering: [`units`], [`scene`].

pub mod scene;
pub mod units;

pub use scene::{ExposureScene, MeterFrame, MeterView};

/// Histogram bins (bin 0 holds everything darker than [`HISTOGRAM_MIN_LOG2`]).
pub const HISTOGRAM_BINS: usize = 256;
/// log2 of the darkest luminance with its own bin (relative units; about 1e-6, a moonless
/// night on the renderer's scale, where the noon sun is ≈ 3).
pub const HISTOGRAM_MIN_LOG2: f32 = -20.0;
/// Width of the histogram in EV (log2 units): up to 2^16, above the capped sun disc.
pub const HISTOGRAM_RANGE_LOG2: f32 = 36.0;
/// Middle grey: the metered average is exposed to this value before compensation.
pub const KEY: f32 = 0.18;
/// Largest [`ExposureSettings::center_weight`] (keeps the weighted histogram of a
/// 16384² image below 2^32).
pub const MAX_CENTER_WEIGHT: f32 = 3.0;

/// How the exposure is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExposureMode {
    /// Only `Lighting::exposure` (the multiplier before tonemapping); no exposure passes.
    Manual,
    /// Metered from the frame's luminance histogram, with `Lighting::exposure` as an extra
    /// multiplier on top.
    #[default]
    Auto,
}

/// Exposure control. In [`ExposureMode::Auto`] the exposure (as log2 of the multiplier, in
/// EV) is `clamp(adaptation_strength × (log2(KEY) − metered) + compensation_ev, min_ev,
/// max_ev)`, where `metered` is the centre-weighted average log2 luminance of the pixels
/// between the two percentiles, approached over time when the frame has a delta time
/// (snapped otherwise).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExposureSettings {
    /// Manual or auto exposure.
    pub mode: ExposureMode,
    /// Added to the metered exposure (EV; positive = brighter).
    pub compensation_ev: f32,
    /// Lowest auto exposure (EV, log2 of the multiplier): limits darkening in very bright
    /// scenes.
    pub min_ev: f32,
    /// Highest auto exposure (EV): limits brightening, so night stays dark.
    pub max_ev: f32,
    /// Adaptation rate (1/s, in log space) when the exposure rises (the scene got darker;
    /// the eye adapts to the dark slowly).
    pub brighten_speed: f32,
    /// Adaptation rate (1/s) when the exposure falls (the scene got brighter; fast).
    pub darken_speed: f32,
    /// Share of the darkest pixels left out of the meter (0–1).
    pub low_percentile: f32,
    /// Share of pixels below the brightest ones left out (0–1; e.g. 0.98 ignores the sun
    /// disc and glints).
    pub high_percentile: f32,
    /// Centre-weighted metering: the image centre counts `1 + center_weight` times as much
    /// as the edges (falling off over the inscribed ellipse; 0 = flat average, at most
    /// [`MAX_CENTER_WEIGHT`]).
    pub center_weight: f32,
    /// Share (0–1) of a change in scene brightness (in EV) that the exposure makes up:
    /// 1 brings every scene to the same mid-grey; less keeps dusk and night darker than
    /// day, as the eye sees them.
    pub adaptation_strength: f32,
    /// Ceiling of the metered average, in EV relative to the luminance of the sky just
    /// above the horizon (the mean over all azimuths, supplied per frame by the renderer;
    /// `None` = no ceiling): with the sun up, a view into the sun (its glitter on the sea,
    /// the bright sky round it) meters no brighter than a view of the sea away from it, so
    /// the picture does not darken ([`meter_ceiling_log2`]).
    pub horizon_ceiling_ev: Option<f32>,
    /// Metering weight of the pixels looking above the horizon (0–1; 1 = no difference):
    /// the sky counts less than the sea, the ships and the land, so the picture does not
    /// darken as more sky comes into view ([`pixel_weight`]).
    pub sky_weight: f32,
    /// Share (0–1) of the metered average taken from the expected outdoor level under the
    /// frame's horizon sky ([`ANCHOR_BELOW_HORIZON_EV`], [`anchored`]) instead of from the
    /// pixels: a view filled by the sky or by the sea's glitter meters nearer a normal
    /// view (0 = none; only with a known horizon sky).
    pub anchor_share: f32,
    /// A pixel counts in the meter as at most this many EV over mid-grey at the exposure
    /// applied so far ([`clip_luminance`]): a flash, the sun disc and its glints cannot pull
    /// the meter more than a white wall would (`None` = no clip).
    pub flash_clip_ev: Option<f32>,
}

impl Default for ExposureSettings {
    fn default() -> Self {
        Self::AUTO
    }
}

impl ExposureSettings {
    /// The default: auto-exposure tuned so noon over the sea reads as bright daylight
    /// (about +1 EV over a sea-filled view) while dusk and night stay darker than day
    /// (`documentation/rendering/lighting.md`, "Exposure").
    pub const AUTO: Self = Self {
        mode: ExposureMode::Auto,
        compensation_ev: 0.25,
        min_ev: -4.0,
        max_ev: 10.0,
        brighten_speed: 1.0,
        darken_speed: 3.0,
        low_percentile: 0.15,
        high_percentile: 0.98,
        center_weight: 2.0,
        adaptation_strength: 0.75,
        horizon_ceiling_ev: Some(HORIZON_CEILING_EV),
        sky_weight: SKY_WEIGHT,
        anchor_share: ANCHOR_SHARE,
        flash_clip_ev: Some(FLASH_CLIP_EV),
    };

    /// Manual exposure (only `Lighting::exposure`), the other values as in [`Self::AUTO`].
    pub const MANUAL: Self = Self {
        mode: ExposureMode::Manual,
        ..Self::AUTO
    };

    /// `true` in auto mode.
    pub fn is_auto(&self) -> bool {
        self.mode == ExposureMode::Auto
    }

    /// The settings with every value made usable: finite, `min_ev <= max_ev`, speeds ≥ 0,
    /// `0 <= low < high <= 1` (at least 1 % apart).
    pub fn sanitized(&self) -> Self {
        let finite = |v: f32, d: f32| if v.is_finite() { v } else { d };
        let d = Self::default();
        let min_ev = finite(self.min_ev, d.min_ev);
        let max_ev = finite(self.max_ev, d.max_ev).max(min_ev);
        let low = finite(self.low_percentile, d.low_percentile).clamp(0.0, 0.99);
        let high = finite(self.high_percentile, d.high_percentile).clamp(low + 0.01, 1.0);
        Self {
            mode: self.mode,
            compensation_ev: finite(self.compensation_ev, d.compensation_ev),
            min_ev,
            max_ev,
            brighten_speed: finite(self.brighten_speed, d.brighten_speed).max(0.0),
            darken_speed: finite(self.darken_speed, d.darken_speed).max(0.0),
            low_percentile: low,
            high_percentile: high,
            center_weight: finite(self.center_weight, d.center_weight)
                .clamp(0.0, MAX_CENTER_WEIGHT),
            adaptation_strength: finite(self.adaptation_strength, d.adaptation_strength)
                .clamp(0.0, 1.0),
            horizon_ceiling_ev: self.horizon_ceiling_ev.filter(|v| v.is_finite()),
            sky_weight: finite(self.sky_weight, d.sky_weight).clamp(0.0, 1.0),
            anchor_share: finite(self.anchor_share, d.anchor_share).clamp(0.0, 0.9),
            flash_clip_ev: self.flash_clip_ev.filter(|v| v.is_finite()),
        }
    }
}

/// Default [`ExposureSettings::sky_weight`]. *Our choice*, as a camera's matrix metering
/// does: about a third, so a view half sky, half sea meters mostly on the sea.
pub const SKY_WEIGHT: f32 = 0.35;
/// Sine of the elevation over which a pixel's ray goes from sea to sky in the meter (2°):
/// the horizon line is not a hard cut in the weights.
pub const SKY_FADE_SIN: f32 = 0.035;
/// Default [`ExposureSettings::anchor_share`]. *Our choice*: enough that a view filled by
/// the sky moves the exposure about a third less than the pixels alone would.
pub const ANCHOR_SHARE: f32 = 0.3;
/// The expected metered level of an outdoor view, in EV below the luminance of the sky just
/// above the horizon: a view of the sea away from the sun meters 1.7–2.1 EV below it
/// (`documentation/rendering/lighting.md`, "Ceiling into the sun"); the middle of that.
pub const ANCHOR_BELOW_HORIZON_EV: f32 = 1.85;
/// Default [`ExposureSettings::flash_clip_ev`]. *Our choice*: 4 EV over mid-grey is about
/// 1.5 EV past the tone curve's white, so ordinary highlights meter as they are.
pub const FLASH_CLIP_EV: f32 = 4.0;

/// A pixel's luminance as the meter counts it: at most `clip_ev` EV over [`KEY`] at the
/// exposure `prev_ev` applied so far (`None` for either: as it is).
pub fn clip_luminance(luminance: f32, prev_ev: Option<f32>, clip_ev: Option<f32>) -> f32 {
    match (prev_ev, clip_ev) {
        (Some(e), Some(c)) => luminance.min((KEY.log2() - e + c).exp2()),
        _ => luminance,
    }
}

/// The metered average with the expected level `anchor` (log2 luminance) mixed in at
/// `share`; `None` for the anchor leaves it as metered.
pub fn anchored(metered_log2: f32, anchor_log2: Option<f32>, share: f32) -> f32 {
    match anchor_log2 {
        Some(a) => metered_log2 + (a - metered_log2) * share.clamp(0.0, 1.0),
        None => metered_log2,
    }
}

/// Default [`ExposureSettings::horizon_ceiling_ev`]. *Our fit* to the daylight comparison
/// with the original (`notes/observed/presentation/daylight.md`): its picture keeps one
/// brightness looking into the sun and away from it; ours metered a view of the sea away
/// from the sun 1.7–2.1 EV below the horizon sky, and one into the sun only 0.1–0.6 below,
/// so the glitter darkened the whole picture by about 1.1 EV. At −1.5 the hull looking into
/// the sun (08, 16, 18 h) matches the original's within about 10 levels; at −1.85 (the views
/// away from the sun) it came out brighter than the original's.
pub const HORIZON_CEILING_EV: f32 = -1.5;
/// How far (EV) the ceiling rises as the sun's glitter fades ([`glitter_weight`] 1 → 0):
/// enough to leave a low sun's or an overcast sky's metering alone.
pub const CEILING_FADE_EV: f32 = 3.0;
/// Sun heights (sine of the elevation) over which the ceiling fades in: none with the sun
/// below 2°, full from 12° (*our fit*: at sunrise and sunset the original's picture is
/// darker into the sun, and the meter is left as it was).
pub const GLITTER_SUN_SIN: (f32, f32) = (0.0349, 0.2079);

/// How much the sun's glitter can brighten a view (0–1): the sun's height
/// ([`GLITTER_SUN_SIN`], smooth) times the mean share of the sun the clouds let through.
pub fn glitter_weight(sun_sin: f32, sun_transmittance: f32) -> f32 {
    let (lo, hi) = GLITTER_SUN_SIN;
    opensh_core::math::smoothstep(lo, hi, sun_sin) * sun_transmittance.clamp(0.0, 1.0)
}

/// The ceiling of the metered log2 luminance for a horizon sky of luminance `horizon` and a
/// [`glitter_weight`]; `None` without one (no setting, no sky, under water, no glitter).
pub fn meter_ceiling_log2(horizon: f32, glitter: f32, s: &ExposureSettings) -> Option<f32> {
    let ev = s.horizon_ceiling_ev?;
    (horizon > 0.0 && horizon.is_finite() && glitter > 0.0)
        .then(|| horizon.log2() + ev + CEILING_FADE_EV * (1.0 - glitter.clamp(0.0, 1.0)))
}

/// The tonemap's filmic curve on a grey input (`tonemap.wgsl` `rrt_odt_fit`: the fit's
/// matrices keep greys grey), linear in, linear display out.
pub fn tone_curve(v: f32) -> f32 {
    let v = v.max(0.0);
    v * (v + 0.024_578_6) / (v * (0.983_729 * v + 0.432_951) + 0.238_081)
}

/// The grey input of [`tone_curve`] that shows as the linear display value `y` (`y` at
/// most 0.98, below the curve's white).
pub fn tone_curve_inverse(y: f32) -> f32 {
    // y (b v² + c v + d) = v² + a v, solved for the positive root.
    let (a, b, c, d) = (0.024_578_6, 0.983_729, 0.432_951, 0.238_081);
    let y = y.clamp(0.0, 0.98);
    let qa = y * b - 1.0;
    let qb = y * c - a;
    let qc = y * d;
    let disc = (qb * qb - 4.0 * qa * qc).max(0.0);
    ((-qb - disc.sqrt()) / (2.0 * qa)).max(0.0)
}

/// The exposure multiplier that shows a colour of display luminance `display` (linear,
/// `0..1`: a data colour, which is a display colour) drawn at radiance luminance `radiance`
/// as stored, through the tonemap's curve; `None` for a radiance of 0 or less.
pub fn display_exposure(display: f32, radiance: f32) -> Option<f32> {
    (radiance > 0.0 && radiance.is_finite()).then(|| tone_curve_inverse(display) / radiance)
}

/// The local tone step (`tonemap.wgsl` `local_tone`, `documentation/rendering/lighting.md`,
/// "Local tone"): where a pixel's neighbourhood (the bloom chain's blur, exposed) lies more
/// than its dead zone below or above the frame's own level (the metered average at the
/// exposure applied; mid-grey without a meter), the pixel is pulled back by `strength` of
/// the excess, at most `max_ev` (on the scene, before the bloom's glare is laid over it).
/// A mild local exposure: what stands far above the frame's level is held down and what
/// lies far below it lifted, while the frame's brightness (a dark night, a bright noon)
/// stays the global exposure's. Needs the bloom chain (none with bloom off), and
/// is off in rooms (their baked light is shown as stored) and in secondary views.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalTone {
    /// Share of the excess taken back (0 = off).
    pub strength: f32,
    /// The dead zone below the frame's level (EV): a darker neighbourhood is lifted.
    pub dark_dead_ev: f32,
    /// The dead zone above the frame's level (EV): a brighter neighbourhood is held down.
    /// Wider than the dark one, so the sky (about 1.5–2 EV over a sea view's level) stays
    /// as the data's sky colours show it.
    pub bright_dead_ev: f32,
    /// The largest change (EV).
    pub max_ev: f32,
}

impl LocalTone {
    /// The default. *Our choice*: a third of the excess beyond 1.5 EV below or 2.5 EV
    /// above the frame's level, at most 1 EV.
    pub const DEFAULT: Self = Self {
        strength: 0.35,
        dark_dead_ev: 1.5,
        bright_dead_ev: 2.5,
        max_ev: 1.0,
    };
    /// No local tone step.
    pub const OFF: Self = Self {
        strength: 0.0,
        ..Self::DEFAULT
    };
}

impl Default for LocalTone {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The local tone step's change (EV) for a neighbourhood of exposed luminance `local` in a
/// frame whose exposed level is `level`.
pub fn local_tone_ev(local: f32, level: f32, t: &LocalTone) -> f32 {
    let d = local.max(1e-8).log2() - level.max(1e-8).log2();
    let dead = if d > 0.0 {
        t.bright_dead_ev
    } else {
        t.dark_dead_ev
    };
    let excess = d.signum() * (d.abs() - dead).max(0.0);
    (-t.strength * excess).clamp(-t.max_ev, t.max_ev)
}

/// Histogram bin of a luminance: 0 below the range (and for zero, negative or NaN), else
/// 1..=255 spread evenly over log2 luminance.
pub fn histogram_bin(luminance: f32) -> usize {
    if luminance.is_nan() || luminance <= HISTOGRAM_MIN_LOG2.exp2() {
        return 0;
    }
    let t = (luminance.log2() - HISTOGRAM_MIN_LOG2) / HISTOGRAM_RANGE_LOG2;
    let steps = (HISTOGRAM_BINS - 1) as f32;
    1 + (t * steps).floor().clamp(0.0, steps - 1.0) as usize
}

/// Metering weight of pixel `(x, y)` in a `width`×`height` image, in half steps: 2 at
/// and outside the edge of the inscribed ellipse, up to `2 + 2 × center_weight` at the
/// centre, times [`ExposureSettings::sky_weight`] as far as the pixel looks above the
/// horizon (`sky`, 0–1, [`MeterView::sky_share`]), at least 1 (integers, so the histogram
/// sums are exact and order-independent).
pub fn pixel_weight(
    (x, y): (u32, u32),
    (width, height): (u32, u32),
    center_weight: f32,
    (sky, sky_weight): (f32, f32),
) -> u32 {
    let d = |p: u32, n: u32| (p as f32 + 0.5) / n as f32 * 2.0 - 1.0;
    let (dx, dy) = (d(x, width), d(y, height));
    let falloff = (1.0 - (dx * dx + dy * dy)).max(0.0);
    let base = 2.0 + (2.0 * center_weight * falloff).round();
    let sky = sky.clamp(0.0, 1.0);
    (base * (1.0 - sky * (1.0 - sky_weight.clamp(0.0, 1.0))))
        .round()
        .max(1.0) as u32
}

/// log2 luminance a bin stands for: its centre (bin 0: the bottom of the range).
pub fn bin_log2(bin: usize) -> f32 {
    if bin == 0 {
        return HISTOGRAM_MIN_LOG2;
    }
    let steps = (HISTOGRAM_BINS - 1) as f32;
    HISTOGRAM_MIN_LOG2 + (bin as f32 - 0.5) / steps * HISTOGRAM_RANGE_LOG2
}

/// Average log2 luminance of the pixels between the `low` and `high` percentiles (pixel
/// shares 0–1), walking the bins in order; `None` for an empty histogram.
pub fn trimmed_mean_log2(histogram: &[u32], low: f32, high: f32) -> Option<f32> {
    let total: f32 = histogram.iter().map(|&c| c as f32).sum();
    let (lo, hi) = (total * low, total * high);
    let (mut acc, mut sum, mut weight) = (0.0f32, 0.0f32, 0.0f32);
    for (bin, &count) in histogram.iter().enumerate() {
        let start = acc;
        acc += count as f32;
        let take = (acc.min(hi) - start.max(lo)).max(0.0);
        sum += take * bin_log2(bin);
        weight += take;
    }
    (weight > 0.0).then(|| sum / weight)
}

/// Target exposure (EV) for a metered average log2 luminance.
pub fn target_ev(metered_log2: f32, s: &ExposureSettings) -> f32 {
    (s.adaptation_strength * (KEY.log2() - metered_log2) + s.compensation_ev)
        .clamp(s.min_ev, s.max_ev)
}

/// One adaptation step from `current` towards `target` (both EV) over `dt` seconds:
/// exponential in log space, `brighten_speed` when rising, `darken_speed` when falling.
pub fn adapt(current: f32, target: f32, dt: f32, s: &ExposureSettings) -> f32 {
    let speed = if target > current {
        s.brighten_speed
    } else {
        s.darken_speed
    };
    current + (target - current) * (1.0 - (-dt.max(0.0) * speed).exp())
}

/// The exposure state on the GPU after a frame, read back with
/// [`crate::Renderer::read_exposure`] (tests, tools; blocking).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExposureReading {
    /// Exposure applied (EV, log2 of the multiplier; `Lighting::exposure` comes on top).
    pub exposure_ev: f32,
    /// Metered (trimmed average) log2 luminance of the frame.
    pub metered_log2: f32,
    /// Exposure the adaptation moves towards (EV).
    pub target_ev: f32,
}

impl ExposureReading {
    /// The same state for a frame stored `2^ev` times brighter (an under-water frame's
    /// pre-exposure, `documentation/rendering/under-water.md`, "Exposure"): the metered
    /// level rises by `ev`, the exposure and its target fall by it, the picture stays.
    pub fn rebased(self, ev: f32) -> Self {
        Self {
            exposure_ev: self.exposure_ev - ev,
            metered_log2: self.metered_log2 + ev,
            target_ev: self.target_ev - ev,
        }
    }
}

#[cfg(test)]
mod tests;
