//! Game sound on the stock data (`#[ignore]`, `OPENSH_DATA`; relative roots are resolved
//! against `src/`).

use opensh::session::{Session, load_scenario, open_vfs};
use opensh::view::View;
use opensh::{script, sea};
use opensh_audio::PcmBuffer;
use opensh_gamesound::audio::{AudioOptions, GameAudio, Output};
use opensh_gamesound::events::EventLog;
use opensh_gamesound::unit_sounds::{dsd_path, parse_dsd};
use opensh_sim::{SimEvent, SimEventKind, Snapshot};
use opensh_testkit::stock_root;

/// Sample rate of the test renders (lower than the game's to keep them light).
const RATE: u32 = 22_050;

/// Every unit and boat `.dsd` parses; the scenario units' sources are printed.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_audio_unit_sounds() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(&[root]).unwrap();
    let mut files = 0;
    let mut sources = 0;
    for e in vfs.files_with_extension("dsd") {
        let p = e.path.to_ascii_lowercase();
        if !(p.starts_with("data/sea/") || p.starts_with("data/submarine/")) {
            continue;
        }
        let s = parse_dsd(&vfs.read(&e.path).unwrap()).unwrap();
        files += 1;
        sources += s.sources.len();
    }
    println!("{files} unit dsd files, {sources} sound sources");
    assert!(files > 50);
    let scenario = load_scenario(&vfs, None, "escort", 1).unwrap();
    let snap = Snapshot::capture(&scenario.state);
    for u in &snap.units {
        let path = dsd_path(&u.model).unwrap();
        let s = parse_dsd(&vfs.read(&path).unwrap()).unwrap();
        println!(
            "{} ({}) {path}: standby {:?}",
            u.name, u.class, s.standby_rpm
        );
        for src in &s.sources {
            println!("  {} [{}] {:?}", src.name, src.identifier, src.gains);
        }
        assert!(!s.sources.is_empty());
    }
}

/// Runs a built-in scenario headless for `seconds` with the sound rendered offline (in
/// memory) from the default external camera; returns the mix and the events.
fn render(
    root: &std::path::Path,
    scenario: &str,
    script_text: &str,
    seconds: u64,
    seed: u64,
) -> (PcmBuffer, Vec<SimEvent>) {
    let vfs = open_vfs(&[root.to_path_buf()]).unwrap();
    let mut scenario = load_scenario(&vfs, None, scenario, seed).unwrap();
    let weather = sea::scenario_weather(scenario.weather, false, None);
    scenario.state.set_sea_state(sea::sea_state(&weather));
    scenario.state.sea.prepare();
    let mut session = Session::new(scenario).unwrap();
    session.log = EventLog::new(
        opensh_gamesound::messages::Messages::load(&vfs, "en"),
        Default::default(),
    );
    let output = Output::Offline {
        path: None,
        sample_rate: RATE,
    };
    // No music: its streams decode on threads (the mix would not be sample-exact).
    let options = AudioOptions {
        music: 0.0,
        ..AudioOptions::default()
    };
    let mut sound = GameAudio::open(&[root.to_path_buf()], &output, options, seed)
        .unwrap()
        .expect("the data has a sound table");
    sound.set_weather(
        weather.wind_speed,
        opensh_core::visibility::precip_level_intensity(weather.precip),
    );
    let view = View::default();
    let script = script::parse(script_text).unwrap();
    let mut observe = |snap: &Snapshot, events: &[SimEvent], log: &mut EventLog| {
        let ears = view.snapshot_ears(snap, false, |c| sound.camera_environment(c));
        sound.tick(ears, snap, events, log);
    };
    session.run_observed(&script, seconds * 20, |_| 0.0, Some(&mut observe));
    let buffer = sound.finish().unwrap().unwrap();
    (buffer, session.events)
}

/// Largest absolute sample and RMS (both channels) between two times.
fn level(b: &PcmBuffer, from: f64, to: f64) -> (f64, f64) {
    let rate = f64::from(b.sample_rate);
    let a = ((from.max(0.0) * rate) as usize * 2).min(b.samples.len());
    let z = ((to.max(0.0) * rate) as usize * 2).min(b.samples.len());
    let s = &b.samples[a..z];
    let peak = s.iter().map(|x| i32::from(*x).abs()).max().unwrap_or(0);
    let sum: f64 = s.iter().map(|x| f64::from(*x).powi(2)).sum();
    (f64::from(peak), (sum / s.len().max(1) as f64).sqrt())
}

/// The slice's 60 s: sound all the way through, and the same mix for the same seed.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_audio_slice_render() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    const SCRIPT: &str = "t=0:telegraph full; t=0:course 90; t=5:periscope; t=20:fire 0; \
                          t=30:rudder 20; t=40:telegraph stop; t=45:surface";
    let start = std::time::Instant::now();
    let (a, _) = render(&root, "slice", SCRIPT, 60, 1);
    println!("slice: 60 s of sound rendered in {:.2?}", start.elapsed());
    assert_eq!(a.frames(), 60 * RATE as usize);
    for second in 0..60 {
        let (peak, rms) = level(&a, f64::from(second), f64::from(second + 1));
        assert!(rms > 100.0, "second {second}: rms {rms:.0}, peak {peak}");
    }
    let (b, _) = render(&root, "slice", SCRIPT, 60, 1);
    assert!(a.samples == b.samples, "same seed, different mix");
}

/// The escort scenario: every depth charge is a loud peak at its detonation time. The
/// boat runs surfaced at standard for a minute (the escort 2.1 km off sights her) and then
/// crash dives: an escort that sights a boat left on the surface rams it
/// (`documentation/simulation/ai.md`, "Ramming") instead of laying charges. Dived at once,
/// she is neither seen nor heard by the detection rule and no charge falls.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_audio_escort_depth_charges() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let start = std::time::Instant::now();
    let (mix, events) = render(
        &root,
        "escort",
        "t=0:telegraph standard; t=60:crash",
        430,
        1,
    );
    println!("escort: 430 s of sound rendered in {:.2?}", start.elapsed());
    let charges: Vec<f64> = events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::DepthChargeDetonated { .. }))
        .map(|e| e.tick.seconds())
        .collect();
    assert!(!charges.is_empty(), "no depth charge in 430 s");
    let (_, quiet) = level(&mix, 300.0, 380.0);
    println!("quiet stretch rms {quiet:.0}; charges at {charges:?}");
    for t in &charges {
        let (peak, _) = level(&mix, *t, t + 1.0);
        println!("charge at {t:.2} s: peak {peak:.0}");
        assert!(
            peak > 5.0 * quiet,
            "charge at {t} s: peak {peak:.0}, quiet rms {quiet:.0}"
        );
    }
    // Before the first charge the sea is quiet: no peak like a charge.
    let (before, _) = level(&mix, charges[0] - 4.0, charges[0] - 0.1);
    let (first, _) = level(&mix, charges[0], charges[0] + 1.0);
    assert!(
        first > 1.3 * before,
        "first charge {first:.0} vs before {before:.0}"
    );
}

/// The music follows the escort scenario: the Begin track first (it starts about 3 s in), then
/// tension while the escort attacks the dived boat and high tension once her reference point is
/// below 150 m; a piece plays throughout.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_audio_music_situations() {
    use opensh_audio::music::Situation;
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(std::slice::from_ref(&root)).unwrap();
    let scenario = load_scenario(&vfs, None, "escort", 1).unwrap();
    let mut session = Session::new(scenario).unwrap();
    session.log = EventLog::new(
        opensh_gamesound::messages::Messages::load(&vfs, "en"),
        Default::default(),
    );
    let output = Output::Offline {
        path: None,
        sample_rate: RATE,
    };
    let mut sound = GameAudio::open(&[root], &output, AudioOptions::default(), 1)
        .unwrap()
        .unwrap();
    let view = View::default();
    let mut seen: Vec<(u64, Situation, Option<String>)> = Vec::new();
    let mut observe = |snap: &Snapshot, events: &[SimEvent], log: &mut EventLog| {
        let ears = view.snapshot_ears(snap, false, |c| sound.camera_environment(c));
        sound.tick(ears, snap, events, log);
        if snap.tick.0.is_multiple_of(200) {
            let (s, track) = sound.music_state(snap, snap.tick.seconds());
            seen.push((snap.tick.0 / 20, s, track));
        }
    };
    let script = script::parse("t=0:telegraph standard; t=60:crash; t=120:depth 180").unwrap();
    session.run_observed(&script, 600 * 20, |_| 0.0, Some(&mut observe));
    for (t, s, track) in &seen {
        println!("{t:>4} s {s:?} {track:?}");
    }
    // The boat runs surfaced for a minute (the escort sights her), crash dives and goes on down
    // to 180 m: tension while the escort attacks her, high tension below 150 m at the
    // reference point (`opensh_gamesound::music::HIGH_TENSION_DEPTH`).
    assert!(seen.iter().any(|(_, s, _)| *s == Situation::Tension));
    assert!(seen.iter().any(|(_, s, _)| *s == Situation::HighTension));
    let playing = seen.iter().filter(|(_, _, t)| t.is_some()).count();
    assert!(playing + 2 >= seen.len(), "{playing} of {}", seen.len());
}
