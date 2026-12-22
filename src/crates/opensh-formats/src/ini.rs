//! The shared INI dialect (`notes/formats/cfg.md`, "The shared INI dialect").
//!
//! Used by `.cfg .eqp .sns .ini .log` and the `[STRINGS]` `.txt` files. cp1252 text, CRLF
//! (LF tolerated), `;` comments, `[Section]` headers, `Key=value` lines. Keys and section
//! names are matched case-insensitively. The parser is lenient (it accepts every file of
//! the three data sets) and records each deviation from the strict grammar as a
//! [`Warning`]: duplicate keys (first wins), duplicate sections (merged), keys before the
//! first section (section `""`), unparseable lines (ignored) and headers with trailing text.

use std::collections::{HashMap, HashSet};

use crate::text::decode_cp1252;

/// How inline `;` comments are treated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comments {
    /// `.cfg .eqp .sns .ini`: `Key=value ;comment` — strip from the first `;` outside double
    /// quotes, except in `Text`/`EntryText` values, where `;` is data.
    Inline,
    /// `.log`, `.txt`: only whole-line `;` comments; a `;` in a value is data.
    LineOnly,
}

impl Comments {
    /// The comment style for a file extension (without dot, any case).
    pub fn for_extension(ext: &str) -> Comments {
        match ext.to_ascii_lowercase().as_str() {
            "log" | "txt" => Comments::LineOnly,
            _ => Comments::Inline,
        }
    }
}

/// One `Key=value` line.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Key as written (trimmed).
    pub key: String,
    /// Value (trimmed, inline comment removed).
    pub value: String,
    /// 1-based line number.
    pub line: usize,
}

/// A section with its entries in file order (duplicates kept; lookups take the first: in the
/// data a repeated key is a leftover line below the entry it belongs to).
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// Section name as first written (`""` for keys before any header).
    pub name: String,
    /// Entries in file order.
    pub entries: Vec<Entry>,
}

impl Section {
    /// The value of `key` (case-insensitive; the first occurrence wins).
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|e| e.key.eq_ignore_ascii_case(key))
            .map(|e| e.value.as_str())
    }

    /// Distinct keys in first-appearance order, each with its effective (first) value.
    pub fn pairs(&self) -> Vec<(&str, &str)> {
        let mut out: Vec<(&str, &str)> = Vec::new();
        for e in &self.entries {
            if !out.iter().any(|(k, _)| k.eq_ignore_ascii_case(&e.key)) {
                out.push((&e.key, &e.value));
            }
        }
        out
    }

    /// Boolean value: `yes/no`, `true/false` (any case) or a number (non-zero = true).
    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.get(key).and_then(parse_bool)
    }

    /// Floating-point value.
    pub fn get_f64(&self, key: &str) -> Option<f64> {
        self.get(key).and_then(parse_f64)
    }

    /// Integer value, decimal or `0x` hexadecimal.
    pub fn get_i64(&self, key: &str) -> Option<i64> {
        self.get(key).and_then(parse_i64)
    }

    /// The value of `key` before any `;` (even inside quotes), trimmed; `None` if empty.
    pub fn value(&self, key: &str) -> Option<&str> {
        self.get(key).map(value_part).filter(|v| !v.is_empty())
    }

    /// [`Section::value`] as a float.
    pub fn num(&self, key: &str) -> Option<f64> {
        self.value(key).and_then(parse_f64)
    }

    /// Integer value (or a finite float truncated toward zero), else `default`.
    pub fn int_or(&self, key: &str, default: i64) -> i64 {
        self.get_i64(key)
            .or_else(|| {
                self.get_f64(key)
                    .filter(|v| v.is_finite())
                    .map(|v| v as i64)
            })
            .unwrap_or(default)
    }

    /// Finite float value, else `default`.
    pub fn float_or(&self, key: &str, default: f64) -> f64 {
        self.get_f64(key)
            .filter(|v| v.is_finite())
            .unwrap_or(default)
    }

    /// The value of `key` as an owned string, empty if missing.
    pub fn text(&self, key: &str) -> String {
        self.get(key).unwrap_or_default().to_string()
    }
}

/// Entries from which a section's repeated-key check uses a set of its keys.
const KEY_SET_FROM: usize = 32;

/// Kinds of deviation from the strict grammar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WarningKind {
    /// A key repeated within a section (the first value wins).
    DuplicateKey {
        /// Section name.
        section: String,
        /// The repeated key.
        key: String,
    },
    /// A section header repeated (entries are merged into the first).
    DuplicateSection(String),
    /// A key before the first section header (stored in section `""`).
    KeyBeforeSection,
    /// A header followed by text that is neither blank nor a comment.
    HeaderTrailingText,
    /// A line that is not blank, a comment, a header or `key=value` (ignored).
    BadLine,
}

/// A deviation from the strict grammar, with its 1-based line number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    /// 1-based line number.
    pub line: usize,
    /// What was found.
    pub kind: WarningKind,
}

/// A parsed INI document.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ini {
    /// Sections in first-appearance order (names unique, case-insensitively).
    pub sections: Vec<Section>,
    /// Deviations from the strict grammar.
    pub warnings: Vec<Warning>,
}

impl Ini {
    /// Parses cp1252 bytes.
    pub fn parse(bytes: &[u8], comments: Comments) -> Ini {
        Ini::parse_str(&decode_cp1252(bytes), comments)
    }

    /// Parses already decoded text.
    pub fn parse_str(text: &str, comments: Comments) -> Ini {
        let mut ini = Ini::default();
        // Section index by lowercase name: keeps parsing linear in the number of sections
        // (the campaign layers have tens of thousands).
        let mut by_name: HashMap<String, usize> = HashMap::new();
        // Lower-cased keys of the large sections (built once one has `KEY_SET_FROM`
        // entries): the repeated-key check stays linear in the number of keys (a patrol
        // save's sensor section has hundreds of thousands; a scan per key took 97 s).
        let mut key_sets: Vec<Option<HashSet<String>>> = Vec::new();
        let mut current: Option<usize> = None;
        for (i, raw) in text.split('\n').enumerate() {
            let line_no = i + 1;
            let line = raw.strip_suffix('\r').unwrap_or(raw).trim();
            if line.is_empty() || line.starts_with(';') {
                continue;
            }
            if let Some(after) = line.strip_prefix('[')
                && let Some(close) = after.find(']')
            {
                let name = after[..close].trim();
                let trailing = after[close + 1..].trim();
                if !trailing.is_empty() && !trailing.starts_with(';') {
                    ini.warn(line_no, WarningKind::HeaderTrailingText);
                }
                current = Some(ini.open_section(&mut by_name, name, line_no));
                continue;
            }
            let Some(eq) = line.find('=') else {
                ini.warn(line_no, WarningKind::BadLine);
                continue;
            };
            let key = line[..eq].trim();
            if key.is_empty() || key.starts_with('[') || key.starts_with(']') {
                ini.warn(line_no, WarningKind::BadLine);
                continue;
            }
            let mut value = &line[eq + 1..];
            if comments == Comments::Inline
                && !key.eq_ignore_ascii_case("text")
                && !key.eq_ignore_ascii_case("entrytext")
            {
                value = strip_inline_comment(value);
            }
            let value = value.trim();
            let index = match current {
                Some(i) => i,
                None => {
                    ini.warn(line_no, WarningKind::KeyBeforeSection);
                    let i = ini.open_section(&mut by_name, "", line_no);
                    current = Some(i);
                    i
                }
            };
            let section = &mut ini.sections[index];
            if key_sets.len() <= index {
                key_sets.resize_with(index + 1, || None);
            }
            let set = &mut key_sets[index];
            if set.is_none() && section.entries.len() >= KEY_SET_FROM {
                *set = Some(
                    section
                        .entries
                        .iter()
                        .map(|e| e.key.to_ascii_lowercase())
                        .collect(),
                );
            }
            let repeated = match set {
                Some(set) => !set.insert(key.to_ascii_lowercase()),
                None => section
                    .entries
                    .iter()
                    .any(|e| e.key.eq_ignore_ascii_case(key)),
            };
            if repeated {
                let kind = WarningKind::DuplicateKey {
                    section: section.name.clone(),
                    key: key.to_string(),
                };
                section.entries.push(Entry {
                    key: key.to_string(),
                    value: value.to_string(),
                    line: line_no,
                });
                ini.warn(line_no, kind);
            } else {
                section.entries.push(Entry {
                    key: key.to_string(),
                    value: value.to_string(),
                    line: line_no,
                });
            }
        }
        ini
    }

    /// The section named `name` (case-insensitive).
    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(name))
    }

    /// Shortcut: value of `key` in section `section`.
    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.section(section).and_then(|s| s.get(key))
    }

    /// True if the file follows the strict grammar.
    pub fn is_strict(&self) -> bool {
        self.warnings.is_empty()
    }

    fn warn(&mut self, line: usize, kind: WarningKind) {
        self.warnings.push(Warning { line, kind });
    }

    /// Returns the index of the section `name`, creating it if new.
    fn open_section(
        &mut self,
        by_name: &mut HashMap<String, usize>,
        name: &str,
        line: usize,
    ) -> usize {
        if let Some(&i) = by_name.get(&name.to_ascii_lowercase()) {
            // The implicit "" section is only opened once, by the first global key.
            if !name.is_empty() {
                self.warn(line, WarningKind::DuplicateSection(name.to_string()));
            }
            return i;
        }
        self.sections.push(Section {
            name: name.to_string(),
            entries: Vec::new(),
        });
        by_name.insert(name.to_ascii_lowercase(), self.sections.len() - 1);
        self.sections.len() - 1
    }
}

/// Removes an inline `;` comment that is outside double quotes.
fn strip_inline_comment(value: &str) -> &str {
    let mut quoted = false;
    for (i, c) in value.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => return &value[..i],
            _ => {}
        }
    }
    value
}

/// `yes/no`, `true/false` (any case), or a number (non-zero = true).
pub fn parse_bool(s: &str) -> Option<bool> {
    let t = s.trim();
    if t.eq_ignore_ascii_case("yes") || t.eq_ignore_ascii_case("true") {
        Some(true)
    } else if t.eq_ignore_ascii_case("no") || t.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        parse_f64(t).map(|v| v != 0.0)
    }
}

/// A raw value's text before any `;` (even inside quotes), trimmed: [`Section::value`] for text
/// that is not in a [`Section`] (a hand-split line).
pub fn value_part(s: &str) -> &str {
    s.split(';').next().unwrap_or(s).trim()
}

/// A float, with or without a decimal point (`1`, `1.5`, `.5`, `-2.`).
pub fn parse_f64(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok()
}

/// A float that may be written with a decimal comma (`1,5`; seen in a mod's cfg): every
/// `,` read as `.`.
pub fn parse_f64_comma(s: &str) -> Option<f64> {
    s.trim().replace(',', ".").parse::<f64>().ok()
}

/// An integer, decimal or `0x` hexadecimal (hex values up to 32 bits, as used for colours,
/// are returned as their unsigned value).
pub fn parse_i64(s: &str) -> Option<i64> {
    let t = s.trim();
    let (neg, digits) = match t.strip_prefix('-') {
        Some(d) => (true, d),
        None => (false, t),
    };
    let v = if let Some(hex) = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        i64::from_str_radix(hex, 16).ok()?
    } else {
        digits.parse::<i64>().ok()?
    };
    Some(if neg { -v } else { v })
}

/// Splits a comma-separated list, trimming items (empty items are kept).
pub fn split_list(s: &str) -> Vec<&str> {
    s.split(',').map(str::trim).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_part_stops_at_the_first_semicolon() {
        assert_eq!(value_part("  12.5 ; km"), "12.5");
        assert_eq!(value_part("\"a;b\""), "\"a");
        assert_eq!(value_part(";x"), "");
        assert_eq!(value_part("plain"), "plain");
    }

    #[test]
    fn repeated_keys_of_large_sections_are_found_as_in_small_ones() {
        let mut text = String::from("[Big]\n");
        for i in 0..100 {
            text += &format!("K{i}=v{i}\n");
        }
        text += "k7=again\nK99=last\n[Big]\nk0=merged\n";
        let ini = Ini::parse_str(&text, Comments::LineOnly);
        let repeated: Vec<_> = ini
            .warnings
            .iter()
            .filter_map(|w| match &w.kind {
                WarningKind::DuplicateKey { key, .. } => Some((w.line, key.as_str())),
                _ => None,
            })
            .collect();
        assert_eq!(repeated, vec![(102, "k7"), (103, "K99"), (105, "k0")]);
        assert_eq!(ini.sections[0].entries.len(), 103);
    }

    const SAMPLE: &str = "; header comment\r\n\
        [Unit] ;the unit\r\n\
        ClassName=NDD_Test\r\n\
        Visual range factor = 1.5\t; tabs and comment\r\n\
        Destructible=YES\r\n\
        Color=0x70FF00FF\r\n\
        Path=170,675 300,675\r\n\
        Quote=\"a;b\",c ; real comment\r\n\
        Text=keep ; this\r\n\
        \r\n\
        [unit]\r\n\
        classname=Leftover\r\n\
        Added=1\r\n\
        [Other]\r\n\
        Empty=\r\n\
        stray line\r\n\
        [Hdr] trailing\r\n\
        =novalue";

    #[test]
    fn parses_dialect() {
        let ini = Ini::parse_str(SAMPLE, Comments::Inline);
        let unit = ini.section("UNIT").unwrap();
        assert_eq!(unit.name, "Unit");
        assert_eq!(unit.get("classname"), Some("NDD_Test"));
        assert_eq!(unit.get("added"), Some("1"), "merged");
        assert_eq!(unit.get_f64("visual range factor"), Some(1.5));
        assert_eq!(unit.get_bool("destructible"), Some(true));
        assert_eq!(unit.get_i64("color"), Some(0x70FF00FF));
        assert_eq!(unit.get("Path"), Some("170,675 300,675"));
        assert_eq!(unit.get("Quote"), Some("\"a;b\",c"));
        assert_eq!(unit.get("Text"), Some("keep ; this"));
        assert_eq!(unit.pairs()[0], ("ClassName", "NDD_Test"));
        assert_eq!(ini.get("other", "empty"), Some(""));
        assert_eq!(ini.sections.len(), 3);
        let kinds: Vec<_> = ini.warnings.iter().map(|w| (w.line, &w.kind)).collect();
        assert_eq!(
            kinds,
            [
                (11, &WarningKind::DuplicateSection("unit".into())),
                (
                    12,
                    &WarningKind::DuplicateKey {
                        section: "Unit".into(),
                        key: "classname".into()
                    }
                ),
                (16, &WarningKind::BadLine),
                (17, &WarningKind::HeaderTrailingText),
                (18, &WarningKind::BadLine),
            ]
        );
    }

    #[test]
    fn line_only_comments_and_global_keys() {
        let ini = Ini::parse_str("A=1;2\nB = x\n[S]\nC=3", Comments::LineOnly);
        assert_eq!(ini.get("", "a"), Some("1;2"));
        assert_eq!(ini.get("s", "c"), Some("3"));
        assert_eq!(ini.warnings.len(), 1);
        assert_eq!(ini.warnings[0].kind, WarningKind::KeyBeforeSection);
    }

    #[test]
    fn decodes_cp1252_bytes() {
        let ini = Ini::parse(b"[S]\r\nName=M\xFCller\r\n", Comments::Inline);
        assert_eq!(ini.get("s", "name"), Some("Müller"));
        assert!(ini.is_strict());
    }

    #[test]
    fn value_helpers() {
        assert_eq!(parse_bool("False"), Some(false));
        assert_eq!(parse_bool("1.0"), Some(true));
        assert_eq!(parse_bool("maybe"), None);
        assert_eq!(parse_f64(".5"), Some(0.5));
        assert_eq!(parse_i64("-12"), Some(-12));
        assert_eq!(parse_i64("0xFF"), Some(255));
        assert_eq!(split_list("1, 2,,3"), ["1", "2", "", "3"]);
        assert_eq!(Comments::for_extension("LOG"), Comments::LineOnly);
        assert_eq!(parse_f64_comma(" 1,5 "), Some(1.5));
    }

    #[test]
    fn section_helpers() {
        let ini = Ini::parse_str(
            "[S]\nA=\"x;y\"\nB=2.7\nC=0x10\nD=inf\nE=;\n",
            Comments::Inline,
        );
        let s = ini.section("S").unwrap();
        assert_eq!(s.value("A"), Some("\"x"));
        assert_eq!(s.value("E"), None);
        assert_eq!(s.num("B"), Some(2.7));
        assert_eq!(s.int_or("B", 0), 2);
        assert_eq!(s.int_or("C", 0), 16);
        assert_eq!(s.int_or("Z", 7), 7);
        assert_eq!(s.float_or("D", 1.0), 1.0);
        assert_eq!(s.text("Z"), "");
    }
}
