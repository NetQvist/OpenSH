//! Loading a mission file into a scenario: the player's boat, the clock's zone.

use super::*;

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
    let options = LoadOptions {
        player,
        ..LoadOptions::default()
    };
    load_mission_bytes(vfs, catalog, path, &bytes, seed, options)
}

/// How [`load_mission_bytes`] loads a mission.
#[derive(Debug, Clone, Copy, Default)]
pub struct LoadOptions<'a> {
    /// The player's boat in place of the mission's ([`load_mission_as`]).
    pub player: Option<&'a PlayerBoat>,
    /// Every commander submarine is a player boat ([`BuildOptions::seated`]): a
    /// multiplayer mission's seats ([`seats::apply_seats`]); each gets its crew.
    pub seated: bool,
}

/// Loads a mission from its file's bytes (`label` names it in messages and logs: its path,
/// or a multiplayer mission's text made by [`seats::apply_seats`]): the one loader behind
/// [`load_mission_as`].
pub fn load_mission_bytes(
    vfs: &Vfs,
    catalog: &UnitCatalog,
    label: &str,
    bytes: &[u8],
    seed: u64,
    options: LoadOptions,
) -> Result<Scenario, MissionError> {
    let (path, player) = (label, options.player);
    // The files the units' readers share (their models and scenes, the libraries) are
    // read once in the load, whoever loads (the game holds them through its own loading
    // screen; a test or tool loading missions did not, and every reader read them again).
    let _hold = opensh_assets::shared::hold();
    let mut file = mis::parse(bytes).map_err(|e| MissionError::Invalid(format!("{path}: {e}")))?;
    if let Some(p) = player {
        choose_player_boat(&mut file, p);
    }
    // The start date decides the units' sides and how old their fits are.
    let sides = std::sync::Arc::new(crate::sides::SideTable::load(vfs));
    let dated = dated::settle(&mut file, &sides, seed);
    let year = file.header.year;
    // The combat libraries (guns, aircraft; kept by the catalogue) and the sensors'
    // equipment tables and electronics library read on two other threads while the units
    // are built: they do not depend on the units.
    let (mut scenario, equipment) = std::thread::scope(|s| {
        let prefetch = std::thread::Builder::new()
            .name("combat libraries".into())
            .spawn_scoped(s, || {
                catalog.combat_libraries(vfs);
                catalog.hold_set_tables(vfs);
            });
        if let Err(e) = prefetch {
            tracing::debug!("combat libraries read in turn: {e}");
        }
        let equipment = std::thread::Builder::new()
            .name("electronics".into())
            .spawn_scoped(s, || Equipment::shared(vfs))
            .inspect_err(|e| tracing::debug!("electronics read in turn: {e}"))
            .ok();
        // The units' classes side by side (each is read once, in any order).
        let classes: Vec<&str> = file
            .all_units()
            .filter(|u| kind_of_type(u.type_code).is_some())
            .map(|u| u.class.as_str())
            .collect();
        catalog.preload(vfs, &classes);
        let scenario = build_scenario_with(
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
                _ => catalog.submarine_fit(vfs, name, year),
            }
            },
            BuildOptions {
                seated: options.seated,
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
    scenario.state.sides = dated.then(|| {
        crate::sides::DatedSides::starting(sides, date, file.header.hour * 100 + file.header.minute)
    });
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
    crate::hazards::add_mission_fields(&mut scenario.state, bytes, i64::from(date));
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
/// A mission file's start time is this local clock, not UTC: on 1 July 1941 in the open
/// North Atlantic the sun rises between 04:00 and 05:00, sets between 20:00 and 21:00, it is
/// dark 22:00–02:00 and the glitter lies under a sun due east at 08:00, south at noon and
/// west at 16:00, i.e. local noon near 12:00 by the game clock.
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
pub(super) fn localise_clock(scenario: &mut Scenario) {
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
