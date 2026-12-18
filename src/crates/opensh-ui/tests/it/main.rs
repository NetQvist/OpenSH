//! Integration tests of opensh-ui: one test binary, one module per area
//! (`instructions/testing.md`, "Layout"). Test paths are `<module>::<test>`; the module
//! name keeps the file's prefix (`real_<area>`, `gpu_<area>`, `stress_<area>`), which the
//! nextest filters and `tools/test.py area` rely on.
#![allow(clippy::float_cmp, clippy::unwrap_used)]

mod common;
mod gpu_ui;
mod gpu_ui_fields;
mod real_ui;
mod real_ui_crew;
mod real_ui_crew_classes;
mod real_ui_crew_team;
mod real_ui_damage;
mod real_ui_dialog;
mod real_ui_dockyard;
mod real_ui_fields;
mod real_ui_flow;
mod real_ui_gpu;
mod real_ui_help;
mod real_ui_hud;
mod real_ui_keys;
mod real_ui_language;
mod real_ui_modes;
mod real_ui_net;
mod real_ui_replays;
mod real_ui_weapons;
