//! The mark on the sea over a dived boat from the data
//! (`documentation/rendering/effects/surface-mark.md`; format: `notes/formats/cam.md`): the
//! `UnitMark` controller of a boat's `.cam` names a picture, its size and the depth from
//! which it shows. The renderer draws it (`opensh_render::SurfaceMark`).

use glam::Vec2;
use opensh_formats::controllers::{self, PropertyTree, Value};
use opensh_render::scene::{ColorSpace, TextureData};
use opensh_vfs::Vfs;

/// A boat class's mark.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkData {
    /// The picture's file (`Tga_file`).
    pub picture: String,
    /// Width across the boat and length along her (`XDim`, `YDim`; m).
    pub size: Vec2,
    /// How deep her lowest point lies when the mark shows in full (`Depth`, a height in the
    /// data; m below the calm sea).
    pub depth: f32,
}

/// Reads the mark of the boat whose model is `dat_path`; `None` without one.
pub fn read(vfs: &Vfs, dat_path: &str) -> Option<MarkData> {
    let cam = vfs
        .companion(dat_path, "cam")
        .filter(|c| vfs.entry(c).is_some_and(|e| e.size > 0))?;
    let scene = opensh_assets::shared::scene(vfs, &cam).ok()?;
    let mark = scene
        .controllers
        .iter()
        .filter(|c| c.class == "UnitMark")
        .find_map(|c| of(controllers::decode(c).ok()?.tree()?));
    tracing::debug!("surface mark of {dat_path}: {mark:?}");
    mark
}

/// The mark of a decoded `UnitMark` body; `None` without a picture or a size.
fn of(t: &PropertyTree) -> Option<MarkData> {
    let number = |k: &str| t.get(k).and_then(Value::as_f32).filter(|v| v.is_finite());
    let picture = t.get("Tga_file").and_then(Value::as_str)?.trim();
    let size = Vec2::new(number("XDim")?, number("YDim")?);
    (!picture.is_empty() && size.min_element() > 0.0).then(|| MarkData {
        picture: picture.to_owned(),
        size,
        depth: -number("Depth").unwrap_or(0.0),
    })
}

/// The mark's picture; `None` if it is missing or shows nothing (the packs' is clear from
/// edge to edge: they play without the mark).
pub fn picture(vfs: &Vfs, mark: &MarkData) -> Option<TextureData> {
    crate::textures::load_tga(vfs, &mark.picture, ColorSpace::Srgb, "surface mark")
        .filter(|t| t.pixels.chunks_exact(4).any(|p| p[3] > 0))
}
