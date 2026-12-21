//! The real-time mixer (the audio thread is never blocked by the others).
//!
//! The [`Mixer`] lives on the audio thread (inside the device callback, or driven by the
//! null/offline backends). It receives [`Command`]s through a lock-free single-producer
//! ring from the game thread and reports [`Event`]s back through another. It never
//! allocates, frees, locks or does I/O while rendering: voices live in a fixed array
//! allocated up front, sample buffers arrive as `Arc`s and are handed back to the game thread
//! in [`Event::Finished`] so that the last reference is never dropped here.
//!
//! Rendering is deterministic: the same commands at the same render positions give
//! bit-identical output (no randomness, no clock).

use std::sync::Arc;

use glam::Vec3;

use crate::bank::{Bus, Category};
use crate::pcm::PcmBuffer;
use crate::spatial::{self, Listener};
use crate::stream::StreamShared;
use std::sync::atomic::Ordering;

/// Frames mixed per inner block; gains and pitch are updated (and ramped linearly) per block.
pub const BLOCK_FRAMES: usize = 256;

/// Identity of a playing voice, assigned by the game side; never reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VoiceId(pub u64);

/// Mixer construction settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MixerSettings {
    /// Output sample rate.
    pub sample_rate: u32,
    /// Voices mixed at once; when full, the quietest voice gives way to a louder new one.
    pub max_voices: usize,
    /// Capacity of the command and event rings.
    pub queue_capacity: usize,
}

impl Default for MixerSettings {
    fn default() -> Self {
        MixerSettings {
            sample_rate: 48_000,
            max_voices: 96,
            queue_capacity: 1024,
        }
    }
}

/// Spatial state of a 3D voice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spatial {
    /// Source position, metres (same frame as the listener).
    pub position: Vec3,
    /// Source velocity, m/s.
    pub velocity: Vec3,
    /// Attenuation start, metres.
    pub min_radius: f32,
    /// Inaudible beyond, metres.
    pub max_radius: f32,
    /// Doppler strength (0 = off).
    pub doppler: f32,
}

/// Global acoustic environment of the listener.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Environment {
    /// Low-pass cut-off applied to exterior voices (Hz); [`spatial::LOWPASS_OFF_HZ`] = off.
    /// Use a low value (≈ 600-1500 Hz) when the listener is inside the hull or under water.
    pub exterior_cutoff_hz: f32,
    /// Extra gain on exterior voices (e.g. 0.5 inside the hull).
    pub exterior_gain: f32,
    /// Speed of sound for Doppler, m/s.
    pub speed_of_sound: f32,
    /// Distance roll-off factor of 3D voices ([`spatial::distance_gain`]):
    /// [`spatial::ROLLOFF_AIR`], or [`spatial::ROLLOFF_WATER`] for a listener under water.
    pub rolloff: f32,
}

impl Default for Environment {
    fn default() -> Self {
        Environment {
            exterior_cutoff_hz: spatial::LOWPASS_OFF_HZ,
            exterior_gain: 1.0,
            speed_of_sound: spatial::SPEED_OF_SOUND_AIR,
            rolloff: spatial::ROLLOFF_AIR,
        }
    }
}

/// Everything needed to start a voice (resolved on the game thread).
#[derive(Debug, Clone)]
pub struct VoiceStart {
    /// The voice's id.
    pub id: VoiceId,
    /// Samples.
    pub buffer: Arc<PcmBuffer>,
    /// Bus.
    pub bus: Bus,
    /// The table's channel ([`Category`]; its level multiplies the voice's).
    pub category: Category,
    /// Linear gain.
    pub gain: f32,
    /// Playback-rate factor.
    pub pitch: f32,
    /// Loop until stopped.
    pub looping: bool,
    /// Frames of silence before the start.
    pub delay_frames: u32,
    /// Fade-in time, seconds (0 = start at full gain).
    pub fade_in: f32,
    /// Positional parameters, `None` for a plain (2D) sound.
    pub spatial: Option<Spatial>,
    /// Affected by the environment low-pass (sounds outside the hull).
    pub exterior: bool,
    /// Occlusion 0..1.
    pub occlusion: f32,
}

/// Everything needed to start a streamed voice ([`crate::stream`]).
#[derive(Debug)]
pub struct StreamStart {
    /// The voice's id.
    pub id: VoiceId,
    /// Ring of stereo `i16` samples filled by the decoder thread.
    pub ring: rtrb::Consumer<i16>,
    /// Counters shared with the decoder and the game side.
    pub shared: Arc<StreamShared>,
    /// Sample rate of the ring's audio.
    pub sample_rate: u32,
    /// Bus.
    pub bus: Bus,
    /// Linear gain.
    pub gain: f32,
    /// Fade-in time, seconds.
    pub fade_in: f32,
}

/// Game thread → audio thread.
#[derive(Debug)]
pub enum Command {
    /// Starts a voice.
    Play(VoiceStart),
    /// Starts a streamed voice (music, long ambience): 2D, stereo, no pitch.
    PlayStream(StreamStart),
    /// Stops a voice after a fade (seconds; 0 = at once, still click-free over one block).
    Stop {
        /// Voice.
        id: VoiceId,
        /// Fade-out time.
        fade: f32,
    },
    /// Ramps a voice's gain.
    SetGain {
        /// Voice.
        id: VoiceId,
        /// New linear gain.
        gain: f32,
        /// Ramp time, seconds.
        ramp: f32,
    },
    /// Ramps a voice's pitch.
    SetPitch {
        /// Voice.
        id: VoiceId,
        /// New playback-rate factor.
        pitch: f32,
        /// Ramp time, seconds.
        ramp: f32,
    },
    /// Moves a 3D voice.
    SetPosition {
        /// Voice.
        id: VoiceId,
        /// Position, metres.
        position: Vec3,
        /// Velocity, m/s.
        velocity: Vec3,
    },
    /// Sets a voice's occlusion 0..1.
    SetOcclusion {
        /// Voice.
        id: VoiceId,
        /// Amount.
        amount: f32,
    },
    /// Moves the listener.
    SetListener(Listener),
    /// Sets the environment.
    SetEnvironment(Environment),
    /// Ramps a bus volume (linear gain).
    SetBusGain {
        /// Bus.
        bus: Bus,
        /// Gain.
        gain: f32,
        /// Ramp time, seconds.
        ramp: f32,
    },
    /// Ramps the master volume.
    SetMasterGain {
        /// Gain.
        gain: f32,
        /// Ramp time, seconds.
        ramp: f32,
    },
    /// Ramps a table channel's volume level 0..1 (it multiplies the level of every voice on
    /// the channel before the decibel conversion, `bank::level_factor_gain`).
    SetCategoryLevel {
        /// Channel.
        category: Category,
        /// Level factor 0..1.
        level: f32,
        /// Ramp time, seconds.
        ramp: f32,
    },
    /// Ramps the master channel's volume level 0..1 (multiplies every channel's).
    SetMasterLevel {
        /// Level factor 0..1.
        level: f32,
        /// Ramp time, seconds.
        ramp: f32,
    },
    /// Stops every voice (optionally only one bus) with a fade.
    StopAll {
        /// Only this bus, or all.
        bus: Option<Bus>,
        /// Fade-out time.
        fade: f32,
    },
}

/// Audio thread → game thread.
#[derive(Debug)]
pub enum Event {
    /// A voice ended (played out, stopped or replaced). Carries its buffer so the last
    /// reference is released off the audio thread.
    Finished {
        /// Voice.
        id: VoiceId,
        /// Its samples.
        buffer: Arc<PcmBuffer>,
    },
    /// A streamed voice ended; carries its ring so it is freed off the audio thread.
    StreamFinished {
        /// Voice.
        id: VoiceId,
        /// The ring's consumer end.
        ring: rtrb::Consumer<i16>,
    },
}

/// A value moving linearly towards a target over a number of frames.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ramp {
    value: f32,
    target: f32,
    step: f32,
}

impl Ramp {
    fn new(value: f32) -> Ramp {
        Ramp {
            value,
            target: value,
            step: 0.0,
        }
    }

    fn set(&mut self, target: f32, frames: f32) {
        self.target = target;
        if frames <= 1.0 {
            self.value = target;
            self.step = 0.0;
        } else {
            self.step = (target - self.value) / frames;
        }
    }

    /// Advances by `frames` and returns the new value.
    fn advance(&mut self, frames: usize) -> f32 {
        if self.step != 0.0 {
            self.value += self.step * frames as f32;
            if (self.step > 0.0 && self.value >= self.target)
                || (self.step < 0.0 && self.value <= self.target)
            {
                self.value = self.target;
                self.step = 0.0;
            }
        }
        self.value
    }

    fn done(&self) -> bool {
        self.step == 0.0
    }
}

#[derive(Debug)]
struct Voice {
    id: VoiceId,
    buffer: Arc<PcmBuffer>,
    bus: usize,
    /// Read position in source frames.
    pos: f64,
    /// Source rate / output rate.
    base_rate: f64,
    gain: Ramp,
    pitch: Ramp,
    /// Fade envelope (fade-in, stop fade).
    fade: Ramp,
    looping: bool,
    delay: u32,
    stopping: bool,
    spatial: Option<Spatial>,
    exterior: bool,
    occlusion: f32,
    /// Index of its table channel ([`Category`]).
    category: usize,
    /// Stereo gains at the end of the previous block (for smooth interpolation).
    last: [f32; 2],
    /// Low-pass state per output channel.
    lp: [f32; 2],
    /// First block not yet rendered (no gain history).
    fresh: bool,
    /// The gain it was heard at in the last block (the louder side, with its fade; 0
    /// beyond its range): the quietest voice is stolen first.
    heard: f32,
}

impl Voice {
    /// A bed: a loop on the ambience bus that is not placed in the scene (the sea, the
    /// interior, the wind, the hydrophone's background). The voice limit never takes one.
    fn is_bed(&self) -> bool {
        self.bus == Bus::Ambience as usize && self.spatial.is_none() && self.looping
    }
}

/// A voice fed from a decoder ring instead of a buffer: linear resampling from the ring's
/// rate, gain and fade ramps, bus; no 3D, no filter.
#[derive(Debug)]
struct StreamVoice {
    id: VoiceId,
    ring: rtrb::Consumer<i16>,
    shared: Arc<StreamShared>,
    bus: usize,
    /// Index of its table channel ([`Category::of_bus`]).
    category: usize,
    /// Source rate / output rate.
    rate: f64,
    /// Fraction between `cur` and `next`; at least 1 means a frame must be pulled.
    frac: f64,
    cur: [f32; 2],
    next: [f32; 2],
    /// Frames pulled so far, capped at 2 (needs two to interpolate).
    have: u8,
    gain: Ramp,
    fade: Ramp,
    stopping: bool,
    /// Combined gain at the end of the previous block.
    last: f32,
    fresh: bool,
}

/// Streams that can play at once.
pub const MAX_STREAMS: usize = 8;

/// Output-side state of the mixer and its voices.
#[derive(Debug)]
pub struct Mixer {
    sample_rate: u32,
    voices: Vec<Voice>,
    streams: Vec<StreamVoice>,
    max_voices: usize,
    commands: rtrb::Consumer<Command>,
    events: rtrb::Producer<Event>,
    /// Buffers whose `Finished` event did not fit in the ring; retried each render.
    pending: Vec<Event>,
    listener: Listener,
    env: Environment,
    buses: [Ramp; Bus::COUNT],
    master: Ramp,
    /// The table channels' level factors.
    categories: [Ramp; Category::COUNT],
    /// The master channel's level factor.
    master_level: Ramp,
    acc: Vec<f32>,
    frames_rendered: u64,
}

/// Game-side ends of the mixer's rings.
#[derive(Debug)]
pub struct MixerLink {
    /// Commands to the mixer.
    pub commands: rtrb::Producer<Command>,
    /// Events from the mixer.
    pub events: rtrb::Consumer<Event>,
}

impl Mixer {
    /// Creates a mixer and the game-side link to it.
    pub fn new(settings: MixerSettings) -> (Mixer, MixerLink) {
        let cap = settings.queue_capacity.max(16);
        let (cmd_tx, cmd_rx) = rtrb::RingBuffer::new(cap);
        let (ev_tx, ev_rx) = rtrb::RingBuffer::new(cap);
        let max_voices = settings.max_voices.max(1);
        let mixer = Mixer {
            sample_rate: settings.sample_rate.max(1),
            voices: Vec::with_capacity(max_voices),
            streams: Vec::with_capacity(MAX_STREAMS),
            max_voices,
            commands: cmd_rx,
            events: ev_tx,
            pending: Vec::with_capacity(max_voices * 2),
            listener: Listener::default(),
            env: Environment::default(),
            buses: [Ramp::new(1.0); Bus::COUNT],
            master: Ramp::new(1.0),
            categories: [Ramp::new(1.0); Category::COUNT],
            master_level: Ramp::new(1.0),
            acc: vec![0.0; BLOCK_FRAMES * 2],
            frames_rendered: 0,
        };
        (
            mixer,
            MixerLink {
                commands: cmd_tx,
                events: ev_rx,
            },
        )
    }

    /// Output sample rate.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Voices currently active (including delayed and fading ones).
    pub fn active_voices(&self) -> usize {
        self.voices.len()
    }

    /// Streamed voices currently active.
    pub fn active_streams(&self) -> usize {
        self.streams.len()
    }

    /// Frames rendered since creation.
    pub fn frames_rendered(&self) -> u64 {
        self.frames_rendered
    }

    /// A voice's playback-rate factor now on its recorded pitch: the pitch (ramping) times
    /// the Doppler shift, without the resampling between the file's and the output's rate;
    /// `None` for an unknown or finished voice. A diagnostic for tests and traces.
    pub fn voice_pitch(&self, id: VoiceId) -> Option<f32> {
        let v = self.voices.iter().find(|v| v.id == id)?;
        let doppler = v.spatial.as_ref().map_or(1.0, |s| {
            spatial::doppler(
                &self.listener,
                s.position,
                s.velocity,
                s.doppler,
                self.env.speed_of_sound,
            )
        });
        Some(v.pitch.value * doppler)
    }

    /// Renders interleaved `f32` output with `channels` channels (1 = mono down-mix, 2 =
    /// stereo, more = stereo in the first two, silence in the rest). Applies pending
    /// commands first. Real-time safe.
    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        let channels = channels.max(1);
        self.flush_events();
        while let Ok(cmd) = self.commands.pop() {
            self.apply(cmd);
        }
        for chunk in out.chunks_mut(BLOCK_FRAMES * channels) {
            let frames = chunk.len() / channels;
            self.mix_block(frames);
            for (f, frame) in chunk.chunks_exact_mut(channels).enumerate() {
                let l = self.acc[2 * f].clamp(-1.0, 1.0);
                let r = self.acc[2 * f + 1].clamp(-1.0, 1.0);
                match frame {
                    [m] => *m = 0.5 * (l + r),
                    [a, b, rest @ ..] => {
                        *a = l;
                        *b = r;
                        rest.fill(0.0);
                    }
                    [] => {}
                }
            }
            // A trailing partial frame (out.len() not a multiple of channels) stays silent.
            let whole = frames * channels;
            chunk[whole..].fill(0.0);
            self.frames_rendered += frames as u64;
        }
    }

    fn seconds_to_frames(&self, s: f32) -> f32 {
        s.max(0.0) * self.sample_rate as f32
    }
}

mod commands;
mod render;
#[cfg(test)]
mod tests;
