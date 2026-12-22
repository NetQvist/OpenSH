use super::*;

/// The ambience's wind and rain intensity of the simulation's weather at the start.
pub(super) fn snap_weather_sound(state: &opensh_sim::SimState) -> Option<(f64, f64)> {
    let w = state.weather.as_ref()?;
    Some(sky::sound_weather(&w.view(state.sea.sea_state())))
}

/// The event camera's window for the still: opened by the run's launches unless the
/// boat's realism bars it.
fn shot_event_cam(
    scene: &mut Scene3d,
    renderer: &mut Renderer,
    ghud: Option<&mut GameHud>,
    snap: &Snapshot,
    shown: (&[UnitPose], &crate::view::ViewFrame, f64),
    size: (u32, u32),
) {
    let barred = snap
        .player
        .as_ref()
        .is_some_and(|p| p.realism.no_event_camera);
    scene.update_event_cam(renderer, ghud, barred, shown, size);
    tracing::info!(
        "event camera: {}, {} torpedo icons",
        if scene.event_cam.is_open() {
            "open"
        } else {
            "closed"
        },
        scene.event_cam.icons()
    );
}

/// How many instances the land draws round the eye (none inside the boat).
fn land_instances(scene: &Scene3d, frame: &crate::view::ViewFrame) -> usize {
    match scene.land.as_ref() {
        Some(land) if !scene.interiors.is_shown() => {
            let mut v = Vec::new();
            land.draw(frame.origin, &mut v);
            v.len()
        }
        _ => 0,
    }
}

/// Renders the session's current state from `view` through the game's scene
/// ([`Scene3d`], as the window draws a frame) with a fixed clock: one frame at the
/// simulation's time, the models, land sites, weapons and land around the eye loaded
/// completely first, the sea `sea` evaluated at that time. The session's effects, sinking
/// ships, hull marks and gunfire move into the scene. Returns the picture and what is wrong
/// with the frame ([`check_frame`]).
#[allow(clippy::too_many_arguments)]
pub(super) fn screenshot(
    args: &Args,
    vfs: &opensh_vfs::Vfs,
    session: &mut Session,
    view: &View,
    sea: sea::SeaGrids,
    weather: &opensh_sim::mission::Weather,
    (event_cam, remote_cam): (
        opensh_hud::event_cam::EventCam,
        crate::remote_cam::RemoteCam,
    ),
    page: Option<&mut FrontEnd>,
) -> Result<(RgbaImage, Vec<String>)> {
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
    if let Some(boat) = player.and_then(|p| snap.unit(p)) {
        view.set_eyes(scene.world.shape(boat));
    }
    let optic = shot.as_ref().and_then(|s| s.optic(&view));
    view.optic_radius = match &optic {
        Some(a) => opensh_hud::game_hud::optic_radius_of(a, h),
        None => opensh_hud::periscope::optic_radius(args.width, args.height),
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
        opensh_hud::game_hud::aim_camera(&mut frame.camera, a.rect, w, h);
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
        mark_hidden: false,
    };
    let built = scene.build(&mut renderer, vfs, &input);
    shot_event_cam(
        &mut scene,
        &mut renderer,
        shot.as_mut().map(|s| &mut s.ghud),
        &snap,
        (poses.as_slice(), &frame, time),
        (w, h),
    );
    set_view_filters(&mut renderer, &view, &snap, args.height, world_hidden, time);
    let land_instances = land_instances(&scene, &frame);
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
    let mut faults = Vec::new();
    let mut image = render_still(
        &mut renderer,
        args,
        &still,
        land_instances,
        sun,
        shot.as_ref(),
        &mut faults,
    )?;
    // `--unit-labels`, `--unit-list`: the units' debug views over it.
    unit_debug_overlay(&mut image, args, (session, &snap), &frame, !world_hidden);
    // `--hull-cut`: the player's boat's cut against the sea over it.
    if args.hull_cut
        && let Some(cut) = player.and_then(|id| scene.effects.last_cut(id))
    {
        super::hull_cut::draw(&mut image, &still.camera, &cut);
    }
    Ok((image, faults))
}
