//! The data's caustics picture for the renderer (`documentation/rendering/under-water/surfaces-and-caustics.md`,
//! "Caustics"): `data/Misc/caustics.tga`, a 1 × 4 flip-book drawn on the materials of the
//! nodes carrying the data's `Caustics` controller ([`opensh_assets::caustics`]).

use opensh_render::{ColorSpace, Renderer, TextureData};
use opensh_vfs::Vfs;

/// The picture, as linear grey values (a modulation: mid-grey leaves the light as it is);
/// `None` (logged) when the set lacks it or it does not decode.
pub fn load(vfs: &Vfs) -> Option<TextureData> {
    let path = opensh_assets::caustics::TEXTURE;
    let bytes = vfs
        .read(path)
        .inspect_err(|e| tracing::warn!("{path}: {e}"))
        .ok()?;
    let image = opensh_formats::tga::decode(&bytes)
        .inspect_err(|e| tracing::warn!("{path}: {e}"))
        .ok()?;
    Some(TextureData {
        label: "caustics".into(),
        width: image.width,
        height: image.height,
        pixels: image.rgba,
        color_space: ColorSpace::Linear,
    })
}

/// Hands the picture to the renderer.
pub fn apply(renderer: &mut Renderer, picture: &TextureData) {
    if let Err(e) = renderer.set_caustics_texture(picture) {
        tracing::warn!("caustics: {e}");
    }
}
