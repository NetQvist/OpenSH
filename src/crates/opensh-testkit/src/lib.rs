//! Shared support for OpenSH's integration tests (`instructions/testing.md`, ADR 0004): the
//! data roots of the real-data tests and a process-wide cache, so that the tests of one
//! binary index each data set once instead of once per test.
//!
//! Only a dev-dependency: library code never depends on this crate. It depends on
//! `opensh-vfs` alone, so every crate's tests may use it; caches of higher-layer values
//! (a unit catalogue, a campaign) go through [`shared`] with the type of the caller.
//!
//! The data sets are named by `OPENSH_DATA` (stock), `OPENSH_DATA_OAE` and
//! `OPENSH_DATA_GWX`; relative roots are resolved against the workspace (`src/`), like
//! `cargo run`. Unset variables leave their set out, so `tools/test.py --sets` can run a
//! group over one set. Under [`REQUIRE_VAR`] (`OPENSH_REQUIRE_DATA`, set by the
//! coordinator's full runs) a required set's unset variable fails the test instead of
//! skipping it: every real-data test reads its roots through [`data_root`].
//!
//! Caching is per process: `cargo test` runs a binary's tests in one process and shares
//! the cache; `cargo nextest` runs each test in its own process and gains nothing (and loses
//! nothing) from it. What shortens a long survey under nextest is running its independent
//! parts at once: [`par_sets`] (the data sets on threads of their own) and [`par_map`] (files,
//! missions or seeds on all cores).
#![cfg_attr(test, allow(clippy::float_cmp))]

use std::any::Any;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use opensh_vfs::Vfs;

/// The data sets as (label, environment variable), in the order the tests use them.
pub const SETS: [(&str, &str); 3] = [
    ("stock", "OPENSH_DATA"),
    ("oae", "OPENSH_DATA_OAE"),
    ("gwx", "OPENSH_DATA_GWX"),
];

/// Names the data sets whose variables must be set: `1` or `all` for every set, else a
/// comma-separated list of labels (`stock,oae`) or variable names; unset, empty or `0`
/// requires none. A required set whose variable is unset or empty fails in [`data_root`].
pub const REQUIRE_VAR: &str = "OPENSH_REQUIRE_DATA";

/// Whether [`REQUIRE_VAR`]'s value `require` requires the data set of `var`.
fn requires(require: &str, var: &str) -> bool {
    let Some(&(label, _)) = SETS.iter().find(|&&(_, v)| v == var) else {
        return false;
    };
    match require.trim() {
        "" | "0" => false,
        "1" => true,
        all if all.eq_ignore_ascii_case("all") => true,
        list => list
            .split(',')
            .map(str::trim)
            .any(|item| item.eq_ignore_ascii_case(label) || item == var),
    }
}

/// The workspace directory (`src/`).
pub fn workspace_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The repository root (test outputs go under its `tools/local/` or `src/target/`, never
/// relative to the working directory).
pub fn repo_root() -> PathBuf {
    workspace_dir().join("..")
}

/// The data root named by `var`, resolved against the workspace when relative; `None` when
/// the variable is unset or empty.
///
/// # Panics
/// When the variable is unset or empty but [`REQUIRE_VAR`] requires its set (a full run
/// must not pass by skipping).
pub fn data_root(var: &str) -> Option<PathBuf> {
    let root = std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|r| !r.as_os_str().is_empty());
    let Some(root) = root else {
        let require = std::env::var(REQUIRE_VAR).unwrap_or_default();
        assert!(
            !requires(&require, var),
            "{var} is not set but {REQUIRE_VAR}={require} requires its data set"
        );
        return None;
    };
    Some(if root.is_relative() {
        workspace_dir().join(root)
    } else {
        root
    })
}

/// The stock data root (`OPENSH_DATA`), or `None` with a message: for tests of the stock
/// data only.
pub fn stock_root() -> Option<PathBuf> {
    let root = data_root("OPENSH_DATA");
    if root.is_none() {
        eprintln!("skipped: set OPENSH_DATA");
    }
    root
}

/// One configured data set: its label (`stock`, `oae`, `gwx`) and its indexed files.
type DataSet = (&'static str, Arc<Vfs>);

/// The configured data sets as (label, VFS) in the order stock, OAE, GWX, each indexed
/// once per process. Empty (with a message) when none is set.
///
/// The VFS is shared (`Arc<Vfs>`); `&vfs` coerces to `&Vfs` where a function takes one.
///
/// # Panics
/// When a configured root is not a readable directory (a misconfigured run should fail
/// loudly, not skip).
pub fn data_sets() -> Vec<DataSet> {
    static SETS_CACHE: OnceLock<Vec<DataSet>> = OnceLock::new();
    let sets = SETS_CACHE.get_or_init(|| {
        SETS.iter()
            .filter_map(|&(label, var)| {
                let root = data_root(var)?;
                let vfs = Vfs::new([root]).unwrap_or_else(|e| panic!("{var}: {e}"));
                Some((label, Arc::new(vfs)))
            })
            .collect()
    });
    if sets.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
    sets.clone()
}

/// The configured data roots as (label, path), in the order stock, OAE, GWX, read through
/// [`data_root`] (so [`REQUIRE_VAR`] is honoured). Empty (with a message) when none is set.
pub fn set_roots() -> Vec<(&'static str, PathBuf)> {
    let roots: Vec<_> = SETS
        .iter()
        .filter_map(|&(label, var)| Some((label, data_root(var)?)))
        .collect();
    if roots.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
    roots
}

/// The configured data sets as (label, VFS), each indexed afresh on every call: for tests
/// that take their VFS by value (a `Ui`, a game session) and so cannot share the
/// `Arc<Vfs>` of [`data_sets`]. Empty (with a message) when none is set.
///
/// # Panics
/// When a configured root is not a readable directory.
pub fn fresh_sets() -> Vec<(&'static str, Vfs)> {
    set_roots()
        .into_iter()
        .map(|(label, root)| {
            let vfs = Vfs::new([root]).unwrap_or_else(|e| panic!("{label}: {e}"));
            (label, vfs)
        })
        .collect()
}

/// The first configured data set (stock when set), for tests that need one set only.
pub fn first_set() -> Option<DataSet> {
    data_sets().into_iter().next()
}

/// Writes an 8-bit RGBA image (`width * height * 4` bytes, row by row) as PNG or JPEG, by the
/// extension of `path` (JPEG drops the alpha), creating the folder; for the stills of
/// rendering tests. Needs the `image` feature.
///
/// # Errors
/// An unsupported extension, a size that does not match the bytes, or a write failure.
#[cfg(feature = "image")]
pub fn save_image(path: &Path, width: u32, height: u32, rgba: &[u8]) -> image::ImageResult<()> {
    use image::{ExtendedColorType, ImageFormat};
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" => image::save_buffer_with_format(
            path,
            rgba,
            width,
            height,
            ExtendedColorType::Rgba8,
            ImageFormat::Png,
        ),
        "jpg" | "jpeg" => {
            let rgb: Vec<u8> = rgba
                .chunks_exact(4)
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect();
            image::save_buffer_with_format(
                path,
                &rgb,
                width,
                height,
                ExtendedColorType::Rgb8,
                ImageFormat::Jpeg,
            )
        }
        other => Err(image::ImageError::Unsupported(
            image::error::UnsupportedError::from_format_and_kind(
                image::error::ImageFormatHint::Name(other.to_owned()),
                image::error::UnsupportedErrorKind::Format(image::error::ImageFormatHint::Name(
                    other.to_owned(),
                )),
            ),
        )),
    }
}

/// Runs `check` once per configured data set, each set on a thread of its own, and returns
/// the results in set order: for whole-data surveys whose sets are independent (the wall time
/// becomes that of the slowest set instead of the sum). Empty (with a message) when no set is
/// configured.
///
/// Printed lines of the sets interleave; print one summary line per set (with its label)
/// rather than a running table.
///
/// # Panics
/// Re-raises the first panicking set's panic (its message intact) after every set finished.
pub fn par_sets<R, F>(check: F) -> Vec<R>
where
    R: Send,
    F: Fn(&'static str, &Vfs) -> R + Sync,
{
    let sets = data_sets();
    let check = &check;
    let results: Vec<std::thread::Result<R>> = std::thread::scope(|s| {
        let handles: Vec<_> = sets
            .iter()
            .map(|(label, vfs)| {
                std::thread::Builder::new()
                    .name(format!("set-{label}"))
                    .spawn_scoped(s, move || check(label, vfs))
                    .expect("spawn a data-set thread")
            })
            .collect();
        handles.into_iter().map(|h| h.join()).collect()
    });
    results
        .into_iter()
        .map(|r| r.unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
        .collect()
}

/// Maps `f` over `items` on all cores (scoped threads, items handed out one at a time), the
/// results in item order: for surveys over many independent files of one set (decoding
/// every texture or sound). `f` gets no shared mutable state; give each call its own cache.
///
/// # Panics
/// Re-raises the first panic (its message intact) after the other threads finished.
pub fn par_map<T, R, F>(items: &[T], f: F) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(&T) -> R + Sync,
{
    use std::sync::atomic::{AtomicUsize, Ordering};
    let threads = std::thread::available_parallelism()
        .map_or(4, usize::from)
        .min(items.len().max(1));
    let next = AtomicUsize::new(0);
    let (f, next) = (&f, &next);
    let mut out: Vec<Option<R>> = Vec::new();
    out.resize_with(items.len(), || None);
    let parts: Vec<std::thread::Result<Vec<(usize, R)>>> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(move || {
                    let mut done = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(i) else { break };
                        done.push((i, f(item)));
                    }
                    done
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join()).collect()
    });
    for part in parts {
        for (i, r) in part.unwrap_or_else(|panic| std::panic::resume_unwind(panic)) {
            out[i] = Some(r);
        }
    }
    out.into_iter()
        .map(|r| r.expect("every item mapped"))
        .collect()
}

/// A value computed once per process and key, then shared: for expensive loads several
/// tests of one binary need (a unit catalogue per data set, a parsed campaign). The key
/// should name the value and the data set, e.g. `("catalog", label)` formatted as
/// `"catalog/stock"`.
///
/// Concurrent first calls with one key build the value once; other keys build in parallel.
///
/// # Panics
/// When the same key was used before with a different type.
pub fn shared<T, F>(key: &str, build: F) -> Arc<T>
where
    T: Any + Send + Sync,
    F: FnOnce() -> T,
{
    type Slot = Arc<OnceLock<Arc<dyn Any + Send + Sync>>>;
    static CACHE: OnceLock<Mutex<HashMap<String, Slot>>> = OnceLock::new();
    let slot: Slot = {
        let mut map = CACHE
            .get_or_init(Default::default)
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        map.entry(key.to_owned()).or_default().clone()
    };
    let value = slot.get_or_init(|| Arc::new(build())).clone();
    value
        .downcast::<T>()
        .unwrap_or_else(|_| panic!("testkit::shared: key {key:?} used with another type"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn shared_builds_once_per_key() {
        static BUILDS: AtomicUsize = AtomicUsize::new(0);
        let make = || {
            BUILDS.fetch_add(1, Ordering::SeqCst);
            vec![1u32, 2, 3]
        };
        let a = shared("test/a", make);
        let b = shared("test/a", make);
        assert!(Arc::ptr_eq(&a, &b));
        assert_eq!(BUILDS.load(Ordering::SeqCst), 1);
        let c = shared("test/c", || 7u8);
        assert_eq!(*c, 7);
    }

    #[test]
    fn shared_builds_once_across_threads() {
        static BUILDS: AtomicUsize = AtomicUsize::new(0);
        let handles: Vec<_> = (0..8)
            .map(|_| {
                std::thread::spawn(|| {
                    *shared("test/threads", || {
                        BUILDS.fetch_add(1, Ordering::SeqCst);
                        42u64
                    })
                })
            })
            .collect();
        for h in handles {
            assert_eq!(h.join().unwrap(), 42);
        }
        assert_eq!(BUILDS.load(Ordering::SeqCst), 1);
    }

    #[test]
    #[should_panic(expected = "another type")]
    fn shared_rejects_a_second_type() {
        let _ = shared("test/typed", || 1u32);
        let _ = shared("test/typed", || 1u64);
    }

    #[test]
    fn par_map_keeps_item_order() {
        let items: Vec<u32> = (0..100).collect();
        let out = par_map(&items, |&i| i * 2);
        assert_eq!(out, items.iter().map(|i| i * 2).collect::<Vec<_>>());
        assert!(par_map(&[] as &[u32], |&i| i).is_empty());
    }

    #[test]
    #[should_panic(expected = "item 7 is bad")]
    fn par_map_reraises_a_panic_with_its_message() {
        let items: Vec<u32> = (0..10).collect();
        par_map(&items, |&i| assert!(i != 7, "item {i} is bad"));
    }

    /// What one VFS index costs per data set (the work [`data_sets`] does once per process).
    #[test]
    #[ignore]
    fn stress_testkit_index_data_sets() {
        for (label, var) in SETS {
            let Some(root) = data_root(var) else { continue };
            let start = std::time::Instant::now();
            let vfs = Vfs::new([root]).expect("data root readable");
            let files = vfs.files_with_extension("dat").len();
            println!(
                "{label}: indexed in {:.3} s ({files} .dat files)",
                start.elapsed().as_secs_f64()
            );
        }
    }

    #[test]
    fn require_names_sets_by_label_or_variable() {
        assert!(!requires("", "OPENSH_DATA"));
        assert!(!requires("0", "OPENSH_DATA"));
        assert!(requires("1", "OPENSH_DATA_GWX"));
        assert!(requires("ALL", "OPENSH_DATA_OAE"));
        assert!(requires("stock, gwx", "OPENSH_DATA_GWX"));
        assert!(!requires("stock,gwx", "OPENSH_DATA_OAE"));
        assert!(requires("OPENSH_DATA_OAE", "OPENSH_DATA_OAE"));
        // Only the data-set variables are ever required.
        assert!(!requires("1", "OPENSH_GAME"));
    }

    #[test]
    fn set_roots_and_fresh_sets_agree_with_data_root() {
        let roots = set_roots();
        for (label, var) in SETS {
            assert_eq!(
                roots
                    .iter()
                    .find(|(l, _)| *l == label)
                    .map(|(_, p)| p.clone()),
                data_root(var)
            );
        }
        assert_eq!(fresh_sets().len(), roots.len());
    }

    #[cfg(feature = "image")]
    #[test]
    fn save_image_writes_png_and_jpg_and_rejects_other() {
        let dir = std::env::temp_dir().join("opensh-testkit-save-image");
        let px = vec![255u8; 16];
        save_image(&dir.join("sub").join("a.png"), 2, 2, &px).unwrap();
        save_image(&dir.join("a.JPG"), 2, 2, &px).unwrap();
        assert!(save_image(&dir.join("a.bmp"), 2, 2, &px).is_err());
        assert!(
            std::fs::metadata(dir.join("sub").join("a.png"))
                .unwrap()
                .len()
                > 0
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn workspace_dir_holds_the_manifest() {
        assert!(workspace_dir().join("Cargo.toml").is_file());
    }
}
