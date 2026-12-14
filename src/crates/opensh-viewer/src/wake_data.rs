//! The data's wake strip of a unit (`--wake`): the `ShipWake` controller of the unit's
//! `.val` (`notes/formats/val.md`) and the foam texture it names, for the renderer's wake
//! foam frames (`Renderer::set_wake_foam_frames`).

use opensh_assets::AssetCache;
use opensh_render::scene::TextureData;
use opensh_vfs::Vfs;

/// Folder of the wake and foam textures.
const MISC: &str = "data/Misc";

pub use opensh_app::wake_strip::WakeData;

/// Reads the first `ShipWake` controller of the unit's `.val` next to `dat_path`; `None`
/// when the unit has none (logged at debug level).
pub fn load(vfs: &Vfs, cache: &mut AssetCache, dat_path: &str) -> Option<WakeData> {
    let val = opensh_app::wake_strip::val_path(dat_path)?;
    let scene = cache
        .scene(vfs, &val)
        .map_err(|e| tracing::debug!("{val}: {e}"))
        .ok()?;
    let data = opensh_app::wake_strip::from_scene(&scene)?;
    tracing::info!("{val}: wake strip {data:?}");
    Some(data)
}

/// The foam frames the data names (`LayerAnimation`, else `foam01..12.tga`), for the
/// renderer's animated wake foam ([`opensh_render::Renderer::set_wake_foam_frames`]); the
/// frames up to the first missing one, or one of another size than the first.
pub fn foam_frames(vfs: &Vfs, data: Option<&WakeData>) -> Vec<TextureData> {
    let names = data
        .map(|d| d.foam.clone())
        .filter(|f| !f.is_empty())
        .unwrap_or_else(|| (1..=12).map(|i| format!("foam{i:02}.tga")).collect());
    opensh_app::foam::load_frames(vfs, names.iter().map(|n| format!("{MISC}/{n}")))
}
