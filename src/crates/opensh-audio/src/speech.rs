//! Crew voice lines: the `.ogg` files under `data/Sound/<speech folder>/<n>/` that the sound
//! table does not reference (`notes/formats/sdl.md`, `media.md`).
//!
//! File names follow `<Role>_<Mood>_<Line>.ogg` (role codes such as `SoM`, `WeO`, `ChE`,
//! `RaM`, `NaO`, `WaO`; mood one letter `K`, `P` or `S`; the line is the spoken text with
//! `_` for spaces, or a digit with an optional `_end` variant for read-out numbers). A few
//! files without the pattern are crowd sounds (cheers, coughing, ...). Each numbered folder
//! holds one complete set (Likely one voice cast per set). Meaning of the mood letters:
//! Likely calm / pressed / silent running (`notes/content/presentation/sound-and-voice.md`). The index is
//! from the file names only.
//!
//! [`MessageTable`] reads the crew messages of `data/Cfg/Message_*.cfg`
//! (`notes/content/rules/misc.md`): per message a priority, a timeout and the slots of the
//! spoken sentence with their alternative phrases.

use std::collections::HashMap;

/// A parsed voice-line file name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LineKey {
    /// Voice set: the numbered folder.
    pub set: u32,
    /// Role code, e.g. `SoM`.
    pub role: String,
    /// Mood letter, e.g. `K`.
    pub mood: char,
    /// The line text as in the file name, lower case, `_` kept.
    pub line: String,
}

/// The pseudo voice set of the lines at a speech folder's root, outside the numbered
/// folders (the mod packs add two such lines; no data file names them, see
/// `notes/content/presentation/sound-and-voice.md`). Real sets are numbered from 1.
pub const SHARED_SET: u32 = 0;

/// Index of the voice lines in one speech folder (e.g. `data/Sound/Speech`).
#[derive(Debug, Clone, Default)]
pub struct SpeechIndex {
    lines: HashMap<LineKey, String>,
    /// Files that do not follow the role pattern (crowd sounds), by lower-case stem.
    other: HashMap<(u32, String), String>,
}

/// Splits `<Role>_<Mood>_<Line>` (stem without extension).
pub fn parse_stem(stem: &str) -> Option<(String, char, String)> {
    let mut parts = stem.splitn(3, '_');
    let role = parts.next()?;
    let mood = parts.next()?;
    let line = parts.next()?;
    let mut mood_chars = mood.chars();
    let m = mood_chars.next()?;
    if mood_chars.next().is_some() || !m.is_ascii_uppercase() || role.len() != 3 || line.is_empty()
    {
        return None;
    }
    Some((role.to_string(), m, line.to_lowercase()))
}

impl SpeechIndex {
    /// Builds the index from file paths below `folder` (paths as listed by the VFS).
    pub fn build<'a>(folder: &str, paths: impl IntoIterator<Item = &'a str>) -> SpeechIndex {
        let prefix = format!("{}/", opensh_vfs::normalise(folder));
        let mut idx = SpeechIndex::default();
        for path in paths {
            let norm = opensh_vfs::normalise(path);
            let Some(rest) = norm.strip_prefix(&prefix) else {
                continue;
            };
            let mut segs = rest.split('/');
            // A file at the folder's root (mod-added lines) belongs to no voice set: it is
            // kept as the shared set [`SHARED_SET`].
            let (set, file) = match (segs.next(), segs.next(), segs.next()) {
                (Some(file), None, _) => (SHARED_SET, file),
                (Some(set), Some(file), None) => {
                    let Ok(set) = set.parse::<u32>() else {
                        continue;
                    };
                    (set, file)
                }
                _ => continue,
            };
            if opensh_vfs::extension_of(file) != "ogg" {
                continue;
            }
            // Recover the original-case stem from the given path.
            let orig_file = path.rsplit(['/', '\\']).next().unwrap_or(file);
            let stem = &orig_file[..orig_file.len() - 4];
            match parse_stem(stem) {
                Some((role, mood, line)) => {
                    idx.lines.insert(
                        LineKey {
                            set,
                            role,
                            mood,
                            line,
                        },
                        path.to_string(),
                    );
                }
                None => {
                    idx.other
                        .insert((set, stem.to_lowercase()), path.to_string());
                }
            }
        }
        idx
    }

    /// Number of role lines indexed.
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// True if nothing was indexed.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.other.is_empty()
    }

    /// Path of a line: `line` as in the file name, any case, spaces allowed for `_`.
    pub fn path(&self, set: u32, role: &str, mood: char, line: &str) -> Option<&str> {
        let key = LineKey {
            set,
            role: role.to_string(),
            mood,
            line: line.replace(' ', "_").to_lowercase(),
        };
        if let Some(p) = self.lines.get(&key) {
            return Some(p);
        }
        // The shared lines are spelled differently between the packs (`Smoke_Horizon`,
        // `SmokeHorizon`): compare without the underscores; of several such files the one
        // with the smallest path, so the pick never depends on the map's order.
        if set == SHARED_SET {
            let loose = |s: &str| s.replace('_', "");
            let want = loose(&key.line);
            let found = self
                .lines
                .iter()
                .filter(|(k, _)| {
                    k.set == SHARED_SET
                        && k.role == role
                        && k.mood == mood
                        && loose(&k.line) == want
                })
                .map(|(_, p)| p.as_str())
                .min();
            if let Some(p) = found {
                tracing::debug!("speech: line {line:?} matched without underscores: {p}");
            }
            return found;
        }
        None
    }

    /// Path of a crowd sound (a file without the role pattern), by stem.
    pub fn crowd(&self, set: u32, stem: &str) -> Option<&str> {
        self.other
            .get(&(set, stem.to_lowercase()))
            .map(String::as_str)
    }

    /// The numbered voice sets present, sorted (not [`SHARED_SET`]).
    pub fn sets(&self) -> Vec<u32> {
        let mut v: Vec<u32> = self
            .lines
            .keys()
            .map(|k| k.set)
            .filter(|s| *s != SHARED_SET)
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Role codes with their line counts, sorted by code.
    pub fn roles(&self) -> Vec<(String, usize)> {
        let mut m: HashMap<&str, usize> = HashMap::new();
        for k in self.lines.keys() {
            *m.entry(&k.role).or_default() += 1;
        }
        let mut v: Vec<(String, usize)> = m.into_iter().map(|(k, n)| (k.to_string(), n)).collect();
        v.sort();
        v
    }

    /// Lines for a spoken number: one file per digit, the last digit's `_end` variant
    /// (Likely the falling intonation that ends the number), e.g. 302 → `3`, `0`, `2_end`.
    pub fn number_lines(number: u32) -> Vec<String> {
        let digits = number.to_string();
        let n = digits.len();
        digits
            .chars()
            .enumerate()
            .map(|(i, c)| {
                if i + 1 == n {
                    format!("{c}_end")
                } else {
                    c.to_string()
                }
            })
            .collect()
    }
}

/// The crew message files (`data/Cfg/Message_<code>.cfg`) and the role code of their voice
/// lines (`notes/content/rules/misc.md`).
pub const MESSAGE_FILES: [(&str, &str); 6] = [
    ("CH", "ChE"),
    ("NA", "NaO"),
    ("RA", "RaM"),
    ("SO", "SoM"),
    ("WA", "WaO"),
    ("WE", "WeO"),
];

/// One spoken crew message of a `Message_*.cfg` (`[Msg<n>]`).
#[derive(Debug, Clone, PartialEq)]
pub struct SpeechMessage {
    /// The file code (`CH`, `SO`, ...).
    pub file: String,
    /// `MsgId`.
    pub id: u32,
    /// `Priority`: 1 = most urgent (seen 1..10).
    pub priority: u8,
    /// `Timeout`: game minutes the message may wait to be said; past it, still waiting, it
    /// is dropped silently (the observer, 2026-12-15).
    pub timeout: f32,
    /// The slots in order, each with its alternative phrases (`MsgOgg<k><j>`); `"0"` marks
    /// a spoken number, `""` an empty alternative.
    pub slots: Vec<Vec<String>>,
}

impl SpeechMessage {
    /// True if any slot offers `phrase` (case-insensitive, `_` or space).
    pub fn offers(&self, phrase: &str) -> bool {
        let p = phrase.replace(' ', "_");
        self.slots
            .iter()
            .flatten()
            .any(|a| a.eq_ignore_ascii_case(&p))
    }
}

/// The crew messages of the six `Message_*.cfg` files.
#[derive(Debug, Clone, Default)]
pub struct MessageTable {
    messages: Vec<SpeechMessage>,
}

impl MessageTable {
    /// Parses one message file (`file`: its code, e.g. `SO`). Sections without a `MsgId`
    /// are skipped; missing priorities read as 10, timeouts as 20 minutes (*ours*).
    pub fn parse(file: &str, bytes: &[u8]) -> Vec<SpeechMessage> {
        use opensh_formats::ini::{Comments, Ini};
        let ini = Ini::parse(bytes, Comments::Inline);
        let mut out = Vec::new();
        for s in &ini.sections {
            let Some(id) = s.get_i64("MsgId").and_then(|v| u32::try_from(v).ok()) else {
                continue;
            };
            let mut slots = Vec::new();
            for k in 0.. {
                let Some(n) = s.get_i64(&format!("Param{k}")) else {
                    break;
                };
                let alts = (0..n.clamp(0, 64))
                    .map(|j| s.get(&format!("MsgOgg{k}{j}")).unwrap_or("").to_string())
                    .collect();
                slots.push(alts);
            }
            out.push(SpeechMessage {
                file: file.to_string(),
                id,
                priority: s
                    .get_i64("Priority")
                    .and_then(|v| u8::try_from(v).ok())
                    .unwrap_or(10),
                timeout: s.get_f64("Timeout").map_or(20.0, |v| v as f32),
                slots,
            });
        }
        out
    }

    /// Reads every `data/Cfg/Message_*.cfg` present.
    pub fn load(files: &dyn crate::SoundFiles) -> MessageTable {
        let mut messages = Vec::new();
        for (code, _) in MESSAGE_FILES {
            if let Some(bytes) = files.read(&format!("data/Cfg/Message_{code}.cfg")) {
                messages.extend(Self::parse(code, &bytes));
            }
        }
        MessageTable { messages }
    }

    /// All messages, by file then id as read.
    pub fn messages(&self) -> &[SpeechMessage] {
        &self.messages
    }

    /// A message by file code and id.
    pub fn get(&self, file: &str, id: u32) -> Option<&SpeechMessage> {
        self.messages
            .iter()
            .find(|m| m.id == id && m.file.eq_ignore_ascii_case(file))
    }

    /// The message of a file whose slots offer `phrase` (the first such, the most urgent
    /// if several do).
    pub fn find(&self, file: &str, phrase: &str) -> Option<&SpeechMessage> {
        self.messages
            .iter()
            .filter(|m| m.file.eq_ignore_ascii_case(file) && m.offers(phrase))
            .min_by_key(|m| m.priority)
    }

    /// Number of messages.
    pub fn len(&self) -> usize {
        self.messages.len()
    }

    /// True if no message file was read.
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }
}

/// The role code (`SoM`) of a message file code (`SO`).
pub fn role_of_file(file: &str) -> Option<&'static str> {
    MESSAGE_FILES
        .iter()
        .find(|(f, _)| f.eq_ignore_ascii_case(file))
        .map(|(_, r)| *r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_files_parse() {
        let text = "; comment\r\n[Msg0]\r\nMsgId=0\r\nPriority=4\r\nTimeout=5\r\nParam0=1\r\n\
            MsgOgg00=Contact\r\n;SoM_K_Contact.ogg\r\nParam1=2\r\nMsgOgg10=Warship\r\n\
            MsgOgg11=Merchant\r\nParam2=1\r\nMsgOgg20=0;Number -> always put 0\r\n\
            [Msg1]\r\nMsgId=1\r\nParam0=2\r\nMsgOgg00=\r\nMsgOgg01=Firing_tube_1\r\n[Other]\r\nX=1\r\n";
        let msgs = MessageTable::parse("SO", text.as_bytes());
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].priority, 4);
        assert_eq!(msgs[0].timeout, 5.0);
        assert_eq!(
            msgs[0].slots,
            vec![
                vec!["Contact".to_string()],
                vec!["Warship".into(), "Merchant".into()],
                vec!["0".into()]
            ]
        );
        assert_eq!(msgs[1].priority, 10);
        assert_eq!(
            msgs[1].slots[0],
            vec!["".to_string(), "Firing_tube_1".into()]
        );
        let table = MessageTable { messages: msgs };
        assert_eq!(table.find("so", "firing tube 1").map(|m| m.id), Some(1));
        assert_eq!(table.get("SO", 0).map(|m| m.slots.len()), Some(3));
        assert!(table.find("WE", "Contact").is_none());
        assert_eq!(role_of_file("we"), Some("WeO"));
    }

    #[test]
    fn index_and_lookup() {
        let files = [
            "data/Sound/Speech/1/SoM_K_Contact.ogg",
            "data/Sound/Speech/1/SoM_K_2_end.ogg",
            "data/Sound/Speech/1/WeO_S_Tube_1_ready_sir.ogg",
            "data/Sound/Speech/2/SoM_K_Contact.ogg",
            "data/Sound/Speech/1/Cheers01.ogg",
            "data/Sound/Speech/1/readme.txt",
            "data/Sound/Other/1/SoM_K_X.ogg",
        ];
        let idx = SpeechIndex::build("data/Sound/Speech", files);
        assert_eq!(idx.len(), 4);
        assert_eq!(idx.sets(), vec![1, 2]);
        assert_eq!(
            idx.path(1, "SoM", 'K', "contact"),
            Some("data/Sound/Speech/1/SoM_K_Contact.ogg")
        );
        assert_eq!(
            idx.path(1, "WeO", 'S', "Tube 1 ready sir"),
            Some("data/Sound/Speech/1/WeO_S_Tube_1_ready_sir.ogg")
        );
        assert_eq!(idx.path(1, "SoM", 'P', "contact"), None);
        assert_eq!(
            idx.crowd(1, "cheers01"),
            Some("data/Sound/Speech/1/Cheers01.ogg")
        );
        assert_eq!(idx.roles(), vec![("SoM".into(), 3), ("WeO".into(), 1)]);
        assert_eq!(SpeechIndex::number_lines(302), vec!["3", "0", "2_end"]);
        assert_eq!(parse_stem("Cheers01"), None);
    }

    #[test]
    fn root_files_are_the_shared_set() {
        let files = [
            "data/Sound/Speech/1/SoM_K_Contact.ogg",
            "data/Sound/Speech/SoM_K_IncomingTorpedo.ogg",
            "data/Sound/Speech/WaO_K_Smoke_Horizon.ogg",
        ];
        let idx = SpeechIndex::build("data/Sound/Speech", files);
        assert_eq!(idx.sets(), vec![1]);
        assert_eq!(idx.len(), 3);
        assert_eq!(
            idx.path(SHARED_SET, "SoM", 'K', "IncomingTorpedo"),
            Some("data/Sound/Speech/SoM_K_IncomingTorpedo.ogg")
        );
        // Either spelling finds it; numbered sets are exact.
        assert!(idx.path(SHARED_SET, "WaO", 'K', "SmokeHorizon").is_some());
        assert!(idx.path(1, "SoM", 'K', "Incoming_Torpedo").is_none());
    }
}
