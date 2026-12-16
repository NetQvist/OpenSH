use super::*;

/// One cascade prepared for upload: mip levels 1… of both grids and the slope variance
/// each level leaves unresolved.
#[derive(Debug, Default)]
pub(crate) struct PreparedCascade {
    pub displacement_mips: Vec<Vec<[f32; 4]>>,
    pub derivative_mips: Vec<Vec<[f32; 4]>>,
    /// Per level (0 = full resolution): mean square slope of level 0 minus that of the
    /// level, i.e. the slope variance lost by averaging; padded with the last value.
    pub unresolved: [f32; VARIANCE_LEVELS],
    /// Mean `h²` (m²).
    pub height_variance: f32,
}

impl PreparedCascade {
    /// Rebuilds the mips and the variance table from a cascade (allocations are reused).
    pub fn prepare(&mut self, c: &OceanCascade<'_>) {
        let n = c.resolution as usize;
        let levels = mip_levels(c.resolution) as usize;
        for mips in [&mut self.displacement_mips, &mut self.derivative_mips] {
            mips.resize_with(levels - 1, Vec::new);
        }
        for (src0, mips) in [
            (c.displacement, &mut self.displacement_mips),
            (c.derivatives, &mut self.derivative_mips),
        ] {
            let mut size = n;
            for level in 0..levels - 1 {
                let (done, rest) = mips.split_at_mut(level);
                let src = if level == 0 { src0 } else { &done[level - 1] };
                downsample(size, src, &mut rest[0]);
                size /= 2;
            }
        }
        let total = mean_square_slope(c.derivatives);
        self.unresolved = [0.0; VARIANCE_LEVELS];
        let mut last = 0.0;
        for (level, v) in self.unresolved.iter_mut().enumerate() {
            if level >= 1 && level < levels {
                let kept = mean_square_slope(&self.derivative_mips[level - 1]);
                last = (total - kept).max(0.0) as f32;
            }
            *v = last;
        }
        let h2: f64 = c
            .displacement
            .iter()
            .map(|t| f64::from(t[1]).powi(2))
            .sum::<f64>()
            / (n * n) as f64;
        self.height_variance = h2 as f32;
    }

    /// Total slope variance of the cascade (what its coarsest level leaves unresolved).
    pub fn total_slope_variance(&self) -> f32 {
        self.unresolved[VARIANCE_LEVELS - 1]
    }
}

/// Sub-grid slope variance for a frame: Cox–Munk's total minus what the grids hold,
/// at least [`MIN_MICRO_SLOPE_VARIANCE`].
pub(crate) fn micro_slope_variance(wind_speed: f32, grid_total: f32) -> f32 {
    (cox_munk_slope_variance(wind_speed) - grid_total).max(MIN_MICRO_SLOPE_VARIANCE)
}
