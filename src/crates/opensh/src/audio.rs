//! The game's sound (`documentation/game/sound.md` "Sound", `documentation/audio.md`): opens the
//! sound bank and an output (device, none, or offline into a WAV file), places the listener
//! at the camera, keeps looping voices on the units (engines, propellers, wakes, running
//! torpedoes, sinking ships), plays one-shots for simulation events ([`crate::sound_map`]),
//! the diving and surfacing sounds, hull creaks by depth (`opensh_audio::creaks`), ambience
//! beds by place and weather, the crew's spoken reports ([`crate::speech`], queued by
//! `opensh_audio::speaker`) and the music
//! (`opensh_audio::music`, situation from [`crate::music`]).
//!
//! Timers run on simulation time (deterministic headless runs); voice lines on the audio
//! clock. Randomness comes from one seeded generator.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use glam::{DVec3, Vec3};
use opensh_audio::creaks::{Creak, CreakConfig, CreakSounds, HullCreaks, HullState};
use opensh_audio::limit::{Decision, LimitSettings, LimitStats, OneShot, OneShotLimiter};
use opensh_audio::music::{MusicPlayer, Situation};
use opensh_audio::pcm::{PcmBuffer, encode_wav};
use opensh_audio::speaker::{SpeechPlayer, SpeechSettings};
use opensh_audio::{
    Audio, Bus, Listener, MessageTable, Mixer, MixerSettings, PlayParams, SoundBank, SoundFiles,
    SpeechIndex, VoiceId,
};
use opensh_formats::music::MusicConfig;
use opensh_sim::{SimEvent, SimEventKind, Snapshot, Tick, UnitId, UnitKind};
use opensh_vfs::Vfs;

use crate::interp::UnitPose;
use crate::music::MusicDirector;
use crate::sound_map::{self, CueContext, DiveState};
use crate::speech::{self, Mood, Report, VoiceCast};
use crate::unit_sounds::{self, ChannelGains, Listening, LoopKind, UnitSounds};

/// The speech folders by voice language: English, German (`Cfg/Localization.cfg`).
const SPEECH_FOLDERS: [&str; 2] = ["data/Sound/Speech_En", "data/Sound/Speech"];
/// An alarm (depth charges, damage) keeps the officers pressed for this long (sim seconds).
const PRESSED_SECONDS: f64 = 60.0;
/// Speaker number of the crowd lines (not an officer's: no lip-sync; *our choice*).
const CROWD_SPEAKER: u32 = 64;
/// Priority and wait of a crowd line (*our choices*: below the reports, said soon or not).
const CROWD_PRIORITY: u8 = 6;
const CROWD_TIMEOUT: f32 = 4.0;
/// Reference speed for ship engine and propeller curves (m/s; *our choice*, the snapshot has
/// no class maximum for other ships).
const SHIP_REFERENCE_SPEED: f64 = 9.0;
/// Interior damage sounds closer together than this are dropped (seconds).
const DAMAGE_SPACING: f64 = 0.35;
/// Leaving or reaching the surface again within this many seconds is not voiced again
/// (a boat at the surface line).
const SURFACE_SETTLE: f64 = 20.0;
/// Idle share of full revolutions when a model gives none (`ShipSound.StdByMaxRpm`).
const DEFAULT_STANDBY: f32 = 0.6;
/// Loops start inside this share of their sound's audible radius and stop beyond the next.
const START_RADIUS_SHARE: f32 = 1.0;
const STOP_RADIUS_SHARE: f32 = 1.15;
/// Master volume step of the in-game volume keys.
pub const VOLUME_STEP: f32 = 0.1;
/// The sound table record of the menu music.
pub const MENU_TRACK: &str = "Menu.Music.Track1";
/// Music is silent above this time compression (like effects and ambience; voice stays).
const MUSIC_MAX_COMPRESSION: u32 = 8;

/// Where the sound goes (`--audio`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    /// The default output device (null if none opens).
    Device,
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
    /// Parses `device`, `off` or `offline:<file.wav>`.
    pub fn parse(s: &str) -> Result<Self> {
        Ok(match s {
            "device" => Self::Device,
            "off" | "none" => Self::Off,
            _ => match s.strip_prefix("offline:") {
                Some(p) if !p.is_empty() => Self::Offline {
                    path: Some(PathBuf::from(p)),
                    sample_rate: MixerSettings::default().sample_rate,
                },
                _ => bail!("unknown --audio `{s}` (device, off or offline:<file.wav>)"),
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

impl Ears {
    /// The ears at a camera: `frame` from [`crate::view::View::frame`], `station_open` when
    /// a station screen covers the view (maps, crew screen, recognition manual).
    pub fn at(frame: &crate::view::ViewFrame, station_open: bool) -> Self {
        let position = frame.origin + frame.camera.position.as_dvec3();
        Self {
            position,
            forward: frame.camera.forward(),
            up: frame.camera.rotation * Vec3::Y,
            listening: sound_map::listening(frame.mode, station_open, position.y),
        }
    }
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

/// The lifeboats' loop in the packs' sound table (linked by the lifeboat library's sound
/// file; stock has no lifeboats).
pub const LIFEBOAT_SOUND: &str = "Particles.P33_#LifeBoat1";

/// A looping voice on a unit.
#[derive(Debug, Clone)]
struct Loop {
    name: String,
    kind: LoopKind,
    /// What it is on the own boat (`sound_map::OwnBoat::mix`).
    own: sound_map::OwnLoop,
    gains: ChannelGains,
    table_gain: f32,
    table_pitch: f32,
    radius: f32,
    /// Position of the source's node on the model (model space), if known.
    offset: Option<Vec3>,
    voice: Option<VoiceId>,
    volume: f32,
    pitch: f32,
}

#[derive(Debug, Clone, Default)]
struct UnitLoops {
    loops: Vec<Loop>,
    standby: f32,
    /// The own boat's voices were started as heard inside the hull.
    interior: bool,
}

#[derive(Debug, Clone)]
struct Bed {
    name: &'static str,
    voice: VoiceId,
    volume: f32,
}

#[derive(Debug, Clone)]
struct Sinking {
    unit: UnitId,
    until: f64,
    voice: Option<VoiceId>,
}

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
    speech: SpeechIndex,
    options: AudioOptions,
    rng: u64,
    models: HashMap<String, Arc<UnitSounds>>,
    units: HashMap<UnitId, UnitLoops>,
    beds: Vec<Bed>,
    weather: (f64, i64),
    listening: Option<Listening>,
    dive: Option<DiveState>,
    /// Simulation time the boat last left or reached the surface.
    surface_change: Option<f64>,
    creak_sounds: CreakSounds,
    creaks: HullCreaks,
    /// Simulation time and keel depth of the last creak update (dive rate).
    creak_last: Option<(f64, f64)>,
    music: Option<MusicPlayer>,
    director: MusicDirector,
    muted: bool,
    sinking: Vec<Sinking>,
    /// Lifeboats sounding ([`LIFEBOAT_SOUND`]): survivor key and voice.
    lifeboats: Vec<(u64, VoiceId)>,
    /// The crew message table (priorities and timeouts of the reports).
    speech_messages: MessageTable,
    /// Voice set per officer.
    cast: VoiceCast,
    speaker: SpeechPlayer,
    last_alarm: Option<f64>,
    /// Simulation time of the last interior damage sound.
    last_damage: Option<f64>,
    clock: f64,
    time: f64,
    paused: bool,
    mix: (f32, f32),
    compression: u32,
    /// The one-shot gate (distance, per gun, per sound, global cap).
    limiter: OneShotLimiter,
    /// The listener's position at the last update (mission frame).
    ear: Option<DVec3>,
    /// The guns that fired, by unit and mount (`observe_guns`).
    gun_reports: HashMap<(UnitId, u8), sound_map::GunReport>,
    /// The table's effect sounds by effect name ([`sound_map::particle_sounds`]).
    effect_sounds: HashMap<String, String>,
}

impl std::fmt::Debug for GameAudio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GameAudio")
            .field("audio", &self.audio)
            .field("units", &self.units.len())
            .field("beds", &self.beds.len())
            .finish()
    }
}

/// Seconds of the next random draw (xorshift64*, deterministic).
fn next_random(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *state = x;
    x.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

/// The voice lines of one language folder (German `Speech`, English `Speech_En`). A
/// language whose folder the data lacks has no voice lines at all: silence, no fallback to
/// the other language (OAE has German only).
pub fn speech_index(bank: &SoundBank, german: bool) -> SpeechIndex {
    speech_index_of(|dir| bank.list_files(dir), german)
}

/// [`speech_index`] over any lister of the files below a folder.
pub fn speech_index_of(list: impl Fn(&str) -> Vec<String>, german: bool) -> SpeechIndex {
    let dir = SPEECH_FOLDERS[usize::from(german)];
    let paths = list(dir);
    SpeechIndex::build(dir, paths.iter().map(String::as_str))
}

fn to_f32(v: DVec3) -> Vec3 {
    v.as_vec3()
}

fn velocity_of(heading: f64, speed: f64) -> Vec3 {
    // Engine frame: north = −Z, east = +X.
    Vec3::new(
        (heading.sin() * speed) as f32,
        0.0,
        (-heading.cos() * speed) as f32,
    )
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
        let files = Arc::new(Vfs::new(roots.iter().cloned()).context("opening data roots")?);
        let dyn_files: Arc<dyn SoundFiles> = files.clone();
        let bank = match SoundBank::open(dyn_files) {
            Ok(b) => Arc::new(b),
            Err(e) => {
                tracing::warn!("no sound: {e}");
                return Ok(None);
            }
        };
        let (mut audio, device, offline) = match output {
            Output::Off => unreachable!(),
            Output::Device => {
                let (a, d) =
                    Audio::open_device_or_null(bank.clone(), MixerSettings::default(), Some(512));
                (a, d, None)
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
        };
        audio.set_seed(seed ^ 0x5EED_A0D1);
        let speech = speech_index(&bank, false);
        let speech_messages = MessageTable::load(files.as_ref());
        let creak_sounds = CreakSounds::from_bank(&bank);
        // Music volume 0: no music at all (its streams decode on threads, so an offline
        // mix with music is not sample-exact between runs). A device keeps the player:
        // the options page can turn the music up later.
        let music = (options.music > 0.0 || *output == Output::Device)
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
        let mut game = Self {
            audio,
            _device: device,
            offline,
            files,
            speech,
            options,
            rng: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
            models: HashMap::new(),
            units: HashMap::new(),
            beds: Vec::new(),
            weather: (5.0, 0),
            listening: None,
            dive: None,
            surface_change: None,
            creak_sounds,
            // The reference depth is set per update from the boat's crush depth (see
            // `update_boat_state`); 1 here makes the stress the keel depth's share of it.
            creaks: HullCreaks::new(
                CreakConfig {
                    reference_depth: 1.0,
                    ..CreakConfig::default()
                },
                seed ^ 0x0C2E_A4C5,
            ),
            creak_last: None,
            music,
            director: MusicDirector::default(),
            muted: false,
            sinking: Vec::new(),
            lifeboats: Vec::new(),
            speech_messages,
            cast: VoiceCast::default(),
            speaker: SpeechPlayer::new(SpeechSettings::default()),
            last_alarm: None,
            last_damage: None,
            clock: 0.0,
            time: 0.0,
            paused: false,
            mix: (1.0, 1.0),
            compression: 1,
            limiter: OneShotLimiter::new(LimitSettings::default()),
            ear: None,
            gun_reports: HashMap::new(),
            effect_sounds: sound_map::particle_sounds(bank.defs().iter().map(|d| d.name.as_str())),
        };
        game.apply_buses(0.0);
        Ok(Some(game))
    }

    /// Wind (m/s) and precipitation (0..2) for the ambience beds.
    pub fn set_weather(&mut self, wind: f64, precip: i64) {
        self.weather = (wind, precip);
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

    /// The menu music file: the sound table's `Menu.Music.Track1` (`notes/formats/
    /// music-cfg.md`), resolved in the data.
    pub fn menu_track(&self) -> Option<String> {
        let bank = self.audio.bank();
        let def = bank.get(MENU_TRACK)?;
        def.path.clone().or_else(|| {
            tracing::warn!("{MENU_TRACK}: no file");
            None
        })
    }

    /// The front end opens: every game sound stops (the music too unless the menu track
    /// replaces it) and the menu track plays, looping, cross-faded from what played.
    pub fn enter_menu(&mut self) {
        self.stop_everything(0.3);
        self.paused = true;
        let track = self.menu_track();
        let Some(music) = self.music.as_mut() else {
            return;
        };
        // The menu track at full volume (a game left above the music's compression limit
        // had silenced the player), and no situation music coming back over it.
        music.set_volume(1.0);
        music.clear_situation();
        if music.current_track() == track.as_deref() && music.is_playing() {
            return;
        }
        match track {
            Some(path) => {
                if let Err(e) = music.play_file(&mut self.audio, &path, true) {
                    tracing::warn!("menu music {path}: {e}");
                }
            }
            None => music.stop(&mut self.audio, 1.0),
        }
    }

    /// Per-frame update while a menu or loading screen shows: the mix and the music only.
    pub fn update_menu(&mut self, dt: f32) {
        self.audio.update(dt);
        if let Some(m) = self.music.as_mut() {
            m.update(&mut self.audio, dt);
        }
    }

    /// A new mission starts: forgets the previous one's units, beds, voice lines, music
    /// situation and boat state (the loaded sounds and the menu music stay; the
    /// situation music takes over by the config's timing).
    pub fn begin_mission(&mut self) {
        self.forget_mission();
    }

    /// The mission is left (Exit To Menu, the boat lost, another mission started, the
    /// patrol over): every mission sound stops, its units, beds, voice lines, music
    /// situation and boat state are forgotten, and the menu track plays
    /// ([`GameAudio::enter_menu`]).
    pub fn stop_mission(&mut self) {
        self.forget_mission();
        self.enter_menu();
    }

    /// What of the mission the sound still holds ([`GameAudio::stop_mission`] empties it).
    pub fn mission_sounds(&self) -> MissionSounds {
        MissionSounds {
            units: self.units.len(),
            beds: self.beds.len(),
            sinking: self.sinking.len(),
            speech_idle: self.speaker.is_idle(),
            alarm: self.last_alarm.is_some() || self.last_damage.is_some(),
            music_track: self
                .music
                .as_ref()
                .and_then(|m| m.current_track().map(str::to_string)),
            music_situation: self
                .music
                .as_ref()
                .and_then(|m| m.situation().map(str::to_string)),
            compression: self.compression,
            paused: self.paused,
        }
    }

    /// Stops the mission's sounds and forgets its state (the loaded sounds and the music
    /// player's playlists stay).
    fn forget_mission(&mut self) {
        self.stop_everything(0.3);
        self.units.clear();
        self.listening = None;
        self.dive = None;
        self.surface_change = None;
        self.creak_last = None;
        self.director = MusicDirector::default();
        self.sinking.clear();
        self.gun_reports.clear();
        self.last_alarm = None;
        self.last_damage = None;
        self.time = 0.0;
        self.paused = false;
        self.compression = 1;
        if self.mix != (1.0, 1.0) {
            self.mix = (1.0, 1.0);
            self.apply_buses(0.3);
        }
    }

    /// The music situation asked for last and the current piece, if music plays.
    pub fn music_state(&mut self, snap: &Snapshot, time: f64) -> (Situation, Option<String>) {
        let s = self.director.situation(snap, time);
        let track = self
            .music
            .as_ref()
            .and_then(|m| m.current_track().map(str::to_string));
        (s, track)
    }

    fn apply_buses(&mut self, ramp: f32) {
        let o = self.options;
        let master = if self.muted { 0.0 } else { o.master };
        self.audio.set_master_volume(master, ramp);
        self.audio.set_bus_volume(Bus::Speech, o.speech, ramp);
        self.audio.set_bus_volume(Bus::Music, o.music, ramp);
        self.audio
            .set_bus_volume(Bus::Effects, o.effects * self.mix.0, ramp);
        self.audio
            .set_bus_volume(Bus::Ambience, o.ambience * self.mix.1, ramp);
    }

    fn play(&mut self, name: &str, params: PlayParams) -> Option<VoiceId> {
        tracing::debug!(t = self.time, "play {name}");
        match self.audio.play(name, params) {
            Ok(id) => Some(id),
            Err(e) => {
                tracing::debug!("sound {name}: {e}");
                None
            }
        }
    }

    /// Plays a cue (as `sound` instead of the cue's own name if given) through the one-shot
    /// gate; a position makes even a table-2D sound positional.
    fn play_cue(&mut self, cue: &sound_map::Cue, sound: Option<&str>) {
        let name = sound.unwrap_or(cue.sound);
        let bank = self.audio.bank().clone();
        let Some(id) = bank.id(name) else {
            tracing::debug!("sound {name}: not in the table");
            return;
        };
        let Some(def) = bank.def(id) else { return };
        let length = bank.buffer(id).map_or(1.0, |b| b.duration() as f32);
        let distance = match (cue.at, self.ear) {
            (Some(at), Some(ear)) => Some((at - ear).length() as f32),
            _ => None,
        };
        let shot = OneShot {
            sound: name,
            source: cue.source,
            distance,
            max_radius: if cue.at.is_some() {
                def.max_radius
            } else {
                0.0
            },
            priority: def.priority,
            duration: length / def.pitch.max(0.1) + cue.delay.max(def.delay),
        };
        match self.limiter.admit(&shot, self.clock) {
            Decision::Drop(_) => return,
            Decision::Replace(old) => self.audio.stop(old, 0.05),
            Decision::Play => {}
        }
        let params = PlayParams {
            position: cue.at.map(to_f32),
            force_3d: cue.at.is_some(),
            exterior: cue.interior.then_some(false),
            delay: (cue.delay > 0.0).then_some(cue.delay),
            ..PlayParams::default()
        };
        match self.play(name, params) {
            Some(v) => self.limiter.bind(v),
            None => self.limiter.unbind(),
        }
    }

    fn cue_context(&mut self, snap: &Snapshot) -> CueContext {
        let player = snap
            .player
            .as_ref()
            .and_then(|p| snap.units.get(p.id.index()))
            .map(|u| (u.id, u.position));
        CueContext {
            player,
            listening: self.listening.unwrap_or(Listening::AboveWater),
            pick: self.random() as u32,
        }
    }

    /// One-shots for the events of a tick batch (`snap`: the state after them).
    pub fn on_events(&mut self, events: &[SimEvent], snap: &Snapshot) {
        if self.paused {
            return;
        }
        self.director.on_events(events, snap);
        let player = snap.player.as_ref().map(|p| p.id);
        for e in events {
            match &e.kind {
                SimEventKind::Sunk { unit } => self.sinking.push(Sinking {
                    unit: *unit,
                    until: e.tick.seconds() + sound_map::SINKING_SECONDS,
                    voice: None,
                }),
                SimEventKind::DepthChargeDetonated { .. } | SimEventKind::Damaged { .. } => {
                    self.last_alarm = Some(e.tick.seconds());
                }
                // The hull grinding on the bottom (harder contacts also bring the damage
                // sounds of their `Damaged` event).
                SimEventKind::SeabedContact { unit, damaged, .. }
                    if Some(*unit) == player && self.listening == Some(Listening::Interior) =>
                {
                    self.creak_sounds.play(
                        &mut self.audio,
                        &Creak {
                            level: if *damaged { 4 } else { 2 },
                            volume: 1.0,
                        },
                    );
                }
                SimEventKind::CrushDepth { unit, .. }
                    if Some(*unit) == player && self.listening == Some(Listening::Interior) =>
                {
                    self.creak_sounds.play(
                        &mut self.audio,
                        &Creak {
                            level: 4,
                            volume: 1.0,
                        },
                    );
                }
                _ => {}
            }
            let ctx = self.cue_context(snap);
            // A gun the game knows sounds its own report (its muzzle effect's sound).
            let report = match &e.kind {
                SimEventKind::GunFired { unit, mount, .. } => self
                    .gun_reports
                    .get(&(*unit, *mount))
                    .map(|r| sound_map::report_sound(r, &self.effect_sounds).to_string()),
                _ => None,
            };
            for cue in sound_map::event_cues(e, snap, &ctx) {
                // One burst of interior damage at a time (a shock damages many systems).
                if cue.sound.starts_with("Interior.") {
                    let now = e.tick.seconds() + f64::from(cue.delay);
                    if self
                        .last_damage
                        .is_some_and(|t| (now - t).abs() < DAMAGE_SPACING)
                    {
                        continue;
                    }
                    self.last_damage = Some(now);
                }
                self.play_cue(&cue, report.as_deref());
            }
        }
    }

    /// The voice language: German (`Speech`) or English (`Speech_En`, the default). When the
    /// data lacks the language's folder there are no voice lines (silence; OAE has no
    /// English voices), the other language is not used instead.
    pub fn set_voice_language(&mut self, german: bool) {
        self.speech = speech_index(self.audio.bank(), german);
    }

    /// The crew's speech player (who speaks what now: [`SpeechPlayer::utterances`]).
    pub fn speech_player(&self) -> &SpeechPlayer {
        &self.speaker
    }

    /// The voice set of each officer.
    pub fn set_voice_cast(&mut self, cast: VoiceCast) {
        self.cast = cast;
    }

    /// Queues the officers' voice lines for reports (from
    /// [`crate::events::EventLog::take_spoken`]): mood from the situation, priority and
    /// timeout from the crew message table, the intercom for officers in another
    /// compartment.
    pub fn speak(&mut self, reports: &[(Tick, Report)], snap: &Snapshot) {
        if self.paused || self.speech.is_empty() {
            return;
        }
        let silent = snap.player.as_ref().is_some_and(|p| p.silent_running);
        let surfaced = snap.player.as_ref().is_none_or(|p| p.surfaced);
        let listening = self.listening.unwrap_or(Listening::Interior);
        for (tick, r) in reports {
            let pressed = r.is_alarm()
                || self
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
            let channel = speech::channel(role, listening, surfaced);
            let Some(request) = r.request(
                &self.speech,
                &self.speech_messages,
                &self.cast,
                mood,
                channel,
            ) else {
                continue;
            };
            tracing::debug!(t = self.time, "voice {:?}", request.files);
            self.speaker.say(request);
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
        if self.paused || self.speech.is_empty() {
            return;
        }
        for (_, stem) in phrases {
            if opensh_audio::speech::parse_stem(stem).is_some() {
                continue;
            }
            let first = format!("{}01", stem.trim_end_matches(|c: char| c.is_ascii_digit()));
            let mut sets = self.speech.sets();
            sets.push(opensh_audio::SHARED_SET);
            let Some(file) = [stem.as_str(), first.as_str()].iter().find_map(|s| {
                sets.iter()
                    .find_map(|&set| self.speech.crowd(set, s).map(str::to_string))
            }) else {
                tracing::debug!("crowd line {stem}: no file");
                continue;
            };
            let channel = match self.listening.unwrap_or(Listening::Interior) {
                Listening::Interior => opensh_audio::speaker::Channel::Direct,
                _ => opensh_audio::speaker::Channel::Intercom,
            };
            self.speaker.say(opensh_audio::speaker::SpeechRequest {
                speaker: CROWD_SPEAKER,
                priority: CROWD_PRIORITY,
                timeout: CROWD_TIMEOUT,
                channel,
                files: vec![file],
            });
        }
    }

    /// The sounds a unit model carries, read once per model.
    fn model_sounds(&mut self, model: &str) -> Arc<UnitSounds> {
        let key = model.to_ascii_lowercase();
        if let Some(s) = self.models.get(&key) {
            return s.clone();
        }
        let mut sounds = unit_sounds::dsd_path(model)
            .and_then(|p| self.files.read(&p).ok())
            .and_then(|b| match unit_sounds::parse_dsd(&b) {
                Ok(s) => Some(s),
                Err(e) => {
                    tracing::debug!("{model}: sound sources not read: {e}");
                    None
                }
            })
            .unwrap_or_default();
        // The sources' nodes are in the model's `.dat`.
        if !sounds.sources.is_empty()
            && let Ok(bytes) = self.files.read(model)
        {
            match opensh_formats::scene::Scene::parse(&bytes) {
                Ok(scene) => {
                    let placed = unit_sounds::resolve_offsets(&mut sounds, &scene);
                    tracing::debug!(
                        "{model}: {placed} of {} sources placed",
                        sounds.sources.len()
                    );
                }
                Err(e) => tracing::debug!("{model}: nodes not read: {e}"),
            }
        }
        let sounds = Arc::new(sounds);
        self.models.insert(key, sounds.clone());
        sounds
    }

    /// The looping channels of a unit: its model's looping sources (not the hydrophone and
    /// `_mix` channels), else the fallback class's engine, propeller and wake.
    fn unit_loops(&mut self, u: &opensh_sim::snapshot::UnitView) -> UnitLoops {
        let (sources, standby) = match u.kind {
            UnitKind::Torpedo => (
                vec![("Torpedo.Cruise".to_string(), ChannelGains::default(), None)],
                None,
            ),
            _ => {
                let s = self.model_sounds(&u.model);
                let mut v: Vec<(String, ChannelGains, Option<Vec3>)> = s
                    .sources
                    .iter()
                    .map(|s| (s.name.clone(), s.gains, s.offset))
                    .collect();
                if v.is_empty() && u.kind == UnitKind::Ship {
                    let class = unit_sounds::fallback_class(u.category, u.length);
                    v = ["Engine", "Propeller", "Shipwake"]
                        .iter()
                        .map(|c| (format!("Ship.{class}.{c}"), ChannelGains::default(), None))
                        .collect();
                }
                (v, s.standby_rpm)
            }
        };
        let bank = self.audio.bank();
        let loops = sources
            .into_iter()
            .filter(|(n, ..)| {
                let l = n.to_ascii_lowercase();
                !l.contains("_hyd") && !l.contains("_mix")
            })
            .filter_map(|(name, gains, offset)| {
                let def = bank.get(&name)?;
                (def.looping && def.path.is_some()).then(|| Loop {
                    kind: LoopKind::of(&name),
                    own: sound_map::OwnLoop::of(&name),
                    gains,
                    table_gain: def.gain,
                    table_pitch: def.pitch,
                    radius: def.max_radius,
                    offset,
                    voice: None,
                    volume: 0.0,
                    pitch: 1.0,
                    name,
                })
            })
            .collect();
        UnitLoops {
            loops,
            standby: standby.unwrap_or(DEFAULT_STANDBY),
            interior: false,
        }
    }

    /// Per-frame update: listener, environment, buses, unit loops, beds, diving sounds,
    /// creaks and voice lines. `dt`: wall seconds since the last update (the audio clock).
    pub fn update(&mut self, frame: &AudioFrame, dt: f32) {
        self.clock += f64::from(dt.max(0.0));
        self.time = frame.time;
        if frame.paused != self.paused {
            self.paused = frame.paused;
            if self.paused {
                self.stop_everything(0.2);
            }
        }
        if self.paused {
            // The music plays on through a pause.
            self.audio.update(dt);
            if let Some(m) = self.music.as_mut() {
                m.update(&mut self.audio, dt);
            }
            return;
        }
        if frame.compression != self.compression {
            self.compression = frame.compression;
            let mix = sound_map::compression_mix(frame.compression);
            if mix != self.mix {
                self.mix = mix;
                self.apply_buses(0.5);
            }
        }
        let ears = frame.ears;
        self.ear = Some(ears.position);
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
        self.update_beds(ears.listening);
        self.update_boat_state(frame);
        self.speaker.update(&mut self.audio, f64::from(dt.max(0.0)));
        self.audio.update(dt);
        self.update_music(frame, dt);
    }

    /// The music: the situation from the director, silent above
    /// [`MUSIC_MAX_COMPRESSION`]; after [`Audio::update`].
    fn update_music(&mut self, frame: &AudioFrame, dt: f32) {
        let Some(music) = self.music.as_mut() else {
            return;
        };
        let situation = self.director.situation(frame.snapshot, frame.time);
        music.set_situation(situation);
        music.set_volume(if frame.compression > MUSIC_MAX_COMPRESSION {
            0.0
        } else {
            1.0
        });
        music.update(&mut self.audio, dt);
    }

    /// Stops every voice except the music.
    fn stop_everything(&mut self, fade: f32) {
        for bus in [Bus::Effects, Bus::Speech, Bus::Ambience] {
            self.audio.stop_all(Some(bus), fade);
        }
        for u in self.units.values_mut() {
            for l in &mut u.loops {
                l.voice = None;
            }
        }
        self.beds.clear();
        for s in &mut self.sinking {
            s.voice = None;
        }
        self.lifeboats.clear();
        self.speaker.stop_all(&mut self.audio, fade);
        self.limiter.clear();
    }

    /// Notes the guns that fired in a batch of events (their muzzle effect and bore, from
    /// the [`crate::combat::CombatView`] captured with the events): each gun then sounds
    /// its own report. Call before [`Self::on_events`] for the same batch.
    pub fn observe_guns(&mut self, view: &crate::combat::CombatView) {
        for (key, report) in &view.gun_reports {
            self.gun_reports.insert(*key, report.clone());
        }
    }

    /// The one-shot gate's counts (started, merged, culled, peak at once).
    pub fn one_shot_stats(&self) -> LimitStats {
        self.limiter.stats()
    }

    fn update_units(&mut self, frame: &AudioFrame) {
        let snap = frame.snapshot;
        let ears = frame.ears;
        let player = snap.player.as_ref();
        let inside = ears.listening == Listening::Interior;
        for u in &snap.units {
            // A removed unit (streamed out) stops its loops; never start new ones.
            if u.removed && !self.units.contains_key(&u.id) {
                continue;
            }
            if !self.units.contains_key(&u.id) {
                let loops = self.unit_loops(u);
                self.units.insert(u.id, loops);
            }
            let pose = frame
                .poses
                .get(u.id.index())
                .filter(|p| p.id == u.id)
                .copied()
                .unwrap_or_else(|| UnitPose::of(u));
            let distance = (pose.position - ears.position).length() as f32;
            let is_player = player.is_some_and(|p| p.id == u.id);
            let submerged = match (is_player, player) {
                (true, Some(p)) => !p.surfaced,
                _ => pose.position.y < -2.0,
            };
            let mut entry = self.units.remove(&u.id).unwrap_or_default();
            // The own boat is heard inside the hull without the hull filter: restart its
            // voices when the listener moves in or out.
            if is_player && entry.interior != inside {
                for l in &mut entry.loops {
                    if let Some(v) = l.voice.take() {
                        self.audio.stop(v, 0.3);
                    }
                }
                entry.interior = inside;
            }
            let standby = entry.standby;
            for l in &mut entry.loops {
                let (vol, pitch) = if !u.alive {
                    (0.0, 1.0)
                } else if is_player {
                    own_loop(l, player, u.speed, ears.listening)
                } else {
                    unit_loop(l, u.kind, u.speed, standby, submerged)
                };
                let vol = vol * l.gains.gain(submerged, ears.listening);
                // The own boat's engine loops switch at once (diesels ↔ motors).
                let fade = if is_player && l.own.is_engine() {
                    sound_map::ENGINE_SWITCH_FADE
                } else {
                    0.5
                };
                let radius = l.radius.max(1.0);
                let audible = vol > 0.005
                    && distance
                        < radius
                            * if l.voice.is_some() {
                                STOP_RADIUS_SHARE
                            } else {
                                START_RADIUS_SHARE
                            };
                // At the source's node (exact for the distance test is not needed: the
                // radius is hundreds of metres, the offset tens).
                let position = to_f32(
                    l.offset
                        .map_or(pose.position, |o| crate::world::pose_point(&pose, o)),
                );
                let velocity = velocity_of(u.heading, u.speed);
                match (l.voice, audible) {
                    (Some(v), false) => {
                        self.audio.stop(v, if u.alive { fade } else { 1.5 });
                        l.voice = None;
                    }
                    (None, true) => {
                        // The own boat from inside the hull: muffled, not through the
                        // hull filter of outside sounds (`sound_map::INTERIOR_OCCLUSION`;
                        // the volume already holds `INTERIOR_VOLUME`).
                        let muffled = is_player && inside;
                        let occlusion = if muffled {
                            sound_map::INTERIOR_OCCLUSION
                        } else {
                            0.0
                        };
                        let params = PlayParams {
                            volume: vol / opensh_audio::spatial::occlusion_gain(occlusion),
                            pitch,
                            position: Some(position),
                            velocity,
                            looping: Some(true),
                            fade_in: if fade < 0.5 { fade } else { 0.8 },
                            exterior: Some(!muffled),
                            occlusion,
                            ..PlayParams::default()
                        };
                        l.voice = match self.audio.play(&l.name, params) {
                            Ok(v) => Some(v),
                            Err(e) => {
                                tracing::debug!("loop {}: {e}", l.name);
                                None
                            }
                        };
                        l.volume = vol;
                        l.pitch = pitch;
                    }
                    (Some(v), true) => {
                        self.audio.set_position(v, position, velocity);
                        if (vol - l.volume).abs() > 0.01 {
                            let occlusion = if is_player && inside {
                                sound_map::INTERIOR_OCCLUSION
                            } else {
                                0.0
                            };
                            let gain = opensh_audio::spatial::occlusion_gain(occlusion);
                            self.audio.set_volume(v, l.table_gain * vol / gain, 0.5);
                            l.volume = vol;
                        }
                        if (pitch - l.pitch).abs() > 0.005 {
                            self.audio.set_pitch(v, l.table_pitch * pitch, 1.0);
                            l.pitch = pitch;
                        }
                    }
                    (None, false) => {}
                }
            }
            self.units.insert(u.id, entry);
        }
    }

    /// The lifeboats' own loop (the packs' lifeboat library links [`LIFEBOAT_SOUND`] to the
    /// boat; looping, heard within its table radius, not inside the hull: its `CameraInterior`
    /// volume is 0).
    fn update_lifeboats(&mut self, frame: &AudioFrame) {
        let ears = frame.ears;
        let radius = self
            .audio
            .bank()
            .get(LIFEBOAT_SOUND)
            .map_or(0.0, |d| f64::from(d.max_radius));
        let inside = ears.listening == Listening::Interior;
        let near: Vec<(u64, DVec3)> = frame
            .snapshot
            .hazards
            .survivors
            .iter()
            .filter(|s| s.kind == opensh_sim::hazards::SurvivorKind::Lifeboat)
            .filter(|_| radius > 0.0 && !inside)
            .filter(|s| s.position.distance(ears.position) < radius)
            .map(|s| (s.key, s.position))
            .collect();
        let mut voices = std::mem::take(&mut self.lifeboats);
        voices.retain(|(key, v)| {
            let keep = near.iter().any(|(k, _)| k == key);
            if !keep {
                self.audio.stop(*v, 1.0);
            }
            keep
        });
        for (key, at) in near {
            match voices.iter().find(|(k, _)| *k == key) {
                Some((_, v)) => self.audio.set_position(*v, to_f32(at), Vec3::ZERO),
                None => {
                    let params = PlayParams {
                        looping: Some(true),
                        fade_in: 1.0,
                        ..PlayParams::at(to_f32(at))
                    };
                    if let Some(v) = self.play(LIFEBOAT_SOUND, params) {
                        voices.push((key, v));
                    }
                }
            }
        }
        self.lifeboats = voices;
    }

    fn update_sinking(&mut self, frame: &AudioFrame) {
        let now = frame.time;
        let mut sinking = std::mem::take(&mut self.sinking);
        sinking.retain_mut(|s| {
            let pos = frame
                .snapshot
                .units
                .get(s.unit.index())
                .filter(|u| u.id == s.unit)
                .map(|u| to_f32(u.position));
            if now > s.until || pos.is_none() {
                if let Some(v) = s.voice.take() {
                    self.audio.stop(v, 3.0);
                }
                return false;
            }
            let pos = pos.unwrap_or(Vec3::ZERO);
            match s.voice {
                Some(v) => self.audio.set_position(v, pos, Vec3::ZERO),
                None => {
                    s.voice = self.play(
                        "Ship.Sink",
                        PlayParams {
                            fade_in: 1.0,
                            ..PlayParams::at(pos)
                        },
                    );
                }
            }
            true
        });
        self.sinking = sinking;
    }

    fn update_beds(&mut self, listening: Listening) {
        let want = sound_map::beds(listening, self.weather.0, self.weather.1);
        let mut beds = std::mem::take(&mut self.beds);
        beds.retain(|b| {
            if want.iter().any(|(n, _)| *n == b.name) {
                true
            } else {
                self.audio.stop(b.voice, 1.5);
                false
            }
        });
        for (name, volume) in want {
            match beds.iter_mut().find(|b| b.name == name) {
                Some(b) => {
                    if (b.volume - volume).abs() > 0.02 {
                        let gain = self.audio.bank().get(name).map_or(1.0, |d| d.gain);
                        self.audio.set_volume(b.voice, gain * volume, 1.0);
                        b.volume = volume;
                    }
                }
                None => {
                    let params = PlayParams {
                        volume,
                        looping: Some(true),
                        fade_in: 1.5,
                        exterior: Some(false),
                        ..PlayParams::default()
                    };
                    if let Some(voice) = self.play(name, params) {
                        beds.push(Bed {
                            name,
                            voice,
                            volume,
                        });
                    }
                }
            }
        }
        self.beds = beds;
    }

    /// Diving and surfacing sounds and hull creaks from the player's state.
    fn update_boat_state(&mut self, frame: &AudioFrame) {
        let snap = frame.snapshot;
        let Some(p) = snap.player.as_ref() else {
            return;
        };
        let Some(boat) = snap.units.get(p.id.index()).filter(|u| u.alive) else {
            return;
        };
        let inside = frame.ears.listening == Listening::Interior;
        let aboard = inside || frame.ears.listening == Listening::Deck;
        let now = DiveState {
            surfaced: p.surfaced,
            ordered_depth: p.ordered_depth,
            surface_depth: p.depths.surface,
            crash: p.crash_diving,
        };
        if let Some(before) = self.dive.replace(now) {
            let settled = self
                .surface_change
                .is_none_or(|t| frame.time - t > SURFACE_SETTLE);
            if before.surfaced != now.surfaced {
                self.surface_change = Some(frame.time);
            }
            for cue in sound_map::dive_cues(before, now, boat.position, aboard, settled) {
                self.play_cue(&cue, None);
            }
        }
        // Hull creaks: inside the hull, submerged, at 1× only (the owner, 2026-12-12: heard
        // only from inside); the stress is the keel depth's share of the class's
        // `MaxDepth`, shrunk with the hull as the crush depth shrinks (crush depth /
        // `CRUSH_ONSET`; the scheduler's reference depth is 1).
        let dt = self
            .creak_last
            .map_or(0.0, |(t, _)| (frame.time - t).max(0.0));
        let depth_rate = match self.creak_last {
            Some((t, d)) if frame.time > t => (p.keel_depth - d) / (frame.time - t),
            _ => 0.0,
        };
        self.creak_last = Some((frame.time, p.keel_depth));
        let Some(state) = creak_state(p, boat.integrity, depth_rate, inside, self.compression)
        else {
            return;
        };
        if let Some(c) = self.creaks.update(dt as f32, &state) {
            tracing::debug!(t = frame.time, level = c.level, "creak");
            self.creak_sounds.play(&mut self.audio, &c);
        }
    }

    /// One simulation tick of a headless run (no interpolation, real time = simulation
    /// time): the listener at `view`, then the tick's events and voice lines, then the
    /// offline mix up to the tick's time.
    pub fn tick(
        &mut self,
        view: &crate::view::View,
        station_open: bool,
        snap: &Snapshot,
        events: &[SimEvent],
        log: &mut crate::events::EventLog,
    ) {
        let poses = crate::headless::snapshot_poses(snap);
        let frame = view.frame(&poses, snap.player.as_ref().map(|p| p.id));
        let time = snap.tick.seconds();
        self.update(
            &AudioFrame {
                snapshot: snap,
                poses: &poses,
                ears: Ears::at(&frame, station_open),
                compression: 1,
                paused: false,
                time,
            },
            opensh_sim::DT as f32,
        );
        self.on_events(events, snap);
        self.speak(&log.take_spoken(), snap);
        self.render_until(time);
    }

    /// Offline output: renders the mix up to simulation time `seconds`.
    pub fn render_until(&mut self, seconds: f64) {
        if let Some(sink) = self.offline.as_mut() {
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

/// The music player over the data's `Music/music.cfg`; `None` (logged) without one.
fn load_music(bank: &SoundBank, seed: u64) -> Option<MusicPlayer> {
    let path = bank.resolve("Music/music.cfg")?;
    let bytes = bank.read_file(&path)?;
    match MusicConfig::parse(&bytes) {
        Ok(cfg) => Some(MusicPlayer::new(cfg, seed ^ 0x6D75_5349)),
        Err(e) => {
            tracing::warn!("no music: {e}");
            None
        }
    }
}

fn write_wav(path: &Path, buffer: &PcmBuffer) -> Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    std::fs::write(path, encode_wav(buffer)).with_context(|| format!("writing {}", path.display()))
}

/// Volume and pitch factors of the own boat's loops (`sound_map::OwnBoat::mix`: one engine
/// loop at a time by the simulation's engine state, pitch and volume from the shaft
/// revolutions, screws alongside, wake and wave lap by depth; the owner, 2026-12-13).
fn own_loop(
    l: &Loop,
    player: Option<&opensh_sim::snapshot::PlayerView>,
    speed: f64,
    listening: Listening,
) -> (f32, f32) {
    let Some(p) = player else {
        return (0.0, 1.0);
    };
    sound_map::OwnBoat::of(p, speed).mix(l.own, listening)
}

/// Volume and pitch factors of another unit's loops by its speed.
fn unit_loop(l: &Loop, kind: UnitKind, speed: f64, standby: f32, submerged: bool) -> (f32, f32) {
    if kind == UnitKind::Torpedo {
        return (1.0, 1.0);
    }
    let share = (speed.abs() / SHIP_REFERENCE_SPEED).min(1.2) as f32;
    match l.kind {
        LoopKind::Engine => {
            let rpm = standby + (1.0 - standby) * share.min(1.0);
            let (pitch, vol) = sound_map::engine_curve(rpm);
            (vol, pitch)
        }
        LoopKind::Propeller => (sound_map::speed_volume(share), 0.85 + 0.3 * share),
        LoopKind::Wake if !submerged => (sound_map::speed_volume(share), 1.0),
        LoopKind::Wake => (0.0, 1.0),
        LoopKind::Other => (1.0, 1.0),
    }
}

/// What the creak scheduler hears of the player's boat, or `None` when no creak can sound:
/// surfaced, not listening from inside the hull, time compressed, or no crush depth. The
/// depth is the keel depth's share of the class's `MaxDepth` shrunk with the hull (crush
/// depth / `CRUSH_ONSET`), for a scheduler whose reference depth is 1.
fn creak_state(
    p: &opensh_sim::snapshot::PlayerView,
    integrity: f64,
    depth_rate: f64,
    inside: bool,
    compression: u32,
) -> Option<HullState> {
    let crush = p.crush_depth.filter(|c| *c > 1.0)?;
    if p.surfaced || !inside || compression > 1 {
        return None;
    }
    Some(HullState {
        depth: (p.keel_depth * opensh_sim::damage::CRUSH_ONSET / crush) as f32,
        depth_rate: depth_rate as f32,
        damage: (1.0 - integrity).clamp(0.0, 1.0) as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creaks_only_inside_and_by_depth() {
        // A healthy stock Type VIIC: MaxDepth 300 m, crush onset 240 m.
        let mut p = opensh_sim::snapshot::PlayerView {
            surfaced: false,
            keel_depth: 120.0,
            crush_depth: Some(240.0),
            ..Default::default()
        };
        let creaks = HullCreaks::new(
            CreakConfig {
                reference_depth: 1.0,
                ..CreakConfig::default()
            },
            1,
        );
        let level = |s: Option<HullState>| s.map(|s| creaks.level(creaks.stress(&s)));
        // Inside: level 2 between 100 and 150 m.
        assert_eq!(level(creak_state(&p, 1.0, 0.0, true, 1)), Some(2));
        // Outside the hull (deck, external camera) or time compressed: nothing.
        assert_eq!(creak_state(&p, 1.0, 0.0, false, 1), None);
        assert_eq!(creak_state(&p, 1.0, 0.0, true, 2), None);
        // At 210 m: the worst level.
        p.keel_depth = 210.0;
        assert_eq!(level(creak_state(&p, 1.0, 0.0, true, 1)), Some(4));
        // Half the hull gone (crush depth 125 m): 120 m now creaks at the worst level too.
        p.keel_depth = 120.0;
        p.crush_depth = Some(125.0);
        assert_eq!(level(creak_state(&p, 0.5, 0.0, true, 1)), Some(4));
        // Surfaced: nothing.
        p.surfaced = true;
        assert_eq!(creak_state(&p, 1.0, 0.0, true, 1), None);
    }

    fn lp(name: &str) -> Loop {
        Loop {
            name: name.into(),
            kind: LoopKind::of(name),
            own: sound_map::OwnLoop::of(name),
            gains: ChannelGains::default(),
            table_gain: 1.0,
            table_pitch: 1.0,
            radius: 1000.0,
            offset: None,
            voice: None,
            volume: 0.0,
            pitch: 1.0,
        }
    }

    #[test]
    fn a_missing_voice_language_is_silent() {
        // German only (like OAE), with a line at the folder root.
        let all = [
            "data/Sound/Speech/1/SoM_K_Contact.ogg",
            "data/Sound/Speech/SoM_K_IncomingTorpedo.ogg",
            "data/Sound/Other/1/SoM_K_X.ogg",
        ];
        let list = |dir: &str| -> Vec<String> {
            all.iter()
                .filter(|p| p.starts_with(&format!("{dir}/")))
                .map(|p| p.to_string())
                .collect()
        };
        assert!(
            speech_index_of(list, false).is_empty(),
            "no English fallback"
        );
        let german = speech_index_of(list, true);
        assert_eq!(german.len(), 2);
        assert_eq!(german.sets(), vec![1]);
        // Both languages present: each reads its own folder.
        let both = [
            "data/Sound/Speech/1/SoM_K_Contact.ogg",
            "data/Sound/Speech_En/1/SoM_K_Contact.ogg",
            "data/Sound/Speech_En/2/SoM_K_Contact.ogg",
        ];
        let list = |dir: &str| -> Vec<String> {
            both.iter()
                .filter(|p| p.starts_with(&format!("{dir}/")))
                .map(|p| p.to_string())
                .collect()
        };
        assert_eq!(speech_index_of(list, true).sets(), vec![1]);
        assert_eq!(speech_index_of(list, false).sets(), vec![1, 2]);
    }

    #[test]
    fn output_parsing() {
        assert_eq!(Output::parse("device").unwrap(), Output::Device);
        assert_eq!(Output::parse("off").unwrap(), Output::Off);
        assert_eq!(
            Output::parse("offline:out/a.wav").unwrap(),
            Output::Offline {
                path: Some(PathBuf::from("out/a.wav")),
                sample_rate: 48_000
            }
        );
        assert!(Output::parse("offline:").is_err());
        assert!(Output::parse("speaker").is_err());
    }

    #[test]
    fn own_boat_engines_follow_the_state() {
        // A stock VIIC-like boat on the diesels at Full (0.80 of 480 rpm), surfaced.
        let mut p = opensh_sim::snapshot::PlayerView {
            telegraph: opensh_sim::EngineOrder::Full,
            max_speed_surfaced: 8.0,
            max_speed_submerged: 4.0,
            on_diesels: true,
            shaft_share: 0.8,
            rated_rpm: 480.0,
            keel_depth: 4.8,
            hull_under_depth: 10.5,
            depths: opensh_sim::physics::Depths {
                keel: 4.8,
                ..p_depths()
            },
            ..Default::default()
        };
        let diesel = lp("Submarine.UB9.Engine.DieselEx");
        let electric = lp("Submarine.UB9.Engine.ElectricEx");
        let wake = lp("Submarine.Shipwake");
        let above = Listening::AboveWater;
        assert!(own_loop(&diesel, Some(&p), 6.0, above).0 > 0.5);
        assert_eq!(own_loop(&electric, Some(&p), 6.0, above).0, 0.0);
        assert!(own_loop(&wake, Some(&p), 6.0, above).0 > 0.5);
        // Submerged on the motors (the simulation's switch), heard inside.
        p.surfaced = false;
        p.on_diesels = false;
        p.rated_rpm = 290.0;
        p.keel_depth = 40.0;
        let inside = Listening::Interior;
        assert_eq!(own_loop(&diesel, Some(&p), 3.0, inside).0, 0.0);
        assert!(own_loop(&electric, Some(&p), 3.0, inside).0 > 0.5);
        assert_eq!(own_loop(&wake, Some(&p), 3.0, inside).0, 0.0);
        p.shaft_share = 0.0;
        assert_eq!(own_loop(&electric, Some(&p), 0.0, inside).0, 0.0);
        // Faster ships: higher engine pitch, louder propellers.
        let engine = lp("Ship.Cargo.Engine");
        let prop = lp("Ship.Cargo.Propeller");
        let slow = unit_loop(&engine, UnitKind::Ship, 2.0, 0.8, false);
        let fast = unit_loop(&engine, UnitKind::Ship, 8.0, 0.8, false);
        assert!(fast.1 > slow.1);
        assert_eq!(unit_loop(&prop, UnitKind::Ship, 0.0, 0.8, false).0, 0.0);
    }

    fn p_depths() -> opensh_sim::physics::Depths {
        opensh_sim::snapshot::PlayerView::default().depths
    }

    #[test]
    fn random_is_seeded() {
        let mut a = 7u64;
        let mut b = 7u64;
        assert_eq!(next_random(&mut a), next_random(&mut b));
        assert_ne!(next_random(&mut a), 7);
    }
}
