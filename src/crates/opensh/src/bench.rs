//! The load benchmark (`--bench`, `documentation/game/load-benchmark/README.md`): named time marks
//! from the start of the process and from the start of each load, a parsed list of steps
//! the window carries out (launch from the menus, play, save, back to the menu, load a
//! save), frame-time statistics and memory lines, all printed to stdout as
//! `bench-…` lines for `tools/load_bench.py`.
//!
//! Off (no `--bench`), a mark is one relaxed atomic load.

use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

static ON: AtomicBool = AtomicBool::new(false);
static START: OnceLock<Instant> = OnceLock::new();
/// When the current load started and the marks it has printed (each once a load).
static LOAD: Mutex<Option<(Instant, HashSet<&'static str>)>> = Mutex::new(None);

/// Turns the marks on; the process clock starts now (call first thing).
pub fn enable() {
    START.get_or_init(Instant::now);
    ON.store(true, Ordering::Relaxed);
    opensh_vfs::stats::enable_per_file();
}

/// The data access counters at the last [`io`] line.
static IO_LAST: Mutex<Option<opensh_vfs::stats::Stats>> = Mutex::new(None);

/// Prints `bench-io <label>: indexes=… index_ms=… reads=… read_mb=… reread_files=…
/// reread_mb=…` for the data access since the last such line (`opensh_vfs::stats`), and a
/// `bench-reread` line for each of the files read most often again.
pub fn io(label: &str) {
    if !enabled() {
        return;
    }
    let now = opensh_vfs::stats::now();
    let last = IO_LAST
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .replace(now)
        .unwrap_or_default();
    let repeats = opensh_vfs::stats::repeats();
    let again: u64 = repeats.iter().map(|(_, n, b)| u64::from(n - 1) * b).sum();
    // Reads on the simulation thread since the process started (`threads.md`, "Data on
    // the simulation thread"): 0 expected.
    let (sim_reads, _) = opensh_vfs::stats::watched_reads();
    println!(
        "bench-io {label}: indexes={} index_ms={:.1} reads={} read_mb={:.1} reread_files={} reread_mb={:.1} sim_reads={sim_reads}",
        now.indexes - last.indexes,
        (now.index_time - last.index_time).as_secs_f64() * 1e3,
        now.reads - last.reads,
        (now.read_bytes - last.read_bytes) as f64 / 1e6,
        repeats.len(),
        again as f64 / 1e6
    );
    for (path, n, bytes) in repeats.iter().take(REREAD_LINES) {
        println!(
            "bench-reread {label}: {n}x {:.2} MB {path}",
            *bytes as f64 / 1e6
        );
    }
}

/// Files listed per [`io`] line.
const REREAD_LINES: usize = 12;

/// True with `--bench`.
pub fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

fn since_start() -> f64 {
    START.get().map_or(0.0, |s| s.elapsed().as_secs_f64() * 1e3)
}

/// Prints `bench-mark <ms since start> <name>`.
pub fn mark(name: &str) {
    if enabled() {
        println!("bench-mark {:.1} {name}", since_start());
    }
}

/// Prints `bench-time <ms> <name>`: a measured duration.
pub fn time(name: &str, d: Duration) {
    if enabled() {
        println!("bench-time {:.1} {name}", d.as_secs_f64() * 1e3);
    }
}

/// Main-thread work over this long is printed by [`slow`].
pub const SLOW: Duration = Duration::from_millis(30);

/// Runs `f`; prints `bench-slow <ms> <name>` when it took longer than [`SLOW`] (main-thread
/// stalls of the loading screen and of play).
pub fn slow<R>(name: &str, f: impl FnOnce() -> R) -> R {
    if !enabled() {
        return f();
    }
    let t = Instant::now();
    let r = f();
    let d = t.elapsed();
    if d > SLOW {
        println!("bench-slow {:.1} {name}", d.as_secs_f64() * 1e3);
    }
    r
}

/// Checkpoints through a long function: [`Probe::at`] prints `bench-part <ms> <prefix>:
/// <name>` for the stretch since the last checkpoint when it took over 5 ms.
#[derive(Debug)]
pub struct Probe {
    prefix: &'static str,
    last: Option<Instant>,
}

impl Probe {
    pub fn new(prefix: &'static str) -> Self {
        Self {
            prefix,
            last: enabled().then(Instant::now),
        }
    }

    pub fn at(&mut self, name: &str) {
        if let Some(t) = self.last {
            let d = t.elapsed();
            if d > Duration::from_millis(5) {
                println!(
                    "bench-part {:.1} {}: {name}",
                    d.as_secs_f64() * 1e3,
                    self.prefix
                );
            }
            self.last = Some(Instant::now());
        }
    }
}

/// Runs `f`, printing its duration as [`time`] when on.
pub fn timed<R>(name: &str, f: impl FnOnce() -> R) -> R {
    if !enabled() {
        return f();
    }
    let t = Instant::now();
    let r = f();
    time(name, t.elapsed());
    r
}

/// A load begins: its marks count from now.
pub fn load_started() {
    if enabled() {
        *LOAD.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), HashSet::new()));
        mark("load start");
    }
}

/// Prints `bench-load <ms since the load began> <name>` the first time `name` is reached in
/// this load.
pub fn load_mark(name: &'static str) {
    if !enabled() {
        return;
    }
    let mut load = LOAD.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, seen)) = load.as_mut()
        && seen.insert(name)
    {
        println!("bench-load {:.1} {name}", t.elapsed().as_secs_f64() * 1e3);
        drop(load);
        // `OPENSH_BENCH_PHASES=1`: the heap and its peaks of each load phase (the peaks
        // then start again at every mark, so the load's whole peak is the phases' largest).
        if std::env::var_os("OPENSH_BENCH_PHASES").is_some() {
            memory_line(&format!("at {name}"), None);
        }
    }
}

/// Prints a `bench-mem <label>` line: private bytes, GPU memory (`(allocated,
/// reserved)`), the heap's total, its peak since the last such line, every subsystem
/// and every subsystem's own peak (MB; the heap only in a `memtrack` build). The peaks
/// start again from here.
pub fn memory(label: &str, gpu: Option<(u64, u64)>) {
    if !enabled() {
        return;
    }
    io(label);
    memory_line(label, gpu);
}

/// The `bench-mem` line of [`memory`] alone.
fn memory_line(label: &str, gpu: Option<(u64, u64)>) {
    let mb = |b: f64| b / 1e6;
    let mut line = format!("bench-mem {label}:");
    if let Some(p) = opensh_memtrack::private_bytes() {
        line += &format!(" private={:.1}", mb(p as f64));
    }
    if let Some((a, r)) = gpu {
        line += &format!(" gpu={:.1} gpu_reserved={:.1}", mb(a as f64), mb(r as f64));
    }
    if opensh_memtrack::installed() {
        let r = opensh_memtrack::report();
        line += &format!(
            " heap={:.1} heap_peak={:.1}",
            mb(r.total as f64),
            mb(r.peak as f64)
        );
        for (tag, bytes) in &r.by_tag {
            line += &format!(" {}={:.1}", tag.name().replace(' ', "_"), mb(*bytes as f64));
        }
        // Each subsystem's own peak since the last line (`peak_<tag>`, its own moment).
        for (tag, bytes) in &r.peak_by_tag {
            line += &format!(
                " peak_{}={:.1}",
                tag.name().replace(' ', "_"),
                mb(*bytes as f64)
            );
        }
        opensh_memtrack::reset_peak();
    }
    println!("{line}");
}

/// One step of a benchmark script.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Until the window shows the menu or a playable game (the start, a load).
    Wait,
    /// From the main menu: run this menu script (`crate::menu::parse_script`) and load what
    /// it launches.
    Launch(String),
    /// Draw this many game frames, then print their frame times.
    Play(u32),
    /// Draw this many menu frames.
    Idle(u32),
    /// Save the game under this name (time and size).
    Save(String),
    /// Leave the game for the main menu (Exit To Menu).
    Menu,
    /// Load the save of this name.
    Load(String),
    /// A memory line now.
    Memory,
    /// End the run.
    Exit,
}

/// Parses `--bench`: steps separated by `|` (`wait`, `launch:<menu script>`, `play:<n>`,
/// `idle:<n>`, `save:<name>`, `menu`, `load:<name>`, `mem`, `exit`). `wait` is implied
/// first; `exit` last.
pub fn parse(s: &str) -> Result<VecDeque<Step>> {
    let mut steps = VecDeque::from([Step::Wait]);
    for part in s.split('|').map(str::trim).filter(|p| !p.is_empty()) {
        let (verb, rest) = part.split_once(':').unwrap_or((part, ""));
        let rest = rest.trim();
        let count = || -> Result<u32> {
            rest.parse()
                .with_context(|| format!("--bench: `{part}` needs a number"))
        };
        steps.push_back(match verb.trim() {
            "wait" => Step::Wait,
            "launch" => {
                crate::menu::parse_script(rest)?;
                Step::Launch(rest.to_string())
            }
            "play" => Step::Play(count()?),
            "idle" => Step::Idle(count()?),
            "save" if !rest.is_empty() => Step::Save(rest.to_string()),
            "load" if !rest.is_empty() => Step::Load(rest.to_string()),
            "menu" => Step::Menu,
            "mem" => Step::Memory,
            "exit" => Step::Exit,
            _ => bail!("--bench: unknown step `{part}`"),
        });
    }
    if steps.back() != Some(&Step::Exit) {
        steps.push_back(Step::Exit);
    }
    Ok(steps)
}

/// Frame times of a `play` step (ms).
#[derive(Debug, Default, Clone)]
pub struct Frames(Vec<f64>);

impl Frames {
    pub fn push(&mut self, d: Duration) {
        self.0.push(d.as_secs_f64() * 1e3);
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `frames=<n> mean=… p50=… p95=… p99=… max=… over33=<n> over100=<n>` (ms).
    pub fn summary(&self) -> String {
        if self.0.is_empty() {
            return "frames=0".into();
        }
        let mut v = self.0.clone();
        v.sort_by(f64::total_cmp);
        let at = |q: f64| v[((v.len() - 1) as f64 * q).round() as usize];
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        format!(
            "frames={} mean={mean:.2} p50={:.2} p95={:.2} p99={:.2} max={:.2} over33={} over100={}",
            v.len(),
            at(0.5),
            at(0.95),
            at(0.99),
            at(1.0),
            v.iter().filter(|&&x| x > 33.3).count(),
            v.iter().filter(|&&x| x > 100.0).count(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_steps_with_wait_first_and_exit_last() {
        let s =
            parse("launch:click:4; click:1941 | play:30 | save:b | menu | load:b | mem").unwrap();
        assert_eq!(
            Vec::from(s),
            vec![
                Step::Wait,
                Step::Launch("click:4; click:1941".into()),
                Step::Play(30),
                Step::Save("b".into()),
                Step::Menu,
                Step::Load("b".into()),
                Step::Memory,
                Step::Exit,
            ]
        );
        assert!(parse("play:x").is_err());
        assert!(parse("dance").is_err());
    }

    #[test]
    fn frame_summary_counts_hitches() {
        let mut f = Frames::default();
        for ms in [10, 10, 10, 50, 120] {
            f.push(Duration::from_millis(ms));
        }
        let s = f.summary();
        assert!(s.starts_with("frames=5 mean=40.00 p50=10.00"), "{s}");
        assert!(s.ends_with("max=120.00 over33=2 over100=1"), "{s}");
    }
}
