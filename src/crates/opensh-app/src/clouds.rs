//! The data's cloud textures for the renderer's cloud deck (`documentation/rendering/weather.md`,
//! "Weather and night"): partial cloud (density in alpha) and overcast, from `data/Misc`.
//! Without them the renderer keeps its procedural map.

use anyhow::Result;
use opensh_render::Renderer;
use opensh_render::scene::{ColorSpace, TextureData};
use opensh_vfs::Vfs;

use crate::textures::load_tga;

/// Partial (broken) cloud layer.
pub const BROKEN_CLOUDS: &str = "data/Misc/Nori00.tga";
/// Overcast layer.
pub const OVERCAST_CLOUDS: &str = "data/Misc/Nori01.tga";

/// Loads both layers and hands them to `renderer` (nothing when both are missing).
/// Returns whether any was set.
pub fn apply(vfs: &Vfs, renderer: &mut Renderer) -> Result<bool> {
    let Some(map) = load_map(vfs) else {
        return Ok(false);
    };
    renderer.set_cloud_map(&map)?;
    Ok(true)
}

/// The cloud map of both layers (`opensh_render::weather::cloud_map`), built without the
/// renderer so a worker thread can do it while the renderer starts
/// (`Renderer::set_cloud_map` takes it); `None` when both are missing.
pub fn load_map(vfs: &Vfs) -> Option<TextureData> {
    let broken = load_texture(vfs, BROKEN_CLOUDS);
    let overcast = load_texture(vfs, OVERCAST_CLOUDS);
    if broken.is_none() && overcast.is_none() {
        return None;
    }
    Some(opensh_render::weather::cloud_map(
        broken.as_ref(),
        overcast.as_ref(),
    ))
}

/// A TGA from the data as an sRGB texture; `None` (with a log line) if missing or bad.
pub fn load_texture(vfs: &Vfs, path: &str) -> Option<TextureData> {
    load_tga(vfs, path, ColorSpace::Srgb, "cloud texture")
}
