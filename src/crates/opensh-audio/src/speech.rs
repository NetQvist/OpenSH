//! Crew voice lines: the `.ogg` files under `data/Sound/<speech folder>/<n>/` that the sound
//! table does not reference (`notes/formats/sdl.md`, `media.md`).
//!
//! File names follow `<Role>_<Mood>_<Line>.ogg` (role codes such as `SoM`, `WeO`, `ChE`,
//! `RaM`, `NaO`, `WaO`; mood one letter `K`, `P` or `S`; the line is the spoken text with
//! `_` for spaces, or a digit with an optional `_end` variant for read-out numbers). A few
//! files without the pattern are crowd sounds (cheers, coughing, ...). Each numbered folder
//! holds one complete set (Likely one voice cast per set). Meaning of the mood letters:
//! Unknown. Everything here is from the file names only.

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
            let (Some(set), Some(file), None) = (segs.next(), segs.next(), segs.next()) else {
                continue;
            };
            let Ok(set) = set.parse::<u32>() else {
                continue;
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
        self.lines.get(&key).map(String::as_str)
    }

    /// Path of a crowd sound (a file without the role pattern), by stem.
    pub fn crowd(&self, set: u32, stem: &str) -> Option<&str> {
        self.other
            .get(&(set, stem.to_lowercase()))
            .map(String::as_str)
    }

    /// The voice sets present, sorted.
    pub fn sets(&self) -> Vec<u32> {
        let mut v: Vec<u32> = self.lines.keys().map(|k| k.set).collect();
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
