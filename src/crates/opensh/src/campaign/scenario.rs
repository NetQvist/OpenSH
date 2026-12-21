use super::*;

pub(super) fn coordinate(text: &str, pos: char, neg: char) -> Option<f64> {
    let t = text.trim();
    let last = t.chars().last()?.to_ascii_uppercase();
    let v = if last == pos {
        t[..t.len() - 1].trim().parse().ok()
    } else if last == neg {
        t[..t.len() - 1].trim().parse::<f64>().ok().map(|v| -v)
    } else {
        t.parse().ok()
    }?;
    v.is_finite().then_some(v)
}

/// Parses `<lat>N|S,<lon>E|W` or signed degrees `lat,lon`.
pub fn parse_position(text: &str) -> Option<GeoPos> {
    let (lat, lon) = text.split_once(',')?;
    let lat = coordinate(lat, 'N', 'S')?;
    let lon = coordinate(lon, 'E', 'W')?;
    ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon))
        .then(|| GeoPos::new(lon, lat, 0.0))
}

/// The mission header of a patrol start: its date and time, the mission editor's default
/// weather (as the built-in slice).
/// The random campaign layer's `[Mission]` header (data: the patrol's starting weather and
/// its `WeatherRndInterval`, 5 hours in all three sets); `None` (logged) without it.
pub(super) fn layer_header(vfs: &Vfs) -> Option<MisHeader> {
    let path = "data/Campaigns/Campaign/Campaign_RND.mis";
    let bytes = vfs
        .read(path)
        .inspect_err(|e| tracing::warn!("{path}: {e}; the patrol's weather is the default"))
        .ok()?;
    let find = |from: usize, pat: &[u8]| {
        bytes[from..]
            .windows(pat.len())
            .position(|w| w == pat)
            .map(|i| i + from)
    };
    let start = find(0, b"[Mission]")?;
    let end = find(start + 1, b"\n[").unwrap_or(bytes.len());
    mission::mis::parse(&bytes[start..end])
        .inspect_err(|e| tracing::warn!("{path}: header: {e}"))
        .ok()
        .map(|f| f.header)
}

pub(super) fn header(t: CampaignTime) -> MisHeader {
    let (year, month, day, hour, minute) = t.ymd_hm();
    MisHeader {
        title: "Campaign patrol".into(),
        year,
        month,
        day,
        hour,
        minute,
        fog: SLICE_WEATHER.fog,
        clouds: SLICE_WEATHER.clouds,
        precip: SLICE_WEATHER.precip,
        wind_heading_deg: SLICE_WEATHER.wind_heading_deg,
        wind_speed: SLICE_WEATHER.wind_speed,
        ..MisHeader::default()
    }
}

/// The player's boat as a mission unit: stopped, surfaced, on the start's heading.
pub(super) fn player_unit(start: &PatrolStart) -> MisUnit {
    let [long, lat, _] = WorldPos::from_geo(start.at).to_mission();
    MisUnit {
        section: "Campaign player".into(),
        name: "Player".into(),
        class: start.boat.clone(),
        type_code: PLAYER_TYPE_CODE,
        side: PLAYER_SIDE,
        commander: true,
        long,
        lat,
        heading_deg: start.heading_deg,
        crew_rating: DEFAULT_CREW_RATING,
        ..MisUnit::default()
    }
}

/// Loads the campaign and builds the patrol: the boat alone, then the first streaming
/// update places the traffic around it; the living world under the data set's switches
/// (`crate::profile::SetRules::world`).
pub fn patrol_scenario(
    vfs: &Vfs,
    start: &PatrolStart,
    seed: u64,
    rules: opensh_campaign::world::WorldRules,
) -> Result<(Scenario, PatrolStreamer)> {
    patrol_scenario_with(vfs, start, seed, rules, None)
}

/// [`patrol_scenario`] with a career's outfit: its torpedo load replaces the year's in the
/// boat's torpedo fit, and the fit, sonar, electronics and crew are put on the boat once it
/// is built ([`outfit::equip_player`]).
pub fn patrol_scenario_with(
    vfs: &Vfs,
    start: &PatrolStart,
    seed: u64,
    rules: opensh_campaign::world::WorldRules,
    career: Option<(&opensh_campaign::career::CareerData, &outfit::Outfit)>,
) -> Result<(Scenario, PatrolStreamer)> {
    let campaign = crate::memory::with_tag(crate::memory::Tag::CAMPAIGN, || Campaign::load(vfs))
        .context("loading the campaign layers")?
        // The traffic's head start counts back from the patrol's start (the world's endless
        // routes keep every roll).
        .with_head_start(start.time);
    let _tag = crate::memory::scope(crate::memory::Tag::SIM);
    // The patrol's weather: the campaign layer's starting weather, changing at the seasonal
    // intervals (`opensh_sim::weather::interval_hours`), freely (`opensh_sim::weather::Drift::Patrol`).
    let layer = layer_header(vfs);
    let mut patrol_header = header(start.time);
    if let Some(l) = &layer {
        patrol_header.fog = l.fog;
        patrol_header.clouds = l.clouds;
        patrol_header.precip = l.precip;
        patrol_header.wind_heading_deg = l.wind_heading_deg;
        patrol_header.wind_speed = l.wind_speed;
        patrol_header.weather_interval_h = l.weather_interval_h;
    }
    let file = MisFile {
        header: patrol_header,
        units: vec![{
            // A career's boat carries its name (the crew page's `U-2 TypeIIA`).
            let mut u = player_unit(start);
            if let Some((_, o)) = career.filter(|(_, o)| !o.name.is_empty()) {
                u.name = o.name.clone();
            }
            u
        }],
        ..MisFile::default()
    };
    let catalog = UnitCatalog::build(vfs);
    // Read before the ticks: the ships streaming in take their deck cargo from it.
    catalog.cargo_def(vfs);
    let year = file.header.year;
    let mut scenario = mission::build_scenario(
        &file,
        seed,
        |name| catalog.load(vfs, name),
        |name| {
            let mut fit = mission::submarine_fit(vfs, name, year)?;
            if let Some((_, o)) = career
                && !o.torpedoes.is_empty()
                && let Ok(classes) = opensh_sim::weapons::load_torpedo_classes(vfs)
            {
                outfit::apply_load(&mut fit, &classes, &o.torpedoes);
            }
            Some(fit)
        },
    );
    scenario
        .state
        .sea
        .set_config(opensh_sim::sea::WaveConfig::load(vfs));
    let date = u32::try_from(file.header.date_code()).unwrap_or(0);
    mission::finish_scenario(vfs, &mut scenario.state, date, DEFAULT_CREW_RATING);
    crate::hazards::add_campaign_fields(&mut scenario.state, &campaign, start.time);
    // The traffic's sides follow the calendar while the patrol lasts.
    let (_, _, _, hour, minute) = start.time.ymd_hm();
    scenario.state.sides = Some(opensh_sim::sides::DatedSides::starting(
        campaign.roster().sides(),
        date,
        hour * 100 + minute,
    ));
    if let Some((data, o)) = career {
        outfit::equip_player(vfs, data, &mut scenario.state, o);
    } else if let Ok(bytes) = vfs.read(opensh_sim::weapons::load::BASIC_CFG) {
        // Without a career the class's fit of the year (tower, guns, the crew screen's
        // tower and gun places), as a single mission's chosen boat.
        let basic = opensh_formats::ini::Ini::parse(&bytes, opensh_formats::ini::Comments::Inline);
        opensh_sim::mission::fit_class_boat(&mut scenario.state, &basic, year);
    }
    scenario.state.weather = Some(
        opensh_sim::weather::DynamicWeather::new(
            scenario.weather,
            opensh_sim::weather::WeatherRules::patrol(),
        )
        .with_region(None, Some(file.header.month)),
    );
    if scenario.state.player().is_none() {
        anyhow::bail!("campaign boat class `{}` did not load", start.boat);
    }
    let campaign_arc = Arc::new(campaign);
    let prefetch = prefetch::ClassPrefetch::new(
        &Vfs::shared(vfs.roots().iter().cloned()).context("opening data roots")?,
        &catalog,
    );
    let mut streamer = PatrolStreamer {
        campaign: Arc::clone(&campaign_arc),
        streamer: Streamer::new(start.radius_m, seed),
        vfs: prefetch.vfs().clone(),
        catalog,
        ahead: ahead::PlacementsAhead::new(Arc::clone(&campaign_arc), prefetch.requests()),
        prefetch,
        start: start.clone(),
        next_update: 0.0,
        groups: BTreeMap::new(),
        stats: StreamStats::default(),
        career: None,
        world: world::WorldRun::new(vfs, &campaign_arc, seed, "en", rules),
        world_seen: 0,
        plot_seen: 0,
        news_seen: 0,
        seed,
    };
    streamer.update(&mut scenario.state);
    scenario.report.spawned += streamer.stats.units_spawned;
    tracing::info!(
        "campaign patrol at {:.2}N {:.2}E, {}: {} groups ({} units) within {:.0} km",
        start.at.lat,
        start.at.lon,
        start.time,
        streamer.stats.groups_entered,
        streamer.stats.units_spawned,
        start.radius_m / 1000.0,
    );
    crate::session::hand_over_data(vfs, &mut scenario.state);
    Ok((scenario, streamer))
}

/// The groups `campaign` places inside `radius_m` of the start (for listings and tests).
pub fn groups_near(campaign: &Campaign, start: &PatrolStart, seed: u64) -> Vec<SpawnGroup> {
    campaign.spawns_in(
        start.time,
        &opensh_campaign::Area::around(start.at, start.radius_m),
        seed,
    )
}
