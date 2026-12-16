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
//!
//! The unit and effect data for the renderer (wake strips, sprays, effects, sinking, hull
//! marks, `textures::load_tga`) live in `opensh-fxdata`; the `pub use` lines below keep
//! their old `opensh_app::` paths for one round while the users switch over.
#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod caustics;
pub mod clouds;
pub mod coast;
pub mod data;
pub mod drag_look;
pub mod foam;
pub mod harbour;
pub mod help;
pub mod image_io;
pub mod keys;
pub mod logging;
pub mod mod_options;
pub mod options;
pub mod patch_settings;
pub mod profile;
pub mod scene;
pub mod sea;
pub mod sky_banks;
pub mod sky_data;
pub mod splash;
pub mod storm;
pub mod worker;

// Moved to `opensh-fxdata`; re-exported at the old paths until the users switch over.
pub use opensh_fxdata::air_effects;
pub use opensh_fxdata::charge_bursts;
pub use opensh_fxdata::combat_sprites;
pub use opensh_fxdata::data_effects;
pub use opensh_fxdata::funnel_smoke;
pub use opensh_fxdata::hull;
pub use opensh_fxdata::hull_bubbles;
pub use opensh_fxdata::prop_wash;
pub use opensh_fxdata::ship_spray;
pub use opensh_fxdata::sinking;
pub use opensh_fxdata::textures;
pub use opensh_fxdata::torpedo_bubbles;
pub use opensh_fxdata::visual_damage;
pub use opensh_fxdata::wake_strip;
