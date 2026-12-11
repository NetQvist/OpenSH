//! Building a renderer scene from a unit.

use std::time::Instant;

use anyhow::{Context, Result, bail};
use opensh_assets::{AssetCache, Model, UnitOptions, load_unit};
use opensh_render::SceneDesc;
use opensh_render::import::{ModelInstances, SceneImporter};
use opensh_vfs::Vfs;

/// A unit loaded and imported as a scene.
#[derive(Debug)]
pub struct UnitScene {
    pub model: Model,
    pub scene: SceneDesc,
    /// Where the model's parts sit in `scene.instances` (for animation).
    pub instances: ModelInstances,
}

/// Loads a model or unit (equipment from its `.eqp` mounted) and imports it at the origin.
/// Logs missing textures; fails when nothing is visible.
pub fn load_unit_scene(
    vfs: &Vfs,
    cache: &mut AssetCache,
    path: &str,
    options: &UnitOptions,
) -> Result<UnitScene> {
    let start = Instant::now();
    let model = load_unit(vfs, cache, path, options).with_context(|| format!("loading {path}"))?;
    if model.parts.is_empty() {
        bail!("{path} has no visible geometry");
    }
    let missing = cache.textures.missing();
    if !missing.is_empty() {
        tracing::warn!("missing textures so far: {missing:?}");
    }
    let mut importer = SceneImporter::new();
    let instances = importer.add_model(&model, glam::Mat4::IDENTITY);
    let scene = importer.finish();
    tracing::debug!("imported {path} in {:.2?}", start.elapsed());
    Ok(UnitScene {
        model,
        scene,
        instances,
    })
}
