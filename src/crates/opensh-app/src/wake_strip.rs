//! A unit's wake strip from the data: the first `ShipWake` controller of its `.val`
//! (`notes/formats/val.md`), for the renderer's wake foam frames (the viewer) and the size,
//! time and opacity of a hull's foam band and trail (the game and the viewer;
//! `documentation/rendering/effects/wakes.md`, "Wakes").

use opensh_formats::controllers;
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

/// What OpenSH takes from a unit's `ShipWake` controller.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WakeData {
    /// Seconds a wake strip lasts (`TotalWakeTime`).
    pub total_time: Option<f32>,
    /// Start of the strip: half width (m) and position along the hull (`StartParameters`).
    pub start: Option<[f32; 2]>,
    /// Speeds of no and of full opacity (`GlobalTransparency`; read as shares of the
    /// class's flank speed, `notes/formats/val.md`).
    pub opacity_speeds: Option<[f32; 2]>,
    /// The wake streak texture (`WakeTextureName`).
    pub texture: Option<String>,
    /// The foam frames (`LayerAnimation`).
    pub foam: Vec<String>,
}

impl WakeData {
    /// The renderer's hull strip of these values for a class of flank speed `max_speed`
    /// (m/s); `None` without a strip time or start width.
    pub fn hull_strip(&self, max_speed: f32) -> Option<opensh_render::HullStrip> {
        let time = self.total_time.filter(|t| *t > 0.0)?;
        let half_width = self.start.map(|s| s[0]).filter(|h| *h > 0.0)?;
        Some(opensh_render::HullStrip {
            time,
            half_width,
            opacity: self.opacity_speeds,
            max_speed,
        })
    }
}

/// The first `ShipWake` controller of a `.val` scene.
pub fn from_scene(scene: &Scene) -> Option<WakeData> {
    let body = scene.controllers.iter().find_map(|c| {
        (c.class == "ShipWake")
            .then(|| controllers::decode(c).ok())
            .flatten()
    })?;
    let tree = body.tree()?;
    let f = |p: &str| tree.get(p).and_then(|v| v.as_f32());
    let opacity_speeds = match (
        f("GlobalTransparency.MinOpacitySpeed"),
        f("GlobalTransparency.FullOpacitySpeed"),
    ) {
        (Some(a), Some(b)) => Some([a, b]),
        _ => None,
    };
    Some(WakeData {
        total_time: f("TotalWakeTime"),
        start: tree
            .get("StartParameters.RightVertex.StartPosition")
            .and_then(|v| v.as_vec2()),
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
    })
}

/// The `.val` path next to a unit's model `dat_path`.
pub fn val_path(dat_path: &str) -> Option<String> {
    let stem = dat_path
        .strip_suffix(".dat")
        .or_else(|| dat_path.strip_suffix(".DAT"))?;
    Some(format!("{stem}.val"))
}

/// The flank speed (m/s) of the unit whose model is `dat_path`: its `.cfg`'s `[Unit]`
/// `MaxSpeed` (knots; the simulation prefers the `.sim`'s `Propulsion.max_speed`, which the
/// model viewer does not read). `None` without a positive one.
pub fn cfg_flank_speed(vfs: &Vfs, dat_path: &str) -> Option<f32> {
    let stem = dat_path
        .strip_suffix(".dat")
        .or_else(|| dat_path.strip_suffix(".DAT"))?;
    let bytes = vfs.read(&format!("{stem}.cfg")).ok()?;
    let ini = opensh_formats::ini::Ini::parse(
        &bytes,
        opensh_formats::ini::Comments::for_extension("cfg"),
    );
    let knots = opensh_formats::ini::parse_f64_comma(ini.get("Unit", "MaxSpeed")?)?;
    (knots.is_finite() && knots > 0.0).then_some((knots * opensh_core::units::KNOT) as f32)
}

/// Reads the wake strip of the unit whose model is `dat_path`; `None` when its `.val` is
/// missing, does not parse or has no `ShipWake` (logged at debug level).
pub fn read(vfs: &Vfs, dat_path: &str) -> Option<WakeData> {
    let val = val_path(dat_path)?;
    let bytes = vfs
        .read(&val)
        .map_err(|e| tracing::debug!("{val}: {e}"))
        .ok()?;
    let scene = Scene::parse(&bytes)
        .map_err(|e| tracing::debug!("{val}: {e}"))
        .ok()?;
    from_scene(&scene)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strip_needs_its_time_and_start_width() {
        let data = WakeData {
            total_time: Some(120.0),
            start: Some([2.5, 9.5]),
            opacity_speeds: Some([0.1, 0.27]),
            ..Default::default()
        };
        let strip = data.hull_strip(8.0).expect("a strip");
        assert_eq!((strip.time, strip.half_width), (120.0, 2.5));
        assert_eq!(strip.opacity, Some([0.1, 0.27]));
        assert_eq!(strip.max_speed, 8.0);
        assert!(
            WakeData {
                start: None,
                ..data.clone()
            }
            .hull_strip(8.0)
            .is_none()
        );
        assert!(
            WakeData {
                total_time: Some(0.0),
                ..data
            }
            .hull_strip(8.0)
            .is_none()
        );
        assert_eq!(
            val_path("data/Sea/X/X.dat").as_deref(),
            Some("data/Sea/X/X.val")
        );
    }
}
