//! Integration tests of opensh-world: one test binary, one module per area
//! (`instructions/testing.md`, "Layout"). Test paths are `<module>::<test>`; the module
//! name keeps the file's prefix (`real_<area>`, `gpu_<area>`, `stress_<area>`), which the
//! nextest filters and `tools/test.py area` rely on.
#![allow(clippy::float_cmp, clippy::unwrap_used)]

mod real_forests;
mod real_storm;
mod real_world;
