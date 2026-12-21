//! The music configuration (`data/Sound/Music/music.cfg`): general timing values and the
//! playlists per game situation. Format: `notes/formats/music-cfg.md`.
//!
//! The file is in the shared INI dialect ([`crate::ini`], `;` comments). Unknown sections and
//! keys are ignored; counts that disagree with the listed tracks are resolved in favour of
//! the keys actually present.

use crate::FormatError;
use crate::ini::{Comments, Ini};

/// Timing values of `[GENERAL]` (seconds). Their meaning is Likely, from the names
/// (`notes/formats/music-cfg.md`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MusicGeneral {
    /// `CertainityTime` (sic): how long a new situation must persist before the music
    /// follows it. Stock 1.
    pub certainty_time: f32,
    /// `MinDuration`: how long a piece plays at least before another situation may
    /// replace it. Stock 20.
    pub min_duration: f32,
    /// `FadeTime`: how long the outgoing piece falls (100 → 60) before it is cut. Stock 2.
    pub fade_time: f32,
}

impl Default for MusicGeneral {
    fn default() -> Self {
        MusicGeneral {
            certainty_time: 1.0,
            min_duration: 20.0,
            fade_time: 2.0,
        }
    }
}

/// One situation's playlist.
#[derive(Debug, Clone, PartialEq)]
pub struct MusicState {
    /// The situation name as in `[STATES]` (e.g. `HIGH TENSION`).
    pub name: String,
    /// Track file names (relative to `data/Sound/Music/`), in file order.
    pub tracks: Vec<String>,
}

/// The parsed music configuration.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MusicConfig {
    /// `[GENERAL]`.
    pub general: MusicGeneral,
    /// Situations in `[STATES]` order.
    pub states: Vec<MusicState>,
}

impl MusicConfig {
    /// Parses `music.cfg` bytes. Errors only if no situation with a playlist is found.
    pub fn parse(bytes: &[u8]) -> Result<MusicConfig, FormatError> {
        let ini = Ini::parse(bytes, Comments::Inline);
        let mut general = MusicGeneral::default();
        if let Some(g) = ini.section("GENERAL") {
            let f = |k: &str, d: f32| g.get_f64(k).map_or(d, |v| v.max(0.0) as f32);
            general.certainty_time = f("CertainityTime", general.certainty_time);
            general.min_duration = f("MinDuration", general.min_duration);
            general.fade_time = f("FadeTime", general.fade_time);
        }
        // Situation names: `State1..StateN` of [STATES]; without that section every other
        // section that has a `Tracks` key.
        let mut names: Vec<String> = Vec::new();
        if let Some(s) = ini.section("STATES") {
            let n = s.get_i64("States").unwrap_or(0).clamp(0, 64) as usize;
            let mut i = 1;
            loop {
                match s.get(&format!("State{i}")) {
                    Some(name) if !name.is_empty() => names.push(name.to_string()),
                    _ if i <= n => {}
                    _ => break,
                }
                i += 1;
                if i > 64 {
                    break;
                }
            }
        }
        if names.is_empty() {
            names = ini
                .sections
                .iter()
                .filter(|s| s.get("Tracks").is_some())
                .map(|s| s.name.clone())
                .collect();
        }
        let mut states = Vec::new();
        for name in names {
            let Some(sec) = ini.section(&name) else {
                continue;
            };
            let declared = sec.get_i64("Tracks").unwrap_or(0).clamp(0, 256) as usize;
            let mut tracks = Vec::new();
            let mut i = 1;
            while i <= declared.max(1) || sec.get(&format!("Track{i}")).is_some() {
                if let Some(t) = sec.get(&format!("Track{i}"))
                    && !t.is_empty()
                {
                    tracks.push(t.to_string());
                }
                i += 1;
                if i > 256 {
                    break;
                }
            }
            states.push(MusicState { name, tracks });
        }
        if states.is_empty() {
            return Err(FormatError::invalid(0, "no music situations with tracks"));
        }
        Ok(MusicConfig { general, states })
    }

    /// True when at least one situation lists a track (a mod file may list none: the
    /// music then stays silent, logged by the player).
    pub fn has_tracks(&self) -> bool {
        self.states.iter().any(|s| !s.tracks.is_empty())
    }

    /// The situation `name` (case-insensitive).
    pub fn state(&self, name: &str) -> Option<&MusicState> {
        self.states
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "[GENERAL]\r\nCertainityTime=1\r\nMinDuration=20\r\nFadeTime=2.5\r\n\r\n[STATES]\r\nStates=2\r\nState1=NORMAL\r\nState2=HIGH TENSION\r\n\r\n[NORMAL]\r\nTracks=2\r\nTrack1=a.ogg\r\nTrack2=b LOOP.ogg\r\n\r\n[HIGH TENSION]\r\nTracks=1\r\nTrack1=c.ogg\r\n;Track2=d.ogg\r\n";

    #[test]
    fn parses_general_and_states() {
        let c = MusicConfig::parse(SAMPLE.as_bytes()).unwrap();
        assert_eq!(c.general.fade_time, 2.5);
        assert_eq!(c.general.min_duration, 20.0);
        assert_eq!(c.states.len(), 2);
        assert_eq!(c.states[1].name, "HIGH TENSION");
        assert_eq!(c.state("normal").unwrap().tracks, ["a.ogg", "b LOOP.ogg"]);
        assert_eq!(c.state("high tension").unwrap().tracks, ["c.ogg"]);
    }

    #[test]
    fn tracks_follow_keys_not_count() {
        let c = MusicConfig::parse(b"[S]\nTracks=5\nTrack1=x.ogg\nTrack3=z.ogg\n").unwrap();
        assert_eq!(c.states[0].tracks, ["x.ogg", "z.ogg"]);
    }

    #[test]
    fn missing_states_section_uses_track_sections() {
        let c = MusicConfig::parse(b"[A]\nTracks=1\nTrack1=x.ogg\n[B]\nfoo=1\n").unwrap();
        assert_eq!(c.states.len(), 1);
        assert_eq!(c.general, MusicGeneral::default());
    }

    /// A mod file with its situations but no track in any: it parses, and says it has no
    /// track (the game starts silent).
    #[test]
    fn situations_without_tracks_parse_with_no_tracks() {
        let text = "[GENERAL]\nFadeTime=2\n[STATES]\nStates=2\nState1=BEGIN\nState2=NORMAL\n\
                    [BEGIN]\nTracks=0\n[NORMAL]\nTracks=2\n;Track1=a.ogg\n";
        let c = MusicConfig::parse(text.as_bytes()).unwrap();
        assert_eq!(c.states.len(), 2);
        assert!(!c.has_tracks());
        assert!(MusicConfig::parse(SAMPLE.as_bytes()).unwrap().has_tracks());
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        assert!(MusicConfig::parse(b"\xff\x00garbage").is_err());
        assert!(MusicConfig::parse(b"").is_err());
    }
}
