//! Parsers for the original game's data formats.
//!
//! Every parser here is written from the clean-room notes in `notes/formats/` (derived from
//! the data bytes only). Parsers take byte slices, never touch the file system and never
//! panic on bad input: they return [`FormatError`].
//!
//! | Module | Format | Note |
//! |--------|--------|------|
//! | [`text`] | cp1252 text decoding | `notes/formats/cfg.md` |
//! | [`ini`] | INI dialect (`.cfg .eqp .sns .ini .log`, `[STRINGS]` `.txt`) | `cfg.md` |
//! | [`tga`] | TGA images | `tga.md` |
//! | [`container`] | shared record container (`.dat .sim .zon .dsd .val .cam .anm`) | `notes/formats/dat/overview.md` |
//! | [`scene`] | 3D scene records in the container (meshes, materials, nodes, …) | `notes/formats/dat/overview.md` |
//! | [`controllers`] | typed controller property trees | `notes/formats/controllers/README.md` |
//! | [`menu`] | 2D interface layout and menu string tables | `notes/formats/menu-ini/README.md` |
//! | [`help`] | help text files (the help page's sections) | `txt.md` |
//! | [`lines`] | message lines by id: the set's string table over OpenSH's own | `documentation/game/event-log.md` |
//! | [`sdl`] | Sound definition table (sound records, loop, 3D, radii, volume) | `sdl.md` |
//! | [`music`] | Music configuration (playlists per situation, fade timing) | `music-cfg.md` |
//! | [`off`] | bitmap fonts | `off.md` |
//! | [`rl`] | terrain run-length data | `rl.md` |
//! | [`raw`] | raw terrain/height data | `raw.md` |
//! | [`bfd`] | terrain archive: index and per-cell land mask/relief | `bfd.md` |
#![cfg_attr(test, allow(clippy::float_cmp))]

mod error;
mod reader;
#[cfg(test)]
mod robust_tests;

pub mod bfd;
pub mod container;
pub mod controllers;
pub mod help;
pub mod ini;
pub mod language;
pub mod lines;
pub mod menu;
pub mod music;
pub mod off;
pub mod raw;
pub mod rl;
pub mod scene;
pub mod sdl;
pub mod search;
pub mod text;
pub mod tga;

pub use error::FormatError;
