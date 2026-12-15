//! Importing a career of the original game into the careers folder
//! (`documentation/campaign/career-import.md`; the reading is `opensh_campaign::import`):
//! from the careers menu (SAVED CAREER's Import, through the career desk) and with
//! `--import-career <folder>`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use opensh_campaign::career::CareerData;
use opensh_campaign::import::{ImportReport, OriginalCareer, find_careers, import};
use opensh_campaign::save::SaveProfile;

use super::career::{new_save_path, write_save};

/// The environment variable naming a folder searched for the original's career folders
/// (the original's user-data folder, its `Careers` folder, or one career's folder).
pub const SEARCH_VAR: &str = "OPENSH_IMPORT_CAREERS";

/// The folders searched for careers of the original: [`SEARCH_VAR`], then the documents
/// folder (`USERPROFILE`/`HOME` + `Documents`), where the original keeps its user data.
pub fn search_roots() -> Vec<PathBuf> {
    let var = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let mut roots: Vec<PathBuf> = var(SEARCH_VAR)
        .map(|v| std::env::split_paths(&v).collect())
        .unwrap_or_default();
    for home in ["USERPROFILE", "HOME"] {
        if let Some(h) = var(home) {
            roots.push(h.join("Documents"));
        }
    }
    roots.dedup();
    roots
}

/// The career folders of the original found under [`search_roots`].
pub fn original_careers() -> Vec<PathBuf> {
    find_careers(&search_roots())
}

/// A seed for an imported career: from the captain's name and the folder (deterministic,
/// so importing the same folder twice gives the same career).
fn seed_of(old: &OriginalCareer, folder: &Path) -> u64 {
    opensh_save::envelope::checksum(&format!("{}|{}", old.captain(), folder.display()))
}

/// Imports the career folder `folder` of the original into a new save in `dir` (a career
/// save of `profile`); `realism` as a new career's. Returns the save and the report.
pub fn import_into(
    data: &CareerData,
    profile: &SaveProfile,
    folder: &Path,
    dir: &Path,
    realism: Vec<bool>,
) -> Result<(PathBuf, ImportReport)> {
    let old = OriginalCareer::read(folder)?;
    let (career, report) = import(data, &old, realism, seed_of(&old, folder))
        .with_context(|| format!("importing {}", folder.display()))?;
    std::fs::create_dir_all(dir).with_context(|| dir.display().to_string())?;
    let path = new_save_path(dir, &career);
    write_save(&path, &career, profile)?;
    Ok((path, report))
}

/// `--import-career <folder>`: imports the folder into the careers folder next to the
/// settings file, with the settings' realism, and prints the save and the report.
pub fn run(args: &crate::cli::Args, folder: &Path) -> Result<()> {
    let (vfs, profile) = crate::session::open_data(args)?;
    let rules = crate::profile::SetRules::of(&vfs, &profile);
    let save_profile = super::career::save_profile(&vfs, rules.profile);
    let dir = super::career::careers_dir(args.config.as_deref())
        .context("no settings folder for the careers folder (set OPENSH_CONFIG)")?;
    let file = crate::config::path(args.config.as_deref());
    let settings = crate::config::load(file.as_deref(), &crate::menu::realism_model(&vfs));
    let data = CareerData::load(&vfs);
    let (path, report) = import_into(
        &data,
        &save_profile,
        folder,
        &dir,
        settings.realism.to_vec(),
    )?;
    println!("imported: {}", path.display());
    for line in report.lines() {
        println!("{line}");
    }
    Ok(())
}
