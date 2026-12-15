//! The `[save]` header every save starts with (ADR 0021 points 2 and 3).

use std::fmt;

use crate::{DocSection, SaveDoc, SaveError};

/// The header's section name.
pub const HEADER_SECTION: &str = "save";
/// The build that writes saves (`OpenSH <version>`).
pub const BUILD: &str = concat!("OpenSH ", env!("CARGO_PKG_VERSION"));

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

    /// The `Layers` value: names joined by `|`.
    fn layers_value(&self) -> String {
        self.layers
            .iter()
            .map(|l| l.replace('|', " "))
            .collect::<Vec<_>>()
            .join("|")
    }
}

/// The `[save]` section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    /// `Format`: the kind's format version.
    pub format: u32,
    /// `Kind`.
    pub kind: Kind,
    /// `Profile` and `Layers`.
    pub profile: SaveProfile,
    /// `Build`: the build that wrote the file (informational; `unknown` for an upgraded
    /// file from before the header).
    pub build: String,
    /// `Written`: UTC `YYYY-MM-DDTHH:MM:SSZ` (informational; empty when not known).
    pub written: String,
}

impl Header {
    /// Reads the header of `doc`; `Format`, `Kind` and `Profile` are required.
    pub fn read(doc: &SaveDoc) -> Result<Header, SaveError> {
        let s = doc.require(HEADER_SECTION)?;
        let kind = s.require("Kind")?;
        Ok(Header {
            format: s.parse("Format")?,
            kind: Kind::parse(kind).ok_or_else(|| s.bad("Kind", kind))?,
            profile: SaveProfile {
                id: s.require("Profile")?.to_string(),
                layers: s
                    .get("Layers")
                    .unwrap_or("")
                    .split('|')
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_string)
                    .collect(),
            },
            build: s.get("Build").unwrap_or("").to_string(),
            written: s.get("Written").unwrap_or("").to_string(),
        })
    }

    /// The header as a section.
    pub fn section(&self) -> DocSection {
        let mut s = DocSection::new(HEADER_SECTION);
        s.set("Format", self.format)
            .set("Kind", self.kind)
            .set("Profile", &self.profile.id)
            .set("Layers", self.profile.layers_value())
            .set("Build", &self.build)
            .set("Written", &self.written);
        s
    }

    /// Puts the header first in `doc` (replacing one there).
    pub fn write(&self, doc: &mut SaveDoc) {
        doc.insert_first(self.section());
    }
}
