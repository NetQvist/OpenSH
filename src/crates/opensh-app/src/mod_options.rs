//! A data set's optional mods (`documentation/game/front-end.md`, "Mod options"): the
//! profile's catalogue (`[MOD OPTION LIST]`: name, exclusive group, description, in layer
//! order) matched with the mod folders found on disk, and the chosen ones laid over the
//! data as mod layers at load (later layers win).
//!
//! Where the folders are: the settings file's `[ModOptions] Folder=` when given, else the
//! profile's `[MOD OPTIONS] Folder` (GWX and OAE: `MODS`) inside each data root, next to its
//! `data/`. Each folder below it is one optional mod laid out like a data root
//! (`<mod>/data/...`). A folder belongs to the first catalogue entry whose name its name
//! contains (letters and digits, any case); folders matching no entry are listed under
//! their own name without a description. Nothing in a data root or mod folder is ever
//! written.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use opensh_vfs::Vfs;

use crate::profile::ProfileSettings;

/// The profile section with the mods folder's name (`Folder`).
pub const SECTION: &str = "MOD OPTIONS";
/// The profile section listing the options (`<name>=<group or -> | <description>`).
pub const LIST_SECTION: &str = "MOD OPTION LIST";

/// One optional mod.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModOption {
    /// The name shown and saved (the catalogue's, else the folder's).
    pub name: String,
    /// A short description (empty for a folder outside the catalogue).
    pub description: String,
    /// Exclusive group: at most one option of a group is used.
    pub group: Option<String>,
    /// The mod's folder (a data root); `None`: not installed.
    pub folder: Option<PathBuf>,
}

/// The optional mods of a data set, in layer order (bottom to top).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalogue {
    /// The options: the catalogue's entries, then folders outside it (by name).
    pub options: Vec<ModOption>,
    /// The folders searched for mods (those that exist).
    pub searched: Vec<PathBuf>,
}

/// Letters and digits of `s`, lower case (how folder and option names are compared).
fn key(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// The entry of `dir` named `name` in any case.
fn child_any_case(dir: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name))
        .map(|e| e.path())
        .filter(|p| p.is_dir())
}

/// The sub-folders of `dir`, sorted by name.
fn sub_folders(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|r| {
            r.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

impl Catalogue {
    /// The catalogue of `settings` with the mod folders under `folder` (the settings
    /// file's choice) or the profile's folder name in each of `roots`.
    pub fn load(settings: &ProfileSettings, roots: &[PathBuf], folder: Option<&Path>) -> Self {
        let searched: Vec<PathBuf> = match folder {
            Some(f) => vec![f.to_path_buf()],
            None => settings
                .get(SECTION, "Folder")
                .map(|r| r.value.trim().to_string())
                .filter(|n| !n.is_empty())
                .map(|name| {
                    roots
                        .iter()
                        .filter_map(|r| child_any_case(r, &name))
                        .collect()
                })
                .unwrap_or_default(),
        };
        let searched: Vec<PathBuf> = searched.into_iter().filter(|p| p.is_dir()).collect();
        let entries = settings.section_pairs(LIST_SECTION);
        let folders: Vec<PathBuf> = searched.iter().flat_map(|d| sub_folders(d)).collect();
        Catalogue::build(&entries, folders, searched)
    }

    /// The catalogue from its entries (`name`, `group | description`) and the mod folders.
    pub fn build(
        entries: &[(String, String)],
        folders: Vec<PathBuf>,
        searched: Vec<PathBuf>,
    ) -> Self {
        let mut options: Vec<ModOption> = entries
            .iter()
            .map(|(name, value)| {
                let (group, description) = value.split_once('|').unwrap_or(("-", value));
                let group = group.trim();
                ModOption {
                    name: name.trim().to_string(),
                    description: description.trim().to_string(),
                    group: (!group.is_empty() && group != "-").then(|| group.to_string()),
                    folder: None,
                }
            })
            .collect();
        let mut extra = Vec::new();
        for f in folders {
            let folder_key = f
                .file_name()
                .map(|n| key(&n.to_string_lossy()))
                .unwrap_or_default();
            // The longest name the folder's contains ("No Medals or Ranks" over "No Medals").
            let owner = options
                .iter_mut()
                .filter(|o| o.folder.is_none())
                .map(|o| (key(&o.name), o))
                .filter(|(k, _)| !k.is_empty() && folder_key.contains(k.as_str()))
                .max_by_key(|(k, _)| k.len())
                .map(|(_, o)| o);
            match owner {
                Some(o) => o.folder = Some(f),
                None => {
                    let name = f
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if !options
                        .iter()
                        .chain(&extra)
                        .any(|o: &ModOption| o.name.eq_ignore_ascii_case(&name))
                    {
                        extra.push(ModOption {
                            name,
                            description: String::new(),
                            group: None,
                            folder: Some(f),
                        });
                    }
                }
            }
        }
        extra.sort_by_key(|o| o.name.to_lowercase());
        options.extend(extra);
        Catalogue { options, searched }
    }

    /// The option named `name` (any case).
    pub fn get(&self, name: &str) -> Option<&ModOption> {
        self.options
            .iter()
            .find(|o| o.name.eq_ignore_ascii_case(name.trim()))
    }

    /// The installed options of `chosen` in layer order, at most one per exclusive group
    /// (the one named first; the page never saves two, a hand-edited file may).
    pub fn resolve(&self, chosen: &[String]) -> Vec<&ModOption> {
        let mut picked: Vec<&ModOption> = Vec::new();
        for name in chosen {
            let Some(o) = self.get(name) else {
                tracing::warn!("mod option `{name}` unknown; skipped");
                continue;
            };
            if o.folder.is_none() {
                tracing::warn!("mod option `{}` is not installed; skipped", o.name);
                continue;
            }
            if picked.iter().any(|p| p.name == o.name) {
                continue;
            }
            if let Some(g) = &o.group
                && let Some(p) = picked.iter().find(|p| p.group.as_ref() == Some(g))
            {
                tracing::warn!(
                    "mod option `{}` skipped: `{}` of the same group is chosen",
                    o.name,
                    p.name
                );
                continue;
            }
            picked.push(o);
        }
        let rank = |o: &ModOption| self.options.iter().position(|x| x.name == o.name);
        picked.sort_by_key(|o| rank(o));
        picked
    }

    /// Lays the chosen options over `vfs` as mod layers (layer order); returns the names
    /// applied.
    pub fn apply(&self, vfs: &mut Vfs, chosen: &[String]) -> Result<Vec<String>> {
        let mut applied = Vec::new();
        for o in self.resolve(chosen) {
            let Some(folder) = &o.folder else { continue };
            vfs.add_root(folder.clone())
                .with_context(|| format!("mod option {}", o.name))?;
            let layer = vfs.layer_count() - 1;
            tracing::info!(
                "mod option `{}`: {} files, {} replacing lower layers",
                o.name,
                vfs.files_from_layer(layer).len(),
                vfs.overrides_of_layer(layer).len()
            );
            applied.push(o.name.clone());
        }
        Ok(applied)
    }
}

/// Whether the profile's optional mod `name` is laid over `vfs`: one of its layers above the
/// first (the data root itself) is a folder the catalogue gives that option (the folder's
/// name contains the option's, [`Catalogue::build`]). Rules that belong to an optional mod
/// (the profile names it) hold only then; nothing chosen, nothing holds.
pub fn applied(settings: &ProfileSettings, vfs: &Vfs, name: &str) -> bool {
    let entries = settings.section_pairs(LIST_SECTION);
    let layers: Vec<PathBuf> = vfs.roots().iter().skip(1).cloned().collect();
    Catalogue::build(&entries, layers, Vec::new())
        .get(name)
        .is_some_and(|o| o.folder.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The OAE tower option holds only when its folder is a layer over the data.
    #[test]
    fn an_option_holds_only_when_laid_over_the_data() {
        let s = ProfileSettings::built_in(crate::profile::ProfileId::Oae);
        let base = std::env::temp_dir().join(format!("opensh-modopt-{}", std::process::id()));
        let data = base.join("oae");
        let tower = base.join("MODS").join("ANVART_STIEBLER_TURMSR01R02");
        let other = base.join("MODS").join("No U-mark");
        for d in [&data, &tower, &other] {
            std::fs::create_dir_all(d).unwrap();
        }
        let mut vfs = Vfs::new([&data]).unwrap();
        assert!(!applied(&s, &vfs, "Stiebler Turms"), "nothing chosen");
        vfs.add_root(other).unwrap();
        assert!(!applied(&s, &vfs, "Stiebler Turms"), "another option");
        assert!(applied(&s, &vfs, "No U-mark"));
        vfs.add_root(tower).unwrap();
        assert!(applied(&s, &vfs, "stiebler turms"));
        // The data root never counts as an option, whatever its name.
        let only = Vfs::new([base.join("MODS").join("ANVART_STIEBLER_TURMSR01R02")]).unwrap();
        assert!(!applied(&s, &only, "Stiebler Turms"));
        assert!(!applied(&s, &vfs, "Unknown Option"));
        let _ = std::fs::remove_dir_all(base);
    }

    fn entries() -> Vec<(String, String)> {
        [
            ("Alpha Fix", "- | first"),
            ("No Medals", "badges | none"),
            ("No Medals or Ranks", "badges | none at all"),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
    }

    #[test]
    fn folders_match_entries_and_groups_keep_one() {
        let folders = vec![
            PathBuf::from("m/GWX - No Medals or Ranks"),
            PathBuf::from("m/no_medals"),
            PathBuf::from("m/Zeta Extra"),
        ];
        let c = Catalogue::build(&entries(), folders, vec![]);
        assert_eq!(c.options.len(), 4);
        assert!(c.get("Alpha Fix").unwrap().folder.is_none());
        assert_eq!(
            c.get("no medals").unwrap().folder,
            Some(PathBuf::from("m/no_medals"))
        );
        assert_eq!(
            c.get("No Medals or Ranks").unwrap().folder,
            Some(PathBuf::from("m/GWX - No Medals or Ranks"))
        );
        assert_eq!(c.get("Zeta Extra").unwrap().description, "");
        assert_eq!(c.get("No Medals").unwrap().group.as_deref(), Some("badges"));
        // One per group (the first named), not-installed and unknown names skipped, layer
        // order from the catalogue.
        let chosen: Vec<String> = [
            "Zeta Extra",
            "No Medals or Ranks",
            "No Medals",
            "Alpha Fix",
            "x",
        ]
        .map(String::from)
        .to_vec();
        let names: Vec<&str> = c.resolve(&chosen).iter().map(|o| o.name.as_str()).collect();
        assert_eq!(names, ["No Medals or Ranks", "Zeta Extra"]);
    }

    /// The OAE catalogue (`profiles/oae.ini`): the documents' folder names find their
    /// options, and each exclusive group keeps one.
    #[test]
    fn oae_catalogue_matches_the_documents_folder_names() {
        let s = ProfileSettings::built_in(crate::profile::ProfileId::Oae);
        assert_eq!(s.get(SECTION, "Folder").unwrap().value.trim(), "MODS");
        let entries = s.section_pairs(LIST_SECTION);
        assert_eq!(entries.len(), 23);
        let folders = [
            "New water (Arctic)",
            "Widescreen MaGui modified (1366x768)",
            "ANVART_STIEBLER_TURMSR01R02",
            "Optional O2-Gauges",
            "No U-mark",
            "Late war sensors snorkel antennas",
        ]
        .map(|f| PathBuf::from("MODS").join(f))
        .to_vec();
        let c = Catalogue::build(&entries, folders, vec![]);
        assert_eq!(c.options.len(), 23, "every folder found its option");
        for (name, folder) in [
            ("New Water Arctic", "New water (Arctic)"),
            (
                "Widescreen MaGui modified 1366x768",
                "Widescreen MaGui modified (1366x768)",
            ),
            ("Stiebler Turms", "ANVART_STIEBLER_TURMSR01R02"),
            ("Optional O2-Gauges", "Optional O2-Gauges"),
            ("No U-mark", "No U-mark"),
            (
                "Late War Sensors Snorkel Antennas",
                "Late war sensors snorkel antennas",
            ),
        ] {
            assert_eq!(
                c.get(name).unwrap().folder,
                Some(PathBuf::from("MODS").join(folder)),
                "{name}"
            );
        }
        assert!(c.get("Late Sensors Compilation").unwrap().folder.is_none());
        let group = |g: &str| -> Vec<&str> {
            c.options
                .iter()
                .filter(|o| o.group.as_deref() == Some(g))
                .map(|o| o.name.as_str())
                .collect()
        };
        assert_eq!(group("campaign").len(), 3);
        assert_eq!(group("environment").len(), 3);
        assert_eq!(group("screen layout").len(), 2);
        assert!(c.options.iter().all(|o| !o.description.is_empty()));
    }
}
