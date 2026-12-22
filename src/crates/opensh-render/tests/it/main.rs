//! Integration tests of opensh-render: one test binary, one module per area
//! (`instructions/testing.md`, "Layout"). Test paths are `<module>::<test>`; the module
//! name keeps the file's prefix (`real_<area>`, `gpu_<area>`, `stress_<area>`), which the
//! nextest filters and `tools/test.py area` rely on.
#![allow(clippy::float_cmp, clippy::unwrap_used)]

mod common;
mod gpu_capture;
mod gpu_clouds;
mod gpu_combat;
mod gpu_cull;
mod gpu_data_sky;
mod gpu_effects;
mod gpu_graphics;
mod gpu_hull_marks;
mod gpu_hull_water;
mod gpu_ocean_blend;
mod gpu_ocean_scale;
mod gpu_reflection;
mod gpu_render;
mod gpu_room_water;
mod gpu_screws;
mod gpu_secondary;
mod gpu_state_materials;
mod gpu_surface_mark;
mod gpu_temporal;
mod gpu_terrain;
mod gpu_texanim;
mod gpu_under_water;
mod gpu_upload;
mod gpu_wake_edges;
mod gpu_wake_hull;
mod gpu_wake_model;
mod gpu_weather;
mod gpu_world_anchor;
mod stress_cull;
mod stress_graphics;
mod stress_reflection;
mod stress_render;
mod stress_secondary;
mod stress_weather;
