//! The land sites drawn (`documentation/rendering/land-sites.md`): every land site of
//! the snapshot ([`opensh_sim::land::LandSiteView`]: coast batteries, flak sites,
//! searchlights and the structures, houses and lighthouses, of the campaign's land layer)
//! with its class's model from the data (`data/Land/<F>/<F>.dat`) assembled as a unit's
//! (its `.eqp` equipment for the mission's date and the site's `Loadout`, so the guns
//! drawn are the guns it fires), its origin on the ground where the site stands, turned to
//! the layer's heading. The guns are rigged as ships' ([`crate::world::guns::GunRig`]):
//! they train and elevate onto the boat the site fires at and flash from their muzzles.
//! The models load on the render thread the first time a site of their class and loadout
//! is listed (a few small classes per patrol) and stay until the mission ends; a model
//! that does not load is not drawn (logged once). A destroyed site keeps its model (the
//! data has no wreck for land units).

use std::collections::HashMap;

use glam::{DVec3, Mat4};
use opensh_assets::{AssetCache, UnitOptions, load_unit};
use opensh_render::import::SceneImporter;
use opensh_render::{DrawInstance, Renderer, UploadedScene};
use opensh_sim::land::LandSiteView;
use opensh_sim::pose::pose_rotation;
use opensh_vfs::Vfs;

use crate::world::guns::{GunAims, GunRig, pose_instances};

/// A site's model transform for a frame with `origin`: on its ground, turned to its
/// compass heading (the model's nose along −Z at heading 0, as the units'; the pose of
/// [`crate::world::guns::site_pose`]).
pub fn site_transform(site: &LandSiteView, origin: DVec3) -> Mat4 {
    Mat4::from_rotation_translation(
        pose_rotation(site.heading, 0.0, 0.0),
        (site.position - origin).as_vec3(),
    )
}

/// A land class's model as drawn: its scene and its gun mounts.
#[derive(Debug)]
struct SiteModel {
    scene: UploadedScene,
    guns: Vec<GunRig>,
}

/// The model key of a site: its `.dat` path and loadout.
type Key = (String, Option<String>);

fn key(site: &LandSiteView) -> Key {
    (site.model.clone(), site.loadout.clone())
}

/// A land site's model as drawn: assembled as a unit's, with its equipment for `date`
/// (`YYYYMMDD`) and the site's loadout (the guns it fires).
pub fn site_model(
    vfs: &Vfs,
    cache: &mut AssetCache,
    site: &LandSiteView,
    date: Option<u32>,
) -> anyhow::Result<opensh_assets::Model> {
    let options = UnitOptions {
        date,
        loadout: site.loadout.clone(),
        ..UnitOptions::default()
    };
    let m = load_unit(vfs, cache, &site.model, &options)?;
    anyhow::ensure!(!m.parts.is_empty(), "{} has no geometry", site.model);
    Ok(m)
}

/// The land sites' models by `.dat` path and loadout (`None`: failed to load).
#[derive(Debug, Default)]
pub struct SiteModels {
    models: HashMap<Key, Option<SiteModel>>,
}

impl SiteModels {
    /// Loads the models of `sites` not tried yet (equipment for `date`, `YYYYMMDD`).
    pub fn prepare(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        cache: &mut AssetCache,
        sites: &[LandSiteView],
        date: Option<u32>,
    ) {
        for s in sites {
            let k = key(s);
            if self.models.contains_key(&k) {
                continue;
            }
            let model = site_model(vfs, cache, s, date).and_then(|m| {
                let mut importer = SceneImporter::new();
                let placed = importer.add_model(&m, Mat4::IDENTITY);
                let guns = GunRig::of(&m, &placed.parts);
                let scene = renderer.upload_scene(&importer.finish())?;
                Ok(SiteModel { scene, guns })
            });
            let model = match model {
                Ok(m) => Some(m),
                Err(e) => {
                    tracing::info!("land site model {}: {e:#}", s.model);
                    None
                }
            };
            self.models.insert(k, model);
        }
    }

    /// The gun mounts of `site`'s model (empty while it is not loaded).
    pub fn rigs(&self, site: &LandSiteView) -> &[GunRig] {
        self.models
            .get(&key(site))
            .and_then(Option::as_ref)
            .map_or(&[], |m| &m.guns)
    }

    /// The draw instances of `sites` for a frame with `origin`, their guns at their lays
    /// in `aims` (`None`: at rest).
    pub fn draw(
        &self,
        sites: &[LandSiteView],
        origin: DVec3,
        aims: Option<&GunAims>,
        out: &mut Vec<DrawInstance>,
    ) {
        for s in sites {
            let Some(Some(model)) = self.models.get(&key(s)) else {
                continue;
            };
            let t = site_transform(s, origin);
            let first = out.len();
            let rest = &model.scene.instances;
            out.extend(rest.iter().map(|i| DrawInstance {
                transform: t * i.transform,
                ..*i
            }));
            if let Some(lays) = aims.and_then(|a| a.of_site(s.site)) {
                pose_instances(out, first, rest, &model.guns, lays, t);
            }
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
        for m in self.models.into_values().flatten() {
            renderer.release_scene(m.scene);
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
