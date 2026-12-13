//! Lip-sync: the data's mouth-shape keys per voice line (`LipsSyncMng` phrases of
//! `data/Library/<Language>/Phrases_Voice_<n>.dat`, `notes/formats/controllers/overview.md`,
//! "Non-tree bodies") and, for lines the tables lack, a mouth driven by the sound's
//! loudness.
//!
//! Key reading (Likely, from the bytes): after the phrase name the body is a run of
//! `(f32 time, i32 shape)` pairs from time 0 — the decoder's `unknown0` is the first time
//! (always 0), each key's `shape`/`time` fields pair up shifted by one, and the decoder's
//! `final_shape` is the last pair's shape. Shapes come in holds (two keys with the same
//! shape); shape 8 is the closed mouth (`sil` holds it for 0.2 s), -1 occurs rarely (read
//! as closed). A shape `s` selects key `s` of the head's `Speech…` morph clip (`OFF_Face01`
//! clips: 9 keys 0.04 s apart; key 1 = frame 0 … key 8 = frame 7; frames 0 and 7 are the
//! rest face, Likely).

use std::collections::HashMap;
use std::sync::Arc;

use opensh_formats::controllers::{self, ControllerBody, LipSyncPhrase};
use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::Vfs;

/// The closed mouth.
pub const REST_SHAPE: i32 = 8;
/// The most open mouth shape (*Likely*: the shape whose morph moves the face most, key 4
/// of `SpeechNormal`, 2.2 mm of a 22 mm face model).
pub const OPEN_SHAPE: i32 = 4;
/// Loudness (RMS, full scale 1) that opens the mouth fully in the loudness fallback (*our
/// guess*, `documentation/open-values.md`).
pub const FULL_OPEN_RMS: f32 = 0.12;
/// Step of the loudness envelope (seconds; *our choice*: about the data's key spacing).
pub const ENVELOPE_STEP: f64 = 0.04;

/// The mouth: between shape `a` and shape `b` by `f` (0 = `a`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MouthPose {
    /// First shape (1..8; 8 closed).
    pub a: i32,
    /// Second shape.
    pub b: i32,
    /// Blend towards `b`, 0..1.
    pub f: f32,
}

impl MouthPose {
    /// The closed mouth.
    pub const REST: MouthPose = MouthPose {
        a: REST_SHAPE,
        b: REST_SHAPE,
        f: 0.0,
    };

    /// The mouth for a loudness `level` 0..1: from closed towards the open shape.
    pub fn from_level(level: f32) -> MouthPose {
        let f = if level.is_finite() {
            level.clamp(0.0, 1.0)
        } else {
            0.0
        };
        MouthPose {
            a: REST_SHAPE,
            b: OPEN_SHAPE,
            f,
        }
    }

    /// Whether the mouth is closed.
    pub fn is_rest(&self) -> bool {
        let closed = |s: i32| s == REST_SHAPE || s < 1;
        (closed(self.a) || self.f >= 1.0) && (closed(self.b) || self.f <= 0.0)
    }
}

/// The (time, shape) keys of a decoded phrase (see the module documentation).
pub fn keys_of(p: &LipSyncPhrase) -> Vec<(f32, i32)> {
    let first = f32::from_bits(p.unknown0);
    let times = std::iter::once(if first.is_finite() { first } else { 0.0 })
        .chain(p.keys.iter().map(|k| k.time));
    let shapes = p
        .keys
        .iter()
        .map(|k| k.shape)
        .chain(std::iter::once(p.final_shape));
    times.zip(shapes).collect()
}

/// The mouth at `t` seconds into a phrase: linear between keys, closed before the first
/// and after the last.
pub fn mouth_at(keys: &[(f32, i32)], t: f64) -> MouthPose {
    let shape = |s: i32| if s < 1 { REST_SHAPE } else { s };
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return MouthPose::REST;
    };
    if !t.is_finite() || t < f64::from(first.0) || t > f64::from(last.0) {
        return MouthPose::REST;
    }
    let next = keys.partition_point(|k| f64::from(k.0) <= t);
    if next == 0 || next >= keys.len() {
        let s = shape(keys[next.min(keys.len() - 1)].1);
        return MouthPose { a: s, b: s, f: 0.0 };
    }
    let (a, b) = (keys[next - 1], keys[next]);
    let span = f64::from(b.0 - a.0);
    let f = if span > 0.0 {
        ((t - f64::from(a.0)) / span) as f32
    } else {
        1.0
    };
    MouthPose {
        a: shape(a.1),
        b: shape(b.1),
        f: f.clamp(0.0, 1.0),
    }
}

/// Loudness envelope of mono samples: RMS per [`ENVELOPE_STEP`], scaled so that
/// [`FULL_OPEN_RMS`] gives 1 (clamped).
pub fn envelope(samples: &[f32], rate: u32) -> Vec<f32> {
    let n = ((f64::from(rate) * ENVELOPE_STEP).round() as usize).max(1);
    samples
        .chunks(n)
        .map(|c| {
            let ms = c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32;
            (ms.sqrt() / FULL_OPEN_RMS).clamp(0.0, 1.0)
        })
        .collect()
}

/// The envelope's level at `t` seconds (linear between steps; 0 outside).
pub fn level_at(envelope: &[f32], t: f64) -> f32 {
    if !t.is_finite() || t < 0.0 || envelope.is_empty() {
        return 0.0;
    }
    let x = t / ENVELOPE_STEP;
    let i = x.floor() as usize;
    if i >= envelope.len() {
        return 0.0;
    }
    let a = envelope[i];
    let b = envelope.get(i + 1).copied().unwrap_or(0.0);
    a + (b - a) * (x - i as f64) as f32
}

/// One lip-sync table: phrase stem (lower case, without the `<voice>\` prefix) → keys.
#[derive(Debug, Clone, Default)]
pub struct LipTable {
    phrases: HashMap<String, Arc<[(f32, i32)]>>,
}

impl LipTable {
    /// Reads a table file (empty when it is missing or broken).
    pub fn load(vfs: &Vfs, path: &str) -> LipTable {
        let mut table = LipTable::default();
        let Ok(bytes) = vfs.read(path) else {
            return table;
        };
        let Ok(scene) = opensh_formats::scene::Scene::parse(&bytes) else {
            return table;
        };
        for c in &scene.controllers {
            if c.class != controllers::LIP_SYNC_CLASS {
                continue;
            }
            if let Ok(ControllerBody::LipSync(phrases)) = controllers::decode(c) {
                for p in phrases {
                    table.insert(&p.name, keys_of(&p));
                }
            }
        }
        table
    }

    /// Adds a phrase (`1\ChE_K_0` or a bare stem).
    pub fn insert(&mut self, name: &str, keys: Vec<(f32, i32)>) {
        let stem = name.rsplit(['\\', '/']).next().unwrap_or(name);
        self.phrases
            .insert(stem.to_ascii_lowercase(), Arc::from(keys));
    }

    /// The keys of a phrase stem (case-insensitive).
    pub fn get(&self, stem: &str) -> Option<&[(f32, i32)]> {
        self.phrases
            .get(&stem.to_ascii_lowercase())
            .map(|k| k.as_ref())
    }

    /// Every phrase: (stem, keys), in no particular order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &[(f32, i32)])> {
        self.phrases.iter().map(|(k, v)| (k.as_str(), v.as_ref()))
    }

    /// Number of phrases.
    pub fn len(&self) -> usize {
        self.phrases.len()
    }

    /// No phrase.
    pub fn is_empty(&self) -> bool {
        self.phrases.is_empty()
    }
}

/// The lip-sync folder of a speech folder (`Speech_En` → `data/Library/English`), from
/// `Cfg/Localization.cfg`: the `[LipsSync]` entry with the same number as the speech
/// folder's `[Speech]` entry.
pub fn lips_folder(vfs: &Vfs, speech_folder: &str) -> Option<String> {
    let bytes = vfs.read("data/Cfg/Localization.cfg").ok()?;
    let ini = Ini::parse(&bytes, Comments::Inline);
    let last = |v: &str| {
        v.trim()
            .trim_matches(['\\', '/'])
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or("")
            .to_string()
    };
    let key = ini
        .section("Speech")?
        .pairs()
        .into_iter()
        .find_map(|(k, v)| {
            last(v)
                .eq_ignore_ascii_case(speech_folder)
                .then(|| k.to_string())
        })?;
    let folder = ini.get("LipsSync", &key)?.trim().replace('\\', "/");
    let folder = folder.trim_matches('/');
    Some(if folder.to_ascii_lowercase().starts_with("data/") {
        folder.to_string()
    } else {
        format!("data/{folder}")
    })
}

/// Path of the table of voice set `voice` in a lip-sync folder.
pub fn table_path(folder: &str, voice: u32) -> String {
    format!("{folder}/Phrases_Voice_{voice}.dat")
}

/// The speech folder, voice set and phrase stem of a voice-line path
/// (`data/Sound/Speech_En/3/ChE_K_Yes_Sir.ogg`).
pub fn split_voice_path(path: &str) -> Option<(String, u32, String)> {
    let parts: Vec<&str> = path.split(['/', '\\']).collect();
    let n = parts.len();
    if n < 3 {
        return None;
    }
    let file = parts[n - 1];
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    let voice = parts[n - 2].parse().ok()?;
    Some((parts[n - 3].to_string(), voice, stem.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::controllers::LipSyncKey;

    #[test]
    fn keys_pair_time_with_shape() {
        // Bytes `0, (1, 0.1), (8, 0.3), 8` read as (0, 1), (0.1, 8), (0.3, 8).
        let p = LipSyncPhrase {
            name: "1\\ChE_K_0".into(),
            unknown0: 0,
            keys: vec![
                LipSyncKey {
                    shape: 1,
                    time: 0.1,
                },
                LipSyncKey {
                    shape: 8,
                    time: 0.3,
                },
            ],
            final_shape: 8,
        };
        assert_eq!(keys_of(&p), [(0.0, 1), (0.1, 8), (0.3, 8)]);
        let mut t = LipTable::default();
        t.insert(&p.name, keys_of(&p));
        assert!(t.get("che_k_0").is_some() && t.len() == 1);
    }

    #[test]
    fn mouth_follows_keys() {
        let keys = [(0.0, 8), (0.1, 4), (0.2, 4), (0.3, 8)];
        assert_eq!(mouth_at(&keys, -1.0), MouthPose::REST);
        let m = mouth_at(&keys, 0.05);
        assert_eq!((m.a, m.b), (8, 4));
        assert!((m.f - 0.5).abs() < 1e-4);
        let m = mouth_at(&keys, 0.15);
        assert_eq!((m.a, m.b), (4, 4));
        assert!(mouth_at(&keys, 0.5).is_rest());
        assert!(!mouth_at(&keys, 0.15).is_rest());
        // Shape -1 reads as closed.
        assert!(mouth_at(&[(0.0, -1), (1.0, -1)], 0.5).is_rest());
    }

    #[test]
    fn loudness_opens_the_mouth() {
        let rate = 1000;
        // 0.1 s of silence, 0.1 s loud.
        let mut s = vec![0.0f32; 100];
        s.extend((0..100).map(|i| if i % 2 == 0 { 0.3 } else { -0.3 }));
        let e = envelope(&s, rate);
        assert_eq!(e.len(), 5);
        assert_eq!(e[0], 0.0);
        assert_eq!(e[4], 1.0);
        assert_eq!(level_at(&e, 0.0), 0.0);
        assert!(level_at(&e, 0.13) > 0.9);
        assert_eq!(level_at(&e, 9.0), 0.0);
        assert!(MouthPose::from_level(0.0).is_rest());
        assert_eq!(MouthPose::from_level(2.0).f, 1.0);
    }

    #[test]
    fn voice_paths_split() {
        assert_eq!(
            split_voice_path("data/Sound/Speech_En/3/ChE_K_Yes_Sir.ogg"),
            Some(("Speech_En".into(), 3, "ChE_K_Yes_Sir".into()))
        );
        assert_eq!(split_voice_path("x.ogg"), None);
        assert_eq!(
            table_path("data/Library/English", 2),
            "data/Library/English/Phrases_Voice_2.dat"
        );
    }
}
