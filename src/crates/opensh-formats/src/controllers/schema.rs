//! Schema model for property trees and the parser of the schema table
//! ([`super::schema_table::TABLE`], transcribed from `notes/formats/controllers/README.md` and the
//! extension notes).
//!
//! A schema is a [`Shape`] tree: structs of named fields, arrays of one element shape, and
//! leaves of a fixed or variable size. The table is parsed once, on first use.

use std::collections::HashMap;
use std::sync::OnceLock;

use super::schema_table::TABLE;

/// One 4-byte component of a leaf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Word {
    F32,
    I32,
    U32,
    Rgba,
    /// Type not known: always zero in the data (`i32 (always 0)`, `0`, `zero[N]`).
    Unknown,
}

/// A leaf encoding (`notes/formats/controllers/overview.md`, "Leaf encodings").
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Leaf {
    /// `(empty value)`: zero bytes.
    Empty,
    Bool,
    U8,
    /// `u8[3]`: three flags.
    U8x3,
    Word(Word),
    /// Two or more 4-byte components (`f32[3]`, `u32 f32`, `0 f32 0`, ...).
    Words(Vec<Word>),
    /// `id (8)`.
    Id,
    /// NUL-terminated string.
    Str,
    /// `char[N]`: fixed NUL-padded buffer.
    Chars(usize),
    /// `a / b`: either encoding, told apart by size.
    Alt(Vec<Leaf>),
}

impl Leaf {
    /// Fixed size in bytes, `None` for variable-size leaves.
    pub(crate) fn size(&self) -> Option<usize> {
        match self {
            Leaf::Empty => Some(0),
            Leaf::Bool | Leaf::U8 => Some(1),
            Leaf::U8x3 => Some(3),
            Leaf::Word(_) => Some(4),
            Leaf::Words(w) => Some(4 * w.len()),
            Leaf::Id => Some(8),
            Leaf::Chars(n) => Some(*n),
            Leaf::Str | Leaf::Alt(_) => None,
        }
    }
}

/// The shape of a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Shape {
    Leaf(Leaf),
    /// Named properties; the order in the data is fixed but lookup is by name.
    Struct(Vec<Field>),
    /// Unnamed elements of one shape.
    Array(Box<Shape>),
    /// Not specified by the note (an `array` row without element rows): decoded
    /// heuristically.
    Unknown,
}

/// A named struct field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Field {
    pub(crate) name: &'static str,
    pub(crate) shape: Shape,
}

impl Shape {
    /// The field `name` of a struct shape.
    pub(crate) fn field(&self, name: &str) -> Option<&Shape> {
        match self {
            Shape::Struct(fields) => fields.iter().find(|f| f.name == name).map(|f| &f.shape),
            _ => None,
        }
    }
}

/// The parsed schema table.
#[derive(Debug)]
pub(crate) struct Schemas {
    exact: HashMap<&'static str, Shape>,
    /// Classes matched by name suffix (table entries starting with `*`).
    suffix: Vec<(&'static str, Shape)>,
}

impl Schemas {
    /// The schema of `class` (the root struct), if the notes define one.
    pub(crate) fn get(&self, class: &str) -> Option<&Shape> {
        self.exact.get(class).or_else(|| {
            self.suffix
                .iter()
                .find(|(s, _)| class.len() > s.len() && class.ends_with(s))
                .map(|(_, shape)| shape)
        })
    }

    /// Number of classes in the table.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.exact.len() + self.suffix.len()
    }
}

/// The schemas from the table, parsed on first use. A row that does not parse is a bug in
/// the table; it is logged and its class is dropped (unit tests check that none is).
pub(crate) fn schemas() -> &'static Schemas {
    static SCHEMAS: OnceLock<Schemas> = OnceLock::new();
    SCHEMAS.get_or_init(|| {
        let (schemas, errors) = parse_table(TABLE);
        for e in errors {
            tracing::error!("controller schema table: {e}");
        }
        schemas
    })
}

/// Parses the schema table; returns the schemas and the errors (one per bad class).
pub(crate) fn parse_table(table: &'static str) -> (Schemas, Vec<String>) {
    let mut schemas = Schemas {
        exact: HashMap::new(),
        suffix: Vec::new(),
    };
    let mut errors = Vec::new();
    let mut current: Option<(&'static str, Result<Shape, String>)> = None;
    let mut finish = |cur: Option<(&'static str, Result<Shape, String>)>, schemas: &mut Schemas| {
        if let Some((class, shape)) = cur {
            match shape {
                Ok(shape) => match class.strip_prefix('*') {
                    Some(suffix) => schemas.suffix.push((suffix, shape)),
                    None => {
                        schemas.exact.insert(class, shape);
                    }
                },
                Err(e) => errors.push(format!("class {class}: {e}")),
            }
        }
    };
    for line in table.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if !line.starts_with(' ') {
            finish(current.take(), &mut schemas);
            current = Some((line.trim(), Ok(Shape::Struct(Vec::new()))));
            continue;
        }
        let Some((_, Ok(root))) = &mut current else {
            continue;
        };
        let row = line.trim();
        let result = row
            .split_once(" : ")
            .ok_or_else(|| format!("row `{row}` lacks ` : `"))
            .and_then(|(path, ty)| add_row(root, path, ty));
        if let Err(e) = result
            && let Some((_, shape)) = &mut current
        {
            *shape = Err(e);
        }
    }
    finish(current.take(), &mut schemas);
    (schemas, errors)
}

/// Adds one table row (`path : type`) to the root struct shape.
fn add_row(root: &mut Shape, path: &'static str, ty: &str) -> Result<(), String> {
    let shape = parse_type(ty)?;
    let segments: Vec<&'static str> = path.split('.').collect();
    let (last, parents) = segments.split_last().ok_or("empty path")?;
    let mut node = root;
    for seg in parents {
        let (name, depth) = split_brackets(seg);
        node = struct_field_mut(node, name)
            .ok_or_else(|| format!("`{path}`: parent `{name}` not declared"))?;
        for _ in 0..depth {
            node = array_elem_mut(node).ok_or_else(|| format!("`{path}`: `{seg}` not an array"))?;
        }
        if matches!(node, Shape::Unknown) {
            *node = Shape::Struct(Vec::new());
        }
    }
    let (name, depth) = split_brackets(last);
    if depth == 0 {
        let Shape::Struct(fields) = node else {
            return Err(format!("`{path}`: parent is not a struct"));
        };
        fields.push(Field { name, shape });
        return Ok(());
    }
    // `X[]` / `X[][]` rows give the element shape of an array declared before.
    node =
        struct_field_mut(node, name).ok_or_else(|| format!("`{path}`: `{name}` not declared"))?;
    for _ in 0..depth - 1 {
        node = array_elem_mut(node).ok_or_else(|| format!("`{path}`: not an array"))?;
    }
    match node {
        Shape::Array(elem) => {
            **elem = shape;
            Ok(())
        }
        _ => Err(format!("`{path}`: not an array")),
    }
}

/// `"Colors[][]"` → (`"Colors"`, 2).
fn split_brackets(seg: &'static str) -> (&'static str, usize) {
    let mut name = seg;
    let mut depth = 0;
    while let Some(n) = name.strip_suffix("[]") {
        name = n;
        depth += 1;
    }
    (name, depth)
}

fn struct_field_mut<'s>(node: &'s mut Shape, name: &str) -> Option<&'s mut Shape> {
    match node {
        Shape::Struct(fields) => fields
            .iter_mut()
            .find(|f| f.name == name)
            .map(|f| &mut f.shape),
        _ => None,
    }
}

fn array_elem_mut(node: &mut Shape) -> Option<&mut Shape> {
    match node {
        Shape::Array(elem) => Some(elem),
        _ => None,
    }
}

/// Parses a type string of the notes' tables.
pub(crate) fn parse_type(ty: &str) -> Result<Shape, String> {
    let ty = ty.trim();
    Ok(match ty {
        "struct" => Shape::Struct(Vec::new()),
        "array" => Shape::Array(Box::new(Shape::Unknown)),
        "list of strings" => Shape::Array(Box::new(Shape::Leaf(Leaf::Str))),
        _ => {
            if let Some(inner) = ty.strip_prefix("list<").and_then(|s| s.strip_suffix('>')) {
                // `list<8B: f32 f32>` or `list<id (8)>`.
                let elem = match inner.split_once("B: ") {
                    Some((size, rest)) => {
                        let leaf = parse_leaf(rest)?;
                        let declared: usize = size.parse().map_err(|_| format!("bad `{ty}`"))?;
                        if leaf.size() != Some(declared) {
                            return Err(format!("`{ty}`: element size mismatch"));
                        }
                        leaf
                    }
                    None => parse_leaf(inner)?,
                };
                Shape::Array(Box::new(Shape::Leaf(elem)))
            } else {
                Shape::Leaf(parse_leaf(ty)?)
            }
        }
    })
}

fn parse_leaf(ty: &str) -> Result<Leaf, String> {
    let ty = ty.trim();
    if ty.contains(" / ") {
        return ty
            .split(" / ")
            .map(parse_leaf)
            .collect::<Result<Vec<_>, _>>()
            .map(Leaf::Alt);
    }
    match ty {
        "(empty value)" => return Ok(Leaf::Empty),
        "bool" => return Ok(Leaf::Bool),
        "u8" => return Ok(Leaf::U8),
        "u8[3]" => return Ok(Leaf::U8x3),
        "id (8)" => return Ok(Leaf::Id),
        "string" => return Ok(Leaf::Str),
        "i32 (always 0)" => return Ok(Leaf::Word(Word::Unknown)),
        _ => {}
    }
    if let Some(n) = ty.strip_prefix("char[").and_then(|s| s.strip_suffix(']')) {
        return n
            .parse()
            .map(Leaf::Chars)
            .map_err(|_| format!("bad `{ty}`"));
    }
    // `f32[3]`, `zero[2]`, `u32[2]`, or a sequence of word tokens.
    let mut words = Vec::new();
    for tok in ty.split(' ') {
        let (base, count) = match tok.split_once('[') {
            Some((b, n)) => {
                let n: usize = n
                    .strip_suffix(']')
                    .and_then(|n| n.parse().ok())
                    .ok_or_else(|| format!("bad `{ty}`"))?;
                (b, n)
            }
            None => (tok, 1),
        };
        let w = match base {
            "f32" => Word::F32,
            "i32" => Word::I32,
            "u32" => Word::U32,
            "rgba" => Word::Rgba,
            "0" | "zero" => Word::Unknown,
            _ => return Err(format!("unknown type `{ty}`")),
        };
        words.extend(std::iter::repeat_n(w, count));
    }
    Ok(match words.as_slice() {
        [w] => Leaf::Word(*w),
        _ => Leaf::Words(words),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_table_parses() {
        let (schemas, errors) = parse_table(TABLE);
        assert!(errors.is_empty(), "{errors:#?}");
        assert_eq!(schemas.len(), 159);
        assert!(schemas.get("XYZZonesCtrl").is_some());
        assert!(schemas.get("ZonesCtrl").is_none());
    }

    #[test]
    fn type_strings() {
        assert_eq!(
            parse_type("f32[3]").unwrap(),
            Shape::Leaf(Leaf::Words(vec![Word::F32; 3]))
        );
        assert_eq!(
            parse_type("0 f32 0").unwrap(),
            Shape::Leaf(Leaf::Words(vec![Word::Unknown, Word::F32, Word::Unknown]))
        );
        assert_eq!(
            parse_type("list<12B: f32 rgba f32>").unwrap(),
            Shape::Array(Box::new(Shape::Leaf(Leaf::Words(vec![
                Word::F32,
                Word::Rgba,
                Word::F32
            ]))))
        );
        assert_eq!(
            parse_type("list<id (8)>").unwrap(),
            Shape::Array(Box::new(Shape::Leaf(Leaf::Id)))
        );
        assert_eq!(
            parse_type("char[16] / string").unwrap(),
            Shape::Leaf(Leaf::Alt(vec![Leaf::Chars(16), Leaf::Str]))
        );
        assert!(parse_type("list<4B: f32 f32>").is_err());
        assert!(parse_type("float").is_err());
    }

    #[test]
    fn nested_paths() {
        let (s, e) = parse_table(
            "C\n    A : array\n    A[] : array\n    A[][].V : f32\n    S : struct\n    S.L : list of strings\n",
        );
        assert!(e.is_empty(), "{e:?}");
        let c = s.get("C").unwrap();
        let Shape::Array(inner) = c.field("A").unwrap() else {
            panic!()
        };
        let Shape::Array(elem) = &**inner else {
            panic!()
        };
        assert_eq!(elem.field("V"), Some(&Shape::Leaf(Leaf::Word(Word::F32))));
        assert!(matches!(
            c.field("S").unwrap().field("L"),
            Some(Shape::Array(_))
        ));
        let (_, e) = parse_table("C\n    X.Y : f32\n");
        assert_eq!(e.len(), 1);
    }
}
