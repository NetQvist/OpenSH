//! The sound bank: the original sound table (`notes/formats/sdl.md`) resolved against the
//! files in `data/Sound/`, with lazy decoding into a size-limited cache.
//!
//! The bank is `Send + Sync` and meant to be shared by `Arc`: the game thread looks sounds
//! up and plays them, worker threads may [`SoundBank::preload`] ahead of time. Decoding
//! never happens on the audio thread.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use opensh_formats::sdl::{SoundRecord, SoundTable};
use opensh_vfs::Vfs;

use crate::AudioError;
use crate::pcm::{PcmBuffer, decode};

/// Folder of the sound files, relative to a data root.
pub const SOUND_DIR: &str = "data/Sound";
/// Default decoded-sample budget of the cache (bytes). *Our choice*: the loops and
/// one-shots in play plus recent voice lines; music streams and is not cached
/// (`documentation/game/memory.md`).
pub const DEFAULT_CACHE_BUDGET: usize = 64 << 20;

/// Read access to sound files. Implemented for [`Vfs`]; tests use [`MemoryFiles`].
pub trait SoundFiles: Send + Sync {
    /// Reads a file by virtual path (case-insensitive for the VFS).
    fn read(&self, path: &str) -> Option<Vec<u8>>;
    /// All files below a virtual directory (recursive), with their virtual paths.
    fn list(&self, dir: &str) -> Vec<String>;
}

impl SoundFiles for Vfs {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        Vfs::read(self, path).ok()
    }

    fn list(&self, dir: &str) -> Vec<String> {
        self.files_in(dir)
            .into_iter()
            .map(|e| e.path.clone())
            .collect()
    }
}

/// In-memory files (tests, tools).
#[derive(Debug, Default, Clone)]
pub struct MemoryFiles {
    /// Lower-case virtual path → (original path, bytes).
    files: HashMap<String, (String, Vec<u8>)>,
}

impl MemoryFiles {
    /// Adds a file.
    pub fn insert(&mut self, path: &str, bytes: Vec<u8>) {
        self.files
            .insert(opensh_vfs::normalise(path), (path.to_string(), bytes));
    }
}

impl SoundFiles for MemoryFiles {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.files
            .get(&opensh_vfs::normalise(path))
            .map(|(_, b)| b.clone())
    }

    fn list(&self, dir: &str) -> Vec<String> {
        let prefix = format!("{}/", opensh_vfs::normalise(dir));
        let mut v: Vec<String> = self
            .files
            .iter()
            .filter(|(k, _)| k.starts_with(&prefix))
            .map(|(_, (p, _))| p.clone())
            .collect();
        v.sort();
        v
    }
}

/// Mixer bus a sound plays on: OpenSH's mix groups, each with its own linear gain (the
/// options screen's General, Music, FX and Speech dials, ambience ours; the time
/// compression's shares, the ducking). The table's own channels are [`Category`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bus {
    /// Sound effects (default).
    Effects = 0,
    /// Crew voice lines.
    Speech = 1,
    /// Music.
    Music = 2,
    /// Background loops: sea, wind, rain, interior hum.
    Ambience = 3,
}

impl Bus {
    /// Number of buses.
    pub const COUNT: usize = 4;
    /// All buses in index order.
    pub const ALL: [Bus; Bus::COUNT] = [Bus::Effects, Bus::Speech, Bus::Music, Bus::Ambience];

    /// The bus for a table record: `Category` 0 (music) → music, 2 (ambience: the
    /// `Ambient.*` sea, interior and hydrophone beds) → ambience, 3 (speech) → speech; other
    /// records by name (*ours*): `Music.*` and `Menu.Music.*` → music, `Ambient.*` →
    /// ambience, everything else (the menu's and all the effects channels) effects.
    pub fn for_record(r: &SoundRecord) -> Bus {
        let name = r.name.to_ascii_lowercase();
        match r.category {
            0 => Bus::Music,
            2 => Bus::Ambience,
            3 => Bus::Speech,
            _ if name.starts_with("music.") || name.starts_with("menu.music.") => Bus::Music,
            _ if name.starts_with("ambient.") => Bus::Ambience,
            _ => Bus::Effects,
        }
    }
}

/// The table's `Category`: the channel a record plays on (*reference* meanings). Each
/// channel has its own volume level, which with the master level multiplies the record's
/// level before the decibel conversion (`Mixer`: `Command::SetCategoryLevel`,
/// [`level_factor_gain`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    /// 0: music.
    Music = 0,
    /// 1: the menus.
    Menu = 1,
    /// 2: ambience (the background beds).
    Ambience = 2,
    /// 3: speech.
    Speech = 3,
    /// 4: the main effects (the table's default).
    Effects = 4,
    /// 5: secondary effects (fires, flares).
    SecondaryEffects = 5,
    /// 6: the first of four further effects channels (the OAE water splashes).
    Effects6 = 6,
    /// 7: further effects.
    Effects7 = 7,
    /// 8: further effects.
    Effects8 = 8,
    /// 9: further effects.
    Effects9 = 9,
}

impl Category {
    /// Number of channels.
    pub const COUNT: usize = 10;
    /// All channels in index (category number) order.
    pub const ALL: [Category; Category::COUNT] = [
        Category::Music,
        Category::Menu,
        Category::Ambience,
        Category::Speech,
        Category::Effects,
        Category::SecondaryEffects,
        Category::Effects6,
        Category::Effects7,
        Category::Effects8,
        Category::Effects9,
    ];

    /// The channel of a table `Category` number; a number past 9 plays on the main effects
    /// (*ours*).
    pub fn of_number(n: u32) -> Category {
        usize::try_from(n)
            .ok()
            .and_then(|i| Category::ALL.get(i).copied())
            .unwrap_or(Category::Effects)
    }

    /// The channel of a sound played without a table record (a voice line, a stream) on
    /// `bus`.
    pub fn of_bus(bus: Bus) -> Category {
        match bus {
            Bus::Music => Category::Music,
            Bus::Ambience => Category::Ambience,
            Bus::Speech => Category::Speech,
            Bus::Effects => Category::Effects,
        }
    }
}

/// Index of a record in the bank's table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SoundId(pub u32);

/// A table record in engine terms.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundDef {
    /// Dotted record name.
    pub name: String,
    /// Resolved virtual path of the file, `None` for folders, placeholders and files the
    /// data set does not ship.
    pub path: Option<String>,
    /// Folder node (not playable).
    pub is_folder: bool,
    /// Loops until stopped.
    pub looping: bool,
    /// The table's `Play` flag (Likely: start automatically with its owner).
    pub autoplay: bool,
    /// Volume level 0..1 on the table's scale (`Volume / 100`): what the game's volume
    /// factors multiply before the level is heard ([`level_gain`]).
    pub level: f32,
    /// Linear gain of [`Self::level`] ([`level_gain`]: 1 at full volume, 9.4 dB lower per
    /// tenth of the scale).
    pub gain: f32,
    /// The table's `VolumeVar / 100`. Read but not applied: the game never varies a
    /// sound's volume per play (only its pitch, [`Self::pitch_var`]).
    pub gain_var: f32,
    /// Playback-rate factor.
    pub pitch: f32,
    /// Random pitch variation, ± per play.
    pub pitch_var: f32,
    /// Positional.
    pub is_3d: bool,
    /// Doppler strength 0..1.
    pub doppler: f32,
    /// Attenuation start, metres.
    pub min_radius: f32,
    /// Inaudible beyond, metres.
    pub max_radius: f32,
    /// Bus.
    pub bus: Bus,
    /// The table's `Category`.
    pub category: Category,
    /// The table's `Priority` (1 or 128 in the data). Not used: it is no importance. Its
    /// one meaning (*reference*: a still source without Doppler refreshed only every
    /// 2^`Priority` frames) is a saving of work OpenSH does not need, refreshing every
    /// source every frame; voice stealing goes by loudness (`Mixer`, `OneShotLimiter`).
    pub priority: u32,
    /// Start delay, seconds.
    pub delay: f32,
}

impl SoundDef {
    /// Converts a table record; `path` is the resolved file.
    pub fn from_record(r: &SoundRecord, path: Option<String>) -> SoundDef {
        let level = (r.volume / 100.0).clamp(0.0, 1.0);
        SoundDef {
            name: r.name.clone(),
            path,
            is_folder: r.is_folder,
            looping: r.looping,
            autoplay: r.play,
            level,
            gain: level_gain(level),
            gain_var: (r.volume_var / 100.0).clamp(0.0, 1.0),
            pitch: if r.pitch > 0.0 { r.pitch } else { 1.0 },
            pitch_var: r.pitch_var.max(0.0),
            is_3d: r.is_3d,
            doppler: r.doppler_factor.clamp(0.0, 4.0),
            min_radius: r.min_radius.max(0.0),
            max_radius: r.max_radius.max(r.min_radius).max(0.0),
            bus: Bus::for_record(r),
            category: Category::of_number(r.category),
            priority: r.priority,
            delay: r.delay.max(0.0),
        }
    }
}

/// Decibels per whole volume scale: the game hears a volume level straight in decibels,
/// 0.94 dB per point of its 0..100 scale.
pub const LEVEL_SPAN_DB: f32 = 94.0;

/// Linear gain of a volume level 0..1 on the table's scale (the product of the table's
/// `Volume / 100` and the game's own volume factors): full level is gain 1, every point
/// below it 0.94 dB lower (level 0.9 is −9.4 dB, 0.5 is −47 dB), and level 0 is silence.
pub fn level_gain(level: f32) -> f32 {
    if level.is_nan() || level <= 0.0 {
        return 0.0;
    }
    let db = LEVEL_SPAN_DB * (level.min(1.0) - 1.0);
    10f32.powf(db / 20.0)
}

/// The gain on top of a table record's own ([`SoundDef::gain`]) that a game volume factor
/// `factor` gives: the factor multiplies the record's level before it is heard, so the
/// result is `level_gain(level × factor) / level_gain(level)` (1 for a silent record).
pub fn factor_gain(level: f32, factor: f32) -> f32 {
    let own = level_gain(level);
    if own <= 0.0 {
        return if factor > 0.0 { 1.0 } else { 0.0 };
    }
    level_gain(level * factor.max(0.0)) / own
}

/// The volume level 0..1 a linear gain stands for: the inverse of [`level_gain`] (a gain
/// above 1 gives a level above 1; silence 0).
pub fn gain_level(gain: f32) -> f32 {
    if gain.is_nan() || gain <= 0.0 {
        return 0.0;
    }
    1.0 + 20.0 * gain.log10() / LEVEL_SPAN_DB
}

/// The gain a level factor `factor` (a channel's level × the master's) gives on top of a
/// voice heard at linear `gain`: the factor multiplies the level that gain stands for
/// ([`gain_level`]) before the decibel conversion, `10^(0.94 × level × (factor − 1) / 20)`
/// (1 at factor 1, silence at factor 0 or below).
pub fn level_factor_gain(gain: f32, factor: f32) -> f32 {
    if factor.is_nan() || factor <= 0.0 {
        return 0.0;
    }
    // At full level (every channel unless set) nothing to work out.
    if (factor - 1.0).abs() <= f32::EPSILON {
        return 1.0;
    }
    let level = gain_level(gain);
    if level <= 0.0 {
        return 1.0;
    }
    10f32.powf(LEVEL_SPAN_DB * level * (factor - 1.0) / 20.0)
}

#[derive(Debug, Default)]
struct Cache {
    entries: HashMap<String, (Arc<PcmBuffer>, u64)>,
    bytes: usize,
    tick: u64,
}

/// Cache statistics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CacheStats {
    /// Decoded files held.
    pub entries: usize,
    /// Sample bytes held.
    pub bytes: usize,
    /// Byte budget.
    pub budget: usize,
}

/// Sound table + file index + decode cache.
pub struct SoundBank {
    table: SoundTable,
    defs: Vec<SoundDef>,
    files: Arc<dyn SoundFiles>,
    /// Lower-case file name → virtual path, for files under `data/Sound`.
    by_file_name: HashMap<String, String>,
    /// Normalised virtual path → virtual path, for files under `data/Sound`.
    by_path: HashMap<String, String>,
    /// Variant key (see [`variant_key`]) → paths, sorted.
    by_variant: HashMap<String, Vec<String>>,
    cache: Mutex<Cache>,
    budget: usize,
}

impl std::fmt::Debug for SoundBank {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoundBank")
            .field("sounds", &self.defs.len())
            .field("files", &self.by_file_name.len())
            .field("cache", &self.cache_stats())
            .finish()
    }
}

impl SoundBank {
    /// Opens the bank of a data set: finds the one `.sdl` file under `data/Sound` (by
    /// extension) and indexes the sound files.
    pub fn open(files: Arc<dyn SoundFiles>) -> Result<SoundBank, AudioError> {
        let listing = files.list(SOUND_DIR);
        let table_path = listing
            .iter()
            .filter(|p| opensh_vfs::extension_of(p) == "sdl")
            .min_by_key(|p| p.matches('/').count())
            .ok_or(AudioError::NoTable)?;
        let bytes = files.read(table_path).ok_or(AudioError::NoTable)?;
        let table = SoundTable::parse(&bytes)?;
        Ok(SoundBank::with_table(table, files, listing))
    }

    /// Builds a bank from a parsed table and a listing of the files under `data/Sound`.
    pub fn with_table(
        table: SoundTable,
        files: Arc<dyn SoundFiles>,
        listing: Vec<String>,
    ) -> SoundBank {
        // File-name index; the shallowest path wins (top-level files over sub-folders).
        let mut by_file_name: HashMap<String, String> = HashMap::new();
        let mut by_path = HashMap::with_capacity(listing.len());
        let mut by_variant: HashMap<String, Vec<String>> = HashMap::new();
        for path in listing {
            by_path.insert(opensh_vfs::normalise(&path), path.clone());
            if let Some(key) = variant_key(&path) {
                by_variant.entry(key).or_default().push(path.clone());
            }
            let name = path.rsplit('/').next().unwrap_or(&path).to_lowercase();
            let depth = path.matches('/').count();
            match by_file_name.get(&name) {
                Some(old) if old.matches('/').count() <= depth => {}
                _ => {
                    by_file_name.insert(name, path);
                }
            }
        }
        let mut bank = SoundBank {
            defs: Vec::new(),
            table,
            files,
            by_file_name,
            by_path,
            by_variant,
            cache: Mutex::new(Cache::default()),
            budget: DEFAULT_CACHE_BUDGET,
        };
        bank.defs = bank
            .table
            .records
            .iter()
            .map(|r| {
                let path = if r.is_folder {
                    None
                } else {
                    bank.resolve(&r.wave_name)
                };
                SoundDef::from_record(r, path)
            })
            .collect();
        bank
    }

    /// Sets the decoded-sample budget in bytes (default [`DEFAULT_CACHE_BUDGET`]).
    pub fn with_budget(mut self, bytes: usize) -> SoundBank {
        self.budget = bytes;
        self
    }

    /// Resolves a `WaveName` (or any path relative to `data/Sound`) to a virtual path:
    /// first as given below `data/Sound`, then by file name anywhere below it.
    pub fn resolve(&self, wave_name: &str) -> Option<String> {
        let rel = wave_name.trim().replace('\\', "/");
        if rel.is_empty() {
            return None;
        }
        let direct = opensh_vfs::normalise(&format!("{SOUND_DIR}/{rel}"));
        if let Some(p) = self.by_path.get(&direct) {
            return Some(p.clone());
        }
        let name = rel.rsplit('/').next().unwrap_or(&rel).to_lowercase();
        self.by_file_name.get(&name).cloned()
    }

    /// The parsed table.
    pub fn table(&self) -> &SoundTable {
        &self.table
    }

    /// All definitions, in table order (index = [`SoundId`]).
    pub fn defs(&self) -> &[SoundDef] {
        &self.defs
    }

    /// Id of a record by dotted name (case-insensitive).
    pub fn id(&self, name: &str) -> Option<SoundId> {
        self.table.find(name).map(|i| SoundId(i as u32))
    }

    /// Definition by id.
    pub fn def(&self, id: SoundId) -> Option<&SoundDef> {
        self.defs.get(id.0 as usize)
    }

    /// Definition by name.
    pub fn get(&self, name: &str) -> Option<&SoundDef> {
        self.id(name).and_then(|id| self.def(id))
    }

    /// Numbered variants of a sound file: files in the same folder whose name differs only
    /// in a trailing number (e.g. `Seagull_0` .. `Seagull_6`, `Creaks_Level1` ..
    /// `Creaks_Level4`), sorted by that number, including the file itself. The data ships such series of
    /// which the table names only one; that the original picks among them is a guess.
    pub fn variants(&self, path: &str) -> Vec<String> {
        let mut v = variant_key(path)
            .and_then(|k| self.by_variant.get(&k).cloned())
            .unwrap_or_else(|| vec![path.to_string()]);
        v.sort_by_key(|p| (trailing_number(p), p.to_lowercase()));
        v
    }

    /// Ids of playable sounds below a dotted prefix (e.g. `Torpedo`), in table order.
    pub fn ids_under(&self, prefix: &str) -> Vec<SoundId> {
        let p = prefix.to_lowercase();
        self.defs
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                let n = d.name.to_lowercase();
                !d.is_folder
                    && (n == p || (n.starts_with(&p) && n.as_bytes().get(p.len()) == Some(&b'.')))
            })
            .map(|(i, _)| SoundId(i as u32))
            .collect()
    }

    /// Decoded samples of a record (from the cache or decoded now).
    pub fn buffer(&self, id: SoundId) -> Result<Arc<PcmBuffer>, AudioError> {
        let def = self
            .def(id)
            .ok_or_else(|| AudioError::UnknownSound(format!("#{}", id.0)))?;
        let path = def.path.as_deref().ok_or_else(|| AudioError::NoFile {
            name: def.name.clone(),
            wave: self.table.records[id.0 as usize].wave_name.clone(),
        })?;
        self.file_buffer(path)
    }

    /// Decoded samples of any file by virtual path (e.g. a crew voice line).
    pub fn file_buffer(&self, path: &str) -> Result<Arc<PcmBuffer>, AudioError> {
        let key = opensh_vfs::normalise(path);
        {
            let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            cache.tick += 1;
            let tick = cache.tick;
            if let Some((buf, used)) = cache.entries.get_mut(&key) {
                *used = tick;
                return Ok(buf.clone());
            }
        }
        // Decode outside the lock so other threads are not held up.
        let bytes = self
            .files
            .read(path)
            .ok_or_else(|| AudioError::FileNotFound(path.to_string()))?;
        let buf = Arc::new(decode(&bytes, path)?);
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.tick += 1;
        let tick = cache.tick;
        if let Some((existing, used)) = cache.entries.get_mut(&key) {
            *used = tick;
            return Ok(existing.clone());
        }
        cache.bytes += buf.bytes();
        cache.entries.insert(key.clone(), (buf.clone(), tick));
        // Evict least recently used entries (never the one just added).
        while cache.bytes > self.budget && cache.entries.len() > 1 {
            let Some(oldest) = cache
                .entries
                .iter()
                .filter(|(k, _)| **k != key)
                .min_by_key(|(_, (_, used))| *used)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some((b, _)) = cache.entries.remove(&oldest) {
                cache.bytes -= b.bytes();
            }
        }
        Ok(buf)
    }

    /// Decodes sounds ahead of use (call from a worker thread). Errors are logged.
    pub fn preload(&self, ids: impl IntoIterator<Item = SoundId>) {
        for id in ids {
            if let Err(e) = self.buffer(id) {
                tracing::debug!(error = %e, "preload skipped");
            }
        }
    }

    /// Cache statistics.
    pub fn cache_stats(&self) -> CacheStats {
        let cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        CacheStats {
            entries: cache.entries.len(),
            bytes: cache.bytes,
            budget: self.budget,
        }
    }

    /// Raw bytes of a file by virtual path (for streaming decoders).
    pub fn read_file(&self, path: &str) -> Option<Vec<u8>> {
        self.files.read(path)
    }

    /// Lists files under a virtual directory (e.g. a speech folder).
    pub fn list_files(&self, dir: &str) -> Vec<String> {
        self.files.list(dir)
    }
}

/// The number at the end of a file stem (`u32::MAX` if none).
fn trailing_number(path: &str) -> u32 {
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = opensh_vfs::without_extension(file);
    let digits = stem.len() - stem.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    stem[stem.len() - digits..].parse().unwrap_or(u32::MAX)
}

/// `dir/stem-without-trailing-digits.ext`, lower case; `None` if the stem has no trailing
/// digits.
fn variant_key(path: &str) -> Option<String> {
    let norm = opensh_vfs::normalise(path);
    let (dir, file) = norm.rsplit_once('/').unwrap_or(("", &norm));
    let (stem, ext) = file.rsplit_once('.').unwrap_or((file, ""));
    let base = stem.trim_end_matches(|c: char| c.is_ascii_digit());
    if base.len() == stem.len() || base.is_empty() {
        return None;
    }
    let base = base.trim_end_matches(['_', ' ']);
    Some(format!("{dir}/{base}.{ext}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pcm::encode_wav;
    use opensh_formats::sdl::SoundRecord;

    pub(crate) fn wav(frames: usize) -> Vec<u8> {
        encode_wav(&PcmBuffer {
            sample_rate: 8000,
            channels: 1,
            samples: (0..frames).map(|i| (i % 100) as i16 * 100).collect(),
        })
    }

    fn bank(budget: usize) -> SoundBank {
        let mut files = MemoryFiles::default();
        files.insert("data/Sound/top.wav", wav(1000));
        files.insert("data/Sound/Menu/click.wav", wav(500));
        files.insert("data/Sound/Gull_0.wav", wav(10));
        files.insert("data/Sound/Gull_12.wav", wav(10));
        files.insert("data/Sound/Gull 3.wav", wav(10));
        files.insert("data/Sound/Menu/Gull_1.wav", wav(10));
        files.insert("data/Sound/Music/Track.ogg", b"OggS broken".to_vec());
        let rec = |name: &str, wave: &str, cat: u32| SoundRecord {
            name: name.into(),
            wave_name: wave.into(),
            category: cat,
            ..SoundRecord::default()
        };
        let mut folder = rec("Ambient", "sample.wav", 4);
        folder.is_folder = true;
        let table = SoundTable::from_records(vec![
            folder,
            rec("Ambient.Sea", "TOP.WAV", 4),
            rec("Menu.Click", "click.wav", 4),
            rec("Menu.Music", "Music\\Track.ogg", 0),
            rec("Speech.Gone", "missing.wav", 3),
        ]);
        let files: Arc<dyn SoundFiles> = Arc::new(files);
        let listing = files.list(SOUND_DIR);
        SoundBank::with_table(table, files, listing).with_budget(budget)
    }

    #[test]
    fn volume_levels_are_heard_in_decibels() {
        // Full level is gain 1; every point below it 0.94 dB lower; 0 is silence.
        assert_eq!(level_gain(1.0), 1.0);
        assert_eq!(level_gain(2.0), 1.0);
        assert_eq!(level_gain(0.0), 0.0);
        assert_eq!(level_gain(f32::NAN), 0.0);
        let db = |g: f32| 20.0 * g.log10();
        assert!((db(level_gain(0.9)) + 9.4).abs() < 1e-3);
        assert!((db(level_gain(0.5)) + 47.0).abs() < 1e-3);
        // A game factor multiplies the record's level before it is heard: a record at
        // 95 turned to 0.86 of it is 0.95 × 0.86 = 81.7 on the scale.
        let g = factor_gain(0.95, 0.86) * level_gain(0.95);
        assert!((g - level_gain(0.95 * 0.86)).abs() < 1e-6);
        assert_eq!(factor_gain(0.95, 1.0), 1.0);
        assert_eq!(factor_gain(0.95, 0.0), 0.0);
        assert_eq!(factor_gain(0.0, 0.5), 1.0);
        // A table record keeps its level and is heard by the law.
        let r = SoundRecord {
            name: "X".into(),
            volume: 90.0,
            volume_var: 20.0,
            ..SoundRecord::default()
        };
        let d = SoundDef::from_record(&r, None);
        assert!((d.level - 0.9).abs() < 1e-6);
        assert!((d.gain - level_gain(0.9)).abs() < 1e-7);
        // The way back from a gain to its level.
        for level in [0.05, 0.5, 0.9, 1.0] {
            assert!(
                (gain_level(level_gain(level)) - level).abs() < 1e-5,
                "{level}"
            );
        }
        assert_eq!(gain_level(0.0), 0.0);
    }

    #[test]
    fn a_channel_level_multiplies_the_records_level() {
        // A voice of a record at 90 on a channel at 0.5 is heard at 90 × 0.5 = 45.
        let g = level_gain(0.9);
        let heard = g * level_factor_gain(g, 0.5);
        assert!((heard - level_gain(0.45)).abs() < 1e-6, "{heard}");
        // With the master at 0.8 too: 90 × 0.5 × 0.8 = 36.
        let heard = g * level_factor_gain(g, 0.5 * 0.8);
        assert!((heard - level_gain(0.36)).abs() < 1e-6, "{heard}");
        assert_eq!(level_factor_gain(g, 1.0), 1.0);
        assert_eq!(level_factor_gain(g, 0.0), 0.0);
        assert_eq!(level_factor_gain(0.0, 0.5), 1.0);
    }

    #[test]
    fn categories_are_the_tables_channels() {
        let channel = |n| Category::of_number(n);
        assert_eq!(channel(0), Category::Music);
        assert_eq!(channel(1), Category::Menu);
        assert_eq!(channel(2), Category::Ambience);
        assert_eq!(channel(3), Category::Speech);
        assert_eq!(channel(4), Category::Effects);
        assert_eq!(channel(5), Category::SecondaryEffects);
        assert_eq!(
            [channel(6), channel(7), channel(8), channel(9)],
            [
                Category::Effects6,
                Category::Effects7,
                Category::Effects8,
                Category::Effects9
            ]
        );
        assert_eq!(channel(42), Category::Effects);
        for (i, c) in Category::ALL.iter().enumerate() {
            assert_eq!(*c as usize, i);
        }
        // A record with every field missing: volume 100, pitch 1, radii 10..100 m, the
        // main effects channel.
        let d = SoundDef::from_record(
            &SoundRecord {
                name: "Bare".into(),
                ..SoundRecord::default()
            },
            None,
        );
        assert_eq!((d.level, d.gain, d.pitch), (1.0, 1.0, 1.0));
        assert_eq!((d.min_radius, d.max_radius), (10.0, 100.0));
        assert_eq!((d.category, d.bus), (Category::Effects, Bus::Effects));
        // Fires on the secondary effects channel, still under the FX dial.
        let fire = SoundDef::from_record(
            &SoundRecord {
                name: "Fire.ShipFire".into(),
                category: 5,
                ..SoundRecord::default()
            },
            None,
        );
        assert_eq!(
            (fire.category, fire.bus),
            (Category::SecondaryEffects, Bus::Effects)
        );
    }

    #[test]
    fn resolve_and_lookup() {
        let b = bank(1 << 20);
        assert_eq!(
            b.get("ambient.sea").unwrap().path.as_deref(),
            Some("data/Sound/top.wav")
        );
        assert_eq!(
            b.get("Menu.Click").unwrap().path.as_deref(),
            Some("data/Sound/Menu/click.wav")
        );
        assert_eq!(
            b.get("Menu.Music").unwrap().path.as_deref(),
            Some("data/Sound/Music/Track.ogg")
        );
        assert_eq!(b.get("Speech.Gone").unwrap().path, None);
        assert_eq!(b.get("Ambient").unwrap().path, None);
        assert_eq!(b.get("Ambient.Sea").unwrap().bus, Bus::Ambience);
        assert_eq!(b.get("Menu.Music").unwrap().bus, Bus::Music);
        assert_eq!(b.get("Speech.Gone").unwrap().bus, Bus::Speech);
        assert_eq!(b.ids_under("Ambient"), vec![SoundId(1)]);
        assert_eq!(
            b.variants("data/Sound/Gull_0.wav"),
            vec![
                "data/Sound/Gull_0.wav",
                "data/Sound/Gull 3.wav",
                "data/Sound/Gull_12.wav"
            ]
        );
        assert_eq!(b.variants("data/Sound/top.wav"), vec!["data/Sound/top.wav"]);
        assert!(matches!(
            b.buffer(b.id("Speech.Gone").unwrap()),
            Err(AudioError::NoFile { .. })
        ));
        assert!(matches!(
            b.buffer(b.id("Menu.Music").unwrap()),
            Err(AudioError::Decode { .. })
        ));
    }

    #[test]
    fn cache_budget_evicts_lru() {
        let b = bank(2500); // top.wav = 2000 bytes, click.wav = 1000 bytes
        let sea = b.id("Ambient.Sea").unwrap();
        let click = b.id("Menu.Click").unwrap();
        let a1 = b.buffer(sea).unwrap();
        let a2 = b.buffer(sea).unwrap();
        assert!(Arc::ptr_eq(&a1, &a2));
        assert_eq!(b.cache_stats().bytes, 2000);
        b.buffer(click).unwrap();
        // Over budget: the older sea sound is evicted, the playing Arc stays valid.
        let s = b.cache_stats();
        assert_eq!((s.entries, s.bytes), (1, 1000));
        assert_eq!(a1.frames(), 1000);
    }
}
