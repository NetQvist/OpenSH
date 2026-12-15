//! Integration tests of opensh-formats: one test binary, one module per area
//! (`instructions/testing.md`, "Layout"). Test paths are `<module>::<test>`; the module
//! name keeps the file's prefix (`real_<area>`, `gpu_<area>`, `stress_<area>`), which the
//! nextest filters and `tools/test.py area` rely on.
#![allow(clippy::float_cmp, clippy::unwrap_used)]

mod real_bfd;
mod real_controllers;
mod real_formats;
mod real_menu;
mod real_sdl;
mod real_terrain_fonts;
