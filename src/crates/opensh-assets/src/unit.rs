//! Unit assembly: a unit's model plus the equipment its `.eqp` mounts
//! (`notes/formats/eqp.md`; `dat.md`, "Assembling a unit").
//!
//! Each `[Equipment N]` entry mounts `LinkName` on the mount point named
//! `cfg#<NodeName>_…`. A `data/objects/<name>` link mounts all roots of that `.dat`; any other
//! link names a root node of a `data/Library/*.dat`, whose subtree is mounted. The mounted
//! root's own transform is replaced by the mount point's and it hangs on the mount point's
//! node, so it follows that node when an animation moves it. Mounted objects may carry further
//! mount points (e.g. AA guns on a conning tower), so mounting repeats until nothing changes.

use std::collections::HashMap;
use std::sync::Arc;

use glam::Mat4;
use opensh_formats::container::ObjectId;
use opensh_formats::ini::{Comments, Ini, parse_i64};
use opensh_vfs::Vfs;

use crate::AssetError;
use crate::model::{AssetCache, Model, ModelBuilder};

/// Which equipment variant to assemble.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnitOptions {
    /// Date `YYYYMMDD`; entries whose window excludes it are skipped. `None` = ignore dates
    /// (if several entries target one node, the last one wins).
    pub date: Option<u32>,
    /// Also mount damage/sinking masks (`SNK` mount points, `eqp.md`). Off for an intact
    /// unit.
    pub damage_masks: bool,
    /// `Loadout` label to use. Entries without a label (the base set) always apply; entries
    /// of the chosen label override them per node; other labels are skipped (our reading of
    /// `eqp.md`, Likely). `None` = base set only.
    pub loadout: Option<String>,
}

/// One usable `[Equipment N]` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquipmentEntry {
    /// Mount point id (`B01`, `Z01`, …).
    pub node: String,
    /// Model to mount.
    pub link: String,
}

/// Parses an `.eqp` file and selects the entries for `options`: the base set (last entry per
/// node wins), then the chosen loadout's entries overriding it per node.
pub fn select_equipment(eqp: &[u8], options: &UnitOptions) -> Vec<EquipmentEntry> {
    let ini = Ini::parse(eqp, Comments::Inline);
    let mut chosen: Vec<EquipmentEntry> = Vec::new();
    for labelled_pass in [false, true] {
        select_pass(&ini, options, labelled_pass, &mut chosen);
    }
    chosen
        .into_iter()
        .filter(|e| !e.link.is_empty() && !e.link.eq_ignore_ascii_case("NULL"))
        .collect()
}

fn select_pass(ini: &Ini, options: &UnitOptions, labelled: bool, chosen: &mut Vec<EquipmentEntry>) {
    for section in &ini.sections {
        let (Some(node), Some(link)) = (section.get("NodeName"), section.get("LinkName")) else {
            continue;
        };
        if node.is_empty()
            || node.eq_ignore_ascii_case("NULL")
            || (!options.damage_masks && node.eq_ignore_ascii_case("SNK"))
        {
            continue;
        }
        let label_ok = match (section.get("Loadout"), &options.loadout) {
            (None, _) => !labelled,
            (Some(have), Some(want)) => labelled && want.eq_ignore_ascii_case(have),
            (Some(_), None) => false,
        };
        let date_ok = options.date.is_none_or(|d| {
            let d = i64::from(d);
            let start = section.get("StartDate").and_then(parse_i64);
            let end = section.get("EndDate").and_then(parse_i64);
            start.is_none_or(|s| d >= s) && end.is_none_or(|e| d <= e)
        });
        if !(label_ok && date_ok) {
            continue;
        }
        chosen.retain(|e| !e.node.eq_ignore_ascii_case(node));
        chosen.push(EquipmentEntry {
            node: node.to_string(),
            link: link.to_string(),
        });
    }
}

/// Root-node names of all `data/Library/*.dat` files → (file, node id). Built once.
#[derive(Debug, Default)]
pub struct LibraryIndex {
    roots: HashMap<String, (String, ObjectId)>,
}

impl LibraryIndex {
    /// Scans the library folder (parses each `.dat` once through the builder's cache).
    pub fn build(builder: &mut ModelBuilder<'_>) -> LibraryIndex {
        let mut roots = HashMap::new();
        let files: Vec<String> = builder
            .vfs()
            .files_in("data/Library")
            .into_iter()
            .filter(|e| e.extension() == "dat")
            .map(|e| e.path.clone())
            .collect();
        for path in files {
            let Ok(scene) = builder.scene(&path) else {
                continue;
            };
            for root in scene.roots() {
                if let Some(name) = scene.name(root.id) {
                    roots
                        .entry(name.to_lowercase())
                        .or_insert_with(|| (path.clone(), root.id));
                }
            }
        }
        LibraryIndex { roots }
    }

    /// The library file and root node named `name` (case-insensitive).
    pub fn find(&self, name: &str) -> Option<&(String, ObjectId)> {
        self.roots.get(&name.to_lowercase())
    }
}

/// Loads the unit whose model is `dat_path` with the equipment of the same-stem `.eqp`
/// (if present). Unresolved links are logged and skipped. Reuse `cache` across units.
pub fn load_unit(
    vfs: &Vfs,
    cache: &mut AssetCache,
    dat_path: &str,
    options: &UnitOptions,
) -> Result<Model, AssetError> {
    let mut b = ModelBuilder::new(vfs, cache);
    b.add_file(dat_path, Mat4::IDENTITY)?;
    let stem = dat_path.rsplit_once('.').map_or(dat_path, |(s, _)| s);
    let eqp_path = format!("{stem}.eqp");
    if !vfs.exists(&eqp_path) {
        return Ok(b.finish());
    }
    let mut pending = select_equipment(&vfs.read(&eqp_path)?, options);
    let mut used_mounts: Vec<usize> = Vec::new();
    loop {
        let before = pending.len();
        let mut still = Vec::new();
        for entry in pending {
            let prefix = format!("cfg#{}_", entry.node.to_lowercase());
            let exact = format!("cfg#{}", entry.node.to_lowercase());
            let mount = b.mount_points().iter().enumerate().find(|(i, m)| {
                let n = m.name.to_lowercase();
                !used_mounts.contains(i) && (n.starts_with(&prefix) || n == exact)
            });
            let Some((index, _)) = mount else {
                still.push(entry);
                continue;
            };
            used_mounts.push(index);
            if let Err(e) = mount_link(&mut b, &entry.link, index) {
                tracing::warn!("{eqp_path}: {}: {e}", entry.node);
            }
        }
        pending = still;
        if pending.is_empty() || pending.len() == before {
            break;
        }
    }
    for e in &pending {
        tracing::debug!("{eqp_path}: no mount point for {} ({})", e.node, e.link);
    }
    Ok(b.finish())
}

/// Mounts one link on mount point `mount`.
fn mount_link(b: &mut ModelBuilder<'_>, link: &str, mount: usize) -> Result<(), String> {
    let lower = link.to_lowercase().replace('\\', "/");
    if lower.starts_with("data/") {
        let path = if lower.ends_with(".dat") {
            link.to_string()
        } else {
            format!("{link}.dat")
        };
        return b.mount_file(&path, mount).map_err(|e| e.to_string());
    }
    let index = match b.cache().library.clone() {
        Some(index) => index,
        None => {
            let index = Arc::new(LibraryIndex::build(b));
            b.cache().library = Some(index.clone());
            index
        }
    };
    match index.find(link).cloned() {
        Some((path, node)) => b.mount_node(&path, node, mount).map_err(|e| e.to_string()),
        None => Err(format!("link {link} not found in data/Library")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EQP: &str = "[Equipment 1]\r\nNodeName=B01\r\nLinkName=GunA\r\n\
        StartDate=19380101\r\nEndDate=19421231\r\n\
        [Equipment 2]\r\nNodeName=B01\r\nLinkName=GunB\r\nStartDate=19430101\r\nEndDate=19451231\r\n\
        [Equipment 3]\r\nNodeName=Z01\r\nLinkName=data/objects/Tower_1\r\n\
        [Equipment 4]\r\nNodeName=Z01\r\nLinkName=data/objects/Tower_2\r\nLoadout=Late\r\n\
        [Equipment 5]\r\nNodeName=M01\r\nLinkName=NULL\r\n";

    fn links(options: &UnitOptions) -> Vec<String> {
        select_equipment(EQP.as_bytes(), options)
            .into_iter()
            .map(|e| format!("{}={}", e.node, e.link))
            .collect()
    }

    #[test]
    fn dates_and_loadouts() {
        let early = UnitOptions {
            date: Some(19410601),
            ..UnitOptions::default()
        };
        assert_eq!(links(&early), ["B01=GunA", "Z01=data/objects/Tower_1"]);
        let late = UnitOptions {
            date: Some(19440101),
            loadout: Some("late".into()),
            ..UnitOptions::default()
        };
        assert_eq!(links(&late), ["B01=GunB", "Z01=data/objects/Tower_2"]);
        // No date: the last entry per node wins.
        assert_eq!(
            links(&UnitOptions::default()),
            ["B01=GunB", "Z01=data/objects/Tower_1"]
        );
    }
}
