//! The lamps' own records: the `SearchLightEffect` controllers of the library `.dat` files
//! (`Search_Lights*`; `notes/formats/controllers/dat-rendering.md`, "SearchLightEffect").
//! A ship's `.eqp` `L` mount links a library root (`REF_small`, ...); the effect nodes
//! below that root carry the lamp's `Range`, `Angle`, `Color`, `Atenuation` and `HaloSize`,
//! through the mod layers (the set's own file replaces the stock one; GWX's second library
//! is found by the scan).

use std::collections::HashMap;
use std::sync::Arc;

use opensh_assets::library_scan::{LibraryScan, Mark};
use opensh_formats::controllers::{self, PropertyTree};
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

/// Metres per unit of the record's `Range` (`notes/formats/controllers/dat-rendering.md`:
/// stock 200 on every lamp = the observed "about 2 km" of the beams; Likely).
pub const RANGE_UNIT_M: f64 = 10.0;

/// One lamp's record.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lamp {
    /// How far the beam reaches (m): `Range` x [`RANGE_UNIT_M`].
    pub reach_m: f64,
    /// Half the cone's opening (degrees): the record's `Angle`, read as degrees off the axis
    /// (twoteam/behaviour_spec_two_team.md 11.1 (A): "about 10 degrees off the axis").
    pub half_angle_deg: f64,
    /// Beam colour, `0..1` per channel (`Color`).
    pub color: [f32; 3],
    /// `HaloSize` of the record (kept for the picture).
    pub halo_size: f64,
}

impl Lamp {
    /// A lamp from a `SearchLightEffect` property tree; `None` without a positive range.
    pub fn from_tree(t: &PropertyTree) -> Option<Lamp> {
        let range = t.number("Range").filter(|r| *r > 0.0)?;
        let angle = t.number("Angle").filter(|a| *a > 0.0).unwrap_or(0.0);
        let color = t
            .get("Color")
            .and_then(controllers::Value::as_rgba)
            .map_or([1.0; 3], |c| {
                let [r, g, b, _] = c.components();
                [r, g, b].map(|v| f32::from(v) / 255.0)
            });
        Some(Lamp {
            reach_m: range * RANGE_UNIT_M,
            half_angle_deg: angle,
            color,
            halo_size: t.number("HaloSize").unwrap_or(0.0),
        })
    }

    /// The colour packed `0xRRGGBB` (the saved form; 0 = none).
    pub fn packed_color(&self) -> u32 {
        self.color
            .iter()
            .fold(0u32, |acc, c| (acc << 8) | (c * 255.0).round() as u32)
    }
}

/// The lamps of a data set by lower-case library root name.
#[derive(Debug, Default)]
pub struct LampLibrary {
    lamps: HashMap<String, Lamp>,
}

impl LampLibrary {
    /// Shared by the users of one data set.
    pub fn shared(vfs: &Vfs) -> Arc<Self> {
        static SHARED: opensh_assets::shared::Shared<LampLibrary> =
            opensh_assets::shared::Shared::new();
        SHARED.get_or_build(vfs, || Self::load(vfs))
    }

    /// Reads every library `.dat` that holds `SearchLightEffect`. A root with several
    /// effect nodes takes the one with the longest range (the beam that reaches farthest).
    pub fn load(vfs: &Vfs) -> Self {
        let mut lamps: HashMap<String, Lamp> = HashMap::new();
        let scan = LibraryScan::shared(vfs);
        for e in vfs.files_in("data/Library") {
            if e.extension() != "dat" || !scan.may_hold(&e.path, &[Mark::SearchLight]) {
                continue;
            }
            let Ok(bytes) = vfs.read(&e.path) else {
                continue;
            };
            let Ok(scene) = Scene::parse(&bytes) else {
                continue;
            };
            for c in scene
                .controllers
                .iter()
                .filter(|c| c.class == "SearchLightEffect")
            {
                let Some(lamp) = controllers::decode(c)
                    .ok()
                    .and_then(|b| b.tree().and_then(Lamp::from_tree))
                else {
                    continue;
                };
                let Some(root) = root_name(&scene, c.target) else {
                    continue;
                };
                let slot = lamps.entry(root.to_ascii_lowercase()).or_insert(lamp);
                if lamp.reach_m > slot.reach_m {
                    *slot = lamp;
                }
            }
        }
        LampLibrary { lamps }
    }

    /// The lamp of a library root (an `.eqp` link, case-insensitive).
    pub fn get(&self, link: &str) -> Option<&Lamp> {
        self.lamps.get(&link.to_ascii_lowercase())
    }

    /// Number of lamp roots.
    pub fn len(&self) -> usize {
        self.lamps.len()
    }

    /// True without any record.
    pub fn is_empty(&self) -> bool {
        self.lamps.is_empty()
    }
}

/// The name of the root above `node` in `scene`.
fn root_name(scene: &Scene, node: opensh_formats::container::ObjectId) -> Option<&str> {
    let mut id = node;
    for _ in 0..64 {
        let n = scene.node(id)?;
        if n.parent.is_none() || scene.node(n.parent).is_none() {
            return scene.name(id);
        }
        id = n.parent;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_colour_and_units() {
        let l = Lamp {
            reach_m: 2000.0,
            half_angle_deg: 10.0,
            color: [1.0, 0.0, 0.5],
            halo_size: 0.0,
        };
        assert_eq!(l.packed_color(), 0xFF0080);
    }

    /// Stock/OAE/GWX records (run with the data roots set).
    #[test]
    #[ignore]
    fn real_lamps() {
        let Ok(stock) = std::env::var("OPENSH_DATA") else {
            return;
        };
        for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
            let Ok(root) = std::env::var(var) else {
                continue;
            };
            let mut roots = vec![std::path::PathBuf::from(&stock)];
            if var != "OPENSH_DATA" {
                roots.push(std::path::PathBuf::from(root));
            }
            let Ok(vfs) = Vfs::new(roots) else { continue };
            let lib = LampLibrary::load(&vfs);
            let mut v: Vec<_> = lib.lamps.iter().collect();
            v.sort_by(|a, b| a.0.cmp(b.0));
            eprintln!("{var}: {} roots", lib.len());
            for (k, l) in v.iter().take(12) {
                eprintln!("  {k}: {l:?}");
            }
        }
    }
}
