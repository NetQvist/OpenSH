//! Exposure settings and the auto-exposure math (`documentation/rendering/lighting.md`, "Exposure").
//!
//! The GPU passes (`shaders/exposure.wgsl`) build a luminance histogram of the resolved HDR
//! image, meter it with a trimmed average of log2 luminance and adapt the exposure over
//! time; the tonemap pass reads the result from a small GPU buffer (no CPU readback). The
//! functions here are the CPU copies of that math: they must stay in step with the shader
//! and are what the unit tests check.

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
        }
    }
}

/// Relative luminance of linear Rec. 709 RGB.
pub fn luminance(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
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
/// centre (integers, so the histogram sums are exact and order-independent).
pub fn pixel_weight(x: u32, y: u32, width: u32, height: u32, center_weight: f32) -> u32 {
    let d = |p: u32, n: u32| (p as f32 + 0.5) / n as f32 * 2.0 - 1.0;
    let (dx, dy) = (d(x, width), d(y, height));
    let falloff = (1.0 - (dx * dx + dy * dy)).max(0.0);
    2 + (2.0 * center_weight * falloff).round() as u32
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bins_cover_the_range() {
        assert_eq!(histogram_bin(0.0), 0);
        assert_eq!(histogram_bin(-1.0), 0);
        assert_eq!(histogram_bin(f32::NAN), 0);
        assert_eq!(histogram_bin(1e-9), 0);
        assert_eq!(histogram_bin(1e9), HISTOGRAM_BINS - 1);
        assert_eq!(histogram_bin(f32::INFINITY), HISTOGRAM_BINS - 1);
        // Monotonic, and a bin's centre lands in that bin.
        let mut last = 0;
        for i in -200..=160 {
            let l = (i as f32 * 0.1).exp2();
            let b = histogram_bin(l);
            assert!(b >= last);
            last = b;
        }
        for b in 1..HISTOGRAM_BINS {
            assert_eq!(histogram_bin(bin_log2(b).exp2()), b, "bin {b}");
        }
    }

    #[test]
    fn centre_weighs_more_and_fits_in_u32() {
        assert_eq!(pixel_weight(0, 0, 100, 100, 3.0), 2);
        assert_eq!(pixel_weight(50, 50, 101, 101, 3.0), 8);
        assert_eq!(pixel_weight(50, 50, 101, 101, 0.0), 2);
        assert!(pixel_weight(30, 50, 101, 101, 2.0) > pixel_weight(10, 50, 101, 101, 2.0));
        let max = u64::from(pixel_weight(0, 0, 1, 1, MAX_CENTER_WEIGHT));
        assert!(16384u64 * 16384 * max <= u64::from(u32::MAX));
    }

    #[test]
    fn trimmed_mean_ignores_the_tails() {
        let mut h = [0u32; HISTOGRAM_BINS];
        let mid = histogram_bin(0.25);
        h[0] = 10; // black pixels
        h[mid] = 70;
        h[HISTOGRAM_BINS - 1] = 20; // the sun
        let m = trimmed_mean_log2(&h, 0.1, 0.8).unwrap();
        assert!((m - bin_log2(mid)).abs() < 1e-5, "{m}");
        // Without trimming, the tails pull the mean.
        let all = trimmed_mean_log2(&h, 0.0, 1.0).unwrap();
        assert!((all - bin_log2(mid)).abs() > 0.1);
        assert_eq!(trimmed_mean_log2(&[0; HISTOGRAM_BINS], 0.1, 0.9), None);
        // Fractional boundaries split a bin.
        let mut h = [0u32; HISTOGRAM_BINS];
        h[10] = 1;
        h[20] = 1;
        let m = trimmed_mean_log2(&h, 0.25, 1.0).unwrap();
        // 25 % of 2 pixels: half of the first one is left out.
        let expect = (0.5 * bin_log2(10) + bin_log2(20)) / 1.5;
        assert!((m - expect).abs() < 1e-5);
    }

    #[test]
    fn darker_scenes_get_more_exposure_within_limits() {
        let s = ExposureSettings::default();
        assert!(target_ev(-6.0, &s) > target_ev(-2.0, &s));
        assert_eq!(target_ev(-30.0, &s), s.max_ev);
        assert_eq!(target_ev(20.0, &s), s.min_ev);
        // At mid-grey only the compensation is left.
        assert!((target_ev(KEY.log2(), &s) - s.compensation_ev).abs() < 1e-6);
        // Partial adaptation: a scene 4 EV darker gets 4 × strength EV more.
        let d = target_ev(-8.0, &s) - target_ev(-4.0, &s);
        assert!((d - 4.0 * s.adaptation_strength).abs() < 1e-5, "{d}");
    }

    #[test]
    fn adaptation_is_exponential_and_asymmetric() {
        let s = ExposureSettings::default();
        assert_eq!(adapt(0.0, 2.0, 0.0, &s), 0.0);
        let up = adapt(0.0, 2.0, 0.1, &s);
        let down = adapt(0.0, -2.0, 0.1, &s);
        assert!(up > 0.0 && up < 2.0);
        assert!(-down > up, "darkening is faster: {up} {down}");
        // Two half steps equal one full step.
        let half = adapt(adapt(0.0, 2.0, 0.05, &s), 2.0, 0.05, &s);
        assert!((half - up).abs() < 1e-5);
        // Converges, never overshoots.
        assert!((adapt(0.0, 2.0, 100.0, &s) - 2.0).abs() < 1e-5);
        assert!(adapt(0.0, 2.0, 1e9, &s) <= 2.0);
    }

    #[test]
    fn sanitize_repairs_bad_values() {
        let s = ExposureSettings {
            min_ev: 5.0,
            max_ev: 1.0,
            low_percentile: 0.9,
            high_percentile: 0.2,
            brighten_speed: -1.0,
            compensation_ev: f32::NAN,
            ..ExposureSettings::default()
        }
        .sanitized();
        assert_eq!((s.min_ev, s.max_ev), (5.0, 5.0));
        assert!(s.low_percentile < s.high_percentile);
        assert_eq!(s.brighten_speed, 0.0);
        assert_eq!(
            s.compensation_ev,
            ExposureSettings::default().compensation_ev
        );
        let manual = ExposureSettings::MANUAL;
        assert!(!manual.is_auto());
        assert_eq!(
            ExposureSettings {
                mode: ExposureMode::Auto,
                ..manual
            },
            ExposureSettings::default()
        );
    }
}
