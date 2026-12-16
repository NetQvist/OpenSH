//! The game's interface as data (`documentation/game/hud.md`): what the simulation's
//! snapshots and the player's state become on the HUD, the station pages and the interim
//! text HUD, and the HUD's clicks turned back into orders. Knows no window, game loop or
//! session: the game hands in the snapshot, the player-side state and the camera
//! ([`camera::CameraView`]) and gets models, images, draw data and orders back; the GPU
//! side and the per-frame wiring stay in the game crate.
//!
//! | Module | Content |
//! |--------|---------|
//! | [`camera`] | What the interface reads of the game's camera (`CameraView`) |
//! | [`clock`] | The clock's text: UTC time and elapsed time |
//! | [`game_hud`] | The original's HUD bound to the game: the model from the snapshot ([`game_hud::model`]), HUD commands → orders ([`game_hud::ops`]), stations and their cameras, the log lines, the crew screen image |
//! | [`overlay_hud`] | The interim text HUD and help drawn with the overlay canvas (`--overlay-hud`) |
//! | [`periscope`] | Optics (zoom levels from the data), reticle, bearing scale, lock pick, stadimeter maths, optic mask |
//! | [`eyepiece`] | The periscope eyepiece while the scope rises and goes down: height marker, cover, water on the lens |
//! | [`tdc_panel`] | Attack-station notepad, actions → TDC commands, the TDC panel with per-tube solutions |
//! | [`recognition_ui`] | Recognition manual: ship pages with silhouettes from the data |
//! | [`guns_ui`] | The gun stations: orders, the gun page, gun messages |
//! | [`crew_ui`] | Crew and damage screen (F7) |
//! | [`radar_page`] | The radar station page: the plan position indicator |
//! | [`officer_gate`] | Which officer orders are carried out now, refusals by post |
#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod camera;
pub mod clock;
pub mod crew_ui;
pub mod eyepiece;
pub mod game_hud;
pub mod guns_ui;
pub mod officer_gate;
pub mod overlay_hud;
pub mod periscope;
pub mod radar_page;
pub mod recognition_ui;
pub mod tdc_panel;
