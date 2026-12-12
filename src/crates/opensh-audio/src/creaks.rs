//! Hull creaks by depth. The data has four unreferenced one-shot files `Creaks_Level1..4`
//! (the table's `Interior.Playlist.DepthCranks` is a placeholder), so which depth plays which
//! level, and how often, is ours: every threshold and interval below is a **guess**
//! (`documentation/audio.md`). The model is pure and seeded: same inputs and seed, same
//! creaks.

use crate::audio::{Audio, PlayParams};
use crate::bank::{Bus, SoundBank};
use crate::mixer::VoiceId;

/// Tuning of [`HullCreaks`] (all values guesses).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CreakConfig {
    /// Depth the hull is rated for, metres (guess: the boat's test depth; pass the real
    /// one from the unit's data).
    pub test_depth: f32,
    /// Stress (see [`HullCreaks::stress`]) at which level 1, 2, 3 and 4 begin.
    pub thresholds: [f32; 4],
    /// Seconds between creaks at the lowest level (average).
    pub slow_interval: f32,
    /// Seconds between creaks at the highest stress (average).
    pub fast_interval: f32,
    /// Stress added at full hull damage.
    pub damage_weight: f32,
    /// Stress added per m/s of descent (dive rate), capped at 3 m/s; ascent adds nothing.
    pub dive_rate_weight: f32,
}

impl Default for CreakConfig {
    fn default() -> Self {
        CreakConfig {
            test_depth: 100.0,
            thresholds: [0.35, 0.55, 0.75, 0.95],
            slow_interval: 40.0,
            fast_interval: 6.0,
            damage_weight: 0.25,
            dive_rate_weight: 0.04,
        }
    }
}

/// What the model needs to know of the boat.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HullState {
    /// Depth below the surface, metres (0 or less: on the surface, silent).
    pub depth: f32,
    /// Vertical speed, m/s, positive while diving.
    pub depth_rate: f32,
    /// Hull damage 0..1.
    pub damage: f32,
}

/// One creak to play.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Creak {
    /// The file level 1..=4 (`Creaks_Level<n>`).
    pub level: u8,
    /// Gain 0..1, louder with stress.
    pub volume: f32,
}

/// Schedules creaks.
#[derive(Debug, Clone)]
pub struct HullCreaks {
    cfg: CreakConfig,
    rng: u64,
    countdown: f32,
}

impl HullCreaks {
    /// A creak scheduler with a seed.
    pub fn new(cfg: CreakConfig, seed: u64) -> HullCreaks {
        let mut c = HullCreaks {
            cfg,
            rng: seed | 1,
            countdown: 0.0,
        };
        c.countdown = c.next_interval(0.0);
        c
    }

    fn rand(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32 / (1u64 << 24) as f32 // 0..1
    }

    /// Stress of the hull: depth as a fraction of the test depth, plus diving speed and
    /// damage. Level thresholds are compared with this.
    pub fn stress(&self, s: &HullState) -> f32 {
        if s.depth <= 0.0 {
            return 0.0;
        }
        let c = &self.cfg;
        s.depth / c.test_depth.max(1.0)
            + s.depth_rate.clamp(0.0, 3.0) * c.dive_rate_weight
            + s.damage.clamp(0.0, 1.0) * c.damage_weight
    }

    /// Level 0 (silent) or 1..=4 for a stress value.
    pub fn level(&self, stress: f32) -> u8 {
        self.cfg.thresholds.iter().filter(|&&t| stress >= t).count() as u8
    }

    /// Average seconds between creaks at `stress` (slow at the first threshold, fast at
    /// the last threshold plus 0.25).
    pub fn mean_interval(&self, stress: f32) -> f32 {
        let c = &self.cfg;
        let lo = c.thresholds[0];
        let hi = c.thresholds[3] + 0.25;
        let t = ((stress - lo) / (hi - lo).max(0.01)).clamp(0.0, 1.0);
        c.slow_interval + (c.fast_interval - c.slow_interval) * t
    }

    fn next_interval(&mut self, stress: f32) -> f32 {
        // 0.5x .. 1.5x of the mean: irregular but bounded.
        self.mean_interval(stress) * (0.5 + self.rand())
    }

    /// Advances by `dt` seconds; returns a creak when one is due. Below the first
    /// threshold nothing sounds and the timer is held.
    pub fn update(&mut self, dt: f32, s: &HullState) -> Option<Creak> {
        let stress = self.stress(s);
        let level = self.level(stress);
        if level == 0 {
            return None;
        }
        self.countdown -= dt.max(0.0);
        if self.countdown > 0.0 {
            return None;
        }
        self.countdown = self.next_interval(stress);
        // One in five creaks is a level lower than the stress calls for (variety).
        let level = if level > 1 && self.rand() < 0.2 {
            level - 1
        } else {
            level
        };
        let volume = (0.35 + 0.65 * (stress / (self.cfg.thresholds[3] + 0.25)).clamp(0.0, 1.0))
            * (0.8 + 0.2 * self.rand());
        Some(Creak { level, volume })
    }
}

/// Resolved files of the four levels.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CreakSounds {
    /// Virtual paths of levels 1..=4 (`None` where the data set lacks the file).
    pub files: [Option<String>; 4],
}

impl CreakSounds {
    /// Finds `Creaks_Level1..4` in the bank (the first of the file's numbered variants).
    pub fn from_bank(bank: &SoundBank) -> CreakSounds {
        let mut files: [Option<String>; 4] = Default::default();
        for (i, f) in files.iter_mut().enumerate() {
            *f = bank
                .resolve(&format!("Creaks_Level{}.wav", i + 1))
                .or_else(|| bank.resolve(&format!("Creaks_Level{}", i + 1)));
        }
        CreakSounds { files }
    }

    /// Plays a creak as an interior one-shot on the effects bus (inside the hull: not
    /// filtered as an exterior sound).
    pub fn play(&self, audio: &mut Audio, creak: &Creak) -> Option<VoiceId> {
        let path = self
            .files
            .get(creak.level.checked_sub(1)? as usize)?
            .as_ref()?;
        audio
            .play_file(
                path,
                Bus::Effects,
                PlayParams {
                    volume: creak.volume,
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

    fn at(depth: f32) -> HullState {
        HullState {
            depth,
            ..HullState::default()
        }
    }

    #[test]
    fn levels_follow_depth_fraction() {
        let c = HullCreaks::new(CreakConfig::default(), 1);
        assert_eq!(c.level(c.stress(&at(0.0))), 0);
        assert_eq!(c.level(c.stress(&at(20.0))), 0);
        assert_eq!(c.level(c.stress(&at(40.0))), 1);
        assert_eq!(c.level(c.stress(&at(60.0))), 2);
        assert_eq!(c.level(c.stress(&at(80.0))), 3);
        assert_eq!(c.level(c.stress(&at(120.0))), 4);
    }

    #[test]
    fn diving_fast_and_damage_raise_the_level() {
        let c = HullCreaks::new(CreakConfig::default(), 1);
        let calm = at(50.0);
        let diving = HullState {
            depth_rate: 3.0,
            ..calm
        };
        let hurt = HullState {
            damage: 1.0,
            ..calm
        };
        assert!(c.level(c.stress(&diving)) > c.level(c.stress(&calm)));
        assert!(c.level(c.stress(&hurt)) > c.level(c.stress(&calm)));
        // Ascending adds nothing.
        let up = HullState {
            depth_rate: -3.0,
            ..calm
        };
        assert_eq!(c.stress(&up), c.stress(&calm));
    }

    #[test]
    fn deeper_means_more_often() {
        let c = HullCreaks::new(CreakConfig::default(), 1);
        assert!(c.mean_interval(0.4) > c.mean_interval(0.8));
        assert!(c.mean_interval(0.8) > c.mean_interval(1.3));
        assert_eq!(c.mean_interval(5.0), CreakConfig::default().fast_interval);
    }

    fn run(seed: u64, depth: f32, seconds: u32) -> Vec<(u32, Creak)> {
        let mut c = HullCreaks::new(CreakConfig::default(), seed);
        let mut out = Vec::new();
        for i in 0..seconds * 10 {
            if let Some(k) = c.update(0.1, &at(depth)) {
                out.push((i, k));
            }
        }
        out
    }

    #[test]
    fn silent_near_the_surface() {
        assert!(run(5, 10.0, 600).is_empty());
    }

    #[test]
    fn seeded_and_irregular() {
        let a = run(7, 90.0, 600);
        assert_eq!(a, run(7, 90.0, 600));
        assert_ne!(a, run(8, 90.0, 600));
        assert!(a.len() > 20, "{}", a.len());
        let gaps: Vec<u32> = a.windows(2).map(|w| w[1].0 - w[0].0).collect();
        assert!(gaps.iter().max() != gaps.iter().min());
        assert!(a.iter().all(|(_, k)| (1..=4).contains(&k.level)));
        assert!(a.iter().all(|(_, k)| k.volume > 0.0 && k.volume <= 1.0));
        // Deeper: more creaks than shallower.
        assert!(run(7, 45.0, 600).len() < a.len());
    }
}
