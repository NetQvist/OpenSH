//! The data's cloud textures for the renderer's cloud deck (`documentation/rendering/weather.md`,
//! "Weather and night"): partial cloud (density in alpha) and overcast, from `data/Misc`.
//! Without them the renderer keeps its procedural map.

use anyhow::Result;
use opensh_render::Renderer;
use opensh_render::scene::{ColorSpace, TextureData};
use opensh_vfs::Vfs;

/// Partial (broken) cloud layer.
pub const BROKEN_CLOUDS: &str = "data/Misc/Nori00.tga";
/// Overcast layer.
pub const OVERCAST_CLOUDS: &str = "data/Misc/Nori01.tga";

/// Loads both layers and hands them to `renderer` (nothing when both are missing).
/// Returns whether any was set.
pub fn apply(vfs: &Vfs, renderer: &mut Renderer) -> Result<bool> {
    let broken = load_texture(vfs, BROKEN_CLOUDS);
    let overcast = load_texture(vfs, OVERCAST_CLOUDS);
    if broken.is_none() && overcast.is_none() {
        return Ok(false);
    }
    renderer.set_cloud_textures(broken.as_ref(), overcast.as_ref())?;
    Ok(true)
}

/// A TGA from the data as an sRGB texture; `None` (with a log line) if missing or bad.
pub fn load_texture(vfs: &Vfs, path: &str) -> Option<TextureData> {
    let bytes = vfs
        .read(path)
        .map_err(|e| tracing::info!("cloud texture {path}: {e}"))
        .ok()?;
    let image = opensh_formats::tga::decode(&bytes)
        .map_err(|e| tracing::warn!("cloud texture {path}: {e}"))
        .ok()?;
    Some(TextureData {
        label: path.into(),
        width: image.width,
        height: image.height,
        pixels: image.rgba,
        color_space: ColorSpace::Srgb,
    })
}
