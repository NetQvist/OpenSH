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

/// The configured data sets as (label, VFS). Empty (with a message) if none is set.
/// Relative roots are resolved against `src/`.
pub fn data_sets() -> Vec<(&'static str, Vfs)> {
    let mut out = Vec::new();
    for (label, var) in [
        ("stock", "OPENSH_DATA"),
        ("oae", "OPENSH_DATA_OAE"),
        ("gwx", "OPENSH_DATA_GWX"),
    ] {
        if let Some(root) = std::env::var_os(var) {
            let mut root = PathBuf::from(root);
            if root.is_relative() {
                root = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join(root);
            }
            out.push((label, Vfs::new([root]).expect("data root readable")));
        }
    }
    if out.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
    out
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
        game_running: false,
        mission_summary: None,
    }
}
