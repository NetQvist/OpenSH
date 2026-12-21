//! The crew's voice lines: the officers' reports ([`crate::speech`], queued by
//! `opensh_audio::speaker`) and the crowd lines.

use super::*;
use opensh_formats::ini::{Comments, Ini};

/// The crew's voices.
#[derive(Debug)]
pub(super) struct CrewVoices {
    /// The voice lines of the language in use.
    pub(super) speech: SpeechIndex,
    /// The crew message table (priorities and timeouts of the reports).
    pub(super) messages: MessageTable,
    /// Voice set per officer.
    pub(super) cast: VoiceCast,
    pub(super) speaker: SpeechPlayer,
}

/// The voice lines of one language folder (German `Speech`, English `Speech_En`). A
/// language whose folder the data lacks has no voice lines at all: silence, no fallback to
/// the other language (OAE has German only).
pub fn speech_index(bank: &SoundBank, german: bool) -> SpeechIndex {
    let localization = bank.read_file(LOCALIZATION);
    let dir = speech_folder(localization.as_deref(), german);
    speech_index_in(|d| bank.list_files(d), &dir)
}

/// The language table naming the speech folders.
const LOCALIZATION: &str = "data/Cfg/Localization.cfg";

/// The speech folder of a voice language from `Localization.cfg` `[Speech]` (entry 0
/// English, 1 German: `data\Sound\Speech_En\`, `data\Sound\Speech\` in every set), as
/// a virtual path without the trailing slash; `SPEECH_FOLDERS` without the file or entry.
pub fn speech_folder(localization: Option<&[u8]>, german: bool) -> String {
    let index = usize::from(german);
    localization
        .and_then(|bytes| {
            let ini = Ini::parse(bytes, Comments::Inline);
            let v = ini.get("Speech", &index.to_string())?;
            let v = v.trim().replace('\\', "/");
            let v = v.trim_end_matches('/');
            (!v.is_empty()).then(|| v.to_string())
        })
        .unwrap_or_else(|| SPEECH_FOLDERS[index].to_string())
}

/// [`speech_index`] over any lister of the files below a folder, with the fallback folders.
pub fn speech_index_of(list: impl Fn(&str) -> Vec<String>, german: bool) -> SpeechIndex {
    speech_index_in(list, SPEECH_FOLDERS[usize::from(german)])
}

fn speech_index_in(list: impl Fn(&str) -> Vec<String>, dir: &str) -> SpeechIndex {
    let paths = list(dir);
    SpeechIndex::build(dir, paths.iter().map(String::as_str))
}

impl GameAudio {
    /// The voice language: German (`Speech`) or English (`Speech_En`, the default). When the
    /// data lacks the language's folder there are no voice lines (silence; OAE has no
    /// English voices), the other language is not used instead.
    pub fn set_voice_language(&mut self, german: bool) {
        self.crew.speech = speech_index(self.audio.bank(), german);
    }

    /// The crew's speech player (who speaks what now: [`SpeechPlayer::utterances`]).
    pub fn speech_player(&self) -> &SpeechPlayer {
        &self.crew.speaker
    }

    /// The voice set of each officer whose post the crew does not give a voice
    /// (`CrewView::voices`; the reports use the crew's voices where it does).
    pub fn set_voice_cast(&mut self, cast: VoiceCast) {
        self.crew.cast = cast;
    }

    /// The watch officer's rest after each report, seconds (his figure's clips,
    /// `documentation/audio/crew-speech.md`).
    pub fn set_watch_rest(&mut self, seconds: f64) {
        self.crew
            .speaker
            .set_rest(speech::Role::WatchOfficer.speaker(), seconds);
    }

    /// Queues the officers' voice lines for reports (from
    /// [`crate::events::EventLog::take_spoken`]): mood from the situation, priority and
    /// timeout from the crew message table, the intercom for officers in another
    /// compartment.
    pub fn speak(&mut self, reports: &[(Tick, Report)], snap: &Snapshot) {
        if self.run.paused || self.crew.speech.is_empty() {
            return;
        }
        let silent = snap.player.as_ref().is_some_and(|p| p.silent_running);
        let surfaced = snap.player.as_ref().is_none_or(|p| p.surfaced);
        let listening = self.listening.unwrap_or(Listening::Interior);
        // Each officer speaks in the voice of the man at his post (the roster's).
        let cast = snap
            .player
            .as_ref()
            .and_then(|p| p.crew.as_ref())
            .map_or(self.crew.cast, |c| self.crew.cast.with_crew(c));
        for (tick, r) in reports {
            let pressed = r.is_alarm()
                || self
                    .cues
                    .last_alarm
                    .is_some_and(|t| tick.seconds() - t < PRESSED_SECONDS);
            let mood = if silent {
                Mood::Silent
            } else if pressed {
                Mood::Pressed
            } else {
                Mood::Calm
            };
            let Some(role) = r.role() else {
                continue;
            };
            // On the hydrophone the crew is heard flat, as recorded.
            let channel = if self.headphones.worn.is_some() {
                opensh_audio::speaker::Channel::Direct
            } else {
                speech::channel(role, listening, surfaced)
            };
            let Some(request) =
                r.request(&self.crew.speech, &self.crew.messages, &cast, mood, channel)
            else {
                continue;
            };
            tracing::debug!(t = self.run.time, "voice {:?}", request.files);
            self.crew.speaker.say(request);
        }
    }

    /// Says the crowd lines the crew's state graphs ask for (`PlayPhrase`, e.g. the
    /// planesman's cheer `Ono_Cheers04` when the boat's torpedo hits). Lines of an officer
    /// (`<Role>_<Mood>_<Line>`, such as the lookout's "Ship spotted") are left to the
    /// reports, which say them with their numbers. A crowd line missing in the voice
    /// language's sets is replaced by the first of its kind (`Ono_Cheers01`: the German
    /// folders have only that one; *our choice*). Heard directly in the room, over the
    /// intercom elsewhere.
    pub fn say_crowd(&mut self, phrases: &[(opensh_assets::crew::Station, String)]) {
        if self.run.paused || self.crew.speech.is_empty() {
            return;
        }
        for (_, stem) in phrases {
            if opensh_audio::speech::parse_stem(stem).is_some() {
                continue;
            }
            let first = format!("{}01", stem.trim_end_matches(|c: char| c.is_ascii_digit()));
            let mut sets = self.crew.speech.sets();
            sets.push(opensh_audio::SHARED_SET);
            let Some(file) = [stem.as_str(), first.as_str()].iter().find_map(|s| {
                sets.iter()
                    .find_map(|&set| self.crew.speech.crowd(set, s).map(str::to_string))
            }) else {
                tracing::debug!("crowd line {stem}: no file");
                continue;
            };
            // Flat on the hydrophone too.
            let direct = self.headphones.worn.is_some()
                || self.listening.unwrap_or(Listening::Interior) == Listening::Interior;
            let channel = if direct {
                opensh_audio::speaker::Channel::Direct
            } else {
                opensh_audio::speaker::Channel::Intercom
            };
            self.crew.speaker.say(opensh_audio::speaker::SpeechRequest {
                speaker: CROWD_SPEAKER,
                priority: CROWD_PRIORITY,
                timeout: CROWD_TIMEOUT,
                channel,
                files: vec![file],
            });
        }
    }
}
