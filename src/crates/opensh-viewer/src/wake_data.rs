//! The data's wake strip of a unit (`--wake`): the `ShipWake` controller of the unit's
//! `.val` (`notes/formats/val.md`) and the foam texture it names, for the renderer's wake
//! foam frames (`Renderer::set_wake_foam_frames`).

use opensh_assets::AssetCache;
use opensh_formats::controllers;
use opensh_render::scene::TextureData;
use opensh_vfs::Vfs;

/// Folder of the wake and foam textures.
const MISC: &str = "data/Misc";

/// What the viewer takes from a unit's `ShipWake` controller.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WakeData {
    /// Seconds a wake strip lasts (`TotalWakeTime`).
    pub total_time: Option<f32>,
    /// Start of the strip: half width (m) and position along the hull (`StartParameters`).
    pub start: Option<[f32; 2]>,
    /// Speeds (m/s) of no and of full opacity (`GlobalTransparency`).
    pub opacity_speeds: Option<[f32; 2]>,
    /// The wake streak texture (`WakeTextureName`).
    pub texture: Option<String>,
    /// The foam frames (`LayerAnimation`).
    pub foam: Vec<String>,
}

/// Reads the first `ShipWake` controller of the unit's `.val` next to `dat_path`; `None`
/// when the unit has none (logged at debug level).
pub fn load(vfs: &Vfs, cache: &mut AssetCache, dat_path: &str) -> Option<WakeData> {
    let stem = dat_path
        .strip_suffix(".dat")
        .or_else(|| dat_path.strip_suffix(".DAT"))?;
    let val = format!("{stem}.val");
    let scene = cache
        .scene(vfs, &val)
        .map_err(|e| tracing::debug!("{val}: {e}"))
        .ok()?;
    let body = scene.controllers.iter().find_map(|c| {
        (c.class == "ShipWake")
            .then(|| controllers::decode(c).ok())
            .flatten()
    })?;
    let tree = body.tree()?;
    tracing::debug!("{val}: ShipWake {tree:?}");
    let f = |p: &str| tree.get(p).and_then(|v| v.as_f32());
    let start = tree
        .get("StartParameters.RightVertex.StartPosition")
        .and_then(|v| v.as_vec2());
    let opacity_speeds = match (
        f("GlobalTransparency.MinOpacitySpeed"),
        f("GlobalTransparency.FullOpacitySpeed"),
    ) {
        (Some(a), Some(b)) => Some([a, b]),
        _ => None,
    };
    let data = WakeData {
        total_time: f("TotalWakeTime"),
        start,
        opacity_speeds,
        texture: tree
            .get("WakeTextureName")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
        foam: tree
            .get("LayerAnimation")
            .and_then(|v| v.as_strings())
            .map(|s| s.map(str::to_owned).collect())
            .unwrap_or_default(),
    };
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
