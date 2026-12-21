//! The roster as the campaign needs it (`notes/content/units/roster.md`): unit classes per
//! country with their type code, availability window and hull list, and the side of each
//! country by date ([`opensh_sim::sides`], the table the missions use too). Used to pick
//! classes and hull names for random units and the side of spawned units.

use std::collections::HashMap;
use std::sync::Arc;

use opensh_formats::ini::{Comments, Ini, Section};
pub use opensh_sim::sides::SideEntry;
use opensh_sim::sides::SideTable;
use opensh_vfs::Vfs;

/// Open end of a window without a `DisappearanceDate`.
const OPEN_END: u32 = 99_999_999;

/// One hull (`[Unit N]` of a class file): a named ship and its service dates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hull {
    /// Ship or boat name.
    pub name: String,
    /// `DOC` (commissioning, Likely), `YYYYMMDD`; 0 if absent.
    pub doc: u32,
    /// `DOD` (disposal or loss, Likely), `YYYYMMDD`; open if absent.
    pub dod: u32,
}

/// One class file `data/Roster/<Country>/<Category>/<File>.cfg`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RosterClass {
    /// `ClassName` (the unit class id `.mis` files use).
    pub class_name: String,
    /// Country folder.
    pub origin: String,
    /// Category folder (`Sea`, `Air`, `Land`, `Submarine`, `Ordnance`).
    pub category: String,
    /// `UnitType`.
    pub type_code: i64,
    /// `AppearanceDate` (also spelt `FirstAppearanceDate`, `AppearanceDat`), `YYYYMMDD`.
    pub appearance: u32,
    /// `DisappearanceDate`, `YYYYMMDD`; open if absent.
    pub disappearance: u32,
    /// `DisplayName` (empty if absent).
    pub display_name: String,
    /// Hulls in order.
    pub hulls: Vec<Hull>,
}

impl RosterClass {
    /// Whether the class is available on `date` (`YYYYMMDD`).
    pub fn available(&self, date: u32) -> bool {
        self.appearance <= date && date <= self.disappearance
    }

    /// Hulls in service on `date`.
    pub fn hulls_on(&self, date: u32) -> impl Iterator<Item = &Hull> {
        self.hulls
            .iter()
            .filter(move |h| h.doc <= date && date <= h.dod)
    }
}

/// Roster index of a data set.
#[derive(Debug, Clone, Default)]
pub struct Roster {
    classes: Vec<RosterClass>,
    by_origin_type: HashMap<(String, i64), Vec<usize>>,
    by_class: HashMap<String, Vec<usize>>,
    sides: Arc<SideTable>,
}

fn date_key(s: &Section, keys: &[&str]) -> Option<u32> {
    keys.iter()
        .find_map(|k| s.get_i64(k))
        .and_then(|v| u32::try_from(v).ok())
}

impl Roster {
    /// Reads every class file under `data/Roster` and `DefSide.cfg`. Unreadable files are
    /// skipped (logged).
    pub fn load(vfs: &Vfs) -> Self {
        let mut roster = Roster::default();
        for e in vfs.files_in("data/Roster") {
            if e.extension() != "cfg" {
                continue;
            }
            let parts: Vec<&str> = e.path.split('/').collect();
            let bytes = match vfs.read(&e.path) {
                Ok(b) => b,
                Err(err) => {
                    tracing::warn!(path = %e.path, error = %err, "roster file not read");
                    continue;
                }
            };
            match parts.as_slice() {
                [_, _, file] if file.eq_ignore_ascii_case("DefSide.cfg") => {
                    roster.sides = Arc::new(SideTable::parse(&bytes));
                }
                [_, _, origin, category, _] => {
                    if let Some(class) = parse_class(&bytes, origin, category) {
                        roster.add(class);
                    }
                }
                _ => {}
            }
        }
        roster
    }

    /// Adds a class (for tests and tools).
    pub fn add(&mut self, class: RosterClass) {
        let i = self.classes.len();
        self.by_origin_type
            .entry((class.origin.to_lowercase(), class.type_code))
            .or_default()
            .push(i);
        self.by_class
            .entry(class.class_name.to_lowercase())
            .or_default()
            .push(i);
        self.classes.push(class);
    }

    /// Sets the side table (for tests and tools).
    pub fn set_sides(&mut self, sides: Vec<SideEntry>) {
        self.sides = Arc::new(sides.into());
    }

    /// Number of class files.
    pub fn len(&self) -> usize {
        self.classes.len()
    }

    /// True if no class file was read.
    pub fn is_empty(&self) -> bool {
        self.classes.is_empty()
    }

    /// Classes of `origin` with type `type_code`, in file order.
    pub fn of_type<'a>(
        &'a self,
        origin: &str,
        type_code: i64,
    ) -> impl Iterator<Item = &'a RosterClass> + 'a {
        self.by_origin_type
            .get(&(origin.to_lowercase(), type_code))
            .into_iter()
            .flatten()
            .map(|&i| &self.classes[i])
    }

    /// The class `name` filed under `origin`, else under any country.
    pub fn class(&self, origin: &str, name: &str) -> Option<&RosterClass> {
        let all = self.by_class.get(&name.to_lowercase())?;
        all.iter()
            .map(|&i| &self.classes[i])
            .find(|c| c.origin.eq_ignore_ascii_case(origin))
            .or_else(|| all.first().map(|&i| &self.classes[i]))
    }

    /// Side code of `country` on `date` from `DefSide.cfg` ([`SideTable::code`]).
    pub fn side_of(&self, country: &str, date: u32) -> Option<i64> {
        self.sides.code(country, date)
    }

    /// The whole side table (a patrol's units follow it from day to day).
    pub fn sides(&self) -> Arc<SideTable> {
        Arc::clone(&self.sides)
    }
}

/// The class files of one country's category (`data/Roster/<origin>/<category>`), in file
/// order; unreadable ones are left out (logged).
pub fn load_classes(vfs: &Vfs, origin: &str, category: &str) -> Vec<RosterClass> {
    vfs.files_in(&format!("data/Roster/{origin}/{category}"))
        .into_iter()
        .filter(|e| e.extension() == "cfg")
        .filter_map(|e| match vfs.read(&e.path) {
            Ok(b) => parse_class(&b, origin, category),
            Err(err) => {
                tracing::warn!(path = %e.path, error = %err, "roster file not read");
                None
            }
        })
        .collect()
}

/// Parses a class file; `None` without a `[UnitClass]` `ClassName`.
pub fn parse_class(bytes: &[u8], origin: &str, category: &str) -> Option<RosterClass> {
    let ini = Ini::parse(bytes, Comments::for_extension("cfg"));
    let head = ini.section("UnitClass")?;
    let class_name = head.get("ClassName")?.trim().to_string();
    if class_name.is_empty() {
        return None;
    }
    let hulls = ini
        .sections
        .iter()
        .filter(|s| {
            s.name
                .strip_prefix("Unit ")
                .is_some_and(|n| n.trim().parse::<u32>().is_ok())
        })
        .map(|s| Hull {
            name: s.get("Name").unwrap_or_default().to_string(),
            doc: date_key(s, &["DOC"]).unwrap_or(0),
            dod: date_key(s, &["DOD"]).unwrap_or(OPEN_END),
        })
        .collect();
    Some(RosterClass {
        class_name,
        origin: origin.to_string(),
        category: category.to_string(),
        type_code: head.get_i64("UnitType").unwrap_or(-1),
        appearance: date_key(
            head,
            &["AppearanceDate", "FirstAppearanceDate", "AppearanceDat"],
        )
        .unwrap_or(0),
        disappearance: date_key(head, &["DisappearanceDate"]).unwrap_or(OPEN_END),
        display_name: head.get("DisplayName").unwrap_or_default().to_string(),
        hulls,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_file_reads() {
        let class = parse_class(
            b"[UnitClass]\r\nClassName=DDTest\r\nUnitType=4\r\nFirstAppearanceDate=19400101\r\n\
DisplayName=Test DD\r\n\r\n[Unit 1]\r\nName=Alpha\r\nDOC=19400101\r\nDOD=19410101\r\n\r\n\
[Unit 2]\r\nName=Beta\r\nDOC=19400601\r\nDOD=19450101\r\n",
            "British",
            "Sea",
        )
        .unwrap();
        assert_eq!(class.type_code, 4);
        assert_eq!(class.appearance, 19400101);
        assert_eq!(class.disappearance, OPEN_END);
        assert!(class.available(19420101));
        let names: Vec<&str> = class.hulls_on(19420101).map(|h| h.name.as_str()).collect();
        assert_eq!(names, ["Beta"]);

        let mut roster = Roster::default();
        roster.add(class);
        assert_eq!(roster.of_type("british", 4).count(), 1);
        assert!(roster.class("Norway", "ddtest").is_some());
    }
}
