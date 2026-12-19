//! How the background beds move (`documentation/game/sound.md`, "Ambience"): the wind's
//! level and gusts, the cross-fade between beds, the hydrophone bed under loud contacts.
//! Pure and seeded. Which beds play where is [`crate::sound_map::beds`].
//!
//! The sound table gives each bed one looping file, its volume and radii and nothing about
//! fades, gusts or ducking (`notes/formats/sdl.md`: no fade or modulation field; the stock
//! `Ambient.Wind` has no pitch variation). Beds cross-fade smoothly from one place to the
//! next (the fade's length and shape are *ours*); the sea above the water swells a little
//! with the wind; the wind starts above 5 m/s, gets louder with its speed and comes and
//! goes in gusts that raise its level and its pitch; the hydrophone's background is a
//! little lower the deeper the boat and under loud contacts. Levels are on the sound
//! table's volume scale (`opensh_audio::level_gain`).

use std::f32::consts::FRAC_PI_2;

/// The bed inside the hull (the sound table's record).
pub const INTERIOR_BED: &str = "Ambient.Interior";
/// The bed of the radio room (the sound table's record; all three sets).
pub const RADIO_ROOM_BED: &str = "Ambient.RadioRoom";
/// The wind's bed.
pub const WIND_BED: &str = "Ambient.Wind";
/// Seconds a bed takes to come in or go out when the place changes (*ours*; the table
/// gives no fade).
pub const BED_FADE: f32 = 2.0;
/// Seconds of the quick cross-fade when the headphones go on or off: the hydrophone's bed
/// replaces the room's and the old bed then stops (the observer, 2026-12-15: quickly; the
/// length *ours*).
pub const HYDROPHONE_FADE: f32 = 0.25;
/// No wind is heard at or below this speed (m/s).
pub const WIND_START: f64 = 5.0;
/// The wind's volume level just above [`WIND_START`] ...
pub const WIND_LEVEL_START: f32 = 0.85;
/// ... rising this much per m/s (full at 15 m/s).
pub const WIND_LEVEL_PER_MS: f32 = 0.015;
/// The wind's level share in the lull between gusts and at a gust's peak (the product is
/// held to full level).
pub const GUST_LEVEL: (f32, f32) = (0.8, 1.15);
/// The wind's pitch: this playback-rate factor in a lull at [`WIND_START`] ...
pub const GUST_PITCH_LOW: f32 = 0.7;
/// ... rising by this share of the gust's strength (0..1) plus [`GUST_PITCH_PER_MS`] per m/s
/// above the start.
pub const GUST_PITCH_RANGE: f32 = 0.3;
/// See [`GUST_PITCH_RANGE`].
pub const GUST_PITCH_PER_MS: f32 = 0.02;
/// Seconds one gust or lull takes to build or die away (*ours*).
pub const GUST_SECONDS: (f32, f32) = (2.0, 6.0);
/// How much of the hydrophone bed's level the loudest contact takes away at full level
/// (*ours*: about 3 dB, gentle enough that turning onto a contact always makes the
/// headphones louder).
pub const HYDROPHONE_DUCK: f32 = 0.03;
/// The sea's bed above the water: its level share in a calm ...
pub const SEA_CALM_LEVEL: f32 = 0.82;
/// ... rising with the wind from [`SEA_CALM_WIND`] to [`SEA_ROUGH_WIND`] m/s to full.
pub const SEA_CALM_WIND: f64 = 4.0;
/// See [`SEA_CALM_WIND`].
pub const SEA_ROUGH_WIND: f64 = 15.0;

/// The wind's volume level (0: none at or below [`WIND_START`]).
pub fn wind_level(wind: f64) -> f32 {
    if wind.is_nan() || wind <= WIND_START {
        return 0.0;
    }
    (WIND_LEVEL_START + WIND_LEVEL_PER_MS * (wind - WIND_START) as f32).min(1.0)
}

/// The sea bed's level share above the water for the wind (m/s).
pub fn sea_level(wind: f64) -> f32 {
    let w = wind.clamp(SEA_CALM_WIND, SEA_ROUGH_WIND);
    let s = ((w - SEA_CALM_WIND) / (SEA_ROUGH_WIND - SEA_CALM_WIND)) as f32;
    if s.is_nan() {
        return SEA_CALM_LEVEL;
    }
    SEA_CALM_LEVEL + (1.0 - SEA_CALM_LEVEL) * s
}

/// The wind's level share at gust strength `gust` (0 lull ..= 1 peak).
pub fn gust_level(gust: f32) -> f32 {
    GUST_LEVEL.0 + (GUST_LEVEL.1 - GUST_LEVEL.0) * gust.clamp(0.0, 1.0)
}

/// The wind's pitch at gust strength `gust` (0..1) in a wind of `wind` m/s: higher in the
/// gusts and in a stronger wind.
pub fn gust_pitch(wind: f64, gust: f32) -> f32 {
    let above = (wind - WIND_START).max(0.0) as f32;
    GUST_PITCH_LOW + GUST_PITCH_RANGE * (GUST_PITCH_PER_MS * above + gust.clamp(0.0, 1.0))
}

/// The gain of a bed `level` of the way through its cross-fade (0 out, 1 in): equal power,
/// so a bed coming in and one going out keep the loudness constant.
pub fn crossfade_gain(level: f32) -> f32 {
    (level.clamp(0.0, 1.0) * FRAC_PI_2).sin()
}

/// The hydrophone bed's level under the headphones with the boat `depth` m down
/// ([`crate::sound_map::hydrophone_bed_level`]), lowered under the loudest contact
/// (`loudest`: its level, 0..1).
pub fn hydrophone_bed(depth: f64, loudest: f32) -> f32 {
    crate::sound_map::hydrophone_bed_level(depth)
        * (1.0 - HYDROPHONE_DUCK * loudest.clamp(0.0, 1.0))
}

/// The wind's gusts: a smooth envelope moving to a new random strength every few seconds.
#[derive(Debug, Clone)]
pub struct Gusts {
    rng: u64,
    from: f32,
    to: f32,
    length: f32,
    at: f32,
}

impl Gusts {
    /// Gusts from a seed (same seed, same gusts).
    pub fn new(seed: u64) -> Self {
        let mut g = Self {
            rng: seed | 1,
            from: 0.5,
            to: 0.5,
            length: 1.0,
            at: 1.0,
        };
        g.next();
        g
    }

    fn random(&mut self) -> f32 {
        opensh_core::rng::unit_f32(opensh_core::rng::xorshift64_star(&mut self.rng))
    }

    fn next(&mut self) {
        self.from = self.envelope();
        // Alternate gusts and lulls so the wind audibly comes and goes.
        let r = self.random();
        self.to = if self.from < 0.5 {
            0.6 + 0.4 * r
        } else {
            0.4 * r
        };
        self.length = GUST_SECONDS.0 + (GUST_SECONDS.1 - GUST_SECONDS.0) * self.random();
        self.at = 0.0;
    }

    /// The envelope now, 0 (lull) .. 1 (gust peak).
    pub fn envelope(&self) -> f32 {
        let s = opensh_core::math::smooth01(self.at / self.length.max(1e-3));
        self.from + (self.to - self.from) * s
    }

    /// Advances by `dt` seconds; the gust's strength now, 0 (lull) ..= 1 (peak)
    /// ([`gust_level`], [`gust_pitch`]).
    pub fn update(&mut self, dt: f32) -> f32 {
        self.at += dt.max(0.0);
        if self.at >= self.length {
            self.next();
        }
        self.envelope()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wind_starts_above_five_and_rises_with_its_speed() {
        assert_eq!(wind_level(0.0), 0.0);
        assert_eq!(wind_level(5.0), 0.0);
        assert_eq!(wind_level(f64::NAN), 0.0);
        assert!((wind_level(5.1) - 0.8515).abs() < 1e-4);
        assert!((wind_level(10.0) - 0.925).abs() < 1e-5);
        assert_eq!(wind_level(15.0), 1.0);
        assert_eq!(wind_level(40.0), 1.0);
        // The sea swells a little with the wind: 0.82 in a calm, full at 15 m/s.
        assert!((sea_level(0.0) - 0.82).abs() < 1e-6);
        assert!((sea_level(9.5) - 0.91).abs() < 1e-5);
        assert_eq!(sea_level(20.0), 1.0);
        // Gusts: 0.8 .. 1.15 of the level; the pitch 0.7 in a lull at 5 m/s, higher in a
        // gust and in a stronger wind.
        assert_eq!(gust_level(0.0), 0.8);
        assert!((gust_level(1.0) - 1.15).abs() < 1e-6);
        assert!((gust_pitch(5.0, 0.0) - 0.7).abs() < 1e-6);
        assert!((gust_pitch(15.0, 1.0) - 1.06).abs() < 1e-5);
    }

    #[test]
    fn crossfade_keeps_the_power() {
        for i in 0..=10 {
            let l = i as f32 / 10.0;
            let power = crossfade_gain(l).powi(2) + crossfade_gain(1.0 - l).powi(2);
            assert!((power - 1.0).abs() < 1e-5, "{l}: {power}");
        }
        assert_eq!(crossfade_gain(0.0), 0.0);
        assert_eq!(crossfade_gain(1.0), 1.0);
    }

    #[test]
    fn loud_contacts_lower_the_hydrophone_bed() {
        // A little lower the deeper (to 60 m), and under a loud contact.
        assert_eq!(hydrophone_bed(0.0, 0.0), 1.0);
        assert!((hydrophone_bed(30.0, 0.0) - 0.97).abs() < 1e-6);
        assert_eq!(hydrophone_bed(200.0, 0.0), hydrophone_bed(60.0, 0.0));
        assert!((hydrophone_bed(0.0, 1.0) - 0.97).abs() < 1e-6);
        assert!(hydrophone_bed(0.0, 0.5) < hydrophone_bed(0.0, 0.2));
    }

    #[test]
    fn gusts_come_and_go_seeded() {
        let run = |seed| {
            let mut g = Gusts::new(seed);
            (0..1200).map(|_| g.update(0.05)).collect::<Vec<_>>()
        };
        let a = run(7);
        assert_eq!(a, run(7), "deterministic");
        assert_ne!(a, run(8));
        let (lo, hi) = a
            .iter()
            .fold((1.0f32, 0.0f32), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        assert!(lo < 0.35 && hi > 0.7, "{lo}..{hi}: gusts and lulls in 60 s");
        assert!(a.iter().all(|v| (0.0..=1.0).contains(v)));
        // Smooth: no jump between 50 ms steps.
        assert!(a.windows(2).all(|w| (w[0] - w[1]).abs() < 0.05));
        // Level and pitch rise with the gust.
        assert!(gust_level(hi) > gust_level(lo));
        assert!(gust_pitch(8.0, hi) > gust_pitch(8.0, lo));
    }
}
