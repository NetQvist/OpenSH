//! How the background beds move (`documentation/game/sound.md`, "Ambience"): the five-step
//! switch from one bed to the next, the wind's gusts and silences, the sea above the water
//! with the wind, the hydrophone bed under loud contacts. Pure and seeded. Which beds play
//! where is [`crate::sound_map::beds`].
//!
//! The sound table gives each bed one looping file, its volume and radii and nothing about
//! switches, gusts or ducking (`notes/formats/sdl.md`: no fade or modulation field; the
//! stock `Ambient.Wind` has no pitch variation). Levels are on the sound table's volume
//! scale (`opensh_audio::level_gain`).

/// The bed inside the hull (the sound table's record).
pub const INTERIOR_BED: &str = "Ambient.Interior";
/// The bed of the radio room (the sound table's record; all three sets). It replaces the
/// interior's bed in the radio room.
pub const RADIO_ROOM_BED: &str = "Ambient.RadioRoom";
/// The wind's loop: played only while a gust runs ([`WindGusts`]).
pub const WIND_BED: &str = "Ambient.Wind";
/// The level table of a bed switch, in per cent (*reference*): read backwards for the bed
/// coming in (86, 93, 97, 99, 100), forwards for the one going out (99, 97, 93, 86, 30,
/// then stopped).
pub const SWITCH_LEVELS: [f32; 6] = [100.0, 99.0, 97.0, 93.0, 86.0, 30.0];
/// Steps of a bed switch (*reference*).
pub const SWITCH_STEPS: u32 = 5;
/// Seconds of one switch step (*reference*: a sixtieth of a second, so the whole switch
/// takes about 80 ms at any frame rate).
pub const SWITCH_STEP_S: f32 = 1.0 / 60.0;
/// Seconds a whole bed switch takes ([`SWITCH_STEPS`] × [`SWITCH_STEP_S`]).
pub const SWITCH_SECONDS: f32 = SWITCH_STEPS as f32 * SWITCH_STEP_S;
/// No wind is heard at or below this speed (m/s; *reference*).
pub const WIND_START: f64 = 5.0;
/// The silence before a gust: a share drawn evenly from this range (*reference*) ...
pub const WIND_PAUSE_SHARE: (f64, f64) = (0.5, 3.5);
/// ... times this many m/s less the wind (s; *reference*): about 5-38 s at 6 m/s, 1-7 s at
/// 15 m/s.
pub const WIND_PAUSE_WIND: f64 = 17.0;
/// A gust's five keys (*reference*): the level range of each key and the range of seconds
/// to the next one. The first and the last key are at 0.8; the last has no length.
pub const GUST_KEYS: [((f32, f32), (f32, f32)); 5] = [
    ((0.8, 0.8), (3.0, 5.0)),
    ((0.90, 1.05), (2.0, 4.0)),
    ((0.85, 0.95), (3.0, 6.0)),
    ((0.95, 1.15), (3.0, 6.0)),
    ((0.8, 0.8), (0.0, 0.0)),
];
/// A gust's level between its keys is held to this range (*reference*).
pub const GUST_CLAMP: (f32, f32) = (0.8, 1.0);
/// The gust's level above the water, in per cent: this at [`WIND_START`] ...
pub const WIND_LEVEL_AT_START: f64 = 85.0;
/// ... plus this per m/s above it (*reference*; full at 15 m/s).
pub const WIND_LEVEL_PER_MS: f64 = 1.5;
/// The wind's pitch: this playback-rate factor at [`WIND_START`] with a gust's draw 0 ...
pub const GUST_PITCH_LOW: f32 = 0.7;
/// ... rising by this share of [`GUST_PITCH_PER_MS`] per m/s above the start plus the
/// gust's draw (*reference*).
pub const GUST_PITCH_RANGE: f32 = 0.3;
/// See [`GUST_PITCH_RANGE`].
pub const GUST_PITCH_PER_MS: f32 = 0.02;
/// A gust's pitch draw is this times an even draw 0..1, at most 1 (*reference*).
pub const GUST_PITCH_DRAW: f32 = 1.5;
/// How much of the hydrophone bed's level the loudest contact takes away at full level
/// (*ours*: about 3 dB, gentle enough that turning onto a contact always makes the
/// headphones louder).
pub const HYDROPHONE_DUCK: f32 = 0.03;
/// The sea's bed above the water: its level share in a calm (*reference*) ...
pub const SEA_CALM_LEVEL: f32 = 0.82;
/// ... rising with the wind from [`SEA_CALM_WIND`] to [`SEA_ROUGH_WIND`] m/s to full.
pub const SEA_CALM_WIND: f64 = 4.0;
/// See [`SEA_CALM_WIND`].
pub const SEA_ROUGH_WIND: f64 = 15.0;

/// From this wind (m/s) on the rough sea's loop plays above the water, below it the calm
/// sea's.
pub const ROUGH_SEA_WIND: f64 = 7.0;
/// The loudest a weather loop (sea, wind, rain) is heard at its full level (dB below full
/// scale, the recording's own loudness and its table volume together; *ours*): a little
/// over the own boat's engines at flank speed from the external camera, well under speech.
/// The sets' recordings differ by up to 15 dB, so the table's volumes alone do not say how
/// loud a loop is heard.
pub const WEATHER_CEILING_DB: f32 = -32.0;

/// The gain that brings a loop heard at `loudness_db` down to `ceiling_db`; 1 for a quieter
/// one (never louder than the table has it).
pub fn ceiling_gain(loudness_db: f32, ceiling_db: f32) -> f32 {
    let over = loudness_db - ceiling_db;
    if over > 0.0 {
        10f32.powf(-over / 20.0)
    } else {
        1.0
    }
}

/// The rain loop's gain for the rain's `intensity` (0..1): in step with it, so rain setting
/// in is heard as faintly as it falls and light rain (0.5) is 6 dB below heavy.
pub fn rain_gain(intensity: f64) -> f32 {
    if intensity.is_nan() {
        return 0.0;
    }
    intensity.clamp(0.0, 1.0) as f32
}

/// Where a bed is in a switch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Switch {
    /// Coming in, this many seconds since the switch began.
    In(f32),
    /// Fully in.
    Full,
    /// Going out, this many seconds since the switch began.
    Out(f32),
}

impl Switch {
    /// The step (1 ..= [`SWITCH_STEPS`], more once done) `elapsed` seconds into a switch.
    pub fn step(elapsed: f32) -> u32 {
        // A hair over, so that n steps of 1/60 s land on step n + 1 despite rounding.
        let steps = (elapsed.max(0.0) / SWITCH_STEP_S + 1e-3).floor();
        1 + steps.min(1000.0) as u32
    }

    /// `dt` seconds later; `None` once a bed going out has finished (stop it).
    pub fn advance(self, dt: f32) -> Option<Self> {
        let dt = dt.max(0.0);
        match self {
            Self::In(t) if Self::step(t + dt) > SWITCH_STEPS => Some(Self::Full),
            Self::In(t) => Some(Self::In(t + dt)),
            Self::Full => Some(Self::Full),
            Self::Out(t) if Self::step(t + dt) > SWITCH_STEPS => None,
            Self::Out(t) => Some(Self::Out(t + dt)),
        }
    }

    /// The bed's level factor now (0..1; heard through the decibel law,
    /// `opensh_audio::factor_gain`).
    pub fn level(self) -> f32 {
        let at = |i: u32| SWITCH_LEVELS[i.min(SWITCH_STEPS) as usize] / 100.0;
        match self {
            Self::In(t) => at(SWITCH_STEPS.saturating_sub(Self::step(t))),
            Self::Full => 1.0,
            Self::Out(t) => at(Self::step(t)),
        }
    }

    /// A bed wanted (`true`) or not: starts or reverses the switch. A bed going out that is
    /// wanted again comes in afresh; a bed coming in that is no longer wanted goes out.
    pub fn want(self, wanted: bool) -> Self {
        match (self, wanted) {
            (Self::Out(_), true) => Self::In(0.0),
            (Self::In(_) | Self::Full, false) => Self::Out(0.0),
            (s, _) => s,
        }
    }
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

/// Whether the wind is heard at all (above [`WIND_START`]).
pub fn windy(wind: f64) -> bool {
    !wind.is_nan() && wind > WIND_START
}

/// The silence before a gust (s) in a wind of `wind` m/s for an even draw `r` (0..1).
pub fn gust_pause(wind: f64, r: f64) -> f64 {
    let (lo, hi) = WIND_PAUSE_SHARE;
    let share = lo + (hi - lo) * r.clamp(0.0, 1.0);
    share * (WIND_PAUSE_WIND - wind).max(0.0)
}

/// A gust's level factor above the water in a wind of `wind` m/s (0 at or below
/// [`WIND_START`]; at most 1).
pub fn wind_level(wind: f64) -> f32 {
    if !windy(wind) {
        return 0.0;
    }
    ((WIND_LEVEL_AT_START + WIND_LEVEL_PER_MS * (wind - WIND_START)) / 100.0).min(1.0) as f32
}

/// The wind's pitch in a wind of `wind` m/s for a gust's draw `c` (0..1): higher in a
/// stronger wind and with a stronger draw.
pub fn gust_pitch(wind: f64, c: f32) -> f32 {
    let above = (wind - WIND_START).max(0.0) as f32;
    GUST_PITCH_LOW + GUST_PITCH_RANGE * (GUST_PITCH_PER_MS * above + c.clamp(0.0, 1.0))
}

/// A gust's pitch draw from an even draw `r` (0..1): `min(1, 1.5 r)`.
pub fn gust_pitch_draw(r: f32) -> f32 {
    (GUST_PITCH_DRAW * r.max(0.0)).min(1.0)
}

/// One gust: five keys (seconds from its start, level), linear between them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GustCurve {
    /// The keys: seconds from the gust's start and the level there.
    pub keys: [(f32, f32); 5],
}

impl GustCurve {
    /// A gust from five pairs of even draws (0..1): each key's level and its length.
    pub fn from_draws(draws: [(f32, f32); 5]) -> Self {
        let mut keys = [(0.0, 0.0); 5];
        let mut at = 0.0;
        for (i, (((lo, hi), (short, long)), (rl, rt))) in
            GUST_KEYS.into_iter().zip(draws).enumerate()
        {
            keys[i] = (at, lo + (hi - lo) * rl.clamp(0.0, 1.0));
            at += short + (long - short) * rt.clamp(0.0, 1.0);
        }
        Self { keys }
    }

    /// Seconds the gust lasts (its last key).
    pub fn length(&self) -> f32 {
        self.keys[4].0
    }

    /// The gust's level `t` seconds after its start: linear between the keys, held to
    /// [`GUST_CLAMP`].
    pub fn level_at(&self, t: f32) -> f32 {
        let k = &self.keys;
        let raw = match k.iter().position(|(at, _)| *at > t) {
            None => k[4].1,
            Some(0) => k[0].1,
            Some(i) => {
                let ((t0, l0), (t1, l1)) = (k[i - 1], k[i]);
                l0 + (l1 - l0) * ((t - t0) / (t1 - t0).max(1e-6))
            }
        };
        raw.clamp(GUST_CLAMP.0, GUST_CLAMP.1)
    }
}

/// What the wind does now ([`WindGusts::update`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WindNow {
    /// Silence (a pause, or no wind).
    Silent,
    /// A gust runs: its level factor now (before the place's, [`wind_level`]) and its
    /// pitch factor; `started` on its first update.
    Gust {
        /// The curve's level now (0.8..1).
        level: f32,
        /// The gust's pitch factor.
        pitch: f32,
        /// The gust began with this update.
        started: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum GustState {
    /// Silence for this many more seconds.
    Pause(f64),
    /// A gust `at` seconds in.
    Gust {
        curve: GustCurve,
        at: f32,
        pitch: f32,
    },
}

/// The wind's gusts: a silence, then a gust, then a silence again, each drawn afresh from a
/// seeded generator ([`gust_pause`], [`GustCurve`], [`gust_pitch`]).
#[derive(Debug, Clone)]
pub struct WindGusts {
    rng: u64,
    state: GustState,
    /// The state has not been drawn yet (the first update draws the first silence).
    fresh: bool,
}

impl WindGusts {
    /// Gusts from a seed (same seed, same gusts).
    pub fn new(seed: u64) -> Self {
        Self {
            rng: seed | 1,
            state: GustState::Pause(0.0),
            fresh: true,
        }
    }

    fn random(&mut self) -> f32 {
        opensh_core::rng::unit_f32(opensh_core::rng::xorshift64_star(&mut self.rng))
    }

    fn pause(&mut self, wind: f64) -> GustState {
        let r = f64::from(self.random());
        GustState::Pause(gust_pause(wind, r))
    }

    fn gust(&mut self, wind: f64) -> GustState {
        let mut draws = [(0.0, 0.0); 5];
        for d in &mut draws {
            *d = (self.random(), self.random());
        }
        let c = gust_pitch_draw(self.random());
        GustState::Gust {
            curve: GustCurve::from_draws(draws),
            at: 0.0,
            pitch: gust_pitch(wind, c),
        }
    }

    /// A gust runs now.
    pub fn in_gust(&self) -> bool {
        matches!(self.state, GustState::Gust { .. })
    }

    /// Advances by `dt` seconds in a wind of `wind` m/s. A silence ends in a gust while the
    /// wind is above [`WIND_START`] (else another silence is drawn); a gust ends in a new
    /// silence at its last key, or at once when the wind falls to [`WIND_START`].
    pub fn update(&mut self, dt: f32, wind: f64) -> WindNow {
        if std::mem::take(&mut self.fresh) {
            self.state = self.pause(wind);
        }
        let dt = dt.max(0.0);
        match self.state {
            GustState::Pause(left) => {
                let left = left - f64::from(dt);
                if left > 0.0 {
                    self.state = GustState::Pause(left);
                    return WindNow::Silent;
                }
                if !windy(wind) {
                    self.state = self.pause(wind);
                    return WindNow::Silent;
                }
                self.state = self.gust(wind);
                match self.state {
                    GustState::Gust { curve, pitch, .. } => WindNow::Gust {
                        level: curve.level_at(0.0),
                        pitch,
                        started: true,
                    },
                    GustState::Pause(_) => WindNow::Silent,
                }
            }
            GustState::Gust { curve, at, pitch } => {
                let at = at + dt;
                if at >= curve.length() || !windy(wind) {
                    self.state = self.pause(wind);
                    return WindNow::Silent;
                }
                self.state = GustState::Gust { curve, at, pitch };
                WindNow::Gust {
                    level: curve.level_at(at),
                    pitch,
                    started: false,
                }
            }
        }
    }
}

/// The hydrophone bed's level under the headphones with the boat `depth` m down
/// ([`crate::sound_map::hydrophone_bed_level`]), lowered under the loudest contact
/// (`loudest`: its level, 0..1).
pub fn hydrophone_bed(depth: f64, loudest: f32) -> f32 {
    crate::sound_map::hydrophone_bed_level(depth)
        * (1.0 - HYDROPHONE_DUCK * loudest.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rain_is_heard_as_hard_as_it_falls() {
        assert_eq!(rain_gain(0.0), 0.0);
        assert_eq!(rain_gain(1.0), 1.0);
        assert_eq!(rain_gain(f64::NAN), 0.0);
        // The first second of rain setting in is all but silent.
        assert!(rain_gain(1.0 / 1200.0) < 0.001);
        assert_eq!(rain_gain(0.5), 0.5);
    }

    /// The switch run at `fps` until the bed going out stops: the levels of both beds at
    /// each frame and the seconds it took.
    fn switch_at(fps: f32) -> (Vec<(f32, f32)>, f32) {
        let dt = 1.0 / fps;
        let (mut coming, mut going) = (Switch::In(0.0), Some(Switch::Out(0.0)));
        let (mut levels, mut t) = (Vec::new(), 0.0);
        while let Some(g) = going {
            levels.push((coming.level(), g.level()));
            coming = coming.advance(dt).unwrap();
            going = g.advance(dt);
            t += dt;
        }
        (levels, t)
    }

    #[test]
    fn a_bed_switch_runs_five_steps_on_the_level_table() {
        let (levels, t) = switch_at(60.0);
        let pct: Vec<(f32, f32)> = levels
            .iter()
            .map(|(a, b)| ((a * 100.0).round(), (b * 100.0).round()))
            .collect();
        assert_eq!(
            pct,
            [
                (86.0, 99.0),
                (93.0, 97.0),
                (97.0, 93.0),
                (99.0, 86.0),
                (100.0, 30.0)
            ]
        );
        assert!((t - SWITCH_SECONDS).abs() < 1e-4, "{t}");
        assert!((SWITCH_SECONDS - 0.0833).abs() < 1e-3);
        // Fully in afterwards.
        assert_eq!(Switch::In(0.0).advance(0.1), Some(Switch::Full));
        assert_eq!(Switch::Full.level(), 1.0);
    }

    #[test]
    fn the_switch_takes_the_same_time_at_any_frame_rate() {
        let (slow, t60) = switch_at(60.0);
        let (fast, t144) = switch_at(144.0);
        // Over within a frame of 5/60 s at both rates.
        assert!((t60 - SWITCH_SECONDS).abs() <= 1.0 / 60.0 + 1e-4, "{t60}");
        assert!(
            (t144 - SWITCH_SECONDS).abs() <= 1.0 / 144.0 + 1e-4,
            "{t144}"
        );
        assert!((t60 - t144).abs() < 1.0 / 60.0, "{t60} vs {t144}");
        // The same five steps, each held for more frames at the higher rate.
        let mut steps: Vec<(f32, f32)> = fast;
        steps.dedup();
        assert_eq!(steps, slow);
        // A long frame finishes the switch at once.
        assert_eq!(Switch::Out(0.0).advance(0.5), None);
    }

    #[test]
    fn a_switch_reverses_when_the_place_changes_back() {
        assert_eq!(Switch::Out(0.03).want(true), Switch::In(0.0));
        assert_eq!(Switch::In(0.03).want(false), Switch::Out(0.0));
        assert_eq!(Switch::Full.want(false), Switch::Out(0.0));
        assert_eq!(Switch::Full.want(true), Switch::Full);
    }

    #[test]
    fn the_sea_and_the_hydrophone_bed() {
        // The sea swells a little with the wind: 0.82 in a calm, full at 15 m/s.
        assert!((sea_level(0.0) - 0.82).abs() < 1e-6);
        assert!((sea_level(9.5) - 0.91).abs() < 1e-5);
        assert_eq!(sea_level(20.0), 1.0);
        // A little lower the deeper (to 60 m), and under a loud contact.
        assert_eq!(hydrophone_bed(0.0, 0.0), 1.0);
        assert!((hydrophone_bed(30.0, 0.0) - 0.97).abs() < 1e-6);
        assert_eq!(hydrophone_bed(200.0, 0.0), hydrophone_bed(60.0, 0.0));
        assert!((hydrophone_bed(0.0, 1.0) - 0.97).abs() < 1e-6);
        assert!(hydrophone_bed(0.0, 0.5) < hydrophone_bed(0.0, 0.2));
    }

    #[test]
    fn the_wind_level_and_pitch() {
        assert_eq!(wind_level(0.0), 0.0);
        assert_eq!(wind_level(5.0), 0.0);
        assert_eq!(wind_level(f64::NAN), 0.0);
        assert!((wind_level(6.0) - 0.865).abs() < 1e-5);
        assert!((wind_level(10.0) - 0.925).abs() < 1e-5);
        assert_eq!(wind_level(15.0), 1.0);
        assert_eq!(wind_level(40.0), 1.0);
        // The pitch: 0.7 + 0.3 × (0.02 × (wind − 5) + c), c = min(1, 1.5 r).
        assert!((gust_pitch(5.0, 0.0) - 0.7).abs() < 1e-6);
        assert!((gust_pitch(15.0, 1.0) - 1.06).abs() < 1e-5);
        assert_eq!(gust_pitch_draw(0.5), 0.75);
        assert_eq!(gust_pitch_draw(0.9), 1.0);
    }

    #[test]
    fn gust_pauses_shrink_with_the_wind() {
        // (0.5 .. 3.5) × (17 − wind) s.
        assert!((gust_pause(6.0, 0.0) - 5.5).abs() < 1e-9);
        assert!((gust_pause(6.0, 1.0) - 38.5).abs() < 1e-9);
        assert!((gust_pause(15.0, 0.0) - 1.0).abs() < 1e-9);
        assert!((gust_pause(15.0, 1.0) - 7.0).abs() < 1e-9);
        assert_eq!(gust_pause(20.0, 0.5), 0.0);
    }

    #[test]
    fn gust_curve_keys_and_clamps() {
        // The lowest and highest draws: keys at 0.8 / 0.90 / 0.85 / 0.95 / 0.8 after
        // 3, 2, 3 and 3 s; and 0.8 / 1.05 / 0.95 / 1.15 / 0.8 after 5, 4, 6 and 6 s.
        let low = GustCurve::from_draws([(0.0, 0.0); 5]);
        let lk: Vec<(f32, f32)> = low.keys.to_vec();
        assert_eq!(
            lk,
            [
                (0.0, 0.8),
                (3.0, 0.9),
                (5.0, 0.85),
                (8.0, 0.95),
                (11.0, 0.8)
            ]
        );
        let high = GustCurve::from_draws([(1.0, 1.0); 5]);
        let hk: Vec<(f32, f32)> = high.keys.iter().map(|(t, l)| (*t, *l)).collect();
        for ((t, l), (wt, wl)) in hk.iter().zip([
            (0.0, 0.8),
            (5.0, 1.05),
            (9.0, 0.95),
            (15.0, 1.15),
            (21.0, 0.8),
        ]) {
            assert!((t - wt).abs() < 1e-5 && (l - wl).abs() < 1e-5, "{hk:?}");
        }
        assert_eq!(high.length(), 21.0);
        // Linear between the keys.
        assert!((low.level_at(1.5) - 0.85).abs() < 1e-5);
        assert!((low.level_at(4.0) - 0.875).abs() < 1e-5);
        // Held to 0.8 .. 1.0: the 1.05 and 1.15 keys are heard at full level.
        assert_eq!(high.level_at(5.0), 1.0);
        assert_eq!(high.level_at(15.0), 1.0);
        assert_eq!(high.level_at(0.0), 0.8);
        assert_eq!(high.level_at(30.0), 0.8);
        for i in 0..=220 {
            let l = high.level_at(i as f32 * 0.1);
            assert!((0.8..=1.0).contains(&l), "{l}");
        }
    }

    /// Runs the wind `seconds` at `wind` m/s; the gusts' (start, end) times and their
    /// levels and pitches.
    fn gusts(seed: u64, wind: f64, seconds: f32) -> (Vec<(f32, f32)>, Vec<WindNow>) {
        let dt = 0.05;
        let mut g = WindGusts::new(seed);
        let (mut spans, mut all) = (Vec::new(), Vec::new());
        let mut start = None;
        for i in 0..(seconds / dt) as usize {
            let t = i as f32 * dt;
            let now = g.update(dt, wind);
            match now {
                WindNow::Gust { started: true, .. } => start = Some(t),
                WindNow::Silent => {
                    if let Some(s) = start.take() {
                        spans.push((s, t));
                    }
                }
                WindNow::Gust { .. } => {}
            }
            all.push(now);
        }
        (spans, all)
    }

    #[test]
    fn gusts_come_with_silences_between_them_seeded() {
        let (spans, all) = gusts(7, 10.0, 600.0);
        assert_eq!(all, gusts(7, 10.0, 600.0).1, "deterministic");
        assert_ne!(all, gusts(8, 10.0, 600.0).1);
        assert!(spans.len() >= 10, "{spans:?}");
        // Each gust 11 to 21 s long; the silence before it (17 − 10) × 0.5 .. 3.5 s.
        for (s, e) in &spans {
            assert!((10.9..=21.1).contains(&(e - s)), "{s}..{e}");
        }
        for w in spans.windows(2) {
            let pause = w[1].0 - w[0].1;
            assert!((3.4..=24.6).contains(&pause), "{pause}");
        }
        // Levels within 0.8 .. 1; the pitch fixed for a gust, within the formula's range.
        for n in &all {
            if let WindNow::Gust { level, pitch, .. } = *n {
                assert!((0.8..=1.0).contains(&level));
                assert!((0.73..=1.03).contains(&pitch), "{pitch}");
            }
        }
        // Stronger wind, shorter silences: more gusts in the same time.
        let (strong, _) = gusts(7, 15.0, 600.0);
        assert!(
            strong.len() > spans.len(),
            "{} vs {}",
            strong.len(),
            spans.len()
        );
    }

    #[test]
    fn no_gusts_at_or_below_five_metres() {
        for wind in [0.0, 3.0, 5.0] {
            let (spans, all) = gusts(3, wind, 900.0);
            assert!(spans.is_empty(), "{wind}: {spans:?}");
            assert!(all.iter().all(|n| *n == WindNow::Silent));
        }
        // A gust running when the wind drops ends at once.
        let mut g = WindGusts::new(11);
        let mut t = 0.0;
        while !g.in_gust() {
            g.update(0.1, 12.0);
            t += 0.1;
            assert!(t < 200.0);
        }
        assert_eq!(g.update(0.1, 4.0), WindNow::Silent);
        assert!(!g.in_gust());
    }
}
