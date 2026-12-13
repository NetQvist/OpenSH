//! Integration tests of opensh: one test binary, one module per area
//! (`instructions/testing.md`, "Layout"). Test paths are `<module>::<test>`; the module
//! name keeps the file's prefix (`real_<area>`, `gpu_<area>`, `stress_<area>`), which the
//! nextest filters and `tools/test.py area` rely on. `tests/real_memory.rs` stays a binary of
//! its own: it installs a tracking global allocator and measures the whole process.

mod attack;
mod real_audio;
mod real_campaign;
mod real_career;
mod real_combat_game;
mod real_debrief;
mod real_eventcam;
mod real_gun_audio;
mod real_hud;
mod real_land;
mod real_loading;
mod real_map;
mod real_masts;
mod real_menu;
mod real_profile_tuning;
mod real_propellers;
mod real_repair;
mod real_seabed;
mod real_speech;
mod real_supplies;
mod real_weapon_models;
mod real_weapons_screen;
mod sim_slice;
mod stress_map;
