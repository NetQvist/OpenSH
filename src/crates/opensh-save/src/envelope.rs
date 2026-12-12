//! The end marker that tells a whole save from a cut-off or damaged one (ADR 0021
//! point 6).
//!
//! A sealed save ends with
//!
//! ```text
//! [end]
//! Checksum=<16 hex digits>
//! ```
//!
//! The checksum is 64-bit FNV-1a over every byte before the `[end]` line, with carriage
//! returns left out (so a line-ending conversion does not break it). A file without the
//! `[end]` line or without the `Checksum` line after it is refused as cut off; a checksum
//! that does not match is refused as damaged. A hand-edited save may say `Checksum=none`:
//! the end marker alone is then checked and a warning logged (the editor takes the
//! responsibility a checksum would).

use crate::SaveError;

/// The end marker's section name.
pub const END_SECTION: &str = "end";
/// The checksum key in the end marker.
pub const CHECKSUM_KEY: &str = "Checksum";
/// The checksum value of a hand-edited save (not checked).
pub const NO_CHECKSUM: &str = "none";

/// 64-bit FNV-1a of `text` without carriage returns.
pub fn checksum(text: &str) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    text.bytes()
        .filter(|&b| b != b'\r')
        .fold(OFFSET, |h, b| (h ^ u64::from(b)).wrapping_mul(PRIME))
}

/// `text` with the end marker appended (a line break is added first when missing).
pub fn seal(mut text: String) -> String {
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    if !text.is_empty() {
        text.push('\n');
    }
    let sum = checksum(&text);
    text.push_str(&format!("[{END_SECTION}]\n{CHECKSUM_KEY}={sum:016x}\n"));
    text
}

/// Byte offset of the last `[end]` line in `text`, if any.
fn end_line(text: &str) -> Option<usize> {
    let mut at = 0;
    let mut found = None;
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        if let Some(name) = t.strip_prefix('[').and_then(|r| r.strip_suffix(']'))
            && name.trim().eq_ignore_ascii_case(END_SECTION)
        {
            found = Some(at);
        }
        at += line.len();
    }
    found
}

/// Checks a sealed save: the end marker and its checksum line are there and the checksum
/// matches (or is [`NO_CHECKSUM`]).
pub fn check(text: &str) -> Result<(), SaveError> {
    let at = end_line(text).ok_or(SaveError::Truncated)?;
    let (body, tail) = text.split_at(at);
    let written = tail.lines().skip(1).find_map(|l| {
        let (k, v) = l.split_once('=')?;
        k.trim()
            .eq_ignore_ascii_case(CHECKSUM_KEY)
            .then(|| v.trim().to_string())
    });
    let written = written.ok_or(SaveError::Truncated)?;
    if written.eq_ignore_ascii_case(NO_CHECKSUM) {
        tracing::warn!(
            "save checksum is `{NO_CHECKSUM}` (hand-edited); only the end marker was checked"
        );
        return Ok(());
    }
    let found = format!("{:016x}", checksum(body));
    if written.eq_ignore_ascii_case(&found) {
        Ok(())
    } else {
        Err(SaveError::Damaged {
            expected: written,
            found,
        })
    }
}
