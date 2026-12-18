//! A [`serde::Serializer`] into a [`serde_json::Value`] for saves (`super`, module docs):
//! like `serde_json::to_value`, but a non-finite number becomes the string `"inf"`, `"-inf"`
//! or `"NaN"` (JSON has none), an `f32` keeps its own shortest form, and a map key of any
//! type becomes a string (numbers and names as they are, anything else as its compact JSON
//! text), so maps keyed by ids, pairs or records save without help.

use serde::ser::{self, Serialize};
use serde_json::{Map, Number, Value};

use super::JsonError;

/// The value of a non-finite number, else `None`.
pub(crate) fn non_finite(v: f64) -> Option<&'static str> {
    if v.is_nan() {
        Some(super::NAN)
    } else if v == f64::INFINITY {
        Some(super::INF)
    } else if v == f64::NEG_INFINITY {
        Some(super::NEG_INF)
    } else {
        None
    }
}

fn float(v: f64) -> Value {
    match non_finite(v) {
        Some(s) => Value::String(s.to_string()),
        None => Number::from_f64(v).map_or(Value::Null, Value::Number),
    }
}

/// The serializer (unit struct: each value builds its own tree).
#[derive(Debug, Clone, Copy)]
pub(crate) struct ValueSer;

impl ser::Serializer for ValueSer {
    type Ok = Value;
    type Error = JsonError;
    type SerializeSeq = SeqSer;
    type SerializeTuple = SeqSer;
    type SerializeTupleStruct = SeqSer;
    type SerializeTupleVariant = VariantSer<SeqSer>;
    type SerializeMap = MapSer;
    type SerializeStruct = StructSer;
    type SerializeStructVariant = VariantSer<StructSer>;

    fn serialize_bool(self, v: bool) -> Result<Value, JsonError> {
        Ok(Value::Bool(v))
    }
    fn serialize_i8(self, v: i8) -> Result<Value, JsonError> {
        Ok(Value::from(v))
    }
    fn serialize_i16(self, v: i16) -> Result<Value, JsonError> {
        Ok(Value::from(v))
    }
    fn serialize_i32(self, v: i32) -> Result<Value, JsonError> {
        Ok(Value::from(v))
    }
    fn serialize_i64(self, v: i64) -> Result<Value, JsonError> {
        Ok(Value::from(v))
    }
    fn serialize_u8(self, v: u8) -> Result<Value, JsonError> {
        Ok(Value::from(v))
    }
    fn serialize_u16(self, v: u16) -> Result<Value, JsonError> {
        Ok(Value::from(v))
    }
    fn serialize_u32(self, v: u32) -> Result<Value, JsonError> {
        Ok(Value::from(v))
    }
    fn serialize_u64(self, v: u64) -> Result<Value, JsonError> {
        Ok(Value::from(v))
    }
    fn serialize_f32(self, v: f32) -> Result<Value, JsonError> {
        if !v.is_finite() {
            return Ok(float(f64::from(v)));
        }
        // The `f32`'s shortest form, read as an `f64` (which reads back to the same `f32`):
        // `0.1`, not the widened `0.10000000149011612`.
        let short: f64 = v.to_string().parse().unwrap_or(f64::from(v));
        Ok(float(short))
    }
    fn serialize_f64(self, v: f64) -> Result<Value, JsonError> {
        Ok(float(v))
    }
    fn serialize_char(self, v: char) -> Result<Value, JsonError> {
        Ok(Value::String(v.to_string()))
    }
    fn serialize_str(self, v: &str) -> Result<Value, JsonError> {
        Ok(Value::String(v.to_string()))
    }
    fn serialize_bytes(self, v: &[u8]) -> Result<Value, JsonError> {
        Ok(Value::Array(v.iter().map(|&b| Value::from(b)).collect()))
    }
    fn serialize_none(self) -> Result<Value, JsonError> {
        Ok(Value::Null)
    }
    fn serialize_some<T: ?Sized + Serialize>(self, v: &T) -> Result<Value, JsonError> {
        v.serialize(self)
    }
    fn serialize_unit(self) -> Result<Value, JsonError> {
        Ok(Value::Null)
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<Value, JsonError> {
        Ok(Value::Null)
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
    ) -> Result<Value, JsonError> {
        Ok(Value::String(variant.to_string()))
    }
    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        v: &T,
    ) -> Result<Value, JsonError> {
        v.serialize(self)
    }
    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        v: &T,
    ) -> Result<Value, JsonError> {
        let mut m = Map::new();
        m.insert(variant.to_string(), v.serialize(self)?);
        Ok(Value::Object(m))
    }
    fn serialize_seq(self, len: Option<usize>) -> Result<SeqSer, JsonError> {
        Ok(SeqSer(Vec::with_capacity(len.unwrap_or(0))))
    }
    fn serialize_tuple(self, len: usize) -> Result<SeqSer, JsonError> {
        self.serialize_seq(Some(len))
    }
    fn serialize_tuple_struct(self, _: &'static str, len: usize) -> Result<SeqSer, JsonError> {
        self.serialize_seq(Some(len))
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<VariantSer<SeqSer>, JsonError> {
        Ok(VariantSer {
            name: variant,
            inner: SeqSer(Vec::with_capacity(len)),
        })
    }
    fn serialize_map(self, _: Option<usize>) -> Result<MapSer, JsonError> {
        Ok(MapSer {
            map: Map::new(),
            key: None,
        })
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<StructSer, JsonError> {
        Ok(StructSer(Map::new()))
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        _: usize,
    ) -> Result<VariantSer<StructSer>, JsonError> {
        Ok(VariantSer {
            name: variant,
            inner: StructSer(Map::new()),
        })
    }
}

/// A list's items.
#[derive(Debug)]
pub(crate) struct SeqSer(Vec<Value>);

impl ser::SerializeSeq for SeqSer {
    type Ok = Value;
    type Error = JsonError;
    fn serialize_element<T: ?Sized + Serialize>(&mut self, v: &T) -> Result<(), JsonError> {
        self.0.push(v.serialize(ValueSer)?);
        Ok(())
    }
    fn end(self) -> Result<Value, JsonError> {
        Ok(Value::Array(self.0))
    }
}

impl ser::SerializeTuple for SeqSer {
    type Ok = Value;
    type Error = JsonError;
    fn serialize_element<T: ?Sized + Serialize>(&mut self, v: &T) -> Result<(), JsonError> {
        ser::SerializeSeq::serialize_element(self, v)
    }
    fn end(self) -> Result<Value, JsonError> {
        ser::SerializeSeq::end(self)
    }
}

impl ser::SerializeTupleStruct for SeqSer {
    type Ok = Value;
    type Error = JsonError;
    fn serialize_field<T: ?Sized + Serialize>(&mut self, v: &T) -> Result<(), JsonError> {
        ser::SerializeSeq::serialize_element(self, v)
    }
    fn end(self) -> Result<Value, JsonError> {
        ser::SerializeSeq::end(self)
    }
}

/// A record's fields.
#[derive(Debug)]
pub(crate) struct StructSer(Map<String, Value>);

impl ser::SerializeStruct for StructSer {
    type Ok = Value;
    type Error = JsonError;
    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        key: &'static str,
        v: &T,
    ) -> Result<(), JsonError> {
        self.0.insert(key.to_string(), v.serialize(ValueSer)?);
        Ok(())
    }
    fn end(self) -> Result<Value, JsonError> {
        Ok(Value::Object(self.0))
    }
}

/// A variant with data: `{"<variant>": <data>}`.
#[derive(Debug)]
pub(crate) struct VariantSer<T> {
    name: &'static str,
    inner: T,
}

impl<T> VariantSer<T> {
    fn wrap(name: &str, v: Value) -> Value {
        let mut m = Map::new();
        m.insert(name.to_string(), v);
        Value::Object(m)
    }
}

impl ser::SerializeTupleVariant for VariantSer<SeqSer> {
    type Ok = Value;
    type Error = JsonError;
    fn serialize_field<T: ?Sized + Serialize>(&mut self, v: &T) -> Result<(), JsonError> {
        ser::SerializeSeq::serialize_element(&mut self.inner, v)
    }
    fn end(self) -> Result<Value, JsonError> {
        Ok(Self::wrap(self.name, Value::Array(self.inner.0)))
    }
}

impl ser::SerializeStructVariant for VariantSer<StructSer> {
    type Ok = Value;
    type Error = JsonError;
    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        key: &'static str,
        v: &T,
    ) -> Result<(), JsonError> {
        ser::SerializeStruct::serialize_field(&mut self.inner, key, v)
    }
    fn end(self) -> Result<Value, JsonError> {
        Ok(Self::wrap(self.name, Value::Object(self.inner.0)))
    }
}

/// A map's entries, keys made strings ([`key_text`]).
#[derive(Debug)]
pub(crate) struct MapSer {
    map: Map<String, Value>,
    key: Option<String>,
}

/// The text of a map key: a string or a name as it is, a number or a flag as written, a
/// key of another shape (a pair, a record) as its compact JSON text.
fn key_text(v: Value) -> String {
    match v {
        Value::String(s) => s,
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        other => other.to_string(),
    }
}

impl ser::SerializeMap for MapSer {
    type Ok = Value;
    type Error = JsonError;
    fn serialize_key<T: ?Sized + Serialize>(&mut self, key: &T) -> Result<(), JsonError> {
        self.key = Some(key_text(key.serialize(ValueSer)?));
        Ok(())
    }
    fn serialize_value<T: ?Sized + Serialize>(&mut self, v: &T) -> Result<(), JsonError> {
        let key = self
            .key
            .take()
            .ok_or_else(|| <JsonError as ser::Error>::custom("map value without a key"))?;
        self.map.insert(key, v.serialize(ValueSer)?);
        Ok(())
    }
    fn end(self) -> Result<Value, JsonError> {
        Ok(Value::Object(self.map))
    }
}
