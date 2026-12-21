//! Portability warnings: values OpenSH reads as written that a stricter reader may read
//! differently (`documentation/game/data-checker.md`, "Portability").

use opensh_formats::controllers::{PropertyTree, Value};
use opensh_formats::ini::{Ini, WarningKind};
use opensh_sim::mission::MisFile;

use super::{Finding, Group, Level, Rule};

/// A settings line this long or longer (characters) is reported (*reference*).
pub const LONG_LINE_CHARS: usize = 11_018;
/// A unit name this long or longer (characters) is reported (*reference*).
pub const LONG_NAME_CHARS: usize = 32;

/// `port-padded-flag`.
pub static PADDED_FLAG: Rule = Rule {
    id: "port-padded-flag",
    level: Level::Warning,
    group: Group::Portability,
    summary: "a true/false or yes/no value padded with blanks before its comment",
};
/// `port-long-line`.
pub static LONG_LINE: Rule = Rule {
    id: "port-long-line",
    level: Level::Warning,
    group: Group::Portability,
    summary: "a settings line of 11,018 characters or more",
};
/// `port-comment-first`.
pub static COMMENT_FIRST: Rule = Rule {
    id: "port-comment-first",
    level: Level::Warning,
    group: Group::Portability,
    summary: "an equipment file whose first section follows a comment line",
};
/// `port-arc-north`.
pub static ARC_NORTH: Rule = Rule {
    id: "port-arc-north",
    level: Level::Info,
    group: Group::Portability,
    summary: "a sensor arc written across north (read the short way)",
};
/// `port-repeated-section`.
pub static REPEATED_SECTION: Rule = Rule {
    id: "port-repeated-section",
    level: Level::Warning,
    group: Group::Portability,
    summary: "a section name used twice in one file",
};
/// `port-long-name`.
pub static LONG_NAME: Rule = Rule {
    id: "port-long-name",
    level: Level::Info,
    group: Group::Portability,
    summary: "a unit name of 32 characters or more (shown whole)",
};

/// The group's rules.
pub static RULES: &[&Rule] = &[
    &PADDED_FLAG,
    &LONG_LINE,
    &COMMENT_FIRST,
    &ARC_NORTH,
    &REPEATED_SECTION,
    &LONG_NAME,
];

/// What a stricter reader may do, said once per message.
const STRICTER: &str = "a stricter reader may read this differently";

/// Whether `value` (trimmed, comment removed) is a flag word.
fn is_flag_word(value: &str) -> bool {
    ["true", "false", "yes", "no"]
        .iter()
        .any(|w| value.eq_ignore_ascii_case(w))
}

/// `port-padded-flag`: flag values of an inline-comment settings file (`ini`, parsed from
/// `text`) with blanks between the value and its `;` comment.
pub fn padded_flags(path: &str, text: &str, ini: &Ini) -> Vec<Finding> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = Vec::new();
    for s in &ini.sections {
        for e in &s.entries {
            if !is_flag_word(&e.value) {
                continue;
            }
            let Some(raw) = lines.get(e.line.wrapping_sub(1)) else {
                continue;
            };
            let after = raw.split_once('=').map_or("", |(_, v)| v);
            let Some((before, _)) = after.split_once(';') else {
                continue;
            };
            if before.ends_with([' ', '\t']) {
                out.push(
                    Finding::new(
                        &PADDED_FLAG,
                        path,
                        format!(
                            "[{}] {}={} has blanks before its comment; OpenSH reads {}, {STRICTER}",
                            s.name,
                            e.key,
                            e.value,
                            e.value.to_ascii_lowercase()
                        ),
                    )
                    .at(e.line),
                );
            }
        }
    }
    out
}

/// `port-long-line`: lines of [`LONG_LINE_CHARS`] or more (the text's bytes: one
/// character each in the data's code page).
pub fn long_lines(path: &str, bytes: &[u8]) -> Vec<Finding> {
    bytes
        .split(|&b| b == b'\n')
        .enumerate()
        .filter_map(|(i, line)| {
            let len = line.strip_suffix(b"\r").unwrap_or(line).len();
            (len >= LONG_LINE_CHARS).then(|| {
                Finding::new(
                    &LONG_LINE,
                    path,
                    format!("line of {len} characters; OpenSH reads it whole, {STRICTER}"),
                )
                .at(i + 1)
            })
        })
        .collect()
}

/// `port-comment-first`: an equipment file whose first section header comes after a
/// comment line.
pub fn comment_before_first_section(path: &str, text: &str) -> Option<Finding> {
    let mut comment: Option<usize> = None;
    for (i, raw) in text.split('\n').enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with(';') {
            comment.get_or_insert(i + 1);
            continue;
        }
        if line.starts_with('[') {
            let at = comment?;
            let name = line.trim_start_matches('[').split(']').next().unwrap_or("");
            return Some(
                Finding::new(
                    &COMMENT_FIRST,
                    path,
                    format!(
                        "the first section [{}] follows a comment (line {at}); OpenSH reads its \
                         first entry, {STRICTER}",
                        name.trim()
                    ),
                )
                .at(i + 1),
            );
        }
        return None;
    }
    None
}

/// `port-repeated-section`: section names used twice (OpenSH merges the keys into the
/// first).
pub fn repeated_sections(path: &str, ini: &Ini) -> Vec<Finding> {
    ini.warnings
        .iter()
        .filter_map(|w| match &w.kind {
            WarningKind::DuplicateSection(name) => Some(
                Finding::new(
                    &REPEATED_SECTION,
                    path,
                    format!(
                        "section [{name}] repeated; OpenSH adds its keys to the first (a later \
                         key wins), {STRICTER}"
                    ),
                )
                .at(w.line),
            ),
            _ => None,
        })
        .collect()
}

/// `port-arc-north`: a sensor set's (`SensorData`) bearing windows written across north
/// (`BearingMin` above `BearingMax`); and `range-empty-arc`, a window with equal ends, which
/// covers nothing (`documentation/simulation/sensors-radar.md`).
pub fn sensor_arcs(path: &str, set: &str, tree: &PropertyTree) -> Vec<Finding> {
    let Some(windows) = tree.get("Bearing").and_then(Value::as_array) else {
        return Vec::new();
    };
    windows
        .iter()
        .filter_map(|w| {
            let min = w.get("BearingMin").and_then(Value::as_number)?;
            let max = w.get("BearingMax").and_then(Value::as_number)?;
            // Equal ends, as the simulation reads them (`360..0` too).
            if opensh_sim::sensors::library::empty_windows(&[(min, max)]) == 1 {
                return Some(Finding::new(
                    &super::ranges::EMPTY_ARC,
                    path,
                    format!(
                        "sensor `{set}`: arc {min}..{max} degrees has equal ends; OpenSH \
                         reads it as covering nothing"
                    ),
                ));
            }
            (min > max).then(|| {
                Finding::new(
                    &ARC_NORTH,
                    path,
                    format!(
                        "sensor `{set}`: arc {min}..{max} degrees is written across north; \
                         OpenSH reads it the short way, {STRICTER}"
                    ),
                )
            })
        })
        .collect()
}

/// `port-long-name`: mission units whose name has [`LONG_NAME_CHARS`] characters or more.
pub fn long_unit_names(path: &str, mis: &MisFile) -> Vec<Finding> {
    mis.all_units()
        .filter(|u| u.name.chars().count() >= LONG_NAME_CHARS)
        .map(|u| {
            Finding::new(
                &LONG_NAME,
                path,
                format!(
                    "[{}] unit name `{}` has {} characters; OpenSH shows it whole, {STRICTER}",
                    u.section,
                    u.name,
                    u.name.chars().count()
                ),
            )
        })
        .collect()
}
