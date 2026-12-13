//! Integration tests of opensh-render: one test binary, one module per area
//! (`instructions/testing.md`, "Layout"). Test paths are `<module>::<test>`; the module
//! name keeps the file's prefix (`real_<area>`, `gpu_<area>`, `stress_<area>`), which the
//! nextest filters and `tools/test.py area` rely on.

mod gpu_combat;
mod gpu_effects;
mod gpu_hull_water;
mod gpu_render;
mod gpu_screws;
mod gpu_secondary;
mod gpu_terrain;
mod gpu_upload;
mod gpu_wake_edges;
mod gpu_wake_hull;
mod gpu_wash_orbit;
mod gpu_wash_side;
mod gpu_weather;
mod stress_render;
mod stress_secondary;
mod stress_weather;
