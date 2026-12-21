//! Sound for OpenSH (`documentation/audio/README.md`).
//!
//! Plays the original game's own sound files the way its sound table describes them
//! (`notes/formats/sdl.md`): the table gives every sound a dotted name, a file, loop and 3D
//! flags, volume, pitch, radii and a category.
//!
//! | Module | Purpose |
//! |--------|---------|
//! | [`bank`] | sound table + file index + lazy decode cache (`SoundBank`, `SoundDef`, `Bus`) |
//! | [`pcm`] | decoded buffers; WAV (own reader) and Ogg Vorbis (`lewton`, `symphonia` fallback) decoding |
//! | [`spatial`] | listener, distance attenuation, panning, Doppler, low-pass maths |
//! | [`mixer`] | the real-time mixer and its command/event protocol |
//! | [`audio`] | game-thread front end and backends (device, null, offline) |
//! | [`limit`] | one-shot gate: distance culling, per-source and per-sound limits, a global cap keeping the loudest |
//! | [`speech`] | index of crew voice lines (not in the table), the crew message table |
//! | [`speaker`] | the crew's utterances: priority queue, playback, intercom filter |
//!
//! Threads: the game thread owns [`Audio`] and sends commands through a
//! lock-free ring; the [`Mixer`] runs on the audio thread and never blocks, allocates or
//! decodes; decoding happens on the game thread or on workers via [`SoundBank::preload`].
#![cfg_attr(test, allow(clippy::float_cmp))]

mod error;

pub mod audio;
pub mod bank;
pub mod creaks;
#[cfg(feature = "device")]
mod device;
pub mod limit;
pub mod mixer;
pub mod mp3;
pub mod music;
pub mod pcm;
pub mod spatial;
pub mod speaker;
pub mod speech;
pub mod stream;

pub use audio::{Audio, PlayParams, StreamInfo, StreamParams};
pub use bank::{
    Bus, MemoryFiles, SoundBank, SoundDef, SoundFiles, SoundId, factor_gain, level_gain,
};
#[cfg(feature = "device")]
pub use device::DeviceOutput;
#[cfg(feature = "device")]
pub use device::cost as device_cost;
pub use error::AudioError;
pub use mixer::{Environment, Mixer, MixerSettings, VoiceId};
pub use pcm::PcmBuffer;
pub use spatial::Listener;
pub use speaker::{Channel, SpeechPlayer, SpeechQueue, SpeechRequest, SpeechSettings};
pub use speech::{MessageTable, SHARED_SET, SpeechIndex, SpeechMessage};
