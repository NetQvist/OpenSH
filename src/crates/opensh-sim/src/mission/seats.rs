//! Multiplayer seats (ADR 0025, decision 6; design in `documentation/simulation/missions.md`,
//! "Multiplayer seats").
//!
//! A multiplayer mission (`data/MultiMissions/<language>/<name>/<name>.mis`) is an ordinary
//! mission file whose commander submarines (`Commander=1`, a submarine `Type`) are the
//! players' seats: stock and GWX put them in `[Unit 1]`…`[Unit 8]`. Seat *n* is the *n*-th
//! commander submarine in the order the loader spawns units ([`MisFile::all_units`]: group
//! units first, then single units, each by index; in the data that is file order).
//!
//! [`apply_seats`] keeps only the chosen seats (an empty seat is not spawned) with an
//! optional class swap (U-boat selection); the result loads with
//! [`LoadOptions::seated`](super::LoadOptions::seated) (or
//! [`BuildOptions::seated`](super::BuildOptions::seated)), which
//! makes every commander submarine a player boat, in seat order, so the seats' unit ids
//! follow from the choice ([`seat_units`]). The texts are mission files decoded from cp1252
//! (`opensh_formats::text::decode_cp1252`); [`mission_bytes`] encodes one back for loading.

use super::{MisFile, kind_of_type, mis};
use crate::state::{SimState, UnitId, UnitKind};

/// One player's seat in a multiplayer mission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatChoice {
    /// The seat: 0-based, in the order of the mission's commander submarines.
    pub seat: usize,
    /// The boat class in place of the seat's own (`SSTypeIXC`); `None` keeps the mission's.
    pub class: Option<String>,
}

/// A seat of a multiplayer mission as the file gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seat {
    /// The seat's unit section (`Unit 1`).
    pub section: String,
    /// The unit's `Name` (empty if none).
    pub name: String,
    /// The unit's `Class` (the seat's default boat).
    pub class: String,
}

/// Why seats could not be applied.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SeatError {
    /// The mission text does not parse.
    #[error("mission: {0}")]
    Mission(String),
    /// No seat was chosen.
    #[error("no seat chosen")]
    Empty,
    /// A seat the mission does not have.
    #[error("seat {seat} does not exist (the mission has {count})")]
    NoSuchSeat {
        /// The seat asked for.
        seat: usize,
        /// The mission's seats.
        count: usize,
    },
    /// A seat chosen twice.
    #[error("seat {0} chosen twice")]
    Duplicate(usize),
    /// A class name that cannot stand in a mission file.
    #[error("class `{0}` cannot be written into a mission")]
    BadClass(String),
    /// The scenario's player boats do not match the seats (a seat's class did not load).
    #[error("{expected} seats chosen, {found} player boats spawned")]
    NotSpawned {
        /// Seats chosen.
        expected: usize,
        /// Player boats in the state.
        found: usize,
    },
}

/// The seats of a mission text, in seat order.
pub fn seats(mis_text: &str) -> Result<Vec<Seat>, SeatError> {
    let file = parse(mis_text)?;
    let sections = sections(mis_text);
    Ok(seat_sections(&file)
        .into_iter()
        .map(|section| {
            let key = |k: &str| {
                sections
                    .iter()
                    .find(|s| same_path(s.name, &section))
                    .and_then(|s| s.value(k))
                    .unwrap_or_default()
            };
            Seat {
                name: key("Name"),
                class: key("Class"),
                section,
            }
        })
        .collect())
}

/// The number of seats of a mission text (0 if it does not parse).
pub fn seat_count(mis_text: &str) -> usize {
    parse(mis_text).map_or(0, |f| seat_sections(&f).len())
}

/// Each seat's own boat class, in seat order (empty if the text does not parse).
pub fn seat_classes(mis_text: &str) -> Vec<String> {
    seats(mis_text).map_or_else(|_| Vec::new(), |s| s.into_iter().map(|s| s.class).collect())
}

/// The mission text with only the chosen seats' commander units (the others and their
/// waypoints removed) and each chosen class in place of the seat's `Class=`. Everything
/// else is kept byte for byte (line endings included). Load it with
/// [`LoadOptions::seated`](super::LoadOptions::seated).
pub fn apply_seats(mis_text: &str, seats: &[SeatChoice]) -> Result<String, SeatError> {
    let file = parse(mis_text)?;
    let all = seat_sections(&file);
    if seats.is_empty() {
        return Err(SeatError::Empty);
    }
    let mut chosen: Vec<Option<&SeatChoice>> = vec![None; all.len()];
    for c in seats {
        let slot = chosen.get_mut(c.seat).ok_or(SeatError::NoSuchSeat {
            seat: c.seat,
            count: all.len(),
        })?;
        if slot.is_some() {
            return Err(SeatError::Duplicate(c.seat));
        }
        if let Some(class) = &c.class
            && !valid_class(class)
        {
            return Err(SeatError::BadClass(class.clone()));
        }
        *slot = Some(c);
    }
    let mut out = String::with_capacity(mis_text.len());
    // The seat the current section belongs to (its unit or one of its waypoints), and
    // whether it is the unit's own section.
    let mut current: Option<(usize, bool)> = None;
    for line in mis_text.split_inclusive('\n') {
        if let Some(name) = header(line) {
            current = all.iter().enumerate().find_map(|(i, s)| {
                if same_path(name, s) {
                    Some((i, true))
                } else {
                    within(name, s).then_some((i, false))
                }
            });
        }
        match current {
            None => out.push_str(line),
            Some((i, own)) => match chosen[i] {
                None => {}
                Some(c) => match (&c.class, own && is_key(line, "Class")) {
                    (Some(class), true) => {
                        out.push_str("Class=");
                        out.push_str(class);
                        out.push_str(ending(line));
                    }
                    _ => out.push_str(line),
                },
            },
        }
    }
    Ok(out)
}

/// The unit of each chosen seat in a scenario built from [`apply_seats`]`(text, seats)` with
/// [`BuildOptions::seated`](super::BuildOptions::seated): the player boats in id order are
/// the chosen seats in seat order.
/// [`SeatError::NotSpawned`] when their numbers differ (a seat's class did not load).
pub fn seat_units(
    state: &SimState,
    seats: &[SeatChoice],
) -> Result<Vec<(usize, UnitId)>, SeatError> {
    let mut chosen: Vec<usize> = seats.iter().map(|c| c.seat).collect();
    chosen.sort_unstable();
    let players: Vec<UnitId> = state.players().collect();
    if players.len() != chosen.len() {
        return Err(SeatError::NotSpawned {
            expected: chosen.len(),
            found: players.len(),
        });
    }
    Ok(chosen.into_iter().zip(players).collect())
}

/// The bytes of a mission file (cp1252, as the data's files are) of a mission text decoded
/// with `opensh_formats::text::decode_cp1252`: what
/// [`load_mission_bytes`](super::load_mission_bytes) reads. A character outside the code
/// page becomes `?`.
pub fn mission_bytes(mis_text: &str) -> Vec<u8> {
    mis_text
        .chars()
        .map(|c| opensh_formats::text::encode_cp1252_char(c).unwrap_or(b'?'))
        .collect()
}

fn parse(mis_text: &str) -> Result<MisFile, SeatError> {
    mis::parse(&mission_bytes(mis_text)).map_err(|e| SeatError::Mission(e.to_string()))
}

/// The sections of the commander submarines in spawn order (the seats).
fn seat_sections(file: &MisFile) -> Vec<String> {
    file.all_units()
        .filter(|u| u.commander && kind_of_type(u.type_code) == Some(UnitKind::Submarine))
        .map(|u| u.section.clone())
        .collect()
}

/// A section of the text with its `key=value` lines.
struct TextSection<'a> {
    name: &'a str,
    lines: Vec<&'a str>,
}

impl TextSection<'_> {
    /// The value of `key` (case-insensitive key, trimmed value).
    fn value(&self, key: &str) -> Option<String> {
        self.lines
            .iter()
            .find(|l| is_key(l, key))
            .and_then(|l| l.split_once('='))
            .map(|(_, v)| v.trim().to_string())
    }
}

fn sections(text: &str) -> Vec<TextSection<'_>> {
    let mut out: Vec<TextSection> = Vec::new();
    for line in text.lines() {
        if let Some(name) = header(line) {
            out.push(TextSection {
                name,
                lines: Vec::new(),
            });
        } else if let Some(s) = out.last_mut() {
            s.lines.push(line);
        }
    }
    out
}

/// The name of a `[section]` header line.
fn header(line: &str) -> Option<&str> {
    let t = line.trim();
    t.strip_prefix('[')?.strip_suffix(']').map(str::trim)
}

/// Whether `line` is a `key=` line.
fn is_key(line: &str, key: &str) -> bool {
    line.split_once('=')
        .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key))
}

/// The line ending of `line` (`\r\n`, `\n` or none).
fn ending(line: &str) -> &str {
    if line.ends_with("\r\n") {
        "\r\n"
    } else if line.ends_with('\n') {
        "\n"
    } else {
        ""
    }
}

/// A section path's parts, normalised (`Unit 1.Waypoint 2` → `["unit 1", "waypoint 2"]`).
fn parts(name: &str) -> Vec<String> {
    name.split('.')
        .map(|p| {
            p.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_ascii_lowercase()
        })
        .collect()
}

fn same_path(a: &str, b: &str) -> bool {
    parts(a) == parts(b)
}

/// Whether section `name` lies inside section `owner` (its waypoints).
fn within(name: &str, owner: &str) -> bool {
    let (n, o) = (parts(name), parts(owner));
    n.len() > o.len() && n[..o.len()] == o[..]
}

/// A class name that can stand as a `Class=` value: letters, digits, `_` and `-`.
fn valid_class(class: &str) -> bool {
    !class.is_empty()
        && class
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

#[cfg(test)]
mod tests;
