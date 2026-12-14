//! Victory pennants: OAE's flag library holds one pennant model per kill type and tonnage
//! (`cargo_6850`, `tanker_9490`, `war_1250`, `troop_5760`, the generic `cargo_Ship`,
//! `war_Ship`, `tanker_Ship`, and `war_Plane`); its boats' `.eqp` lists twelve empty pennant
//! entries (`F02`..`F13`, comments "Pennant 1".."Pennant 12") and its towers carry twelve
//! pennant points `cfg#F03_…`..`cfg#F14_…` (`notes/formats/dat/unit-assembly.md`,
//! "Fittings"). The pennants fly on the tower's points in number order (*our reading*).
//! Which pennant a kill flies is *ours*: the kill type's pennant whose tonnage is nearest
//! the kill's (`documentation/rendering/moving-parts.md`, "Pennants").

use glam::Mat4;
use opensh_vfs::Vfs;

use crate::AssetError;
use crate::model::{AssetCache, Model, ModelBuilder};

/// The library file of the pennants (and the flags).
pub const PENNANT_LIBRARY: &str = "data/Library/SubsFlag.dat";

/// Pennants a boat flies at most (the `.eqp`'s twelve entries).
pub const MAX_PENNANTS: usize = 12;

/// What a pennant is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PennantKind {
    /// A cargo ship (merchant types other than tanker and troop transport).
    Cargo,
    /// A tanker (`UnitType` 101).
    Tanker,
    /// A troop transport (`UnitType` 103).
    Troop,
    /// A warship or submarine.
    War,
    /// An aircraft.
    Plane,
}

impl PennantKind {
    /// The kind for a unit cfg's `UnitType` (Sea 0-16 warships, 100-105 merchants,
    /// Submarine 200-203, Air 300-306); `None` for the rest.
    pub fn of_unit_type(t: i32) -> Option<PennantKind> {
        match t {
            101 => Some(PennantKind::Tanker),
            103 => Some(PennantKind::Troop),
            100..=104 => Some(PennantKind::Cargo),
            0..=16 | 200..=299 => Some(PennantKind::War),
            300..=399 => Some(PennantKind::Plane),
            _ => None,
        }
    }

    /// The library name prefix.
    fn prefix(self) -> &'static str {
        match self {
            PennantKind::Cargo => "cargo",
            PennantKind::Tanker => "tanker",
            PennantKind::Troop => "troop",
            PennantKind::War | PennantKind::Plane => "war",
        }
    }
}

/// The pennant models' names in the library (root nodes named `<type>_<tonnage>`,
/// `<type>_Ship` or `war_Plane`); empty without the library.
pub fn pennant_names(vfs: &Vfs, cache: &mut AssetCache) -> Vec<String> {
    if !vfs.exists(PENNANT_LIBRARY) {
        return Vec::new();
    }
    let Ok(scene) = cache.scene(vfs, PENNANT_LIBRARY) else {
        return Vec::new();
    };
    scene
        .roots()
        .filter_map(|n| scene.name(n.id))
        .filter(|n| parse_name(n).is_some())
        .map(str::to_string)
        .collect()
}

/// The pennant a kill of `kind` and `tonnage` (t) flies, out of `names` (*ours*): an
/// aircraft `war_Plane`; a ship the pennant of its type with the nearest tonnage, else
/// the type's generic `_Ship` one.
pub fn choose(names: &[String], kind: PennantKind, tonnage: f64) -> Option<&str> {
    let parsed = || names.iter().filter_map(|n| Some((n, parse_name(n)?)));
    if kind == PennantKind::Plane {
        return parsed()
            .find(|(_, (p, t))| *p == "war" && *t == Tonnage::Plane)
            .map(|(n, _)| n.as_str());
    }
    let of_kind = || parsed().filter(|(_, (p, _))| p.eq_ignore_ascii_case(kind.prefix()));
    of_kind()
        .filter_map(|(n, (_, t))| match t {
            Tonnage::Tons(x) => Some((n, (x - tonnage).abs())),
            _ => None,
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(n, _)| n.as_str())
        .or_else(|| {
            of_kind()
                .find(|(_, (_, t))| *t == Tonnage::Generic)
                .map(|(n, _)| n.as_str())
        })
}

/// The model of one pennant (its library node at the origin).
pub fn pennant_model(vfs: &Vfs, cache: &mut AssetCache, name: &str) -> Result<Model, AssetError> {
    let scene = cache.scene(vfs, PENNANT_LIBRARY)?;
    let node = scene
        .roots()
        .find(|n| scene.name(n.id) == Some(name))
        .map(|n| n.id)
        .ok_or_else(|| {
            AssetError::Vfs(opensh_vfs::VfsError::NotFound(format!(
                "{PENNANT_LIBRARY}: pennant {name}"
            )))
        })?;
    let mut b = ModelBuilder::new(vfs, cache);
    b.add_node(PENNANT_LIBRARY, node, Mat4::IDENTITY)?;
    Ok(b.finish())
}

/// The model's pennant points (`cfg#F<nn>_…` with `nn` 2 and up; the flags' are
/// `cfg#F<nn>__…`), in
/// number order, at most [`MAX_PENNANTS`]: their node (index into [`Model::nodes`], under
/// the pennant line that raises them) and rest model-space transform.
pub fn pennant_points(model: &Model) -> Vec<(usize, Mat4)> {
    let mut points: Vec<(u32, usize, Mat4)> = model
        .mount_points
        .iter()
        .filter_map(|m| Some((point_number(&m.name)?, m.node, m.transform)))
        .filter(|(n, _, _)| *n >= 2)
        .collect();
    points.sort_by_key(|(n, _, _)| *n);
    points.dedup_by_key(|(n, _, _)| *n);
    points
        .into_iter()
        .take(MAX_PENNANTS)
        .map(|(_, node, t)| (node, t))
        .collect()
}

/// `cfg#F07_Turm2A_1` → 7; the flags' points (`cfg#F01__Turm7c`, a double underscore)
/// are none.
fn point_number(name: &str) -> Option<u32> {
    let rest = name
        .get(..5)?
        .eq_ignore_ascii_case("cfg#f")
        .then(|| &name[5..])?;
    let (digits, tail) = rest.split_once('_')?;
    if digits.len() != 2 || tail.starts_with('_') {
        return None;
    }
    digits.parse().ok()
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tonnage {
    Tons(f64),
    Generic,
    Plane,
}

/// `cargo_6850` → (`cargo`, 6850 t); `war_Ship` → generic; `war_Plane` → aircraft.
fn parse_name(name: &str) -> Option<(&str, Tonnage)> {
    let (prefix, rest) = name.split_once('_')?;
    if !["cargo", "tanker", "troop", "war"]
        .iter()
        .any(|p| p.eq_ignore_ascii_case(prefix))
    {
        return None;
    }
    let t = if rest.eq_ignore_ascii_case("ship") {
        Tonnage::Generic
    } else if rest.eq_ignore_ascii_case("plane") {
        Tonnage::Plane
    } else {
        Tonnage::Tons(rest.parse().ok()?)
    };
    Some((prefix, t))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<String> {
        [
            "cargo_Ship",
            "war_Ship",
            "troop_2220",
            "war_Plane",
            "cargo_1050",
            "cargo_6850",
            "troop_12000",
            "GE_subFLG",
        ]
        .map(String::from)
        .to_vec()
    }

    #[test]
    fn kills_take_the_nearest_tonnage_of_their_type() {
        let n = names();
        assert_eq!(choose(&n, PennantKind::Cargo, 6000.0), Some("cargo_6850"));
        assert_eq!(choose(&n, PennantKind::Cargo, 900.0), Some("cargo_1050"));
        assert_eq!(choose(&n, PennantKind::Troop, 9000.0), Some("troop_12000"));
        assert_eq!(choose(&n, PennantKind::War, 1200.0), Some("war_Ship"));
        assert_eq!(choose(&n, PennantKind::Plane, 0.0), Some("war_Plane"));
        assert_eq!(choose(&n, PennantKind::Tanker, 9000.0), None);
        assert!(parse_name("GE_subFLG").is_none());
        assert_eq!(point_number("cfg#F07_Turm2A_1"), Some(7));
        assert_eq!(point_number("cfg#F02__Turm7c_1"), None);
        assert_eq!(point_number("cfg#O02_x"), None);
    }

    #[test]
    fn unit_types_map_to_kinds() {
        assert_eq!(PennantKind::of_unit_type(101), Some(PennantKind::Tanker));
        assert_eq!(PennantKind::of_unit_type(103), Some(PennantKind::Troop));
        assert_eq!(PennantKind::of_unit_type(102), Some(PennantKind::Cargo));
        assert_eq!(PennantKind::of_unit_type(4), Some(PennantKind::War));
        assert_eq!(PennantKind::of_unit_type(200), Some(PennantKind::War));
        assert_eq!(PennantKind::of_unit_type(301), Some(PennantKind::Plane));
        assert_eq!(PennantKind::of_unit_type(105), None);
    }
}
