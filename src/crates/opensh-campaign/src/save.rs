//! The career save file (`documentation/saves.md`, "Career saves"; ADR 0021) on the shared
//! save framework (`opensh_save`): one pretty-printed JSON document. Its top level holds
//! the header members (`format`, `kind` `career`, the data `profile` and `layers`, the
//! `build`, the time `written`) and the `career` object: the [`Career`] as it derives its
//! save (captain, flotilla, dates, boat, renown, crew, torpedo load and supply, realism
//! switches, seed, end state; the next patrol's orders (`null` once the career is over;
//! a career save is always made in base, so a load resumes at the start of the next
//! patrol); every patrol done with its kills; the boat's fit (tower, guns by mount,
//! equipment by slot); the barracks (tier, next id, promotions and medals to hand out,
//! the men and the recruits); the decorations and the captain's log).
//!
//! Times are written `YYYY-MM-DDTHH:MM`. Keys a career lacks take their defaults (a career
//! without a fit or crew gets the year's default fit and a starting crew from the data,
//! `CareerData::complete`); unknown keys are ignored. A newer format, a damaged or cut-off
//! file, a save of another data profile and the text saves of earlier builds are refused.

use std::path::Path;

use opensh_save::{Kind, SaveDoc, Schema};
pub use opensh_save::{SaveError, SaveProfile};

use crate::career::{Career, CareerEnd};
use crate::time::CampaignTime;

/// The save format this build writes and the newest it reads (the base version).
pub const SAVE_FORMAT: u32 = 1;
/// File extension of career saves.
pub const SAVE_EXTENSION: &str = "career";
/// The career's member of a save document.
pub const CAREER_SECTION: &str = "career";

/// The career save's formats: only the base version so far, no upgrade steps.
pub const SCHEMA: Schema = Schema {
    kind: Kind::Career,
    oldest: SAVE_FORMAT,
    current: SAVE_FORMAT,
    steps: &[],
};

/// `YYYY-MM-DDTHH:MM`.
pub fn iso(t: CampaignTime) -> String {
    let (y, m, d, h, min) = t.ymd_hm();
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}")
}

/// The words of a career end for the career list (empty: the career goes on).
pub fn end_name(end: Option<&CareerEnd>) -> &'static str {
    match end {
        None => "",
        Some(CareerEnd::WarOver) => "war over",
        Some(CareerEnd::Dismissed) => "dismissed",
        Some(CareerEnd::BoatLost) => "boat lost",
        Some(CareerEnd::Captured) => "captured",
        Some(CareerEnd::Rescued) => "rescued",
        Some(CareerEnd::Abandoned) => "abandoned",
    }
}

/// The career as a save document (without the header).
pub fn to_doc(c: &Career) -> SaveDoc {
    let mut doc = SaveDoc::new();
    doc.put(CAREER_SECTION, c);
    doc
}

/// Writes a career as save text (current format) made with `profile`.
pub fn to_text(c: &Career, profile: &SaveProfile) -> String {
    opensh_save::compose(&SCHEMA, profile, &to_doc(c))
}

/// Writes a career save file atomically (the folder is created).
pub fn write(path: &Path, c: &Career, profile: &SaveProfile) -> Result<(), SaveError> {
    opensh_save::write_atomic(path, &to_text(c, profile))
}

/// Reads a career save file made with the `running` profile.
pub fn read(path: &Path, running: &SaveProfile) -> Result<Career, SaveError> {
    from_text(&opensh_save::read_text(path)?, running)
}

/// Reads a career from a save document's `career` member (at the current format).
pub fn from_doc(doc: &SaveDoc) -> Result<Career, SaveError> {
    let mut c: Career = doc.read(CAREER_SECTION)?;
    // The next crewman's id stays above every man's.
    let b = &mut c.barracks;
    let top = b
        .men
        .iter()
        .chain(&b.recruits)
        .map(|m| m.id + 1)
        .max()
        .unwrap_or(0);
    b.next_id = b.next_id.max(top);
    Ok(c)
}

/// Reads a career from save text made with the `running` profile.
pub fn from_text(text: &str, running: &SaveProfile) -> Result<Career, SaveError> {
    let loaded = opensh_save::load(text, &SCHEMA, running)?;
    from_doc(&loaded.doc)
}

/// A file name for a career: the captain's name (letters and digits) and the start date.
pub fn file_stem(captain: &str, started: CampaignTime) -> String {
    let name: String = captain
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(24)
        .collect();
    let name = if name.is_empty() {
        "Captain".into()
    } else {
        name
    };
    format!("{name}-{}", started.date_code())
}

#[cfg(test)]
mod tests;
