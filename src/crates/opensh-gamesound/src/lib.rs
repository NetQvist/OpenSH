//! The game's sound and speech: what the simulation's snapshots and
//! events sound like and what the crew says about them, as sound, voice lines and log
//! text. Built on the sound engine (`opensh-audio`); knows nothing of windows, cameras or
//! the renderer: the game hands in the listener ([`audio::Ears`]) and the shown poses.
//!
//! | Module | Content |
//! |--------|---------|
//! | [`audio`] | Sound: output, listener, unit loops, event one-shots, beds, creaks, voice lines, music |
//! | [`interface`] | Interface sounds: clicks, dial turns, periscope travel, stopwatch tick, room clock |
//! | [`ambience`] | How the beds move: wind steps and gusts, cross-fades, the hydrophone bed |
//! | [`concussion`] | The concussion ring of a near blast and its ducking of the other sounds |
//! | [`sound_map`] | What plays when: event cues, the listener's place, engine and bed mixes |
//! | [`unit_sounds`] | A model's sound sources (`.dsd`) |
//! | [`speech`] | The crew's reports as text and voice |
//! | [`music`] | The music situation |
//! | [`events`] | The event log: simulation events to reports and log lines |
//! | [`messages`] | Officer message strings from the data (`opensh_player::messages` re-exported) |
#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod ambience;
pub mod audio;
pub mod concussion;
pub mod events;
pub mod gramophone;
pub mod interface;
pub use opensh_player::messages;
pub mod music;
pub mod sound_map;
pub mod speech;
pub mod unit_sounds;
