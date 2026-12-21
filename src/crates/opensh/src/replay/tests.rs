use super::*;
use opensh_sim::{Command, EngineOrder, UnitId};

fn sample() -> Replay {
    let mut start = SaveDoc::new();
    start.put_value("sim", opensh_save::json!({ "tick": 0, "seed": 7 }));
    let mut orders = BTreeMap::new();
    orders.insert(
        20,
        vec![
            Order {
                unit: UnitId(0),
                command: Command::Telegraph(EngineOrder::Full),
            },
            Order {
                unit: UnitId(0),
                command: Command::Course(0.1 + 0.2),
            },
        ],
    );
    let mut requests = BTreeMap::new();
    requests.insert(
        41,
        vec![PatrolRequest::WeatherReport, PatrolRequest::NewGrid],
    );
    let mut hashes = BTreeMap::new();
    // Two runs: 40 in a row, then one after a gap.
    for i in 1..=40u64 {
        hashes.insert(i * HASH_EVERY, (i * 2_654_435_761) as u32);
    }
    hashes.insert(50 * HASH_EVERY, 5);
    Replay {
        source: Source::Builtin("slice".into()),
        seed: 7,
        title: "Slice".into(),
        data: 0x0123_4567_89ab_cdef,
        start_tick: Tick(0),
        end_tick: Tick(50 * HASH_EVERY + 3),
        hash_every: HASH_EVERY,
        orders,
        requests,
        hashes,
        final_hash: u64::MAX,
        start,
        snapshots: BTreeMap::from([(12_000, "{\"sim\":{\"tick\":12000,\"seed\":7}}".into())]),
    }
}

/// `text` with `from` replaced (once at least).
fn edited(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "{from} in {text}");
    text.replace(from, to)
}

#[test]
fn a_replay_file_reads_back() {
    let profile = SaveProfile::new("stock");
    let r = sample();
    let text = r.compose(&profile);
    assert_eq!(Replay::parse(&text, &profile).unwrap(), r);
}

#[test]
fn other_versions_kinds_and_data_are_refused() {
    let profile = SaveProfile::new("stock");
    let text = sample().compose(&profile);
    // A newer format.
    let newer = edited(&text, "\"format\": 2", "\"format\": 3");
    assert!(matches!(
        Replay::parse(&newer, &profile),
        Err(SaveError::TooNew { .. })
    ));
    // An older one than this build reads.
    let older = edited(&text, "\"format\": 2", "\"format\": 0");
    assert!(Replay::parse(&older, &profile).is_err());
    // Another kind (a patrol save) and something else.
    let patrol = crate::saves::compose(
        &Source::Builtin("slice".into()),
        "",
        &SaveDoc::new(),
        &profile,
    );
    assert!(matches!(
        Replay::parse(&patrol, &profile),
        Err(SaveError::WrongKind { .. })
    ));
    assert!(Replay::parse("hello", &profile).is_err());
    // Other data.
    assert!(matches!(
        Replay::parse(&text, &SaveProfile::new("gwx")),
        Err(SaveError::ProfileMismatch { .. })
    ));
    // Damaged: an order that does not read, and a file cut off.
    let damaged = edited(&text, "Telegraph Full", "Telegraph Fll");
    assert!(Replay::parse(&damaged, &profile).is_err());
    assert!(Replay::parse(&text[..text.len() / 2], &profile).is_err());
}

#[test]
fn a_playback_gives_the_orders_at_their_ticks_and_finds_a_difference() {
    let r = sample();
    let mut p = Playback::new(r, 1);
    assert_eq!(
        take_news(&p.news()),
        [ReplayNews::Started { same_data: false }]
    );
    assert_eq!(p.orders_at(Tick(20)).len(), 2);
    assert!(p.orders_at(Tick(21)).is_empty());
    assert_eq!(p.requests_at(Tick(41)).len(), 2);
    let mut state = SimState::new(7);
    state.tick = Tick(HASH_EVERY);
    // The sample's hashes are made up: the first check is out of step.
    assert_eq!(p.after_tick(&state, None), None);
    assert_eq!(p.out_of_step(), Some(Tick(HASH_EVERY)));
    state.tick = p.replay().end_tick;
    assert_eq!(
        p.after_tick(&state, None),
        Some(Verdict::Diverged {
            last_in_step: Tick(0),
            at: Tick(HASH_EVERY)
        })
    );
    assert_eq!(
        take_news(&p.news()),
        [
            ReplayNews::OutOfStep(Tick(HASH_EVERY)),
            ReplayNews::Ended(p.verdict().unwrap())
        ]
    );
}

#[test]
fn window_games_record_only_when_asked() {
    use opensh_ui::settings::ReplayOptions;
    let config = std::env::temp_dir()
        .join("opensh-replay-options")
        .join("settings.ini");
    let spec = |record| {
        RecordSpec::for_game(
            ReplayOptions { record },
            Some(&config),
            Source::Builtin("slice".into()),
            SaveProfile::new("stock"),
            1,
        )
    };
    assert!(ReplayOptions::default() == ReplayOptions { record: false });
    assert!(spec(false).is_none());
    let on = spec(true).unwrap();
    assert_eq!(on.path.parent(), replays_dir(Some(&config)).as_deref());
    assert!(on.path.extension().is_some_and(|x| x == EXTENSION));
}

#[test]
fn a_recording_is_kept_so_far_under_a_safe_name() {
    let rec = Recorder {
        replay: sample(),
        path: PathBuf::from("game.replay"),
        profile: SaveProfile::new("stock"),
    };
    let mut state = SimState::new(7);
    state.tick = Tick(12_345);
    let copy = rec.so_far(&state, None);
    assert_eq!(copy.end_tick, Tick(12_345));
    assert_eq!(copy.final_hash, full_hash(&state, None));
    assert_eq!(copy.orders, rec.replay.orders, "the orders so far");
    assert_eq!(
        rec.replay.end_tick,
        sample().end_tick,
        "the recording goes on"
    );
    let dir = Path::new("replays");
    assert_eq!(
        named_path(dir, " Night / run? "),
        dir.join("Night _ run_.replay")
    );
    assert_eq!(named_path(dir, "  "), dir.join("Replay.replay"));
}

#[test]
fn the_replay_camera_goes_round_the_ships_from_the_player() {
    let u = UnitId;
    let afloat = [u(1), u(3), u(5)];
    let next = |shown| next_watched(&afloat, Some(u(3)), shown);
    assert_eq!(next(None), Some(u(3)), "another camera: the player first");
    assert_eq!(next(Some(u(3))), Some(u(1)));
    assert_eq!(next(Some(u(1))), Some(u(5)));
    assert_eq!(next(Some(u(5))), Some(u(3)), "round again");
    assert_eq!(next(Some(u(9))), Some(u(3)), "a unit gone: from the start");
    // The player's boat sunk: the others only.
    assert_eq!(
        next_watched(&[u(1), u(5)], Some(u(3)), Some(u(3))),
        Some(u(1))
    );
    assert_eq!(next_watched(&[], Some(u(3)), None), None);
}

#[test]
fn the_game_keeps_its_newest_recordings() {
    let dir = std::env::temp_dir().join(format!("opensh-replay-prune-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for i in 0..KEEP_RECORDINGS + 3 {
        std::fs::write(
            dir.join(format!("{RECORDING_PREFIX}{i:04}.{EXTENSION}")),
            "",
        )
        .unwrap();
    }
    std::fs::write(dir.join(format!("mine.{EXTENSION}")), "").unwrap();
    prune(&dir);
    let left = std::fs::read_dir(&dir).unwrap().count();
    assert_eq!(left, KEEP_RECORDINGS + 1);
    assert!(dir.join(format!("mine.{EXTENSION}")).exists());
    assert!(
        !dir.join(format!("{RECORDING_PREFIX}0000.{EXTENSION}"))
            .exists()
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_replay_of_the_first_format_reads_without_snapshots() {
    let profile = SaveProfile::new("stock");
    let mut r = sample();
    r.snapshots.clear();
    let text = edited(&r.compose(&profile), "\"format\": 2", "\"format\": 1");
    assert_eq!(Replay::parse(&text, &profile).unwrap(), r);
    assert!(
        r.snapshot_before(r.end_tick).is_none(),
        "a seek starts at the start"
    );
}

#[test]
fn a_seek_starts_from_the_last_snapshot_that_reads() {
    let mut r = sample();
    r.snapshots
        .insert(6_000, "{\"sim\":{\"tick\":6000,\"seed\":7}}".into());
    r.snapshots.insert(18_000, "{\"sim\": cut off".into());
    let at = |t: u64| r.snapshot_before(Tick(t)).map(|(t, _)| t.0);
    assert_eq!(at(5_999), None);
    assert_eq!(at(6_000), Some(6_000));
    assert_eq!(at(17_999), Some(12_000));
    assert_eq!(at(25_000), Some(12_000), "the damaged one is passed over");
    let (_, file) = r.snapshot_before(Tick(12_000)).unwrap();
    assert_eq!((file.source, file.seed), (r.source.clone(), r.seed));
    assert!(file.doc.get("sim").is_some());
    // The seek bar's seconds within the recording.
    assert_eq!(r.tick_after(0.0), r.start_tick);
    assert_eq!(r.tick_after(60.0), Tick(1_200));
    assert_eq!(r.tick_after(1e9), r.end_tick);
}

/// A boat and a merchant on a route: everything a recording needs, no data.
fn scenario() -> SimState {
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

/// [`scenario`] as a loaded game.
fn loaded(state: SimState) -> Loaded {
    Loaded {
        scenario: opensh_sim::mission::Scenario {
            state,
            start_utc: (1941, 6, 1, 12, 0, 0),
            clock_offset_h: 0,
            origin_lat_lon: (47.0, -5.0),
            title: String::new(),
            weather: Default::default(),
            report: Default::default(),
        },
        own_weather: false,
        patrol: None,
    }
}

/// The scenario rebuilt as the game rebuilds a replay's start (a load) or a snapshot (in
/// step); records which it was asked for.
fn rebuilder(
    asked: &mut Vec<Option<u64>>,
) -> impl FnMut(&Replay, Option<&PatrolFile>) -> Result<Loaded> + '_ {
    |r: &Replay, snapshot: Option<&PatrolFile>| {
        let mut state = scenario();
        match snapshot {
            Some(file) => {
                opensh_sim::save::restore_in_step(&mut state, &file.doc, None)?;
                asked.push(Some(state.tick.0));
            }
            None => {
                opensh_sim::save::restore(&mut state, &r.start, None)?;
                asked.push(None);
            }
        }
        Ok(loaded(state))
    }
}

/// [`scenario`] recorded for `end` ticks with a few helm orders, through its file text; the
/// full hash of the recorded state at each tick of `probes`.
fn recording(end: u64, probes: &[u64]) -> (Replay, Vec<u64>) {
    use opensh_sim::{Command, EngineOrder, UnitId};
    // The recording starts on a loaded state, as the playback's start is one.
    let fresh = scenario();
    let mut state = scenario();
    let doc = crate::saves::capture(&fresh, None).unwrap();
    opensh_sim::save::restore(&mut state, &doc, None).unwrap();
    let profile = SaveProfile::new("test");
    let spec = RecordSpec {
        path: PathBuf::from("unused.replay"),
        source: Source::Builtin("escort".into()),
        title: "Test".into(),
        profile: profile.clone(),
        data: 1,
    };
    let mut rec = Recorder::start(&state, None, spec).unwrap();
    let boat = UnitId(0);
    let order = |command| Order {
        unit: boat,
        command,
    };
    let script = [
        (0, Command::Telegraph(EngineOrder::Full)),
        (3_000, Command::Course(80f64.to_radians())),
        (9_000, Command::Rudder(15f64.to_radians())),
        (12_200, Command::Telegraph(EngineOrder::Slow)),
    ];
    let mut probed = Vec::new();
    let mut events = Vec::new();
    while state.tick.0 < end {
        let orders: Vec<Order> = script
            .iter()
            .filter(|(t, _)| *t == state.tick.0)
            .map(|(_, c)| order(*c))
            .collect();
        rec.record(state.tick, &orders, &[]);
        events.clear();
        opensh_sim::step(&mut state, &orders, &mut events);
        rec.after_tick(&state, None);
        if probes.contains(&state.tick.0) {
            probed.push(full_hash(&state, None));
        }
    }
    let replay = rec.finish(&state, None);
    let back = Replay::parse(&replay.compose(&profile), &profile).unwrap();
    assert_eq!(back, replay, "the file reads back, snapshots and all");
    (back, probed)
}

#[test]
fn seeking_to_a_tick_gives_the_state_playing_to_it_gives() {
    let end = 2 * SNAPSHOT_EVERY + 800;
    let (replay, recorded) = recording(end, &[5_000, 12_500]);
    assert_eq!(
        replay.snapshots.keys().copied().collect::<Vec<_>>(),
        [SNAPSHOT_EVERY, 2 * SNAPSHOT_EVERY],
        "a snapshot every {SNAPSHOT_EVERY} ticks"
    );
    // Played from the start to the tick.
    let mut asked = Vec::new();
    let mut start = rebuilder(&mut asked)(&replay, None).unwrap();
    let mut played = Playback::new(replay.clone(), 1);
    assert_eq!(run_until(&mut start, &mut played, Tick(12_500)), None);
    assert_eq!(
        full_hash(&start.scenario.state, None),
        recorded[1],
        "playing"
    );
    // Sought: from the last snapshot before it, the same state.
    for (target, from, hash) in [
        (12_500, Some(12_000), recorded[1]),
        (5_000, None, recorded[0]),
    ] {
        let mut asked = Vec::new();
        let (sought, playback) =
            seek_with(replay.clone(), 1, Tick(target), &mut rebuilder(&mut asked)).unwrap();
        assert_eq!(asked, [from], "seeking to {target}");
        assert_eq!(sought.scenario.state.tick, Tick(target));
        assert_eq!(
            full_hash(&sought.scenario.state, None),
            hash,
            "seeking to {target}"
        );
        assert_eq!(playback.out_of_step(), None);
        assert!(playback.last_in_step() <= Tick(target));
    }
    // Seeking past the end stops at the end, which is in step.
    let mut asked = Vec::new();
    let (mut sought, mut playback) = seek_with(
        replay.clone(),
        1,
        Tick(u64::MAX),
        &mut rebuilder(&mut asked),
    )
    .unwrap();
    assert_eq!(sought.scenario.state.tick, replay.end_tick);
    assert_eq!(playback.verdict(), Some(Verdict::InStep));
    assert_eq!(run_to_end(&mut sought, &mut playback), Verdict::InStep);
}

#[test]
fn an_old_replay_without_snapshots_plays_and_seeks_from_its_start() {
    let (mut replay, recorded) = recording(SNAPSHOT_EVERY + 600, &[6_300]);
    replay.snapshots.clear();
    let profile = SaveProfile::new("test");
    let old = edited(&replay.compose(&profile), "\"format\": 2", "\"format\": 1");
    let replay = Replay::parse(&old, &profile).unwrap();
    let mut asked = Vec::new();
    let mut start = rebuilder(&mut asked)(&replay, None).unwrap();
    let mut playback = Playback::new(replay.clone(), 1);
    assert_eq!(run_to_end(&mut start, &mut playback), Verdict::InStep);
    let mut asked = Vec::new();
    let (sought, playback) = seek_with(replay, 1, Tick(6_300), &mut rebuilder(&mut asked)).unwrap();
    assert_eq!(asked, [None], "from the start");
    assert_eq!(full_hash(&sought.scenario.state, None), recorded[0]);
    assert_eq!(playback.out_of_step(), None);
}

#[test]
fn taking_command_saves_the_playback_state_as_a_patrol_that_loads() {
    let (replay, _) = recording(SNAPSHOT_EVERY + 900, &[]);
    let mut asked = Vec::new();
    let (sought, _) =
        seek_with(replay.clone(), 1, Tick(6_700), &mut rebuilder(&mut asked)).unwrap();
    let state = &sought.scenario.state;
    let profile = SaveProfile::new("test");
    let text = take_command(&replay, state, None, &profile).unwrap();
    let file = crate::saves::parse(&text, &profile).expect("a patrol save");
    assert_eq!((&file.source, file.seed), (&replay.source, replay.seed));
    assert_eq!(file.title, replay.title);
    let mut back = scenario();
    opensh_sim::save::restore(&mut back, &file.doc, None).unwrap();
    // The load gives the playback's state back (but what any load re-makes).
    let mut expected = state.clone();
    expected.apply_load_resets();
    assert_eq!(state_hash(&back), state_hash(state));
    assert_eq!(full_hash(&back, None), full_hash(&expected, None));
    // A multiplayer battle's replay is not taken over.
    let mut battle = replay;
    battle.source = Source::Multiplayer(String::new());
    assert_eq!(
        take_command(&battle, state, None, &profile),
        Err(CommandRefused::Multiplayer)
    );
    // The save's name notes where it was taken.
    assert_eq!(
        command_name("Night attack", Tick(20 * 3725)),
        "Night attack (replay 1h02m05s)"
    );
    assert_eq!(command_name(" ", Tick(0)), "Replay (replay 0h00m00s)");
}

#[test]
fn the_after_action_map_follows_every_unit_over_the_replay() {
    let (replay, _) = recording(1_000, &[]);
    let mut asked = Vec::new();
    let mut start = rebuilder(&mut asked)(&replay, None).unwrap();
    let mut playback = Playback::new(replay.clone(), 1);
    let (battle, verdict) = after_action(&mut start, &mut playback);
    assert_eq!(verdict, Verdict::InStep);
    assert_eq!(battle.tracks.len(), 2, "the boat and the merchant");
    assert_eq!(battle.span, (0.0, replay.end_tick.seconds()));
    // The start and every 10 s.
    assert_eq!(battle.tracks[1].points.len(), 6);
    let outcome = battle.outcome();
    assert_eq!((outcome.sunk, outcome.charges, outcome.hits), (0, 0, 0));
}
