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
