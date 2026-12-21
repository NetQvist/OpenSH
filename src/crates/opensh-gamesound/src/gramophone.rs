//! The radio room's gramophone (the radio man's "Gramophone" menu: play, stop, previous,
//! next; the data's `Gramophone_play` .. `Gramophone_next`, no key in any set).
//!
//! The records are the files of the sound table's `Music.Gramophone` folder
//! (`data/Sound/Gramophone/`: stock and OAE one MP3, GWX 28 Ogg files and the MP3), played
//! in file-name order, one after the other and round again; the table's
//! `Music.GramophoneNoise` (the needle's crackle) plays under them. *Ours*: the order, the
//! wrap, the bus (music, so the music volume sets it), and the situation music falling
//! silent while a record plays; the original's gramophone is not observed.
//!
//! Whether it plays also goes to the rooms' props ([`Gramophone::take_cue`]): the crew's
//! cue stream carries the data's `Gramophone_play` when a record starts and
//! `Gramophone_stop` when it falls silent, and the packs' gramophone graph turns the record
//! on them (`opensh_assets::fittings::PropRig`).

use opensh_assets::crew::CrewOrder;
use opensh_audio::{Audio, Bus, PlayParams, StreamParams, VoiceId};
use opensh_vfs::Vfs;

/// The sound table record whose wave name is the records' folder.
pub const RECORDS: &str = "Music.Gramophone";
/// The sound table record of the needle's noise.
pub const NOISE: &str = "Music.GramophoneNoise";
/// The records' folder when the table has no record for it.
const DEFAULT_FOLDER: &str = "Gramophone";
/// Fade when a record is stopped or changed (s).
const FADE: f32 = 0.3;
/// The order the rooms' props hear when a record starts playing (the data's command of the
/// radio man's menu; the packs' gramophone graph turns the record on it).
pub const PLAY_ORDER: &str = "Gramophone_play";
/// The order the rooms' props hear when the gramophone falls silent (the packs' gramophone
/// graph stops the record where it stands on it).
pub const STOP_ORDER: &str = "Gramophone_stop";
/// The order group of the gramophone's orders: the radio man's (*ours*: his menu holds
/// them).
pub const ORDER_GROUP: &str = "AnyRadio";

/// An order to the gramophone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GramophoneOrder {
    /// Play the current record (from its start).
    Play,
    /// Stop.
    Stop,
    /// The next record (playing).
    Next,
    /// The previous record (playing).
    Prev,
}

/// The records of a data set: the audio files of the folder `folder` (a wave name below
/// `data/Sound`), by file name.
pub fn records(files: &Vfs, folder: &str) -> Vec<String> {
    let dir = format!("data/Sound/{}", folder.trim().replace('\\', "/"));
    records_in(files.files_in(&dir).into_iter().map(|e| e.path.clone()))
}

/// The audio files among `paths`, by file name (case ignored).
pub fn records_in(paths: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut v: Vec<String> = paths
        .into_iter()
        .filter(|p| {
            let l = p.to_ascii_lowercase();
            l.ends_with(".ogg") || l.ends_with(".mp3") || l.ends_with(".wav")
        })
        .collect();
    v.sort_by_key(|p| p.to_ascii_lowercase());
    v
}

/// The gramophone's state: its records, the one on the turntable, what plays.
#[derive(Debug, Default)]
pub struct Gramophone {
    records: Vec<String>,
    track: usize,
    voice: Option<VoiceId>,
    noise: Option<VoiceId>,
    /// The last order taken (the game's order number, [`Gramophone::order`]).
    last: Option<u32>,
    /// Whether the props were last told it plays ([`Gramophone::take_cue`]).
    cued: bool,
}

impl Gramophone {
    /// A gramophone with these records ([`records`]).
    pub fn new(records: Vec<String>) -> Self {
        Self {
            records,
            ..Self::default()
        }
    }

    /// The records' folder of the sound table (`Music.Gramophone`'s wave name).
    pub fn folder(audio: &Audio) -> String {
        let t = audio.bank().table();
        t.find(RECORDS)
            .and_then(|i| t.records.get(i))
            .map(|r| r.wave_name.trim().to_string())
            .filter(|w| !w.is_empty())
            .unwrap_or_else(|| DEFAULT_FOLDER.to_string())
    }

    /// The records.
    pub fn records(&self) -> &[String] {
        &self.records
    }

    /// The record on the turntable (index into [`Self::records`]).
    pub fn track(&self) -> usize {
        self.track
    }

    /// A record plays.
    pub fn playing(&self) -> bool {
        self.voice.is_some()
    }

    /// The gramophone's cue for the crew's cue stream: the props' order when it started
    /// playing ([`PLAY_ORDER`]) or fell silent ([`STOP_ORDER`]) since the last call; `None`
    /// when that has not changed (a record ending and the next starting is no change).
    pub fn take_cue(&mut self) -> Option<CrewOrder> {
        let playing = self.playing();
        cue(&mut self.cued, playing)
    }

    /// Takes the game's order number `serial` with its order, once (the same number again
    /// is ignored, so the game can hand its last order every frame).
    pub fn order(&mut self, audio: &mut Audio, serial: u32, order: GramophoneOrder) {
        if self.last == Some(serial) {
            return;
        }
        self.last = Some(serial);
        let n = self.records.len();
        if n == 0 {
            return;
        }
        match order {
            GramophoneOrder::Play => {}
            GramophoneOrder::Stop => {
                self.stop(audio);
                return;
            }
            GramophoneOrder::Next => self.track = (self.track + 1) % n,
            GramophoneOrder::Prev => self.track = (self.track + n - 1) % n,
        }
        self.start(audio);
    }

    /// Per frame: the next record when one ends.
    pub fn update(&mut self, audio: &mut Audio) {
        let Some(v) = self.voice else {
            return;
        };
        if !audio.is_playing(v) && !self.records.is_empty() {
            self.track = (self.track + 1) % self.records.len();
            self.start(audio);
        }
    }

    /// Stops the record and the noise.
    pub fn stop(&mut self, audio: &mut Audio) {
        for v in [self.voice.take(), self.noise.take()].into_iter().flatten() {
            audio.stop(v, FADE);
        }
    }

    fn start(&mut self, audio: &mut Audio) {
        if let Some(v) = self.voice.take() {
            audio.stop(v, FADE);
        }
        let Some(path) = self.records.get(self.track).cloned() else {
            return;
        };
        let p = StreamParams {
            bus: Bus::Music,
            fade_in: 0.1,
            ..StreamParams::default()
        };
        match audio.play_stream(&path, p) {
            Ok(v) => self.voice = Some(v),
            Err(e) => tracing::warn!("gramophone {path}: {e}"),
        }
        if self.noise.is_none() && audio.bank().id(NOISE).is_some() {
            let p = PlayParams {
                bus: Some(Bus::Music),
                looping: Some(true),
                ..PlayParams::default()
            };
            self.noise = audio.play(NOISE, p).ok();
        }
    }
}

/// The order for a gramophone now `playing` that the props were last told `cued` about
/// (which it updates); `None` without a change.
fn cue(cued: &mut bool, playing: bool) -> Option<CrewOrder> {
    if *cued == playing {
        return None;
    }
    *cued = playing;
    Some(CrewOrder {
        name: if playing { PLAY_ORDER } else { STOP_ORDER }.to_string(),
        group: ORDER_GROUP,
        value: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The props hear the play when a record starts, nothing while records follow one
    /// another, and the stop when it falls silent.
    #[test]
    fn the_cue_is_the_change_of_playing() {
        let mut cued = false;
        assert_eq!(cue(&mut cued, false), None);
        let play = cue(&mut cued, true).expect("play");
        assert_eq!((play.name.as_str(), play.group), (PLAY_ORDER, ORDER_GROUP));
        assert_eq!(cue(&mut cued, true), None);
        assert_eq!(
            cue(&mut cued, false).map(|o| o.name),
            Some(STOP_ORDER.into())
        );
        assert_eq!(cue(&mut cued, false), None);
        assert!(Gramophone::default().take_cue().is_none());
    }

    #[test]
    fn records_are_the_audio_files_by_name() {
        let r = records_in(
            [
                "G/002.ogg",
                "G/001.OGG",
                "G/readme.txt",
                "G/Gramophone1.mp3",
            ]
            .map(String::from),
        );
        assert_eq!(r, ["G/001.OGG", "G/002.ogg", "G/Gramophone1.mp3"]);
    }
}
