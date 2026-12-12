//! The data's wake strip of a unit (`--wake`): the `ShipWake` controller of the unit's
//! `.val` (`notes/formats/val.md`) and the foam texture it names, for the renderer's wake
//! foam pattern (`Renderer::set_wake_foam_texture`).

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

/// The first foam frame the data names (else `foam01.tga`), for the renderer's wake
/// foam pattern ([`opensh_render::Renderer::set_wake_foam_texture`]).
pub fn foam_texture(vfs: &Vfs, data: Option<&WakeData>) -> Option<TextureData> {
    let name = data
        .and_then(|d| d.foam.first().cloned())
        .unwrap_or_else(|| "foam01.tga".into());
    load_texture(vfs, &format!("{MISC}/{name}"))
}

/// A TGA from the data as linear RGBA; `None` (logged) if missing or bad.
fn load_texture(vfs: &Vfs, path: &str) -> Option<TextureData> {
    let bytes = vfs
        .read(path)
        .map_err(|e| tracing::info!("wake texture {path}: {e}"))
        .ok()?;
    let image = opensh_formats::tga::decode(&bytes)
        .map_err(|e| tracing::warn!("wake texture {path}: {e}"))
        .ok()?;
    Some(TextureData {
        label: path.into(),
        width: image.width,
        height: image.height,
        pixels: image.rgba,
        color_space: opensh_render::scene::ColorSpace::Linear,
    })
}
