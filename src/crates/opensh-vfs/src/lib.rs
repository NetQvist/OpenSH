//! Virtual file system over original data roots (ADR 0003).
//!
//! A *data root* is a folder that contains the game's `data/` directory. A [`Vfs`] is an
//! ordered list of roots; later roots override earlier ones (overlays, like mods applied on
//! top of an install). Lookups are case-insensitive and accept `/` or `\` separators,
//! because the original data was authored on Windows and its text files refer to paths
//! with arbitrary case.
//!
//! The VFS is strictly read-only: it never creates, modifies or deletes anything.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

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
}

impl Entry {
    /// Lower-case extension without the dot (empty if none).
    pub fn extension(&self) -> String {
        extension_of(&self.path)
    }
}

/// Case-insensitive, overlay-capable view of one or more data roots.
#[derive(Debug, Default)]
pub struct Vfs {
    roots: Vec<PathBuf>,
    /// Key: normalised (lower-case, `/`-separated) virtual path.
    entries: HashMap<String, Entry>,
}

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

    /// Adds a root on top of the existing ones (it overrides them) and indexes it.
    pub fn add_root(&mut self, root: PathBuf) -> Result<(), VfsError> {
        if !root.is_dir() {
            return Err(VfsError::NotADirectory(root));
        }
        let index = self.roots.len();
        let mut found = Vec::new();
        walk(&root, &root, &mut found)?;
        // Deterministic order, so that names differing only in case (possible on
        // case-sensitive file systems) resolve the same way every time.
        found.sort_by(|a, b| a.0.cmp(&b.0));
        let count = found.len();
        for (path, real, size) in found {
            let key = normalise(&path);
            self.entries.insert(
                key,
                Entry {
                    path,
                    real,
                    root: index,
                    size,
                },
            );
        }
        tracing::debug!("indexed {count} files in data root {}", root.display());
        self.roots.push(root);
        Ok(())
    }

    /// The data roots in overlay order.
    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    /// Number of distinct files visible.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True if no files are visible.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Looks up a virtual path (any case, `/` or `\`).
    pub fn entry(&self, path: &str) -> Option<&Entry> {
        self.entries.get(&normalise(path))
    }

    /// True if the virtual path exists.
    pub fn exists(&self, path: &str) -> bool {
        self.entry(path).is_some()
    }

    /// Reads a whole file.
    pub fn read(&self, path: &str) -> Result<Vec<u8>, VfsError> {
        let entry = self
            .entry(path)
            .ok_or_else(|| VfsError::NotFound(path.to_string()))?;
        fs::read(&entry.real).map_err(|source| VfsError::Io {
            path: entry.real.clone(),
            source,
        })
    }

    /// All visible files, sorted by normalised virtual path.
    pub fn files(&self) -> Vec<&Entry> {
        // Keys are already normalised: sort by them instead of normalising per comparison.
        let mut all: Vec<(&String, &Entry)> = self.entries.iter().collect();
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

/// Lower-case extension of a path without the dot (empty if none).
pub fn extension_of(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match name.rfind('.') {
        Some(i) if i + 1 < name.len() => name[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf, u64)>) -> Result<(), VfsError> {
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
            let size = item.metadata().map_err(io_err)?.len();
            let rel = real
                .strip_prefix(root)
                .unwrap_or(&real)
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            out.push((rel, real, size));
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
    fn normalise_paths() {
        assert_eq!(normalise(r"Data\Sea\NDD\X.CFG"), "data/sea/ndd/x.cfg");
        assert_eq!(normalise("./data//sea/"), "data/sea");
        assert_eq!(normalise("/Data/Ä.txt"), "data/ä.txt");
        assert_eq!(extension_of("data/a.b/C.Dat"), "dat");
        assert_eq!(extension_of("data/noext"), "");
        assert_eq!(extension_of("data/trailing."), "");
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
    fn missing_root_is_an_error() {
        let root = temp_root("missing").join("nope");
        assert!(matches!(Vfs::new([&root]), Err(VfsError::NotADirectory(_))));
    }
}
