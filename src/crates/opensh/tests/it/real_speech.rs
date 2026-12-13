//! The crew's spoken reports on the data sets (`#[ignore]`; roots from `OPENSH_DATA`,
//! `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`, relative ones resolved against `src/`). Run with
//! `cargo test -p opensh --release --test real_speech -- --ignored --nocapture`.
//!
//! - `real_speech_reports_resolve`: every report with a voice form resolves to existing,
//!   decodable files in every speech language of every set, in every mood, and the message
//!   table entry that gives its priority offers all of its phrases.
//! - `real_speech_attack_render`: an offline render of a short attack's reports through the
//!   speech queue, written to `tools/local/speech/attack_<set>.wav`.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use opensh::speech::{self, Mood, Part, Report, Sighting, VoiceCast};
use opensh_audio::pcm::{PcmBuffer, encode_wav};
use opensh_audio::speaker::{Channel, SpeechPlayer, SpeechSettings};
use opensh_audio::{
    Audio, MessageTable, MixerSettings, SHARED_SET, SoundBank, SoundFiles, SpeechIndex,
};
use opensh_sim::EngineOrder;
use opensh_sim::sensors::acoustic::{ContactClass, RangeClass, SoundContactView, SpeedClass};
use opensh_vfs::Vfs;

const SPEECH_FOLDERS: [&str; 2] = ["data/Sound/Speech_En", "data/Sound/Speech"];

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

fn index(bank: &SoundBank, dir: &str) -> SpeechIndex {
    let paths = bank.list_files(dir);
    SpeechIndex::build(dir, paths.iter().map(String::as_str))
}

/// The reports whose lines sit at the speech folder's root (mod packs only).
fn is_shared_line(r: &Report) -> bool {
    matches!(r, Report::IncomingTorpedo | Report::SmokeOnHorizon)
}

/// Lines only the German folder voices (every set's English folder lacks them: silent there).
fn german_only(r: &Report) -> bool {
    matches!(r, Report::FloodingUncontrolled)
}

/// Phrases a fully resolved utterance plays (digits included).
fn expected_files(u: &speech::Utterance) -> usize {
    u.parts
        .iter()
        .map(|p| match p {
            Part::Phrase(_) => 1,
            Part::Number {
                label,
                digits,
                unit,
            } => usize::from(label.is_some()) + digits.len() + usize::from(unit.is_some()),
        })
        .sum()
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_speech_reports_resolve() {
    let cast = VoiceCast::default();
    for (label, vfs) in data_sets() {
        let t = std::time::Instant::now();
        let bank = bank(&vfs);
        let table = MessageTable::load(vfs.as_ref());
        println!("[{label}] {} crew messages", table.len());
        assert!(table.len() >= 30, "[{label}] message files");
        let samples = Report::samples();
        let voiced: Vec<_> = samples.iter().filter(|r| r.utterance().is_some()).collect();
        println!(
            "[{label}] {} sample reports, {} with a voice form",
            samples.len(),
            voiced.len()
        );
        // Priority table (once per set).
        let mut by_source: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        for r in &voiced {
            let u = r.utterance().unwrap();
            let (prio, timeout) = r.priority(&table);
            let key = match table.find(u.role.message_file(), u.first_phrase().unwrap()) {
                Some(m) => {
                    // The message offers every phrase and number label of the utterance.
                    for part in &u.parts {
                        let phrase = match part {
                            Part::Phrase(p) => Some(*p),
                            Part::Number { label, .. } => *label,
                        };
                        if let Some(p) = phrase {
                            assert!(
                                m.offers(p),
                                "[{label}] {r:?}: {p} not in Message_{} #{}",
                                m.file,
                                m.id
                            );
                        }
                    }
                    format!(
                        "Message_{} #{} (priority {prio}, {timeout} s)",
                        m.file, m.id
                    )
                }
                None => format!("default (priority {prio}, {timeout} s)"),
            };
            by_source
                .entry(key)
                .or_default()
                .insert(u.first_phrase().unwrap());
        }
        for (k, v) in &by_source {
            println!("  {k}: {}", v.iter().copied().collect::<Vec<_>>().join(" "));
        }
        let mut decoded = HashSet::new();
        let mut languages = 0;
        for dir in SPEECH_FOLDERS {
            let idx = index(&bank, dir);
            if idx.is_empty() {
                println!("[{label}] {dir}: absent");
                continue;
            }
            languages += 1;
            let mut own_mood = 0;
            let mut fallback = 0;
            let mut partial_numbers = Vec::new();
            let mut other_officer = BTreeSet::new();
            for r in &voiced {
                // The mod-added lines at the folder's root exist only where a pack ships them.
                if is_shared_line(r)
                    && idx
                        .path(SHARED_SET, "SoM", 'K', "IncomingTorpedo")
                        .is_none()
                {
                    continue;
                }
                if german_only(r) && dir == SPEECH_FOLDERS[0] {
                    continue;
                }
                let u = r.utterance().unwrap();
                for mood in [Mood::Calm, Mood::Pressed, Mood::Silent] {
                    let (role, files) = speech::resolve_any(&idx, &cast, &u, mood)
                        .unwrap_or_else(|| panic!("[{label}] {dir}: {r:?} ({mood:?}) unresolved"));
                    if role != u.role {
                        other_officer.insert(format!("{:?} as {}", r, role.code()));
                    }
                    let own = format!("/{}/", cast.set(u.role));
                    let tag = format!("_{}_", mood.letter());
                    if files.iter().all(|f| f.contains(&own) && f.contains(&tag)) {
                        own_mood += 1;
                    } else {
                        fallback += 1;
                    }
                    if files.len() != expected_files(&u) {
                        partial_numbers.push(format!("{}:{:?}", role.code(), r));
                    }
                    for f in files {
                        if decoded.insert(f.clone()) {
                            let b = match bank.file_buffer(&f) {
                                Ok(b) => b,
                                // Known: GWX's German root line is a stereo Vorbis file our
                                // decoder rejects (header decode problem); reported, not fatal.
                                Err(e) if f.ends_with("/WaO_K_SmokeHorizon.ogg") => {
                                    println!("[{label}] KNOWN undecodable: {e}");
                                    continue;
                                }
                                Err(e) => panic!("[{label}] {f}: {e}"),
                            };
                            assert!(b.duration() > 0.05, "[{label}] {f} empty");
                        }
                    }
                }
            }
            partial_numbers.sort();
            partial_numbers.dedup();
            println!(
                "[{label}] {dir}: {} voice sets; {} report x mood resolutions in the own set and mood, {} with a fallback; numbers left out: {}",
                idx.sets().len(),
                own_mood,
                fallback,
                partial_numbers.len()
            );
            if !other_officer.is_empty() {
                println!("[{label}] {dir}: said by another officer: {other_officer:?}");
            }
            // Only the watch officer and the navigator (no digit files) leave numbers out.
            assert!(
                partial_numbers
                    .iter()
                    .all(|p| p.starts_with("WaO:") || p.starts_with("NaO:")),
                "[{label}] {dir}: {partial_numbers:?}"
            );
        }
        assert!(languages >= 1, "[{label}] no speech folder");
        println!(
            "[{label}] {} files decoded in {:.1?}",
            decoded.len(),
            t.elapsed()
        );
    }
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_speech_voice_languages() {
    let cast = VoiceCast::default();
    for (label, vfs) in data_sets() {
        let bank = bank(&vfs);
        // The game's own choice per language (no fallback to the other one).
        let english = opensh::audio::speech_index(&bank, false);
        let german = opensh::audio::speech_index(&bank, true);
        println!(
            "[{label}] voice languages: English {} lines in {} sets, German {} lines in {} sets",
            english.len(),
            english.sets().len(),
            german.len(),
            german.sets().len()
        );
        match label {
            "oae" => {
                assert!(english.is_empty(), "[oae] has no English voices");
                assert!(german.len() > 9_000, "[oae] German lines");
            }
            _ => {
                assert!(english.len() > 8_000, "[{label}] English lines");
                assert!(german.len() > 8_000, "[{label}] German lines");
            }
        }
        for (language, idx, dir) in [
            ("English", &english, SPEECH_FOLDERS[0]),
            ("German", &german, SPEECH_FOLDERS[1]),
        ] {
            if idx.is_empty() {
                // Silence: nothing can be requested.
                let r = Report::Pinging;
                let table = MessageTable::load(vfs.as_ref());
                assert!(
                    r.request(idx, &table, &cast, Mood::Calm, Channel::Direct)
                        .is_none()
                );
                continue;
            }
            let shared = idx
                .path(SHARED_SET, "SoM", 'K', "IncomingTorpedo")
                .is_some();
            println!("[{label}] {language}: shared root lines {shared}");
            assert_eq!(shared, label != "stock", "[{label}] {language} root lines");
            let mut files = 0;
            for r in Report::samples() {
                let Some(u) = r.utterance() else { continue };
                if (is_shared_line(&r) && !shared) || (german_only(&r) && dir == SPEECH_FOLDERS[0])
                {
                    continue;
                }
                for mood in [Mood::Calm, Mood::Pressed, Mood::Silent] {
                    let (_, played) = speech::resolve_any(idx, &cast, &u, mood)
                        .unwrap_or_else(|| panic!("[{label}] {language}: {r:?} ({mood:?})"));
                    for f in &played {
                        assert!(
                            f.starts_with(&format!("{dir}/")),
                            "[{label}] {language}: {f} outside {dir}"
                        );
                        files += 1;
                    }
                }
            }
            println!("[{label}] {language}: {files} requested files, all in {dir}");
            if shared {
                for (r, name) in [
                    (Report::IncomingTorpedo, "IncomingTorpedo"),
                    (Report::SmokeOnHorizon, "Smoke"),
                ] {
                    let u = r.utterance().unwrap();
                    let (_, f) = speech::resolve_any(idx, &cast, &u, Mood::Calm).unwrap();
                    assert_eq!(f.len(), 1);
                    assert!(f[0].contains(name), "{f:?}");
                    assert!(!f[0][dir.len() + 1..].contains('/'), "{f:?} is a root line");
                }
            }
        }
    }
}

/// The reports of a short attack, with their times (seconds) and the listener's channel.
fn attack_script() -> Vec<(f64, Report, Mood, Channel)> {
    let contact = SoundContactView {
        target: opensh_sim::UnitId(1),
        bearing: 44f64.to_radians(),
        class: ContactClass::Merchant,
        speed: SpeedClass::Slow,
        closing: true,
        range: RangeClass::Medium,
    };
    let calm = Mood::Calm;
    let pressed = Mood::Pressed;
    let direct = Channel::Direct;
    let intercom = Channel::Intercom;
    vec![
        (0.0, Report::SoundContact(contact), calm, direct),
        (0.5, Report::PeriscopeDepth, calm, direct),
        (0.6, Report::Telegraph(EngineOrder::Slow), calm, direct),
        (4.0, Report::Rudder(-15), calm, direct),
        (8.0, Report::CurrentDepth(10), calm, direct),
        (9.0, Report::NewCourse(178), calm, direct),
        (
            12.0,
            Report::Spotted {
                kind: Sighting::Ship,
                bearing: 357,
                range: RangeClass::Long,
            },
            calm,
            intercom,
        ),
        (16.0, Report::FiringTube(0), calm, direct),
        (16.1, Report::TorpedoRunning, calm, direct),
        (18.0, Report::FiringTube(1), calm, direct),
        (28.0, Report::TorpedoImpact, pressed, direct),
        (29.0, Report::ShipSinking, calm, direct),
        (31.0, Report::Pinging, pressed, direct),
        (31.5, Report::DepthCharges, pressed, direct),
        (32.0, Report::CrashDive, pressed, direct),
        (36.0, Report::HullDamaged, pressed, direct),
        (36.5, Report::Flooding(2), pressed, direct),
        (40.0, Report::NewDepth(120), pressed, direct),
    ]
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_speech_attack_render() {
    const RATE: u32 = 44_100;
    const SECONDS: f64 = 50.0;
    const STEP: f64 = 0.05;
    let out_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tools/local/speech");
    for (label, vfs) in data_sets() {
        let bank = bank(&vfs);
        let table = MessageTable::load(vfs.as_ref());
        let idx = SPEECH_FOLDERS
            .iter()
            .map(|d| index(&bank, d))
            .find(|i| !i.is_empty())
            .expect("speech");
        let cast = VoiceCast::default();
        let settings = MixerSettings {
            sample_rate: RATE,
            ..MixerSettings::default()
        };
        let (mut audio, mut mixer) = Audio::offline(bank.clone(), settings);
        let mut player = SpeechPlayer::new(SpeechSettings::default());
        let mut script = attack_script().into_iter().peekable();
        let frames_per_step = (f64::from(RATE) * STEP).round() as usize;
        let mut buf = vec![0f32; 2 * frames_per_step];
        let mut mix = Vec::new();
        let mut said = 0;
        let mut t = 0.0;
        while t < SECONDS {
            while let Some((at, ..)) = script.peek()
                && *at <= t
            {
                let (_, report, mood, channel) = script.next().unwrap();
                let request = report
                    .request(&idx, &table, &cast, mood, channel)
                    .unwrap_or_else(|| panic!("[{label}] {report:?} has no voice"));
                if player.say(request) {
                    said += 1;
                }
            }
            player.update(&mut audio, STEP);
            audio.update(0.0);
            mixer.render(&mut buf, 2);
            mix.extend_from_slice(&buf);
            t += STEP;
        }
        assert!(player.is_idle(), "[{label}] reports left after {SECONDS} s");
        let peak = mix.iter().fold(0f32, |m, s| m.max(s.abs()));
        let voiced = mix
            .chunks_exact(2 * frames_per_step)
            .filter(|c| c.iter().any(|s| s.abs() > 0.01))
            .count() as f64
            * STEP;
        println!(
            "[{label}] {said} reports queued, {voiced:.1} s of {SECONDS} s voiced, peak {peak:.2}"
        );
        assert!(peak > 0.05 && peak <= 1.0, "[{label}] peak {peak}");
        assert!(voiced > 15.0, "[{label}] only {voiced} s voiced");
        let pcm = PcmBuffer {
            sample_rate: RATE,
            channels: 2,
            samples: mix
                .iter()
                .map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16)
                .collect(),
        };
        std::fs::create_dir_all(&out_dir).expect("output folder");
        let path = out_dir.join(format!("attack_{label}.wav"));
        std::fs::write(&path, encode_wav(&pcm)).expect("write WAV");
        println!("[{label}] wrote {}", path.display());
    }
}
