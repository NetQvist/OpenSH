//! Opening the window and running the event loop.

use super::*;

/// Opens the window and runs until it is closed.
pub fn run(
    args: &Args,
    renderer: Renderer,
    loaded: LoadedModel,
    library: Option<ModelLibrary>,
) -> Result<()> {
    let mut renderer = renderer;
    let clock_sky = crate::environment::sky_at_clock(args)?;
    crate::environment::apply(args, &mut renderer, clock_sky)?;
    let clock_sun = clock_sky.map(|c| c.0);
    let event_loop = EventLoop::<Loaded>::with_user_event().build()?;
    let (index, loader) = match library {
        Some(lib) => (
            Some(lib.index),
            Some(spawn_loader(lib.loader, event_loop.create_proxy())?),
        ),
        None => (None, None),
    };
    let open_search = args.unit.is_none() && !args.demo && index.is_some();
    let sea = args.sea_view(&loaded, Vec3::X);
    let mut ui = Ui {
        help: args.show_controls,
        sea: sea.settings.describe(),
        model: args.unit.clone().unwrap_or_else(|| "demo scene".into()),
        library_size: index.as_ref().map_or(0, ModelIndex::len),
        ..Ui::default()
    };
    if open_search && let Some(index) = &index {
        ui.search = Some(Search {
            results: index.search("").into_iter().map(String::from).collect(),
            ..Search::default()
        });
    }
    let quiet = args.quiet || opensh_core::quiet::from_env();
    let mut app = App {
        renderer,
        desc: Some(loaded.scene),
        index,
        loader,
        loading: None,
        initial_size: PhysicalSize::new(args.width, args.height),
        start: StartView {
            yaw: args.yaw.to_radians(),
            pitch: args.pitch.to_radians(),
            distance: args.distance,
        },
        start_fly: args.fly,
        running: None,
        input: Input {
            look: opensh_app::drag_look::DragLook::new(!quiet),
            ..Input::default()
        },
        ui,
        sun: args.sun_at(clock_sun),
        shadow_cascades: args.shadows.clamp(1, 4),
        bloom_strength: if args.bloom > 0.0 {
            args.bloom
        } else {
            opensh_render::BloomSettings::default().strength
        },
        anim: loaded.anim,
        sea,
        sea_worker: None,
        sea_seed: args.sea_seed,
        sea_step: None,
        anim_clock: None,
        anim_status_at: None,
        auto_compensation: args.exposure_settings().compensation_ev,
        last_frame: None,
        settle_until: None,
        last_view: None,
        frames: 0,
        exit_after: args.exit_after_frames,
        quiet,
        quiet_more: true,
        error: None,
    };
    event_loop.run_app(&mut app)?;
    match app.error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Moves the loader onto its worker thread; results are posted to the event loop.
pub(super) fn spawn_loader(
    mut loader: crate::library::ModelLoader,
    proxy: EventLoopProxy<Loaded>,
) -> Result<LoadWorker> {
    LoadWorker::spawn(
        "model-loader",
        move |path: &String| loader.load(path),
        // Fails only when the event loop has closed; the result is then not needed.
        move |done: Loaded| {
            let _ = proxy.send_event(done);
        },
    )
}
