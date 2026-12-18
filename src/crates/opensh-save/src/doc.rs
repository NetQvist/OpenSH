//! The document of a save: one JSON object whose members are the kind's sections (the
//! header's members are kept apart, `crate::header`). Upgrade steps edit it; the kinds write
//! their sections with [`SaveDoc::put`] and read them with errors that name the section.

use serde::Serialize;
use serde::de::{Deserialize, DeserializeOwned};
use serde_json::{Map, Value};

use crate::SaveError;
use crate::json;

/// A save's sections by name (written in name order).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SaveDoc {
    sections: Map<String, Value>,
}

impl SaveDoc {
    /// An empty document.
    pub fn new() -> SaveDoc {
        SaveDoc::default()
    }

    /// A document of these sections.
    pub fn from_map(sections: Map<String, Value>) -> SaveDoc {
        SaveDoc { sections }
    }

    /// The sections.
    pub fn into_map(self) -> Map<String, Value> {
        self.sections
    }

    /// Parses a document's text (a JSON object; [`SaveError::Truncated`] when cut off,
    /// [`SaveError::Syntax`] when not JSON or not an object).
    pub fn parse(text: &str) -> Result<SaveDoc, SaveError> {
        match parse_value(text)? {
            Value::Object(sections) => Ok(SaveDoc { sections }),
            _ => Err(SaveError::Syntax("the save is not a JSON object".into())),
        }
    }

    /// The document as text ([`json::to_text`]).
    pub fn to_text(&self) -> String {
        json::to_text(&Value::Object(self.sections.clone()))
    }

    /// The sections in name order.
    pub fn sections(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.sections.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// The section `name`.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.sections.get(name)
    }

    /// The section `name`, to edit (upgrade steps).
    pub fn get_mut(&mut self, name: &str) -> Option<&mut Value> {
        self.sections.get_mut(name)
    }

    /// A required section: [`SaveError::Missing`] (key `""`) when absent.
    pub fn require(&self, name: &str) -> Result<&Value, SaveError> {
        self.get(name).ok_or_else(|| SaveError::Missing {
            section: name.to_string(),
            key: String::new(),
        })
    }

    /// Writes `value` as section `name` (replacing one of that name).
    pub fn put<T: Serialize + ?Sized>(&mut self, name: &str, value: &T) {
        self.put_value(name, json::to_value(value));
    }

    /// Sets section `name` to `value` (replacing one of that name).
    pub fn put_value(&mut self, name: &str, value: Value) {
        self.sections.insert(name.to_string(), value);
    }

    /// Removes section `name`; it, if it was there.
    pub fn remove(&mut self, name: &str) -> Option<Value> {
        self.sections.remove(name)
    }

    /// A fresh `T` from the required section `name`.
    pub fn read<T: DeserializeOwned>(&self, name: &str) -> Result<T, SaveError> {
        json::from_value(self.require(name)?).map_err(|e| SaveError::field(name, e))
    }

    /// Reads the required section `name` into `place`, in place ([`json::load_into`]).
    pub fn read_into<'de, T: Deserialize<'de>>(
        &'de self,
        name: &str,
        place: &mut T,
    ) -> Result<(), SaveError> {
        json::load_into(place, self.require(name)?).map_err(|e| SaveError::field(name, e))
    }
}

/// A required member `key` of the object `value` (in section `section`, for the error).
pub fn member<'a>(value: &'a Value, section: &str, key: &str) -> Result<&'a Value, SaveError> {
    value.get(key).ok_or_else(|| SaveError::Missing {
        section: section.to_string(),
        key: key.to_string(),
    })
}

/// Reads member `key` of the object `value` into `place`, in place (`section` names the
/// object in errors).
pub fn read_member_into<'de, T: Deserialize<'de>>(
    value: &'de Value,
    section: &str,
    key: &str,
    place: &mut T,
) -> Result<(), SaveError> {
    json::load_into(place, member(value, section, key)?)
        .map_err(|e| SaveError::field(section, e.at_key(key)))
}

/// A fresh `T` from member `key` of the object `value`.
pub fn read_member<T: DeserializeOwned>(
    value: &Value,
    section: &str,
    key: &str,
) -> Result<T, SaveError> {
    json::from_value(member(value, section, key)?)
        .map_err(|e| SaveError::field(section, e.at_key(key)))
}

/// Parses JSON text into a value ([`SaveError::Truncated`] when it ends early).
pub fn parse_value(text: &str) -> Result<Value, SaveError> {
    serde_json::from_str(text).map_err(|e| {
        if e.is_eof() {
            SaveError::Truncated
        } else {
            SaveError::Syntax(e.to_string())
        }
    })
}
