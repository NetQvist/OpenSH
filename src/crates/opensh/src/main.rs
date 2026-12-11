//! OpenSH — clean-room engine reimplementation. Entry point (skeleton).

use std::path::PathBuf;
use std::process::ExitCode;

/// Data root: the folder containing the game's `data/` directory (ADR 0003).
/// `--data <dir>` takes precedence over the `OPENSH_DATA` environment variable.
fn data_root() -> Result<PathBuf, String> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--data" {
            return args
                .next()
                .map(PathBuf::from)
                .ok_or_else(|| "--data needs a directory".to_string());
        }
    }
    std::env::var_os("OPENSH_DATA")
        .map(PathBuf::from)
        .ok_or_else(|| "no data root: pass --data <dir> or set OPENSH_DATA".to_string())
}

fn main() -> ExitCode {
    match data_root() {
        Ok(root) => {
            println!(
                "OpenSH {} — data root: {}",
                env!("CARGO_PKG_VERSION"),
                root.display()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("opensh: {e}");
            ExitCode::FAILURE
        }
    }
}
