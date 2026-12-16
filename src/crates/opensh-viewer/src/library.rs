//! The viewer's model library: the data roots, the list of every model file (`.dat`) in
//! them, substring search over that list, and loading one model or unit as a render scene.
//!
//! Split in two so loading can run on a worker thread (ADR 0010) while the window keeps
//! searching: [`ModelIndex`] (the file list, main thread) and [`ModelLoader`] (data roots
//! and asset cache, owned by whichever thread loads).

use std::time::Instant;

use anyhow::Result;
use opensh_app::data::try_open_vfs;
use opensh_app::scene::{UnitScene, load_unit_scene};
use opensh_assets::{AssetCache, UnitOptions};
use opensh_render::SceneDesc;
use opensh_vfs::Vfs;

use crate::Args;
use crate::anim::Animator;
use crate::hull::HullInfo;
use crate::sink::SinkParts;

/// A loaded model: the render scene and, if the model has clips, their playback.
#[derive(Debug)]
pub struct LoadedModel {
    /// The scene to upload.
    pub scene: SceneDesc,
    /// Animation playback (`None` without clips).
    pub anim: Option<Animator>,
    /// Where smoke, fire and hits attach.
    pub hull: HullInfo,
    /// The scene's ground plane instance, hidden when the sea is shown.
    pub ground: Option<usize>,
    /// Hull halves, debris and sprites for `--sink` (`None` otherwise).
    pub sink: Option<SinkParts>,
    /// Data sprites for `--gunfire` (empty otherwise).
    pub gun_sprites: Vec<opensh_fxdata::sinking::DataSprite>,
    /// The weapons' effects of the data for `--gunfire` and `--charge` (`None` otherwise
    /// and with `--own-effects`).
    pub data_effects: Option<std::sync::Arc<opensh_fxdata::data_effects::DataEffectSet>>,
    /// The data's wake foam frames for `--wake` (empty: the renderer's procedural foam).
    pub wake_foam: opensh_app::foam::WakeFoam,
    /// The data's wake strip for `--wake` (its `.val` `ShipWake` with the `.cfg`'s flank
    /// speed; `None`: the renderer's size rule).
    pub wake_strip: Option<opensh_render::HullStrip>,
    /// The data's bow spray generators for `--wake` (`None`: the renderer's defaults).
    pub bow_spray: Option<opensh_fxdata::ship_spray::BowSpray>,
    /// All the model's spray generators for `--wake` (bow, stern, exhaust; `None`: none).
    pub hull_spray: Option<(
        opensh_fxdata::ship_spray::HullSprayBook,
        opensh_render::HullSprayId,
    )>,
}

impl LoadedModel {
    /// The procedural demo scene (its ground is the instance with the "ground" material).
    pub fn demo() -> Self {
        let scene = opensh_render::demo::demo_scene();
        let ground = scene.instances.iter().position(|i| {
            scene
                .materials
                .get(i.material)
                .is_some_and(|m| m.label == "ground")
        });
        Self {
            hull: HullInfo::from_bounds(scene.bounds()),
            scene,
            anim: None,
            ground,
            sink: None,
            gun_sprites: Vec::new(),
            data_effects: None,
            wake_foam: opensh_app::foam::WakeFoam::default(),
            wake_strip: None,
            bow_spray: None,
            hull_spray: None,
        }
    }
}

/// The model index and loader for the data roots.
#[derive(Debug)]
pub struct ModelLibrary {
    /// Every model file, for search.
    pub index: ModelIndex,
    /// Loads models from the data roots.
    pub loader: ModelLoader,
}

/// Virtual paths of every model file (`.dat`) in the data roots.
#[derive(Debug)]
pub struct ModelIndex {
    /// Sorted.
    paths: Vec<String>,
    /// Lower-case copies of `paths` for searching.
    lower: Vec<String>,
}

/// Data roots plus a shared asset cache (textures and parsed files are reused across loads).
#[derive(Debug)]
pub struct ModelLoader {
    vfs: Vfs,
    cache: AssetCache,
    options: UnitOptions,
    /// Load units for `--sink` (hull halves, debris, sprites).
    sink: bool,
    /// Look up the gun effects' sprites for `--gunfire`.
    gunfire: bool,
    /// Read the weapons' effects of the data (`--gunfire`, `--charge`, not `--own-effects`).
    data_effects: bool,
    /// Read the unit's wake strip and foam texture (`--wake` without `--procedural-foam`).
    wake: bool,
}

impl ModelLibrary {
    /// Opens the data roots from `--data` or `OPENSH_DATA`; `None` when neither is given.
    pub fn open(args: &Args) -> Result<Option<Self>> {
        let Some(vfs) = try_open_vfs(&args.data)? else {
            return Ok(None);
        };
        let paths: Vec<String> = vfs
            .files_with_extension("dat")
            .into_iter()
            .map(|e| e.path.clone())
            .collect();
        let lower = paths.iter().map(|p| p.to_lowercase()).collect();
        Ok(Some(Self {
            index: ModelIndex { paths, lower },
            loader: ModelLoader {
                vfs,
                cache: AssetCache::new(),
                options: UnitOptions {
                    date: args.date,
                    loadout: args.loadout.clone(),
                    ..UnitOptions::default()
                },
                sink: args.sink.is_some(),
                gunfire: args.gunfire,
                data_effects: (args.gunfire || args.charge.is_some() || args.sink.is_some())
                    && !args.own_effects,
                wake: args.wake && !args.procedural_foam,
            },
        }))
    }
}

impl ModelIndex {
    /// Number of model files.
    pub fn len(&self) -> usize {
        self.paths.len()
    }

    /// Paths containing every whitespace-separated term of `query` (case-insensitive), in
    /// path order. An empty query matches everything.
    pub fn search(&self, query: &str) -> Vec<&str> {
        search(&self.paths, &self.lower, query)
    }
}

impl ModelLoader {
    /// The data.
    pub fn vfs(&self) -> &Vfs {
        &self.vfs
    }

    /// The crew figures of a unit's outdoor sockets (bridge watch, gun crews) as their own
    /// scene, at the model's rest pose (`--crew`).
    pub fn unit_crew(&mut self, path: &str) -> Result<crate::crew::UnitCrew> {
        crate::crew::UnitCrew::load(&self.vfs, &mut self.cache, path, &self.options)
    }

    /// Loads a model or unit (equipment from its `.eqp` mounted) as a scene.
    pub fn load(&mut self, path: &str) -> Result<LoadedModel> {
        if self.sink {
            let (model, scene, parts) =
                crate::sink::load(&self.vfs, &mut self.cache, path, &self.options)?;
            return Ok(LoadedModel {
                hull: HullInfo::from_model(&model),
                scene,
                anim: None,
                ground: None,
                sink: Some(parts),
                gun_sprites: Vec::new(),
                // The slicks' oil spots.
                data_effects: self.data_effects.then(|| {
                    std::sync::Arc::new(opensh_fxdata::data_effects::DataEffectSet::load(
                        &self.vfs,
                        &mut self.cache,
                    ))
                }),
                wake_foam: opensh_app::foam::WakeFoam::default(),
                wake_strip: None,
                bow_spray: None,
                hull_spray: None,
            });
        }
        let start = Instant::now();
        let UnitScene {
            model,
            scene,
            instances,
        } = load_unit_scene(&self.vfs, &mut self.cache, path, &self.options)?;
        let anim = Animator::new(&model, instances);
        let hull = HullInfo::from_model(&model);
        eprintln!(
            "loaded {path}: {} parts, {} triangles, {} meshes, {} textures, {} clips in {:.2?}",
            model.parts.len(),
            model.triangle_count(),
            scene.meshes.len(),
            scene.textures.len(),
            anim.as_ref().map_or(0, |a| a.names().count()),
            start.elapsed()
        );
        tracing::info!(
            "{path}: {} funnel(s) found for smoke {:?}, fire at {}",
            hull.funnels.len(),
            hull.funnels,
            hull.fire
        );
        let gun_sprites = if self.gunfire {
            opensh_fxdata::combat_sprites::load_sprites(&self.vfs, &mut self.cache)
        } else {
            Vec::new()
        };
        let (wake_foam, wake_strip) = if self.wake {
            let data = crate::wake_data::load(&self.vfs, &mut self.cache, path);
            let strip = data.as_ref().and_then(|d| d.hull_strip());
            (crate::wake_data::foam(&self.vfs, data.as_ref()), strip)
        } else {
            (opensh_app::foam::WakeFoam::default(), None)
        };
        Ok(LoadedModel {
            scene,
            anim,
            hull,
            ground: None,
            sink: None,
            gun_sprites,
            data_effects: self.data_effects.then(|| {
                std::sync::Arc::new(opensh_fxdata::data_effects::DataEffectSet::load(
                    &self.vfs,
                    &mut self.cache,
                ))
            }),
            wake_foam,
            wake_strip,
            bow_spray: if self.wake {
                opensh_fxdata::ship_spray::bow_spray(&opensh_fxdata::ship_spray::read(
                    &self.vfs, path,
                ))
            } else {
                None
            },
            hull_spray: if self.wake {
                let mut book = opensh_fxdata::ship_spray::HullSprayBook::default();
                book.add(&self.vfs, path).map(|id| (book, id))
            } else {
                None
            },
        })
    }
}

fn search<'a>(paths: &'a [String], lower: &[String], query: &str) -> Vec<&'a str> {
    let terms: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    paths
        .iter()
        .zip(lower)
        .filter(|(_, l)| terms.iter().all(|t| l.contains(t.as_str())))
        .map(|(p, _)| p.as_str())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_terms_case_insensitive() {
        let paths: Vec<String> = [
            "data/Sea/Ship_A/Ship_A.dat",
            "data/Submarine/Boat7/Boat7.dat",
        ]
        .map(String::from)
        .to_vec();
        let lower: Vec<String> = paths.iter().map(|p| p.to_lowercase()).collect();
        assert_eq!(search(&paths, &lower, "").len(), 2);
        assert_eq!(
            search(&paths, &lower, "BOAT"),
            ["data/Submarine/Boat7/Boat7.dat"]
        );
        assert_eq!(
            search(&paths, &lower, "sea a.dat"),
            ["data/Sea/Ship_A/Ship_A.dat"]
        );
        assert!(search(&paths, &lower, "sea boat").is_empty());
    }
}
