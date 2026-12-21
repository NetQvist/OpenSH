//! Virtual file system over original data roots.
//!
//! A *data root* is a folder that contains the game's `data/` directory. A [`Vfs`] is an
//! ordered list of roots; later roots override earlier ones (overlays, like mods applied on
//! top of an install). Lookups are case-insensitive and accept `/` or `\` separators,
//! because the original data was authored on Windows and its text files refer to paths
//! with arbitrary case.
//!
//! Each root is a *layer*: a full data set (`assets/stock`) is one layer; a mod
//! installed over it is a second layer holding only the files it adds or replaces, laid out
//! like the base (`<layer>/data/...`). [`Vfs::provenance`] tells which layer a file comes
//! from and which lower layers it hides.
//!
//! The VFS is strictly read-only: it never creates, modifies or deletes anything.
#![cfg_attr(test, allow(clippy::float_cmp))]

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};

/// Errors from building or reading the VFS.
#[derive(Debug, thiserror::Error)]
pub enum VfsError {
    /// A root path is missing or not a directory.
    #[error("data root {0} is not a directory")]
    NotADirectory(PathBuf),
    /// No file with this virtual path exists in any root.
    #[error("file not found in data roots: {0}")]
    NotFound(String),
    /// An I/O error on a real file or directory.
    #[error("I/O error on {path}: {source}")]
    Io {
        /// The real path involved.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: io::Error,
    },
}

/// One file visible through the VFS.
#[derive(Debug, Clone)]
pub struct Entry {
    /// Virtual path with the original case of the winning root, `/`-separated,
    /// relative to the data root (e.g. `data/Sea/NDD_Flower/NDD_Flower.cfg`).
    pub path: String,
    /// The real file on disk.
    pub real: PathBuf,
    /// Index of the root the file comes from (0 = first root).
    pub root: usize,
    /// File size in bytes.
    pub size: u64,
    /// When the file was last written, as the file system reports it (`None` where it
    /// reports none). [`Vfs::rescan`] compares it with the size to find changed files.
    pub modified: Option<std::time::SystemTime>,
}

impl Entry {
    /// Lower-case extension without the dot (empty if none).
    pub fn extension(&self) -> String {
        extension_of(&self.path)
    }
}

/// Where a visible file comes from (see [`Vfs::provenance`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Provenance<'a> {
    /// Index of the winning layer (0 = the base).
    pub layer: usize,
    /// The winning layer's root folder.
    pub root: &'a Path,
    /// The real file that is read.
    pub real: &'a Path,
    /// Lower layers that also hold this file and are hidden by the winner, bottom to top
    /// (empty when no layer overrides another for this file).
    pub shadowed: &'a [usize],
}

/// Case-insensitive, overlay-capable view of one or more data roots. Cloning is cheap
/// (the index is shared).
#[derive(Debug, Default, Clone)]
pub struct Vfs {
    roots: Vec<PathBuf>,
    index: Arc<Index>,
    /// Files read ahead for this view ([`Vfs::with_preread`]).
    preread: Option<Arc<Preread>>,
}

/// Files read ahead on a worker for a thread that must not read the disk (the
/// simulation thread: `documentation/game/threads.md`, "Data on the simulation thread"):
/// a [`Vfs`] made [`Vfs::with_preread`] answers a read of a file held here from memory.
/// The bytes are the file's, so a reader gets the same result either way.
#[derive(Debug, Default)]
pub struct Preread {
    files: Mutex<HashMap<String, Arc<[u8]>>>,
}

impl Preread {
    /// Reads `path` through `vfs` (on the caller's thread) and holds its bytes; false if
    /// it does not read.
    pub fn read(&self, vfs: &Vfs, path: &str) -> bool {
        let key = normalise(path);
        if self.lock().contains_key(&key) {
            return true;
        }
        match vfs.read(path) {
            Ok(bytes) => {
                self.lock().insert(key, bytes.into());
                true
            }
            Err(_) => false,
        }
    }

    /// The held bytes of `path`.
    pub fn get(&self, path: &str) -> Option<Arc<[u8]>> {
        self.lock().get(&normalise(path)).cloned()
    }

    /// Lets go of `path`.
    pub fn forget(&self, path: &str) {
        self.lock().remove(&normalise(path));
    }

    /// The files and bytes held.
    pub fn size(&self) -> (usize, usize) {
        let files = self.lock();
        (files.len(), files.values().map(|b| b.len()).sum())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<[u8]>>> {
        self.files.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The files of a root list (shared between the [`Vfs`]es of the same roots).
#[derive(Debug, Default, Clone)]
struct Index {
    /// Key: normalised (lower-case, `/`-separated) virtual path.
    entries: HashMap<String, Entry>,
    /// Key as in `entries`: the lower layers a file of a higher layer hides, bottom to top.
    /// Only files that some layer overrides are listed.
    shadowed: HashMap<String, Vec<usize>>,
    /// Key: [`companion_index_key`] of a file; the `entries` keys of the files that share
    /// it (one, or names that differ only by spaces).
    companions: HashMap<String, Vec<String>>,
}

/// The indexes of [`Vfs::shared`] by root list, held weakly: an index lives while some
/// `Vfs` uses it (the game's own keeps its data set's for the process), so nothing stays
/// once the last one is dropped.
static SHARED: Mutex<Vec<(Vec<PathBuf>, Weak<Index>)>> = Mutex::new(Vec::new());

impl Vfs {
    /// Builds a VFS from data roots in overlay order (later roots win) and indexes all
    /// files below them.
    pub fn new<I, P>(roots: I) -> Result<Self, VfsError>
    where
        I: IntoIterator<Item = P>,
        P: Into<PathBuf>,
    {
        let mut vfs = Vfs::default();
        for root in roots {
            vfs.add_root(root.into())?;
        }
        Ok(vfs)
    }

    /// Like [`Self::new`], but shares the index of a `Vfs` of the same roots that is still
    /// alive instead of walking the folders again (the data is read-only, so the index
    /// goes stale only when files are edited under it: [`Vfs::rescan`]): the game's workers, loaders and subsystems each open the data
    /// set, which walked it 5–12 times per mission load before.
    pub fn shared<I, P>(roots: I) -> Result<Self, VfsError>
    where
        I: IntoIterator<Item = P>,
        P: Into<PathBuf>,
    {
        let roots: Vec<PathBuf> = roots.into_iter().map(Into::into).collect();
        let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
        shared.retain(|(_, w)| w.strong_count() > 0);
        if let Some(index) = shared
            .iter()
            .find(|(r, _)| *r == roots)
            .and_then(|(_, w)| w.upgrade())
        {
            return Ok(Self {
                roots,
                index,
                preread: None,
            });
        }
        // Walked under the lock: a second caller of the same roots waits for this walk.
        let vfs = Self::new(roots.iter().cloned())?;
        shared.push((roots, Arc::downgrade(&vfs.index)));
        Ok(vfs)
    }

    /// Adds a root on top of the existing ones (it overrides them) and indexes it.
    pub fn add_root(&mut self, root: PathBuf) -> Result<(), VfsError> {
        if !root.is_dir() {
            return Err(VfsError::NotADirectory(root));
        }
        let index = self.roots.len();
        let mut found = Vec::new();
        let started = std::time::Instant::now();
        walk(&root, &root, &mut found)?;
        stats::indexed(started.elapsed());
        // Deterministic order, so that names differing only in case (possible on
        // case-sensitive file systems) resolve the same way every time.
        found.sort_by(|a, b| a.0.cmp(&b.0));
        let count = found.len();
        // A shared index is copied first (the other users keep theirs).
        let Index {
            entries,
            shadowed,
            companions,
        } = Arc::make_mut(&mut self.index);
        for (path, real, size, modified) in found {
            let key = normalise(&path);
            let named = companions.entry(companion_index_key(&key)).or_default();
            if !named.contains(&key) {
                named.push(key.clone());
            }
            let entry = Entry {
                path,
                real,
                root: index,
                size,
                modified,
            };
            if let Some(old) = entries.insert(key.clone(), entry)
                && old.root != index
            {
                shadowed.entry(key).or_default().push(old.root);
            }
        }
        tracing::debug!("indexed {count} files in data root {}", root.display());
        self.roots.push(root);
        Ok(())
    }

    /// Walks the data roots again and builds the index anew from what is on disk now (the
    /// debug mode's hot reload of the data, `documentation/game/debug.md`): returns the
    /// virtual paths whose visible file changed, sorted by normalised path: added, removed,
    /// now supplied by another layer, or of another size or write time. Each path is
    /// spelled as the layer that supplies it now spells it (a removed one as it was). Other
    /// `Vfs`es of the same roots keep their index; [`Vfs::shared`] hands out this one from
    /// now on, and a preread view forgets the changed files. Nothing changed: the index
    /// is kept as it was.
    pub fn rescan(&mut self) -> Result<Vec<String>, VfsError> {
        let fresh = Vfs::new(self.roots.iter().cloned())?;
        let (old, new) = (&self.index.entries, &fresh.index.entries);
        let mut changed: Vec<(&String, &str)> = new
            .iter()
            .filter(|(key, e)| {
                old.get(*key).is_none_or(|o| {
                    o.root != e.root || o.size != e.size || o.modified != e.modified
                })
            })
            .map(|(key, e)| (key, e.path.as_str()))
            .chain(
                old.iter()
                    .filter(|(key, _)| !new.contains_key(*key))
                    .map(|(key, e)| (key, e.path.as_str())),
            )
            .collect();
        changed.sort_unstable_by(|a, b| a.0.cmp(b.0));
        let changed: Vec<String> = changed.into_iter().map(|(_, p)| p.to_string()).collect();
        if changed.is_empty() {
            return Ok(changed);
        }
        if let Some(p) = &self.preread {
            for path in &changed {
                p.forget(path);
            }
        }
        self.index = fresh.index;
        let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
        shared.retain(|(r, w)| w.strong_count() > 0 && *r != self.roots);
        shared.push((self.roots.clone(), Arc::downgrade(&self.index)));
        Ok(changed)
    }

    /// This view, answering the reads of the files `preread` holds from memory (not
    /// counted in [`stats`]: they were counted when read ahead).
    pub fn with_preread(&self, preread: Arc<Preread>) -> Self {
        Self {
            preread: Some(preread),
            ..self.clone()
        }
    }

    /// The data roots in overlay order.
    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    /// Number of layers (roots).
    pub fn layer_count(&self) -> usize {
        self.roots.len()
    }

    /// Which layer a virtual path (any case, `/` or `\`) is read from, and which lower
    /// layers it hides; `None` if no layer has the file.
    pub fn provenance(&self, path: &str) -> Option<Provenance<'_>> {
        let key = normalise(path);
        let entry = self.index.entries.get(&key)?;
        Some(Provenance {
            layer: entry.root,
            root: &self.roots[entry.root],
            real: &entry.real,
            shadowed: self.index.shadowed.get(&key).map_or(&[], Vec::as_slice),
        })
    }

    /// The visible files that a layer supplies (it wins for them), sorted by virtual path.
    pub fn files_from_layer(&self, layer: usize) -> Vec<&Entry> {
        self.files()
            .into_iter()
            .filter(|e| e.root == layer)
            .collect()
    }

    /// The visible files of a layer that replace a file of a lower layer, sorted.
    pub fn overrides_of_layer(&self, layer: usize) -> Vec<&Entry> {
        self.files_from_layer(layer)
            .into_iter()
            .filter(|e| self.index.shadowed.contains_key(&normalise(&e.path)))
            .collect()
    }

    /// Number of distinct files visible.
    pub fn len(&self) -> usize {
        self.index.entries.len()
    }

    /// True if no files are visible.
    pub fn is_empty(&self) -> bool {
        self.index.entries.is_empty()
    }

    /// Looks up a virtual path (any case, `/` or `\`).
    pub fn entry(&self, path: &str) -> Option<&Entry> {
        self.index.entries.get(&normalise(path))
    }

    /// True if the virtual path exists.
    pub fn exists(&self, path: &str) -> bool {
        self.entry(path).is_some()
    }

    /// The companion file of `path` with extension `ext` (without the dot): [`sibling`] when
    /// that file exists; otherwise the one file of the same folder with that extension
    /// whose name matches `path`'s by [`companion_key`] (the data's file names sometimes
    /// differ from their companions' only by a space); `None` when there is none, or more
    /// than one.
    pub fn companion(&self, path: &str, ext: &str) -> Option<String> {
        let exact = sibling(path, ext);
        if self.exists(&exact) {
            return Some(exact);
        }
        match self
            .index
            .companions
            .get(&companion_index_key(&exact))?
            .as_slice()
        {
            [one] => self.index.entries.get(one).map(|e| e.path.clone()),
            _ => None,
        }
    }

    /// Reads the copy of a file in the lowest layer it hides (the base data set when a
    /// mod replaces the file); `None` when no layer is hidden or the copy cannot be read.
    /// For rules files a mod may leave keys out of: the key then comes from here.
    pub fn read_hidden_base(&self, path: &str) -> Option<Vec<u8>> {
        let key = normalise(path);
        let entry = self.index.entries.get(&key)?;
        let root = self.roots.get(*self.index.shadowed.get(&key)?.first()?)?;
        let direct = root.join(&entry.path);
        if let Ok(b) = fs::read(&direct) {
            return Some(b);
        }
        // The hidden copy's case differs from the winner's: walk that layer alone.
        let alone = Vfs::new([root.clone()]).ok()?;
        alone.read(path).ok()
    }

    /// Reads a whole file.
    pub fn read(&self, path: &str) -> Result<Vec<u8>, VfsError> {
        if let Some(bytes) = self.preread.as_ref().and_then(|p| p.get(path)) {
            return Ok(bytes.to_vec());
        }
        let entry = self
            .entry(path)
            .ok_or_else(|| VfsError::NotFound(path.to_string()))?;
        let bytes = fs::read(&entry.real).map_err(|source| VfsError::Io {
            path: entry.real.clone(),
            source,
        })?;
        stats::read(&entry.path, bytes.len());
        Ok(bytes)
    }

    /// All visible files, sorted by normalised virtual path.
    pub fn files(&self) -> Vec<&Entry> {
        // Keys are already normalised: sort by them instead of normalising per comparison.
        let mut all: Vec<(&String, &Entry)> = self.index.entries.iter().collect();
        all.sort_unstable_by(|a, b| a.0.cmp(b.0));
        all.into_iter().map(|(_, e)| e).collect()
    }

    /// All visible files with the given extension (case-insensitive, without dot),
    /// sorted by virtual path.
    pub fn files_with_extension(&self, ext: &str) -> Vec<&Entry> {
        let ext = ext.trim_start_matches('.').to_ascii_lowercase();
        self.files()
            .into_iter()
            .filter(|e| e.extension() == ext)
            .collect()
    }

    /// All visible files below a virtual directory (recursive), sorted.
    pub fn files_in(&self, dir: &str) -> Vec<&Entry> {
        let mut prefix = normalise(dir);
        if !prefix.is_empty() && !prefix.ends_with('/') {
            prefix.push('/');
        }
        let mut found: Vec<(&String, &Entry)> = self
            .index
            .entries
            .iter()
            .filter(|(key, _)| key.starts_with(&prefix))
            .collect();
        found.sort_unstable_by(|a, b| a.0.cmp(b.0));
        found.into_iter().map(|(_, e)| e).collect()
    }
}

/// Normalises a virtual path: `\` → `/`, lower case (ASCII and Latin-1 letters),
/// no leading `./` or `/`, no doubled separators.
pub fn normalise(path: &str) -> String {
    let unified = path.replace('\\', "/");
    let parts: Vec<&str> = unified
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    parts.join("/").to_lowercase()
}

/// A file name as [`Vfs::companion`] matches it: lower case, without ASCII whitespace.
pub fn companion_key(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect::<String>()
        .to_lowercase()
}

/// [`normalise`]d `path` with [`companion_key`] applied to its file name (the folders kept).
fn companion_index_key(path: &str) -> String {
    let path = normalise(path);
    match path.rsplit_once('/') {
        Some((dir, name)) => format!("{dir}/{}", companion_key(name)),
        None => companion_key(&path),
    }
}

/// Lower-case extension of a path without the dot (empty if none).
pub fn extension_of(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match name.rfind('.') {
        Some(i) if i + 1 < name.len() => name[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// `path` without the extension of its file name (the text after the last `.` of the part
/// after the last `/` or `\`, and that dot); `path` itself if the file name has no dot.
/// Dots in folder names are not extensions.
pub fn without_extension(path: &str) -> &str {
    let name_at = path.rfind(['/', '\\']).map_or(0, |i| i + 1);
    match path[name_at..].rfind('.') {
        Some(i) => &path[..name_at + i],
        None => path,
    }
}

/// The companion file of `path` with extension `ext` (given without the dot): the extension
/// of the file name is replaced, whatever its case (`data/a.b/X.DAT`, `"eqp"` →
/// `data/a.b/X.eqp`), or added if there is none. The rest of the path keeps its case and
/// separators. For a unit's `.dat`/`.cfg` → `.val .sim .eqp .dsd .zon .cam`.
pub fn sibling(path: &str, ext: &str) -> String {
    format!("{}.{ext}", without_extension(path))
}

/// [`sibling`] only if the extension of `path` is `from` (any case): `None` otherwise (a
/// model path that is not a `.dat` has no companions).
pub fn sibling_of(path: &str, from: &str, ext: &str) -> Option<String> {
    extension_of(path)
        .eq_ignore_ascii_case(from)
        .then(|| sibling(path, ext))
}

/// The root folder named by the environment variable `var` (`OPENSH_DATA`): `None` if it is
/// unset or empty. Relative values are returned as they are (the caller resolves them).
pub fn env_root(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Counters of the process's data access, for the load benchmark (`opensh::bench`,
/// `documentation/game/load-benchmark/README.md`): root indexes (each [`Vfs::new`] walks its roots'
/// folders) and whole-file reads through [`Vfs::read`]; with [`stats::enable_per_file`]
/// also the reads per file, to find files read more than once. Off, a read costs two
/// relaxed atomic adds.
pub mod stats {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::time::Duration;

    static INDEXES: AtomicU64 = AtomicU64::new(0);
    static INDEX_NS: AtomicU64 = AtomicU64::new(0);
    static READS: AtomicU64 = AtomicU64::new(0);
    static READ_BYTES: AtomicU64 = AtomicU64::new(0);
    static PER_FILE: AtomicBool = AtomicBool::new(false);
    static FILES: Mutex<Option<HashMap<String, (u32, u64)>>> = Mutex::new(None);

    /// The counters at one moment.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct Stats {
        /// Data roots indexed (folder walks) and their time.
        pub indexes: u64,
        pub index_time: Duration,
        /// Whole files read and their bytes.
        pub reads: u64,
        pub read_bytes: u64,
    }

    /// The counters now.
    pub fn now() -> Stats {
        Stats {
            indexes: INDEXES.load(Ordering::Relaxed),
            index_time: Duration::from_nanos(INDEX_NS.load(Ordering::Relaxed)),
            reads: READS.load(Ordering::Relaxed),
            read_bytes: READ_BYTES.load(Ordering::Relaxed),
        }
    }

    /// Counts the reads per file from now on ([`repeats`]).
    pub fn enable_per_file() {
        PER_FILE.store(true, Ordering::Relaxed);
    }

    /// Files read more than once since [`enable_per_file`]: path, reads, bytes per read;
    /// the most bytes read again first. The counts start again.
    pub fn repeats() -> Vec<(String, u32, u64)> {
        let map = FILES.lock().unwrap_or_else(|e| e.into_inner()).take();
        let mut v: Vec<_> = map
            .into_iter()
            .flatten()
            .filter(|(_, (n, _))| *n > 1)
            .map(|(p, (n, b))| (p, n, b))
            .collect();
        v.sort_by(|a, b| {
            (u64::from(b.1 - 1) * b.2)
                .cmp(&(u64::from(a.1 - 1) * a.2))
                .then_with(|| a.0.cmp(&b.0))
        });
        v
    }

    // The simulation thread's reads (`documentation/game/threads.md`, "Data on the
    // simulation thread"): once the mission runs, the thread that ticks it reads no file;
    // what it can spawn was read before or is read on a worker. A read on a watched
    // thread is counted and named (a warning per file, the call stack with
    // `OPENSH_VFS_TRACE`).

    thread_local! {
        static WATCHED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        /// This thread's watched reads: their number and the files.
        static THREAD_READS: std::cell::RefCell<(u64, Vec<String>)> =
            const { std::cell::RefCell::new((0, Vec::new())) };
    }
    static WATCHED_READS: AtomicU64 = AtomicU64::new(0);
    static WATCHED_BYTES: AtomicU64 = AtomicU64::new(0);
    static WATCHED_FILES: Mutex<Vec<String>> = Mutex::new(Vec::new());

    /// While alive, the current thread is watched ([`watch_thread`]).
    #[derive(Debug)]
    #[must_use = "the thread is watched only while the guard lives"]
    pub struct Watch {
        was: bool,
        // Not `Send`: it marks the thread that made it.
        _thread: std::marker::PhantomData<*const ()>,
    }

    impl Drop for Watch {
        fn drop(&mut self) {
            WATCHED.set(self.was);
        }
    }

    /// From now until the guard ends, every read on the current thread is flagged: the
    /// simulation thread once the mission runs (and a headless run's ticks).
    pub fn watch_thread() -> Watch {
        Watch {
            was: WATCHED.replace(true),
            _thread: std::marker::PhantomData,
        }
    }

    /// True while the current thread is watched.
    pub fn thread_watched() -> bool {
        WATCHED.get()
    }

    /// Reads on watched threads since the process started: their number and bytes.
    pub fn watched_reads() -> (u64, u64) {
        (
            WATCHED_READS.load(Ordering::Relaxed),
            WATCHED_BYTES.load(Ordering::Relaxed),
        )
    }

    /// The current thread's watched reads so far: their number and the files (each once,
    /// in the order first read).
    pub fn thread_watched_reads() -> (u64, Vec<String>) {
        THREAD_READS.with_borrow(Clone::clone)
    }

    #[cold]
    fn watched_read(path: &str, bytes: usize) {
        WATCHED_READS.fetch_add(1, Ordering::Relaxed);
        WATCHED_BYTES.fetch_add(bytes as u64, Ordering::Relaxed);
        THREAD_READS.with_borrow_mut(|(n, files)| {
            *n += 1;
            if !files.iter().any(|f| f == path) {
                files.push(path.to_string());
            }
        });
        let mut files = WATCHED_FILES.lock().unwrap_or_else(|e| e.into_inner());
        if !files.iter().any(|f| f == path) {
            files.push(path.to_string());
            tracing::warn!("data read on the simulation thread: {path} ({bytes} bytes)");
        }
    }

    pub(super) fn indexed(d: Duration) {
        INDEXES.fetch_add(1, Ordering::Relaxed);
        INDEX_NS.fetch_add(d.as_nanos() as u64, Ordering::Relaxed);
    }

    pub(super) fn read(path: &str, bytes: usize) {
        READS.fetch_add(1, Ordering::Relaxed);
        READ_BYTES.fetch_add(bytes as u64, Ordering::Relaxed);
        if WATCHED.get() {
            watched_read(path, bytes);
        }
        if PER_FILE.load(Ordering::Relaxed) {
            // `OPENSH_VFS_TRACE=<part of a path>`: who reads it (a stack per read).
            if let Some(t) = std::env::var_os("OPENSH_VFS_TRACE")
                && path
                    .to_ascii_lowercase()
                    .contains(&t.to_string_lossy().to_ascii_lowercase())
            {
                eprintln!(
                    "vfs read {path}:\n{}",
                    std::backtrace::Backtrace::force_capture()
                );
            }
            let mut map = FILES.lock().unwrap_or_else(|e| e.into_inner());
            let e = map
                .get_or_insert_with(HashMap::new)
                .entry(path.to_string())
                .or_default();
            e.0 += 1;
            e.1 = bytes as u64;
        }
    }
}

/// A file found by [`walk`]: virtual path, real path, size, write time.
type Found = (String, PathBuf, u64, Option<std::time::SystemTime>);

fn walk(root: &Path, dir: &Path, out: &mut Vec<Found>) -> Result<(), VfsError> {
    let io_err = |source| VfsError::Io {
        path: dir.to_path_buf(),
        source,
    };
    for item in fs::read_dir(dir).map_err(io_err)? {
        let item = item.map_err(io_err)?;
        let real = item.path();
        let kind = item.file_type().map_err(io_err)?;
        if kind.is_dir() {
            walk(root, &real, out)?;
        } else if kind.is_file() {
            let meta = item.metadata().map_err(io_err)?;
            let (size, modified) = (meta.len(), meta.modified().ok());
            let rel = real
                .strip_prefix(root)
                .unwrap_or(&real)
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            out.push((rel, real, size, modified));
        }
        // Symlinks and other special files are ignored.
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A fresh temporary directory for one test (outside the repo and data roots).
    fn temp_root(name: &str) -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "opensh-vfs-test-{}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed),
            name
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(root: &Path, rel: &str, content: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, content).unwrap();
    }

    #[test]
    fn a_companion_whose_name_differs_by_a_space_is_found() {
        let root = temp_root("companion");
        put(&root, "data/Library/A (B C).dat", "dat");
        put(&root, "data/Library/A (BC).sim", "sim");
        put(&root, "data/Library/A (BC).zon", "zon");
        put(&root, "data/Library/Same.dat", "dat");
        put(&root, "data/Library/Same.sim", "sim");
        put(&root, "data/Library/Two (X Y).dat", "dat");
        put(&root, "data/Library/Two (XY).sim", "sim");
        put(&root, "data/Library/Two (X  Y).sim", "sim");
        put(&root, "data/Other/A (BC).cam", "cam");
        let vfs = Vfs::new([root.clone()]).unwrap();
        let read = |p: Option<String>| p.map(|p| vfs.read(&p).unwrap());
        assert_eq!(
            read(vfs.companion("data/Library/A (B C).dat", "sim")),
            Some(b"sim".to_vec())
        );
        assert_eq!(
            read(vfs.companion("data/library/a (b c).DAT", "zon")),
            Some(b"zon".to_vec())
        );
        assert_eq!(
            read(vfs.companion("data/Library/A (BC).sim", "dat")),
            Some(b"dat".to_vec())
        );
        // The exact name first; another folder is never searched.
        assert_eq!(
            vfs.companion("data/Library/Same.dat", "sim").as_deref(),
            Some("data/Library/Same.sim")
        );
        assert_eq!(vfs.companion("data/Library/A (B C).dat", "cam"), None);
        // Two candidates: none chosen.
        assert_eq!(vfs.companion("data/Library/Two (X Y).dat", "sim"), None);
        assert_eq!(vfs.companion("data/Library/Missing.dat", "sim"), None);
        assert_eq!(companion_key("Gun (X Y).DAT"), "gun(xy).dat");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_hidden_base_copy_can_be_read() {
        let (base, top) = (temp_root("hb-base"), temp_root("hb-top"));
        put(&base, "data/Cfg/A.cfg", "base");
        put(&base, "data/Cfg/B.cfg", "only base");
        put(&top, "data/cfg/a.cfg", "top");
        let vfs = Vfs::new([base.clone(), top.clone()]).unwrap();
        assert_eq!(vfs.read("data/Cfg/A.cfg").unwrap(), b"top");
        assert_eq!(vfs.read_hidden_base("data/Cfg/A.cfg").unwrap(), b"base");
        assert_eq!(vfs.read_hidden_base("data/Cfg/B.cfg"), None);
        assert_eq!(vfs.read_hidden_base("data/none"), None);
        let _ = (fs::remove_dir_all(base), fs::remove_dir_all(top));
    }

    #[test]
    fn normalise_paths() {
        assert_eq!(normalise(r"Data\Sea\NDD\X.CFG"), "data/sea/ndd/x.cfg");
        assert_eq!(normalise("./data//sea/"), "data/sea");
        assert_eq!(normalise("/Data/Ä.txt"), "data/ä.txt");
        assert_eq!(extension_of("data/a.b/C.Dat"), "dat");
        assert_eq!(extension_of("data/noext"), "");
        assert_eq!(extension_of("data/trailing."), "");
    }

    #[test]
    fn siblings_replace_the_extension_of_the_file_name_in_any_case() {
        assert_eq!(sibling("data/Sea/X/X.dat", "eqp"), "data/Sea/X/X.eqp");
        assert_eq!(sibling("data/Sea/X/X.DAT", "val"), "data/Sea/X/X.val");
        assert_eq!(sibling("data\\a.b\\X.Dat", "sim"), "data\\a.b\\X.sim");
        assert_eq!(sibling("data/a.b/noext", "sim"), "data/a.b/noext.sim");
        assert_eq!(without_extension("data/a.b/noext"), "data/a.b/noext");
        assert_eq!(without_extension("x.tar.gz"), "x.tar");
        assert_eq!(
            sibling_of("a/B.DAT", "dat", "dsd").as_deref(),
            Some("a/B.dsd")
        );
        assert_eq!(sibling_of("a/B.cfg", "dat", "dsd"), None);
        assert_eq!(sibling_of("a/B", "dat", "dsd"), None);
    }

    #[test]
    fn case_insensitive_lookup_and_read() {
        let root = temp_root("lookup");
        put(&root, "data/Sea/Ship/Ship.cfg", "[Unit]");
        let vfs = Vfs::new([&root]).unwrap();
        assert_eq!(vfs.len(), 1);
        let e = vfs.entry(r"DATA\sea\ship\SHIP.CFG").unwrap();
        assert_eq!(e.path, "data/Sea/Ship/Ship.cfg");
        assert_eq!(e.extension(), "cfg");
        assert_eq!(vfs.read("data/sea/ship/ship.cfg").unwrap(), b"[Unit]");
        assert!(matches!(
            vfs.read("data/missing.cfg"),
            Err(VfsError::NotFound(_))
        ));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn later_roots_override() {
        let base = temp_root("base");
        let overlay = temp_root("overlay");
        put(&base, "data/A.txt", "base");
        put(&base, "data/B.txt", "base");
        put(&overlay, "DATA/a.TXT", "overlay");
        let vfs = Vfs::new([&base, &overlay]).unwrap();
        assert_eq!(vfs.len(), 2);
        assert_eq!(vfs.read("data/a.txt").unwrap(), b"overlay");
        assert_eq!(vfs.entry("data/a.txt").unwrap().root, 1);
        assert_eq!(vfs.read("data/b.txt").unwrap(), b"base");
        fs::remove_dir_all(base).unwrap();
        fs::remove_dir_all(overlay).unwrap();
    }

    #[test]
    fn three_layers_precedence_and_provenance() {
        let base = temp_root("l0");
        let mod1 = temp_root("l1");
        let mod2 = temp_root("l2");
        put(&base, "data/Cfg/Basic.cfg", "base");
        put(&base, "data/Menu/en_menu.txt", "base");
        put(&base, "data/Sea/Ship/Ship.cfg", "base");
        // Mod 1 replaces two files, its folders and names in another case;
        // mod 2 replaces one of them again and adds a new file.
        put(&mod1, "DATA/cfg/BASIC.CFG", "mod1");
        put(&mod1, "DATA/menu/EN_MENU.txt", "mod1");
        put(&mod2, "Data/CFG/basic.cfg", "mod2");
        put(&mod2, "Data/Sea/New/New.cfg", "mod2");
        let vfs = Vfs::new([&base, &mod1, &mod2]).unwrap();
        assert_eq!(vfs.layer_count(), 3);
        assert_eq!(vfs.len(), 4);
        assert_eq!(vfs.read(r"data\cfg\basic.cfg").unwrap(), b"mod2");
        assert_eq!(vfs.read("DATA/MENU/en_menu.TXT").unwrap(), b"mod1");
        assert_eq!(vfs.read("data/sea/ship/ship.cfg").unwrap(), b"base");

        let p = vfs.provenance("data/cfg/Basic.cfg").unwrap();
        assert_eq!((p.layer, p.shadowed), (2, &[0, 1][..]));
        assert_eq!(p.root, mod2.as_path());
        assert!(p.real.starts_with(&mod2));
        let p = vfs.provenance("data/menu/en_menu.txt").unwrap();
        assert_eq!((p.layer, p.shadowed), (1, &[0][..]));
        let p = vfs.provenance("data/sea/ship/ship.cfg").unwrap();
        assert_eq!((p.layer, p.shadowed), (0, &[][..]));
        assert!(vfs.provenance("data/nope.cfg").is_none());
        // The winning entry keeps the case of the winning layer.
        assert_eq!(
            vfs.entry("data/cfg/basic.cfg").unwrap().path,
            "Data/CFG/basic.cfg"
        );

        let names = |v: Vec<&Entry>| v.iter().map(|e| e.path.clone()).collect::<Vec<_>>();
        assert_eq!(
            names(vfs.files_from_layer(2)),
            ["Data/CFG/basic.cfg", "Data/Sea/New/New.cfg"]
        );
        assert_eq!(names(vfs.overrides_of_layer(2)), ["Data/CFG/basic.cfg"]);
        assert_eq!(names(vfs.overrides_of_layer(1)), ["DATA/menu/EN_MENU.txt"]);
        assert!(vfs.overrides_of_layer(0).is_empty());
        // Directory listing merges folders of every layer whatever their case.
        assert_eq!(vfs.files_in("data/sea").len(), 2);
        for d in [base, mod1, mod2] {
            fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn listing() {
        let root = temp_root("list");
        put(&root, "data/x/one.dat", "");
        put(&root, "data/x/two.DAT", "");
        put(&root, "data/y/three.cfg", "");
        let vfs = Vfs::new([&root]).unwrap();
        let dats: Vec<_> = vfs
            .files_with_extension(".dat")
            .iter()
            .map(|e| e.path.clone())
            .collect();
        assert_eq!(dats, ["data/x/one.dat", "data/x/two.DAT"]);
        assert_eq!(vfs.files_in("DATA/X").len(), 2);
        assert_eq!(vfs.files_in("data/x/one").len(), 0);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn shared_index_while_one_lives() {
        let root = temp_root("shared");
        put(&root, "data/a.txt", "a");
        let first = Vfs::shared([&root]).unwrap();
        let second = Vfs::shared([&root]).unwrap();
        assert!(Arc::ptr_eq(&first.index, &second.index), "one walk");
        assert_eq!(second.read("data/A.TXT").unwrap(), b"a");
        // A root added to one leaves the other as it was.
        let over = temp_root("shared-over");
        put(&over, "data/b.txt", "b");
        let mut third = second.clone();
        third.add_root(over.clone()).unwrap();
        assert!(third.exists("data/b.txt") && !first.exists("data/b.txt"));
        // Once every user is gone the index goes too: a new open walks again.
        let weak = Arc::downgrade(&first.index);
        drop((first, second));
        assert!(weak.upgrade().is_none(), "nothing kept");
        assert_eq!(Vfs::shared([&root]).unwrap().len(), 1);
        fs::remove_dir_all(root).unwrap();
        fs::remove_dir_all(over).unwrap();
    }

    #[test]
    fn rescan_finds_changed_added_removed_and_uncovered_files() {
        let (base, top) = (temp_root("rescan-base"), temp_root("rescan-top"));
        put(&base, "data/Cfg/Sensors.cfg", "range=1");
        put(&base, "data/Cfg/Same.cfg", "same");
        put(&base, "data/Sea/Ship/Ship.sim", "sim");
        put(&top, "data/cfg/same.cfg", "top");
        let mut vfs = Vfs::new([base.clone(), top.clone()]).unwrap();
        let other = Vfs::shared([base.clone(), top.clone()]).unwrap();
        assert!(vfs.rescan().unwrap().is_empty(), "nothing changed");
        // Another size; a new file; a removed one; a layer's copy removed (the base's
        // uncovered).
        put(&base, "data/Cfg/Sensors.cfg", "range=12");
        put(&top, "data/Sea/New/New.cfg", "new");
        fs::remove_file(base.join("data/Sea/Ship/Ship.sim")).unwrap();
        fs::remove_file(top.join("data/cfg/same.cfg")).unwrap();
        let changed = vfs.rescan().unwrap();
        assert_eq!(
            changed,
            [
                "data/Cfg/Same.cfg",
                "data/Cfg/Sensors.cfg",
                "data/Sea/New/New.cfg",
                "data/Sea/Ship/Ship.sim",
            ]
        );
        assert_eq!(vfs.read("data/cfg/sensors.cfg").unwrap(), b"range=12");
        assert_eq!(vfs.read("data/cfg/same.cfg").unwrap(), b"same");
        assert!(!vfs.exists("data/sea/ship/ship.sim"));
        // A view opened before keeps its index; a new shared open gets the rescanned one.
        assert!(other.exists("data/sea/ship/ship.sim"));
        let after = Vfs::shared([base.clone(), top.clone()]).unwrap();
        assert!(Arc::ptr_eq(&after.index, &vfs.index));
        assert!(vfs.rescan().unwrap().is_empty());
        let _ = (fs::remove_dir_all(base), fs::remove_dir_all(top));
    }

    #[test]
    fn rescan_finds_an_edit_that_keeps_the_size_by_its_write_time() {
        let root = temp_root("rescan-time");
        put(&root, "data/Cfg/Sim.cfg", "a=1");
        let mut vfs = Vfs::new([root.clone()]).unwrap();
        let file = fs::File::options()
            .write(true)
            .open(root.join("data/Cfg/Sim.cfg"))
            .unwrap();
        let later = vfs.entry("data/cfg/sim.cfg").unwrap().modified.unwrap()
            + std::time::Duration::from_secs(5);
        file.set_modified(later).unwrap();
        drop(file);
        assert_eq!(vfs.rescan().unwrap(), ["data/Cfg/Sim.cfg"]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn missing_root_is_an_error() {
        let root = temp_root("missing").join("nope");
        assert!(matches!(Vfs::new([&root]), Err(VfsError::NotADirectory(_))));
    }

    #[test]
    fn preread_files_answer_without_a_read_and_watched_reads_are_flagged() {
        let root = temp_root("preread");
        put(&root, "data/Sea/Ship/Ship.sim", "sim");
        put(&root, "data/Sea/Ship/Ship.cfg", "cfg");
        let vfs = Vfs::new([&root]).unwrap();
        let preread = Arc::new(Preread::default());
        assert!(preread.read(&vfs, "data/sea/ship/ship.sim"));
        assert!(!preread.read(&vfs, "data/sea/ship/none.sim"));
        let held = vfs.with_preread(Arc::clone(&preread));
        // The thread is watched: the held file comes from memory, the other is flagged.
        let watch = stats::watch_thread();
        assert_eq!(held.read("Data/Sea/Ship/Ship.sim").unwrap(), b"sim");
        assert_eq!(stats::thread_watched_reads().0, 0);
        assert_eq!(held.read("data/Sea/Ship/Ship.cfg").unwrap(), b"cfg");
        drop(watch);
        assert!(!stats::thread_watched());
        let (n, files) = stats::thread_watched_reads();
        assert_eq!((n, files), (1, vec!["data/Sea/Ship/Ship.cfg".to_string()]));
        preread.forget("data/sea/ship/ship.sim");
        assert_eq!(preread.size(), (0, 0));
        assert_eq!(held.read("data/Sea/Ship/Ship.sim").unwrap(), b"sim");
    }
}
