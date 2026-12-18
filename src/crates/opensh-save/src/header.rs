//! The header every save starts with (ADR 0021 points 2 and 3): the top-level members
//! `format`, `kind`, `profile`, `layers`, `build` and `written` of the save's JSON object.

use std::fmt;

use serde_json::{Map, Value};

use crate::SaveError;

/// The build that writes saves (`OpenSH <version>`).
pub const BUILD: &str = concat!("OpenSH ", env!("CARGO_PKG_VERSION"));

/// The header's members (no section may have one of these names).
pub const HEADER_KEYS: [&str; 6] = ["format", "kind", "profile", "layers", "build", "written"];

/// What a save holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A career between patrols (`opensh_campaign::save`).
    Career,
    /// A running patrol or mission (`opensh::saves`, `opensh_sim::save`).
    Patrol,
    /// A recorded mission or patrol: its start and its orders (`opensh::replay`).
    Replay,
}

impl Kind {
    /// The name in the header.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Career => "career",
            Kind::Patrol => "patrol",
            Kind::Replay => "replay",
        }
    }

    /// The kind a header names (case-insensitive).
    pub fn parse(s: &str) -> Option<Kind> {
        [Kind::Career, Kind::Patrol, Kind::Replay]
            .into_iter()
            .find(|k| k.as_str().eq_ignore_ascii_case(s.trim()))
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The data a save was made with: the profile id (`stock`, `oae`, `gwx`, `unknown`; ADR
/// 0019) and the folder names of the layers above the base data root, bottom to top
/// (names only: a save never holds a path).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaveProfile {
    /// The profile id.
    pub id: String,
    /// The layers above the base, bottom to top.
    pub layers: Vec<String>,
}

impl SaveProfile {
    /// A profile without layers.
    pub fn new(id: &str) -> SaveProfile {
        SaveProfile {
            id: id.to_string(),
            layers: Vec::new(),
        }
    }

    /// The same data: the same id and the same layers in the same order (names compared
    /// case-insensitively, the data's file names being case-insensitive).
    pub fn matches(&self, other: &SaveProfile) -> bool {
        self.id.eq_ignore_ascii_case(&other.id)
            && self.layers.len() == other.layers.len()
            && self
                .layers
                .iter()
                .zip(&other.layers)
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
    }

    /// `the stock data` / `the oae data with layers a, b` (for messages).
    pub fn describe(&self) -> String {
        if self.layers.is_empty() {
            format!("the {} data", self.id)
        } else {
            format!(
                "the {} data with layers {}",
                self.id,
                self.layers.join(", ")
            )
        }
    }
}

/// The header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    /// `format`: the kind's format version.
    pub format: u32,
    /// `kind`.
    pub kind: Kind,
    /// `profile` and `layers`.
    pub profile: SaveProfile,
    /// `build`: the build that wrote the file (informational).
    pub build: String,
    /// `written`: UTC `YYYY-MM-DDTHH:MM:SSZ` (informational; empty when not known).
    pub written: String,
}

fn missing(key: &str) -> SaveError {
    SaveError::Missing {
        section: "save".into(),
        key: key.into(),
    }
}

fn bad(key: &str, v: &Value) -> SaveError {
    SaveError::Bad {
        section: "save".into(),
        key: key.into(),
        value: v.to_string(),
    }
}

/// The required string member `key` of the header.
fn text<'a>(top: &'a Map<String, Value>, key: &str) -> Result<&'a str, SaveError> {
    let v = top.get(key).ok_or_else(|| missing(key))?;
    v.as_str().ok_or_else(|| bad(key, v))
}

/// The format a save's object says it has (`format`).
pub(crate) fn format_of(top: &Map<String, Value>) -> Result<u32, SaveError> {
    let v = top.get("format").ok_or_else(|| missing("format"))?;
    v.as_u64()
        .and_then(|f| u32::try_from(f).ok())
        .ok_or_else(|| bad("format", v))
}

/// The kind a save's object names (`kind`), as written.
pub(crate) fn kind_of(top: &Map<String, Value>) -> Result<&str, SaveError> {
    text(top, "kind")
}

impl Header {
    /// Reads the header from a save's top-level object; `format`, `kind` and `profile` are
    /// required.
    pub fn read(top: &Map<String, Value>) -> Result<Header, SaveError> {
        let kind = kind_of(top)?;
        let layers = match top.get("layers") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(items)) => items
                .iter()
                .map(|l| {
                    l.as_str()
                        .map(str::to_string)
                        .ok_or_else(|| bad("layers", l))
                })
                .collect::<Result<_, _>>()?,
            Some(other) => return Err(bad("layers", other)),
        };
        let optional = |key: &str| {
            top.get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        Ok(Header {
            format: format_of(top)?,
            kind: Kind::parse(kind).ok_or_else(|| bad("kind", &Value::from(kind)))?,
            profile: SaveProfile {
                id: text(top, "profile")?.to_string(),
                layers,
            },
            build: optional("build"),
            written: optional("written"),
        })
    }

    /// Writes the header's members into a save's top-level object.
    pub fn write(&self, top: &mut Map<String, Value>) {
        top.insert("format".into(), Value::from(self.format));
        top.insert("kind".into(), Value::from(self.kind.as_str()));
        top.insert("profile".into(), Value::from(self.profile.id.as_str()));
        top.insert(
            "layers".into(),
            Value::Array(
                self.profile
                    .layers
                    .iter()
                    .map(|l| Value::from(l.as_str()))
                    .collect(),
            ),
        );
        top.insert("build".into(), Value::from(self.build.as_str()));
        top.insert("written".into(), Value::from(self.written.as_str()));
    }
}
