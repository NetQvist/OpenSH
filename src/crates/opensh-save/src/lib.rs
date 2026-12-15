//! Save files as structured, versioned documents (ADR 0021, `documentation/saves.md`).
//!
//! Every save is a UTF-8 text file in the shared INI dialect (`opensh_formats::ini`,
//! whole-line `;` comments only):
//!
//! ```text
//! ; OpenSH career save
//! [save]
//! Format=1
//! Kind=career
//! Profile=stock
//! Layers=
//! Build=OpenSH 0.1.0
//! Written=2026-12-12T10:30:00Z
//!
//! [career]
//! ...the kind's own sections...
//!
//! [end]
//! Checksum=0123456789abcdef
//! ```
//!
//! - the `[save]` [`Header`]: the format, the [`Kind`], the data profile and mod layers
//!   ([`SaveProfile`]), the build that wrote it, the write time;
//! - the kind's sections, read and written by the kind's own code through [`SaveDoc`];
//! - the end marker ([`envelope`]): a file without it is cut off and refused, a file whose
//!   checksum does not match is damaged and refused.
//!
//! Loading ([`load`]) checks the envelope, reads the format, runs the kind's upgrade steps
//! `N → N+1` in order up to the current format ([`Schema`], [`upgrade`]), then refuses a
//! save of another kind or another data profile. Writing ([`compose`], [`write_atomic`])
//! goes to a temporary file that is renamed over the target, so a crash never leaves half a
//! save. Formats from before the header existed can be read through
//! [`Schema::legacy_format`] and are not sealed; without it, a headerless file that has a
//! section named after the kind (`[career]`) is refused as from an older development build.
//!
//! Running state (a patrol's simulation) is saved field by field through [`Persist`]
//! ([`persist`]): named `key=value` lines per subsystem section, never a memory image.
//!
//! This crate knows nothing of careers or patrols; their types and conversions live with
//! the code that owns the data (`opensh_campaign::save`).
#![cfg_attr(test, allow(clippy::float_cmp))]

mod doc;
pub mod envelope;
mod file;
mod header;
pub mod persist;
mod time;

pub use doc::{DocSection, SaveDoc, clean_value};
pub use file::{read_text, write_atomic};
pub use header::{BUILD, HEADER_SECTION, Header, Kind, SaveProfile};
pub use persist::Persist;
pub use time::utc_now;

/// Why a save did not load or write.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    /// The text is not a save of this kind (no header and no older format key).
    #[error("not a {0} save")]
    NotASave(Kind),
    /// A file of this kind from a development build before the `[save]` header (no
    /// header, no format the schema reads): refused, never upgraded.
    #[error("this {0} save is from an older development build and cannot be loaded")]
    OldDevelopmentBuild(Kind),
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
    /// A field the format requires is absent or empty.
    #[error("save: missing `{key}` in [{section}]")]
    Missing {
        /// The section.
        section: String,
        /// The key.
        key: String,
    },
    /// A field has a value that does not parse.
    #[error("save: bad value `{value}` for `{key}` in [{section}]")]
    Bad {
        /// The section.
        section: String,
        /// The key.
        key: String,
        /// The value as written.
        value: String,
    },
    /// The end marker is missing: the file was cut off.
    #[error(
        "save is incomplete (no [{}] marker): the file was cut off",
        envelope::END_SECTION
    )]
    Truncated,
    /// The checksum does not match: the file was damaged.
    #[error("save is damaged (checksum {found}, expected {expected})")]
    Damaged {
        /// The checksum written in the file.
        expected: String,
        /// The checksum of the text as read.
        found: String,
    },
    /// Made with another data profile or other mod layers (ADR 0021 point 2).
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
    /// Where formats from before the `[save]` header kept their version (section, key);
    /// such files have no end marker.
    pub legacy_format: Option<(&'static str, &'static str)>,
}

/// A save after [`load`]: its header and its document at the current format.
#[derive(Debug, Clone)]
pub struct Loaded {
    /// The header (at the current format).
    pub header: Header,
    /// The kind's sections (without `[save]` and the end marker).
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

/// The format a document says it has: `[save] Format`, else the schema's older key.
fn format_of(doc: &SaveDoc, schema: &Schema) -> Result<u32, SaveError> {
    if let Some(h) = doc.section(HEADER_SECTION) {
        return h.parse("Format");
    }
    if let Some((section, key)) = schema.legacy_format
        && let Some(s) = doc.section(section)
    {
        return s.parse(key);
    }
    if doc.section(schema.kind.as_str()).is_some() {
        return Err(SaveError::OldDevelopmentBuild(schema.kind));
    }
    Err(SaveError::NotASave(schema.kind))
}

/// Loads save text: checks the end marker (sealed formats), upgrades to the current
/// format, checks the kind and that the save's profile is the running one.
pub fn load(text: &str, schema: &Schema, running: &SaveProfile) -> Result<Loaded, SaveError> {
    let mut doc = SaveDoc::parse(text);
    if let Some(h) = doc.section(HEADER_SECTION) {
        envelope::check(text)?;
        // The kind first: another kind's formats mean nothing to this schema.
        let kind = h.require("Kind")?;
        if Kind::parse(kind) != Some(schema.kind) {
            return Err(SaveError::WrongKind {
                expected: schema.kind,
                found: kind.to_string(),
            });
        }
        doc.remove_section(envelope::END_SECTION);
    }
    let format = format_of(&doc, schema)?;
    let mut doc = upgrade(schema, doc, format, running)?;
    let header = Header::read(&doc)?;
    if !header.profile.matches(running) {
        return Err(SaveError::ProfileMismatch {
            saved: header.profile.describe(),
            running: running.describe(),
        });
    }
    doc.remove_section(HEADER_SECTION);
    Ok(Loaded {
        header,
        doc,
        upgraded_from: (format != schema.current).then_some(format),
    })
}

/// Save text for `body` (the kind's sections) at the schema's current format: a comment
/// line, the `[save]` header (build and time of now), the body, the end marker.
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
    let mut doc = SaveDoc::new();
    header.write(&mut doc);
    for s in body.sections() {
        doc.push_section(s.clone());
    }
    let text = format!("; OpenSH {} save\n{}", header.kind, doc.to_text());
    envelope::seal(text)
}

#[cfg(test)]
mod tests;
