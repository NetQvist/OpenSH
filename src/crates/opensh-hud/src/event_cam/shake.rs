//! The event camera's shakes and the hit shot's blur.

use opensh_core::rng::{splitmix64, unit_f64};

/// A shake of the look: a triangle wave of `magnitude` (radians) at `frequency` (Hz) for
/// `duration` (s), fading linearly to nothing over it (the fade is *ours*), with a seeded
/// weight per axis ([`Shake::weights`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shake {
    /// Peak swing (radians).
    pub magnitude: f64,
    /// Triangle wave rate (Hz).
    pub frequency: f64,
    /// Seconds the shake lasts.
    pub duration: f64,
}

/// The launch shake: a torpedo passing within [`LAUNCH_SHAKE_NEAR_M`] of the camera during
/// the launch shots shakes it by 0.04 at 3 Hz for 3 s (*reference*; the amplitude read as
/// radians, as the impact shake's).
pub const LAUNCH_SHAKE: Shake = Shake {
    magnitude: 0.04,
    frequency: 3.0,
    duration: 3.0,
};
/// How near the camera (m) a torpedo passes to start the launch shake (*reference*).
pub const LAUNCH_SHAKE_NEAR_M: f64 = 6.0;
/// The smallest per-axis weight's size: each axis swings by a seeded weight of 0.5 to 1
/// either way (*ours*: never a still axis).
pub const SHAKE_WEIGHT_MIN: f64 = 0.5;

/// The triangle wave of period 1: 0 at 0, 1 at ¼, 0 at ½, −1 at ¾.
pub fn triangle(x: f64) -> f64 {
    4.0 * ((x - 0.25).rem_euclid(1.0) - 0.5).abs() - 1.0
}

/// Whether a torpedo at `torpedo` is near enough the camera's `eye` to start the launch
/// shake (strictly within [`LAUNCH_SHAKE_NEAR_M`]).
pub fn launch_shake_due(eye: glam::DVec3, torpedo: glam::DVec3) -> bool {
    (torpedo - eye).length_squared() < LAUNCH_SHAKE_NEAR_M * LAUNCH_SHAKE_NEAR_M
}

impl Shake {
    /// The (yaw, pitch) weights of the shake started with `seed`: each of size
    /// [`SHAKE_WEIGHT_MIN`] to 1 with a seeded sign.
    pub fn weights(seed: u64) -> [f64; 2] {
        let a = splitmix64(seed);
        let b = splitmix64(a);
        let w = |bits: u64| {
            let u = unit_f64(bits);
            // The lowest bit picks the sign; the top bits the size.
            let size = SHAKE_WEIGHT_MIN + (1.0 - SHAKE_WEIGHT_MIN) * u;
            if bits & 1 == 0 { size } else { -size }
        };
        [w(a), w(b)]
    }

    /// The look's swing `t` s after the shake started: (yaw, pitch) in radians.
    pub fn swing(&self, t: f64, weights: [f64; 2]) -> (f64, f64) {
        if !(0.0..self.duration).contains(&t) {
            return (0.0, 0.0);
        }
        let a = self.magnitude * (1.0 - t / self.duration) * triangle(self.frequency * t);
        (a * weights[0], a * weights[1])
    }
}

/// The shake and blur of the hit shot, from the data (`data/Cfg/EventCamera.cfg`
/// `[TorpedoImpact]`; `notes/content/rules/sim.md`): the same in every set. The blur is a
/// share of the main blur effect's strength (`data/Cfg/Effects.cfg` `[BlurEffect]`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImpactShake {
    /// `ShakeMagnitude`: the look's swing, read as radians (*Likely*: 0.02 is about a
    /// degree, a visible tremble, not a jolt).
    pub magnitude: f64,
    /// `ShakeFrequency` (Hz).
    pub frequency: f64,
    /// `ShakeDuration` (s): the swing fades to nothing over it.
    pub duration: f64,
    /// `BlurIntensity`: with [`Self::blur_duration`] the share of the main blur's strength
    /// ([`Self::blur_strength`]).
    pub blur: f64,
    /// `BlurDuration` (s): the blur lasts this long.
    pub blur_duration: f64,
    /// The main blur effect at full strength as a blur radius (pixels): the texel size of
    /// its mip level, 2^`MaxBlurMipMap` (*data*: `[BlurEffect] MaxBlurMipMap` 4 in every
    /// set, so 16 px; the reading as a radius is *ours*). 0 without the record: no blur.
    pub full_blur_px: f64,
}

/// The main blur effect's file and section.
pub const EFFECTS_FILE: &str = "data/Cfg/Effects.cfg";

impl ImpactShake {
    /// The data's file.
    pub const FILE: &'static str = "data/Cfg/EventCamera.cfg";

    /// The `[TorpedoImpact]` section of the file's bytes (`None` without it; a missing key
    /// is 0: no shake or no blur). The main blur's strength is not in this file: 0 until
    /// [`Self::with_blur_effect`] reads it.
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
            full_blur_px: 0.0,
        })
    }

    /// Takes the main blur effect's strength from `Effects.cfg`'s bytes (`[BlurEffect]
    /// MaxBlurMipMap`; without it the blur stays off).
    pub fn with_blur_effect(mut self, effects: &[u8]) -> ImpactShake {
        let ini = opensh_formats::ini::Ini::parse(effects, opensh_formats::ini::Comments::Inline);
        self.full_blur_px = ini
            .section("BlurEffect")
            .and_then(|s| s.num("MaxBlurMipMap"))
            .filter(|m| m.is_finite() && *m >= 0.0)
            .map_or(0.0, |m| 2f64.powf(m.min(12.0)));
        self
    }

    /// The data set's (through its mod layers; `None` without the file).
    pub fn load(vfs: &opensh_vfs::Vfs) -> Option<ImpactShake> {
        let shake = Self::parse(&vfs.read(Self::FILE).ok()?)?;
        Some(match vfs.read(EFFECTS_FILE) {
            Ok(effects) => shake.with_blur_effect(&effects),
            Err(_) => shake,
        })
    }

    /// The data's shake as a [`Shake`].
    pub fn shake(&self) -> Shake {
        Shake {
            magnitude: self.magnitude,
            frequency: self.frequency,
            duration: self.duration,
        }
    }

    /// The look's swing `t` s after the hit with the per-axis `weights`
    /// ([`Shake::weights`]): (yaw, pitch) in radians, a triangle wave.
    pub fn swing(&self, t: f64, weights: [f64; 2]) -> (f64, f64) {
        self.shake().swing(t, weights)
    }

    /// The blur's share of the main blur effect's strength `t` s after the hit:
    /// `BlurIntensity / BlurDuration × time left`, clamped to 0..=1 (*reference*), 0 before
    /// the hit and once the time is out.
    pub fn blur_strength(&self, t: f64) -> f64 {
        if !(0.0..self.blur_duration).contains(&t) {
            return 0.0;
        }
        (self.blur / self.blur_duration * (self.blur_duration - t)).clamp(0.0, 1.0)
    }

    /// The blur radius (pixels) `t` s after the hit: [`Self::blur_strength`] of the main
    /// blur's [`Self::full_blur_px`].
    pub fn blur_px(&self, t: f64) -> f32 {
        (self.blur_strength(t) * self.full_blur_px) as f32
    }
}
