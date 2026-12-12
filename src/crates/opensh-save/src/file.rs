//! Reading and atomically writing save files (ADR 0021 point 6).

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::SaveError;

fn io(action: &'static str, path: &Path, source: std::io::Error) -> SaveError {
    SaveError::Io {
        action,
        path: path.display().to_string(),
        source,
    }
}

/// The temporary file next to `path` that a write goes to first (`<name>.tmp`).
fn temp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    path.with_file_name(name)
}

/// Writes `text` to `path` atomically: the folder is created, the text goes to
/// `<name>.tmp` in the same folder, is flushed to disk, and the temporary file is renamed
/// over `path`. Readers see the old file or the new one, never a part. On an error the
/// temporary file is removed and the old file is left as it was.
pub fn write_atomic(path: &Path, text: &str) -> Result<(), SaveError> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| io("creating", dir, e))?;
    }
    let tmp = temp_path(path);
    let written = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(io("writing", &tmp, e));
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(io("replacing", path, e));
    }
    Ok(())
}

/// Reads a save file as text (invalid UTF-8 is replaced, which a sealed save's checksum
/// then refuses).
pub fn read_text(path: &Path) -> Result<String, SaveError> {
    let bytes = std::fs::read(path).map_err(|e| io("reading", path, e))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
