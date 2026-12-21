//! The player's boat fit: the conning tower, the gun on each mount position and the fitted
//! equipment (`documentation/campaign/careers/dockyard.md`, "Boat fit"). One shared description for every
//! reader: the career's purchases write it (`opensh_campaign::refit`), the game puts it on
//! [`crate::SimState::fit`] at the start of a patrol, and the systems that depend on fitted
//! equipment (snorkel, sonar, radar, radar warning, decoys) read it from there.
//!
//! The vocabulary is the data's own (`notes/content/rules/boats.md`): the default fit of a
//! boat in a year is the year row of its `Basic.cfg` `[SUBMARINE_AMMO<n>]` section, whose
//! keys `Z01_<y>0` (tower index of `[CONING_TYPE<i>]`), `M01_<y>0`, `A01_<y>0`, `A02_<y>0`,
//! `S01_<y>0`.. (gun: an `[AMMO_TYPE<i>]` index, -1 = none) and `<Slot>_<y>0` (equipment: the
//! `en_menu.txt` string id of the item, the `NameIdx` of `[EQUIP<n>]` / `[SPECIAL<n>]`, -1 =
//! none) give every value. A purchase replaces one value.

use std::collections::BTreeMap;

use opensh_formats::ini::{Ini, Section};

/// An equipment slot (the `<Slot>_<y>0` keys of a `[SUBMARINE_AMMO<n>]` year row).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Slot {
    /// Diesel supercharger (`[EQUIP0]`, speed boost).
    SuperCharger,
    /// Snorkel (`[EQUIP0]` item 1262).
    Snorkel,
    /// Forward battery (`[EQUIP1]`, energy factor).
    Batteries,
    /// Aft battery (`[EQUIP1]`).
    AftBatteries,
    /// Hydrophone (`[EQUIP2]`).
    Hydrophone,
    /// Active sonar (`[EQUIP3]`).
    Sonar,
    /// Radar (`[EQUIP4]`).
    Radar,
    /// Radar warning receiver (`[EQUIP5]`).
    RadarWarningReceiver,
    /// Sonar decoy launcher (`[EQUIP6]`).
    DecoyLauncher,
    /// Anti-sonar coating (`[SPECIAL0]`).
    SonarCoatings,
    /// Anti-radar coating (`[SPECIAL1]`).
    RadarCoatings,
}

impl Slot {
    /// All slots in the data's key order.
    pub const ALL: [Slot; 11] = [
        Slot::SuperCharger,
        Slot::Snorkel,
        Slot::Batteries,
        Slot::AftBatteries,
        Slot::Hydrophone,
        Slot::Sonar,
        Slot::Radar,
        Slot::RadarWarningReceiver,
        Slot::DecoyLauncher,
        Slot::SonarCoatings,
        Slot::RadarCoatings,
    ];

    /// The data key (`Radar` of `Radar_<y>0`).
    pub fn key(self) -> &'static str {
        match self {
            Slot::SuperCharger => "SuperCharger",
            Slot::Snorkel => "Snorkel",
            Slot::Batteries => "Batteries",
            Slot::AftBatteries => "AftBatteries",
            Slot::Hydrophone => "Hydrophone",
            Slot::Sonar => "Sonar",
            Slot::Radar => "Radar",
            Slot::RadarWarningReceiver => "RadarWarningReceiver",
            Slot::DecoyLauncher => "Decoy_Launcher",
            Slot::SonarCoatings => "SonarCoatings",
            Slot::RadarCoatings => "RadarCoatings",
        }
    }

    /// The slot of a data key (case-insensitive).
    pub fn from_key(key: &str) -> Option<Slot> {
        Slot::ALL
            .into_iter()
            .find(|s| s.key().eq_ignore_ascii_case(key))
    }
}

/// A gun mount position (`[M01]` deck gun, `[A01]`/`[A02]` light flak, `[S01]`..`[S03]`
/// heavy flak; the tower decides which exist).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum GunPos {
    /// Deck gun.
    M01,
    /// First light flak.
    A01,
    /// Second light flak.
    A02,
    /// First heavy flak.
    S01,
    /// Second heavy flak.
    S02,
    /// Third heavy flak.
    S03,
}

impl GunPos {
    /// All positions in the data's order.
    pub const ALL: [GunPos; 6] = [
        GunPos::M01,
        GunPos::A01,
        GunPos::A02,
        GunPos::S01,
        GunPos::S02,
        GunPos::S03,
    ];

    /// The data key (`M01`).
    pub fn key(self) -> &'static str {
        match self {
            GunPos::M01 => "M01",
            GunPos::A01 => "A01",
            GunPos::A02 => "A02",
            GunPos::S01 => "S01",
            GunPos::S02 => "S02",
            GunPos::S03 => "S03",
        }
    }

    /// The position of a data key (case-insensitive).
    pub fn from_key(key: &str) -> Option<GunPos> {
        GunPos::ALL
            .into_iter()
            .find(|p| p.key().eq_ignore_ascii_case(key))
    }
}

/// A boat's fit. Missing entries are "none".
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct BoatFit {
    /// Conning tower: the `[CONING_TYPE<i>]` index (`Z01`).
    pub tower: Option<u32>,
    /// Gun of each mount position: an `[AMMO_TYPE<i>]` index.
    pub guns: BTreeMap<GunPos, u32>,
    /// Equipment of each slot: the item's `en_menu.txt` string id.
    pub equipment: BTreeMap<Slot, u32>,
    /// The tower emblem (`[SPECIAL2]`): the picture's virtual path
    /// (`data/Emblems/SubEmblems/...tga`), drawn on the tower's `cfg#E01` faces; `None`: none.
    pub emblem: Option<String>,
}

impl BoatFit {
    /// The item fitted in a slot (string id), if any.
    pub fn get(&self, slot: Slot) -> Option<u32> {
        self.equipment.get(&slot).copied()
    }

    /// True when the slot holds an item.
    pub fn has(&self, slot: Slot) -> bool {
        self.equipment.contains_key(&slot)
    }

    /// Fits `item` (a string id) in a slot, or clears it (`None`).
    pub fn set(&mut self, slot: Slot, item: Option<u32>) {
        match item {
            Some(i) => self.equipment.insert(slot, i),
            None => self.equipment.remove(&slot),
        };
    }

    /// The default fit of boat `(type, version)` in `year`: the latest year row at or
    /// before `year` of its `[SUBMARINE_AMMO<n>]` section (the first row before the first
    /// year); `None` when `Basic.cfg` has no section for the boat.
    pub fn year_default(basic: &Ini, boat: (usize, usize), year: i32) -> Option<BoatFit> {
        let section = ammo_section(basic, boat)?;
        Some(Self::from_row(section, year_row(section, year)))
    }

    /// The fit of year row `row` of a `[SUBMARINE_AMMO<n>]` section.
    pub fn from_row(section: &Section, row: usize) -> BoatFit {
        let value = |key: &str| {
            section
                .get_i64(&format!("{key}_{row}0"))
                .and_then(|v| u32::try_from(v).ok())
        };
        BoatFit {
            tower: value("Z01"),
            guns: GunPos::ALL
                .into_iter()
                .filter_map(|p| Some((p, value(p.key())?)))
                .collect(),
            equipment: Slot::ALL
                .into_iter()
                .filter_map(|s| Some((s, value(s.key())?)))
                .collect(),
            emblem: None,
        }
    }

    /// What the fit puts on the boat's model, as `.eqp`-style entries replacing the class's
    /// dated ones (`opensh_assets::UnitOptions::fitted`): the tower's model on `Z01`
    /// ([`tower_link`]) and, when the fit names guns, each position's mount
    /// ([`crate::guns::fitted::mount_name`]) with `NULL` on the positions the fit leaves
    /// empty (the tower decides which exist; a fit without guns keeps the class's, as
    /// [`crate::guns::fitted::fit_player`] does). A tower index without a model in the data
    /// (`NULL`: the XXI's tower is part of its hull) takes the dated tower away, which the
    /// model never had.
    pub fn model_links(&self, basic: &Ini) -> Vec<opensh_assets::unit::EquipmentEntry> {
        let entry = |node: &str, link: String| opensh_assets::unit::EquipmentEntry {
            node: node.to_string(),
            link,
        };
        let mut out = Vec::new();
        if let Some(tower) = self.tower {
            match tower_link(basic, tower) {
                Some(link) => out.push(entry("Z01", link)),
                None => tracing::warn!(tower, "fit: no [Z01] model for the tower"),
            }
        }
        if !self.guns.is_empty() {
            for pos in GunPos::ALL {
                let link = self
                    .guns
                    .get(&pos)
                    .and_then(|&gun| crate::guns::fitted::mount_name(basic, pos, gun))
                    .unwrap_or_else(|| "NULL".to_string());
                out.push(entry(pos.key(), link));
            }
        }
        out
    }
}

/// The `SNK` mount point of a boat's `.eqp` ([`snorkel_mount`]): the snorkel and what the
/// point carries before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnorkelMount {
    /// The snorkel: the point's last entry, the one the class's date-less model mounts and
    /// the simulation's mast reads (`data::boat_model`).
    pub snorkel: opensh_assets::unit::DatedEntry,
    /// The point's first entry with another model (the casing's cover), if any.
    pub cover: Option<String>,
}

/// The `SNK` point of the `.eqp` `eqp` (its base set), when its snorkel is dated or another
/// entry comes before it (the VII's and IX's cover, then the snorkel); `None` otherwise: no
/// such point, one undated snorkel every date mounts, a point whose entries all carry one
/// model (an IX whose point keeps its cover in every period, a boat with `NULL` there), or
/// a `NULL` last entry.
pub fn snorkel_mount(eqp: &[u8]) -> Option<SnorkelMount> {
    let entries = opensh_assets::unit::dated_entries(eqp, "SNK");
    let snorkel = entries.last()?.clone();
    if snorkel.link.eq_ignore_ascii_case("NULL") {
        return None;
    }
    let cover = entries
        .iter()
        .find(|e| !e.link.eq_ignore_ascii_case(&snorkel.link))
        .map(|e| e.link.clone());
    if cover.is_none() && entries.len() > 1 {
        return None;
    }
    (snorkel.start.is_some() || snorkel.end.is_some() || cover.is_some())
        .then_some(SnorkelMount { snorkel, cover })
}

impl SnorkelMount {
    /// The `SNK` entry of a boat whose fit has (`fitted`) or lacks the snorkel: the snorkel,
    /// else the cover (`NULL` without one), whatever the dates say.
    pub fn link(&self, fitted: bool) -> opensh_assets::unit::EquipmentEntry {
        opensh_assets::unit::EquipmentEntry {
            node: "SNK".into(),
            link: if fitted {
                self.snorkel.link.clone()
            } else {
                self.cover.clone().unwrap_or_else(|| "NULL".into())
            },
        }
    }
}

/// The model of conning tower `tower` (a `[CONING_TYPE<i>]` index): the `Dummy<k>` of the
/// `[Z01]` entry whose `Idx<k>` is the index (`data/objects/Turm…_hd`, or `NULL` for a tower
/// that is part of the hull's own model); `None` when `[Z01]` has no such entry
/// (`notes/content/rules/boats.md`, "Gun kits").
pub fn tower_link(basic: &Ini, tower: u32) -> Option<String> {
    let s = basic.section("Z01")?;
    let n = s.get_i64("NbGuns").unwrap_or(16).clamp(0, 64);
    (0..n).find_map(|k| {
        (s.get_i64(&format!("Idx{k}")) == Some(i64::from(tower)))
            .then(|| s.get(&format!("Dummy{k}")).map(|d| d.trim().to_string()))
            .flatten()
    })
}

/// The fitted systems' factors on the player's boat ([`crate::SimState::boost`]): the
/// diesel upgrade's `SpeedBoost` (`[EQUIP0]`) on the diesels' top speed and the batteries'
/// `Energy` (`[EQUIP1]`) on the battery's capacity. The game reads them from the fit's items
/// (`opensh_campaign::refit::Catalogue`); 1 = the class's own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Boost {
    /// Factor on the surfaced top speed on the diesels.
    pub diesel_speed: f64,
    /// Factor on the battery's capacity (the drain is divided by it).
    pub battery: f64,
}

impl Boost {
    /// No change.
    pub const NONE: Boost = Boost {
        diesel_speed: 1.0,
        battery: 1.0,
    };

    /// A boost with both factors kept to positive finite values (else 1).
    pub fn new(diesel_speed: f64, battery: f64) -> Boost {
        let ok = |v: f64| if v.is_finite() && v > 0.0 { v } else { 1.0 };
        Boost {
            diesel_speed: ok(diesel_speed),
            battery: ok(battery),
        }
    }
}

impl Default for Boost {
    fn default() -> Self {
        Boost::NONE
    }
}

/// The `[SUBMARINE<t>]` type and version of a unit class (`SSTypeVIIC` → `(1, 1)`): the
/// version whose name (`Name<k>`) ends the class name, the longest that does; `None` when
/// none does.
pub fn class_boat(basic: &Ini, class: &str) -> Option<(usize, usize)> {
    let lower = class.to_ascii_lowercase();
    let mut best: Option<(usize, (usize, usize))> = None;
    for s in &basic.sections {
        let Some(t) = s
            .name
            .strip_prefix("SUBMARINE")
            .and_then(|n| n.parse::<usize>().ok())
        else {
            continue;
        };
        let n = s.get_i64("NbVersion").unwrap_or(0).clamp(0, 32);
        for k in 0..n {
            let Some(name) = s.get(&format!("Name{k}")) else {
                continue;
            };
            let name = name.trim().to_ascii_lowercase();
            let version = s
                .get_i64(&format!("Version{k}"))
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(k as usize);
            if !name.is_empty()
                && lower.ends_with(&name)
                && best.is_none_or(|(l, _)| name.len() > l)
            {
                best = Some((name.len(), (t, version)));
            }
        }
    }
    best.map(|b| b.1)
}

/// The `[SUBMARINE_AMMO<n>]` section of boat `(type, version)` (its `Type` and `Version`).
pub fn ammo_section(basic: &Ini, boat: (usize, usize)) -> Option<&Section> {
    basic.sections.iter().find(|s| {
        s.name
            .strip_prefix("SUBMARINE_AMMO")
            .is_some_and(|n| n.parse::<u32>().is_ok())
            && s.get_i64("Type") == i64::try_from(boat.0).ok()
            && s.get_i64("Version") == i64::try_from(boat.1).ok()
    })
}

/// The year row of a `[SUBMARINE_AMMO<n>]` section for `year`: the last `Year<y>` at or
/// before it, else row 0.
pub fn year_row(section: &Section, year: i32) -> usize {
    let n = section.get_i64("NbYears").unwrap_or(8).clamp(1, 32) as usize;
    (0..n)
        .rev()
        .find(|y| {
            section
                .get_i64(&format!("Year{y}"))
                .is_some_and(|v| v <= i64::from(year))
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::ini::Comments;

    #[test]
    fn the_snorkel_mount_gives_the_cover_or_the_snorkel() {
        let eqp = b"[Equipment 1]\r\nNodeName=SNK\r\nLinkName=Cover\r\nStartDate=19380101\r\n\
            EndDate=19431231\r\n[Equipment 2]\r\nNodeName=SNK\r\nLinkName=Snorkel\r\n\
            StartDate=19440101\r\n[Equipment 3]\r\nNodeName=A01\r\nLinkName=Gun\r\n";
        let m = snorkel_mount(eqp).expect("dated");
        assert_eq!(m.snorkel.link, "Snorkel");
        assert_eq!(m.cover.as_deref(), Some("Cover"));
        assert!(!m.snorkel.holds(19_420_601) && m.snorkel.holds(19_440_601));
        assert_eq!(m.link(true).link, "Snorkel");
        assert_eq!(m.link(false).link, "Cover");
        assert_eq!(m.link(false).node, "SNK");
        // One undated snorkel: every date mounts it, nothing to choose.
        assert!(snorkel_mount(b"[E]\r\nNodeName=SNK\r\nLinkName=Snorkel\r\n").is_none());
        assert!(snorkel_mount(b"[E]\r\nNodeName=A01\r\nLinkName=Gun\r\n").is_none());
        // A dated one without a cover: none before its date.
        let late = snorkel_mount(b"[E]\r\nNodeName=SNK\r\nLinkName=S\r\nStartDate=19440101\r\n")
            .expect("dated");
        assert_eq!(late.link(false).link, "NULL");
        // One model in every period (a cover kept to the end), or no model at all: the
        // point never carries a snorkel to choose.
        let same = b"[E1]\r\nNodeName=SNK\r\nLinkName=Mask\r\nStartDate=19380101\r\n\
            EndDate=19430701\r\n[E2]\r\nNodeName=SNK\r\nLinkName=Mask\r\nStartDate=19430701\r\n";
        assert!(snorkel_mount(same).is_none());
        let none = b"[E1]\r\nNodeName=SNK\r\nLinkName=NULL\r\nStartDate=19380101\r\n";
        assert!(snorkel_mount(none).is_none());
    }

    const AMMO: &str = "[SUBMARINE_AMMO3]; VIIC\nType=1\nVersion=1\nNbYears=2\n\
        Year0=1939\nZ01_00=5 ; tower\nM01_00=1\nA01_00=8\nSnorkel_00=-1\nBatteries_00=1265\n\
        Hydrophone_00=1270\nRadar_00=-1\nDecoy_Launcher_00=-1\n\
        Year1=1942\nZ01_10=6\nM01_10=1\nA01_10=7\nA02_10=7\nRadar_10=1275\nHydrophone_10=1271\n\
        Decoy_Launcher_10=1284\n";

    #[test]
    fn class_boat_by_the_longest_name() {
        let basic = Ini::parse(
            b"[SUBMARINE1]\nNbVersion=3\nName0=VIIB\nName1=VIIC\nVersion1=1\nName2=VIIC41\nVersion2=2\n\
              [SUBMARINE3]\nNbVersion=1\nName0=XXI\n",
            Comments::Inline,
        );
        assert_eq!(class_boat(&basic, "SSTypeVIIC"), Some((1, 1)));
        assert_eq!(class_boat(&basic, "SSTypeVIIC41"), Some((1, 2)));
        assert_eq!(class_boat(&basic, "SSTypeXXI"), Some((3, 0)));
        assert_eq!(class_boat(&basic, "SSTypeIX"), None);
    }

    #[test]
    fn year_rows_of_the_data() {
        let ini = Ini::parse_str(AMMO, Comments::Inline);
        assert!(BoatFit::year_default(&ini, (1, 0), 1941).is_none());
        let f = BoatFit::year_default(&ini, (1, 1), 1941).unwrap();
        assert_eq!(f.tower, Some(5));
        assert_eq!(f.guns.get(&GunPos::A01), Some(&8));
        assert!(!f.guns.contains_key(&GunPos::A02));
        assert_eq!(f.get(Slot::Hydrophone), Some(1270));
        assert!(!f.has(Slot::Snorkel) && !f.has(Slot::Radar));
        let f = BoatFit::year_default(&ini, (1, 1), 1944).unwrap();
        assert_eq!((f.tower, f.get(Slot::Radar)), (Some(6), Some(1275)));
        assert_eq!(f.get(Slot::DecoyLauncher), Some(1284));
        // Before the first year: the first row.
        let f = BoatFit::year_default(&ini, (1, 1), 1930).unwrap();
        assert_eq!(f.tower, Some(5));
    }

    #[test]
    fn fitted_tower_picks_its_model() {
        let ini = Ini::parse_str(
            "[Z01]\nNbGuns=3\nIdx0=5\nDummy0=data/objects/Turm7c_1_hd\n\
             Idx1=8\nDummy1=data/objects/Turm7c_4_hd\nIdx2=12\nDummy2=NULL;\tdata/objects/T21\n\
             [S01]\nNbGuns=1\nIdx0=5\nDummy0=quad\n",
            Comments::Inline,
        );
        assert_eq!(tower_link(&ini, 12).as_deref(), Some("NULL"));
        assert_eq!(tower_link(&ini, 9), None);
        // The flak tower: its model, its heavy flak, every other position emptied.
        let fit = BoatFit {
            tower: Some(8),
            guns: [(GunPos::S01, 5)].into_iter().collect(),
            ..BoatFit::default()
        };
        let links: Vec<String> = fit
            .model_links(&ini)
            .into_iter()
            .map(|e| format!("{}={}", e.node, e.link))
            .collect();
        assert_eq!(
            links,
            [
                "Z01=data/objects/Turm7c_4_hd",
                "M01=NULL",
                "A01=NULL",
                "A02=NULL",
                "S01=quad",
                "S02=NULL",
                "S03=NULL"
            ]
        );
        assert!(BoatFit::default().model_links(&ini).is_empty());
    }

    #[test]
    fn keys_round_trip() {
        for s in Slot::ALL {
            assert_eq!(Slot::from_key(s.key()), Some(s));
        }
        for p in GunPos::ALL {
            assert_eq!(GunPos::from_key(&p.key().to_lowercase()), Some(p));
        }
        let mut f = BoatFit::default();
        f.set(Slot::Snorkel, Some(1262));
        assert!(f.has(Slot::Snorkel));
        f.set(Slot::Snorkel, None);
        assert!(!f.has(Slot::Snorkel));
    }
}
