//! The languages of the stock, OAE and GWX data (`#[ignore]`; group `real_language`;
//! `documentation/game/languages.md`).
//!
//! - Texts are offered for the menu tables present (stock en, de; OAE en; GWX en, de, fr),
//!   voices for the `[Speech]` folders with files (stock and GWX en, de; OAE de); the data's
//!   own text language is English in all three.
//! - German selected: the menu table is the set's `de_menu.txt` (an id it lacks from the
//!   English one); a set without German texts (OAE) gives the English table and OpenSH's own
//!   lines in English.
//! - Every text face of the menus (a font of 100 glyphs or more) has the German letters.
//!
//! Run: `cargo test -p opensh-assets --release --test it real_language -- --ignored
//! --nocapture` with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set.

use opensh_assets::language::{
    data_text_language, load_lines, load_menu_table, text_language, text_languages, voice_languages,
};
use opensh_formats::lines::{OWN_FIRST, built_in_for, display_part};
use opensh_formats::menu::StringTable;
use opensh_formats::off;
use opensh_testkit::par_sets;

/// The German letters (cp1252) every text face must have.
const GERMAN: [u8; 7] = [0xC4, 0xD6, 0xDC, 0xDF, 0xE4, 0xF6, 0xFC];

#[test]
#[ignore]
fn real_language_offers_switches_and_falls_back() {
    par_sets(|set, vfs| {
        let texts = text_languages(vfs);
        let voices = voice_languages(vfs);
        let (want_texts, want_voices): (&[&str], &[&str]) = match set {
            "stock" => (&["en", "de"], &["en", "de"]),
            "oae" => (&["en"], &["de"]),
            _ => (&["en", "de", "fr"], &["en", "de"]),
        };
        assert_eq!(texts, want_texts, "{set}: text languages");
        assert_eq!(voices, want_voices, "{set}: voice languages");
        assert_eq!(data_text_language(vfs), "en", "{set}");

        let en = StringTable::parse(&vfs.read("data/Menu/en_menu.txt").unwrap());
        let de = load_menu_table(vfs, "de");
        let lines = load_lines(vfs, "de");
        if texts.contains(&"de") {
            let file = StringTable::parse(&vfs.read("data/Menu/de_menu.txt").unwrap());
            for id in en.ids() {
                let want = file.get(id).or(en.get(id));
                assert_eq!(de.get(id), want, "{set}: id {id}");
            }
            let filled = en.ids().filter(|&id| file.get(id).is_none()).count();
            // 603 "Depth charges in the water": a log line of every set.
            assert_eq!(lines.get(603), file.get(603).map(display_part), "{set}");
            assert_ne!(lines.get(603), en.get(603).map(display_part), "{set}");
            let german_own = built_in_for("de").unwrap().get(OWN_FIRST).map(display_part);
            assert_eq!(
                lines.get(OWN_FIRST),
                german_own,
                "{set}: own line in German"
            );
            println!("{set}: German table, {filled} ids from the English one");
        } else {
            assert_eq!(text_language(vfs, "de"), "en", "{set}");
            assert_eq!(de, en, "{set}: the English table");
            let english_own = built_in_for("en").unwrap().get(OWN_FIRST).map(display_part);
            assert_eq!(
                lines.get(OWN_FIRST),
                english_own,
                "{set}: own line in English"
            );
            println!("{set}: no German texts, English");
        }

        let mut faces = 0;
        for e in vfs.files_with_extension("off") {
            let font = off::Font::parse(&vfs.read(&e.path).unwrap()).unwrap();
            if font.glyphs.len() < 100 {
                continue; // digit and symbol faces
            }
            faces += 1;
            let missing: Vec<u8> = GERMAN
                .into_iter()
                .filter(|&c| font.glyph(c).is_none())
                .collect();
            assert!(missing.is_empty(), "{set}: {} lacks {missing:02X?}", e.path);
        }
        assert!(faces > 5, "{set}: {faces} text faces");
    });
}
