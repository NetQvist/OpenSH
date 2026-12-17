//! The simulation's part of a patrol save (ADR 0021 point 5; `documentation/saves.md`,
//! "Patrol saves").
//!
//! [`save`] writes the whole running state as named fields: `[sim]` (the tick and the
//! seed, which together are the position of every random stream), `[sim classes]` (the unit
//! classes by their data names, in the order the units refer to them), `[sim units]` (every
//! unit ever spawned, in spawn order, removed and sunk ones included, so the save's unit
//! numbers are the restored state's), `[sim realism]` and one `[sim <subsystem>]` section per
//! system table ([`SUBSYSTEMS`]). Each subsystem writes and reads its own table through
//! [`opensh_save::Persist`] (its `<module>/save.rs`); the save never dumps memory.
//!
//! [`restore`] reads a save into the same scenario rebuilt from its source (the mission
//! file, the built-in scenario or the campaign patrol start, with the save's seed): classes
//! that came later are loaded by name (ships, boats and aircraft through the unit
//! catalogue, torpedoes from the boats' loads or the torpedo library), units spawned later
//! are spawned and fitted again (guns, sensors, aircraft stores, fire zones, keel) and then
//! every table is overwritten with the saved values. The restored state then runs on
//! exactly as the saved one would have.
//!
//! **Adding a subsystem's state** (the hook for new systems): implement
//! [`opensh_save::Persist`] for the system's state type in a child module of the system
//! (`<module>/save.rs`, declared `mod save;`, so it sees private fields), listing every
//! field that changes after spawning with [`opensh_save::persist_struct!`] (parameters set
//! from the data at spawn may be left out: the rebuild sets them), then add one line
//! `"<name>" => <field>` to the `subsystems!` list below. [`differences`] in a test shows
//! any field that does not come back.

use std::fmt::Debug;

use opensh_save::{DocSection, Persist, SaveDoc, SaveError, persist_enum, persist_newtype};
use opensh_vfs::Vfs;

use crate::data::UnitCatalog;
use crate::state::{Body, ClassId, ClassParams, Side, SimState, UnitClass, UnitId, UnitKind};
use crate::time::Tick;

persist_newtype!(UnitId, ClassId, Tick);
persist_enum!(UnitKind {
    Submarine as "submarine",
    Ship as "ship",
    Torpedo as "torpedo",
    Aircraft as "aircraft",
});
persist_enum!(Side {
    Axis as "axis",
    Allies as "allies",
    Neutral as "neutral",
});
opensh_save::persist_struct!(Body {
    position,
    heading,
    speed,
    vertical_speed,
    turn_rate,
    pitch,
    roll,
});
opensh_save::persist_struct!(crate::realism::Realism {
    limited_batteries,
    limited_compressed_air,
    limited_o2,
    limited_fuel,
    realistic_vulnerability,
    realistic_repair_time,
    realistic_ship_sinking_time,
    manual_targeting,
    no_map_update,
    realistic_sensors,
    dud_torpedoes,
    realistic_reload,
    no_event_camera,
    no_external_view,
    no_stabilize_view,
    no_noise_meter,
    no_weapon_officer_assist,
});

/// The section of the simulation's header.
pub const SIM_SECTION: &str = "sim";
/// The section of the unit classes.
pub const CLASSES_SECTION: &str = "sim classes";
/// The section of the units.
pub const UNITS_SECTION: &str = "sim units";
/// The section of the realism switches.
pub const REALISM_SECTION: &str = "sim realism";

/// The section name of subsystem `name`: `sim <name>`.
pub fn section_name(name: &str) -> String {
    format!("{SIM_SECTION} {name}")
}

/// The subsystem tables: the section name (after `sim `) and the [`SimState`] field. One
/// line per subsystem; the field's type implements [`Persist`].
macro_rules! subsystems {
    ($($name:literal => $field:ident),* $(,)?) => {
        /// The subsystems saved, in section order (`[sim <name>]`).
        pub const SUBSYSTEMS: &[&str] = &[$($name),*];

        fn save_subsystems(state: &SimState, doc: &mut SaveDoc) {
            $( state.$field.save(doc.section_mut(&section_name($name)), ""); )*
        }

        fn load_subsystems(state: &mut SimState, doc: &SaveDoc) -> Result<(), SaveError> {
            $( state.$field.load(doc.require(&section_name($name))?, "")?; )*
            Ok(())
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
    "ram" => ram,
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
    "mission" => mission,
    "damage" => damage,
    "guns" => guns,
    "land" => land,
    "searchlights" => searchlights,
    "fittings" => fittings,
    "asw" => asw,
}

/// The section of the detail levels (`detail`): optional, so that saves made before it
/// load (every unit at full detail until the first check).
const DETAIL_SECTION: &str = "sim detail";

/// Writes the simulation into `doc` (the `[sim …]` sections; header and end marker are
/// the caller's, `opensh_save::compose`).
pub fn save(state: &SimState, doc: &mut SaveDoc) {
    let head = doc.section_mut(SIM_SECTION);
    head.set("Tick", state.tick.0)
        .set("Seed", state.seed)
        .set("Classes", state.classes.len())
        .set("Units", state.units.len());
    if let Some(o) = state.mission_origin {
        head.set("OriginX", o.0.x)
            .set("OriginY", o.0.y)
            .set("OriginZ", o.0.z);
    }
    let classes = doc.section_mut(CLASSES_SECTION);
    for (i, c) in state.classes.iter().enumerate() {
        let k = i.to_string();
        c.name
            .save(classes, &opensh_save::persist::join(&k, "name"));
        class_kind(c).save(classes, &opensh_save::persist::join(&k, "kind"));
        c.model
            .save(classes, &opensh_save::persist::join(&k, "model"));
    }
    let units = doc.section_mut(UNITS_SECTION);
    for (i, (u, body)) in state.units.iter().zip(&state.bodies).enumerate() {
        let k = i.to_string();
        let key = |f: &str| opensh_save::persist::join(&k, f);
        u.name.save(units, &key("name"));
        u.kind.save(units, &key("kind"));
        u.side.save(units, &key("side"));
        u.class.save(units, &key("class"));
        u.player.save(units, &key("player"));
        u.alive.save(units, &key("alive"));
        u.spawned.save(units, &key("spawned"));
        u.removed.save(units, &key("removed"));
        // Only a released unit says so (saves before the release have none).
        if u.released {
            u.released.save(units, &key("released"));
        }
        u.loadout.save(units, &key("loadout"));
        u.cargo.save(units, &key("cargo"));
        u.cargo_ext.save(units, &key("cargo_ext"));
        u.docked.save(units, &key("docked"));
        u.fit_date.save(units, &key("fit_date"));
        body.save(units, &key("body"));
    }
    state.realism.save(doc.section_mut(REALISM_SECTION), "");
    save_subsystems(state, doc);
    state.detail.save(doc.section_mut(DETAIL_SECTION), "");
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
    let head = doc.require(SIM_SECTION)?;
    let tick: u64 = head.parse("Tick")?;
    let seed: u64 = head.parse("Seed")?;
    let n_classes: usize = head.parse("Classes")?;
    let n_units: usize = head.parse("Units")?;
    if seed != state.seed {
        return Err(mismatch(format!(
            "the scenario was rebuilt with seed {}, the save has {seed}",
            state.seed
        )));
    }
    if state.tick.0 != 0 {
        return Err(mismatch("the scenario has already run".into()));
    }
    restore_classes(state, doc.require(CLASSES_SECTION)?, n_classes, data)?;
    restore_units(state, doc.require(UNITS_SECTION)?, n_units, data)?;
    // The units' `player` flags were loaded in place.
    state.refresh_player();
    state.tick = Tick(tick);
    state.realism.load(doc.require(REALISM_SECTION)?, "")?;
    load_subsystems(state, doc)?;
    if let Some(s) = doc.section(DETAIL_SECTION) {
        state.detail.load(s, "")?;
    }
    release_loaded(state);
    Ok(())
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
    s: &DocSection,
    n: usize,
    data: Option<&RestoreData>,
) -> Result<(), SaveError> {
    use opensh_save::persist::join;
    if state.classes.len() > n {
        return Err(mismatch(format!(
            "the scenario has {} unit classes at its start, the save only {n}",
            state.classes.len()
        )));
    }
    for i in 0..n {
        let k = i.to_string();
        let mut name = String::new();
        name.load(s, &join(&k, "name"))?;
        let mut kind = UnitKind::Ship;
        kind.load(s, &join(&k, "kind"))?;
        let mut model = String::new();
        model.load(s, &join(&k, "model"))?;
        if let Some(have) = state.classes.get(i) {
            if !have.name.eq_ignore_ascii_case(&name) || class_kind(have) != kind {
                return Err(mismatch(format!(
                    "unit class {i} is `{name}` in the save but `{}` in the scenario",
                    have.name
                )));
            }
            continue;
        }
        let data = data.ok_or_else(|| needs_data(&name))?;
        let class = load_class(state, &name, kind, &model, data)?;
        let id = if kind == UnitKind::Submarine {
            let year = i32::try_from(data.date / 10_000).unwrap_or(0);
            crate::mission::add_class_with_fit(state, class, &mut |c| {
                crate::mission::submarine_fit(data.vfs, c, year)
            })
        } else {
            state.add_class(class)
        };
        debug_assert_eq!(id.0 as usize, i);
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
    s: &DocSection,
    n: usize,
    data: Option<&RestoreData>,
) -> Result<(), SaveError> {
    use opensh_save::persist::join;
    if state.units.len() > n {
        return Err(mismatch(format!(
            "the scenario has {} units at its start, the save only {n}",
            state.units.len()
        )));
    }
    let first_new = state.units.len();
    let mut fitted = Vec::new();
    for i in 0..n {
        let k = i.to_string();
        let key = |f: &str| join(&k, f);
        let mut class = ClassId(0);
        class.load(s, &key("class"))?;
        if class.0 as usize >= state.classes.len() {
            return Err(s.bad(&key("class"), &class.0.to_string()));
        }
        if i < first_new {
            if state.units[i].class != class {
                return Err(mismatch(format!(
                    "unit {i} is of class `{}` in the save but `{}` in the scenario",
                    state.classes[class.0 as usize].name,
                    state.classes[state.units[i].class.0 as usize].name
                )));
            }
        } else {
            let mut name = String::new();
            name.load(s, &key("name"))?;
            let (mut kind, mut side, mut player) = (UnitKind::Ship, Side::Neutral, false);
            kind.load(s, &key("kind"))?;
            side.load(s, &key("side"))?;
            player.load(s, &key("player"))?;
            let mut body = Body::default();
            body.load(s, &key("body"))?;
            let id = state.spawn(name, kind, side, class, player, body);
            let u = &mut state.units[id.index()];
            u.loadout.load(s, &key("loadout"))?;
            u.cargo.load(s, &key("cargo"))?;
            if s.get(&key("cargo_ext")).is_some() {
                u.cargo_ext.load(s, &key("cargo_ext"))?;
            }
            // Saves from before the mission's `CfgDate` have none (the scenario date).
            if s.get(&key("fit_date")).is_some() {
                u.fit_date.load(s, &key("fit_date"))?;
            }
            if kind != UnitKind::Torpedo {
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
        crate::fire::equip_units(data.vfs, state, &fitted);
        crate::damage::keel::equip_units(data.vfs, state, &fitted);
        crate::collision::hull::equip_units(data.vfs, state, &fitted);
        crate::deck_cargo::equip_units(data.vfs, state, data.date, &fitted);
    }
    for i in 0..n {
        let k = i.to_string();
        let key = |f: &str| join(&k, f);
        let u = &mut state.units[i];
        u.name.load(s, &key("name"))?;
        u.kind.load(s, &key("kind"))?;
        u.side.load(s, &key("side"))?;
        u.player.load(s, &key("player"))?;
        u.alive.load(s, &key("alive"))?;
        u.spawned.load(s, &key("spawned"))?;
        u.removed.load(s, &key("removed"))?;
        u.released = false;
        if s.get(&key("released")).is_some() {
            u.released.load(s, &key("released"))?;
        }
        u.loadout.load(s, &key("loadout"))?;
        u.cargo.load(s, &key("cargo"))?;
        // Saves from before the deck cargo have none (the scenario's stays).
        if s.get(&key("cargo_ext")).is_some() {
            u.cargo_ext.load(s, &key("cargo_ext"))?;
        }
        // Saves from before the docked ships have none (nothing docked then).
        if s.get(&key("docked")).is_some() {
            u.docked.load(s, &key("docked"))?;
        }
        if s.get(&key("fit_date")).is_some() {
            u.fit_date.load(s, &key("fit_date"))?;
        }
        state.bodies[i].load(s, &key("body"))?;
    }
    Ok(())
}

/// Reads a list of a unit's row that has the shape the rebuild gives it (as
/// [`opensh_save::persist::load_slice`]), or none: the row of a unit released for good
/// ([`SimState::release_unit`]) is saved with the list empty, and the rebuilt row's list
/// is emptied (the release after loading frees the rest, [`restore`]).
pub(crate) fn load_slice_or_released<T: Persist>(
    s: &DocSection,
    key: &str,
    items: &mut Vec<T>,
) -> Result<(), SaveError> {
    let n: usize = opensh_save::persist::parse_key(s, &opensh_save::persist::join(key, "n"))?;
    if n == 0 {
        *items = Vec::new();
        return Ok(());
    }
    opensh_save::persist::load_slice(s, key, items)
}

/// Saves `value` into a section, writes the section as text and reads it back into
/// `fresh`; the first difference of their debug texts afterwards ([`debug_diff`]), `None`
/// when `fresh` came back equal. Subsystem tests check with it that every field that
/// changes is saved.
pub fn round_trip<T: Persist + Debug>(
    value: &T,
    fresh: &mut T,
) -> Result<Option<String>, SaveError> {
    let mut doc = SaveDoc::new();
    value.save(doc.section_mut("sim test"), "");
    let doc = SaveDoc::parse(&doc.to_text());
    fresh.load(doc.require("sim test")?, "")?;
    Ok(debug_diff(value, fresh))
}

/// How long after the start of a scenario saving is refused (s): the mission's opening
/// (the observer, 2026-12-13: the original refuses saves during a mission's opening).
/// *Guess* for the length.
pub const OPENING_SECONDS: f64 = 120.0;

/// Enemies hunting or alerted within this distance of the boat (m) refuse a save.
/// *Guess* (about the reach of an escort's sonar sweep and of its guns).
pub const DANGER_RANGE: f64 = 15_000.0;

/// Why a save is refused now (the observer, 2026-12-13: the original lets the player save
/// only on patrol and away from danger, never mid-engagement or in a mission's opening).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SaveBlock {
    /// Within [`OPENING_SECONDS`] of the start.
    Opening,
    /// No player boat, or it is lost.
    NoBoat,
    /// An enemy escort is investigating, searching for or attacking a contact within
    /// [`DANGER_RANGE`].
    Hunted(UnitId),
    /// An enemy ship within [`DANGER_RANGE`] is alerted (it saw the boat, a torpedo or
    /// gunfire).
    Alerted(UnitId),
    /// An enemy aircraft within [`DANGER_RANGE`].
    Aircraft(UnitId),
    /// A torpedo is running (the boat's or anyone's).
    TorpedoRunning(UnitId),
}

impl std::fmt::Display for SaveBlock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            SaveBlock::Opening => "the mission has only just begun",
            SaveBlock::NoBoat => "there is no boat to save",
            SaveBlock::Hunted(_) => "an escort is hunting nearby",
            SaveBlock::Alerted(_) => "an enemy ship nearby is alerted",
            SaveBlock::Aircraft(_) => "an enemy aircraft is near",
            SaveBlock::TorpedoRunning(_) => "a torpedo is running",
        })
    }
}

/// Whether the player may save now: `None` when away from danger, else the first reason
/// found ([`SaveBlock`]; the checks in its order). The definition of danger is OpenSH's
/// (`documentation/saves.md`, "When saving is allowed").
pub fn save_block(state: &SimState) -> Option<SaveBlock> {
    if state.tick.seconds() < OPENING_SECONDS {
        return Some(SaveBlock::Opening);
    }
    let Some(boat) = state.player().filter(|b| state.units[b.index()].alive) else {
        return Some(SaveBlock::NoBoat);
    };
    let at = state.bodies[boat.index()].position;
    let near = |id: UnitId| {
        let p = state.bodies[id.index()].position;
        glam::DVec2::new(p.x - at.x, p.z - at.z).length() <= DANGER_RANGE
    };
    let mut found = None;
    for id in state.ids() {
        let u = &state.units[id.index()];
        if !u.alive || u.removed || id == boat {
            continue;
        }
        let block = match u.kind {
            UnitKind::Torpedo => Some(SaveBlock::TorpedoRunning(id)),
            _ if u.side != Side::Allies || !near(id) => None,
            UnitKind::Aircraft => Some(SaveBlock::Aircraft(id)),
            _ if state
                .asw
                .escort(id)
                .is_some_and(|e| e.mode != crate::asw::EscortMode::Patrol) =>
            {
                Some(SaveBlock::Hunted(id))
            }
            _ if state.ai.alerted(id) => Some(SaveBlock::Alerted(id)),
            _ => None,
        };
        if let Some(b) = block {
            let rank = |b: &SaveBlock| match b {
                SaveBlock::Hunted(_) => 0,
                SaveBlock::Alerted(_) => 1,
                SaveBlock::Aircraft(_) => 2,
                _ => 3,
            };
            if found.as_ref().is_none_or(|f| rank(&b) < rank(f)) {
                found = Some(b);
            }
        }
    }
    found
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
/// units, bodies, realism and every subsystem), each with its first differing line; empty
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
    subsystem_differences(a, b, &mut out);
    if let Some(d) = debug_diff(&a.detail, &b.detail) {
        out.push(format!("detail: {d}"));
    }
    out
}

#[cfg(test)]
mod tests;
