//! Texture resolution and caching (`notes/formats/dat/README.md`, "External texture lookup").
//!
//! A material names a bare `.tga` file. Lookup order: the texture embedded right after the
//! material; the model's own folder; `data/Textures/TNormal/tex/`; the same name embedded
//! by another material of the same file; `data/Textures/TLowRes/tex/`;
//! a texture embedded under the same name in any `.dat` (global index, built on first need).
//! Decoded images are cached by their source, so shared textures are decoded once while they
//! stay in the cache; the cache is capped by bytes ([`TEXTURE_CACHE_BYTES`], least recently
//! used out first), so a long session does not keep every texture it ever drew. A texture
//! still held by a model is handed out again by any library of the process (one copy, not a
//! second decode), even after it left the cache it was decoded through, so models built
//! from different caches share their images and a scene uploads each one once.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock, Weak};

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

/// A texture a material asks for, for [`TextureLibrary::prefetch`] (the arguments of
/// [`TextureLibrary::resolve_with_file_copy`]).
#[derive(Debug, Clone, Copy)]
pub struct TextureRequest<'a> {
    /// The name as written in the material.
    pub name: &'a str,
    /// The `.dat` of the material.
    pub dat_path: &'a str,
    /// The texture stored right after the material, if any.
    pub embedded: Option<&'a [u8]>,
    /// The same name embedded elsewhere in the same `.dat`, if any.
    pub file_copy: Option<&'a [u8]>,
}

/// How to read a located texture's bytes.
#[derive(Debug)]
enum Fetch<'a> {
    /// Stored in the model file at hand.
    Bytes(&'a [u8]),
    /// A file, by virtual path.
    File(String),
    /// Embedded in another `.dat` under `name` (lower case).
    Embedded { dat: String, name: String },
}

impl Fetch<'_> {
    /// The texture's file bytes (`None` if they cannot be read).
    fn bytes(&self, vfs: &Vfs) -> Option<Vec<u8>> {
        match self {
            Fetch::Bytes(b) => Some(b.to_vec()),
            Fetch::File(path) => vfs.read(path).ok(),
            Fetch::Embedded { dat, name } => {
                let data = vfs.read(dat).ok()?;
                let found = scene::embedded_textures(&data).ok()?;
                found
                    .into_iter()
                    .find(|(n, _)| n.to_lowercase() == *name)
                    .map(|(_, b)| b.to_vec())
            }
        }
    }
}

/// Decodes a texture's bytes (`None`, logged, if they do not decode).
fn decode(source: &TextureSource, name: &str, bytes: Option<Vec<u8>>) -> Option<TextureAsset> {
    let _tag = opensh_memtrack::scope(opensh_memtrack::Tag::TEXTURES);
    match tga::decode(&bytes?) {
        Ok(img) => Some(TextureAsset {
            name: name.to_string(),
            width: img.width,
            height: img.height,
            rgba: img.rgba,
        }),
        Err(e) => {
            tracing::warn!("texture {name} ({source:?}) does not decode: {e}");
            None
        }
    }
}

/// Resolves and caches textures for all models.
#[derive(Debug)]
pub struct TextureLibrary {
    decoded: ByteLru<TextureSource, Arc<TextureAsset>>,
    /// Sources that did not decode (not tried again).
    failed: HashSet<TextureSource>,
    /// Textures decoded so far.
    decoded_total: usize,
    /// Names that could not be resolved (lower case), for reporting.
    missing: Vec<String>,
}

impl Default for TextureLibrary {
    fn default() -> Self {
        Self {
            decoded: ByteLru::new(TEXTURE_CACHE_BYTES),
            failed: HashSet::new(),
            decoded_total: 0,
            missing: Vec::new(),
        }
    }
}

impl TextureLibrary {
    /// An empty library, for a worker thread's cache ([`crate::AssetCache::fork`]); the
    /// embedded-texture index and the held textures are shared by every library of the
    /// process anyway.
    pub fn fork(&self) -> Self {
        Self::default()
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
        let Some((source, fetch)) = self.locate(vfs, name, dat_path, embedded, file_copy) else {
            let lower = name.to_lowercase();
            if !name.is_empty() && !self.missing.contains(&lower) {
                tracing::warn!("texture not found: {name} (for {dat_path})");
                self.missing.push(lower);
            }
            return None;
        };
        if let Some(known) = self.known(vfs, &source) {
            return known;
        }
        let decoded = decode(&source, name, fetch.bytes(vfs));
        self.store(vfs, source, decoded)
    }

    /// Decodes the textures of `requests` not decoded yet on up to all cores (each worker
    /// reading and decoding the next one) and adds them in request order, so the
    /// [`Self::resolve_with_file_copy`] calls that follow find them: for a model with many
    /// large textures (a boat's room) whose builder resolves them one at a time. Returns
    /// the textures found; hold them while the model is built (the byte cap may drop them
    /// from the cache, a held one is still handed out). Names that do not resolve are
    /// skipped here (the resolve logs them).
    pub fn prefetch(
        &mut self,
        vfs: &Vfs,
        requests: &[TextureRequest<'_>],
    ) -> Vec<Arc<TextureAsset>> {
        let mut held = Vec::new();
        let mut todo: Vec<(TextureSource, &str, Fetch<'_>)> = Vec::new();
        for r in requests {
            let Some((source, fetch)) =
                self.locate(vfs, r.name, r.dat_path, r.embedded, r.file_copy)
            else {
                continue;
            };
            match self.known(vfs, &source) {
                Some(Some(t)) => held.push(t),
                Some(None) => {}
                None if todo.iter().any(|(s, _, _)| *s == source) => {}
                None => todo.push((source, r.name, fetch)),
            }
        }
        let threads = opensh_core::parallel::all_cores();
        let decoded = opensh_core::parallel::map(todo.len(), threads, |i| {
            let _tag = opensh_memtrack::scope(opensh_memtrack::Tag::TEXTURES);
            let (source, name, fetch) = &todo[i];
            decode(source, name, fetch.bytes(vfs))
        });
        for ((source, _, _), t) in todo.into_iter().zip(decoded) {
            held.extend(self.store(vfs, source, t));
        }
        held
    }

    /// Where the texture `name` of a material of the `.dat` at `dat_path` comes from
    /// (`embedded`: stored after the material; `file_copy`: the same name embedded
    /// elsewhere in the file), without reading or decoding it; `None` if nothing has it.
    fn locate<'b>(
        &self,
        vfs: &Vfs,
        name: &str,
        dat_path: &str,
        embedded: Option<&'b [u8]>,
        file_copy: Option<&'b [u8]>,
    ) -> Option<(TextureSource, Fetch<'b>)> {
        if name.is_empty() {
            return None;
        }
        if let Some(bytes) = embedded.filter(|b| !b.is_empty()) {
            let source = TextureSource::Embedded {
                dat: opensh_vfs::normalise(dat_path),
                name: name.to_lowercase(),
            };
            return Some((source, Fetch::Bytes(bytes)));
        }
        // The name as stored, then without blanks round its stem (a mod iceberg names
        // `iceberg .tga`, the file is `iceberg.tga`; `notes/formats/dat/README.md`, "External texture lookup").
        let tidy = tidy_name(name);
        let names = std::iter::once(name).chain(tidy.as_deref().filter(|t| *t != name));
        for candidate in names {
            if let Some(found) = self.lookup(vfs, candidate, dat_path, file_copy) {
                return Some(found);
            }
        }
        None
    }

    /// Looks `name` up as a file (the model's folder, the texture folders), then in the
    /// embedded index; `None` if no source has it.
    fn lookup<'b>(
        &self,
        vfs: &Vfs,
        name: &str,
        dat_path: &str,
        file_copy: Option<&'b [u8]>,
    ) -> Option<(TextureSource, Fetch<'b>)> {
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
                    name: lower,
                };
                return Some((source, Fetch::Bytes(bytes)));
            }
            let path = format!("{folder}/{name}");
            if vfs.exists(&path) {
                let source = TextureSource::File(opensh_vfs::normalise(&path));
                return Some((source, Fetch::File(path)));
            }
        }
        let dat = embedded_index(vfs).get()?.get(&lower).cloned()?;
        let source = TextureSource::Embedded {
            dat: dat.clone(),
            name: lower.clone(),
        };
        Some((source, Fetch::Embedded { dat, name: lower }))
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

    /// A texture already decoded from `source` (`Some(None)`: it failed before and is not
    /// tried again); `None` if it must be decoded.
    fn known(&mut self, vfs: &Vfs, source: &TextureSource) -> Option<Option<Arc<TextureAsset>>> {
        if let Some(hit) = self.decoded.get(source) {
            return Some(Some(hit));
        }
        if let Some(held) = live_get(vfs, source) {
            let bytes = held.rgba.len();
            self.decoded.insert(source.clone(), held.clone(), bytes);
            return Some(Some(held));
        }
        self.failed.contains(source).then_some(None)
    }

    /// Keeps a texture decoded from `source` (or notes that it failed).
    fn store(
        &mut self,
        vfs: &Vfs,
        source: TextureSource,
        decoded: Option<TextureAsset>,
    ) -> Option<Arc<TextureAsset>> {
        match decoded {
            Some(t) => {
                let _tag = opensh_memtrack::scope(opensh_memtrack::Tag::TEXTURES);
                let t = Arc::new(t);
                self.decoded_total += 1;
                live_put(vfs, &source, &t);
                let bytes = t.rgba.len();
                self.decoded.insert(source, t.clone(), bytes);
                Some(t)
            }
            None => {
                self.failed.insert(source);
                None
            }
        }
    }
}

/// Lower-case texture name → `.dat` that embeds it (first in path order), per data set
/// (the roots, [`data_key`]): built once per process by whichever library first needs it
/// (a scan of every `.dat`, most of a second on the mod packs), shared by all.
type EmbeddedIndex = Arc<OnceLock<HashMap<String, String>>>;

/// The embedded-texture indexes by data set.
static EMBEDDED: Mutex<Option<HashMap<String, EmbeddedIndex>>> = Mutex::new(None);

/// The index of textures embedded in any `.dat` of `vfs`'s data (built on first need).
fn embedded_index(vfs: &Vfs) -> EmbeddedIndex {
    let cell = EMBEDDED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .entry(data_key(vfs))
        .or_default()
        .clone();
    cell.get_or_init(|| {
        // Every file read and scanned on all cores, merged in path order (the first file
        // keeps a name, as one by one), a bounded number of bytes at a time: all cores
        // reading the largest files at once held several hundred megabytes (the mod
        // packs' rooms are 70 MB each).
        let files: Vec<(String, u64)> = vfs
            .files_with_extension("dat")
            .into_iter()
            .map(|e| (e.path.clone(), e.size))
            .collect();
        let _tag = opensh_memtrack::scope(opensh_memtrack::Tag::TEXTURES);
        let names = crate::library_scan::read_in_runs(vfs, &files, |_, data| {
            scene::embedded_textures(data).map_or_else(
                |_| Vec::new(),
                |found| found.into_iter().map(|(n, _)| n.to_lowercase()).collect(),
            )
        });
        let mut index = HashMap::new();
        for ((path, _), names) in files.iter().zip(names) {
            let names: Vec<String> = names.unwrap_or_default();
            for name in names {
                index
                    .entry(name)
                    .or_insert_with(|| opensh_vfs::normalise(path));
            }
        }
        tracing::debug!("embedded texture index: {} names", index.len());
        index
    });
    cell
}

/// Every texture decoded in the process, while anyone holds it, by data set (the roots)
/// and source: a model built through any cache (the world's, the rooms', the crews', a
/// worker's) gets the copy another one holds instead of decoding it again, so the caches'
/// byte caps only bound the textures no one holds. Entries whose texture is gone are
/// pruned as the map grows.
static LIVE: Mutex<LiveMap> = Mutex::new(LiveMap {
    map: None,
    pruned: 0,
});

/// The map behind [`LIVE`].
struct LiveMap {
    map: Option<HashMap<(String, TextureSource), Weak<TextureAsset>>>,
    /// The map's length after its last pruning.
    pruned: usize,
}

/// The data set's key in [`LIVE`].
pub(crate) fn data_key(vfs: &Vfs) -> String {
    let mut key = String::new();
    for r in vfs.roots() {
        key.push_str(&r.to_string_lossy());
        key.push('|');
    }
    key
}

/// The texture decoded from `source` of `vfs`'s data that someone still holds.
fn live_get(vfs: &Vfs, source: &TextureSource) -> Option<Arc<TextureAsset>> {
    let live = LIVE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    live.map
        .as_ref()?
        .get(&(data_key(vfs), source.clone()))
        .and_then(Weak::upgrade)
}

/// Notes `t` as live under `source` of `vfs`'s data; drops the entries of textures no one
/// holds any more whenever the map has doubled since the last time.
fn live_put(vfs: &Vfs, source: &TextureSource, t: &Arc<TextureAsset>) {
    let mut live = LIVE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let LiveMap { map, pruned } = &mut *live;
    let map = map.get_or_insert_with(HashMap::new);
    map.insert((data_key(vfs), source.clone()), Arc::downgrade(t));
    if map.len() >= 2 * (*pruned).max(64) {
        map.retain(|_, w| w.strong_count() > 0);
        *pruned = map.len();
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

/// Least share of a texture's pixels its key colour covers (the kit's leaf textures: 19–76 %).
const KEY_MIN_SHARE: usize = 10;

/// Highest even alpha a keyed texture may have: under the materials' cut-out threshold
/// (`AlphaMode::Mask(0.5)`), so only a texture its own alpha would cut away whole is keyed.
const KEY_MAX_ALPHA: u8 = 127;

/// The cut-out of a texture whose alpha carries nothing and would cut it away whole (the
/// same in every pixel, under [`KEY_MAX_ALPHA`]): the pixels of its background colour (the
/// colour at most of its corners, at least two, and at least [`KEY_MIN_SHARE`] % of the
/// picture) become transparent, the rest opaque. `None` when the texture has a varying
/// alpha, an even alpha that passes the cut-out (drawn whole, as stored), or no such
/// background.
///
/// The vegetation kit's leaf, palm and bush textures (16-bit with one alpha bit, the bit
/// clear in every pixel) are drawn on a flat background colour that fills their corners
/// (`notes/formats/forests.md`, "Leaf textures"); read by their stored alpha they vanish.
/// An evenly opaque cut-out texture is left whole: the packs' helmets, emblems, gun and
/// glass textures on cut-out materials (24- or 32-bit, alpha even at 128–255) have flat
/// corners too and lost faces or patches when keyed; the kit's one 24-bit winter leaf
/// texture is drawn as stored with them.
pub fn colour_key(t: &TextureAsset) -> Option<TextureAsset> {
    let (w, n) = (t.width as usize, t.rgba.len() / 4);
    if w == 0 || n < w || n != w * t.height as usize {
        return None;
    }
    let a0 = t.rgba[3];
    if a0 > KEY_MAX_ALPHA || t.rgba.chunks_exact(4).any(|p| p[3] != a0) {
        return None;
    }
    let rgb = |i: usize| [t.rgba[4 * i], t.rgba[4 * i + 1], t.rgba[4 * i + 2]];
    let corners = [rgb(0), rgb(w - 1), rgb(n - w), rgb(n - 1)];
    let (key, count) = corners
        .iter()
        .map(|c| (*c, corners.iter().filter(|d| *d == c).count()))
        .max_by_key(|&(_, k)| k)?;
    if count < 2 {
        return None;
    }
    let share = t.rgba.chunks_exact(4).filter(|p| p[..3] == key).count();
    if share * 100 < n * KEY_MIN_SHARE {
        return None;
    }
    let mut rgba = t.rgba.clone();
    for p in rgba.chunks_exact_mut(4) {
        p[3] = if p[..3] == key { 0 } else { 255 };
    }
    Some(TextureAsset { rgba, ..t.clone() })
}

/// The colour-key cut-out of a cut-out material's texture ([`colour_key`]), made once per
/// texture of the process; the texture itself when it has none.
pub fn keyed_cut_out(tex: &Arc<TextureAsset>) -> Arc<TextureAsset> {
    type Entry = (std::sync::Weak<TextureAsset>, Option<Arc<TextureAsset>>);
    static KEYED: OnceLock<Mutex<HashMap<usize, Entry>>> = OnceLock::new();
    let mut map = KEYED
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let at = Arc::as_ptr(tex) as usize;
    // An entry whose texture was dropped may share its address with a new one.
    if let Some((w, k)) = map.get(&at)
        && w.upgrade().is_some_and(|t| Arc::ptr_eq(&t, tex))
    {
        return k.clone().unwrap_or_else(|| tex.clone());
    }
    map.retain(|_, (w, _)| w.strong_count() > 0);
    let k = colour_key(tex).map(Arc::new);
    map.insert(at, (Arc::downgrade(tex), k.clone()));
    k.unwrap_or_else(|| tex.clone())
}

#[cfg(test)]
mod tests {
    use super::{TextureAsset, TextureLibrary, TextureRequest, colour_key, tidy_name};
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
    fn prefetched_textures_are_the_ones_resolved() {
        let root = std::env::temp_dir().join(format!("opensh-texpre-{}", std::process::id()));
        let dir = root.join("data/Textures/TNormal/tex");
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["a", "b", "c"] {
            std::fs::write(dir.join(format!("{n}.tga")), tga()).unwrap();
        }
        let vfs = opensh_vfs::Vfs::new([&root]).unwrap();
        let embedded = tga();
        let req = |name, embedded| TextureRequest {
            name,
            dat_path: "data/x.dat",
            embedded,
            file_copy: None,
        };
        let requests = [
            req("a.tga", None),
            req("b.tga", None),
            req("a.tga", None),
            req("e.tga", Some(&embedded[..])),
            req("missing.tga", None),
        ];
        let mut lib = TextureLibrary::new();
        lib.set_capacity(0);
        let held = lib.prefetch(&vfs, &requests);
        assert_eq!(held.len(), 3);
        assert_eq!(lib.decoded_count(), 3);
        // The resolves that follow decode nothing again, even past the zero-byte cap.
        let a = lib.resolve(&vfs, "a.tga", "data/x.dat", None).unwrap();
        let e = lib
            .resolve(&vfs, "e.tga", "data/x.dat", Some(&embedded))
            .unwrap();
        assert!(Arc::ptr_eq(&a, &held[0]) && Arc::ptr_eq(&e, &held[2]));
        assert!(
            lib.resolve(&vfs, "missing.tga", "data/x.dat", None)
                .is_none()
        );
        let _ = lib.resolve(&vfs, "c.tga", "data/x.dat", None).unwrap();
        assert_eq!(lib.decoded_count(), 4);
        drop(held);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn libraries_share_the_textures_someone_holds() {
        let root = std::env::temp_dir().join(format!("opensh-texshare-{}", std::process::id()));
        let dir = root.join("data/Textures/TNormal/tex");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.tga"), tga()).unwrap();
        let vfs = opensh_vfs::Vfs::new([&root]).unwrap();
        let (mut one, mut two) = (TextureLibrary::new(), TextureLibrary::new());
        let a = one.resolve(&vfs, "a.tga", "data/x.dat", None).unwrap();
        let again = two.resolve(&vfs, "a.tga", "data/x.dat", None).unwrap();
        assert!(Arc::ptr_eq(&a, &again));
        assert_eq!((one.decoded_count(), two.decoded_count()), (1, 0));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn blanks_round_the_stem_are_trimmed() {
        assert_eq!(tidy_name("iceberg .tga").as_deref(), Some("iceberg.tga"));
        assert_eq!(tidy_name(" hull.tga ").as_deref(), Some("hull.tga"));
        assert_eq!(tidy_name("hull.tga"), None);
        assert_eq!(tidy_name("two words.tga"), None);
    }

    #[test]
    fn a_flat_background_is_keyed_out() {
        // 4 x 4: background (10, 20, 30) with alpha 0 everywhere, a 2 x 2 leaf in the middle.
        let mut rgba = Vec::new();
        for i in 0..16 {
            let leaf = matches!(i, 5 | 6 | 9 | 10);
            rgba.extend_from_slice(if leaf {
                &[90, 120, 40, 0]
            } else {
                &[10, 20, 30, 0]
            });
        }
        let t = TextureAsset {
            name: "leaf.tga".into(),
            width: 4,
            height: 4,
            rgba,
        };
        let k = colour_key(&t).unwrap();
        let alpha: Vec<u8> = k.rgba.chunks(4).map(|p| p[3]).collect();
        assert_eq!(alpha.iter().filter(|&&a| a == 255).count(), 4);
        assert_eq!((alpha[0], alpha[5]), (0, 255));
        // An evenly opaque texture is drawn whole, as stored.
        let mut opaque = t.clone();
        for p in opaque.rgba.chunks_exact_mut(4) {
            p[3] = 255;
        }
        assert!(colour_key(&opaque).is_none());
        // A texture with a varying alpha keeps it.
        let mut own = t;
        own.rgba[3] = 255;
        assert!(colour_key(&own).is_none());
    }
}
