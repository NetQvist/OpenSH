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
    let newer = edited(&text, "\"format\": 1", "\"format\": 2");
    assert!(matches!(
        Replay::parse(&newer, &profile),
        Err(SaveError::TooNew { .. })
    ));
    // An older one than this build reads.
    let older = edited(&text, "\"format\": 1", "\"format\": 0");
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
