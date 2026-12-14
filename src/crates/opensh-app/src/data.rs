//! Opening the data roots as layers (ADR 0003, ADR 0019).
//!
//! A data set is a base root plus optional mod layers on top (later layers win, like mod
//! packs installed over an install). Where they come from, first match per list:
//! - base: the `--data` values (several are layered in order), else `OPENSH_DATA`;
//! - mods: the `--mod` values, else `OPENSH_MODS` (a path list, `;`-separated on Windows,
//!   `:` elsewhere) — the environment's mods apply only when neither `--data` nor `--mod`
//!   is given, so a base chosen on the command line never picks up unrelated mods.
//!
//! The full copies of a mod pack (`assets/oae`, `assets/gwx`) are single-layer data sets.

use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use opensh_vfs::Vfs;

/// Environment variable naming the base data root.
pub const DATA_VAR: &str = "OPENSH_DATA";
/// Environment variable naming mod layers over the base (a path list).
pub const MODS_VAR: &str = "OPENSH_MODS";

/// The roots to open: `given` (later ones overlay earlier ones), else `OPENSH_DATA`, else
/// empty. Mods are not included (see [`layer_roots`]).
pub fn data_roots(given: &[PathBuf]) -> Vec<PathBuf> {
    if given.is_empty() {
        std::env::var_os(DATA_VAR)
            .map(|r| vec![PathBuf::from(r)])
            .unwrap_or_default()
    } else {
        given.to_vec()
    }
}

/// All layers bottom to top: the base roots then the mods, from the flags and the
/// environment (module docs). Empty when no base root is named.
pub fn layer_roots(data: &[PathBuf], mods: &[PathBuf]) -> Vec<PathBuf> {
    resolve_layers(
        data,
        mods,
        std::env::var_os(DATA_VAR),
        std::env::var_os(MODS_VAR),
    )
}

/// [`layer_roots`] with the environment passed in (pure, for tests).
pub fn resolve_layers(
    data: &[PathBuf],
    mods: &[PathBuf],
    env_data: Option<OsString>,
    env_mods: Option<OsString>,
) -> Vec<PathBuf> {
    let mut layers: Vec<PathBuf> = if data.is_empty() {
        env_data
            .filter(|v| !v.is_empty())
            .map(|r| vec![PathBuf::from(r)])
            .unwrap_or_default()
    } else {
        data.to_vec()
    };
    if layers.is_empty() {
        return layers;
    }
    if !mods.is_empty() {
        layers.extend_from_slice(mods);
    } else if data.is_empty()
        && let Some(list) = env_mods
    {
        layers.extend(std::env::split_paths(&list).filter(|p| !p.as_os_str().is_empty()));
    }
    layers
}

/// Opens the base roots and mod layers; `None` when no base root is named.
pub fn try_open_layers(data: &[PathBuf], mods: &[PathBuf]) -> Result<Option<Vfs>> {
    let roots = layer_roots(data, mods);
    if roots.is_empty() {
        if !mods.is_empty() {
            bail!("--mod given without a data root: pass --data <dir> or set {DATA_VAR}");
        }
        return Ok(None);
    }
    let vfs = Vfs::shared(roots).context("opening data roots")?;
    log_layers(&vfs);
    Ok(Some(vfs))
}

/// Opens the base roots and mod layers; an error when no base root is named.
pub fn open_layers(data: &[PathBuf], mods: &[PathBuf]) -> Result<Vfs> {
    match try_open_layers(data, mods)? {
        Some(vfs) => Ok(vfs),
        None => bail!("no data root: pass --data <dir> or set {DATA_VAR}"),
    }
}

/// Opens the data roots (plus `OPENSH_MODS` when `given` is empty); `None` when neither
/// `given` nor `OPENSH_DATA` names one.
pub fn try_open_vfs(given: &[PathBuf]) -> Result<Option<Vfs>> {
    try_open_layers(given, &[])
}

/// Opens the data roots (plus `OPENSH_MODS` when `given` is empty); an error when none is
/// given.
pub fn open_vfs(given: &[PathBuf]) -> Result<Vfs> {
    open_layers(given, &[])
}

/// Logs what each layer above the base contributes.
fn log_layers(vfs: &Vfs) {
    if vfs.layer_count() < 2 {
        return;
    }
    for (i, root) in vfs.roots().iter().enumerate().skip(1) {
        tracing::info!(
            "data layer {i} ({}): {} files visible, {} replacing lower layers",
            root.display(),
            vfs.files_from_layer(i).len(),
            vfs.overrides_of_layer(i).len()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(v: &[&str]) -> Vec<PathBuf> {
        v.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn explicit_roots_win() {
        let given = [PathBuf::from("a"), PathBuf::from("b")];
        assert_eq!(data_roots(&given), given);
    }

    #[test]
    fn layers_from_flags_and_environment() {
        let env_mods = std::env::join_paths(["m1", "m2"]).unwrap();
        // Flags only.
        assert_eq!(
            resolve_layers(&paths(&["base"]), &paths(&["x"]), None, None),
            paths(&["base", "x"])
        );
        // Environment base and mods together.
        assert_eq!(
            resolve_layers(&[], &[], Some("envbase".into()), Some(env_mods.clone())),
            paths(&["envbase", "m1", "m2"])
        );
        // A --data base ignores the environment's mods.
        assert_eq!(
            resolve_layers(&paths(&["base"]), &[], None, Some(env_mods.clone())),
            paths(&["base"])
        );
        // --mod replaces the environment's mods over the environment's base.
        assert_eq!(
            resolve_layers(&[], &paths(&["x"]), Some("envbase".into()), Some(env_mods)),
            paths(&["envbase", "x"])
        );
        // No base: nothing, even with mods.
        assert!(resolve_layers(&[], &paths(&["x"]), None, None).is_empty());
        assert!(resolve_layers(&[], &[], Some("".into()), None).is_empty());
    }
}
