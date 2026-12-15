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
use crate::combat::{CombatInput, CombatView};
use crate::crew_ui::CrewScreen;
use crate::effects::EffectsInput;
use crate::game_hud::{GameHud, HudContext, Under};
use crate::hud::{self, HudInput};
use crate::land::{Land, LandData};
use crate::map::{MapScreen, MapState};
use crate::menu::FrontEnd;
use crate::recognition_ui::RecognitionBook;
use crate::script;
use crate::sea::{self, SeaUpload};
use crate::session::{Loaded, Session, load_from_args};
use crate::sinking::ShipsInput;
use crate::sky::{self, MissionSky, mission_weather};
use crate::view::View;
use crate::world::{DrawOptions, PropellerPhases, World};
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
    let loaded = match &args.menu_script {
        Some(script) => match menu_launch(args, &vfs, &profile, script)? {
            Some(loaded) => loaded,
            None => return Ok(()),
        },
        None => crate::memory::with_tag(crate::memory::Tag::SIM, || load_from_args(&vfs, args))?,
    };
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
        let sea_type = sky::sea_type(&vfs, &info);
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
        crate::memory::with_tag(crate::memory::Tag::TERRAIN, || LandData::open(&vfs))
    };
    crate::seabed::install(&mut scenario.state, floor.as_ref());
    // The data set's tuning (data first, then the profile; ADR 0019).
    let limits = crate::profile::CompressionLimits::load(&vfs, &profile.settings);
    scenario.state.set_tuning(crate::profile::load_tuning(
        &vfs,
        &profile.settings,
        &limits,
    ));
    let mut session = Session::new(scenario)?;
    session
        .effects
        .set_hull_strips(crate::effects::hull_strips(&vfs, &session.state));
    // Dated torpedo failures follow the mission's (or the patrol's) date.
    session.state.weapons.config.date = Some(session.info.date_yyyymmdd());
    session.patrol = loaded.patrol;
    {
        let _tag = crate::memory::scope(crate::memory::Tag::HUD);
        let lang = crate::config::text_language(args.config.as_deref(), &vfs);
        session.log = EventLog::new(Messages::load(&vfs, &lang));
        session.log.set_visibility(visibility);
        session.attack.book = RecognitionBook::load(&vfs, &lang);
        session.attack.messages = session.log.messages().clone();
    }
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
    let mut view = start_view(args)?;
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
    // The remote camera (`--view remote`) rides the newest of the player's weapons through
    // the run, so a hit is still shown when the run ends on it.
    let mut remote_cam = crate::remote_cam::RemoteCam::default();
    let mut ride = |snap: &Snapshot, events: &[SimEvent]| {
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
        None => session.run(&script, ticks, |snap| view_bearing(&view, snap)),
    }
    if let Some(sound) = sound {
        sound.finish()?;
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
        session.attack.book.prepare(&vfs);
        // Wake strips of classes whose first unit spawned during the run.
        session.effects.stream_hull_strips(&vfs, &snap.units);
        // The sea the simulation has now (it follows the changing weather).
        let sea = sea::evaluate(
            session
                .state
                .sea
                .sea_state()
                .unwrap_or_else(|| sea::sea_state(&weather)),
            session.state.seed,
            session.state.tick.seconds(),
        )?
        .with_scale(std::sync::Arc::new(
            opensh_sim::weather::local_sea::sea_scale_grid(&session.state),
        ));
        tracing::info!("sea: {} m/s, grids in {:.1?}", sea.sea.wind.speed, sea.cost);
        let cams = (&event_cam, &remote_cam);
        let image = screenshot(args, &vfs, &session, &view, &sea, &weather, cams)?;
        save_image(out, &image)?;
        println!("wrote {}", out.display());
    }
    if let Some(out) = &args.debrief {
        debrief_page(args, &vfs, &session.state, out)?;
    }
    Ok(())
}

/// Ends the mission of `state` (the player leaving it, unless it already ended), prints its
/// debriefing and renders the debriefing page (`Page final`) to `out` at the
/// `--width`×`--height` screen.
pub fn debrief_page(
    args: &Args,
    vfs: &opensh_vfs::Vfs,
    state: &opensh_sim::SimState,
    out: &Path,
) -> Result<()> {
    use opensh_sim::mission::debrief::Debriefing;
    use opensh_sim::mission::script::EndReason;
    let mut d = Debriefing::of(state, None)
        .context("--debrief: the mission has no script (single missions and academy courses)")?;
    d.end = d.end.or(Some(EndReason::Quit));
    print!("{}", d.to_text());
    let realism = crate::menu::realism_model(vfs);
    let settings = crate::config::load(args.config.as_deref(), &realism);
    let mut front = FrontEnd::open(vfs.roots(), settings, realism, false)?;
    front.debrief(crate::menu::debrief_model(&d));
    let size = (args.width, args.height);
    let list = front.draw(size.0, size.1);
    let mut renderer = Renderer::new(renderer_options(args))?;
    let mut gpu = GpuUi::default();
    let image = opensh_ui::gpu::render_image(
        &mut renderer,
        &mut gpu,
        &list,
        &front.ui.textures,
        size,
        [0, 0, 0],
    )?;
    save_image(out, &image)?;
    println!("wrote {}", out.display());
    Ok(())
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
    script: &str,
) -> Result<Option<Loaded>> {
    let steps = crate::menu::parse_script(script)?;
    let realism = crate::menu::realism_model(vfs);
    let settings = crate::config::load(args.config.as_deref(), &realism);
    let mut front = FrontEnd::open(vfs.roots(), settings, realism, false)?;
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
    Ok(Some(launch.load(vfs, args.seed)?))
}

/// The ambience's wind and precipitation of the simulation's weather at the start.
fn snap_weather_sound(state: &opensh_sim::SimState) -> Option<(f64, i64)> {
    let w = state.weather.as_ref()?;
    Some(sky::sound_weather(&w.view(state.sea.sea_state())))
}

/// Renders the session's current state from `view`.
fn screenshot(
    args: &Args,
    vfs: &opensh_vfs::Vfs,
    session: &Session,
    view: &View,
    sea: &sea::SeaGrids,
    weather: &opensh_sim::mission::Weather,
    (event_cam, remote_cam): (&crate::event_cam::EventCam, &crate::remote_cam::RemoteCam),
) -> Result<RgbaImage> {
    let mut renderer = Renderer::new(renderer_options(args))?;
    tracing::info!("adapter: {}", renderer.adapter_summary());
    opensh_app::clouds::apply(vfs, &mut renderer)?;
    opensh_app::foam::apply(vfs, &mut renderer)?;
    opensh_app::funnel_smoke::apply(vfs, &mut renderer);
    opensh_app::splash::apply(vfs, &mut renderer);
    opensh_app::prop_wash::apply(vfs, &mut renderer);
    let snap = Snapshot::capture(&session.state);
    let mut world = World::new(&mut renderer, session.info.date_yyyymmdd())?;
    world.set_player_fit(crate::world::fitted::PlayerFit::of(vfs, &session.state));
    world.prepare(&mut renderer, vfs, &snap.units);
    let mut view = *view;
    // The original HUD (unless `--overlay-hud`): its station sets the camera, its optic
    // opening the field and aim.
    let mut shot = if args.overlay_hud {
        None
    } else {
        Some(HudShot::new(args, vfs, session, &snap, &mut view)?)
    };
    if let Some(p) = &snap.player {
        view.stabilize = !p.realism.no_stabilize_view;
        view.periscope_height = crate::session::periscope_camera_height(p, view.mode);
        // The optic looks from its scope's drawn head (`World::mast_head`).
        let scope = crate::session::periscope_scope(view.mode);
        view.periscope_eye = snap
            .units
            .get(p.id.index())
            .and_then(|u| world.mast_head(u, scope))
            .map(|h| h.as_dvec3());
    }
    if let Some(boat) = snap
        .player
        .as_ref()
        .and_then(|p| snap.units.get(p.id.index()))
    {
        view.set_eyes(world.shape(boat));
    }
    let (w, h) = (args.width.max(1), args.height.max(1));
    let optic = shot.as_ref().and_then(|s| s.optic(&view));
    if let Some(a) = &optic {
        view.optic_radius = crate::game_hud::optic_radius_of(a, h);
    }
    let mut poses = snapshot_poses(&snap);
    // Torpedoes leaving their tubes are drawn coming out of the mouth (`launch`).
    let (launches, at) = (session.effects.launches(), snap.tick.seconds());
    crate::launch::adjust_poses(launches, at, &snap.units, &mut poses, &world);
    // The guns laid at once (a still): the one looked from on the view, the others on
    // their targets; the gun cameras ride with them.
    let combat_view = CombatView::capture(&session.state, &[]);
    // The land sites' models first: their guns are laid with the ships'.
    world.prepare_land_sites(&mut renderer, vfs, &snap.land);
    let mut gun_aims = crate::world::guns::GunAims::default();
    gun_aims.update(
        &world,
        &crate::world::guns::AimInput {
            units: &snap.units,
            poses: &poses,
            targets: &combat_view.mount_targets,
            player: crate::world::guns::PlayerAim::of(&view, snap.player.as_ref().map(|p| p.id)),
            sim_seconds: None,
            wall_seconds: None,
            sites: &snap.land,
            site_mounts: &combat_view.site_mounts,
        },
    );
    if let Some(boat) = snap
        .player
        .as_ref()
        .and_then(|p| snap.units.get(p.id.index()))
    {
        view.stations = world.posed_station_eyes(boat, &gun_aims);
    }
    // The remote camera's shot (`--view remote`): on the weapon it rode through the run,
    // else the newest in flight; none barred or with nothing in flight (the orbit).
    view.remote_shot = None;
    if view.mode == crate::view::ViewMode::Remote
        && !snap
            .player
            .as_ref()
            .is_some_and(|p| p.realism.no_external_view)
    {
        let player = snap.player.as_ref().map(|p| p.id);
        let height = |x: f64, z: f64| sea.height(glam::DVec2::new(x, z));
        view.remote_shot =
            remote_cam
                .clone()
                .shot(snap.tick.seconds(), &poses, &combat_view, player, &height);
    }
    view.fit_ship_distance(&snap);
    let view = &view;
    let mut frame = view.frame(&poses, snap.player.as_ref().map(|p| p.id));
    if let Some(a) = &optic
        && frame.mode.first_person()
    {
        crate::game_hud::aim_camera(&mut frame.camera, a.rect, w, h);
    }
    let mut propellers = PropellerPhases::default();
    propellers.advance(&snap.units, snap.tick.seconds());
    let wind2 = sea.sea.wind.direction * sea.sea.wind.speed;
    let wind = glam::Vec3::new(wind2.x as f32, 0.0, wind2.y as f32);
    let sink_model = |u: &opensh_sim::snapshot::UnitView| world.sink_model(u);
    let ships = session.ships.build(&ShipsInput {
        time: snap.tick.seconds(),
        units: &snap.units,
        poses: &poses,
        origin: frame.origin,
        wind,
        model: &sink_model,
    });
    let debris = ships.debris(world.debris_kinds());
    tracing::info!(
        "ships: {} damaged or sinking ({} broken), {} debris pieces",
        ships.ships.len(),
        ships.ships.iter().filter(|s| s.broken()).count(),
        debris.len()
    );
    ships.with_frame(|f| renderer.set_ships(Some(f)));
    // The hulls' damage marks (a copy: the session stays as it is).
    let mut marks = session.marks.clone();
    marks.prepare(&mut renderer, vfs, &snap.units);
    let shape = |u: &opensh_sim::snapshot::UnitView| world.sink_model(u).map(|m| m.0);
    let marked = marks.build(&crate::hull_marks::MarksInput {
        units: &snap.units,
        poses: &poses,
        origin: frame.origin,
        ships: Some(&ships),
        shape: &shape,
    });
    tracing::info!(
        "hull marks: {} parts, {} marks",
        marked.sets.len(),
        marked.sets.iter().map(|s| s.marks.len()).sum::<usize>()
    );
    for s in &marked.sets {
        tracing::debug!("hull mark part: {:?}", s.marks);
    }
    marked.apply(&mut renderer);
    let screws = world.screws(&snap.units, &poses, frame.origin, &propellers, Some(&ships));
    tracing::info!("screws: {} with wash", screws.len());
    renderer.set_screws((!screws.is_empty()).then_some(&opensh_render::ScrewsFrame {
        time: snap.tick.seconds(),
        screws: &screws,
    }));
    let launches = crate::launch::visuals(launches, at, &snap.units, &poses, frame.origin, &world);
    tracing::info!("launches: {} under way", launches.len());
    renderer.set_launches(Some(&opensh_render::LaunchFrame {
        launches: &launches,
    }));
    // Charges and stores with their models (bombs without one stay combat streaks).
    let weapons = crate::world::weapon_poses(&snap.depth_charges, &combat_view.stores);
    world.prepare_weapons(&mut renderer, vfs, &weapons);
    tracing::info!(
        "weapons: {} outside the unit table, {} weapon models",
        weapons.len(),
        world.weapon_model_count()
    );
    for w in &weapons {
        tracing::debug!("weapon {} ({:?}) at {:.1}", w.name, w.kind, w.position);
    }
    let props = world.prop_discs(&snap.units, &poses, frame.origin);
    // The flashes at the muzzles of the posed guns (a copy: the session stays as it is).
    let mut tracker = session.combat.clone();
    tracker.place_flashes(crate::world::guns::flash_muzzles(
        &world,
        crate::world::guns::MuzzleInput {
            units: &snap.units,
            poses: &poses,
            targets: &combat_view.mount_targets,
            sites: &snap.land,
            site_mounts: &combat_view.site_mounts,
        },
        &gun_aims,
    ));
    let combat = tracker.build(&CombatInput {
        time: snap.tick.seconds(),
        units: &snap.units,
        poses: &poses,
        origin: frame.origin,
        sea: Some(sea),
        wind: wind2,
        view: &combat_view,
        props: &props,
        charges: &snap.depth_charges,
        modelled: &|name| world.weapon_modelled(name),
    });
    tracing::info!(
        "combat: {} flashes, {} shells, {} bursts, {} stores, {} propellers, {} trails, {} crashes, {} searchlights",
        combat.flashes.len(),
        combat.shells.len(),
        combat.bursts.len(),
        combat.stores.len(),
        combat.props.len(),
        combat.trails.len(),
        combat.crashes.len(),
        combat.beams.len()
    );
    combat.with_frame(|f| renderer.set_combat(Some(f)));
    let pennants = flown_pennants(&mut world, &mut renderer, vfs, args.pennants.as_deref())?;
    let pennant_pose = snap
        .player
        .as_ref()
        .filter(|_| !pennants.is_empty())
        .map(|p| crate::world::pennants::PennantsPose {
            unit: p.id,
            names: &pennants,
        });
    let fitting_pose = crate::world::fittings::FittingsPose::of(&snap).map(|mut f| {
        f.pennants = (!pennants.is_empty(), f64::INFINITY);
        f
    });
    let scope_turns = snap
        .player
        .as_ref()
        .map(|p| crate::world::masts::ScopeTurns::of(view, p.id));
    let mut instances = Vec::new();
    world.draw_list(
        &snap.units,
        &poses,
        &frame,
        Some(sea),
        &DrawOptions {
            markers: args.markers,
            propellers: &propellers,
            weapons: &weapons,
            ships: Some(&ships),
            debris: &debris,
            guns: Some(&gun_aims),
            fittings: fitting_pose,
            pennants: pennant_pose,
            scope_turns,
        },
        &mut instances,
    );
    // The flags, pennants and figures that wave (`world::morphs`).
    let morphed = world.pose_morphs(
        &mut renderer,
        &snap.units,
        &poses,
        &frame,
        crate::world::morphs::MorphDrive {
            fittings: fitting_pose.as_ref(),
            aims: Some(&gun_aims),
            now: snap.tick.seconds(),
        },
    );
    tracing::info!("morphs: {morphed} meshes blended");
    // Mines, nets and survivors (`hazards`).
    world.prepare_hazards(&mut renderer, vfs, &snap.hazards);
    world.draw_hazards(&snap.hazards, &frame, Some(sea), &mut instances);
    // The land defences (`land::SiteModels`).
    world.prepare_land_sites(&mut renderer, vfs, &snap.land);
    world.draw_land_sites(&snap.land, &frame, Some(&gun_aims), &mut instances);
    // The player's bridge watch and gun crews (`world::crew`).
    let mut crews = crate::world::crew::Crews::default();
    crews.draw_player(
        &mut renderer,
        vfs,
        &world,
        &snap,
        &poses,
        &gun_aims,
        &frame,
        snap.tick.seconds(),
        &mut instances,
    );
    let unit_instances = instances.len();
    // The land: terrain and harbours around the eye, loaded completely for the still.
    let land = match LandData::open(vfs).filter(|_| !args.no_land) {
        Some(data) => {
            let start = Instant::now();
            let mut land = Land::new(&mut renderer, vfs, data, &session.info)?;
            land.load(&mut renderer, &frame, LAND_TIMEOUT)?;
            land.draw(frame.origin, &mut instances);
            tracing::info!("{} (loaded in {:.2?})", land.summary(), start.elapsed());
            Some(land)
        }
        None => None,
    };
    let shape = |u: &opensh_sim::snapshot::UnitView| world.shape(u);
    let effects = session.effects.build(&EffectsInput {
        time: snap.tick.seconds(),
        units: &snap.units,
        poses: &poses,
        origin: frame.origin,
        sea: Some(sea),
        wind: wind2,
        periscope: snap.player.as_ref().map(|p| (p.id, view.periscope_height)),
        shape: &shape,
    });
    tracing::info!(
        "effects: {} wakes, {} bursts, {} smoke sources",
        effects.wakes.len(),
        effects.points.len(),
        effects.smoke.len()
    );
    effects.with_frame(|f| renderer.set_effects(Some(f)));
    renderer.set_hull_water(Some(&opensh_render::HullWaterFrame {
        hulls: &effects.hulls,
    }));
    let upload = SeaUpload::default().apply(&mut renderer, sea, frame.origin)?;
    tracing::info!("set_ocean {upload:.2?}");
    let sea_type = sky::sea_type(vfs, &session.info);
    // The simulation's weather now, else the mission's start.
    let sky_weather = match &snap.weather {
        Some(w) => sky::view_weather(w),
        None => mission_weather(weather, &session.info, sea_type),
    };
    let mut sky = MissionSky::new(session.info, sky_weather).with_water(vfs, sea_type);
    if let Some(w) = &snap.weather {
        sky.follow(w);
    }
    let mut lighting = sky.apply(&mut renderer, snap.tick.seconds(), frame.origin);
    {
        // The lightning around the boat and the lens's drops (`MissionSky::apply_storm`);
        // `--flash-age` shows the schedule's next flash.
        let now = snap.tick.seconds();
        let eye = frame.camera.position;
        let eye_world = frame.origin + eye.as_dvec3();
        let boat = snap
            .player
            .as_ref()
            .and_then(|p| poses.iter().find(|u| u.id == p.id))
            .map_or(eye_world, |p| p.position);
        let anchor = (glam::DVec3::new(boat.x, 0.0, boat.z) - frame.origin).as_vec3();
        let at = match args.flash_age {
            Some(age) => sky
                .next_flash(now, anchor, eye, frame.camera.forward())
                .map_or(now, |t| t + f64::from(age.max(0.0))),
            None => now,
        };
        let wet = if crate::sky::wet_lens_view(frame.mode)
            && eye_world.y >= sea.height(glam::DVec2::new(eye_world.x, eye_world.z))
        {
            sky.lens_wetness()
        } else {
            0.0
        };
        sky.apply_storm(&mut renderer, at, anchor, eye, wet, now);
    }
    crate::combat::light_by_flares(&mut lighting, &combat_view, frame.origin);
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
    let hud = HudInput {
        snapshot: Some(&snap),
        info: &session.info,
        compression: 1,
        effective: 1.0,
        paused: false,
        fire: &session.fire,
        view,
        view_bearing: frame.bearing,
        log: &session.log,
    };
    let crew = CrewScreen {
        open: args.crew,
        selected: None,
    };
    // The event camera: its picture as the renderer's secondary view, its window and icons
    // on the HUD (the window's `update_event_cam`). It sees the world with the own boat.
    if let Some(s) = shot.as_mut() {
        let mut event_cam = event_cam.clone();
        let barred = snap
            .player
            .as_ref()
            .is_some_and(|p| p.realism.no_event_camera);
        if barred {
            event_cam.set_enabled(false);
        }
        let height = |x: f64, z: f64| sea.height(glam::DVec2::new(x, z));
        let camera = event_cam.camera(snap.tick.seconds(), &poses, frame.origin, &height);
        let (screen_w, screen_h) = (args.width.max(1), args.height.max(1));
        let window = match camera.zip(s.ghud.event_cam_window(screen_w, screen_h)) {
            Some((camera, layout)) => {
                let (pw, ph) = layout.picture_size();
                let mut world_list = Vec::new();
                if frame.hidden.is_some() {
                    let all = crate::view::ViewFrame {
                        hidden: None,
                        ..frame
                    };
                    world.draw_list(
                        &snap.units,
                        &poses,
                        &all,
                        Some(sea),
                        &DrawOptions {
                            markers: args.markers,
                            propellers: &propellers,
                            weapons: &weapons,
                            ships: Some(&ships),
                            debris: &debris,
                            guns: Some(&gun_aims),
                            fittings: fitting_pose,
                            pennants: pennant_pose,
                            scope_turns,
                        },
                        &mut world_list,
                    );
                    world_list.extend_from_slice(&instances[unit_instances..]);
                } else {
                    world_list.clone_from(&instances);
                }
                let view = opensh_render::SecondaryView {
                    camera,
                    width: pw,
                    height: ph,
                    world: Some(opensh_render::SecondaryWorld {
                        lighting,
                        instances: world_list,
                    }),
                };
                renderer
                    .set_secondary_view(Some(view))?
                    .map(|picture| (layout, picture, (pw, ph)))
            }
            None => None,
        };
        tracing::info!(
            "event camera: {}, {} torpedo icons",
            if window.is_some() { "open" } else { "closed" },
            event_cam.icons()
        );
        let icons = s.ghud.event_cam_icons(&event_cam.icon_kinds(), screen_h);
        s.ghud
            .set_event_cam(Some(crate::game_hud::EventCamHud { window, icons }));
    }
    match shot.as_mut() {
        Some(s) => {
            let night = sky.sun().sun_elevation_deg() < crate::game_hud::NIGHT_SUN_ELEVATION;
            s.present(&mut renderer, args, vfs, session, &snap, view, night, optic)?;
        }
        None => renderer.set_overlay(Some(
            &hud::draw_with(
                &hud,
                Some(&session.attack),
                Some(&crew),
                args.show_controls,
                args.width,
                args.height,
            )
            .image,
        )),
    }
    // The command room and radio room: the boat's room from the station's eye point.
    let mut interiors = crate::interior::Interiors::default();
    let place = args
        .station
        .as_deref()
        .filter(|_| shot.is_some())
        .and_then(crate::interior::place_of_station);
    let boat = snap
        .player
        .as_ref()
        .and_then(|p| snap.units.get(p.id.index()).filter(|u| u.id == p.id));
    let mut room = None;
    if let (Some(place), Some(p), Some(b)) = (place, snap.player.as_ref(), boat) {
        match interiors.enter(&mut renderer, vfs, &b.class, place) {
            Ok(()) => {
                let t = session.info.time_at(snap.tick.seconds());
                let hours = f64::from(t.hour) + f64::from(t.minute) / 60.0 + t.second / 3600.0;
                let mut gauges = crate::interior::gauges(p, Some(b), hours);
                gauges.hatches = crate::interior::hatches_of(p, snap.tick.seconds());
                let hull = crate::interior::hull_of(Some(b));
                let night = sky.sun().sun_elevation_deg() < crate::game_hud::NIGHT_SUN_ELEVATION;
                // The game from two seconds before: the crew placed then and run up to the
                // shot's time when the room is drawn.
                let calm = opensh_assets::crew::CrewCues::default();
                let at = snap.tick.seconds();
                interiors.record(&calm, hull, at - 2.0);
                interiors.record(&calm, hull, at);
                room = interiors
                    .frame(&mut renderer, &gauges, hull, night, at)
                    .map(|(f, i)| (f, i.to_vec()));
            }
            Err(e) => tracing::warn!("interior: {e:#}"),
        }
    }
    let desc = match &room {
        Some((f, room_instances)) => {
            let mut e = renderer.exposure_settings();
            e.compensation_ev = f.exposure_compensation_ev;
            renderer.set_exposure_settings(e);
            tracing::info!("interior {place:?}: {} instances", room_instances.len());
            FrameDesc {
                camera: f.camera,
                lighting: f.lighting,
                instances: room_instances,
                delta_time: None,
            }
        }
        None => FrameDesc {
            camera: frame.camera,
            lighting,
            instances: &instances,
            delta_time: None,
        },
    };
    let image = renderer.render_image(&desc, args.width, args.height)?;
    if let Ok(Some(e)) = renderer.read_exposure() {
        tracing::info!(
            "exposure {:+.2} EV (metered log2 luminance {:.2}), sun elevation {:.1} deg",
            e.exposure_ev,
            e.metered_log2,
            sky.sun().sun_elevation_deg()
        );
    }
    if let Some(n) = args.time_frames.filter(|&n| n > 0) {
        let stats = renderer.last_frame_stats();
        let with = time_frames(&mut renderer, &desc, n, args)?;
        renderer.set_terrain(None);
        let without = time_frames(
            &mut renderer,
            &FrameDesc {
                instances: &instances[..unit_instances],
                ..desc
            },
            n,
            args,
        )?;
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
    let image = if args.perf_overlay {
        let context = crate::perf::Context {
            compression: args.compression,
            effective: f64::from(args.compression),
            hud_texture_bytes: shot.as_ref().map(|s| s.ghud.texture_bytes()),
            ..Default::default()
        };
        crate::perf::headless_still(&mut renderer, &desc, (args.width, args.height), context, 30)?
    } else {
        image
    };
    drop(land);
    Ok(image)
}

/// The original HUD of a headless still.
struct HudShot {
    ghud: GameHud,
    station: Station,
    orders: Option<OrdersModel>,
    list: opensh_ui::draw::DrawList,
    /// The attack map's scale bar (`MapState::attack_scale_bar`), once a map is drawn.
    attack_scale: Option<(f64, f64)>,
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
        });
        let time = snap.tick.seconds();
        let eyepiece = crate::eyepiece::EyepieceInput::of(self.station, snap.player.as_ref(), time);
        self.ghud.eyepiece.observe(eyepiece);
        self.list = self
            .ghud
            .frame(model, args.width.max(1), args.height.max(1));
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
    #[allow(clippy::too_many_arguments)]
    fn present(
        &mut self,
        renderer: &mut Renderer,
        args: &Args,
        vfs: &opensh_vfs::Vfs,
        session: &Session,
        snap: &Snapshot,
        view: &View,
        night: bool,
        optic: Option<opensh_ui::hud::ViewArea>,
    ) -> Result<()> {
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
            map.draw(snap, &session.info, w, h, None)
                .map(|(img, _)| img)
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
