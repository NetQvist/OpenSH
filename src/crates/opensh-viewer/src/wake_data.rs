//! The data's wake strip of a unit (`--wake`): the `ShipWake` controller of the unit's
//! `.val` (`notes/formats/val.md`) and the foam texture it names, for the renderer's wake
//! foam frames (`Renderer::set_wake_foam_frames`).

use opensh_assets::AssetCache;
use opensh_vfs::Vfs;

pub use opensh_fxdata::wake_strip::WakeData;

/// Reads the first `ShipWake` controller of the unit's `.val` next to `dat_path`; `None`
/// when the unit has none (logged at debug level).
pub fn load(vfs: &Vfs, cache: &mut AssetCache, dat_path: &str) -> Option<WakeData> {
    let val = opensh_fxdata::wake_strip::val_path(dat_path)?;
    let scene = cache
        .scene(vfs, &val)
        .map_err(|e| tracing::debug!("{val}: {e}"))
        .ok()?;
    let data = opensh_fxdata::wake_strip::from_scene(&scene)?;
    tracing::info!("{val}: wake strip {data:?}");
    Some(data)
}

/// The foam the unit's strip names (`LayerAnimation`) and its layers, else the data's
/// first hull strip's (`opensh_app::foam::load`), for the renderer's animated wake foam
/// ([`opensh_app::foam::WakeFoam::apply`]).
pub fn foam(vfs: &Vfs, data: Option<&WakeData>) -> opensh_app::foam::WakeFoam {
    match data.filter(|d| !d.foam.is_empty()) {
        Some(d) => opensh_app::foam::of_strip(vfs, d),
        None => opensh_app::foam::load(vfs),
    }
}
