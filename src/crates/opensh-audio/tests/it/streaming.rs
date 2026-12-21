//! Streaming decode, the music player and its hand-over on the offline backend.
//! Synthetic WAV files in memory; nothing is played. The decoder threads are real, so the
//! rig waits for them to stay ahead of the render exactly as a device callback would.

use std::sync::Arc;

use opensh_audio::music::{MusicPlayer, Order, Situation};
use opensh_audio::pcm::{PcmBuffer, encode_wav};
use opensh_audio::{
    Audio, MemoryFiles, Mixer, MixerSettings, SoundBank, SoundFiles, StreamParams, VoiceId,
};
use opensh_formats::music::MusicConfig;
use opensh_formats::sdl::SoundTable;

const RATE: u32 = 48_000;

fn wav(rate: u32, samples: Vec<i16>) -> Vec<u8> {
    encode_wav(&PcmBuffer {
        sample_rate: rate,
        channels: 1,
        samples,
    })
}

fn constant(rate: u32, seconds: f32, value: i16) -> Vec<u8> {
    wav(rate, vec![value; (rate as f32 * seconds) as usize])
}

struct Rig {
    audio: Audio,
    mixer: Mixer,
    now: f32,
}

impl Rig {
    fn new(files: MemoryFiles) -> Rig {
        let files: Arc<dyn SoundFiles> = Arc::new(files);
        let listing = files.list("data/Sound");
        let bank = Arc::new(SoundBank::with_table(
            SoundTable::from_records(vec![]),
            files,
            listing,
        ));
        let (audio, mixer) = Audio::offline(
            bank,
            MixerSettings {
                sample_rate: RATE,
                ..MixerSettings::default()
            },
        );
        Rig {
            audio,
            mixer,
            now: 0.0,
        }
    }

    /// Fills the streams (the offline backend pumps them on this thread), renders the next
    /// `dt` seconds (left channel returned) and lets the audio front end and the player
    /// react.
    fn step(&mut self, dt: f32, ids: &[VoiceId], player: Option<&mut MusicPlayer>) -> Vec<f32> {
        let _ = ids;
        self.audio.pump_streams();
        let frames = (dt * RATE as f32) as usize;
        let mut buf = vec![0.0; frames * 2];
        self.mixer.render(&mut buf, 2);
        self.now += dt;
        self.audio.update(0.0);
        if let Some(p) = player {
            p.update(&mut self.audio, dt);
        }
        buf.chunks_exact(2).map(|f| f[0]).collect()
    }

    fn live_streams(&self) -> Vec<VoiceId> {
        // The player owns its voices; the tests only need "wait for whoever streams".
        (1..64)
            .map(VoiceId)
            .filter(|&id| self.audio.stream_info(id).is_some())
            .collect()
    }

    fn step_all(&mut self, dt: f32, player: &mut MusicPlayer) -> Vec<f32> {
        let ids = self.live_streams();
        self.step(dt, &ids, Some(player))
    }
}

fn config(tracks: &[(&str, &[&str])], general: &str) -> MusicConfig {
    let mut text = format!(
        "[GENERAL]\r\n{general}\r\n[STATES]\r\nStates={}\r\n",
        tracks.len()
    );
    for (i, (name, _)) in tracks.iter().enumerate() {
        text += &format!("State{}={name}\r\n", i + 1);
    }
    for (name, list) in tracks {
        text += &format!("[{name}]\r\nTracks={}\r\n", list.len());
        for (i, t) in list.iter().enumerate() {
            text += &format!("Track{}={t}\r\n", i + 1);
        }
    }
    MusicConfig::parse(text.as_bytes()).unwrap()
}

#[test]
fn a_stream_plays_once_and_reports_its_end() {
    let mut files = MemoryFiles::default();
    files.insert("data/Sound/Music/one.wav", constant(8000, 1.0, 8192));
    let mut rig = Rig::new(files);
    let id = rig
        .audio
        .play_stream("data/Sound/Music/one.wav", StreamParams::default())
        .unwrap();
    let mut peak = 0.0f32;
    let mut energy_frames = 0;
    for _ in 0..30 {
        let out = rig.step(0.05, &[id], None);
        energy_frames += out.iter().filter(|s| s.abs() > 0.1).count();
        peak = out.iter().fold(peak, |p, s| p.max(s.abs()));
    }
    assert!((peak - 0.25).abs() < 0.01, "peak {peak}");
    // One second of audio at 48 kHz (within a block of slack).
    assert!(
        (energy_frames as i32 - RATE as i32).abs() < 600,
        "{energy_frames}"
    );
    assert!(!rig.audio.is_playing(id), "ended after one pass");
    assert_eq!(rig.mixer.active_streams(), 0);
}

#[test]
fn long_render_loops_seamlessly_without_underruns() {
    // 441 Hz sine at 22.05 kHz: exactly 50 frames per period, 1 s per file pass, resampled
    // to 48 kHz. A gap or a jump at the loop point would show as a large step.
    let samples: Vec<i16> = (0..22_050)
        .map(|i| ((i as f32 / 50.0 * std::f32::consts::TAU).sin() * 16384.0) as i16)
        .collect();
    let mut files = MemoryFiles::default();
    files.insert("data/Sound/Music/sine.wav", wav(22_050, samples));
    let mut rig = Rig::new(files);
    let id = rig
        .audio
        .play_stream(
            "data/Sound/Music/sine.wav",
            StreamParams {
                looping: true,
                ..StreamParams::default()
            },
        )
        .unwrap();
    let mut last = 0.0f32;
    let mut max_step = 0.0f32;
    let mut frames = 0usize;
    // 120 s of audio: 120 passes through the loop point.
    for k in 0..2400 {
        let out = rig.step(0.05, &[id], None);
        for s in out {
            if k > 0 {
                max_step = max_step.max((s - last).abs());
            }
            last = s;
            frames += 1;
        }
    }
    let info = rig.audio.stream_info(id).unwrap();
    assert_eq!(info.underruns, 0);
    assert!(!info.decoder_ended);
    assert!(
        info.played_seconds > 119.0 * 22_050.0 / 22_050.0,
        "{info:?}"
    );
    // Amplitude 0.5 at 441 Hz / 48 kHz: largest legal step 0.5 * 2 pi * 441 / 48000 = 0.0289.
    assert!(max_step < 0.031, "max step {max_step} over {frames} frames");
}

fn two_track_rig() -> (Rig, MusicConfig) {
    let mut files = MemoryFiles::default();
    for (n, v) in [("a", 8192), ("b", 16384), ("c", 4096)] {
        files.insert(&format!("data/Sound/Music/{n}.wav"), constant(8000, 1.0, v));
    }
    files.insert("data/Sound/Music/battle.wav", constant(8000, 3.0, -8192));
    let cfg = config(
        &[
            ("NORMAL", &["a.wav", "b.wav", "c.wav"]),
            ("BATTLE", &["battle.wav"]),
        ],
        "CertainityTime=0\r\nMinDuration=0\r\nFadeTime=0.25",
    );
    (Rig::new(files), cfg)
}

/// Runs a player until `seconds` have passed and returns the sequence of tracks heard.
fn tracks_played(rig: &mut Rig, player: &mut MusicPlayer, seconds: f32) -> Vec<String> {
    let mut seq: Vec<String> = Vec::new();
    for _ in 0..(seconds / 0.05) as usize {
        rig.step_all(0.05, player);
        if let Some(t) = player.current_track()
            && seq.last().map(String::as_str) != Some(t)
        {
            seq.push(t.to_string());
        }
    }
    seq
}

#[test]
fn playlist_in_sequence_wraps() {
    let (mut rig, cfg) = two_track_rig();
    let mut player = MusicPlayer::new(cfg, 1).with_order(Order::Sequence);
    player.set_situation(Situation::Normal);
    let seq = tracks_played(&mut rig, &mut player, 5.0);
    assert!(seq.len() >= 6, "{seq:?}");
    for (i, t) in seq.iter().enumerate() {
        assert_eq!(t, ["a.wav", "b.wav", "c.wav"][i % 3], "{seq:?}");
    }
}

#[test]
fn playlist_shuffle_is_a_seeded_random_pick() {
    let run = |seed| {
        let (mut rig, cfg) = two_track_rig();
        let mut player = MusicPlayer::new(cfg, seed);
        player.set_situation(Situation::Normal);
        tracks_played(&mut rig, &mut player, 9.0)
    };
    let a = run(11);
    assert!(a.len() >= 6, "{a:?}");
    assert_eq!(a, run(11), "same seed, same order");
    assert!((12..16).any(|s| run(s) != a), "the seed changes the order");
}

#[test]
fn situation_change_waits_for_certainty_and_minimum_duration() {
    let mut files = MemoryFiles::default();
    files.insert("data/Sound/Music/calm.wav", constant(8000, 30.0, 4096));
    files.insert("data/Sound/Music/fight.wav", constant(8000, 30.0, 8192));
    files.insert("data/Sound/Music/win LOOP.wav", constant(8000, 2.0, 8192));
    let cfg = config(
        &[
            ("NORMAL", &["calm.wav"]),
            ("BATTLE", &["fight.wav"]),
            ("VICTORY", &["win LOOP.wav"]),
        ],
        "CertainityTime=0.5\r\nMinDuration=2\r\nFadeTime=0.25",
    );
    let mut rig = Rig::new(files);
    let mut player = MusicPlayer::new(cfg, 1);
    player.set_situation(Situation::Normal);
    let mut t = 0.0;
    let step = |rig: &mut Rig, player: &mut MusicPlayer, secs: f32, t: &mut f32| {
        for _ in 0..(secs / 0.05) as usize {
            rig.step_all(0.05, player);
            *t += 0.05;
        }
    };
    step(&mut rig, &mut player, 0.3, &mut t);
    assert_eq!(player.current_track(), None, "certainty time not yet over");
    step(&mut rig, &mut player, 0.5, &mut t);
    assert_eq!(player.current_track(), Some("calm.wav"));
    // Ask for battle at 0.8 s: certain at 1.3 s, but the piece must play 2 s first.
    player.set_situation(Situation::Battle);
    step(&mut rig, &mut player, 1.0, &mut t);
    assert_eq!(player.current_track(), Some("calm.wav"), "min duration");
    // MinDuration 2 is raised to FadeTime + 4 s = 4.25 s: decided at about 4.8 s.
    step(&mut rig, &mut player, 1.0, &mut t);
    assert_eq!(player.current_track(), Some("calm.wav"), "raised minimum");
    assert!(!player.is_loading());
    // Then the new track loads for 3 s: it starts at about 7.8 s.
    step(&mut rig, &mut player, 4.5, &mut t);
    assert_eq!(player.current_track(), Some("calm.wav"), "loading");
    assert!(player.is_loading());
    step(&mut rig, &mut player, 1.0, &mut t);
    assert_eq!(player.current_track(), Some("fight.wav"));
    // Victory is decided after about 4 s of the current track, then loads for 3 s (and
    // loops: name has LOOP).
    player.set_situation(Situation::Victory);
    step(&mut rig, &mut player, 3.0, &mut t);
    assert_eq!(player.current_track(), Some("fight.wav"), "4 s first");
    assert!(!player.is_loading());
    step(&mut rig, &mut player, 3.0, &mut t);
    assert_eq!(player.current_track(), Some("fight.wav"), "loading");
    assert!(player.is_loading());
    step(&mut rig, &mut player, 1.0, &mut t);
    assert_eq!(player.current_track(), Some("win LOOP.wav"));
    step(&mut rig, &mut player, 6.0, &mut t);
    assert_eq!(player.current_track(), Some("win LOOP.wav"), "loops");
    assert!(player.is_playing());
    player.stop(&mut rig.audio, 0.5);
    step(&mut rig, &mut player, 1.0, &mut t);
    assert!(!player.is_playing());
    assert_eq!(rig.mixer.active_streams(), 0);
}

#[test]
fn high_tension_waits_for_the_raised_minimum() {
    let mut files = MemoryFiles::default();
    for n in ["calm", "high"] {
        files.insert(
            &format!("data/Sound/Music/{n}.wav"),
            constant(8000, 30.0, 4096),
        );
    }
    let cfg = config(
        &[("NORMAL", &["calm.wav"]), ("HIGH TENSION", &["high.wav"])],
        "CertainityTime=0\r\nMinDuration=1\r\nFadeTime=2",
    );
    let mut rig = Rig::new(files);
    let mut player = MusicPlayer::new(cfg, 1);
    player.set_situation(Situation::Normal);
    for _ in 0..4 {
        rig.step_all(0.05, &mut player);
    }
    assert_eq!(player.current_track(), Some("calm.wav"));
    // Only victory and defeat cut in; the minimum is FadeTime + 4 s = 6 s, not MinDuration 1:
    // decided at about 6 s, started 3 s later.
    player.set_situation(Situation::HighTension);
    for _ in 0..100 {
        rig.step_all(0.05, &mut player);
    }
    assert_eq!(player.current_track(), Some("calm.wav"), "waits");
    assert!(!player.is_loading());
    for _ in 0..60 {
        rig.step_all(0.05, &mut player);
    }
    assert_eq!(player.current_track(), Some("calm.wav"), "loading");
    assert!(player.is_loading());
    for _ in 0..30 {
        rig.step_all(0.05, &mut player);
    }
    assert_eq!(player.current_track(), Some("high.wav"));
}

/// The menu track played over battle music (a mission left for the menu) stays: the
/// battle asked for before is forgotten, and a new mission's own situation takes over.
#[test]
fn a_played_file_forgets_the_situation() {
    let mut files = MemoryFiles::default();
    files.insert("data/Sound/Music/fight.wav", constant(8000, 30.0, 8192));
    files.insert("data/Sound/Music/start.wav", constant(8000, 30.0, 4096));
    files.insert("data/Sound/Music/menu LOOP.wav", constant(8000, 2.0, 4096));
    let cfg = config(
        &[("BEGIN", &["start.wav"]), ("BATTLE", &["fight.wav"])],
        "CertainityTime=0.2\r\nMinDuration=0.5\r\nFadeTime=0.25",
    );
    let mut rig = Rig::new(files);
    let mut player = MusicPlayer::new(cfg, 1);
    player.set_situation(Situation::Battle);
    tracks_played(&mut rig, &mut player, 1.0);
    assert_eq!(player.current_track(), Some("fight.wav"));
    let menu = rig.audio.bank().resolve("Music/menu LOOP.wav").unwrap();
    player.play_file(&mut rig.audio, &menu, true).unwrap();
    assert_eq!(player.situation(), None, "the battle is forgotten");
    let seq = tracks_played(&mut rig, &mut player, 5.0);
    assert_eq!(seq, [menu.as_str()], "no battle music over the menu");
    player.set_situation(Situation::Begin);
    assert_eq!(player.situation(), Some("BEGIN"));
    // The menu track has played past the minimum: decided at once, loading for 3 s.
    tracks_played(&mut rig, &mut player, 2.5);
    assert_eq!(player.current_track(), Some(menu.as_str()), "loading");
    assert!(player.is_loading());
    tracks_played(&mut rig, &mut player, 1.5);
    assert_eq!(player.current_track(), Some("start.wav"));
}

/// The next track starts at the end of the current one, at full level: no gap, no fade-in.
#[test]
fn tracks_hand_over_without_a_gap() {
    let mut files = MemoryFiles::default();
    files.insert("data/Sound/Music/a.wav", constant(8000, 2.0, 8192)); // 0.25
    files.insert("data/Sound/Music/b.wav", constant(8000, 2.0, 16384)); // 0.5
    let cfg = config(
        &[("NORMAL", &["a.wav", "b.wav"])],
        "CertainityTime=0\r\nMinDuration=0\r\nFadeTime=0.5",
    );
    let mut rig = Rig::new(files);
    let mut player = MusicPlayer::new(cfg, 1).with_order(Order::Sequence);
    player.set_situation(Situation::Normal);
    let mut levels = Vec::new();
    for _ in 0..(4.5 / 0.05) as usize {
        let out = rig.step_all(0.05, &mut player);
        levels.push(*out.last().unwrap());
    }
    let at = |s: f32| levels[(s / 0.05).round() as usize - 1];
    // Full level from the first rendered step: no fade-in.
    assert!((at(0.1) - 0.25).abs() < 0.01, "{}", at(0.1));
    assert!((at(1.75) - 0.25).abs() < 0.01, "{}", at(1.75));
    // The second track follows the first at its end: the level never drops below the
    // quieter track (a gap) nor exceeds both at full level (a spike).
    for (i, v) in levels.iter().enumerate().skip(1) {
        assert!(
            *v > 0.24 && *v < 0.76,
            "level {v} at {:.2} s: a gap or a spike",
            (i + 1) as f32 * 0.05
        );
    }
    assert!((at(2.3) - 0.5).abs() < 0.01, "{}", at(2.3));
    // Then the first again (in sequence).
    assert!((at(4.4) - 0.25).abs() < 0.01, "{}", at(4.4));
}

#[test]
fn missing_and_placeholder_tracks_are_skipped() {
    let mut files = MemoryFiles::default();
    files.insert("data/Sound/Music/real.wav", constant(8000, 30.0, 4096));
    files.insert("data/Sound/Music/Empty.wav", constant(8000, 1.0, 0));
    let cfg = config(
        &[
            ("NORMAL", &["Empty.wav", "gone.wav", "real.wav"]),
            ("JOY", &["Empty.wav"]),
        ],
        "CertainityTime=0\r\nMinDuration=0\r\nFadeTime=0.2",
    );
    let mut rig = Rig::new(files);
    let mut player = MusicPlayer::new(cfg, 3);
    player.set_situation(Situation::Normal);
    let seq = tracks_played(&mut rig, &mut player, 5.0);
    assert!(seq.iter().all(|t| t == "real.wav"), "{seq:?}");
    assert!(!seq.is_empty());
    // A situation whose set is an empty file (after the raised minimum play time and the
    // 3 s load window) fades the music out to silence.
    player.set_situation(Situation::Joy);
    tracks_played(&mut rig, &mut player, 2.8);
    assert!(player.is_playing() && player.is_loading());
    tracks_played(&mut rig, &mut player, 0.5);
    assert!(!player.is_playing());
}

#[test]
fn an_offline_mix_with_a_stream_is_the_same_every_run() {
    let samples: Vec<i16> = (0..22_050).map(|i| ((i * 37) % 20_000) as i16).collect();
    let mix = || {
        let mut files = MemoryFiles::default();
        files.insert("data/Sound/Music/a.wav", wav(22_050, samples.clone()));
        let mut rig = Rig::new(files);
        let id = rig
            .audio
            .play_stream(
                "data/Sound/Music/a.wav",
                StreamParams {
                    looping: true,
                    ..StreamParams::default()
                },
            )
            .unwrap();
        (0..60)
            .flat_map(|_| rig.step(0.05, &[id], None))
            .collect::<Vec<f32>>()
    };
    let a = mix();
    assert!(a.iter().any(|s| s.abs() > 0.1));
    assert_eq!(a, mix());
}
