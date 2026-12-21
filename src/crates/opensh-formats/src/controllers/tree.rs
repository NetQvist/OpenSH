//! Property-tree decoder (`notes/formats/controllers/overview.md`, "Property-tree grammar"): strict
//! against the schema where one exists, heuristic (the note's decision aids) elsewhere.

use super::schema::{Leaf, Shape, Word, schemas};
use super::value::{Diagnostic, DiagnosticKind, Property, PropertyTree, Rgba, Value};
use crate::container::ObjectId;
use crate::reader::Reader;
use crate::text::decode_cp1252;

/// Nesting limit of the heuristic decoder (real trees are at most a few levels deep).
const MAX_DEPTH: usize = 32;
/// Longest property name, excluding the NUL.
const MAX_NAME: usize = 64;
/// How many bytes a body's declared total (`L0`) may run past its chunk and still be
/// decoded, bounded by the chunk (*ours*: the one such body in the data, an OAE aircraft's
/// gun block, runs 2 bytes over while its records fill the chunk exactly).
const MAX_TOTAL_OVERRUN: usize = 2;

/// Decodes a type-6 body (after the 16 common bytes) as a property tree of `class` (the
/// type-10 name; if empty, the body's class header is used). `None` if the body does not
/// have the property-tree framing (`u32 L0 = len − 4`, `u32 L1`, class name). An inner
/// length `L1 ≠ L0 − 4` is diagnosed and the rest of the body decoded anyway.
///
/// A total `L0` up to [`MAX_TOTAL_OVERRUN`] bytes past the chunk is bounded by the chunk:
/// the body decodes, with one [`DiagnosticKind::BadFraming`] at offset 0 naming the declared
/// and the present length, if its property records fill the chunk exactly; an `L1` that
/// runs over by the same amount is part of that one fault. A larger overrun, a shorter
/// total, or records that do not fill the chunk give `None`.
pub(crate) fn decode_tree(class: &str, body: &[u8]) -> Option<PropertyTree> {
    let mut r = Reader::new(body, 0);
    let l0 = r.u32().ok()? as usize;
    let l1 = r.u32().ok()? as usize;
    let total = body.len() - 4;
    let overrun = l0.checked_sub(total)?;
    if overrun > MAX_TOTAL_OVERRUN {
        return None;
    }
    let content = &body[8..];
    let (header, rest) = split_name(content)?;
    let header = decode_cp1252(header);
    let props_off = 8 + header.len() + 1;

    let mut dec = Decoder::default();
    if overrun > 0 {
        // Bounded by the chunk only where the records inside fit it exactly.
        if !rest.is_empty() && split_named(rest, props_off).is_none() {
            return None;
        }
        // The reader that knows the file tells it (`opensh_sim::guns::data`, gun blocks).
        tracing::trace!(
            class,
            declared = l0,
            present = total,
            "property tree's total runs {overrun} bytes past its chunk; bounded by the chunk"
        );
        dec.diag(
            &PathNode::ROOT,
            0,
            DiagnosticKind::BadFraming {
                declared: l0,
                actual: total,
            },
        );
    }
    let l1_fits = l1 == content.len() || (overrun > 0 && l1 + 4 == l0);
    if !l1_fits {
        dec.diag(
            &PathNode::ROOT,
            4,
            DiagnosticKind::BadFraming {
                declared: l1,
                actual: content.len(),
            },
        );
    }
    let class = if class.is_empty() { &header } else { class };
    if header != class {
        dec.diag(
            &PathNode::ROOT,
            0,
            DiagnosticKind::ClassMismatch {
                header: header.clone(),
            },
        );
    }
    let schema = schemas().get(class);
    if schema.is_none() {
        dec.diag(&PathNode::ROOT, 0, DiagnosticKind::UnknownClass);
    }
    let properties = match dec.value(rest, props_off, schema, &PathNode::ROOT, 0) {
        Value::Struct(p) => p,
        Value::Empty => Vec::new(),
        other => {
            // The top level did not split into named items.
            if schema.is_none() {
                dec.diag(&PathNode::ROOT, props_off, DiagnosticKind::NotAStruct);
            }
            vec![Property {
                name: String::new(),
                value: other,
            }]
        }
    };
    Some(PropertyTree {
        class: header,
        properties,
        diagnostics: dec.diags,
    })
}

/// A property path, built on the stack and rendered only for diagnostics.
#[derive(Debug, Clone, Copy)]
struct PathNode<'a> {
    parent: Option<&'a PathNode<'a>>,
    seg: Seg<'a>,
}

#[derive(Debug, Clone, Copy)]
enum Seg<'a> {
    Root,
    Name(&'a str),
    Index(usize),
}

impl<'a> PathNode<'a> {
    const ROOT: PathNode<'static> = PathNode {
        parent: None,
        seg: Seg::Root,
    };

    fn child(&'a self, seg: Seg<'a>) -> PathNode<'a> {
        PathNode {
            parent: Some(self),
            seg,
        }
    }

    fn render(&self) -> String {
        let mut segs = Vec::new();
        let mut node = Some(self);
        while let Some(n) = node {
            segs.push(n.seg);
            node = n.parent;
        }
        let mut out = String::new();
        for seg in segs.into_iter().rev() {
            match seg {
                Seg::Root => {}
                Seg::Name(n) => {
                    if !out.is_empty() {
                        out.push('.');
                    }
                    out.push_str(n);
                }
                Seg::Index(i) => out.push_str(&format!("[{i}]")),
            }
        }
        out
    }
}

#[derive(Debug, Default)]
struct Decoder {
    diags: Vec<Diagnostic>,
}

impl Decoder {
    fn diag(&mut self, path: &PathNode<'_>, offset: usize, kind: DiagnosticKind) {
        self.diags.push(Diagnostic {
            path: path.render(),
            offset,
            kind,
        });
    }

    /// Decodes `bytes` (at body offset `off`) with `shape`; heuristic if `None`.
    fn value(
        &mut self,
        bytes: &[u8],
        off: usize,
        shape: Option<&Shape>,
        path: &PathNode<'_>,
        depth: usize,
    ) -> Value {
        match shape {
            None | Some(Shape::Unknown) => heuristic(bytes, off, depth),
            Some(Shape::Leaf(leaf)) => self.leaf(bytes, off, leaf, path, depth),
            Some(s @ Shape::Struct(_)) => {
                if bytes.is_empty() {
                    return Value::Struct(Vec::new());
                }
                let Some(items) = split_named(bytes, off) else {
                    self.diag(path, off, DiagnosticKind::NotAStruct);
                    return heuristic(bytes, off, depth);
                };
                let props = items
                    .into_iter()
                    .map(|(name, voff, vbytes)| {
                        let p = path.child(Seg::Name(name));
                        let field = s.field(name);
                        let value = match field {
                            Some(f) => self.value(vbytes, voff, Some(f), &p, depth + 1),
                            None => {
                                self.diag(&p, voff, DiagnosticKind::UnknownProperty);
                                heuristic(vbytes, voff, depth + 1)
                            }
                        };
                        Property {
                            name: name.to_owned(),
                            value,
                        }
                    })
                    .collect();
                Value::Struct(props)
            }
            Some(Shape::Array(elem)) => {
                let Some(items) = split_items(bytes, off) else {
                    self.diag(path, off, DiagnosticKind::NotAnArray);
                    return heuristic(bytes, off, depth);
                };
                let elems = items
                    .into_iter()
                    .enumerate()
                    .map(|(i, (eoff, ebytes))| {
                        let p = path.child(Seg::Index(i));
                        self.value(ebytes, eoff, Some(elem), &p, depth + 1)
                    })
                    .collect();
                Value::Array(elems)
            }
        }
    }

    fn leaf(
        &mut self,
        bytes: &[u8],
        off: usize,
        leaf: &Leaf,
        path: &PathNode<'_>,
        depth: usize,
    ) -> Value {
        let leaf = match leaf {
            Leaf::Alt(alts) => alts
                .iter()
                .find(|a| a.size() == Some(bytes.len()))
                .or_else(|| alts.iter().find(|a| a.size().is_none()))
                .unwrap_or(&alts[0]),
            l => l,
        };
        match leaf {
            Leaf::Str => {
                let nul = bytes.iter().position(|&b| b == 0);
                if !bytes.is_empty() && nul != Some(bytes.len() - 1) {
                    self.diag(path, off, DiagnosticKind::BadString);
                }
                Value::Str(decode_cp1252(&bytes[..nul.unwrap_or(bytes.len())]))
            }
            leaf => {
                if leaf.size() != Some(bytes.len()) {
                    self.diag(
                        path,
                        off,
                        DiagnosticKind::SizeMismatch {
                            expected: leaf.size(),
                            found: bytes.len(),
                        },
                    );
                    return heuristic(bytes, off, depth);
                }
                fixed_leaf(bytes, leaf)
            }
        }
    }
}

/// Decodes a fixed-size leaf whose size has been checked.
fn fixed_leaf(bytes: &[u8], leaf: &Leaf) -> Value {
    match leaf {
        Leaf::Empty => Value::Empty,
        Leaf::Bool => Value::Bool(bytes[0] != 0),
        Leaf::U8 => Value::U8(bytes[0]),
        Leaf::U8x3 => Value::U8x3([bytes[0], bytes[1], bytes[2]]),
        Leaf::Word(w) => word(le_u32(bytes), *w),
        Leaf::Words(ws) => {
            let vals = bytes.chunks_exact(4).map(le_u32);
            if ws.iter().all(|w| matches!(w, Word::F32 | Word::Unknown)) {
                Value::Floats(vals.map(f32::from_bits).collect())
            } else {
                Value::Tuple(vals.zip(ws).map(|(v, w)| word(v, *w)).collect())
            }
        }
        Leaf::Id => {
            let mut a = [0u8; 8];
            a.copy_from_slice(bytes);
            Value::Id(ObjectId(u64::from_le_bytes(a)))
        }
        Leaf::Chars(_) => {
            let n = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            Value::Str(decode_cp1252(&bytes[..n]))
        }
        // Variable-size leaves are handled by the caller.
        Leaf::Str | Leaf::Alt(_) => Value::Raw(bytes.to_vec()),
    }
}

fn word(v: u32, w: Word) -> Value {
    match w {
        Word::F32 => Value::Float(f32::from_bits(v)),
        Word::I32 => Value::Int(v as i32),
        Word::U32 => Value::UInt(v),
        Word::Rgba => Value::Rgba(Rgba(v)),
        Word::Unknown => Value::Word(v),
    }
}

fn le_u32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// Splits `bytes` exactly into `u32 len, content[len]` items: (offset, content).
fn split_items(bytes: &[u8], off: usize) -> Option<Vec<(usize, &[u8])>> {
    let mut r = Reader::new(bytes, off);
    let mut items = Vec::new();
    while !r.is_empty() {
        let len = r.u32().ok()? as usize;
        let at = r.offset();
        items.push((at, r.bytes(len).ok()?));
    }
    Some(items)
}

/// Splits `bytes` exactly into named items: (name, value offset, value).
fn split_named(bytes: &[u8], off: usize) -> Option<Vec<(&str, usize, &[u8])>> {
    split_items(bytes, off)?
        .into_iter()
        .map(|(at, content)| {
            let (name, value) = split_name(content)?;
            // Names are ASCII (checked by `split_name`).
            let name = std::str::from_utf8(name).ok()?;
            Some((name, at + name.len() + 1, value))
        })
        .collect()
}

/// Splits `name\0 rest` if the name matches the note's name pattern
/// (`[A-Za-z_][A-Za-z0-9_ #-./()]{0,63}`).
fn split_name(content: &[u8]) -> Option<(&[u8], &[u8])> {
    let nul = content.iter().take(MAX_NAME + 1).position(|&b| b == 0)?;
    let name = &content[..nul];
    let (&first, rest) = name.split_first()?;
    let ok = (first.is_ascii_alphabetic() || first == b'_')
        && rest.iter().all(|&b| {
            b.is_ascii_alphanumeric() || b"_ #-./()".contains(&b) || (b'#'..=b'/').contains(&b)
        });
    ok.then(|| (name, &content[nul + 1..]))
}

/// Decodes without a schema, using the note's decision aids: a struct if the value splits
/// into named items, an array if it splits into non-empty unnamed items, a string if it is
/// printable text with one final NUL, raw bytes otherwise.
fn heuristic(bytes: &[u8], off: usize, depth: usize) -> Value {
    if bytes.is_empty() {
        return Value::Empty;
    }
    if depth < MAX_DEPTH {
        if let Some(items) = split_named(bytes, off) {
            return Value::Struct(
                items
                    .into_iter()
                    .map(|(name, voff, v)| Property {
                        name: name.to_owned(),
                        value: heuristic(v, voff, depth + 1),
                    })
                    .collect(),
            );
        }
        if let Some(items) = split_items(bytes, off)
            && items.iter().all(|(_, e)| !e.is_empty())
        {
            return Value::Array(
                items
                    .into_iter()
                    .map(|(eoff, e)| heuristic(e, eoff, depth + 1))
                    .collect(),
            );
        }
    }
    if let Some((&0, text)) = bytes.split_last()
        && !text.is_empty()
        && text.iter().all(|&b| b >= 0x20 && b != 0x7f)
    {
        return Value::Str(decode_cp1252(text));
    }
    Value::Raw(bytes.to_vec())
}

#[cfg(test)]
pub(crate) mod tests;
