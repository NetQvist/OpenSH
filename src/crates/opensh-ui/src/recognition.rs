//! The recognition manual's contents from the data: every sea unit with a side-view
//! silhouette (`data/Sea/<Base>/<Base>_sil.tga`), its `[Unit]` dimensions from
//! `<Base>.cfg` and its display name from `data/Sea/<Language>Names.cfg`
//! (`notes/formats/cfg.md`, `documentation/game/periscope-and-tdc.md`, "Recognition manual").
//!
//! Which units: exactly the Sea units with a silhouette. In all three data sets the units
//! without one are the props (stock: the 7 icebergs; the packs add buoys, barriers, a
//! drifting mine and a seaplane), so buoys and the like never get a page
//! (`notes/content/units/unit-folders.md`, "Recognition manual").
//!
//! The book's order is our choice (the original's page order is not observed): merchants
//! (`UnitType` 100–105) first, then the rest, each by `UnitType` (the roster's ship
//! categories), then by class id; the same in every language. The game's own pages
//! (`opensh::recognition_ui`) take this list and order.

use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::Vfs;

use crate::hud::RecognitionEntry;

/// One page of the book with the unit's identity.
#[derive(Debug, Clone, PartialEq)]
pub struct BookPage {
    /// `[Unit] ClassName` (what missions and the simulation call the class).
    pub class: String,
    /// `[Unit] UnitType`.
    pub unit_type: i64,
    /// What the page shows.
    pub entry: RecognitionEntry,
}

/// The names file of a text language (`en`, `de`, `fr`; others fall back to English).
fn names_file(lang: &str) -> &'static str {
    match lang {
        "de" | "ge" => "data/Sea/GermanNames.cfg",
        "fr" => "data/Sea/FrenchNames.cfg",
        _ => "data/Sea/EnglishNames.cfg",
    }
}

/// The display names of every ship, boat and aircraft class in a text language (the names
/// files of `data/Sea`, `data/Submarine` and `data/Air`; a class the language lacks takes its
/// English name).
#[derive(Debug, Clone, Default)]
pub struct ClassNames(std::collections::BTreeMap<String, String>);

impl ClassNames {
    /// The names in `lang`.
    pub fn load(vfs: &Vfs, lang: &str) -> Self {
        use crate::screens::museum::{ROOTS, names_file, read_names};
        let mut names = std::collections::BTreeMap::new();
        for lang in ["en", lang] {
            for root in ROOTS {
                names.extend(read_names(vfs, &names_file(root, lang)));
            }
        }
        Self(names)
    }

    /// The display name of `class`; the class itself where no file names it.
    pub fn name<'a>(&'a self, class: &'a str) -> &'a str {
        self.0
            .get(&class.trim().to_ascii_lowercase())
            .map_or(class, String::as_str)
    }
}

/// The recognition manual of a data set: sea units with a silhouette, sorted.
pub fn load_book(vfs: &Vfs, lang: &str) -> Vec<BookPage> {
    let names = |file: &str| {
        vfs.read(file)
            .ok()
            .map(|b| Ini::parse(&b, Comments::Inline))
    };
    let local = names(names_file(lang));
    let english = names(names_file("en"));
    let mut pages = Vec::new();
    for e in vfs.files_in("data/Sea") {
        let parts: Vec<&str> = e.path.split(['/', '\\']).collect();
        let [_, _, dir, file] = parts.as_slice() else {
            continue;
        };
        let Some(base) = file
            .strip_suffix(".cfg")
            .or_else(|| file.strip_suffix(".CFG"))
        else {
            continue;
        };
        if !base.eq_ignore_ascii_case(dir) {
            continue;
        }
        let sil = format!("data/Sea/{dir}/{base}_sil.tga");
        if !vfs.exists(&sil) {
            continue;
        }
        let Ok(bytes) = vfs.read(&e.path) else {
            continue;
        };
        let ini = Ini::parse(&bytes, Comments::Inline);
        let Some(unit) = ini.section("Unit") else {
            continue;
        };
        let class = unit.get("ClassName").unwrap_or(base).trim().to_string();
        let f = |k: &str| unit.get_f64(k).map(|v| v as f32);
        let name = [&local, &english]
            .into_iter()
            .flatten()
            .find_map(|n| n.get("Names", &class))
            .map_or_else(|| class.clone(), |s| s.trim().to_string());
        pages.push(BookPage {
            unit_type: unit.get_i64("UnitType").unwrap_or(i64::MAX),
            entry: RecognitionEntry {
                name,
                silhouette: Some(sil),
                length: f("Length"),
                beam: f("Width").or_else(|| f("Beam")),
                tonnage: f("Displacement"),
                speed: f("MaxSpeed"),
                draft: f("Draft"),
                mast: f("Mast"),
            },
            class,
        });
    }
    pages.sort_by_cached_key(|p| {
        (
            !is_merchant_type(p.unit_type),
            p.unit_type,
            p.class.to_ascii_lowercase(),
        )
    });
    pages
}

/// Merchant and civilian `UnitType` codes (100–105).
pub fn is_merchant_type(unit_type: i64) -> bool {
    (100..=105).contains(&unit_type)
}
