//! Real-data tests for the 2D layout file and its string tables (ADR 0004). Ignored by
//! default; run with `cargo test -p opensh-formats --release -- --ignored --nocapture
//! real_menu`. Expected counts come from `notes/formats/menu-ini.md`.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use opensh_formats::menu::{ItemId, ItemKind, MenuLayout, StringTable};
use opensh_formats::tga;
use opensh_vfs::Vfs;

const LAYOUT: &str = "data/Menu/menu_1024_768.ini";

/// The configured data sets as (label, VFS). Empty (with a message) if none is set.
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

fn layout(vfs: &Vfs) -> MenuLayout {
    MenuLayout::parse(&vfs.read(LAYOUT).expect("layout file"))
}

#[test]
#[ignore]
fn real_menu_layout_structure() {
    for (label, vfs) in data_sets() {
        let t = std::time::Instant::now();
        let m = layout(&vfs);
        let elapsed = t.elapsed();
        let by_id = m.index_by_id();
        let pages = m.items.iter().filter(|i| i.kind == ItemKind::Page).count();
        let unresolved = m
            .items
            .iter()
            .filter(|i| matches!(i.parent, Some(p) if p.0 != 0 && !by_id.contains_key(&p)))
            .count();
        let no_parent = m.items.iter().filter(|i| i.parent.is_none()).count();
        let no_pos = m.items.iter().filter(|i| i.pos.is_none()).count();
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        for i in &m.items {
            *kinds.entry(format!("{:?}", i.kind)).or_default() += 1;
        }
        let fonts_missing = m
            .items
            .iter()
            .filter_map(|i| i.font)
            .filter(|f| m.font(*f).is_none())
            .count();
        let mats: Vec<&str> = m
            .items
            .iter()
            .flat_map(|i| i.materials.iter().flatten())
            .map(|mat| mat.path.as_str())
            .collect();
        let missing = mats.iter().filter(|p| !vfs.exists(p)).count();
        println!(
            "[{label}] {} items ({} skipped), {pages} pages, {} page list entries, {} fonts, \
             {unresolved} unresolved parents, {no_parent} without ParentID, {no_pos} without Pos, \
             {} material paths ({missing} missing), {fonts_missing} unknown font refs, {elapsed:?}",
            m.items.len(),
            m.skipped.len(),
            m.pages.len(),
            m.fonts.len(),
            mats.len()
        );
        println!("[{label}] kinds {kinds:?}");
        let expected_items = match label {
            "stock" => 2812,
            "oae" => 3242,
            _ => 3296,
        };
        assert_eq!(m.items.len() + m.skipped.len(), expected_items, "[{label}]");
        assert_eq!(m.pages.len(), 87, "[{label}]");
        assert_eq!(unresolved, 0, "[{label}]");
        if label == "stock" {
            assert_eq!(pages, 82);
            assert_eq!(m.fonts.len(), 14);
            assert_eq!(mats.len(), 7407);
            assert_eq!(missing, 0);
            assert_eq!(no_pos, 0);
        }
    }
}

/// Positions are y-up: an item's `y` is its top edge, upwards from the parent's top edge
/// (pages are `0,0,0,0`, so page children are measured from the canvas bottom). Counts how
/// many items land inside the canvas under the y-up and the y-down reading.
#[test]
#[ignore]
fn real_menu_coordinates_are_y_up() {
    for (label, vfs) in data_sets() {
        let m = layout(&vfs);
        let by_id = m.index_by_id();
        // Absolute (x, top) under both readings; canvas height chosen per page below.
        let mut abs: HashMap<ItemId, (f32, f32, f32)> = HashMap::new(); // x, y_up_top, y_down_top
        fn resolve(
            id: ItemId,
            m: &MenuLayout,
            by_id: &HashMap<ItemId, usize>,
            abs: &mut HashMap<ItemId, (f32, f32, f32)>,
            depth: u32,
        ) -> Option<(f32, f32, f32)> {
            if let Some(v) = abs.get(&id) {
                return Some(*v);
            }
            let item = &m.items[*by_id.get(&id)?];
            let pos = item.pos?;
            let parent = match item.parent {
                Some(p) if p.0 != 0 && depth < 16 => resolve(p, m, by_id, abs, depth + 1)?,
                _ => (0.0, 0.0, 0.0),
            };
            let v = (parent.0 + pos.x, parent.1 + pos.y, parent.2 + pos.y);
            abs.insert(id, v);
            Some(v)
        }
        let (mut total, mut up_in, mut down_in) = (0, 0, 0);
        for item in &m.items {
            if matches!(item.kind, ItemKind::Page) {
                continue;
            }
            let Some(pos) = item.pos else { continue };
            let Some((x, yu, yd)) = resolve(item.id, &m, &by_id, &mut abs, 0) else {
                continue;
            };
            let (cw, ch) = if x + pos.w > 1100.0 || pos.w > 1100.0 {
                (1920.0, 1080.0)
            } else if label == "stock" {
                (1024.0, 768.0)
            } else {
                // Mods: unknown per item; accept either canvas.
                (1920.0, 1080.0)
            };
            total += 1;
            let inside_x = x >= -1.0 && x + pos.w <= cw + 1.0;
            let top_up = ch - yu;
            if inside_x && top_up >= -1.0 && top_up + pos.h <= ch + 1.0 {
                up_in += 1;
            }
            if inside_x && yd >= -1.0 && yd + pos.h <= ch + 1.0 {
                down_in += 1;
            }
        }
        println!(
            "[{label}] {total} placed items: {up_in} inside the canvas read y-up, {down_in} read y-down"
        );
        assert!(
            up_in > down_in,
            "[{label}] y-up must explain the data better"
        );
    }
}

/// Crop rectangles: is `v` measured from the top of the displayed image? Compares the mean
/// alpha/brightness inside the top-down and the bottom-up reading of each crop on images
/// with an alpha channel and counts where only one reading hits ink.
#[test]
#[ignore]
fn real_menu_crop_orientation() {
    for (label, vfs) in data_sets() {
        let m = layout(&vfs);
        let mut cache: HashMap<String, Option<tga::Image>> = HashMap::new();
        let (mut checked, mut only_top, mut only_bottom) = (0, 0, 0);
        for mat in m.items.iter().flat_map(|i| i.materials.iter().flatten()) {
            let Some([u, v, w, h]) = mat.crop else {
                continue;
            };
            if (v - (1.0 - v - h)).abs() < 1e-3 || v < 0.0 || v + h > 1.0 + 1e-4 {
                continue; // symmetric (same rows either way) or running off the image
            }
            let img = cache
                .entry(mat.path.to_ascii_lowercase())
                .or_insert_with(|| vfs.read(&mat.path).ok().and_then(|b| tga::decode(&b).ok()));
            let Some(img) = img else { continue };
            let ink = |v0: f32| -> f64 {
                let (iw, ih) = (img.width as f32, img.height as f32);
                let x0 = (u * iw) as u32;
                let x1 = (((u + w) * iw) as u32).min(img.width);
                let y0 = (v0 * ih).max(0.0) as u32;
                let y1 = (((v0 + h) * ih) as u32).min(img.height);
                let mut sum = 0.0;
                let mut n = 0.0;
                for y in y0..y1 {
                    for x in x0..x1 {
                        let i = ((y * img.width + x) * 4) as usize;
                        sum += f64::from(img.rgba[i + 3]);
                        n += 1.0;
                    }
                }
                if n > 0.0 { sum / n } else { 0.0 }
            };
            let top = ink(v);
            let bottom = ink(1.0 - v - h);
            checked += 1;
            if top > 8.0 && bottom < 1.0 {
                only_top += 1;
            } else if bottom > 8.0 && top < 1.0 {
                only_bottom += 1;
            }
        }
        println!(
            "[{label}] asymmetric crops {checked}: ink only in the top-down reading {only_top}, only bottom-up {only_bottom}"
        );
        assert!(only_top > only_bottom * 2, "[{label}]");
    }
}

#[test]
#[ignore]
fn real_menu_strings() {
    for (label, vfs) in data_sets() {
        let m = layout(&vfs);
        for lang in ["en", "de", "fr"] {
            let path = format!("data/Menu/{lang}_menu.txt");
            let Ok(bytes) = vfs.read(&path) else { continue };
            let t = StringTable::parse(&bytes);
            let ids: Vec<u32> = m
                .items
                .iter()
                .flat_map(|i| i.text.iter().chain(&i.tooltip_text).chain(&i.text_ids))
                .copied()
                .collect();
            let missing = ids.iter().filter(|id| t.get(**id).is_none()).count();
            println!(
                "[{label}] {lang}: {} strings, {} references, {missing} unresolved",
                t.len(),
                ids.len()
            );
            if label == "stock" && lang == "en" {
                assert_eq!(t.len(), 2001);
            }
        }
    }
}
