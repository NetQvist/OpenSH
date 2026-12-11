//! The viewer's model library: the data roots, the list of every model file (`.dat`) in
//! them, substring search over that list, and loading one model or unit as a render scene.

use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use opensh_assets::{AssetCache, UnitOptions, load_unit};
use opensh_render::SceneDesc;
use opensh_render::import::SceneImporter;
use opensh_vfs::Vfs;

use crate::Args;

/// Data roots plus a shared asset cache (textures and parsed files are reused across loads).
#[derive(Debug)]
pub struct ModelLibrary {
    vfs: Vfs,
    cache: AssetCache,
    options: UnitOptions,
    /// Virtual paths of all `.dat` files, sorted.
    paths: Vec<String>,
    /// Lower-case copies of `paths` for searching.
    lower: Vec<String>,
}

impl ModelLibrary {
    /// Opens the data roots from `--data` or `OPENSH_DATA`; `None` when neither is given.
    pub fn open(args: &Args) -> Result<Option<Self>> {
        let mut roots = args.data.clone();
        if roots.is_empty() {
            match std::env::var_os("OPENSH_DATA") {
                Some(r) => roots.push(PathBuf::from(r)),
                None => return Ok(None),
            }
        }
        let vfs = Vfs::new(roots).context("opening data roots")?;
        let paths: Vec<String> = vfs
            .files_with_extension("dat")
            .into_iter()
            .map(|e| e.path.clone())
            .collect();
        let lower = paths.iter().map(|p| p.to_lowercase()).collect();
        Ok(Some(Self {
            vfs,
            cache: AssetCache::new(),
            options: UnitOptions {
                date: args.date,
                loadout: args.loadout.clone(),
                ..UnitOptions::default()
            },
            paths,
            lower,
        }))
    }

    /// Number of model files.
    pub fn len(&self) -> usize {
        self.paths.len()
    }

    /// Paths containing every whitespace-separated term of `query` (case-insensitive), in
    /// path order. An empty query matches everything.
    pub fn search(&self, query: &str) -> Vec<&str> {
        search(&self.paths, &self.lower, query)
    }

    /// Loads a model or unit (equipment from its `.eqp` mounted) as a scene.
    pub fn load(&mut self, path: &str) -> Result<SceneDesc> {
        let start = Instant::now();
        let model = load_unit(&self.vfs, &mut self.cache, path, &self.options)
            .with_context(|| format!("loading {path}"))?;
        if model.parts.is_empty() {
            bail!("{path} has no visible geometry");
        }
        let missing = self.cache.textures.missing();
        if !missing.is_empty() {
            tracing::warn!("missing textures so far: {missing:?}");
        }
        let mut importer = SceneImporter::new();
        importer.add_model(&model, glam::Mat4::IDENTITY);
        let scene = importer.finish();
        eprintln!(
            "loaded {path}: {} parts, {} triangles, {} meshes, {} textures in {:.2?}",
            model.parts.len(),
            model.triangle_count(),
            scene.meshes.len(),
            scene.textures.len(),
            start.elapsed()
        );
        Ok(scene)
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
