//! Saved state as JSON values (ADR 0021; `documentation/saves.md`, "Saving a subsystem's
//! state").
//!
//! State types derive `serde::Serialize` and `serde::Deserialize`; [`to_value`] turns one
//! into a [`serde_json::Value`] and [`load_into`] reads a value back *into* an existing
//! one, in place: a record's fields marked `#[serde(skip)]` (what the data or the rebuild
//! sets: parameters, shared tables, caches) keep what the rebuilt state gave them, a list
//! keeps its first items and loads them in place (cut to the saved length, new items made
//! fresh). That is serde's `deserialize_in_place`, which the derive generates with
//! `serde_derive`'s `deserialize_in_place` feature (enabled by this crate); an `Option`, a
//! map, a `Box` and an enum are replaced whole. [`from_value`] makes a fresh value.
//!
//! - Numbers round-trip exactly: `f64` is written in its shortest exact form and read with
//!   `serde_json`'s `float_roundtrip`; an `f32` in its own shortest form; infinities and NaN,
//!   which JSON lacks, as the strings `"inf"`, `"-inf"` and `"NaN"`.
//! - Objects are written with their keys sorted (`serde_json`'s map without
//!   `preserve_order`), so a `HashMap` writes the same text every time and two saves of one
//!   state are byte-identical. Map keys of any type are written as strings (numbers as
//!   written, pairs and records as their JSON text).
//! - A key nobody reads is ignored; a record's missing key takes its default (records
//!   carry `#[serde(default)]`); a value of the wrong type is an error that names its path.

mod de;
mod ser;

use serde::Serialize;
use serde::de::{Deserialize, DeserializeOwned};
use serde_json::Value;

/// The text of positive infinity.
pub const INF: &str = "inf";
/// The text of negative infinity.
pub const NEG_INF: &str = "-inf";
/// The text of NaN.
pub const NAN: &str = "NaN";

/// A value that does not fit its type, with the path to it (`rows[3].helm.rudder`).
#[derive(Debug, Clone, PartialEq)]
pub struct JsonError {
    /// The path from the value read (empty: the value itself).
    pub path: String,
    /// What is wrong.
    pub message: String,
}

impl JsonError {
    fn prefix(mut self, seg: String) -> JsonError {
        if self.path.is_empty() || self.path.starts_with('[') {
            self.path = seg + &self.path;
        } else {
            self.path = seg + "." + &self.path;
        }
        self
    }

    /// The error one level up, under the record field or map key `key`.
    pub fn at_key(self, key: &str) -> JsonError {
        self.prefix(key.to_string())
    }

    /// The error one level up, under list item `i`.
    pub fn at_index(self, i: usize) -> JsonError {
        self.prefix(format!("[{i}]"))
    }
}

impl std::fmt::Display for JsonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.path.is_empty() {
            f.write_str(&self.message)
        } else {
            write!(f, "{}: {}", self.path, self.message)
        }
    }
}

impl std::error::Error for JsonError {}

impl serde::ser::Error for JsonError {
    fn custom<T: std::fmt::Display>(msg: T) -> Self {
        JsonError {
            path: String::new(),
            message: msg.to_string(),
        }
    }
}

impl serde::de::Error for JsonError {
    fn custom<T: std::fmt::Display>(msg: T) -> Self {
        JsonError {
            path: String::new(),
            message: msg.to_string(),
        }
    }
}

/// `value` as JSON (module docs). Plain data never fails; a `Serialize` that reports an
/// error of its own (none of the saved types) is logged and written as `null`.
pub fn to_value<T: Serialize + ?Sized>(value: &T) -> Value {
    value.serialize(ser::ValueSer).unwrap_or_else(|e| {
        tracing::error!("save: a value could not be written: {e}");
        Value::Null
    })
}

/// A fresh `T` read from `value`.
pub fn from_value<T: DeserializeOwned>(value: &Value) -> Result<T, JsonError> {
    T::deserialize(de::ValueDe(value))
}

/// Reads `value` into `place`, in place (module docs).
pub fn load_into<'de, T: Deserialize<'de>>(
    place: &mut T,
    value: &'de Value,
) -> Result<(), JsonError> {
    T::deserialize_in_place(de::ValueDe(value), place)
}

/// Reads a saved optional value into `slot`, in place: `null` empties it; a value loads
/// into the value there, or into `make()` when the slot is empty.
pub fn load_option_into<'de, T: Deserialize<'de>>(
    slot: &mut Option<T>,
    saved: &'de Value,
    make: impl FnOnce() -> T,
) -> Result<(), JsonError> {
    if saved.is_null() {
        *slot = None;
        return Ok(());
    }
    load_into(slot.get_or_insert_with(make), saved)
}

/// Reads saved rows of optional values into the rebuilt rows, in place (a table of one row
/// per unit whose rows the rebuild made): the lengths must match; a saved `null` empties a
/// row; a saved value loads into the rebuilt one, or into `make()` when the rebuild left the
/// row empty (`None`: an error, the save does not fit the scenario).
pub fn load_option_rows<'de, T: Deserialize<'de>>(
    rows: &mut [Option<T>],
    saved: &'de [Value],
    make: Option<fn() -> T>,
) -> Result<(), JsonError> {
    check_len(saved.len(), rows.len())?;
    for (i, (row, v)) in rows.iter_mut().zip(saved).enumerate() {
        if v.is_null() {
            *row = None;
        } else if let Some(r) = row {
            load_into(r, v).map_err(|e| e.at_index(i))?;
        } else if let Some(make) = make {
            load_into(row.insert(make()), v).map_err(|e| e.at_index(i))?;
        } else {
            return Err(serde::de::Error::custom(format!(
                "[{i}]: a row saved for a unit the scenario gave none"
            )));
        }
    }
    Ok(())
}

/// An error unless a saved table has the rebuilt table's length.
pub fn check_len(saved: usize, rebuilt: usize) -> Result<(), JsonError> {
    if saved == rebuilt {
        Ok(())
    } else {
        Err(serde::de::Error::custom(format!(
            "{saved} rows saved, the scenario has {rebuilt}"
        )))
    }
}

/// `value` as text: pretty (two spaces), keys sorted, LF line ends, a final line break.
pub fn to_text(value: &Value) -> String {
    let mut text = serde_json::to_string_pretty(value).unwrap_or_else(|e| {
        tracing::error!("save: the document could not be written: {e}");
        String::new()
    });
    text.push('\n');
    text
}

/// A state type saved through a mirror type (`Saved`) where a derive cannot say what is
/// saved: a check against the rebuilt state, a model rebuilt from its parameters, a value
/// of another crate. [`mirror_serde!`](crate::mirror_serde) implements `Serialize` and
/// `Deserialize` through it; loading in place hands the saved mirror to
/// [`load_saved`](Mirror::load_saved), which writes it into the rebuilt value.
pub trait Mirror: Sized {
    /// What is written.
    type Saved: Serialize + DeserializeOwned;
    /// The mirror of the current state.
    fn to_saved(&self) -> Self::Saved;
    /// Writes a loaded mirror into the state (in place); an error message when it does
    /// not fit.
    fn load_saved(&mut self, saved: Self::Saved) -> Result<(), String>;
    /// The value a fresh load starts from.
    fn blank() -> Self;
}

/// Implements `serde::Serialize` and `serde::Deserialize` (in place included) for types
/// that implement [`Mirror`].
#[macro_export]
macro_rules! mirror_serde {
    ($($t:ty),* $(,)?) => {$(
        impl $crate::serde::Serialize for $t {
            fn serialize<S: $crate::serde::Serializer>(&self, s: S) -> ::std::result::Result<S::Ok, S::Error> {
                $crate::serde::Serialize::serialize(&$crate::json::Mirror::to_saved(self), s)
            }
        }
        impl<'de> $crate::serde::Deserialize<'de> for $t {
            fn deserialize<D: $crate::serde::Deserializer<'de>>(d: D) -> ::std::result::Result<Self, D::Error> {
                let mut v = <$t as $crate::json::Mirror>::blank();
                <Self as $crate::serde::Deserialize<'de>>::deserialize_in_place(d, &mut v)?;
                Ok(v)
            }
            fn deserialize_in_place<D: $crate::serde::Deserializer<'de>>(
                d: D,
                place: &mut Self,
            ) -> ::std::result::Result<(), D::Error> {
                let saved = <<$t as $crate::json::Mirror>::Saved as $crate::serde::Deserialize>::deserialize(d)?;
                $crate::json::Mirror::load_saved(place, saved)
                    .map_err(<D::Error as $crate::serde::de::Error>::custom)
            }
        }
    )*};
}

#[cfg(test)]
mod tests;
