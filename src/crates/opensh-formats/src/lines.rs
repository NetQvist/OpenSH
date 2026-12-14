//! Message lines by string id: the data set's string table over OpenSH's own table
//! (`documentation/game/event-log.md`, "Where a line's text comes from").
//!
//! Code holds string ids only, never message text. A line resolves, in order, to
//! 1. the set's own string (`data/Menu/<lang>_menu.txt`);
//! 2. OpenSH's own table for lines only OpenSH has ([`OWN_FIRST`] and up): the tracked
//!    `strings/en_opensh.txt` of this crate, overridden by id by a `data/Menu/en_opensh.txt`
//!    in the data or a mod layer;
//! 3. nothing: the line is not shown (a set without the line has no such message). The first
//!    miss of an id is logged once; [`LineTable::showing_ids`] (and debug builds) show the
//!    bare id `#<id>` instead.
//!
//! The shown part of a value is the text before its first `;` (the sets' authors comment
//! after a `;`, e.g. the argument names of the hydrophone lines), without trailing blanks.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use crate::menu::StringTable;

/// The first id of OpenSH's own lines; no set's string table goes past 5020.
pub const OWN_FIRST: u32 = 90000;

/// Where a data set or a mod may override OpenSH's own lines by id.
pub const OWN_TABLE_PATH: &str = "data/Menu/en_opensh.txt";

/// OpenSH's own lines (our words), built into the program.
const OWN_TABLE: &[u8] = include_bytes!("../strings/en_opensh.txt");

/// The shown part of a string table value: before the first `;`, trailing blanks trimmed.
pub fn display_part(value: &str) -> &str {
    value.split(';').next().unwrap_or(value).trim_end()
}

/// The built-in own table, parsed once.
fn built_in() -> &'static StringTable {
    static TABLE: OnceLock<StringTable> = OnceLock::new();
    TABLE.get_or_init(|| StringTable::parse(OWN_TABLE))
}

/// The text shown for an id no table has: `#<id>` when ids are shown (kept for the
/// program's life; one per distinct id), else empty. Logs each id's first miss once.
fn missing(id: u32, show_id: bool) -> &'static str {
    static SEEN: OnceLock<Mutex<HashMap<u32, &'static str>>> = OnceLock::new();
    let mut seen = SEEN
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let shown = *seen.entry(id).or_insert_with(|| {
        tracing::warn!("message line {id}: no text in the data or OpenSH's own table");
        Box::leak(format!("#{id}").into_boxed_str())
    });
    if show_id { shown } else { "" }
}

/// A set's message lines over OpenSH's own (see the module documentation).
#[derive(Debug, Clone)]
pub struct LineTable {
    data: StringTable,
    /// A data or mod layer's `en_opensh.txt` (overrides the built-in own lines by id).
    own: StringTable,
    show_ids: bool,
}

impl Default for LineTable {
    /// No data: only OpenSH's own lines; ids shown in debug builds.
    fn default() -> Self {
        Self::new(StringTable::default(), StringTable::default())
    }
}

impl LineTable {
    /// The set's string table and a layer's own-table override (empty if none).
    pub fn new(data: StringTable, own: StringTable) -> Self {
        Self {
            data,
            own,
            show_ids: cfg!(debug_assertions),
        }
    }

    /// The same, with every missing line shown as its bare id (tests, debugging).
    pub fn showing_ids(mut self) -> Self {
        self.show_ids = true;
        self
    }

    /// The shown text of `id` if the set or OpenSH's own table has it.
    pub fn get(&self, id: u32) -> Option<&str> {
        self.data
            .get(id)
            .or_else(|| self.own.get(id))
            .or_else(|| built_in().get(id))
            .map(display_part)
    }

    /// The set (or OpenSH's own table) has the line.
    pub fn has(&self, id: u32) -> bool {
        self.get(id).is_some()
    }

    /// The set's own string table has the line (not OpenSH's).
    pub fn data_has(&self, id: u32) -> bool {
        self.data.get(id).is_some()
    }

    /// The shown text of `id`; empty (or `#<id>` when ids are shown) if no table has it.
    pub fn text(&self, id: u32) -> &str {
        self.get(id).unwrap_or_else(|| missing(id, self.show_ids))
    }

    /// The raw data table (values as stored, with any `;` part).
    pub fn data(&self) -> &StringTable {
        &self.data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_data_then_own_then_nothing() {
        let data = StringTable::parse(b"[STRINGS]\r\n7=Seven ;a comment\r\n90000=Overridden\r\n");
        let t = LineTable::new(data, StringTable::default()).showing_ids();
        assert_eq!(t.text(7), "Seven");
        assert_eq!(t.text(90000), "Overridden");
        assert!(built_in().get(OWN_FIRST + 1).is_some(), "own table read");
        assert_eq!(
            t.get(OWN_FIRST + 1),
            built_in().get(OWN_FIRST + 1).map(display_part)
        );
        assert_eq!(t.text(8), "#8");
        assert!(!t.has(8));
        let quiet = LineTable {
            show_ids: false,
            ..t
        };
        assert_eq!(quiet.text(8), "");
    }

    #[test]
    fn own_ids_are_past_every_set() {
        let own = StringTable::parse(OWN_TABLE);
        assert!(!own.is_empty());
        for id in 0..OWN_FIRST {
            assert!(own.get(id).is_none(), "own id {id} below {OWN_FIRST}");
        }
    }
}
