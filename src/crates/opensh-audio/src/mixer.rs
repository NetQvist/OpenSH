//! The real-time mixer (ADR 0010: the audio thread is never blocked by the others).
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

use crate::bank::Bus;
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
    /// Voices mixed at once; the quietest lower-priority voice is replaced when full.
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
}

impl Default for Environment {
    fn default() -> Self {
        Environment {
            exterior_cutoff_hz: spatial::LOWPASS_OFF_HZ,
            exterior_gain: 1.0,
            speed_of_sound: spatial::SPEED_OF_SOUND_AIR,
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
    /// Priority for voice stealing (larger = more important).
    pub priority: u32,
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
    priority: u32,
    /// Stereo gains at the end of the previous block (for smooth interpolation).
    last: [f32; 2],
    /// Low-pass state per output channel.
    lp: [f32; 2],
    /// First block not yet rendered (no gain history).
    fresh: bool,
    /// Loudness estimate of the last block (for stealing).
    loudness: f32,
}

/// A voice fed from a decoder ring instead of a buffer: linear resampling from the ring's
/// rate, gain and fade ramps, bus; no 3D, no filter.
#[derive(Debug)]
struct StreamVoice {
    id: VoiceId,
    ring: rtrb::Consumer<i16>,
    shared: Arc<StreamShared>,
    bus: usize,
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

    fn apply(&mut self, cmd: Command) {
        match cmd {
            Command::Play(start) => self.start(start),
            Command::PlayStream(start) => self.start_stream(start),
            Command::Stop { id, fade } => {
                let frames = self.seconds_to_frames(fade);
                if let Some(v) = self.voice_mut(id) {
                    v.stopping = true;
                    v.fade.set(0.0, frames.max(BLOCK_FRAMES as f32));
                } else if let Some(s) = self.streams.iter_mut().find(|s| s.id == id) {
                    s.stopping = true;
                    s.fade.set(0.0, frames.max(BLOCK_FRAMES as f32));
                }
            }
            Command::SetGain { id, gain, ramp } => {
                let frames = self.seconds_to_frames(ramp);
                if let Some(v) = self.voice_mut(id) {
                    v.gain.set(gain.max(0.0), frames);
                } else if let Some(s) = self.streams.iter_mut().find(|s| s.id == id) {
                    s.gain.set(gain.max(0.0), frames);
                }
            }
            Command::SetPitch { id, pitch, ramp } => {
                let frames = self.seconds_to_frames(ramp);
                if let Some(v) = self.voice_mut(id) {
                    v.pitch.set(pitch.clamp(0.05, 8.0), frames);
                }
            }
            Command::SetPosition {
                id,
                position,
                velocity,
            } => {
                if let Some(v) = self.voice_mut(id)
                    && let Some(s) = v.spatial.as_mut()
                {
                    s.position = position;
                    s.velocity = velocity;
                }
            }
            Command::SetOcclusion { id, amount } => {
                if let Some(v) = self.voice_mut(id) {
                    v.occlusion = amount.clamp(0.0, 1.0);
                }
            }
            Command::SetListener(l) => self.listener = l,
            Command::SetEnvironment(e) => self.env = e,
            Command::SetBusGain { bus, gain, ramp } => {
                let frames = self.seconds_to_frames(ramp);
                self.buses[bus as usize].set(gain.max(0.0), frames);
            }
            Command::SetMasterGain { gain, ramp } => {
                let frames = self.seconds_to_frames(ramp);
                self.master.set(gain.max(0.0), frames);
            }
            Command::StopAll { bus, fade } => {
                let frames = self.seconds_to_frames(fade).max(BLOCK_FRAMES as f32);
                for v in &mut self.voices {
                    if bus.is_none_or(|b| b as usize == v.bus) {
                        v.stopping = true;
                        v.fade.set(0.0, frames);
                    }
                }
                for s in &mut self.streams {
                    if bus.is_none_or(|b| b as usize == s.bus) {
                        s.stopping = true;
                        s.fade.set(0.0, frames);
                    }
                }
            }
        }
    }

    fn voice_mut(&mut self, id: VoiceId) -> Option<&mut Voice> {
        self.voices.iter_mut().find(|v| v.id == id)
    }

    fn start(&mut self, s: VoiceStart) {
        if s.buffer.frames() == 0 {
            self.retire(s.id, s.buffer);
            return;
        }
        if self.voices.len() >= self.max_voices {
            // Replace the least important, quietest voice if the new one is not less
            // important than it.
            let victim = self
                .voices
                .iter()
                .enumerate()
                .min_by(|a, b| {
                    (a.1.priority, a.1.loudness)
                        .partial_cmp(&(b.1.priority, b.1.loudness))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(i, v)| (i, v.priority));
            match victim {
                Some((i, p)) if p <= s.priority => {
                    let old = self.voices.swap_remove(i);
                    self.retire(old.id, old.buffer);
                }
                _ => {
                    self.retire(s.id, s.buffer);
                    return;
                }
            }
        }
        let fade_frames = self.seconds_to_frames(s.fade_in);
        let mut fade = Ramp::new(if fade_frames > 1.0 { 0.0 } else { 1.0 });
        fade.set(1.0, fade_frames);
        let base_rate = s.buffer.sample_rate as f64 / self.sample_rate as f64;
        self.voices.push(Voice {
            id: s.id,
            buffer: s.buffer,
            bus: s.bus as usize,
            pos: 0.0,
            base_rate,
            gain: Ramp::new(s.gain.max(0.0)),
            pitch: Ramp::new(s.pitch.clamp(0.05, 8.0)),
            fade,
            looping: s.looping,
            delay: s.delay_frames,
            stopping: false,
            spatial: s.spatial,
            exterior: s.exterior,
            occlusion: s.occlusion.clamp(0.0, 1.0),
            priority: s.priority,
            last: [0.0; 2],
            lp: [0.0; 2],
            fresh: true,
            loudness: s.gain,
        });
    }

    fn start_stream(&mut self, s: StreamStart) {
        if self.streams.len() >= MAX_STREAMS {
            s.shared.ended.store(true, Ordering::Release);
            self.retire_event(Event::StreamFinished {
                id: s.id,
                ring: s.ring,
            });
            return;
        }
        let fade_frames = self.seconds_to_frames(s.fade_in);
        let mut fade = Ramp::new(if fade_frames > 1.0 { 0.0 } else { 1.0 });
        fade.set(1.0, fade_frames);
        self.streams.push(StreamVoice {
            id: s.id,
            ring: s.ring,
            shared: s.shared,
            bus: s.bus as usize,
            rate: s.sample_rate as f64 / self.sample_rate as f64,
            frac: 2.0,
            cur: [0.0; 2],
            next: [0.0; 2],
            have: 0,
            gain: Ramp::new(s.gain.max(0.0)),
            fade,
            stopping: false,
            last: 0.0,
            fresh: true,
        });
    }

    fn retire(&mut self, id: VoiceId, buffer: Arc<PcmBuffer>) {
        self.retire_event(Event::Finished { id, buffer });
    }

    fn retire_event(&mut self, ev: Event) {
        if let Err(rtrb::PushError::Full(ev)) = self.events.push(ev) {
            if self.pending.len() < self.pending.capacity() {
                self.pending.push(ev);
            } else {
                // Practically unreachable (the game never drains events): dropping here may
                // free the buffer on this thread, which is still correct, only not ideal.
                tracing::warn!("audio event ring and backlog full");
            }
        }
    }

    fn flush_events(&mut self) {
        while let Some(ev) = self.pending.pop() {
            if let Err(rtrb::PushError::Full(ev)) = self.events.push(ev) {
                self.pending.push(ev);
                break;
            }
        }
    }

    /// Target `[left, right]` gains of a voice for the coming block, its playback rate and
    /// its low-pass coefficient.
    fn voice_params(&self, v: &Voice, gain: f32) -> ([f32; 2], f64, f32) {
        let bus = self.buses[v.bus].value;
        let mut g = gain * bus * spatial::occlusion_gain(v.occlusion);
        if v.exterior {
            g *= self.env.exterior_gain;
        }
        let mut rate = v.base_rate * v.pitch.value as f64;
        let gains = match &v.spatial {
            Some(s) => {
                let d = s.position.distance(self.listener.position);
                g *= spatial::distance_gain(d, s.min_radius, s.max_radius);
                rate *= spatial::doppler(
                    &self.listener,
                    s.position,
                    s.velocity,
                    s.doppler,
                    self.env.speed_of_sound,
                ) as f64;
                let [l, r] =
                    spatial::pan_gains(spatial::pan(&self.listener, s.position, s.min_radius));
                [g * l, g * r]
            }
            None if v.buffer.channels == 1 => {
                let c = std::f32::consts::FRAC_1_SQRT_2;
                [g * c, g * c]
            }
            None => [g, g],
        };
        let cutoff = spatial::cutoff(self.env.exterior_cutoff_hz, v.exterior, v.occlusion);
        let a = spatial::lowpass_coefficient(cutoff, self.sample_rate);
        (gains, rate, a)
    }

    fn mix_block(&mut self, frames: usize) {
        let acc = &mut self.acc[..frames * 2];
        acc.fill(0.0);
        for b in &mut self.buses {
            b.advance(frames);
        }
        let mut i = 0;
        while i < self.streams.len() {
            if self.mix_stream(i, frames) {
                let s = self.streams.swap_remove(i);
                s.shared.ended.store(true, Ordering::Release);
                self.retire_event(Event::StreamFinished {
                    id: s.id,
                    ring: s.ring,
                });
            } else {
                i += 1;
            }
        }
        let master_start = self.master.value;
        let master_end = self.master.advance(frames);

        let mut i = 0;
        while i < self.voices.len() {
            let finished = self.mix_voice(i, frames);
            if finished {
                let v = self.voices.swap_remove(i);
                self.retire(v.id, v.buffer);
            } else {
                i += 1;
            }
        }

        let acc = &mut self.acc[..frames * 2];
        let step = (master_end - master_start) / frames.max(1) as f32;
        for (f, pair) in acc.chunks_exact_mut(2).enumerate() {
            let m = master_start + step * (f + 1) as f32;
            pair[0] *= m;
            pair[1] *= m;
        }
    }

    /// Mixes stream `i` into the accumulator; returns true when it has ended. Never decodes:
    /// an empty ring yields silence (counted as an underrun) until the decoder catches up.
    fn mix_stream(&mut self, i: usize, frames: usize) -> bool {
        let bus = self.buses[self.streams[i].bus].value;
        let s = &mut self.streams[i];
        let gain = s.gain.advance(frames);
        let f0 = s.fade.value;
        let f1 = s.fade.advance(frames);
        let target = gain * bus * f1;
        let from = if s.fresh { gain * bus * f0 } else { s.last };
        s.fresh = false;
        let inv = 1.0 / frames.max(1) as f32;
        let mut finished = false;
        let mut starved = false;
        for k in 0..frames {
            while s.frac >= 1.0 {
                // The decoder pushes whole stereo frames, so a left sample implies its
                // right. It sets `ended` after its last push: with `ended` read first, a
                // pop that still finds nothing means the stream is over.
                let mut left = s.ring.pop().ok();
                if left.is_none() && s.shared.ended.load(Ordering::Acquire) {
                    left = s.ring.pop().ok();
                    finished = left.is_none();
                }
                let Some(l) = left else { break };
                let r = s.ring.pop().unwrap_or(0);
                s.cur = s.next;
                s.next = [l as f32 * (1.0 / 32768.0), r as f32 * (1.0 / 32768.0)];
                s.frac -= 1.0;
                s.have = (s.have + 1).min(2);
                s.shared.consumed_frames.fetch_add(1, Ordering::Release);
            }
            if finished {
                break;
            }
            if s.frac >= 1.0 {
                // No data yet (not counted before playback began).
                starved = s.have == 2;
                break;
            }
            let t = (k + 1) as f32 * inv;
            let g = from + (target - from) * t;
            let fr = s.frac as f32;
            self.acc[2 * k] += (s.cur[0] + (s.next[0] - s.cur[0]) * fr) * g;
            self.acc[2 * k + 1] += (s.cur[1] + (s.next[1] - s.cur[1]) * fr) * g;
            s.frac += s.rate;
        }
        if starved {
            s.shared.underruns.fetch_add(1, Ordering::Relaxed);
        }
        s.last = target;
        finished || (s.stopping && s.fade.done() && s.fade.value <= 0.0)
    }

    /// Mixes voice `i` into the accumulator; returns true when it has ended.
    fn mix_voice(&mut self, i: usize, frames: usize) -> bool {
        let mut start = 0;
        {
            let v = &mut self.voices[i];
            if v.delay as usize >= frames {
                v.delay -= frames as u32;
                // Stopped before it was heard: end at once.
                return v.stopping;
            }
            start = start.max(v.delay as usize);
            v.delay = 0;
        }
        let n = frames - start;
        let (gain, fade_start, fade_end) = {
            let v = &mut self.voices[i];
            let g = v.gain.advance(n);
            // The pitch ramps per block like the gain (`Command::SetPitch`).
            v.pitch.advance(n);
            let f0 = v.fade.value;
            let f1 = v.fade.advance(n);
            (g, f0, f1)
        };
        let (target, rate, a) = {
            let v = &self.voices[i];
            self.voice_params(v, gain)
        };
        let v = &mut self.voices[i];
        // Gains ramp from last block's to this block's target, times the fade envelope.
        let from = if v.fresh { target } else { v.last };
        v.fresh = false;
        let buf = &*v.buffer;
        let frames_src = buf.frames();
        let stereo = buf.channels == 2;
        let mono_mix = v.spatial.is_some();
        let inv_n = 1.0 / n.max(1) as f32;
        let mut ended = false;
        let mut peak = 0.0f32;
        for k in 0..n {
            let t = (k + 1) as f32 * inv_n;
            let fade = fade_start + (fade_end - fade_start) * t;
            let gl = (from[0] + (target[0] - from[0]) * t) * fade;
            let gr = (from[1] + (target[1] - from[1]) * t) * fade;

            let p = v.pos;
            let i0 = p as usize;
            let frac = (p - i0 as f64) as f32;
            let i1 = if i0 + 1 < frames_src {
                i0 + 1
            } else if v.looping {
                0
            } else {
                i0
            };
            let (mut l, mut r) = if stereo {
                let l = buf.get(i0, 0) + (buf.get(i1, 0) - buf.get(i0, 0)) * frac;
                let r = buf.get(i0, 1) + (buf.get(i1, 1) - buf.get(i0, 1)) * frac;
                if mono_mix {
                    let m = 0.5 * (l + r);
                    (m, m)
                } else {
                    (l, r)
                }
            } else {
                let s = buf.get(i0, 0) + (buf.get(i1, 0) - buf.get(i0, 0)) * frac;
                (s, s)
            };
            if a < 1.0 {
                v.lp[0] += a * (l - v.lp[0]);
                v.lp[1] += a * (r - v.lp[1]);
                l = v.lp[0];
                r = v.lp[1];
            }
            let ol = l * gl;
            let or = r * gr;
            peak = peak.max(ol.abs()).max(or.abs());
            let o = 2 * (start + k);
            self.acc[o] += ol;
            self.acc[o + 1] += or;

            v.pos += rate;
            if v.pos >= frames_src as f64 {
                if v.looping {
                    v.pos %= frames_src as f64;
                } else {
                    ended = true;
                    break;
                }
            }
        }
        v.last = target;
        v.loudness = peak;
        ended || (v.stopping && v.fade.done() && v.fade.value <= 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buffer(rate: u32, channels: u16, samples: Vec<i16>) -> Arc<PcmBuffer> {
        Arc::new(PcmBuffer {
            sample_rate: rate,
            channels,
            samples,
        })
    }

    fn start(id: u64, buf: Arc<PcmBuffer>) -> VoiceStart {
        VoiceStart {
            id: VoiceId(id),
            buffer: buf,
            bus: Bus::Effects,
            gain: 1.0,
            pitch: 1.0,
            looping: false,
            delay_frames: 0,
            fade_in: 0.0,
            spatial: None,
            exterior: false,
            occlusion: 0.0,
            priority: 128,
        }
    }

    fn settings() -> MixerSettings {
        MixerSettings {
            sample_rate: 8000,
            max_voices: 4,
            queue_capacity: 64,
        }
    }

    fn finished(link: &mut MixerLink) -> Vec<u64> {
        let mut v = Vec::new();
        while let Ok(Event::Finished { id, .. }) = link.events.pop() {
            v.push(id.0);
        }
        v
    }

    #[test]
    fn stereo_passthrough_and_end() {
        let (mut m, mut link) = Mixer::new(settings());
        let half = i16::MAX / 2;
        let b = buffer(8000, 2, [half, -half].repeat(100));
        link.commands.push(Command::Play(start(1, b))).unwrap();
        let mut out = vec![0.0; 2 * 300];
        m.render(&mut out, 2);
        // Same rate, unity gain: the input comes out unchanged, then silence.
        assert!((out[0] - 0.5).abs() < 1e-3 && (out[1] + 0.5).abs() < 1e-3);
        assert!((out[2 * 99] - 0.5).abs() < 1e-3);
        assert!(out[2 * 150..].iter().all(|&s| s == 0.0));
        assert_eq!(m.active_voices(), 0);
        assert_eq!(finished(&mut link), vec![1]);
    }

    #[test]
    fn mono_centre_and_gain_sum() {
        let (mut m, mut link) = Mixer::new(settings());
        let b = buffer(8000, 1, vec![16384; 400]);
        link.commands
            .push(Command::Play(start(1, b.clone())))
            .unwrap();
        let mut s2 = start(2, b);
        s2.gain = 0.5;
        link.commands.push(Command::Play(s2)).unwrap();
        let mut out = vec![0.0; 2 * 100];
        m.render(&mut out, 2);
        let expect = 0.5 * 1.5 * std::f32::consts::FRAC_1_SQRT_2;
        assert!((out[10] - expect).abs() < 1e-4, "{}", out[10]);
        assert_eq!(out[10], out[11]);
        // Mono output averages the pair.
        let mut mono = vec![0.0; 50];
        m.render(&mut mono, 1);
        assert!((mono[5] - expect).abs() < 1e-4);
    }

    #[test]
    fn looping_wraps_and_stop_fades() {
        let (mut m, mut link) = Mixer::new(settings());
        let b = buffer(8000, 1, (0..10).map(|i| i * 1000).collect());
        let mut s = start(7, b);
        s.looping = true;
        link.commands.push(Command::Play(s)).unwrap();
        let mut out = vec![0.0; 1000];
        m.render(&mut out, 1);
        // Period of 10 frames, still playing after 100 loops.
        for k in 0..20 {
            assert!((out[k] - out[k + 500]).abs() < 1e-6);
        }
        assert_eq!(m.active_voices(), 1);
        link.commands
            .push(Command::Stop {
                id: VoiceId(7),
                fade: 0.1,
            })
            .unwrap();
        let mut out = vec![0.0; 800];
        m.render(&mut out, 1);
        let early: f32 = out[..100].iter().map(|s| s.abs()).sum();
        let late: f32 = out[600..700].iter().map(|s| s.abs()).sum();
        assert!(late < early * 0.5, "fading: {early} -> {late}");
        m.render(&mut out, 1);
        assert_eq!(m.active_voices(), 0);
        assert_eq!(finished(&mut link), vec![7]);
    }

    #[test]
    fn resampling_rate_and_pitch() {
        // A 4000 Hz source played at 8000 Hz output lasts twice as many frames.
        let (mut m, mut link) = Mixer::new(settings());
        let b = buffer(4000, 1, vec![10000; 100]);
        link.commands
            .push(Command::Play(start(1, b.clone())))
            .unwrap();
        let mut out = vec![0.0; 400];
        m.render(&mut out, 1);
        let len = out.iter().position(|&s| s == 0.0).unwrap();
        assert_eq!(len, 200);
        let mut s = start(2, b);
        s.pitch = 2.0;
        link.commands.push(Command::Play(s)).unwrap();
        m.render(&mut out, 1);
        assert_eq!(out.iter().position(|&s| s == 0.0).unwrap(), 100);
    }

    #[test]
    fn set_pitch_ramps_the_playback_rate() {
        // 8000 Hz output, a 0.1 s ramp = 800 frames.
        let (mut m, mut link) = Mixer::new(settings());
        let b = buffer(8000, 1, vec![10000; 100]);
        let mut s = start(1, b);
        s.looping = true;
        s.pitch = 0.5;
        link.commands.push(Command::Play(s)).unwrap();
        let mut out = vec![0.0; 400];
        m.render(&mut out, 1);
        assert_eq!(m.voice_pitch(VoiceId(1)), Some(0.5));
        link.commands
            .push(Command::SetPitch {
                id: VoiceId(1),
                pitch: 1.0,
                ramp: 0.1,
            })
            .unwrap();
        m.render(&mut out, 1);
        let mid = m.voice_pitch(VoiceId(1)).unwrap();
        assert!(mid > 0.55 && mid < 0.95, "half way: {mid}");
        m.render(&mut out, 1);
        m.render(&mut out, 1);
        assert_eq!(m.voice_pitch(VoiceId(1)), Some(1.0));
        assert_eq!(m.voice_pitch(VoiceId(9)), None);
    }

    #[test]
    fn delay_and_voice_stealing() {
        let (mut m, mut link) = Mixer::new(settings());
        let b = buffer(8000, 1, vec![10000; 4000]);
        let mut s = start(1, b.clone());
        s.delay_frames = 300;
        link.commands.push(Command::Play(s)).unwrap();
        let mut out = vec![0.0; 400];
        m.render(&mut out, 1);
        assert_eq!(out.iter().position(|&s| s != 0.0), Some(300));
        // Fill up (4 voices), then a 5th low-priority voice is refused, a high one steals.
        for id in 2..=4 {
            link.commands
                .push(Command::Play(start(id, b.clone())))
                .unwrap();
        }
        let mut low = start(5, b.clone());
        low.priority = 1;
        link.commands.push(Command::Play(low)).unwrap();
        m.render(&mut out, 1);
        assert_eq!(m.active_voices(), 4);
        assert_eq!(finished(&mut link), vec![5]);
        let mut high = start(6, b);
        high.priority = 200;
        link.commands.push(Command::Play(high)).unwrap();
        m.render(&mut out, 1);
        assert_eq!(m.active_voices(), 4);
        assert_eq!(finished(&mut link).len(), 1);
    }

    #[test]
    fn buses_master_and_ramps() {
        let (mut m, mut link) = Mixer::new(settings());
        let b = buffer(8000, 2, vec![16384; 2 * 8000]);
        link.commands.push(Command::Play(start(1, b))).unwrap();
        link.commands
            .push(Command::SetBusGain {
                bus: Bus::Effects,
                gain: 0.5,
                ramp: 0.0,
            })
            .unwrap();
        link.commands
            .push(Command::SetMasterGain {
                gain: 0.5,
                ramp: 0.0,
            })
            .unwrap();
        let mut out = vec![0.0; 2 * 512];
        m.render(&mut out, 2);
        assert!((out[2 * 400] - 0.125).abs() < 1e-4, "{}", out[800]);
        link.commands
            .push(Command::SetGain {
                id: VoiceId(1),
                gain: 0.0,
                ramp: 0.064, // 512 frames
            })
            .unwrap();
        m.render(&mut out, 2);
        // Monotonic decrease over the ramp, ending near silence.
        assert!(out[2 * 100] > out[2 * 300] && out[2 * 300] > out[2 * 511]);
        assert!(out[2 * 511].abs() < 0.01);
    }

    #[test]
    fn spatial_pan_attenuation_and_lowpass() {
        let (mut m, mut link) = Mixer::new(settings());
        let b = buffer(8000, 1, vec![16384; 8000]);
        let mut s = start(1, b.clone());
        s.spatial = Some(Spatial {
            position: Vec3::new(40.0, 0.0, 0.0), // right, 4 × min radius
            velocity: Vec3::ZERO,
            min_radius: 10.0,
            max_radius: 1000.0,
            doppler: 0.0,
        });
        link.commands.push(Command::Play(s)).unwrap();
        let mut out = vec![0.0; 2 * 256];
        m.render(&mut out, 2);
        assert!(out[2 * 100].abs() < 1e-6, "left silent");
        assert!((out[2 * 100 + 1] - 0.5 * 0.25).abs() < 1e-3, "{}", out[201]);

        // Environment low-pass on an exterior voice smooths a square wave.
        let (mut m, mut link) = Mixer::new(settings());
        let square: Vec<i16> = (0..8000)
            .map(|i| if i % 2 == 0 { 16000 } else { -16000 })
            .collect();
        let mut s = start(1, buffer(8000, 1, square));
        s.exterior = true;
        link.commands.push(Command::Play(s)).unwrap();
        link.commands
            .push(Command::SetEnvironment(Environment {
                exterior_cutoff_hz: 200.0,
                ..Environment::default()
            }))
            .unwrap();
        m.render(&mut out, 2);
        let amp = out[2 * 200..2 * 256]
            .iter()
            .fold(0.0f32, |a, s| a.max(s.abs()));
        assert!(amp < 0.1, "filtered amplitude {amp}");
    }

    #[test]
    fn deterministic() {
        let run = || {
            let (mut m, mut link) = Mixer::new(settings());
            let b = buffer(
                11025,
                1,
                (0..5000)
                    .map(|i| ((i * 37) % 2000 - 1000) as i16 * 16)
                    .collect(),
            );
            let mut s = start(1, b.clone());
            s.looping = true;
            s.spatial = Some(Spatial {
                position: Vec3::new(30.0, 0.0, -20.0),
                velocity: Vec3::new(-5.0, 0.0, 0.0),
                min_radius: 10.0,
                max_radius: 500.0,
                doppler: 0.9,
            });
            link.commands.push(Command::Play(s)).unwrap();
            link.commands.push(Command::Play(start(2, b))).unwrap();
            let mut out = vec![0.0; 2 * 5000];
            m.render(&mut out, 2);
            out
        };
        let a = run();
        let b = run();
        assert!(a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits()));
        assert!(a.iter().any(|&s| s != 0.0));
    }
}
