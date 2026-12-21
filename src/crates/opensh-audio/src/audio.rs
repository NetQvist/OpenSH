//! The game-thread front end: plays sounds from the bank, controls voices, the listener,
//! buses and the environment, and owns the backend (device, null or offline).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use glam::Vec3;

use crate::AudioError;
use crate::bank::{Bus, Category, SoundBank, SoundDef, SoundId};
use crate::mixer::{
    Command, Environment, Event, Mixer, MixerLink, MixerSettings, Spatial, StreamStart, VoiceId,
    VoiceStart,
};
use crate::pcm::PcmBuffer;
use crate::spatial::Listener;
use crate::stream::{self, StreamShared};

/// Per-play options; everything defaults to the table's values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayParams {
    /// Gain multiplier on top of the table's volume.
    pub volume: f32,
    /// Pitch multiplier on top of the table's pitch.
    pub pitch: f32,
    /// Source position for 3D sounds (ignored for non-3D table entries unless
    /// `force_3d`); `None` plays at the listener.
    pub position: Option<Vec3>,
    /// Source velocity, m/s (Doppler).
    pub velocity: Vec3,
    /// Overrides the table's loop flag.
    pub looping: Option<bool>,
    /// Overrides the bus.
    pub bus: Option<Bus>,
    /// Fade-in seconds.
    pub fade_in: f32,
    /// Overrides "outside the hull" (default: 3D sounds are exterior).
    pub exterior: Option<bool>,
    /// Occlusion 0..1.
    pub occlusion: f32,
    /// Overrides the table's start delay (seconds).
    pub delay: Option<f32>,
    /// Positions a sound the table marks as non-3D.
    pub force_3d: bool,
    /// Plays a random one of the file's numbered variants ([`SoundBank::variants`]).
    pub random_variant: bool,
    /// Overrides the table's `MinRadius` and `MaxRadius` (metres) of a positional sound.
    pub radii: Option<(f32, f32)>,
}

impl Default for PlayParams {
    fn default() -> Self {
        PlayParams {
            volume: 1.0,
            pitch: 1.0,
            position: None,
            velocity: Vec3::ZERO,
            looping: None,
            bus: None,
            fade_in: 0.0,
            exterior: None,
            occlusion: 0.0,
            delay: None,
            force_3d: false,
            random_variant: false,
            radii: None,
        }
    }
}

impl PlayParams {
    /// Default parameters at a position.
    pub fn at(position: Vec3) -> PlayParams {
        PlayParams {
            position: Some(position),
            ..PlayParams::default()
        }
    }
}

/// Options for a streamed sound ([`Audio::play_stream`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StreamParams {
    /// Bus (music by default).
    pub bus: Bus,
    /// Linear gain.
    pub volume: f32,
    /// Fade-in seconds.
    pub fade_in: f32,
    /// Restart at the end of the file, seamlessly.
    pub looping: bool,
    /// Seconds of decoded audio kept ahead of the mixer.
    pub ring_seconds: f32,
}

impl Default for StreamParams {
    fn default() -> Self {
        StreamParams {
            bus: Bus::Music,
            volume: 1.0,
            fade_in: 0.0,
            looping: false,
            ring_seconds: stream::DEFAULT_RING_SECONDS,
        }
    }
}

/// Progress of a streamed voice ([`Audio::stream_info`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StreamInfo {
    /// Decoded audio waiting for the mixer, seconds (source time).
    pub queued_seconds: f32,
    /// The decoder has reached the end of the file (never for a looping stream): the voice
    /// ends when `queued_seconds` has played out.
    pub decoder_ended: bool,
    /// Mixer blocks that found no data (should stay 0).
    pub underruns: u32,
    /// Seconds of source audio played so far.
    pub played_seconds: f64,
}

struct StreamEntry {
    shared: Arc<StreamShared>,
    sample_rate: u32,
}

enum Backend {
    /// The caller owns the mixer and renders it.
    Offline,
    /// The mixer is advanced by [`Audio::update`] and its output discarded.
    Null {
        mixer: Box<Mixer>,
        scratch: Vec<f32>,
        carry: f64,
    },
    #[cfg(feature = "device")]
    Device,
}

/// Sound playback for the game thread. Not shared between threads: one owner sends all
/// commands (single-producer ring to the mixer).
pub struct Audio {
    bank: Arc<SoundBank>,
    link: MixerLink,
    backend: Backend,
    sample_rate: u32,
    next_id: u64,
    rng: u64,
    live: HashSet<VoiceId>,
    streams: HashMap<VoiceId, StreamEntry>,
    finished: Vec<VoiceId>,
    /// The offline backend's stream pumps, filled on the caller's thread
    /// ([`Audio::pump_streams`]); other backends decode on threads.
    pumps: Vec<stream::Pump>,
}

impl std::fmt::Debug for Audio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let backend = match self.backend {
            Backend::Offline => "offline",
            Backend::Null { .. } => "null",
            #[cfg(feature = "device")]
            Backend::Device => "device",
        };
        f.debug_struct("Audio")
            .field("backend", &backend)
            .field("sample_rate", &self.sample_rate)
            .field("live_voices", &self.live.len())
            .finish()
    }
}

impl Audio {
    fn with_link(bank: Arc<SoundBank>, link: MixerLink, backend: Backend, rate: u32) -> Audio {
        Audio {
            bank,
            link,
            backend,
            sample_rate: rate,
            next_id: 1,
            rng: opensh_core::rng::GOLDEN,
            live: HashSet::new(),
            streams: HashMap::new(),
            finished: Vec::new(),
            pumps: Vec::new(),
        }
    }

    /// Offline backend: the caller renders the returned mixer (tests, rendering to a file).
    pub fn offline(bank: Arc<SoundBank>, settings: MixerSettings) -> (Audio, Mixer) {
        let (mixer, link) = Mixer::new(settings);
        let rate = mixer.sample_rate();
        (Audio::with_link(bank, link, Backend::Offline, rate), mixer)
    }

    /// Null backend: no output; [`Audio::update`] advances the mixer by the elapsed time,
    /// so voices end and events arrive as with a device (headless runs, servers).
    pub fn null(bank: Arc<SoundBank>, settings: MixerSettings) -> Audio {
        let (mixer, link) = Mixer::new(settings);
        let rate = mixer.sample_rate();
        let backend = Backend::Null {
            mixer: Box::new(mixer),
            scratch: vec![0.0; 2 * 4096],
            carry: 0.0,
        };
        Audio::with_link(bank, link, backend, rate)
    }

    /// Opens the default output device. `buffer_frames` requests a device period (e.g.
    /// 512); the device default is used if it is refused. Keep the returned
    /// [`crate::DeviceOutput`] alive while sound should play.
    #[cfg(feature = "device")]
    pub fn open_device(
        bank: Arc<SoundBank>,
        settings: MixerSettings,
        buffer_frames: Option<u32>,
    ) -> Result<(Audio, crate::DeviceOutput), AudioError> {
        let (out, link) = crate::device::open(settings, buffer_frames)?;
        let rate = out.sample_rate;
        Ok((Audio::with_link(bank, link, Backend::Device, rate), out))
    }

    /// Device output if one can be opened, otherwise the null backend (logged).
    #[cfg(feature = "device")]
    pub fn open_device_or_null(
        bank: Arc<SoundBank>,
        settings: MixerSettings,
        buffer_frames: Option<u32>,
    ) -> (Audio, Option<crate::DeviceOutput>) {
        match Audio::open_device(bank.clone(), settings, buffer_frames) {
            Ok((a, out)) => (a, Some(out)),
            Err(e) => {
                tracing::warn!(error = %e, "no audio device; sound is muted");
                (Audio::null(bank, settings), None)
            }
        }
    }

    /// The sound bank.
    pub fn bank(&self) -> &Arc<SoundBank> {
        &self.bank
    }

    /// Output sample rate.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Seeds the random volume/pitch variation (deterministic runs).
    pub fn set_seed(&mut self, seed: u64) {
        self.rng = seed | 1;
    }

    fn random(&mut self) -> f32 {
        opensh_core::rng::unit_f32(opensh_core::rng::xorshift64_star(&mut self.rng)) * 2.0 - 1.0 // -1..1
    }

    fn send(&mut self, cmd: Command) -> Result<(), AudioError> {
        self.link
            .commands
            .push(cmd)
            .map_err(|_| AudioError::QueueFull)
    }

    /// Plays a table sound by dotted name.
    pub fn play(&mut self, name: &str, params: PlayParams) -> Result<VoiceId, AudioError> {
        let id = self
            .bank
            .id(name)
            .ok_or_else(|| AudioError::UnknownSound(name.to_string()))?;
        self.play_id(id, params)
    }

    /// Plays a table sound by id (decodes it now if it is not cached).
    pub fn play_id(&mut self, id: SoundId, params: PlayParams) -> Result<VoiceId, AudioError> {
        let def = self
            .bank
            .def(id)
            .cloned()
            .ok_or_else(|| AudioError::UnknownSound(format!("#{}", id.0)))?;
        let buffer = match (&def.path, params.random_variant) {
            (Some(path), true) => {
                let variants = self.bank.variants(path);
                let pick = ((self.random() * 0.5 + 0.5) * variants.len() as f32) as usize;
                self.bank
                    .file_buffer(&variants[pick.min(variants.len() - 1)])?
            }
            _ => self.bank.buffer(id)?,
        };
        self.start(buffer, &def, params)
    }

    /// Plays any sound file by virtual path (e.g. a voice line) on a bus, with neutral
    /// table values (full volume, 2D unless a position is given).
    pub fn play_file(
        &mut self,
        path: &str,
        bus: Bus,
        params: PlayParams,
    ) -> Result<VoiceId, AudioError> {
        let buffer = self.bank.file_buffer(path)?;
        self.play_buffer(buffer, path, bus, params)
    }

    /// Plays already decoded samples (e.g. a voice line run through a filter,
    /// [`crate::speaker::intercom_filter`]) on a bus with neutral table values, like
    /// [`Audio::play_file`]; `name` is only for diagnostics.
    pub fn play_buffer(
        &mut self,
        buffer: Arc<PcmBuffer>,
        name: &str,
        bus: Bus,
        params: PlayParams,
    ) -> Result<VoiceId, AudioError> {
        let def = SoundDef {
            name: name.to_string(),
            path: None,
            is_folder: false,
            looping: false,
            autoplay: false,
            level: 1.0,
            gain: 1.0,
            gain_var: 0.0,
            pitch: 1.0,
            pitch_var: 0.0,
            is_3d: params.position.is_some(),
            doppler: 0.0,
            min_radius: 10.0,
            max_radius: 1000.0,
            bus,
            category: Category::of_bus(bus),
            priority: 1,
            delay: 0.0,
        };
        self.start(buffer, &def, params)
    }

    fn start(
        &mut self,
        buffer: Arc<PcmBuffer>,
        def: &SoundDef,
        p: PlayParams,
    ) -> Result<VoiceId, AudioError> {
        // The volume is the table's every play; only the pitch varies (± the table's
        // variation, uniformly in [−PitchVar, +PitchVar)).
        let gain = def.gain.clamp(0.0, 1.0) * p.volume.max(0.0);
        let pitch = (def.pitch + def.pitch_var * self.random()).max(0.05) * p.pitch.max(0.01);
        let positional = def.is_3d || p.force_3d;
        let (min_radius, max_radius) = p.radii.unwrap_or((def.min_radius, def.max_radius));
        let spatial = match (positional, p.position) {
            (true, Some(position)) => Some(Spatial {
                position,
                velocity: p.velocity,
                min_radius: min_radius.max(0.0),
                max_radius: max_radius.max(min_radius).max(0.0),
                doppler: def.doppler,
            }),
            _ => None,
        };
        let id = VoiceId(self.next_id);
        self.next_id += 1;
        let delay = p.delay.unwrap_or(def.delay).max(0.0);
        let start = VoiceStart {
            id,
            buffer,
            bus: p.bus.unwrap_or(def.bus),
            category: def.category,
            gain,
            pitch,
            looping: p.looping.unwrap_or(def.looping),
            delay_frames: (delay * self.sample_rate as f32) as u32,
            fade_in: p.fade_in,
            exterior: p.exterior.unwrap_or(spatial.is_some()),
            spatial,
            occlusion: p.occlusion,
        };
        self.send(Command::Play(start))?;
        self.live.insert(id);
        Ok(id)
    }

    /// Streams a long file (music, long ambience) from its decoder thread: the file is
    /// decoded a few seconds ahead of the mixer, never on the audio thread, and loops
    /// seamlessly when asked. `path` is a virtual path ([`SoundBank::resolve`]). The
    /// first half second is decoded here so the voice starts without a gap.
    pub fn play_stream(&mut self, path: &str, p: StreamParams) -> Result<VoiceId, AudioError> {
        let bytes = self
            .bank
            .read_file(path)
            .ok_or_else(|| AudioError::FileNotFound(path.to_string()))?;
        let source = stream::open_source(bytes, path)?;
        let mut st = stream::open(source, p.looping, p.ring_seconds);
        st.pump.prime(st.sample_rate as usize / 2);
        let id = VoiceId(self.next_id);
        let cmd = Command::PlayStream(StreamStart {
            id,
            ring: st.consumer,
            shared: st.shared.clone(),
            sample_rate: st.sample_rate,
            bus: p.bus,
            gain: p.volume.max(0.0),
            fade_in: p.fade_in,
        });
        self.send(cmd)?;
        self.next_id += 1;
        self.live.insert(id);
        self.streams.insert(
            id,
            StreamEntry {
                shared: st.shared,
                sample_rate: st.sample_rate,
            },
        );
        if matches!(self.backend, Backend::Offline) {
            let mut pump = st.pump;
            if pump.fill() {
                self.pumps.push(pump);
            }
        } else {
            stream::spawn(st.pump);
        }
        Ok(id)
    }

    /// The offline backend: fills every stream's ring as far as it goes now, on this
    /// thread. Call it before rendering the mixer, so the streams (music, long sounds) are
    /// as far ahead as the mix needs and the mix is the same every run. Nothing to do for
    /// the other backends (their streams decode on threads).
    pub fn pump_streams(&mut self) {
        self.pumps.retain_mut(stream::Pump::fill);
    }

    /// Progress of a streamed voice; `None` for other or finished voices.
    pub fn stream_info(&self, id: VoiceId) -> Option<StreamInfo> {
        let e = self.streams.get(&id)?;
        let rate = e.sample_rate.max(1) as f64;
        Some(StreamInfo {
            queued_seconds: (e
                .shared
                .pushed_frames
                .load(Ordering::Acquire)
                .saturating_sub(e.shared.consumed_frames.load(Ordering::Acquire))
                as f64
                / rate) as f32,
            decoder_ended: e.shared.ended.load(Ordering::Acquire),
            underruns: e.shared.underruns.load(Ordering::Relaxed),
            played_seconds: e.shared.consumed_frames.load(Ordering::Relaxed) as f64 / rate,
        })
    }

    /// Stops a voice with a fade-out (seconds).
    pub fn stop(&mut self, id: VoiceId, fade: f32) {
        self.send_quiet(Command::Stop { id, fade });
    }

    /// Ramps a voice's volume (multiplier relative to full scale, not to the table value).
    pub fn set_volume(&mut self, id: VoiceId, gain: f32, ramp: f32) {
        self.send_quiet(Command::SetGain { id, gain, ramp });
    }

    /// Ramps a voice's pitch (playback-rate factor), e.g. engine revs by telegraph.
    pub fn set_pitch(&mut self, id: VoiceId, pitch: f32, ramp: f32) {
        self.send_quiet(Command::SetPitch { id, pitch, ramp });
    }

    /// Moves a 3D voice.
    pub fn set_position(&mut self, id: VoiceId, position: Vec3, velocity: Vec3) {
        self.send_quiet(Command::SetPosition {
            id,
            position,
            velocity,
        });
    }

    /// Sets a voice's occlusion 0..1.
    pub fn set_occlusion(&mut self, id: VoiceId, amount: f32) {
        self.send_quiet(Command::SetOcclusion { id, amount });
    }

    /// Moves the listener (camera).
    pub fn set_listener(&mut self, listener: Listener) {
        self.send_quiet(Command::SetListener(listener));
    }

    /// Sets the environment (inside hull / under water low-pass, speed of sound).
    pub fn set_environment(&mut self, env: Environment) {
        self.send_quiet(Command::SetEnvironment(env));
    }

    /// Ramps a bus volume (linear gain).
    pub fn set_bus_volume(&mut self, bus: Bus, gain: f32, ramp: f32) {
        self.send_quiet(Command::SetBusGain { bus, gain, ramp });
    }

    /// Ramps the master volume.
    pub fn set_master_volume(&mut self, gain: f32, ramp: f32) {
        self.send_quiet(Command::SetMasterGain { gain, ramp });
    }

    /// Ramps a table channel's volume level 0..1: it multiplies the level of the channel's
    /// voices before the decibel conversion (`bank::level_factor_gain`).
    pub fn set_category_level(&mut self, category: Category, level: f32, ramp: f32) {
        self.send_quiet(Command::SetCategoryLevel {
            category,
            level,
            ramp,
        });
    }

    /// Ramps the master channel's volume level 0..1 (multiplies every channel's level).
    pub fn set_master_level(&mut self, level: f32, ramp: f32) {
        self.send_quiet(Command::SetMasterLevel { level, ramp });
    }

    /// Stops all voices, or those of one bus, with a fade.
    pub fn stop_all(&mut self, bus: Option<Bus>, fade: f32) {
        self.send_quiet(Command::StopAll { bus, fade });
    }

    fn send_quiet(&mut self, cmd: Command) {
        if self.send(cmd).is_err() {
            tracing::warn!("audio command queue full; command dropped");
        }
    }

    /// True while a voice has not reported its end.
    pub fn is_playing(&self, id: VoiceId) -> bool {
        self.live.contains(&id)
    }

    /// Number of voices not yet reported finished.
    pub fn live_voices(&self) -> usize {
        self.live.len()
    }

    /// Call once per frame: advances the null backend by `dt` seconds and collects voice
    /// ends (see [`Audio::finished`]); releases finished buffers off the audio thread.
    pub fn update(&mut self, dt: f32) {
        if let Backend::Null {
            mixer,
            scratch,
            carry,
        } = &mut self.backend
        {
            let exact = dt.max(0.0) as f64 * self.sample_rate as f64 + *carry;
            let mut frames = exact.floor() as usize;
            *carry = exact - frames as f64;
            while frames > 0 {
                let n = frames.min(scratch.len() / 2);
                mixer.render(&mut scratch[..2 * n], 2);
                frames -= n;
            }
        }
        self.finished.clear();
        while let Ok(ev) = self.link.events.pop() {
            let id = match ev {
                Event::Finished { id, buffer } => {
                    drop(buffer);
                    id
                }
                Event::StreamFinished { id, ring } => {
                    drop(ring);
                    self.streams.remove(&id);
                    id
                }
            };
            self.live.remove(&id);
            self.finished.push(id);
        }
    }

    /// Voices that ended since the previous [`Audio::update`].
    pub fn finished(&self) -> &[VoiceId] {
        &self.finished
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        for e in self.streams.values() {
            e.shared.stop.store(true, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bank::{MemoryFiles, SOUND_DIR, SoundFiles, level_gain};
    use crate::pcm::encode_wav;
    use opensh_formats::sdl::{SoundRecord, SoundTable};

    /// A record at volume 90 with a wide volume variation: every play is heard at the
    /// record's own level, the variation never applies.
    #[test]
    fn every_play_is_heard_at_the_tables_level() {
        let mut files = MemoryFiles::default();
        let flat = PcmBuffer {
            sample_rate: 8000,
            channels: 1,
            samples: vec![16384; 100],
        };
        files.insert("data/Sound/flat.wav", encode_wav(&flat));
        let table = SoundTable::from_records(vec![SoundRecord {
            name: "Flat".into(),
            wave_name: "flat.wav".into(),
            category: 4,
            volume: 90.0,
            volume_var: 50.0,
            ..SoundRecord::default()
        }]);
        let files: Arc<dyn SoundFiles> = Arc::new(files);
        let listing = files.list(SOUND_DIR);
        let bank = Arc::new(SoundBank::with_table(table, files, listing));
        let settings = MixerSettings {
            sample_rate: 8000,
            max_voices: 4,
            queue_capacity: 64,
        };
        let (mut audio, mut mixer) = Audio::offline(bank, settings);
        let mut peaks = Vec::new();
        for seed in 0..8 {
            audio.set_seed(seed);
            audio.play("Flat", PlayParams::default()).expect("plays");
            let mut out = vec![0.0f32; 2 * 200];
            mixer.render(&mut out, 2);
            peaks.push(out[20]);
        }
        // Mono at the centre: the level's gain on each side at −3 dB.
        let want = 0.5 * level_gain(0.9) * std::f32::consts::FRAC_1_SQRT_2;
        assert!(peaks.iter().all(|p| (p - want).abs() < 1e-4), "{peaks:?}");
    }

    /// A record at pitch 1 with `PitchVar` 0.2: every play's pitch is uniform in
    /// [0.8, 1.2), both sides drawn.
    #[test]
    fn the_pitch_varies_uniformly_by_the_tables_variation() {
        let mut files = MemoryFiles::default();
        let tone = PcmBuffer {
            sample_rate: 8000,
            channels: 1,
            samples: vec![1000; 8000],
        };
        files.insert("data/Sound/tone.wav", encode_wav(&tone));
        let table = SoundTable::from_records(vec![SoundRecord {
            name: "Tone".into(),
            wave_name: "tone.wav".into(),
            pitch_var: 0.2,
            looping: true,
            ..SoundRecord::default()
        }]);
        let files: Arc<dyn SoundFiles> = Arc::new(files);
        let listing = files.list(SOUND_DIR);
        let bank = Arc::new(SoundBank::with_table(table, files, listing));
        let settings = MixerSettings {
            sample_rate: 8000,
            max_voices: 512,
            queue_capacity: 512,
        };
        let (mut audio, mut mixer) = Audio::offline(bank, settings);
        audio.set_seed(7);
        let ids: Vec<VoiceId> = (0..400)
            .map(|_| audio.play("Tone", PlayParams::default()).expect("plays"))
            .collect();
        let mut out = vec![0.0f32; 2 * 16];
        mixer.render(&mut out, 2);
        let pitches: Vec<f32> = ids.iter().filter_map(|v| mixer.voice_pitch(*v)).collect();
        assert_eq!(pitches.len(), 400);
        assert!(
            pitches.iter().all(|p| (0.8..1.2).contains(p)),
            "{pitches:?}"
        );
        let low = pitches.iter().filter(|p| **p < 1.0).count();
        assert!((150..250).contains(&low), "{low} of 400 below 1");
        let (lo, hi) = pitches
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
        assert!(lo < 0.82 && hi > 1.18, "{lo}..{hi}");
    }

    /// The table's radii can be overridden per play.
    #[test]
    fn a_play_can_set_its_own_radii() {
        let mut files = MemoryFiles::default();
        let flat = PcmBuffer {
            sample_rate: 8000,
            channels: 1,
            samples: vec![16384; 4000],
        };
        files.insert("data/Sound/flat.wav", encode_wav(&flat));
        let table = SoundTable::from_records(vec![SoundRecord {
            name: "Far".into(),
            wave_name: "flat.wav".into(),
            is_3d: true,
            looping: true,
            min_radius: 10.0,
            max_radius: 100.0,
            ..SoundRecord::default()
        }]);
        let files: Arc<dyn SoundFiles> = Arc::new(files);
        let listing = files.list(SOUND_DIR);
        let bank = Arc::new(SoundBank::with_table(table, files, listing));
        let settings = MixerSettings {
            sample_rate: 8000,
            max_voices: 4,
            queue_capacity: 64,
        };
        let (mut audio, mut mixer) = Audio::offline(bank, settings);
        let at = Vec3::new(0.0, 0.0, -200.0);
        audio.play("Far", PlayParams::at(at)).expect("plays");
        let mut out = vec![0.0f32; 2 * 512];
        mixer.render(&mut out, 2);
        assert!(
            out.iter().all(|s| *s == 0.0),
            "200 m is beyond the table's 100 m"
        );
        audio
            .play(
                "Far",
                PlayParams {
                    radii: Some((40.0, 400.0)),
                    ..PlayParams::at(at)
                },
            )
            .expect("plays");
        mixer.render(&mut out, 2);
        // 40 / 200 of the level's gain, centred (−3 dB a side).
        let want = 0.5 * 0.2 * std::f32::consts::FRAC_1_SQRT_2;
        assert!((out[2 * 300] - want).abs() < 1e-3, "{}", out[600]);
    }
}
