//! A unit's wake strip from the data: the first `ShipWake` controller of its `.val`
//! (`notes/formats/val.md`), for the renderer's wake foam frames (the viewer) and the size,
//! time and opacity of a hull's foam band and trail (the game and the viewer;
//! `documentation/rendering/effects/wakes.md`, "Wakes").

use opensh_core::units::WAKE_DATA_UNIT_F32;
use opensh_formats::controllers;
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

/// What OpenSH takes from a unit's `ShipWake` controller.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WakeData {
    /// Seconds a wake strip lasts (`TotalWakeTime`).
    pub total_time: Option<f32>,
    /// Quads the strip is made of (`MaxWakeQuads`): a new one every
    /// `total_time / max_quads` seconds.
    pub max_quads: Option<u32>,
    /// Start of the strip: half width and position along the hull
    /// (`StartParameters.RightVertex.StartPosition`; data units, `opensh_core::units::WAKE_DATA_UNIT` metres).
    pub start: Option<[f32; 2]>,
    /// Speeds of no and of full opacity (`GlobalTransparency`; data units).
    pub opacity_speeds: Option<[f32; 2]>,
    /// The height band in which the strip is laid (`Height.MinHeight`, `MaxHeight`; data
    /// units: the depth of the unit's waterline point, our reading,
    /// `notes/formats/val.md`, `ShipWake`).
    pub height: Option<[f32; 2]>,
    /// Fade in and out rates (`Height.FadeInSpeed`, `FadeOutSpeed`; opacity a second).
    pub fade: Option<[f32; 2]>,
    /// The wake streak texture (`WakeTextureName`).
    pub texture: Option<String>,
    /// The foam frames (`LayerAnimation`).
    pub foam: Vec<String>,
    /// The four foam layers (`LayerNTextureSize`, `LayerNSpeed`, `DisplayLayerN`).
    pub layers: [FoamLayer; 4],
    /// The layers' texture scroll (`Speed[].LayerNTextureSpeed`, tiles a second) at the
    /// table's highest ship speed, if the strip has the table.
    pub scroll: Option<[[f32; 2]; 4]>,
    /// The scroll table's rows in rising speed: the ship's speed (`ShipSpeed`, data units)
    /// and the scroll's share there of the fastest row's (the four layers' speed
    /// magnitudes summed). Empty without the table.
    pub scroll_rows: Vec<[f32; 2]>,
    /// The node the strip hangs on (its name in the model), if known.
    pub node: Option<String>,
    /// That node's place in the unit's model at rest (engine frame, metres, the waterline
    /// at y = 0; `None` without the model).
    pub position: Option<glam::Vec3>,
}

/// One foam layer of a wake strip.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FoamLayer {
    /// Tile size (`LayerNTextureSize`).
    pub size: f32,
    /// Foam frames a second (`LayerNSpeed`).
    pub fps: f32,
    /// Drawn (`DisplayLayerN`).
    pub shown: bool,
}

impl WakeData {
    /// The renderer's hull strip of these values (metres and metres a second, the data's
    /// units × `WAKE_DATA_UNIT`); `None` without a strip time or start width.
    pub fn hull_strip(&self) -> Option<opensh_render::HullStrip> {
        let time = self.total_time.filter(|t| *t > 0.0)?;
        let half_width = self.start.map(|s| s[0]).filter(|h| *h > 0.0)?;
        Some(opensh_render::HullStrip {
            time,
            half_width: half_width * WAKE_DATA_UNIT_F32,
            opacity: self
                .opacity_speeds
                .map(|o| o.map(|v| v * WAKE_DATA_UNIT_F32)),
            foam: self.strip_foam(),
        })
    }

    /// How the strip's foam layers play, for the renderer: the layers drawn
    /// (`DisplayLayerN`) and the scroll's share against the ship's speed (m/s; the
    /// [`scroll_rows`](Self::scroll_rows), the first [`opensh_render::StripFoam::MAX_ROWS`]).
    pub fn strip_foam(&self) -> opensh_render::StripFoam {
        let mut foam = opensh_render::StripFoam::default();
        // (A strip that draws none of its layers, or does not say, draws them all.)
        if self.layers.iter().any(|l| l.shown) {
            foam.shown = self.layers.map(|l| l.shown);
        }
        for (slot, row) in foam.scroll.iter_mut().zip(&self.scroll_rows) {
            *slot = [row[0] * WAKE_DATA_UNIT_F32, row[1]];
            foam.rows += 1;
        }
        foam
    }

    /// Whether the strip is laid with its node `depth` metres below the sea (negative
    /// above): inside its height band (`Height`, data units of depth; our reading,
    /// `notes/formats/val.md`, "Units"). A strip without a band is always laid.
    pub fn lays_at(&self, depth: f32) -> bool {
        self.height.is_none_or(|[lo, hi]| {
            let d = depth / WAKE_DATA_UNIT_F32;
            d >= lo && d <= hi
        })
    }

    /// Seconds over which the strip fades in and out when its node enters or leaves its
    /// height band (`1 / FadeInSpeed`, `1 / FadeOutSpeed`; opacity a second).
    pub fn fade_times(&self) -> Option<[f32; 2]> {
        self.fade
            .map(|f| f.map(|v| if v > 0.0 { 1.0 / v } else { f32::INFINITY }))
    }

    /// The renderer's foam layers of this strip (`None` without positive sizes).
    pub fn foam_layers(&self) -> Option<opensh_render::WakeFoamLayers> {
        let layers = opensh_render::WakeFoamLayers {
            size: self.layers.map(|l| l.size),
            rate: self.layers.map(|l| l.fps),
            scroll: self.scroll.unwrap_or_default(),
        };
        layers.is_valid().then_some(layers)
    }

    /// Whether the strip is a mast's feather: its node hangs below an extensible mast
    /// (the periscopes' `…periscop…_ShipWake`, a snorkel's), by its name (Likely; the data
    /// gives the role only by name: the boats' towers name theirs so in every set).
    pub fn on_mast(&self) -> bool {
        self.node.as_deref().is_some_and(|n| {
            let n = n.to_ascii_lowercase();
            n.contains("periscop") || n.contains("schnorchel") || n.contains("snorkel")
        })
    }
}

/// The first `ShipWake` controller of a `.val` scene.
pub fn from_scene(scene: &Scene) -> Option<WakeData> {
    scene
        .controllers
        .iter()
        .filter(|c| c.class == "ShipWake")
        .find_map(strip_of)
}

/// Every `ShipWake` controller of a `.val` scene, each placed on its node of the model
/// `dat` (lifted to the waterline as the model is, `opensh_assets::unit::waterline_lift`)
/// when given; `lift` overrides that lift (a tower mounted on a hull takes the hull's).
pub fn all_from_scenes(val: &Scene, dat: Option<&Scene>, lift: Option<f32>) -> Vec<WakeData> {
    let lift = lift.unwrap_or_else(|| dat.map_or(0.0, opensh_assets::unit::waterline_lift));
    val.controllers
        .iter()
        .filter(|c| c.class == "ShipWake")
        .filter_map(|c| {
            let mut strip = strip_of(c)?;
            if let Some(dat) = dat {
                strip.node = dat
                    .name(c.target)
                    .or_else(|| val.name(c.target))
                    .map(str::to_owned);
                strip.position = crate::ship_spray::node_world(val, dat, c.target)
                    .map(|m| m.transform_point3(glam::Vec3::ZERO) - glam::Vec3::Y * lift);
            }
            Some(strip)
        })
        .collect()
}

/// One `ShipWake` controller's values.
fn strip_of(c: &opensh_formats::scene::Controller) -> Option<WakeData> {
    let body = controllers::decode(c).ok()?;
    let tree = body.tree()?;
    let f = |p: &str| tree.get(p).and_then(|v| v.as_f32());
    let pair = |a: &str, b: &str| Some([f(a)?, f(b)?]);
    // The scroll table's rows (speed, the four layers' scroll), in rising speed.
    let mut rows: Vec<(f32, [[f32; 2]; 4])> = tree
        .get("Speed")
        .and_then(|v| v.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|r| {
                    let speed = r.get("ShipSpeed")?.as_f32()?;
                    let layers = [1, 2, 3, 4].map(|n| {
                        r.get(&format!("Layer{n}TextureSpeed"))
                            .and_then(|v| v.as_vec2())
                            .unwrap_or([0.0; 2])
                    });
                    Some((speed, layers))
                })
                .filter(|(speed, l)| speed.is_finite() && l.iter().flatten().all(|v| v.is_finite()))
                .collect()
        })
        .unwrap_or_default();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let magnitude = |l: &[[f32; 2]; 4]| l.iter().map(|v| v[0].hypot(v[1])).sum::<f32>();
    let fastest = rows.iter().map(|(_, l)| magnitude(l)).fold(0.0, f32::max);
    let scroll_rows = if fastest > 0.0 {
        rows.iter()
            .map(|(speed, l)| [*speed, magnitude(l) / fastest])
            .collect()
    } else {
        Vec::new()
    };
    let layer = |n: u32| FoamLayer {
        size: f(&format!("Layer{n}TextureSize")).unwrap_or(0.0),
        fps: f(&format!("Layer{n}Speed")).unwrap_or(0.0),
        shown: tree
            .get(&format!("DisplayLayer{n}"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    };
    Some(WakeData {
        total_time: f("TotalWakeTime"),
        max_quads: tree
            .get("MaxWakeQuads")
            .and_then(|v| v.as_i32())
            .and_then(|q| u32::try_from(q).ok()),
        start: tree
            .get("StartParameters.RightVertex.StartPosition")
            .and_then(|v| v.as_vec2()),
        opacity_speeds: pair(
            "GlobalTransparency.MinOpacitySpeed",
            "GlobalTransparency.FullOpacitySpeed",
        ),
        height: pair("Height.MinHeight", "Height.MaxHeight"),
        fade: pair("Height.FadeInSpeed", "Height.FadeOutSpeed"),
        texture: tree
            .get("WakeTextureName")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
        foam: tree
            .get("LayerAnimation")
            .and_then(|v| v.as_strings())
            .map(|s| s.map(str::to_owned).collect())
            .unwrap_or_default(),
        layers: [layer(1), layer(2), layer(3), layer(4)],
        scroll: rows.last().map(|(_, l)| *l),
        scroll_rows,
        node: None,
        position: None,
    })
}

/// The `.val` path next to a unit's model `dat_path`.
pub fn val_path(dat_path: &str) -> Option<String> {
    let stem = dat_path
        .strip_suffix(".dat")
        .or_else(|| dat_path.strip_suffix(".DAT"))?;
    Some(format!("{stem}.val"))
}

/// Reads the wake strip of the unit whose model is `dat_path`; `None` when its `.val` is
/// missing, does not parse or has no `ShipWake` (logged at debug level).
pub fn read(vfs: &Vfs, dat_path: &str) -> Option<WakeData> {
    let val = val_path(dat_path)?;
    let scene = opensh_assets::shared::unit_scene(vfs, &val)
        .map_err(|e| tracing::debug!("{val}: {e}"))
        .ok()?;
    from_scene(&scene)
}

/// Every wake strip of the unit whose model is `dat_path`, placed in its model: the
/// strips of its own `.val` and those of the parts its `.eqp` mounts from `data/Objects`
/// (a boat's conning tower carries the boat's main trail and a feather per periscope,
/// `notes/formats/val.md`, `ShipWake`), the base set's choice per mount point (the last
/// entry by date). Empty without any.
pub fn read_unit(vfs: &Vfs, dat_path: &str) -> Vec<WakeData> {
    // The unit's files are shared with its other readers during a load
    // (`opensh_assets::shared::unit_scene`).
    let parse = |path: &str| {
        opensh_assets::shared::unit_scene(vfs, path)
            .map_err(|e| tracing::debug!("{path}: {e}"))
            .ok()
    };
    let Some(dat) = parse(dat_path) else {
        return Vec::new();
    };
    let lift = opensh_assets::unit::waterline_lift(&dat);
    let mut strips = val_path(dat_path)
        .and_then(|p| parse(&p))
        .map(|val| all_from_scenes(&val, Some(&dat), Some(lift)))
        .unwrap_or_default();
    let stem = dat_path.rsplit_once('.').map_or(dat_path, |(s, _)| s);
    if let Ok(eqp) = vfs.read(&format!("{stem}.eqp")) {
        let options = opensh_assets::unit::UnitOptions::default();
        for e in opensh_assets::unit::select_equipment(&eqp, &options) {
            let link = e.link.replace('\\', "/");
            if !link.to_ascii_lowercase().starts_with("data/objects/") {
                continue;
            }
            let part = if link.to_ascii_lowercase().ends_with(".dat") {
                link
            } else {
                format!("{link}.dat")
            };
            let (Some(part_dat), Some(part_val)) =
                (parse(&part), val_path(&part).and_then(|p| parse(&p)))
            else {
                continue;
            };
            strips.extend(all_from_scenes(&part_val, Some(&part_dat), Some(lift)));
        }
    }
    strips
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
        // The data's 10 m units: ±25 m, full opacity from 2.7 m/s.
        let strip = data.hull_strip().expect("a strip");
        assert_eq!((strip.time, strip.half_width), (120.0, 25.0));
        assert_eq!(strip.opacity, Some([1.0, 2.7]));
        assert!(
            WakeData {
                start: None,
                ..data.clone()
            }
            .hull_strip()
            .is_none()
        );
        assert!(
            WakeData {
                total_time: Some(0.0),
                ..data
            }
            .hull_strip()
            .is_none()
        );
        assert_eq!(
            val_path("data/Sea/X/X.dat").as_deref(),
            Some("data/Sea/X/X.val")
        );
    }
}
