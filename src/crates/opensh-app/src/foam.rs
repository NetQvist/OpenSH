//! The data's foam texture for the renderer's wake foam pattern (`documentation/rendering/effects.md`,
//! "Effects"): `data/Misc/foam01.tga`. Without it the renderer keeps its procedural foam.

use anyhow::Result;
use opensh_render::Renderer;
use opensh_render::scene::{ColorSpace, TextureData};
use opensh_vfs::Vfs;

/// The foam frame the wakes use.
pub const FOAM_TEXTURE: &str = "data/Misc/foam01.tga";

/// Loads the foam texture and hands it to `renderer` (once per data set). Returns whether
/// it was set.
pub fn apply(vfs: &Vfs, renderer: &mut Renderer) -> Result<bool> {
    let Some(foam) = load_texture(vfs, FOAM_TEXTURE) else {
        return Ok(false);
    };
    renderer.set_wake_foam_texture(Some(&foam))?;
    Ok(true)
}

/// A TGA from the data as linear RGBA (the foam pattern is coverage, not colour); `None`
/// (logged) if missing or bad.
pub fn load_texture(vfs: &Vfs, path: &str) -> Option<TextureData> {
    let bytes = vfs
        .read(path)
        .map_err(|e| tracing::info!("foam texture {path}: {e}"))
        .ok()?;
    let image = opensh_formats::tga::decode(&bytes)
        .map_err(|e| tracing::warn!("foam texture {path}: {e}"))
        .ok()?;
    Some(TextureData {
        label: path.into(),
        width: image.width,
        height: image.height,
        pixels: image.rgba,
        color_space: ColorSpace::Linear,
    })
}
