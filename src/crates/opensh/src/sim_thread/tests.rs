use super::*;

#[test]
fn pacing_counts_ticks_from_the_anchor() {
    let t0 = Instant::now();
    let p = Pacer::new(t0, 100, 8);
    assert_eq!(p.due(t0), 100);
    assert_eq!(p.due(t0 + Duration::from_millis(500)), 100 + 80);
    let w = p.when(180) - t0;
    assert!((w.as_secs_f64() - 0.5).abs() < 1e-6);
}

#[test]
fn compression_steps() {
    assert_eq!(step_compression(1, true), 2);
    assert_eq!(step_compression(1, false), 1);
    assert_eq!(step_compression(1024, true), 2048);
    assert_eq!(step_compression(8192, true), 8192);
    assert_eq!(step_compression(32, false), 16);
    assert_eq!(level_at_least(5000), 8192);
    assert_eq!(level_at_least(1 << 20), 8192);
}

fn numbered(from: u64, n: u64) -> Published {
    let state = SimState::new(1);
    Published {
        snapshot: Arc::new(Snapshot::capture(&state)),
        events: (from..from + n)
            .map(|i| SimEvent {
                tick: Tick(i),
                kind: opensh_sim::SimEventKind::TorpedoRanOut {
                    torpedo: opensh_sim::UnitId(i as u32),
                },
            })
            .collect(),
        combat: Arc::default(),
        mission: None,
        player_detected: false,
        debug: None,
        compression: 1,
        effective: 1.0,
        paused: false,
    }
}

#[test]
fn mailbox_passes_every_event_once_in_order() {
    let mailbox = Arc::new(Mailbox::default());
    let total = 20_000u64;
    let producer = {
        let mailbox = mailbox.clone();
        std::thread::spawn(move || {
            let mut next = 0;
            let mut burst = 1;
            while next < total {
                let n = burst.min(total - next);
                mailbox.put(numbered(next, n));
                next += n;
                burst = burst * 7 % 97 + 1;
                if next % 3 == 0 {
                    std::thread::yield_now();
                }
            }
        })
    };
    let mut seen = Vec::new();
    let mut takes = 0;
    while seen.len() < total as usize {
        if let Some(p) = mailbox.take() {
            takes += 1;
            assert_eq!(p.snapshot.tick, Tick(0));
            seen.extend(p.events.iter().map(|e| e.tick.0));
        }
        std::thread::yield_now();
    }
    producer.join().unwrap();
    assert!(mailbox.take().is_none());
    assert_eq!(seen, (0..total).collect::<Vec<_>>());
    assert!(takes <= mailbox.puts());
}

#[test]
fn merging_keeps_the_newest_debriefing_and_gun_reports() {
    let mut older = numbered(0, 2);
    older.mission = Some(Arc::new(Debriefing {
        title: "t".into(),
        status: Default::default(),
        end: None,
        elapsed: 0.0,
        objectives: Vec::new(),
        kills: Vec::new(),
        kill_awards: Vec::new(),
        tonnage_sunk: Default::default(),
        units_lost: Default::default(),
        crew_start: Default::default(),
        crew_end: Default::default(),
        renown: 0.0,
    }));
    let gun = (opensh_sim::UnitId(3), 1);
    Arc::make_mut(&mut older.combat)
        .gun_reports
        .push((gun, Default::default()));
    let mut newer = numbered(2, 1);
    newer.absorb(older);
    assert_eq!(newer.events.len(), 3);
    assert!(newer.mission.is_some());
    assert_eq!(newer.combat.gun_reports.len(), 1);
    assert_eq!(newer.combat.gun_reports[0].0, gun);
}

/// How long the thread tests wait for the thread to make progress: only a broken
/// thread takes this long, however loaded the machine.
const PATIENCE: Duration = Duration::from_secs(30);

/// Batches on a fake clock (no wall time): 0.4 s at ×1024 runs thousands of ticks with
/// the mailbox untaken and publishes nothing more; once taken, the next batch publishes.
#[test]
fn an_untaken_mailbox_stays_one_publish() {
    let (_tx, rx) = mpsc::channel();
    let mailbox = Arc::new(Mailbox::default());
    let mut r = Runner::new(SimState::new(1), 1024, false, rx, mailbox.clone());
    let t0 = Instant::now();
    r.pacer = Pacer::new(t0, r.state.tick.0, 1024);
    r.rate_window = (t0, r.state.tick.0);
    r.send_snapshot();
    let now = std::cell::Cell::new(t0);
    let clock = || now.get();
    for _ in 0..100 {
        now.set(now.get() + Duration::from_millis(4));
        r.batch(&clock);
    }
    assert_eq!(mailbox.puts(), 1);
    assert!(
        r.state.tick.0 > 1000,
        "ticks ran while untaken: {:?}",
        r.state.tick
    );
    assert_eq!(mailbox.take().unwrap().snapshot.tick, Tick(0));
    now.set(now.get() + Duration::from_millis(4));
    r.batch(&clock);
    assert_eq!(mailbox.puts(), 2);
    assert_eq!(mailbox.take().unwrap().snapshot.tick, r.state.tick);
}

#[test]
fn waiting_events_stop_the_ticks_until_taken() {
    let (_tx, rx) = mpsc::channel();
    let mailbox = Arc::new(Mailbox::default());
    let mut r = Runner::new(SimState::new(1), 1, false, rx, mailbox.clone());
    r.send_snapshot();
    r.events = numbered(0, MAX_WAITING_EVENTS as u64).events;
    assert!(r.waiting());
    assert!(mailbox.take().is_some());
    assert!(!r.waiting());
    r.send_snapshot();
    assert_eq!(mailbox.take().unwrap().events.len(), MAX_WAITING_EVENTS);
}

#[test]
fn a_capture_is_at_the_tick_the_mailbox_ends() {
    let sim = SimThread::spawn(SimState::new(1), 64, false, None).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let (tx, rx) = mpsc::channel();
    sim.send(SimControl::Capture { reply: tx });
    let captured = rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    assert_eq!(sim.drain().unwrap().snapshot.tick, captured.tick);
    // Held: no tick runs until released.
    std::thread::sleep(Duration::from_millis(60));
    assert!(sim.drain().is_none());
    let tick = captured.tick;
    let _doc = captured.release();
    let start = Instant::now();
    let mut later = tick;
    while later == tick && start.elapsed() < PATIENCE {
        if let Some(p) = sim.drain() {
            later = p.snapshot.tick;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(later > tick);
}

#[test]
fn fatigue_hold_is_ordered_when_the_compression_crosses_the_rule() {
    let (_tx, rx) = mpsc::channel();
    let mut state = SimState::new(1);
    let class = state.add_class(opensh_sim::UnitClass {
        name: "Boat".into(),
        model: "boat.dat".into(),
        params: opensh_sim::state::ClassParams::Submarine(Default::default()),
    });
    state.spawn(
        "boat",
        opensh_sim::UnitKind::Submarine,
        opensh_sim::Side::Axis,
        class,
        true,
        Default::default(),
    );
    let mut r = Runner::new(state, 1, false, rx, Arc::default());
    r.limits.fatigue_max = Some(32);
    r.tick();
    assert!(!r.state.crew.fatigue_held);
    r.handle(SimControl::Compression(64));
    r.tick();
    assert!(r.state.crew.fatigue_held);
    r.handle(SimControl::Compression(8));
    r.tick();
    assert!(!r.state.crew.fatigue_held);
}

/// Land east of `x = coast`, deep water west of it.
#[derive(Debug)]
struct Coast(f64);

impl opensh_sim::seabed::SeabedSource for Coast {
    fn depth_at(&self, x: f64, _z: f64) -> Option<f64> {
        Some(if x >= self.0 { -10.0 } else { 100.0 })
    }
}

#[test]
fn a_held_ceiling_clamps_raising_until_the_situation_ends() {
    let (_tx, rx) = mpsc::channel();
    let mut state = SimState::new(1);
    let class = state.add_class(opensh_sim::UnitClass {
        name: "Boat".into(),
        model: "boat.dat".into(),
        params: opensh_sim::state::ClassParams::Ship(Default::default()),
    });
    state.spawn(
        "boat",
        opensh_sim::UnitKind::Ship,
        opensh_sim::Side::Axis,
        class,
        true,
        opensh_sim::Body {
            heading: std::f64::consts::FRAC_PI_2,
            ..Default::default()
        },
    );
    state.set_seabed(Some(Arc::new(Coast(150.0))));
    let mut r = Runner::new(state, 1024, false, rx, Arc::default());
    r.handle(SimControl::Limits(crate::profile::CompressionLimits {
        land_proximity: 4,
        ..Default::default()
    }));
    assert!(r.tick(), "starting near land drops at once");
    assert_eq!(r.compression, 4);
    r.handle(SimControl::Compression(1024));
    assert_eq!(r.compression, 4, "raising past the ceiling does not take");
    assert!(r.urgent, "the held level is published");
    r.handle(SimControl::Compression(2));
    assert_eq!(r.compression, 2, "lowering does");
    // The land goes away: nothing raises by itself, the player may raise again.
    r.state.set_seabed(None);
    for _ in 0..crate::compression_watch::LAND_CHECK_SECONDS * u64::from(TICKS_PER_SECOND) {
        r.tick();
    }
    assert_eq!(r.ceiling, Some(1024), "only the data's maximum");
    assert_eq!(r.compression, 2);
    r.handle(SimControl::Compression(1024));
    assert_eq!(r.compression, 1024);
}

/// A boat alone in open water, with the fidelity `profile` (the transit levels' switch is
/// an extra: on in OpenSH+).
fn transit_runner(profile: opensh_sim::fidelity::Profile) -> Runner {
    let (_tx, rx) = mpsc::channel();
    let mut state = SimState::new(1);
    state.set_fidelity(opensh_sim::fidelity::Fidelity::new(profile));
    let class = state.add_class(opensh_sim::UnitClass {
        name: "Boat".into(),
        model: "boat.dat".into(),
        params: opensh_sim::state::ClassParams::Ship(Default::default()),
    });
    state.spawn(
        "boat",
        opensh_sim::UnitKind::Ship,
        opensh_sim::Side::Axis,
        class,
        true,
        opensh_sim::Body {
            heading: std::f64::consts::FRAC_PI_2,
            ..Default::default()
        },
    );
    Runner::new(state, 1, false, rx, Arc::default())
}

/// The data's limits (stock's levels) with the transit levels asked for.
fn transit_limits() -> crate::profile::CompressionLimits {
    crate::profile::CompressionLimits {
        land_proximity: 4,
        transit: true,
        ..Default::default()
    }
}

#[test]
fn without_the_transit_switch_the_levels_end_at_the_data_maximum() {
    let off = crate::profile::CompressionLimits::default();
    assert_eq!(off.top(), 1024, "the control offers the data's maximum");
    assert_eq!(transit_limits().top(), 8192);
    // The window asks for the transit levels; the game's switch is off (Faithful).
    use opensh_sim::fidelity::Profile;
    let mut r = transit_runner(Profile::Faithful);
    r.handle(SimControl::Compression(8192));
    assert_eq!(r.compression, 1024, "held at the maximum before any Limits");
    r.handle(SimControl::Limits(transit_limits()));
    assert!(!r.limits.transit, "the state's switch decides");
    r.handle(SimControl::Compression(4096));
    assert_eq!(r.compression, 1024);
    r.tick();
    assert_eq!(r.compression, 1024);
    // OpenSH+ with the window's levels off: the same.
    let mut r = transit_runner(Profile::OpenShPlus);
    r.handle(SimControl::Limits(crate::profile::CompressionLimits {
        transit: false,
        ..transit_limits()
    }));
    r.handle(SimControl::Compression(2048));
    assert_eq!(r.compression, 1024);
}

#[test]
fn with_the_transit_switch_8192_runs_on_the_map_with_nothing_held() {
    let l = transit_limits();
    // Only on the navigation map: above the data's 3DRender, and every transit level.
    assert!(l.map_only(8192) && l.map_only(2048) && l.map_only(64));
    assert!(!l.map_only(32));
    let mut r = transit_runner(opensh_sim::fidelity::Profile::OpenShPlus);
    r.handle(SimControl::Limits(l));
    assert!(r.limits.transit);
    r.handle(SimControl::Compression(8192));
    assert_eq!(r.compression, 8192);
    for _ in 0..3 * TPS {
        assert!(!r.tick(), "open water, no contact: nothing cuts it");
    }
    assert_eq!(r.compression, 8192);
    assert_eq!(r.ceiling, None);
}

#[test]
fn a_contact_or_land_ahead_cuts_the_transit_levels_to_the_watch_ceiling() {
    let mut r = transit_runner(opensh_sim::fidelity::Profile::OpenShPlus);
    r.handle(SimControl::Limits(transit_limits()));
    r.handle(SimControl::Compression(8192));
    r.tick();
    assert_eq!(r.compression, 8192);
    // A contact held: the transit levels are held at the data's maximum; the player keeps
    // the data's levels.
    r.watch.contact(true);
    r.handle(SimControl::Limits(transit_limits()));
    assert_eq!(r.ceiling, Some(1024));
    r.handle(SimControl::Compression(8192));
    assert_eq!(
        r.compression, 1024,
        "raising past the maximum does not take"
    );
    r.handle(SimControl::Compression(512));
    assert_eq!(r.compression, 512, "the data's levels stay");
    // The contact lost (the next check finds none): nothing raises it by itself.
    r.watch.contact(false);
    r.handle(SimControl::Limits(transit_limits()));
    assert_eq!(r.ceiling, None);
    assert_eq!(r.compression, 512);
    r.handle(SimControl::Compression(8192));
    assert_eq!(r.compression, 8192, "the player may raise it again");
    // Land ahead: the watch's land ceiling, as from the data's levels.
    r.state.set_seabed(Some(Arc::new(Coast(150.0))));
    let mut cut = false;
    for _ in 0..crate::compression_watch::LAND_CHECK_SECONDS * TPS + 1 {
        cut |= r.tick();
    }
    assert!(cut, "the land check cuts it");
    assert_eq!(r.compression, 4, "down to LandProximity");
    r.handle(SimControl::Compression(8192));
    assert_eq!(r.compression, 4);
}

#[test]
fn a_batch_behind_its_pacing_says_so() {
    let (_tx, rx) = mpsc::channel();
    let mut r = Runner::new(SimState::new(1), 8, false, rx, Arc::default());
    let t0 = Instant::now();
    r.pacer = Pacer::new(t0, r.state.tick.0, 8);
    let now = std::cell::Cell::new(t0);
    let clock = || now.get();
    // On pace: the ticks due ran, the next is ahead.
    now.set(t0 + Duration::from_millis(100));
    r.batch(&clock);
    assert!(!r.behind);
    // A clock that moves on while the batch runs (a slow tick): behind.
    let late = || {
        now.set(now.get() + Duration::from_millis(50));
        now.get()
    };
    r.batch(&late);
    assert!(r.behind);
}

#[test]
fn career_requests_go_with_the_orders() {
    let board = Arc::new(Mutex::new(crate::campaign::career::PatrolBoard::default()));
    let mut reader = crate::campaign::career::BoardReader::new(board);
    let (tx, rx) = mpsc::channel();
    reader.send_requests_to(tx);
    reader.request(PatrolRequest::WeatherReport);
    let Ok(SimControl::Patrol(r)) = rx.try_recv() else {
        panic!("no request sent");
    };
    assert_eq!(r, PatrolRequest::WeatherReport);
    let (_tx, control) = mpsc::channel();
    let mut runner = Runner::new(SimState::new(1), 1, false, control, Arc::default());
    runner.handle(SimControl::Patrol(r));
    assert_eq!(runner.requests, [r]);
    runner.tick();
    assert!(runner.requests.is_empty());
}

#[test]
fn the_replay_so_far_comes_from_the_recording() {
    let copy = |r: &mut Runner| {
        let (tx, rx) = mpsc::channel();
        r.handle(SimControl::ReplayCopy { reply: tx });
        rx.try_recv().expect("an answer")
    };
    let (_tx, control) = mpsc::channel();
    let mut r = Runner::new(SimState::new(1), 1, false, control, Arc::default());
    assert!(copy(&mut r).is_none(), "not recorded");
    let spec = crate::replay::RecordSpec {
        path: std::path::PathBuf::from("unused.replay"),
        source: crate::saves::Source::Builtin("slice".into()),
        title: String::new(),
        profile: opensh_save::SaveProfile::new("stock"),
        data: 1,
    };
    r.recorder = crate::replay::Recorder::start(&r.state, None, spec);
    assert!(r.recorder.is_some(), "recording");
    r.handle(SimControl::Order(Order {
        unit: opensh_sim::UnitId(0),
        command: Command::Telegraph(opensh_sim::EngineOrder::Full),
    }));
    r.tick();
    r.tick();
    let replay = copy(&mut r).expect("the recording so far");
    assert_eq!(replay.end_tick, r.state.tick);
    assert_eq!(replay.orders.len(), 1);
    r.tick();
    assert_eq!(copy(&mut r).unwrap().end_tick, r.state.tick, "it goes on");
}

#[test]
fn thread_publishes_and_stops() {
    let sim = SimThread::spawn(SimState::new(1), 1024, false, None).unwrap();
    let start = Instant::now();
    let mut last = 0;
    while start.elapsed() < PATIENCE && last < 200 {
        if let Some(p) = sim.drain() {
            last = p.snapshot.tick.0;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(last >= 200, "reached tick {last}");
    sim.send(SimControl::Pause(true));
    drop(sim);
}

// Compression invariance: the same game run at ×1, ×8, ×128, ×1024 and ×4096, with the frame taking
// the mailbox at different rates, ends in the same state, with or without saves and loads on
// the way (`documentation/game/threads.md`, "Time compression").

/// The runs: each compression with its own frame rate (60, 144, 30, 60 and 60 frames a
/// second); ×4096 is a transit level.
const PACES: [(u32, Duration); 5] = [
    (1, Duration::from_micros(16_667)),
    (8, Duration::from_micros(6_944)),
    (128, Duration::from_micros(33_333)),
    (1024, Duration::from_micros(16_667)),
    (4096, Duration::from_micros(16_667)),
];

/// Limits that neither hold nor drop the compression and never hold fatigue (the data sets'
/// fatigue rule is the one deliberate exception to invariance, `threads.md`), so each run
/// keeps the compression it asked for.
fn open_limits() -> crate::profile::CompressionLimits {
    let open = 1 << 20;
    crate::profile::CompressionLimits {
        enemy_detected: open,
        air_enemy_detected: open,
        critical_damage: open,
        crew_efficiency: open,
        land_proximity: open,
        hunter_state: open,
        pray_state: open,
        radio_report: open,
        render_3d: open,
        maximum: open,
        radio_message: None,
        fatigue_max: None,
        minimum: None,
        minimum_on: false,
        dialog: None,
        ..Default::default()
    }
}

/// The earliest time at which the pacing has exactly `end` due, so no batch runs past it.
fn deadline(pacer: &Pacer, end: u64) -> Instant {
    let mut t = pacer.when(end);
    while pacer.due(t) < end {
        t += Duration::from_nanos(1);
    }
    t
}

/// A runner driven the way [`Runner::run_loop`] drives it, on a fake clock: a batch, the
/// frame taking the mailbox at its own rate, the wait until the next tick is due (at least
/// [`MIN_BATCH_INTERVAL`], none while behind) plus a late wake-up of up to 2 ms.
struct Drive {
    runner: Runner,
    mailbox: Arc<Mailbox>,
    _control: Sender<SimControl>,
    compression: u32,
    frame: Duration,
    clock: Instant,
    next_frame: Instant,
    /// The late wake-ups' draws (a fixed sequence per run).
    draws: u64,
    /// The most ticks one batch ran.
    largest_batch: u64,
}

impl Drive {
    fn new(state: SimState, (compression, frame): (u32, Duration), clock: Instant) -> Self {
        let (control, rx) = mpsc::channel();
        let mailbox = Arc::new(Mailbox::default());
        let mut runner = Runner::new(state, compression, false, rx, mailbox.clone());
        runner.handle(SimControl::Limits(open_limits()));
        let mut d = Drive {
            runner,
            mailbox,
            _control: control,
            compression,
            frame,
            clock,
            next_frame: clock + frame,
            draws: u64::from(compression),
            largest_batch: 0,
        };
        d.anchor();
        d.runner.send_snapshot();
        d
    }

    /// The pacing restarted at the fake clock (as `reanchor` does at the wall clock).
    fn anchor(&mut self) {
        let tick = self.runner.state.tick.0;
        self.runner.pacer = Pacer::new(self.clock, tick, self.runner.compression);
        self.runner.rate_window = (self.clock, tick);
    }

    fn late(&mut self) -> Duration {
        self.draws = self
            .draws
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        Duration::from_micros((self.draws >> 33) % 2000)
    }

    /// Runs the batches until tick `end` exactly.
    fn run_to(&mut self, end: u64) {
        while self.runner.state.tick.0 < end {
            let before = self.runner.state.tick.0;
            let now = self.clock;
            let next = self.runner.batch(&|| now);
            let ran = self.runner.state.tick.0 - before;
            assert!(self.runner.state.tick.0 <= end, "a batch ran past {end}");
            self.largest_batch = self.largest_batch.max(ran);
            if self.runner.compression != self.compression {
                // The simulation's own attention cap dropped it: the player raises it again.
                self.runner
                    .handle(SimControl::Compression(self.compression));
                assert_eq!(self.runner.compression, self.compression);
                self.anchor();
            }
            if self.clock >= self.next_frame {
                self.mailbox.take();
                self.next_frame = self.clock + self.frame;
            }
            let wait = if self.runner.behind {
                Duration::ZERO
            } else {
                next.saturating_duration_since(self.clock)
                    .max(MIN_BATCH_INTERVAL)
            };
            let late = self.late();
            self.clock = (self.clock + wait + late).min(deadline(&self.runner.pacer, end));
        }
    }

    fn order(&mut self, command: Command) {
        let unit = self.runner.state.player().expect("a player boat");
        self.runner
            .handle(SimControl::Order(Order { unit, command }));
    }
}

/// One game: `start`'s state run to `end` at `pace`, the player's `orders` given at their
/// ticks, saved and loaded again (through the save text, by `load`) at the `saves` ticks.
/// Returns the state's full hash before and after each load and at the end, and the most
/// ticks a batch ran. `exact`: a load must give back the saved state but for what a load
/// re-makes on purpose ([`SimState::apply_load_resets`]).
fn game(
    start: SimState,
    pace: (u32, Duration),
    orders: &[(u64, Command)],
    saves: &[u64],
    end: u64,
    load: &dyn Fn(&str) -> SimState,
    exact: bool,
) -> (Vec<u64>, u64) {
    // The escort scenario's source (the synthetic scenario's loader does not read it).
    let source = crate::saves::Source::Builtin("escort".into());
    let profile = opensh_save::SaveProfile::new("test");
    let mut stops: Vec<u64> = orders
        .iter()
        .map(|o| o.0)
        .chain(saves.iter().copied())
        .chain([end])
        .collect();
    stops.sort_unstable();
    stops.dedup();
    let mut drive = Drive::new(start, pace, Instant::now());
    let mut hashes = Vec::new();
    let mut largest = 0;
    for stop in stops {
        drive.run_to(stop);
        if saves.contains(&stop) {
            let saved = &drive.runner.state;
            hashes.push(crate::replay::full_hash(saved, None));
            let body = crate::saves::capture(saved, None).expect("a save");
            let loaded = load(&crate::saves::compose(&source, "", &body, &profile));
            if exact {
                let mut expected = saved.clone();
                expected.apply_load_resets();
                assert_eq!(
                    crate::replay::full_hash(&loaded, None),
                    crate::replay::full_hash(&expected, None),
                    "the load at tick {stop} gives the saved state back"
                );
            }
            hashes.push(crate::replay::full_hash(&loaded, None));
            largest = largest.max(drive.largest_batch);
            let (clock, draws) = (drive.clock, drive.draws);
            drive = Drive::new(loaded, pace, clock);
            drive.draws = draws;
        }
        for (_, c) in orders.iter().filter(|o| o.0 == stop) {
            drive.order(*c);
        }
    }
    assert_eq!(drive.runner.state.tick.0, end);
    hashes.push(crate::replay::full_hash(&drive.runner.state, None));
    (hashes, largest.max(drive.largest_batch))
}

/// Runs the game at every pace, without and with the saves, and checks that the hashes
/// agree at every compression and that the batches really differed in size.
fn assert_invariant(
    label: &str,
    start: &(dyn Fn() -> SimState + Sync),
    orders: &[(u64, Command)],
    saves: &[u64],
    end: u64,
    load: &(dyn Fn(&str) -> SimState + Sync),
    exact: bool,
) {
    let runs: Vec<_> = std::thread::scope(|s| {
        let handles: Vec<_> = PACES
            .iter()
            .map(|&pace| {
                s.spawn(move || {
                    let plain = game(start(), pace, orders, &[], end, load, exact);
                    let loaded = game(start(), pace, orders, saves, end, load, exact);
                    (pace.0, plain, loaded)
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let (_, (plain, _), (loaded, _)) = &runs[0];
    assert_eq!(loaded.len(), 2 * saves.len() + 1);
    for (c, (p, batch), (l, _)) in &runs {
        assert_eq!(p, plain, "{label}: ×{c} ends elsewhere than ×1");
        assert_eq!(
            l, loaded,
            "{label}: ×{c} with saves and loads differs from ×1"
        );
        eprintln!(
            "{label}: ×{c} batches of up to {batch} ticks, hash {:016x}",
            p[0]
        );
    }
    let batches: Vec<u64> = runs.iter().map(|r| r.1.1).collect();
    assert_eq!(batches[0], 1, "{label}: ×1 runs a tick per batch");
    assert!(
        batches.windows(2).all(|w| w[0] <= w[1]) && batches[3] >= 64 && batches[4] >= 256,
        "{label}: batch sizes {batches:?}"
    );
}

/// A boat and a merchant on a route: everything the test needs, no data.
fn invariance_scenario() -> SimState {
    use opensh_sim::{Body, Side, UnitClass, UnitKind, ai};
    let mut state = SimState::new(11);
    let boat = state.add_class(UnitClass {
        name: "test boat".into(),
        model: String::new(),
        params: opensh_sim::state::ClassParams::Submarine(Default::default()),
    });
    let ship = state.add_class(UnitClass {
        name: "test ship".into(),
        model: String::new(),
        params: opensh_sim::state::ClassParams::Ship(Default::default()),
    });
    state.spawn(
        "Boat",
        UnitKind::Submarine,
        Side::Axis,
        boat,
        true,
        Body::default(),
    );
    let start = glam::DVec3::new(0.0, 0.0, -3000.0);
    let merchant = state.spawn(
        "Merchant",
        UnitKind::Ship,
        Side::Allies,
        ship,
        false,
        Body {
            position: start,
            heading: 90f64.to_radians(),
            speed: 4.0,
            ..Body::default()
        },
    );
    let route = vec![
        ai::Waypoint::new(start + glam::DVec3::new(2000.0, 0.0, 0.0), 4.0),
        ai::Waypoint::new(start + glam::DVec3::new(2000.0, 0.0, 2000.0), 5.0),
    ];
    state.ai.set_route(merchant, ai::Route::new(route, 4.0));
    state
}

const TPS: u64 = TICKS_PER_SECOND as u64;

#[test]
fn outcomes_do_not_depend_on_compression_or_frame_rate() {
    use opensh_sim::EngineOrder;
    let orders = [
        (0, Command::Telegraph(EngineOrder::Full)),
        (20 * TPS, Command::Course(90f64.to_radians())),
        (50 * TPS, Command::Depth(20.0)),
        (100 * TPS, Command::Rudder(15f64.to_radians())),
        (150 * TPS, Command::Telegraph(EngineOrder::Stop)),
    ];
    let load = |text: &str| {
        let file = crate::saves::parse(text, &opensh_save::SaveProfile::new("test")).unwrap();
        let mut state = invariance_scenario();
        opensh_sim::save::restore(&mut state, &file.doc, None).unwrap();
        state
    };
    assert_invariant(
        "synthetic",
        &invariance_scenario,
        &orders,
        &[45 * TPS, 90 * TPS, 135 * TPS],
        180 * TPS,
        &load,
        true,
    );
}

/// The built-in escort scenario (an escort, a merchant and the boat) on every configured
/// set: 4 game minutes, the boat ahead standard, diving and turning.
#[test]
#[ignore]
fn real_threads_outcomes_do_not_depend_on_compression() {
    use opensh_sim::EngineOrder;
    opensh_testkit::par_sets(|set, vfs| {
        const SEED: u64 = 2;
        let start = || {
            crate::session::load_scenario(vfs, None, "escort", SEED)
                .unwrap()
                .state
        };
        let rules = crate::profile::SetRules::detect(vfs);
        let load = |text: &str| {
            let file = crate::saves::parse(text, &opensh_save::SaveProfile::new("test")).unwrap();
            crate::saves::rebuild(vfs, &rules, None, &file)
                .unwrap()
                .scenario
                .state
        };
        let orders = [
            (TPS, Command::Telegraph(EngineOrder::Standard)),
            (60 * TPS, Command::Depth(30.0)),
            (150 * TPS, Command::Rudder(15f64.to_radians())),
        ];
        assert_invariant(
            set,
            &start,
            &orders,
            &[50 * TPS, 120 * TPS, 190 * TPS],
            240 * TPS,
            &load,
            false,
        );
    });
}

/// The thread's batches on the wall clock at ×`compression` for `seconds`, the frame taking
/// every publish and the compression raised again after every cut: ticks run per wall second.
fn ticks_per_second(state: SimState, compression: u32, seconds: f64) -> f64 {
    let (_tx, rx) = mpsc::channel();
    let mailbox = Arc::new(Mailbox::default());
    let mut r = Runner::new(state, compression, false, rx, mailbox.clone());
    r.handle(SimControl::Limits(open_limits()));
    r.handle(SimControl::Compression(compression));
    r.reanchor();
    let (start, first) = (Instant::now(), r.state.tick.0);
    while start.elapsed().as_secs_f64() < seconds {
        r.batch(&Instant::now);
        mailbox.take();
        if r.compression != compression {
            r.handle(SimControl::Compression(compression));
        }
    }
    (r.state.tick.0 - first) as f64 / start.elapsed().as_secs_f64()
}

/// A bench, not a check (`documentation/simulation/performance.md`, "Transit compression"):
/// the ticks a second the thread reaches at ×8192 in open sea (the built-in slice: the boat
/// and one merchant) and in the convoy single mission (41 units), on every configured set
/// one after the other (release: `tools/test.py`).
#[test]
#[ignore]
fn real_transit_ticks_per_second() {
    const CONVOY: &str = "data/SingleMissions/English/Happy Times/happy times.mis";
    const SECONDS: f64 = 5.0;
    for (set, vfs) in opensh_testkit::data_sets() {
        for (label, mission) in [("open sea", None), ("convoy", Some(CONVOY))] {
            let Ok(scenario) = crate::session::load_scenario(&vfs, mission, "slice", 1) else {
                println!("{set} {label}: not loaded");
                continue;
            };
            let state = scenario.state;
            state.sea.prepare();
            let units = state.units.len();
            // The bare step's rate on the same state, alternately with the thread's.
            let bare = |mut state: SimState| {
                let (start, first) = (Instant::now(), state.tick.0);
                let mut events = Vec::new();
                while start.elapsed().as_secs_f64() < SECONDS {
                    events.clear();
                    step(&mut state, &[], &mut events);
                }
                (state.tick.0 - first) as f64 / start.elapsed().as_secs_f64()
            };
            let step_rate = bare(state.clone());
            let rate = ticks_per_second(state, 8192, SECONDS);
            println!(
                "{set} {label}: {units} units, {rate:.0} ticks a second at x8192 (x{:.0}); \
                 the bare step {step_rate:.0} (x{:.0})",
                rate / f64::from(TICKS_PER_SECOND),
                step_rate / f64::from(TICKS_PER_SECOND)
            );
            assert!(rate > 0.0);
        }
    }
}
