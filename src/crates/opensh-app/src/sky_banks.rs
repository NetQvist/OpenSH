//! The sky scene's cloud banks from the data (`documentation/rendering/sky-banks.md`;
//! `notes/formats/sky-scene.md`, "Cloud banks"): the particle emitters of the sky's own
//! simulation file `data/scene.sim`, read with the generator reader
//! (`opensh_assets::particle_gen`) and turned into the renderer's [`SkyBanks`]: soft sprites
//! placed on the sky around the viewer. Only a set whose file carries such emitters has
//! banks (GWX today); stock's file is empty. OAE's holds the northern lights' object instead
//! ([`is_aurora`]), which goes the same way but is drawn only at the strength the
//! simulation's northern lights give each frame (`opensh_sim::sensors::aurora`; the
//! renderer's `set_sky_aurora`). An emitter that is neither is left out.
//!
//! Game hook, once at load: `sky_banks::apply(&vfs, &mut renderer)`.

use glam::Vec3;
use opensh_assets::frame::UNIT_METRES;
use opensh_assets::particle_gen::ParticleGen;
use opensh_assets::{AssetCache, frame};
use opensh_formats::controllers::{self, Value};
use opensh_render::scene::{ColorSpace, TextureData};
use opensh_render::sky_banks::AuroraStrength;
use opensh_render::{SkyBank, SkyBanks};

use opensh_fxdata::data_effects::data_bitmap;
use opensh_vfs::Vfs;

/// The sky scene's simulation file.
pub const SKY_SIM: &str = "data/scene.sim";

/// One emitter of the sky scene as stored (sky-scene units, engine axes: x east, y up, z
/// south; times in seconds).
#[derive(Debug, Clone, PartialEq)]
pub struct DataBank {
    /// The emitter node's name.
    pub name: String,
    /// The node's place relative to the viewer (sky-scene units).
    pub position: Vec3,
    /// `SphereRadius`.
    pub sphere_radius: f32,
    /// `Wind.GlobalWind`: the bank's own drift (units per second).
    pub drift: Vec3,
    /// `UseShipWakeColor`.
    pub ship_wake_color: bool,
    /// `IsDensityModifierActive`.
    pub density_modifier: bool,
    /// The node's `WaterReflection` controller's `Reflection`: the sea reflects it (false
    /// without one).
    pub water_reflection: bool,
    pub generator: ParticleGen,
}

/// The emitters of the sky scene's simulation file (empty without one or without
/// emitters), in file order.
pub fn read(vfs: &Vfs, cache: &mut AssetCache) -> Vec<DataBank> {
    let Ok(scene) = cache.scene(vfs, SKY_SIM) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for root in scene.roots() {
        let mut todo = vec![(root.id, frame::point(root.translation) / frame::UNIT_METRES)];
        while let Some((id, at)) = todo.pop() {
            for c in scene.controllers_of(id) {
                let Some(generator) = ParticleGen::of_controller(c) else {
                    continue;
                };
                let Some(tree) = controllers::decode(c).ok().and_then(|b| b.tree().cloned()) else {
                    continue;
                };
                let flag = |p: &str| tree.get(p).and_then(Value::as_bool).unwrap_or(false);
                let water_reflection = scene
                    .controllers_of(id)
                    .filter(|c| c.class == "WaterReflection")
                    .filter_map(|c| controllers::decode(c).ok())
                    .any(|b| {
                        b.tree()
                            .and_then(|t| t.get("Reflection"))
                            .and_then(Value::as_bool)
                            .unwrap_or(false)
                    });
                out.push(DataBank {
                    name: scene.name(id).unwrap_or("").to_string(),
                    position: at,
                    sphere_radius: tree.number("SphereRadius").unwrap_or(0.0) as f32,
                    drift: tree
                        .get("Wind.GlobalWind")
                        .and_then(Value::as_vec3)
                        .map_or(Vec3::ZERO, |w| Vec3::new(w[0], w[1], -w[2])),
                    ship_wake_color: flag("UseShipWakeColor"),
                    density_modifier: flag("IsDensityModifierActive"),
                    water_reflection,
                    generator,
                });
            }
            todo.extend(
                scene
                    .children(id)
                    .map(|n| (n.id, at + frame::point(n.translation) / frame::UNIT_METRES)),
            );
        }
    }
    out
}

/// Whether an emitter is a cloud bank: every one of its bitmaps is named `cloud_puff`
/// (the packs' names, trailing spaces aside). *Our reading*: the name is the only thing
/// telling the clouds from the other sky effects the files carry.
pub fn is_bank(b: &DataBank) -> bool {
    !b.generator.bitmaps.is_empty()
        && b.generator
            .bitmaps
            .iter()
            .all(|p| p.name.trim().eq_ignore_ascii_case("cloud_puff"))
}

/// Whether an emitter is the sky's northern lights: every one of its bitmaps is named
/// `Northern light ...` (OAE's one bitmap `Northern light 0`, on the node `Northern
/// Lights...`). *Our reading*: as for the clouds, the name is the only thing telling it from
/// the other sky effects.
pub fn is_aurora(b: &DataBank) -> bool {
    !b.generator.bitmaps.is_empty()
        && b.generator.bitmaps.iter().all(|p| {
            p.name
                .trim()
                .to_ascii_lowercase()
                .starts_with("northern light")
        })
}

/// The renderer's banks of the data set (`None` when it has none), with their textures:
/// sizes and speeds stay in the sky scene's units (*our reading*: the sky scene's objects
/// stand at their own radii around the viewer, the banks at 1100–1400 units against GWX's
/// dome of about 2500), the generator's scales applied as for the weapons' effects
/// ([`data_bitmap`]). The northern lights' object ([`is_aurora`]) is one of them, hidden
/// until its strength is set.
pub fn load(vfs: &Vfs, cache: &mut AssetCache) -> Option<SkyBanks> {
    let data: Vec<_> = read(vfs, cache)
        .into_iter()
        .filter(|b| is_bank(b) || is_aurora(b))
        .collect();
    if data.is_empty() {
        return None;
    }
    let scene = cache.scene(vfs, SKY_SIM).ok()?;
    let mut names: Vec<String> = Vec::new();
    let mut textures: Vec<TextureData> = Vec::new();
    let mut banks = Vec::new();
    for b in &data {
        let g = &b.generator;
        let mut layers = Vec::new();
        for p in &g.bitmaps {
            let Some(t) = p
                .material
                .and_then(|m| scene.material(m))
                .and_then(|m| m.texture.as_ref())
            else {
                continue;
            };
            let key = t.name.to_ascii_lowercase();
            let index = match names.iter().position(|n| *n == key) {
                Some(i) => i,
                None => {
                    let Some(asset) =
                        cache
                            .textures
                            .resolve(vfs, &t.name, SKY_SIM, t.embedded.as_deref())
                    else {
                        continue;
                    };
                    names.push(key);
                    textures.push(TextureData {
                        label: asset.name.clone(),
                        width: asset.width,
                        height: asset.height,
                        pixels: asset.rgba.clone(),
                        color_space: ColorSpace::Srgb,
                    });
                    textures.len() - 1
                }
            };
            let mut bitmap = data_bitmap(p, &g.global, None);
            // The bank's own flag (0 on every GWX bank: the density setting leaves it whole;
            // the banks' pass never thins anyway).
            bitmap.full_density = !b.density_modifier;
            // Back from metres to the sky scene's units.
            for v in [
                &mut bitmap.size,
                &mut bitmap.size_variation,
                &mut bitmap.speed,
                &mut bitmap.speed_variation,
            ] {
                *v /= UNIT_METRES;
            }
            layers.push((index as u16, bitmap));
        }
        if layers.is_empty() {
            continue;
        }
        banks.push(SkyBank {
            position: b.position,
            radius: g.emission_area[0],
            cone: g.emission_area[1].to_radians(),
            drift: b.drift,
            wake_tint: b.ship_wake_color,
            sphere_radius: b.sphere_radius,
            reflected: b.water_reflection,
            layers,
            aurora: is_aurora(b).then(AuroraStrength::default),
        });
    }
    (!banks.is_empty()).then_some(SkyBanks { banks, textures })
}

/// Gives `renderer` the data set's banks (none when it has none).
pub fn apply(vfs: &Vfs, renderer: &mut opensh_render::Renderer) {
    let banks = load(vfs, &mut AssetCache::new());
    if let Some(b) = &banks {
        tracing::debug!(
            "sky banks: {} emitters ({} northern lights), {} textures",
            b.banks.len(),
            b.banks.iter().filter(|b| b.aurora.is_some()).count(),
            b.textures.len()
        );
    }
    renderer.set_sky_banks(banks.as_ref());
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_assets::particle_gen;

    fn bank(names: &[&str]) -> DataBank {
        DataBank {
            name: "b".into(),
            position: Vec3::ZERO,
            sphere_radius: 0.0,
            drift: Vec3::ZERO,
            ship_wake_color: false,
            density_modifier: false,
            water_reflection: false,
            generator: ParticleGen {
                bitmaps: names
                    .iter()
                    .map(|n| particle_gen::GenBitmap {
                        name: (*n).into(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            },
        }
    }

    #[test]
    fn banks_are_emitters_of_cloud_puffs_only() {
        assert!(is_bank(&bank(&["cloud_puff ", "cloud_puff"])));
        assert!(!is_bank(&bank(&["cloud_puff", "aurora"])));
        assert!(!is_bank(&bank(&[])));
        assert!(!is_bank(&bank(&["Northern light 0"])));
    }

    #[test]
    fn the_northern_lights_are_their_own_emitter() {
        assert!(is_aurora(&bank(&["Northern light 0"])));
        assert!(is_aurora(&bank(&["northern light 0 ", "Northern light 1"])));
        assert!(!is_aurora(&bank(&["Northern light 0", "cloud_puff"])));
        assert!(!is_aurora(&bank(&["cloud_puff"])));
        assert!(!is_aurora(&bank(&[])));
    }
}
