//! Scenarios: single missions from `.mis` files and the built-in slice scenario (owner:
//! mission; design in `documentation/simulation/missions.md`, "Missions").
//!
//! [`load_mission`] reads a mission through the VFS ([`mis::parse`]), picks the mission
//! frame's origin (the player's start), converts every position with
//! [`mission_frame_position`], spawns the ships and submarines whose classes load
//! (`data::load_unit_class`, cached per class name; a missing class skips its units with a
//! warning) and gives every non-player unit an AI [`Route`]. Units with a start delay
//! are spawned dormant (out of play) and the mission's objectives, triggers and events
//! become the [`script::MissionScript`] in [`SimState::mission`]; [`debrief`] builds the
//! debriefing from it.

pub mod debrief;
pub mod land;
pub mod mis;
pub mod placement;
pub mod script;

use std::collections::{BTreeMap, HashMap, HashSet};

use glam::DVec3;
use opensh_core::angle::heading_vector;
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_vfs::{Vfs, VfsError};

use crate::ai::{Jump, PathEnd, Route, Waypoint};
use crate::data::{self, DataError, UnitCatalog};
use crate::physics::{KNOT, Propulsion, ShipParams, SubmarineParams};
use crate::sea;
use crate::sensors::daylight::SkyClock;
use crate::sensors::library::Equipment;
use crate::state::{Body, ClassId, ClassParams, Side, SimState, UnitClass, UnitId, UnitKind};
use crate::time::{TICKS_PER_SECOND, Tick};
use crate::weapons::{self, SubmarineFit};

pub use mis::{MisFile, MisUnit};

/// A loaded scenario: the initial state plus what the world/renderer need.
#[derive(Debug, Clone)]
pub struct Scenario {
    /// Initial simulation state (units spawned, AI waypoints set).
    pub state: SimState,
    /// Mission start, UTC: (year, month, day, hour, minute, second). A mission file's start
    /// time is the local clock of its origin's nautical time zone ([`clock_zone_hours`]),
    /// converted here; built-in scenarios and patrols give theirs in UTC.
    pub start_utc: (i32, u32, u32, u32, u32, u32),
    /// Hours the mission clock (the file's start time, the HUD clock) runs ahead of UTC:
    /// the origin's nautical time zone for a mission file, 0 for built-in scenarios and
    /// patrols.
    pub clock_offset_h: i32,
    /// Latitude/longitude in degrees of the mission frame's origin.
    pub origin_lat_lon: (f64, f64),
    /// Mission title (empty for the built-in scenario).
    pub title: String,
    /// Weather at the start.
    pub weather: Weather,
    /// What was loaded and what was skipped.
    pub report: LoadReport,
}

/// Starting weather from the `[Mission]` header (levels as in the file).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Weather {
    /// Fog level 0..3.
    pub fog: i64,
    /// Cloud cover 0..2.
    pub clouds: i64,
    /// Precipitation 0..2.
    pub precip: i64,
    /// Wind direction, compass degrees as written (from or towards is not known).
    pub wind_heading_deg: f64,
    /// Wind speed, m/s.
    pub wind_speed: f64,
}

/// Counts of what a mission load did.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LoadReport {
    /// Units spawned.
    pub spawned: usize,
    /// Classes that failed to load, with the number of units skipped for each.
    pub missing_classes: BTreeMap<String, usize>,
    /// Units skipped because their type is no unit's: ordnance types in unit sections (none
    /// in any set: minefields and nets are `[OrdnanceUnit N]`, read by `hazards`) and
    /// unknown codes. Land units are not counted: they become land sites
    /// ([`land_sites`](Self::land_sites)) or air bases.
    pub unsupported: usize,
    /// Land units placed as land sites ([`land::site_specs`], `crate::land`).
    pub land_sites: usize,
    /// Units skipped because the mission date lies outside their entry/exit dates.
    pub out_of_service: usize,
    /// Units spawned dormant: they enter after their start delay or when an event spawns
    /// them (`script`); not counted as skipped.
    pub delayed: usize,
    /// Units dropped by the parser (no class or position).
    pub malformed: usize,
    /// Sections not used, by kind (random groups, triggers, events, ...).
    pub ignored_sections: BTreeMap<String, usize>,
    /// Objectives parsed.
    pub objectives: usize,
    /// Triggers parsed.
    pub triggers: usize,
    /// Events parsed.
    pub events: usize,
    /// Units whose start or waypoints were placed by a random radius
    /// (`RandStartRadius`, waypoint `Radius`; [`placement`]).
    pub scattered: usize,
    /// Units that leave the mission at the end of their route (`DeleteOnLastWaypoint`).
    pub leave_at_end: usize,
    /// Keys of the file the parser did not take ([`mis::MisFile::unread_keys`]).
    pub unread_keys: BTreeMap<String, usize>,
}

impl LoadReport {
    /// Units skipped for any reason.
    pub fn skipped(&self) -> usize {
        self.missing_classes.values().sum::<usize>()
            + self.unsupported
            + self.out_of_service
            + self.malformed
    }
}

/// Errors while loading a mission.
#[derive(Debug, thiserror::Error)]
pub enum MissionError {
    /// The file is missing.
    #[error("mission `{0}` not found")]
    NotFound(String),
    /// Malformed or unsupported content.
    #[error("{0}")]
    Invalid(String),
}

/// A mission file position (`Long`, `Lat` in map metres, `Height` in metres) in the mission
/// frame whose origin is `origin` (ADR 0014: map space is flat, so this is the wrapped
/// difference; `y` = height).
pub fn mission_frame_position(origin: WorldPos, long: f64, lat: f64, height: f64) -> DVec3 {
    origin.delta_to(WorldPos::from_mission(long, lat, height))
}

/// The daylight clock of a mission starting at `start_utc` with its frame's origin at
/// `origin` under `weather` (`sensors::daylight`); `None` (logged) for an invalid date.
pub fn sky_clock(
    start_utc: (i32, u32, u32, u32, u32, u32),
    origin: WorldPos,
    weather: &Weather,
) -> Option<SkyClock> {
    let clock = SkyClock::from_mission(start_utc, origin, weather.clouds, weather.precip);
    if clock.is_none() {
        tracing::warn!(
            ?start_utc,
            "invalid mission start: the sensors keep full daylight"
        );
    }
    clock
}

/// The visibility at sea level (m) under a mission's `weather` in sea type `sea_type`
/// (snow in the Arctic outside summer) and `month`: `opensh_core::visibility`, the mapping
/// the renderer draws with. The visual sensors cap every observer's range by it.
pub fn weather_visibility(weather: &Weather, sea_type: Option<i64>, month: Option<u32>) -> f64 {
    opensh_core::visibility::mission_visibility_m(
        weather.fog,
        weather.precip,
        weather.wind_speed,
        sea_type,
        month,
    )
}

/// The player's boat chosen for a mission (the single-mission menu's boat list;
/// `documentation/simulation/missions.md`, "The player's boat"): it replaces the class of
/// the mission's player submarine, which keeps its name, place, orders and crew rating,
/// and is fitted as boat version `boat` was in `year`: the year row of the version's
/// `Basic.cfg` `[SUBMARINE_AMMOn]` gives the tubes, the torpedo load, the tower, the guns
/// and the electronics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerBoat {
    /// The unit class (`SSTypeVIIC`).
    pub class: String,
    /// `[SUBMARINE<t>]` type and version (`(1, 2)`: VIIC/41).
    pub boat: (usize, usize),
    /// The fitting year (a `Year<y>` of the version's `[SUBMARINE_AMMOn]`).
    pub year: i32,
}

/// Loads a single mission by virtual path.
pub fn load_mission(vfs: &Vfs, path: &str, seed: u64) -> Result<Scenario, MissionError> {
    load_mission_with(vfs, &UnitCatalog::build(vfs), path, seed)
}

/// [`load_mission`] with a unit catalogue built once (for loading many missions).
pub fn load_mission_with(
    vfs: &Vfs,
    catalog: &UnitCatalog,
    path: &str,
    seed: u64,
) -> Result<Scenario, MissionError> {
    load_mission_as(vfs, catalog, path, seed, None)
}

/// Gives the mission's player submarine (`Commander=1`) the class of `boat`; the number of
/// units changed.
pub fn choose_player_boat(file: &mut MisFile, boat: &PlayerBoat) -> usize {
    let mut n = 0;
    let units = file
        .groups
        .iter_mut()
        .flat_map(|g| g.units.iter_mut())
        .chain(file.units.iter_mut());
    for u in units.filter(|u| u.commander && kind_of_type(u.type_code) == Some(UnitKind::Submarine))
    {
        if !u.class.eq_ignore_ascii_case(&boat.class) {
            tracing::info!(
                unit = u.name,
                from = u.class,
                to = boat.class,
                "mission: the chosen boat"
            );
        }
        u.class.clone_from(&boat.class);
        n += 1;
    }
    n
}

/// [`load_mission_with`] with the player's boat `player` in place of the mission's
/// ([`PlayerBoat`]; `None`: the mission's own, fitted for the mission year).
pub fn load_mission_as(
    vfs: &Vfs,
    catalog: &UnitCatalog,
    path: &str,
    seed: u64,
    player: Option<&PlayerBoat>,
) -> Result<Scenario, MissionError> {
    let bytes = vfs.read(path).map_err(|e| match e {
        VfsError::NotFound(_) => MissionError::NotFound(path.to_string()),
        other => MissionError::Invalid(other.to_string()),
    })?;
    let mut file = mis::parse(&bytes).map_err(|e| MissionError::Invalid(format!("{path}: {e}")))?;
    if let Some(p) = player {
        choose_player_boat(&mut file, p);
    }
    let year = file.header.year;
    // The combat libraries (guns, aircraft; kept by the catalogue) and the sensors'
    // equipment tables and electronics library read on two other threads while the units
    // are built: they do not depend on the units.
    let (mut scenario, equipment) = std::thread::scope(|s| {
        let prefetch = std::thread::Builder::new()
            .name("combat libraries".into())
            .spawn_scoped(s, || {
                catalog.combat_libraries(vfs);
            });
        if let Err(e) = prefetch {
            tracing::debug!("combat libraries read in turn: {e}");
        }
        let equipment = std::thread::Builder::new()
            .name("electronics".into())
            .spawn_scoped(s, || Equipment::shared(vfs))
            .inspect_err(|e| tracing::debug!("electronics read in turn: {e}"))
            .ok();
        let scenario = build_scenario(
            &file,
            seed,
            |name| catalog.load(vfs, name),
            |name| {
                match player {
                Some(p) if name.eq_ignore_ascii_case(&p.class) => {
                    weapons::load_submarine_fit_of(vfs, name, Some(p.boat), p.year)
                        .inspect_err(|e| {
                            tracing::warn!(class = name, error = %e, "chosen boat's fit not loaded; no tubes");
                        })
                        .ok()
                }
                _ => submarine_fit(vfs, name, year),
            }
            },
        );
        (scenario, equipment.and_then(|h| h.join().ok()))
    });
    scenario.state.sea.set_config(sea::WaveConfig::load(vfs));
    localise_clock(&mut scenario);
    let crew_rating = file
        .all_units()
        .find(|u| u.commander && kind_of_type(u.type_code) == Some(UnitKind::Submarine))
        .map_or(mis::DEFAULT_CREW_RATING, |u| u.crew_rating);
    let date = u32::try_from(file.header.date_code()).unwrap_or(0);
    if let Some(script) = scenario.state.mission.as_mut() {
        script.class_tonnage = scenario
            .state
            .classes
            .iter()
            .map(|c| class_displacement(vfs, catalog, &c.name))
            .collect();
        script.class_renown = scenario
            .state
            .classes
            .iter()
            .map(|c| class_cfg_number(vfs, catalog, &c.name, "RenownAwarded").unwrap_or(0.0))
            .collect();
    }
    let (guns, air) = catalog.combat_libraries(vfs);
    scenario.state.guns.library = Some(guns);
    scenario.state.air.library = Some(air);
    let equipment = equipment.unwrap_or_else(|| Equipment::shared(vfs));
    // The chosen boat's fit of its year: the sensors fit the boat from it.
    let chosen = player.map(|p| {
        let basic = equipment.basic().clone();
        let fit = crate::fit::BoatFit::year_default(&basic, p.boat, p.year);
        scenario.state.fit.clone_from(&fit);
        (p, basic, fit)
    });
    finish_scenario_with(vfs, &mut scenario.state, date, crew_rating, equipment);
    if let Some((p, basic, Some(fit))) = chosen {
        fit_chosen_boat(&mut scenario.state, p, &basic, &fit);
    }
    crate::hazards::add_mission_fields(&mut scenario.state, &bytes, i64::from(date));
    // The land units as land sites (placed as the units are).
    if let Some(origin) = scenario.state.mission_origin {
        let specs = land::site_specs(&placement::scatter(&file, seed).0, origin);
        if !specs.is_empty() {
            let catalog = crate::land::LandCatalog::build(vfs);
            scenario.report.land_sites =
                crate::land::add_sites(&mut scenario.state, vfs, &catalog, date, &specs).len();
        }
    }
    let r = &scenario.report;
    tracing::info!(
        path,
        spawned = r.spawned,
        skipped = r.skipped(),
        missing_classes = r.missing_classes.len(),
        ignored_sections = r.ignored_sections.values().sum::<usize>(),
        "mission loaded"
    );
    Ok(scenario)
}

/// The nautical time zone of longitude `lon_deg`: hours ahead of UTC, the longitude over
/// 15° rounded (−12..=12).
///
/// A mission file's start time is this local clock, not UTC: observed by an agent playing
/// the original stock game (2026-12-13, a mission on 1 July 1941 in the open North Atlantic):
/// sunrise between 04:00 and 05:00, sunset between 20:00 and 21:00, darkness 22:00–02:00 and
/// the glitter under a sun due east at 08:00, south at noon and west at 16:00, i.e. local
/// noon near 12:00 by the game clock (`notes/observed/presentation/daylight.md`).
pub fn clock_zone_hours(lon_deg: f64) -> i32 {
    (lon_deg / 15.0).round().clamp(-12.0, 12.0) as i32
}

/// `(year, month, day, hour, minute, second)` moved by whole hours (across days, months and
/// years); unchanged when it is not a valid date.
pub fn shift_hours(
    t: (i32, u32, u32, u32, u32, u32),
    hours: i32,
) -> (i32, u32, u32, u32, u32, u32) {
    let (y, mo, d, h, mi, s) = t;
    let narrow = |v: u32| u8::try_from(v).ok();
    let Some(start) = (|| {
        opensh_core::astro::UtcDateTime::new(
            y,
            narrow(mo)?,
            narrow(d)?,
            narrow(h)?,
            narrow(mi)?,
            f64::from(s),
        )
    })() else {
        return t;
    };
    let u = start
        .julian_day()
        .add_seconds(i64::from(hours) * 3600)
        .to_utc();
    (
        u.year,
        u32::from(u.month),
        u32::from(u.day),
        u32::from(u.hour),
        u32::from(u.minute),
        u.second.floor() as u32,
    )
}

/// Reads a mission file's start time as the local clock of its origin's time zone
/// ([`clock_zone_hours`]): moves `start_utc` to UTC, sets the offset and restarts the
/// sensors' daylight clock on the true UTC.
fn localise_clock(scenario: &mut Scenario) {
    let zone = clock_zone_hours(scenario.origin_lat_lon.1);
    if zone == 0 {
        return;
    }
    scenario.start_utc = shift_hours(scenario.start_utc, -zone);
    scenario.clock_offset_h = zone;
    if let Some(clock) = scenario.state.sensors.sky {
        scenario.state.sensors.sky = sky_clock(scenario.start_utc, clock.origin, &scenario.weather);
    }
}

/// The cfg `Displacement` (tons) of a unit class, as the career counts it; `None` if the
/// class file or the key is missing.
pub fn class_displacement(vfs: &Vfs, catalog: &UnitCatalog, class: &str) -> Option<f64> {
    class_cfg_number(vfs, catalog, class, "Displacement").filter(|t| *t > 0.0)
}

/// A number of a unit class's cfg `[Unit]` section (`Displacement`, `RenownAwarded`);
/// `None` if the class file or the key is missing or not a finite number.
pub fn class_cfg_number(vfs: &Vfs, catalog: &UnitCatalog, class: &str, key: &str) -> Option<f64> {
    let entry = catalog.find(class)?;
    let bytes = vfs.read(&entry.cfg).ok()?;
    let ini = opensh_formats::ini::Ini::parse(&bytes, opensh_formats::ini::Comments::Inline);
    ini.get("Unit", key)
        .and_then(opensh_formats::ini::parse_f64_comma)
        .filter(|t| t.is_finite())
}

/// The loading steps after spawning, shared by every scenario: the realism switches of
/// the data's `[Normal]` preset (`realism::RealismSettings`; stock values if the file is
/// missing), sensor and depth-charge fits for `date` (`YYYYMMDD`, `asw::equip`) and the
/// player's crew for `crew_rating` (`crew::load_player_crew`; a boat whose roster does
/// not load sails without a crew, with a warning).
pub fn finish_scenario(vfs: &Vfs, state: &mut SimState, date: u32, crew_rating: i64) {
    finish_scenario_with(vfs, state, date, crew_rating, Equipment::shared(vfs));
}

/// [`finish_scenario`] with the sensors' equipment tables and library read already.
pub fn finish_scenario_with(
    vfs: &Vfs,
    state: &mut SimState,
    date: u32,
    crew_rating: i64,
    equipment: Equipment,
) {
    let settings = crate::realism::RealismSettings::load(vfs).unwrap_or_else(|e| {
        tracing::debug!(error = %e, "realism settings not loaded; stock presets");
        crate::realism::RealismSettings::default()
    });
    state.set_realism(settings.preset(crate::realism::Preset::Normal));
    crate::guns::equip(vfs, state, date);
    crate::asw::equip(vfs, state, date);
    crate::sensors::library::equip_with(vfs, state, date, equipment);
    crate::air::equip(vfs, state, date);
    let ids: Vec<UnitId> = state.ids().collect();
    crate::weapons::dated::equip_units(vfs, state, date, &ids);
    crate::fire::equip(vfs, state);
    crate::damage::keel::equip(vfs, state);
    crate::collision::hull::equip(vfs, state);
    crate::hazards::equip(vfs, state);
    crate::deck_cargo::equip(vfs, state, date);
    if let Err(e) = crate::crew::load_player_crew(vfs, state, crew_rating) {
        tracing::warn!(error = %e, "player crew not loaded; the boat sails without a crew");
    }
}

/// Puts the rest of the chosen boat's fit on the player (after [`finish_scenario`]): the
/// electronics of its version, its tower's guns (`guns::fitted`) and an active sonar when
/// the fit holds one (as a career's boat, `documentation/campaign/README.md`, "Boat fit").
/// Fits the player's boat of a scenario built without a chosen boat (a campaign patrol
/// without a career) as a chosen one: its class's version ([`crate::fit::class_boat`]) with
/// the fit of `year` (tower, guns, electronics, the places at the guns). Nothing when the
/// class has no version in `Basic.cfg`.
pub fn fit_class_boat(state: &mut SimState, basic: &opensh_formats::ini::Ini, year: i32) {
    let Some(id) = state.player() else {
        return;
    };
    let class = state.class_of(id).name.clone();
    let Some(boat) = crate::fit::class_boat(basic, &class) else {
        return;
    };
    let Some(fit) = crate::fit::BoatFit::year_default(basic, boat, year) else {
        return;
    };
    state.fit = Some(fit.clone());
    let p = PlayerBoat { class, boat, year };
    fit_chosen_boat(state, &p, basic, &fit);
}

fn fit_chosen_boat(
    state: &mut SimState,
    p: &PlayerBoat,
    basic: &opensh_formats::ini::Ini,
    fit: &crate::fit::BoatFit,
) {
    let Some(id) = state.player() else {
        return;
    };
    if let (Some(lib), Some(table)) = (
        state.sensors.electronics.clone(),
        state.sensors.equipment.clone(),
    ) {
        let names = table.resolve(fit, p.boat);
        crate::sensors::library::fit_unit(state, id, &lib, &names);
        crate::sensors::library::fit_with_tower(state, id, &lib, &table, p.boat);
    }
    let mounts = crate::guns::fitted::fit_player(state, id, basic, fit);
    crate::guns::fitted::fit_crew_places(state, id);
    if fit.has(crate::fit::Slot::Sonar) {
        let hydrophone = state.sensors.acoustic.hydrophone(id).cloned();
        state.sensors.acoustic.set_sets(
            id,
            hydrophone,
            Some(crate::sensors::acoustic::AcousticSet::boat_sonar()),
        );
    }
    tracing::info!(
        class = p.class,
        boat = ?p.boat,
        year = p.year,
        mounts,
        "mission: the chosen boat fitted"
    );
}

/// Mission `Type` code of an air base (land unit; `notes/formats/mis/README.md`: land groups hold
/// 403..408; 406 is the one whose units are airfields, reading *Likely* from the class
/// names). Aircraft without an air base of their side fly home along their spawn heading
/// (`air`).
pub const AIR_BASE_TYPE: i64 = 406;

/// Air bases among `units` (side, mission-frame position at sea level).
fn air_bases<'a>(origin: WorldPos, units: impl Iterator<Item = &'a MisUnit>) -> Vec<(Side, DVec3)> {
    units
        .filter(|u| u.type_code == AIR_BASE_TYPE && u.long.is_finite() && u.lat.is_finite())
        .map(|u| {
            (
                side_of(u.side),
                mission_frame_position(origin, u.long, u.lat, 0.0),
            )
        })
        .collect()
}

/// Kind of a unit from its mission `Type` code (`notes/formats/mis/README.md`): ships 0..199,
/// submarines 200..299; `None` for aircraft, land units and ordnance.
fn kind_of_type(type_code: i64) -> Option<UnitKind> {
    match type_code {
        0..=199 => Some(UnitKind::Ship),
        200..=299 => Some(UnitKind::Submarine),
        300..=305 => Some(UnitKind::Aircraft),
        _ => None,
    }
}

fn side_of(code: i64) -> Side {
    match code {
        1 => Side::Allies,
        2 => Side::Axis,
        _ => Side::Neutral,
    }
}

/// The torpedo fit (tubes and load) of a submarine class in `year`; `None` with a warning
/// if it cannot be loaded (the boat then has no tubes).
pub fn submarine_fit(vfs: &Vfs, class_name: &str, year: i32) -> Option<SubmarineFit> {
    weapons::load_submarine_fit(vfs, class_name, year)
        .inspect_err(|e| {
            tracing::warn!(class = class_name, error = %e, "submarine fit not loaded; no tubes");
        })
        .ok()
}

/// Adds a class to the state; for a submarine first registers its torpedo fit from
/// `load_fit`, so that boats spawned with it get their tubes.
pub(crate) fn add_class_with_fit(
    state: &mut SimState,
    class: UnitClass,
    load_fit: &mut impl FnMut(&str) -> Option<SubmarineFit>,
) -> ClassId {
    if matches!(class.params, ClassParams::Submarine(_))
        && let Some(fit) = load_fit(&class.name)
    {
        state.weapons.register_fit(&class.name, fit);
    }
    state.add_class(class)
}

/// Builds a scenario from a parsed mission; `load_class` resolves class names and
/// `load_fit` the torpedo fits of submarine classes (the VFS loaders in [`load_mission`],
/// hand-built values in tests). Never fails: whatever cannot be used is counted in the
/// [`LoadReport`].
pub fn build_scenario(
    file: &MisFile,
    seed: u64,
    mut load_class: impl FnMut(&str) -> Result<UnitClass, DataError>,
    mut load_fit: impl FnMut(&str) -> Option<SubmarineFit>,
) -> Scenario {
    // Random radii first: everything below sees the placed positions.
    let (placed, scattered) = placement::scatter(file, seed);
    let file = &placed;
    let h = &file.header;
    let mut report = LoadReport {
        scattered,
        unread_keys: file.unread_keys.clone(),
        malformed: file.dropped_units.len(),
        ignored_sections: file.ignored.clone(),
        objectives: file.objectives.len(),
        triggers: file.triggers.len(),
        events: file.events.len(),
        ..LoadReport::default()
    };

    // Origin: the player's start, else the first unit, else 0 E / 0 N.
    let anchor = file
        .all_units()
        .find(|u| u.commander)
        .or_else(|| file.all_units().next());
    let origin = anchor.map_or(WorldPos::ORIGIN, |u| {
        WorldPos::from_mission(u.long, u.lat, 0.0).wrapped()
    });
    let geo = origin.to_geo();

    let mut state = SimState::new(seed);
    state.mission_origin = Some(origin);
    let mut spawner = Spawner {
        origin,
        date: h.date_code(),
        start_hhmm: i64::from(h.hour) * 100 + i64::from(h.minute),
        classes: HashMap::new(),
        player_taken: false,
        hold_delayed: true,
        dormant: Vec::new(),
        named: Vec::new(),
        leave_at_end: Vec::new(),
    };

    let mut names = spawn_units(
        file,
        &mut state,
        &mut spawner,
        &mut report,
        &mut load_class,
        &mut load_fit,
    );
    for (name, id) in std::mem::take(&mut spawner.named) {
        names.units.entry(name).or_default().push(id);
    }
    let dormant = std::mem::take(&mut spawner.dormant);
    for d in &dormant {
        for id in &d.units {
            state.units[id.index()].alive = false;
            state.units[id.index()].removed = true;
        }
    }

    state.air.bases = air_bases(origin, file.all_units());

    let weather = Weather {
        fog: h.fog,
        clouds: h.clouds,
        precip: h.precip,
        wind_heading_deg: h.wind_heading_deg,
        wind_speed: h.wind_speed,
    };
    // The sea from the mission's wind; stock wave keys until `load_mission` reads the data.
    state.sea = sea::Sea::from_weather(&weather, seed, sea::WaveConfig::default());
    let mut script = script::MissionScript::new(file, origin, &names, dormant);
    report.leave_at_end = spawner.leave_at_end.len();
    script.leave_at_end = std::mem::take(&mut spawner.leave_at_end);
    // Logged once, at load: what the script cannot use (unknown kinds, names that resolve
    // to nothing, triggers no event waits for).
    if !script.report.unknown_kinds.is_empty() || !script.report.unresolved.is_empty() {
        tracing::warn!(
            unknown = ?script.report.unknown_kinds,
            unresolved = ?script.report.unresolved,
            "mission script: parts not understood"
        );
    }
    if !script.report.unreferenced_triggers.is_empty() {
        tracing::info!(
            triggers = ?script.report.unreferenced_triggers,
            "mission script: triggers no event waits for"
        );
    }
    let unexplained: Vec<&String> = file
        .unread_keys
        .keys()
        .filter(|k| mis::unapplied_reason(k).is_none())
        .collect();
    if !unexplained.is_empty() {
        tracing::warn!(keys = ?unexplained, "mission: keys not read");
    }
    state.mission = Some(Box::new(script));
    let start_utc = (h.year, h.month, h.day, h.hour, h.minute, 0);
    start_weather(&mut state, h, weather, start_utc, origin);
    Scenario {
        state,
        start_utc,
        clock_offset_h: 0,
        origin_lat_lon: (geo.lat, geo.lon),
        title: h.title.clone(),
        weather,
        report,
    }
}

/// Spawns every group and single unit of `file` through `spawner`; returns the names the
/// groups spawned as (unit names are in [`Spawner::named`]).
fn spawn_units(
    file: &MisFile,
    state: &mut SimState,
    spawner: &mut Spawner,
    report: &mut LoadReport,
    load_class: &mut impl FnMut(&str) -> Result<UnitClass, DataError>,
    load_fit: &mut impl FnMut(&str) -> Option<SubmarineFit>,
) -> script::NameTable {
    let mut names = script::NameTable::default();
    // Names a spawn event brings into the mission (unit `Name`s and `GroupName`s).
    let spawn_targets: HashSet<&str> = file
        .events
        .iter()
        .filter_map(|e| match &e.action {
            mis::EventAction::Instance { instance, command }
                if command & script::CMD_SPAWN != 0 =>
            {
                Some(instance.as_str())
            }
            _ => None,
        })
        .collect();
    let groups = file.groups.iter().map(|g| {
        (
            g.units.as_slice(),
            Some(g.command_index()),
            Some(&g.name),
            g.category,
        )
    });
    let singles = file
        .units
        .iter()
        .map(|u| (std::slice::from_ref(u), None, None, 0));
    for (units, command, group, category) in groups.chain(singles) {
        let event_spawned = group.is_some_and(|g| spawn_targets.contains(g.as_str()))
            || units
                .iter()
                .any(|u| spawn_targets.contains(u.name.as_str()));
        let ids = spawner.spawn(
            state,
            SpawnGroup {
                units,
                command,
                category,
                event_spawned,
            },
            report,
            load_class,
            load_fit,
        );
        if let Some(g) = group.filter(|g| !g.is_empty()) {
            names.groups.entry(g.clone()).or_default().extend(ids);
        }
    }
    names
}

/// Sets the sky, visibility and the weather rules of the mission header at the start.
fn start_weather(
    state: &mut SimState,
    h: &mis::MisHeader,
    weather: Weather,
    start_utc: (i32, u32, u32, u32, u32, u32),
    origin: WorldPos,
) {
    state.sensors.sky = sky_clock(start_utc, origin, &weather);
    state.sensors.environment.visibility =
        weather_visibility(&weather, Some(h.sea_type), Some(h.month));
    // The weather changes from here by the header's rules (`weather`).
    state.weather = Some(
        crate::weather::DynamicWeather::new(weather, crate::weather::WeatherRules::from_header(h))
            .with_region(Some(h.sea_type), Some(h.month)),
    );
}

/// `DelayMin` of 99 days (142 560 min), the data's only start delay outside random groups:
/// the mission editor's "held until an event spawns it" (`notes/formats/mis/README.md`). A unit or
/// group with it that no spawn event names enters at the start: the academy courses hold
/// their convoy or large merchant so, yet their briefings, objectives and messages need
/// them from the start (*Likely*, `documentation/simulation/missions.md`, "Missions").
pub const UNTIL_SPAWNED_MIN: i64 = 142_560;

/// The spawning loop shared by [`build_scenario`] and [`spawn_group`]: date and type
/// filters, class cache, the player (first commander submarine), group routes.
struct Spawner {
    origin: WorldPos,
    /// Date code `YYYYMMDD` for the entry/exit filters.
    date: i64,
    /// Start time `HHMM` for the entry/exit times on the start date (0 for campaign groups).
    start_hhmm: i64,
    classes: HashMap<String, Option<ClassId>>,
    player_taken: bool,
    /// Units with a start delay are spawned and held back (missions); otherwise skipped.
    hold_delayed: bool,
    /// Units held back: a group whole (its delay is its command unit's) or one unit.
    dormant: Vec<script::Dormant>,
    /// Unit names and the ids they spawned as.
    named: Vec<(String, UnitId)>,
    /// Units that leave at the end of their route (`DeleteOnLastWaypoint`; missions).
    leave_at_end: Vec<script::LeaveAtEnd>,
}

/// What [`Spawner::spawn`] spawns: a group's units with its command unit's index (or one
/// single unit, no command), and whether a spawn event of the mission names the group or
/// one of its units (an [`UNTIL_SPAWNED_MIN`] delay holds only those).
#[derive(Clone, Copy)]
struct SpawnGroup<'a> {
    units: &'a [MisUnit],
    command: Option<usize>,
    /// The group's `Category` (0 for a single unit): an air group's members fly with
    /// its command unit ([`mis::AIR_CATEGORY`]).
    category: i64,
    event_spawned: bool,
}

/// How a unit's group enters ([`Spawner::admit`]): the group's start delay (its command
/// unit's; `None` for a single unit) and whether a spawn event names the group or a unit.
#[derive(Clone, Copy)]
struct GroupEntry {
    delay: Option<i64>,
    event_spawned: bool,
}

impl Spawner {
    /// Spawns a group's `units` (with its command unit index, or one single unit); returns
    /// the new ids in order.
    fn spawn(
        &mut self,
        state: &mut SimState,
        group: SpawnGroup,
        report: &mut LoadReport,
        load_class: &mut impl FnMut(&str) -> Result<UnitClass, DataError>,
        load_fit: &mut impl FnMut(&str) -> Option<SubmarineFit>,
    ) -> Vec<UnitId> {
        let SpawnGroup {
            units,
            command,
            category,
            event_spawned,
        } = group;
        let origin = self.origin;
        let leader = command.and_then(|i| units.get(i));
        // A group waits with its command unit: in the data only the command unit of a
        // group carries `DelayMin` (27/27 delayed groups, `notes/formats/mis/README.md`).
        let entry = GroupEntry {
            delay: leader.map(|l| l.delay_min.max(self.entry_wait(l))),
            event_spawned,
        };
        let mut spawned = Vec::new();
        let mut held: Vec<(UnitId, i64)> = Vec::new();
        // The command unit and the members that keep station on it (`convoy::form`).
        let mut formation: (Option<UnitId>, Vec<UnitId>) = (None, Vec::new());
        for unit in units {
            let Some(admitted) = self.admit(state, unit, entry, report, load_class, load_fit)
            else {
                continue;
            };
            let Admitted {
                class_id,
                kind,
                delay,
                player,
            } = admitted;
            let position = mission_frame_position(origin, unit.long, unit.lat, unit.height);
            let id = place_unit(state, unit, class_id, kind, player, position);
            if delay > 0 {
                report.delayed += 1;
                held.push((id, delay));
            } else {
                report.spawned += 1;
            }
            spawned.push(id);
            if !unit.name.is_empty() {
                self.named.push((unit.name.clone(), id));
            }
            if player {
                // Not followed: the player's course, shown on the navigation map.
                let route = route_from(&unit.waypoints, origin, DVec3::ZERO, 0.0);
                state.player_course = route.waypoints.iter().map(|w| w.position).collect();
                continue;
            }
            let air_leader = leader.filter(|_| category == mis::AIR_CATEGORY);
            let end = if kind == UnitKind::Aircraft {
                fly_unit(state, unit, id, air_leader, origin);
                None
            } else {
                route_unit(state, unit, id, kind, leader, origin, &mut formation)
            };
            if self.hold_delayed
                && unit.delete_on_last_waypoint
                && let Some(last) = end
            {
                self.leave_at_end
                    .push(script::LeaveAtEnd { unit: id, last });
            }
        }
        self.hold_back(state, leader, held, formation);
        spawned
    }

    /// Minutes `unit` waits for its `GameEntryTime` on the start date: an entry later in the
    /// start day than the start holds it back until then (*ours*: the entry window read to
    /// the minute; a later entry date skips the unit, as before). 0 otherwise.
    fn entry_wait(&self, unit: &MisUnit) -> i64 {
        let minutes = |hhmm: i64| (hhmm / 100) * 60 + hhmm % 100;
        if unit.entry_date == self.date && unit.entry_time > self.start_hhmm {
            minutes(unit.entry_time) - minutes(self.start_hhmm)
        } else {
            0
        }
    }

    /// Decides whether `unit` enters: the type, date, delay and class filters (counting
    /// what is dropped in `report`), the class cache, and who the player is.
    fn admit(
        &mut self,
        state: &mut SimState,
        unit: &MisUnit,
        entry: GroupEntry,
        report: &mut LoadReport,
        load_class: &mut impl FnMut(&str) -> Result<UnitClass, DataError>,
        load_fit: &mut impl FnMut(&str) -> Option<SubmarineFit>,
    ) -> Option<Admitted> {
        let Some(type_kind) = kind_of_type(unit.type_code) else {
            // Land units become land sites or air bases after the spawn (`land`).
            if !land::is_land_type(unit.type_code) {
                report.unsupported += 1;
            }
            return None;
        };
        if (unit.entry_date > 0 && unit.entry_date > self.date)
            || (unit.exit_date > 0 && unit.exit_date < self.date)
            || (unit.exit_date == self.date
                && unit.exit_time > 0
                && unit.exit_time <= self.start_hhmm)
        {
            report.out_of_service += 1;
            return None;
        }
        // The player's boat never waits.
        let mut delay = if unit.commander {
            0
        } else {
            entry
                .delay
                .unwrap_or_else(|| unit.delay_min.max(self.entry_wait(unit)))
                .max(0)
        };
        // The "until spawned" marker with no event to spawn it: in at the start.
        if delay >= UNTIL_SPAWNED_MIN && !entry.event_spawned {
            delay = 0;
        }
        if delay > 0 && !self.hold_delayed {
            report.delayed += 1;
            return None;
        }
        let class_id = *self.classes.entry(unit.class.clone()).or_insert_with(|| {
            match load_class(&unit.class) {
                Ok(class) => Some(add_class_with_fit(state, class, load_fit)),
                Err(e) => {
                    tracing::warn!(class = %unit.class, error = %e, "unit class not loaded; its units are skipped");
                    None
                }
            }
        });
        let Some(class_id) = class_id else {
            *report
                .missing_classes
                .entry(unit.class.clone())
                .or_default() += 1;
            return None;
        };
        // The class decides; the mission's type code only filters.
        let kind = match &state.classes[class_id.0 as usize].params {
            ClassParams::Ship(_) => UnitKind::Ship,
            ClassParams::Submarine(_) => UnitKind::Submarine,
            ClassParams::Aircraft(_) => UnitKind::Aircraft,
            ClassParams::Torpedo(_) => {
                report.unsupported += 1;
                return None;
            }
        };
        if kind != type_kind {
            tracing::debug!(class = %unit.class, ?kind, ?type_kind, "class kind differs from the mission type code");
        }
        let player = unit.commander && kind == UnitKind::Submarine && !self.player_taken;
        self.player_taken |= player;
        Some(Admitted {
            class_id,
            kind,
            delay,
            player,
        })
    }

    /// Holds back the units that wait for their start delay. A held-back group forms its
    /// convoy when it enters (a formation of units out of play would count them lost at
    /// once).
    fn hold_back(
        &mut self,
        state: &mut SimState,
        leader: Option<&MisUnit>,
        held: Vec<(UnitId, i64)>,
        formation: (Option<UnitId>, Vec<UnitId>),
    ) {
        let date = u32::try_from(self.date).unwrap_or(0);
        let convoy = match formation {
            (Some(l), ids) if held.is_empty() => {
                crate::convoy::form(state, &ids, l, date);
                None
            }
            (Some(l), ids) => Some((ids, l, date)),
            _ => None,
        };
        let at = |minutes: i64| {
            Tick(
                u64::try_from(minutes)
                    .unwrap_or(0)
                    .saturating_mul(60 * u64::from(TICKS_PER_SECOND)),
            )
        };
        if leader.is_some() {
            if let Some(&(_, delay)) = held.first() {
                self.dormant.push(script::Dormant {
                    units: held.iter().map(|(id, _)| *id).collect(),
                    at: at(delay),
                    woken: false,
                    convoy,
                });
            }
        } else {
            for (id, delay) in held {
                self.dormant.push(script::Dormant {
                    units: vec![id],
                    at: at(delay),
                    woken: false,
                    convoy: None,
                });
            }
        }
    }
}

/// What [`Spawner::admit`] decided for one unit.
struct Admitted {
    class_id: ClassId,
    kind: UnitKind,
    /// Start delay in minutes (0: in at once).
    delay: i64,
    player: bool,
}

/// Spawns one admitted unit in the state with its loadout, cargo and crew rating.
fn place_unit(
    state: &mut SimState,
    unit: &MisUnit,
    class_id: ClassId,
    kind: UnitKind,
    player: bool,
    position: DVec3,
) -> UnitId {
    // A submarine's negative `Height` is her depth on the gauge (the keel): the stock
    // single mission with `Height=-12` starts the boat at about 12 m on the gauge (an agent
    // playing the original stock game, 2026-12-12, `notes/observed/handling/diving.md`),
    // the depth a `Depth(12)` order holds.
    let mut position = position;
    if unit.height < 0.0
        && let crate::state::ClassParams::Submarine(p) = &state.classes[class_id.0 as usize].params
    {
        position.y = -p.depths.reference_depth(-unit.height).max(0.0);
    }
    // A docked ship or boat lies stopped at its berth.
    let docked = unit.docked && matches!(kind, UnitKind::Ship | UnitKind::Submarine);
    let body = Body {
        position,
        heading: unit
            .heading_deg
            .to_radians()
            .rem_euclid(std::f64::consts::TAU),
        speed: if docked { 0.0 } else { unit.speed_kn * KNOT },
        ..Body::default()
    };
    let name = if unit.name.is_empty() {
        unit.class.clone()
    } else {
        unit.name.clone()
    };
    let id = state.spawn(name, kind, side_of(unit.side), class_id, player, body);
    state.units[id.index()].loadout = unit.loadout.clone();
    state.units[id.index()].cargo = unit.cargo_int;
    state.units[id.index()].cargo_ext = unit.cargo_ext;
    state.units[id.index()].docked = docked;
    // An AI unit carries the fit of its `CfgDate`; the player's boat the mission's (or the
    // boat list's) year.
    state.units[id.index()].fit_date = (!player).then(|| unit.fit_date()).flatten();
    crate::asw::set_crew_rating(state, id, unit.crew_rating);
    id
}

/// Gives a spawned aircraft its air route: its own waypoints, or, a member of an air group
/// (`leader`: the command unit of a [`mis::AIR_CATEGORY`] group) without waypoints, the
/// command unit's route shifted by its start offset, so the group flies together (the
/// data gives waypoints to the command unit only: stock 20 of 30 air-group aircraft, GWX
/// 149 of 204, have none).
fn fly_unit(
    state: &mut SimState,
    unit: &MisUnit,
    id: UnitId,
    leader: Option<&MisUnit>,
    origin: WorldPos,
) {
    let route = match leader {
        Some(l) if unit.waypoints.is_empty() && !std::ptr::eq(l, unit) => {
            let offset = mission_frame_position(origin, unit.long, unit.lat, 0.0)
                - mission_frame_position(origin, l.long, l.lat, 0.0);
            let mut route = air_route_from(l, origin, unit.height);
            for w in &mut route.waypoints {
                w.position.x += offset.x;
                w.position.z += offset.z;
            }
            route.remove_at_end = unit.delete_on_last_waypoint;
            route
        }
        _ => air_route_from(unit, origin, unit.height),
    };
    state.air.set_route(id, route);
}

/// Gives a spawned non-player ship or boat its route and notes it in the group's
/// `formation` when it keeps station on the command unit. Returns the last waypoint of
/// its route (`None`: docked, no waypoints).
fn route_unit(
    state: &mut SimState,
    unit: &MisUnit,
    id: UnitId,
    kind: UnitKind,
    leader: Option<&MisUnit>,
    origin: WorldPos,
    formation: &mut (Option<UnitId>, Vec<UnitId>),
) -> Option<DVec3> {
    // A docked ship or boat stays at its berth: no route (the data's single waypoint a
    // few hundred metres off at speed 0 marks its heading), stopped.
    if state.units[id.index()].docked {
        state.ai.set_route(id, Route::new(Vec::new(), 0.0));
        return None;
    }
    let position = mission_frame_position(origin, unit.long, unit.lat, unit.height);
    // Group members without their own path follow the command unit's path, keeping
    // their station (start offset from the command unit).
    let (path, offset) = match leader {
        Some(l) if unit.waypoints.is_empty() && !std::ptr::eq(l, unit) => (
            &l.waypoints,
            position - mission_frame_position(origin, l.long, l.lat, l.height),
        ),
        _ => (&unit.waypoints, DVec3::ZERO),
    };
    if leader.is_some_and(|l| std::ptr::eq(l, unit)) {
        formation.0 = Some(id);
        formation.1.push(id);
    } else if leader.is_some() && unit.waypoints.is_empty() {
        formation.1.push(id);
    }
    let mut route = route_from(path, origin, offset, unit.speed_kn * KNOT);
    if kind == UnitKind::Submarine && unit.height < 0.0 {
        route.depth = Some(-unit.height);
    }
    let last = route.waypoints.last().map(|w| w.position);
    state.ai.set_route(id, route);
    last
}

/// Adds a mission group to a running scenario (campaign traffic streaming in;
/// `documentation/campaign/README.md`): the same filters, routes and station keeping as
/// [`build_scenario`], positions in the scenario's mission frame
/// ([`SimState::mission_origin`]; the map origin if unset), classes through `catalog`
/// (reusing classes already in the state), escort fits for `date` (`YYYYMMDD`,
/// [`crate::asw::equip_units`]). Never makes a player unit. Returns the new ids (existing
/// ids are unchanged; the spawn is deterministic for the same state and group).
pub fn spawn_group(
    state: &mut SimState,
    vfs: &Vfs,
    catalog: &UnitCatalog,
    group: &mis::MisGroup,
    date: u32,
) -> (Vec<UnitId>, LoadReport) {
    let mut spawner = Spawner {
        origin: state.mission_origin.unwrap_or(WorldPos::ORIGIN),
        date: i64::from(date),
        start_hhmm: 0,
        classes: state
            .classes
            .iter()
            .enumerate()
            .map(|(i, c)| (c.name.clone(), Some(ClassId(i as u32))))
            .collect(),
        player_taken: true,
        hold_delayed: false,
        dormant: Vec::new(),
        named: Vec::new(),
        leave_at_end: Vec::new(),
    };
    let year = i32::try_from(date / 10_000).unwrap_or(0);
    let mut report = LoadReport::default();
    let ids = spawner.spawn(
        state,
        SpawnGroup {
            units: &group.units,
            command: Some(group.command_index()),
            category: group.category,
            event_spawned: true,
        },
        &mut report,
        &mut |name| catalog.load(vfs, name),
        &mut |name| submarine_fit(vfs, name, year),
    );
    // A unit without a `CfgDate` carries the fit of the date it joined on; a save restores it
    // into a scenario of the patrol's start date, so the date goes into the unit (saved).
    for &id in &ids {
        let u = &mut state.units[id.index()];
        if !u.player && u.fit_date.is_none() {
            u.fit_date = Some(date);
        }
    }
    if state.guns.library.is_none() || state.air.library.is_none() {
        let (guns, air) = catalog.combat_libraries(vfs);
        state.guns.library.get_or_insert(guns);
        state.air.library.get_or_insert(air);
    }
    crate::guns::equip_units(vfs, state, date, &ids);
    crate::asw::equip_units(vfs, state, date, &ids);
    crate::air::equip_units(vfs, state, date, &ids);
    crate::weapons::dated::equip_units(vfs, state, date, &ids);
    crate::fire::equip_units(vfs, state, &ids);
    crate::damage::keel::equip_units(vfs, state, &ids);
    crate::collision::hull::equip_units(vfs, state, &ids);
    crate::deck_cargo::equip_units_with(vfs, Some(&catalog.cargo_def(vfs)), state, date, &ids);
    // Bases come with their groups (campaign air patrols carry their base); each once.
    for b in air_bases(spawner.origin, group.units.iter()) {
        if !state
            .air
            .bases
            .iter()
            .any(|(s, p)| *s == b.0 && p.distance(b.1) < 1.0)
        {
            state.air.bases.push(b);
        }
    }
    tracing::debug!(group = %group.name, spawned = ids.len(), skipped = report.skipped(), "group spawned");
    (ids, report)
}

/// Removes units from a running scenario (campaign traffic streaming out): they stop
/// taking part (marked not alive and [`crate::state::UnitInfo::removed`], left out of the
/// snapshot) without a `Sunk` event. Ids stay stable: the slots are never reused. A unit
/// the mission script can still bring back (held back and not yet entered,
/// [`script::MissionScript::may_return`]) keeps its rows; every other one is released for
/// good ([`SimState::release_units`]: the systems free what they keep for it).
pub fn remove_units(state: &mut SimState, ids: &[UnitId]) {
    let script = state.mission.take();
    remove_units_unless(state, ids, |id| {
        script.as_ref().is_some_and(|s| s.may_return(id))
    });
    state.mission = script;
}

/// [`remove_units`], with `may_return` telling the units a script can bring back (kept
/// whole); the others are released for good ([`SimState::release_units`]).
pub(crate) fn remove_units_unless(
    state: &mut SimState,
    ids: &[UnitId],
    may_return: impl Fn(UnitId) -> bool,
) {
    let mut gone = Vec::new();
    for &id in ids {
        if let Some(u) = state.units.get_mut(id.index())
            && !u.player
        {
            u.alive = false;
            u.removed = true;
            if !may_return(id) {
                gone.push(id);
            }
        }
    }
    state.release_units(&gone);
}

/// An AI route from mission waypoints. A waypoint `Speed` of 0 keeps the current speed
/// (`documentation/simulation/missions.md`, "Missions"); `Loop` (a 0-based waypoint index) becomes a
/// jump; the route holds course after the last waypoint.
fn route_from(
    waypoints: &[mis::MisWaypoint],
    origin: WorldPos,
    offset: DVec3,
    initial_speed: f64,
) -> Route {
    let usable: Vec<&mis::MisWaypoint> = waypoints
        .iter()
        .filter(|w| w.long.is_finite() && w.lat.is_finite())
        .collect();
    let count = usable.len();
    let points = usable
        .iter()
        .map(|w| {
            let mut position = mission_frame_position(origin, w.long, w.lat, 0.0) + offset;
            position.y = 0.0;
            Waypoint {
                position,
                speed: (w.speed_kn > 0.0).then_some(w.speed_kn * KNOT),
                jump: w.loop_to.and_then(|to| {
                    let to = usize::try_from(to).ok()?;
                    (to < count).then_some(Jump {
                        to,
                        probability: w.loop_probability.clamp(0, 100) as u8,
                    })
                }),
            }
        })
        .collect();
    let mut route = Route::new(points, initial_speed);
    route.end = PathEnd::Hold;
    route
}

/// An aircraft's route from its mission waypoints: positions at the waypoint `Height`
/// (the unit's own height when a waypoint gives 0 or less), `Speed` in knots (0 keeps the
/// speed), `Loop` jumps; `DeleteOnLastWaypoint` lands it there.
fn air_route_from(unit: &MisUnit, origin: WorldPos, height: f64) -> crate::air::AirRoute {
    let usable: Vec<&mis::MisWaypoint> = unit
        .waypoints
        .iter()
        .filter(|w| w.long.is_finite() && w.lat.is_finite())
        .collect();
    let count = usable.len();
    crate::air::AirRoute {
        waypoints: usable
            .iter()
            .map(|w| {
                let mut position = mission_frame_position(origin, w.long, w.lat, 0.0);
                position.y = if w.height > 0.0 { w.height } else { height };
                crate::air::AirWaypoint {
                    position,
                    speed: (w.speed_kn > 0.0).then_some(w.speed_kn * KNOT),
                    jump: w.loop_to.and_then(|to| {
                        let to = usize::try_from(to).ok()?;
                        (to < count).then_some(Jump {
                            to,
                            probability: w.loop_probability.clamp(0, 100) as u8,
                        })
                    }),
                }
            })
            .collect(),
        remove_at_end: unit.delete_on_last_waypoint,
    }
}

/// Class name of the slice's player boat (stock Type VIIC).
pub const SLICE_PLAYER_CLASS: &str = "SSTypeVIIC";
/// Class name of the slice's merchant (stock C2 cargo ship, about 140 m, 6200 t).
pub const SLICE_MERCHANT_CLASS: &str = "KLS";
/// Start of the slice scenario, UTC.
pub const SLICE_START_UTC: (i32, u32, u32, u32, u32, u32) = (1941, 6, 1, 12, 0, 0);
/// Mission date of the slice as `YYYYMMDD`.
pub const SLICE_DATE: u32 = 19410601;
/// Crew rating of the slice's player boat: [`mis::DEFAULT_CREW_RATING`] (tier 3, the stock
/// Type VII crew most missions give).
pub const SLICE_CREW_RATING: i64 = mis::DEFAULT_CREW_RATING;
/// Merchant speed in the slice, knots.
pub const SLICE_MERCHANT_SPEED_KN: f64 = 8.0;
/// Weather of the built-in slice scenario: the mission editor's default wind, 5 m/s
/// (`notes/manual/mission-editor/mission-parameters.md`), blowing south (heading 180); the
/// game's stand-in weather for the slice is the same.
pub const SLICE_WEATHER: Weather = Weather {
    fog: 0,
    clouds: 0,
    precip: 0,
    wind_heading_deg: 180.0,
    wind_speed: 5.0,
};

/// Stand-in classes for the slice while `data::load_unit_class` cannot load them: the
/// unit folder's model, the `.cfg` `MaxSpeed`/`MaxSpeedSubmerged` (knots) and the hull
/// length from the unit catalogue (`notes/content/units/README.md`); everything else default.
fn slice_fallback_class(vfs: &Vfs, name: &str) -> UnitClass {
    let submarine = name == SLICE_PLAYER_CLASS;
    let (model, max_kn, length) = if submarine {
        ("data/Submarine/NSS_Uboat7c/NSS_Uboat7c.dat", 17.0, 67.0)
    } else {
        ("data/Sea/NKLS_/NKLS_.dat", 15.5, 140.5)
    };
    let mut ship = ShipParams::default();
    ship.propulsion.max_speed = max_kn * KNOT;
    ship.hull.length = length;
    let params = if submarine {
        ClassParams::Submarine(SubmarineParams {
            ship,
            electric: Propulsion {
                max_speed: 7.6 * KNOT,
                ..Propulsion::default()
            },
            ..SubmarineParams::default()
        })
    } else {
        ClassParams::Ship(ship)
    };
    UnitClass {
        name: name.to_string(),
        model: if vfs.exists(model) {
            model.to_string()
        } else {
            String::new()
        },
        params,
    }
}

/// The built-in slice scenario: the player's Type VIIC and one merchant about 3 km off on a
/// crossing course, North Atlantic, daylight. Used until mission loading covers the slice,
/// and by tests.
///
/// Origin 50 N 20 W, 1941-06-01 12:00 UTC. The boat lies stopped at the origin, surfaced,
/// heading north. The merchant starts 3 km away on bearing 045 and steers west (270) at
/// 8 knots towards a waypoint 60 km on, so it crosses about 2.1 km ahead of the boat's bow
/// after roughly 8.6 minutes; it holds that course afterwards.
pub fn slice_scenario(vfs: &Vfs, seed: u64) -> Result<Scenario, MissionError> {
    let mut scenario = slice_units(vfs, seed)?;
    finish_scenario(vfs, &mut scenario.state, SLICE_DATE, SLICE_CREW_RATING);
    Ok(scenario)
}

/// The slice's units without [`finish_scenario`] (for scenarios that add units first).
pub(crate) fn slice_units(vfs: &Vfs, seed: u64) -> Result<Scenario, MissionError> {
    let origin = WorldPos::from_geo(GeoPos::new(-20.0, 50.0, 0.0));
    let geo = origin.to_geo();
    let mut state = SimState::new(seed);
    let mut report = LoadReport::default();

    let class = |state: &mut SimState, name: &str| {
        let class = data::load_unit_class(vfs, name).unwrap_or_else(|e| {
            tracing::warn!(class = name, error = %e, "slice class not loaded; using a stand-in");
            slice_fallback_class(vfs, name)
        });
        add_class_with_fit(state, class, &mut |n| {
            submarine_fit(vfs, n, SLICE_START_UTC.0)
        })
    };
    let boat_class = class(&mut state, SLICE_PLAYER_CLASS);
    let merchant_class = class(&mut state, SLICE_MERCHANT_CLASS);

    state.spawn(
        "Player",
        UnitKind::Submarine,
        Side::Axis,
        boat_class,
        true,
        Body::default(),
    );

    let bearing = 45.0_f64.to_radians();
    let start = heading_vector(bearing) * 3000.0;
    let speed = SLICE_MERCHANT_SPEED_KN * KNOT;
    let heading = 270.0_f64.to_radians();
    let merchant = state.spawn(
        "Merchant",
        UnitKind::Ship,
        Side::Allies,
        merchant_class,
        false,
        Body {
            position: start,
            heading,
            speed,
            ..Body::default()
        },
    );
    let far = start + heading_vector(heading) * 60_000.0;
    state
        .ai
        .set_route(merchant, Route::new(vec![Waypoint::new(far, speed)], speed));
    report.spawned = 2;
    state.sea = sea::Sea::from_weather(&SLICE_WEATHER, seed, sea::WaveConfig::load(vfs));
    state.sensors.sky = sky_clock(SLICE_START_UTC, origin, &SLICE_WEATHER);
    state.sensors.environment.visibility =
        weather_visibility(&SLICE_WEATHER, None, Some(SLICE_START_UTC.1));
    // The slice's weather stays as it is (no variation).
    state.weather = Some(
        crate::weather::DynamicWeather::new(SLICE_WEATHER, crate::weather::WeatherRules::default())
            .with_region(None, Some(SLICE_START_UTC.1)),
    );

    Ok(Scenario {
        state,
        start_utc: SLICE_START_UTC,
        clock_offset_h: 0,
        origin_lat_lon: (geo.lat, geo.lon),
        title: String::new(),
        weather: SLICE_WEATHER,
        report,
    })
}
