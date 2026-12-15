//! Replays (`opensh::replay`) over real data: a scripted mission and a short campaign
//! patrol recorded, written to text and read back, rebuilt and played back in step; an
//! altered order is found out. Ignored by default; run from `src/` with `OPENSH_DATA`
//! (and the packs' roots for those sets):
//! `cargo test -p opensh --profile realtest --test it -- --ignored real_replay`.

use opensh::campaign::PatrolStart;
use opensh::replay::{self, Playback, RecordSpec, Recorder, Replay, Verdict};
use opensh::saves::Source;
use opensh::session::{Loaded, Session};
use opensh_save::SaveProfile;
use opensh_sim::{Command, EngineOrder};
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
