//! The music player: playlists per game situation (`music.cfg`, `notes/formats/music-cfg.md`),
//! streamed tracks, the hand-over between them (`documentation/game/sound.md`, "Music").
//!
//! The game calls [`MusicPlayer::begin_mission`] when a mission starts,
//! [`MusicPlayer::set_situation`] whenever its idea of the situation changes (patrol,
//! contact, battle ...) and [`MusicPlayer::update`] once per frame after [`Audio::update`].
//! The mission's first track comes from `BEGIN` and plays to its end. A situation change
//! waits for the certainty time and the current track's minimum play time, then the next
//! track loads for [`LOAD_WINDOW`] and starts at full level while the old one falls along
//! [`fade_out_level`] over `FadeTime` and is cut; [`LOAD_WINDOW`] before a track ends the
//! next one is chosen from the situation that holds then and starts when it ends. The
//! timing values come from the config's `[GENERAL]`; shuffle versus sequence and the loop
//! rule are our choices.

use opensh_formats::music::{MusicConfig, MusicGeneral};

use crate::audio::{Audio, StreamParams};
use crate::bank::{Bus, level_gain};
use crate::mixer::VoiceId;

/// The situations of the stock config's `[STATES]` (their order there is this order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Situation {
    /// Start of a mission.
    Begin,
    /// Nothing happening (patrol).
    Normal,
    /// Combat.
    Battle,
    /// Contact, danger rising.
    Tension,
    /// Close to being hit or hunted.
    HighTension,
    /// Mission won.
    Victory,
    /// Mission lost.
    Defeat,
    /// Celebration (e.g. back in port).
    Joy,
}

impl Situation {
    /// All situations.
    pub const ALL: [Situation; 8] = [
        Situation::Begin,
        Situation::Normal,
        Situation::Battle,
        Situation::Tension,
        Situation::HighTension,
        Situation::Victory,
        Situation::Defeat,
        Situation::Joy,
    ];

    /// The name the config uses for this situation.
    pub fn config_name(self) -> &'static str {
        match self {
            Situation::Begin => "BEGIN",
            Situation::Normal => "NORMAL",
            Situation::Battle => "BATTLE",
            Situation::Tension => "TENSION",
            Situation::HighTension => "HIGH TENSION",
            Situation::Victory => "VICTORY",
            Situation::Defeat => "DEFEAT",
            Situation::Joy => "JOY",
        }
    }

    /// Victory and defeat cut in before the minimum play time, after [`FINAL_CUT_IN_AFTER`]
    /// of the current track (twoteam/behaviour_spec_two_team.md 8.4 (A)); no other
    /// situation does, high tension included.
    pub fn is_final(self) -> bool {
        matches!(self, Situation::Victory | Situation::Defeat)
    }
}

/// How long the current track must have played before victory or defeat cut in (s;
/// twoteam/behaviour_spec_two_team.md 8.4 (A), "about 4 s").
pub const FINAL_CUT_IN_AFTER: f32 = 4.0;

/// Extra time beyond the fade a track must play before another situation takes over (s;
/// twoteam/behaviour_spec_two_team.md 8.4 (A): the minimum play time is at least `FadeTime`
/// + 4 s).
pub const MIN_PLAY_BEYOND_FADE: f32 = 4.0;

/// The minimum play time in force: the config's `MinDuration`, raised to at least
/// `FadeTime` + [`MIN_PLAY_BEYOND_FADE`] (twoteam/behaviour_spec_two_team.md 8.4 (A)).
pub fn effective_min_duration(general: &MusicGeneral) -> f32 {
    general
        .min_duration
        .max(general.fade_time + MIN_PLAY_BEYOND_FADE)
}

/// How the next track of a playlist is chosen. The config does not say; the default is a
/// plain random pick that may repeat (twoteam/behaviour_spec_two_team.md 8.4 (A)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// A random track each time, repeats allowed.
    Shuffle,
    /// File order, wrapping.
    Sequence,
}

/// Seconds a track loads before it is switched in: a situation change starts the new
/// track this long after the decision, and the next track of a playlist is chosen this long
/// before the current one ends. *Reference.*
pub const LOAD_WINDOW: f32 = 3.0;

/// The level (0..1 on the table's 0..100 scale) an outgoing track falls to over `FadeTime`
/// before it is cut (100 → 60; through [`level_gain`] −37.6 dB). *Reference.*
pub const FADE_FLOOR: f32 = 0.6;

/// The falling level of an outgoing track at `c` = elapsed / `FadeTime` (clamped to 0..1):
/// `1 − 0.4 c²` (100 − 40 c² on the 0..100 scale): 1 at the start, 0.9 halfway
/// (−9.4 dB through [`level_gain`]), [`FADE_FLOOR`] at the end. *Reference.*
pub fn fade_out_level(c: f32) -> f32 {
    let c = if c.is_nan() { 0.0 } else { c.clamp(0.0, 1.0) };
    1.0 - (1.0 - FADE_FLOOR) * c * c
}

/// The rising level of the current track after the listening place changed (leaving the
/// hydrophone, [`MusicPlayer::rise`]) at `c` = elapsed / `FadeTime`: the falling curve run
/// backwards, [`FADE_FLOOR`] → 1 (*reference* for the ends, *ours* for running the same
/// curve backwards).
pub fn rise_level(c: f32) -> f32 {
    let c = if c.is_nan() { 1.0 } else { c.clamp(0.0, 1.0) };
    fade_out_level(1.0 - c)
}

#[derive(Debug)]
struct Playing {
    id: VoiceId,
    /// Config track name (or the path of a free file).
    name: String,
    looping: bool,
    /// Seconds since the track started.
    age: f32,
    /// The situation (index into the config) it was chosen for; `None` for a free file.
    state: Option<usize>,
    /// The mission's first track (from `BEGIN`): `NORMAL` never cuts it.
    first: bool,
    /// Progress 0..1 of a rise after the listening place changed (`None`: full level).
    rise: Option<f32>,
}

#[derive(Debug)]
struct FadingOut {
    id: VoiceId,
    /// Progress 0..1 along [`fade_out_level`].
    t: f32,
    dur: f32,
}

/// When a decided track starts.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Wait {
    /// After the load window: seconds left.
    Load(f32),
    /// When the current track ends (chosen [`LOAD_WINDOW`] before).
    End,
}

/// A track decided and loading.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pending {
    /// The situation (index into the config) it comes from.
    state: usize,
    wait: Wait,
    /// The mission's first track.
    first: bool,
}

#[derive(Debug, Default)]
struct Cursor {
    order: Vec<usize>,
    next: usize,
    last: Option<usize>,
}

/// Runs the music of a game. Not tied to a thread; call from the game thread that owns
/// the [`Audio`].
#[derive(Debug)]
pub struct MusicPlayer {
    config: MusicConfig,
    order: Order,
    rng: u64,
    volume: f32,
    cursors: Vec<Cursor>,
    desired: Option<usize>,
    desired_for: f32,
    current: Option<Playing>,
    outgoing: Vec<FadingOut>,
    /// The track decided and loading.
    pending: Option<Pending>,
    /// The situation whose set is only placeholder files (silence): nothing plays for it.
    silent: Option<usize>,
    /// The listener wears the headphones (the music is muted there).
    headphones: bool,
}

/// Looping rule (ours): a file whose name contains "LOOP" repeats until the situation
/// changes; the others play once, then the next track of the playlist follows.
pub fn is_loop_track(name: &str) -> bool {
    name.to_ascii_lowercase().contains("loop")
}

/// Placeholder tracks of the mod packs (`Empty.ogg`) are silence: such entries are skipped.
fn is_placeholder(name: &str) -> bool {
    let stem = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem = opensh_vfs::without_extension(stem);
    stem.eq_ignore_ascii_case("empty")
}

impl MusicPlayer {
    /// A player for a parsed config; `seed` makes the shuffle repeatable. A config without
    /// a single track is logged once: such a player stays silent.
    pub fn new(config: MusicConfig, seed: u64) -> MusicPlayer {
        if !config.has_tracks() {
            tracing::warn!("music: no track in any situation; the music stays silent");
        }
        let n = config.states.len();
        MusicPlayer {
            config,
            order: Order::Shuffle,
            rng: seed | 1,
            volume: 1.0,
            cursors: (0..n).map(|_| Cursor::default()).collect(),
            desired: None,
            desired_for: 0.0,
            current: None,
            outgoing: Vec::new(),
            pending: None,
            silent: None,
            headphones: false,
        }
    }

    /// Chooses shuffle or sequence.
    pub fn with_order(mut self, order: Order) -> MusicPlayer {
        self.order = order;
        self
    }

    /// Gain of every music voice (the options dial is the music bus; this is for fades).
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
    }

    /// The config's timing values.
    pub fn general(&self) -> MusicGeneral {
        self.config.general
    }

    /// The config.
    pub fn config(&self) -> &MusicConfig {
        &self.config
    }

    /// True while a piece is playing.
    pub fn is_playing(&self) -> bool {
        self.current.is_some()
    }

    /// Config name of the current track (the path for a free file).
    pub fn current_track(&self) -> Option<&str> {
        self.current.as_ref().map(|c| c.name.as_str())
    }

    /// Voice of the current piece.
    pub fn current_voice(&self) -> Option<VoiceId> {
        self.current.as_ref().map(|c| c.id)
    }

    /// True while a decided track is loading (it starts when its window ends).
    pub fn is_loading(&self) -> bool {
        self.pending.is_some()
    }

    /// A mission starts: its first track comes from `BEGIN`, switched in when its
    /// [`LOAD_WINDOW`] ends at full level, and plays to its end (`NORMAL` never cuts it;
    /// then the situation that holds takes over). Without a `BEGIN` set, or with only
    /// placeholder files in it, the situation's own music follows at once.
    pub fn begin_mission(&mut self) {
        self.pending = self
            .config
            .states
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(Situation::Begin.config_name()))
            .filter(|&i| !self.is_silent_set(i) && !self.config.states[i].tracks.is_empty())
            .map(|state| Pending {
                state,
                wait: Wait::Load(LOAD_WINDOW),
                first: true,
            });
    }

    /// The listening place changed (leaving the hydrophone): the current track rises from
    /// [`FADE_FLOOR`] to full level over `FadeTime` along [`rise_level`].
    pub fn rise(&mut self) {
        if let Some(c) = &mut self.current {
            c.rise = Some(0.0);
        }
    }

    /// Where the listener is: on the headphones (`worn`) or not. Taking them off is a change
    /// of listening place: the current track [rises](MusicPlayer::rise).
    pub fn set_headphones(&mut self, worn: bool) {
        if std::mem::replace(&mut self.headphones, worn) && !worn {
            self.rise();
        }
    }

    /// Forgets the headphones without a rise: the mission they were worn in has ended, and
    /// the music bus comes back with the menu, not as a change of listening place.
    pub fn reset_headphones(&mut self) {
        self.headphones = false;
    }

    /// Asks for a situation. The change takes effect once it has been asked for
    /// continuously for `CertainityTime` seconds and the current piece has played
    /// the minimum play time ([`effective_min_duration`]; victory and defeat wait only
    /// [`FINAL_CUT_IN_AFTER`]); the new track then loads for [`LOAD_WINDOW`].
    pub fn set_situation(&mut self, s: Situation) {
        self.set_state_name(s.config_name());
    }

    /// Like [`MusicPlayer::set_situation`] for a state name of the config (mod packs may
    /// add their own).
    pub fn set_state_name(&mut self, name: &str) {
        let idx = self
            .config
            .states
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(name));
        if idx != self.desired {
            self.silent = None;
            self.desired = idx;
            self.desired_for = 0.0;
        }
    }

    /// Config name of the situation asked for (`None`: none, e.g. while a free file such
    /// as the menu track plays).
    pub fn situation(&self) -> Option<&str> {
        self.desired.map(|i| self.config.states[i].name.as_str())
    }

    /// Forgets the requested situation (what plays plays on).
    pub fn clear_situation(&mut self) {
        self.desired = None;
        self.desired_for = 0.0;
    }

    /// Fades the music out over `fade` seconds along [`fade_out_level`], then cuts it, and
    /// forgets the requested situation and any track loading.
    pub fn stop(&mut self, audio: &mut Audio, fade: f32) {
        self.clear_situation();
        self.pending = None;
        if let Some(c) = self.current.take() {
            self.begin_fade_out(audio, c.id, fade);
        }
    }

    /// Plays one file now at full level, the old piece falling along [`fade_out_level`]
    /// (the menu track, credits), and forgets the requested situation and any track
    /// loading, so the situation music does not come back over it. The file loops when
    /// asked; it stays until [`MusicPlayer::stop`] or the next situation asked for.
    pub fn play_file(
        &mut self,
        audio: &mut Audio,
        path: &str,
        looping: bool,
    ) -> Result<(), crate::AudioError> {
        self.clear_situation();
        self.pending = None;
        self.start_track(audio, path, path, looping, None, false)
    }

    fn rand(&mut self) -> u32 {
        (opensh_core::rng::xorshift64_star(&mut self.rng) >> 32) as u32
    }

    /// True when the state names tracks and all of them are placeholder files (`Empty`): the
    /// set is silence (the packs' start and cruising sets; a silent start set is skipped at
    /// the mission's start, [`MusicPlayer::begin_mission`]).
    fn is_silent_set(&self, state: usize) -> bool {
        let tracks = &self.config.states[state].tracks;
        !tracks.is_empty() && tracks.iter().all(|t| is_placeholder(t))
    }

    /// Playable track indices of a state: resolved to a file, not a placeholder.
    fn playable(&self, audio: &Audio, state: usize) -> Vec<usize> {
        self.config.states[state]
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| !is_placeholder(t) && resolve(audio, t).is_some())
            .map(|(i, _)| i)
            .collect()
    }

    fn pick(&mut self, audio: &Audio, state: usize) -> Option<usize> {
        let playable = self.playable(audio, state);
        if playable.is_empty() {
            return None;
        }
        let order = self.order;
        if order == Order::Shuffle {
            // Plain random pick; the same track may come twice.
            let pick = playable[self.rand() as usize % playable.len()];
            self.cursors[state].last = Some(pick);
            return Some(pick);
        }
        let mut cur = std::mem::take(&mut self.cursors[state]);
        cur.order.retain(|i| playable.contains(i));
        if cur.next >= cur.order.len() {
            cur.order = playable.clone();
            cur.next = 0;
        }
        let pick = cur.order[cur.next];
        cur.next += 1;
        cur.last = Some(pick);
        self.cursors[state] = cur;
        Some(pick)
    }

    /// Starts a track of `state` (`first`: the mission's first); false when none plays.
    fn start_state_track(&mut self, audio: &mut Audio, state: usize, first: bool) -> bool {
        // A few attempts: a file that fails to open is skipped.
        for _ in 0..4 {
            let Some(i) = self.pick(audio, state) else {
                return false;
            };
            let name = self.config.states[state].tracks[i].clone();
            let Some(path) = resolve(audio, &name) else {
                continue;
            };
            let looping = is_loop_track(&name);
            match self.start_track(audio, &name, &path, looping, Some(state), first) {
                Ok(()) => return true,
                Err(e) => tracing::warn!(track = %name, error = %e, "music track skipped"),
            }
        }
        false
    }

    /// Starts a track at full level; the old one falls along [`fade_out_level`] over
    /// `FadeTime`, then is cut.
    fn start_track(
        &mut self,
        audio: &mut Audio,
        name: &str,
        path: &str,
        looping: bool,
        state: Option<usize>,
        first: bool,
    ) -> Result<(), crate::AudioError> {
        let fade = self.config.general.fade_time;
        let id = audio.play_stream(
            path,
            StreamParams {
                bus: Bus::Music,
                volume: self.volume,
                looping,
                // Decoded at least the load window ahead, so the end is known in time.
                ring_seconds: crate::stream::DEFAULT_RING_SECONDS.max(LOAD_WINDOW + 1.0),
                ..StreamParams::default()
            },
        )?;
        if let Some(old) = self.current.take() {
            self.begin_fade_out(audio, old.id, fade);
        }
        self.current = Some(Playing {
            id,
            name: name.to_string(),
            looping,
            age: 0.0,
            state,
            first,
            rise: None,
        });
        self.silent = None;
        Ok(())
    }

    fn begin_fade_out(&mut self, audio: &mut Audio, id: VoiceId, dur: f32) {
        if dur <= 0.0 {
            audio.stop(id, 0.0);
        } else {
            self.outgoing.push(FadingOut { id, t: 0.0, dur });
        }
    }

    /// True for `VICTORY` and `DEFEAT`.
    fn is_final_state(&self, state: usize) -> bool {
        let name = &self.config.states[state].name;
        Situation::ALL
            .iter()
            .any(|s| s.is_final() && name.eq_ignore_ascii_case(s.config_name()))
    }

    /// Switches in a decided track: a silent set fades the music out; else a track of the
    /// situation at full level (nothing playable: the old track plays on or ends).
    fn switch(&mut self, audio: &mut Audio, p: Pending) {
        if self.is_silent_set(p.state) {
            if let Some(c) = self.current.take() {
                self.begin_fade_out(audio, c.id, self.config.general.fade_time);
            }
            self.silent = Some(p.state);
        } else {
            self.start_state_track(audio, p.state, p.first);
        }
    }

    /// The decision of this frame while nothing loads: a situation change (after the
    /// certainty time and the current track's minimum play time; with nothing playing at
    /// once), or the next track chosen [`LOAD_WINDOW`] before the current one ends.
    fn decide(&mut self, audio: &mut Audio, near_end: bool) {
        let general = self.config.general;
        if let Some(want) = self.desired {
            let cur_state = self.current.as_ref().and_then(|c| c.state);
            let ready = cur_state != Some(want)
                && self.silent != Some(want)
                && self.desired_for >= general.certainty_time;
            // The mission's first track is never cut for the patrol music.
            let begin_holds = self.current.as_ref().is_some_and(|c| c.first)
                && self.config.states[want]
                    .name
                    .eq_ignore_ascii_case(Situation::Normal.config_name());
            if ready && !begin_holds {
                let wait = if self.is_final_state(want) {
                    FINAL_CUT_IN_AFTER
                } else {
                    effective_min_duration(&general)
                };
                match &self.current {
                    // Nothing plays: nothing to hand over.
                    None => {
                        self.switch(
                            audio,
                            Pending {
                                state: want,
                                wait: Wait::End,
                                first: false,
                            },
                        );
                        return;
                    }
                    Some(c) if c.age >= wait => {
                        self.pending = Some(Pending {
                            state: want,
                            wait: Wait::Load(LOAD_WINDOW),
                            first: false,
                        });
                        return;
                    }
                    Some(_) => {}
                }
            }
        }
        // The next track, from the situation that holds now.
        if near_end && let Some(c) = &self.current {
            let target = match (self.desired, c.state) {
                (Some(want), _) => Some(want),
                (None, Some(own)) if !c.first => Some(own),
                _ => None,
            };
            if let Some(state) = target {
                self.pending = Some(Pending {
                    state,
                    wait: Wait::End,
                    first: false,
                });
            }
        }
    }

    /// Call once per frame after [`Audio::update`].
    pub fn update(&mut self, audio: &mut Audio, dt: f32) {
        let dt = dt.max(0.0);
        let fade = self.config.general.fade_time;
        if self.desired.is_some() {
            self.desired_for += dt;
        }

        // The current piece: age and end.
        let mut near_end = false;
        let mut at_end = false;
        let mut ended = false;
        if let Some(c) = &mut self.current {
            c.age += dt;
            if !audio.is_playing(c.id) {
                ended = true;
            } else if !c.looping
                && (c.state.is_some() || c.first)
                && let Some(info) = audio.stream_info(c.id)
                && info.decoder_ended
            {
                near_end = info.queued_seconds <= LOAD_WINDOW;
                // It ends within the next frame: the next track starts now, gapless.
                at_end = info.queued_seconds <= dt.max(0.02);
            }
        }
        if ended {
            self.current = None;
            at_end = true;
        }

        // A decided track starts when its window ends.
        if let Some(mut p) = self.pending {
            let due = match &mut p.wait {
                Wait::Load(left) => {
                    *left -= dt;
                    *left <= 0.0
                }
                Wait::End => at_end || self.current.is_none(),
            };
            if due {
                self.pending = None;
                self.switch(audio, p);
            } else {
                self.pending = Some(p);
            }
        } else {
            self.decide(audio, near_end);
        }

        // Gains.
        let vol = self.volume;
        if let Some(c) = &mut self.current {
            let level = match c.rise.as_mut() {
                Some(r) => {
                    *r = (*r + dt / fade.max(0.01)).min(1.0);
                    let level = rise_level(*r);
                    if *r >= 1.0 {
                        c.rise = None;
                    }
                    level
                }
                None => 1.0,
            };
            audio.set_volume(c.id, vol * level_gain(level), dt);
        }
        for f in &mut self.outgoing {
            f.t = (f.t + dt / f.dur.max(0.01)).min(1.0);
            audio.set_volume(f.id, vol * level_gain(fade_out_level(f.t)), dt);
            // At the end of the fade the track is cut.
            if f.t >= 1.0 {
                audio.stop(f.id, 0.0);
            }
        }
        self.outgoing
            .retain(|f| f.t < 1.0 && audio.is_playing(f.id));
    }
}

fn resolve(audio: &Audio, track: &str) -> Option<String> {
    audio.bank().resolve(&format!("Music/{track}"))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use opensh_formats::sdl::SoundTable;

    use super::*;
    use crate::bank::{MemoryFiles, SoundBank, SoundFiles};
    use crate::mixer::{Mixer, MixerSettings};
    use crate::pcm::{PcmBuffer, encode_wav};

    const RATE: u32 = 48_000;
    const STEP: f32 = 0.05;

    /// A constant-level mono file (`value / 32768` on the output).
    fn constant(seconds: f32, value: i16) -> Vec<u8> {
        encode_wav(&PcmBuffer {
            sample_rate: 8000,
            channels: 1,
            samples: vec![value; (8000.0 * seconds) as usize],
        })
    }

    fn config(tracks: &[(&str, &[&str])], general: &str) -> MusicConfig {
        let mut text = format!(
            "[GENERAL]\r\n{general}\r\n[STATES]\r\nStates={}\r\n",
            tracks.len()
        );
        for (i, (name, _)) in tracks.iter().enumerate() {
            text += &format!("State{}={name}\r\n", i + 1);
        }
        for (name, list) in tracks {
            text += &format!("[{name}]\r\nTracks={}\r\n", list.len());
            for (i, t) in list.iter().enumerate() {
                text += &format!("Track{}={t}\r\n", i + 1);
            }
        }
        MusicConfig::parse(text.as_bytes()).unwrap()
    }

    /// The offline backend with music files, rendered step by step.
    struct Rig {
        audio: Audio,
        mixer: Mixer,
    }

    impl Rig {
        fn new(files: &[(&str, Vec<u8>)]) -> Rig {
            let mut mem = MemoryFiles::default();
            for (name, bytes) in files {
                mem.insert(&format!("data/Sound/Music/{name}"), bytes.clone());
            }
            let files: Arc<dyn SoundFiles> = Arc::new(mem);
            let listing = files.list("data/Sound");
            let bank = Arc::new(SoundBank::with_table(
                SoundTable::from_records(vec![]),
                files,
                listing,
            ));
            let (audio, mixer) = Audio::offline(
                bank,
                MixerSettings {
                    sample_rate: RATE,
                    ..MixerSettings::default()
                },
            );
            Rig { audio, mixer }
        }

        /// Renders one step and lets the player react; the last output sample.
        fn step(&mut self, player: &mut MusicPlayer) -> f32 {
            self.audio.pump_streams();
            let mut buf = vec![0.0; (STEP * RATE as f32) as usize * 2];
            self.mixer.render(&mut buf, 2);
            self.audio.update(0.0);
            player.update(&mut self.audio, STEP);
            buf[buf.len() - 2]
        }

        /// Steps for `seconds`; the last output sample.
        fn run(&mut self, player: &mut MusicPlayer, seconds: f32) -> f32 {
            let mut last = 0.0;
            for _ in 0..(seconds / STEP).round() as usize {
                last = self.step(player);
            }
            last
        }
    }

    #[test]
    fn the_old_track_falls_along_one_hundred_less_forty_c_squared() {
        assert_eq!(fade_out_level(0.0), 1.0);
        assert!((fade_out_level(0.5) - 0.9).abs() < 1e-6);
        assert!((fade_out_level(1.0) - FADE_FLOOR).abs() < 1e-6);
        assert_eq!(fade_out_level(7.0), fade_out_level(1.0), "clamped");
        let db = |level: f32| 20.0 * level_gain(level).log10();
        assert!((db(fade_out_level(0.5)) + 9.4).abs() < 0.01);
        assert!((db(fade_out_level(1.0)) + 37.6).abs() < 0.01);
        assert!((rise_level(0.0) - FADE_FLOOR).abs() < 1e-6);
        assert_eq!(rise_level(1.0), 1.0);
        assert!(rise_level(0.5) > rise_level(0.25));
    }

    /// The next track is chosen 3 s before the current one ends and starts at its end.
    #[test]
    fn the_next_track_loads_three_seconds_before_the_end() {
        let mut rig = Rig::new(&[
            ("a.wav", constant(6.0, 8192)),
            ("b.wav", constant(6.0, 16384)),
        ]);
        let cfg = config(
            &[("NORMAL", &["a.wav", "b.wav"])],
            "CertainityTime=0\r\nMinDuration=0\r\nFadeTime=0.5",
        );
        let mut player = MusicPlayer::new(cfg, 1).with_order(Order::Sequence);
        player.set_situation(Situation::Normal);
        rig.step(&mut player);
        assert_eq!(
            player.current_track(),
            Some("a.wav"),
            "nothing to hand over"
        );
        rig.run(&mut player, 2.7);
        assert!(!player.is_loading(), "more than 3 s left");
        rig.run(&mut player, 0.5);
        assert!(player.is_loading(), "3 s before the end");
        assert_eq!(player.current_track(), Some("a.wav"));
        rig.run(&mut player, 2.5);
        assert_eq!(player.current_track(), Some("a.wav"), "playing out");
        rig.run(&mut player, 0.4);
        assert_eq!(player.current_track(), Some("b.wav"), "at the end");
        // Full level at once: no fade-in.
        let level = rig.step(&mut player);
        assert!((level - 0.5).abs() < 0.01, "{level}");
    }

    /// A situation change waits for the minimum play time (Victory: 4 s), then the new
    /// track loads for 3 s and starts at full level while the old one falls and is cut.
    #[test]
    fn a_victory_switch_after_four_seconds_starts_three_seconds_later_at_full_level() {
        let mut rig = Rig::new(&[
            ("fight.wav", constant(30.0, 8192)),
            ("win.wav", constant(30.0, 16384)),
        ]);
        let cfg = config(
            &[("BATTLE", &["fight.wav"]), ("VICTORY", &["win.wav"])],
            "CertainityTime=0\r\nMinDuration=20\r\nFadeTime=2",
        );
        let mut player = MusicPlayer::new(cfg, 1);
        player.set_situation(Situation::Battle);
        rig.step(&mut player);
        player.set_situation(Situation::Victory);
        rig.run(&mut player, 3.8);
        assert!(!player.is_loading(), "4 s of the battle track first");
        rig.run(&mut player, 0.3);
        assert!(player.is_loading(), "decided after 4 s");
        rig.run(&mut player, 2.8);
        assert_eq!(player.current_track(), Some("fight.wav"), "loading");
        rig.run(&mut player, 0.3);
        assert_eq!(player.current_track(), Some("win.wav"));
        // The new track at full level (0.5) over the old one falling from 0.25.
        let start = rig.step(&mut player);
        assert!(start > 0.68 && start < 0.76, "{start}");
        // Halfway through the 2 s fade the old one is at -9.4 dB.
        let half = rig.run(&mut player, 0.95);
        let want = 0.5 + 0.25 * level_gain(0.9);
        assert!((half - want).abs() < 0.02, "{half} vs {want}");
        // Then cut.
        let after = rig.run(&mut player, 1.5);
        assert!((after - 0.5).abs() < 0.005, "{after}");
    }

    /// The mission's first track comes from Begin after the load window, at full level,
    /// plays to its end (the patrol music never cuts it), then the situation takes over.
    #[test]
    fn begin_plays_first_and_to_its_end() {
        let mut rig = Rig::new(&[
            ("start.wav", constant(10.0, 8192)),
            ("calm.wav", constant(30.0, 16384)),
        ]);
        let cfg = config(
            &[("BEGIN", &["start.wav"]), ("NORMAL", &["calm.wav"])],
            "CertainityTime=0\r\nMinDuration=0\r\nFadeTime=0.25",
        );
        let mut player = MusicPlayer::new(cfg, 1);
        player.begin_mission();
        player.set_situation(Situation::Normal);
        rig.run(&mut player, 2.9);
        assert_eq!(player.current_track(), None, "loading Begin");
        rig.run(&mut player, 0.2);
        assert_eq!(player.current_track(), Some("start.wav"));
        let level = rig.step(&mut player);
        assert!((level - 0.25).abs() < 0.01, "full level at once: {level}");
        // Past the raised minimum play time (4.25 s): Normal still waits.
        rig.run(&mut player, 9.0);
        assert_eq!(
            player.current_track(),
            Some("start.wav"),
            "played to its end"
        );
        rig.run(&mut player, 1.2);
        assert_eq!(player.current_track(), Some("calm.wav"), "then Normal");
    }

    /// Another situation than Normal may replace Begin once its minimum time has run.
    #[test]
    fn begin_gives_way_to_a_threat_after_the_minimum() {
        let mut rig = Rig::new(&[
            ("start.wav", constant(30.0, 8192)),
            ("deep.wav", constant(30.0, 16384)),
        ]);
        let cfg = config(
            &[("BEGIN", &["start.wav"]), ("HIGH TENSION", &["deep.wav"])],
            "CertainityTime=0\r\nMinDuration=0\r\nFadeTime=0.25",
        );
        let mut player = MusicPlayer::new(cfg, 1);
        player.begin_mission();
        player.set_situation(Situation::HighTension);
        rig.run(&mut player, 3.1);
        assert_eq!(player.current_track(), Some("start.wav"));
        rig.run(&mut player, 4.25 + 3.2);
        assert_eq!(player.current_track(), Some("deep.wav"));
    }

    /// Taking the headphones off makes the playing track rise; headphones forgotten with
    /// the mission they were worn in do not, at the next mission's first update.
    #[test]
    fn forgotten_headphones_make_no_rise() {
        let mut rig = Rig::new(&[("menu.wav", constant(10.0, 16384))]);
        let cfg = config(&[("NORMAL", &["menu.wav"])], "FadeTime=2");
        let mut player = MusicPlayer::new(cfg, 1);
        player
            .play_file(&mut rig.audio, "data/Sound/Music/menu.wav", true)
            .unwrap();
        rig.run(&mut player, 0.5);
        player.set_headphones(true);
        player.set_headphones(false);
        assert!(player.current.as_ref().is_some_and(|c| c.rise.is_some()));
        rig.run(&mut player, 3.0);
        player.set_headphones(true);
        player.reset_headphones();
        player.set_headphones(false);
        assert!(player.current.as_ref().is_some_and(|c| c.rise.is_none()));
    }

    /// A music file with no track in any situation plays nothing and does not panic.
    #[test]
    fn a_music_file_without_tracks_stays_silent() {
        let mut rig = Rig::new(&[]);
        let cfg = config(
            &[("BEGIN", &[]), ("NORMAL", &[])],
            "CertainityTime=0\r\nMinDuration=0\r\nFadeTime=2",
        );
        assert!(!cfg.has_tracks());
        let mut player = MusicPlayer::new(cfg, 1);
        player.begin_mission();
        player.set_situation(Situation::Normal);
        let level = rig.run(&mut player, 5.0);
        assert!(!player.is_playing());
        assert_eq!(level, 0.0);
        player.set_situation(Situation::Victory);
        player.rise();
        rig.run(&mut player, 1.0);
        assert!(!player.is_playing());
    }
}
