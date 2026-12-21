//! Pack malformations: records that break their layout, and what OpenSH recovers of them
//! (`documentation/game/data-checker.md`, "Malformed records").
//!
//! Every controller of every container file is decoded with the shared decoder
//! (`opensh_formats::controllers::decode`); its diagnostics become findings. Classes
//! without a schema are read heuristically by design and are not reported.

use opensh_formats::FormatError;
use opensh_formats::container::{Container, kind};
use opensh_formats::controllers::{ControllerBody, DiagnosticKind, has_schema};
use opensh_formats::scene::Controller;

use super::{Finding, Group, Level, Rule};

macro_rules! rule {
    ($name:ident, $id:literal, $summary:literal) => {
        #[doc = concat!("`", $id, "`.")]
        pub static $name: Rule = Rule {
            id: $id,
            level: Level::Warning,
            group: Group::Packs,
            summary: $summary,
        };
    };
}

rule!(
    LENGTH,
    "pack-length",
    "a record whose declared length differs from its bytes"
);
rule!(
    CLASS_HEADER,
    "pack-class-header",
    "a record whose class header differs from its controller's class"
);
rule!(UNNAMED, "pack-unnamed", "a controller without a class name");
rule!(
    VALUE_SHAPE,
    "pack-value-shape",
    "a value of the wrong size or shape (a colour key, a stray length, an extra wrapper)"
);
rule!(
    EXTRA_RECORDS,
    "pack-extra-records",
    "a controller with more data records than its class uses"
);
rule!(
    UNFRAMED,
    "pack-unframed",
    "a record without the property-tree framing"
);
rule!(
    STRAY_RECORD,
    "pack-stray-record",
    "a container record of no known type (a byte out of step, a wrong length before it)"
);
rule!(
    UNREADABLE,
    "pack-unreadable",
    "a record or container file OpenSH cannot read"
);

/// The group's rules.
pub static RULES: &[&Rule] = &[
    &LENGTH,
    &CLASS_HEADER,
    &UNNAMED,
    &VALUE_SHAPE,
    &EXTRA_RECORDS,
    &UNFRAMED,
    &STRAY_RECORD,
    &UNREADABLE,
];

/// The record types the container format defines (`notes/formats/dat/overview.md`,
/// "Record catalogue").
const KNOWN_RECORDS: &[u32] = &[
    kind::MARKER,
    kind::MESH,
    kind::MATERIAL,
    kind::TEXTURE,
    kind::NODE,
    kind::FLAG,
    kind::CONTROLLER_DATA,
    kind::NAME,
    kind::CONTROLLER,
    kind::INSTANCE,
    kind::TEXTURE_MAP,
    kind::MOD_TRAILER,
    kind::CAMERA,
    kind::HEADER,
    kind::INDEX,
    kind::INDEX_END,
];

/// `pack-stray-record`: records of a container file whose type the format does not define.
/// The framing still reaches the end of the file; the scene reader skips such a record and
/// the bytes it spans.
pub fn stray_records(path: &str, container: &Container<'_>) -> Vec<Finding> {
    container
        .records
        .iter()
        .filter(|r| !KNOWN_RECORDS.contains(&r.kind))
        .map(|r| {
            Finding::new(
                &STRAY_RECORD,
                path,
                format!(
                    "record at offset {} has no known type ({:#x}, {} bytes); OpenSH skips \
                     it and reads the records around it",
                    r.offset,
                    r.kind,
                    r.payload.len()
                ),
            )
        })
        .collect()
}

/// A container file that does not parse as a scene.
pub fn unreadable_file(path: &str, error: &FormatError) -> Finding {
    Finding::new(
        &UNREADABLE,
        path,
        format!("the file does not read: {error}; OpenSH loads nothing of it"),
    )
}

/// The findings of one controller `c` (on node `node`) with its decoded `body`.
pub fn controller(
    path: &str,
    node: &str,
    c: &Controller,
    body: &Result<ControllerBody, FormatError>,
) -> Vec<Finding> {
    let what = |class: &str| {
        let class = if class.is_empty() { "?" } else { class };
        format!("`{class}` on `{node}`")
    };
    let tree = match body {
        Err(e) => {
            return vec![Finding::new(
                &UNREADABLE,
                path,
                format!("{}: {e}; OpenSH leaves the record out", what(&c.class)),
            )];
        }
        Ok(ControllerBody::Raw(bytes)) => {
            return vec![Finding::new(
                &UNFRAMED,
                path,
                format!(
                    "{}: {} bytes without the record framing; OpenSH keeps them unread",
                    what(&c.class),
                    bytes.len()
                ),
            )];
        }
        Ok(ControllerBody::Tree(t)) => t,
        Ok(_) => return Vec::new(),
    };
    let mut out = Vec::new();
    if c.class.is_empty() {
        out.push(Finding::new(
            &UNNAMED,
            path,
            format!(
                "controller on `{node}` has no class name; OpenSH reads it as `{}` from its \
                 body",
                tree.class
            ),
        ));
    }
    let class = if c.class.is_empty() {
        tree.class.as_str()
    } else {
        c.class.as_str()
    };
    let schema = has_schema(class);
    let mut shape: Vec<&str> = Vec::new();
    for d in &tree.diagnostics {
        match &d.kind {
            DiagnosticKind::BadFraming { declared, actual } if d.offset == 0 => {
                out.push(Finding::new(
                    &LENGTH,
                    path,
                    format!(
                        "{}: declares {declared} bytes, its chunk holds {actual}; OpenSH reads \
                         it bounded by the chunk",
                        what(class)
                    ),
                ));
            }
            DiagnosticKind::BadFraming { declared, actual } => out.push(Finding::new(
                &LENGTH,
                path,
                format!(
                    "{}: inner length {declared}, {actual} bytes follow; OpenSH reads the \
                     properties present",
                    what(class)
                ),
            )),
            DiagnosticKind::ClassMismatch { header } => out.push(Finding::new(
                &CLASS_HEADER,
                path,
                format!(
                    "{}: the record's header says `{header}`; OpenSH reads it with the \
                     controller's class",
                    what(class)
                ),
            )),
            DiagnosticKind::ExtraRecords(n) => out.push(Finding::new(
                &EXTRA_RECORDS,
                path,
                format!(
                    "{}: {n} more data record(s); OpenSH reads the first",
                    what(class)
                ),
            )),
            DiagnosticKind::UnknownClass => {}
            DiagnosticKind::SizeMismatch { .. }
            | DiagnosticKind::BadString
            | DiagnosticKind::NotAStruct
            | DiagnosticKind::NotAnArray
            | DiagnosticKind::UnknownProperty
                if schema =>
            {
                shape.push(if d.path.is_empty() { "(body)" } else { &d.path });
            }
            _ => {}
        }
    }
    if !shape.is_empty() {
        shape.dedup();
        out.push(Finding::new(
            &VALUE_SHAPE,
            path,
            format!(
                "{}: {} off its layout; OpenSH reads {} as found and the rest of the record \
                 as written",
                what(class),
                shape.join(", "),
                if shape.len() == 1 { "it" } else { "them" }
            ),
        ));
    }
    out
}
