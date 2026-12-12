//! Shared application shell (ADR 0006, layer 5): the helpers every executable needs, so the
//! game and the viewer do not each carry a copy.
//!
//! - [`logging`]: `tracing` subscriber setup.
//! - [`data`]: opening the data roots from `--data` or `OPENSH_DATA`.
//! - [`image_io`]: writing screenshots (PNG / JPEG).
//! - [`scene`]: building a renderer scene from a unit.
//! - [`options`]: renderer options from command-line values.
//! - [`sea`]: wave grids for the ocean pass (worker thread or synchronous).
//! - [`help`]: the F1 controls panel and the shared overlay colours.
//! - [`clouds`]: the data's cloud textures for the renderer's cloud deck.
//! - [`coast`]: the land in a frame: ground textures, streamed terrain tiles with an upload
//!   cap.
//! - [`harbour`]: harbours and settlements assembled from the library pieces.
//! - [`sinking`]: hull halves, debris models and particle sprites for sinking ships.
//! - [`combat_sprites`]: the data textures for the gunfire spray and glow sprites.

pub mod clouds;
pub mod coast;
pub mod combat_sprites;
pub mod data;
pub mod harbour;
pub mod help;
pub mod image_io;
pub mod logging;
pub mod options;
pub mod scene;
pub mod sea;
pub mod sinking;
