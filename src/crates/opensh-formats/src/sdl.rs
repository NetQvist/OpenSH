//! Sound definition table, `data/Sound/*.sdl` (`notes/formats/sdl.md`).
//!
//! The file is a plain run of `SoundInfo` records with no header or count. Each record is a
//! property bag (`u32` length, NUL-terminated key, value bytes); the value type follows from
//! the key. Every record in the three data sets has the same 16 properties in the same
//! order, but this parser looks them up by key, keeps unknown keys in
//! [`SoundRecord::extra`] and uses neutral defaults (logged) for missing ones.
//!
//! Records form a tree through their dotted `Name` (`Ship.Engines.Diesel`): the parent of a
//! record is the record named by everything before the last dot, normally an
//! `IsFolder = 1` node. A few mod records have no parent in the file; they become roots.
//!
//! Field meanings beyond the container are **Likely** (from names, value ranges and file
//! references), see the note.

use std::collections::HashMap;

use crate::FormatError;
use crate::reader::Reader;
use crate::text::decode_cp1252;

/// The only record type tag seen in the data.
pub const RECORD_TAG: &str = "SoundInfo";

/// A parsed sound definition table.
#[derive(Debug, Clone, Default)]
pub struct SoundTable {
    /// Records in file order.
    pub records: Vec<SoundRecord>,
    /// Lower-case name → index into `records`.
    index: HashMap<String, usize>,
    /// Parent index per record (`None` for roots).
    parents: Vec<Option<usize>>,
}

/// One `SoundInfo` record: a folder node or a playable sound.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundRecord {
    /// Byte offset of the record in the file.
    pub offset: usize,
    /// Dotted hierarchical name, unique within a file (`Name`).
    pub name: String,
    /// Sound file relative to `data/Sound/` (`WaveName`); may contain a sub-folder and need
    /// not end in `.wav`. Folder nodes hold a placeholder.
    pub wave_name: String,
    /// Group node of the hierarchy (`IsFolder`), not a sound.
    pub is_folder: bool,
    /// Looping sound (`Loop`).
    pub looping: bool,
    /// `Play` flag; Likely "start playing automatically".
    pub play: bool,
    /// Volume in percent, 0..100 (`Volume`).
    pub volume: f32,
    /// Random volume variation (`VolumeVar`), same unit as `volume`.
    pub volume_var: f32,
    /// Playback-rate factor, 1.0 = original pitch (`Pitch`).
    pub pitch: f32,
    /// Random pitch variation (`PitchVar`), in the same unit as `pitch`.
    pub pitch_var: f32,
    /// Positional sound (`Is3D`).
    pub is_3d: bool,
    /// Doppler strength (`DopplerFactor`), 0 = none.
    pub doppler_factor: f32,
    /// Distance in metres where attenuation starts (`MinRadius`); Likely.
    pub min_radius: f32,
    /// Distance in metres where the sound becomes inaudible (`MaxRadius`); Likely.
    pub max_radius: f32,
    /// Category number 0..6 (`Category`); 0 music, 3 speech, 4 generic (inferred from names).
    pub category: u32,
    /// Priority (`Priority`), 1 or 128 in the data (0 in one mod record).
    pub priority: u32,
    /// Start delay in seconds (`Delay`); Likely.
    pub delay: f32,
    /// Properties with keys this parser does not know, in file order.
    pub extra: Vec<(String, Vec<u8>)>,
}

impl Default for SoundRecord {
    fn default() -> Self {
        SoundRecord {
            offset: 0,
            name: String::new(),
            wave_name: String::new(),
            is_folder: false,
            looping: false,
            play: false,
            volume: 100.0,
            volume_var: 0.0,
            pitch: 1.0,
            pitch_var: 0.0,
            is_3d: false,
            doppler_factor: 0.0,
            min_radius: 10.0,
            max_radius: 100.0,
            category: 4,
            priority: 1,
            delay: 0.0,
            extra: Vec::new(),
        }
    }
}

impl SoundRecord {
    /// The last segment of the dotted name.
    pub fn leaf_name(&self) -> &str {
        self.name.rsplit('.').next().unwrap_or(&self.name)
    }

    /// The name of the parent node (everything before the last dot), if any.
    pub fn parent_name(&self) -> Option<&str> {
        self.name.rfind('.').map(|i| &self.name[..i])
    }

    /// The top-level group (`Ship`, `Torpedo`, ...).
    pub fn root_name(&self) -> &str {
        self.name.split('.').next().unwrap_or(&self.name)
    }
}

impl SoundTable {
    /// Parses a whole `.sdl` file.
    pub fn parse(bytes: &[u8]) -> Result<SoundTable, FormatError> {
        let mut records = Vec::new();
        let mut pos = 0;
        while pos < bytes.len() {
            let (record, next) = parse_record(bytes, pos)?;
            records.push(record);
            pos = next;
        }
        Ok(SoundTable::from_records(records))
    }

    /// Builds the table (name index and parent links) from records.
    pub fn from_records(records: Vec<SoundRecord>) -> SoundTable {
        let mut index = HashMap::with_capacity(records.len());
        for (i, r) in records.iter().enumerate() {
            if index.insert(r.name.to_lowercase(), i).is_some() {
                tracing::warn!(name = %r.name, "sound table: duplicate name, the later one wins");
            }
        }
        let parents = records
            .iter()
            .map(|r| {
                r.parent_name()
                    .and_then(|p| index.get(&p.to_lowercase()).copied())
            })
            .collect();
        SoundTable {
            records,
            index,
            parents,
        }
    }

    /// Number of records (folders and sounds).
    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// True if the table has no records.
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Index of the record with this name (case-insensitive).
    pub fn find(&self, name: &str) -> Option<usize> {
        self.index.get(&name.to_lowercase()).copied()
    }

    /// The record with this name (case-insensitive).
    pub fn get(&self, name: &str) -> Option<&SoundRecord> {
        self.find(name).map(|i| &self.records[i])
    }

    /// Parent record index, `None` for roots and records whose parent is missing.
    pub fn parent(&self, index: usize) -> Option<usize> {
        self.parents.get(index).copied().flatten()
    }

    /// Direct children of a record, in file order.
    pub fn children(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        self.parents
            .iter()
            .enumerate()
            .filter(move |(_, p)| **p == Some(index))
            .map(|(i, _)| i)
    }

    /// Records without a parent in the file, in file order.
    pub fn roots(&self) -> impl Iterator<Item = usize> + '_ {
        self.parents
            .iter()
            .enumerate()
            .filter(|(_, p)| p.is_none())
            .map(|(i, _)| i)
    }

    /// Playable sounds (`IsFolder = 0`).
    pub fn sounds(&self) -> impl Iterator<Item = &SoundRecord> {
        self.records.iter().filter(|r| !r.is_folder)
    }

    /// All sounds below a dotted prefix (the record itself and its descendants), e.g.
    /// `Torpedo` or `Ship.Engines`; case-insensitive.
    pub fn sounds_under<'a>(&'a self, prefix: &str) -> impl Iterator<Item = &'a SoundRecord> {
        let prefix = prefix.to_lowercase();
        self.sounds().filter(move |r| {
            let n = r.name.to_lowercase();
            n == prefix
                || (n.len() > prefix.len()
                    && n.starts_with(&prefix)
                    && n.as_bytes()[prefix.len()] == b'.')
        })
    }
}

/// Parses the record at `start`; returns it and the offset of the next record.
fn parse_record(bytes: &[u8], start: usize) -> Result<(SoundRecord, usize), FormatError> {
    let mut head = Reader::new(&bytes[start..], start);
    let len = head.u16()? as usize;
    let end = start + 2 + len;
    if end > bytes.len() {
        return Err(FormatError::Truncated {
            offset: start,
            needed: 2 + len,
            available: bytes.len() - start,
        });
    }
    let mut r = Reader::new(&bytes[start + 2..end], start + 2);
    let inner = r.u16()? as usize;
    if inner + 4 != len {
        tracing::debug!(
            offset = start,
            len,
            inner,
            "sound table: second length field is not L - 4"
        );
    }
    let reserved = r.u16()?;
    if reserved != 0 {
        tracing::debug!(
            offset = start,
            reserved,
            "sound table: reserved word is not 0"
        );
    }
    let tag_at = r.offset();
    let tag = cstring(&mut r)?;
    if tag != RECORD_TAG {
        return Err(FormatError::invalid(
            tag_at,
            format!("record tag {tag:?}, expected {RECORD_TAG:?}"),
        ));
    }

    let mut rec = SoundRecord {
        offset: start,
        ..SoundRecord::default()
    };
    let mut seen_name = false;
    let mut seen = 0usize;
    while !r.is_empty() {
        let prop_at = r.offset();
        let n = r.u32()? as usize;
        let body = r.bytes(n)?;
        let key_len = body.iter().position(|&b| b == 0).ok_or_else(|| {
            FormatError::invalid(prop_at + 4, "property key has no terminating NUL")
        })?;
        let key = &body[..key_len];
        let value = &body[key_len + 1..];
        let value_at = prop_at + 4 + key_len + 1;
        seen += 1;
        match key {
            b"Name" => {
                rec.name = value_str(value);
                seen_name = true;
            }
            b"WaveName" => rec.wave_name = value_str(value),
            b"IsFolder" => rec.is_folder = value_bool(value, value_at)?,
            b"Loop" => rec.looping = value_bool(value, value_at)?,
            b"Play" => rec.play = value_bool(value, value_at)?,
            b"Volume" => rec.volume = value_f32(value, value_at)?,
            b"VolumeVar" => rec.volume_var = value_f32(value, value_at)?,
            b"Pitch" => rec.pitch = value_f32(value, value_at)?,
            b"PitchVar" => rec.pitch_var = value_f32(value, value_at)?,
            b"Is3D" => rec.is_3d = value_bool(value, value_at)?,
            b"DopplerFactor" => rec.doppler_factor = value_f32(value, value_at)?,
            b"MinRadius" => rec.min_radius = value_f32(value, value_at)?,
            b"MaxRadius" => rec.max_radius = value_f32(value, value_at)?,
            b"Category" => rec.category = value_u32(value, value_at)?,
            b"Priority" => rec.priority = value_u32(value, value_at)?,
            b"Delay" => rec.delay = value_f32(value, value_at)?,
            _ => {
                seen -= 1;
                rec.extra.push((decode_cp1252(key), value.to_vec()));
            }
        }
    }
    if !seen_name {
        return Err(FormatError::invalid(start, "sound record without a Name"));
    }
    if seen != 16 {
        tracing::warn!(name = %rec.name, known = seen, "sound table: record lacks known properties, defaults used");
    }
    Ok((rec, end))
}

fn cstring(r: &mut Reader<'_>) -> Result<String, FormatError> {
    let at = r.offset();
    let rest = r.clone().rest();
    let len = rest
        .iter()
        .position(|&b| b == 0)
        .ok_or_else(|| FormatError::invalid(at, "string has no terminating NUL"))?;
    let s = decode_cp1252(&rest[..len]);
    r.bytes(len + 1)?;
    Ok(s)
}

/// A string value: up to the first NUL (the stored value normally ends with one).
fn value_str(value: &[u8]) -> String {
    let len = value.iter().position(|&b| b == 0).unwrap_or(value.len());
    decode_cp1252(&value[..len])
}

fn value_bool(value: &[u8], at: usize) -> Result<bool, FormatError> {
    match value {
        [b] => Ok(*b != 0),
        _ => Err(FormatError::invalid(
            at,
            format!("boolean property of {} bytes", value.len()),
        )),
    }
}

fn value_u32(value: &[u8], at: usize) -> Result<u32, FormatError> {
    let b: [u8; 4] = value.try_into().map_err(|_| {
        FormatError::invalid(at, format!("32-bit property of {} bytes", value.len()))
    })?;
    Ok(u32::from_le_bytes(b))
}

fn value_f32(value: &[u8], at: usize) -> Result<f32, FormatError> {
    value_u32(value, at).map(f32::from_bits)
}

/// Writes records in the file layout. Used by tests to build synthetic fixtures.
#[cfg(test)]
pub(crate) fn encode(records: &[SoundRecord]) -> Vec<u8> {
    fn prop(out: &mut Vec<u8>, key: &str, value: &[u8]) {
        let n = key.len() + 1 + value.len();
        out.extend_from_slice(&(n as u32).to_le_bytes());
        out.extend_from_slice(key.as_bytes());
        out.push(0);
        out.extend_from_slice(value);
    }
    fn cstr(s: &str) -> Vec<u8> {
        let mut v = s.as_bytes().to_vec();
        v.push(0);
        v
    }
    let mut out = Vec::new();
    for r in records {
        let mut body = Vec::new();
        body.extend_from_slice(b"SoundInfo\0");
        prop(&mut body, "Name", &cstr(&r.name));
        prop(&mut body, "WaveName", &cstr(&r.wave_name));
        prop(&mut body, "IsFolder", &[r.is_folder as u8]);
        prop(&mut body, "Loop", &[r.looping as u8]);
        prop(&mut body, "Play", &[r.play as u8]);
        prop(&mut body, "Volume", &r.volume.to_le_bytes());
        prop(&mut body, "VolumeVar", &r.volume_var.to_le_bytes());
        prop(&mut body, "Pitch", &r.pitch.to_le_bytes());
        prop(&mut body, "PitchVar", &r.pitch_var.to_le_bytes());
        prop(&mut body, "Is3D", &[r.is_3d as u8]);
        prop(&mut body, "DopplerFactor", &r.doppler_factor.to_le_bytes());
        prop(&mut body, "MinRadius", &r.min_radius.to_le_bytes());
        prop(&mut body, "MaxRadius", &r.max_radius.to_le_bytes());
        prop(&mut body, "Category", &r.category.to_le_bytes());
        prop(&mut body, "Priority", &r.priority.to_le_bytes());
        prop(&mut body, "Delay", &r.delay.to_le_bytes());
        for (k, v) in &r.extra {
            prop(&mut body, k, v);
        }
        let len = body.len() + 4;
        out.extend_from_slice(&(len as u16).to_le_bytes());
        out.extend_from_slice(&((len - 4) as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&body);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(name: &str, folder: bool) -> SoundRecord {
        SoundRecord {
            name: name.into(),
            wave_name: if folder { "sample.wav" } else { "x.wav" }.into(),
            is_folder: folder,
            ..SoundRecord::default()
        }
    }

    fn sample() -> Vec<SoundRecord> {
        let mut engine = rec("Ship.Engine", false);
        engine.looping = true;
        engine.is_3d = true;
        engine.volume = 90.0;
        engine.pitch = 1.1;
        engine.min_radius = 20.0;
        engine.max_radius = 900.0;
        engine.doppler_factor = 0.9;
        engine.category = 4;
        engine.priority = 1;
        engine.delay = 0.5;
        vec![
            rec("Ship", true),
            engine,
            rec("Ship.Horn", false),
            rec("Torpedo", true),
            rec("Torpedo.Run", false),
            rec("Orphan.Child", false),
        ]
    }

    #[test]
    fn round_trip_and_tree() {
        let records = sample();
        let bytes = encode(&records);
        let t = SoundTable::parse(&bytes).unwrap();
        assert_eq!(t.len(), 6);
        let mut expect = records.clone();
        let mut off = 0;
        for (e, b) in expect.iter_mut().zip(encode_each(&records)) {
            e.offset = off;
            off += b;
        }
        assert_eq!(t.records, expect);
        let e = t.get("ship.engine").unwrap();
        assert!(e.looping && e.is_3d);
        assert_eq!(e.pitch, 1.1);
        assert_eq!(e.leaf_name(), "Engine");
        assert_eq!(e.root_name(), "Ship");
        assert_eq!(t.parent(1), Some(0));
        assert_eq!(t.children(0).collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(t.roots().collect::<Vec<_>>(), vec![0, 3, 5]);
        assert_eq!(t.sounds().count(), 4);
        assert_eq!(t.sounds_under("Ship").count(), 2);
        assert_eq!(t.sounds_under("Shi").count(), 0);
        assert_eq!(t.sounds_under("torpedo.run").count(), 1);
    }

    fn encode_each(records: &[SoundRecord]) -> Vec<usize> {
        records
            .iter()
            .map(|r| encode(std::slice::from_ref(r)).len())
            .collect()
    }

    #[test]
    fn unknown_keys_and_errors() {
        let mut r = rec("A", false);
        r.extra.push(("Future".into(), vec![1, 2, 3]));
        let bytes = encode(&[r.clone()]);
        let t = SoundTable::parse(&bytes).unwrap();
        assert_eq!(t.records[0].extra, r.extra);

        // Truncated record.
        assert!(SoundTable::parse(&bytes[..bytes.len() - 1]).is_err());
        // Wrong tag.
        let mut bad = bytes.clone();
        bad[6] = b'X';
        assert!(SoundTable::parse(&bad).is_err());
        // Boolean property with a wrong size: corrupt the IsFolder length (5 bytes before
        // its key) by growing it into the next property.
        let at = find(&bytes, b"IsFolder\0") - 4;
        let mut bad = bytes.clone();
        bad[at] = 11;
        assert!(SoundTable::parse(&bad).is_err());
        // Property length past the record end.
        let mut bad = bytes;
        bad[16] = 0xFF;
        assert!(SoundTable::parse(&bad).is_err());
        // Empty input is an empty table; a lone byte is an error.
        assert!(SoundTable::parse(&[]).unwrap().is_empty());
        assert!(SoundTable::parse(&[1]).is_err());
    }

    #[test]
    fn a_record_with_only_its_names_takes_the_defaults() {
        let mut body = b"SoundInfo\0".to_vec();
        for (key, value) in [("Name", "A"), ("WaveName", "a.wav")] {
            let n = key.len() + 1 + value.len() + 1;
            body.extend_from_slice(&(n as u32).to_le_bytes());
            body.extend_from_slice(key.as_bytes());
            body.push(0);
            body.extend_from_slice(value.as_bytes());
            body.push(0);
        }
        let len = body.len() + 4;
        let mut bytes = (len as u16).to_le_bytes().to_vec();
        bytes.extend_from_slice(&((len - 4) as u16).to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&body);
        let t = SoundTable::parse(&bytes).unwrap();
        let r = &t.records[0];
        assert_eq!((r.name.as_str(), r.wave_name.as_str()), ("A", "a.wav"));
        assert_eq!(r.volume, 100.0);
        assert_eq!(r.pitch, 1.0);
        assert_eq!((r.min_radius, r.max_radius), (10.0, 100.0));
        assert_eq!(r.category, 4);
        assert_eq!(r.priority, 1);
        assert!(!r.looping && !r.is_3d && !r.is_folder);
    }

    fn find(hay: &[u8], needle: &[u8]) -> usize {
        hay.windows(needle.len()).position(|w| w == needle).unwrap()
    }
}
