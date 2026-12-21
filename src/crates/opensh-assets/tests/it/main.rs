//! Integration tests of opensh-assets: one test binary, one module per area
//! (`instructions/testing.md`, "Layout"). Test paths are `<module>::<test>`; the module
//! name keeps the file's prefix (`real_<area>`, `gpu_<area>`, `stress_<area>`), which the
//! nextest filters and `tools/test.py area` rely on.
#![allow(clippy::float_cmp, clippy::unwrap_used)]

mod real_aerials;
mod real_anim;
mod real_assets;
mod real_cargo;
mod real_crew;
mod real_doors;
mod real_emblem;
mod real_fittings;
mod real_gun_zones;
mod real_interior;
mod real_language;
mod real_morph;
mod real_particle_gen;
mod real_placed_figures;
mod real_statetex;
mod real_surfaces;
mod real_texanim;
mod real_textures16;
mod real_units;
mod real_waterline;
mod robust;
