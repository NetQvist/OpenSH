//! How the background beds move (`documentation/game/sound.md`, "Ambience"): the wind's
//! level and gusts, the cross-fade between beds, the hydrophone bed under loud contacts.
//! Pure and seeded. Which beds play where is [`crate::sound_map::beds`].
//!
//! The sound table gives each bed one looping file, its volume and radii and nothing about
//! fades, gusts or ducking (`notes/formats/sdl.md`: no fade or modulation field; the stock
//! `Ambient.Wind` has no pitch variation). The shapes follow the observer's account of the
//! original (2026-12-14): beds cross-fade smoothly from one place to the next; the wind
//! starts only above about 5 m/s, comes and goes in gusts with a shifting pitch and gets
//! louder in steps; the hydrophone's background gets quieter as the contacts get louder.
//! The numbers are *ours*.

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
/// No wind is heard below this speed (m/s; the observer: "only above about 5 m/s").
pub const WIND_START: f64 = 5.0;
/// Width of one loudness step of the wind (m/s, *ours*): 5-7.5 m/s a quarter, 7.5-10
/// half, 10-12.5 three quarters, 12.5 and more full.
pub const WIND_STEP: f64 = 2.5;
/// Number of loudness steps of the wind.
pub const WIND_STEPS: f64 = 4.0;
/// Share of the wind's level left in the lull between gusts (*ours*).
pub const GUST_FLOOR: f32 = 0.3;
/// Pitch of the wind in a lull and at a gust's peak (playback-rate factors, *ours*).
pub const GUST_PITCH: (f32, f32) = (0.9, 1.1);
/// Seconds one gust or lull takes to build or die away (*ours*).
pub const GUST_SECONDS: (f32, f32) = (2.0, 6.0);
/// How much of the hydrophone bed the loudest contact takes away at full level (*ours*).
pub const HYDROPHONE_DUCK: f32 = 0.7;

/// The wind's loudness, in steps (0: none below [`WIND_START`]).
pub fn wind_level(wind: f64) -> f32 {
    if wind.is_nan() || wind < WIND_START {
        return 0.0;
    }
    let step = ((wind - WIND_START) / WIND_STEP).floor() + 1.0;
    (step.min(WIND_STEPS) / WIND_STEPS) as f32
}

/// The gain of a bed `level` of the way through its cross-fade (0 out, 1 in): equal power,
/// so a bed coming in and one going out keep the loudness constant.
pub fn crossfade_gain(level: f32) -> f32 {
    (level.clamp(0.0, 1.0) * FRAC_PI_2).sin()
}

/// The hydrophone bed's level under the headphones: the knob, lowered by the loudest
/// contact's share of it (`loudest`: its gain over the knob, 0..1).
pub fn hydrophone_bed(knob: f32, loudest: f32) -> f32 {
    knob.clamp(0.0, 1.0) * (1.0 - HYDROPHONE_DUCK * loudest.clamp(0.0, 1.0))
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
        (opensh_core::rng::xorshift64_star(&mut self.rng) >> 40) as f32 / (1u64 << 24) as f32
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
        let t = (self.at / self.length.max(1e-3)).clamp(0.0, 1.0);
        let s = t * t * (3.0 - 2.0 * t);
        self.from + (self.to - self.from) * s
    }

    /// Advances by `dt` seconds; the wind's volume share and pitch factor.
    pub fn update(&mut self, dt: f32) -> (f32, f32) {
        self.at += dt.max(0.0);
        if self.at >= self.length {
            self.next();
        }
        let e = self.envelope();
        (
            GUST_FLOOR + (1.0 - GUST_FLOOR) * e,
            GUST_PITCH.0 + (GUST_PITCH.1 - GUST_PITCH.0) * e,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wind_starts_at_five_and_rises_in_steps() {
        assert_eq!(wind_level(0.0), 0.0);
        assert_eq!(wind_level(4.9), 0.0);
        assert_eq!(wind_level(f64::NAN), 0.0);
        assert_eq!(wind_level(5.0), 0.25);
        assert_eq!(wind_level(7.0), 0.25, "flat within a step");
        assert_eq!(wind_level(8.0), 0.5);
        assert_eq!(wind_level(11.0), 0.75);
        assert_eq!(wind_level(15.0), 1.0);
        assert_eq!(wind_level(40.0), 1.0);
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
        assert_eq!(hydrophone_bed(0.8, 0.0), 0.8);
        assert!(hydrophone_bed(0.8, 1.0) < 0.25);
        assert!(hydrophone_bed(0.8, 0.5) < hydrophone_bed(0.8, 0.2));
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
        let (lo, hi) = a.iter().fold((1.0f32, 0.0f32), |(lo, hi), (v, _)| {
            (lo.min(*v), hi.max(*v))
        });
        assert!(lo < 0.55 && hi > 0.8, "{lo}..{hi}: gusts and lulls in 60 s");
        assert!(
            a.iter().all(|(v, p)| (GUST_FLOOR..=1.0).contains(v)
                && (GUST_PITCH.0..=GUST_PITCH.1).contains(p))
        );
        // Smooth: no jump between 50 ms steps.
        assert!(a.windows(2).all(|w| (w[0].0 - w[1].0).abs() < 0.05));
        // Pitch rises with the gust.
        let (calm, gust) = (
            a.iter().min_by(|x, y| x.0.total_cmp(&y.0)),
            a.iter().max_by(|x, y| x.0.total_cmp(&y.0)),
        );
        assert!(gust.unwrap().1 > calm.unwrap().1);
    }
}
