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
    assert_eq!(step_compression(1024, true), 1024);
    assert_eq!(step_compression(32, false), 16);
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
    assert_eq!(r.ceiling, None);
    assert_eq!(r.compression, 2);
    r.handle(SimControl::Compression(1024));
    assert_eq!(r.compression, 1024);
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
