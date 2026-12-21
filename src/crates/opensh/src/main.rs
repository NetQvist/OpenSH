//! OpenSH: plays a mission in a window, or runs it headless (`documentation/game/README.md`).
//! Thin: argument parsing and dispatch; everything else lives in the `opensh` library.
#![cfg_attr(test, allow(clippy::float_cmp))]

use anyhow::{Result, bail};
use opensh::cli::Args;

/// Live heap bytes by subsystem for the memory reports (`documentation/game/memory.md`,
/// "Measuring").
#[cfg(feature = "memtrack")]
#[global_allocator]
static ALLOC: opensh_memtrack::Tracking = opensh_memtrack::Tracking;

/// The log filter: `RUST_LOG`, else info with the GPU crates' warnings.
fn log_filter() -> tracing_subscriber::EnvFilter {
    tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "info,wgpu_core=warn,wgpu_hal=warn,naga=warn".into())
}

fn main() -> Result<()> {
    use tracing_subscriber::prelude::*;
    // Logs go to stderr: stdout carries the headless state dump. The crash reports keep
    // the last lines (`opensh::crash`).
    let registry = tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .with_writer(std::io::stderr)
                .with_filter(log_filter()),
        )
        .with(opensh::crash::RingLayer::new().with_filter(log_filter()));
    #[cfg(not(feature = "spans"))]
    registry.init();
    // wgpu's spans reach the frame log's counter whatever the log filter says.
    #[cfg(feature = "spans")]
    registry
        .with(
            opensh::perf::spans::Layer
                .with_filter(tracing_subscriber::filter::filter_fn(|m| m.is_span())),
        )
        .init();
    let args = Args::from_command_line();
    if args.width == 0 || args.height == 0 {
        bail!("--width and --height must be positive");
    }
    if let Some(folder) = args.import_career.as_deref() {
        return opensh::campaign::import::run(&args, folder);
    }
    if let Some(path) = args.replay.as_deref().filter(|_| args.verify) {
        return opensh::replay::verify(&args, path);
    }
    match args.headless_ticks() {
        Some(ticks) => opensh::headless::run(&args, ticks),
        None => {
            // A windowed game writes crash and freeze reports into the settings folder.
            opensh::crash::set_profile(args.profile.as_deref().unwrap_or("chosen from the data"));
            opensh::crash::install(opensh::crash::reports_dir(args.config.as_deref()));
            if let Err(e) = opensh::crash::start_watchdog(opensh::crash::FREEZE_AFTER) {
                tracing::warn!("the frame watchdog did not start: {e}");
            }
            opensh::window::run(&args)
        }
    }
}
