//! The game's interface as data (`documentation/game/hud.md`): what the simulation's
//! snapshots and the player's state become on the HUD, the station pages and the interim
//! text HUD, and the HUD's clicks turned back into orders. Knows no window, game loop or
//! session: the game hands in the snapshot, the player-side state and the camera
//! ([`camera::CameraView`]) and gets models, images, draw data and orders back; the HUD's
//! GPU layer takes the renderer as a parameter ([`game_hud::GameHud`]). The per-frame
//! wiring (the session, the window, the secondary view of the event camera) stays in the
//! game crate.
//!
//! | Module | Content |
//! |--------|---------|
//! | [`camera`] | What the interface reads of the game's camera (`CameraView`) |
//! | [`clock`] | The clock's text: UTC time and elapsed time |
//! | [`event_cam`] | The event camera: which torpedo, its camera shots and impact shake, the window's layout and the torpedo icons |
//! | [`game_hud`] | The original's HUD bound to the game: the model from the snapshot ([`game_hud::model`]), HUD commands → orders ([`game_hud::ops`]), stations and their cameras, the log lines, the crew screen image; the GPU layer `GameHud` (texture upload and preload, the image under the pages, the optic mask, the event camera on screen) |
//! | [`overlay_hud`] | The interim text HUD and help drawn with the overlay canvas (`--overlay-hud`) |
//! | [`periscope`] | Optics (zoom levels from the data), reticle, bearing scale, lock pick, stadimeter maths, optic mask |
//! | [`eyepiece`] | The periscope eyepiece while the scope rises and goes down: height marker, cover, water on the lens |
//! | [`tdc_panel`] | Attack-station notepad, actions → TDC commands, the TDC panel with per-tube solutions |
//! | [`recognition_ui`] | Recognition manual: ship pages with silhouettes from the data |
//! | [`guns_ui`] | The gun stations: orders, the gun page, gun messages |
//! | [`crew_ui`] | Crew and damage screen (F7) |
//! | [`radar_page`] | The radar station page: the plan position indicator |
//! | [`unit_debug`] | The units' debug labels in the 3D views and the unit list (`documentation/game/debug.md`) |
//! | [`officer_gate`] | Which officer orders are carried out now, refusals by post |
//! | [`teach`] | The academy's teaching overlays (off by default): lessons step by step, "what is this", the guided first patrol |
#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod camera;
pub mod clock;
pub mod crew_ui;
pub mod event_cam;
pub mod eyepiece;
pub mod game_hud;
pub mod guns_ui;
pub mod officer_gate;
pub mod overlay_hud;
pub mod periscope;
pub mod radar_page;
pub mod recognition_ui;
pub mod tdc_panel;
pub mod teach;
pub mod unit_debug;
