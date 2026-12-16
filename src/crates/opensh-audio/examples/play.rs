//! Browse and play the sound table of a data set.
//!
//! ```text
//! cargo run --release -p opensh-audio --example play -- --data ../assets/stock --list [prefix]
//! cargo run --release -p opensh-audio --example play -- --data ../assets/stock --sound <name>
//!     [--at X,Y,Z] [--seconds S] [--render out.wav]
//! cargo run --release -p opensh-audio --example play -- --data ../assets/stock --file <path>
//! cargo run --release -p opensh-audio --example play -- --data ../assets/stock --speech
//! cargo run --release -p opensh-audio --example play -- --data ../assets/stock --decode-all
//! ```
//!
//! `--render` writes the mix to a WAV file instead of the device (never into a data root).
//! Quiet mode (`OPENSH_QUIET=1` or `--quiet`) plays to the null output: the mixer runs in
//! real time, nothing reaches the speakers.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::Parser;
use glam::Vec3;
use opensh_audio::pcm::{PcmBuffer, encode_wav};
use opensh_audio::{Audio, Bus, MixerSettings, PlayParams, SoundBank, SoundFiles, SpeechIndex};
use opensh_vfs::Vfs;

#[derive(Parser, Debug)]
struct Args {
    /// Data root (folder containing `data/`); default `OPENSH_DATA`.
    #[arg(long)]
    data: Option<PathBuf>,
    /// List the table (optionally only names starting with a prefix).
    #[arg(long, num_args = 0..=1, default_missing_value = "")]
    list: Option<String>,
    /// Play a table sound by dotted name.
    #[arg(long)]
    sound: Option<String>,
    /// Play any file by virtual path (e.g. a voice line).
    #[arg(long)]
    file: Option<String>,
    /// Source position in metres (listener at the origin looking along -Z, right = +X).
    #[arg(long, value_delimiter = ',', allow_negative_numbers = true)]
    at: Option<Vec<f32>>,
    /// Seconds to play (default: the sound's length, 5 s for loops).
    #[arg(long)]
    seconds: Option<f32>,
    /// Render offline to this WAV file instead of playing.
    #[arg(long)]
    render: Option<PathBuf>,
    /// Summarise the crew voice lines.
    #[arg(long)]
    speech: bool,
    /// Decode every table sound once and report timings and memory.
    #[arg(long)]
    decode_all: bool,
    /// Quiet mode (also `OPENSH_QUIET=1`): play to the null output, no device.
    #[arg(long)]
    quiet: bool,
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .init();
    let args = Args::parse();
    let root = args
        .data
        .clone()
        .or_else(|| std::env::var_os("OPENSH_DATA").map(PathBuf::from))
        .context("give --data or set OPENSH_DATA")?;
    let t0 = Instant::now();
    let vfs = Arc::new(Vfs::new([root]).context("open data root")?);
    let files: Arc<dyn SoundFiles> = vfs;
    let bank = Arc::new(SoundBank::open(files)?);
    eprintln!(
        "bank: {} records ({} playable with a file) in {:?}",
        bank.defs().len(),
        bank.defs().iter().filter(|d| d.path.is_some()).count(),
        t0.elapsed()
    );

    if let Some(prefix) = &args.list {
        list(&bank, prefix);
    }
    if args.speech {
        speech(&bank);
    }
    if args.decode_all {
        decode_all(&bank);
    }
    if args.sound.is_some() || args.file.is_some() {
        play(&bank, &args)?;
    }
    Ok(())
}

fn list(bank: &SoundBank, prefix: &str) {
    let p = prefix.to_lowercase();
    println!(
        "{:<52} {:>4} {:>5} {:>6} {:>4} {:>11} {:>4} {:>4} {:>5} {:>8}  file",
        "name", "loop", "play", "vol", "3d", "radii", "dop", "cat", "prio", "bus"
    );
    for (d, r) in bank.defs().iter().zip(&bank.table().records) {
        if !d.name.to_lowercase().starts_with(&p) {
            continue;
        }
        let file = if d.is_folder {
            "[folder]".to_string()
        } else {
            d.path
                .as_deref()
                .map(|s| s.trim_start_matches("data/Sound/").to_string())
                .unwrap_or_else(|| format!("(missing: {})", r.wave_name))
        };
        println!(
            "{:<52} {:>4} {:>5} {:>6.1} {:>4} {:>5}-{:<5} {:>4.1} {:>4} {:>5} {:>8}  {}",
            d.name,
            u8::from(d.looping),
            u8::from(d.autoplay),
            r.volume,
            u8::from(d.is_3d),
            r.min_radius,
            r.max_radius,
            r.doppler_factor,
            r.category,
            r.priority,
            format!("{:?}", d.bus),
            file
        );
    }
    let mut cats: std::collections::BTreeMap<u32, Vec<&str>> = Default::default();
    for r in bank.table().sounds() {
        cats.entry(r.category).or_default().push(&r.name);
    }
    for (cat, names) in cats {
        let shown: Vec<&str> = names.iter().take(8).copied().collect();
        println!("category {cat}: {} sounds, e.g. {shown:?}", names.len());
    }
    let mut prio: std::collections::BTreeMap<u32, usize> = Default::default();
    for r in bank.table().sounds() {
        *prio.entry(r.priority).or_default() += 1;
    }
    println!("priorities: {prio:?}");
    let used: std::collections::HashSet<String> = bank
        .defs()
        .iter()
        .filter_map(|d| d.path.as_deref().map(str::to_lowercase))
        .collect();
    let unused: Vec<String> = bank
        .list_files(opensh_audio::bank::SOUND_DIR)
        .into_iter()
        .filter(|p| {
            p.matches('/').count() == 2
                && matches!(opensh_vfs::extension_of(p).as_str(), "wav" | "ogg")
                && !used.contains(&p.to_lowercase())
        })
        .map(|p| p.trim_start_matches("data/Sound/").to_string())
        .collect();
    println!(
        "top-level files no record uses ({}): {unused:?}",
        unused.len()
    );
}

fn speech(bank: &SoundBank) {
    for folder in ["data/Sound/Speech", "data/Sound/Speech_En"] {
        let listing = bank.list_files(folder);
        let idx = SpeechIndex::build(folder, listing.iter().map(String::as_str));
        if idx.is_empty() {
            continue;
        }
        println!(
            "{folder}: {} files, {} role lines, sets {:?}, roles {:?}",
            listing.len(),
            idx.len(),
            idx.sets(),
            idx.roles()
        );
    }
}

fn decode_all(bank: &SoundBank) {
    let mut seen = std::collections::HashSet::new();
    let (mut n, mut bytes, mut audio_secs, mut errors) = (0, 0usize, 0.0f64, 0);
    let mut by_kind: std::collections::BTreeMap<String, (usize, Duration, f64)> =
        Default::default();
    let t0 = Instant::now();
    for d in bank.defs() {
        let Some(path) = &d.path else { continue };
        if !seen.insert(path.to_lowercase()) {
            continue;
        }
        let t = Instant::now();
        match bank.file_buffer(path) {
            Ok(b) => {
                let dt = t.elapsed();
                n += 1;
                bytes += b.bytes();
                audio_secs += b.duration();
                let e = by_kind.entry(opensh_vfs::extension_of(path)).or_insert((
                    0,
                    Duration::ZERO,
                    0.0,
                ));
                e.0 += 1;
                e.1 += dt;
                e.2 += b.duration();
            }
            Err(e) => {
                errors += 1;
                println!("error: {e}");
            }
        }
    }
    let total = t0.elapsed();
    println!(
        "decoded {n} files ({errors} errors) in {total:?}: {audio_secs:.0} s of audio, {:.1} MiB as 16-bit",
        bytes as f64 / (1 << 20) as f64
    );
    for (ext, (count, dt, secs)) in by_kind {
        println!(
            "  .{ext}: {count} files, {dt:?}, {secs:.0} s audio → {:.0}x real time",
            secs / dt.as_secs_f64().max(1e-9)
        );
    }
    let s = bank.cache_stats();
    println!(
        "cache: {} entries, {:.1} MiB of {:.0} MiB budget",
        s.entries,
        s.bytes as f64 / (1 << 20) as f64,
        s.budget as f64 / (1 << 20) as f64
    );
}

fn play(bank: &Arc<SoundBank>, args: &Args) -> Result<()> {
    let mut params = match args.at.as_deref() {
        Some([x, y, z]) => PlayParams::at(Vec3::new(*x, *y, *z)),
        Some(_) => bail!("--at takes X,Y,Z"),
        None => PlayParams::default(),
    };
    params.force_3d = args.at.is_some();
    let (label, buffer, looping) = match (&args.sound, &args.file) {
        (Some(name), _) => {
            let id = bank
                .id(name)
                .with_context(|| format!("no sound named {name:?} (try --list)"))?;
            let def = bank.def(id).context("sound id")?;
            println!("{def:#?}");
            let t = Instant::now();
            let buf = bank.buffer(id)?;
            report(&buf, t.elapsed());
            (name.clone(), buf, def.looping)
        }
        (None, Some(path)) => {
            let t = Instant::now();
            let buf = bank.file_buffer(path)?;
            report(&buf, t.elapsed());
            (path.clone(), buf, false)
        }
        _ => bail!("give --sound or --file"),
    };
    let seconds = args.seconds.unwrap_or(if looping {
        5.0
    } else {
        buffer.duration() as f32 + 0.3
    });

    if let Some(out) = &args.render {
        let settings = MixerSettings::default();
        let (mut audio, mut mixer) = Audio::offline(bank.clone(), settings);
        start(&mut audio, args, &label, params)?;
        let frames = (seconds * settings.sample_rate as f32) as usize;
        let mut mix = vec![0.0f32; frames * 2];
        let t = Instant::now();
        // In blocks, the streams filled before each (the offline backend has no decoder
        // threads).
        for block in mix.chunks_mut(2 * 4096) {
            audio.pump_streams();
            mixer.render(block, 2);
        }
        let dt = t.elapsed();
        audio.update(0.0);
        println!(
            "rendered {seconds:.2} s in {dt:?} ({:.0}x real time)",
            seconds as f64 / dt.as_secs_f64().max(1e-9)
        );
        let pcm = PcmBuffer {
            sample_rate: settings.sample_rate,
            channels: 2,
            samples: mix.iter().map(|s| (s * 32767.0) as i16).collect(),
        };
        std::fs::write(out, encode_wav(&pcm))
            .with_context(|| format!("write {}", out.display()))?;
        println!("wrote {}", out.display());
        return Ok(());
    }

    if args.quiet || opensh_core::quiet::from_env() {
        eprintln!("audio output: null (quiet mode; no sound device opened)");
        let mut audio = Audio::null(bank.clone(), MixerSettings::default());
        let id = start(&mut audio, args, &label, params)?;
        let t0 = Instant::now();
        while t0.elapsed().as_secs_f32() < seconds && audio.is_playing(id) {
            std::thread::sleep(Duration::from_millis(20));
            audio.update(0.02);
        }
        return Ok(());
    }

    #[cfg(feature = "device")]
    {
        let (mut audio, device) =
            Audio::open_device(bank.clone(), MixerSettings::default(), Some(512))?;
        println!("{device:?}");
        let id = start(&mut audio, args, &label, params)?;
        let t0 = Instant::now();
        while t0.elapsed().as_secs_f32() < seconds {
            std::thread::sleep(Duration::from_millis(20));
            audio.update(0.02);
            if !audio.is_playing(id) {
                break;
            }
        }
        audio.stop(id, 0.2);
        std::thread::sleep(Duration::from_millis(300));
        drop(device);
    }
    #[cfg(not(feature = "device"))]
    bail!("built without the `device` feature; use --render");
    #[allow(unreachable_code)]
    Ok(())
}

fn start(
    audio: &mut Audio,
    args: &Args,
    label: &str,
    params: PlayParams,
) -> Result<opensh_audio::VoiceId> {
    Ok(match args.sound {
        Some(_) => audio.play(label, params)?,
        None => audio.play_file(label, Bus::Speech, params)?,
    })
}

fn report(buf: &PcmBuffer, took: Duration) {
    println!(
        "decoded: {} Hz, {} ch, {:.2} s, {:.1} KiB in {took:?}",
        buf.sample_rate,
        buf.channels,
        buf.duration(),
        buf.bytes() as f64 / 1024.0
    );
}
