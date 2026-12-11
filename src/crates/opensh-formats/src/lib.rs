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
//! | [`container`] | shared record container (`.dat .sim .zon .dsd .val .cam .anm`) | `dat.md` |
//! | [`scene`] | 3D scene records in the container (meshes, materials, nodes, …) | `dat.md` |

mod error;
mod reader;

pub mod container;
pub mod ini;
pub mod scene;
pub mod text;
pub mod tga;

pub use error::FormatError;
