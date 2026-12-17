//! The MUSEUM (`Page Museum`; `notes/observed/ui/museum.md`, `notes/manual/game-modes-and-menus.md`,
//! "Museum"): the units of the data browsed by Nationality, Category, Class and Versions
//! (Year), with the unit's museum text in Info and its model in the 3D view above the
//! lists.
//!
//! The catalogue ([`MuseumCatalog::load`]) joins the roster (`data/Roster/<Country>/<Sea|
//! Submarine|Air>/<Class>.cfg`: `UnitType`, appearance and disappearance dates;
//! `notes/content/units/roster.md`) with the unit folders (`data/<Sea|Submarine|Air>/<Folder>/`
//! with `<Folder>.cfg` naming the `ClassName` and `<Folder>.dat` the model) and the
//! class display names (`<root>/<Language>Names.cfg`). A class shows under every roster
//! folder (country) that lists it and whose unit folder has a model and a museum log
//! (the observer, 2026-12-13: grouped by roster folder, the mods' `Environmental` exhibits
//! included); countries in the folders' listing order (case-insensitive, as the file
//! system lists them: "RedCross", "Romania", "RSI"). Categories are Warships (`Sea`,
//! `UnitType` below 100), Merchants (`Sea`, 100 and up), U-Boats (the `Submarine` folder)
//! and Aircraft (the `Air` folder), in the observed order; classes sort by [`type_rank`],
//! then name. Versions are the years 1939..1945 inside the class's dates; a year
//! picks the equipment date of the model ([`version_date`]). Info is the unit's museum
//! log (`notes/formats/log.md`: `[MUSEUM] Text=`, `|` line breaks) in the text language,
//! else English.
//!
//! The 3D view is drawn by the game: the screen publishes what to show (`view`) and
//! the game renders it under the page (the page's top is open: `Capture mouse` marks the
//! area, [`VIEW_ITEM`]).

use std::collections::BTreeMap;

use opensh_formats::ini::{Comments, Ini};
use opensh_formats::menu::ItemId;
use opensh_formats::text::decode_cp1252;
use opensh_vfs::Vfs;

use super::{Nav, Screen, ScreenCtx};
use crate::state::UiEvent;

/// The page.
pub const PAGE: &str = "Page Museum";

/// The page's `Capture mouse` item: the 3D view's area (mouse drags orbit the model).
pub const VIEW_ITEM: u32 = 0x0C00_0009;

/// Stock ids of the page.
mod ids {
    /// Nationality list.
    pub const NATIONS: u32 = 0x0C00_0006;
    /// Category list.
    pub const CATEGORIES: u32 = 0x0C00_0001;
    /// Class list.
    pub const CLASSES: u32 = 0x0C00_000A;
    /// Versions (Year) list.
    pub const YEARS: u32 = 0x0C00_0003;
    /// Info (scroll text).
    pub const INFO: u32 = 0x0C00_0021;
}

/// Rows a list shows at once (observed: ten nationalities).
const VISIBLE_ROWS: usize = 10;

/// First and last year offered (the game's war years).
pub const YEARS: (i32, i32) = (1939, 1945);

/// A museum category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    /// Warships (string 1437).
    Warships,
    /// Merchants (1436).
    Merchants,
    /// U-Boats (1435).
    UBoats,
    /// Aircraft (1438).
    Aircraft,
}

impl Category {
    /// Its menu string.
    pub fn string(self) -> u32 {
        match self {
            Category::Warships => 1437,
            Category::Merchants => 1436,
            Category::UBoats => 1435,
            Category::Aircraft => 1438,
        }
    }

    /// The category of a unit of `root` (`Sea`, `Submarine`, `Air`) and `UnitType`; `None`
    /// for other roots (land units). Props are left out by their missing museum log.
    pub fn of(root: &str, unit_type: i64) -> Option<Category> {
        match root {
            "Submarine" => Some(Category::UBoats),
            "Air" => Some(Category::Aircraft),
            "Sea" if unit_type < 100 => Some(Category::Warships),
            "Sea" => Some(Category::Merchants),
            _ => None,
        }
    }
}

/// One class as the museum lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct MuseumClass {
    /// `ClassName`.
    pub class: String,
    /// The display name (names file, else the roster's `DisplayName`, else the class).
    pub name: String,
    /// `UnitType`.
    pub unit_type: i64,
    /// Class dates `YYYYMMDD` (this country's roster file).
    pub dates: (u32, u32),
    /// The years offered.
    pub years: Vec<i32>,
    /// The unit folder (`data/Sea/<Folder>`).
    pub folder: String,
    /// The model (`<folder>/<Folder>.dat`).
    pub model: String,
}

/// One category of a country.
#[derive(Debug, Clone, PartialEq)]
pub struct MuseumCategory {
    /// Which.
    pub category: Category,
    /// Its classes, in list order.
    pub classes: Vec<MuseumClass>,
}

/// One country.
#[derive(Debug, Clone, PartialEq)]
pub struct MuseumNation {
    /// The roster folder's name (shown as is, as observed: `FreeFrench`, `NewZealand`).
    pub name: String,
    /// Its categories, in the observed order.
    pub categories: Vec<MuseumCategory>,
}

/// Everything the museum lists.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MuseumCatalog {
    /// Countries in alphabetical order.
    pub nations: Vec<MuseumNation>,
}

/// A unit folder: its model and kind.
#[derive(Debug, Clone)]
struct UnitFolder {
    root: &'static str,
    folder: String,
    model: String,
    unit_type: i64,
}

/// The unit-folder roots the museum shows.
const ROOTS: [&str; 3] = ["Sea", "Submarine", "Air"];

/// The names file of `root` for a text language (`en`, `de`, `fr`).
fn names_file(root: &str, lang: &str) -> String {
    let prefix = match lang.to_ascii_lowercase().as_str() {
        "de" | "ge" => "German",
        "fr" => "French",
        _ => "English",
    };
    format!("data/{root}/{prefix}Names.cfg")
}

/// `[Names]` of a names file (class name lower case → display name).
fn read_names(vfs: &Vfs, path: &str) -> BTreeMap<String, String> {
    let Ok(bytes) = vfs.read(path) else {
        return BTreeMap::new();
    };
    let ini = Ini::parse(&bytes, Comments::Inline);
    ini.section("Names")
        .map(|s| {
            s.pairs()
                .into_iter()
                .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
                .filter(|(_, v)| !v.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// A `YYYYMMDD` value (the first number of the value).
fn date(v: Option<&str>) -> Option<u32> {
    let v = v?.trim();
    let end = v.find(|c: char| !c.is_ascii_digit()).unwrap_or(v.len());
    v[..end].parse().ok()
}

/// The years of [`YEARS`] a class with these dates exists in (an open end: to 1945).
pub fn years_of(appearance: u32, disappearance: u32) -> Vec<i32> {
    let first = (appearance / 10_000) as i32;
    let last = if disappearance == 0 {
        YEARS.1
    } else {
        (disappearance / 10_000) as i32
    };
    (first.max(YEARS.0)..=last.min(YEARS.1)).collect()
}

/// Month and day of a version's equipment date (1 June, twoteam/behaviour_spec_two_team.md
/// 10.4 (A); no data key holds it).
const VERSION_MONTH_DAY: u32 = 601;

/// The equipment date of a version: 1 June of `year`, kept inside the
/// class's dates (twoteam/behaviour_spec_two_team.md 10.4 (A)).
pub fn version_date(year: i32, dates: (u32, u32)) -> u32 {
    let mid = u32::try_from(year).unwrap_or(1939) * 10_000 + VERSION_MONTH_DAY;
    let hi = if dates.1 == 0 { u32::MAX } else { dates.1 };
    mid.clamp(dates.0.min(hi), hi)
}

/// The `Text` of a museum log (`notes/formats/log.md`): the value after `Text=` in
/// `[MUSEUM]`, with a value continued on the next physical lines joined by a line break;
/// `None` for a placeholder log without text.
pub fn museum_text(bytes: &[u8]) -> Option<String> {
    let text = decode_cp1252(bytes);
    let mut value: Option<String> = None;
    let mut in_museum = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            if value.is_some() {
                break;
            }
            in_museum = t.eq_ignore_ascii_case("[MUSEUM]");
            continue;
        }
        if !in_museum {
            continue;
        }
        match (&mut value, t.split_once('=')) {
            (None, Some((k, v))) if k.trim().eq_ignore_ascii_case("Text") => {
                value = Some(v.trim().to_string());
            }
            (Some(_), Some(_)) => break,
            (Some(v), None) if !t.is_empty() => {
                v.push('|');
                v.push_str(t);
            }
            _ => {}
        }
    }
    value.filter(|v| !v.trim().is_empty())
}

/// The Info text of a unit folder for a text language (`<Folder>_<lang>.log`, German also
/// `_de`; else English; else any museum log of the folder): `|` line breaks.
pub fn info_text(vfs: &Vfs, folder: &str, lang: &str) -> String {
    let suffixes: &[&str] = match lang.to_ascii_lowercase().as_str() {
        "de" | "ge" => &["_ge.log", "_de.log", "_en.log"],
        "fr" => &["_fr.log", "_en.log"],
        _ => &["_en.log"],
    };
    let logs: Vec<String> = vfs
        .files_in(folder)
        .into_iter()
        .filter(|e| e.extension() == "log")
        .map(|e| e.path.clone())
        .collect();
    let find = |suffix: &str| {
        logs.iter()
            .find(|p| p.to_ascii_lowercase().ends_with(suffix))
            .and_then(|p| vfs.read(p).ok())
            .and_then(|b| museum_text(&b))
    };
    suffixes
        .iter()
        .find_map(|s| find(s))
        .or_else(|| {
            logs.iter()
                .filter_map(|p| vfs.read(p).ok())
                .find_map(|b| museum_text(&b))
        })
        .unwrap_or_default()
}

/// The list order of a `UnitType` (lower first). Warships from the largest down, the
/// auxiliary cruiser (13) and minelayer (12) after the light cruisers (Likely, from the
/// observed lists, `notes/observed/ui/museum.md`: American escort carriers, destroyers,
/// destroyer escorts, then patrol craft; British battleships, fleet carrier, escort carrier,
/// light cruisers, auxiliary cruiser, destroyers; names in order within a type); other
/// kinds by their code.
pub fn type_rank(unit_type: i64) -> i64 {
    const WARSHIPS: [i64; 14] = [11, 10, 9, 8, 7, 6, 13, 12, 5, 4, 3, 2, 1, 0];
    WARSHIPS
        .iter()
        .position(|&t| t == unit_type)
        .map_or(unit_type + 100, |p| p as i64)
}

/// The unit folders of the shown roots by class name (lower case): those with a model and
/// a museum log (the props without one, the stock icebergs, are not museum objects).
fn unit_folders(vfs: &Vfs) -> BTreeMap<String, UnitFolder> {
    let mut out = BTreeMap::new();
    for root in ROOTS {
        let base = format!("data/{root}");
        let files = vfs.files_in(&base);
        let with_log: std::collections::BTreeSet<String> = files
            .iter()
            .filter(|e| e.extension() == "log")
            .filter_map(|e| e.path.rsplit_once('/').map(|(d, _)| d.to_ascii_lowercase()))
            .collect();
        for e in files {
            let parts: Vec<&str> = e.path.split(['/', '\\']).collect();
            let [_, _, dir, file] = parts.as_slice() else {
                continue;
            };
            let Some(stem) = file
                .strip_suffix(".cfg")
                .or_else(|| file.strip_suffix(".CFG"))
            else {
                continue;
            };
            if !stem.eq_ignore_ascii_case(dir) {
                continue;
            }
            let folder = format!("{base}/{dir}");
            let model = format!("{folder}/{stem}.dat");
            if !vfs.exists(&model) || !with_log.contains(&folder.to_ascii_lowercase()) {
                continue;
            }
            let Ok(bytes) = vfs.read(&e.path) else {
                continue;
            };
            let ini = Ini::parse(&bytes, Comments::Inline);
            let Some(class) = ini.get("Unit", "ClassName").map(str::trim) else {
                continue;
            };
            let unit_type = ini
                .section("Unit")
                .and_then(|s| s.get_i64("UnitType"))
                .unwrap_or(-1);
            out.entry(class.to_ascii_lowercase()).or_insert(UnitFolder {
                root,
                folder,
                model,
                unit_type,
            });
        }
    }
    out
}

/// A names file's `[Names]` entries (class to display name).
type NameMap = BTreeMap<String, String>;

impl MuseumCatalog {
    /// The museum of a data set in a text language.
    pub fn load(vfs: &Vfs, lang: &str) -> MuseumCatalog {
        let folders = unit_folders(vfs);
        let names: BTreeMap<&str, (NameMap, NameMap)> = ROOTS
            .iter()
            .map(|&r| {
                (
                    r,
                    (
                        read_names(vfs, &names_file(r, lang)),
                        read_names(vfs, &names_file(r, "en")),
                    ),
                )
            })
            .collect();
        let mut nations: BTreeMap<String, BTreeMap<Category, Vec<MuseumClass>>> = BTreeMap::new();
        for e in vfs.files_in("data/Roster") {
            if e.extension() != "cfg" {
                continue;
            }
            let parts: Vec<&str> = e.path.split(['/', '\\']).collect();
            let [_, _, country, root, _file] = parts.as_slice() else {
                continue;
            };
            let Some(&root) = ROOTS.iter().find(|r| r.eq_ignore_ascii_case(root)) else {
                continue;
            };
            let Ok(bytes) = vfs.read(&e.path) else {
                continue;
            };
            let ini = Ini::parse(&bytes, Comments::Inline);
            let Some(s) = ini.section("UnitClass") else {
                continue;
            };
            let Some(class) = s.get("ClassName").map(str::trim).filter(|c| !c.is_empty()) else {
                continue;
            };
            let Some(unit) = folders.get(&class.to_ascii_lowercase()) else {
                continue;
            };
            if unit.root != root {
                continue;
            }
            let unit_type = s.get_i64("UnitType").unwrap_or(unit.unit_type);
            let Some(category) = Category::of(root, unit_type) else {
                continue;
            };
            let appearance = date(s.get("AppearanceDate").or(s.get("FirstAppearanceDate")))
                .or(date(s.get("AppearanceDat")))
                .unwrap_or(19_390_101);
            let disappearance = date(s.get("DisappearanceDate")).unwrap_or(0);
            let years = years_of(appearance, disappearance);
            if years.is_empty() {
                continue;
            }
            let key = class.to_ascii_lowercase();
            let (local, english) = &names[root];
            let name = local
                .get(&key)
                .or(english.get(&key))
                .cloned()
                .or_else(|| {
                    s.get("DisplayName")
                        .map(|n| n.trim().to_string())
                        .filter(|n| !n.is_empty())
                })
                .unwrap_or_else(|| class.to_string());
            let list = nations
                .entry(country.to_string())
                .or_default()
                .entry(category)
                .or_default();
            if list.iter().any(|c| c.class.eq_ignore_ascii_case(class)) {
                continue;
            }
            list.push(MuseumClass {
                class: class.to_string(),
                name,
                unit_type,
                dates: (appearance, disappearance),
                years,
                folder: unit.folder.clone(),
                model: unit.model.clone(),
            });
        }
        // The roster folders as the file system lists them (case-insensitive).
        let mut nations: Vec<_> = nations.into_iter().collect();
        nations.sort_by_key(|(name, _)| name.to_lowercase());
        let nations = nations
            .into_iter()
            .map(|(name, cats)| MuseumNation {
                name,
                categories: cats
                    .into_iter()
                    .map(|(category, mut classes)| {
                        classes.sort_by(|a, b| {
                            (type_rank(a.unit_type), a.name.to_lowercase())
                                .cmp(&(type_rank(b.unit_type), b.name.to_lowercase()))
                        });
                        MuseumCategory { category, classes }
                    })
                    .collect(),
            })
            .collect();
        MuseumCatalog { nations }
    }

    /// Classes over all countries (with repeats; for counts).
    pub fn class_count(&self) -> usize {
        self.nations
            .iter()
            .flat_map(|n| &n.categories)
            .map(|c| c.classes.len())
            .sum()
    }
}

/// What the 3D view shows.
#[derive(Debug, Clone, PartialEq)]
pub struct MuseumView {
    /// The model (`data/<root>/<Folder>/<Folder>.dat`).
    pub model: String,
    /// The equipment date `YYYYMMDD` of the chosen version.
    pub date: u32,
    /// The category (U-boats are shown under water).
    pub category: Category,
    /// The class (`ClassName`), the unit the museum scene sails under way.
    pub class: String,
    /// The roster folder of the country (the unit's `Origin`).
    pub nation: String,
}

/// The museum screen.
#[derive(Debug, Default)]
pub struct Museum {
    catalog: MuseumCatalog,
    nation: usize,
    category: usize,
    class: usize,
    year: usize,
}

impl Museum {
    /// A museum over a catalogue already loaded (tests, stills).
    pub fn with_catalog(catalog: MuseumCatalog) -> Self {
        Museum {
            catalog,
            ..Museum::default()
        }
    }

    /// The selection by names (country folder, category, class name): tests and stills.
    pub fn select(&mut self, nation: &str, category: Category, class: &str) -> bool {
        let Some(n) = self
            .catalog
            .nations
            .iter()
            .position(|n| n.name.eq_ignore_ascii_case(nation))
        else {
            return false;
        };
        let Some(c) = self.catalog.nations[n]
            .categories
            .iter()
            .position(|c| c.category == category)
        else {
            return false;
        };
        let Some(k) = self.catalog.nations[n].categories[c]
            .classes
            .iter()
            .position(|k| k.class.eq_ignore_ascii_case(class))
        else {
            return false;
        };
        (self.nation, self.category, self.class, self.year) = (n, c, k, 0);
        true
    }

    fn nation(&self) -> Option<&MuseumNation> {
        self.catalog.nations.get(self.nation)
    }

    fn category(&self) -> Option<&MuseumCategory> {
        self.nation()?.categories.get(self.category)
    }

    fn class(&self) -> Option<&MuseumClass> {
        self.category()?.classes.get(self.class)
    }

    fn list(cx: &mut ScreenCtx<'_>, id: u32, rows: Vec<String>, selected: usize) {
        if let Some(l) = cx.item(id) {
            let some = !rows.is_empty();
            cx.state.set_rows(l, rows);
            cx.state
                .select_row(l, some.then_some(selected), VISIBLE_ROWS);
        }
    }

    /// Fills every column from the selection and publishes the 3D view.
    fn show(&self, cx: &mut ScreenCtx<'_>) {
        let nations = self
            .catalog
            .nations
            .iter()
            .map(|n| n.name.clone())
            .collect();
        Self::list(cx, ids::NATIONS, nations, self.nation);
        let cats = self
            .nation()
            .map(|n| {
                n.categories
                    .iter()
                    .map(|c| cx.string(c.category.string()))
                    .collect()
            })
            .unwrap_or_default();
        Self::list(cx, ids::CATEGORIES, cats, self.category);
        let classes = self
            .category()
            .map(|c| c.classes.iter().map(|k| k.name.clone()).collect())
            .unwrap_or_default();
        Self::list(cx, ids::CLASSES, classes, self.class);
        let years = self
            .class()
            .map(|k| k.years.iter().map(i32::to_string).collect())
            .unwrap_or_default();
        Self::list(cx, ids::YEARS, years, self.year);
        let lang = cx.data.settings.languages.text.clone();
        let info = self
            .class()
            .map(|k| info_text(&cx.ui.vfs, &k.folder, &lang))
            .unwrap_or_default();
        let id = cx.item(ids::INFO);
        cx.set_text(id, info);
        if let Some(i) = id {
            cx.state.set_scroll(i, 0);
        }
        cx.data.museum_view = self.class().zip(self.category()).map(|(k, c)| MuseumView {
            model: k.model.clone(),
            date: version_date(k.years.get(self.year).copied().unwrap_or(YEARS.0), k.dates),
            category: c.category,
            class: k.class.clone(),
            nation: self.nation().map(|n| n.name.clone()).unwrap_or_default(),
        });
    }
}

impl Screen for Museum {
    fn name(&self) -> &'static str {
        "museum"
    }

    fn pages(&self) -> Vec<&'static str> {
        vec![PAGE]
    }

    fn enter(&mut self, cx: &mut ScreenCtx<'_>, _again: bool) {
        if self.catalog.nations.is_empty() {
            let lang = cx.data.settings.languages.text.clone();
            self.catalog = MuseumCatalog::load(&cx.ui.vfs, &lang);
            // Opens on the first row of each column (observed: American, Warships, the
            // Bogue escort carrier).
            tracing::info!(
                nations = self.catalog.nations.len(),
                classes = self.catalog.class_count(),
                "museum: catalogue loaded"
            );
        }
        self.show(cx);
    }

    fn event(&mut self, cx: &mut ScreenCtx<'_>, event: &UiEvent) -> Nav {
        let UiEvent::Selected { item, row } = *event else {
            return Nav::Stay;
        };
        let is = |id: u32| cx.item(id) == Some(item);
        if is(ids::NATIONS) {
            (self.nation, self.category, self.class, self.year) = (row, 0, 0, 0);
        } else if is(ids::CATEGORIES) {
            (self.category, self.class, self.year) = (row, 0, 0);
        } else if is(ids::CLASSES) {
            (self.class, self.year) = (row, 0);
        } else if is(ids::YEARS) {
            self.year = row;
        } else {
            return Nav::Stay;
        }
        self.show(cx);
        Nav::Stay
    }

    fn back(&mut self, cx: &mut ScreenCtx<'_>) -> Nav {
        cx.data.museum_view = None;
        Nav::Pop
    }
}

/// The item of the 3D view's area.
pub fn view_item() -> ItemId {
    ItemId(VIEW_ITEM)
}

/// Opens the 3D view's area `hole` (screen pixels) in a drawn page: an image covering the
/// whole area (the page's backdrop, opaque, black where the view goes) is drawn as up to
/// four clipped copies around it, and images that only fill the area (the `Capture mouse`
/// item's translucent quad) are dropped. Everything else is kept in order.
pub fn cut_hole(list: &mut crate::draw::DrawList, hole: crate::tree::Rect) {
    use crate::draw::DrawCmd;
    use crate::tree::Rect;
    let (hx0, hy0, hx1, hy1) = (hole.x, hole.y, hole.x + hole.w, hole.y + hole.h);
    let covers = |d: &Rect| {
        d.x <= hx0 + 0.5 && d.y <= hy0 + 0.5 && d.x + d.w >= hx1 - 0.5 && d.y + d.h >= hy1 - 0.5
    };
    let inside = |d: &Rect| {
        d.x >= hx0 - 1.5 && d.y >= hy0 - 1.5 && d.x + d.w <= hx1 + 1.5 && d.y + d.h <= hy1 + 1.5
    };
    let mut out = Vec::with_capacity(list.cmds.len() + 3);
    for cmd in list.cmds.drain(..) {
        match cmd {
            DrawCmd::Image { dst, .. } if inside(&dst) && covers(&dst) => {}
            DrawCmd::Image {
                texture,
                src,
                dst,
                tint,
                clip,
            } if covers(&dst) => {
                let (x0, y0, x1, y1) = (dst.x, dst.y, dst.x + dst.w, dst.y + dst.h);
                let bands = [
                    Rect::new(x0, y0, x1 - x0, hy0 - y0),
                    Rect::new(x0, hy1, x1 - x0, y1 - hy1),
                    Rect::new(x0, hy0, hx0 - x0, hy1 - hy0),
                    Rect::new(hx1, hy0, x1 - hx1, hy1 - hy0),
                ];
                for band in bands {
                    let band = match clip {
                        Some(c) => intersect(band, c),
                        None => Some(band),
                    };
                    if let Some(b) = band.filter(|b| b.w > 0.0 && b.h > 0.0) {
                        out.push(DrawCmd::Image {
                            texture,
                            src,
                            dst,
                            tint,
                            clip: Some(b),
                        });
                    }
                }
            }
            other => out.push(other),
        }
    }
    list.cmds = out;
}

/// The overlap of two rectangles, if any.
fn intersect(a: crate::tree::Rect, b: crate::tree::Rect) -> Option<crate::tree::Rect> {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.w).min(b.x + b.w);
    let y1 = (a.y + a.h).min(b.y + b.h);
    (x1 > x0 && y1 > y0).then(|| crate::tree::Rect::new(x0, y0, x1 - x0, y1 - y0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_by_root_and_type() {
        assert_eq!(Category::of("Sea", 4), Some(Category::Warships));
        assert_eq!(Category::of("Sea", 101), Some(Category::Merchants));
        assert_eq!(Category::of("Sea", 13), Some(Category::Warships));
        assert_eq!(Category::of("Sea", 105), Some(Category::Merchants));
        assert_eq!(Category::of("Submarine", 203), Some(Category::UBoats));
        assert_eq!(Category::of("Submarine", 200), Some(Category::UBoats));
        assert_eq!(Category::of("Air", 0), Some(Category::Aircraft));
        assert_eq!(Category::of("Land", 0), None);
    }

    #[test]
    fn years_and_version_dates() {
        assert_eq!(
            years_of(19_420_915, 19_600_101),
            vec![1942, 1943, 1944, 1945]
        );
        assert_eq!(years_of(19_300_101, 0), (1939..=1945).collect::<Vec<_>>());
        assert!(years_of(19_300_101, 19_380_101).is_empty());
        assert_eq!(years_of(19_400_101, 19_410_301), vec![1940, 1941]);
        let d = (19_420_915, 19_600_101);
        assert_eq!(version_date(1942, d), 19_420_915);
        assert_eq!(version_date(1944, d), 19_440_601);
        assert_eq!(version_date(1941, (19_390_101, 19_410_301)), 19_410_301);
        assert_eq!(version_date(1945, (19_390_101, 0)), 19_450_601);
    }

    #[test]
    fn museum_text_with_continuation() {
        let log = b"\r\n[MUSEUM]\r\nText=Displacement: 1 t|Length: 2 m\r\n|Beam: 3 m\r\n";
        assert_eq!(
            museum_text(log).as_deref(),
            Some("Displacement: 1 t|Length: 2 m||Beam: 3 m")
        );
        assert_eq!(museum_text(b"[MUSEUM]\n"), None);
        assert_eq!(museum_text(b"[Other]\nText=x\n"), None);
        assert_eq!(
            museum_text(b"[museum]\nText=A\xe9\n").as_deref(),
            Some("A\u{e9}")
        );
    }

    #[test]
    fn warships_rank_large_first() {
        let mut types = vec![0, 4, 13, 8, 6, 11, 3, 9];
        types.sort_by_key(|&t| type_rank(t));
        assert_eq!(types, vec![11, 9, 8, 6, 13, 4, 3, 0]);
        assert!(type_rank(101) < type_rank(104));
    }

    #[test]
    fn hole_cut_around_the_view() {
        use crate::draw::{DrawCmd, DrawList};
        use crate::tree::Rect;
        let image = |dst: Rect| DrawCmd::Image {
            texture: crate::assets::TextureId(0),
            src: Rect::new(0.0, 0.0, 4.0, 4.0),
            dst,
            tint: [255; 4],
            clip: None,
        };
        let hole = Rect::new(20.0, 10.0, 60.0, 40.0);
        let mut list = DrawList {
            cmds: vec![
                image(Rect::new(0.0, 0.0, 100.0, 100.0)),
                image(hole),
                image(Rect::new(0.0, 80.0, 10.0, 10.0)),
            ],
            placed: Vec::new(),
        };
        cut_hole(&mut list, hole);
        let clips: Vec<Option<Rect>> = list
            .cmds
            .iter()
            .map(|c| match c {
                DrawCmd::Image { clip, .. } => *clip,
                _ => None,
            })
            .collect();
        assert_eq!(
            clips,
            vec![
                Some(Rect::new(0.0, 0.0, 100.0, 10.0)),
                Some(Rect::new(0.0, 50.0, 100.0, 50.0)),
                Some(Rect::new(0.0, 10.0, 20.0, 40.0)),
                Some(Rect::new(80.0, 10.0, 20.0, 40.0)),
                None,
            ]
        );
    }

    #[test]
    fn names_files_by_language() {
        assert_eq!(names_file("Air", "de"), "data/Air/GermanNames.cfg");
        assert_eq!(names_file("Sea", "fr"), "data/Sea/FrenchNames.cfg");
        assert_eq!(
            names_file("Submarine", "xx"),
            "data/Submarine/EnglishNames.cfg"
        );
        assert_eq!(date(Some("19420915 ;x")), Some(19_420_915));
        assert_eq!(date(Some("")), None);
    }
}
