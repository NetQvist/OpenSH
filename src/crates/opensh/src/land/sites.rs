//! The land defences drawn (`documentation/rendering/land-sites.md`): every land site of
//! the snapshot ([`opensh_sim::land::LandSiteView`]: coast batteries, flak sites,
//! searchlights of the campaign's land layer) with its class's model from the data
//! (`data/Land/<F>/<F>.dat`), its origin on the ground where the site stands. The models
//! load on the render thread the first time a site of their class is listed (a few small
//! classes per patrol) and stay until the mission ends; a model that does not load is not
//! drawn (logged once). A destroyed site keeps its model (the data has no wreck for land
//! units).

use std::collections::HashMap;

use glam::{DVec3, Mat4};
use opensh_assets::AssetCache;
use opensh_render::{DrawInstance, Renderer, UploadedScene};
use opensh_sim::land::LandSiteView;
use opensh_vfs::Vfs;

/// The land sites' models by `.dat` path (`None`: failed to load).
#[derive(Debug, Default)]
pub struct SiteModels {
    models: HashMap<String, Option<UploadedScene>>,
}

impl SiteModels {
    /// Loads the models of `sites` not tried yet.
    pub fn prepare(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        cache: &mut AssetCache,
        sites: &[LandSiteView],
    ) {
        for s in sites {
            if self.models.contains_key(&s.model) {
                continue;
            }
            let scene = crate::hazards::file_model(vfs, cache, &s.model)
                .and_then(|m| crate::hazards::upload(renderer, &m));
            let scene = match scene {
                Ok(scene) => Some(scene),
                Err(e) => {
                    tracing::info!("land site model {}: {e:#}", s.model);
                    None
                }
            };
            self.models.insert(s.model.clone(), scene);
        }
    }

    /// The draw instances of `sites` for a frame with `origin`.
    pub fn draw(&self, sites: &[LandSiteView], origin: DVec3, out: &mut Vec<DrawInstance>) {
        for s in sites {
            let Some(Some(scene)) = self.models.get(&s.model) else {
                continue;
            };
            let t = Mat4::from_translation((s.position - origin).as_vec3());
            out.extend(scene.instances.iter().map(|i| DrawInstance {
                transform: t * i.transform,
                ..*i
            }));
        }
    }

    /// Number of models loaded.
    pub fn len(&self) -> usize {
        self.models.values().flatten().count()
    }

    /// No model loaded.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Frees the uploaded models.
    pub fn release(self, renderer: &mut Renderer) {
        for scene in self.models.into_values().flatten() {
            renderer.release_scene(scene);
        }
    }
}
