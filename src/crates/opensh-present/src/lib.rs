//! The presentation of simulation state (`documentation/game/rendering.md`): what the
//! snapshots and events become for the renderer, below the game's window and frame wiring.
//! Knows no window, audio or game loop: the game hands in the snapshots, events and the
//! sea, and passes the results to the renderer.
//!
//! | Module | Content |
//! |--------|---------|
//! | [`shape`] | What effects, cameras and clicks need of a unit model (`HullShape`); a pose as a render transform |
//! | [`station_eye`] | The bridge, deck gun and flak eyes from the boat model and the camera library |
//! | [`clicks`] | A model's clickable objects that switch to a station (the tower's UZO) |
//! | [`hull_streams`] | A boat's stream set from the data (the water out of its drain holes after they crossed the sea) and its nodes' crossings |
//! | [`effects`] | Wakes, torpedo tracks, bursts and funnel smoke from the simulation |
//! | [`launch`] | Torpedo launches as the effects keep them |
//! | [`sinking`] | Damaged, burning and sinking ships for the renderer (broken hulls, debris, oil) |
//! | [`hull_marks`] | Hull damage marks where shells and torpedoes struck |
//! | [`keymap`] | The key table from the data's keyboard command file: what a pressed chord does |
//! | [`room_effects`] | The rooms' damage reactions: their effect graphs run over the boat's damage (generators on and off, lamp flicker) |
//! | [`room_flood`] | The flooding a walk-around room shows: its compartment's share and leak from the damage screen's rows |
//! | [`combat`] | Guns and aircraft: the sim's gun and air tables per publish, flashes, tracers, bursts, stores, crashes |
//! | [`gulls`] | The gull flock near land and around ships: a seeded flock on a lattice of game time |
#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod clicks;
pub mod combat;
pub mod effects;
pub mod gulls;
pub mod hull_marks;
pub mod hull_streams;
pub mod keymap;
pub mod launch;
pub mod room_effects;
pub mod room_flood;
pub mod shape;
pub mod sinking;
pub mod station_eye;
