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
    let info = crate::session::MissionInfo::of(&loaded.scenario)?;
    let state = &mut loaded.scenario.state;
    state.sea.prepare();
    state.weapons.config.date = Some(info.date_yyyymmdd());
    crate::seabed::install(state, floor);
    let limits = crate::profile::CompressionLimits::load(vfs, &profile.settings);
    let tuning = crate::profile::load_tuning(vfs, &profile.settings, &limits);
    crate::profile::install_tuning(state, &tuning);
    Ok(())
}

/// Runs a playback on the calling thread at full speed (no window) to the recording's end,
/// or to the first tick found out of step: the verdict.
pub fn run_to_end(loaded: &mut Loaded, playback: &mut Playback) -> Verdict {
    let state = &mut loaded.scenario.state;
    let mut events = Vec::new();
    let _watch = opensh_vfs::stats::watch_thread();
    if let Some(v) = playback.after_tick(state, loaded.patrol.as_ref()) {
        return v;
    }
    loop {
        let tick = state.tick;
        events.clear();
        opensh_sim::step(state, playback.orders_at(tick), &mut events);
        if let Some(p) = loaded.patrol.as_mut() {
            p.after_tick(state, &events, playback.requests_at(tick));
        }
        if let Some(v) = playback.after_tick(state, loaded.patrol.as_ref()) {
            return v;
        }
        // Stop at the first difference: the rest is a different game.
        if let Some(at) = playback.out_of_step() {
            return Verdict::Diverged {
                last_in_step: playback.last_in_step,
                at,
            };
        }
    }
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
