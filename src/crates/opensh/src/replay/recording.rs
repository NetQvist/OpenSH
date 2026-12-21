use super::*;

/// What a recording is made of besides the state: what the start is rebuilt from and
/// where and with which data it is written.
#[derive(Debug, Clone)]
pub struct RecordSpec {
    /// The file to write.
    pub path: PathBuf,
    /// What the start is rebuilt from.
    pub source: Source,
    /// The title (may be empty).
    pub title: String,
    /// The data profile and layers (the file's header).
    pub profile: SaveProfile,
    /// [`data_fingerprint`] of the data.
    pub data: u64,
}

impl RecordSpec {
    /// The recording of a window game: only when the settings ask for it (`[Replays]
    /// Record`, off by default), into the replays folder next to the saves of the settings
    /// file `config` (`None`: no settings folder, no recording), named by the time now.
    pub fn for_game(
        options: opensh_ui::settings::ReplayOptions,
        config: Option<&Path>,
        source: Source,
        profile: SaveProfile,
        data: u64,
    ) -> Option<RecordSpec> {
        if !options.record {
            return None;
        }
        let dir = replays_dir(config)?;
        let stamp: String = opensh_save::utc_now()
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        Some(RecordSpec {
            path: dir.join(format!("{RECORDING_PREFIX}{stamp}.{EXTENSION}")),
            source,
            title: String::new(),
            profile,
            data,
        })
    }
}

/// The folder of replays for the settings file `config`: `replays` beside the saves folder.
pub fn replays_dir(config: Option<&Path>) -> Option<PathBuf> {
    let saves = crate::saves::saves_dir(config)?;
    Some(saves.parent()?.join(REPLAYS_FOLDER))
}

/// The file of the replay the player names `name` in `dir` (the name made safe for a
/// file name, as a save's; an empty name is `Replay`).
pub fn named_path(dir: &Path, name: &str) -> PathBuf {
    let stem: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let stem = if stem.trim().is_empty() {
        "Replay".to_string()
    } else {
        stem
    };
    dir.join(format!("{stem}.{EXTENSION}"))
}

/// The unit the replay camera (the data's `Replay_camera`) shows next: of the ships and
/// boats `afloat` (in id order), the player's boat first and then the others in turn, the
/// one after `shown` (the unit the ship camera rides now; `None`: another camera), round
/// again after the last. `None` when nothing is afloat.
pub fn next_watched(
    afloat: &[opensh_sim::UnitId],
    player: Option<opensh_sim::UnitId>,
    shown: Option<opensh_sim::UnitId>,
) -> Option<opensh_sim::UnitId> {
    let order: Vec<opensh_sim::UnitId> = player
        .filter(|p| afloat.contains(p))
        .into_iter()
        .chain(afloat.iter().copied().filter(|&u| Some(u) != player))
        .collect();
    let next = shown
        .and_then(|s| order.iter().position(|&u| u == s))
        .map_or(0, |i| (i + 1) % order.len());
    order.get(next).copied()
}

/// Removes the game's own oldest recordings in `dir` beyond [`KEEP_RECORDINGS`] (files the
/// player named are never touched).
pub(super) fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut own: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension().is_some_and(|x| x == EXTENSION)
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(RECORDING_PREFIX))
        })
        .collect();
    // The stamp in the name sorts by time.
    own.sort();
    let surplus = own.len().saturating_sub(KEEP_RECORDINGS);
    for p in own.into_iter().take(surplus) {
        if let Err(e) = std::fs::remove_file(&p) {
            tracing::warn!("removing the old replay {}: {e}", p.display());
        }
    }
}

/// Records a running game: started on the state about to run, told every tick's orders
/// and requests ([`Recorder::record`]) and state ([`Recorder::after_tick`]: the hashes and
/// the snapshots).
#[derive(Debug)]
pub struct Recorder {
    pub(super) replay: Replay,
    pub(super) path: PathBuf,
    pub(super) profile: SaveProfile,
}

impl Recorder {
    /// Starts recording at the state's tick (the start is captured now). `None` when the
    /// game cannot be captured (a career patrol already over).
    pub fn start(
        state: &SimState,
        patrol: Option<&PatrolStreamer>,
        spec: RecordSpec,
    ) -> Option<Recorder> {
        let start = match crate::saves::capture(state, patrol) {
            Ok(doc) => doc,
            Err(e) => {
                tracing::warn!("no replay recorded: {e}");
                return None;
            }
        };
        Some(Recorder {
            replay: Replay {
                source: spec.source,
                seed: state.seed,
                title: spec.title,
                data: spec.data,
                start_tick: state.tick,
                end_tick: state.tick,
                hash_every: HASH_EVERY,
                orders: BTreeMap::new(),
                requests: BTreeMap::new(),
                hashes: BTreeMap::new(),
                final_hash: 0,
                start,
                snapshots: BTreeMap::new(),
            },
            path: spec.path,
            profile: spec.profile,
        })
    }

    /// The orders and requests given to the step from `tick`.
    pub fn record(&mut self, tick: Tick, orders: &[Order], requests: &[PatrolRequest]) {
        if !orders.is_empty() {
            self.replay
                .orders
                .entry(tick.0)
                .or_default()
                .extend_from_slice(orders);
        }
        if !requests.is_empty() {
            self.replay
                .requests
                .entry(tick.0)
                .or_default()
                .extend_from_slice(requests);
        }
    }

    /// After a tick (and the patrol's step): the state hash when one is due, and every
    /// [`SNAPSHOT_EVERY`] ticks a snapshot of the state with the patrol's streaming (none
    /// once a career patrol is over: such a state is never saved).
    pub fn after_tick(&mut self, state: &SimState, patrol: Option<&PatrolStreamer>) {
        let t = state.tick.0;
        if t.is_multiple_of(self.replay.hash_every) {
            self.replay.hashes.insert(t, state_hash(state));
        }
        if t.is_multiple_of(SNAPSHOT_EVERY)
            && t > self.replay.start_tick.0
            && let Ok(doc) = crate::saves::capture(state, patrol)
        {
            self.replay.snapshots.insert(t, snapshot_text(doc));
        }
        self.replay.end_tick = state.tick;
    }

    /// A copy of the recording so far, ended at `state` (the pause menu's "Save Replay";
    /// the recording goes on).
    pub fn so_far(&self, state: &SimState, patrol: Option<&PatrolStreamer>) -> Replay {
        let mut replay = self.replay.clone();
        replay.end_tick = state.tick;
        replay.final_hash = full_hash(state, patrol);
        replay
    }

    /// The recording up to `state`.
    pub fn finish(mut self, state: &SimState, patrol: Option<&PatrolStreamer>) -> Replay {
        self.replay.end_tick = state.tick;
        self.replay.final_hash = full_hash(state, patrol);
        self.replay
    }

    /// Ends the recording at `state` and writes it (a recording without a tick is not
    /// written); the game's own recordings beyond [`KEEP_RECORDINGS`] go.
    pub fn write(self, state: &SimState, patrol: Option<&PatrolStreamer>) -> Option<PathBuf> {
        if state.tick == self.replay.start_tick {
            return None;
        }
        let (path, profile) = (self.path.clone(), self.profile.clone());
        let replay = self.finish(state, patrol);
        match replay.write(&path, &profile) {
            Ok(()) => {
                tracing::info!(
                    "replay recorded: {} ({:.0} s, {} order ticks)",
                    path.display(),
                    replay.seconds(),
                    replay.orders.len()
                );
                if let Some(dir) = path.parent() {
                    prune(dir);
                }
                Some(path)
            }
            Err(e) => {
                tracing::warn!("writing the replay: {e:#}");
                None
            }
        }
    }
}
