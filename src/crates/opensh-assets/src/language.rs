//! The languages a data set provides and each language's texts (`documentation/game/
//! languages.md`), read through the VFS so mod layers add or replace them.
//!
//! A language is offered for texts when its menu table `data/Menu/<code>_menu.txt` is
//! present, for voices when its `Localization.cfg [Speech]` folder has files, for the
//! keyboard when its `data/Cfg/Commands_<code>.cfg` is present. The data's own choice is
//! `Main.cfg [SETTINGS] TextsLanguage` / `VoicesLanguage`, indices into the data's order
//! ([`opensh_formats::language::CODES`]).

use opensh_formats::help::{HelpText, help_path};
use opensh_formats::ini::{Comments, Ini};
use opensh_formats::language::{CODES, ENGLISH, code, menu_path};
use opensh_formats::lines::{LineTable, OWN_TABLE_PATH, own_lines, own_table_path};
use opensh_formats::menu::StringTable;
use opensh_vfs::Vfs;

const LOCALIZATION: &str = "data/Cfg/Localization.cfg";
const MAIN_CFG: &str = "data/Cfg/Main.cfg";

/// The languages whose menu string table the data (or a mod layer) has, in the data's order.
pub fn text_languages(vfs: &Vfs) -> Vec<&'static str> {
    CODES
        .into_iter()
        .filter(|c| vfs.exists(&menu_path(c)))
        .collect()
}

/// The languages whose `Localization.cfg [Speech]` folder has files, in the data's order.
pub fn voice_languages(vfs: &Vfs) -> Vec<&'static str> {
    let Ok(bytes) = vfs.read(LOCALIZATION) else {
        return Vec::new();
    };
    let ini = Ini::parse(&bytes, Comments::Inline);
    CODES
        .into_iter()
        .enumerate()
        .filter(|(i, _)| {
            ini.get("Speech", &i.to_string())
                .map(|f| f.trim().replace('\\', "/"))
                .is_some_and(|f| !f.trim_matches('/').is_empty() && !vfs.files_in(&f).is_empty())
        })
        .map(|(_, c)| c)
        .collect()
}

/// The languages whose keyboard file `data/Cfg/Commands_<code>.cfg` is present.
pub fn keyboard_languages(vfs: &Vfs) -> Vec<&'static str> {
    CODES
        .into_iter()
        .filter(|c| vfs.exists(&format!("data/Cfg/Commands_{c}.cfg")))
        .collect()
}

/// The language `Main.cfg [SETTINGS] <key>` names (an index into the data's order).
fn main_cfg_language(vfs: &Vfs, key: &str) -> Option<&'static str> {
    let bytes = vfs.read(MAIN_CFG).ok()?;
    let ini = Ini::parse(&bytes, Comments::LineOnly);
    let index: usize = ini.get("SETTINGS", key)?.trim().parse().ok()?;
    CODES.get(index).copied()
}

/// The data's own text language (the original's default): `Main.cfg [SETTINGS]
/// TextsLanguage` when the set has that language's texts, else the first of the data's
/// order it has (English, language 0, in every set), else English.
pub fn data_text_language(vfs: &Vfs) -> &'static str {
    let offered = text_languages(vfs);
    main_cfg_language(vfs, "TextsLanguage")
        .filter(|c| offered.contains(c))
        .or_else(|| offered.first().copied())
        .unwrap_or(ENGLISH)
}

/// The data's own speech language: `Main.cfg [SETTINGS] VoicesLanguage` when the set has
/// that language's speech, else the first it has; `None` without speech.
pub fn data_voice_language(vfs: &Vfs) -> Option<&'static str> {
    let offered = voice_languages(vfs);
    main_cfg_language(vfs, "VoicesLanguage")
        .filter(|c| offered.contains(c))
        .or_else(|| offered.first().copied())
}

/// The menu string table of `lang` (`data/Menu/<lang>_menu.txt`), an id it lacks taken from
/// the English table (GWX's German table lacks two of the English ids, its French eight);
/// the English table alone when the set has none for `lang`; empty without either.
pub fn load_menu_table(vfs: &Vfs, lang: &str) -> StringTable {
    let read = |l: &str| vfs.read(&menu_path(l)).ok().map(|b| StringTable::parse(&b));
    let english = read(ENGLISH);
    match (code(lang).filter(|c| *c != ENGLISH).and_then(read), english) {
        (Some(mut t), Some(en)) => {
            t.fill_from(&en);
            t
        }
        (Some(t), None) | (None, Some(t)) => t,
        (None, None) => {
            tracing::warn!(lang, "no menu string table");
            StringTable::default()
        }
    }
}

/// The language a set's texts are shown in for the setting `lang`: `lang` when the set has
/// its menu table, else English (a set without German texts shows OpenSH's own lines in
/// English too, not mixed).
pub fn text_language(vfs: &Vfs, lang: &str) -> &'static str {
    code(lang)
        .filter(|c| vfs.exists(&menu_path(c)))
        .unwrap_or(ENGLISH)
}

/// OpenSH's own lines for `lang` ([`text_language`]) with a data or mod layer's overrides
/// ([`opensh_formats::lines::own_lines`]).
pub fn load_own(vfs: &Vfs, lang: &str) -> StringTable {
    let lang = text_language(vfs, lang);
    let layer = |path: &str| {
        vfs.read(path)
            .map(|b| StringTable::parse(&b))
            .unwrap_or_default()
    };
    own_lines(lang, layer(&own_table_path(lang)), layer(OWN_TABLE_PATH))
}

/// The help page's text in `lang` (`data/Menu/<lang>_help.txt`), else the English file (OAE
/// has only English), else none.
pub fn load_help(vfs: &Vfs, lang: &str) -> HelpText {
    let read = |l: &str| vfs.read(&help_path(l)).ok().map(|b| HelpText::parse(&b));
    code(lang)
        .and_then(read)
        .or_else(|| read(ENGLISH))
        .unwrap_or_default()
}

/// The set's lines in `lang` over OpenSH's own (`opensh_formats::lines`).
pub fn load_lines(vfs: &Vfs, lang: &str) -> LineTable {
    LineTable::new(load_menu_table(vfs, lang), load_own(vfs, lang))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_data_offers_nothing() {
        let vfs = Vfs::default();
        assert!(text_languages(&vfs).is_empty());
        assert_eq!(data_text_language(&vfs), ENGLISH);
        assert_eq!(data_voice_language(&vfs), None);
        assert!(load_menu_table(&vfs, "de").is_empty());
        assert!(
            load_lines(&vfs, "de")
                .get(opensh_formats::lines::OWN_FIRST)
                .is_some()
        );
    }
}
