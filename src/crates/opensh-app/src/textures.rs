//! Loading a TGA from the data as a renderer texture, for every caller that wants one
//! (clouds, foam, wake frames).

use opensh_render::scene::{ColorSpace, TextureData};
use opensh_vfs::Vfs;

/// A TGA from the data as a texture in `color_space`; `None` if missing (logged at info) or
/// undecodable (logged at warn). `what` names the kind of texture in the log lines.
pub fn load_tga(vfs: &Vfs, path: &str, color_space: ColorSpace, what: &str) -> Option<TextureData> {
    let bytes = vfs
        .read(path)
        .map_err(|e| tracing::info!("{what} {path}: {e}"))
        .ok()?;
    let image = opensh_formats::tga::decode(&bytes)
        .map_err(|e| tracing::warn!("{what} {path}: {e}"))
        .ok()?;
    Some(TextureData {
        label: path.into(),
        width: image.width,
        height: image.height,
        pixels: image.rgba,
        color_space,
    })
}
