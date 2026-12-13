//! The document model of a save: named sections of `Key=value` lines in order, read with
//! the shared INI reader and written back as text. Upgrade steps edit it; the kinds read
//! and write their fields through it with errors that name the section and key.

use std::collections::HashMap;
use std::str::FromStr;

use opensh_formats::ini::{Comments, Ini};

use crate::SaveError;

/// A value made safe for one line: line breaks become spaces, ends trimmed.
pub fn clean_value(s: &str) -> String {
    s.replace(['\r', '\n'], " ").trim().to_string()
}

/// One `[section]` with its keys in order (keys unique, case-insensitively). Lookups go
/// through an index, so a section of many thousand keys (a patrol save's subsystem
/// sections) reads in linear time.
#[derive(Debug, Clone, Default)]
pub struct DocSection {
    /// The name as written.
    pub name: String,
    entries: Vec<(String, String)>,
    /// Lower-cased key → position in `entries`.
    index: HashMap<String, usize>,
}

impl PartialEq for DocSection {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name && self.entries == other.entries
    }
}

impl DocSection {
    /// An empty section.
    pub fn new(name: &str) -> DocSection {
        DocSection {
            name: name.to_string(),
            entries: Vec::new(),
            index: HashMap::new(),
        }
    }

    fn position(&self, key: &str) -> Option<usize> {
        if key.bytes().any(|b| b.is_ascii_uppercase()) {
            self.index.get(&key.to_ascii_lowercase()).copied()
        } else {
            self.index.get(key).copied()
        }
    }

    /// The number of keys.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// No keys.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Sets `key` to `value` as given (no cleaning; the caller's value has no line break).
    fn set_raw(&mut self, key: &str, value: String) {
        match self.position(key) {
            Some(i) => self.entries[i].1 = value,
            None => {
                self.index
                    .insert(key.to_ascii_lowercase(), self.entries.len());
                self.entries.push((key.to_string(), value));
            }
        }
    }

    /// The keys and values in order.
    pub fn entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// The value of `key` (case-insensitive), as written (may be empty).
    pub fn get(&self, key: &str) -> Option<&str> {
        self.position(key).map(|i| self.entries[i].1.as_str())
    }

    /// Sets `key` (replacing its value in place, else appending); the value is
    /// [`clean_value`]d.
    pub fn set(&mut self, key: &str, value: impl ToString) -> &mut Self {
        let value = value.to_string();
        let value = if value.contains(['\r', '\n']) || value.trim().len() != value.len() {
            clean_value(&value)
        } else {
            value
        };
        self.set_raw(key, value);
        self
    }

    /// Removes `key`; its value, if it was there.
    pub fn remove(&mut self, key: &str) -> Option<String> {
        let i = self.position(key)?;
        let (_, value) = self.entries.remove(i);
        self.index.clear();
        for (j, (k, _)) in self.entries.iter().enumerate() {
            self.index.insert(k.to_ascii_lowercase(), j);
        }
        Some(value)
    }

    /// A required value: [`SaveError::Missing`] (naming the field) when absent or empty.
    pub fn require(&self, key: &str) -> Result<&str, SaveError> {
        self.get(key)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| SaveError::Missing {
                section: self.name.clone(),
                key: key.to_string(),
            })
    }

    /// A required value parsed: [`SaveError::Missing`] or [`SaveError::Bad`].
    pub fn parse<T: FromStr>(&self, key: &str) -> Result<T, SaveError> {
        let v = self.require(key)?;
        v.trim().parse().map_err(|_| self.bad(key, v))
    }

    /// An optional value parsed: `Ok(None)` when absent or empty, [`SaveError::Bad`] when
    /// it does not parse.
    pub fn parse_opt<T: FromStr>(&self, key: &str) -> Result<Option<T>, SaveError> {
        match self.get(key).filter(|v| !v.is_empty()) {
            None => Ok(None),
            Some(v) => v.trim().parse().map(Some).map_err(|_| self.bad(key, v)),
        }
    }

    /// A [`SaveError::Bad`] for `key` in this section.
    pub fn bad(&self, key: &str, value: &str) -> SaveError {
        SaveError::Bad {
            section: self.name.clone(),
            key: key.to_string(),
            value: value.to_string(),
        }
    }
}

/// A save document: sections in order (names unique, case-insensitively).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SaveDoc {
    sections: Vec<DocSection>,
}

impl SaveDoc {
    /// An empty document.
    pub fn new() -> SaveDoc {
        SaveDoc::default()
    }

    /// Parses save text (the shared INI dialect, whole-line comments; a repeated key keeps
    /// the last value, a repeated section is merged).
    pub fn parse(text: &str) -> SaveDoc {
        let ini = Ini::parse_str(text, Comments::LineOnly);
        let mut doc = SaveDoc::new();
        for s in &ini.sections {
            let out = doc.section_mut(&s.name);
            for (k, v) in s.pairs() {
                out.set_raw(k, v.to_string());
            }
        }
        doc
    }

    /// The sections in order.
    pub fn sections(&self) -> &[DocSection] {
        &self.sections
    }

    /// The section `name` (case-insensitive).
    pub fn section(&self, name: &str) -> Option<&DocSection> {
        self.sections
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(name))
    }

    /// A required section: [`SaveError::Missing`] (key `""`) when absent.
    pub fn require(&self, name: &str) -> Result<&DocSection, SaveError> {
        self.section(name).ok_or_else(|| SaveError::Missing {
            section: name.to_string(),
            key: String::new(),
        })
    }

    /// The section `name`, appended when absent.
    pub fn section_mut(&mut self, name: &str) -> &mut DocSection {
        let i = match self
            .sections
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(name))
        {
            Some(i) => i,
            None => {
                self.sections.push(DocSection::new(name));
                self.sections.len() - 1
            }
        };
        &mut self.sections[i]
    }

    /// Appends `section` (merging into one of the same name).
    pub fn push_section(&mut self, section: DocSection) {
        let out = self.section_mut(&section.name);
        for (k, v) in section.entries {
            out.set(&k, v);
        }
    }

    /// Puts `section` first (replacing one of the same name).
    pub fn insert_first(&mut self, section: DocSection) {
        self.remove_section(&section.name);
        self.sections.insert(0, section);
    }

    /// Removes the section `name`; it, if it was there.
    pub fn remove_section(&mut self, name: &str) -> Option<DocSection> {
        let i = self
            .sections
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(name))?;
        Some(self.sections.remove(i))
    }

    /// The document as text: sections separated by a blank line, `Key=value` lines, LF.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for (i, s) in self.sections.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            out.push_str(&format!("[{}]\n", s.name));
            for (k, v) in &s.entries {
                out.push_str(&format!("{k}={v}\n"));
            }
        }
        out
    }
}
