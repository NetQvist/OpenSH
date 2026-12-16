//! Shared application shell (ADR 0006, layer 5): the helpers every executable needs, so the
//! game and the viewer do not each carry a copy.
//!
//! - [`logging`]: `tracing` subscriber setup.
//! - [`drag_look`]: mouse-look drags with the cursor hidden and held at the drag's start.
//! - [`data`]: opening the data roots and mod layers (`--data`/`OPENSH_DATA`,
//!   `--mod`/`OPENSH_MODS`).
//! - [`profile`]: which data set it is (stock, OAE, GWX, unknown), and OpenSH's per-profile
//!   settings for differences the data cannot express (ADR 0019).
//! - [`mod_options`]: a data set's optional mods (catalogue, folders, layers at load).
//! - [`image_io`]: writing screenshots (PNG / JPEG).
//! - [`keys`]: the data's keyboard command files, the pack keys and the `keys.ini` overrides
//!   as key bindings (what a command does is the game's).
//! - [`scene`]: building a renderer scene from a unit.
//! - [`options`]: renderer options from command-line values.
//! - [`sea`]: wave grids for the ocean pass (worker thread or synchronous).
//! - [`help`]: the F1 controls panel and the shared overlay colours.
//! - [`clouds`]: the data's cloud textures for the renderer's cloud deck.
//! - [`foam`]: the data's foam texture for the renderer's wake foam pattern.
//! - [`coast`]: the land in a frame: ground textures, streamed terrain tiles with an upload
//!   cap.
//! - [`harbour`]: harbours and settlements assembled from the library pieces.
//! - [`sinking`]: hull halves, debris models and particle sprites for sinking ships.
//! - [`combat_sprites`]: the data textures for the gunfire spray and glow sprites.
#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod air_effects;
pub mod caustics;
pub mod charge_bursts;
pub mod clouds;
pub mod coast;
pub mod combat_sprites;
pub mod data;
pub mod data_effects;
pub mod drag_look;
pub mod foam;
pub mod funnel_smoke;
pub mod harbour;
pub mod help;
pub mod hull;
pub mod hull_bubbles;
pub mod image_io;
pub mod keys;
pub mod logging;
pub mod mod_options;
pub mod options;
pub mod patch_settings;
pub mod profile;
pub mod prop_wash;
pub mod scene;
pub mod sea;
pub mod ship_spray;
pub mod sinking;
pub mod sky_banks;
pub mod sky_data;
pub mod splash;
pub mod storm;
pub mod textures;
pub mod torpedo_bubbles;
pub mod visual_damage;
pub mod wake_strip;
pub mod worker;
