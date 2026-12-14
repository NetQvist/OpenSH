//! Texture resolution and caching (`notes/formats/dat/README.md`, "External texture lookup").
//!
//! A material names a bare `.tga` file. Lookup order: the texture embedded right after the
//! material; the model's own folder; `data/Textures/TNormal/tex/`; the same name embedded
//! by another material of the same file; `data/Textures/TLowRes/tex/`;
//! a texture embedded under the same name in any `.dat` (global index, built on first need).
//! Decoded images are cached by their source, so shared textures are decoded once while they
//! stay in the cache; the cache is capped by bytes ([`TEXTURE_CACHE_BYTES`], least recently
//! used out first), so a long session does not keep every texture it ever drew. A texture
//! dropped from the cache but still held by a model is handed out again (one copy, not a
//! second decode), so models built from the same library share their images and a scene
//! uploads each one once.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock, Weak};

use opensh_formats::{scene, tga};
use opensh_vfs::Vfs;

use crate::lru::ByteLru;

/// Default cap of the decoded textures kept (RGBA bytes). *Our choice*: holds the textures
/// shared between the units in view; the GPU keeps its own copies.
pub const TEXTURE_CACHE_BYTES: usize = 24 << 20;

/// Folders searched after the model's own folder, in order.
pub const TEXTURE_FOLDERS: [&str; 2] = ["data/Textures/TNormal/tex", LOW_RES_FOLDER];

/// The low-resolution texture folder (the last folder searched).
const LOW_RES_FOLDER: &str = "data/Textures/TLowRes/tex";

/// A decoded texture: RGBA8, rows top to bottom (UV (0,0) = top-left).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureAsset {
    /// The name it was resolved from (as written in the material).
    pub name: String,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width × height × 4` bytes.
    pub rgba: Vec<u8>,
}

/// Where a texture came from (cache key and diagnostics).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TextureSource {
    /// A file, by normalised virtual path.
    File(String),
    /// Embedded in a `.dat` (normalised virtual path) under a name (lower case).
    Embedded {
        /// The `.dat` file.
        dat: String,
        /// The texture name.
        name: String,
    },
}

/// Resolves and caches textures for all models.
#[derive(Debug)]
pub struct TextureLibrary {
    decoded: ByteLru<TextureSource, Arc<TextureAsset>>,
    /// Every texture decoded, while anyone holds it (entries whose texture is gone are
    /// pruned as the map grows).
    live: HashMap<TextureSource, Weak<TextureAsset>>,
    /// `live`'s length after its last pruning.
    live_pruned: usize,
    /// Sources that did not decode (not tried again).
    failed: HashSet<TextureSource>,
    /// Textures decoded so far.
    decoded_total: usize,
    /// Lower-case texture name → `.dat` that embeds it (first in path order); built on
    /// first use, shared with the libraries [`TextureLibrary::fork`] made.
    embedded_index: Arc<OnceLock<HashMap<String, String>>>,
    /// Names that could not be resolved (lower case), for reporting.
    missing: Vec<String>,
}

impl Default for TextureLibrary {
    fn default() -> Self {
        Self {
            decoded: ByteLru::new(TEXTURE_CACHE_BYTES),
            live: HashMap::new(),
            live_pruned: 0,
            failed: HashSet::new(),
            decoded_total: 0,
            embedded_index: Arc::default(),
            missing: Vec::new(),
        }
    }
}

impl TextureLibrary {
    /// An empty library sharing this one's embedded-texture index (built once by whichever
    /// first needs it), for a worker thread's cache ([`crate::AssetCache::fork`]).
    pub fn fork(&self) -> Self {
        Self {
            embedded_index: self.embedded_index.clone(),
            ..Self::default()
        }
    }

    /// An empty library.
    pub fn new() -> Self {
        Self::default()
    }

    /// Resolves `name` for a material of the `.dat` at `dat_path`. `embedded` is the texture
    /// stored right after the material, if any (it is preferred and cached under its name).
    pub fn resolve(
        &mut self,
        vfs: &Vfs,
        name: &str,
        dat_path: &str,
        embedded: Option<&[u8]>,
    ) -> Option<Arc<TextureAsset>> {
        self.resolve_with_file_copy(vfs, name, dat_path, embedded, None)
    }

    /// [`Self::resolve`], where `file_copy` is the same name embedded elsewhere in the same
    /// `.dat` (another material embeds it). That copy is taken before the low-resolution
    /// folder (`data/Textures/TLowRes/tex/`), after the model's folder and `TNormal`, so a
    /// mod's replacement there still wins: the stock rooms embed 512×512 textures and light
    /// maps once and name them again elsewhere, and the low-res folder holds 256×256 copies.
    pub fn resolve_with_file_copy(
        &mut self,
        vfs: &Vfs,
        name: &str,
        dat_path: &str,
        embedded: Option<&[u8]>,
        file_copy: Option<&[u8]>,
    ) -> Option<Arc<TextureAsset>> {
        if name.is_empty() {
            return None;
        }
        let lower = name.to_lowercase();
        if let Some(bytes) = embedded.filter(|b| !b.is_empty()) {
            let source = TextureSource::Embedded {
                dat: opensh_vfs::normalise(dat_path),
                name: lower,
            };
            return self.decode_cached(source, name, || Some(bytes.to_vec()));
        }
        // The name as stored, then without blanks round its stem (a mod iceberg names
        // `iceberg .tga`, the file is `iceberg.tga`; `notes/formats/dat/README.md`, "External texture lookup").
        let tidy = tidy_name(name);
        let names = std::iter::once(name).chain(tidy.as_deref().filter(|t| *t != name));
        for candidate in names {
            if let Some(found) = self.lookup(vfs, candidate, dat_path, file_copy) {
                return found;
            }
        }
        if !self.missing.contains(&lower) {
            tracing::warn!("texture not found: {name} (for {dat_path})");
            self.missing.push(lower);
        }
        None
    }

    /// Looks `name` up as a file (the model's folder, the texture folders), then in the
    /// embedded index. `None` if no source has it; `Some(None)` if one does but it fails
    /// to decode.
    fn lookup(
        &mut self,
        vfs: &Vfs,
        name: &str,
        dat_path: &str,
        file_copy: Option<&[u8]>,
    ) -> Option<Option<Arc<TextureAsset>>> {
        let lower = name.to_lowercase();
        let dir = dat_path.rsplit_once(['/', '\\']).map_or("", |(d, _)| d);
        let mut folders = vec![dir];
        folders.extend(TEXTURE_FOLDERS);
        for folder in folders {
            if folder == LOW_RES_FOLDER
                && let Some(bytes) = file_copy.filter(|b| !b.is_empty())
            {
                let source = TextureSource::Embedded {
                    dat: opensh_vfs::normalise(dat_path),
                    name: lower.clone(),
                };
                return Some(self.decode_cached(source, name, || Some(bytes.to_vec())));
            }
            let path = format!("{folder}/{name}");
            if vfs.exists(&path) {
                let source = TextureSource::File(opensh_vfs::normalise(&path));
                return Some(self.decode_cached(source, name, || vfs.read(&path).ok()));
            }
        }
        let dat = self.embedded_index(vfs).get(&lower).cloned()?;
        let source = TextureSource::Embedded {
            dat: dat.clone(),
            name: lower.clone(),
        };
        Some(self.decode_cached(source, name, || {
            let data = vfs.read(&dat).ok()?;
            let found = scene::embedded_textures(&data).ok()?;
            found
                .into_iter()
                .find(|(n, _)| n.to_lowercase() == lower)
                .map(|(_, b)| b.to_vec())
        }))
    }

    /// Texture names that could not be resolved so far (lower case).
    pub fn missing(&self) -> &[String] {
        &self.missing
    }

    /// Number of textures decoded so far (a texture dropped from the cache and needed again
    /// counts again).
    pub fn decoded_count(&self) -> usize {
        self.decoded_total
    }

    /// Decoded bytes held now.
    pub fn cached_bytes(&self) -> usize {
        self.decoded.bytes()
    }

    /// Sets the cap of the decoded textures kept (bytes).
    pub fn set_capacity(&mut self, bytes: usize) {
        self.decoded.set_capacity(bytes);
    }

    fn decode_cached(
        &mut self,
        source: TextureSource,
        name: &str,
        bytes: impl FnOnce() -> Option<Vec<u8>>,
    ) -> Option<Arc<TextureAsset>> {
        if let Some(hit) = self.decoded.get(&source) {
            return Some(hit);
        }
        if let Some(held) = self.live.get(&source).and_then(Weak::upgrade) {
            let bytes = held.rgba.len();
            self.decoded.insert(source, held.clone(), bytes);
            return Some(held);
        }
        if self.failed.contains(&source) {
            return None;
        }
        let _tag = opensh_memtrack::scope(opensh_memtrack::Tag::TEXTURES);
        let result = bytes().and_then(|b| match tga::decode(&b) {
            Ok(img) => Some(Arc::new(TextureAsset {
                name: name.to_string(),
                width: img.width,
                height: img.height,
                rgba: img.rgba,
            })),
            Err(e) => {
                tracing::warn!("texture {name} ({source:?}) does not decode: {e}");
                None
            }
        });
        match &result {
            Some(t) => {
                self.decoded_total += 1;
                self.remember(&source, t);
                self.decoded.insert(source, t.clone(), t.rgba.len());
            }
            None => {
                self.failed.insert(source);
            }
        }
        result
    }

    /// Notes `t` as live under `source`; drops the entries of textures no one holds any
    /// more whenever the map has doubled since the last time.
    fn remember(&mut self, source: &TextureSource, t: &Arc<TextureAsset>) {
        self.live.insert(source.clone(), Arc::downgrade(t));
        if self.live.len() >= 2 * self.live_pruned.max(64) {
            self.live.retain(|_, w| w.strong_count() > 0);
            self.live_pruned = self.live.len();
        }
    }

    /// Builds (once) the index of textures embedded in any `.dat`.
    fn embedded_index(&self, vfs: &Vfs) -> &HashMap<String, String> {
        self.embedded_index.get_or_init(|| {
            let mut index = HashMap::new();
            for e in vfs.files_with_extension("dat") {
                let Ok(data) = vfs.read(&e.path) else {
                    continue;
                };
                let Ok(found) = scene::embedded_textures(&data) else {
                    continue;
                };
                for (name, _) in found {
                    index
                        .entry(name.to_lowercase())
                        .or_insert_with(|| opensh_vfs::normalise(&e.path));
                }
            }
            tracing::debug!("embedded texture index: {} names", index.len());
            index
        })
    }
}

/// `name` with blanks trimmed round its stem and extension, if that changes it.
fn tidy_name(name: &str) -> Option<String> {
    let tidy = match name.rsplit_once('.') {
        Some((stem, ext)) => format!("{}.{}", stem.trim(), ext.trim()),
        None => name.trim().to_string(),
    };
    (tidy != name).then_some(tidy)
}

#[cfg(test)]
mod tests {
    use super::{TextureLibrary, tidy_name};
    use std::sync::Arc;

    /// An uncompressed 32-bit 2×2 TGA.
    fn tga() -> Vec<u8> {
        let mut b = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 32, 8];
        b.extend(std::iter::repeat_n([10, 20, 30, 255], 4).flatten());
        b
    }

    #[test]
    fn a_texture_still_held_is_shared_after_it_left_the_cache() {
        let root = std::env::temp_dir().join(format!("opensh-texlib-{}", std::process::id()));
        let dir = root.join("data/Textures/TNormal/tex");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.tga"), tga()).unwrap();
        std::fs::write(dir.join("b.tga"), tga()).unwrap();
        let vfs = opensh_vfs::Vfs::new([&root]).unwrap();
        let mut lib = TextureLibrary::new();
        lib.set_capacity(0);
        let a = lib.resolve(&vfs, "a.tga", "data/x.dat", None).unwrap();
        let b = lib.resolve(&vfs, "b.tga", "data/x.dat", None).unwrap();
        // `b` pushed `a` out of the zero-byte cache; `a` is still held, so it comes back.
        let again = lib.resolve(&vfs, "a.tga", "data/x.dat", None).unwrap();
        assert!(Arc::ptr_eq(&a, &again));
        assert_eq!(lib.decoded_count(), 2);
        // Once no one holds it, it is decoded anew.
        drop((a, again));
        let _ = lib.resolve(&vfs, "b.tga", "data/x.dat", None);
        let _ = lib.resolve(&vfs, "a.tga", "data/x.dat", None).unwrap();
        assert_eq!(lib.decoded_count(), 3);
        drop(b);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn blanks_round_the_stem_are_trimmed() {
        assert_eq!(tidy_name("iceberg .tga").as_deref(), Some("iceberg.tga"));
        assert_eq!(tidy_name(" hull.tga ").as_deref(), Some("hull.tga"));
        assert_eq!(tidy_name("hull.tga"), None);
        assert_eq!(tidy_name("two words.tga"), None);
    }
}
