//! Layer overrides: per mod layer, every file it replaces and, for settings files, every
//! record (section) it replaces, adds or drops (`documentation/game/data-checker.md`,
//! "Overrides").

use std::collections::HashMap;

use opensh_formats::ini::{Comments, Ini};
use opensh_vfs::{Vfs, extension_of};

use super::{Finding, Group, Level, Rule};

/// `override-file`.
pub static FILE: Rule = Rule {
    id: "override-file",
    level: Level::Info,
    group: Group::Overrides,
    summary: "a file a mod layer replaces",
};
/// `override-record`.
pub static RECORD: Rule = Rule {
    id: "override-record",
    level: Level::Info,
    group: Group::Overrides,
    summary: "a settings record (section) a mod layer replaces, adds or drops",
};

/// The group's rules.
pub static RULES: &[&Rule] = &[&FILE, &RECORD];

/// Settings files whose records are compared.
const SETTINGS: [&str; 5] = ["cfg", "eqp", "sns", "ini", "mis"];

/// Most keys named in one record message.
const KEYS_SHOWN: usize = 8;

/// Every override of every layer above the base.
pub fn layers(vfs: &Vfs) -> Vec<Finding> {
    let mut alone: HashMap<usize, Option<Vfs>> = HashMap::new();
    let mut out = Vec::new();
    for layer in 1..vfs.layer_count() {
        for e in vfs.overrides_of_layer(layer) {
            let Some(below) = vfs
                .provenance(&e.path)
                .and_then(|p| p.shadowed.last().copied())
            else {
                continue;
            };
            out.push(Finding::new(
                &FILE,
                &e.path,
                format!("layer {layer} replaces the copy of layer {below}"),
            ));
            let ext = extension_of(&e.path);
            if !SETTINGS.contains(&ext.as_str()) {
                continue;
            }
            let lower = alone
                .entry(below)
                .or_insert_with(|| Vfs::new([vfs.roots()[below].clone()]).ok());
            let (Some(lower), Ok(new)) = (lower.as_ref(), vfs.read(&e.path)) else {
                continue;
            };
            let Ok(old) = lower.read(&e.path) else {
                continue;
            };
            let comments = if ext == "mis" {
                Comments::LineOnly
            } else {
                Comments::for_extension(&ext)
            };
            out.extend(record_diff(
                &e.path,
                (layer, below),
                &Ini::parse(&new, comments),
                &Ini::parse(&old, comments),
            ));
        }
    }
    out
}

/// The records of `new` (layer `layers.0`) that differ from `old` (layer `layers.1`).
pub fn record_diff(path: &str, layers: (usize, usize), new: &Ini, old: &Ini) -> Vec<Finding> {
    let (layer, below) = layers;
    let mut out = Vec::new();
    for s in &new.sections {
        // The record's first key (the parser keeps no header lines).
        let line = s.entries.first().map(|e| e.line);
        let f = match old.section(&s.name) {
            None => Finding::new(&RECORD, path, format!("layer {layer} adds [{}]", s.name)),
            Some(o) => {
                let was = o.pairs();
                let now = s.pairs();
                let mut changed: Vec<&str> = now
                    .iter()
                    .filter(|(k, v)| {
                        !was.iter()
                            .any(|(ok, ov)| ok.eq_ignore_ascii_case(k) && ov == v)
                    })
                    .map(|(k, _)| *k)
                    .collect();
                changed.extend(
                    was.iter()
                        .filter(|(k, _)| !now.iter().any(|(nk, _)| nk.eq_ignore_ascii_case(k)))
                        .map(|(k, _)| *k),
                );
                if changed.is_empty() {
                    continue;
                }
                let more = changed.len().saturating_sub(KEYS_SHOWN);
                changed.truncate(KEYS_SHOWN);
                Finding::new(
                    &RECORD,
                    path,
                    format!(
                        "layer {layer} replaces [{}] of layer {below} (keys {}{})",
                        s.name,
                        changed.join(", "),
                        if more > 0 {
                            format!(" and {more} more")
                        } else {
                            String::new()
                        }
                    ),
                )
            }
        };
        out.push(match line {
            Some(l) => f.at(l),
            None => f,
        });
    }
    for s in &old.sections {
        if new.section(&s.name).is_none() {
            out.push(Finding::new(
                &RECORD,
                path,
                format!("layer {layer} drops [{}] of layer {below}", s.name),
            ));
        }
    }
    out
}
