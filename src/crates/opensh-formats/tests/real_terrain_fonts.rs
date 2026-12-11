//! Real-data tests for `.off`, `.RL` and `.raw` (ADR 0004). Ignored by default; run with
//! `cargo test -p opensh-formats --release -- --ignored --nocapture`. Expected counts come
//! from `notes/formats/off.md`, `rl.md`, `raw.md`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use opensh_formats::off::Font;
use opensh_formats::raw::Raster;
use opensh_formats::rl::decode_rl;
use opensh_formats::tga;
use opensh_vfs::Vfs;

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
fn real_off_all_files() {
    for (label, vfs) in data_sets() {
        let (mut files, mut no_pair, mut outside, mut dup) = (0, 0, 0, 0);
        for e in vfs.files_with_extension("off") {
            let font = Font::parse(&vfs.read(&e.path).unwrap())
                .unwrap_or_else(|err| panic!("[{label}] {}: {err}", e.path));
            files += 1;
            let mut codes = HashSet::new();
            for g in &font.glyphs {
                if !codes.insert(g.code) {
                    dup += 1;
                }
            }
            let tga_path = format!("{}.tga", &e.path[..e.path.len() - 4]);
            if !vfs.exists(&tga_path) {
                no_pair += 1;
                continue;
            }
            let img = tga::decode(&vfs.read(&tga_path).unwrap()).unwrap();
            for g in &font.glyphs {
                if g.x + g.width > img.width || g.y + g.height > img.height {
                    outside += 1;
                }
            }
        }
        println!(
            "[{label}] fonts: {files} parsed, {no_pair} without .tga, {outside} glyph rects outside atlas, {dup} duplicate codes"
        );
        assert_eq!(dup, 0);
        // Known data slips (off.md): one stock digit glyph ends 1 px past its atlas (also in
        // the mods); two GWX fonts have tables that do not match their atlas (28 rects).
        let expected_outside = if label == "gwx" { 29 } else { 1 };
        assert_eq!(outside, expected_outside, "[{label}] rects outside atlas");
        let expected = match label {
            "stock" => (14, 0),
            "oae" => (21, 2),
            _ => (22, 0),
        };
        assert_eq!((files, no_pair), expected, "[{label}]");
    }
}

#[test]
#[ignore]
fn real_rl_map2_tiles() {
    for (label, vfs) in data_sets() {
        let Some(map) = vfs
            .entry("data/Terrain/Maps/Map2/21600_10800.raw")
            .map(|e| vfs.read(&e.path).unwrap())
        else {
            continue;
        };
        let (w, h) = (21600usize, 10800usize);
        assert_eq!(map.len(), w * h);
        let (mut tiles, mut identical) = (0, 0);
        for r in 0..9 {
            for c in 0..18 {
                let p = format!("data/Terrain/Maps/Map2/Tile_{r:03}_{c:03}.RL");
                let Ok(bytes) = vfs.read(&p) else { continue };
                let tile = decode_rl(&bytes).unwrap_or_else(|e| panic!("[{label}] {p}: {e}"));
                assert_eq!(tile.len(), 1_440_000, "[{label}] {p}");
                tiles += 1;
                let same = (0..1200).all(|y| {
                    let o = (r * 1200 + y) * w + c * 1200;
                    tile[y * 1200..(y + 1) * 1200] == map[o..o + 1200]
                });
                if same {
                    identical += 1;
                }
            }
        }
        println!("[{label}] RL tiles: {tiles} decoded, {identical} equal to the raw block");
        assert_eq!(tiles, 162);
        if label == "stock" {
            assert_eq!(identical, 162);
        }
    }
}

#[test]
#[ignore]
fn real_raw_maps() {
    for (label, vfs) in data_sets() {
        let load = |p: &str, dims: (u32, u32)| {
            let e = vfs
                .entry(p)
                .unwrap_or_else(|| panic!("[{label}] missing {p}"));
            if let Some(d) = Raster::dimensions_from_name(&e.path) {
                assert_eq!(d, dims);
            }
            Raster::new(vfs.read(p).unwrap(), dims.0, dims.1)
                .unwrap_or_else(|err| panic!("[{label}] {p}: {err}"))
        };
        let map1 = load("data/Terrain/Maps/Map1/4320_2160.raw", (4320, 2160));
        let map2 = load("data/Terrain/Maps/Map2/21600_10800.raw", (21600, 10800));
        let types = load("data/Terrain/TerrainTypes.raw", (2160, 1080));
        assert_eq!(types.data.len(), 2_332_800);
        let mut equal = 0u64;
        for y in 0..2160 {
            for x in 0..4320 {
                if map1.get(x, y) == map2.get(5 * x + 2, 5 * y + 2) {
                    equal += 1;
                }
            }
        }
        let total = 4320u64 * 2160;
        println!(
            "[{label}] Map1 == Map2[5y+2][5x+2]: {equal}/{total} = {:.2} %",
            equal as f64 * 100.0 / total as f64
        );
        if label == "stock" {
            assert_eq!(equal, total);
        }
        // Georeference check from the notes: Kiel (54.34 N, 10.15 E) is pixel (1140, 213).
        let (lon, lat) = types.pixel_center_lon_lat(1140, 213);
        assert!((lon - 10.15).abs() < 0.5 && (lat - 54.34).abs() < 0.5);
        assert_eq!(
            types.sample_lon_lat(10.15, 54.34),
            types.get(1140, 213).unwrap()
        );
    }
}
