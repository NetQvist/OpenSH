//! Protection for the mixer against floods of one-shot sounds (`documentation/audio/one-shot-limits.md`,
//! "One-shot limits"): a ship's light flak fires several rounds a second per mount, and a
//! destroyer carries many mounts, so the event sounds would start dozens of voices a second.
//! The [`OneShotLimiter`] decides, before a one-shot starts, whether it plays:
//!
//! 1. **Distance**: a positional sound farther from the listener than its table
//!    `MaxRadius` is stopped outright, so it is not started (a one-shot that starts out of
//!    range is never heard).
//! 2. **Per source**: one source (a gun mount) starts the same sound at most once per
//!    [`LimitSettings::source_interval`]; faster rounds merge into the voice already playing.
//! 3. **Per sound**: at most [`LimitSettings::same_sound_max`] voices of one sound start
//!    within [`LimitSettings::same_sound_window`], and at most
//!    [`LimitSettings::same_sound_sounding`] of them sound at once; more merge into those.
//! 4. **Global**: at most [`LimitSettings::max_one_shots`] one-shots sound at once; when
//!    full, a new one replaces the quietest playing one if it is louder (*ours*: the table's
//!    `Priority` is no importance), else it is dropped.
//!
//! The mixer's own voice cap (`MixerSettings::max_voices`) stays the hard limit behind
//! this. Pure bookkeeping on the caller's clock; no audio is touched here (the caller stops
//! a replaced voice).

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use crate::mixer::VoiceId;

/// Limits (all *our choice*).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LimitSettings {
    /// Window of the per-sound limit, seconds.
    pub same_sound_window: f32,
    /// Voices of one sound started within the window.
    pub same_sound_max: usize,
    /// Voices of one sound sounding at once.
    pub same_sound_sounding: usize,
    /// Shortest time between two starts of the same sound by one source, seconds.
    pub source_interval: f32,
    /// One-shots sounding at once.
    pub max_one_shots: usize,
}

impl Default for LimitSettings {
    fn default() -> Self {
        LimitSettings {
            same_sound_window: 0.5,
            same_sound_max: 4,
            same_sound_sounding: 8,
            source_interval: 0.3,
            max_one_shots: 32,
        }
    }
}

/// A one-shot asking to start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OneShot<'a> {
    /// Sound-table name (or any stable key of the sample).
    pub sound: &'a str,
    /// The source (e.g. unit and gun mount), if the sound has one.
    pub source: Option<u64>,
    /// Distance to the listener, metres; `None` for sounds at the listener.
    pub distance: Option<f32>,
    /// The table's audible radius (0: unlimited).
    pub max_radius: f32,
    /// The gain it would start at, the record's level and the distance included
    /// ([`heard_gain`]): the quietest gives way when every slot is taken.
    pub loudness: f32,
    /// How long it sounds, seconds (start delay included).
    pub duration: f32,
}

/// Why a one-shot was not started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DropReason {
    /// Beyond its audible radius.
    OutOfRange,
    /// Its source started the same sound too recently (merged into that voice).
    SourceRepeat,
    /// Too many voices of the same sound just started (merged into them).
    SameSound,
    /// Every one-shot slot is taken by louder sounds.
    Busy,
}

/// The verdict on a one-shot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Start it.
    Play,
    /// Start it and stop this voice (the least important one sounding).
    Replace(VoiceId),
    /// Do not start it.
    Drop(DropReason),
}

/// Counts of the decisions so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LimitStats {
    /// Started (replacements included).
    pub played: u64,
    /// Started in place of another one-shot.
    pub replaced: u64,
    /// Not started: out of range.
    pub out_of_range: u64,
    /// Not started: merged into the same source's voice.
    pub source_repeat: u64,
    /// Not started: merged into the same sound's voices.
    pub same_sound: u64,
    /// Not started: all slots busy with louder sounds.
    pub busy: u64,
    /// Most one-shots sounding at once.
    pub peak: usize,
}

impl LimitStats {
    /// All one-shots not started.
    pub fn dropped(&self) -> u64 {
        self.out_of_range + self.source_repeat + self.same_sound + self.busy
    }
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    sound: u64,
    source: Option<u64>,
    start: f64,
    end: f64,
    loudness: f32,
    voice: Option<VoiceId>,
}

/// The one-shot gate (see the module docs).
#[derive(Debug, Clone, Default)]
pub struct OneShotLimiter {
    settings: LimitSettings,
    entries: Vec<Entry>,
    stats: LimitStats,
}

/// The gain a one-shot of linear `gain` (its record's level with the cue's factor) is heard
/// at `distance` m (`None`: at the listener) with the table's radii, by the
/// inverse-distance law in air (`spatial::distance_gain`; 0 beyond `max_radius`).
pub fn heard_gain(gain: f32, distance: Option<f32>, min_radius: f32, max_radius: f32) -> f32 {
    match distance {
        Some(d) => {
            gain * crate::spatial::distance_gain(
                d,
                min_radius,
                max_radius,
                crate::spatial::ROLLOFF_AIR,
            )
        }
        None => gain,
    }
}

fn key(sound: &str) -> u64 {
    let mut h = DefaultHasher::new();
    sound.to_ascii_lowercase().hash(&mut h);
    h.finish()
}

impl OneShotLimiter {
    /// A limiter with these limits.
    pub fn new(settings: LimitSettings) -> Self {
        OneShotLimiter {
            settings,
            entries: Vec::new(),
            stats: LimitStats::default(),
        }
    }

    /// The limits.
    pub fn settings(&self) -> &LimitSettings {
        &self.settings
    }

    /// Counts so far.
    pub fn stats(&self) -> LimitStats {
        self.stats
    }

    /// One-shots sounding at `now` (seconds).
    pub fn sounding(&self, now: f64) -> usize {
        self.entries.iter().filter(|e| e.end > now).count()
    }

    /// Forgets everything (a new mission, a pause that stopped the sounds).
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Decides whether `shot` starts at `now` (seconds, any monotonic clock). A `Play` or
    /// `Replace` is recorded at once; pass the voice that started to [`Self::bind`].
    pub fn admit(&mut self, shot: &OneShot<'_>, now: f64) -> Decision {
        let s = self.settings;
        // Entries matter for the longest of the windows and while they sound.
        let keep = f64::from(s.same_sound_window.max(s.source_interval));
        self.entries.retain(|e| e.end > now || now - e.start < keep);
        let decision = self.decide(shot, now);
        match decision {
            Decision::Drop(r) => {
                match r {
                    DropReason::OutOfRange => self.stats.out_of_range += 1,
                    DropReason::SourceRepeat => self.stats.source_repeat += 1,
                    DropReason::SameSound => self.stats.same_sound += 1,
                    DropReason::Busy => self.stats.busy += 1,
                }
                return decision;
            }
            Decision::Replace(v) => {
                self.stats.replaced += 1;
                // The replaced voice ends now.
                for e in self.entries.iter_mut().filter(|e| e.voice == Some(v)) {
                    e.end = now;
                }
            }
            Decision::Play => {}
        }
        self.stats.played += 1;
        self.entries.push(Entry {
            sound: key(shot.sound),
            source: shot.source,
            start: now,
            end: now + f64::from(shot.duration.max(0.05)),
            loudness: shot.loudness,
            voice: None,
        });
        self.stats.peak = self.stats.peak.max(self.sounding(now));
        decision
    }

    /// Ties the voice that started for the last admitted one-shot to it (so a later
    /// replacement can stop it).
    pub fn bind(&mut self, voice: VoiceId) {
        if let Some(e) = self.entries.last_mut() {
            e.voice = Some(voice);
        }
    }

    /// The last admitted one-shot did not start after all (unknown sound, full queue).
    pub fn unbind(&mut self) {
        if self.entries.pop().is_some() {
            self.stats.played = self.stats.played.saturating_sub(1);
        }
    }

    fn decide(&self, shot: &OneShot<'_>, now: f64) -> Decision {
        let s = self.settings;
        if let Some(d) = shot.distance
            && shot.max_radius > 0.0
            && d > shot.max_radius
        {
            return Decision::Drop(DropReason::OutOfRange);
        }
        let sound = key(shot.sound);
        if let Some(src) = shot.source
            && self.entries.iter().any(|e| {
                e.sound == sound
                    && e.source == Some(src)
                    && now - e.start < f64::from(s.source_interval)
            })
        {
            return Decision::Drop(DropReason::SourceRepeat);
        }
        let same = self
            .entries
            .iter()
            .filter(|e| e.sound == sound && now - e.start < f64::from(s.same_sound_window))
            .count();
        let sounding_same = self
            .entries
            .iter()
            .filter(|e| e.sound == sound && e.end > now)
            .count();
        if same >= s.same_sound_max || sounding_same >= s.same_sound_sounding {
            return Decision::Drop(DropReason::SameSound);
        }
        let sounding: Vec<&Entry> = self.entries.iter().filter(|e| e.end > now).collect();
        if sounding.len() < s.max_one_shots {
            return Decision::Play;
        }
        // Full: the quietest sounding one-shot gives way to a louder one.
        let victim = sounding
            .iter()
            .min_by(|a, b| a.loudness.total_cmp(&b.loudness));
        match victim {
            Some(v) if shot.loudness > v.loudness => match v.voice {
                Some(id) => Decision::Replace(id),
                None => Decision::Drop(DropReason::Busy),
            },
            _ => Decision::Drop(DropReason::Busy),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bank::level_gain;

    fn shot(sound: &str, source: Option<u64>, distance: f32) -> OneShot<'_> {
        OneShot {
            sound,
            source,
            distance: Some(distance),
            max_radius: 3000.0,
            loudness: heard_gain(1.0, Some(distance), 100.0, 3000.0),
            duration: 2.0,
        }
    }

    fn admit(l: &mut OneShotLimiter, s: &OneShot<'_>, now: f64, voice: u64) -> Decision {
        let d = l.admit(s, now);
        if !matches!(d, Decision::Drop(_)) {
            l.bind(VoiceId(voice));
        }
        d
    }

    #[test]
    fn beyond_the_radius_is_not_started() {
        let mut l = OneShotLimiter::new(LimitSettings::default());
        assert_eq!(
            l.admit(&shot("gun", None, 3500.0), 0.0),
            Decision::Drop(DropReason::OutOfRange)
        );
        assert_eq!(l.admit(&shot("gun", None, 2500.0), 0.0), Decision::Play);
    }

    #[test]
    fn one_source_merges_its_fast_rounds() {
        // A 20 mm mount at 8 rounds a second for 2.5 s: one voice per 0.3 s at most.
        let mut l = OneShotLimiter::new(LimitSettings::default());
        let mut played = 0;
        for i in 0..20 {
            if !matches!(
                admit(
                    &mut l,
                    &shot("mg", Some(7), 500.0),
                    f64::from(i) * 0.125,
                    i as u64
                ),
                Decision::Drop(_)
            ) {
                played += 1;
            }
        }
        assert_eq!(played, 7);
        assert_eq!(l.stats().source_repeat, 13);
    }

    #[test]
    fn many_sources_of_one_sound_are_capped_per_window() {
        // 12 mounts firing together: 4 voices in the 0.5 s window.
        let mut l = OneShotLimiter::new(LimitSettings::default());
        let played = (0..12)
            .filter(|&m| {
                !matches!(
                    admit(&mut l, &shot("mg", Some(m), 500.0), 0.0, m),
                    Decision::Drop(_)
                )
            })
            .count();
        assert_eq!(played, 4);
        assert_eq!(l.stats().same_sound, 8);
        // Later rounds of other mounts play again once the window has passed.
        assert_eq!(
            admit(&mut l, &shot("mg", Some(20), 500.0), 0.6, 99),
            Decision::Play
        );
    }

    #[test]
    fn the_global_cap_keeps_the_loudest_sounds() {
        let settings = LimitSettings {
            max_one_shots: 3,
            ..LimitSettings::default()
        };
        let mut l = OneShotLimiter::new(settings);
        for (i, name) in ["a", "b", "c"].iter().enumerate() {
            let d = admit(&mut l, &shot(name, None, 1000.0 + i as f32), 0.0, i as u64);
            assert_eq!(d, Decision::Play);
        }
        assert_eq!(l.sounding(0.1), 3);
        // As loud a sound but farther, so quieter: dropped.
        assert_eq!(
            l.admit(&shot("d", None, 2000.0), 0.1),
            Decision::Drop(DropReason::Busy)
        );
        // Nearer: replaces the quietest (voice 2, the farthest at 1002 m).
        assert_eq!(
            admit(&mut l, &shot("e", None, 100.0), 0.1, 3),
            Decision::Replace(VoiceId(2))
        );
        // A louder record far off: replaces the quietest left (voice 1, at 1001 m).
        let mut loud = shot("f", None, 2500.0);
        loud.loudness = heard_gain(1.0, Some(500.0), 100.0, 3000.0);
        assert_eq!(admit(&mut l, &loud, 0.2, 4), Decision::Replace(VoiceId(1)));
        // The table's priority plays no part: a quiet record does not get in.
        let mut quiet = shot("q", None, 100.0);
        quiet.loudness = heard_gain(level_gain(0.3), Some(100.0), 100.0, 3000.0);
        assert_eq!(l.admit(&quiet, 0.2), Decision::Drop(DropReason::Busy));
        assert_eq!(l.sounding(0.2), 3);
        // Once they have ended there is room again.
        assert_eq!(
            admit(&mut l, &shot("g", None, 2000.0), 3.0, 5),
            Decision::Play
        );
        let s = l.stats();
        assert_eq!((s.played, s.replaced, s.busy, s.peak), (6, 2, 2, 3));
    }

    #[test]
    fn a_flood_never_exceeds_the_cap() {
        // Ten mounts of three sounds, 10 rounds a second each for 30 s.
        let mut l = OneShotLimiter::new(LimitSettings::default());
        let names = ["mg", "gun", "big"];
        let mut voice = 0;
        let mut started_per_second = vec![0u32; 30];
        for step in 0..300 {
            let now = f64::from(step) * 0.1;
            for m in 0..10u64 {
                let s = shot(names[m as usize % 3], Some(m), 300.0 + m as f32);
                voice += 1;
                if !matches!(admit(&mut l, &s, now, voice), Decision::Drop(_)) {
                    started_per_second[step as usize / 10] += 1;
                }
                assert!(l.sounding(now) <= l.settings().max_one_shots);
            }
        }
        // 3 sounds × 4 per 0.5 s at most: 24 a second; of 2 s sounds at most 8 of each
        // at once.
        assert!(
            started_per_second.iter().all(|&n| n <= 24),
            "{started_per_second:?}"
        );
        assert!(l.stats().peak <= 24);
    }
}
