//! OpenSH game executable library: everything `main.rs` wires together to play the
//! vertical slice (`documentation/game.md`).
//!
//! The simulation (`opensh-sim`) runs on its own thread at 20 Hz × time compression and
//! publishes snapshots ([`sim_thread`], ADR 0010); the main thread renders the newest two
//! interpolated ([`interp`]), turns keys into orders ([`controls`]) and draws a text HUD
//! ([`hud`]). Headless runs ([`headless`]) step the same simulation directly from a scripted
//! order list ([`script`]) for deterministic screenshots and state dumps.
//!
//! | Module | Content |
//! |--------|---------|
//! | [`cli`] | Command-line arguments |
//! | [`session`] | Data roots, scenario loading, mission info, the scripted tick loop |
//! | [`sim_thread`] | The simulation thread: pacing, time compression, snapshots |
//! | [`controls`] | Player actions → simulation commands, fire control, key list |
//! | [`script`] | The `--script` order syntax |
//! | [`interp`] | Pose interpolation between two snapshots |
//! | [`events`] | Event log text |
//! | [`messages`] | Officer message strings from the data |
//! | [`hud`] | HUD and help text drawn with the overlay canvas |
//! | [`view`] | External, bridge and periscope cameras (camera-relative `f64` origin) |
//! | [`world`] | Unit models, torpedo placeholder, draw lists |
//! | [`sea`] | Sea state from the weather, wave grids (worker thread), cosmetic wave motion |
//! | [`sky`] | Sun and sky from the mission date, time and place |
//! | [`window`] | Window mode (winit) |
//! | [`headless`] | Headless runs, screenshots and state dumps |

pub mod cli;
pub mod controls;
pub mod events;
pub mod headless;
pub mod hud;
pub mod interp;
pub mod messages;
pub mod script;
pub mod sea;
pub mod session;
pub mod sim_thread;
pub mod sky;
pub mod view;
pub mod window;
pub mod world;
