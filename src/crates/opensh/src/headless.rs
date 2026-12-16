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
use crate::crew_ui::CrewScreen;
use crate::game_hud::{GameHud, HudContext, Under};
use crate::hud::{self, HudInput};
use crate::land::{Land, LandData};
use crate::map::{MapScreen, MapState};
use crate::menu::FrontEnd;
use crate::recognition_ui::RecognitionBook;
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
use opensh_sim::pose::UnitPose;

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
    let (vfs, profile) = crate::session::open_data(args)?;
    tracing::info!("data profile: {}", profile.profile.name);
    let rules = crate::profile::SetRules::of(&vfs, &profile);
    let loaded = match &args.menu_script {
        Some(script) => match menu_launch(args, &vfs, &profile, &rules, script)? {
            Some(loaded) => loaded,
            None => return Ok(()),
        },
        None => crate::memory::with_tag(crate::memory::Tag::SIM, || {
            load_from_args(&vfs, &rules, args)
        })?,
    };
    let (mut session, weather) = start_session(args, &vfs, &profile, &rules, loaded)?;
    let script = match &args.script {
        Some(s) => script::parse(s)?,
        None => Vec::new(),
    };
    if let Some(spec) = args.star_shell.as_deref() {
        star_shell(&mut session.state, spec)?;
    }
    if let Some(unit) = args.searchlight {
        session
            .state
            .searchlights
            .lights
            .push(opensh_sim::searchlight::Searchlight {
                unit: Some(unit),
                node: "L01".into(),
                ..Default::default()
            });
    }
    let view = run_view(args, &rules, &mut session)?;
    // `--record`: the run from here, as a replay (`crate::replay`).
    start_recording(args, &vfs, &rules, &mut session)?;
    let output = crate::cli::audio_output(args, true)?;
    let mut sound = crate::memory::with_tag(crate::memory::Tag::SOUND, || {
        GameAudio::open(vfs.roots(), &output, audio_options(args), args.seed)
    })?;
    crate::memory::log_report("after load", None);
    let start = std::time::Instant::now();
    // The event camera follows the run's launches for the screenshot (the settings file's
    // `EventCamera` option when `--config` is given, else on).
    let mut event_cam = crate::event_cam::EventCam::new(
        crate::config::load(args.config.as_deref(), &crate::menu::realism_model(&vfs))
            .video
            .event_camera,
    );
    event_cam.set_impact(crate::event_cam::ImpactShake::load(&vfs));
    // The remote camera (`--view remote`) rides the newest of the player's weapons through
    // the run, so a hit is still shown when the run ends on it.
    let mut remote_cam = crate::remote_cam::RemoteCam::default();
    // What damaged the boat last: the results page's line on its loss (`--debrief`).
    let mut loss = crate::loss::LossWatch::default();
    let mut ride = |snap: &Snapshot, events: &[SimEvent]| {
        loss.on_events(events, snap.player.as_ref().map(|p| p.id));
        remote_cam.on_events(events, snap);
        if view.mode == crate::view::ViewMode::Remote {
            let player = snap.player.as_ref().map(|p| p.id);
            let none = CombatView::default();
            let poses = snapshot_poses(snap);
            remote_cam.shot(snap.tick.seconds(), &poses, &none, player, &|_, _| 0.0);
        }
    };
    match sound.as_mut() {
        Some(sound) => {
            let (wind, precip) =
                snap_weather_sound(&session.state).unwrap_or((weather.wind_speed, weather.precip));
            sound.set_weather(wind, precip);
            let mut observe = |snap: &Snapshot, events: &[SimEvent], log: &mut EventLog| {
                if let Some(w) = &snap.weather {
                    let (wind, precip) = sky::sound_weather(w);
                    sound.set_weather(wind, precip);
                }
                sound.tick(view.snapshot_ears(snap, args.crew), snap, events, log);
                event_cam.on_events(events, snap);
                ride(snap, events);
            };
            session.run_observed(
                &script,
                ticks,
                |snap| view_bearing(&view, snap),
                Some(&mut observe),
            );
        }
        None if args.screenshot.is_some() => {
            let mut observe = |snap: &Snapshot, events: &[SimEvent], _: &mut EventLog| {
                event_cam.on_events(events, snap);
                ride(snap, events);
            };
            session.run_observed(
                &script,
                ticks,
                |snap| view_bearing(&view, snap),
                Some(&mut observe),
            );
        }
        // `--debrief` follows the boat's damage for the loss's line.
        None if args.debrief.is_some() => {
            let mut observe =
                |snap: &Snapshot, events: &[SimEvent], _: &mut EventLog| ride(snap, events);
            session.run_observed(
                &script,
                ticks,
                |snap| view_bearing(&view, snap),
                Some(&mut observe),
            );
        }
        None => session.run(&script, ticks, |snap| view_bearing(&view, snap)),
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
    let dump = session.dump();
    match &args.dump {
        Some(path) => {
            std::fs::write(path, &dump).with_context(|| format!("writing {}", path.display()))?
        }
        None => print!("{dump}"),
    }
    if let Some(out) = &args.screenshot {
        let cams = (event_cam, remote_cam);
        final_screenshot(args, &vfs, &mut session, view.clone(), &weather, cams, out)?;
    }
    if let Some(out) = &args.debrief {
        debrief_page(args, &vfs, (&mut session, &view), &weather, loss, out)?;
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
    let weather = sea::scenario_weather(scenario.weather, own_weather, args.wind);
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
    // The data set's tuning (data first, then the profile; ADR 0019).
    let limits = crate::profile::CompressionLimits::load(vfs, &profile.settings);
    scenario
        .state
        .set_tuning(crate::profile::load_tuning(vfs, &profile.settings, &limits));
    let mut session = Session::new(scenario)?;
    session
        .effects
        .set_hull_strips(crate::effects::hull_strips(vfs, &session.state));
    crate::effects::use_data_effects(
        &opensh_app::data_effects::DataEffectSet::load(vfs, &mut opensh_assets::AssetCache::new()),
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

/// The run's view: the flags' camera; a run that looks through a periscope raises it.
fn run_view(args: &Args, rules: &crate::profile::SetRules, session: &mut Session) -> Result<View> {
    let mut view = start_view(args, rules)?;
    view.optic_radius = crate::periscope::optic_radius(args.width, args.height);
    // A run that looks through a periscope starts with it raised (a screenshot shows the
    // view; a script can still lower it: `periscope down`) and raises it again whenever the
    // data set's periscope speed limit lowered it and the boat is slow enough again
    // (`Session::station_scope`).
    let start_mode = args
        .station
        .as_deref()
        .and_then(crate::game_hud::parse_station)
        .and_then(crate::game_hud::station_view)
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
    cams: (crate::event_cam::EventCam, crate::remote_cam::RemoteCam),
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
            .and_then(crate::game_hud::parse_station)
            .and_then(crate::game_hud::station_view)
    {
        set_camera(&mut view, mode, zoomed, &snap);
    }
    if view.mode.first_person()
        && let Some(p) = snap.player.as_ref()
        && let Some(t) = p.tdc.filter(|t| t.tdc.lock.is_some())
        && let Some(boat) = snap.units.get(p.id.index())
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
    let image = screenshot(args, vfs, session, &view, sea, weather, cams, None)?;
    save_image(out, &image)?;
    println!("wrote {}", out.display());
    Ok(())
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
        crate::event_cam::EventCam::new(false),
        crate::remote_cam::RemoteCam::default(),
    );
    screenshot(args, vfs, session, &view, sea, weather, cams, Some(front))
}

/// `args` with `--station` set to the command room when the boat cannot man the station
/// it names (`game_hud::available_station`: the bridge and the guns of a dived boat).
fn available_station_args<'a>(args: &'a Args, snap: &Snapshot) -> std::borrow::Cow<'a, Args> {
    let Some(asked) = args
        .station
        .as_deref()
        .and_then(crate::game_hud::parse_station)
    else {
        return std::borrow::Cow::Borrowed(args);
    };
    let shown = crate::game_hud::available_station(asked, snap.player.as_ref());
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
            if let Some(h) = std::env::var("DBG_FREE_Y")
                .ok()
                .and_then(|v| v.parse::<f64>().ok())
            {
                view.free_eye.y = h;
            }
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
    let settings = crate::config::load(args.config.as_deref(), &realism);
    let mut front = FrontEnd::open(vfs.roots(), settings, realism, false, rules.profile)?;
    front.stack.data.mod_options = profile.mod_options_page();
    let size = (args.width, args.height);
    let mut gpu: Option<(Renderer, GpuUi)> = None;
    let mut modes = crate::modes::Modes::default();
    // As the window does with the main menu.
    modes.preload_museum(vfs);
    let outcome = crate::menu::run_script(&mut front, &steps, size, |front, path| {
        let (renderer, gpu) = match &mut gpu {
            Some(g) => g,
            None => gpu.insert((Renderer::new(renderer_options(args))?, GpuUi::default())),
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
    Ok(Some(launch.load(
        vfs,
        rules,
        careers_dir.as_deref(),
        args.seed,
    )?))
}

/// The ambience's wind and precipitation of the simulation's weather at the start.
fn snap_weather_sound(state: &opensh_sim::SimState) -> Option<(f64, i64)> {
    let w = state.weather.as_ref()?;
    Some(sky::sound_weather(&w.view(state.sea.sea_state())))
}

/// Renders the session's current state from `view` through the game's scene
/// ([`Scene3d`], as the window draws a frame) with a fixed clock: one frame at the
/// simulation's time, the models, land sites, weapons and land around the eye loaded
/// completely first, the sea `sea` evaluated at that time. The session's effects, sinking
/// ships, hull marks and gunfire move into the scene.
#[allow(clippy::too_many_arguments)]
fn screenshot(
    args: &Args,
    vfs: &opensh_vfs::Vfs,
    session: &mut Session,
    view: &View,
    sea: sea::SeaGrids,
    weather: &opensh_sim::mission::Weather,
    (event_cam, remote_cam): (crate::event_cam::EventCam, crate::remote_cam::RemoteCam),
    page: Option<&mut FrontEnd>,
) -> Result<RgbaImage> {
    let mut renderer = still_renderer(args, vfs)?;
    let snap = Snapshot::capture(&session.state);
    let mut view = view.clone();
    // The original HUD (unless `--overlay-hud`, or a menu page is the interface): its
    // station sets the camera, its optic opening the field and aim.
    let mut shot = if args.overlay_hud || page.is_some() {
        None
    } else {
        Some(HudShot::new(args, vfs, session, &snap, &mut view)?)
    };
    let mut scene = still_scene(&mut renderer, vfs, args, session, &snap, sea, weather)?;
    scene.event_cam = event_cam;
    scene.remote_cam = remote_cam;
    if shot.is_some() {
        enter_room(&mut scene, &mut renderer, vfs, args, &snap);
    }
    let (w, h) = (args.width.max(1), args.height.max(1));
    let time = snap.tick.seconds();
    let player = snap.player.as_ref().map(|p| p.id);
    // The cameras, as the window's frame places them.
    scene.place_periscope_eye(&mut view, &snap);
    if let Some(boat) = player.and_then(|p| snap.units.get(p.index())) {
        view.set_eyes(scene.world.shape(boat));
    }
    let optic = shot.as_ref().and_then(|s| s.optic(&view));
    view.optic_radius = match &optic {
        Some(a) => crate::game_hud::optic_radius_of(a, h),
        None => crate::periscope::optic_radius(args.width, args.height),
    };
    let mut poses = snapshot_poses(&snap);
    let clock = SceneClock {
        at: time,
        rate: 0.0,
        dt: None,
    };
    scene.advance(vfs, &snap, &mut poses, clock, None);
    scene.lay_guns(&mut view, &snap, &poses, time, None);
    still_remote_shot(&mut scene, &mut view, &snap, &poses);
    view.fit_ship_distance(&snap);
    let mut frame = view.frame(&poses, player);
    if let Some(a) = &optic
        && frame.mode.first_person()
    {
        crate::game_hud::aim_camera(&mut frame.camera, a.rect, w, h);
    }
    load_land(&mut scene, &mut renderer, &frame)?;
    // A map station's opaque chart hides the 3D view (the window's `world_hidden`).
    let world_hidden = shot.as_ref().is_some_and(HudShot::covers_view);
    let hydrophone = crate::hydrophone::HydrophoneStation::default();
    let input = SceneInput {
        snap: &snap,
        poses: &poses,
        frame: &frame,
        view: &view,
        info: &session.info,
        time,
        dt: None,
        hydrophone: &hydrophone,
        world_shown: !world_hidden,
    };
    let built = scene.build(&mut renderer, vfs, &input);
    let barred = snap
        .player
        .as_ref()
        .is_some_and(|p| p.realism.no_event_camera);
    let ghud = shot.as_mut().map(|s| &mut s.ghud);
    let shown = (poses.as_slice(), &frame, time);
    scene.update_event_cam(&mut renderer, ghud, barred, shown, (w, h));
    tracing::info!(
        "event camera: {}, {} torpedo icons",
        if scene.event_cam.is_open() {
            "open"
        } else {
            "closed"
        },
        scene.event_cam.icons()
    );
    set_view_filters(&mut renderer, &view, &snap, args.height, world_hidden);
    let land_instances = match scene.land.as_ref() {
        Some(land) if !scene.interiors.is_shown() => {
            let mut v = Vec::new();
            land.draw(frame.origin, &mut v);
            v.len()
        }
        _ => 0,
    };
    let still = Still::of(&scene.compose(&mut renderer, &input, built));
    log_scene(&scene, &still);
    // The HUD over it, lit for the night the sky has now; or the menu page.
    let mut page_gpu = GpuUi::default();
    match (shot.as_mut(), page) {
        (_, Some(front)) => {
            let list = front.draw(w, h);
            page_gpu.set_over(&mut renderer, &list, &front.ui.textures, w, h, None)?;
        }
        (Some(s), None) => {
            let shown = Shown {
                session,
                snap: &snap,
                view: &view,
            };
            s.present(&mut renderer, args, vfs, shown, scene.night, optic)?;
        }
        (None, None) => text_hud(&mut renderer, args, session, &snap, &view, frame.bearing),
    }
    let sun = scene.sky.sun().sun_elevation_deg();
    render_still(
        &mut renderer,
        args,
        &still,
        land_instances,
        sun,
        shot.as_ref(),
    )
}

/// The renderer of a still with the data's cloud, foam, funnel smoke, splash and
/// propeller wash looks (the window's start does the same).
fn still_renderer(args: &Args, vfs: &opensh_vfs::Vfs) -> Result<Renderer> {
    let mut renderer = Renderer::new(renderer_options(args))?;
    tracing::info!("adapter: {}", renderer.adapter_summary());
    opensh_app::clouds::apply(vfs, &mut renderer)?;
    opensh_app::foam::apply(vfs, &mut renderer)?;
    opensh_app::funnel_smoke::apply(vfs, &mut renderer);
    opensh_app::splash::apply(vfs, &mut renderer);
    opensh_app::prop_wash::apply(vfs, &mut renderer);
    opensh_app::sky_banks::apply(vfs, &mut renderer);
    opensh_app::data_effects::DataEffectSet::load(vfs, &mut opensh_assets::AssetCache::new())
        .apply(&mut renderer);
    Ok(renderer)
}

/// The still's scene: the world with every unit's model, the land sites' and the weapons'
/// loaded at once (the window streams them), the pennants of `--pennants`, the land (loaded
/// around the eye by [`load_land`]), the sky of the simulation's weather, the sea `sea` held
/// fixed, and the session's effects, sinking ships, hull marks and gunfire. The scene's
/// clock starts at the mission's start (the propellers turned and the lens drops run up to
/// the still's time).
fn still_scene(
    renderer: &mut Renderer,
    vfs: &opensh_vfs::Vfs,
    args: &Args,
    session: &mut Session,
    snap: &Snapshot,
    sea: sea::SeaGrids,
    weather: &opensh_sim::mission::Weather,
) -> Result<Scene3d> {
    let mut world = World::new(renderer, session.info.date_yyyymmdd())?;
    world.set_player_fit(crate::world::fitted::PlayerFit::of(vfs, &session.state));
    world.prepare(renderer, vfs, &snap.units);
    // The land sites' models first: their guns are laid with the ships'.
    world.prepare_land_sites(renderer, vfs, &snap.land);
    let combat_view = CombatView::capture(&session.state, &[]);
    let weapons = crate::world::weapon_poses(&snap.depth_charges, &combat_view.stores);
    world.prepare_weapons(renderer, vfs, &weapons);
    let pennants = flown_pennants(&mut world, renderer, vfs, args.pennants.as_deref())?;
    let land = match LandData::open(vfs).filter(|_| !args.no_land) {
        Some(data) => Some(Land::new(renderer, vfs, data, &session.info)?),
        None => None,
    };
    let sea_type = sky::sea_type(vfs, &session.info);
    // The simulation's weather now, else the mission's start.
    let sky_weather = match &snap.weather {
        Some(w) => sky::view_weather(w, sky::player_xz(snap)),
        None => mission_weather(weather, &session.info, sea_type),
    };
    let mut sky = MissionSky::new(session.info, sky_weather).with_water(vfs, sea_type);
    if let Some(w) = &snap.weather {
        sky.follow(w, sky::player_xz(snap));
    }
    let w = sky.weather();
    tracing::info!(
        "weather: cloud cover {:.2} ({:?}), visibility {:.0} m (effective {:.0} m), {:?} {:.1}",
        w.cloud_cover,
        w.cloud_kind,
        w.visibility_m,
        w.effective_visibility_m(),
        w.precipitation,
        w.precipitation_intensity
    );
    let sea_state = sea.sea;
    let mut scene = Scene3d::new(SceneStart {
        world,
        land,
        sky,
        effects: std::mem::take(&mut session.effects),
        sea: sea::SeaWorker::fixed(sea),
        sea_state,
        markers: args.markers,
    });
    scene.ships = std::mem::take(&mut session.ships);
    scene.marks = std::mem::take(&mut session.marks);
    scene.combat = std::mem::take(&mut session.combat);
    scene.combat_view = std::sync::Arc::new(combat_view);
    scene.pennants_up = !pennants.is_empty();
    scene.pennants = pennants;
    scene.event_cam_option =
        crate::config::load(args.config.as_deref(), &crate::menu::realism_model(vfs))
            .video
            .event_camera;
    scene.propeller_time = Some(0.0);
    scene.lens.clock = snap.tick.seconds();
    scene.flash_age = args.flash_age;
    scene.log_parts = true;
    Ok(scene)
}

/// The boat's room of the `--station` (command room, radio room), entered as the window's
/// station change does; its crew placed two seconds before the still (the frame runs them
/// up to its time).
fn enter_room(
    scene: &mut Scene3d,
    renderer: &mut Renderer,
    vfs: &opensh_vfs::Vfs,
    args: &Args,
    snap: &Snapshot,
) {
    let Some(place) = args
        .station
        .as_deref()
        .and_then(crate::interior::place_of_station)
    else {
        return;
    };
    let Some(boat) = snap
        .player
        .as_ref()
        .and_then(|p| snap.units.get(p.id.index()).filter(|u| u.id == p.id))
    else {
        return;
    };
    match scene.interiors.enter(renderer, vfs, &boat.class, place) {
        Ok(()) => {
            let calm = opensh_assets::crew::CrewCues::default();
            let hull = crate::interior::hull_of(Some(boat));
            scene
                .interiors
                .record(&calm, hull, snap.tick.seconds() - 2.0);
        }
        Err(e) => tracing::warn!("interior: {e:#}"),
    }
}

/// The remote camera's shot (`--view remote`) on the weapon it rode through the run, else
/// the newest in flight; none when external views are barred or nothing flies (the orbit).
fn still_remote_shot(scene: &mut Scene3d, view: &mut View, snap: &Snapshot, poses: &[UnitPose]) {
    view.remote_shot = None;
    let barred = snap
        .player
        .as_ref()
        .is_some_and(|p| p.realism.no_external_view);
    if view.mode == crate::view::ViewMode::Remote && !barred {
        let player = snap.player.as_ref().map(|p| p.id);
        view.remote_shot = scene.remote_shot(player, poses, snap.tick.seconds());
    }
}

/// The land around the frame's eye, loaded completely for the still (terrain tiles and
/// harbours; the window streams them).
fn load_land(
    scene: &mut Scene3d,
    renderer: &mut Renderer,
    frame: &crate::view::ViewFrame,
) -> Result<()> {
    if let Some(land) = scene.land.as_mut() {
        let start = Instant::now();
        land.load(renderer, frame, LAND_TIMEOUT)?;
        tracing::info!("{} (loaded in {:.2?})", land.summary(), start.elapsed());
    }
    Ok(())
}

/// The text HUD over the still (`--overlay-hud`), with the crew screen of `--crew`.
fn text_hud(
    renderer: &mut Renderer,
    args: &Args,
    session: &Session,
    snap: &Snapshot,
    view: &View,
    view_bearing: f64,
) {
    let hud = HudInput {
        snapshot: Some(snap),
        info: &session.info,
        compression: 1,
        effective: 1.0,
        paused: false,
        fire: &session.fire,
        view,
        view_bearing,
        log: &session.log,
    };
    let crew = CrewScreen {
        open: args.crew,
        selected: None,
    };
    let list = hud::draw_with(
        &hud,
        Some(&session.attack),
        Some(&crew),
        args.show_controls,
        args.width,
        args.height,
    );
    renderer.set_overlay(Some(&list.image));
}

/// The frame [`Scene3d::compose`] picked, owned (the HUD is drawn after it, lit by the
/// night the scene found).
struct Still {
    camera: opensh_render::Camera,
    lighting: opensh_render::Lighting,
    instances: Vec<opensh_render::DrawInstance>,
}

impl Still {
    fn of(desc: &FrameDesc<'_>) -> Self {
        Self {
            camera: desc.camera,
            lighting: desc.lighting,
            instances: desc.instances.to_vec(),
        }
    }

    /// The frame with its first `n` instances only.
    fn desc(&self, n: usize) -> FrameDesc<'_> {
        FrameDesc {
            camera: self.camera,
            lighting: self.lighting,
            instances: &self.instances[..n.min(self.instances.len())],
            delta_time: None,
        }
    }
}

/// What the still's scene holds (a log line per part).
fn log_scene(scene: &Scene3d, still: &Still) {
    tracing::info!(
        "scene: {} instances drawn{}, {} weapon models",
        still.instances.len(),
        if scene.interiors.is_shown() {
            " (the room)"
        } else {
            ""
        },
        scene.world.weapon_model_count(),
    );
}

/// Renders the still (`--time-frames`: the mean frame time with and without the land, its
/// last `land_instances`; `--perf-overlay`: the overlay over it after 30 timed frames).
fn render_still(
    renderer: &mut Renderer,
    args: &Args,
    still: &Still,
    land_instances: usize,
    sun_elevation_deg: f64,
    shot: Option<&HudShot>,
) -> Result<RgbaImage> {
    let all = still.instances.len();
    let desc = still.desc(all);
    let image = renderer.render_image(&desc, args.width, args.height)?;
    if let Ok(Some(e)) = renderer.read_exposure() {
        tracing::info!(
            "exposure {:+.2} EV (metered log2 luminance {:.2}), sun elevation {sun_elevation_deg:.1} deg",
            e.exposure_ev,
            e.metered_log2,
        );
    }
    if let Some(n) = args.time_frames.filter(|&n| n > 0) {
        let stats = renderer.last_frame_stats();
        let with = time_frames(renderer, &desc, n, args)?;
        renderer.set_terrain(None);
        let without = time_frames(renderer, &still.desc(all - land_instances), n, args)?;
        println!(
            "frame time {}x{} over {n} frames (incl. readback): {with:.2} ms with the land ({} terrain tiles, {} terrain triangles, {} instances, {} draw calls), {without:.2} ms without",
            args.width,
            args.height,
            stats.terrain_tiles,
            stats.terrain_triangles,
            stats.instances,
            stats.draw_calls
        );
    }
    if !args.perf_overlay {
        return Ok(image);
    }
    let context = crate::perf::Context {
        compression: args.compression,
        effective: f64::from(args.compression),
        hud_texture_bytes: shot.map(|s| s.ghud.texture_bytes()),
        ..Default::default()
    };
    crate::perf::headless_still(renderer, &desc, (args.width, args.height), context, 30)
}

/// The original HUD of a headless still.
struct HudShot {
    ghud: GameHud,
    station: Station,
    orders: Option<OrdersModel>,
    list: opensh_ui::draw::DrawList,
    /// The attack map's scale bar (`MapState::attack_scale_bar`), once a map is drawn.
    attack_scale: Option<(f64, f64)>,
    /// The TDC's target on the attack map (`MapState::attack_target_on_screen`), once
    /// the chart is drawn.
    attack_target: Option<(f64, f64, f64)>,
}

impl HudShot {
    /// Loads the HUD, picks the station (`--station`, else the one of `--view`) and sets
    /// the camera for it; draws the HUD once for its optic opening.
    fn new(
        args: &Args,
        vfs: &opensh_vfs::Vfs,
        session: &Session,
        snap: &Snapshot,
        view: &mut View,
    ) -> Result<HudShot> {
        let station = match &args.station {
            Some(name) => crate::game_hud::parse_station(name)
                .with_context(|| format!("unknown station `{name}`"))?,
            None => crate::game_hud::station_of_view(view, Station::FreeCamera),
        };
        if let Some((mode, zoomed)) = crate::game_hud::station_view(station) {
            let zoomed = zoomed || (args.zoom && mode != crate::view::ViewMode::Bridge);
            set_camera(view, mode, zoomed, snap);
            // At a gun `--zoom` takes its next zoom step (the deck gun's sight).
            if mode.gun() {
                view.zoomed = false;
                view.gun_zoom = usize::from(args.zoom);
            }
        }
        let lang = crate::config::text_language(args.config.as_deref(), vfs);
        let start = Instant::now();
        let ghud = GameHud::load(vfs.roots(), &lang)?;
        tracing::info!("HUD loaded in {:.2?}", start.elapsed());
        let orders = args
            .mission
            .as_deref()
            .and_then(|m| crate::game_hud::orders_for(vfs, &lang, m));
        let mut shot = HudShot {
            ghud,
            station,
            orders,
            list: Default::default(),
            attack_scale: None,
            attack_target: None,
        };
        shot.draw(args, session, snap, view, false);
        // The station was taken at the start of the run: its title has been up as long
        // (`opensh_ui::hud::TITLE_SECONDS`).
        shot.ghud.tick(snap.tick.seconds() as f32);
        if let Some(spec) = args.spotting.as_deref() {
            let (kind, extra) = spec.split_once(':').unwrap_or((spec, ""));
            let kind = crate::spotting::parse_kind(kind)
                .with_context(|| format!("unknown contact kind `{kind}`"))?;
            shot.ghud.hud.show_spotting(&shot.ghud.ui, kind);
            shot.draw(args, session, snap, view, false);
            let line = match extra {
                "hover" => Some("Engage"),
                "ticked" => Some("Always"),
                _ => None,
            };
            let rect = line.and_then(|n| {
                let id = shot.ghud.hud.item_named(&shot.ghud.ui, n)?;
                shot.ghud.hud.item_rect(&shot.ghud.ui, id)
            });
            if let Some(r) = rect {
                use opensh_ui::screens::Input;
                let (x, y) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
                let hud = &mut shot.ghud.hud;
                hud.handle(&shot.ghud.ui, &Input::PointerMoved { x, y });
                if extra == "ticked" {
                    hud.handle(&shot.ghud.ui, &Input::PointerDown { x, y });
                    hud.handle(&shot.ghud.ui, &Input::PointerUp { x, y });
                    // Pointer off the box again: the layout's highlighted-and-ticked
                    // picture is the empty box (`Mat 7`).
                    let (x, y) = (r.x + r.w * 2.0, r.y - r.h * 4.0);
                    hud.handle(&shot.ghud.ui, &Input::PointerMoved { x, y });
                }
            }
        }
        Ok(shot)
    }

    fn draw(&mut self, args: &Args, session: &Session, snap: &Snapshot, view: &View, night: bool) {
        let guns = snap.player.as_ref().map_or_else(Vec::new, |p| {
            opensh_sim::guns::station_views(&session.state, p.id)
        });
        let log_lines = self.ghud.log_lines.of(&session.log, &session.info).clone();
        let model = crate::game_hud::model(&HudContext {
            snapshot: snap,
            info: &session.info,
            station: self.station,
            compression: args.compression.max(1),
            effective: f64::from(args.compression.max(1)),
            paused: false,
            view,
            fire: &session.fire,
            attack: &session.attack,
            log: &session.log,
            log_lines: &log_lines,
            night,
            chronometer: 0.0,
            orders: self.orders.as_ref(),
            book: &self.ghud.book,
            captains_log: &opensh_ui::hud::SharedList::default(),
            radio: &opensh_ui::hud::SharedList::default(),
            guns: &guns,
            attack_scale: self.attack_scale,
            attack_target: self.attack_target,
        });
        let time = snap.tick.seconds();
        let eyepiece = crate::eyepiece::EyepieceInput::of(self.station, snap.player.as_ref(), time);
        self.ghud.eyepiece.observe(eyepiece);
        self.list = self
            .ghud
            .frame(model, args.width.max(1), args.height.max(1));
    }

    /// Whether the station's page hides the 3D view: a map's opaque chart over the whole
    /// screen (the window's `MapState::covers_view`).
    fn covers_view(&self) -> bool {
        matches!(self.station, Station::NavigationMap | Station::AttackMap)
    }

    /// The optic opening, if the station looks through one.
    fn optic(&self, view: &View) -> Option<opensh_ui::hud::ViewArea> {
        let optic = matches!(
            self.station,
            Station::AttackPeriscope | Station::ObsPeriscope | Station::Uzo | Station::Binoculars
        );
        (optic && view.optic().is_some())
            .then(|| self.ghud.view_area())
            .flatten()
    }

    /// Draws the HUD again (night lighting known now) and sets it with the map or crew
    /// screen under it.
    fn present(
        &mut self,
        renderer: &mut Renderer,
        args: &Args,
        vfs: &opensh_vfs::Vfs,
        shown: Shown,
        night: bool,
        optic: Option<opensh_ui::hud::ViewArea>,
    ) -> Result<()> {
        let Shown {
            session,
            snap,
            view,
        } = shown;
        let (w, h) = (args.width.max(1), args.height.max(1));
        let screen = match self.station {
            Station::NavigationMap => Some(MapScreen::Navigation),
            Station::AttackMap => Some(MapScreen::Attack),
            _ => None,
        };
        let mut map = screen.map(|_| {
            let mut m = MapState::new(&session.info, Some(vfs), session.log.messages().clone());
            m.seed_course(&session.state.player_course);
            m
        });
        self.attack_scale = map.as_ref().map(MapState::attack_scale_bar);
        self.draw(args, session, snap, view, night);
        let under = if let (Some(screen), Some(map)) = (screen, map.as_mut()) {
            map.open(screen);
            map.set_page(self.ghud.map_view().as_ref());
            map.set_attack_plot(
                session
                    .state
                    .player()
                    .and_then(|p| opensh_sim::tdc::plot::attack_plot(&session.state, p)),
            );
            let _ = map.update(snap);
            let img = map
                .draw(snap, &session.info, w, h, None)
                .map(|(img, _)| img);
            // The page's target symbol needs the drawn chart: the HUD again with it.
            self.attack_target = map.attack_target_on_screen();
            if self.attack_target.is_some() {
                self.draw(args, session, snap, view, night);
            }
            img
        } else if self.station == Station::Crew
            && let Some(p) = snap.player.as_ref()
            && p.crew.is_none()
        {
            let integrity = snap.units.get(p.id.index()).map_or(1.0, |u| u.integrity);
            let screen = CrewScreen {
                open: true,
                selected: None,
            };
            let messages = session.log.messages();
            Some(crate::game_hud::crew_image(p, integrity, &screen, messages, w, h).0)
        } else {
            None
        };
        self.ghud.set_under(renderer, under.as_ref());
        if args.show_controls {
            let mut c = opensh_render::overlay::OverlayCanvas::new(w, h);
            hud::draw_help(
                &mut c,
                session.log.messages(),
                2,
                (f64::from(h) * 0.83) as i32,
            );
            renderer.set_overlay(Some(c.image()));
        }
        let layer = match optic {
            _ if under.is_some() => Under::Image,
            Some(a) => Under::Optic(a),
            None => Under::Scene,
        };
        self.ghud.present(renderer, &self.list, layer, w, h)
    }
}

/// What a still shows: the session, its snapshot and the view.
#[derive(Clone, Copy)]
struct Shown<'a> {
    session: &'a Session,
    snap: &'a Snapshot,
    view: &'a View,
}

/// Mean time (ms) of `n` headless frames of `desc`.
fn time_frames(renderer: &mut Renderer, desc: &FrameDesc<'_>, n: u32, args: &Args) -> Result<f64> {
    let start = Instant::now();
    for _ in 0..n {
        renderer.render_image(desc, args.width, args.height)?;
    }
    Ok(start.elapsed().as_secs_f64() * 1e3 / f64::from(n))
}

/// Where the next in-game screenshot goes: `$OPENSH_BUILD/screenshots/`, else
/// `tools/local/screenshots/`, named by the time.
pub fn screenshot_path() -> PathBuf {
    let dir = std::env::var_os("OPENSH_BUILD")
        .filter(|v| !v.is_empty())
        .map_or_else(
            || PathBuf::from("tools/local/screenshots"),
            |b| PathBuf::from(b).join("screenshots"),
        );
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    dir.join(format!("screenshot-{secs}.png"))
}

pub use opensh_app::image_io::save_image;

/// The pennants `--pennants` asks for (`kind:tonnage` or `plane`, comma-separated),
/// loaded.
fn flown_pennants(
    world: &mut World,
    renderer: &mut Renderer,
    vfs: &opensh_vfs::Vfs,
    spec: Option<&str>,
) -> Result<Vec<String>> {
    use opensh_assets::pennants::PennantKind;
    let mut names = Vec::new();
    for item in spec.unwrap_or_default().split(',').map(str::trim) {
        if item.is_empty() {
            continue;
        }
        let (kind, tons) = item.split_once(':').unwrap_or((item, "0"));
        let kind = match kind {
            "cargo" => PennantKind::Cargo,
            "tanker" => PennantKind::Tanker,
            "troop" => PennantKind::Troop,
            "war" => PennantKind::War,
            "plane" => PennantKind::Plane,
            other => anyhow::bail!("--pennants: unknown kind `{other}`"),
        };
        let tons: f64 = tons
            .parse()
            .with_context(|| format!("--pennants: bad tonnage `{tons}`"))?;
        match world.pennant_for(vfs, kind, tons) {
            Some(n) => names.push(n),
            None => tracing::warn!("--pennants: the data has no pennant for {item}"),
        }
    }
    world.prepare_pennants(renderer, vfs, &names);
    Ok(names)
}
