//! Where the player's boat lies in a base: the land layer's naval base units.

use opensh_core::coords::{GeoPos, WorldPos};
use opensh_vfs::Vfs;

/// Virtual path of the campaign's land layer (its naval bases give the berths).
pub const LAND_LAYER: &str = "data/Campaigns/Campaign/Campaign_LND.mis";
/// Unit type of a naval base (`notes/content/rules/overview.md`).
pub const NAVAL_BASE_TYPE: i64 = 407;

/// Where the player's boat lies in a base when a patrol starts: the land layer's naval
/// base unit of that name (a 1 × 1 m `NavalBase` marker, `Type` 407; observed: the first
/// patrol starts at a quay in the base, `notes/observed/career/career.md`).
#[derive(Debug, Clone, PartialEq)]
pub struct Berth {
    /// The unit's name (the base's).
    pub name: String,
    /// The side's nation (`German` ...).
    pub origin: String,
    /// Position in mission metres (longitude, latitude axes).
    pub position: (f64, f64),
    /// Heading (degrees).
    pub heading: f64,
}

impl Berth {
    /// The position.
    pub fn geo(&self) -> GeoPos {
        WorldPos::from_mission(self.position.0, self.position.1, 0.0).to_geo()
    }
}

/// A base name for matching: lower-case letters and digits only (`St. Nazaire` and
/// `St Nazaire` match).
pub(super) fn base_key(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// The naval bases of the land layer (empty, logged, when it is missing).
pub fn load_berths(vfs: &Vfs) -> Vec<Berth> {
    let file = match vfs
        .read(LAND_LAYER)
        .map_err(|e| e.to_string())
        .and_then(|b| opensh_sim::mission::mis::parse(&b).map_err(|e| e.to_string()))
    {
        Ok(f) => f,
        Err(e) => {
            tracing::warn!(path = LAND_LAYER, "career: no naval bases ({e})");
            return Vec::new();
        }
    };
    file.all_units()
        .filter(|u| u.type_code == NAVAL_BASE_TYPE)
        .map(|u| Berth {
            name: u.name.trim().to_string(),
            origin: u.origin.clone(),
            position: (u.long, u.lat),
            heading: u.heading_deg,
        })
        .collect()
}
