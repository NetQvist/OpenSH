use super::*;

/// Frames drawn before a still under temporal anti-aliasing: its history then holds the
/// samples a held camera gathers in the window (*our choice*, twice the jitter's round).
const TEMPORAL_SETTLE_FRAMES: u32 = 32;

/// The settings of a still: the defaults, the file of `--config`, then `--video`.
fn still_settings(args: &Args, vfs: &opensh_vfs::Vfs) -> Result<opensh_ui::settings::Settings> {
    let mut s = crate::config::load(args.config.as_deref(), &crate::menu::realism_model(vfs));
    if let Some(spec) = args.video.as_deref() {
        crate::config::apply_video(spec, &mut s)?;
    }
    Ok(s)
}

/// The renderer of a still with the data's cloud, foam, funnel smoke, splash and
/// propeller wash looks (the window's start does the same).
pub(super) fn still_renderer(args: &Args, vfs: &opensh_vfs::Vfs) -> Result<Renderer> {
    let mut renderer = Renderer::new(renderer_options(args))?;
    tracing::info!("adapter: {}", renderer.adapter_summary());
    opensh_app::clouds::apply(vfs, &mut renderer)?;
    opensh_app::foam::apply(vfs, &mut renderer)?;
    opensh_fxdata::funnel_smoke::apply(vfs, &mut renderer);
    opensh_app::splash::apply(vfs, &mut renderer);
    opensh_fxdata::prop_wash::apply(vfs, &mut renderer);
    opensh_app::sky_banks::apply(vfs, &mut renderer);
    opensh_fxdata::data_effects::DataEffectSet::load(vfs, &mut opensh_assets::AssetCache::new())
        .apply(&mut renderer);
    // The graphics options of `--config` and `--video`, all of them, as the window applies
    // them; without either the renderer's own defaults (no compose pass, no reflections).
    if args.config.is_some() || args.video.is_some() {
        let video = still_settings(args, vfs)?.video;
        crate::graphics::apply(&mut renderer, &video.graphics, !args.msaa_given);
        let mut fx = renderer.effects_settings();
        fx.particle_density = video.particle_density as f32 / 100.0;
        renderer.set_effects_settings(fx);
    }
    renderer.set_frame_capture(args.frame_dump.is_some());
    Ok(renderer)
}

/// The still's scene: the world with every unit's model, the land sites' and the weapons'
/// loaded at once (the window streams them), the pennants of `--pennants`, the land (loaded
/// around the eye by [`load_land`]), the sky of the simulation's weather, the sea `sea` held
/// fixed, and the session's effects, sinking ships, hull marks and gunfire. The scene's
/// clock starts at the mission's start (the propellers turned and the lens drops run up to
/// the still's time).
pub(super) fn still_scene(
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
        Some(w) => sky::view_weather(w),
        None => mission_weather(weather, &session.info, sea_type),
    };
    let mut sky = MissionSky::new(session.info, sky_weather).with_water(vfs, sea_type);
    if let Some(w) = &snap.weather {
        sky.follow(w);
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
    let video = still_settings(args, vfs)?.video;
    scene.event_cam_option = video.event_camera;
    scene.underwater_visibility = video.graphics.underwater_visibility;
    scene.interiors.set_flood_water(video.graphics.flood_water);
    // The crew's look of life follows the game's setting; "crew look at you" the config's.
    let crew_life = opensh_sim::fidelity::Switch::CrewLife;
    scene.crews.set_life(session.state.fidelity.on(crew_life));
    scene.crews.set_attention(video.crew_look);
    scene.interiors.set_crew_attention(video.crew_look);
    scene.propeller_time = Some(0.0);
    scene.lens.clock = snap.tick.seconds();
    scene.flash_age = args.flash_age;
    scene.log_parts = true;
    Ok(scene)
}

/// The boat's room of the `--station` (command room, radio room), entered as the window's
/// station change does; its crew placed two seconds before the still (the frame runs them
/// up to its time).
pub(super) fn enter_room(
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
    let Some(boat) = snap.player.as_ref().and_then(|p| snap.unit(p.id)) else {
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
pub(super) fn still_remote_shot(
    scene: &mut Scene3d,
    view: &mut View,
    snap: &Snapshot,
    poses: &[UnitPose],
) {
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
pub(super) fn load_land(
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
pub(super) fn text_hud(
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
pub(super) struct Still {
    pub(super) camera: opensh_render::Camera,
    pub(super) lighting: opensh_render::Lighting,
    pub(super) instances: Vec<opensh_render::DrawInstance>,
}

impl Still {
    pub(super) fn of(desc: &FrameDesc<'_>) -> Self {
        Self {
            camera: desc.camera,
            lighting: desc.lighting,
            instances: desc.instances.to_vec(),
        }
    }

    /// The frame with its first `n` instances only.
    pub(super) fn desc(&self, n: usize) -> FrameDesc<'_> {
        FrameDesc {
            camera: self.camera,
            lighting: self.lighting,
            instances: &self.instances[..n.min(self.instances.len())],
            delta_time: None,
        }
    }
}

/// What the still's scene holds (a log line per part).
pub(super) fn log_scene(scene: &Scene3d, still: &Still) {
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

/// Renders the still, after the frames it needs to settle, and `--frame-dump`'s files; what
/// is wrong with the frame goes into `faults` (`--time-frames`: the mean frame time with and without the land, its
/// last `land_instances`; `--perf-overlay`: the overlay over it after 30 timed frames).
pub(super) fn render_still(
    renderer: &mut Renderer,
    args: &Args,
    still: &Still,
    land_instances: usize,
    sun_elevation_deg: f64,
    shot: Option<&HudShot>,
    faults: &mut Vec<String>,
) -> Result<RgbaImage> {
    let all = still.instances.len();
    let desc = still.desc(all);
    let settle = args
        .settle_frames
        .unwrap_or(if renderer.graphics().temporal() {
            TEMPORAL_SETTLE_FRAMES
        } else {
            0
        });
    for _ in 0..settle {
        renderer.render_image(&desc, args.width, args.height)?;
    }
    let image = renderer.render_image(&desc, args.width, args.height)?;
    if let Ok(Some(e)) = renderer.read_exposure() {
        tracing::info!(
            "exposure {:+.2} EV (metered log2 luminance {:.2}), sun elevation {sun_elevation_deg:.1} deg",
            e.exposure_ev,
            e.metered_log2,
        );
    }
    if let Some(dir) = &args.frame_dump {
        faults.extend(super::frame_dump::write(renderer, still, &image, dir)?);
    }
    if renderer.gpu_errors() > 0 {
        faults.push(format!(
            "{} GPU errors (see the log)",
            renderer.gpu_errors()
        ));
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
