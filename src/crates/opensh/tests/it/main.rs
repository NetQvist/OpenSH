//! Integration tests of opensh: one test binary, one module per area
//! (`instructions/testing.md`, "Layout"). Test paths are `<module>::<test>`; the module
//! name keeps the file's prefix (`real_<area>`, `gpu_<area>`, `stress_<area>`), which the
//! nextest filters and `tools/test.py area` rely on. `tests/real_memory.rs` stays a binary of
//! its own: it installs a tracking global allocator and measures the whole process.
#![allow(clippy::float_cmp, clippy::unwrap_used)]

/// The career tests share one careers folder on disk (each front end holds it,
/// `FrontEndData::careers_dir`): they run one at a time under `cargo test` (nextest runs each
/// test in its own process).
pub(crate) static CAREERS_FOLDER: std::sync::Mutex<()> = std::sync::Mutex::new(());

mod attack;
mod real_audio;
mod real_bridge_crew;
mod real_bridge_pick;
mod real_campaign;
mod real_career;
mod real_combat_game;
mod real_debrief;
mod real_eventcam;
mod real_fixes;
mod real_gulls;
mod real_gun_audio;
mod real_hazards;
mod real_hud;
mod real_hydrophone;
mod real_keys;
mod real_land;
mod real_loading;
mod real_map;
mod real_masts;
mod real_menu;
mod real_mission_boats;
mod real_multiplayer;
mod real_multiplayer_flow;
mod real_muzzles;
mod real_office;
mod real_officer_reports;
mod real_officers;
mod real_profile_tuning;
mod real_propellers;
mod real_quays;
mod real_recognition;
mod real_refit;
mod real_remote_cam;
mod real_repair;
mod real_replay;
mod real_room_pick;
mod real_save_faults;
mod real_saves;
mod real_seabed;
mod real_set_rules;
mod real_sightings;
mod real_speech;
mod real_supplies;
mod real_wake_strips;
mod real_weapon_models;
mod real_weapons_screen;
mod real_weather;
mod sim_slice;
mod stress_map;
