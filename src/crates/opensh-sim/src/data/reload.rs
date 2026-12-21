//! The simulation's part of the debug mode's hot reload of the data
//! (`documentation/game/debug.md`, "Hot reload of the data"): which of its tables a changed
//! file belongs to, the tables read again from the changed files ([`DataReload::read`], on a
//! thread that may read files) and their application at a tick boundary
//! ([`DataReload::apply`], through `crate::debug::DebugCommand::DataChanged`).
//!
//! Units keep their state: positions, orders, damage, water, ammunition and contacts stay;
//! only the values read from the data change. A unit whose data-sized list would change
//! length keeps the table as it was, with a line in the report.

use std::sync::Arc;

use opensh_vfs::{Vfs, normalise};

use super::{CATEGORIES, UnitEntry, load_entry};
use crate::asw::{AswConfig, AswFit, AswLibrary};
use crate::damage::equipment::{BoatEquipment, HullArmour};
use crate::save::ListMismatch;
use crate::sensors::VisualConfig;
use crate::sensors::acoustic::AcousticConfig;
use crate::sensors::library::ElectronicsLibrary;
use crate::sensors::radar::RadarFamily;
use crate::sensors::warning::WarningFamily;
use crate::state::{ClassParams, SimState, UnitClass, UnitId};

/// The data set's damage zone table (normalised path).
const ZONES_CFG: &str = "data/zones.cfg";
/// The configuration files the sensors' constants come from (normalised paths): the
/// visual, hydrophone, sonar, radar and warning receiver families and the escorts'
/// constants (`VisualConfig`, `AcousticConfig`, `RadarFamily`, `WarningFamily`,
/// `AswConfig`).
const SENSOR_CFGS: [&str; 3] = [
    "data/cfg/sensors.cfg",
    "data/cfg/sim.cfg",
    "data/cfg/contacts.cfg",
];
/// The library folder whose sensor files hold the units' sensor records (normalised).
const LIBRARY_DIR: &str = "data/library/";
/// Most units a report line names; the rest are counted (*ours*).
const UNITS_NAMED: usize = 8;

/// A table of the simulation a hot reload applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SimTable {
    /// Unit class parameters: a unit folder's `.cfg` and `.sim`.
    UnitClasses,
    /// Damage zones: `Zones.cfg` and a unit folder's `.zon`.
    DamageZones,
    /// Sensors: a unit folder's `.sns`, the library's sensor files, the sensor constants
    /// (`Sensors.cfg`, `Sim.cfg`, `Contacts.cfg`).
    Sensors,
    /// The tuning values the profile derives from the data (the game reads them).
    Tuning,
}

impl SimTable {
    /// The table's name in the report.
    pub fn name(self) -> &'static str {
        match self {
            Self::UnitClasses => "unit classes",
            Self::DamageZones => "damage zones",
            Self::Sensors => "sensors",
            Self::Tuning => "tuning",
        }
    }
}

/// The simulation's table a changed data file (virtual path, any case) belongs to; `None`
/// when it belongs to none (the game's tables, or a file that needs a restart). The tuning
/// has no files of its own here: the game reads it again and compares.
pub fn sim_table(path: &str) -> Option<SimTable> {
    let key = normalise(path);
    if key == ZONES_CFG {
        return Some(SimTable::DamageZones);
    }
    if SENSOR_CFGS.contains(&key.as_str()) {
        return Some(SimTable::Sensors);
    }
    if is_sensor_library(&key) {
        return Some(SimTable::Sensors);
    }
    unit_dir(&key)?;
    match opensh_vfs::extension_of(&key).as_str() {
        "cfg" | "sim" => Some(SimTable::UnitClasses),
        "zon" => Some(SimTable::DamageZones),
        "sns" => Some(SimTable::Sensors),
        _ => None,
    }
}

/// A library file of sensor records (normalised path): `Sensors.dat`, `AI_Sensors.sim`...
fn is_sensor_library(key: &str) -> bool {
    key.strip_prefix(LIBRARY_DIR)
        .is_some_and(|name| !name.contains('/') && name.contains("sensor"))
}

/// The unit folder (normalised, with a trailing `/`) of a file directly in one
/// (`data/sea/<folder>/<file>`, also `submarine` and `air`); `None` otherwise.
fn unit_dir(path: &str) -> Option<String> {
    let key = normalise(path);
    let parts: Vec<&str> = key.split('/').collect();
    let [data, category, folder, _file] = parts.as_slice() else {
        return None;
    };
    let dir = format!("{data}/{category}");
    CATEGORIES
        .iter()
        .any(|(d, _)| d.eq_ignore_ascii_case(&dir))
        .then(|| format!("{dir}/{folder}/"))
}

/// The catalogue entry a loaded class came from: the cfg beside its model.
fn entry_of(class: &UnitClass) -> Option<UnitEntry> {
    let parts: Vec<&str> = class.model.split(['/', '\\']).collect();
    let [data, category, folder, _file] = parts.as_slice() else {
        return None;
    };
    let dir = format!("{data}/{category}");
    let kind = CATEGORIES
        .iter()
        .find(|(d, _)| d.eq_ignore_ascii_case(&dir))?
        .1;
    Some(UnitEntry {
        class_name: class.name.clone(),
        folder: (*folder).to_string(),
        cfg: opensh_vfs::sibling(&class.model, "cfg"),
        kind,
    })
}

/// A data-sized list of a class whose length the changed data would change, as the
/// units' lists are compared when a save is loaded on changed data: what, now, the data's.
fn class_list_change(old: &ClassParams, new: &ClassParams) -> Option<(&'static str, usize, usize)> {
    match (old, new) {
        (ClassParams::Submarine(a), ClassParams::Submarine(b)) => {
            (a.tube_mouths.len() != b.tube_mouths.len()).then_some((
                "torpedo tube mouths",
                a.tube_mouths.len(),
                b.tube_mouths.len(),
            ))
        }
        (ClassParams::Ship(_), ClassParams::Ship(_))
        | (ClassParams::Torpedo(_), ClassParams::Torpedo(_))
        | (ClassParams::Aircraft(_), ClassParams::Aircraft(_)) => None,
        // Another kind of unit: nothing of the unit's rows fits it.
        _ => Some(("kinds of unit", 1, 1)),
    }
}

/// One table's change: the files and the units it reaches.
#[derive(Debug, Clone, PartialEq)]
pub struct TableChange {
    /// The table.
    pub table: SimTable,
    /// The changed files (virtual paths).
    pub paths: Vec<String>,
    /// The units in play it changes (empty: the data set's constants, or a class no unit
    /// in play has).
    pub units: Vec<UnitId>,
}

/// A unit a table's change is refused for: one of its data-sized lists would change
/// length (the unit keeps the table as it was).
#[derive(Debug, Clone, PartialEq)]
pub struct Refused {
    /// The table.
    pub table: SimTable,
    /// The unit and its list: `saved` its length now, `data` the changed data's.
    pub list: ListMismatch,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let l = &self.list;
        write!(
            f,
            "{}: unit {} `{}` keeps the table as it was: {} {} now, {} in the changed data (`{}`)",
            self.table.name(),
            l.unit,
            l.name,
            l.saved,
            l.what,
            l.data,
            l.field
        )
    }
}

/// The sensors' constants of a data set.
#[derive(Debug, Clone)]
pub(crate) struct SensorConstants {
    visual: VisualConfig,
    acoustic: AcousticConfig,
    radar: RadarFamily,
    warning: WarningFamily,
    asw: AswConfig,
}

/// The simulation's tables read again from changed data files, to be applied at a tick
/// boundary ([`Self::apply`]; module docs).
#[derive(Debug, Clone, Default)]
pub struct DataReload {
    /// What changes, table by table.
    pub changes: Vec<TableChange>,
    /// The units a change is refused for.
    pub refused: Vec<Refused>,
    /// Classes by index with their new parameters.
    pub(crate) classes: Vec<(usize, ClassParams)>,
    /// The sensors' constants.
    pub(crate) constants: Option<SensorConstants>,
    /// The sensor and anti-submarine libraries.
    pub(crate) library: Option<Arc<AswLibrary>>,
    /// AI units' sensors (the hydrophone, the sonar, the radar and the eyes of the fit;
    /// its launchers are not taken: the racks keep their charges).
    pub(crate) fits: Vec<(UnitId, AswFit)>,
    /// The player's boats' zones and equipment, and their hull armour.
    pub(crate) zones: Vec<(UnitId, BoatEquipment, Option<HullArmour>)>,
    /// The tuning values the profile derives from the data (set by the game when they
    /// changed).
    pub tuning: Option<crate::tuning::Tuning>,
}

impl DataReload {
    /// Reads the simulation's tables that `changed` (virtual paths) touch again from `vfs`
    /// for the units of `state` (module docs). Reads files: call it off the simulation
    /// thread.
    pub fn read(vfs: &Vfs, state: &SimState, changed: &[String]) -> DataReload {
        let mut r = DataReload::default();
        let tabled: Vec<(SimTable, &String)> = changed
            .iter()
            .filter_map(|p| sim_table(p).map(|t| (t, p)))
            .collect();
        if tabled.is_empty() {
            return r;
        }
        let paths = |pick: &dyn Fn(SimTable, &str) -> bool| -> Vec<String> {
            tabled
                .iter()
                .filter(|(t, p)| pick(*t, &normalise(p)))
                .map(|(_, p)| (*p).clone())
                .collect()
        };
        let zones_cfg = paths(&|t, k| t == SimTable::DamageZones && k == ZONES_CFG);
        let constants = paths(&|t, k| t == SimTable::Sensors && SENSOR_CFGS.contains(&k));
        let library_files = paths(&|t, k| t == SimTable::Sensors && is_sensor_library(k));
        let live: Vec<UnitId> = state
            .ids()
            .filter(|id| {
                let u = &state.units[id.index()];
                !u.released && !u.removed
            })
            .collect();
        if !constants.is_empty() {
            r.constants = Some(SensorConstants::read(vfs, state));
            r.changes.push(TableChange {
                table: SimTable::Sensors,
                paths: constants,
                units: Vec::new(),
            });
        }
        if !library_files.is_empty() {
            r.library = Some(Arc::new(AswLibrary::load(vfs)));
        }
        let library = r
            .library
            .clone()
            .or_else(|| state.asw.library.clone())
            .unwrap_or_else(|| Arc::new(AswLibrary::load(vfs)));
        for (i, class) in state.classes.iter().enumerate() {
            let Some(dir) = unit_dir(&class.model) else {
                continue;
            };
            let own = |table: SimTable| paths(&|t, k| t == table && k.starts_with(&dir));
            let (class_files, zon, sns) = (
                own(SimTable::UnitClasses),
                own(SimTable::DamageZones),
                own(SimTable::Sensors),
            );
            let units: Vec<UnitId> = live
                .iter()
                .copied()
                .filter(|id| state.units[id.index()].class.0 as usize == i)
                .collect();
            let mut current = class.clone();
            if !class_files.is_empty() || !zon.is_empty() {
                r.read_class(
                    vfs,
                    state,
                    i,
                    &units,
                    [class_files.as_slice(), zon.as_slice()].concat(),
                );
                if let Some((_, p)) = r.classes.iter().find(|(c, _)| *c == i) {
                    current.params = p.clone();
                }
            }
            // The player's boats are the boats whose zones and equipment come from the data
            // (`crate::damage::load_equipment`); the others keep the stock table.
            let (players, ai): (Vec<UnitId>, Vec<UnitId>) =
                units.iter().partition(|id| state.units[id.index()].player);
            let zone_files = [zon.as_slice(), zones_cfg.as_slice()].concat();
            if !zone_files.is_empty()
                && !players.is_empty()
                && matches!(current.params, ClassParams::Submarine(_))
            {
                r.read_zones(vfs, state, &current, &players, zone_files);
            }
            // The AI units' sensors come from their fit; the player's from the boat's fit
            // (`crate::sensors::library`), which they keep.
            if !sns.is_empty() || !library_files.is_empty() {
                for &id in &ai {
                    let date = state.fit_date(id, state.asw.date);
                    r.fits.push((id, library.fit(vfs, &current, date)));
                }
                if !ai.is_empty() {
                    r.changes.push(TableChange {
                        table: SimTable::Sensors,
                        paths: [sns.as_slice(), library_files.as_slice()].concat(),
                        units: ai,
                    });
                }
            }
        }
        r
    }

    /// Class `i` read again from its files; refused for its units when a list of the class
    /// would change length.
    fn read_class(
        &mut self,
        vfs: &Vfs,
        state: &SimState,
        i: usize,
        units: &[UnitId],
        paths: Vec<String>,
    ) {
        let class = &state.classes[i];
        let loaded = entry_of(class)
            .ok_or_else(|| format!("{}: not a unit folder's class", class.model))
            .and_then(|e| load_entry(vfs, &e).map_err(|e| e.to_string()));
        let new = match loaded {
            Ok(new) => new,
            Err(e) => {
                tracing::warn!(
                    "hot reload: class `{}`: {e}; it keeps its values",
                    class.name
                );
                return;
            }
        };
        if let Some((what, now, data)) = class_list_change(&class.params, &new.params) {
            for &id in units {
                self.refused.push(Refused {
                    table: SimTable::UnitClasses,
                    list: ListMismatch {
                        unit: id.index(),
                        name: state.units[id.index()].name.clone(),
                        what,
                        field: format!("classes[{i}]"),
                        saved: now,
                        data,
                    },
                });
            }
            return;
        }
        self.classes.push((i, new.params));
        self.changes.push(TableChange {
            table: SimTable::UnitClasses,
            paths,
            units: units.to_vec(),
        });
    }

    /// The zones and equipment of boat class `class` read again for its `units`; refused
    /// for a unit whose damage lists would change length (the check a save loaded on
    /// changed data makes, `crate::save::unit_list_mismatches`).
    fn read_zones(
        &mut self,
        vfs: &Vfs,
        state: &SimState,
        class: &UnitClass,
        units: &[UnitId],
        paths: Vec<String>,
    ) {
        let equipment = match BoatEquipment::load(vfs, &class.name) {
            Ok(e) => e,
            Err(e) => {
                tracing::debug!("hot reload: zones of `{}`: {e}", class.name);
                return;
            }
        };
        let armour = HullArmour::load(vfs, &class.model);
        // The lists the changed zones give, compared with the units' own.
        let mut probe = state.clone();
        for &id in units {
            probe.damage.set_equipment(id, equipment.clone());
        }
        let mut doc = opensh_save::SaveDoc::new();
        crate::save::save(state, &mut doc);
        let mismatches = doc
            .get(crate::save::SIM_SECTION)
            .map(|sim| crate::save::unit_list_mismatches(&probe, sim))
            .unwrap_or_default();
        let mut fitted = Vec::new();
        for &id in units {
            let lists: Vec<&ListMismatch> = mismatches
                .iter()
                .filter(|m| m.unit == id.index() && m.field.contains(".damage."))
                .collect();
            if lists.is_empty() {
                self.zones.push((id, equipment.clone(), armour));
                fitted.push(id);
            }
            self.refused.extend(lists.into_iter().map(|m| Refused {
                table: SimTable::DamageZones,
                list: m.clone(),
            }));
        }
        if !fitted.is_empty() {
            self.changes.push(TableChange {
                table: SimTable::DamageZones,
                paths,
                units: fitted,
            });
        }
    }

    /// True when nothing is to be applied.
    pub fn is_empty(&self) -> bool {
        self.classes.is_empty()
            && self.constants.is_none()
            && self.library.is_none()
            && self.fits.is_empty()
            && self.zones.is_empty()
            && self.tuning.is_none()
    }

    /// The report's lines: each change (table, files, units) and each refusal, for the
    /// console and the log. `state` names the units.
    pub fn report(&self, state: &SimState) -> Vec<String> {
        let mut lines: Vec<String> = self
            .changes
            .iter()
            .map(|c| {
                let mut line = format!("{}: {}", c.table.name(), c.paths.join(", "));
                if !c.units.is_empty() {
                    line.push_str(&format!(" -> {}", units_text(state, &c.units)));
                }
                line
            })
            .collect();
        if self.tuning.is_some() {
            lines.push(format!(
                "{}: the values the profile derives from the data",
                SimTable::Tuning.name()
            ));
        }
        lines.extend(self.refused.iter().map(ToString::to_string));
        lines
    }

    /// Applies the tables to `state` (module docs); returns the report's lines of what was
    /// applied and refused, each also logged. A unit whose list no longer fits at this
    /// moment is refused here too.
    pub fn apply(&self, state: &mut SimState) -> Vec<String> {
        for (i, params) in &self.classes {
            if let Some(c) = state.classes.get_mut(*i) {
                c.params = params.clone();
            }
        }
        if let Some(c) = &self.constants {
            state.sensors.visual = c.visual;
            state.sensors.acoustic.config = c.acoustic.clone();
            state.sensors.radar.family = c.radar;
            state.sensors.warning.family = c.warning;
            state.asw.config = c.asw;
        }
        if let Some(lib) = &self.library {
            state.asw.library = Some(Arc::clone(lib));
        }
        for (id, fit) in &self.fits {
            state
                .sensors
                .acoustic
                .set_sets(*id, fit.hydrophone.clone(), fit.sonar.clone());
            if let Some(row) = state.asw.rows.get_mut(id.index()) {
                row.radar.clone_from(&fit.radar);
                row.eye = fit.eye.clone();
            }
        }
        let mut late = Vec::new();
        for (id, equipment, armour) in &self.zones {
            match state.damage.reload_equipment(*id, equipment) {
                Ok(_) => {
                    if let Some(a) = armour {
                        state.damage.set_hull_armour(*id, *a);
                    }
                }
                Err((what, now, data)) => late.push(Refused {
                    table: SimTable::DamageZones,
                    list: ListMismatch {
                        unit: id.index(),
                        name: state.units[id.index()].name.clone(),
                        what,
                        field: format!("damage.rows[{}]", id.index()),
                        saved: now,
                        data,
                    },
                }),
            }
        }
        if let Some(t) = &self.tuning {
            // As a start or load installs it: the data profile's pack defaults, then the
            // running game's pack-option overrides on top, so a reload keeps them.
            state.fidelity.pack_defaults = t.pack_defaults();
            state.set_tuning(t.with_pack_options(&state.fidelity));
        }
        let mut lines = self.report(state);
        lines.extend(late.iter().map(ToString::to_string));
        for line in &lines {
            tracing::info!("hot reload applied: {line}");
        }
        lines
    }
}

impl SensorConstants {
    /// The sensors' constants of `vfs` (the electronics library of `state` for the warning
    /// receivers).
    fn read(vfs: &Vfs, state: &SimState) -> Self {
        let empty = ElectronicsLibrary::default();
        let lib = state.sensors.electronics.as_deref().unwrap_or(&empty);
        Self {
            visual: VisualConfig::load(vfs),
            acoustic: AcousticConfig::load(vfs),
            radar: RadarFamily::load(vfs),
            warning: WarningFamily::load(vfs, lib),
            asw: AswConfig::load(vfs),
        }
    }
}

/// `units` as a report names them: count, then number and name (the first
/// [`UNITS_NAMED`], then how many more).
fn units_text(state: &SimState, units: &[UnitId]) -> String {
    let mut named: Vec<String> = units
        .iter()
        .take(UNITS_NAMED)
        .map(|id| {
            let name = state.units.get(id.index()).map_or("", |u| u.name.as_str());
            format!("{} `{name}`", id.0)
        })
        .collect();
    if units.len() > UNITS_NAMED {
        named.push(format!("and {} more", units.len() - UNITS_NAMED));
    }
    let noun = if units.len() == 1 { "unit" } else { "units" };
    format!("{} {noun}: {}", units.len(), named.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_files_are_grouped_by_the_simulation_tables() {
        let t = |p: &str| sim_table(p);
        assert_eq!(t("data/Sea/NDD_X/NDD_X.cfg"), Some(SimTable::UnitClasses));
        assert_eq!(t(r"Data\Submarine\B\B.SIM"), Some(SimTable::UnitClasses));
        assert_eq!(t("data/Air/P/P.sim"), Some(SimTable::UnitClasses));
        assert_eq!(t("data/Sea/NDD_X/NDD_X.zon"), Some(SimTable::DamageZones));
        assert_eq!(t("data/Zones.cfg"), Some(SimTable::DamageZones));
        assert_eq!(t("data/Sea/NDD_X/NDD_X.sns"), Some(SimTable::Sensors));
        assert_eq!(t("data/Cfg/Sensors.cfg"), Some(SimTable::Sensors));
        assert_eq!(t("data/Cfg/Sim.cfg"), Some(SimTable::Sensors));
        assert_eq!(t("data/Library/AI_Sensors.dat"), Some(SimTable::Sensors));
        assert_eq!(t("data/Library/Sensors.sim"), Some(SimTable::Sensors));
        // Models, textures, missions and other library files are not the simulation's.
        assert_eq!(t("data/Sea/NDD_X/NDD_X.dat"), None);
        assert_eq!(t("data/Sea/NDD_X/NDD_X_T01.tga"), None);
        assert_eq!(t("data/Sea/NDD_X/sub/deeper.cfg"), None);
        assert_eq!(t("data/Library/particles.dat"), None);
        assert_eq!(t("data/SingleMissions/M/M.mis"), None);
        assert_eq!(t("data/Cfg/Basic.cfg"), None);
    }

    #[test]
    fn a_loaded_class_names_its_unit_folder_and_cfg() {
        let class = UnitClass {
            name: "DDX".into(),
            model: "data/Sea/NDD_X/NDD_X.dat".into(),
            params: ClassParams::Ship(Default::default()),
        };
        let e = entry_of(&class).unwrap();
        assert_eq!(e.cfg, "data/Sea/NDD_X/NDD_X.cfg");
        assert_eq!(
            (e.folder.as_str(), e.kind),
            ("NDD_X", crate::UnitKind::Ship)
        );
        assert_eq!(unit_dir(&class.model).as_deref(), Some("data/sea/ndd_x/"));
        let torpedo = UnitClass {
            model: "data/Library/Torpedo.dat".into(),
            ..class
        };
        assert!(entry_of(&torpedo).is_none());
    }

    /// A boat's changed zones take their new values while her damage stays; an equipment
    /// list of another length is refused for her, nothing changed.
    #[test]
    fn a_boats_zones_change_and_her_damage_stays() {
        use crate::crew::Compartment;
        use crate::physics::{HullDims, ShipParams, SubmarineParams};
        use crate::state::{Body, Side, UnitKind};
        let mut st = SimState::new(3);
        let class = st.add_class(UnitClass {
            name: "TestBoat".into(),
            model: String::new(),
            params: ClassParams::Submarine(SubmarineParams {
                ship: ShipParams {
                    hull: HullDims {
                        length: 67.0,
                        beam: 6.2,
                        draught: 4.7,
                    },
                    mass: 7.7e5,
                    ..ShipParams::default()
                },
                submerged_mass: 8.7e5,
                ..SubmarineParams::default()
            }),
        });
        let id = st.spawn(
            "Boat",
            UnitKind::Submarine,
            Side::Axis,
            class,
            false,
            Body::default(),
        );
        let room = Compartment::CommandRoom;
        st.damage.set_location_damage(id, room, 0.5);
        let mut stronger = BoatEquipment::type_vii();
        for z in &mut stronger.compartments {
            z.hit_points *= 2.0;
        }
        let reload = DataReload {
            zones: vec![(id, stronger.clone(), None)],
            changes: vec![TableChange {
                table: SimTable::DamageZones,
                paths: vec!["data/Zones.cfg".into()],
                units: vec![id],
            }],
            ..DataReload::default()
        };
        let lines = reload.apply(&mut st);
        assert_eq!(lines, ["damage zones: data/Zones.cfg -> 1 unit: 0 `Boat`"]);
        // The same damage against twice the hit points: half the share.
        assert!((st.damage.location_damage(id, room) - 0.25).abs() < 1e-12);
        // One item fewer: refused, the zones as they were.
        let mut fewer = stronger.clone();
        fewer.items.pop();
        for z in &mut fewer.compartments {
            z.hit_points *= 4.0;
        }
        let n = stronger.items.len();
        assert_eq!(
            st.damage.reload_equipment(id, &fewer),
            Err(("equipment items", n, n - 1))
        );
        let lines = DataReload {
            zones: vec![(id, fewer, None)],
            ..DataReload::default()
        }
        .apply(&mut st);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("keeps the table as it was"), "{lines:?}");
        assert!((st.damage.location_damage(id, room) - 0.25).abs() < 1e-12);
    }

    /// A reloaded tuning keeps the running game's pack-option overrides: an option the
    /// player turned off stays off, its values neutral.
    #[test]
    fn a_reloaded_tuning_keeps_the_pack_option_overrides() {
        use crate::fidelity::Switch;
        use crate::tuning::Tuning;
        let shipped = Tuning::ship(
            Tuning {
                equipment_repair_factor: 60.0,
                ..Tuning::default()
            },
            &Default::default(),
        );
        assert!(shipped.offers(Switch::PackRepairTime));
        let mut st = SimState::new(1);
        st.fidelity.set(Switch::PackRepairTime, false);
        DataReload {
            tuning: Some(shipped.clone()),
            ..DataReload::default()
        }
        .apply(&mut st);
        assert_eq!(
            st.fidelity.pack_defaults.get(&Switch::PackRepairTime),
            Some(&true)
        );
        assert_eq!(
            st.tuning.equipment_repair_factor,
            Tuning::default().equipment_repair_factor,
            "the override stays: off, neutral"
        );
        // Without an override the shipped state.
        st.fidelity.overrides.clear();
        DataReload {
            tuning: Some(shipped.clone()),
            ..DataReload::default()
        }
        .apply(&mut st);
        assert_eq!(st.tuning, shipped);
    }

    #[test]
    fn a_class_whose_tube_list_changes_length_is_refused() {
        let boat = |n: usize| {
            ClassParams::Submarine(crate::physics::SubmarineParams {
                tube_mouths: vec![None; n].into_boxed_slice(),
                ..Default::default()
            })
        };
        assert_eq!(class_list_change(&boat(4), &boat(4)), None);
        assert_eq!(
            class_list_change(&boat(4), &boat(5)),
            Some(("torpedo tube mouths", 4, 5))
        );
        assert!(class_list_change(&boat(4), &ClassParams::Ship(Default::default())).is_some());
    }
}
