//! The debug mode's hot reload of the data (`documentation/game/debug.md`, "Hot reload of
//! the data"): while the game is paused in debug mode a worker walks the data roots every
//! [`POLL_INTERVAL`] (`opensh_vfs::Vfs::rescan`, file sizes and write times); the debug
//! panel's `R` asks for a walk at once. The changed files are grouped by table
//! ([`table_of`]): the simulation's tables are read again on the simulation thread's side
//! and applied at a tick boundary (`opensh_sim::data::DataReload`,
//! `opensh_sim::debug::DebugCommand::DataChanged`, [`SimReload`]); the game's own (the menu
//! and HUD layouts, the effect definitions) by the window; every other file is reported as
//! needing a restart. Each applied change is printed and logged.
//!
//! Refused while a replay is recorded or played back and in multiplayer ([`refusal`]):
//! there the data's fingerprint must stay the recording's and the session's.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use opensh_fxdata::data_effects::DataEffectSet;
use opensh_sim::data::SimTable;
use opensh_sim::tuning::Tuning;
use opensh_vfs::{Vfs, normalise};

/// How often the paused game's data roots are walked for changed files (*ours*).
pub const POLL_INTERVAL: Duration = Duration::from_secs(2);

/// Why a hot reload is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The game does not run in debug mode.
    NoDebug,
    /// A replay is recorded or played back: its data fingerprint must not change.
    Replay,
    /// A multiplayer battle: every player's data must stay the same.
    Multiplayer,
}

impl Refusal {
    /// The refusal's text for the console and the log.
    pub fn text(self) -> &'static str {
        match self {
            Self::NoDebug => "only in debug mode",
            Self::Replay => "not while a replay is recorded or played back",
            Self::Multiplayer => "not in multiplayer",
        }
    }
}

/// Whether the data may be reloaded: `debug` the debug switch, `replay` a replay is
/// recorded or played back, `net` a multiplayer battle (`None`: it may).
pub fn refusal(debug: bool, replay: bool, net: bool) -> Option<Refusal> {
    if !debug {
        Some(Refusal::NoDebug)
    } else if replay {
        Some(Refusal::Replay)
    } else if net {
        Some(Refusal::Multiplayer)
    } else {
        None
    }
}

/// The table a changed data file belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Table {
    /// One of the simulation's tables (`opensh_sim::data::sim_table`).
    Sim(SimTable),
    /// The interface's layouts and texts (`data/Menu/*.ini`, `*.txt`): the menus and the
    /// HUD pages.
    UiLayouts,
    /// The effect definitions (the particle and material libraries).
    Effects,
    /// Anything else (models, textures, missions, campaign layers): needs a restart.
    Restart,
}

impl Table {
    /// The table's name in the report.
    pub fn name(self) -> &'static str {
        match self {
            Self::Sim(t) => t.name(),
            Self::UiLayouts => "interface layouts",
            Self::Effects => "effects",
            Self::Restart => "needs a restart",
        }
    }
}

/// The folder of the interface's layouts and texts (normalised).
const MENU_DIR: &str = "data/menu/";

/// The table of a changed data file (virtual path, any case).
pub fn table_of(path: &str) -> Table {
    if let Some(t) = opensh_sim::data::sim_table(path) {
        return Table::Sim(t);
    }
    let key = normalise(path);
    let effects = [
        opensh_assets::particle_gen::PARTICLE_LIBRARY,
        opensh_assets::particle_gen::MATERIAL_LIBRARY,
    ];
    if effects.iter().any(|e| normalise(e) == key) {
        return Table::Effects;
    }
    if key
        .strip_prefix(MENU_DIR)
        .is_some_and(|name| !name.contains('/'))
        && matches!(opensh_vfs::extension_of(&key).as_str(), "ini" | "txt")
    {
        return Table::UiLayouts;
    }
    Table::Restart
}

/// `changed` grouped by table ([`table_of`]), tables in order, paths as given.
pub fn group(changed: &[String]) -> Vec<(Table, Vec<String>)> {
    let mut groups: Vec<(Table, Vec<String>)> = Vec::new();
    for p in changed {
        let t = table_of(p);
        match groups.iter_mut().find(|(g, _)| *g == t) {
            Some((_, paths)) => paths.push(p.clone()),
            None => groups.push((t, vec![p.clone()])),
        }
    }
    groups.sort_by_key(|(t, _)| *t);
    groups
}

/// What the simulation thread reads and applies (`crate::sim_thread::SimControl::DataChanged`):
/// the rescanned data, the changed files and the tuning when it changed.
#[derive(Debug, Clone)]
pub struct SimReload {
    /// The data after the rescan.
    pub vfs: Vfs,
    /// The changed files (virtual paths).
    pub changed: Vec<String>,
    /// The tuning the profile derives from the changed data, when it differs from the
    /// running game's.
    pub tuning: Option<Tuning>,
}

/// The effects read again: ready for the renderer, or why not.
#[derive(Debug)]
pub enum EffectsReload {
    /// The same effects in the same order with changed definitions.
    Ready(Box<DataEffectSet>),
    /// The effect list changed: the running game holds their ids; needs a restart.
    Moved,
}

/// One walk of the data roots by the worker.
#[derive(Debug)]
pub struct Rescanned {
    /// The data after the walk.
    pub vfs: Vfs,
    /// The changed files (virtual paths; empty: none).
    pub changed: Vec<String>,
    /// The tuning the profile derives from the data now (only when files changed).
    pub tuning: Option<Tuning>,
    /// The effects, when an effect file changed.
    pub effects: Option<EffectsReload>,
    /// The walk was asked for (the panel's key), not the paused game's poll.
    pub asked: bool,
}

/// What the effects' ids hang on: their names in order and the roles, launchers and other
/// links the running game took at its start. Equal: the new definitions fit those ids.
fn effects_layout(set: &DataEffectSet) -> String {
    let names: Vec<&str> = set.effects.iter().map(|(n, _)| n.as_str()).collect();
    format!(
        "{names:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
        set.roles,
        set.slick,
        set.ship_fire,
        set.zone_effects,
        set.launchers,
        set.burning_oil,
        set.library_ids
    )
}

/// The worker's side: the data, the profile for the tuning, the effects' layout.
struct Worker {
    vfs: Vfs,
    profile: opensh_app::profile::ProfileId,
    settings_file: Option<PathBuf>,
    /// The effects' layout as the game started with them ([`effects_layout`]).
    effects: Option<String>,
}

impl Worker {
    fn walk(&mut self, asked: bool) -> Rescanned {
        let changed = self.vfs.rescan().unwrap_or_else(|e| {
            tracing::warn!("hot reload: walking the data roots: {e}");
            Vec::new()
        });
        let mut out = Rescanned {
            vfs: self.vfs.clone(),
            changed,
            tuning: None,
            effects: None,
            asked,
        };
        if out.changed.is_empty() {
            return out;
        }
        out.tuning = Some(crate::session::data_tuning(
            &self.vfs,
            self.profile,
            self.settings_file.as_deref(),
        ));
        if out.changed.iter().any(|p| table_of(p) == Table::Effects) {
            let set = DataEffectSet::load(&self.vfs, &mut opensh_assets::AssetCache::new());
            let same = self
                .effects
                .as_ref()
                .is_some_and(|l| *l == effects_layout(&set));
            out.effects = Some(if same {
                EffectsReload::Ready(Box::new(set))
            } else {
                EffectsReload::Moved
            });
        }
        out
    }
}

/// The watcher of the window: a worker thread that walks the data roots when asked (every
/// [`POLL_INTERVAL`] while watching, or at once), and the walks' results.
#[derive(Debug, Default)]
pub struct Watcher {
    /// The worker: walks asked for (true: by the panel's key), walks done.
    worker: Option<(Sender<bool>, Receiver<Rescanned>)>,
    /// A walk is under way.
    busy: bool,
    /// When the next poll falls due while watching.
    next_poll: Option<Instant>,
    /// The menus are to be built again from changed layouts once they are not shown.
    pub menus_stale: bool,
}

impl Watcher {
    /// One frame: asks the worker for a walk when `asked` (the panel's key) or, while
    /// `watching` (the game paused), every [`POLL_INTERVAL`]; returns a finished walk. The
    /// worker starts at the first walk with a copy of `vfs` (reading the effects as they
    /// are then). `profile` and `settings_file` give the tuning.
    pub fn poll(
        &mut self,
        vfs: &Vfs,
        now: Instant,
        watching: bool,
        asked: bool,
        profile: opensh_app::profile::ProfileId,
        settings_file: Option<&std::path::Path>,
    ) -> Option<Rescanned> {
        let mut done = None;
        if let Some((_, results)) = &self.worker {
            match results.try_recv() {
                Ok(r) => {
                    self.busy = false;
                    done = Some(r);
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.busy = false;
                }
            }
        }
        if !watching {
            self.next_poll = None;
        }
        let due = watching && self.next_poll.is_none_or(|t| now >= t);
        if (asked || due) && !self.busy {
            if self.worker.is_none() {
                self.worker = spawn_worker(vfs, profile, settings_file);
            }
            if let Some((jobs, _)) = &self.worker
                && jobs.send(asked).is_ok()
            {
                self.busy = true;
                self.next_poll = Some(now + POLL_INTERVAL);
            }
        }
        done
    }

    /// Stops the worker (the game ended); a walk under way is dropped.
    pub fn stop(&mut self) {
        let menus_stale = self.menus_stale;
        *self = Self {
            menus_stale,
            ..Self::default()
        };
    }
}

/// Starts the worker with a copy of `vfs`; `None` (logged) if the thread does not start.
fn spawn_worker(
    vfs: &Vfs,
    profile: opensh_app::profile::ProfileId,
    settings_file: Option<&std::path::Path>,
) -> Option<(Sender<bool>, Receiver<Rescanned>)> {
    let (jobs, asks) = mpsc::channel::<bool>();
    let (done, results) = mpsc::channel();
    let mut worker = Worker {
        vfs: vfs.clone(),
        profile,
        settings_file: settings_file.map(PathBuf::from),
        effects: None,
    };
    let spawned = std::thread::Builder::new()
        .name("hot reload".into())
        .spawn(move || {
            let set = DataEffectSet::load(&worker.vfs, &mut opensh_assets::AssetCache::new());
            worker.effects = Some(effects_layout(&set));
            drop(set);
            for asked in asks {
                if done.send(worker.walk(asked)).is_err() {
                    break;
                }
            }
        });
    match spawned {
        Ok(_) => Some((jobs, results)),
        Err(e) => {
            tracing::warn!("hot reload: the watcher did not start: {e}");
            None
        }
    }
}

/// Prints and logs one line of the hot reload's report.
pub fn report(line: &str) {
    println!("hot reload: {line}");
    tracing::info!("hot reload: {line}");
}

/// The report's lines of the game's side of a walk's `groups` ([`group`]): the interface
/// layouts and effects as the window applies them (`ui`, `effects`: applied, or the reason
/// they are not), the files that need a restart. The simulation's tables report on the
/// simulation thread (`opensh_sim::data::DataReload::report`). With `tuning` changed, the
/// configuration files of `data/Cfg` count as its source, not as needing a restart.
pub fn game_report(
    groups: &[(Table, Vec<String>)],
    ui: &str,
    effects: &str,
    tuning: bool,
) -> Vec<String> {
    let mut lines = Vec::new();
    for (t, paths) in groups {
        let list = |paths: &[&String]| {
            paths
                .iter()
                .map(|p| p.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let all: Vec<&String> = paths.iter().collect();
        match t {
            Table::UiLayouts => lines.push(format!("{}: {} -> {ui}", t.name(), list(&all))),
            Table::Effects => lines.push(format!("{}: {} -> {effects}", t.name(), list(&all))),
            Table::Restart => {
                let (cfg, rest): (Vec<&String>, Vec<&String>) = all
                    .into_iter()
                    .partition(|p| tuning && normalise(p).starts_with("data/cfg/"));
                if !cfg.is_empty() {
                    lines.push(format!(
                        "{}: {} -> the values the profile derives from the data",
                        SimTable::Tuning.name(),
                        list(&cfg)
                    ));
                }
                if !rest.is_empty() {
                    lines.push(format!("{}: {}", t.name(), list(&rest)));
                }
            }
            Table::Sim(_) => {}
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reload_is_refused_without_debug_mode_in_replays_and_in_multiplayer() {
        assert_eq!(refusal(true, false, false), None);
        assert_eq!(refusal(false, false, false), Some(Refusal::NoDebug));
        assert_eq!(refusal(true, true, false), Some(Refusal::Replay));
        assert_eq!(refusal(true, false, true), Some(Refusal::Multiplayer));
        assert_eq!(refusal(true, true, true), Some(Refusal::Replay));
    }

    #[test]
    fn changed_files_are_grouped_by_table() {
        let changed: Vec<String> = [
            "data/Menu/menu_1024_768.ini",
            "data/Sea/NDD_X/NDD_X.sns",
            "data/Sea/NDD_X/NDD_X.dat",
            "data/Library/particles.dat",
            "data/Sea/NDD_X/NDD_X.sim",
            "data/Menu/en_menu.txt",
            "data/Menu/Gui/Layout/x.tga",
            "data/Cfg/Basic.cfg",
        ]
        .map(String::from)
        .into();
        let groups = group(&changed);
        let tables: Vec<Table> = groups.iter().map(|(t, _)| *t).collect();
        assert_eq!(
            tables,
            [
                Table::Sim(SimTable::UnitClasses),
                Table::Sim(SimTable::Sensors),
                Table::UiLayouts,
                Table::Effects,
                Table::Restart,
            ]
        );
        assert_eq!(
            groups[2].1,
            ["data/Menu/menu_1024_768.ini", "data/Menu/en_menu.txt"]
        );
        assert_eq!(
            groups[4].1,
            [
                "data/Sea/NDD_X/NDD_X.dat",
                "data/Menu/Gui/Layout/x.tga",
                "data/Cfg/Basic.cfg"
            ]
        );
        // The game's report: the configuration file counts for the tuning when it changed.
        let lines = game_report(&groups, "built again", "applied", true);
        assert_eq!(
            lines,
            [
                "interface layouts: data/Menu/menu_1024_768.ini, data/Menu/en_menu.txt -> built again",
                "effects: data/Library/particles.dat -> applied",
                "tuning: data/Cfg/Basic.cfg -> the values the profile derives from the data",
                "needs a restart: data/Sea/NDD_X/NDD_X.dat, data/Menu/Gui/Layout/x.tga",
            ]
        );
        let lines = game_report(&groups, "built again", "applied", false);
        assert_eq!(
            lines[2],
            "needs a restart: data/Sea/NDD_X/NDD_X.dat, data/Menu/Gui/Layout/x.tga, \
             data/Cfg/Basic.cfg"
        );
    }

    /// The watcher walks only when asked or while watching, once per interval.
    #[test]
    fn the_watcher_walks_when_asked_and_every_interval_while_watching() {
        let root = std::env::temp_dir().join(format!("opensh-hot-reload-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("data/Cfg")).unwrap();
        std::fs::write(root.join("data/Cfg/Other.cfg"), "a=1").unwrap();
        let vfs = Vfs::new([root.clone()]).unwrap();
        let profile = opensh_app::profile::ProfileId::Stock;
        let mut w = Watcher::default();
        let t0 = Instant::now();
        // Not watching, not asked: no worker.
        assert!(w.poll(&vfs, t0, false, false, profile, None).is_none());
        assert!(w.worker.is_none());
        // Asked: one walk; nothing changed.
        w.poll(&vfs, t0, false, true, profile, None);
        let r = wait(&mut w, &vfs, t0, false);
        assert!(r.asked && r.changed.is_empty() && r.tuning.is_none());
        // Watching: the first poll walks, the next not before the interval.
        std::fs::write(root.join("data/Cfg/Other.cfg"), "a=12").unwrap();
        w.poll(&vfs, t0, true, false, profile, None);
        let r = wait(&mut w, &vfs, t0, true);
        assert!(!r.asked);
        assert_eq!(r.changed, ["data/Cfg/Other.cfg"]);
        assert!(r.tuning.is_some());
        w.poll(&vfs, t0 + POLL_INTERVAL / 2, true, false, profile, None);
        assert!(!w.busy, "not due yet");
        w.poll(&vfs, t0 + POLL_INTERVAL, true, false, profile, None);
        assert!(w.busy, "due");
        w.stop();
        let _ = std::fs::remove_dir_all(root);
    }

    /// The watcher's finished walk (polled at `t` without asking for another).
    fn wait(w: &mut Watcher, vfs: &Vfs, t: Instant, watching: bool) -> Rescanned {
        let profile = opensh_app::profile::ProfileId::Stock;
        for _ in 0..500 {
            if let Some(r) = w.poll(vfs, t, watching, false, profile, None) {
                return r;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the watcher's walk did not finish");
    }
}
