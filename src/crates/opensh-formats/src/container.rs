//! The shared record container of `.dat .sim .zon .dsd .val .cam .anm`
//! (`notes/formats/dat/overview.md`, "Record framing").
//!
//! A file is a flat sequence of records `u32 type, u32 subtype, u32 size, size bytes`, from
//! offset 0 to the end of the file. The first record is the signature (type
//! [`SIGNATURE`], size 0); its subtype is the format variant.

use std::fmt;

use crate::FormatError;
use crate::reader::Reader;

/// Type of the signature record that starts every non-empty file.
pub const SIGNATURE: u32 = 0x716D_0DA4;

/// Size of a record header in bytes.
pub const RECORD_HEADER: usize = 12;

/// Known record types (`notes/formats/dat/overview.md`, "Record catalogue").
pub mod kind {
    /// Begin (sub 0) / end (sub 1) of objects marker.
    pub const MARKER: u32 = 0;
    /// Mesh.
    pub const MESH: u32 = 1;
    /// Material.
    pub const MATERIAL: u32 = 2;
    /// Embedded texture (a complete TGA file) for the preceding material or texture map.
    pub const TEXTURE: u32 = 3;
    /// Node (scene graph).
    pub const NODE: u32 = 4;
    /// Flag record of unknown meaning (empty).
    pub const FLAG: u32 = 5;
    /// Controller data.
    pub const CONTROLLER_DATA: u32 = 6;
    /// Name of an object id.
    pub const NAME: u32 = 8;
    /// Controller header.
    pub const CONTROLLER: u32 = 10;
    /// Instance of a node defined in another file.
    pub const INSTANCE: u32 = 11;
    /// Extra texture map of a material.
    pub const TEXTURE_MAP: u32 = 13;
    /// Mod-tool trailer (mod packs only).
    pub const MOD_TRAILER: u32 = 31;
    /// Saved viewer camera.
    pub const CAMERA: u32 = 102;
    /// Header (author/tool text).
    pub const HEADER: u32 = 1000;
    /// Id → offset index.
    pub const INDEX: u32 = 1001;
    /// End of index.
    pub const INDEX_END: u32 = 1002;
}

/// A 64-bit object id. References between records (and across files) use these; 0 means
/// "none".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct ObjectId(pub u64);

impl ObjectId {
    /// The null id.
    pub const NONE: ObjectId = ObjectId(0);

    /// True for the null id.
    pub fn is_none(self) -> bool {
        self.0 == 0
    }

    /// `Some(self)` unless null.
    pub fn non_null(self) -> Option<ObjectId> {
        (!self.is_none()).then_some(self)
    }
}

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:016X}", self.0)
    }
}

/// One record, borrowing its payload from the file buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record<'a> {
    /// Offset of the record header in the file.
    pub offset: usize,
    /// Record type.
    pub kind: u32,
    /// Record subtype / variant.
    pub sub: u32,
    /// Payload bytes.
    pub payload: &'a [u8],
}

impl Record<'_> {
    /// Offset of the payload in the file.
    pub fn payload_offset(&self) -> usize {
        self.offset + RECORD_HEADER
    }
}

/// Iterator over the records of a buffer. After an error it yields nothing more.
#[derive(Debug, Clone)]
pub struct Records<'a> {
    data: &'a [u8],
    pos: usize,
    failed: bool,
}

impl<'a> Iterator for Records<'a> {
    type Item = Result<Record<'a>, FormatError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.failed || self.pos >= self.data.len() {
            return None;
        }
        let mut r = Reader::new(&self.data[self.pos..], self.pos);
        let result = (|| {
            let kind = r.u32()?;
            let sub = r.u32()?;
            let size = r.u32()? as usize;
            let payload = r.bytes(size).map_err(|_| {
                FormatError::invalid(
                    self.pos,
                    format!(
                        "record type {kind} sub {sub} claims {size} bytes, only {} left",
                        self.data.len() - self.pos - RECORD_HEADER
                    ),
                )
            })?;
            Ok(Record {
                offset: self.pos,
                kind,
                sub,
                payload,
            })
        })();
        match result {
            Ok(rec) => {
                self.pos = rec.payload_offset() + rec.payload.len();
                Some(Ok(rec))
            }
            Err(e) => {
                self.failed = true;
                Some(Err(e))
            }
        }
    }
}

/// Iterates over the records of `data` without checking the signature.
pub fn records(data: &[u8]) -> Records<'_> {
    Records {
        data,
        pos: 0,
        failed: false,
    }
}

/// A whole container file: the variant from the signature and all records after it.
#[derive(Debug, Clone)]
pub struct Container<'a> {
    /// Signature subtype: `0x00000002`, `0x01000002` (animation/terrain/library files) or
    /// `0x00010002` (mod-tool files).
    pub variant: u32,
    /// Records after the signature, in file order.
    pub records: Vec<Record<'a>>,
}

impl<'a> Container<'a> {
    /// Walks the whole buffer. Fails if it is empty, does not start with the signature, or
    /// a record runs past the end.
    pub fn parse(data: &'a [u8]) -> Result<Container<'a>, FormatError> {
        let mut iter = records(data);
        let first = iter
            .next()
            .ok_or_else(|| FormatError::invalid(0, "empty file"))??;
        if first.kind != SIGNATURE || !first.payload.is_empty() {
            return Err(FormatError::invalid(
                0,
                format!(
                    "no container signature (first record type {:#X})",
                    first.kind
                ),
            ));
        }
        let records = iter.collect::<Result<Vec<_>, _>>()?;
        Ok(Container {
            variant: first.sub,
            records,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Appends a record to a synthetic file.
    pub(crate) fn push(out: &mut Vec<u8>, kind: u32, sub: u32, payload: &[u8]) {
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&sub.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(payload);
    }

    #[test]
    fn walks_records() {
        let mut f = Vec::new();
        push(&mut f, SIGNATURE, 2, &[]);
        push(&mut f, kind::MARKER, 0, &[]);
        push(&mut f, kind::NAME, 0, &[1, 0, 0, 0, 0, 0, 0, 0, b'x', 0]);
        let c = Container::parse(&f).unwrap();
        assert_eq!(c.variant, 2);
        assert_eq!(c.records.len(), 2);
        assert_eq!(c.records[1].offset, 24);
        assert_eq!(c.records[1].payload.len(), 10);
    }

    #[test]
    fn rejects_bad_framing() {
        assert!(Container::parse(&[]).is_err());
        let mut f = Vec::new();
        push(&mut f, 7, 0, &[]);
        assert!(Container::parse(&f).is_err());
        let mut f = Vec::new();
        push(&mut f, SIGNATURE, 2, &[]);
        f.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0, 0, 50, 0, 0, 0, 1]);
        assert!(Container::parse(&f).is_err());
        f.extend_from_slice(&[0; 3]); // trailing partial header
        assert!(records(&f[..f.len() - 2]).any(|r| r.is_err()));
    }

    #[test]
    fn object_id_display() {
        assert_eq!(ObjectId(0xAB).to_string(), "00000000000000AB");
        assert!(ObjectId::NONE.is_none());
        assert_eq!(ObjectId(5).non_null(), Some(ObjectId(5)));
    }
}
