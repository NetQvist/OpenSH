//! Save files as structured, versioned JSON documents (`documentation/saves.md`).
//!
//! Every save is one UTF-8 JSON object, written pretty (two spaces, keys sorted):
//!
//! ```text
//! {
//!   "build": "OpenSH 0.1.0",
//!   "career": { ...the kind's own sections... },
//!   "format": 1,
//!   "kind": "career",
//!   "layers": [],
//!   "prints": ["1f0c...", ...],
//!   "profile": "stock",
//!   "written": "2026-12-12T10:30:00Z"
//! }
//! ```
//!
//! - the [`Header`] members: the format, the [`Kind`], the data profile, its mod layers and
//!   every data root's fingerprint ([`SaveProfile`]), the build that wrote it, the write
//!   time;
//! - the kind's sections (every other member), read and written by the kind's own code
//!   through [`SaveDoc`]; state types derive `serde::Serialize`/`Deserialize` and are turned
//!   into values and loaded back in place by [`json`].
//!
//! Loading ([`load`]) parses the text (a file cut off is refused as [`SaveError::Truncated`],
//! one that is not JSON as [`SaveError::Syntax`]), refuses another kind, runs the kind's
//! upgrade steps `N → N+1` in order up to the current format ([`Schema`], [`upgrade`]),
//! then refuses a save of another data profile. Writing ([`compose`], [`write_atomic`])
//! goes to a temporary file that is renamed over the target, so a crash never leaves half a
//! save. Saves in the earlier text format (before JSON) are refused with
//! [`SaveError::OldFormat`]; there is no converter.
//!
//! This crate knows nothing of careers or patrols; their types and conversions live with
//! the code that owns the data (`opensh_campaign::save`, `opensh_sim::save`).
#![cfg_attr(test, allow(clippy::float_cmp))]

mod doc;
mod file;
mod header;
pub mod json;
mod time;

pub use doc::{SaveDoc, member, parse_value, read_member, read_member_into};
pub use file::{read_text, write_atomic};
pub use header::{BUILD, HEADER_KEYS, Header, Kind, SaveProfile};
pub use json::{JsonError, Mirror, from_value, load_into, to_value};
pub use serde;
pub use serde_json::{Map, Value, json};
pub use time::utc_now;

/// Why a save did not load or write.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    /// The text is not a save of this kind (no `format` and `kind`).
    #[error("not a {0} save")]
    NotASave(Kind),
    /// A save in the text format of earlier development builds (before JSON): refused,
    /// never converted.
    #[error("this {0} save is in the old text format of an earlier build and cannot be loaded")]
    OldFormat(Kind),
    /// A save of another kind.
    #[error("this is a {found} save, not a {expected} save")]
    WrongKind {
        /// The kind the caller loads.
        expected: Kind,
        /// The kind the header names.
        found: String,
    },
    /// Written by a newer OpenSH.
    #[error("{kind} save format {format} is newer than this build reads ({newest})")]
    TooNew {
        /// The save's kind.
        kind: Kind,
        /// The save's format.
        format: u32,
        /// The newest format this build reads.
        newest: u32,
    },
    /// An old format no longer supported.
    #[error("{kind} save format {format} is older than this build reads ({oldest})")]
    TooOld {
        /// The save's kind.
        kind: Kind,
        /// The save's format.
        format: u32,
        /// The oldest format this build reads.
        oldest: u32,
    },
    /// A member the format requires is absent.
    #[error("save: missing `{key}` in `{section}`")]
    Missing {
        /// The section.
        section: String,
        /// The member (empty: the section itself).
        key: String,
    },
    /// A member has a value that does not fit.
    #[error("save: bad value `{value}` for `{key}` in `{section}`")]
    Bad {
        /// The section.
        section: String,
        /// The member.
        key: String,
        /// The value as written.
        value: String,
    },
    /// A section's value does not fit its type (the path inside the section and why).
    #[error("save: `{section}`: {error}")]
    Field {
        /// The section.
        section: String,
        /// The path in the section and what is wrong.
        error: JsonError,
    },
    /// The text ends early: the file was cut off.
    #[error("save is incomplete: the file was cut off")]
    Truncated,
    /// The text is not a JSON object: the file was damaged.
    #[error("save is damaged: {0}")]
    Syntax(String),
    /// Made with another data profile or other mod layers.
    #[error("this save was made with {saved}; the game is running {running}")]
    ProfileMismatch {
        /// The save's profile.
        saved: String,
        /// The running game's profile.
        running: String,
    },
    /// An upgrade step needs something the save and the running game do not give.
    #[error("cannot upgrade {kind} save format {from}: {reason}")]
    Upgrade {
        /// The save's kind.
        kind: Kind,
        /// The format the step starts from.
        from: u32,
        /// Why.
        reason: String,
    },
    /// The save does not fit the scenario it is restored into (another data version, a
    /// changed mission file).
    #[error("cannot restore the save: {0}")]
    Restore(String),
    /// Reading or writing the file failed.
    #[error("{action} {path}: {source}")]
    Io {
        /// `reading` / `writing` / ...
        action: &'static str,
        /// The file.
        path: String,
        /// The error.
        source: std::io::Error,
    },
}

impl SaveError {
    /// A [`SaveError::Field`] of `section`.
    pub fn field(section: &str, error: JsonError) -> SaveError {
        SaveError::Field {
            section: section.to_string(),
            error,
        }
    }
}

/// 64-bit FNV-1a of `text` without carriage returns (stable ids and fingerprints).
pub fn checksum(text: &str) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    text.bytes()
        .filter(|&b| b != b'\r')
        .fold(OFFSET, |h, b| (h ^ u64::from(b)).wrapping_mul(PRIME))
}

/// One upgrade step: rewrites a document of format `N` (the step's place in
/// [`Schema::steps`]) into format `N + 1`, given the running game's profile.
pub type Step = fn(&mut SaveDoc, &SaveProfile) -> Result<(), SaveError>;

/// The formats of one kind of save and the steps between them.
#[derive(Debug, Clone, Copy)]
pub struct Schema {
    /// The kind.
    pub kind: Kind,
    /// The oldest format still read.
    pub oldest: u32,
    /// The format this build writes and the newest it reads.
    pub current: u32,
    /// `steps[i]` upgrades format `oldest + i` to `oldest + i + 1`; the length is
    /// `current - oldest`.
    pub steps: &'static [Step],
}

/// A save after [`load`]: its header and its document at the current format.
#[derive(Debug, Clone)]
pub struct Loaded {
    /// The header (at the current format).
    pub header: Header,
    /// The kind's sections (without the header's members).
    pub doc: SaveDoc,
    /// The format the file had, when it was upgraded.
    pub upgraded_from: Option<u32>,
}

/// Runs the upgrade steps of `schema` on `doc`, from format `from` up to the current one.
/// A format newer than the build is refused, never guessed at; one older than
/// [`Schema::oldest`] is refused too.
pub fn upgrade(
    schema: &Schema,
    mut doc: SaveDoc,
    from: u32,
    running: &SaveProfile,
) -> Result<SaveDoc, SaveError> {
    if from > schema.current {
        return Err(SaveError::TooNew {
            kind: schema.kind,
            format: from,
            newest: schema.current,
        });
    }
    if from < schema.oldest {
        return Err(SaveError::TooOld {
            kind: schema.kind,
            format: from,
            oldest: schema.oldest,
        });
    }
    debug_assert_eq!(
        schema.steps.len() as u32,
        schema.current - schema.oldest,
        "one step per format change"
    );
    for format in from..schema.current {
        let step = schema.steps[(format - schema.oldest) as usize];
        step(&mut doc, running)?;
        tracing::debug!(
            "{} save upgraded from format {format} to {}",
            schema.kind,
            format + 1
        );
    }
    Ok(doc)
}

/// Loads save text: parses it, checks the kind, upgrades to the current format and checks
/// that the save's profile is the running one.
pub fn load(text: &str, schema: &Schema, running: &SaveProfile) -> Result<Loaded, SaveError> {
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    if !trimmed.starts_with('{') {
        // The text format of earlier builds started with a `;` comment or a `[section]`.
        if trimmed.starts_with(';') || trimmed.starts_with('[') {
            return Err(SaveError::OldFormat(schema.kind));
        }
        return Err(SaveError::NotASave(schema.kind));
    }
    let serde_json::Value::Object(mut top) = parse_value(trimmed)? else {
        return Err(SaveError::NotASave(schema.kind));
    };
    if !top.contains_key("format") || !top.contains_key("kind") {
        return Err(SaveError::NotASave(schema.kind));
    }
    // The kind first: another kind's formats mean nothing to this schema.
    let kind = header::kind_of(&top)?;
    if Kind::parse(kind) != Some(schema.kind) {
        return Err(SaveError::WrongKind {
            expected: schema.kind,
            found: kind.to_string(),
        });
    }
    let format = header::format_of(&top)?;
    let mut header = Header::read(&top)?;
    for key in HEADER_KEYS {
        top.remove(key);
    }
    let doc = upgrade(schema, SaveDoc::from_map(top), format, running)?;
    header.format = schema.current;
    if !header.profile.matches(running) {
        return Err(SaveError::ProfileMismatch {
            saved: header.profile.describe(),
            running: running.describe(),
        });
    }
    Ok(Loaded {
        header,
        doc,
        upgraded_from: (format != schema.current).then_some(format),
    })
}

/// Save text for `body` (the kind's sections) at the schema's current format: the header
/// (build and time of now) and the body in one object.
pub fn compose(schema: &Schema, profile: &SaveProfile, body: &SaveDoc) -> String {
    let header = Header {
        format: schema.current,
        kind: schema.kind,
        profile: profile.clone(),
        build: BUILD.to_string(),
        written: utc_now(),
    };
    compose_with(&header, body)
}

/// [`compose`] with a given header (tests, tools).
pub fn compose_with(header: &Header, body: &SaveDoc) -> String {
    let mut top = body.clone().into_map();
    header.write(&mut top);
    json::to_text(&serde_json::Value::Object(top))
}

#[cfg(test)]
mod tests;
