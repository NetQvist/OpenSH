//! 3D sound maths: listener pose, distance attenuation from the table's radii, stereo
//! panning, Doppler and the low-pass used for "underwater / inside the hull" and occlusion.
//!
//! All pure functions, so the curves are unit-tested directly. Positions are `f32` metres in
//! one engine frame shared by the listener and the sources (the game passes positions
//! relative to its local origin); right-handed, +Y up.

use glam::Vec3;

/// Speed of sound in air at sea level, m/s (sources above the water, heard on the bridge).
pub const SPEED_OF_SOUND_AIR: f32 = 343.0;
/// Speed of sound in sea water, m/s (for a listener under water, e.g. the hydrophone).
pub const SPEED_OF_SOUND_WATER: f32 = 1500.0;
/// Cut-off frequency at or above which the low-pass is bypassed.
pub const LOWPASS_OFF_HZ: f32 = 20_000.0;
/// Cut-off of a fully occluded source.
pub const OCCLUDED_CUTOFF_HZ: f32 = 400.0;
/// Distance roll-off factor for a listener in air: the inverse-distance law as it is.
pub const ROLLOFF_AIR: f32 = 1.0;
/// Distance roll-off factor for a listener under water: sounds fall off more slowly
/// with distance (0.7 of the law's rate past the near radius).
pub const ROLLOFF_WATER: f32 = 0.7;

/// The listener: where the ears are and which way they face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Listener {
    /// Position, metres.
    pub position: Vec3,
    /// Unit vector the listener looks along.
    pub forward: Vec3,
    /// Unit up vector.
    pub up: Vec3,
    /// Velocity, m/s (for Doppler).
    pub velocity: Vec3,
}

impl Default for Listener {
    fn default() -> Self {
        Listener {
            position: Vec3::ZERO,
            forward: Vec3::NEG_Z,
            up: Vec3::Y,
            velocity: Vec3::ZERO,
        }
    }
}

impl Listener {
    /// Unit vector to the listener's right.
    pub fn right(&self) -> Vec3 {
        self.forward.cross(self.up).normalize_or(Vec3::X)
    }
}

/// Whether a source `distance` metres away is beyond its `MaxRadius` (*reference*: the
/// table's `MinRadius` and `MaxRadius` are the 3D minimum and maximum distances in metres;
/// a maximum below the minimum counts as the minimum). A source beyond it is stopped
/// outright: a loop is heard again once it is back in range, a one-shot is not
/// (`Mixer`'s render).
pub fn beyond_range(distance: f32, min_radius: f32, max_radius: f32) -> bool {
    distance > max_radius.max(min_radius.max(0.01))
}

/// Gain for a source at `distance` metres with the table's `MinRadius`/`MaxRadius`
/// (*reference* meaning: the 3D minimum and maximum distances in metres).
///
/// Full gain inside `min`; beyond it the inverse-distance law `min / (min + rolloff × (d −
/// min))` (with `rolloff` 1 that is `min / d`, −6 dB per doubling, the physical law for a
/// point source; [`ROLLOFF_WATER`] for a listener under water) up to and at `max`; silent
/// beyond `max` ([`beyond_range`]), with no taper before it.
pub fn distance_gain(distance: f32, min_radius: f32, max_radius: f32, rolloff: f32) -> f32 {
    if beyond_range(distance, min_radius, max_radius) {
        return 0.0;
    }
    let min = min_radius.max(0.01);
    if distance <= min {
        return 1.0;
    }
    min / (min + rolloff.max(0.0) * (distance - min))
}

/// Pan position in -1 (left) .. 1 (right) for a source at `source`. Sources inside
/// `min_radius` move towards the centre (they surround the listener).
pub fn pan(listener: &Listener, source: Vec3, min_radius: f32) -> f32 {
    let rel = source - listener.position;
    let d = rel.length();
    if d < 1e-4 {
        return 0.0;
    }
    let side = rel.dot(listener.right()) / d;
    let spread = (d / min_radius.max(0.01)).clamp(0.0, 1.0);
    (side * spread).clamp(-1.0, 1.0)
}

/// Equal-power stereo gains `[left, right]` for a pan in -1..1 (centre = 1/√2 each).
pub fn pan_gains(pan: f32) -> [f32; 2] {
    let angle = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
    [angle.cos(), angle.sin()]
}

/// Playback-rate factor from relative motion: the table's `DopplerFactor` scales the
/// velocities (0 = none, 1 = physical, 0.5 = as if moving at half the speed), then the
/// physical shift `(c + v_listener) / (c − v_source)`. Clamped to 0.5..2.
pub fn doppler(
    listener: &Listener,
    source: Vec3,
    source_velocity: Vec3,
    factor: f32,
    speed_of_sound: f32,
) -> f32 {
    if factor <= 0.0 {
        return 1.0;
    }
    let rel = source - listener.position;
    let d = rel.length();
    if d < 1e-3 {
        return 1.0;
    }
    let dir = rel / d; // listener -> source
    let c = speed_of_sound.max(1.0);
    // Speeds along the line, positive when moving towards the other party.
    let v_listener = (factor * listener.velocity.dot(dir)).clamp(-0.9 * c, 0.9 * c);
    let v_source = (-factor * source_velocity.dot(dir)).clamp(-0.9 * c, 0.9 * c);
    ((c + v_listener) / (c - v_source)).clamp(0.5, 2.0)
}

/// Cut-off frequency of a source given the environment low-pass (`env_cutoff`, applied to
/// exterior sounds only) and its occlusion amount 0..1 (log-interpolated down to
/// [`OCCLUDED_CUTOFF_HZ`]).
pub fn cutoff(env_cutoff: f32, exterior: bool, occlusion: f32) -> f32 {
    let occ = occlusion.clamp(0.0, 1.0);
    let occluded = LOWPASS_OFF_HZ * (OCCLUDED_CUTOFF_HZ / LOWPASS_OFF_HZ).powf(occ);
    let env = if exterior { env_cutoff } else { LOWPASS_OFF_HZ };
    env.min(occluded)
}

/// Gain lost to occlusion (besides the low-pass): −6 dB when fully occluded.
pub fn occlusion_gain(occlusion: f32) -> f32 {
    1.0 - 0.5 * occlusion.clamp(0.0, 1.0)
}

/// One-pole low-pass coefficient for a cut-off at a sample rate (1 = pass-through).
pub fn lowpass_coefficient(cutoff_hz: f32, sample_rate: u32) -> f32 {
    if cutoff_hz >= LOWPASS_OFF_HZ {
        return 1.0;
    }
    let x = -std::f32::consts::TAU * cutoff_hz.max(10.0) / sample_rate.max(1) as f32;
    1.0 - x.exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attenuation_curve() {
        let air = ROLLOFF_AIR;
        assert_eq!(distance_gain(0.0, 10.0, 1000.0, air), 1.0);
        assert_eq!(distance_gain(10.0, 10.0, 1000.0, air), 1.0);
        assert!((distance_gain(20.0, 10.0, 1000.0, air) - 0.5).abs() < 1e-6);
        assert!((distance_gain(40.0, 10.0, 1000.0, air) - 0.25).abs() < 1e-6);
        // The plain law right up to the far radius, no taper before it ...
        assert!((distance_gain(901.0, 10.0, 1000.0, air) - 10.0 / 901.0).abs() < 1e-6);
        assert!((distance_gain(976.0, 10.0, 1000.0, air) - 10.0 / 976.0).abs() < 1e-6);
        assert!((distance_gain(1000.0, 10.0, 1000.0, air) - 0.01).abs() < 1e-6);
        // ... and silent beyond it: the source is stopped outright.
        assert!(!beyond_range(1000.0, 10.0, 1000.0));
        assert!(beyond_range(1000.01, 10.0, 1000.0));
        assert_eq!(distance_gain(1000.01, 10.0, 1000.0, air), 0.0);
        assert_eq!(distance_gain(5000.0, 10.0, 1000.0, air), 0.0);
        // Monotonic.
        let mut last = 1.0;
        for i in 0..2000 {
            let g = distance_gain(i as f32, 10.0, 1000.0, air);
            assert!(g <= last);
            last = g;
        }
        // Under water the fall-off is slower: at 20 m 10 / (10 + 0.7 × 10).
        let w = distance_gain(20.0, 10.0, 1000.0, ROLLOFF_WATER);
        assert!((w - 10.0 / 17.0).abs() < 1e-6);
        assert!(
            distance_gain(500.0, 10.0, 1000.0, ROLLOFF_WATER)
                > distance_gain(500.0, 10.0, 1000.0, air)
        );
        // Degenerate radii never divide by zero.
        assert_eq!(distance_gain(5.0, 0.0, 0.0, air), 0.0);
        assert_eq!(distance_gain(5.0, 10.0, 5.0, air), 1.0);
        assert_eq!(distance_gain(50.0, 10.0, 1000.0, 0.0), 1.0);
    }

    #[test]
    fn panning() {
        let l = Listener::default(); // looks along -Z, right is +X
        assert!((l.right() - Vec3::X).length() < 1e-6);
        assert!((pan(&l, Vec3::new(100.0, 0.0, 0.0), 10.0) - 1.0).abs() < 1e-6);
        assert!((pan(&l, Vec3::new(-100.0, 0.0, 0.0), 10.0) + 1.0).abs() < 1e-6);
        assert!(pan(&l, Vec3::new(0.0, 0.0, -100.0), 10.0).abs() < 1e-6);
        // Close sources pan less.
        assert!((pan(&l, Vec3::new(5.0, 0.0, 0.0), 10.0) - 0.5).abs() < 1e-6);
        let [a, b] = pan_gains(0.0);
        assert!((a - b).abs() < 1e-6 && (a * a + b * b - 1.0).abs() < 1e-6);
        let [a, b] = pan_gains(1.0);
        assert!(a.abs() < 1e-6 && (b - 1.0).abs() < 1e-6);
    }

    #[test]
    fn doppler_shift() {
        let l = Listener::default();
        let src = Vec3::new(0.0, 0.0, -100.0);
        let toward = Vec3::new(0.0, 0.0, 34.3); // 10 % of c towards the listener
        let f = doppler(&l, src, toward, 1.0, SPEED_OF_SOUND_AIR);
        assert!((f - 1.0 / 0.9).abs() < 1e-4);
        assert!(doppler(&l, src, -toward, 1.0, SPEED_OF_SOUND_AIR) < 1.0);
        assert_eq!(doppler(&l, src, toward, 0.0, SPEED_OF_SOUND_AIR), 1.0);
        // The factor scales the speed: half the factor, the shift of half the speed.
        let half = doppler(&l, src, toward, 0.5, SPEED_OF_SOUND_AIR);
        assert!((half - 1.0 / 0.95).abs() < 1e-4);
        // An aircraft's 0.9 at 100 m/s straight at the listener.
        let plane = doppler(&l, src, Vec3::new(0.0, 0.0, 100.0), 0.9, SPEED_OF_SOUND_AIR);
        assert!((plane - 343.0 / (343.0 - 90.0)).abs() < 1e-4);
    }

    #[test]
    fn filters() {
        assert_eq!(cutoff(LOWPASS_OFF_HZ, true, 0.0), LOWPASS_OFF_HZ);
        assert_eq!(cutoff(800.0, true, 0.0), 800.0);
        assert_eq!(cutoff(800.0, false, 0.0), LOWPASS_OFF_HZ);
        assert!((cutoff(LOWPASS_OFF_HZ, false, 1.0) - OCCLUDED_CUTOFF_HZ).abs() < 0.5);
        assert_eq!(lowpass_coefficient(LOWPASS_OFF_HZ, 48000), 1.0);
        let a = lowpass_coefficient(1000.0, 48000);
        assert!(a > 0.0 && a < 0.2);
        assert_eq!(occlusion_gain(1.0), 0.5);
    }
}
