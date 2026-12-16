//! The shared asset cache: parsed scene files, textures, clips and the library indexes.

use super::*;

/// Shared, reusable state for building many models: decoded textures, parsed scene files and
/// the library index. Keep one per data set and pass it to every build.
#[derive(Debug)]
pub struct AssetCache {
    /// Texture resolution and decoded images.
    pub textures: TextureLibrary,
    /// Parsed scene files, capped by their parsed size ([`SCENE_CACHE_BYTES`],
    /// `Scene::heap_bytes`).
    scenes: ByteLru<String, Arc<Scene>>,
    clips: HashMap<String, Arc<[Arc<Clip>]>>,
    /// Lower-case clip name → clip, over every `.anm` file (built on first use).
    anm_index: Option<Arc<HashMap<String, Arc<Clip>>>>,
    /// Lower-case graph name → state graph, over the library's graph files (built on first
    /// use).
    graph_index: Option<Arc<HashMap<String, Arc<StateGraph>>>>,
    pub(crate) library: Option<Arc<LibraryIndex>>,
    /// Decoded vertex morphs by source ([`crate::morph::MorphData`]; a mesh mounted by
    /// several models decodes once), capped by bytes ([`MORPH_CACHE_BYTES`]).
    morphs: ByteLru<String, Arc<crate::morph::MorphData>>,
}

/// Indexes derived from a data set's files, one per data set (the roots, keyed as
/// `textures::data_key`) for the process: built once by the first cache that needs one and
/// shared by every cache after (each cache built its own before: the world's, the model
/// loader's, every worker's, the rooms', the crews', the simulation's catalog, each
/// reading and parsing the same files again).
pub(crate) type SharedIndexes<T> = Mutex<Option<HashMap<String, Arc<OnceLock<Arc<T>>>>>>;

/// The cell of `vfs`'s data set in `indexes` (filled by the first `get_or_init`).
pub(crate) fn shared_cell<T>(indexes: &SharedIndexes<T>, vfs: &Vfs) -> Arc<OnceLock<Arc<T>>> {
    indexes
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .entry(crate::textures::data_key(vfs))
        .or_default()
        .clone()
}

/// Cap of the decoded vertex morphs kept in an [`AssetCache`] (bytes).
pub const MORPH_CACHE_BYTES: usize = 64 << 20;

impl Default for AssetCache {
    fn default() -> Self {
        Self {
            textures: TextureLibrary::default(),
            scenes: ByteLru::new(SCENE_CACHE_BYTES),
            clips: HashMap::new(),
            anm_index: None,
            graph_index: None,
            library: None,
            morphs: ByteLru::new(MORPH_CACHE_BYTES),
        }
    }
}

impl AssetCache {
    /// An empty cache with the default caps ([`SCENE_CACHE_BYTES`],
    /// [`crate::textures::TEXTURE_CACHE_BYTES`]).
    pub fn new() -> Self {
        Self::default()
    }

    /// A new cache sharing this one's indexes (the library index as built so far, the clip
    /// index, the embedded-texture index) but none of its parsed files or decoded
    /// textures: one per worker thread building models side by side, so the workers do not
    /// each scan the library ([`crate::unit::warm_library`] first).
    pub fn fork(&self) -> Self {
        Self {
            textures: self.textures.fork(),
            anm_index: self.anm_index.clone(),
            graph_index: self.graph_index.clone(),
            library: self.library.clone(),
            ..Self::default()
        }
    }

    /// Sets the caps: parsed scene files (by parsed size) and decoded textures (bytes).
    pub fn set_capacity(&mut self, scene_file_bytes: usize, texture_bytes: usize) {
        self.scenes.set_capacity(scene_file_bytes);
        self.textures.set_capacity(texture_bytes);
    }

    /// Parsed bytes of the scenes held now (`Scene::heap_bytes`).
    pub fn scene_file_bytes(&self) -> usize {
        self.scenes.bytes()
    }

    /// Whether the morph frames under `key` are cached ([`Self::morph_data`]).
    pub fn has_morph(&self, key: &str) -> bool {
        self.morphs.contains(&key.to_string())
    }

    /// The decoded morph frames under `key` (a source: file and record), decoding them with
    /// `decode` the first time (and again once evicted); `None` when they do not decode.
    pub fn morph_data(
        &mut self,
        key: String,
        decode: impl FnOnce() -> Option<crate::morph::MorphData>,
    ) -> Option<Arc<crate::morph::MorphData>> {
        if let Some(d) = self.morphs.get(&key) {
            return Some(d);
        }
        let d = Arc::new(decode()?);
        self.morphs.insert(key, d.clone(), d.bytes());
        Some(d)
    }

    /// Parses (once) and returns the scene file at `path`.
    pub fn scene(&mut self, vfs: &Vfs, path: &str) -> Result<Arc<Scene>, AssetError> {
        let key = opensh_vfs::normalise(path);
        if let Some(s) = self.scenes.get(&key) {
            return Ok(s);
        }
        // A file another reader of the load parsed (a unit's model, which the
        // simulation's readers parse at the scenario's read).
        if let Some(scene) = crate::shared::live_scene(vfs, path) {
            self.scenes.insert(key, scene.clone(), scene.heap_bytes());
            return Ok(scene);
        }
        // A file too large for this cache is shared between the caches (the workers',
        // the rooms', the crews') instead of being parsed again by each.
        let large = vfs
            .entry(path)
            .is_some_and(|e| e.size as usize > self.scenes.capacity() / LARGE_SCENE_SHARE);
        if large {
            let scene = crate::shared::scene(vfs, path)?;
            self.scenes.insert(key, scene.clone(), scene.heap_bytes());
            return Ok(scene);
        }
        let scene = Arc::new(parse_scene(vfs, path)?);
        let bytes = scene.heap_bytes();
        self.scenes.insert(key, scene.clone(), bytes);
        Ok(scene)
    }

    /// The scene file at `path` for a reader that looks at it once (the library index's
    /// scan of every library file): as [`Self::scene`], but a file too large for this
    /// cache is parsed for the caller alone, not shared: a load's hold
    /// ([`crate::shared::hold`]) kept every large library file the scan parsed, and most
    /// are never needed again.
    pub fn scene_once(&mut self, vfs: &Vfs, path: &str) -> Result<Arc<Scene>, AssetError> {
        let large = vfs
            .entry(path)
            .is_some_and(|e| e.size as usize > self.scenes.capacity() / LARGE_SCENE_SHARE);
        if large && !self.scenes.contains(&opensh_vfs::normalise(path)) {
            return Ok(Arc::new(parse_scene(vfs, path)?));
        }
        self.scene(vfs, path)
    }

    /// The animation clips of the `.anm`/`.dat` file at `path` (decoded once).
    pub fn clips(&mut self, vfs: &Vfs, path: &str) -> Result<Arc<[Arc<Clip>]>, AssetError> {
        let key = opensh_vfs::normalise(path);
        if let Some(c) = self.clips.get(&key) {
            return Ok(c.clone());
        }
        let scene = self.scene(vfs, path)?;
        let clips: Arc<[Arc<Clip>]> = anim::clips_from_scene(&scene, path)
            .into_iter()
            .map(Arc::new)
            .collect();
        self.clips.insert(key, clips.clone());
        Ok(clips)
    }

    /// The clip named `name` (case-insensitive) in any `.anm` file; the first file in path
    /// order wins. Files that fail to parse are skipped.
    pub fn anm_clip(&mut self, vfs: &Vfs, name: &str) -> Option<Arc<Clip>> {
        if self.anm_index.is_none() {
            static CLIPS: SharedIndexes<HashMap<String, Arc<Clip>>> = Mutex::new(None);
            let cell = shared_cell(&CLIPS, vfs);
            self.anm_index = Some(cell.get_or_init(|| self.build_anm_index(vfs)).clone());
        }
        self.anm_index.as_ref()?.get(&name.to_lowercase()).cloned()
    }

    /// The clip index over every `.anm` file ([`Self::anm_clip`]).
    fn build_anm_index(&mut self, vfs: &Vfs) -> Arc<HashMap<String, Arc<Clip>>> {
        {
            let _tag = opensh_memtrack::scope(opensh_memtrack::Tag::ANIM);
            let mut index = HashMap::new();
            let paths: Vec<String> = vfs
                .files_with_extension("anm")
                .into_iter()
                .map(|e| e.path.clone())
                .collect();
            for path in paths {
                match self.clips(vfs, &path) {
                    Ok(clips) => {
                        for c in clips.iter() {
                            index
                                .entry(c.name.to_lowercase())
                                .or_insert_with(|| c.clone());
                        }
                    }
                    Err(e) => tracing::debug!("{path}: {e}"),
                }
            }
            Arc::new(index)
        }
    }

    /// The state graph `name` (case-insensitive; `StateMachineClass` bodies of the small
    /// `data/Library` `.dat`/`.sim` files), if the set has it.
    pub fn state_graph(&mut self, vfs: &Vfs, name: &str) -> Option<Arc<StateGraph>> {
        if self.graph_index.is_none() {
            static GRAPHS: SharedIndexes<HashMap<String, Arc<StateGraph>>> = Mutex::new(None);
            let cell = shared_cell(&GRAPHS, vfs);
            self.graph_index = Some(cell.get_or_init(|| self.build_graph_index(vfs)).clone());
        }
        self.graph_index
            .as_ref()?
            .get(&name.to_ascii_lowercase())
            .cloned()
    }

    /// The state graph index over the small library files ([`Self::state_graph`]).
    fn build_graph_index(&mut self, vfs: &Vfs) -> Arc<HashMap<String, Arc<StateGraph>>> {
        {
            let mut index = HashMap::new();
            let paths: Vec<String> = vfs
                .files_in("data/Library")
                .into_iter()
                .filter(|e| {
                    e.size <= GRAPH_FILE_MAX_BYTES
                        && matches!(e.extension().as_str(), "dat" | "sim")
                })
                .map(|e| e.path.clone())
                .collect();
            // The library's scan, if a load has made one, tells the files without graphs.
            let scan = crate::library_scan::LibraryScan::live(vfs);
            for path in paths {
                if scan
                    .as_ref()
                    .is_some_and(|s| !s.may_hold(&path, &[crate::library_scan::Mark::StateMachine]))
                {
                    continue;
                }
                let Ok(bytes) = vfs.read(&path) else { continue };
                let class = controllers::STATE_MACHINE_CLASS.as_bytes();
                if !bytes.windows(class.len()).any(|w| w == class) {
                    continue;
                }
                let Ok(scene) = self.scene(vfs, &path) else {
                    continue;
                };
                for c in &scene.controllers {
                    if c.class != controllers::STATE_MACHINE_CLASS {
                        continue;
                    }
                    if let Ok(controllers::ControllerBody::StateMachine(body)) =
                        controllers::decode(c)
                        && let Some(g) = StateGraph::decode(&body)
                    {
                        index
                            .entry(g.name.to_ascii_lowercase())
                            .or_insert_with(|| Arc::new(g));
                    }
                }
            }
            Arc::new(index)
        }
    }

    /// Number of parsed scene files held.
    pub fn scene_count(&self) -> usize {
        self.scenes.len()
    }
}

/// Reads and parses the scene file at `path`.
pub(crate) fn parse_scene(vfs: &Vfs, path: &str) -> Result<Scene, AssetError> {
    let _tag = opensh_memtrack::scope(opensh_memtrack::Tag::SCENES);
    let data = vfs.read(path)?;
    Scene::parse(&data).map_err(|source| AssetError::Format {
        path: path.to_string(),
        source,
    })
}

/// A scene file over this share of a cache's scene cap (by file size; parsed it is about
/// twice that) is shared between caches ([`crate::shared`]): such a file soon falls out of
/// the cache, and every cache parsed it again (the materials sequence, 62 MB, 5–15 times a
/// mission load). *Our choice.*
pub(super) const LARGE_SCENE_SHARE: usize = 4;

/// State graphs are small files; bigger library files are not scanned for them.
pub(super) const GRAPH_FILE_MAX_BYTES: u64 = 256 << 10;

/// A `StateMachineCtl`'s `GraphName` (trimmed, non-empty).
pub(super) fn graph_name(c: &opensh_formats::scene::Controller) -> Option<String> {
    let body = controllers::decode(c).ok()?;
    let s = body.tree()?.get("GraphName")?.as_str()?.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Default cap of the parsed scene files an [`AssetCache`] keeps, counted by parsed size
/// (`Scene::heap_bytes`; a file with embedded textures holds them twice over its file
/// size while parsed). *Our choice*: enough for the equipment and library files that many
/// models share; a model's own file is parsed again when it is needed after it fell out.
pub const SCENE_CACHE_BYTES: usize = 24 << 20;

/// Cap of each part (parsed scenes, decoded textures) of a cache that builds a few models
/// once (the boat's rooms, its deck crew; [`AssetCache::set_capacity`]): what a model holds
/// while it is built stays shared through the process-wide live map
/// (`crate::textures`), so the cache itself only needs room for what is reused between
/// files. *Our choice.*
pub const FEW_MODELS_CACHE_BYTES: usize = 8 << 20;
