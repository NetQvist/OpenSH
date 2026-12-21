//! Decoded property-tree values and typed access (`notes/formats/controllers/README.md`).

use crate::container::ObjectId;

/// A colour stored as u32 `0xRRGGBBAA` (byte order Likely, inferred from sun colours and the
/// cfg dialect; the alpha byte is mostly 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgba(pub u32);

impl Rgba {
    /// (r, g, b, a) bytes, assuming `0xRRGGBBAA`.
    pub fn components(self) -> [u8; 4] {
        self.0.to_be_bytes()
    }
}

/// A decoded value of a property tree.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// Zero-length value (`(empty value)`).
    Empty,
    /// 1-byte boolean (non-zero = true).
    Bool(bool),
    /// 1-byte small enum.
    U8(u8),
    /// `u8[3]`: three flags (`Translation`/`Rotation` axis flags).
    U8x3([u8; 3]),
    /// Signed 32-bit integer.
    Int(i32),
    /// Unsigned 32-bit integer.
    UInt(u32),
    /// 32-bit float.
    Float(f32),
    /// A 4-byte value whose type the notes cannot tell (always zero in the data, so `i32`
    /// and `f32` look the same). Read it with [`Value::as_f32`] or [`Value::as_i32`].
    Word(u32),
    /// Colour.
    Rgba(Rgba),
    /// Object id link (resolves to a node or material, usually in the same file).
    Id(ObjectId),
    /// Vector of floats (`f32[2]`, `f32[3]`, or float tuples with always-zero components).
    Floats(Vec<f32>),
    /// Mixed fixed-size tuple (`u32 f32`, `f32 rgba`, `i32 i32`, ...).
    Tuple(Vec<Value>),
    /// String (NUL-terminated or a fixed `char[N]` buffer up to its first NUL), cp1252.
    Str(String),
    /// Named properties, in file order.
    Struct(Vec<Property>),
    /// Unnamed elements.
    Array(Vec<Value>),
    /// Bytes the schema does not cover (unknown class or mismatch, see the diagnostics).
    Raw(Vec<u8>),
}

/// A named value.
#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    /// Property name.
    pub name: String,
    /// Its value.
    pub value: Value,
}

/// A decoded property-tree body.
#[derive(Debug, Clone, PartialEq)]
pub struct PropertyTree {
    /// Class name from the body header (equals the type-10 class name, see diagnostics).
    pub class: String,
    /// Top-level properties, in file order.
    pub properties: Vec<Property>,
    /// Schema deviations; empty for a strict parse.
    pub diagnostics: Vec<Diagnostic>,
}

/// A deviation from the schema found while decoding; the affected value was decoded
/// heuristically (or kept [`Value::Raw`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Property path (`BitmapParticles[2].Color[0]`), empty for the body itself.
    pub path: String,
    /// Offset of the value within the type-6 body (after the 16 common bytes).
    pub offset: usize,
    /// What did not match.
    pub kind: DiagnosticKind,
}

/// Kinds of [`Diagnostic`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiagnosticKind {
    /// The class has no schema in the notes; the whole tree is heuristic.
    UnknownClass,
    /// The body's class header differs from the type-10 class name.
    ClassMismatch {
        /// Class name in the body header.
        header: String,
    },
    /// A length of the body header does not match the bytes present: the total `L0` (offset
    /// 0, bounded by the chunk) or the inner length `L1` (offset 4).
    BadFraming {
        /// The length as stored.
        declared: usize,
        /// Bytes after it.
        actual: usize,
    },
    /// A property name the schema does not list.
    UnknownProperty,
    /// A leaf of a size other than the declared one.
    SizeMismatch {
        /// Declared size (`None` for a string).
        expected: Option<usize>,
        /// Actual size.
        found: usize,
    },
    /// A string leaf without its terminating NUL, or with bytes after it.
    BadString,
    /// A struct value that does not split into named items.
    NotAStruct,
    /// An array value that does not split into items.
    NotAnArray,
    /// The controller has more data records than the class uses; only the first is decoded.
    ExtraRecords(usize),
}

impl Value {
    /// The float value (also of an untyped always-zero [`Value::Word`]).
    pub fn as_f32(&self) -> Option<f32> {
        match *self {
            Value::Float(f) => Some(f),
            Value::Word(w) => Some(f32::from_bits(w)),
            _ => None,
        }
    }

    /// A number of any numeric kind (float, signed or unsigned integer, untyped word) as
    /// `f64`, if finite. The one way to read a number whose type the data may vary; prefer
    /// this over [`Value::as_f32`] alone, which drops integers.
    pub fn as_number(&self) -> Option<f64> {
        let x = match *self {
            Value::Float(f) => f64::from(f),
            Value::Word(w) => f64::from(f32::from_bits(w)),
            Value::Int(i) => f64::from(i),
            Value::UInt(u) => f64::from(u),
            _ => return None,
        };
        x.is_finite().then_some(x)
    }

    /// The integer value (also of a [`Value::Word`]).
    pub fn as_i32(&self) -> Option<i32> {
        match *self {
            Value::Int(i) => Some(i),
            Value::Word(w) | Value::UInt(w) => Some(w as i32),
            _ => None,
        }
    }

    /// The unsigned integer value.
    pub fn as_u32(&self) -> Option<u32> {
        match *self {
            Value::UInt(u) | Value::Word(u) => Some(u),
            _ => None,
        }
    }

    /// The boolean value.
    pub fn as_bool(&self) -> Option<bool> {
        match *self {
            Value::Bool(b) => Some(b),
            _ => None,
        }
    }

    /// The `u8` value.
    pub fn as_u8(&self) -> Option<u8> {
        match *self {
            Value::U8(b) => Some(b),
            _ => None,
        }
    }

    /// The string value.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            Value::Empty => Some(""),
            _ => None,
        }
    }

    /// The linked object id.
    pub fn as_id(&self) -> Option<ObjectId> {
        match *self {
            Value::Id(id) => Some(id),
            _ => None,
        }
    }

    /// The colour.
    pub fn as_rgba(&self) -> Option<Rgba> {
        match *self {
            Value::Rgba(c) => Some(c),
            _ => None,
        }
    }

    /// The float components of a vector or of a tuple of floats.
    pub fn as_floats(&self) -> Option<Vec<f32>> {
        match self {
            Value::Floats(v) => Some(v.clone()),
            Value::Tuple(v) => v.iter().map(Value::as_f32).collect(),
            _ => None,
        }
    }

    /// A two-component float vector.
    pub fn as_vec2(&self) -> Option<[f32; 2]> {
        self.as_floats()?.try_into().ok()
    }

    /// A three-component float vector.
    pub fn as_vec3(&self) -> Option<[f32; 3]> {
        self.as_floats()?.try_into().ok()
    }

    /// The elements of an array (an empty value counts as an empty array).
    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(v) => Some(v),
            Value::Empty => Some(&[]),
            _ => None,
        }
    }

    /// The properties of a struct.
    pub fn as_struct(&self) -> Option<&[Property]> {
        match self {
            Value::Struct(p) => Some(p),
            Value::Empty => Some(&[]),
            _ => None,
        }
    }

    /// The strings of a list of strings, including empty elements (the unit classes put a
    /// one-byte empty element in some lists, `notes/formats/controllers/README.md`).
    pub fn as_strings(&self) -> Option<impl Iterator<Item = &str>> {
        let elems = self.as_array()?;
        elems
            .iter()
            .all(|e| e.as_str().is_some())
            .then(|| elems.iter().filter_map(Value::as_str))
    }

    /// The property `name` of a struct value.
    pub fn get(&self, name: &str) -> Option<&Value> {
        find(self.as_struct()?, name)
    }

    /// A value by dotted path below this struct (`"Angles.Min"`, `"Wind.WavesProperties"`).
    pub fn path(&self, path: &str) -> Option<&Value> {
        path.split('.').try_fold(self, |v, name| v.get(name))
    }
}

impl PropertyTree {
    /// True if every property and leaf matched the schema.
    pub fn is_strict(&self) -> bool {
        self.diagnostics.is_empty()
    }

    /// A top-level property, or one below it by dotted path (`"Angles.Min"`).
    pub fn get(&self, path: &str) -> Option<&Value> {
        let (first, rest) = match path.split_once('.') {
            Some((f, r)) => (f, Some(r)),
            None => (path, None),
        };
        let v = find(&self.properties, first)?;
        match rest {
            Some(rest) => v.path(rest),
            None => Some(v),
        }
    }

    /// A finite number (float or integer) at a dotted path ([`Value::as_number`]).
    pub fn number(&self, path: &str) -> Option<f64> {
        self.get(path).and_then(Value::as_number)
    }
}

fn find<'a>(props: &'a [Property], name: &str) -> Option<&'a Value> {
    props.iter().find(|p| p.name == name).map(|p| &p.value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accessors() {
        let tree = PropertyTree {
            class: "C".into(),
            properties: vec![
                Property {
                    name: "Angles".into(),
                    value: Value::Struct(vec![Property {
                        name: "Min".into(),
                        value: Value::Float(-1.5),
                    }]),
                },
                Property {
                    name: "Zero".into(),
                    value: Value::Word(0),
                },
                Property {
                    name: "V".into(),
                    value: Value::Tuple(vec![Value::Word(0), Value::Float(2.0), Value::Word(0)]),
                },
                Property {
                    name: "L".into(),
                    value: Value::Array(vec![Value::Str("a".into()), Value::Str(String::new())]),
                },
            ],
            diagnostics: Vec::new(),
        };
        assert!(tree.is_strict());
        assert_eq!(tree.get("Angles.Min").and_then(Value::as_f32), Some(-1.5));
        assert_eq!(tree.get("Angles.Max"), None);
        assert_eq!(tree.get("Zero").and_then(Value::as_f32), Some(0.0));
        assert_eq!(tree.get("Zero").and_then(Value::as_i32), Some(0));
        assert_eq!(tree.number("Angles.Min"), Some(-1.5));
        assert_eq!(tree.number("Zero"), Some(0.0));
        assert_eq!(Value::Int(-3).as_number(), Some(-3.0));
        assert_eq!(Value::UInt(7).as_number(), Some(7.0));
        assert_eq!(Value::Float(f32::NAN).as_number(), None);
        assert_eq!(Value::Str("1".into()).as_number(), None);
        assert_eq!(
            tree.get("V").and_then(Value::as_vec3),
            Some([0.0, 2.0, 0.0])
        );
        let l: Vec<&str> = tree.get("L").unwrap().as_strings().unwrap().collect();
        assert_eq!(l, ["a", ""]);
        assert_eq!(Rgba(0x1122_3344).components(), [0x11, 0x22, 0x33, 0x44]);
    }
}
