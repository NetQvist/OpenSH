//! Victory pennants on the player's boat: one per kill of the patrol, on the tower's
//! pennant points, raised in base (`documentation/rendering/moving-parts.md`, "Pennants";
//! the models: [`opensh_assets::pennants`]).
//!
//! The pennant models load when first flown (a few small meshes); each frame
//! [`World::draw_list`](super::World::draw_list) puts the flown ones on the model's points,
//! and [`World::pose_morphs`](super::World::pose_morphs) waves them: each pennant's own
//! morph loop on game time ([`PennantModels::pose_morphs`], as the ships' flags).

use std::collections::HashMap;

use glam::Mat4;
use opensh_assets::AssetCache;
use opensh_assets::pennants::{self, PennantKind};
use opensh_render::import::SceneImporter;
use opensh_render::{DrawInstance, Renderer, UploadedScene};
use opensh_sim::state::UnitId;
use opensh_vfs::Vfs;

use super::morphs::MorphRigs;

/// The pennants a frame flies.
#[derive(Debug, Clone, Copy)]
pub struct PennantsPose<'a> {
    /// The boat.
    pub unit: UnitId,
    /// Pennant model names, in point order.
    pub names: &'a [String],
}

/// The pennant models loaded so far.
#[derive(Debug, Default)]
pub struct PennantModels {
    /// The library's pennant names (read once).
    names: Option<Vec<String>>,
    /// Per name its uploaded model and its morph (`None`: it failed).
    scenes: HashMap<String, Option<(UploadedScene, MorphRigs)>>,
}

impl PennantModels {
    /// The pennant a kill of `kind` and `tonnage` flies (`None` without the models: stock
    /// and GWX).
    pub fn choose(
        &mut self,
        vfs: &Vfs,
        cache: &mut AssetCache,
        kind: PennantKind,
        tonnage: f64,
    ) -> Option<String> {
        let names = self
            .names
            .get_or_insert_with(|| pennants::pennant_names(vfs, cache));
        pennants::choose(names, kind, tonnage).map(str::to_string)
    }

    /// Loads the models of `names` not loaded yet.
    pub fn prepare(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        cache: &mut AssetCache,
        names: &[String],
    ) {
        for name in names {
            if self.scenes.contains_key(name) {
                continue;
            }
            let scene = pennants::pennant_model(vfs, cache, name)
                .map_err(anyhow::Error::from)
                .and_then(|m| {
                    let mut importer = SceneImporter::new();
                    let placed = importer.add_model(&m, Mat4::IDENTITY);
                    let mut rigs = MorphRigs::of(&m, &[], Vec::new(), &importer, &placed.parts);
                    let scene = renderer.upload_scene(&importer.finish())?;
                    rigs.upload(renderer, &scene);
                    Ok((scene, rigs))
                })
                .inspect_err(|e| tracing::warn!("pennant {name}: {e:#}"))
                .ok();
            self.scenes.insert(name.clone(), scene);
        }
    }

    /// Appends the pennants `names` on `points` (node, rest model-space transform) of a
    /// model at `transform`, each point moved by `motion(node)` (the pennant line's).
    pub fn push(
        &self,
        out: &mut Vec<DrawInstance>,
        points: &[(usize, Mat4)],
        names: &[String],
        transform: Mat4,
        motion: impl Fn(usize) -> Mat4,
    ) {
        for ((node, point), name) in points.iter().zip(names) {
            if let Some(Some((scene, _))) = self.scenes.get(name) {
                super::push_scene(out, scene, transform * motion(*node) * *point);
            }
        }
    }

    /// Poses the loaded pennants' morphs at game time `now` (s): each its own loop (the
    /// pennant meshes' tracks in the flag library), whether flown or not (a handful of
    /// small meshes), so a pennant flown again waves from the game time then.
    pub fn pose_morphs(&self, renderer: &mut Renderer, now: f64) {
        for (_, rigs) in self.scenes.values().flatten() {
            rigs.pose_loops(renderer, now);
        }
    }

    /// Frees the uploaded models.
    pub fn release(self, renderer: &mut Renderer) {
        for (s, mut rigs) in self.scenes.into_values().flatten() {
            rigs.release(renderer);
            renderer.release_scene(s);
        }
    }
}
