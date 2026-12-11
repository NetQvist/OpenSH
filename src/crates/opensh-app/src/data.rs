//! Opening the data roots.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use opensh_vfs::Vfs;

/// The roots to open: `given` (later ones overlay earlier ones), else the `OPENSH_DATA`
/// environment variable, else empty.
pub fn data_roots(given: &[PathBuf]) -> Vec<PathBuf> {
    if given.is_empty() {
        std::env::var_os("OPENSH_DATA")
            .map(|r| vec![PathBuf::from(r)])
            .unwrap_or_default()
    } else {
        given.to_vec()
    }
}

/// Opens the data roots; `None` when neither `given` nor `OPENSH_DATA` names one.
pub fn try_open_vfs(given: &[PathBuf]) -> Result<Option<Vfs>> {
    let roots = data_roots(given);
    if roots.is_empty() {
        return Ok(None);
    }
    Vfs::new(roots).context("opening data roots").map(Some)
}

/// Opens the data roots; an error when none is given.
pub fn open_vfs(given: &[PathBuf]) -> Result<Vfs> {
    match try_open_vfs(given)? {
        Some(vfs) => Ok(vfs),
        None => bail!("no data root: pass --data <dir> or set OPENSH_DATA"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_roots_win() {
        let given = [PathBuf::from("a"), PathBuf::from("b")];
        assert_eq!(data_roots(&given), given);
    }
}
