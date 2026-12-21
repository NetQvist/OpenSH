//! Crash and freeze reports of a windowed run (`documentation/game/diagnostics.md`, "Crash
//! and freeze reports").
//!
//! - [`install`] sets the panic hook: a panic on any thread writes a crash report (the
//!   build, the data profile, the fidelity, the thread, the panic's message and place, the
//!   last log lines, a backtrace) into the [`REPORTS_FOLDER`] next to the settings file,
//!   then the default hook prints the panic as before.
//! - [`RingLayer`] keeps the last [`LOG_LINES`] log lines for the reports.
//! - [`frame_begun`] is the game frame's heartbeat; [`start_watchdog`] runs a thread that
//!   writes a freeze report when one frame has run for [`FREEZE_AFTER`] without completing
//!   ([`Watch`]). Time without frames (the menus waiting for input, a minimized window) is
//!   no freeze.
//! - [`set_emergency_save`] holds what writes the emergency patrol save of the running game
//!   (`crate::saves::emergency_save`; cleared when the game ends); both reports try it,
//!   unless the simulation thread is the one that failed, and so does a lost graphics
//!   device ([`emergency_save_now`]).
//!
//! Reports go only to the user's settings folder, never into the data or a game install.

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use tracing::field::{Field, Visit};

/// Log lines kept for the reports (*ours*).
pub const LOG_LINES: usize = 200;
/// Longest log line kept, in characters (*ours*).
pub const LINE_CHARS: usize = 400;
/// How long one game frame may run before the watchdog writes a freeze report (*ours*:
/// well past the longest frame of a load's first view).
pub const FREEZE_AFTER: Duration = Duration::from_secs(15);
/// How often the watchdog looks at the heartbeat.
const WATCH_POLL: Duration = Duration::from_secs(1);
/// The folder of reports, next to the settings file.
pub const REPORTS_FOLDER: &str = "crash";
/// The simulation thread's name (`crate::sim_thread`): it cannot capture its own save.
const SIM_THREAD: &str = "simulation";

/// The folder of reports for the settings file `config` (`None`: no settings folder).
pub fn reports_dir(config: Option<&Path>) -> Option<PathBuf> {
    let settings = crate::config::path(config)?;
    let dir = settings.parent().filter(|d| !d.as_os_str().is_empty())?;
    Some(dir.join(REPORTS_FOLDER))
}

/// The last log lines, oldest first, at most [`LOG_LINES`].
#[derive(Debug)]
pub struct LogRing {
    lines: Mutex<VecDeque<String>>,
}

impl Default for LogRing {
    fn default() -> Self {
        Self::new()
    }
}

impl LogRing {
    /// An empty ring.
    pub const fn new() -> LogRing {
        LogRing {
            lines: Mutex::new(VecDeque::new()),
        }
    }

    /// Adds a line (cut at [`LINE_CHARS`]); the oldest goes past [`LOG_LINES`].
    pub fn push(&self, mut line: String) {
        if let Some((cut, _)) = line.char_indices().nth(LINE_CHARS) {
            line.truncate(cut);
            line.push_str(" ...");
        }
        let mut lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        if lines.len() >= LOG_LINES {
            lines.pop_front();
        }
        lines.push_back(line);
    }

    /// The lines kept, oldest first (none while another thread writes one: a report never
    /// waits on the log).
    pub fn lines(&self) -> Vec<String> {
        match self.lines.try_lock() {
            Ok(l) => l.iter().cloned().collect(),
            Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner().iter().cloned().collect(),
            Err(std::sync::TryLockError::WouldBlock) => Vec::new(),
        }
    }
}

/// The run's log ring ([`RingLayer::new`]).
static RING: LogRing = LogRing::new();

/// A log layer that keeps every event it sees in a [`LogRing`] as one line
/// (`LEVEL target: message key=value ...`).
#[derive(Debug, Clone, Copy)]
pub struct RingLayer {
    ring: &'static LogRing,
}

impl Default for RingLayer {
    fn default() -> Self {
        Self::new()
    }
}

impl RingLayer {
    /// The layer of the run's ring (the one the reports read).
    pub fn new() -> RingLayer {
        RingLayer { ring: &RING }
    }

    /// A layer writing into `ring`.
    pub fn to(ring: &'static LogRing) -> RingLayer {
        RingLayer { ring }
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for RingLayer {
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _ctx: tracing_subscriber::layer::Context<'_, S>,
    ) {
        let meta = event.metadata();
        let mut line = format!("{} {}: ", meta.level(), meta.target());
        event.record(&mut LineVisitor(&mut line));
        self.ring.push(line);
    }
}

/// Writes an event's fields into its line: the message first as it is, the others as
/// ` key=value`.
struct LineVisitor<'a>(&'a mut String);

impl Visit for LineVisitor<'_> {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.0.push_str(value);
        } else {
            let _ = write!(self.0, " {}={value}", field.name());
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            let _ = write!(self.0, "{value:?}");
        } else {
            let _ = write!(self.0, " {}={value:?}", field.name());
        }
    }
}

/// What the reports say about the run besides the failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunContext {
    /// The data profile and its mod layers.
    pub profile: String,
    /// The fidelity setting of the running game (`opensh_sim::fidelity::Fidelity::describe`).
    pub fidelity: String,
}

static CONTEXT: Mutex<RunContext> = Mutex::new(RunContext {
    profile: String::new(),
    fidelity: String::new(),
});

/// Sets the data profile the reports name.
pub fn set_profile(profile: &str) {
    CONTEXT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .profile = profile.to_string();
}

/// Sets the fidelity the reports name (the running game's).
pub fn set_fidelity(fidelity: &str) {
    CONTEXT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .fidelity = fidelity.to_string();
}

/// The context now (never waits: while another thread sets it, "not known").
fn context() -> RunContext {
    let unknown = |s: &str| {
        if s.is_empty() {
            "not known".to_string()
        } else {
            s.to_string()
        }
    };
    match CONTEXT.try_lock() {
        Ok(c) => RunContext {
            profile: unknown(&c.profile),
            fidelity: unknown(&c.fidelity),
        },
        Err(_) => RunContext {
            profile: unknown(""),
            fidelity: unknown(""),
        },
    }
}

/// What writes the emergency patrol save: its path, or why there is none.
pub type EmergencySave = Box<dyn Fn() -> Result<PathBuf, String> + Send>;

static SAVER: Mutex<Option<EmergencySave>> = Mutex::new(None);

/// Sets what writes the emergency save of the running game (`None`: no game to save).
pub fn set_emergency_save(saver: Option<EmergencySave>) {
    *SAVER.lock().unwrap_or_else(PoisonError::into_inner) = saver;
}

/// The emergency save for a report from `thread`: `None` without a game to save.
fn emergency(thread: &str) -> Option<Result<PathBuf, String>> {
    if thread == SIM_THREAD {
        return Some(Err("the simulation thread is the one that failed".into()));
    }
    let saver = match SAVER.try_lock() {
        Ok(s) => s,
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => {
            return Some(Err("another report is saving".into()));
        }
    };
    saver.as_ref().map(|save| save())
}

/// Writes the emergency patrol save of the running game now, outside a report (a lost
/// graphics device: the simulation thread is unharmed): its path, or why it failed; `None`
/// without a game to save.
pub fn emergency_save_now() -> Option<Result<PathBuf, String>> {
    emergency(std::thread::current().name().unwrap_or("unnamed"))
}

/// Which report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportKind {
    /// A panic.
    Crash,
    /// A game frame that did not complete.
    Freeze,
}

impl ReportKind {
    /// The report's name, also its file's prefix.
    pub fn name(self) -> &'static str {
        match self {
            ReportKind::Crash => "crash",
            ReportKind::Freeze => "freeze",
        }
    }
}

/// One report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// Crash or freeze.
    pub kind: ReportKind,
    /// The thread that failed (a freeze: the one running the frames).
    pub thread: String,
    /// The panic's message, or what froze.
    pub what: String,
    /// Where the panic was raised (`file:line:column`).
    pub place: Option<String>,
    /// The emergency save: its file, or why it failed (`None`: no game to save).
    pub emergency: Option<Result<PathBuf, String>>,
    /// The backtrace, when captured.
    pub backtrace: Option<String>,
}

impl Report {
    /// The report's text with the run's `context` and the last log `lines`.
    pub fn text(&self, context: &RunContext, lines: &[String]) -> String {
        let mut t = String::new();
        let _ = writeln!(t, "OpenSH {} report", self.kind.name());
        let _ = writeln!(
            t,
            "build: {} ({}, {}-{})",
            opensh_save::BUILD,
            if cfg!(debug_assertions) {
                "debug"
            } else {
                "release"
            },
            std::env::consts::ARCH,
            std::env::consts::OS
        );
        let _ = writeln!(t, "written: {}", opensh_save::utc_now());
        let _ = writeln!(t, "data profile: {}", context.profile);
        let _ = writeln!(t, "fidelity: {}", context.fidelity);
        let _ = writeln!(t, "thread: {}", self.thread);
        let what = match self.kind {
            ReportKind::Crash => "panic",
            ReportKind::Freeze => "freeze",
        };
        let _ = writeln!(t, "{what}: {}", self.what);
        if let Some(p) = &self.place {
            let _ = writeln!(t, "at: {p}");
        }
        let save = match &self.emergency {
            None => "none (no game to save)".to_string(),
            Some(Ok(p)) => p.display().to_string(),
            Some(Err(why)) => format!("not written: {why}"),
        };
        let _ = writeln!(t, "emergency save: {save}");
        let _ = writeln!(t, "last log lines ({}):", lines.len());
        for l in lines {
            let _ = writeln!(t, "  {l}");
        }
        if let Some(b) = &self.backtrace {
            let _ = writeln!(t, "backtrace:");
            for l in b.lines() {
                let _ = writeln!(t, "  {l}");
            }
        }
        t
    }
}

/// The message of a panic's payload.
pub fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "a panic without a message".to_string()
    }
}

/// Writes `text` as a report of `kind` in `dir` (`<kind>-<UTC time>.txt`, made free).
pub fn write_report(dir: &Path, kind: ReportKind, text: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let stamp = opensh_save::utc_now().replace(':', "-");
    let path = (1..)
        .map(|n| match n {
            1 => dir.join(format!("{}-{stamp}.txt", kind.name())),
            n => dir.join(format!("{}-{stamp}-{n}.txt", kind.name())),
        })
        .find(|p| !p.exists())
        .unwrap_or_else(|| dir.join(format!("{}.txt", kind.name())));
    std::fs::write(&path, text)?;
    Ok(path)
}

/// The reports' folder ([`install`]; `None` inside: no settings folder).
static REPORTS: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Writes `report` into the reports' folder, else prints it.
fn deliver(report: &Report) {
    let text = report.text(&context(), &RING.lines());
    let kind = report.kind.name();
    match REPORTS.get().and_then(Option::as_deref) {
        Some(dir) => match write_report(dir, report.kind, &text) {
            Ok(path) => eprintln!("OpenSH: {kind} report written to {}", path.display()),
            Err(e) => eprintln!("OpenSH: the {kind} report could not be written ({e}):\n{text}"),
        },
        None => eprintln!("{text}"),
    }
}

/// Sets the panic hook: every panic writes a crash report into `reports` (the folder of
/// [`reports_dir`]; `None`: printed to the error output), after an emergency save when a
/// game runs, then the default hook prints the panic as before.
pub fn install(reports: Option<PathBuf>) {
    let _ = REPORTS.set(reports);
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed").to_string();
        let report = Report {
            kind: ReportKind::Crash,
            what: panic_message(info.payload()),
            place: info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())),
            emergency: emergency(&name),
            thread: name,
            backtrace: Some(std::backtrace::Backtrace::force_capture().to_string()),
        };
        deliver(&report);
        previous(info);
    }));
}

/// When the run started (the heartbeat's clock).
fn start() -> Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    *START.get_or_init(Instant::now)
}

/// Milliseconds since [`start`].
fn now_ms() -> u64 {
    u64::try_from(start().elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// The running game frame's start ([`now_ms`] + 1; 0: no frame running).
static BUSY_SINCE: AtomicU64 = AtomicU64::new(0);

/// A game frame runs until this is dropped ([`frame_begun`]).
#[derive(Debug)]
#[must_use = "the frame ends when the beat is dropped"]
pub struct FrameBeat(());

impl Drop for FrameBeat {
    fn drop(&mut self) {
        BUSY_SINCE.store(0, Ordering::Release);
    }
}

/// A game frame begins: the watchdog's heartbeat, until the returned beat is dropped.
pub fn frame_begun() -> FrameBeat {
    BUSY_SINCE.store(now_ms().saturating_add(1), Ordering::Release);
    FrameBeat(())
}

/// The watchdog's rule: a frame running for the freeze time is reported once.
#[derive(Debug, Clone)]
pub struct Watch {
    freeze_ms: u64,
    /// The start of the frame last reported.
    reported: Option<u64>,
}

impl Watch {
    /// A watch reporting frames that run for `freeze`.
    pub fn new(freeze: Duration) -> Watch {
        Watch {
            freeze_ms: u64::try_from(freeze.as_millis()).unwrap_or(u64::MAX),
            reported: None,
        }
    }

    /// Looks at the heartbeat at `now` (ms): `busy_since` is the running frame's start
    /// (`None`: no frame running). True once for a frame that has run for the freeze time.
    pub fn check(&mut self, busy_since: Option<u64>, now: u64) -> bool {
        let Some(start) = busy_since else {
            self.reported = None;
            return false;
        };
        if self.reported == Some(start) || now.saturating_sub(start) < self.freeze_ms {
            return false;
        }
        self.reported = Some(start);
        true
    }
}

/// Starts the frame watchdog: a freeze report (and an emergency save) when a game frame has
/// run for `freeze` ([`Watch`]).
pub fn start_watchdog(freeze: Duration) -> std::io::Result<()> {
    start();
    std::thread::Builder::new()
        .name("frame watchdog".into())
        .spawn(move || {
            let mut watch = Watch::new(freeze);
            loop {
                std::thread::sleep(WATCH_POLL);
                let raw = BUSY_SINCE.load(Ordering::Acquire);
                let busy = raw.checked_sub(1);
                if watch.check(busy, now_ms()) {
                    let report = Report {
                        kind: ReportKind::Freeze,
                        thread: "main (the game's frames)".into(),
                        what: format!("a game frame has not completed for {} s", freeze.as_secs()),
                        place: None,
                        emergency: emergency("frame watchdog"),
                        backtrace: None,
                    };
                    deliver(&report);
                }
            }
        })
        .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The crash report of a synthetic panic: build, data profile, fidelity, thread, the
    /// panic's message and place, the emergency save and the last log lines.
    #[test]
    fn a_synthetic_panic_gives_the_report_text() {
        let payload = std::panic::catch_unwind(|| panic!("synthetic failure {}", 7))
            .expect_err("it panicked");
        let here = std::panic::Location::caller();
        let report = Report {
            kind: ReportKind::Crash,
            thread: "main".into(),
            what: panic_message(payload.as_ref()),
            place: Some(format!("{}:{}:{}", here.file(), here.line(), here.column())),
            emergency: Some(Ok(PathBuf::from("saves").join("emergency.patrol"))),
            backtrace: Some("frame one\nframe two".into()),
        };
        let context = RunContext {
            profile: "oae".into(),
            fidelity: "Faithful, escorts Faithful".into(),
        };
        let lines = vec![
            "INFO opensh: loading".to_string(),
            "WARN opensh::saves: odd".to_string(),
        ];
        let text = report.text(&context, &lines);
        let mut it = text.lines();
        assert_eq!(it.next(), Some("OpenSH crash report"));
        assert!(
            it.next()
                .is_some_and(|l| l.starts_with(&format!("build: {}", opensh_save::BUILD)))
        );
        assert!(it.next().is_some_and(|l| l.starts_with("written: ")));
        let rest: Vec<&str> = it.collect();
        let expected_place = format!("at: {}", report.place.as_deref().unwrap());
        let emergency = format!(
            "emergency save: {}",
            PathBuf::from("saves").join("emergency.patrol").display()
        );
        for line in [
            "data profile: oae",
            "fidelity: Faithful, escorts Faithful",
            "thread: main",
            "panic: synthetic failure 7",
            expected_place.as_str(),
            emergency.as_str(),
            "last log lines (2):",
            "  INFO opensh: loading",
            "  WARN opensh::saves: odd",
            "backtrace:",
            "  frame two",
        ] {
            assert!(rest.contains(&line), "{line:?} in\n{text}");
        }
        // A freeze with no game running.
        let freeze = Report {
            kind: ReportKind::Freeze,
            thread: "main".into(),
            what: "stuck".into(),
            place: None,
            emergency: None,
            backtrace: None,
        };
        let text = freeze.text(&context, &[]);
        assert!(text.starts_with("OpenSH freeze report\n"));
        assert!(text.contains("freeze: stuck\n"));
        assert!(text.contains("emergency save: none (no game to save)\n"));
        assert!(!text.contains("at: "));
        assert!(panic_message(&5_u32).contains("without a message"));
    }

    #[test]
    fn the_ring_keeps_the_last_lines_from_the_log() {
        static TEST_RING: LogRing = LogRing::new();
        use tracing_subscriber::prelude::*;
        let subscriber = tracing_subscriber::registry().with(RingLayer::to(&TEST_RING));
        tracing::subscriber::with_default(subscriber, || {
            tracing::warn!(unit = 3, "hello {}", "there");
            for i in 0..LOG_LINES {
                tracing::info!("line {i}");
            }
            tracing::error!("{}", "x".repeat(LINE_CHARS * 2));
        });
        let lines = TEST_RING.lines();
        assert_eq!(lines.len(), LOG_LINES);
        assert!(lines[0].ends_with("line 1"), "{}", lines[0]);
        assert!(lines[0].starts_with("INFO opensh::crash::tests: "));
        let last = lines.last().unwrap();
        assert!(last.starts_with("ERROR ") && last.ends_with(" ..."));
        assert!(last.chars().count() <= LINE_CHARS + 4);
        // A line's form: level, target, the message, then the fields.
        static FORM_RING: LogRing = LogRing::new();
        let subscriber = tracing_subscriber::registry().with(RingLayer::to(&FORM_RING));
        tracing::subscriber::with_default(subscriber, || {
            tracing::warn!(unit = 3, "hello {}", "there");
        });
        assert_eq!(
            FORM_RING.lines(),
            vec!["WARN opensh::crash::tests: hello there unit=3".to_string()]
        );
    }

    #[test]
    fn the_watch_reports_a_frame_that_runs_too_long_once() {
        let mut w = Watch::new(Duration::from_secs(15));
        assert!(
            !w.check(None, 100_000),
            "no frame running: idle, not frozen"
        );
        assert!(!w.check(Some(1_000), 15_999));
        assert!(w.check(Some(1_000), 16_000), "15 s in one frame");
        assert!(!w.check(Some(1_000), 60_000), "reported once");
        assert!(!w.check(None, 60_100));
        assert!(!w.check(Some(60_200), 61_000), "a new frame");
        assert!(w.check(Some(60_200), 75_200));
    }

    #[test]
    fn reports_are_written_under_free_names() {
        let dir = std::env::temp_dir().join(format!("opensh_crash_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = write_report(&dir, ReportKind::Crash, "one").unwrap();
        let b = write_report(&dir, ReportKind::Crash, "two").unwrap();
        let c = write_report(&dir, ReportKind::Freeze, "three").unwrap();
        assert_ne!(a, b);
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "one");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "two");
        let name = |p: &Path| p.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name(&a).starts_with("crash-") && name(&a).ends_with(".txt"));
        assert!(name(&c).starts_with("freeze-"));
        assert!(!name(&a).contains(':'), "a file name on every system");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The emergency save through the simulation thread's capture: written and loadable
    /// while the thread runs, refused with a reason once it has stopped.
    #[test]
    fn the_emergency_save_goes_through_the_simulation_thread() {
        use crate::sim_thread::SimThread;
        let dir =
            std::env::temp_dir().join(format!("opensh_emergency_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let profile = opensh_save::SaveProfile::new("stock");
        let source = crate::saves::Source::Builtin("slice".into());
        let sim = SimThread::spawn(opensh_sim::SimState::new(1), 1, true, None).unwrap();
        let control = sim.control();
        let wait = Duration::from_secs(5);
        let path = crate::saves::emergency_save(&control, &source, &profile, &dir, wait).unwrap();
        assert!(path.ends_with("emergency.patrol"));
        let text = std::fs::read_to_string(&path).unwrap();
        let file = crate::saves::parse(&text, &profile).unwrap();
        assert_eq!(file.source, source);
        assert!(file.doc.get(opensh_sim::save::SIM_SECTION).is_some());
        drop(sim);
        let e = crate::saves::emergency_save(&control, &source, &profile, &dir, wait).unwrap_err();
        assert!(e.contains("stopped"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
