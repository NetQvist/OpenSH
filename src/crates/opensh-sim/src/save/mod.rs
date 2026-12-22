//! The simulation's part of a patrol save (`documentation/saves.md`,
//! "Patrol saves").
//!
//! [`save`] writes the whole running state as the save's `sim` section, one JSON object:
//! `tick` and `seed` (which together are the position of every random stream), `classes`
//! (the unit classes by their data names, in the order the units refer to them), `units`
//! (every unit ever spawned, in spawn order, removed and sunk ones included, so the save's
//! unit numbers are the restored state's), `realism`, `fidelity` (the fidelity setting),
//! `tunables` (the run's tunable overrides, only when there are any), `detail` and one
//! member per system table ([`SUBSYSTEMS`]). Each system's state type derives `serde::Serialize` and
//! `serde::Deserialize`; the save never dumps memory.
//!
//! [`restore`] reads a save into the same scenario rebuilt from its source (the mission
//! file, the built-in scenario or the campaign patrol start, with the save's seed): classes
//! that came later are loaded by name (ships, boats and aircraft through the unit
//! catalogue, torpedoes from the boats' loads or the torpedo library), units spawned later
//! are spawned and fitted again (guns, sensors, aircraft stores, fire zones, keel) and then
//! every table is loaded *in place* over the rebuilt one ([`opensh_save::load_into`]):
//! fields marked `#[serde(skip)]` (parameters, shared tables and caches the spawn and the
//! data set) keep the rebuilt values. The restored state then runs on exactly as the saved
//! one would have.
//!
//! Before any table loads, every unit's lists whose length the data sets ([`UNIT_LISTS`]:
//! compartments, equipment items, flotation and burn zones, gun mounts, torpedo tubes and
//! storage slots, aircraft parts) are compared with the rebuilt ones
//! ([`unit_list_mismatches`]): an in-place load would cut or grow such a list against the
//! data the rebuild set beside it, so a save made with other data there is refused with a
//! report naming the unit, the list and both lengths, never loaded into an index fault.
//!
//! **Adding a subsystem's state** (the hook for new systems): derive
//! `serde::Serialize, serde::Deserialize` with `#[serde(default)]` on the system's state
//! types, mark every field that the spawn or the data sets and that never changes
//! afterwards `#[serde(skip)]` (it keeps the rebuilt value), then add one line
//! `"<name>" => <field>` to the `subsystems!` list below; a list in its per-unit rows whose
//! length the data sets also gets a line in [`UNIT_LISTS`]. [`differences`] in a test shows
//! any field that does not come back; [`round_trip`] checks one table.

use std::fmt::Debug;

use opensh_save::{Map, SaveDoc, SaveError, Value, json};
use opensh_vfs::Vfs;
use serde::{Deserialize, Serialize};

use crate::data::UnitCatalog;
use crate::state::{Body, ClassId, ClassParams, Side, SimState, UnitClass, UnitId, UnitKind};
use crate::time::Tick;

/// The save's section of the simulation.
pub const SIM_SECTION: &str = "sim";

/// The members of the subsystem tables in the `sim` section and the [`SimState`] fields.
/// One line per subsystem; the field's type derives `Serialize` and `Deserialize`.
macro_rules! subsystems {
    ($($name:literal => $field:ident),* $(,)?) => {
        /// The subsystems saved (members of the `sim` section).
        pub const SUBSYSTEMS: &[&str] = &[$($name),*];

        fn save_subsystems(state: &SimState, sim: &mut Map<String, Value>) {
            $( sim.insert($name.into(), json::to_value(&state.$field)); )*
        }

        fn load_subsystems(state: &mut SimState, sim: &Value) -> Result<(), SaveError> {
            $( opensh_save::read_member_into(sim, SIM_SECTION, $name, &mut state.$field)?; )*
            Ok(())
        }

        /// The table `name` of `state` as the save writes it (`None`: no such member).
        fn subsystem_value(state: &SimState, name: &str) -> Option<Value> {
            match name {
                $( $name => Some(json::to_value(&state.$field)), )*
                _ => None,
            }
        }

        /// The subsystem fields whose debug text differs between `a` and `b`, each with
        /// its first differing line.
        fn subsystem_differences(a: &SimState, b: &SimState, out: &mut Vec<String>) {
            $( if let Some(d) = debug_diff(&a.$field, &b.$field) {
                out.push(format!("{}: {d}", stringify!($field)));
            } )*
        }
    };
}

subsystems! {
    "physics" => physics,
    "supplies" => supplies,
    "sea" => sea,
    "seabed" => seabed,
    "avoid" => avoid,
    "collisions" => collisions,
    "weapons" => weapons,
    "tdc" => tdc,
    "sensors" => sensors,
    "crew" => crew,
    "weather" => weather,
    "ai" => ai,
    "convoy" => convoy,
    "air" => air,
    "fire" => fire,
    "hazards" => hazards,
    "damage" => damage,
    "guns" => guns,
    "land" => land,
    "searchlights" => searchlights,
    "fittings" => fittings,
    "asw" => asw,
    "detail" => detail,
}

/// The `sim` section's head: the tick, the seed, the table sizes and the mission origin.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Head {
    tick: Tick,
    seed: u64,
    origin: Option<opensh_core::coords::WorldPos>,
}

/// A unit class: by its data name, its kind and its model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedClass {
    name: String,
    kind: UnitKind,
    #[serde(default)]
    model: String,
}

/// A unit's registry entry and body (the fields that change after spawning; the deck
/// cargo follows from the cargo on the fit).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedUnit {
    name: String,
    kind: UnitKind,
    side: Side,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    country: Option<String>,
    class: ClassId,
    #[serde(default)]
    player: bool,
    #[serde(default)]
    alive: bool,
    #[serde(default)]
    spawned: Tick,
    #[serde(default)]
    removed: bool,
    #[serde(default)]
    released: bool,
    #[serde(default)]
    loadout: Option<String>,
    #[serde(default)]
    cargo: Option<i64>,
    #[serde(default)]
    cargo_ext: Option<i64>,
    #[serde(default)]
    docked: bool,
    #[serde(default)]
    fit_date: Option<u32>,
    body: Body,
}

/// Writes the simulation into `doc` (the `sim` section; header is the caller's,
/// `opensh_save::compose`).
pub fn save(state: &SimState, doc: &mut SaveDoc) {
    let mut sim = Map::new();
    let head = Head {
        tick: state.tick,
        seed: state.seed,
        origin: state.mission_origin,
    };
    if let Value::Object(h) = json::to_value(&head) {
        sim.extend(h);
    }
    let classes: Vec<SavedClass> = state
        .classes
        .iter()
        .map(|c| SavedClass {
            name: c.name.clone(),
            kind: class_kind(c),
            model: c.model.clone(),
        })
        .collect();
    sim.insert("classes".into(), json::to_value(&classes));
    let units: Vec<SavedUnit> = state
        .units
        .iter()
        .zip(&state.bodies)
        .map(|(u, body)| SavedUnit {
            name: u.name.clone(),
            kind: u.kind,
            side: u.side,
            country: u.country.as_deref().map(str::to_string),
            class: u.class,
            player: u.player,
            alive: u.alive,
            spawned: u.spawned,
            removed: u.removed,
            released: u.released,
            loadout: u.loadout.clone(),
            cargo: u.cargo,
            cargo_ext: u.cargo_ext,
            docked: u.docked,
            fit_date: u.fit_date,
            body: *body,
        })
        .collect();
    sim.insert("units".into(), json::to_value(&units));
    sim.insert("realism".into(), json::to_value(&state.realism));
    sim.insert("fidelity".into(), json::to_value(&state.fidelity));
    // Overrides only when the run has some: an untuned save stays as it was.
    if !state.tunables.is_empty() {
        sim.insert("tunables".into(), json::to_value(&state.tunables));
    }
    // The mission script: `null` when the scenario has none.
    sim.insert(
        "mission".into(),
        state.mission.as_deref().map_or(Value::Null, json::to_value),
    );
    save_subsystems(state, &mut sim);
    doc.put_value(SIM_SECTION, Value::Object(sim));
}

/// The kind of units a class makes.
fn class_kind(c: &UnitClass) -> UnitKind {
    match c.params {
        ClassParams::Ship(_) => UnitKind::Ship,
        ClassParams::Submarine(_) => UnitKind::Submarine,
        ClassParams::Torpedo(_) => UnitKind::Torpedo,
        ClassParams::Aircraft(_) => UnitKind::Aircraft,
    }
}

/// What [`restore`] needs besides the save: the data (to load the classes of units that
/// joined after the start) and the date (`YYYYMMDD`) their guns, sensors and stores are
/// fitted for.
#[derive(Debug, Clone, Copy)]
pub struct RestoreData<'a> {
    /// The data.
    pub vfs: &'a Vfs,
    /// The data's unit catalogue.
    pub catalog: &'a UnitCatalog,
    /// The fitting date of units spawned after the start (`YYYYMMDD`).
    pub date: u32,
}

fn mismatch(what: String) -> SaveError {
    SaveError::Restore(what)
}

fn needs_data(what: &str) -> SaveError {
    mismatch(format!(
        "`{what}` joined after the start and no data was given to load it"
    ))
}

/// Restores a save into `state`, the save's scenario rebuilt from its source with the
/// save's seed and not yet run (module docs). `data` loads and fits what joined after the
/// start; without it such a save is refused. On an error `state` is left half-restored and
/// must be dropped.
pub fn restore(
    state: &mut SimState,
    doc: &SaveDoc,
    data: Option<&RestoreData>,
) -> Result<(), SaveError> {
    restore_in_step(state, doc, data)?;
    // What a loaded game re-makes on purpose (`SimState::apply_load_resets`).
    state.apply_load_resets();
    Ok(())
}

/// [`restore`] for a load that goes on in step with the running game it was saved from (a
/// multiplayer resync): the state exactly as saved, without what a loaded game
/// re-makes ([`SimState::apply_load_resets`]: the sweeping beams and the crush-depth spread
/// are saved for this), so the machine that loads it and the one that saved it stay equal.
pub fn restore_in_step(
    state: &mut SimState,
    doc: &SaveDoc,
    data: Option<&RestoreData>,
) -> Result<(), SaveError> {
    let sim = doc.require(SIM_SECTION)?;
    let head: Head = json::from_value(sim).map_err(|e| SaveError::field(SIM_SECTION, e))?;
    if head.seed != state.seed {
        return Err(mismatch(format!(
            "the scenario was rebuilt with seed {}, the save has {}",
            state.seed, head.seed
        )));
    }
    if state.tick.0 != 0 {
        return Err(mismatch("the scenario has already run".into()));
    }
    let classes: Vec<SavedClass> = opensh_save::read_member(sim, SIM_SECTION, "classes")?;
    let units: Vec<SavedUnit> = opensh_save::read_member(sim, SIM_SECTION, "units")?;
    restore_classes(state, &classes, data)?;
    restore_units(state, &units, data)?;
    // Every unit is spawned and fitted from the data now: its data-sized lists must have
    // the saved lengths before any table loads in place.
    let lists = unit_list_mismatches(state, sim);
    if !lists.is_empty() {
        return Err(mismatch(list_report(&lists)));
    }
    // The units' `player` flags were loaded in place.
    state.refresh_player();
    state.tick = head.tick;
    opensh_save::read_member_into(sim, SIM_SECTION, "realism", &mut state.realism)?;
    load_settings(state, sim)?;
    load_mission(state, sim)?;
    let rows = row_counts(state);
    load_subsystems(state, sim)?;
    check_row_counts(state, &rows)?;
    release_loaded(state);
    // The sides of the day the save was made on (a save from before the units followed
    // their countries holds others).
    crate::sides::settle(state);
    Ok(())
}

/// The fidelity setting and the tunable overrides: as saved, the defaults (Faithful, no
/// overrides) where the save has no such member.
fn load_settings(state: &mut SimState, sim: &Value) -> Result<(), SaveError> {
    state.fidelity = match sim.get("fidelity") {
        Some(_) => opensh_save::read_member(sim, SIM_SECTION, "fidelity")?,
        None => Default::default(),
    };
    state.tunables = match sim.get("tunables") {
        Some(_) => opensh_save::read_member(sim, SIM_SECTION, "tunables")?,
        None => Default::default(),
    };
    Ok(())
}

/// The mission script, loaded in place into the rebuilt one (`null`: none).
fn load_mission(state: &mut SimState, sim: &Value) -> Result<(), SaveError> {
    let saved = opensh_save::member(sim, SIM_SECTION, "mission")?;
    if saved.is_null() {
        state.mission = None;
        return Ok(());
    }
    let script = state.mission.get_or_insert_with(Box::default);
    json::load_into(&mut **script, saved).map_err(|e| SaveError::field("sim.mission", e))
}

/// The lengths of the per-unit tables of the rebuilt state, which the save must have too
/// ([`check_row_counts`]).
fn row_counts(state: &SimState) -> Vec<(&'static str, usize)> {
    let s = state;
    vec![
        ("physics", s.physics.row_count()),
        ("tdc", s.tdc.row_count()),
        ("damage", s.damage.row_count()),
        ("fire", s.fire.row_count()),
        ("guns", s.guns.row_count()),
        ("air", s.air.row_count()),
        ("asw", s.asw.row_count()),
        ("seabed", s.seabed.row_count()),
    ]
}

/// Refuses a save whose per-unit tables have other lengths than the rebuilt scenario's
/// (the in-place load cut or grew them).
fn check_row_counts(state: &SimState, before: &[(&str, usize)]) -> Result<(), SaveError> {
    for ((name, was), (_, now)) in before.iter().zip(row_counts(state)) {
        if *was != now {
            return Err(mismatch(format!(
                "`sim.{name}` has {now} rows, the scenario {was}"
            )));
        }
    }
    Ok(())
}

/// A per-unit list whose length the data sets: one item per compartment, equipment item,
/// zone, mount, tube or slot of the unit's class and fit. The game indexes it
/// beside the data the rebuild sets (`#[serde(skip)]` fields), so its saved length must be
/// the rebuilt one.
#[derive(Debug, Clone, Copy)]
pub struct UnitList {
    /// The subsystem member (`sim.<table>`).
    pub table: &'static str,
    /// The table's member holding one row per unit.
    pub rows: &'static str,
    /// The list inside a row: members, `.`-separated (`flood.rate`).
    pub path: &'static str,
    /// What the list counts, for the report.
    pub what: &'static str,
}

const fn list(
    table: &'static str,
    rows: &'static str,
    path: &'static str,
    what: &'static str,
) -> UnitList {
    UnitList {
        table,
        rows,
        path,
        what,
    }
}

/// Every per-unit list the restore compares ([`unit_list_mismatches`]). Lists that grow and
/// shrink in play (holes, pending hits, contacts, tracks, reload queues, the stores an
/// aircraft still carries) are not here: their saved length is the state's own. Nor are an
/// escort's depth-charge launchers: they are saved whole and load as saved over the rebuilt
/// fit. Sensors and fittings keep no data-sized list in their rows (their sets are fitted
/// again and not saved, their arrays have fixed sizes).
pub const UNIT_LISTS: &[UnitList] = &[
    list("damage", "rows", "flooded", "compartments"),
    list("damage", "rows", "inflow", "compartments"),
    list("damage", "rows", "capacity", "compartments"),
    list("damage", "rows", "leak", "compartments"),
    list("damage", "rows", "breach", "compartments"),
    list("damage", "rows", "zone_damage", "compartments"),
    list("damage", "rows", "hole", "compartments"),
    list("damage", "rows", "destroyed", "compartments"),
    list("damage", "rows", "flood_level", "compartments"),
    list("damage", "rows", "item_damage", "equipment items"),
    list("damage", "rows", "item_destroyed", "equipment items"),
    list("damage", "rows", "item_status", "equipment items"),
    list("damage", "rows", "flood.rate", "compartments"),
    list("damage", "rows", "flood.bulkheads", "bulkheads"),
    list("damage", "rows", "flood.zones", "flotation zones"),
    list("fire", "rows", "damage", "burn zones"),
    list("fire", "rows", "fires", "burn zones"),
    list("fire", "rows", "cooked", "burn zones"),
    list("fire", "rows", "effects_done", "burn zones"),
    list("guns", "rows", "mounts", "gun mounts"),
    list("air", "rows", "parts", "aircraft parts"),
    list("weapons", "launchers", "tubes", "torpedo tubes"),
    list("weapons", "launchers", "fore_reserve", "bow storage slots"),
    list("weapons", "launchers", "aft_reserve", "stern storage slots"),
    list(
        "weapons",
        "launchers",
        "fore_external",
        "fore deck storage slots",
    ),
    list(
        "weapons",
        "launchers",
        "aft_external",
        "aft deck storage slots",
    ),
];

/// A unit whose saved list has another length than the rebuilt scenario's
/// ([`unit_list_mismatches`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListMismatch {
    /// The unit's number.
    pub unit: usize,
    /// The unit's name.
    pub name: String,
    /// What the list counts ([`UnitList::what`]).
    pub what: &'static str,
    /// The saved member (`sim.damage.rows[3].flooded`).
    pub field: String,
    /// Its length in the save.
    pub saved: usize,
    /// Its length in the rebuilt scenario (the data now).
    pub data: usize,
}

impl std::fmt::Display for ListMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "unit {} `{}`: {} {} in the save, {} in the data (`{}`)",
            self.unit, self.name, self.saved, self.what, self.data, self.field
        )
    }
}

/// Most mismatches a refusal lists; the rest are counted (*ours*).
pub const LIST_REPORT_MAX: usize = 8;

/// The refusal's text for `lists` (not empty): the first [`LIST_REPORT_MAX`], then how many
/// more.
pub fn list_report(lists: &[ListMismatch]) -> String {
    let mut text = String::from("the units' lists do not fit the data: ");
    let shown: Vec<String> = lists
        .iter()
        .take(LIST_REPORT_MAX)
        .map(ToString::to_string)
        .collect();
    text.push_str(&shown.join("; "));
    if lists.len() > LIST_REPORT_MAX {
        text.push_str(&format!("; and {} more", lists.len() - LIST_REPORT_MAX));
    }
    text
}

/// The lists of [`UNIT_LISTS`] whose length in the saved `sim` section differs from the
/// rebuilt `state`'s, one per unit and kind of list (the first member that differs), in unit
/// order. `state` holds every unit of the save (restored and fitted from the data, tables not
/// yet loaded). Compared where both the saved and the rebuilt row hold the list; a unit
/// released in the save is left out (its lists were freed), and so is a saved list left
/// empty (a released unit's mounts) and a unit beyond either table (the row counts are
/// checked apart).
pub fn unit_list_mismatches(state: &SimState, sim: &Value) -> Vec<ListMismatch> {
    let mut out: Vec<ListMismatch> = Vec::new();
    let mut tables: Vec<&str> = UNIT_LISTS.iter().map(|l| l.table).collect();
    tables.dedup();
    for table in tables {
        let Some(saved) = sim.get(table) else {
            continue;
        };
        let Some(built) = subsystem_value(state, table) else {
            continue;
        };
        for l in UNIT_LISTS.iter().filter(|l| l.table == table) {
            let (Some(saved_rows), Some(built_rows)) = (
                saved.get(l.rows).and_then(Value::as_array),
                built.get(l.rows).and_then(Value::as_array),
            ) else {
                continue;
            };
            for (i, (s, b)) in saved_rows.iter().zip(built_rows).enumerate() {
                if state.units.get(i).is_none_or(|u| u.released) {
                    continue;
                }
                let at = |row: &Value| -> Option<usize> {
                    let mut v = row;
                    for key in l.path.split('.') {
                        v = v.get(key)?;
                    }
                    v.as_array().map(Vec::len)
                };
                let (Some(saved_len), Some(data_len)) = (at(s), at(b)) else {
                    continue;
                };
                if saved_len == data_len || saved_len == 0 {
                    continue;
                }
                if out.iter().any(|m| m.unit == i && m.what == l.what) {
                    continue;
                }
                out.push(ListMismatch {
                    unit: i,
                    name: state.units[i].name.clone(),
                    what: l.what,
                    field: format!("{SIM_SECTION}.{table}.{}[{i}].{}", l.rows, l.path),
                    saved: saved_len,
                    data: data_len,
                });
            }
        }
    }
    out.sort_by_key(|m| m.unit);
    out
}

/// Frees the rows of the released units in a restored state, which the rebuild filled
/// again and the save left empty or did not hold (the sets and fits from the data); the
/// same rows as in the state that was saved. A save from before the release
/// ([`crate::state::UnitInfo::released`] absent) kept every removed unit whole: the units removed then
/// that no script can bring back are released now; so are the land sites out of play.
fn release_loaded(state: &mut SimState) {
    let script = state.mission.as_deref();
    let (flagged, removed): (Vec<UnitId>, Vec<UnitId>) = state
        .ids()
        .filter(|id| {
            let u = &state.units[id.index()];
            u.released || (u.removed && !u.player)
        })
        .partition(|id| state.units[id.index()].released);
    let old: Vec<UnitId> = removed
        .into_iter()
        .filter(|&id| !script.is_some_and(|s| s.may_return(id)))
        .collect();
    for id in flagged {
        state.release_rows(id);
    }
    state.release_units(&old);
    // The land sites out of play (a save from before their release kept them whole).
    crate::land::release_removed(state);
}

fn restore_classes(
    state: &mut SimState,
    saved: &[SavedClass],
    data: Option<&RestoreData>,
) -> Result<(), SaveError> {
    let n = saved.len();
    if state.classes.len() > n {
        return Err(mismatch(format!(
            "the scenario has {} unit classes at its start, the save only {n}",
            state.classes.len()
        )));
    }
    for (i, c) in saved.iter().enumerate() {
        if let Some(have) = state.classes.get(i) {
            if !have.name.eq_ignore_ascii_case(&c.name) || class_kind(have) != c.kind {
                return Err(mismatch(format!(
                    "unit class {i} is `{}` in the save but `{}` in the scenario",
                    c.name, have.name
                )));
            }
            continue;
        }
        let data = data.ok_or_else(|| needs_data(&c.name))?;
        let class = load_class(state, &c.name, c.kind, &c.model, data)?;
        let id = if c.kind == UnitKind::Submarine {
            let year = i32::try_from(data.date / 10_000).unwrap_or(0);
            crate::mission::add_class_with_fit(state, class, &mut |c| {
                crate::mission::submarine_fit(data.vfs, c, year)
            })
        } else {
            state.add_class(class)
        };
        debug_assert_eq!(id.0 as usize, i);
    }
    if let Some(data) = data {
        crate::mission::script_class_figures(data.vfs, data.catalog, state);
    }
    Ok(())
}

/// The class `name` of `kind`: a torpedo from the boats' loads (same name and model) or
/// the torpedo library, anything else through the unit catalogue.
fn load_class(
    state: &SimState,
    name: &str,
    kind: UnitKind,
    model: &str,
    data: &RestoreData,
) -> Result<UnitClass, SaveError> {
    let class = if kind == UnitKind::Torpedo {
        match state
            .weapons
            .torpedo_kinds()
            .find(|c| c.name == name && c.model == model)
        {
            Some(c) => Ok(c.clone()),
            None => data.catalog.torpedo_class(data.vfs, name),
        }
    } else {
        data.catalog.load(data.vfs, name)
    };
    let class = class.map_err(|e| mismatch(format!("unit class `{name}`: {e}")))?;
    if class_kind(&class) != kind {
        return Err(mismatch(format!(
            "unit class `{name}` is not a {} in this data",
            kind_name(kind)
        )));
    }
    Ok(class)
}

fn kind_name(kind: UnitKind) -> &'static str {
    match kind {
        UnitKind::Submarine => "submarine",
        UnitKind::Ship => "ship",
        UnitKind::Torpedo => "torpedo",
        UnitKind::Aircraft => "aircraft",
    }
}

fn restore_units(
    state: &mut SimState,
    saved: &[SavedUnit],
    data: Option<&RestoreData>,
) -> Result<(), SaveError> {
    let n = saved.len();
    if state.units.len() > n {
        return Err(mismatch(format!(
            "the scenario has {} units at its start, the save only {n}",
            state.units.len()
        )));
    }
    let first_new = state.units.len();
    let mut fitted = Vec::new();
    // Units of the rebuilt scenario the save has with a fit of another date.
    let mut refitted = Vec::new();
    for (i, u) in saved.iter().enumerate() {
        if u.class.0 as usize >= state.classes.len() {
            return Err(SaveError::Bad {
                section: "sim.units".into(),
                key: format!("[{i}].class"),
                value: u.class.0.to_string(),
            });
        }
        if i < first_new {
            if state.units[i].class != u.class {
                return Err(mismatch(format!(
                    "unit {i} is of class `{}` in the save but `{}` in the scenario",
                    state.classes[u.class.0 as usize].name,
                    state.classes[state.units[i].class.0 as usize].name
                )));
            }
            if state.units[i].fit_date != u.fit_date {
                state.units[i].fit_date = u.fit_date;
                refitted.push(UnitId(i as u32));
            }
        } else {
            let id = state.spawn(u.name.clone(), u.kind, u.side, u.class, u.player, u.body);
            let unit = &mut state.units[id.index()];
            unit.loadout.clone_from(&u.loadout);
            unit.cargo = u.cargo;
            unit.cargo_ext = u.cargo_ext;
            unit.fit_date = u.fit_date;
            if u.kind != UnitKind::Torpedo {
                fitted.push(id);
            }
        }
    }
    if !fitted.is_empty() {
        let data = data.ok_or_else(|| needs_data(&state.units[fitted[0].index()].name))?;
        if state.guns.library.is_none() || state.air.library.is_none() {
            let (guns, air) = data.catalog.combat_libraries(data.vfs);
            state.guns.library.get_or_insert(guns);
            state.air.library.get_or_insert(air);
        }
        crate::guns::equip_units(data.vfs, state, data.date, &fitted);
        crate::asw::equip_units(data.vfs, state, data.date, &fitted);
        crate::air::equip_units(data.vfs, state, data.date, &fitted);
        crate::weapons::dated::equip_units(data.vfs, state, data.date, &fitted);
        crate::sensors::periscope::equip_snorkels(data.vfs, state, data.date, &fitted);
        crate::fire::equip_units(data.vfs, state, &fitted);
        crate::damage::keel::equip_units(data.vfs, state, &fitted);
        crate::collision::hull::equip_units(data.vfs, state, &fitted);
        crate::deck_cargo::equip_units(data.vfs, state, data.date, &fitted);
    }
    if !refitted.is_empty()
        && let Some(data) = data
    {
        crate::guns::equip_units(data.vfs, state, data.date, &refitted);
        crate::asw::equip_units(data.vfs, state, data.date, &refitted);
        crate::air::equip_units(data.vfs, state, data.date, &refitted);
        crate::weapons::dated::refit_units(data.vfs, state, data.date, &refitted);
        crate::sensors::periscope::equip_snorkels(data.vfs, state, data.date, &refitted);
    }
    for (i, u) in saved.iter().enumerate() {
        let unit = &mut state.units[i];
        unit.name.clone_from(&u.name);
        unit.kind = u.kind;
        unit.side = u.side;
        // A save from before the countries were kept: the rebuilt unit's.
        if let Some(c) = &u.country {
            unit.country = Some(c.as_str().into());
        }
        unit.player = u.player;
        unit.alive = u.alive;
        unit.spawned = u.spawned;
        unit.removed = u.removed;
        unit.released = u.released;
        unit.loadout.clone_from(&u.loadout);
        unit.cargo = u.cargo;
        unit.cargo_ext = u.cargo_ext;
        unit.docked = u.docked;
        unit.fit_date = u.fit_date;
        state.bodies[i] = u.body;
    }
    Ok(())
}

/// Saves `value` as JSON text and reads it back into `fresh`, in place; the first
/// difference of their debug texts afterwards ([`debug_diff`]), `None` when `fresh` came
/// back equal and a second save of it is byte-identical to the first (else that is the
/// difference). Subsystem tests check with it that every field that changes is saved.
pub fn round_trip<T>(value: &T, fresh: &mut T) -> Result<Option<String>, SaveError>
where
    T: Serialize + for<'de> Deserialize<'de> + Debug,
{
    let text = json::to_text(&json::to_value(value));
    let parsed = opensh_save::parse_value(&text)?;
    json::load_into(fresh, &parsed).map_err(|e| SaveError::field("test", e))?;
    if let Some(d) = debug_diff(value, fresh) {
        return Ok(Some(d));
    }
    let again = json::to_text(&json::to_value(fresh));
    Ok((again != text).then(|| "the second save differs from the first".to_string()))
}

/// The first line where the pretty debug texts of `a` and `b` differ, with the line before
/// it for context; `None` when they are equal.
pub fn debug_diff<A: Debug + ?Sized, B: Debug + ?Sized>(a: &A, b: &B) -> Option<String> {
    let (ta, tb) = (format!("{a:#?}"), format!("{b:#?}"));
    if ta == tb {
        return None;
    }
    let (la, lb): (Vec<&str>, Vec<&str>) = (ta.lines().collect(), tb.lines().collect());
    // The same lines in another order: a `HashMap` of data printed in its random order
    // (the keel zones, for one), not a difference.
    let (mut sa, mut sb) = (la.clone(), lb.clone());
    sa.sort_unstable();
    sb.sort_unstable();
    if sa == sb {
        return None;
    }
    let i = la
        .iter()
        .zip(&lb)
        .position(|(x, y)| x != y)
        .unwrap_or(la.len().min(lb.len()));
    let line = |l: &[&str], i: usize| l.get(i).map_or("<end>", |s| s.trim()).to_string();
    Some(format!(
        "line {i} after `{}`: `{}` vs `{}`",
        if i > 0 {
            line(&la, i - 1)
        } else {
            String::new()
        },
        line(&la, i),
        line(&lb, i)
    ))
}

/// The parts of two states whose debug text differs (the tick, seed, classes by name,
/// units, bodies, realism, fidelity, tunables and every subsystem), each with its first differing line; empty
/// when a restored state equals the saved one. Tests use it to find fields a subsystem
/// does not save.
pub fn differences(a: &SimState, b: &SimState) -> Vec<String> {
    let mut out = Vec::new();
    if a.tick != b.tick {
        out.push(format!("tick: {:?} vs {:?}", a.tick, b.tick));
    }
    if a.seed != b.seed {
        out.push(format!("seed: {} vs {}", a.seed, b.seed));
    }
    let names = |s: &SimState| s.classes.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
    if let Some(d) = debug_diff(&names(a), &names(b)) {
        out.push(format!("classes: {d}"));
    }
    if let Some(d) = debug_diff(&a.units, &b.units) {
        out.push(format!("units: {d}"));
    }
    if let Some(d) = debug_diff(&a.bodies, &b.bodies) {
        out.push(format!("bodies: {d}"));
    }
    if let Some(d) = debug_diff(&a.realism, &b.realism) {
        out.push(format!("realism: {d}"));
    }
    if let Some(d) = debug_diff(&a.fidelity, &b.fidelity) {
        out.push(format!("fidelity: {d}"));
    }
    if let Some(d) = debug_diff(&a.tunables, &b.tunables) {
        out.push(format!("tunables: {d}"));
    }
    if let Some(d) = debug_diff(&a.mission, &b.mission) {
        out.push(format!("mission: {d}"));
    }
    subsystem_differences(a, b, &mut out);
    out
}

#[cfg(test)]
mod tests;
