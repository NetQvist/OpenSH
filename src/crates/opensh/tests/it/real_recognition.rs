//! The recognition manual of the stock, OAE and GWX data (`#[ignore]`, `OPENSH_DATA`,
//! `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`; each set skipped if unset).
//!
//! - The book holds exactly the Sea units with a silhouette (`<Folder>_sil.tga`): stock 49
//!   of 56, OAE 185 of 200, GWX 170 of 186; no buoy, iceberg, barrier, mine or other prop
//!   (`UnitType` 14 and 16 never), every page's silhouette in the data.
//! - The game's pages (`RecognitionBook`) and the original-page list
//!   (`opensh_ui::recognition::load_book`) have the same classes in the same order:
//!   merchants first, then by `UnitType` and class id.
//! - Units without a page are no contacts (`ShipParams::contact`, category `Other`); units
//!   with one are.

use std::path::PathBuf;

use opensh::recognition_ui::RecognitionBook;
use opensh_sim::data::{UnitCatalog, load_entry};
use opensh_sim::state::{ClassParams, ShipCategory, UnitKind};
use opensh_ui::recognition::{is_merchant_type, load_book};
use opensh_vfs::Vfs;

fn root(var: &str) -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os(var)?);
    Some(if root.is_relative() {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root)
    } else {
        root
    })
}

#[test]
#[ignore = "needs OPENSH_DATA / OPENSH_DATA_OAE / OPENSH_DATA_GWX"]
fn real_recognition_manual_lists_only_ships() {
    for (var, expected, sea_units) in [
        ("OPENSH_DATA", 49, 56),
        ("OPENSH_DATA_OAE", 185, 200),
        ("OPENSH_DATA_GWX", 170, 186),
    ] {
        let Some(root) = root(var) else {
            println!("{var} not set; skipped");
            continue;
        };
        let vfs = Vfs::new([root]).unwrap();
        let book = RecognitionBook::load(&vfs, "en");
        let pages = load_book(&vfs, "en");
        println!(
            "[{var}] recognition manual: {} pages, {} original pages",
            book.len(),
            pages.len()
        );
        assert_eq!(book.len(), expected, "[{var}] pages");
        let classes: Vec<&str> = (0..book.len())
            .map(|i| book.get(i).unwrap().class.as_str())
            .collect();
        let original: Vec<&str> = pages.iter().map(|p| p.class.as_str()).collect();
        assert_eq!(classes, original, "[{var}] both lists, same order");
        // Order: merchants first, then by type and class id.
        let keys: Vec<_> = pages
            .iter()
            .map(|p| {
                (
                    !is_merchant_type(p.unit_type),
                    p.unit_type,
                    p.class.to_ascii_lowercase(),
                )
            })
            .collect();
        assert!(keys.is_sorted(), "[{var}] order");
        for p in &pages {
            let lower = p.class.to_ascii_lowercase();
            assert!(
                !["buoy", "iceberg", "churchill", "barr"]
                    .iter()
                    .any(|n| lower.starts_with(n)),
                "[{var}] prop in the book: {}",
                p.class
            );
            assert!(
                !matches!(p.unit_type, 14 | 16),
                "[{var}] {}: type {}",
                p.class,
                p.unit_type
            );
        }
        for i in 0..book.len() {
            let page = book.get(i).unwrap();
            assert!(
                vfs.exists(&page.silhouette),
                "[{var}] {}: {}",
                page.class,
                page.silhouette
            );
        }
        // Contacts: a Sea unit is one exactly when it has a page.
        let catalog = UnitCatalog::build(&vfs);
        let sea: Vec<_> = catalog
            .entries()
            .iter()
            .filter(|e| e.kind == UnitKind::Ship)
            .collect();
        assert_eq!(sea.len(), sea_units, "[{var}] Sea units");
        let mut props = Vec::new();
        for e in sea {
            let Ok(class) = load_entry(&vfs, e) else {
                continue;
            };
            let ClassParams::Ship(p) = &class.params else {
                continue;
            };
            let paged = book.find(&e.class_name).is_some();
            assert_eq!(p.contact, paged, "[{var}] {}: contact", e.class_name);
            if !paged {
                assert_eq!(
                    class.category(),
                    ShipCategory::Other,
                    "[{var}] {}",
                    e.class_name
                );
                props.push(e.class_name.clone());
            }
        }
        println!("[{var}] not in the book, no contacts: {props:?}");
        assert_eq!(props.len(), sea_units - expected, "[{var}] props");
        if var != "OPENSH_DATA" {
            assert!(
                props.iter().any(|c| c.starts_with("Buoy")),
                "[{var}] the buoys are props"
            );
        }
    }
}
