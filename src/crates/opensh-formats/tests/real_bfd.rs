//! Real-data tests for the terrain archive (`notes/formats/bfd.md`), group `real_bfd`.
//! Ignored by default; run with
//! `cargo test -p opensh-formats --release --test real_bfd -- --ignored --nocapture`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use opensh_formats::bfd::{self, BfdIndex, CellId};
use opensh_vfs::Vfs;

const BFI: &str = "data/Terrain/Data/TerrainData.BFI";
const BFD: &str = "data/Terrain/Data/TerrainData.BFD";

/// The configured data sets as (label, VFS); see `real_formats.rs`.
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

/// Index and every cell of every set: sizes add up, every entry decodes, mask values are
/// 0/1; prints the cell statistics of the note.
#[test]
#[ignore]
fn real_bfd_all_cells() {
    for (label, vfs) in data_sets() {
        let t = Instant::now();
        let index = BfdIndex::parse(&vfs.read(BFI).unwrap()).unwrap();
        let t_index = t.elapsed();
        assert_eq!(index.entry_count(), 129_600, "{label}");
        assert_eq!(index.other_entries(), 0, "{label}");
        assert_eq!(index.cells().count(), 64_800, "{label}");
        let t = Instant::now();
        let data = vfs.read(BFD).unwrap();
        let t_read = t.elapsed();
        assert_eq!(
            index.data_len(),
            data.len() as u64,
            "{label}: sizes sum to the file size"
        );

        let t = Instant::now();
        let (mut all_sea, mut all_land, mut mixed, mut sea_relief, mut odd_mask) = (0, 0, 0, 0, 0);
        let (mut relief_min, mut relief_max) = (u8::MAX, 0u8);
        let (mut zero_relief, mut uniform_relief) = (0, 0);
        let mut high: std::collections::BTreeMap<u8, (usize, Vec<String>)> = Default::default();
        for (id, e) in index.cells() {
            let mask = bfd::decode_mask(&data[e.mask.range().unwrap()])
                .unwrap_or_else(|err| panic!("{label} {} mask: {err}", id.label()));
            let relief = bfd::decode_relief(&data[e.relief.range().unwrap()])
                .unwrap_or_else(|err| panic!("{label} {} relief: {err}", id.label()));
            let land = mask.iter().filter(|&&v| v == 1).count();
            if mask.iter().any(|&v| v > 1) {
                odd_mask += 1;
                let mut values = std::collections::BTreeMap::<u8, usize>::new();
                for &v in mask.iter().filter(|&&v| v > 1) {
                    *values.entry(v).or_default() += 1;
                }
                println!("[{label}] {} mask values > 1: {values:?}", id.label());
            }
            match land {
                0 => all_sea += 1,
                n if n == mask.len() => all_land += 1,
                _ => mixed += 1,
            }
            if e.relief.size == 256 {
                sea_relief += 1;
            }
            if relief.iter().all(|&v| v == 0) {
                zero_relief += 1;
            }
            if relief.iter().all(|&v| v == relief[0]) {
                uniform_relief += 1;
            }
            for &v in relief.iter().filter(|&&v| v >= 250) {
                let h = high.entry(v).or_default();
                h.0 += 1;
                if h.1.last() != Some(&id.label()) && h.1.len() < 8 {
                    h.1.push(id.label());
                }
            }
            relief_min = relief_min.min(*relief.iter().min().unwrap());
            relief_max = relief_max.max(*relief.iter().max().unwrap());
        }
        let t_decode = t.elapsed();
        println!(
            "[{label}] index {:.1} ms, read {:.0} ms, decode all 64,800 cells {:.0} ms ({:.1} us/cell); \
             masks: {all_sea} all-sea, {all_land} all-land, {mixed} mixed, {odd_mask} with values > 1; \
             {sea_relief} relief entries of 256 bytes, {zero_relief} all-zero, {uniform_relief} uniform; \
             relief {relief_min}..{relief_max}; values >= 250 (samples, first cells): {high:?}",
            t_index.as_secs_f64() * 1e3,
            t_read.as_secs_f64() * 1e3,
            t_decode.as_secs_f64() * 1e3,
            t_decode.as_secs_f64() * 1e6 / 64_800.0,
        );
        let expected_odd = if label == "oae" { 15 } else { 0 };
        assert_eq!(odd_mask, expected_odd, "{label}");
        if label == "stock" {
            assert_eq!((all_sea, all_land, mixed), (38_789, 19_382, 6_629));
            assert_eq!((sea_relief, zero_relief), (34_767, 33_876));
            assert_eq!(relief_max, 255);
        }
    }
}

/// Neighbouring cells share their edge: the mask's last column equals the east
/// neighbour's first, and relief columns 120..125 equal the neighbour's 0..5.
#[test]
#[ignore]
fn real_bfd_cell_overlaps() {
    for (label, vfs) in data_sets() {
        let index = BfdIndex::parse(&vfs.read(BFI).unwrap()).unwrap();
        let data = vfs.read(BFD).unwrap();
        let (mut pairs, mut mask_ok, mut relief_ok) = (0, 0, 0);
        // A deterministic spread of cells (every 97th), each with its east neighbour.
        for (id, e) in index.cells().step_by(97) {
            let n = index.cell(id.east()).unwrap();
            let m1 = bfd::decode_mask(&data[e.mask.range().unwrap()]).unwrap();
            let m2 = bfd::decode_mask(&data[n.mask.range().unwrap()]).unwrap();
            let r1 = bfd::decode_relief(&data[e.relief.range().unwrap()]).unwrap();
            let r2 = bfd::decode_relief(&data[n.relief.range().unwrap()]).unwrap();
            let (ms, rs) = (bfd::MASK_SIDE, bfd::RELIEF_SIDE);
            pairs += 1;
            if (0..ms).all(|y| m1[y * ms + ms - 1] == m2[y * ms]) {
                mask_ok += 1;
            }
            if (0..rs).all(|y| (0..6).all(|k| r1[y * rs + 120 + k] == r2[y * rs + k])) {
                relief_ok += 1;
            }
        }
        println!(
            "[{label}] {pairs} east pairs: mask edge equal {mask_ok}, relief overlap equal {relief_ok}"
        );
        assert!(mask_ok * 100 >= pairs * 99, "{label}");
        assert!(relief_ok * 100 >= pairs * 99, "{label}");
        // Known cells exist.
        for name in ["W005N049", "E010N055"] {
            assert!(index.cell(CellId::parse(name).unwrap()).is_some());
        }
    }
}
