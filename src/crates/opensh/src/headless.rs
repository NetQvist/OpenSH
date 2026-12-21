//! Headless runs: the simulation stepped directly (no thread, fully deterministic) with
//! scripted orders, a final text dump and optionally a screenshot of the final state.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use opensh_render::{ContextOptions, FrameDesc, Renderer, RendererOptions, RgbaImage};
use opensh_sim::{SimEvent, Snapshot};
use opensh_ui::gpu::GpuUi;
use opensh_ui::hud::{OrdersModel, Station};

use crate::cli::{Args, audio_options, start_view};
use crate::combat::CombatView;
use crate::land::{Land, LandData};
use crate::map::{MapScreen, MapState};
use crate::menu::FrontEnd;
use crate::script;
use crate::sea;
use crate::session::{Loaded, Session, load_from_args};
use crate::sky::{self, MissionSky, mission_weather};
use crate::view::View;
use crate::window::scene::{Scene3d, SceneClock, SceneInput, SceneStart, set_view_filters};
use crate::world::World;
use opensh_gamesound::audio::GameAudio;
use opensh_gamesound::events::EventLog;
use opensh_gamesound::messages::Messages;
use opensh_hud::crew_ui::CrewScreen;
use opensh_hud::game_hud::{GameHud, HudContext, Under};
use opensh_hud::overlay_hud::{self as hud, HudInput};
use opensh_hud::recognition_ui::RecognitionBook;
use opensh_sim::pose::UnitPose;

mod frame_dump;
mod hud_shot;
mod hull_cut;
mod shot_tools;
mod shots;
mod still;
use hud_shot::*;
pub use shot_tools::*;
use shots::*;
use still::*;

/// Longest wait for the land of a still (terrain tiles and harbours).
const LAND_TIMEOUT: Duration = Duration::from_secs(120);

/// Renderer options from the flags.
pub fn renderer_options(args: &Args) -> RendererOptions {
    RendererOptions {
        context: ContextOptions {
            backend: args.backend,
            allow_fallback: true,
        },
        msaa_samples: args.msaa,
        ..RendererOptions::default()
    }
}

/// Poses straight from a snapshot (no interpolation).
pub fn snapshot_poses(snap: &Snapshot) -> Vec<UnitPose> {
    snap.units.iter().map(UnitPose::of).collect()
}

/// The view bearing a fire order without one uses.
pub fn view_bearing(view: &View, snap: &Snapshot) -> f64 {
    view.frame(&snapshot_poses(snap), snap.player.as_ref().map(|p| p.id))
        .bearing
}

/// `--star-shell <bearing>,<range>`: a star shell over that point from the player's boat.
fn star_shell(state: &mut opensh_sim::SimState, spec: &str) -> Result<()> {
    let (b, r) = spec
        .split_once(',')
        .context("--star-shell: expected <bearing>,<range>")?;
    let bearing: f64 = b.trim().parse().context("--star-shell: bad bearing")?;
    let range: f64 = r.trim().parse().context("--star-shell: bad range")?;
    let player = state.player().context("--star-shell: no player boat")?;
    let at = state.bodies[player.index()].position
        + opensh_core::angle::heading_vector(bearing.to_radians()) * range;
    opensh_sim::asw::fire_star_shell(state, player, at, &mut Vec::new());
    Ok(())
}

/// Runs headless for `ticks` ticks.
pub fn run(args: &Args, ticks: u64) -> Result<()> {
    // A multiplayer battle (`crate::net_game::headless`).
    if args.host.is_some() || args.join.is_some() {
        return crate::net_game::headless::run(args, ticks);
    }
    let (vfs, profile) = crate::session::open_data(args)?;
    tracing::info!("data profile: {}", profile.profile.name);
    let rules = crate::profile::SetRules::of(&vfs, &profile);
    let Some(loaded) = load_scenario(args, &vfs, &profile, &rules)? else {
        return Ok(());
    };
    let (mut session, weather) = start_session(args, &vfs, &profile, &rules, loaded)?;
    // The script's world orders (`spawn`) read the data.
    session.set_data(vfs.clone());
    let script = match &args.script {
        Some(s) => script::parse(s)?,
        None => Vec::new(),
    };
    // The script's `expect` checks (`script::Checker`).
    session.checker = script::Checker::from_script(&script);
    place_lights(args, &mut session.state)?;
    let view = run_view(args, &rules, &mut session)?;
    // `--record`: the run from here, as a replay (`crate::replay`).
    start_recording(args, &vfs, &rules, &mut session)?;
    let output = crate::cli::audio_output(args, true)?;
    let mut sound = crate::memory::with_tag(crate::memory::Tag::SOUND, || {
        GameAudio::open(vfs.roots(), &output, audio_options(args), args.seed)
    })?;
    crate::memory::log_report("after load", None);
    // `--dump-every`: the inspection dump as a time series (`crate::dump`).
    if let Some(every) = args.dump_every {
        session.sampler = Some(crate::dump::Sampler::new(
            args.dump_format,
            crate::session::seconds_to_ticks(every).max(1),
        ));
    }
    let start = std::time::Instant::now();
    // The event camera follows the run's launches for the screenshot (the settings file's
    // `EventCamera` option when `--config` is given, else on).
    let mut event_cam = opensh_hud::event_cam::EventCam::new(
        crate::config::load(args.config.as_deref(), &crate::menu::realism_model(&vfs))
            .video
            .event_camera,
    );
    event_cam.set_impact(opensh_hud::event_cam::ImpactShake::load(&vfs));
    event_cam.set_script(opensh_hud::event_cam::EventScript::load(&vfs));
    // The remote camera (`--view remote`) rides the newest of the player's weapons through
    // the run, so a hit is still shown when the run ends on it.
    let mut remote_cam = crate::remote_cam::RemoteCam::default();
    // What damaged the boat last: the results page's line on its loss (`--debrief`).
    let mut loss = crate::loss::LossWatch::default();
    // `--trace`: the run's typed trace (`crate::trace`), from its first tick.
    let mut tracer = start_trace(args, &profile, &session, &weather)?;
    let tracing = tracer.is_some();
    let mut ride = |snap: &Snapshot, events: &[SimEvent], log: &EventLog| {
        loss.on_events(events, snap.player.as_ref().map(|p| p.id));
        remote_cam.on_events(events, snap);
        if view.mode == crate::view::ViewMode::Remote {
            let player = snap.player.as_ref().map(|p| p.id);
            let none = CombatView::default();
            let poses = snapshot_poses(snap);
            remote_cam.shot(snap.tick.seconds(), &poses, &none, player, &|_, _| 0.0);
        }
        if let Some(t) = tracer.as_mut() {
            t.observe(snap, events, log);
        }
    };
    match sound.as_mut() {
        Some(sound) => {
            let (wind, rain) = snap_weather_sound(&session.state).unwrap_or((
                weather.wind_speed,
                opensh_core::visibility::precip_level_intensity(weather.precip),
            ));
            sound.set_weather(wind, rain);
            let mut observe = |snap: &Snapshot, events: &[SimEvent], log: &mut EventLog| {
                if let Some(w) = &snap.weather {
                    let (wind, rain) = sky::sound_weather(w);
                    sound.set_weather(wind, rain);
                }
                let ears = view.snapshot_ears(snap, args.crew, |c| sound.camera_environment(c));
                sound.tick(ears, snap, events, log);
                event_cam.on_events(events, snap);
                ride(snap, events, log);
            };
            session.run_observed(
                &script,
                ticks,
                |snap| view_bearing(&view, snap),
                Some(&mut observe),
            );
        }
        None if args.screenshot.is_some() => {
            let mut observe = |snap: &Snapshot, events: &[SimEvent], log: &mut EventLog| {
                event_cam.on_events(events, snap);
                ride(snap, events, log);
            };
            session.run_observed(
                &script,
                ticks,
                |snap| view_bearing(&view, snap),
                Some(&mut observe),
            );
        }
        // `--debrief` follows the boat's damage for the loss's line; `--trace` writes.
        None if args.debrief.is_some() || tracing => {
            let mut observe =
                |snap: &Snapshot, events: &[SimEvent], log: &mut EventLog| ride(snap, events, log);
            session.run_observed(
                &script,
                ticks,
                |snap| view_bearing(&view, snap),
                Some(&mut observe),
            );
        }
        None => session.run(&script, ticks, |snap| view_bearing(&view, snap)),
    }
    if let (Some(t), Some(path)) = (tracer, args.trace.as_ref()) {
        t.finish()
            .with_context(|| format!("--trace: writing {}", path.display()))?;
        println!("traced {}", path.display());
    }
    if let Some(sound) = sound {
        sound.finish()?;
    }
    if let Some(r) = session.recorder.take()
        && let Some(path) = r.write(&session.state, session.patrol.as_ref())
    {
        println!("recorded {}", path.display());
    }
    tracing::info!(
        "simulated {ticks} ticks ({} s) in {:.2?}",
        ticks as f64 / f64::from(opensh_sim::TICKS_PER_SECOND),
        start.elapsed()
    );
    crate::memory::log_report("after the run", None);
    let verdicts = session
        .checker
        .take()
        .map(|mut c| c.finish(session.state.tick))
        .unwrap_or_default();
    write_dump(args, &mut session, &verdicts)?;
    if let Some(out) = &args.screenshot {
        let cams = (event_cam, remote_cam);
        final_screenshot(args, &vfs, &mut session, view.clone(), &weather, cams, out)?;
    }
    if let Some(out) = &args.debrief {
        debrief_page(args, &vfs, (&mut session, &view), &weather, loss, out)?;
    }
    let failed = verdicts.iter().filter(|v| !v.pass).count();
    if failed > 0 {
        anyhow::bail!("{failed} of {} expectations failed", verdicts.len());
    }
    Ok(())
}

/// The scenario of a run: from the arguments, or what the menu script launches (`None`:
/// the script launched nothing).
fn load_scenario(
    args: &Args,
    vfs: &opensh_vfs::Vfs,
    profile: &crate::profile::GameProfile,
    rules: &crate::profile::SetRules,
) -> Result<Option<Loaded>> {
    Ok(Some(match &args.menu_script {
        Some(script) => match menu_launch(args, vfs, profile, rules, script)? {
            Some(loaded) => loaded,
            None => return Ok(None),
        },
        None => {
            let mut loaded = crate::memory::with_tag(crate::memory::Tag::SIM, || {
                load_from_args(vfs, rules, args)
            })?;
            // A game from the flags is always new: the flags' fidelity setting.
            crate::menu::start_fidelity(&mut loaded.scenario.state, &args.fidelity_setting());
            loaded
        }
    }))
}

/// The debug lights the arguments ask for: a star shell, a searchlight.
fn place_lights(args: &Args, state: &mut opensh_sim::SimState) -> Result<()> {
    if let Some(spec) = args.star_shell.as_deref() {
        star_shell(state, spec)?;
    }
    if let Some(unit) = args.searchlight {
        state
            .searchlights
            .lights
            .push(opensh_sim::searchlight::Searchlight {
                unit: Some(unit),
                node: "L01".into(),
                ..Default::default()
            });
    }
    Ok(())
}

/// The run's state dump, to the `--dump` file or to the output, followed by the checks'
/// verdicts (`expect PASS|FAIL …` lines, or one JSON object each).
fn write_dump(args: &Args, session: &mut Session, verdicts: &[script::Verdict]) -> Result<()> {
    let mut dump = match session.sampler.as_mut() {
        Some(s) => s.finish(&session.state, &session.info, &session.log),
        None => crate::dump::sample(
            args.dump_format,
            &session.state,
            &session.info,
            &session.log,
        ),
    };
    for v in verdicts {
        match args.dump_format {
            crate::dump::Format::Text => dump.push_str(&format!("{}\n", v.line())),
            crate::dump::Format::Json => dump.push_str(&format!("{}\n", v.json())),
        }
    }
    match &args.dump {
        Some(path) => {
            std::fs::write(path, &dump).with_context(|| format!("writing {}", path.display()))?
        }
        None => print!("{dump}"),
    }
    Ok(())
}

/// The session of a run: the loaded scenario with its weather, sea floor and the data
/// set's tuning, the event log and the recognition manual in the text language; returns
/// it with the weather drawn.
fn start_session(
    args: &Args,
    vfs: &opensh_vfs::Vfs,
    profile: &crate::profile::GameProfile,
    rules: &crate::profile::SetRules,
    loaded: Loaded,
) -> Result<(Session, opensh_sim::mission::Weather)> {
    let (mut scenario, own_weather) = (loaded.scenario, loaded.own_weather);
    if let Some(h) = args.start_hour {
        crate::session::start_at_hour(&mut scenario, h);
    }
    // The simulation's sea must be the one drawn (same weather, seed and wave parameters).
    let mut weather = sea::scenario_weather(scenario.weather, own_weather, args.wind);
    if let Some(heading) = args.wind_heading {
        weather.wind_heading_deg = heading;
    }
    if let Some(start) = &args.start_weather {
        weather = sky::weather_levels(start, weather.wind_heading_deg)?;
    }
    // The weather (and the sea of its wind) starts here and changes by the scenario's
    // rules; the sensors see as far as the picture shows (the window does the same).
    let visibility = {
        let info = crate::session::MissionInfo::of(&scenario)?;
        let sea_type = sky::sea_type(vfs, &info);
        sky::start_weather(&mut scenario.state, weather, &info, sea_type);
        sky::force_weather_changes(&mut scenario.state, args.weather_at.as_deref())?;
        sky::sensor_visibility(&weather, &info, sea_type)
    };
    scenario.state.sensors.environment.visibility = visibility;
    scenario.state.sea.prepare();
    // The world's sea floor under the units, as in the window (none with `--no-land`).
    let floor = if args.no_land {
        None
    } else {
        crate::memory::with_tag(crate::memory::Tag::TERRAIN, || LandData::open(vfs))
    };
    crate::seabed::install(&mut scenario.state, floor.as_ref());
    // The data set's tuning (data first, then the profile).
    let limits = crate::profile::CompressionLimits::load(vfs, &profile.settings);
    let tuning = crate::profile::load_tuning(vfs, &profile.settings, &limits);
    crate::profile::install_tuning(&mut scenario.state, &tuning);
    apply_run_settings(args, vfs, &mut scenario.state)?;
    let mut session = Session::new(scenario)?;
    session
        .effects
        .set_hull_strips(crate::effects::hull_strips(vfs, &session.state));
    crate::effects::use_data_effects(
        &opensh_fxdata::data_effects::DataEffectSet::load(
            vfs,
            &mut opensh_assets::AssetCache::new(),
        ),
        &mut session.effects,
        &mut session.combat,
    );
    // Dated torpedo failures follow the mission's (or the patrol's) date.
    session.state.weapons.config.date = Some(session.info.date_yyyymmdd());
    session.patrol = loaded.patrol;
    {
        let _tag = crate::memory::scope(crate::memory::Tag::HUD);
        let lang = crate::config::text_language(args.config.as_deref(), vfs);
        session.log = EventLog::new(Messages::load(vfs, &lang), rules.reports.clone());
        session.log.set_visibility(visibility);
        session.attack.book = RecognitionBook::load(vfs, &lang);
        session.attack.messages = session.log.messages().clone();
    }
    Ok((session, weather))
}

/// The run's realism and tunable overrides from the flags (`--realism`, `--tune`), set
/// before the first tick. The fidelity flags set a new game's setting when it is loaded
/// ([`load_scenario`]); a loaded save keeps its own.
fn apply_run_settings(
    args: &Args,
    vfs: &opensh_vfs::Vfs,
    state: &mut opensh_sim::SimState,
) -> Result<()> {
    if let Some(spec) = &args.realism {
        let presets = opensh_sim::realism::RealismSettings::load(vfs).unwrap_or_default();
        state.set_realism(crate::cli::parse_realism(spec, &presets)?);
    }
    if let Some(path) = &args.tune {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("--tune: reading {}", path.display()))?;
        let tunables = opensh_sim::tunables::Tunables::parse(&text)
            .with_context(|| format!("--tune {}", path.display()))?;
        state.set_tunables(tunables);
    }
    Ok(())
}

/// `--trace`: the trace file with its header and the units' first sample (`None` without
/// the flag).
fn start_trace(
    args: &Args,
    profile: &crate::profile::GameProfile,
    session: &Session,
    weather: &opensh_sim::mission::Weather,
) -> Result<Option<crate::trace::Tracer<std::io::BufWriter<std::fs::File>>>> {
    let Some(path) = &args.trace else {
        return Ok(None);
    };
    let every = args.trace_interval();
    if every.is_nan() || every <= 0.0 {
        anyhow::bail!("--trace-every must be positive");
    }
    let mut tracer = crate::trace::Tracer::create(path, every)?;
    let scenario = trace_scenario_name(args);
    let run = crate::trace::RunInfo {
        scenario: &scenario,
        data_set: profile.profile.id.as_str(),
        seed: session.state.seed,
        weather,
        start: &session.info.start,
        every,
        no_land: args.no_land,
    };
    tracer.header(&session.state, &run);
    tracer.sample(&Snapshot::capture(&session.state));
    Ok(Some(tracer))
}

/// The scenario's name in a trace: the scenario file's, else the mission, the campaign,
/// the menu script's launch or the built-in scenario.
fn trace_scenario_name(args: &Args) -> String {
    if let Some(stem) = args.scenario_file.as_deref().and_then(Path::file_stem) {
        stem.to_string_lossy().into_owned()
    } else if let Some(m) = &args.mission {
        m.clone()
    } else if args.campaign {
        "campaign".into()
    } else if args.menu_script.is_some() {
        "menu".into()
    } else {
        args.builtin().into()
    }
}

/// The run's view: the flags' camera; a run that looks through a periscope raises it.
fn run_view(args: &Args, rules: &crate::profile::SetRules, session: &mut Session) -> Result<View> {
    let mut view = start_view(args, rules)?;
    view.optic_radius = opensh_hud::periscope::optic_radius(args.width, args.height);
    // A run that looks through a periscope starts with it raised (a screenshot shows the
    // view; a script can still lower it: `periscope down`) and raises it again whenever the
    // data set's periscope speed limit lowered it and the boat is slow enough again
    // (`Session::station_scope`).
    let start_mode = args
        .station
        .as_deref()
        .and_then(opensh_hud::game_hud::parse_station)
        .and_then(opensh_hud::game_hud::station_view)
        .map_or(view.mode, |(mode, _)| mode);
    if start_mode.periscope() {
        session.station_scope = Some(crate::session::periscope_scope(start_mode));
        session.raise_station_scope(&[], true);
    }
    if let Some(p) = Snapshot::capture(&session.state).player {
        view.periscope_height = crate::session::periscope_camera_height(&p, start_mode);
    }
    Ok(view)
}

/// `--record`: the run from here on recorded as a replay (`crate::replay`).
fn start_recording(
    args: &Args,
    vfs: &opensh_vfs::Vfs,
    rules: &crate::profile::SetRules,
    session: &mut Session,
) -> Result<()> {
    if let Some(path) = &args.record {
        let source = crate::saves::Source::of_args(args).context("--record: no source")?;
        let spec = crate::replay::RecordSpec {
            path: path.clone(),
            source,
            title: String::new(),
            profile: crate::campaign::career::save_profile(vfs, rules.profile),
            data: crate::replay::data_fingerprint(vfs),
        };
        session.recorder =
            crate::replay::Recorder::start(&session.state, session.patrol.as_ref(), spec);
    }
    Ok(())
}

/// `--screenshot`: the final state drawn to `out` from `view`, with the run's event and
/// remote cameras.
fn final_screenshot(
    args: &Args,
    vfs: &opensh_vfs::Vfs,
    session: &mut Session,
    mut view: View,
    weather: &opensh_sim::mission::Weather,
    cams: (
        opensh_hud::event_cam::EventCam,
        crate::remote_cam::RemoteCam,
    ),
    out: &Path,
) -> Result<()> {
    // A locked optic looks at its target; the open manual page needs its silhouette.
    let snap = Snapshot::capture(&session.state);
    // A deck station the dived boat cannot man: the command room, as in the window.
    let args = &*available_station_args(args, &snap);
    // The start station's camera first (a gun sight looks at the lock too).
    if !args.overlay_hud
        && let Some((mode, zoomed)) = args
            .station
            .as_deref()
            .and_then(opensh_hud::game_hud::parse_station)
            .and_then(opensh_hud::game_hud::station_view)
    {
        set_camera(&mut view, mode, zoomed, &snap);
    }
    if view.mode.first_person()
        && let Some(p) = snap.player.as_ref()
        && let Some(t) = p.tdc.filter(|t| t.tdc.lock.is_some())
        && let Some(boat) = snap.unit(p.id)
    {
        view.look_towards(t.tdc.bearing, boat.heading);
    }
    // A gun the player lays (`gun … lay` in the script): the view shows where it points.
    if let Some(p) = snap.player.as_ref() {
        let stations = opensh_sim::guns::station_views(&session.state, p.id);
        crate::gun_hand::look_at_hand(&mut view, &stations);
    }
    session.attack.book.prepare(vfs);
    // The sea the simulation has now (it follows the changing weather; the scene scales
    // it by position as the snapshot says).
    let sea = sea::evaluate(
        session
            .state
            .sea
            .sea_state()
            .unwrap_or_else(|| sea::sea_state(weather)),
        session.state.seed,
        session.state.tick.seconds(),
    )?;
    tracing::info!("sea: {} m/s, grids in {:.1?}", sea.sea.wind.speed, sea.cost);
    let (image, faults) = screenshot(args, vfs, session, &view, sea, weather, cams, None)?;
    save_image(out, &image)?;
    println!("wrote {}", out.display());
    check_frame(&faults)
}

/// Ends the mission of `state` (the player leaving it, unless it already ended), prints its
/// debriefing and renders the debriefing page (`Page final`) to `out` at the
/// `--width`×`--height` screen.
pub fn debrief_page(
    args: &Args,
    vfs: &opensh_vfs::Vfs,
    (session, view): (&mut Session, &View),
    weather: &opensh_sim::mission::Weather,
    loss: crate::loss::LossWatch,
    out: &Path,
) -> Result<()> {
    use opensh_sim::mission::debrief::Debriefing;
    use opensh_sim::mission::script::EndReason;
    let mut d = Debriefing::of(&session.state, None)
        .context("--debrief: the mission has no script (single missions and academy courses)")?;
    let lost = d.end == Some(EndReason::BoatLost);
    d.end = d.end.or(Some(EndReason::Quit));
    print!("{}", d.to_text());
    let realism = crate::menu::realism_model(vfs);
    let settings = crate::config::load(args.config.as_deref(), &realism);
    let profile = crate::profile::GameProfile::choose(vfs, None, None)
        .profile
        .id;
    let mut front = FrontEnd::open(vfs.roots(), settings, realism, false, profile)?;
    let mut model = crate::menu::debrief_model(&d);
    if lost {
        model.lost = Some(loss.cause());
    } else {
        // The player leaving at sea, as the pause menu's Exit Patrol: the page under the
        // way out's headline.
        let detected = opensh_sim::attention::player_detected(&session.state);
        model.left = Some(opensh_ui::screens::debrief::Leaving::of(detected));
    }
    front.debrief(model);
    let size = (args.width, args.height);
    let image = if lost {
        // The boat lost: the page over the scene, the ship camera on the wreck.
        wreck_page(args, vfs, (session, view), weather, &mut front)?
    } else {
        let list = front.draw(size.0, size.1);
        let mut renderer = Renderer::new(renderer_options(args))?;
        let mut gpu = GpuUi::default();
        opensh_ui::gpu::render_image(
            &mut renderer,
            &mut gpu,
            &list,
            &front.ui.textures,
            size,
            [0, 0, 0],
        )?
    };
    save_image(out, &image)?;
    println!("wrote {}", out.display());
    Ok(())
}

/// The boat-lost results page `front` over the session's scene from the ship camera on
/// the wreck (`crate::loss`; the window circles it).
fn wreck_page(
    args: &Args,
    vfs: &opensh_vfs::Vfs,
    (session, view): (&mut Session, &View),
    weather: &opensh_sim::mission::Weather,
    front: &mut FrontEnd,
) -> Result<RgbaImage> {
    let mut view = view.clone();
    view.enter_ship();
    view.ship_surface = true;
    let state = &session.state;
    let sea = sea::evaluate(
        state
            .sea
            .sea_state()
            .unwrap_or_else(|| sea::sea_state(weather)),
        state.seed,
        state.tick.seconds(),
    )?;
    let cams = (
        opensh_hud::event_cam::EventCam::new(false),
        crate::remote_cam::RemoteCam::default(),
    );
    let (image, faults) = screenshot(args, vfs, session, &view, sea, weather, cams, Some(front))?;
    check_frame(&faults)?;
    Ok(image)
}

/// `args` with `--station` set to the command room when the boat cannot man the station
/// it names (`game_hud::available_station`: the bridge and the guns of a dived boat).
fn available_station_args<'a>(args: &'a Args, snap: &Snapshot) -> std::borrow::Cow<'a, Args> {
    let Some(asked) = args
        .station
        .as_deref()
        .and_then(opensh_hud::game_hud::parse_station)
    else {
        return std::borrow::Cow::Borrowed(args);
    };
    let shown = opensh_hud::game_hud::available_station(asked, snap.player.as_ref());
    if shown == asked {
        return std::borrow::Cow::Borrowed(args);
    }
    tracing::info!("station {asked:?}: the bridge is under water, the command room instead");
    let mut moved = args.clone();
    moved.station = Some("command-room".into());
    std::borrow::Cow::Owned(moved)
}

/// Sets a station's camera; the free camera starts where the orbit camera of the flags
/// (`--yaw`, `--pitch`, `--distance`) would be.
fn set_camera(view: &mut View, mode: crate::view::ViewMode, zoomed: bool, snap: &Snapshot) {
    if mode == crate::view::ViewMode::Free {
        // The free camera's station also shows the ship camera (`--view ship`).
        if view.mode != mode
            && !matches!(
                view.mode,
                crate::view::ViewMode::Ship | crate::view::ViewMode::Remote
            )
        {
            view.set_mode(crate::view::ViewMode::External);
            view.enter_free_here(&snapshot_poses(snap), snap.player.as_ref().map(|p| p.id));
        }
        return;
    }
    view.set_mode(mode);
    view.zoomed = zoomed;
}

/// Runs `--menu-script` on the front end (settings from `--config` if given, else the
/// defaults) at the `--width`×`--height` screen; `shot:` steps render it on the GPU. The
/// scenario of the launched mission, `None` when the script started none.
pub fn menu_launch(
    args: &Args,
    vfs: &opensh_vfs::Vfs,
    profile: &crate::profile::GameProfile,
    rules: &crate::profile::SetRules,
    script: &str,
) -> Result<Option<Loaded>> {
    let steps = crate::menu::parse_script(script)?;
    let realism = crate::menu::realism_model(vfs);
    // The active data profile's pack options (`[Fidelity.<profile>]`) apply, as in the window.
    let settings = crate::config::load_profiled(
        args.config.as_deref(),
        &realism,
        profile.settings.id().as_str(),
    );
    let mut front = FrontEnd::open(vfs.roots(), settings, realism, false, rules.profile)?;
    front.stack.data.mod_options = profile.mod_options_page();
    let limits = crate::profile::CompressionLimits::load(vfs, &profile.settings);
    let tuning = crate::profile::load_tuning(vfs, &profile.settings, &limits);
    front.stack.data.fidelity = crate::config::fidelity_page(&tuning);
    let size = (args.width, args.height);
    let mut gpu: Option<(Renderer, GpuUi)> = None;
    let mut modes = crate::modes::Modes::default();
    // As the window does with the main menu.
    modes.preload_museum(vfs);
    let outcome = crate::menu::run_script(&mut front, &steps, size, |front, path| {
        let (renderer, gpu) = match &mut gpu {
            Some(g) => g,
            None => {
                let mut renderer = Renderer::new(renderer_options(args))?;
                // The settings' graphics (TAA, render scale, ...) as the window applies them.
                crate::graphics::apply(
                    &mut renderer,
                    &front.stack.data.settings.video.graphics,
                    !args.msaa_given,
                );
                gpu.insert((renderer, GpuUi::default()))
            }
        };
        // The menus, with the museum's model on its page.
        let image = modes.front_image(renderer, gpu, front, size)?;
        save_image(path, &image)?;
        println!("wrote {}", path.display());
        Ok(())
    })?;
    crate::memory::log_report(
        &format!(
            "after the menus ({} interface textures, {:.1} MB decoded)",
            front.ui.textures.len(),
            front.ui.textures.bytes() as f64 / 1e6
        ),
        gpu.as_ref().and_then(|(r, _)| r.gpu_memory()),
    );
    let Some(launch) = outcome.launch else {
        println!(
            "menu script ended on `{}`{}",
            front.stack.current(),
            if outcome.quit { " (quit)" } else { "" }
        );
        return Ok(None);
    };
    if let crate::menu::Launch::Mission(m) = &launch {
        println!("menu: boat {:?}", m.boat);
    }
    println!(
        "menu: start {}, realism {} %",
        launch.describe(),
        front.stack.data.realism.percentage(launch.realism())
    );
    let careers_dir = front.stack.data.careers_dir.clone();
    Ok(Some(launch.load_with(
        vfs,
        rules,
        careers_dir.as_deref(),
        args.seed,
        &args.fidelity_setting(),
    )?))
}
