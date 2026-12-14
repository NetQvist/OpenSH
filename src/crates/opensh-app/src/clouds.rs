//! The data's cloud textures for the renderer's cloud deck (`documentation/rendering/weather.md`,
//! "Weather and night"): partial cloud (density in alpha) and overcast, the sky scene's
//! `Clouds` controller's `CloudTextures` for weather types 1 and 2, in `data/Misc`.
//! Without them the renderer keeps its procedural map.

use anyhow::Result;
use opensh_render::Renderer;
use opensh_render::scene::{ColorSpace, TextureData};
use opensh_vfs::Vfs;

use crate::textures::load_tga;

/// The data's cloud texture paths for weather types 1 (broken) and 2 (overcast): the sky
/// scene's `CloudTextures` in [`crate::sky_data::MISC_FOLDER`]; `None` each (logged) when
/// the scene or the entry is missing.
pub fn texture_paths(vfs: &Vfs) -> [Option<String>; 2] {
    let scene = opensh_world::SkyScene::load(vfs)
        .inspect_err(|e| tracing::warn!("cloud textures: {e}"))
        .ok();
    let path = |w: usize| {
        let c = &scene.as_ref()?.clouds;
        (c.textures.len() > w)
            .then(|| format!("{}/{}", crate::sky_data::MISC_FOLDER, c.textures[w]))
    };
    [path(1), path(2)]
}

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
    let [broken, overcast] = texture_paths(vfs).map(|p| load_texture(vfs, p.as_deref()?));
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
