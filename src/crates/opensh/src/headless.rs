//! Headless runs: the simulation stepped directly (no thread, fully deterministic) with
//! scripted orders, a final text dump and optionally a screenshot of the final state.

use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use opensh_render::{ContextOptions, FrameDesc, Renderer, RendererOptions, RgbaImage};
use opensh_sim::{SimEvent, Snapshot};
use opensh_ui::gpu::GpuUi;

use crate::audio::GameAudio;
use crate::cli::{Args, audio_options, start_view};
use crate::crew_ui::CrewScreen;
use crate::effects::EffectsInput;
use crate::events::EventLog;
use crate::hud::{self, HudInput};
use crate::interp::UnitPose;
use crate::land::{Land, LandData};
use crate::menu::FrontEnd;
use crate::messages::Messages;
use crate::recognition_ui::RecognitionBook;
use crate::script;
use crate::sea::{self, SeaUpload};
use crate::session::{Loaded, Session, load_from_args, open_vfs};
use crate::sky::{self, MissionSky, mission_weather};
use crate::view::View;
use crate::world::{DrawOptions, PropellerPhases, World};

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

/// Runs headless for `ticks` ticks.
pub fn run(args: &Args, ticks: u64) -> Result<()> {
    let vfs = open_vfs(&args.data)?;
    let loaded = match &args.menu_script {
        Some(script) => match menu_launch(args, &vfs, script)? {
            Some(loaded) => loaded,
            None => return Ok(()),
        },
        None => load_from_args(&vfs, args)?,
    };
    let (mut scenario, own_weather) = (loaded.scenario, loaded.own_weather);
    // The simulation's sea must be the one drawn (same weather, seed and wave parameters).
    let weather = sea::scenario_weather(scenario.weather, own_weather, args.wind);
    scenario.state.set_sea_state(sea::sea_state(&weather));
    scenario.state.sea.prepare();
    let mut session = Session::new(scenario)?;
    session.patrol = loaded.patrol;
    session.log = EventLog::new(Messages::load(&vfs));
    session.attack.book = RecognitionBook::load(&vfs);
    let script = match &args.script {
        Some(s) => script::parse(s)?,
        None => Vec::new(),
    };
    let mut view = start_view(args)?;
    view.optic_radius = crate::periscope::optic_radius(args.width, args.height);
    if let Some(p) = Snapshot::capture(&session.state).player {
        view.periscope_height = crate::session::periscope_eye_height(&p);
    }
    let output = crate::cli::audio_output(args, true)?;
    let mut sound = GameAudio::open(vfs.roots(), &output, audio_options(args), args.seed)?;
    let start = std::time::Instant::now();
    match sound.as_mut() {
        Some(sound) => {
            sound.set_weather(weather.wind_speed, weather.precip);
            let mut observe = |snap: &Snapshot, events: &[SimEvent], log: &mut EventLog| {
                sound.tick(&view, args.crew, snap, events, log);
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
        if view.mode.first_person()
            && let Some(p) = snap.player.as_ref()
            && let Some(t) = p.tdc.filter(|t| t.tdc.lock.is_some())
            && let Some(boat) = snap.units.get(p.id.index())
        {
            view.look_towards(t.tdc.bearing, boat.heading);
        }
        session.attack.book.prepare(&vfs);
        let sea = sea::evaluate(
            sea::sea_state(&weather),
            session.state.seed,
            session.state.tick.seconds(),
        )?;
        tracing::info!("sea: {} m/s, grids in {:.1?}", sea.sea.wind.speed, sea.cost);
        let image = screenshot(args, &vfs, &session, &view, &sea, &weather)?;
        save_image(out, &image)?;
        println!("wrote {}", out.display());
    }
    Ok(())
}

/// Runs `--menu-script` on the front end (settings from `--config` if given, else the
/// defaults) at the `--width`×`--height` screen; `shot:` steps render it on the GPU. The
/// scenario of the launched mission, `None` when the script started none.
pub fn menu_launch(args: &Args, vfs: &opensh_vfs::Vfs, script: &str) -> Result<Option<Loaded>> {
    let steps = crate::menu::parse_script(script)?;
    let realism = crate::menu::realism_model(vfs);
    let settings = crate::config::load(args.config.as_deref(), &realism);
    let mut front = FrontEnd::open(vfs.roots(), settings, realism, false)?;
    let size = (args.width, args.height);
    let mut gpu: Option<(Renderer, GpuUi)> = None;
    let outcome = crate::menu::run_script(&mut front, &steps, size, |front, path| {
        let (renderer, gpu) = match &mut gpu {
            Some(g) => g,
            None => gpu.insert((Renderer::new(renderer_options(args))?, GpuUi::default())),
        };
        let list = front.draw(size.0, size.1);
        let image = opensh_ui::gpu::render_image(
            renderer,
            gpu,
            &list,
            &front.ui.textures,
            size,
            [0, 0, 0],
        )?;
        save_image(path, &image)?;
        println!("wrote {}", path.display());
        Ok(())
    })?;
    let Some(launch) = outcome.launch else {
        println!(
            "menu script ended on `{}`{}",
            front.stack.current(),
            if outcome.quit { " (quit)" } else { "" }
        );
        return Ok(None);
    };
    println!(
        "menu: start {} ({}), boat {:?}, realism {} %",
        launch.mission.name,
        launch.mission.path,
        launch.boat,
        front.stack.data.realism.percentage(&launch.realism)
    );
    Ok(Some(crate::menu::load_launch(vfs, &launch, args.seed)?))
}

/// Renders the session's current state from `view`.
fn screenshot(
    args: &Args,
    vfs: &opensh_vfs::Vfs,
    session: &Session,
    view: &View,
    sea: &sea::SeaGrids,
    weather: &opensh_sim::mission::Weather,
) -> Result<RgbaImage> {
    let mut renderer = Renderer::new(renderer_options(args))?;
    tracing::info!("adapter: {}", renderer.adapter_summary());
    opensh_app::clouds::apply(vfs, &mut renderer)?;
    let snap = Snapshot::capture(&session.state);
    let mut world = World::new(&mut renderer, session.info.date_yyyymmdd())?;
    world.prepare(&mut renderer, vfs, &snap.units);
    let mut view = *view;
    if let Some(boat) = snap
        .player
        .as_ref()
        .and_then(|p| snap.units.get(p.id.index()))
    {
        view.set_eyes(&world.shape(boat));
    }
    let view = &view;
    let poses = snapshot_poses(&snap);
    let frame = view.frame(&poses, snap.player.as_ref().map(|p| p.id));
    let mut propellers = PropellerPhases::default();
    propellers.advance(&snap.units, snap.tick.seconds());
    let charges: Vec<_> = snap.depth_charges.iter().map(|c| c.position).collect();
    let mut instances = Vec::new();
    world.draw_list(
        &snap.units,
        &poses,
        &frame,
        Some(sea),
        &DrawOptions {
            markers: args.markers,
            propellers: &propellers,
            depth_charges: &charges,
        },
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
        wind: sea.sea.wind.direction * sea.sea.wind.speed,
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
    let upload = SeaUpload::default().apply(&mut renderer, sea, frame.origin)?;
    tracing::info!("set_ocean {upload:.2?}");
    let sky_weather = mission_weather(weather, &session.info, sky::sea_type(vfs, &session.info));
    let mut sky = MissionSky::new(session.info, sky_weather);
    let lighting = sky.apply(&mut renderer, snap.tick.seconds(), frame.origin);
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
    renderer.set_overlay(Some(
        &hud::draw_with(
            &hud,
            Some(&session.attack),
            Some(&crew),
            args.show_controls,
            args.width,
            args.height,
        )
        .image,
    ));
    let desc = FrameDesc {
        camera: frame.camera,
        lighting,
        instances: &instances,
        delta_time: None,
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
    drop(land);
    Ok(image)
}

/// Mean time (ms) of `n` headless frames of `desc`.
fn time_frames(renderer: &mut Renderer, desc: &FrameDesc<'_>, n: u32, args: &Args) -> Result<f64> {
    let start = Instant::now();
    for _ in 0..n {
        renderer.render_image(desc, args.width, args.height)?;
    }
    Ok(start.elapsed().as_secs_f64() * 1e3 / f64::from(n))
}

/// Writes an image as PNG or JPEG (by extension), creating the folder.
pub fn save_image(path: &Path, img: &RgbaImage) -> Result<()> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    match ext.as_str() {
        "png" => image::save_buffer_with_format(
            path,
            &img.pixels,
            img.width,
            img.height,
            image::ExtendedColorType::Rgba8,
            image::ImageFormat::Png,
        ),
        "jpg" | "jpeg" => {
            let rgb: Vec<u8> = img
                .pixels
                .chunks_exact(4)
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect();
            image::save_buffer_with_format(
                path,
                &rgb,
                img.width,
                img.height,
                image::ExtendedColorType::Rgb8,
                image::ImageFormat::Jpeg,
            )
        }
        other => bail!("unsupported image extension {other:?} (use .png or .jpg)"),
    }
    .with_context(|| format!("writing {}", path.display()))
}
