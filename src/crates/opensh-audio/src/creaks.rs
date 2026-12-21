//! Hull creaks by depth. The four creak files `Creaks_Level1..4` are the entries of the
//! interiors' command-room playlist `Interior.Playlist.DepthCranks` (*data*, the `.dsd`);
//! the sound table's record of that name carries the playlist's volume. When a creak sounds
//! and which entry it plays follow OpenSH's creak schedule (*reference*,
//! `documentation/audio/event-mapping.md`, "Hull creaks by depth"):
//!
//! - the level is the deepest of the steps 10, 100, 150 and 200 m that the boat's depth at
//!   her reference point exceeds (none at 10 m or shallower); absolute depths, the same for
//!   every class and hull state;
//! - entering a level resets a growth term `g` to 0; `g` grows 0.1 per second spent at the
//!   level, up to 20;
//! - the first creak comes a uniform 5-15 s after the schedule starts, every later one a
//!   uniform `[14 + g, 24 + g]` s after the last;
//! - shallower than 8 m (the first step less 2 m) the schedule goes idle, so the next
//!   descent again waits 5-15 s for its first creak;
//! - each creak plays its level's entry, one lower for a draw `r` (uniform 0-100) under 25
//!   and one higher over 75, each only where that level exists.
//!
//! The schedule is a pure function of the depth, the time spent at the level and a seeded
//! draw: same inputs and seed, same creaks. Where the creak is heard (inside the hull) is the
//! caller's choice; the schedule runs wherever the player listens.

use crate::audio::{Audio, PlayParams};
use crate::bank::{Bus, SoundBank};
use crate::mixer::VoiceId;

/// Reference-point depths, metres, past which creak levels 1, 2, 3 and 4 begin (*reference*).
pub const LEVEL_STEPS: [f32; 4] = [10.0, 100.0, 150.0, 200.0];

/// Below this reference-point depth, metres, the schedule goes idle: the first step less
/// 2 m (*reference*).
pub const IDLE_DEPTH: f32 = LEVEL_STEPS[0] - 2.0;

/// Seconds from the schedule's start to its first creak, drawn uniformly (*reference*).
pub const FIRST_DELAY: (f32, f32) = (5.0, 15.0);

/// Seconds between creaks at growth 0, drawn uniformly; the growth term is added to both
/// ends (*reference*).
pub const INTERVAL: (f32, f32) = (14.0, 24.0);

/// Growth of the interval per second spent at one level (*reference*).
pub const GROWTH_PER_SECOND: f32 = 0.1;

/// Largest growth of the interval, seconds (*reference*).
pub const GROWTH_MAX: f32 = 20.0;

/// A draw (0-100) under this plays one level lower, where that level exists (*reference*).
pub const LOWER_BELOW: f32 = 25.0;

/// A draw (0-100) over this plays one level higher, where that level exists (*reference*).
pub const HIGHER_ABOVE: f32 = 75.0;

/// The name of the creak playlist's record in the sound table (*data*).
pub const PLAYLIST_RECORD: &str = "Interior.Playlist.DepthCranks";

/// The creak level 0 (none) or 1..=4 at reference-point depth `depth`, metres: the number of
/// [`LEVEL_STEPS`] the depth exceeds.
pub fn creak_level(depth: f32) -> u8 {
    LEVEL_STEPS.iter().filter(|&&s| depth > s).count() as u8
}

/// The range of the next interval, seconds, at growth `growth` (clamped to 0..=
/// [`GROWTH_MAX`]).
pub fn interval_range(growth: f32) -> (f32, f32) {
    let g = growth.clamp(0.0, GROWTH_MAX);
    (INTERVAL.0 + g, INTERVAL.1 + g)
}

/// The playlist level a creak at `level` (1..=4) plays for a draw `r` (0-100): one lower
/// under [`LOWER_BELOW`], one higher over [`HIGHER_ABOVE`], each only where that level
/// exists (else `level` itself). Level 0 stays 0.
pub fn pick_level(level: u8, r: f32) -> u8 {
    let top = LEVEL_STEPS.len() as u8;
    if level == 0 {
        0
    } else if r < LOWER_BELOW && level > 1 {
        level - 1
    } else if r > HIGHER_ABOVE && level < top {
        level + 1
    } else {
        level
    }
}

/// One creak to play.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Creak {
    /// The playlist level 1..=4 (`Creaks_Level<n>`).
    pub level: u8,
    /// Factor on the playlist's own volume (1 for a scheduled creak).
    pub volume: f32,
}

/// The creak schedule of one boat.
#[derive(Debug, Clone)]
pub struct HullCreaks {
    rng: u64,
    /// The level the boat is at (0: none).
    level: u8,
    /// Growth of the interval, seconds (0..=[`GROWTH_MAX`]).
    growth: f32,
    /// Seconds to the next creak; `None` while idle.
    countdown: Option<f32>,
}

impl HullCreaks {
    /// An idle schedule with a seed.
    pub fn new(seed: u64) -> HullCreaks {
        HullCreaks {
            rng: seed | 1,
            level: 0,
            growth: 0.0,
            countdown: None,
        }
    }

    /// Puts the schedule idle (a new mission, the boat shallower than [`IDLE_DEPTH`]); the
    /// seeded draws go on.
    pub fn reset(&mut self) {
        self.level = 0;
        self.growth = 0.0;
        self.countdown = None;
    }

    /// The level the boat is at (0: none).
    pub fn level(&self) -> u8 {
        self.level
    }

    /// The interval's growth, seconds.
    pub fn growth(&self) -> f32 {
        self.growth
    }

    /// Seconds to the next creak, `None` while idle.
    pub fn countdown(&self) -> Option<f32> {
        self.countdown
    }

    fn rand(&mut self) -> f32 {
        opensh_core::rng::unit_f32(opensh_core::rng::xorshift64_star(&mut self.rng)) // 0..1
    }

    fn uniform(&mut self, (lo, hi): (f32, f32)) -> f32 {
        lo + (hi - lo) * self.rand()
    }

    /// Advances `dt` seconds at reference-point depth `depth`, metres; returns the creak
    /// that sounds now, if one does. A timer that runs out with no level (between
    /// [`IDLE_DEPTH`] and the first step) sounds nothing and draws the next interval as after
    /// a creak (*ours*).
    pub fn update(&mut self, dt: f32, depth: f32) -> Option<Creak> {
        let dt = dt.max(0.0);
        // A NaN depth is idle too.
        if depth.is_nan() || depth < IDLE_DEPTH {
            self.reset();
            return None;
        }
        let level = creak_level(depth);
        if level != self.level {
            self.level = level;
            self.growth = 0.0;
        } else {
            self.growth = (self.growth + GROWTH_PER_SECOND * dt).min(GROWTH_MAX);
        }
        let Some(left) = self.countdown.map(|c| c - dt) else {
            self.countdown = Some(self.uniform(FIRST_DELAY));
            return None;
        };
        if left > 0.0 {
            self.countdown = Some(left);
            return None;
        }
        self.countdown = Some(self.uniform(interval_range(self.growth)));
        if level == 0 {
            return None;
        }
        let r = 100.0 * self.rand();
        Some(Creak {
            level: pick_level(level, r),
            volume: 1.0,
        })
    }
}

/// Resolved files of the four levels and the playlist's volume.
#[derive(Debug, Clone, PartialEq)]
pub struct CreakSounds {
    /// Virtual paths of levels 1..=4 (`None` where the data set lacks the file).
    pub files: [Option<String>; 4],
    /// Linear gain of the playlist's record ([`PLAYLIST_RECORD`], *data*: its `Volume`; 100
    /// in stock, OAE and GWX); 1 where the table lacks the record.
    pub gain: f32,
    /// The bus of the playlist's record (effects where the table lacks it).
    pub bus: Bus,
}

impl Default for CreakSounds {
    fn default() -> Self {
        CreakSounds {
            files: Default::default(),
            gain: 1.0,
            bus: Bus::Effects,
        }
    }
}

impl CreakSounds {
    /// Finds `Creaks_Level1..4` in the bank (the first of the file's numbered variants) and
    /// the playlist record's volume.
    pub fn from_bank(bank: &SoundBank) -> CreakSounds {
        let mut files: [Option<String>; 4] = Default::default();
        for (i, f) in files.iter_mut().enumerate() {
            *f = bank
                .resolve(&format!("Creaks_Level{}.wav", i + 1))
                .or_else(|| bank.resolve(&format!("Creaks_Level{}", i + 1)));
        }
        let record = bank.get(PLAYLIST_RECORD);
        CreakSounds {
            files,
            gain: record.map_or(1.0, |d| d.gain.clamp(0.0, 1.0)),
            bus: record.map_or(Bus::Effects, |d| d.bus),
        }
    }

    /// Plays a creak as an interior one-shot (inside the hull: not filtered as an exterior
    /// sound) at the playlist's volume times the creak's factor.
    pub fn play(&self, audio: &mut Audio, creak: &Creak) -> Option<VoiceId> {
        let path = self
            .files
            .get(creak.level.checked_sub(1)? as usize)?
            .as_ref()?;
        audio
            .play_file(
                path,
                self.bus,
                PlayParams {
                    volume: self.gain * creak.volume.max(0.0),
                    exterior: Some(false),
                    ..PlayParams::default()
                },
            )
            .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_fixed_reference_depth_steps() {
        for (depth, level) in [
            (0.0, 0),
            (9.9, 0),
            (10.0, 0),
            (10.1, 1),
            (99.0, 1),
            (100.0, 1),
            (101.0, 2),
            (149.0, 2),
            (151.0, 3),
            (199.0, 3),
            (201.0, 4),
            (400.0, 4),
        ] {
            assert_eq!(creak_level(depth), level, "{depth} m");
        }
    }

    /// Runs `seconds` at `depth` in 20 Hz steps; returns (step, creak) pairs.
    fn run(c: &mut HullCreaks, depth: f32, seconds: f32) -> Vec<(u32, Creak)> {
        let steps = (seconds * 20.0).round() as u32;
        (0..steps)
            .filter_map(|i| c.update(0.05, depth).map(|k| (i, k)))
            .collect()
    }

    #[test]
    fn first_creak_comes_after_5_to_15_seconds() {
        for seed in 1..200 {
            let mut c = HullCreaks::new(seed);
            let creaks = run(&mut c, 50.0, 16.0);
            let (step, _) = creaks.first().expect("a first creak within 16 s");
            let t = *step as f32 * 0.05;
            assert!((4.9..=15.1).contains(&t), "seed {seed}: {t}");
        }
    }

    /// The gaps between successive creaks, seconds.
    fn gaps(creaks: &[(u32, Creak)]) -> Vec<f32> {
        creaks
            .windows(2)
            .map(|w| (w[1].0 - w[0].0) as f32 * 0.05)
            .collect()
    }

    #[test]
    fn intervals_grow_from_14_24_to_34_44() {
        let mut c = HullCreaks::new(7);
        // Past the first creak, then the early intervals (growth under 3 s in 30 s).
        let early = run(&mut c, 120.0, 40.0);
        let first = gaps(&early);
        assert!(!first.is_empty());
        assert!(first.iter().all(|g| (13.9..=27.1).contains(g)), "{first:?}");
        // After 200 s at the level the growth is full.
        run(&mut c, 120.0, 170.0);
        assert!((c.growth() - GROWTH_MAX).abs() < 1e-3, "{}", c.growth());
        let late = gaps(&run(&mut c, 120.0, 600.0));
        assert!(late.len() > 10);
        assert!(late.iter().all(|g| (33.9..=44.1).contains(g)), "{late:?}");
        // The draws spread over the range.
        let lo = late.iter().cloned().fold(f32::MAX, f32::min);
        let hi = late.iter().cloned().fold(0.0, f32::max);
        assert!(lo < 37.0 && hi > 41.0, "{lo} {hi}");
    }

    #[test]
    fn each_interval_is_drawn_from_the_growth_at_its_creak() {
        for seed in 1..40 {
            let mut c = HullCreaks::new(seed);
            let mut last: Option<(u32, f32)> = None;
            for i in 0..(300 * 20) {
                if c.update(0.05, 120.0).is_some() {
                    if let Some((at, g)) = last {
                        let gap = (i - at) as f32 * 0.05;
                        let (lo, hi) = interval_range(g);
                        assert!(gap >= lo - 0.06 && gap <= hi + 0.06, "{seed}: {gap} {g}");
                    } else {
                        // The first creak comes within 15 s: its interval starts near [14, 24].
                        assert!(c.growth() < 1.6, "{}", c.growth());
                    }
                    last = Some((i, c.growth()));
                }
            }
        }
    }

    #[test]
    fn interval_range_at_zero_and_full_growth() {
        assert_eq!(interval_range(0.0), (14.0, 24.0));
        assert_eq!(interval_range(20.0), (34.0, 44.0));
        assert_eq!(interval_range(35.0), (34.0, 44.0));
    }

    #[test]
    fn growth_resets_on_a_level_change() {
        let mut c = HullCreaks::new(3);
        run(&mut c, 120.0, 100.0);
        assert!((c.growth() - 10.0).abs() < 0.01, "{}", c.growth());
        c.update(0.05, 160.0);
        assert_eq!(c.level(), 3);
        assert_eq!(c.growth(), 0.0);
        run(&mut c, 160.0, 10.0);
        assert!((c.growth() - 1.0).abs() < 0.01, "{}", c.growth());
        // Back up a level: reset again.
        c.update(0.05, 120.0);
        assert_eq!((c.level(), c.growth()), (2, 0.0));
    }

    #[test]
    fn idle_above_8_m_and_a_fresh_first_delay_after_it() {
        let mut c = HullCreaks::new(11);
        assert!(run(&mut c, 7.9, 600.0).is_empty());
        assert_eq!(c.countdown(), None);
        // Down to depth, creaking, then up to 7 m: idle.
        run(&mut c, 120.0, 300.0);
        assert!(c.growth() > 0.0);
        c.update(0.05, 7.0);
        assert_eq!((c.countdown(), c.level(), c.growth()), (None, 0, 0.0));
        // Down again: the first creak again 5-15 s after the start.
        let again = run(&mut c, 120.0, 16.0);
        let t = again[0].0 as f32 * 0.05;
        assert!((4.9..=15.1).contains(&t), "{t}");
        // Between 8 and 10 m the timer runs, but nothing sounds.
        let mut c = HullCreaks::new(12);
        assert!(run(&mut c, 9.0, 120.0).is_empty());
        assert!(c.countdown().is_some());
    }

    #[test]
    fn pick_is_25_50_25_clamped_at_the_ends() {
        assert_eq!(pick_level(2, 10.0), 1);
        assert_eq!(pick_level(2, 50.0), 2);
        assert_eq!(pick_level(2, 90.0), 3);
        assert_eq!(pick_level(1, 10.0), 1);
        assert_eq!(pick_level(4, 90.0), 4);
        assert_eq!(pick_level(0, 50.0), 0);
        // Over many seeded creaks at level 2: about a quarter each way.
        let mut counts = [0usize; 5];
        for seed in 1..40 {
            let mut c = HullCreaks::new(seed);
            for (_, k) in run(&mut c, 120.0, 3000.0) {
                counts[usize::from(k.level)] += 1;
            }
        }
        let n = counts.iter().sum::<usize>() as f32;
        assert!(n > 2000.0, "{n}");
        let share = |l: usize| counts[l] as f32 / n;
        assert_eq!(counts[0] + counts[4], 0);
        assert!((share(1) - 0.25).abs() < 0.03, "{counts:?}");
        assert!((share(2) - 0.5).abs() < 0.03, "{counts:?}");
        assert!((share(3) - 0.25).abs() < 0.03, "{counts:?}");
        // At the first and last level the clamped side stays at the level: 75/25.
        for (depth, level, other) in [(50.0, 1, 2), (250.0, 4, 3)] {
            let mut counts = [0usize; 5];
            for seed in 1..40 {
                let mut c = HullCreaks::new(seed);
                for (_, k) in run(&mut c, depth, 3000.0) {
                    counts[usize::from(k.level)] += 1;
                }
            }
            let n = counts.iter().sum::<usize>() as f32;
            assert_eq!(counts[level] + counts[other], n as usize, "{counts:?}");
            assert!((counts[level] as f32 / n - 0.75).abs() < 0.03, "{counts:?}");
        }
    }

    #[test]
    fn seeded() {
        let a = run(&mut HullCreaks::new(7), 180.0, 600.0);
        assert_eq!(a, run(&mut HullCreaks::new(7), 180.0, 600.0));
        assert_ne!(a, run(&mut HullCreaks::new(8), 180.0, 600.0));
        assert!(a.iter().all(|(_, k)| k.volume == 1.0));
    }

    #[test]
    fn the_level_volume_is_the_playlist_records() {
        use crate::bank::{MemoryFiles, SOUND_DIR, SoundFiles, level_gain};
        use opensh_formats::sdl::{SoundRecord, SoundTable};
        use std::sync::Arc;
        let bank = |records: Vec<SoundRecord>| {
            let mut files = MemoryFiles::default();
            files.insert("data/Sound/Creaks_Level2.wav", Vec::new());
            let files: Arc<dyn SoundFiles> = Arc::new(files);
            let listing = files.list(SOUND_DIR);
            SoundBank::with_table(SoundTable::from_records(records), files, listing)
        };
        let playlist = |volume: f32| SoundRecord {
            name: PLAYLIST_RECORD.into(),
            wave_name: "none".into(),
            category: 4,
            volume,
            ..SoundRecord::default()
        };
        let full = CreakSounds::from_bank(&bank(vec![playlist(100.0)]));
        assert_eq!(full.gain, 1.0);
        assert_eq!(full.files[0], None);
        assert!(full.files[1].is_some());
        let lower = CreakSounds::from_bank(&bank(vec![playlist(90.0)]));
        assert!((lower.gain - level_gain(0.9)).abs() < 1e-6);
        // No record: neutral.
        assert_eq!(CreakSounds::from_bank(&bank(Vec::new())).gain, 1.0);
    }
}
