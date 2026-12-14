//! Real-data tests of the officers' message lines (`documentation/game/event-log.md`, "Where
//! a line's text comes from"): every report the game can log resolves, in each set, to the
//! set's own string or OpenSH's own table, or is silent in a set that lacks a line another
//! set has. No shown line keeps a `;` comment. Roots from `OPENSH_DATA` (`_OAE`, `_GWX`).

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
            let m = Messages::load(vfs).with_ids_shown();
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
