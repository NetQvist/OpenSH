//! Frame capture: the buffers behind the last frame, read back as numbers
//! (`documentation/rendering/frame-capture.md`). [`crate::Renderer::capture_frame`] takes them;
//! [`BufferStats`] sums one up, so a broken buffer (a NaN, a negative radiance, an empty
//! shadow map) shows without looking at a picture.

use crate::camera::Camera;

/// What a captured buffer's channels hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BufferKind {
    /// Linear scene radiance (rgb), before the exposure.
    Radiance,
    /// The view's reverse-Z depth (r: 1 at the near plane, 0 at the far plane and the sky).
    ViewDepth,
    /// A shadow cascade's depth from the sun (r: 0 nearest the sun, 1 where nothing casts).
    SunDepth,
    /// Motion since the previous frame (rg, in shares of the picture), depth (b) and whose
    /// motion it is (a: 1 an object's, 0.5 the sea's, 0 the camera's).
    Motion,
    /// The temporal mask (r: change of the sun's visibility, g: the particles' coverage).
    Mask,
}

impl BufferKind {
    /// The names of the channels in use, in order.
    pub fn channels(self) -> &'static [&'static str] {
        match self {
            Self::Radiance => &["r", "g", "b"],
            Self::ViewDepth | Self::SunDepth => &["depth"],
            Self::Motion => &["u", "v"],
            Self::Mask => &["sun_change", "particles"],
        }
    }

    /// Whether a value below 0 is a fault (a motion points either way).
    pub fn is_signed(self) -> bool {
        self == Self::Motion
    }
}

/// One buffer of a frame, read back.
#[derive(Debug, Clone, PartialEq)]
pub struct CapturedBuffer {
    /// What it is, as a file name (`hdr`, `depth`, `shadow-0`, …).
    pub name: String,
    /// What its channels hold.
    pub kind: BufferKind,
    /// Width in texels.
    pub width: u32,
    /// Height in texels.
    pub height: u32,
    /// The texels, row by row from the top; unused channels are as stored.
    pub texels: Vec<[f32; 4]>,
}

/// The buffers behind a frame.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameCapture {
    /// The buffers the frame drew, in frame-graph order.
    pub buffers: Vec<CapturedBuffer>,
}

impl FrameCapture {
    /// The buffer called `name`.
    pub fn buffer(&self, name: &str) -> Option<&CapturedBuffer> {
        self.buffers.iter().find(|b| b.name == name)
    }
}

/// Sums of one channel's finite values (all 0 without any).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ChannelStats {
    /// Smallest.
    pub min: f32,
    /// Largest.
    pub max: f32,
    /// Mean.
    pub mean: f64,
    /// 1st percentile.
    pub p1: f32,
    /// Median.
    pub p50: f32,
    /// 99th percentile.
    pub p99: f32,
}

/// What a captured buffer holds, in numbers.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BufferStats {
    /// Per channel in use ([`BufferKind::channels`]).
    pub channels: Vec<ChannelStats>,
    /// Texels with a NaN in a channel in use.
    pub nan: usize,
    /// Texels with an infinity (and no NaN).
    pub infinite: usize,
    /// Texels below 0 where the buffer has no sign.
    pub negative: usize,
    /// The first texel (x, y) that is NaN, infinite or wrongly negative.
    pub first_bad: Option<(u32, u32)>,
}

impl BufferStats {
    /// The statistics of `buffer`.
    pub fn of(buffer: &CapturedBuffer) -> Self {
        let used = buffer.kind.channels().len();
        let mut out = Self::default();
        for (i, t) in buffer.texels.iter().enumerate() {
            let t = &t[..used];
            if t.iter().any(|v| v.is_nan()) {
                out.nan += 1;
            } else if t.iter().any(|v| v.is_infinite()) {
                out.infinite += 1;
            } else if !buffer.kind.is_signed() && t.iter().any(|&v| v < 0.0) {
                out.negative += 1;
            } else {
                continue;
            }
            let w = buffer.width.max(1);
            out.first_bad.get_or_insert((i as u32 % w, i as u32 / w));
        }
        out.channels = (0..used)
            .map(|c| channel(buffer.texels.iter().map(|t| t[c])))
            .collect();
        out
    }

    /// Texels that no correct frame has.
    pub fn bad(&self) -> usize {
        self.nan + self.infinite + self.negative
    }
}

fn channel(values: impl Iterator<Item = f32>) -> ChannelStats {
    let mut v: Vec<f32> = values.filter(|v| v.is_finite()).collect();
    if v.is_empty() {
        return ChannelStats::default();
    }
    v.sort_unstable_by(f32::total_cmp);
    let at = |share: f64| v[((v.len() - 1) as f64 * share).round() as usize];
    ChannelStats {
        min: v[0],
        max: v[v.len() - 1],
        mean: v.iter().map(|&x| f64::from(x)).sum::<f64>() / v.len() as f64,
        p1: at(0.01),
        p50: at(0.5),
        p99: at(0.99),
    }
}

/// The distance along the view axis (m) of a reverse-Z depth of `camera`; `None` at the far
/// plane (the sky, where nothing was drawn).
pub fn view_distance(camera: &Camera, depth: f32) -> Option<f32> {
    let (n, f) = (f64::from(camera.near), f64::from(camera.far));
    let d = f64::from(depth);
    (d > 0.0 && d.is_finite()).then(|| (n * f / (n + d * (f - n))) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buffer(kind: BufferKind, width: u32, texels: Vec<[f32; 4]>) -> CapturedBuffer {
        CapturedBuffer {
            name: "test".into(),
            kind,
            width,
            height: texels.len() as u32 / width,
            texels,
        }
    }

    #[test]
    fn stats_count_the_faults_and_leave_them_out_of_the_sums() {
        let b = buffer(
            BufferKind::Radiance,
            2,
            vec![
                [1.0, 1.0, 1.0, f32::NAN],
                [3.0, 1.0, 1.0, -1.0],
                [f32::NAN, 1.0, 1.0, 0.0],
                [f32::INFINITY, 1.0, 1.0, 0.0],
                [-2.0, 1.0, 1.0, 0.0],
                [0.0; 4],
            ],
        );
        let s = BufferStats::of(&b);
        // The alpha is not in use: its NaN and sign are no faults.
        assert_eq!((s.nan, s.infinite, s.negative), (1, 1, 1));
        assert_eq!(s.bad(), 3);
        assert_eq!(s.first_bad, Some((0, 1)));
        assert_eq!((s.channels[0].min, s.channels[0].max), (-2.0, 3.0));
        assert!((s.channels[0].mean - 0.5).abs() < 1e-9);
        // A motion may be negative.
        let m = buffer(BufferKind::Motion, 1, vec![[-0.5, 0.25, 0.0, 0.0]]);
        assert_eq!(BufferStats::of(&m).bad(), 0);
        // Nothing finite: zeros, no panic.
        let n = buffer(BufferKind::ViewDepth, 1, vec![[f32::NAN; 4]]);
        assert_eq!(BufferStats::of(&n).channels[0], ChannelStats::default());
    }

    #[test]
    fn depth_gives_the_distance_the_projection_took() {
        let cam = Camera::look_at(glam::Vec3::ZERO, glam::Vec3::NEG_Z, 1.0, 0.5, 20_000.0);
        for d in [0.5f32, 10.0, 1500.0, 19_000.0] {
            let clip = cam.projection(1.5) * glam::Vec4::new(0.0, 0.0, -d, 1.0);
            let back = view_distance(&cam, clip.z / clip.w).unwrap();
            assert!((back - d).abs() < d * 1e-2, "{d} -> {back}");
        }
        assert_eq!(view_distance(&cam, 0.0), None);
    }
}
