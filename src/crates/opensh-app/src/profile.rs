//! Data profiles (ADR 0019): which data set a VFS shows (stock, OAE, GWX or unknown), told
//! from characteristic values of the data, and OpenSH's own per-profile settings for the
//! few differences the data cannot express.
//!
//! Order of truth for any per-set difference:
//! 1. **the data** — read the value or the structure (a key, a file, an item name);
//! 2. **detection from the data** — decide from what the data has (alias lists of item
//!    names, "if the layout has X"), without asking which set it is;
//! 3. **profile settings** — [`ProfileSettings`], a small INI file per profile compiled
//!    from `opensh-app/profiles/<id>.ini`, overridable per user with
//!    `<settings folder>/profiles/<id>.ini`; the last resort.
//!
//! [`Resolved`] carries a value together with where it came from, so logs and tests can
//! tell a data value from a stand-in. [`time_compression_limit`] is the worked example.
//!
//! Detection ([`Fingerprint`]), from our notes and the data bytes:
//! - `data/Menu/menu_1024_768.ini` `[Settings] SlidingSpeed`: stock 200, OAE 999999, GWX
//!   12000 (`notes/formats/menu-ini/README.md`) — the deciding signal;
//! - `data/Cfg/Main.cfg`: shipped by both mod packs, not by stock
//!   (`notes/content/rules/career.md`) — confirms the decision;
//! - menu string 13 of `data/Menu/en_menu.txt` (the main menu's motto line): the OAE pack
//!   writes its name and version there (`1.5` in our copy); the version guess is the first
//!   dotted number in it (stock and GWX have none).

use std::fmt;
use std::path::{Path, PathBuf};

use opensh_formats::ini::{self, Comments, Ini};
use opensh_formats::menu::StringTable;
use opensh_vfs::Vfs;

/// Environment variable that forces a profile id (`stock`, `oae`, `gwx`, `unknown`)
/// instead of detecting it.
pub const PROFILE_VAR: &str = "OPENSH_PROFILE";

/// The menu layout file (virtual path).
const MENU_LAYOUT: &str = "data/Menu/menu_1024_768.ini";
/// The mod packs' settings file (virtual path).
const MAIN_CFG: &str = "data/Cfg/Main.cfg";
/// The English menu strings (virtual path).
const EN_MENU: &str = "data/Menu/en_menu.txt";
/// The main menu's motto line in the menu strings.
const MOTTO_STRING: u32 = 13;

/// The known data sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProfileId {
    /// The original install's data.
    Stock,
    /// The OAE mod pack.
    Oae,
    /// The GWX mod pack.
    Gwx,
    /// Anything else (another mod pack, a heavily modded install).
    Unknown,
}

impl ProfileId {
    /// All ids.
    pub const ALL: [ProfileId; 4] = [
        ProfileId::Stock,
        ProfileId::Oae,
        ProfileId::Gwx,
        ProfileId::Unknown,
    ];

    /// The id as used in file names and `OPENSH_PROFILE` (lower case).
    pub fn as_str(self) -> &'static str {
        match self {
            ProfileId::Stock => "stock",
            ProfileId::Oae => "oae",
            ProfileId::Gwx => "gwx",
            ProfileId::Unknown => "unknown",
        }
    }

    /// Display name.
    pub fn name(self) -> &'static str {
        match self {
            ProfileId::Stock => "stock",
            ProfileId::Oae => "OAE",
            ProfileId::Gwx => "GWX",
            ProfileId::Unknown => "unknown data set",
        }
    }

    /// Parses an id (any case); `None` if unknown.
    pub fn parse(s: &str) -> Option<ProfileId> {
        let s = s.trim();
        ProfileId::ALL
            .into_iter()
            .find(|id| id.as_str().eq_ignore_ascii_case(s))
    }

    /// OpenSH's built-in settings text for this profile (`profiles/<id>.ini`).
    pub fn built_in_settings(self) -> &'static str {
        match self {
            ProfileId::Stock => include_str!("../profiles/stock.ini"),
            ProfileId::Oae => include_str!("../profiles/oae.ini"),
            ProfileId::Gwx => include_str!("../profiles/gwx.ini"),
            ProfileId::Unknown => "",
        }
    }
}

impl fmt::Display for ProfileId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How sure the detection is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confidence {
    /// The deciding signal and the confirming one agree.
    Confirmed,
    /// Only the deciding signal matches (e.g. a mod layer added or removed `Main.cfg`).
    Likely,
    /// Forced by the user (`OPENSH_PROFILE` or a flag), not detected.
    Forced,
    /// Nothing matched: [`ProfileId::Unknown`].
    None,
}

/// The data set a VFS shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    /// Which set.
    pub id: ProfileId,
    /// Display name (with the version guess, if any).
    pub name: String,
    /// The version the data names, if it names one (a guess: free text in the data).
    pub version: Option<String>,
    /// How sure the detection is.
    pub confidence: Confidence,
    /// What the detection saw, one line per signal (for logs).
    pub evidence: Vec<String>,
}

impl Profile {
    /// A profile chosen by the user (no detection).
    pub fn forced(id: ProfileId) -> Profile {
        Profile {
            id,
            name: id.name().to_string(),
            version: None,
            confidence: Confidence::Forced,
            evidence: vec![format!("forced: {id}")],
        }
    }
}

/// The characteristic values of a data set that detection looks at (module docs).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fingerprint {
    /// `[Settings] SlidingSpeed` of the menu layout file.
    pub sliding_speed: Option<f64>,
    /// `data/Cfg/Main.cfg` exists.
    pub main_cfg: bool,
    /// Menu string 13 (the motto line), trimmed.
    pub motto: Option<String>,
}

impl Fingerprint {
    /// Reads the signals from a VFS (the merged view of all layers). Missing or unreadable
    /// files leave their signal empty.
    pub fn read(vfs: &Vfs) -> Fingerprint {
        let sliding_speed = vfs
            .read(MENU_LAYOUT)
            .ok()
            .and_then(|bytes| settings_sliding_speed(&bytes));
        let motto = vfs
            .read(EN_MENU)
            .ok()
            .and_then(|bytes| {
                StringTable::parse(&bytes)
                    .get(MOTTO_STRING)
                    .map(str::trim)
                    .map(String::from)
            })
            .filter(|s| !s.is_empty());
        Fingerprint {
            sliding_speed,
            main_cfg: vfs.exists(MAIN_CFG),
            motto,
        }
    }

    /// Decides the profile (pure).
    pub fn classify(&self) -> Profile {
        let mut evidence = Vec::new();
        let by_speed = match self.sliding_speed {
            Some(200.0) => ProfileId::Stock,
            Some(999_999.0) => ProfileId::Oae,
            Some(12_000.0) => ProfileId::Gwx,
            _ => ProfileId::Unknown,
        };
        evidence.push(match self.sliding_speed {
            Some(v) => format!("menu layout SlidingSpeed={v} -> {by_speed}"),
            None => "menu layout SlidingSpeed missing".to_string(),
        });
        evidence.push(format!(
            "Main.cfg {}",
            if self.main_cfg { "present" } else { "absent" }
        ));
        let version = self.motto.as_deref().and_then(dotted_number);
        if let Some(v) = &version {
            evidence.push(format!("menu motto names version {v}"));
        }
        let (id, confidence) = match by_speed {
            ProfileId::Unknown => (ProfileId::Unknown, Confidence::None),
            id => {
                let agrees = self.main_cfg == (id != ProfileId::Stock);
                (
                    id,
                    if agrees {
                        Confidence::Confirmed
                    } else {
                        Confidence::Likely
                    },
                )
            }
        };
        let name = match &version {
            Some(v) => format!("{} {v}", id.name()),
            None => id.name().to_string(),
        };
        Profile {
            id,
            name,
            version,
            confidence,
            evidence,
        }
    }
}

/// Detects the profile of a VFS (all layers merged: a mod pack installed as a layer over
/// stock is detected as that mod pack).
pub fn detect(vfs: &Vfs) -> Profile {
    let profile = Fingerprint::read(vfs).classify();
    tracing::info!(
        "data profile: {} ({:?}; {})",
        profile.name,
        profile.confidence,
        profile.evidence.join("; ")
    );
    profile
}

/// The forced profile if `forced` names one (e.g. from a `--profile` flag or
/// [`PROFILE_VAR`]), else the detected one. An unknown forced name is logged and ignored.
pub fn choose(vfs: &Vfs, forced: Option<&str>) -> Profile {
    if let Some(name) = forced.filter(|s| !s.trim().is_empty()) {
        match ProfileId::parse(name) {
            Some(id) => {
                tracing::info!("data profile forced: {id}");
                return Profile::forced(id);
            }
            None => tracing::warn!("unknown profile {name:?} ignored; detecting"),
        }
    }
    detect(vfs)
}

/// The `[Settings] SlidingSpeed` of a menu layout file, read from its `[Settings]` section
/// only (the section sits near the top; the item sections are skipped).
fn settings_sliding_speed(bytes: &[u8]) -> Option<f64> {
    let text = opensh_formats::text::decode_cp1252(bytes);
    let lower = text.to_ascii_lowercase();
    let start = lower.find("[settings]")?;
    let end = lower[start + 1..]
        .find("\n[")
        .map_or(text.len(), |i| start + 1 + i);
    Ini::parse_str(&text[start..end], Comments::Inline)
        .get("Settings", "SlidingSpeed")
        .and_then(ini::parse_f64)
}

/// The first dotted number (`1.5`, `2.0.1`) in a text.
fn dotted_number(text: &str) -> Option<String> {
    text.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .map(|w| w.trim_matches('.'))
        .find(|w| w.contains('.') && w.split('.').all(|p| !p.is_empty()))
        .map(String::from)
}

/// Where a resolved value came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// Read from the data (virtual path).
    Data(String),
    /// OpenSH's built-in profile settings.
    Profile(ProfileId),
    /// The user's profile override file.
    User(PathBuf),
    /// The code's own default.
    Default,
}

/// A value with its source.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolved<T> {
    /// The value.
    pub value: T,
    /// Where it came from.
    pub source: Source,
}

/// One settings layer.
#[derive(Debug, Clone)]
struct SettingsLayer {
    source: Source,
    ini: Ini,
}

/// OpenSH's settings for a profile: the built-in file, then the user's override file
/// (its keys win). Read-only; never written by OpenSH.
#[derive(Debug, Clone)]
pub struct ProfileSettings {
    id: ProfileId,
    /// Bottom to top.
    layers: Vec<SettingsLayer>,
}

impl ProfileSettings {
    /// The built-in settings only.
    pub fn built_in(id: ProfileId) -> ProfileSettings {
        ProfileSettings {
            id,
            layers: vec![SettingsLayer {
                source: Source::Profile(id),
                ini: Ini::parse_str(id.built_in_settings(), Comments::Inline),
            }],
        }
    }

    /// The built-in settings plus `<user_dir>/<id>.ini` when it exists (see [`user_dir`]).
    /// Never fails: an unreadable user file is logged and skipped.
    pub fn load(id: ProfileId, user_dir: Option<&Path>) -> ProfileSettings {
        let mut settings = ProfileSettings::built_in(id);
        let Some(dir) = user_dir else {
            return settings;
        };
        let path = dir.join(format!("{}.ini", id.as_str()));
        match std::fs::read(&path) {
            Ok(bytes) => {
                tracing::info!("profile settings override from {}", path.display());
                settings.add_user_layer(path, &bytes);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => tracing::warn!("profile settings {} not read: {e}", path.display()),
        }
        settings
    }

    /// Adds a user layer from file bytes (its keys win over the built-in ones).
    pub fn add_user_layer(&mut self, path: PathBuf, bytes: &[u8]) {
        self.layers.push(SettingsLayer {
            source: Source::User(path),
            ini: Ini::parse(bytes, Comments::Inline),
        });
    }

    /// The profile these settings belong to.
    pub fn id(&self) -> ProfileId {
        self.id
    }

    /// The raw value of a key (section and key any case) with its source; the top layer
    /// that has it wins.
    pub fn get(&self, section: &str, key: &str) -> Option<Resolved<&str>> {
        self.layers.iter().rev().find_map(|l| {
            l.ini.get(section, key).map(|value| Resolved {
                value,
                source: l.source.clone(),
            })
        })
    }

    /// Every key of a section over all layers, in first-appearance order (bottom layer
    /// first), each with the value of the top layer that has it.
    pub fn section_pairs(&self, section: &str) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        for l in &self.layers {
            let Some(s) = l.ini.section(section) else {
                continue;
            };
            for (k, v) in s.pairs() {
                match out.iter_mut().find(|(o, _)| o.eq_ignore_ascii_case(k)) {
                    Some(slot) => slot.1 = v.to_string(),
                    None => out.push((k.to_string(), v.to_string())),
                }
            }
        }
        out
    }

    /// A number (`None` if missing or not a number).
    pub fn get_f64(&self, section: &str, key: &str) -> Option<Resolved<f64>> {
        let r = self.get(section, key)?;
        Some(Resolved {
            value: ini::parse_f64(r.value)?,
            source: r.source,
        })
    }

    /// An integer (`None` if missing or not an integer).
    pub fn get_i64(&self, section: &str, key: &str) -> Option<Resolved<i64>> {
        let r = self.get(section, key)?;
        Some(Resolved {
            value: ini::parse_i64(r.value)?,
            source: r.source,
        })
    }

    /// A flag (`None` if missing or not a flag).
    pub fn get_bool(&self, section: &str, key: &str) -> Option<Resolved<bool>> {
        let r = self.get(section, key)?;
        Some(Resolved {
            value: ini::parse_bool(r.value)?,
            source: r.source,
        })
    }

    /// A comma-separated list of names (e.g. item-name aliases), trimmed, empties dropped.
    pub fn get_list(&self, section: &str, key: &str) -> Option<Resolved<Vec<String>>> {
        let r = self.get(section, key)?;
        Some(Resolved {
            value: ini::split_list(r.value)
                .into_iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            source: r.source,
        })
    }
}

/// The folder of the user's profile override files: `profiles/` next to the user settings
/// file (`OPENSH_CONFIG` or the default settings path; `documentation/game/README.md`, "Settings
/// file"). Never inside a data root.
pub fn user_dir(settings_file: &Path) -> PathBuf {
    settings_file
        .parent()
        .unwrap_or(Path::new(""))
        .join("profiles")
}

/// The worked example of the order of truth: the largest time compression in a situation
/// (`key` of `[TIME COMPRESSION]`, e.g. `EnemyDetected`). The data's `data/Cfg/Main.cfg`
/// first (the mod packs ship it); else the profile settings (stock's stand-ins); else
/// `None`, and the caller uses its own default.
pub fn time_compression_limit(
    vfs: &Vfs,
    settings: &ProfileSettings,
    key: &str,
) -> Option<Resolved<u32>> {
    const SECTION: &str = "TIME COMPRESSION";
    let from_data = vfs.read(MAIN_CFG).ok().and_then(|bytes| {
        Ini::parse(&bytes, Comments::Inline)
            .get(SECTION, key)
            .and_then(ini::parse_i64)
    });
    if let Some(v) = from_data.and_then(|v| u32::try_from(v).ok()) {
        let path = vfs
            .entry(MAIN_CFG)
            .map_or(MAIN_CFG.to_string(), |e| e.path.clone());
        return Some(Resolved {
            value: v,
            source: Source::Data(path),
        });
    }
    let r = settings.get_i64(SECTION, key)?;
    Some(Resolved {
        value: u32::try_from(r.value).ok()?,
        source: r.source,
    })
}

/// A data set's global tuning file: the one `.cfg` in `data/Cfg` with keys before any
/// section header (`notes/content/rules/misc.md`, "OAE-only global tuning file"; found by
/// that structure, not by name, so a mod that ships such a file under another name is read
/// the same way). Stock and GWX have none.
#[derive(Debug, Clone)]
pub struct GlobalTuning {
    /// Virtual path of the file.
    pub path: String,
    ini: Ini,
}

impl GlobalTuning {
    /// Finds the file (the first one in path order if several have global keys).
    pub fn find(vfs: &Vfs) -> Option<GlobalTuning> {
        vfs.files_in("data/Cfg")
            .into_iter()
            .filter(|e| e.extension() == "cfg")
            .find_map(|e| {
                let bytes = vfs.read(&e.path).ok()?;
                let ini = Ini::parse(&bytes, Comments::Inline);
                ini.section("").is_some().then(|| GlobalTuning {
                    path: e.path.clone(),
                    ini,
                })
            })
    }

    /// A number by its key (the file's keys are English phrases; any case).
    pub fn get_f64(&self, key: &str) -> Option<Resolved<f64>> {
        let value = self.ini.get("", key).and_then(ini::parse_f64)?;
        Some(Resolved {
            value,
            source: Source::Data(self.path.clone()),
        })
    }

    /// A switch by its key: the file writes switches as numbers (`1.0` on, `0.0` off).
    pub fn get_switch(&self, key: &str) -> Option<Resolved<bool>> {
        let r = self.get_f64(key)?;
        Some(Resolved {
            value: r.value != 0.0,
            source: r.source,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn temp_root(name: &str) -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "opensh-profile-test-{}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed),
            name
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(root: &Path, rel: &str, content: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, content).unwrap();
    }

    /// A minimal synthetic data root with the given sliding speed and optional Main.cfg.
    fn synthetic(name: &str, speed: &str, main_cfg: Option<&str>, motto: &str) -> PathBuf {
        let root = temp_root(name);
        put(
            &root,
            "data/Menu/menu_1024_768.ini",
            &format!(
                "[Fonts]\r\nNb=0\r\n\r\n[Settings]\r\nSlidingSpeed={speed};px\r\n\r\n[G1]\r\nItemID=0x1\r\n"
            ),
        );
        put(
            &root,
            "data/Menu/en_menu.txt",
            &format!("[STRINGS]\r\n12=OK\r\n13={motto}\r\n"),
        );
        if let Some(text) = main_cfg {
            put(&root, "data/Cfg/Main.cfg", text);
        }
        root
    }

    #[test]
    fn ids_parse_and_print() {
        for id in ProfileId::ALL {
            assert_eq!(ProfileId::parse(&id.as_str().to_uppercase()), Some(id));
        }
        assert_eq!(ProfileId::parse("nope"), None);
        assert_eq!(ProfileId::Gwx.to_string(), "gwx");
    }

    #[test]
    fn classify_fingerprints() {
        let fp = |speed, main_cfg, motto: Option<&str>| Fingerprint {
            sliding_speed: speed,
            main_cfg,
            motto: motto.map(String::from),
        };
        let p = fp(Some(200.0), false, Some("A motto line")).classify();
        assert_eq!(
            (p.id, p.confidence, p.version),
            (ProfileId::Stock, Confidence::Confirmed, None)
        );
        let p = fp(
            Some(999_999.0),
            true,
            Some("Some Pack Extended 1.5 / Good hunting!"),
        )
        .classify();
        assert_eq!(
            (p.id, p.confidence),
            (ProfileId::Oae, Confidence::Confirmed)
        );
        assert_eq!(p.version.as_deref(), Some("1.5"));
        assert_eq!(p.name, "OAE 1.5");
        let p = fp(Some(12_000.0), true, None).classify();
        assert_eq!(
            (p.id, p.confidence),
            (ProfileId::Gwx, Confidence::Confirmed)
        );
        // A mod layer that adds Main.cfg over stock: still stock, but only likely.
        let p = fp(Some(200.0), true, None).classify();
        assert_eq!((p.id, p.confidence), (ProfileId::Stock, Confidence::Likely));
        let p = fp(Some(640.0), true, None).classify();
        assert_eq!((p.id, p.confidence), (ProfileId::Unknown, Confidence::None));
        let p = fp(None, false, None).classify();
        assert_eq!(p.id, ProfileId::Unknown);
        assert_eq!(p.evidence.len(), 2);
    }

    #[test]
    fn dotted_numbers() {
        assert_eq!(dotted_number("Pack 1.5 / x").as_deref(), Some("1.5"));
        assert_eq!(dotted_number("v2.0.1.").as_deref(), Some("2.0.1"));
        assert_eq!(dotted_number("In 1941. Fine."), None);
        assert_eq!(dotted_number("no number"), None);
    }

    #[test]
    fn detect_from_a_vfs_and_layers() {
        let stock = synthetic("stock", "200", None, "Attack!");
        let vfs = Vfs::new([&stock]).unwrap();
        assert_eq!(detect(&vfs).id, ProfileId::Stock);
        assert_eq!(choose(&vfs, Some("GWX")).id, ProfileId::Gwx);
        assert_eq!(choose(&vfs, Some("bogus")).id, ProfileId::Stock);

        // A mod pack installed as a layer over stock: the merged view is the pack.
        let pack = temp_root("pack");
        put(
            &pack,
            "DATA/MENU/Menu_1024_768.INI",
            "[Settings]\r\nSlidingSpeed=12000 ;px\r\n",
        );
        put(
            &pack,
            "data/cfg/main.cfg",
            "[TIME COMPRESSION]\r\nEnemyDetected=16\r\n",
        );
        let vfs = Vfs::new([&stock, &pack]).unwrap();
        let p = detect(&vfs);
        assert_eq!(
            (p.id, p.confidence),
            (ProfileId::Gwx, Confidence::Confirmed)
        );
        assert_eq!(vfs.provenance(MENU_LAYOUT).unwrap().layer, 1);
        for d in [stock, pack] {
            fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn settings_precedence() {
        let mut s = ProfileSettings::built_in(ProfileId::Stock);
        let r = s.get_i64("time compression", "enemydetected").unwrap();
        assert_eq!((r.value, r.source), (8, Source::Profile(ProfileId::Stock)));
        let user = PathBuf::from("profiles/stock.ini");
        s.add_user_layer(
            user.clone(),
            b"[TIME COMPRESSION]\r\nEnemyDetected=4 ; mine\r\n[Layout names]\r\nNight=RedLight, DimmedLight,\r\n",
        );
        let r = s.get_i64("TIME COMPRESSION", "EnemyDetected").unwrap();
        assert_eq!((r.value, r.source), (4, Source::User(user.clone())));
        // Keys the user file lacks still come from the built-in layer.
        let r = s.get_i64("TIME COMPRESSION", "CriticalDamage").unwrap();
        assert_eq!(r.source, Source::Profile(ProfileId::Stock));
        assert_eq!(
            s.get_list("layout names", "night").unwrap().value,
            ["RedLight", "DimmedLight"]
        );
        assert!(s.get("TIME COMPRESSION", "Missing").is_none());
        assert!(
            ProfileSettings::built_in(ProfileId::Unknown)
                .get("TIME COMPRESSION", "EnemyDetected")
                .is_none()
        );
        // The built-in files parse cleanly.
        for id in ProfileId::ALL {
            assert!(Ini::parse_str(id.built_in_settings(), Comments::Inline).is_strict());
        }
    }

    #[test]
    fn settings_load_user_file() {
        let dir = temp_root("user");
        put(
            &dir,
            "profiles/oae.ini",
            "[TIME COMPRESSION]\nEnemyDetected=2\n",
        );
        let udir = user_dir(&dir.join("settings.ini"));
        let s = ProfileSettings::load(ProfileId::Oae, Some(&udir));
        assert_eq!(
            s.get_i64("TIME COMPRESSION", "EnemyDetected")
                .unwrap()
                .value,
            2
        );
        // No file for this profile: built-in only.
        let s = ProfileSettings::load(ProfileId::Gwx, Some(&udir));
        assert!(s.get("TIME COMPRESSION", "EnemyDetected").is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn global_tuning_file_by_structure() {
        let root = synthetic(
            "global",
            "999999",
            Some("[TIME COMPRESSION]\r\nMaximum=1024\r\n"),
            "x",
        );
        put(
            &root,
            "data/Cfg/Extra.cfg",
            "Some duration in seconds = 45.0 ;[0-100]\r\nSome switch on or off = 0.0\r\n",
        );
        let vfs = Vfs::new([&root]).unwrap();
        let g = GlobalTuning::find(&vfs).unwrap();
        assert_eq!(g.path, "data/Cfg/Extra.cfg");
        let r = g.get_f64("some duration in seconds").unwrap();
        assert_eq!(
            (r.value, r.source),
            (45.0, Source::Data("data/Cfg/Extra.cfg".into()))
        );
        assert!(!g.get_switch("Some switch on or off").unwrap().value);
        assert!(g.get_f64("Missing").is_none());
        let stock = synthetic("global-none", "200", None, "x");
        assert!(GlobalTuning::find(&Vfs::new([&stock]).unwrap()).is_none());
        for d in [root, stock] {
            fs::remove_dir_all(d).unwrap();
        }
    }

    /// The migrated example: data first, then the profile, then the caller's default.
    #[test]
    fn time_compression_data_then_profile() {
        let stock = synthetic("tc-stock", "200", None, "x");
        let pack = synthetic(
            "tc-pack",
            "12000",
            Some("[TIME COMPRESSION]\r\nEnemyDetected=16\r\n"),
            "x",
        );
        let stock_vfs = Vfs::new([&stock]).unwrap();
        let pack_vfs = Vfs::new([&pack]).unwrap();
        let stock_settings = ProfileSettings::built_in(ProfileId::Stock);
        let gwx_settings = ProfileSettings::built_in(ProfileId::Gwx);

        let r = time_compression_limit(&stock_vfs, &stock_settings, "EnemyDetected").unwrap();
        assert_eq!((r.value, r.source), (8, Source::Profile(ProfileId::Stock)));
        let r = time_compression_limit(&pack_vfs, &gwx_settings, "EnemyDetected").unwrap();
        assert_eq!(r.value, 16);
        assert_eq!(r.source, Source::Data("data/Cfg/Main.cfg".to_string()));
        // The data wins over the profile even when the profile has a value.
        let r = time_compression_limit(&pack_vfs, &stock_settings, "EnemyDetected").unwrap();
        assert_eq!(r.value, 16);
        // Neither has it: the caller's default.
        assert!(time_compression_limit(&pack_vfs, &gwx_settings, "Particles").is_none());
        for d in [stock, pack] {
            fs::remove_dir_all(d).unwrap();
        }
    }
}
