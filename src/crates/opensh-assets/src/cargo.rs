//! Deck cargo (`notes/content/units/deck-cargo.md`): the cargo table `data/Sea/CargoDef.cfg`
//! and the nodes of a ship model that carry it.
//!
//! A mission unit's `CargoExt` is a 0-based index into the table's `[CargoEntry n]`
//! sections (entry `CargoExt + 1`); the entry's `LinkName` names a root node of a
//! `data/Library` file (the cargo model), `NULL` none. A ship shows it on every node of its
//! model whose name contains `Cargo_Parent` (some mod hulls: a bow and a stern node, each a
//! child of its hull half). No stock model has such a node.

use glam::{Mat4, Vec3};
use opensh_formats::ini::{Comments, Ini, parse_i64};
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

use crate::Model;

/// The cargo table of a data set.
pub const CARGO_DEF: &str = "data/Sea/CargoDef.cfg";

/// The part of a model node name that marks a deck-cargo node (ASCII lower case; the
/// names are `Cargo_Parent_<unit>_Bow`, `Cargo_Parent_<unit>_Stern`, `Stern_Cargo_Parent_<unit>`).
const CARGO_NODE_MARK: &str = "cargo_parent";

/// One `[CargoEntry n]` of the cargo table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CargoEntry {
    /// `NodeName`: the cargo's name (e.g. `Freight Containers`).
    pub name: String,
    /// `LinkName`: the cargo model (a library root node name); `None` for `NULL` or empty.
    pub link: Option<String>,
    /// `StartDate` / `EndDate` (`YYYYMMDD`), when present.
    pub start: Option<i64>,
    /// See [`CargoEntry::start`].
    pub end: Option<i64>,
    /// `CargoType` (0 freight, 1 ammunition, 2 oil).
    pub cargo_type: Option<i64>,
}

impl CargoEntry {
    /// The entry's model on `date` (`YYYYMMDD`): its link when the date is in its window.
    pub fn link_on(&self, date: u32) -> Option<&str> {
        let d = i64::from(date);
        let in_window = self.start.is_none_or(|s| d >= s) && self.end.is_none_or(|e| d <= e);
        self.link.as_deref().filter(|_| in_window)
    }
}

/// The cargo table: entry `i` is `[CargoEntry i+1]` (`None` where the file skips a number).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CargoDef {
    /// Entries by 0-based index.
    pub entries: Vec<Option<CargoEntry>>,
}

impl CargoDef {
    /// Parses a `CargoDef.cfg`.
    pub fn parse(bytes: &[u8]) -> CargoDef {
        let ini = Ini::parse(bytes, Comments::Inline);
        let mut entries: Vec<Option<CargoEntry>> = Vec::new();
        for s in &ini.sections {
            let Some(n) = s
                .name
                .strip_prefix("CargoEntry")
                .and_then(|n| n.trim().parse::<usize>().ok())
                .filter(|&n| n >= 1)
            else {
                continue;
            };
            let link = s
                .get("LinkName")
                .filter(|l| !l.is_empty() && !l.eq_ignore_ascii_case("NULL"))
                .map(str::to_string);
            if entries.len() < n {
                entries.resize(n, None);
            }
            entries[n - 1] = Some(CargoEntry {
                name: s.get("NodeName").unwrap_or_default().to_string(),
                link,
                start: s.get("StartDate").and_then(parse_i64),
                end: s.get("EndDate").and_then(parse_i64),
                cargo_type: s.get("CargoType").and_then(parse_i64),
            });
        }
        CargoDef { entries }
    }

    /// Reads the data set's table; empty when it has none.
    pub fn load(vfs: &Vfs) -> CargoDef {
        match vfs.read(CARGO_DEF) {
            Ok(bytes) => CargoDef::parse(&bytes),
            Err(e) => {
                tracing::debug!("{CARGO_DEF}: {e}; no deck cargo");
                CargoDef::default()
            }
        }
    }

    /// The entry a mission's `CargoExt` value names (0-based; negative: none).
    pub fn entry(&self, cargo_ext: i64) -> Option<&CargoEntry> {
        let i = usize::try_from(cargo_ext).ok()?;
        self.entries.get(i)?.as_ref()
    }

    /// The cargo model a mission's `CargoExt` value puts on deck on `date` (`YYYYMMDD`).
    pub fn link(&self, cargo_ext: i64, date: u32) -> Option<&str> {
        self.entry(cargo_ext)?.link_on(date)
    }
}

/// Whether a model node named `name` carries deck cargo.
pub fn is_cargo_node(name: &str) -> bool {
    name.to_ascii_lowercase().contains(CARGO_NODE_MARK)
}

/// The number of deck-cargo nodes of a scene file (a unit's `.dat`).
pub fn cargo_node_count(scene: &opensh_formats::scene::Scene) -> usize {
    scene
        .nodes
        .iter()
        .filter(|n| scene.name(n.id).is_some_and(is_cargo_node))
        .count()
}

/// Where the cargo on deck-cargo node `node` of `model` stands, from the node (`None`
/// without the geometry to place it). The nodes lie at the model's origin in every set
/// (their translation is 0, inside the hull), so the place is *our choice*: on the centre
/// line, halfway along the hull half the node hangs on, on the half's top surface there
/// (the deck or a hatch). The half is its parent's hidden hull mesh in `scene` (the unit's
/// file, `<hull>_F` / `<hull>_B`); the halves meet at the fore half's aft end.
pub fn deck_place(model: &Model, scene: &Scene, node: usize) -> Option<Mat4> {
    let half = model.nodes.get(node)?.parent?;
    let triangles = half_triangles(model, scene, half)?;
    let (lo, hi) = bounds(triangles.iter().flatten());
    let half_name = model.nodes[half].name.to_ascii_lowercase();
    // The fore half's aft end: where the halves meet.
    let fore_end = model.nodes[half].parent.and_then(|hull| {
        let stem = model.nodes[hull].name.to_ascii_lowercase();
        let fore = model.nodes.iter().position(|n| {
            n.parent == Some(hull) && n.name.eq_ignore_ascii_case(&format!("{stem}_f"))
        })?;
        let (_, fore_hi) = bounds(half_triangles(model, scene, fore)?.iter().flatten());
        Some(fore_hi.z)
    });
    let (from, to) = match fore_end {
        Some(end) if half_name.ends_with("_b") && end > lo.z && end < hi.z => (end, hi.z),
        Some(end) if half_name.ends_with("_f") => (lo.z, end.min(hi.z)),
        _ => (lo.z, hi.z),
    };
    let (x, z) = (0.5 * (lo.x + hi.x), 0.5 * (from + to));
    let deck = triangles
        .iter()
        .filter_map(|t| height_at(t, x, z))
        .reduce(f32::max)?;
    let node_world = crate::unit::node_world(model, node);
    Some(node_world.inverse() * Mat4::from_translation(Vec3::new(x, deck, z)))
}

/// The triangles of model node `node`'s mesh in `scene` (found by the node's name), in
/// model space.
fn half_triangles(model: &Model, scene: &Scene, node: usize) -> Option<Vec<[Vec3; 3]>> {
    let src = scene.node_by_name(&model.nodes[node].name)?;
    let mesh = scene.mesh(src.mesh)?;
    let to_model = crate::unit::node_world(model, node);
    let point = |i: u16| {
        mesh.positions
            .get(usize::from(i))
            .map(|&p| to_model.transform_point3(crate::frame::point(p)))
    };
    let triangles: Vec<[Vec3; 3]> = mesh
        .faces
        .iter()
        .filter_map(|f| {
            Some([
                point(f.positions[0])?,
                point(f.positions[1])?,
                point(f.positions[2])?,
            ])
        })
        .collect();
    (!triangles.is_empty()).then_some(triangles)
}

/// The box round `points`.
fn bounds<'p>(points: impl Iterator<Item = &'p Vec3>) -> (Vec3, Vec3) {
    points.fold(
        (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
        |(lo, hi), &p| (lo.min(p), hi.max(p)),
    )
}

/// The height of triangle `t` above the point (`x`, `z`) of the water plane, if the
/// triangle lies over it.
fn height_at(t: &[Vec3; 3], x: f32, z: f32) -> Option<f32> {
    let [a, b, c] = *t;
    let det = (b.z - c.z) * (a.x - c.x) + (c.x - b.x) * (a.z - c.z);
    if det.abs() < 1e-9 {
        return None;
    }
    let u = ((b.z - c.z) * (x - c.x) + (c.x - b.x) * (z - c.z)) / det;
    let v = ((c.z - a.z) * (x - c.x) + (a.x - c.x) * (z - c.z)) / det;
    let w = 1.0 - u - v;
    (u >= 0.0 && v >= 0.0 && w >= 0.0).then_some(u * a.y + v * b.y + w * c.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEF: &str = "[CargoEntry 1]\r\nNodeName=Oil\r\nLinkName=OilBarrels\r\n\
        StartDate=19380101\r\nEndDate=19451231\r\nCargoType=2\r\n\r\n\
        [CargoEntry 2]\r\nNodeName=Empty\r\nLinkName=NULL\r\nCargoType=0\r\n\r\n\
        [CargoEntry 4]; a comment\r\nNodeName=Late Truck ; with a comment\r\nLinkName=Truc1\r\n\
        StartDate=19430101\r\n";

    #[test]
    fn entries_are_numbered_from_zero_by_section() {
        let def = CargoDef::parse(DEF.as_bytes());
        assert_eq!(def.entries.len(), 4);
        assert_eq!(def.link(0, 19_400_101), Some("OilBarrels"));
        assert_eq!(def.entry(0).unwrap().cargo_type, Some(2));
        // `NULL` carries nothing; a missing number and a negative index are none.
        assert_eq!(def.link(1, 19_400_101), None);
        assert_eq!(def.entry(1).unwrap().name, "Empty");
        assert!(def.entry(2).is_none());
        assert!(def.entry(-1).is_none());
        assert!(def.entry(9).is_none());
        // Comments after the header and the value are dropped.
        assert_eq!(def.entry(3).unwrap().name, "Late Truck");
    }

    #[test]
    fn dates_bound_the_cargo() {
        let def = CargoDef::parse(DEF.as_bytes());
        assert_eq!(def.link(3, 19_421_231), None);
        assert_eq!(def.link(3, 19_430_101), Some("Truc1"));
        assert_eq!(def.link(0, 19_460_101), None);
    }

    #[test]
    fn heights_over_a_triangle() {
        let t = [
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(4.0, 3.0, 0.0),
            Vec3::new(0.0, 5.0, 4.0),
        ];
        assert_eq!(height_at(&t, 0.0, 0.0), Some(1.0));
        assert!((height_at(&t, 1.0, 1.0).unwrap() - 2.5).abs() < 1e-5);
        assert_eq!(height_at(&t, 3.0, 3.0), None);
    }

    #[test]
    fn cargo_nodes_by_name() {
        assert!(is_cargo_node("Cargo_Parent_NKC3_Bow"));
        assert!(is_cargo_node("Stern_Cargo_Parent_NLLS_"));
        assert!(!is_cargo_node("cargo_liferaft"));
        assert!(!is_cargo_node("cfg#A01_NKC3"));
    }
}
