//! Real-data tests for the sound definition table (`notes/formats/sdl.md`, ADR 0004).
//! Ignored by default; run with
//! `cargo test -p opensh-formats --release -- --ignored --nocapture real_sdl`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use opensh_formats::sdl::SoundTable;
use opensh_vfs::Vfs;

fn data_sets() -> Vec<(&'static str, Vfs)> {
    let mut out = Vec::new();
    for (label, var) in [
        ("stock", "OPENSH_DATA"),
        ("oae", "OPENSH_DATA_OAE"),
        ("gwx", "OPENSH_DATA_GWX"),
    ] {
        if let Some(root) = std::env::var_os(var) {
            let mut root = PathBuf::from(root);
            if root.is_relative() {
                root = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join(root);
            }
            out.push((label, Vfs::new([root]).expect("data root readable")));
        }
    }
    if out.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
    out
}

/// Expected (records, folders, orphans) per set, from the note.
fn expected(label: &str) -> (usize, usize, usize) {
    match label {
        "stock" => (264, 43, 0),
        "oae" => (437, 57, 5),
        _ => (307, 53, 1),
    }
}

#[test]
#[ignore]
fn real_sdl_all_tables() {
    for (label, vfs) in data_sets() {
        let files = vfs.files_with_extension("sdl");
        assert_eq!(files.len(), 1, "[{label}] one sound table per set");
        let bytes = vfs.read(&files[0].path).unwrap();
        let t0 = Instant::now();
        let table = SoundTable::parse(&bytes).expect("sound table parses");
        let took = t0.elapsed();
        let folders = table.records.iter().filter(|r| r.is_folder).count();
        let roots: Vec<usize> = table.roots().collect();
        let orphans = roots
            .iter()
            .filter(|&&i| table.records[i].name.contains('.'))
            .count();
        let looping = table.sounds().filter(|r| r.looping).count();
        let is_3d = table.records.iter().filter(|r| r.is_3d).count();
        let play = table.records.iter().filter(|r| r.play).count();
        let extra = table.records.iter().filter(|r| !r.extra.is_empty()).count();
        println!(
            "[{label}] {} bytes, {} records ({folders} folders, {} roots, {orphans} orphans), \
             loop {looping} (sounds), play {play}, 3D {is_3d}, unknown keys {extra}; {took:?}",
            bytes.len(),
            table.len(),
            roots.len(),
        );
        let (records, exp_folders, exp_orphans) = expected(label);
        assert_eq!(table.len(), records, "[{label}] records");
        assert_eq!(folders, exp_folders, "[{label}] folders");
        assert_eq!(
            orphans, exp_orphans,
            "[{label}] records with a missing parent"
        );
        assert_eq!(extra, 0, "[{label}] no unknown properties");
        if label == "stock" {
            assert_eq!(table.records.iter().filter(|r| r.looping).count(), 119);
            assert_eq!(play, 115);
            assert_eq!(is_3d, 171);
        }
        for r in table.sounds() {
            assert!(r.max_radius >= r.min_radius, "[{label}] {}: radii", r.name);
            assert!((0.0..=100.0).contains(&r.volume), "[{label}] {}", r.name);
            assert!(r.category <= 6, "[{label}] {}: category", r.name);
        }
    }
}
