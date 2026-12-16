/// The shake and blur of the hit shot, from the data (`data/Cfg/EventCamera.cfg`
/// `[TorpedoImpact]`; `notes/content/rules/sim.md`): the same in every set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImpactShake {
    /// `ShakeMagnitude`: the look's swing, read as radians (*Likely*: 0.02 is about a
    /// degree, a visible tremble, not a jolt).
    pub magnitude: f64,
    /// `ShakeFrequency` (Hz).
    pub frequency: f64,
    /// `ShakeDuration` (s): the swing fades to nothing over it.
    pub duration: f64,
    /// `BlurIntensity`: the blur radius as a share of the picture's width (*Likely*: 0.01
    /// is a few pixels in the window).
    pub blur: f64,
    /// `BlurDuration` (s): the blur fades to nothing over it.
    pub blur_duration: f64,
}

impl ImpactShake {
    /// The data's file.
    pub const FILE: &'static str = "data/Cfg/EventCamera.cfg";

    /// The `[TorpedoImpact]` section of the file's bytes (`None` without it; a missing key
    /// is 0: no shake or no blur).
    pub fn parse(bytes: &[u8]) -> Option<ImpactShake> {
        let ini = opensh_formats::ini::Ini::parse(bytes, opensh_formats::ini::Comments::Inline);
        let s = ini.section("TorpedoImpact")?;
        let num = |k: &str| {
            s.num(k)
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(0.0)
        };
        Some(ImpactShake {
            magnitude: num("ShakeMagnitude"),
            frequency: num("ShakeFrequency"),
            duration: num("ShakeDuration"),
            blur: num("BlurIntensity"),
            blur_duration: num("BlurDuration"),
        })
    }

    /// The data set's (through its mod layers; `None` without the file).
    pub fn load(vfs: &opensh_vfs::Vfs) -> Option<ImpactShake> {
        Self::parse(&vfs.read(Self::FILE).ok()?)
    }

    /// The look's swing `t` s after the hit: (yaw, pitch) in radians, two out-of-step
    /// sines fading linearly over the duration (*our shape*; the data gives size, rate and
    /// length only).
    pub fn swing(&self, t: f64) -> (f64, f64) {
        if !(0.0..self.duration).contains(&t) {
            return (0.0, 0.0);
        }
        let a = self.magnitude * (1.0 - t / self.duration);
        let w = std::f64::consts::TAU * self.frequency * t;
        (a * w.sin(), a * (1.37 * w + 1.0).sin())
    }

    /// The blur radius `t` s after the hit in a picture `width` pixels wide.
    pub fn blur_px(&self, t: f64, width: u32) -> f32 {
        if !(0.0..self.blur_duration).contains(&t) {
            return 0.0;
        }
        (self.blur * f64::from(width) * (1.0 - t / self.blur_duration)) as f32
    }
}
