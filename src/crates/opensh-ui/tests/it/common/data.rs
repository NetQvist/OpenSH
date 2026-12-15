//! Data-set helpers shared by the real-data interface tests and the `frontend` example.

use std::path::{Path, PathBuf};

use opensh_ui::missions::list_single_missions;
use opensh_ui::screens::FrontEndData;
use opensh_ui::settings::{Profile, RealismModel, Settings};
use opensh_vfs::Vfs;

/// The repository root (outputs go under its `tools/local/`, never relative to the crate).
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// The configured data sets as (label, VFS), each indexed afresh: a `Ui` takes its VFS by
/// value, so the shared `Arc<Vfs>` of `opensh_testkit::data_sets` does not do. Empty (with a
/// message) if none is set.
pub fn data_sets() -> Vec<(&'static str, Vfs)> {
    let out: Vec<_> = opensh_testkit::SETS
        .iter()
        .filter_map(|&(label, var)| {
            let root = opensh_testkit::data_root(var)?;
            Some((label, Vfs::new([root]).expect("data root readable")))
        })
        .collect();
    if out.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
    out
}

/// Runs `f` for every configured data set with its own VFS (a `Ui` takes the VFS by value),
/// the sets in parallel threads; the results in set order. Print lines with the set's label:
/// the sets' lines interleave.
///
/// # Panics
/// Re-raises the first panicking set's panic (message intact) after every set finished.
pub fn par_data_sets<R, F>(f: F) -> Vec<R>
where
    R: Send,
    F: Fn(&'static str, Vfs) -> R + Sync,
{
    let f = &f;
    let results: Vec<std::thread::Result<R>> = std::thread::scope(|s| {
        let handles: Vec<_> = data_sets()
            .into_iter()
            .map(|(label, vfs)| s.spawn(move || f(label, vfs)))
            .collect();
        handles.into_iter().map(|h| h.join()).collect()
    });
    results
        .into_iter()
        .map(|r| r.unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
        .collect()
}

/// The realism presets and weights of a data set as the simulation reads them.
pub fn realism_model(vfs: &Vfs) -> RealismModel {
    use opensh_sim::realism::{Preset, RealismSettings};
    let s = RealismSettings::load(vfs).unwrap_or_default();
    let presets = [
        Preset::Easy,
        Preset::Normal,
        Preset::Hard,
        Preset::Realistic,
    ]
    .map(|p| s.preset(p).flags());
    RealismModel {
        presets,
        weights: s.weights,
    }
}

/// Front-end data for a data set: Normal realism, the single missions of `lang`, a
/// placeholder profile.
pub fn front_end_data(vfs: &Vfs, lang: &str) -> FrontEndData {
    let realism = realism_model(vfs);
    let mut settings = Settings::with_realism(&realism);
    settings.profile = Profile {
        rank: "Lieutenant Jr.".into(),
        name: "OpenSH".into(),
        names: vec!["OpenSH".into()],
    };
    settings.languages.text = lang.to_string();
    FrontEndData {
        settings,
        realism,
        missions: list_single_missions(vfs, lang),
        boats: opensh_ui::missions::list_boats(vfs),
        game_running: false,
        mission_summary: None,
        detected: false,
        keys: Vec::new(),
        display: Default::default(),
        mod_options: Default::default(),
        ..Default::default()
    }
}
