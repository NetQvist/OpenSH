//! A unit's hull damage marks from the data (`notes/formats/val.md`, `VisualDamage`;
//! `documentation/rendering/hull-marks.md`): the `VisualDamage` controller of its `.val` on
//! its hull mesh names the mark's mask and dirt textures (in `data/Misc`) and how a mark
//! grows with the damage where it is: from `MinDamageRange` at `MinDamage` to
//! `MaxDamageRange` at `MaxDamage`, its opacity from `MinDamageAlpha` to full.

use opensh_formats::controllers;
use opensh_formats::scene::Scene;
use opensh_render::scene::{ColorSpace, TextureData};
use opensh_vfs::Vfs;

use crate::textures::load_tga;

/// Folder of the mark textures the controllers name.
pub const MARK_FOLDER: &str = "data/Misc";

/// Metres in one unit of `MinDamageRange` / `MaxDamageRange` (our reading, a guess like the
/// wake strips' 10 m unit, `opensh_core::units::WAKE_DATA_UNIT`): a merchant's marks span
/// 3 m to 10 m in radius (a shell's scorch to a torpedo's blackened plating), the mod
/// packs' boats 0.1 m to 2 m (`notes/formats/val.md`, `VisualDamage`).
pub const MARK_RANGE_UNIT: f32 = 10.0;

/// One `VisualDamage` controller's values.
#[derive(Debug, Clone, PartialEq)]
pub struct VisualDamage {
    /// Damage (%) up to which a mark stays at its least (`MinDamage`).
    pub min_damage: f32,
    /// Damage (%) at which a mark is at its largest (`MaxDamage`).
    pub max_damage: f32,
    /// Least radius (data units, [`MARK_RANGE_UNIT`]; `MinDamageRange`).
    pub min_range: f32,
    /// Largest radius (`MaxDamageRange`).
    pub max_range: f32,
    /// Opacity of the least mark (`MinDamageAlpha`); the largest is opaque.
    pub min_alpha: f32,
    /// Mask texture file name (`MaskTextureName`, in [`MARK_FOLDER`]).
    pub mask: String,
    /// Dirt texture file name (`DirtTextureName`).
    pub dirt: String,
    /// Dirt tiles across a mark (`DirtTileFactor`).
    pub dirt_tile: f32,
    /// Turn of the dirt (degrees; `DirtRotationAngle`).
    pub dirt_angle: f32,
}

/// What a mark looks like at some damage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkLook {
    /// Radius (m).
    pub radius: f32,
    /// Opacity 0..1.
    pub alpha: f32,
}

impl VisualDamage {
    /// The mark at `damage` % where it is: the least mark up to `MinDamage` (every hit
    /// leaves one: our choice), growing linearly in radius and opacity to the largest at
    /// `MaxDamage`, no larger beyond.
    pub fn look(&self, damage: f32) -> MarkLook {
        let span = self.max_damage - self.min_damage;
        let t = if span > 0.0 {
            ((damage - self.min_damage) / span).clamp(0.0, 1.0)
        } else if damage >= self.max_damage {
            1.0
        } else {
            0.0
        };
        let lerp = |a: f32, b: f32| a + (b - a) * t;
        MarkLook {
            radius: lerp(self.min_range, self.max_range).max(0.0) * MARK_RANGE_UNIT,
            alpha: lerp(self.min_alpha, 1.0).clamp(0.0, 1.0),
        }
    }

    /// The first complete `VisualDamage` controller of a `.val` scene (`None` without one,
    /// or with a value missing).
    pub fn from_val(val: &Scene) -> Option<Self> {
        val.controllers
            .iter()
            .filter(|c| c.class == "VisualDamage")
            .find_map(|c| {
                let body = controllers::decode(c).ok()?;
                let t = body.tree()?;
                let f = |k: &str| t.get(k).and_then(|v| v.as_f32());
                let s = |k: &str| t.get(k).and_then(|v| v.as_str()).map(str::to_owned);
                Some(Self {
                    min_damage: f("MinDamage")?,
                    max_damage: f("MaxDamage")?,
                    min_range: f("MinDamageRange")?,
                    max_range: f("MaxDamageRange")?,
                    min_alpha: f("MinDamageAlpha")?,
                    mask: s("MaskTextureName")?,
                    dirt: s("DirtTextureName")?,
                    dirt_tile: f("DirtTileFactor")?,
                    dirt_angle: f("DirtRotationAngle")?,
                })
            })
    }
}

/// The `VisualDamage` of the unit whose model is `dat_path` (its same-name `.val`); `None`
/// when the file is missing or has none (logged at debug level).
pub fn read(vfs: &Vfs, dat_path: &str) -> Option<VisualDamage> {
    let path = crate::wake_strip::val_path(dat_path)?;
    // Shared with the unit's other readers during a load (`opensh_assets::shared::unit_scene`).
    let scene = opensh_assets::shared::unit_scene(vfs, &path)
        .map_err(|e| tracing::debug!("{path}: {e}"))
        .ok()?;
    VisualDamage::from_val(&scene)
}

/// A mark texture named by a controller (`None` when the data has no such file: some mod
/// units name textures their set lacks).
pub fn load_texture(vfs: &Vfs, name: &str) -> Option<TextureData> {
    load_tga(
        vfs,
        &format!("{MARK_FOLDER}/{name}"),
        ColorSpace::Srgb,
        "hull mark texture",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stock() -> VisualDamage {
        VisualDamage {
            min_damage: 10.0,
            max_damage: 90.0,
            min_range: 0.3,
            max_range: 1.0,
            min_alpha: 0.5,
            mask: "Expl_mask01_a.tga".into(),
            dirt: "Damage_metal_a.tga".into(),
            dirt_tile: 1.0,
            dirt_angle: 45.0,
        }
    }

    #[test]
    fn marks_grow_with_the_damage() {
        let v = stock();
        let least = v.look(0.0);
        assert_eq!(least, v.look(10.0));
        assert!((least.radius - 3.0).abs() < 1e-4 && (least.alpha - 0.5).abs() < 1e-6);
        let half = v.look(50.0);
        assert!((half.radius - 6.5).abs() < 1e-4 && (half.alpha - 0.75).abs() < 1e-6);
        assert_eq!(v.look(90.0), v.look(400.0));
        assert!((v.look(90.0).radius - 10.0).abs() < 1e-4);
        assert_eq!(v.look(90.0).alpha, 1.0);
    }
}
