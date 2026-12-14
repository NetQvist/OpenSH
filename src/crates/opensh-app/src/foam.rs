//! The data's foam frames for the renderer's animated wake foam
//! (`documentation/rendering/effects/wakes.md`, "Effects", "Cut foam"): `data/Misc/foam01..12.tga`,
//! the frames the wake strips name (`notes/formats/val.md`, `ShipWake.LayerAnimation`).
//! Without them the renderer keeps its procedural foam.

use anyhow::Result;
use opensh_render::Renderer;
use opensh_render::scene::{ColorSpace, TextureData};
use opensh_vfs::Vfs;

use crate::textures::load_tga;

/// The first foam frame (the others follow as `foam02` … `foam12`).
pub const FOAM_TEXTURE: &str = "data/Misc/foam01.tga";

/// Frames of the foam animation the data's wake strips name.
pub const FOAM_FRAMES: usize = 12;

/// Loads the foam frames and hands them to `renderer` (once per data set). Returns whether
/// any were set.
pub fn apply(vfs: &Vfs, renderer: &mut Renderer) -> Result<bool> {
    let frames = load(vfs);
    if frames.is_empty() {
        return Ok(false);
    }
    renderer.set_wake_foam_frames(&frames)?;
    Ok(true)
}

/// The data's foam frames (empty without them; [`load_frames`]), without the renderer.
pub fn load(vfs: &Vfs) -> Vec<TextureData> {
    load_frames(
        vfs,
        (1..=FOAM_FRAMES).map(|i| format!("data/Misc/foam{i:02}.tga")),
    )
}

/// The frames at `paths` in order, up to the first missing or bad one or one of another
/// size than the first (the renderer keeps them in one array).
pub fn load_frames(vfs: &Vfs, paths: impl IntoIterator<Item = String>) -> Vec<TextureData> {
    let mut frames: Vec<TextureData> = Vec::new();
    for path in paths {
        let Some(t) = load_texture(vfs, &path) else {
            break;
        };
        if frames
            .first()
            .is_some_and(|f| (f.width, f.height) != (t.width, t.height))
        {
            tracing::warn!("{path}: foam frame of another size, frames after it skipped");
            break;
        }
        frames.push(t);
    }
    frames
}

/// A TGA from the data as linear RGBA (the foam pattern is coverage, not colour); `None`
/// (logged) if missing or bad.
pub fn load_texture(vfs: &Vfs, path: &str) -> Option<TextureData> {
    load_tga(vfs, path, ColorSpace::Linear, "foam texture")
}
