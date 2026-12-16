//! Integration tests of opensh-app: one test binary, one module per area
//! (`instructions/testing.md`, "Layout"). Test paths are `<module>::<test>`; the module
//! name keeps the file's prefix (`real_<area>`, `gpu_<area>`, `stress_<area>`), which the
//! nextest filters and `tools/test.py area` rely on.
#![allow(clippy::float_cmp, clippy::unwrap_used)]

mod real_data_effects;
mod real_hull_marks;
mod real_mod_options;
mod real_profile;
mod real_prop_wash;
mod real_ship_spray;
mod real_sky_banks;
mod real_sky_layers;
mod real_sprites;
mod real_wake_rules;
