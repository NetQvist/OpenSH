//! Message lines by string id: the data set's string table over OpenSH's own table
//! (`documentation/game/event-log.md`, "Where a line's text comes from").
//!
//! Code holds string ids only, never message text. A line resolves, in order, to
//! 1. the set's own string in the text language (`data/Menu/<lang>_menu.txt`; an id that
//!    table lacks from the set's English table, `opensh_assets::language::load_menu_table`);
//! 2. OpenSH's own table for lines only OpenSH has ([`OWN_FIRST`] and up), by id: a data or
//!    mod layer's `data/Menu/<lang>_opensh.txt`, the tracked `strings/<lang>_opensh.txt` of
//!    this crate (English and German), a layer's `data/Menu/en_opensh.txt`, the tracked
//!    `strings/en_opensh.txt` ([`own_lines`]; loaded by `opensh_assets::language`): a line missing in the language is English;
//! 3. nothing: the line is not shown (a set without the line has no such message). The first
//!    miss of an id is logged once per table; [`LineTable::showing_ids`] (and debug builds) show the
//!    bare id `#<id>` instead.
//!
//! The shown part of a value is the text before its first `;` (the sets' authors comment
//! after a `;`, e.g. the argument names of the hydrophone lines), without trailing blanks.

use std::sync::OnceLock;

use crate::menu::StringTable;

/// The first id of OpenSH's own lines; no set's string table goes past 5020.
pub const OWN_FIRST: u32 = 90000;

/// Where a data set or a mod may override OpenSH's own English lines by id.
pub const OWN_TABLE_PATH: &str = "data/Menu/en_opensh.txt";

/// OpenSH's own lines (our words), built into the program.
const OWN_TABLE: &[u8] = include_bytes!("../strings/en_opensh.txt");

/// OpenSH's own lines in German (our translation), built into the program.
const OWN_TABLE_DE: &[u8] = include_bytes!("../strings/de_opensh.txt");

/// Where a data set or a mod may override OpenSH's own lines of `lang` by id.
pub fn own_table_path(lang: &str) -> String {
    let lang = crate::language::code(lang).unwrap_or(crate::language::ENGLISH);
    format!("data/Menu/{lang}_opensh.txt")
}

/// OpenSH's own lines for `lang` over the built-in English ones, for [`LineTable::new`] and
/// [`own_line`]: by id, a layer's `data/Menu/<lang>_opensh.txt` (`layer`), the built-in
/// `<lang>` table, a layer's `data/Menu/en_opensh.txt` (`english_layer`); the built-in
/// English table stays the last fallback of the lookups.
pub fn own_lines(lang: &str, layer: StringTable, english_layer: StringTable) -> StringTable {
    let lang = crate::language::code(lang).unwrap_or(crate::language::ENGLISH);
    if lang == crate::language::ENGLISH {
        return english_layer;
    }
    let mut own = layer;
    if let Some(t) = built_in_for(lang) {
        own.fill_from(t);
    }
    own.fill_from(&english_layer);
    own
}

/// The built-in own table of a language (English, German), parsed once.
pub fn built_in_for(lang: &str) -> Option<&'static StringTable> {
    static DE: OnceLock<StringTable> = OnceLock::new();
    match crate::language::code(lang)? {
        "en" => Some(built_in()),
        "de" => Some(DE.get_or_init(|| StringTable::parse(OWN_TABLE_DE))),
        _ => None,
    }
}

/// The shown part of a string table value: before the first `;`, trailing blanks trimmed.
pub fn display_part(value: &str) -> &str {
    value.split(';').next().unwrap_or(value).trim_end()
}

/// OpenSH's own line `id`: a layer's override `own` (empty if none) over the built-in
/// table; the shown part. For callers that keep the set's table apart (the menus).
pub fn own_line(own: &StringTable, id: u32) -> Option<&str> {
    own.get(id).or_else(|| built_in().get(id)).map(display_part)
}

/// The built-in own table, parsed once.
fn built_in() -> &'static StringTable {
    static TABLE: OnceLock<StringTable> = OnceLock::new();
    TABLE.get_or_init(|| StringTable::parse(OWN_TABLE))
}

/// The `#<id>` texts of the ids a [`LineTable`] was asked for and has no line for, one per
/// distinct id, kept for the table's life: an append-only list whose entries never move, so
/// the table hands out `&str` into it. Each id's first miss is logged.
#[derive(Debug, Clone, Default)]
struct Missed(OnceLock<Box<(u32, Box<str>, Missed)>>);

impl Missed {
    fn text(&self, id: u32) -> &str {
        let mut at = self;
        loop {
            let mut added = false;
            let entry = at.0.get_or_init(|| {
                added = true;
                Box::new((id, format!("#{id}").into(), Missed::default()))
            });
            if entry.0 == id {
                if added {
                    tracing::warn!("message line {id}: no text in the data or OpenSH's own table");
                }
                return &entry.1;
            }
            at = &entry.2;
        }
    }
}

/// A set's message lines over OpenSH's own (see the module documentation).
#[derive(Debug, Clone)]
pub struct LineTable {
    data: StringTable,
    /// A data or mod layer's `en_opensh.txt` (overrides the built-in own lines by id).
    own: StringTable,
    show_ids: bool,
    /// The ids asked for that no table has.
    missed: Missed,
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
            missed: Missed::default(),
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
        match self.get(id) {
            Some(t) => t,
            None => {
                let shown = self.missed.text(id);
                if self.show_ids { shown } else { "" }
            }
        }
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
    fn missing_ids_are_kept_once_by_the_table() {
        let t = LineTable::default().showing_ids();
        let first: *const str = t.text(8);
        assert_eq!(t.text(9), "#9");
        assert_eq!(t.text(8), "#8");
        assert!(std::ptr::eq(first, t.text(8)), "one entry per id");
        let copy = t.clone();
        assert_eq!(copy.text(9), "#9");
        let mut n = 0;
        let mut at = &t.missed;
        while let Some(e) = at.0.get() {
            n += 1;
            at = &e.2;
        }
        assert_eq!(n, 2);
    }

    #[test]
    fn own_ids_are_past_every_set() {
        let own = StringTable::parse(OWN_TABLE);
        assert!(!own.is_empty());
        for id in 0..OWN_FIRST {
            assert!(own.get(id).is_none(), "own id {id} below {OWN_FIRST}");
        }
    }

    #[test]
    fn german_own_lines_fall_back_to_english() {
        let de = built_in_for("ge").expect("German own table");
        let en = built_in();
        assert!(
            de.ids().all(|id| en.get(id).is_some()),
            "German ids are English ids"
        );
        // A line missing in German (none in our table; a layer's file may lack one) is the
        // English one; a layer's German line wins over ours.
        let layer_de = StringTable::parse(b"[STRINGS]\r\n90000=Mod\r\n");
        let english_layer = StringTable::parse(b"[STRINGS]\r\n90001=Mod EN\r\n");
        let own = own_lines("de", layer_de, english_layer);
        let t = LineTable::new(StringTable::default(), own);
        assert_eq!(t.get(OWN_FIRST), Some("Mod"));
        assert_eq!(
            t.get(OWN_FIRST + 1),
            de.get(OWN_FIRST + 1).map(display_part)
        );
        let english = LineTable::new(StringTable::default(), StringTable::default());
        assert_eq!(english.get(OWN_FIRST), en.get(OWN_FIRST).map(display_part));
        assert_eq!(own_table_path("de"), "data/Menu/de_opensh.txt");
        assert!(built_in_for("fr").is_none());
    }

    #[test]
    fn every_english_own_line_has_a_german_one() {
        let de = built_in_for("de").expect("German own table");
        let mut missing: Vec<u32> = built_in()
            .ids()
            .filter(|&id| de.get(id).is_none())
            .collect();
        missing.sort_unstable();
        assert!(
            missing.is_empty(),
            "no German line (strings/de_opensh.txt): {missing:?}"
        );
        let fields = |s: &str| {
            s.match_indices('%')
                .map(|(i, _)| s[i..].chars().find(|c| c.is_ascii_alphabetic()))
                .collect::<Vec<_>>()
        };
        for id in built_in().ids() {
            let (e, d) = (built_in().get(id).unwrap(), de.get(id).unwrap());
            assert_eq!(fields(e), fields(d), "{id}: fields differ");
            assert!(!d.contains(';'), "{id}: a `;` cuts the line");
        }
    }
}
