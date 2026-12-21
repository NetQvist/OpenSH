//! Replays (`opensh::replay`) over real data: a scripted mission and a short campaign
//! patrol recorded, written to text and read back, rebuilt and played back in step; an
//! altered order is found out; a seek matches playing to the tick and a save taken there
//! rebuilds to the playback's state; recorded engagements regenerated as balance fixtures,
//! their outcomes printed and compared with the previous run's. Ignored by default; run from
//! `src/` with `OPENSH_DATA` (and the packs' roots for those sets):
//! `cargo test -p opensh --profile realtest --test it -- --ignored real_replay`.

use opensh::campaign::PatrolStart;
use opensh::replay::{self, Playback, RecordSpec, Recorder, Replay, Verdict};
use opensh::saves::Source;
use opensh::session::{Loaded, Session};
use opensh_save::SaveProfile;
use opensh_sim::{Command, EngineOrder, Tick};
use opensh_testkit::par_sets;
use opensh_vfs::Vfs;

/// Runs `loaded` for `seconds` with `script`, recorded; the replay after a round trip
/// through its text.
fn record(vfs: &Vfs, source: Source, mut loaded: Loaded, script: &str, seconds: u64) -> Replay {
    let profile = opensh::profile::GameProfile::choose(vfs, None, None);
    replay::prepare(vfs, &profile, &mut loaded, None).unwrap();
    let mut session = Session::new(loaded.scenario).unwrap();
    session.patrol = loaded.patrol;
    let save_profile = SaveProfile::new("test");
    let spec = RecordSpec {
        path: std::path::PathBuf::new(),
        source,
        title: "test".into(),
        profile: save_profile.clone(),
        data: replay::data_fingerprint(vfs),
    };
    session.recorder = Recorder::start(&session.state, session.patrol.as_ref(), spec);
    let script = opensh::script::parse(script).unwrap();
    session.run(&script, seconds * 20, |_| 0.0);
    let recorded = session
        .recorder
        .take()
        .unwrap()
        .finish(&session.state, session.patrol.as_ref());
    let text = recorded.compose(&save_profile);
    let back = Replay::parse(&text, &save_profile).unwrap();
    assert_eq!(back, recorded, "the file reads back");
    back
}

/// Rebuilds the replay's start and plays it to the end.
fn play(vfs: &Vfs, replay: Replay) -> (Verdict, Playback) {
    let rules = opensh::profile::SetRules::detect(vfs);
    let profile = opensh::profile::GameProfile::choose(vfs, None, None);
    let mut loaded = replay::rebuild_start(vfs, &rules, &replay).unwrap();
    replay::prepare(vfs, &profile, &mut loaded, None).unwrap();
    let mut playback = Playback::new(replay, replay::data_fingerprint(vfs));
    let verdict = replay::run_to_end(&mut loaded, &mut playback);
    (verdict, playback)
}

/// The escort scenario (an escort hunting the boat with sonar and depth charges): four
/// minutes of helm, depth and a torpedo, played back in step; with the first telegraph
/// order changed it parts.
#[test]
#[ignore]
fn real_replay_scripted_mission_plays_back_in_step() {
    par_sets(|set, vfs| {
        let scenario = opensh::session::load_scenario(vfs, None, "escort", 5).unwrap();
        let loaded = Loaded {
            scenario,
            own_weather: false,
            patrol: None,
        };
        let script = "t=0:telegraph full; t=20:course 120; t=40:fire 0 bearing=30; \
                      t=60:depth 40; t=150:telegraph slow; t=200:silent on";
        let r = record(vfs, Source::Builtin("escort".into()), loaded, script, 240);
        assert!(r.hashes.len() >= 7, "{set}: {} hashes", r.hashes.len());
        assert!(!r.orders.is_empty());
        let (verdict, _) = play(vfs, r.clone());
        assert_eq!(verdict, Verdict::InStep, "{set}");

        // One order changed: the playback parts and says where.
        let mut altered = r;
        let first = altered
            .orders
            .values_mut()
            .flatten()
            .find(|o| matches!(o.command, Command::Telegraph(_)))
            .unwrap();
        first.command = Command::Telegraph(EngineOrder::Slow);
        let (verdict, _) = play(vfs, altered);
        let Verdict::Diverged { last_in_step, at } = verdict else {
            panic!("{set}: {verdict:?}");
        };
        assert!(at > last_in_step);
        eprintln!(
            "{set}: escort in step; altered: out of step at tick {}",
            at.0
        );
    });
}

/// A free campaign patrol off Brest: ten minutes recorded (traffic streams in and out),
/// played back in step.
#[test]
#[ignore]
fn real_replay_campaign_patrol_plays_back_in_step() {
    par_sets(|set, vfs| {
        let start =
            PatrolStart::parse("1941-06-01T12:00", "47.5N,5W", "SSTypeVIIC", 200.0).unwrap();
        let world = opensh::profile::SetRules::detect(vfs).world;
        let (scenario, patrol) = opensh::campaign::patrol_scenario(vfs, &start, 9, world).unwrap();
        let loaded = Loaded {
            scenario,
            own_weather: true,
            patrol: Some(patrol),
        };
        let r = record(
            vfs,
            Source::Campaign(start),
            loaded,
            "t=0:telegraph standard; t=300:depth 30; t=420:surface",
            600,
        );
        let (verdict, _) = play(vfs, r);
        assert_eq!(verdict, Verdict::InStep, "{set}");
        eprintln!("{set}: campaign patrol in step");
    });
}

/// The data set's tuning, as the window keeps it for a seek.
fn tuning(vfs: &Vfs) -> opensh_sim::tuning::Tuning {
    let profile = opensh::profile::GameProfile::choose(vfs, None, None);
    let limits = opensh::profile::CompressionLimits::load(vfs, &profile.settings);
    opensh::profile::load_tuning(vfs, &profile.settings, &limits)
}

/// Eleven minutes of the escort scenario (two snapshots): a seek past the second one gives
/// the state playing to the tick gives, and a save taken there ("take command here")
/// rebuilds to the playback's state.
#[test]
#[ignore]
fn real_replay_seek_matches_playing_and_takes_command() {
    par_sets(|set, vfs| {
        let scenario = opensh::session::load_scenario(vfs, None, "escort", 5).unwrap();
        let loaded = Loaded {
            scenario,
            own_weather: false,
            patrol: None,
        };
        let script = "t=0:telegraph full; t=20:course 120; t=40:fire 0 bearing=30; \
                      t=60:depth 40; t=330:telegraph slow; t=500:course 200";
        let r = record(vfs, Source::Builtin("escort".into()), loaded, script, 660);
        assert_eq!(
            r.snapshots.len(),
            2,
            "{set}: a snapshot every {} ticks",
            replay::SNAPSHOT_EVERY
        );
        let target = Tick(2 * replay::SNAPSHOT_EVERY + 500);
        let rules = opensh::profile::SetRules::detect(vfs);
        let profile = opensh::profile::GameProfile::choose(vfs, None, None);
        let data = replay::data_fingerprint(vfs);
        // Played from the start.
        let mut played = replay::rebuild_start(vfs, &rules, &r).unwrap();
        replay::prepare(vfs, &profile, &mut played, None).unwrap();
        let mut playback = Playback::new(r.clone(), data);
        assert_eq!(replay::run_until(&mut played, &mut playback, target), None);
        // Sought from the second snapshot.
        let (sought, sought_playback) =
            replay::seek(vfs, &rules, r.clone(), target, &tuning(vfs), None).unwrap();
        assert_eq!(sought.scenario.state.tick, target, "{set}");
        assert_eq!(sought_playback.out_of_step(), None, "{set}");
        assert_eq!(
            replay::full_hash(&sought.scenario.state, None),
            replay::full_hash(&played.scenario.state, None),
            "{set}: seeking and playing reach the same state"
        );
        // Take command: the save rebuilds to the playback's state.
        let save_profile = SaveProfile::new("test");
        let text = replay::take_command(&r, &sought.scenario.state, None, &save_profile).unwrap();
        let file = opensh::saves::parse(&text, &save_profile).unwrap();
        let back = opensh::saves::rebuild(vfs, &rules, None, &file).unwrap();
        assert_eq!(
            replay::state_hash(&back.scenario.state),
            replay::state_hash(&sought.scenario.state),
            "{set}: the save taken over is the playback's state"
        );
        eprintln!("{set}: seek to tick {} in step, command taken", target.0);
    });
}

/// One recorded engagement of the fixtures: a built-in scenario, its seed, a fixed order
/// script and how long it runs (seconds).
struct Engagement {
    name: &'static str,
    scenario: &'static str,
    seed: u64,
    script: &'static str,
    seconds: u64,
}

/// The engagements regenerated as balance fixtures (no replay file is kept in the
/// repository): an attack on the escorted merchant, the escort's hunt of a boat that runs
/// deep and silent, the boat under air attack.
const ENGAGEMENTS: [Engagement; 3] = [
    Engagement {
        name: "escort-attack",
        scenario: "escort",
        seed: 5,
        script: "t=0:telegraph standard; t=30:fire 0 bearing=0; t=40:fire 1 bearing=5; \
                 t=60:depth 30; t=300:telegraph slow",
        seconds: 600,
    },
    Engagement {
        name: "escort-evade",
        scenario: "escort",
        seed: 7,
        script: "t=0:depth 60; t=10:telegraph standard; t=120:course 200; t=200:silent on; \
                 t=400:telegraph slow",
        seconds: 600,
    },
    Engagement {
        name: "air-attack",
        scenario: "air",
        seed: 3,
        script: "t=0:telegraph full; t=120:depth 30; t=300:surface",
        seconds: 600,
    },
];

/// The recorded engagements as balance fixtures: each regenerated from its scenario and
/// script, played back in step through the after-action run, its outcome (ships sunk, the
/// boat sunk, torpedoes and hits, depth charges dropped, the boat's hull integrity) printed;
/// a change from the previous run's outcome (kept in the test build's temporary folder)
/// prints the difference. A changed outcome is reported, not failed: a rule change moves it
/// on purpose, and the output shows how.
#[test]
#[ignore]
fn real_replay_engagements_as_fixtures() {
    let kept = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("replay-fixtures");
    std::fs::create_dir_all(&kept).unwrap();
    par_sets(|set, vfs| {
        for e in &ENGAGEMENTS {
            let scenario = opensh::session::load_scenario(vfs, None, e.scenario, e.seed).unwrap();
            let loaded = Loaded {
                scenario,
                own_weather: false,
                patrol: None,
            };
            let source = Source::Builtin(e.scenario.into());
            let r = record(vfs, source, loaded, e.script, e.seconds);
            let rules = opensh::profile::SetRules::detect(vfs);
            let profile = opensh::profile::GameProfile::choose(vfs, None, None);
            let mut start = replay::rebuild_start(vfs, &rules, &r).unwrap();
            replay::prepare(vfs, &profile, &mut start, None).unwrap();
            let mut playback = Playback::new(r, replay::data_fingerprint(vfs));
            let (battle, verdict) = replay::after_action(&mut start, &mut playback);
            assert_eq!(verdict, Verdict::InStep, "{set} {}", e.name);
            let lines = battle.outcome().lines();
            eprintln!("{set} {}: {}", e.name, lines.join(" "));
            let file = kept.join(format!("{set}-{}.txt", e.name));
            if let Ok(before) = std::fs::read_to_string(&file) {
                let before: Vec<&str> = before.lines().collect();
                for (was, now) in before.iter().zip(&lines) {
                    if was != now {
                        eprintln!("{set} {}: outcome changed: {was} -> {now}", e.name);
                    }
                }
            }
            std::fs::write(&file, lines.join("\n")).unwrap();
        }
    });
}
