//! A [`serde::Deserializer`] over a borrowed [`serde_json::Value`] for saves (`super`, module
//! docs): reads what [`super::ser`] writes (the strings `"inf"`, `"-inf"`, `"NaN"` as numbers,
//! map keys of any type from their text), forwards in-place loading
//! (`Deserialize::deserialize_in_place`) to every record and list below, and names the path
//! of a value that does not fit (`rows[3].helm.rudder: invalid type ...`).

use serde::de::{self, DeserializeSeed, IntoDeserializer, Visitor};
use serde_json::{Map, Number, Value};

use super::{INF, JsonError, NAN, NEG_INF};

/// The deserializer of one value.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ValueDe<'de>(pub(crate) &'de Value);

fn unexpected(v: &Value) -> de::Unexpected<'_> {
    match v {
        Value::Null => de::Unexpected::Unit,
        Value::Bool(b) => de::Unexpected::Bool(*b),
        Value::Number(n) => match n.as_f64() {
            Some(f) => de::Unexpected::Float(f),
            None => de::Unexpected::Other("number"),
        },
        Value::String(s) => de::Unexpected::Str(s),
        Value::Array(_) => de::Unexpected::Seq,
        Value::Object(_) => de::Unexpected::Map,
    }
}

/// A non-finite number written as a string.
fn special(s: &str) -> Option<f64> {
    match s {
        INF => Some(f64::INFINITY),
        NEG_INF => Some(f64::NEG_INFINITY),
        NAN => Some(f64::NAN),
        _ => None,
    }
}

fn visit_number<'de, V: Visitor<'de>>(n: &Number, visitor: V) -> Result<V::Value, JsonError> {
    if let Some(u) = n.as_u64() {
        visitor.visit_u64(u)
    } else if let Some(i) = n.as_i64() {
        visitor.visit_i64(i)
    } else {
        visitor.visit_f64(n.as_f64().unwrap_or(f64::NAN))
    }
}

impl<'de> ValueDe<'de> {
    fn float<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, JsonError> {
        match self.0 {
            Value::String(s) => match special(s) {
                Some(f) => visitor.visit_f64(f),
                None => Err(de::Error::invalid_type(unexpected(self.0), &visitor)),
            },
            Value::Number(n) => match n.as_f64() {
                Some(f) => visitor.visit_f64(f),
                None => visit_number(n, visitor),
            },
            _ => Err(de::Error::invalid_type(unexpected(self.0), &visitor)),
        }
    }
}

impl<'de> de::Deserializer<'de> for ValueDe<'de> {
    type Error = JsonError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, JsonError> {
        match self.0 {
            Value::Null => visitor.visit_unit(),
            Value::Bool(b) => visitor.visit_bool(*b),
            Value::Number(n) => visit_number(n, visitor),
            Value::String(s) => visitor.visit_borrowed_str(s),
            Value::Array(items) => visitor.visit_seq(SeqDe {
                items: items.iter(),
                at: 0,
            }),
            Value::Object(map) => visitor.visit_map(MapDe::new(map)),
        }
    }

    fn deserialize_f32<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, JsonError> {
        self.float(visitor)
    }

    fn deserialize_f64<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, JsonError> {
        self.float(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, JsonError> {
        match self.0 {
            Value::Null => visitor.visit_none(),
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, JsonError> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, JsonError> {
        match self.0 {
            Value::String(s) => visitor.visit_enum(s.as_str().into_deserializer()),
            Value::Object(m) if m.len() == 1 => {
                let Some((k, v)) = m.iter().next() else {
                    return Err(de::Error::custom("an empty variant"));
                };
                visitor
                    .visit_enum(EnumDe { name: k, value: v })
                    .map_err(|e| e.at_key(k))
            }
            other => Err(de::Error::invalid_type(unexpected(other), &"a variant")),
        }
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, JsonError> {
        visitor.visit_unit()
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 char str string bytes byte_buf unit
        unit_struct seq tuple tuple_struct map struct identifier
    }
}

/// A list's items.
struct SeqDe<'de> {
    items: std::slice::Iter<'de, Value>,
    at: usize,
}

impl<'de> de::SeqAccess<'de> for SeqDe<'de> {
    type Error = JsonError;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, JsonError> {
        let Some(v) = self.items.next() else {
            return Ok(None);
        };
        let at = self.at;
        self.at += 1;
        seed.deserialize(ValueDe(v))
            .map(Some)
            .map_err(|e| e.at_index(at))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.items.len())
    }
}

/// A map's or a record's entries.
struct MapDe<'de> {
    entries: serde_json::map::Iter<'de>,
    value: Option<(&'de str, &'de Value)>,
    len: usize,
}

impl<'de> MapDe<'de> {
    fn new(map: &'de Map<String, Value>) -> MapDe<'de> {
        MapDe {
            entries: map.iter(),
            value: None,
            len: map.len(),
        }
    }
}

impl<'de> de::MapAccess<'de> for MapDe<'de> {
    type Error = JsonError;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, JsonError> {
        let Some((k, v)) = self.entries.next() else {
            return Ok(None);
        };
        self.len -= 1;
        self.value = Some((k, v));
        seed.deserialize(KeyDe(k))
            .map(Some)
            .map_err(|e| e.at_key(k))
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, JsonError> {
        let (k, v) = self
            .value
            .take()
            .ok_or_else(|| <JsonError as de::Error>::custom("value without a key"))?;
        seed.deserialize(ValueDe(v)).map_err(|e| e.at_key(k))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.len)
    }
}

/// A variant with data (`{"<variant>": <data>}`).
struct EnumDe<'de> {
    name: &'de str,
    value: &'de Value,
}

impl<'de> de::EnumAccess<'de> for EnumDe<'de> {
    type Error = JsonError;
    type Variant = ValueDe<'de>;

    fn variant_seed<V: DeserializeSeed<'de>>(
        self,
        seed: V,
    ) -> Result<(V::Value, ValueDe<'de>), JsonError> {
        let v = seed.deserialize(KeyDe(self.name))?;
        Ok((v, ValueDe(self.value)))
    }
}

impl<'de> de::VariantAccess<'de> for ValueDe<'de> {
    type Error = JsonError;

    fn unit_variant(self) -> Result<(), JsonError> {
        match self.0 {
            Value::Null => Ok(()),
            other => Err(de::Error::invalid_type(
                unexpected(other),
                &"a unit variant",
            )),
        }
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, JsonError> {
        seed.deserialize(self)
    }

    fn tuple_variant<V: Visitor<'de>>(self, _: usize, visitor: V) -> Result<V::Value, JsonError> {
        de::Deserializer::deserialize_seq(self, visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, JsonError> {
        de::Deserializer::deserialize_map(self, visitor)
    }
}

/// A map key: its text, read as the key's type (numbers parsed, other shapes from their
/// JSON text, `super::ser`'s `key_text`).
struct KeyDe<'de>(&'de str);

impl<'de> KeyDe<'de> {
    fn parse<T: std::str::FromStr, V: Visitor<'de>>(&self, visitor: &V) -> Result<T, JsonError> {
        self.0
            .parse()
            .map_err(|_| de::Error::invalid_value(de::Unexpected::Str(self.0), visitor))
    }

    /// The key read as JSON text (a pair, a record).
    fn json<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, JsonError> {
        let v: Value = serde_json::from_str(self.0).map_err(de::Error::custom)?;
        // The visitor's value may not borrow from `v`, which lives only here: read the
        // owned tree through a visitor of owned values.
        de::Deserializer::deserialize_any(v, visitor).map_err(de::Error::custom)
    }
}

macro_rules! key_number {
    ($($method:ident $t:ty => $visit:ident),* $(,)?) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, JsonError> {
            let v: $t = self.parse(&visitor)?;
            visitor.$visit(v)
        }
    )*};
}

impl<'de> de::Deserializer<'de> for KeyDe<'de> {
    type Error = JsonError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, JsonError> {
        visitor.visit_borrowed_str(self.0)
    }

    key_number! {
        deserialize_i8 i8 => visit_i8,
        deserialize_i16 i16 => visit_i16,
        deserialize_i32 i32 => visit_i32,
        deserialize_i64 i64 => visit_i64,
        deserialize_u8 u8 => visit_u8,
        deserialize_u16 u16 => visit_u16,
        deserialize_u32 u32 => visit_u32,
        deserialize_u64 u64 => visit_u64,
        deserialize_bool bool => visit_bool,
        deserialize_char char => visit_char,
    }

    fn deserialize_f32<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, JsonError> {
        self.deserialize_f64(visitor)
    }

    fn deserialize_f64<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, JsonError> {
        match special(self.0) {
            Some(f) => visitor.visit_f64(f),
            None => {
                let v: f64 = self.parse(&visitor)?;
                visitor.visit_f64(v)
            }
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, JsonError> {
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, JsonError> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, JsonError> {
        if self.0.starts_with('{') {
            return self.json(visitor);
        }
        visitor.visit_enum(self.0.into_deserializer())
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, JsonError> {
        self.json(visitor)
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        _: usize,
        visitor: V,
    ) -> Result<V::Value, JsonError> {
        self.json(visitor)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: usize,
        visitor: V,
    ) -> Result<V::Value, JsonError> {
        self.json(visitor)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, JsonError> {
        self.json(visitor)
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, JsonError> {
        self.json(visitor)
    }

    serde::forward_to_deserialize_any! {
        i128 u128 str string bytes byte_buf unit unit_struct identifier ignored_any
    }
}
