//! Real-data tests for the sound bank, decoders and offline mixing (ADR 0004). Ignored by
//! default; run with
//! `cargo test -p opensh-audio --release -- --ignored --nocapture real_audio`.
//! Expected counts come from `notes/formats/sdl.md` and `media.md`. No sound is played.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use glam::Vec3;
use opensh_audio::{
    Audio, Listener, MixerSettings, PlayParams, SoundBank, SoundFiles, SpeechIndex,
};
use opensh_vfs::Vfs;

fn data_sets() -> Vec<(&'static str, Arc<Vfs>)> {
    let mut out = Vec::new();
    for (label, var) in [
        ("stock", "OPENSH_DATA"),
        ("oae", "OPENSH_DATA_OAE"),
        ("gwx", "OPENSH_DATA_GWX"),
    ] {
        if let Some(root) = std::env::var_os(var) {
            let mut root = PathBuf::from(root);
            if root.is_relative() {
                root = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join(root);
            }
            out.push((
                label,
                Arc::new(Vfs::new([root]).expect("data root readable")),
            ));
        }
    }
    if out.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
    out
}

fn bank(vfs: &Arc<Vfs>) -> Arc<SoundBank> {
    let files: Arc<dyn SoundFiles> = vfs.clone();
    Arc::new(SoundBank::open(files).expect("sound bank opens"))
}

#[test]
#[ignore]
fn real_audio_bank_resolves_files() {
    for (label, vfs) in data_sets() {
        let t = Instant::now();
        let bank = bank(&vfs);
        let leaves = bank.defs().iter().filter(|d| !d.is_folder).count();
        let resolved = bank.defs().iter().filter(|d| d.path.is_some()).count();
        println!(
            "[{label}] {} records, {leaves} sounds, {resolved} with a file; {:?}",
            bank.defs().len(),
            t.elapsed()
        );
        // Note: top-level + sub-folder matches.
        let expected = match label {
            "stock" => 203 + 13,
            "oae" => 293 + 13,
            _ => 237 + 13,
        };
        assert_eq!(resolved, expected, "[{label}] resolved sound files");
        for name in [
            "Sonar.Ping",
            "Torpedo.Cruise",
            "Menu.Music.Track1",
            "Ambient.Interior",
        ] {
            assert!(
                bank.get(name).and_then(|d| d.path.as_ref()).is_some(),
                "[{label}] {name}"
            );
        }
    }
}

#[test]
#[ignore]
fn real_audio_decode_wav_and_vorbis() {
    for (label, vfs) in data_sets() {
        let bank = bank(&vfs);
        // A WAV from the table.
        let ping = bank.buffer(bank.id("Sonar.Ping").unwrap()).unwrap();
        assert!(ping.frames() > 1000 && ping.channels >= 1);
        // The menu music (the table's one Vorbis entry).
        let t = Instant::now();
        let music = bank.buffer(bank.id("Menu.Music.Track1").unwrap()).unwrap();
        let took = t.elapsed();
        // Stock/GWX 44.1 kHz; OAE ships its one 22.05 kHz stereo Vorbis here (media.md).
        assert!([22_050, 44_100].contains(&music.sample_rate), "[{label}]");
        assert_eq!(music.channels, 2, "[{label}]");
        assert!(music.duration() > 10.0, "[{label}]");
        // A voice line.
        let folder = "data/Sound/Speech";
        let listing = bank.list_files(folder);
        let speech = SpeechIndex::build(folder, listing.iter().map(String::as_str));
        let sets = speech.sets();
        let line = speech
            .path(sets[0], "SoM", 'K', "Contact")
            .expect("sonar-man contact line");
        let voice = bank.file_buffer(line).unwrap();
        assert_eq!((voice.channels, voice.sample_rate), (1, 44_100));
        println!(
            "[{label}] ping {} Hz {} ch {:.2} s; menu music {} ch {:.1} s decoded in {took:?} \
             ({:.0}x real time); voice line {:.2} s; speech: {} role lines in sets {sets:?}, roles {:?}",
            ping.sample_rate,
            ping.channels,
            ping.duration(),
            music.channels,
            music.duration(),
            music.duration() / took.as_secs_f64(),
            voice.duration(),
            speech.len(),
            speech.roles(),
        );
    }
}

#[test]
#[ignore]
fn real_audio_decode_all_table_sounds() {
    for (label, vfs) in data_sets() {
        let bank = bank(&vfs);
        let mut seen = std::collections::HashSet::new();
        let (mut n, mut bytes, mut secs, mut time) = (0, 0usize, 0.0f64, Duration::ZERO);
        for d in bank.defs() {
            let Some(path) = &d.path else { continue };
            if !seen.insert(path.to_lowercase()) {
                continue;
            }
            let t = Instant::now();
            let b = bank
                .file_buffer(path)
                .unwrap_or_else(|e| panic!("[{label}] {}: {e}", d.name));
            time += t.elapsed();
            n += 1;
            bytes += b.bytes();
            secs += b.duration();
        }
        println!(
            "[{label}] decoded {n} distinct files: {secs:.0} s of audio, {:.1} MiB, in {time:?} \
             ({:.0}x real time); cache {:?}",
            bytes as f64 / (1 << 20) as f64,
            secs / time.as_secs_f64(),
            bank.cache_stats()
        );
    }
}

#[test]
#[ignore]
fn real_audio_decode_every_sound_file() {
    // Every .ogg and .wav of each set (speech, music, sea, UI ...), not only the table's.
    let mut failures = Vec::new();
    for (label, vfs) in data_sets() {
        let (mut n, mut frames) = (0usize, 0usize);
        for e in vfs.files() {
            let ext = e.extension();
            if ext != "ogg" && ext != "wav" {
                continue;
            }
            let bytes = vfs.read(&e.path).expect("readable");
            if ext == "ogg" {
                // The streaming path must open it too (and yield a first chunk).
                match opensh_audio::stream::open_source(bytes.clone(), &e.path) {
                    Ok(mut src) => {
                        let mut chunk = Vec::new();
                        if let Err(err) = src.next_chunk(&mut chunk) {
                            failures.push(format!("[{label}] {}: stream: {err}", e.path));
                        }
                    }
                    Err(err) => failures.push(format!("[{label}] {}: stream: {err}", e.path)),
                }
            }
            match opensh_audio::pcm::decode(&bytes, &e.path) {
                Ok(b) => {
                    n += 1;
                    frames += b.samples.len() / b.channels.max(1) as usize;
                }
                Err(err) => failures.push(format!("[{label}] {}: {err}", e.path)),
            }
        }
        println!("[{label}] decoded {n} .ogg/.wav files ({frames} frames)");
    }
    assert!(
        failures.is_empty(),
        "undecodable files:\n{}",
        failures.join("\n")
    );
}

#[test]
#[ignore]
fn real_audio_offline_render_deterministic() {
    let Some((label, vfs)) = data_sets().into_iter().next() else {
        return;
    };
    let bank = bank(&vfs);
    let render = || {
        let settings = MixerSettings::default();
        let (mut audio, mut mixer) = Audio::offline(bank.clone(), settings);
        audio.set_seed(7);
        audio.set_listener(Listener::default());
        let engine = audio
            .play(
                "Ship.Destroyer.Engine",
                PlayParams {
                    velocity: Vec3::new(-8.0, 0.0, 0.0),
                    ..PlayParams::at(Vec3::new(150.0, 0.0, -300.0))
                },
            )
            .unwrap();
        audio.play("Sonar.Ping", PlayParams::default()).unwrap();
        let mut out = vec![0.0f32; 2 * settings.sample_rate as usize * 2];
        let t = Instant::now();
        mixer.render(&mut out[..2 * 48_000], 2);
        audio.set_position(engine, Vec3::new(50.0, 0.0, -100.0), Vec3::ZERO);
        mixer.render(&mut out[2 * 48_000..], 2);
        let took = t.elapsed();
        audio.update(0.0);
        (out, took)
    };
    let (a, took) = render();
    let (b, _) = render();
    assert!(a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits()));
    let peak = a.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let rms = (a.iter().map(|s| s * s).sum::<f32>() / a.len() as f32).sqrt();
    // The engine is right of the listener: the right channel is louder.
    let (l, r) = a.chunks_exact(2).fold((0.0f32, 0.0f32), |(l, r), f| {
        (l + f[0].abs(), r + f[1].abs())
    });
    println!(
        "[{label}] 2 s rendered in {took:?} ({:.0}x real time); peak {peak:.3}, rms {rms:.4}, L/R {:.2}",
        2.0 / took.as_secs_f64(),
        l / r
    );
    assert!(peak > 0.01 && peak <= 1.0);
    assert!(r > l);
}

fn music_config(bank: &SoundBank) -> opensh_formats::music::MusicConfig {
    let path = bank
        .resolve("Music/music.cfg")
        .expect("music.cfg below data/Sound/Music");
    let bytes = bank.read_file(&path).expect("music.cfg readable");
    opensh_formats::music::MusicConfig::parse(&bytes).expect("music.cfg parses")
}

/// A track of the config is playable when it is not a placeholder and resolves to a file.
fn playable_tracks(bank: &SoundBank, cfg: &opensh_formats::music::MusicConfig) -> Vec<String> {
    cfg.states
        .iter()
        .flat_map(|s| s.tracks.iter())
        .filter(|t| !t.to_lowercase().starts_with("empty"))
        .filter_map(|t| bank.resolve(&format!("Music/{t}")))
        .collect()
}

#[test]
#[ignore]
fn real_audio_music_config() {
    for (label, vfs) in data_sets() {
        let bank = bank(&vfs);
        let cfg = music_config(&bank);
        let names: Vec<&str> = cfg.states.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "BEGIN",
                "NORMAL",
                "BATTLE",
                "TENSION",
                "HIGH TENSION",
                "VICTORY",
                "DEFEAT",
                "JOY"
            ],
            "[{label}]"
        );
        assert_eq!(cfg.general.certainty_time, 1.0);
        assert_eq!(cfg.general.min_duration, 20.0);
        assert_eq!(cfg.general.fade_time, 2.0);
        let counts: Vec<usize> = cfg.states.iter().map(|s| s.tracks.len()).collect();
        let playable = playable_tracks(&bank, &cfg);
        println!(
            "[{label}] tracks per state {counts:?}; {} of {} playable (resolve, not placeholder)",
            playable.len(),
            counts.iter().sum::<usize>()
        );
        match label {
            "stock" => {
                assert_eq!(counts, [3, 5, 6, 5, 5, 3, 2, 3]);
                assert_eq!(playable.len(), 32);
            }
            // Mod packs: mostly placeholders (`Empty.ogg`) and replacement files; every
            // other entry must exist.
            _ => {
                for s in &cfg.states {
                    for t in &s.tracks {
                        let placeholder = t.to_lowercase().starts_with("empty");
                        assert!(
                            placeholder || bank.resolve(&format!("Music/{t}")).is_some(),
                            "[{label}] {}: {t} missing",
                            s.name
                        );
                    }
                }
            }
        }
    }
}

/// Streams a file through the pump to its end and returns (frames, sample rate).
fn stream_all(bank: &SoundBank, path: &str) -> (usize, u32) {
    let bytes = bank.read_file(path).expect("file readable");
    let source = opensh_audio::stream::open_source(bytes, path).expect("stream opens");
    let mut s = opensh_audio::stream::open(source, false, 2.0);
    let mut samples = 0usize;
    loop {
        let step = s.pump.step();
        while s.consumer.pop().is_ok() {
            samples += 1;
        }
        if step == opensh_audio::stream::Step::Ended {
            while s.consumer.pop().is_ok() {
                samples += 1;
            }
            break;
        }
    }
    (samples / 2, s.sample_rate)
}

#[test]
#[ignore]
fn real_audio_stream_music_matches_full_decode() {
    for (label, vfs) in data_sets() {
        let bank = bank(&vfs);
        let cfg = music_config(&bank);
        let mut tracks = playable_tracks(&bank, &cfg);
        tracks.sort();
        tracks.dedup();
        let (mut secs, mut time) = (0.0f64, Duration::ZERO);
        let mut formats = std::collections::BTreeSet::new();
        for path in &tracks {
            let t = Instant::now();
            let (frames, rate) = stream_all(&bank, path);
            time += t.elapsed();
            let full = bank.file_buffer(path).unwrap();
            assert_eq!(full.sample_rate, rate, "[{label}] {path}");
            assert_eq!(full.frames(), frames, "[{label}] {path}: frames");
            formats.insert((full.sample_rate, full.channels));
            secs += frames as f64 / rate as f64;
        }
        println!(
            "[{label}] formats (rate, channels) {formats:?}; streamed {} tracks, {secs:.0} s of music in {time:?} ({:.0}x real time, \
             including the ring hand-off)",
            tracks.len(),
            secs / time.as_secs_f64().max(1e-9)
        );
    }
}

#[test]
#[ignore]
fn real_audio_mp3_gramophone() {
    for (label, vfs) in data_sets() {
        let bank = bank(&vfs);
        let files = bank.list_files("data/Sound/Gramophone");
        let mp3: Vec<&String> = files.iter().filter(|f| f.ends_with(".mp3")).collect();
        assert_eq!(mp3.len(), 1, "[{label}] one MP3 file");
        let path = mp3[0];
        let t = Instant::now();
        let buf = bank.file_buffer(path).expect("MP3 decodes");
        let took = t.elapsed();
        // MPEG-1 Layer III, 44.1 kHz stereo, 4192 frames of 1152 samples = 109.505 s (the
        // bit rate varies from frame to frame, `notes/formats/media.md`); the decoder
        // drops about 1100 samples of encoder delay.
        assert_eq!(buf.sample_rate, 44_100);
        assert_eq!(buf.channels, 2);
        assert!(
            (buf.duration() - 109.505).abs() < 0.1,
            "[{label}] {:.2} s",
            buf.duration()
        );
        let peak = buf.samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!(peak > 2000, "[{label}] not silent: {peak}");
        let (frames, rate) = stream_all(&bank, path);
        assert_eq!((frames, rate), (buf.frames(), 44_100));
        println!(
            "[{label}] MP3: {:.2} s, {} Hz, {} ch, peak {peak}, decoded in {took:?} ({:.0}x real time)",
            buf.duration(),
            buf.sample_rate,
            buf.channels,
            buf.duration() / took.as_secs_f64()
        );
    }
}

#[test]
#[ignore]
fn real_audio_music_player_offline() {
    use opensh_audio::music::{MusicPlayer, Situation};
    for (label, vfs) in data_sets() {
        let bank = bank(&vfs);
        let cfg = music_config(&bank);
        if playable_tracks(&bank, &cfg).is_empty() {
            println!("[{label}] no playable music tracks, skipped");
            continue;
        }
        let (mut audio, mut mixer) = Audio::offline(bank.clone(), MixerSettings::default());
        let mut player = MusicPlayer::new(cfg, 42);
        let mut heard = Vec::new();
        let mut peak = 0.0f32;
        let mut buf = vec![0.0f32; 2 * 2400];
        let t = Instant::now();
        // 3 minutes: normal, battle from 40 s, victory from 120 s.
        for k in 0..3600 {
            let now = k as f32 * 0.05;
            player.set_situation(match now {
                n if n < 40.0 => Situation::Normal,
                n if n < 120.0 => Situation::Battle,
                _ => Situation::Victory,
            });
            // Stay ahead like a device would: the decoder threads are real.
            let wait = Instant::now();
            while let Some(id) = player.current_voice()
                && let Some(i) = audio.stream_info(id)
                && i.played_seconds > 0.0
                && !i.decoder_ended
                && i.queued_seconds < 0.2
                && wait.elapsed() < Duration::from_secs(2)
            {
                std::thread::sleep(Duration::from_millis(1));
            }
            mixer.render(&mut buf, 2);
            peak = buf.iter().fold(peak, |p, s| p.max(s.abs()));
            audio.update(0.0);
            player.update(&mut audio, 0.05);
            if let Some(tr) = player.current_track()
                && heard.last().map(String::as_str) != Some(tr)
            {
                heard.push(tr.to_string());
            }
        }
        println!(
            "[{label}] 180 s of music rendered in {:?}; tracks: {heard:?}; peak {peak:.2}",
            t.elapsed()
        );
        assert!(peak > 0.05);
        if label == "stock" {
            assert!(heard.iter().any(|t| t.starts_with("Battle_")), "{heard:?}");
            assert!(
                heard.last().is_some_and(|t| t.starts_with("Victory_")),
                "{heard:?}"
            );
        }
    }
}

#[test]
#[ignore]
fn real_audio_hull_creak_files() {
    use opensh_audio::creaks::CreakSounds;
    for (label, vfs) in data_sets() {
        let bank = bank(&vfs);
        let sounds = CreakSounds::from_bank(&bank);
        for (i, f) in sounds.files.iter().enumerate() {
            let path = f
                .as_ref()
                .unwrap_or_else(|| panic!("[{label}] Creaks_Level{}", i + 1));
            let b = bank.file_buffer(path).unwrap();
            println!("[{label}] level {}: {:.1} s", i + 1, b.duration());
            assert!(b.frames() > 1000);
        }
    }
}

/// The crew message files parse (stock 34 messages; the mods drop two) and every phrase
/// they name has a voice line in every speech folder of the set (some voice set, some mood),
/// for its officer or, in a few holes, another officer (printed); the mods' English folders
/// lack a few of their own phrases.
#[test]
#[ignore]
fn real_audio_message_table_phrases() {
    use opensh_audio::MessageTable;
    use opensh_audio::speech::role_of_file;
    for (label, vfs) in data_sets() {
        let bank = bank(&vfs);
        let table = MessageTable::load(vfs.as_ref());
        let per_file: Vec<String> = ["CH", "NA", "RA", "SO", "WA", "WE"]
            .iter()
            .map(|f| {
                let n = table.messages().iter().filter(|m| m.file == *f).count();
                format!("{f} {n}")
            })
            .collect();
        println!(
            "[{label}] {} messages: {}",
            table.len(),
            per_file.join(", ")
        );
        let expected = if label == "stock" { 34 } else { 32 };
        assert_eq!(table.len(), expected, "[{label}]");
        for dir in ["data/Sound/Speech_En", "data/Sound/Speech"] {
            let paths = bank.list_files(dir);
            let idx = SpeechIndex::build(dir, paths.iter().map(String::as_str));
            if idx.is_empty() {
                continue;
            }
            let mut phrases = 0;
            let mut missing = Vec::new();
            let mut elsewhere = Vec::new();
            for m in table.messages() {
                let role = role_of_file(&m.file).unwrap();
                for alt in m.slots.iter().flatten() {
                    if alt.is_empty() || alt == "0" {
                        continue;
                    }
                    phrases += 1;
                    let found = idx.sets().iter().any(|s| {
                        ['K', 'P', 'S']
                            .iter()
                            .any(|mood| idx.path(*s, role, *mood, alt).is_some())
                    });
                    if found {
                        continue;
                    }
                    // A hole for this officer: another officer may have the line.
                    let other = idx.roles().into_iter().find(|(r, _)| {
                        idx.sets().iter().any(|s| {
                            ['K', 'P', 'S']
                                .iter()
                                .any(|mood| idx.path(*s, r, *mood, alt).is_some())
                        })
                    });
                    match other {
                        Some((r, _)) => elsewhere.push(format!("{role}_{alt} (as {r})")),
                        None => missing.push(format!("{role}_{alt}")),
                    }
                }
            }
            println!(
                "[{label}] {dir}: {phrases} message phrases, only for another officer: {elsewhere:?}, missing: {missing:?}"
            );
            // The mods' tables name a few phrases their English folder lacks (GWX: 3).
            assert!(
                missing.is_empty() || (label != "stock" && missing.len() <= 3),
                "[{label}] {dir}: {missing:?}"
            );
        }
    }
}
