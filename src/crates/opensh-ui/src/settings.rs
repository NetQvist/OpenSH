//! The settings the front-end option pages edit (`notes/observed/ui/front-end-menus.md`:
//! Options, Sound settings, Video settings; `notes/observed/career/career-menus.md`: Difficulty settings). Plain
//! data: the game applies them (renderer, audio buses, simulation realism) and stores
//! them; the screens only read and write this struct.
//!
//! The realism switches are those of `data/Cfg/GameplaySettings.cfg` in the order the
//! simulation reads them (`opensh_sim::realism::KEYS`); the game hands the data set's
//! presets and weights over as a [`RealismModel`] (this crate does not depend on the
//! simulation, ADR 0006).

/// Number of realism switches (`GameplaySettings.cfg`, `opensh_sim::realism::KEYS`).
pub const REALISM_OPTIONS: usize = 17;

/// Menu string id of the first realism option label (`2310 + k`), in switch order.
pub const REALISM_LABEL: u32 = 2310;
/// Menu string id of the first realism option description (`2340 + k`).
pub const REALISM_HELP: u32 = 2340;

/// The realism presets and weights of a data set, in switch order. Fill it from
/// `opensh_sim::realism::RealismSettings` (`presets[i].flags()`, `weights`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RealismModel {
    /// Easy, Normal, Hard, Realistic.
    pub presets: [[bool; REALISM_OPTIONS]; 4],
    /// Percent per switch; the realism percentage is the sum over the switches that are on.
    pub weights: [u32; REALISM_OPTIONS],
}

impl Default for RealismModel {
    /// No presets and no weights (every percentage 0) until the game provides the data.
    fn default() -> Self {
        RealismModel {
            presets: [[false; REALISM_OPTIONS]; 4],
            weights: [0; REALISM_OPTIONS],
        }
    }
}

/// A realism preset button of the difficulty page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    /// EASY.
    Easy = 0,
    /// NORMAL (the default).
    Normal = 1,
    /// HARD.
    Hard = 2,
    /// REALISTIC.
    Realistic = 3,
}

impl RealismModel {
    /// The percentage the menus show for a set of switches.
    pub fn percentage(&self, switches: &[bool; REALISM_OPTIONS]) -> u32 {
        switches
            .iter()
            .zip(&self.weights)
            .filter(|(on, _)| **on)
            .map(|(_, w)| w)
            .sum()
    }

    /// A preset's switches.
    pub fn preset(&self, p: Preset) -> [bool; REALISM_OPTIONS] {
        self.presets[p as usize]
    }
}

/// Languages, as menu file codes (`en`, `de`, `fr`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Languages {
    /// Menu texts (`data/Menu/<code>_menu.txt`).
    pub text: String,
    /// Speech.
    pub voice: String,
    /// Keyboard layout.
    pub keyboard: String,
}

impl Default for Languages {
    fn default() -> Self {
        Languages {
            text: "en".into(),
            voice: "en".into(),
            keyboard: "en".into(),
        }
    }
}

/// The language codes the selectors offer, with the menu strings of their names
/// (`English; voices` ... in the string table: 1871+, 1881+, 1901+).
pub const LANGUAGE_CODES: [&str; 3] = ["en", "de", "fr"];

/// Video settings page.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoSettings {
    /// Event camera (picture-in-picture of events).
    pub event_camera: bool,
    /// Full screen.
    pub full_screen: bool,
    /// "Synchronized" (our reading: vertical sync).
    pub vsync: bool,
    /// Texture quality high.
    pub high_textures: bool,
    /// Particle density 0..=100.
    pub particle_density: u32,
    /// The window's size in pixels at start (OpenSH's own setting, `[Video] Resolution`;
    /// `None`: the command line's size; `--width`/`--height` given on the command line win).
    pub resolution: Option<(u32, u32)>,
}

impl Default for VideoSettings {
    /// The observed state (event camera, full screen and high textures on, vsync off,
    /// particle density 100).
    fn default() -> Self {
        VideoSettings {
            event_camera: true,
            full_screen: true,
            vsync: false,
            high_textures: true,
            particle_density: 100,
            resolution: None,
        }
    }
}

/// Sound settings page. Volumes are fractions 0..=1 of full level (shown as dB, 0 dB =
/// full; the observed defaults are all 0 dB).
#[derive(Debug, Clone, PartialEq)]
pub struct AudioSettings {
    /// Music on.
    pub music: bool,
    /// General (master) volume.
    pub general: f32,
    /// Music volume.
    pub music_volume: f32,
    /// Effects volume.
    pub fx: f32,
    /// Speech volume.
    pub speech: f32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        AudioSettings {
            music: true,
            general: 1.0,
            music_volume: 1.0,
            fx: 1.0,
            speech: 1.0,
        }
    }
}

impl AudioSettings {
    /// A volume fraction in whole decibels as the page shows it (`0db` at full level;
    /// -60 dB stands for silence; ours).
    pub fn db(fraction: f32) -> i32 {
        if fraction <= 0.001 {
            -60
        } else {
            (20.0 * fraction.log10()).round().max(-60.0) as i32
        }
    }
}

/// The player's profile: the line of the top bar and the profiles list (observed PROFILES
/// page: a list of names, delete, a new name with Accept).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Profile {
    /// Rank (shown before the name; empty: the data's first rank).
    pub rank: String,
    /// Name of the current profile.
    pub name: String,
    /// The profiles' names, in the order they were made.
    pub names: Vec<String>,
}

/// The name of a new profile folder in the original (observed: "Player").
pub const DEFAULT_PROFILE: &str = "Player";

/// Everything the option pages edit.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Settings {
    /// Languages.
    pub languages: Languages,
    /// Video.
    pub video: VideoSettings,
    /// Sound.
    pub audio: AudioSettings,
    /// Realism switches in `GameplaySettings.cfg` order.
    pub realism: [bool; REALISM_OPTIONS],
    /// Top-bar profile.
    pub profile: Profile,
    /// The contact dialog's default answers ("Set as default action").
    pub spotting: SpottingDefaults,
    /// The academy certificates by profile.
    pub academy: crate::screens::academy::AcademyRecords,
}

/// The contact dialog's default answer per kind (`None`: ask;
/// [`crate::hud::spotting`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpottingDefaults(pub [Option<crate::hud::SpottingChoice>; 5]);

impl SpottingDefaults {
    /// The default for a kind.
    pub fn get(&self, kind: crate::hud::SpottedKind) -> Option<crate::hud::SpottingChoice> {
        self.0[kind.index()]
    }

    /// Sets (or clears) the default for a kind.
    pub fn set(
        &mut self,
        kind: crate::hud::SpottedKind,
        choice: Option<crate::hud::SpottingChoice>,
    ) {
        self.0[kind.index()] = choice;
    }
}

impl Settings {
    /// Settings with the realism of the data's Normal preset.
    pub fn with_realism(model: &RealismModel) -> Settings {
        Settings {
            realism: model.preset(Preset::Normal),
            ..Settings::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentages_and_db() {
        let mut m = RealismModel::default();
        m.weights[0] = 5;
        m.weights[3] = 6;
        m.presets[1][0] = true;
        let s = Settings::with_realism(&m);
        assert_eq!(m.percentage(&s.realism), 5);
        assert_eq!(m.percentage(&[true; REALISM_OPTIONS]), 11);
        assert_eq!(AudioSettings::db(1.0), 0);
        assert_eq!(AudioSettings::db(0.5), -6);
        assert_eq!(AudioSettings::db(0.0), -60);
    }
}
