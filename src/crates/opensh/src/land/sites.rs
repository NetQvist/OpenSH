//! The land sites drawn (`documentation/rendering/land-sites.md`): every land site of
//! the snapshot ([`opensh_sim::land::LandSiteView`]: coast batteries, flak sites,
//! searchlights and the structures, houses and lighthouses, of the campaign's land layer)
//! with its class's model from the data (`data/Land/<F>/<F>.dat`), its origin on the
//! ground where the site stands, turned to the layer's heading. The models
//! load on the render thread the first time a site of their class is listed (a few small
//! classes per patrol) and stay until the mission ends; a model that does not load is not
//! drawn (logged once). A destroyed site keeps its model (the data has no wreck for land
//! units).

use std::collections::HashMap;

use glam::{DVec3, Mat4, Quat};
use opensh_assets::AssetCache;
use opensh_render::{DrawInstance, Renderer, UploadedScene};
use opensh_sim::land::LandSiteView;
use opensh_vfs::Vfs;

/// A site's model transform for a frame with `origin`: on its ground, turned to its
/// compass heading (the model's nose along −Z at heading 0, as the units').
pub fn site_transform(site: &LandSiteView, origin: DVec3) -> Mat4 {
    Mat4::from_rotation_translation(
        Quat::from_rotation_y(-site.heading as f32),
        (site.position - origin).as_vec3(),
    )
}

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
            let t = site_transform(s, origin);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_turns_to_its_heading() {
        let site = LandSiteView {
            position: DVec3::new(100.0, 4.0, -50.0),
            heading: std::f64::consts::FRAC_PI_2,
            ..LandSiteView::default()
        };
        let t = site_transform(&site, DVec3::new(100.0, 0.0, -50.0));
        // Heading east: the model's nose (−Z) points along +X (east).
        let nose = t.transform_vector3(glam::Vec3::NEG_Z);
        assert!((nose - glam::Vec3::X).length() < 1e-5, "{nose}");
        assert!((t.w_axis.truncate() - glam::Vec3::new(0.0, 4.0, 0.0)).length() < 1e-5);
    }
}
