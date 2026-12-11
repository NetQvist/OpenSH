//! Real-data tests (ADR 0004): run every parser over every file of the data sets named by
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`. Ignored by default; run with
//! `cargo test -p opensh-formats --release -- --ignored --nocapture real_` (or one group,
//! e.g. `real_tga`). Expected counts come
//! from `notes/formats/`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use opensh_formats::container::Container;
use opensh_formats::ini::{Comments, Ini, WarningKind};
use opensh_formats::scene::{NodeKind, Scene};
use opensh_formats::tga;
use opensh_vfs::Vfs;

const CONTAINER_EXTS: [&str; 7] = ["dat", "sim", "zon", "dsd", "val", "cam", "anm"];

/// The configured data sets as (label, VFS). Empty (with a message) if none is set.
/// Relative roots are taken relative to the workspace (`src/`), like `cargo run`.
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
            let vfs = Vfs::new([root]).expect("data root readable");
            out.push((label, vfs));
        }
    }
    if out.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
    out
}

#[test]
#[ignore]
fn real_ini_all_files() {
    for (label, vfs) in data_sets() {
        let mut files = 0;
        let mut strict = 0;
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        for ext in ["cfg", "eqp", "sns", "ini", "log"] {
            for e in vfs.files_with_extension(ext) {
                let ini = Ini::parse(&vfs.read(&e.path).unwrap(), Comments::for_extension(ext));
                files += 1;
                if ini.is_strict() {
                    strict += 1;
                }
                let mut seen: Vec<String> = ini
                    .warnings
                    .iter()
                    .map(|w| {
                        match &w.kind {
                            WarningKind::DuplicateKey { .. } => "duplicate key",
                            WarningKind::DuplicateSection(_) => "duplicate section",
                            WarningKind::KeyBeforeSection => "key before section",
                            WarningKind::HeaderTrailingText => "header trailing text",
                            WarningKind::BadLine => "bad line",
                        }
                        .to_string()
                    })
                    .collect();
                seen.sort();
                seen.dedup();
                for k in seen {
                    *kinds.entry(format!("{ext}: {k}")).or_default() += 1;
                }
            }
        }
        println!(
            "[{label}] ini dialect: {files} files, {strict} strict; files per warning: {kinds:#?}"
        );
        assert!(files > 0);
    }
}

#[test]
#[ignore]
fn real_tga_all_files() {
    for (label, vfs) in data_sets() {
        let mut ok = 0;
        let mut failures = Vec::new();
        for e in vfs.files_with_extension("tga") {
            match tga::decode(&vfs.read(&e.path).unwrap()) {
                Ok(img) => {
                    assert_eq!(img.rgba.len(), (img.width * img.height * 4) as usize);
                    ok += 1;
                }
                Err(err) => failures.push(format!("{}: {err}", e.path)),
            }
        }
        println!("[{label}] tga: {ok} decoded, {} failed", failures.len());
        for f in &failures {
            println!("  {f}");
        }
        assert!(failures.is_empty(), "{label}: TGA decode failures");
    }
}

#[test]
#[ignore]
fn real_container_walk_all_files() {
    for (label, vfs) in data_sets() {
        let (mut ok, mut empty) = (0, 0);
        let mut variants: BTreeMap<u32, usize> = BTreeMap::new();
        for ext in CONTAINER_EXTS {
            for e in vfs.files_with_extension(ext) {
                let data = vfs.read(&e.path).unwrap();
                if data.is_empty() {
                    empty += 1;
                    continue;
                }
                let c = Container::parse(&data)
                    .unwrap_or_else(|err| panic!("{label} {}: {err}", e.path));
                *variants.entry(c.variant).or_default() += 1;
                ok += 1;
            }
        }
        println!("[{label}] container: {ok} walked to EOF, {empty} empty; variants {variants:X?}");
        if label == "stock" {
            assert_eq!(empty, 0);
        }
    }
}

#[test]
#[ignore]
fn real_scene_all_files() {
    for (label, vfs) in data_sets() {
        let mut stats: BTreeMap<&str, usize> = BTreeMap::new();
        let mut failures = Vec::new();
        let mut warned_files = Vec::new();
        for ext in CONTAINER_EXTS {
            for e in vfs.files_with_extension(ext) {
                let data = vfs.read(&e.path).unwrap();
                if data.is_empty() {
                    continue;
                }
                let s = match Scene::parse(&data) {
                    Ok(s) => s,
                    Err(err) => {
                        failures.push(format!("{}: {err}", e.path));
                        continue;
                    }
                };
                *stats.entry("files").or_default() += 1;
                *stats.entry("meshes").or_default() += s.meshes.len();
                *stats.entry("materials").or_default() += s.materials.len();
                *stats.entry("nodes").or_default() += s.nodes.len();
                *stats.entry("instances").or_default() += s.instances.len();
                *stats.entry("controllers").or_default() += s.controllers.len();
                *stats.entry("names").or_default() += s.names.len();
                if !s.warnings.is_empty() {
                    warned_files.push(format!("{}: {}", e.path, s.warnings[0].message));
                }
                check_scene(&s, &mut stats);
            }
        }
        println!("[{label}] scenes: {stats:#?}");
        println!("[{label}] {} parse failures", failures.len());
        for f in &failures {
            println!("  {f}");
        }
        println!("[{label}] {} files with warnings", warned_files.len());
        for f in warned_files.iter().take(20) {
            println!("  {f}");
        }
        assert!(failures.is_empty(), "{label}: every scene file must parse");
        if label == "stock" {
            assert!(
                warned_files.is_empty(),
                "stock scenes must parse without warnings"
            );
        }
    }
}

/// Cross-checks a parsed scene and counts deviations into `stats`.
fn check_scene(s: &Scene, stats: &mut BTreeMap<&'static str, usize>) {
    for m in &s.meshes {
        let (nv, nt) = (m.positions.len(), m.uvs.len());
        for f in &m.faces {
            if f.positions.iter().any(|&i| i as usize >= nv) {
                *stats
                    .entry("faces with vertex index out of range")
                    .or_default() += 1;
            }
            if f.uvs.iter().any(|&i| i as usize >= nt) {
                *stats.entry("faces with uv index out of range").or_default() += 1;
            }
        }
    }
    for n in &s.nodes {
        if !n.mesh.is_none() && s.mesh(n.mesh).is_none() {
            *stats.entry("nodes with unresolved mesh").or_default() += 1;
        }
        if !n.parent.is_none() && s.node(n.parent).is_none() {
            *stats.entry("nodes with parent outside file").or_default() += 1;
        }
        match &n.kind {
            NodeKind::Light(_) => *stats.entry("light nodes").or_default() += 1,
            NodeKind::Room { .. } => *stats.entry("room nodes").or_default() += 1,
            NodeKind::Other { .. } => *stats.entry("nodes with raw tail").or_default() += 1,
            NodeKind::Plain => {}
        }
    }
    for m in &s.materials {
        if let Some(t) = &m.texture {
            match &t.embedded {
                Some(bytes) if bytes.is_empty() => {
                    *stats.entry("empty embedded textures").or_default() += 1
                }
                Some(bytes) => {
                    *stats.entry("embedded textures").or_default() += 1;
                    if tga::decode(bytes).is_err() {
                        *stats
                            .entry("embedded textures failing to decode")
                            .or_default() += 1;
                    }
                }
                None => *stats.entry("external texture references").or_default() += 1,
            }
        }
    }
    for c in &s.controllers {
        *stats.entry("controller data records").or_default() += c.data.len();
    }
}
