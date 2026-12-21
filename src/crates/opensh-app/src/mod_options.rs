//! A data set's optional mods (`documentation/game/front-end.md`, "Mod options"): the
//! profile's catalogue (`[MOD OPTION LIST]`: name, exclusive group, description, the
//! options an entry must load after, in layer order) matched with the mod folders found on
//! disk, and the chosen ones laid over the data as mod layers at load in the player's
//! layer order (later layers win). [`conflicts`] lists the files more than one option
//! layer supplies.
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
    /// The options this one must be laid above when both are listed (the catalogue's
    /// `after <name>, <name>` field).
    pub after: Vec<String>,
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
    /// The data roots the options are laid over (the data set and its `--mod` layers).
    pub roots: Vec<PathBuf>,
}

/// A file that more than one option layer supplies ([`conflicts`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    /// The virtual path (as the winning layer spells it).
    pub path: String,
    /// The layer it is read from (index into the VFS's roots).
    pub winner: usize,
    /// The lower option layers whose copy it hides, bottom first.
    pub hidden: Vec<usize>,
}

/// Every file that more than one layer from `first` up supplies, by path: which of those
/// layers wins and which it hides. Layers below `first` (the data set and its `--mod`
/// layers) do not count. Nothing is read but the index.
pub fn conflicts(vfs: &Vfs, first: usize) -> Vec<Conflict> {
    let mut out: Vec<Conflict> = (first..vfs.layer_count())
        .flat_map(|layer| vfs.overrides_of_layer(layer))
        .filter_map(|e| {
            let p = vfs.provenance(&e.path)?;
            let hidden: Vec<usize> = p.shadowed.iter().copied().filter(|&l| l >= first).collect();
            (!hidden.is_empty()).then(|| Conflict {
                path: e.path.clone(),
                winner: p.layer,
                hidden,
            })
        })
        .collect();
    out.sort_by_key(|c| c.path.to_lowercase());
    out
}

/// The catalogue value's `after <name>, <name>` field (any case), when the last `|` field
/// is one.
fn after_field(field: &str) -> Option<Vec<String>> {
    let f = field.trim();
    let head = f.get(..6)?;
    head.eq_ignore_ascii_case("after ").then(|| {
        f[6..]
            .split(',')
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string)
            .collect()
    })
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
        Catalogue {
            roots: roots.to_vec(),
            ..Catalogue::build(&entries, folders, searched)
        }
    }

    /// The catalogue from its entries (`name`, `group | description`, optionally
    /// `| after <name>, <name>`) and the mod folders.
    pub fn build(
        entries: &[(String, String)],
        folders: Vec<PathBuf>,
        searched: Vec<PathBuf>,
    ) -> Self {
        let mut options: Vec<ModOption> = entries
            .iter()
            .map(|(name, value)| {
                let (group, rest) = value.split_once('|').unwrap_or(("-", value));
                let (description, after) = rest
                    .rsplit_once('|')
                    .and_then(|(d, a)| after_field(a).map(|a| (d, a)))
                    .unwrap_or((rest, Vec::new()));
                let group = group.trim();
                ModOption {
                    name: name.trim().to_string(),
                    description: description.trim().to_string(),
                    group: (!group.is_empty() && group != "-").then(|| group.to_string()),
                    after,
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
                            after: Vec::new(),
                            folder: Some(f),
                        });
                    }
                }
            }
        }
        extra.sort_by_key(|o| o.name.to_lowercase());
        options.extend(extra);
        Catalogue {
            options,
            searched,
            ..Catalogue::default()
        }
    }

    /// The option named `name` (any case).
    pub fn get(&self, name: &str) -> Option<&ModOption> {
        self.options
            .iter()
            .find(|o| o.name.eq_ignore_ascii_case(name.trim()))
    }

    /// The installed options of `chosen` in the layer order `order` (option names, bottom
    /// first; options it does not name follow in catalogue order; empty: the catalogue's
    /// order), at most one per exclusive group (the one named first; the page never saves
    /// two, a hand-edited file may).
    pub fn resolve(&self, chosen: &[String], order: &[String]) -> Vec<&ModOption> {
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
        let rank = |o: &ModOption| {
            let listed = order.iter().position(|n| n.eq_ignore_ascii_case(&o.name));
            let place = self.options.iter().position(|x| x.name == o.name);
            (listed.unwrap_or(usize::MAX), place)
        };
        picked.sort_by_key(|o| rank(o));
        picked
    }

    /// Lays the chosen options over `vfs` as mod layers in the layer order `order`
    /// ([`Catalogue::resolve`]); returns the names applied.
    pub fn apply(&self, vfs: &mut Vfs, chosen: &[String], order: &[String]) -> Result<Vec<String>> {
        let mut applied = Vec::new();
        for o in self.resolve(chosen, order) {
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

    /// The data roots ([`Catalogue::roots`]) with the options `layers` laid over them in
    /// that order (bottom first; [`Catalogue::resolve`] keeps one per group and skips what
    /// is not installed): a VFS of its own (the data set's index shared with the game's
    /// while that lives), and the names applied, whose layers are the VFS's last.
    pub fn layered(&self, layers: &[String]) -> Result<(Vfs, Vec<String>)> {
        let mut vfs = Vfs::shared(self.roots.iter().cloned()).context("the data roots")?;
        let applied = self.apply(&mut vfs, layers, layers)?;
        Ok((vfs, applied))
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
mod tests;
