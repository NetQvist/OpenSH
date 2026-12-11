//! Shared application shell (ADR 0006, layer 5): the helpers every executable needs, so the
//! game and the viewer do not each carry a copy.
//!
//! - [`logging`]: `tracing` subscriber setup.
//! - [`data`]: opening the data roots from `--data` or `OPENSH_DATA`.
//! - [`image_io`]: writing screenshots (PNG / JPEG).
//! - [`scene`]: building a renderer scene from a unit.
//! - [`options`]: renderer options from command-line values.
//! - [`help`]: the F1 controls panel and the shared overlay colours.

pub mod data;
pub mod help;
pub mod image_io;
pub mod logging;
pub mod options;
pub mod scene;
