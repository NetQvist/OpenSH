use super::*;

/// How a playback ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Every hash matched, the end state too.
    InStep,
    /// A state hash differed: in step up to `last_in_step` (the start or the last hash
    /// that matched), the first difference found at `at`.
    Diverged {
        /// The last tick known in step.
        last_in_step: Tick,
        /// The first tick found out of step.
        at: Tick,
    },
    /// Every periodic hash matched but the end state differs.
    EndDiffers {
        /// The last tick.
        at: Tick,
    },
}

/// What a playback tells the game (`crate::sim_thread`): shown in the message log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayNews {
    /// The playback started; `same_data`: the data's fingerprint is the recording's.
    Started {
        /// The data is the recording's.
        same_data: bool,
    },
    /// The playback is out of step (first found at this tick).
    OutOfStep(Tick),
    /// The playback reached the recording's end.
    Ended(Verdict),
}

impl ReplayNews {
    /// The line of the message log, in the language of `messages`.
    pub fn text(self, messages: &opensh_gamesound::messages::Messages) -> String {
        use crate::text_ids as tx;
        let time = |t: Tick| opensh_hud::clock::format_elapsed(t.seconds());
        match self {
            ReplayNews::Started { same_data: true } => messages.text(tx::REPLAY_PLAYING).into(),
            ReplayNews::Started { same_data: false } => messages.text(tx::REPLAY_OTHER_DATA).into(),
            ReplayNews::OutOfStep(t) => messages.line(tx::REPLAY_OUT_OF_STEP, &[&time(t)]),
            ReplayNews::Ended(Verdict::InStep) => messages.text(tx::REPLAY_IN_STEP).into(),
            ReplayNews::Ended(Verdict::Diverged { at, .. }) => {
                messages.line(tx::REPLAY_ENDED_OUT_OF_STEP, &[&time(at)])
            }
            ReplayNews::Ended(Verdict::EndDiffers { .. }) => {
                messages.text(tx::REPLAY_END_DIFFERS).into()
            }
        }
    }
}

/// The news of a playback waiting for the game.
pub type NewsBox = Arc<Mutex<Vec<ReplayNews>>>;

/// Takes the waiting news.
pub fn take_news(news: &NewsBox) -> Vec<ReplayNews> {
    std::mem::take(&mut *news.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Plays a replay back: the recorded orders at their ticks, the hashes checked.
#[derive(Debug)]
pub struct Playback {
    pub(super) replay: Replay,
    /// The last tick whose hash matched (or the start).
    pub(super) last_in_step: Tick,
    /// The first tick found out of step.
    pub(super) out_of_step: Option<Tick>,
    /// How it ended, once at the end.
    pub(super) verdict: Option<Verdict>,
    /// The game's news.
    pub(super) news: NewsBox,
}

impl Playback {
    /// A playback of `replay` on data whose fingerprint is `data`.
    pub fn new(replay: Replay, data: u64) -> Playback {
        let news: NewsBox = Arc::default();
        news.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(ReplayNews::Started {
                same_data: data == replay.data,
            });
        Playback {
            last_in_step: replay.start_tick,
            replay,
            out_of_step: None,
            verdict: None,
            news,
        }
    }

    /// The replay played.
    pub fn replay(&self) -> &Replay {
        &self.replay
    }

    /// Where the game takes this playback's news.
    pub fn news(&self) -> NewsBox {
        self.news.clone()
    }

    pub(super) fn tell(&self, n: ReplayNews) {
        self.news
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(n);
    }

    /// The orders recorded for the step from `tick`.
    pub fn orders_at(&self, tick: Tick) -> &[Order] {
        self.replay.orders.get(&tick.0).map_or(&[], Vec::as_slice)
    }

    /// The requests recorded for the step from `tick`.
    pub fn requests_at(&self, tick: Tick) -> &[PatrolRequest] {
        self.replay.requests.get(&tick.0).map_or(&[], Vec::as_slice)
    }

    /// The recording's last tick reached: no more ticks run.
    pub fn at_end(&self, tick: Tick) -> bool {
        tick >= self.replay.end_tick
    }

    /// The verdict, once at the end.
    pub fn verdict(&self) -> Option<Verdict> {
        self.verdict
    }

    /// The first tick found out of step, if any.
    pub fn out_of_step(&self) -> Option<Tick> {
        self.out_of_step
    }

    /// The last tick known in step (the start, a snapshot a seek began from, or the last
    /// hash that matched).
    pub fn last_in_step(&self) -> Tick {
        self.last_in_step
    }

    /// After a tick (and the patrol's step): checks the hash recorded for it; at the end,
    /// the whole state. Returns the verdict when the end is reached.
    pub fn after_tick(
        &mut self,
        state: &SimState,
        patrol: Option<&PatrolStreamer>,
    ) -> Option<Verdict> {
        if let Some(&want) = self.replay.hashes.get(&state.tick.0) {
            if state_hash(state) == want {
                if self.out_of_step.is_none() {
                    self.last_in_step = state.tick;
                }
            } else if self.out_of_step.is_none() {
                self.out_of_step = Some(state.tick);
                tracing::warn!(
                    "replay out of step at tick {} (in step at {})",
                    state.tick.0,
                    self.last_in_step.0
                );
                self.tell(ReplayNews::OutOfStep(state.tick));
            }
        }
        if self.verdict.is_some() || !self.at_end(state.tick) {
            return None;
        }
        let verdict = match self.out_of_step {
            Some(at) => Verdict::Diverged {
                last_in_step: self.last_in_step,
                at,
            },
            None if full_hash(state, patrol) != self.replay.final_hash => {
                Verdict::EndDiffers { at: state.tick }
            }
            None => Verdict::InStep,
        };
        tracing::info!("replay ended: {verdict:?}");
        self.verdict = Some(verdict);
        self.tell(ReplayNews::Ended(verdict));
        Some(verdict)
    }
}

/// Rebuilds a replay's start (as a patrol save is loaded; a career's file is never
/// touched: no careers folder) with the data set's values.
pub fn rebuild_start(
    vfs: &Vfs,
    rules: &crate::profile::SetRules,
    replay: &Replay,
) -> Result<Loaded> {
    crate::saves::rebuild(vfs, rules, None, &replay.patrol_file())
        .map_err(|e| anyhow!("cannot rebuild the replay's start: {e:#}"))
}

/// Reads a replay file and rebuilds its start on the running data: the scenario to play
/// and its playback.
pub fn load(
    vfs: &Vfs,
    rules: &crate::profile::SetRules,
    path: &Path,
) -> Result<(Loaded, Playback)> {
    let profile = crate::campaign::career::save_profile(vfs, rules.profile);
    let replay = Replay::read(path, &profile)?;
    let loaded = rebuild_start(vfs, rules, &replay)?;
    let playback = Playback::new(replay, data_fingerprint(vfs));
    Ok((loaded, playback))
}

/// The game's own preparation of a rebuilt start before its first tick, as the window does
/// for a loaded save (`crate::window` `Game::new`): the sea, the date of the torpedo
/// failures, the world's sea floor, the data set's tuning. The weather and the sensors'
/// visibility stay as recorded.
pub fn prepare(
    vfs: &Vfs,
    profile: &crate::profile::GameProfile,
    loaded: &mut Loaded,
    floor: Option<&Arc<crate::land::LandData>>,
) -> Result<()> {
    let limits = crate::profile::CompressionLimits::load(vfs, &profile.settings);
    let tuning = crate::profile::load_tuning(vfs, &profile.settings, &limits);
    prepare_tuned(loaded, tuning, floor)
}

/// [`prepare`] with the data set's tuning read already (the window keeps it).
pub fn prepare_tuned(
    loaded: &mut Loaded,
    tuning: opensh_sim::tuning::Tuning,
    floor: Option<&Arc<crate::land::LandData>>,
) -> Result<()> {
    let info = crate::session::MissionInfo::of(&loaded.scenario)?;
    let state = &mut loaded.scenario.state;
    state.sea.prepare();
    state.weapons.config.date = Some(info.date_yyyymmdd());
    crate::seabed::install(state, floor);
    crate::profile::install_tuning(state, &tuning);
    Ok(())
}

/// Runs a playback on the calling thread at full speed (no window) to the recording's end,
/// or to the first tick found out of step: the verdict.
pub fn run_to_end(loaded: &mut Loaded, playback: &mut Playback) -> Verdict {
    loop {
        // `run_until` stops only at the end or a difference without a stop tick.
        if let Some(v) = run_until(loaded, playback, Tick(u64::MAX)) {
            return v;
        }
    }
}

/// Runs a playback on the calling thread at full speed from the state's tick up to `stop`:
/// the recorded orders and requests at their ticks, the hashes checked after each. Returns
/// the verdict when the recording's end or the first tick out of step comes first (the
/// rest is a different game), `None` when it stands at `stop` in step.
pub fn run_until(loaded: &mut Loaded, playback: &mut Playback, stop: Tick) -> Option<Verdict> {
    run_watched(loaded, playback, stop, &mut |_, _| {})
}

/// [`run_until`], `watch` told the state and the events after each tick.
fn run_watched(
    loaded: &mut Loaded,
    playback: &mut Playback,
    stop: Tick,
    watch: &mut dyn FnMut(&SimState, &[opensh_sim::SimEvent]),
) -> Option<Verdict> {
    // A playback already at its end runs no further.
    if let Some(v) = playback.verdict() {
        return Some(v);
    }
    let state = &mut loaded.scenario.state;
    let mut events = Vec::new();
    let _watch = opensh_vfs::stats::watch_thread();
    if let Some(v) = playback.after_tick(state, loaded.patrol.as_ref()) {
        return Some(v);
    }
    while state.tick < stop {
        let tick = state.tick;
        events.clear();
        opensh_sim::step(state, playback.orders_at(tick), &mut events);
        if let Some(p) = loaded.patrol.as_mut() {
            p.after_tick(state, &events, playback.requests_at(tick));
        }
        watch(state, &events);
        if let Some(v) = playback.after_tick(state, loaded.patrol.as_ref()) {
            return Some(v);
        }
        if let Some(at) = playback.out_of_step() {
            return Some(Verdict::Diverged {
                last_in_step: playback.last_in_step,
                at,
            });
        }
    }
    None
}

/// Plays a replay through at full speed from `loaded`'s state for the after-action map
/// (`opensh_map::after_action`): every unit's track, the torpedo runs, the charges dropped
/// and the hits, to the recording's end or the first tick out of step; with the verdict.
/// The battle is over, so the map shows the truth.
pub fn after_action(
    loaded: &mut Loaded,
    playback: &mut Playback,
) -> (opensh_map::after_action::Battle, Verdict) {
    let mut battle = opensh_map::after_action::Battle::new(&loaded.scenario.state);
    let verdict = loop {
        let mut watch = |s: &SimState, e: &[opensh_sim::SimEvent]| battle.sample(s, e);
        if let Some(v) = run_watched(loaded, playback, Tick(u64::MAX), &mut watch) {
            break v;
        }
    };
    (battle, verdict)
}

/// Seeks a replay to `target` (kept within the recording): rebuilds the last snapshot at or
/// before it, or the start when there is none (a replay of format 1) or the snapshot does
/// not rebuild, and runs the recorded orders forward to `target` with the hashes checked.
/// `rebuild` makes the scenario of the start (`None`) or of a snapshot's patrol save (to go
/// on in step with the recording, as a multiplayer resync), prepared for its first tick.
/// Returns the scenario at `target` (earlier when the playback parted from the recording on
/// the way: its news says so) and the playback standing there; the state equals the one a
/// playback from the start reaches at `target`.
pub fn seek_with(
    replay: Replay,
    data: u64,
    target: Tick,
    rebuild: &mut dyn FnMut(&Replay, Option<&PatrolFile>) -> Result<Loaded>,
) -> Result<(Loaded, Playback)> {
    let target = Tick(target.0.clamp(replay.start_tick.0, replay.end_tick.0));
    let from = replay.snapshot_before(target);
    let snapshot = match &from {
        Some((at, file)) => match rebuild(&replay, Some(file)) {
            Ok(loaded) if loaded.scenario.state.tick == *at => Some(loaded),
            Ok(loaded) => {
                tracing::warn!(
                    "the replay's snapshot at tick {} rebuilt at tick {}: seeking from the start",
                    at.0,
                    loaded.scenario.state.tick.0
                );
                None
            }
            Err(e) => {
                tracing::warn!(
                    "the replay's snapshot at tick {} does not rebuild ({e:#}): seeking from \
                     the start",
                    at.0
                );
                None
            }
        },
        None => None,
    };
    let mut loaded = match snapshot {
        Some(l) => l,
        None => rebuild(&replay, None)?,
    };
    let mut playback = Playback::new(replay, data);
    playback.last_in_step = loaded.scenario.state.tick;
    if let Some(Verdict::Diverged { at, .. }) = run_until(&mut loaded, &mut playback, target) {
        tracing::warn!("seeking the replay: out of step at tick {}", at.0);
    }
    Ok((loaded, playback))
}

/// [`seek_with`] on the data: the start rebuilt as [`rebuild_start`] does, a snapshot
/// rebuilt in step (`crate::saves::rebuild_in_step`), each prepared with the data set's
/// `tuning` and the sea `floor` ([`prepare_tuned`]).
pub fn seek(
    vfs: &Vfs,
    rules: &crate::profile::SetRules,
    replay: Replay,
    target: Tick,
    tuning: &opensh_sim::tuning::Tuning,
    floor: Option<&Arc<crate::land::LandData>>,
) -> Result<(Loaded, Playback)> {
    let data = data_fingerprint(vfs);
    let mut rebuild = |r: &Replay, snapshot: Option<&PatrolFile>| -> Result<Loaded> {
        let mut loaded = match snapshot {
            Some(file) => crate::saves::rebuild_in_step(vfs, rules, file)?,
            None => rebuild_start(vfs, rules, r)?,
        };
        prepare_tuned(&mut loaded, tuning.clone(), floor)?;
        Ok(loaded)
    };
    seek_with(replay, data, target, &mut rebuild)
}

/// Why "take command here" was refused.
#[derive(Debug, Clone, PartialEq)]
pub enum CommandRefused {
    /// A multiplayer battle's replay: only single-player games branch into a save
    /// (*ours*).
    Multiplayer,
    /// The state cannot be saved now (a career patrol already over).
    NotSaved(crate::saves::Refused),
}

impl std::fmt::Display for CommandRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CommandRefused::Multiplayer => {
                write!(f, "a multiplayer battle's replay cannot be taken over")
            }
            CommandRefused::NotSaved(r) => write!(f, "{r}"),
        }
    }
}

/// "Take command here": the playback's state (`state` and the patrol's streaming at the
/// tick the playback stands at) as the text of a patrol save of the replay's scenario,
/// through the patrol save's own path (`crate::saves::capture`, `crate::saves::compose`).
/// Loading it continues as a normal game: the recorded orders stop, the player's start.
/// Refused for a multiplayer battle's replay.
pub fn take_command(
    replay: &Replay,
    state: &SimState,
    patrol: Option<&PatrolStreamer>,
    profile: &SaveProfile,
) -> Result<String, CommandRefused> {
    if replay.is_multiplayer() {
        return Err(CommandRefused::Multiplayer);
    }
    let body = crate::saves::capture(state, patrol).map_err(CommandRefused::NotSaved)?;
    Ok(crate::saves::compose(
        &replay.source,
        &replay.title,
        &body,
        profile,
    ))
}

/// The name of a save taken from a replay: `name` (`Replay` when empty) with the note of
/// the game time it was taken at, `Night attack (replay 1h02m05s)`.
pub fn command_name(name: &str, tick: Tick) -> String {
    let name = match name.trim() {
        "" => "Replay",
        n => n,
    };
    let s = tick.seconds().max(0.0).floor() as u64;
    format!(
        "{name} (replay {}h{:02}m{:02}s)",
        s / 3600,
        (s / 60) % 60,
        s % 60
    )
}

/// `--replay <file> --verify`: plays the replay headless at full speed and prints whether
/// it stayed in step with the recording (an error exit when it did not).
pub fn verify(args: &crate::cli::Args, path: &Path) -> Result<()> {
    let (vfs, profile) = crate::session::open_data(args)?;
    let rules = crate::profile::SetRules::of(&vfs, &profile);
    let (mut loaded, mut playback) = load(&vfs, &rules, path)?;
    let floor = if args.no_land {
        None
    } else {
        crate::land::LandData::open(&vfs)
    };
    prepare(&vfs, &profile, &mut loaded, floor.as_ref())?;
    let r = playback.replay();
    println!(
        "replay {}: {}, ticks {}..{} ({}), {} order ticks, {} hashes",
        path.display(),
        r.source.describe(),
        r.start_tick.0,
        r.end_tick.0,
        opensh_hud::clock::format_elapsed(r.seconds()),
        r.orders.len(),
        r.hashes.len()
    );
    if r.data != data_fingerprint(&vfs) {
        println!("warning: the data differs from the recording's (its files' fingerprint)");
    }
    let t = std::time::Instant::now();
    let verdict = run_to_end(&mut loaded, &mut playback);
    let wall = t.elapsed();
    match verdict {
        Verdict::InStep => {
            println!(
                "match: in step to tick {} ({wall:.2?})",
                playback.replay().end_tick.0
            );
            Ok(())
        }
        Verdict::Diverged { last_in_step, at } => {
            println!(
                "divergence: first difference at tick {} (in step at tick {})",
                at.0, last_in_step.0
            );
            Err(anyhow!("the replay is out of step from tick {}", at.0))
        }
        Verdict::EndDiffers { at } => {
            println!("divergence: the end state at tick {} differs", at.0);
            Err(anyhow!("the replay's end state differs"))
        }
    }
}
