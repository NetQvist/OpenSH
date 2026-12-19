//! Building the simulation state from a scenario: air bases, units, the weather.

use super::*;

/// Air bases among `units` (side, mission-frame position at sea level).
pub(super) fn air_bases<'a>(
    origin: WorldPos,
    units: impl Iterator<Item = &'a MisUnit>,
) -> Vec<(Side, DVec3)> {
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
pub(super) fn kind_of_type(type_code: i64) -> Option<UnitKind> {
    match type_code {
        0..=199 => Some(UnitKind::Ship),
        200..=299 => Some(UnitKind::Submarine),
        300..=305 => Some(UnitKind::Aircraft),
        _ => None,
    }
}

pub(super) fn side_of(code: i64) -> Side {
    match code {
        1 => Side::Allies,
        2 => Side::Axis,
        _ => Side::Neutral,
    }
}

/// How [`build_scenario_with`] builds a scenario.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BuildOptions {
    /// Every commander submarine (`Commander=1`) spawns as a player boat, in spawn order
    /// (the seats of a multiplayer mission, [`seats`]); otherwise only the first.
    pub seated: bool,
}

/// Builds a scenario from a parsed mission; `load_class` resolves class names and
/// `load_fit` the torpedo fits of submarine classes (the VFS loaders in [`load_mission`],
/// hand-built values in tests). Never fails: whatever cannot be used is counted in the
/// [`LoadReport`].
pub fn build_scenario(
    file: &MisFile,
    seed: u64,
    load_class: impl FnMut(&str) -> Result<UnitClass, DataError>,
    load_fit: impl FnMut(&str) -> Option<SubmarineFit>,
) -> Scenario {
    build_scenario_with(file, seed, load_class, load_fit, BuildOptions::default())
}

/// [`build_scenario`] with `options` (the multiplayer seats).
pub fn build_scenario_with(
    file: &MisFile,
    seed: u64,
    mut load_class: impl FnMut(&str) -> Result<UnitClass, DataError>,
    mut load_fit: impl FnMut(&str) -> Option<SubmarineFit>,
    options: BuildOptions,
) -> Scenario {
    // Random radii first: everything below sees the placed positions.
    let (mut placed, scattered) = placement::scatter(file, seed);
    // Then the head start of the units under way since an earlier entry time.
    let under_way = head_start::advance(&mut placed);
    let file = &placed;
    let h = &file.header;
    let mut report = LoadReport {
        scattered,
        under_way,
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
        seated: options.seated,
        hold_delayed: true,
        dormant: Vec::new(),
        named: Vec::new(),
        leave_at_end: Vec::new(),
        exits: Vec::new(),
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
    report.exit_in_play = spawner.exits.iter().map(|e| e.units.len()).sum();
    script.exits = std::mem::take(&mut spawner.exits);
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
pub(super) fn spawn_units(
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
pub(super) fn start_weather(
    state: &mut SimState,
    h: &mis::MisHeader,
    weather: Weather,
    start_utc: (i32, u32, u32, u32, u32, u32),
    origin: WorldPos,
) {
    state.sensors.sky = sky_clock(start_utc, origin, &weather);
    // The light table the detection rules read (`sensors::daylight::envlight`).
    state.sensors.sea_type = h.sea_type;
    state.sensors.environment.visibility = weather_visibility(&weather);
    // The weather changes from here by the header's rules (`weather`).
    state.weather = Some(
        crate::weather::DynamicWeather::new(weather, crate::weather::WeatherRules::from_header(h))
            .with_region(Some(h.sea_type), Some(h.month)),
    );
}
