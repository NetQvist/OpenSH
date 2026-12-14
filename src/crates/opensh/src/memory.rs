//! Memory reports (`documentation/architecture.md`, "Memory"): the process's private bytes
//! and, in a build with the `memtrack` feature, the live heap by subsystem
//! ([`opensh_memtrack`]).

pub use opensh_memtrack::{Tag, scope, with_tag};

/// Logs the memory now, headed `label` (e.g. "after load"): private bytes always, GPU
/// memory when given (`(allocated, reserved)` bytes, `Renderer::gpu_memory`), the heap
/// table when the tracking allocator is installed.
pub fn log_report(label: &str, gpu: Option<(u64, u64)>) {
    let private = opensh_memtrack::private_bytes()
        .map_or_else(|| "unknown".to_string(), |b| format!("{:.1} MB", mb(b)));
    let gpu = gpu.map_or_else(String::new, |(a, r)| {
        format!(
            ", GPU {:.1} MB allocated ({:.1} MB reserved)",
            a as f64 / 1e6,
            r as f64 / 1e6
        )
    });
    if opensh_memtrack::installed() {
        tracing::info!(
            "memory {label}: private {private}{gpu}\n{}",
            opensh_memtrack::report()
        );
    } else {
        tracing::info!("memory {label}: private {private}{gpu}");
    }
}

fn mb(bytes: usize) -> f64 {
    opensh_memtrack::mb(bytes)
}

/// Logs a report every `interval` of wall time (window mode).
#[derive(Debug)]
pub struct Periodic {
    interval: std::time::Duration,
    next: std::time::Instant,
    started: std::time::Instant,
}

impl Periodic {
    /// Reports every `interval`, the first one `interval` from now.
    pub fn new(interval: std::time::Duration) -> Self {
        let now = std::time::Instant::now();
        Self {
            interval,
            next: now + interval,
            started: now,
        }
    }

    /// Logs a report when one is due (with `gpu` as in [`log_report`]); true if it did.
    pub fn tick(&mut self, gpu: impl FnOnce() -> Option<(u64, u64)>) -> bool {
        let now = std::time::Instant::now();
        let due = now >= self.next;
        if due {
            self.next = now + self.interval;
            log_report(
                &format!(
                    "after {:.0} s",
                    now.duration_since(self.started).as_secs_f64()
                ),
                gpu(),
            );
        }
        due
    }
}

/// Logs (at debug level) the largest GPU allocations by resource label
/// (`Renderer::gpu_allocations`); at trace level all of them.
pub fn log_gpu_allocations(list: Option<Vec<(String, u64, usize)>>) {
    if !tracing::enabled!(tracing::Level::DEBUG) {
        return;
    }
    let lines = if tracing::enabled!(tracing::Level::TRACE) {
        usize::MAX
    } else {
        GPU_LINES
    };
    for (name, bytes, count) in list.into_iter().flatten().take(lines) {
        tracing::debug!("GPU {:>8.1} MB in {count:>4} × {name}", bytes as f64 / 1e6);
    }
}

/// Logs (at trace level) every interface texture on the GPU: path, size and bytes with
/// all mip levels, largest first (`GameHud::texture_list`).
pub fn log_hud_textures(list: impl FnOnce() -> Vec<(String, u32, u32, usize)>) {
    if !tracing::enabled!(tracing::Level::TRACE) {
        return;
    }
    let mut list = list();
    list.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.0.cmp(&b.0)));
    for (path, w, h, bytes) in list {
        tracing::trace!("HUD {:>8.2} MB {w:>5}×{h:<5} {path}", bytes as f64 / 1e6);
    }
}

/// GPU allocation lines in a debug report.
const GPU_LINES: usize = 16;
