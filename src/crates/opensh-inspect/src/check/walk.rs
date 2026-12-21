//! Reads the data and hands each rule what it needs: the settings and mission files, the
//! unit classes, the container files (models, simulation records, libraries) and the
//! layers. Files are read and parsed once each, the independent ones on all cores.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

use opensh_assets::AssetCache;
use opensh_assets::interior::command_key;
use opensh_assets::textures::{TEXTURE_FOLDERS, TextureLibrary};
use opensh_assets::unit::LibraryIndex;
use opensh_formats::container::Container;
use opensh_formats::controllers::{self, ControllerBody};
use opensh_formats::ini::{Comments, Ini};
use opensh_formats::music::MusicConfig;
use opensh_formats::scene::Scene;
use opensh_formats::text::decode_cp1252;
use opensh_sim::data::UnitCatalog;
use opensh_sim::land::LandCatalog;
use opensh_sim::state::UnitKind;
use opensh_vfs::{Entry, Vfs, extension_of};
use rayon::prelude::*;

use super::refs::Lookup;
use super::{Finding, overrides, packs, portability, ranges, refs};

/// Settings files in the shared INI dialect, checked record by record.
const SETTINGS: [&str; 5] = ["cfg", "eqp", "sns", "ini", "mis"];
/// Other text files, checked for long lines only.
const TEXT: [&str; 2] = ["txt", "log"];
/// Container files (scenes, simulation and zone records, libraries, animations).
const CONTAINERS: [&str; 7] = ["dat", "sim", "zon", "dsd", "val", "cam", "anm"];

/// Every rule over the data of `vfs`.
pub(super) fn all(vfs: &Vfs) -> Vec<Finding> {
    let lookup = DataLookup::new(vfs);
    lookup.warm();
    let files: Vec<&Entry> = vfs
        .files()
        .into_iter()
        .filter(|e| opensh_vfs::normalise(&e.path).starts_with("data/"))
        .collect();
    let mut out: Vec<Finding> = files
        .par_iter()
        .flat_map_iter(|e| {
            let ext = e.extension();
            if SETTINGS.contains(&ext.as_str()) || TEXT.contains(&ext.as_str()) {
                text_file(vfs, e, &ext, &lookup)
            } else if CONTAINERS.contains(&ext.as_str()) {
                container_file(vfs, e, &ext, &lookup)
            } else {
                Vec::new()
            }
        })
        .collect();
    out.extend(units(vfs, &lookup));
    out.extend(overrides::layers(vfs));
    out
}

/// One text file: long lines; for settings files their records, by file kind.
fn text_file(vfs: &Vfs, e: &Entry, ext: &str, lookup: &DataLookup<'_>) -> Vec<Finding> {
    let Ok(bytes) = vfs.read(&e.path) else {
        return Vec::new();
    };
    let path = e.path.as_str();
    let mut out = portability::long_lines(path, &bytes);
    if !SETTINGS.contains(&ext) {
        return out;
    }
    let text = decode_cp1252(&bytes);
    let comments = if ext == "mis" {
        Comments::LineOnly
    } else {
        Comments::for_extension(ext)
    };
    let ini = Ini::parse_str(&text, comments);
    out.extend(portability::repeated_sections(path, &ini));
    if comments == Comments::Inline {
        out.extend(portability::padded_flags(path, &text, &ini));
    }
    let file = path.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
    match (ext, file.as_str()) {
        ("eqp", _) => {
            out.extend(portability::comment_before_first_section(path, &text));
            out.extend(refs::equipment_links(path, &ini, lookup));
        }
        ("mis", _) => {
            out.extend(ranges::random_groups(path, &ini));
            out.extend(refs::random_units(path, &ini, lookup));
            match opensh_sim::mission::mis::parse(&bytes) {
                Ok(mis) => {
                    out.extend(refs::mission(path, &mis, lookup));
                    out.extend(ranges::mission_units(path, &mis));
                    out.extend(portability::long_unit_names(path, &mis));
                }
                Err(err) => out.push(refs::mission_unreadable(path, &err.to_string())),
            }
        }
        (_, "zones.cfg") => out.extend(ranges::zones(path, &ini)),
        (_, "basic.cfg") => {
            out.extend(ranges::ammo_limits(path, &ini));
            out.extend(refs::radar_boat_types(path, &ini));
        }
        (_, "maps.cfg") => out.extend(ranges::map_zoom(path, &ini)),
        (_, "termaps.cfg") => {
            out.extend(ranges::map_zoom(path, &ini));
            out.extend(refs::named_files(path, &ini, lookup));
        }
        (_, "env.cfg") => out.extend(refs::named_files(path, &ini, lookup)),
        (_, "music.cfg") => {
            if let Ok(cfg) = MusicConfig::parse(&bytes) {
                out.extend(refs::music(path, &cfg, lookup));
            }
        }
        _ => {}
    }
    out
}

/// One container file: its records' malformations and values, and for models their
/// textures and clips.
fn container_file(vfs: &Vfs, e: &Entry, ext: &str, lookup: &DataLookup<'_>) -> Vec<Finding> {
    let Ok(bytes) = vfs.read(&e.path) else {
        return Vec::new();
    };
    // Other formats share some of these extensions (colour tables, terrain data): only
    // container files are checked.
    let Ok(container) = Container::parse(&bytes) else {
        return Vec::new();
    };
    let path = e.path.as_str();
    let mut out = packs::stray_records(path, &container);
    let scene = match Scene::parse(&bytes) {
        Ok(s) => s,
        Err(err) => {
            out.push(packs::unreadable_file(path, &err));
            return out;
        }
    };
    let bodies: Vec<_> = scene.controllers.iter().map(controllers::decode).collect();
    for (c, body) in scene.controllers.iter().zip(&bodies) {
        // A controller of a `.sim` or `.zon` file sits on a node of the model beside it.
        let node = scene
            .name(c.target)
            .map_or_else(|| format!("node {:#x}", c.target.0), str::to_string);
        let node = node.as_str();
        out.extend(packs::controller(path, node, c, body));
        if let Ok(ControllerBody::Tree(tree)) = body {
            out.extend(ranges::controller(path, node, &tree.class, tree));
            if tree.class == "SensorData" {
                out.extend(portability::sensor_arcs(path, node, tree));
            }
            out.extend(refs::key_command(path, node, tree, lookup));
        }
    }
    if ext == "dat" {
        out.extend(refs::textures(path, &scene, lookup));
        out.extend(refs::animation_nodes(path, &scene, &bodies));
    }
    out
}

/// The unit classes: equipment files, aircraft speeds and the air groups of bases and
/// carriers.
fn units(vfs: &Vfs, lookup: &DataLookup<'_>) -> Vec<Finding> {
    let mut out = Vec::new();
    for entry in lookup.catalog().entries() {
        match entry.kind {
            UnitKind::Ship | UnitKind::Submarine => out.extend(refs::equipment_table(
                &entry.cfg,
                &entry.class_name,
                vfs.companion(&entry.cfg, "eqp").is_some(),
            )),
            UnitKind::Aircraft => {
                if let Ok(bytes) = vfs.read(&entry.cfg) {
                    let ini = Ini::parse(&bytes, Comments::Inline);
                    out.extend(ranges::aircraft_cfg(&entry.cfg, &ini));
                }
            }
            _ => {}
        }
    }
    for dir in ["data/Land", "data/Sea"] {
        for e in vfs.files_in(dir) {
            if e.path.split('/').count() != 4 || e.extension() != "cfg" {
                continue;
            }
            let Ok(bytes) = vfs.read(&e.path) else {
                continue;
            };
            let groups = opensh_campaign::air::parse_air_groups(&bytes);
            if groups.is_empty() {
                continue;
            }
            let ini = Ini::parse(&bytes, Comments::Inline);
            out.extend(refs::air_groups(&e.path, &ini, &groups, lookup));
        }
    }
    out
}

/// The checker's [`Lookup`]: the data's own catalogues and resolvers, built before the
/// files are checked ([`DataLookup::warm`]), and the answers kept.
struct DataLookup<'a> {
    vfs: &'a Vfs,
    catalog: OnceLock<UnitCatalog>,
    land: OnceLock<LandCatalog>,
    library: OnceLock<Arc<LibraryIndex>>,
    commands: OnceLock<HashSet<String>>,
    classes: Mutex<HashMap<String, bool>>,
    countries: Mutex<HashMap<String, bool>>,
    found_textures: Mutex<HashMap<(String, String), bool>>,
}

impl<'a> DataLookup<'a> {
    fn new(vfs: &'a Vfs) -> Self {
        DataLookup {
            vfs,
            catalog: OnceLock::new(),
            land: OnceLock::new(),
            library: OnceLock::new(),
            commands: OnceLock::new(),
            classes: Mutex::new(HashMap::new()),
            countries: Mutex::new(HashMap::new()),
            found_textures: Mutex::new(HashMap::new()),
        }
    }

    /// Builds every catalogue and index on this thread, before the files are checked on
    /// the worker pool: their builders use the same pool, and a worker waiting for one
    /// while it is built must not be handed a file whose check needs it.
    fn warm(&self) {
        self.catalog();
        self.land();
        self.library();
        self.commands();
        // The index of textures embedded in the models, which the resolver builds on its
        // first miss (a name no file can have).
        let _ = TextureLibrary::new().resolve(self.vfs, "\u{1}.tga", "data/none.dat", None);
    }

    fn catalog(&self) -> &UnitCatalog {
        self.catalog.get_or_init(|| UnitCatalog::build(self.vfs))
    }

    fn land(&self) -> &LandCatalog {
        self.land.get_or_init(|| LandCatalog::build(self.vfs))
    }

    fn library(&self) -> &LibraryIndex {
        self.library
            .get_or_init(|| opensh_assets::unit::library_index(self.vfs, &mut AssetCache::new()))
    }

    /// The command names of every command file (`data/Cfg/Commands_<language>.cfg`).
    fn commands(&self) -> &HashSet<String> {
        self.commands.get_or_init(|| {
            let mut names = HashSet::new();
            for e in self.vfs.files_in("data/Cfg") {
                let file = e.path.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
                if !(file.starts_with("commands_") && e.extension() == "cfg") {
                    continue;
                }
                let Ok(bytes) = self.vfs.read(&e.path) else {
                    continue;
                };
                for s in &Ini::parse(&bytes, Comments::Inline).sections {
                    if let Some(name) = s.value("Name") {
                        names.insert(command_key(name));
                    }
                }
            }
            names
        })
    }
}

/// A memoised answer: `key`'s value in `map`, else `compute`'s (kept).
fn memo<K: std::hash::Hash + Eq>(
    map: &Mutex<HashMap<K, bool>>,
    key: K,
    compute: impl FnOnce() -> bool,
) -> bool {
    if let Some(&v) = lock(map).get(&key) {
        return v;
    }
    let v = compute();
    lock(map).insert(key, v);
    v
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Lookup for DataLookup<'_> {
    fn unit_class(&self, type_code: i64, class: &str) -> bool {
        // A land `Type` is looked up in the land folders first; a class found in either
        // the unit catalogue or the land catalogue resolves.
        let land_first = opensh_sim::mission::land::is_land_type(type_code);
        memo(&self.classes, class.to_ascii_lowercase(), || {
            let in_land = || self.land().model(class).is_some();
            let in_units = || self.catalog().resolve(self.vfs, class).is_some();
            match land_first {
                true => in_land() || in_units(),
                false => in_units() || in_land(),
            }
        })
    }

    fn aircraft_class(&self, class: &str) -> bool {
        self.catalog()
            .resolve(self.vfs, class)
            .is_some_and(|e| e.kind == UnitKind::Aircraft)
    }

    fn country(&self, origin: &str) -> bool {
        let origin = origin.trim();
        memo(&self.countries, origin.to_ascii_lowercase(), || {
            !self
                .vfs
                .files_in(&format!("data/Roster/{origin}"))
                .is_empty()
        })
    }

    fn texture(&self, name: &str, dat_path: &str) -> bool {
        let dir = dat_path.rsplit_once('/').map_or("", |(d, _)| d);
        let key = (dir.to_ascii_lowercase(), name.to_ascii_lowercase());
        memo(&self.found_textures, key, || {
            // A file in a folder the resolver searches is found without decoding it; any
            // other name goes to the resolver itself (tidied names, textures embedded in
            // other files).
            std::iter::once(dir)
                .chain(TEXTURE_FOLDERS)
                .any(|folder| self.vfs.exists(&format!("{folder}/{name}")))
                || TextureLibrary::new()
                    .resolve(self.vfs, name, dat_path, None)
                    .is_some()
        })
    }

    fn equipment_link(&self, link: &str) -> bool {
        let lower = link.to_ascii_lowercase().replace('\\', "/");
        if lower.starts_with("data/") {
            let path = if extension_of(&lower) == "dat" {
                lower
            } else {
                format!("{lower}.dat")
            };
            return self.vfs.exists(&path);
        }
        self.library().find(link).is_some()
    }

    fn command(&self, name: &str) -> bool {
        // Controls name commands as the interior matches them: case and `_` for blanks.
        self.commands().contains(&command_key(name))
    }

    fn file(&self, path: &str) -> bool {
        self.vfs.exists(path)
    }
}
