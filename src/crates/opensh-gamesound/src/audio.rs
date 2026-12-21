//! The game's sound (`documentation/game/sound.md` "Sound", `documentation/audio/README.md`): opens the
//! sound bank and an output (device, none, or offline into a WAV file), places the listener
//! at the camera, keeps looping voices on the units (engines, propellers, wakes, running
//! torpedoes, sinking ships), plays one-shots for simulation events ([`crate::sound_map`]),
//! the diving and surfacing sounds, hull creaks by depth (`opensh_audio::creaks`), ambience
//! beds by place and weather, the wind's gusts, the crew's spoken reports ([`crate::speech`], queued by
//! `opensh_audio::speaker`) and the music
//! (`opensh_audio::music`, situation from [`crate::music`]). A blast near the boat rings in
//! the ears and holds every bus down for a while ([`crate::concussion`]). A mission's sound
//! fades in over its first 2 s ([`start_fade_factor`]).
//!
//! Timers run on simulation time (deterministic headless runs); voice lines on the audio
//! clock. Randomness comes from one seeded generator.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use glam::{DVec3, Vec3};
use opensh_audio::creaks::{Creak, CreakSounds, HullCreaks};
use opensh_audio::limit::{Decision, LimitSettings, LimitStats, OneShot, OneShotLimiter};
use opensh_audio::music::{MusicPlayer, Situation};
use opensh_audio::pcm::{PcmBuffer, encode_wav};
use opensh_audio::speaker::{SpeechPlayer, SpeechSettings, SpeechSnapshot};
use opensh_audio::{
    Audio, Bus, Listener, MessageTable, Mixer, MixerSettings, PlayParams, SoundBank, SoundFiles,
    SpeechIndex, VoiceId,
};
use opensh_formats::music::MusicConfig;
use opensh_sim::{SimEvent, SimEventKind, Snapshot, Tick, UnitId, UnitKind};
use opensh_vfs::Vfs;

use crate::concussion::{self, Concussion};
use crate::music::MusicDirector;
use crate::sound_map::{self, CueContext, DiveState};
use crate::speech::{self, Mood, Report, VoiceCast};
use crate::unit_sounds::{self, ChannelGains, Listening, LoopKind, UnitSounds};
use opensh_sim::pose::UnitPose;

mod ambience;
mod boat;
mod crew;
mod cues;
mod headphones;
mod interface;
mod loops;
mod music;

use ambience::Ambience;
use boat::BoatSounds;
use crew::CrewVoices;
pub use crew::{speech_folder, speech_index, speech_index_of};
use cues::CueRouter;
use headphones::HeadphoneVoices;
pub use headphones::Headphones;
use interface::InterfaceVoices;
use loops::LoopVoices;
use music::{MusicState, load_music};

/// The speech folders by voice language, English and German, for a set without
/// `Cfg/Localization.cfg` `[Speech]` (`0=`, `1=`; read by [`speech_folder`]).
const SPEECH_FOLDERS: [&str; 2] = ["data/Sound/Speech_En", "data/Sound/Speech"];
/// An alarm (depth charges, damage) keeps the officers pressed for this long (sim seconds).
const PRESSED_SECONDS: f64 = 60.0;
/// Speaker number of the crowd lines (not an officer's: no lip-sync; *our choice*).
const CROWD_SPEAKER: u32 = 64;
/// Priority and wait (game seconds) of a crowd line (*our choices*: below the reports, said
/// soon or not).
const CROWD_PRIORITY: u8 = 6;
const CROWD_TIMEOUT: f32 = 4.0;
/// Interior damage sounds closer together than this are dropped (seconds).
const DAMAGE_SPACING: f64 = 0.35;
/// Leaving or reaching the surface again within this many seconds is not voiced again
/// (a boat at the surface line).
const SURFACE_SETTLE: f64 = 20.0;
/// The share of full revolutions a ship's engine is recorded at when its model gives none
/// (`ShipSound.StdByMaxRpm`).
const DEFAULT_STANDBY: f32 = sound_map::DEFAULT_STANDBY_SHARE;
/// Loops start inside this share of their sound's audible radius and stop beyond the next.
const START_RADIUS_SHARE: f32 = 1.0;
const STOP_RADIUS_SHARE: f32 = 1.15;
/// Master volume step of the in-game volume keys.
pub const VOLUME_STEP: f32 = 0.1;
/// The sound table record of the menu music.
pub const MENU_TRACK: &str = "Menu.Music.Track1";
/// Music is silent above this time compression (like effects and ambience; voice stays).
const MUSIC_MAX_COMPRESSION: u32 = 8;
/// The buses and the concussion ring follow its envelope with this ramp (s; *ours*: about a
/// frame, so the steps do not click).
const CONCUSSION_RAMP: f32 = 0.05;
/// The concussion ring's fade when its envelope ends (s; *ours*).
const RING_STOP_FADE: f32 = 0.1;
/// Seconds of the mission-start fade-in (*reference*).
pub const START_FADE_SECONDS: f64 = 2.0;
/// The mission-start fade's level in per cent: full less [`START_FADE_PER_S`] per second
/// left (*reference*) ...
const START_FADE_PER_S: f64 = 20.0;
/// ... and never below this (*reference*: level 60, about −37.6 dB through the decibel law).
const START_FADE_FLOOR: f64 = 60.0;

/// The mission-start fade's level factor with `left` seconds of it to go:
/// `clamp(100 − 20 × left, 60, 100) / 100` (0.6 at the start, full when it ends).
pub fn start_fade_factor(left: f64) -> f32 {
    if left.is_nan() {
        return 1.0;
    }
    ((100.0 - START_FADE_PER_S * left.max(0.0)).clamp(START_FADE_FLOOR, 100.0) / 100.0) as f32
}

/// The mission-start fade ([`GameAudio::begin_mission`]).
#[derive(Debug, Clone, Copy, PartialEq)]
struct StartFade {
    /// The shown game time of the mission's first update (`None` until it ran).
    begun: Option<f64>,
    /// Its level factor now ([`start_fade_factor`]).
    level: f32,
}

/// Where the sound goes (`--audio`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    /// The default output device (null if none opens).
    Device,
    /// Quiet mode (`OPENSH_QUIET`, `--quiet`): the mixer runs in real time as with a device
    /// but its output is discarded; no device is opened.
    Null,
    /// No sound.
    Off,
    /// Rendered offline at the simulation's pace (headless): into a WAV file, or only kept
    /// in memory (tests) when `path` is `None`.
    Offline {
        /// The WAV file to write.
        path: Option<PathBuf>,
        /// Sample rate.
        sample_rate: u32,
    },
}

impl Output {
    /// Parses `device`, `null`, `off` or `offline:<file.wav>`.
    pub fn parse(s: &str) -> Result<Self> {
        Ok(match s {
            "device" => Self::Device,
            "null" => Self::Null,
            "off" | "none" => Self::Off,
            _ => match s.strip_prefix("offline:") {
                Some(p) if !p.is_empty() => Self::Offline {
                    path: Some(PathBuf::from(p)),
                    sample_rate: MixerSettings::default().sample_rate,
                },
                _ => bail!("unknown --audio `{s}` (device, null, off or offline:<file.wav>)"),
            },
        })
    }
}

/// Volumes (linear 0..1) per bus and the master; `--mute` sets the master to 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioOptions {
    /// Master volume.
    pub master: f32,
    /// Effects (engines, weapons, explosions, interior).
    pub effects: f32,
    /// Ambience beds.
    pub ambience: f32,
    /// Voice lines.
    pub speech: f32,
    /// Music.
    pub music: f32,
}

impl Default for AudioOptions {
    fn default() -> Self {
        Self {
            master: 1.0,
            effects: 1.0,
            ambience: 1.0,
            speech: 1.0,
            music: 1.0,
        }
    }
}

/// The listener for one update.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ears {
    /// Position (mission frame, metres).
    pub position: DVec3,
    /// Unit vector looked along.
    pub forward: Vec3,
    /// Unit up vector.
    pub up: Vec3,
    /// Where the listener is.
    pub listening: Listening,
}

/// Everything one update needs.
#[derive(Debug, Clone, Copy)]
pub struct AudioFrame<'a> {
    /// The newest snapshot.
    pub snapshot: &'a Snapshot,
    /// Unit poses shown (interpolated in the window).
    pub poses: &'a [UnitPose],
    /// The listener.
    pub ears: Ears,
    /// Time compression.
    pub compression: u32,
    /// Paused: everything stops.
    pub paused: bool,
    /// Simulation time shown (seconds).
    pub time: f64,
}

/// The lifeboats' loop in the packs' sound table when the lifeboat library's sound file
/// (`LifeBoat&Debris.dsd`, which links it) cannot be read (stock has no lifeboats).
pub const LIFEBOAT_SOUND: &str = "Particles.P33_#LifeBoat1";

/// Offline rendering state.
struct OfflineSink {
    mixer: Mixer,
    path: Option<PathBuf>,
    samples: Vec<i16>,
    scratch: Vec<f32>,
    frames: u64,
}

impl OfflineSink {
    /// Renders up to `seconds` of audio in total.
    fn render_until(&mut self, seconds: f64) {
        let rate = f64::from(self.mixer.sample_rate());
        let target = (seconds.max(0.0) * rate).round() as u64;
        while self.frames < target {
            let n = ((target - self.frames) as usize).min(self.scratch.len() / 2);
            self.mixer.render(&mut self.scratch[..2 * n], 2);
            self.samples.extend(
                self.scratch[..2 * n]
                    .iter()
                    .map(|s| (s.clamp(-1.0, 1.0) * 32767.0).round() as i16),
            );
            self.frames += n as u64;
        }
    }
}

/// The game's sound.
pub struct GameAudio {
    audio: Audio,
    /// Kept alive while sound plays.
    _device: Option<opensh_audio::DeviceOutput>,
    offline: Option<OfflineSink>,
    files: Arc<Vfs>,
    options: AudioOptions,
    rng: u64,
    muted: bool,
    listening: Option<Listening>,
    /// The clocks, the pause and the time compression the mix follows.
    run: RunState,
    /// The units' looping voices, the sinking ships and the lifeboats.
    loops: LoopVoices,
    /// The one-shots of simulation events.
    cues: CueRouter,
    /// The crew's voice lines.
    crew: CrewVoices,
    /// The ambience beds.
    ambience: Ambience,
    /// The own boat's diving sounds and hull creaks.
    boat: BoatSounds,
    /// The music player and its situation.
    music: MusicState,
    /// The sound station's headphones.
    headphones: HeadphoneVoices,
    /// The instruments' loops (periscope travel, stopwatch) and the room clock.
    interface: InterfaceVoices,
    /// The radio room's gramophone (`crate::gramophone`).
    gramophone: crate::gramophone::Gramophone,
    /// One-shot sound effects start only at or below this time compression (the data's
    /// `[TIME COMPRESSION] SoundEffects`; `None`: always). Loops go on above it.
    one_shot_max: Option<u32>,
    /// The concussion's envelope ([`crate::concussion`]).
    concussion: Concussion,
    /// The concussion ring's voice and its record's level.
    ring: Option<(VoiceId, f32)>,
    /// The mission-start fade while it runs.
    start_fade: Option<StartFade>,
}

/// The clocks, the pause and the time compression the mix follows.
#[derive(Debug, Clone, Copy)]
struct RunState {
    /// Audio clock (wall seconds).
    clock: f64,
    /// Simulation time of the last update.
    time: f64,
    paused: bool,
    /// Effects and ambience bus shares by time compression.
    mix: (f32, f32),
    compression: u32,
}

impl Default for RunState {
    fn default() -> Self {
        Self {
            clock: 0.0,
            time: 0.0,
            paused: false,
            mix: (1.0, 1.0),
            compression: 1,
        }
    }
}

impl std::fmt::Debug for GameAudio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GameAudio")
            .field("audio", &self.audio)
            .field("units", &self.loops.units.len())
            .field("beds", &self.ambience.beds.len())
            .finish()
    }
}

/// Seconds of the next random draw (xorshift64*, deterministic).
fn next_random(state: &mut u64) -> u64 {
    opensh_core::rng::xorshift64_star(state)
}

fn to_f32(v: DVec3) -> Vec3 {
    v.as_vec3()
}

/// The mission state the sound holds ([`GameAudio::mission_sounds`]; tests and reports).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionSounds {
    /// Units with sound loops.
    pub units: usize,
    /// Ambience beds playing.
    pub beds: usize,
    /// Sinking ships sounding.
    pub sinking: usize,
    /// No voice line waits or plays.
    pub speech_idle: bool,
    /// A voice line plays (a pause stops them and keeps the waiting ones).
    pub speaking: bool,
    /// An alarm or damage sound was given (they repeat only after a while).
    pub alarm: bool,
    /// The music piece playing.
    pub music_track: Option<String>,
    /// The music situation asked for.
    pub music_situation: Option<String>,
    /// The time compression the mix follows.
    pub compression: u32,
    /// Game sounds stopped (menu or pause).
    pub paused: bool,
}

impl GameAudio {
    /// Opens the sound for the data roots; `None` for [`Output::Off`] or when the data has
    /// no sound table (logged).
    pub fn open(
        roots: &[PathBuf],
        output: &Output,
        options: AudioOptions,
        seed: u64,
    ) -> Result<Option<Self>> {
        if *output == Output::Off {
            return Ok(None);
        }
        let start = std::time::Instant::now();
        let files = Arc::new(Vfs::shared(roots.iter().cloned()).context("opening data roots")?);
        let dyn_files: Arc<dyn SoundFiles> = files.clone();
        let bank = match SoundBank::open(dyn_files) {
            Ok(b) => Arc::new(b),
            Err(e) => {
                tracing::warn!("no sound: {e}");
                return Ok(None);
            }
        };
        let (mut audio, device, offline) = Self::open_output(&bank, output);
        audio.set_seed(seed ^ 0x5EED_A0D1);
        let speech = speech_index(&bank, false);
        let speech_messages = MessageTable::load(files.as_ref());
        let creak_sounds = CreakSounds::from_bank(&bank);
        // Music volume 0: no music at all (an offline mix then needs no music file). A
        // device keeps the player: the options page can turn the music up later. Offline
        // streams are filled before each render (`Audio::pump_streams`), so a mix with
        // music is the same every run.
        let music = (options.music > 0.0 || matches!(output, Output::Device | Output::Null))
            .then(|| load_music(&bank, seed))
            .flatten();
        tracing::info!(
            "sound: {} table records, {} voice lines in {} sets, {} crew messages, {} creak levels, {} music situations, opened in {:.0?}",
            bank.defs().len(),
            speech.len(),
            speech.sets().len(),
            speech_messages.len(),
            creak_sounds.files.iter().flatten().count(),
            music.as_ref().map_or(0, |m| m.config().states.len()),
            start.elapsed()
        );
        // The camera library's places for the listener (`sound_map::listening_at`).
        let cameras = sound_map::CameraEnvironments::read(&files);
        let mut game = Self {
            audio,
            _device: device,
            offline,
            files,
            options,
            rng: seed.wrapping_mul(opensh_core::rng::GOLDEN) | 1,
            muted: false,
            listening: None,
            run: RunState::default(),
            loops: LoopVoices::default(),
            cues: CueRouter {
                limiter: OneShotLimiter::new(LimitSettings::default()),
                ear: None,
                gun_reports: HashMap::new(),
                effect_sounds: sound_map::particle_sounds(
                    bank.defs().iter().map(|d| d.name.as_str()),
                ),
                last_alarm: None,
                last_damage: None,
                ringing: Vec::new(),
            },
            crew: CrewVoices {
                speech,
                messages: speech_messages,
                cast: VoiceCast::default(),
                speaker: SpeechPlayer::new(SpeechSettings::default()),
            },
            ambience: Ambience::new(seed, cameras, &bank),
            boat: Self::boat_sounds(creak_sounds, seed),
            music: MusicState {
                director: music::new_director(music.as_ref()),
                player: music,
            },
            headphones: HeadphoneVoices::default(),
            interface: InterfaceVoices::default(),
            gramophone: crate::gramophone::Gramophone::default(),
            one_shot_max: None,
            concussion: Concussion::default(),
            ring: None,
            start_fade: None,
        };
        let folder = crate::gramophone::Gramophone::folder(&game.audio);
        game.gramophone =
            crate::gramophone::Gramophone::new(crate::gramophone::records(&game.files, &folder));
        game.apply_buses(0.0);
        Ok(Some(game))
    }

    /// The mixer, the device and the offline sink for the output kind.
    fn open_output(
        bank: &Arc<SoundBank>,
        output: &Output,
    ) -> (
        Audio,
        Option<opensh_audio::DeviceOutput>,
        Option<OfflineSink>,
    ) {
        match output {
            Output::Off => unreachable!(),
            Output::Device => {
                let (a, d) =
                    Audio::open_device_or_null(bank.clone(), MixerSettings::default(), Some(512));
                (a, d, None)
            }
            Output::Null => {
                tracing::info!("audio output: null (quiet mode; no sound device opened)");
                (
                    Audio::null(bank.clone(), MixerSettings::default()),
                    None,
                    None,
                )
            }
            Output::Offline { path, sample_rate } => {
                let settings = MixerSettings {
                    sample_rate: *sample_rate,
                    ..MixerSettings::default()
                };
                let (a, mixer) = Audio::offline(bank.clone(), settings);
                let sink = OfflineSink {
                    mixer,
                    path: path.clone(),
                    samples: Vec::new(),
                    scratch: vec![0.0; 2 * 1024],
                    frames: 0,
                };
                (a, None, Some(sink))
            }
        }
    }

    /// The hull creak and dive state of the boat.
    fn boat_sounds(creak_sounds: CreakSounds, seed: u64) -> BoatSounds {
        BoatSounds {
            dive: None,
            surface_change: None,
            creak_sounds,
            creaks: HullCreaks::new(seed ^ 0x0C2E_A4C5),
            creak_last: None,
        }
    }

    fn random(&mut self) -> u64 {
        next_random(&mut self.rng)
    }

    /// Mutes or unmutes everything (the in-game key); returns true when muted now.
    pub fn toggle_mute(&mut self) -> bool {
        self.muted = !self.muted;
        self.apply_buses(0.2);
        self.muted
    }

    /// Changes the master volume by `delta` (clamped to 0..1) and unmutes; returns the new
    /// volume.
    pub fn step_volume(&mut self, delta: f32) -> f32 {
        self.options.master = (self.options.master + delta).clamp(0.0, 1.0);
        self.muted = false;
        self.apply_buses(0.1);
        self.options.master
    }

    /// Muted by the in-game key.
    pub fn muted(&self) -> bool {
        self.muted
    }

    /// New bus volumes (the options page), ramped over 0.2 s.
    pub fn set_options(&mut self, options: AudioOptions) {
        self.options = options;
        self.apply_buses(0.2);
    }

    /// The bus volumes in effect.
    pub fn options(&self) -> AudioOptions {
        self.options
    }

    /// A new mission starts: forgets the previous one's units, beds, voice lines, music
    /// situation and boat state (the loaded sounds and the menu music stay; the
    /// situation music takes over by the config's timing), and fades its sound in from the
    /// first update over [`START_FADE_SECONDS`] of shown game time ([`start_fade_factor`]).
    /// The wind's gusts draw from the run's seed and `mission_seed` (the mission's seed).
    pub fn begin_mission(&mut self, mission_seed: u64) {
        self.forget_mission(mission_seed);
        self.start_fade = Some(StartFade {
            begun: None,
            level: start_fade_factor(START_FADE_SECONDS),
        });
        self.apply_buses(0.0);
    }

    /// The mission-start fade's level factor now (1 when none runs). Tests and traces.
    pub fn start_fade(&self) -> f32 {
        self.start_fade.map_or(1.0, |f| f.level)
    }

    /// Runs the mission-start fade to the shown game time `time`: the first update after
    /// [`GameAudio::begin_mission`] starts its clock; the buses follow its level until it
    /// ends.
    fn update_start_fade(&mut self, time: f64) {
        let Some(mut fade) = self.start_fade else {
            return;
        };
        let begun = *fade.begun.get_or_insert(time);
        let left = START_FADE_SECONDS - (time - begun);
        if left <= 0.0 {
            self.start_fade = None;
        } else {
            fade.level = start_fade_factor(left);
            self.start_fade = Some(fade);
        }
        self.apply_buses(CONCUSSION_RAMP);
    }

    /// The mission is left (Exit To Menu, the boat lost, another mission started, the
    /// patrol over): every mission sound stops, its units, beds, voice lines, music
    /// situation and boat state are forgotten, and the menu track plays
    /// ([`GameAudio::enter_menu`]).
    pub fn stop_mission(&mut self) {
        self.forget_mission(0);
        self.enter_menu();
    }

    /// What of the mission the sound still holds ([`GameAudio::stop_mission`] empties it).
    pub fn mission_sounds(&self) -> MissionSounds {
        MissionSounds {
            units: self.loops.units.len(),
            beds: self.ambience.beds.len(),
            sinking: self.loops.sinking.len(),
            speech_idle: self.crew.speaker.is_idle(),
            speaking: !self.crew.speaker.queue().active().is_empty(),
            alarm: self.cues.last_alarm.is_some() || self.cues.last_damage.is_some(),
            music_track: self
                .music
                .player
                .as_ref()
                .and_then(|m| m.current_track().map(str::to_string)),
            music_situation: self
                .music
                .player
                .as_ref()
                .and_then(|m| m.situation().map(str::to_string)),
            compression: self.run.compression,
            paused: self.run.paused,
        }
    }

    /// The crew's waiting reports for a patrol save
    /// ([`opensh_audio::speaker::SpeechQueue::snapshot`]): every speaker's waiting list
    /// with the game clock; a report being said goes in as waiting, to be said again from
    /// its start after a load.
    pub fn speech_snapshot(&self) -> SpeechSnapshot {
        self.crew.speaker.snapshot()
    }

    /// Takes the crew's waiting reports of a loaded patrol save, at its game clock, so
    /// their ages go on (call after [`GameAudio::begin_mission`], which forgets the
    /// previous mission's).
    pub fn restore_speech(&mut self, snapshot: &SpeechSnapshot) {
        self.crew.speaker.restore(&mut self.audio, snapshot);
    }

    /// Stops the mission's sounds and forgets its state (the loaded sounds and the music
    /// player's playlists stay); the gusts start again from `mission_seed`.
    fn forget_mission(&mut self, mission_seed: u64) {
        self.stop_everything(0.3);
        self.crew.speaker.stop_all(&mut self.audio, 0.3);
        self.loops.units.clear();
        if self.headphones.worn.take().is_some() {
            self.apply_buses(0.3);
            if let Some(m) = self.music.player.as_mut() {
                m.reset_headphones();
            }
        }
        self.listening = None;
        self.ambience.restart(mission_seed);
        if self.start_fade.take().is_some() {
            self.apply_buses(0.3);
        }
        self.boat.dive = None;
        self.boat.surface_change = None;
        self.boat.creak_last = None;
        self.music.director = music::new_director(self.music.player.as_ref());
        self.loops.sinking.clear();
        self.cues.gun_reports.clear();
        self.cues.last_alarm = None;
        self.cues.last_damage = None;
        self.run.time = 0.0;
        self.run.paused = false;
        self.run.compression = 1;
        if self.run.mix != (1.0, 1.0) {
            self.run.mix = (1.0, 1.0);
            self.apply_buses(0.3);
        }
    }

    fn apply_buses(&mut self, ramp: f32) {
        let (master, buses) = self.bus_volumes();
        self.audio.set_master_volume(master, ramp);
        for (bus, gain) in buses {
            self.audio.set_bus_volume(bus, gain, ramp);
        }
    }

    /// The master and bus volumes in effect: the options, the mute key, the time
    /// compression's shares, the headphones (music and the gramophone, both on the
    /// music bus, are muted on the hydrophone: `sound_map::heard_on_headphones`), the
    /// concussion's ducking of every bus (`concussion::duck_gain`) and the mission-start
    /// fade on the game's sounds (effects, ambience, speech; its level factor taken as on a
    /// sound at full level, `opensh_audio::level_gain`). The music keeps its own hand-over
    /// from the menu track.
    pub fn bus_volumes(&self) -> (f32, [(Bus, f32); 4]) {
        let o = self.options;
        let duck = concussion::duck_gain(self.concussion.level());
        let start = opensh_audio::level_gain(self.start_fade());
        let master = if self.muted { 0.0 } else { o.master };
        let music = if self.headphones.worn.is_some()
            && !sound_map::heard_on_headphones(sound_map::MixLayer::Music)
        {
            0.0
        } else {
            o.music
        };
        (
            master,
            [
                (Bus::Speech, o.speech * duck * start),
                (Bus::Music, music * duck),
                (Bus::Effects, o.effects * self.run.mix.0 * duck * start),
                (Bus::Ambience, o.ambience * self.run.mix.1 * duck * start),
            ],
        )
    }

    /// Sets the highest time compression at which one-shot sound effects start (the data's
    /// `SoundEffects`; `None`: always).
    pub fn set_one_shot_max(&mut self, max: Option<u32>) {
        self.one_shot_max = max;
    }

    /// One-shot sound effects start at the time compression the mix follows.
    pub fn one_shots_allowed(&self) -> bool {
        self.one_shot_max.is_none_or(|m| self.run.compression <= m)
    }

    fn play(&mut self, name: &str, params: PlayParams) -> Option<VoiceId> {
        tracing::debug!(t = self.run.time, "play {name}");
        match self.audio.play(name, params) {
            Ok(id) => Some(id),
            Err(e) => {
                tracing::debug!("sound {name}: {e}");
                None
            }
        }
    }

    /// Per-frame update: listener, environment, buses, unit loops, beds, diving sounds,
    /// creaks and voice lines. `dt`: wall seconds since the last update (the audio clock).
    pub fn update(&mut self, frame: &AudioFrame, dt: f32) {
        self.run.clock += f64::from(dt.max(0.0));
        let since = frame.time - self.run.time;
        self.run.time = frame.time;
        if frame.paused != self.run.paused {
            self.run.paused = frame.paused;
            if self.run.paused {
                self.stop_everything(0.2);
            }
        }
        if self.run.paused {
            // The music plays on through a pause.
            self.audio.update(dt);
            if let Some(m) = self.music.player.as_mut() {
                m.update(&mut self.audio, dt);
            }
            return;
        }
        if frame.compression != self.run.compression {
            self.run.compression = frame.compression;
            let mix = sound_map::compression_mix(frame.compression);
            if mix != self.run.mix {
                self.run.mix = mix;
                self.apply_buses(0.5);
            }
        }
        self.update_concussion(since);
        self.update_start_fade(frame.time);
        let ears = frame.ears;
        self.cues.ear = Some(ears.position);
        self.audio.set_listener(Listener {
            position: to_f32(ears.position),
            forward: ears.forward,
            up: ears.up,
            velocity: Vec3::ZERO,
        });
        if self.listening != Some(ears.listening) {
            self.listening = Some(ears.listening);
            self.audio
                .set_environment(sound_map::environment(ears.listening));
        }
        self.update_units(frame);
        self.update_sinking(frame);
        self.update_lifeboats(frame);
        self.update_headphones(frame);
        self.ambience.layer_quiet = frame
            .snapshot
            .player
            .as_ref()
            .map_or(0.0, |p| p.layer_quiet);
        self.ambience.depth = frame
            .snapshot
            .player
            .as_ref()
            .and_then(|p| frame.snapshot.unit(p.id))
            .map_or(0.0, |u| -u.position.y);
        self.update_beds(ears.listening, dt.max(0.0));
        self.update_boat_state(frame);
        self.stop_rung();
        // The crew's waiting reports age on the game clock.
        self.crew.speaker.set_game_time(frame.time);
        self.crew
            .speaker
            .update(&mut self.audio, f64::from(dt.max(0.0)));
        self.audio.update(dt);
        self.gramophone.update(&mut self.audio);
        self.update_music(frame, dt);
    }

    /// The game's last gramophone order with its number (handed every frame; a number
    /// is carried out once, `crate::gramophone::Gramophone::order`).
    pub fn gramophone(&mut self, serial: u32, order: crate::gramophone::GramophoneOrder) {
        self.gramophone.order(&mut self.audio, serial, order);
    }

    /// The gramophone's order for the crew's cue stream since the last call: it started
    /// playing or fell silent (`crate::gramophone::Gramophone::take_cue`).
    pub fn take_gramophone_cue(&mut self) -> Option<opensh_assets::crew::CrewOrder> {
        self.gramophone.take_cue()
    }

    /// The gramophone's records and whether one plays.
    pub fn gramophone_state(&self) -> (usize, bool) {
        (self.gramophone.records().len(), self.gramophone.playing())
    }

    /// Stops every voice except the music, and the concussion ring with its ducking.
    /// The crew's waiting lists stay (a pause stops the game clock they age on; a mission
    /// left clears them, [`GameAudio::forget_mission`]).
    fn stop_everything(&mut self, fade: f32) {
        if self.concussion.running() {
            self.concussion.clear();
            self.ring = None;
            self.apply_buses(fade);
        }
        self.gramophone.stop(&mut self.audio);
        for bus in [Bus::Effects, Bus::Speech, Bus::Ambience] {
            self.audio.stop_all(Some(bus), fade);
        }
        for u in self.loops.units.values_mut() {
            for l in &mut u.loops {
                l.voice = None;
            }
        }
        self.ambience.beds.clear();
        self.ambience.wind = None;
        self.cues.ringing.clear();
        for s in &mut self.loops.sinking {
            s.voice = None;
        }
        self.loops.lifeboats.clear();
        self.headphones.clear();
        self.interface.clear();
        self.crew.speaker.stop_speaking(&mut self.audio, fade);
        self.cues.limiter.clear();
    }

    /// One simulation tick of a headless run (no interpolation, real time = simulation
    /// time): the listener's `ears`, then the tick's events and voice lines, then the
    /// offline mix up to the tick's time.
    pub fn tick(
        &mut self,
        ears: Ears,
        snap: &Snapshot,
        events: &[SimEvent],
        log: &mut crate::events::EventLog,
    ) {
        let poses: Vec<UnitPose> = snap.units.iter().map(UnitPose::of).collect();
        let time = snap.tick.seconds();
        self.update(
            &AudioFrame {
                snapshot: snap,
                poses: &poses,
                ears,
                compression: 1,
                paused: false,
                time,
            },
            opensh_sim::DT as f32,
        );
        self.on_events(events, snap);
        self.concussion_events(events, snap);
        self.speak(&log.take_spoken(), snap);
        self.render_until(time);
    }

    /// The concussion ring for a batch of events (`snap`: the state after them): a blast
    /// near the player's boat ([`concussion::near_blast`]) starts the ring or renews its
    /// hold. Not while paused or above the one-shots' time compression.
    pub fn concussion_events(&mut self, events: &[SimEvent], snap: &Snapshot) {
        if self.run.paused || !self.one_shots_allowed() {
            return;
        }
        let Some(boat) = snap
            .player
            .as_ref()
            .and_then(|p| snap.unit(p.id))
            .map(|u| u.position)
        else {
            return;
        };
        if !events
            .iter()
            .any(|e| concussion::near_blast(&e.kind, boat).is_some())
        {
            return;
        }
        if self.concussion.strike() {
            self.start_ring();
        }
        self.apply_buses(CONCUSSION_RAMP);
    }

    /// The concussion's envelope `k` now (0 when no ring runs). Tests and traces.
    pub fn concussion_level(&self) -> f64 {
        self.concussion.level()
    }

    /// Starts the concussion ring (`concussion::RING_SOUND`) at the envelope's level.
    fn start_ring(&mut self) {
        let bank = self.audio.bank().clone();
        let Some(level) = bank
            .id(concussion::RING_SOUND)
            .and_then(|id| bank.def(id))
            .map(|d| d.level)
        else {
            tracing::debug!("sound {}: not in the table", concussion::RING_SOUND);
            return;
        };
        let params = PlayParams {
            volume: concussion::ring_gain(level, self.concussion.level()),
            bus: Some(Bus::Effects),
            ..PlayParams::default()
        };
        self.ring = self
            .play(concussion::RING_SOUND, params)
            .map(|v| (v, level));
    }

    /// Runs the concussion's envelope `dt` simulation seconds on: the buses' ducking and the
    /// ring's own level follow it; the ring stops when it ends.
    fn update_concussion(&mut self, dt: f64) {
        if !self.concussion.running() {
            return;
        }
        let ended = self.concussion.advance(dt);
        let k = self.concussion.level();
        if let Some((voice, level)) = self.ring {
            if ended {
                self.audio.stop(voice, RING_STOP_FADE);
                self.ring = None;
            } else {
                self.audio
                    .set_volume(voice, concussion::ring_heard(level, k), CONCUSSION_RAMP);
            }
        }
        self.apply_buses(CONCUSSION_RAMP);
    }

    /// Offline output: the looping voices of `unit` sounding now, by sound-table name, with
    /// the mixer's playback-rate factor on the recorded pitch (pitch ramp and Doppler;
    /// `opensh_audio::Mixer::voice_pitch`). Empty for a device output. Tests and traces.
    pub fn loop_pitches(&self, unit: UnitId) -> Vec<(String, f32)> {
        let (Some(sink), Some(entry)) = (self.offline.as_ref(), self.loops.units.get(&unit)) else {
            return Vec::new();
        };
        entry
            .loops
            .iter()
            .filter_map(|l| Some((l.name.clone(), sink.mixer.voice_pitch(l.voice?)?)))
            .collect()
    }

    /// The sounds ringing on now (`sound_map::Cue::ring`: the dive alarm's bell), not yet
    /// cut. Tests and traces.
    pub fn ringing(&self) -> usize {
        self.cues
            .ringing
            .iter()
            .filter(|(v, _)| self.audio.is_playing(*v))
            .count()
    }

    /// The lost ships whose sinking noise plays now. Tests and traces.
    pub fn sinking_sounding(&self) -> Vec<UnitId> {
        self.loops
            .sinking
            .iter()
            .filter(|s| s.voice.is_some_and(|v| self.audio.is_playing(v)))
            .map(|s| s.unit)
            .collect()
    }

    /// Offline output: renders the mix up to simulation time `seconds`.
    pub fn render_until(&mut self, seconds: f64) {
        if let Some(sink) = self.offline.as_mut() {
            // The streams filled here, not on threads: the mix is the same every run.
            self.audio.pump_streams();
            sink.render_until(seconds);
        }
    }

    /// Ends the run: the offline mix as a buffer (written to its WAV file if it has one).
    pub fn finish(mut self) -> Result<Option<PcmBuffer>> {
        let Some(sink) = self.offline.take() else {
            return Ok(None);
        };
        let buffer = PcmBuffer {
            sample_rate: sink.mixer.sample_rate(),
            channels: 2,
            samples: sink.samples,
        };
        if let Some(path) = &sink.path {
            write_wav(path, &buffer)?;
            println!(
                "wrote {} ({:.1} s of sound)",
                path.display(),
                buffer.duration()
            );
        }
        Ok(Some(buffer))
    }
}

fn write_wav(path: &Path, buffer: &PcmBuffer) -> Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    std::fs::write(path, encode_wav(buffer)).with_context(|| format!("writing {}", path.display()))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod start_fade_tests {
    use super::*;

    #[test]
    fn the_mission_fades_in_from_level_60_over_two_seconds() {
        // Seconds since the mission's first frame → level factor.
        let at = |t: f64| start_fade_factor(START_FADE_SECONDS - t);
        assert!((at(0.0) - 0.6).abs() < 1e-6);
        assert!((at(1.0) - 0.8).abs() < 1e-6);
        assert!((at(2.0) - 1.0).abs() < 1e-6);
        assert_eq!(at(5.0), 1.0);
        assert_eq!(start_fade_factor(10.0), 0.6, "never below level 60");
        assert_eq!(start_fade_factor(f64::NAN), 1.0);
        // About −37.6 dB at the start through the decibel law, rising evenly in level.
        let db = 20.0 * opensh_audio::level_gain(at(0.0)).log10();
        assert!((db + 37.6).abs() < 0.05, "{db}");
        assert!(at(0.5) < at(1.5));
    }
}
