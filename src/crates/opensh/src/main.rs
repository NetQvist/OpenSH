//! OpenSH: plays a mission in a window, or runs it headless (`documentation/game/README.md`).
//! Thin: argument parsing and dispatch; everything else lives in the `opensh` library.

use anyhow::{Result, bail};
use clap::Parser;
use opensh::cli::Args;

/// Live heap bytes by subsystem for the memory reports (`documentation/architecture.md`,
/// "Memory").
#[cfg(feature = "memtrack")]
#[global_allocator]
static ALLOC: opensh_memtrack::Tracking = opensh_memtrack::Tracking;

fn main() -> Result<()> {
    // Logs go to stderr: stdout carries the headless state dump.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,wgpu_core=warn,wgpu_hal=warn,naga=warn".into()),
        )
        .init();
    let args = Args::parse();
    if args.width == 0 || args.height == 0 {
        bail!("--width and --height must be positive");
    }
    match args.headless_ticks() {
        Some(ticks) => opensh::headless::run(&args, ticks),
        None => opensh::window::run(&args),
    }
}
