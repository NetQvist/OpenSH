//! Real-data tests of the officers' message lines (`documentation/game/event-log.md`, "Where
//! a line's text comes from"): every report the game can log resolves, in each set, to the
//! set's own string or OpenSH's own table, or is silent in a set that lacks a line another
//! set has. No shown line keeps a `;` comment. The same holds for the UI text ids the code
//! names (`real_ui_text_ids_resolve_in_each_set`). Roots from `OPENSH_DATA` (`_OAE`, `_GWX`).

use opensh_gamesound::messages::Messages;
use opensh_gamesound::speech::Report;

/// True if `text` holds a bare-id placeholder (`#<digits>`): a line no table had.
fn has_missing(text: &str) -> bool {
    text.match_indices('#')
        .any(|(i, _)| text[i + 1..].starts_with(|c: char| c.is_ascii_digit()))
}

#[test]
#[ignore]
fn real_messages_every_report_resolves_or_is_silent_in_its_set() {
    let sets = opensh_testkit::data_sets();
    if sets.is_empty() {
        return;
    }
    let samples = Report::samples();
    // Per set: each sample's text with missing lines shown as ids.
    let texts: Vec<(&str, Vec<String>)> = sets
        .iter()
        .map(|(label, vfs)| {
            let m = Messages::load(vfs, "en").with_ids_shown();
            (*label, samples.iter().map(|r| r.text(&m)).collect())
        })
        .collect();
    let mut silent = 0;
    for (k, r) in samples.iter().enumerate() {
        for (label, t) in &texts {
            let text = &t[k];
            assert!(
                !text.contains(';'),
                "{label}: {r:?} keeps a comment: {text:?}"
            );
            if has_missing(text) {
                silent += 1;
                // Silent here only if another set has the line (a pack's own line); with
                // one set configured there is nothing to compare.
                assert!(
                    texts.len() == 1 || texts.iter().any(|(_, o)| !has_missing(&o[k])),
                    "{label}: {r:?} resolves in no set: {text:?}"
                );
            }
        }
    }
    println!(
        "{} reports x {} sets, {silent} silent (lines of other sets)",
        samples.len(),
        texts.len()
    );
}

/// The code's text id modules (sources): every `pub const NAME: u32 = <n>;` in them is a
/// line id (the bases of id ranges included), but for the exceptions named in the test.
const TEXT_ID_SOURCES: [(&str, &str); 5] = [
    (
        "opensh_player::text_ids",
        include_str!("../../../opensh-player/src/text_ids.rs"),
    ),
    (
        "opensh_ui::screens::own",
        include_str!("../../../opensh-ui/src/screens/own.rs"),
    ),
    (
        "opensh_campaign::world::text_ids",
        include_str!("../../../opensh-campaign/src/world/mod.rs"),
    ),
    (
        "opensh_campaign::career::patrol_ids",
        include_str!("../../../opensh-campaign/src/career/patrol.rs"),
    ),
    (
        "opensh_campaign::career::requests::text_ids",
        include_str!("../../../opensh-campaign/src/career/requests.rs"),
    ),
];

/// `(module, name, id)` of each `pub const NAME: u32 = <n>;` in the sources.
fn text_ids() -> Vec<(&'static str, String, u32)> {
    let mut out = Vec::new();
    for (module, src) in TEXT_ID_SOURCES {
        for line in src.lines() {
            let Some(rest) = line.trim().strip_prefix("pub const ") else {
                continue;
            };
            let Some((name, value)) = rest.split_once(": u32 = ") else {
                continue;
            };
            if let Ok(id) = value.trim_end_matches(';').trim().parse() {
                out.push((module, name.to_string(), id));
            }
        }
    }
    out
}

/// Player-visible UI text (pages, panels, HUD, maps, the F1 list) follows the message
/// rule (`documentation/game/event-log.md`): every id the code names is a line of the set
/// or of OpenSH's own table in each set, or (a pack's line) missing only where another set
/// has it and the code then shows nothing or its own line. Every own line resolves in every
/// set and keeps no `;` comment.
#[test]
#[ignore]
fn real_ui_text_ids_resolve_in_each_set() {
    let sets = opensh_testkit::data_sets();
    if sets.is_empty() {
        return;
    }
    let ids = text_ids();
    assert!(ids.len() > 300, "id modules not parsed: {}", ids.len());
    let own = opensh_formats::menu::StringTable::parse(include_bytes!(
        "../../../opensh-formats/strings/en_opensh.txt"
    ));
    let tables: Vec<(&str, Messages)> = sets
        .iter()
        .map(|(label, vfs)| (*label, Messages::load(vfs, "en").with_ids_shown()))
        .collect();
    let mut silent = Vec::new();
    for (module, name, id) in &ids {
        // A count, and a range base with no line of its own (the first graphics row has no
        // note); the range's lines are checked with the whole own table below.
        if matches!(name.as_str(), "CONTROLS_LINES" | "GRAPHICS_NOTES") {
            continue;
        }
        for (label, m) in &tables {
            let text = m.text(*id);
            assert!(
                !text.contains(';'),
                "{label}: {module}::{name} keeps a comment"
            );
            if !has_missing(text) {
                continue;
            }
            assert!(
                *id < 90000,
                "{label}: own line {module}::{name} ({id}) is missing"
            );
            assert!(
                tables.iter().any(|(_, o)| !has_missing(o.text(*id))),
                "{label}: {module}::{name} ({id}) resolves in no set"
            );
            silent.push(format!("{label}:{id}"));
        }
    }
    for (label, m) in &tables {
        for id in own.ids() {
            let text = m.text(id);
            assert!(
                !has_missing(text) && !text.contains(';'),
                "{label}: own line {id} does not resolve: {text:?}"
            );
        }
    }
    println!(
        "{} text ids x {} sets, {} own lines; silent (lines of other sets): {silent:?}",
        ids.len(),
        tables.len(),
        own.ids().count()
    );
}

/// With German texts a log line is the set's `de_menu.txt` string ("Depth charges in the
/// water", 603), with English the `en_menu.txt` one; a set without German texts (OAE) logs
/// in English (`documentation/game/languages.md`).
#[test]
#[ignore]
fn real_messages_follow_the_text_language() {
    use opensh_formats::lines::display_part;
    use opensh_formats::menu::StringTable;
    for (label, vfs) in opensh_testkit::data_sets() {
        let table = |l: &str| {
            vfs.read(&format!("data/Menu/{l}_menu.txt"))
                .map(|b| StringTable::parse(&b))
                .ok()
        };
        let en = table("en").expect("English table");
        let want = table("de").unwrap_or_else(|| en.clone());
        let de = Messages::load(&vfs, "de");
        assert_eq!(
            Some(de.text(603)),
            want.get(603).map(display_part),
            "{label}"
        );
        let english = Messages::load(&vfs, "en");
        assert_eq!(
            Some(english.text(603)),
            en.get(603).map(display_part),
            "{label}"
        );
    }
}

/// The packs' own lines the log and the minimum key use (fog warning, the sea holding the
/// tube work, an aircraft torpedo hit, the minimum on / off): in both packs' text, absent
/// from stock's, where nothing is shown; the minimum key's line is the set's own in the
/// packs and OpenSH's own line with the minimum in stock.
#[test]
#[ignore]
fn real_messages_pack_lines_by_set() {
    use opensh_gamesound::messages::id;
    for (label, vfs) in opensh_testkit::data_sets() {
        let m = Messages::load(&vfs, "en");
        let pack = label != "stock";
        for line in [
            id::FOG_SIGHTED,
            id::FOG_LIFTING,
            id::RELOAD_HELD_BY_SEA,
            id::RELOAD_RESUMED,
            id::HOMING_TORPEDO_HIT,
            id::MINIMUM_COMPRESSION_ON,
            id::MINIMUM_COMPRESSION_ON + 1,
        ] {
            assert_eq!(m.has(line), pack, "[{label}] line {line}");
        }
        for on in [true, false] {
            let line = m.minimum_compression(on, 128);
            if pack {
                let own = id::MINIMUM_COMPRESSION_ON + u32::from(!on);
                assert_eq!(line, m.text(own), "[{label}]");
            } else {
                assert!(line.contains("128"), "[{label}] {line:?}");
            }
            println!("[{label}] minimum {on}: {line}");
        }
    }
}
