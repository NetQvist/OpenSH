//! The music player: playlists per game situation (`music.cfg`, `notes/formats/music-cfg.md`),
//! streamed tracks, equal-power cross-fades.
//!
//! The game calls [`MusicPlayer::set_situation`] whenever its idea of the situation changes
//! (patrol, contact, battle ...) and [`MusicPlayer::update`] once per frame after
//! [`Audio::update`]. The player debounces situation changes, picks the next track of the
//! situation's playlist (shuffled or in sequence), starts it as a stream and cross-fades.
//! All timing numbers come from the config's `[GENERAL]`; what they mean is Likely (they
//! are named, not described); shuffle versus sequence and the loop rule are our choices.

use opensh_formats::music::{MusicConfig, MusicGeneral};

use crate::audio::{Audio, StreamParams};
use crate::bank::Bus;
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

/// Equal-power cross-fade: gains `(outgoing, incoming)` at `t` in 0..1 (clamped); the
/// squares always sum to 1, so the loudness stays constant through the fade.
pub fn crossfade_gains(t: f32) -> (f32, f32) {
    let a = t.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2;
    (a.cos(), a.sin())
}

#[derive(Debug)]
struct Playing {
    id: VoiceId,
    /// Config track name (or the path of a free file).
    name: String,
    looping: bool,
    /// Seconds since the track started.
    age: f32,
    /// Progress of its fade-in, 0..1.
    fade_t: f32,
    /// The situation (index into the config) it was chosen for; `None` for a free file.
    state: Option<usize>,
}

#[derive(Debug)]
struct FadingOut {
    id: VoiceId,
    t: f32,
    dur: f32,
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
    /// The track after the current one has been started (cross-fade at the end).
    chained: bool,
    /// The situation whose set is only placeholder files (silence): nothing plays for it.
    silent: Option<usize>,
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
    /// A player for a parsed config; `seed` makes the shuffle repeatable.
    pub fn new(config: MusicConfig, seed: u64) -> MusicPlayer {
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
            chained: false,
            silent: None,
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

    /// Asks for a situation. The change takes effect once it has been asked for
    /// continuously for `CertainityTime` seconds and the current piece has played
    /// the minimum play time ([`effective_min_duration`]; victory and defeat wait only
    /// [`FINAL_CUT_IN_AFTER`]).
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

    /// Fades the music out and forgets the requested situation.
    pub fn stop(&mut self, audio: &mut Audio, fade: f32) {
        self.clear_situation();
        if let Some(c) = self.current.take() {
            self.begin_fade_out(audio, c.id, fade);
        }
    }

    /// Plays one file now, cross-fading from what plays (the menu track, credits), and
    /// forgets the requested situation, so the situation music does not come back over it.
    /// The file loops when asked; it stays until [`MusicPlayer::stop`] or the next
    /// situation asked for.
    pub fn play_file(
        &mut self,
        audio: &mut Audio,
        path: &str,
        looping: bool,
    ) -> Result<(), crate::AudioError> {
        self.clear_situation();
        self.start_track(audio, path, path, looping, None)
    }

    fn rand(&mut self) -> u32 {
        (opensh_core::rng::xorshift64_star(&mut self.rng) >> 32) as u32
    }

    /// True when the state names tracks and all of them are placeholder files (`Empty`): the
    /// set is silence (the packs' start and cruising sets).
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

    fn start_state_track(&mut self, audio: &mut Audio, state: usize) {
        // A few attempts: a file that fails to open is skipped.
        for _ in 0..4 {
            let Some(i) = self.pick(audio, state) else {
                return;
            };
            let name = self.config.states[state].tracks[i].clone();
            let Some(path) = resolve(audio, &name) else {
                continue;
            };
            match self.start_track(audio, &name, &path, is_loop_track(&name), Some(state)) {
                Ok(()) => return,
                Err(e) => tracing::warn!(track = %name, error = %e, "music track skipped"),
            }
        }
    }

    fn start_track(
        &mut self,
        audio: &mut Audio,
        name: &str,
        path: &str,
        looping: bool,
        state: Option<usize>,
    ) -> Result<(), crate::AudioError> {
        let fade = self.config.general.fade_time.max(0.05);
        let id = audio.play_stream(
            path,
            StreamParams {
                bus: Bus::Music,
                volume: 0.0,
                looping,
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
            fade_t: 0.0,
            state,
        });
        self.chained = false;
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

    /// Call once per frame after [`Audio::update`].
    pub fn update(&mut self, audio: &mut Audio, dt: f32) {
        let dt = dt.max(0.0);
        let general = self.config.general;
        let fade = general.fade_time.max(0.05);

        // Situation changes.
        if let Some(want) = self.desired {
            self.desired_for += dt;
            let cur_state = self.current.as_ref().and_then(|c| c.state);
            if cur_state != Some(want)
                && self.silent != Some(want)
                && self.desired_for >= general.certainty_time
            {
                let is_final = Situation::ALL
                    .iter()
                    .any(|s| s.is_final() && self.config.states[want].name == s.config_name());
                let wait = if is_final {
                    FINAL_CUT_IN_AFTER
                } else {
                    effective_min_duration(&general)
                };
                let aged = match &self.current {
                    None => true,
                    Some(c) => c.age >= wait,
                };
                if aged {
                    if self.is_silent_set(want) {
                        // An empty file: the music fades out to silence.
                        if let Some(c) = self.current.take() {
                            self.begin_fade_out(audio, c.id, fade);
                        }
                        self.silent = Some(want);
                    } else {
                        self.start_state_track(audio, want);
                    }
                }
            }
        }

        // The current piece: age, end, chaining.
        let mut ended = false;
        let mut chain = false;
        if let Some(c) = &mut self.current {
            c.age += dt;
            if !audio.is_playing(c.id) {
                ended = true;
            } else if !c.looping
                && !self.chained
                && c.state.is_some()
                && let Some(info) = audio.stream_info(c.id)
                && info.decoder_ended
                && info.queued_seconds <= fade
            {
                chain = true;
            }
        }
        if ended {
            self.current = None;
            if let Some(want) = self.desired {
                self.start_state_track(audio, want);
            }
        } else if chain {
            // Start the next piece now and let the old one play out under the cross-fade.
            let old = self.current.as_ref().map(|c| c.id);
            let queued = old
                .and_then(|id| audio.stream_info(id))
                .map_or(fade, |i| i.queued_seconds.max(0.05));
            let target = self.desired.or(self.current.as_ref().and_then(|c| c.state));
            if let Some(target) = target {
                self.start_state_track(audio, target);
                // The old piece has only `queued` seconds left: its fade ends with it.
                if let Some(f) = self.outgoing.iter_mut().find(|f| Some(f.id) == old) {
                    f.dur = f.dur.min(queued);
                }
                // No new piece started (nothing playable): do not retry every frame.
                if self.current.as_ref().map(|c| c.id) == old {
                    self.chained = true;
                }
            }
        }

        // Gains.
        let vol = self.volume;
        if let Some(c) = &mut self.current {
            if c.fade_t < 1.0 {
                c.fade_t = (c.fade_t + dt / fade).min(1.0);
                audio.set_volume(c.id, vol * crossfade_gains(c.fade_t).1, dt);
            } else {
                audio.set_volume(c.id, vol, dt);
            }
        }
        for f in &mut self.outgoing {
            f.t = (f.t + dt / f.dur.max(0.01)).min(1.0);
            audio.set_volume(f.id, vol * crossfade_gains(f.t).0, dt);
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
