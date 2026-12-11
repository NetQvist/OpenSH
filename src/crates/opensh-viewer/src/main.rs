//! `opensh-viewer`: renders a scene headless to an image (`--screenshot`) or in a window
//! with an orbit camera. Thin: argument parsing and wiring; logic lives in `opensh-render`.

mod anim;
mod library;
mod light;
mod ui;
mod window;
mod worker;

use anim::Animator;
use library::{LoadedModel, ModelLibrary};

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use clap::Parser;
use opensh_render::camera::{DEFAULT_FOV_Y, Orbit};
use opensh_render::{
    BackendChoice, BloomSettings, ContextOptions, ExposureSettings, FrameDesc, Renderer,
    RendererOptions, SceneDesc, ShadowSettings, demo,
};

/// Command-line arguments.
#[derive(Debug, Parser)]
#[command(about = "OpenSH model/scene viewer (windowed or headless screenshot)")]
pub struct Args {
    /// Show the procedural demo scene.
    #[arg(long)]
    demo: bool,
    /// Data root(s), later ones overlay earlier ones. Defaults to `OPENSH_DATA`.
    #[arg(long)]
    data: Vec<PathBuf>,
    /// Unit or model to show: a virtual `.dat` path, e.g. `data/Submarine/<unit>/<unit>.dat`.
    /// Equipment from the unit's `.eqp` is mounted. In window mode with data roots but no
    /// unit, the demo scene is shown and the model search opens (Ctrl+F).
    #[arg(long)]
    unit: Option<String>,
    /// Equipment date as YYYYMMDD (default: everything without a date limit).
    #[arg(long)]
    date: Option<u32>,
    /// Equipment loadout name from the `.eqp`.
    #[arg(long)]
    loadout: Option<String>,
    /// Render headless to this image (.png or .jpg/.jpeg) and exit.
    #[arg(long)]
    screenshot: Option<PathBuf>,
    /// Output / initial window width in pixels.
    #[arg(long, default_value_t = 1280)]
    width: u32,
    /// Output / initial window height in pixels.
    #[arg(long, default_value_t = 720)]
    height: u32,
    /// Orbit azimuth in degrees (0 = looking towards −Z, positive turns the camera towards +X).
    #[arg(long, default_value_t = 20.0, allow_negative_numbers = true)]
    yaw: f32,
    /// Orbit elevation in degrees (positive = above, looking down).
    #[arg(long, default_value_t = 28.0, allow_negative_numbers = true)]
    pitch: f32,
    /// Orbit distance in metres (default: frame the whole scene).
    #[arg(long)]
    distance: Option<f32>,
    /// Graphics backend: auto (WGPU_BACKEND, else Vulkan), vulkan, dx12, gl, metal.
    #[arg(long, default_value = "auto")]
    backend: BackendChoice,
    /// MSAA samples (1 or 4).
    #[arg(long, default_value_t = 4)]
    msaa: u32,
    /// Window mode: close after this many presented frames (smoke tests).
    #[arg(long)]
    exit_after_frames: Option<u32>,
    /// Draw the F1 controls list (window: open at start; screenshot: into the image).
    #[arg(long)]
    show_controls: bool,
    /// Window mode: start in the first-person fly camera (Tab switches).
    #[arg(long)]
    fly: bool,
    /// Sun compass azimuth in degrees (0 = towards −Z, 90 = towards +X).
    #[arg(long, default_value_t = 150.0, allow_negative_numbers = true)]
    sun_azimuth: f32,
    /// Sun elevation in degrees above the horizon (negative: twilight or night).
    #[arg(long, default_value_t = 40.0, allow_negative_numbers = true)]
    sun_elevation: f32,
    /// Flat background colour instead of the atmosphere.
    #[arg(long)]
    no_sky: bool,
    /// Exposure multiplier on top of auto-exposure (the whole exposure with --manual-exposure).
    #[arg(long, default_value_t = 1.0)]
    exposure: f32,
    /// Fixed exposure (`--exposure` alone) instead of metering the frame.
    #[arg(long)]
    manual_exposure: bool,
    /// Auto-exposure compensation in EV (default: the renderer's, see `ExposureSettings::AUTO`).
    #[arg(long, allow_negative_numbers = true)]
    exposure_comp: Option<f32>,
    /// Apparent sun disc radius in degrees (the real sun: 0.27).
    #[arg(long, default_value_t = opensh_render::sky::DEFAULT_SUN_RADIUS_DEG)]
    sun_radius: f32,
    /// Bloom (glare) strength, 0 = off.
    #[arg(long, default_value_t = BloomSettings::default().strength)]
    bloom: f32,
    /// Sun shadow cascades (0 = shadows off, at most 4).
    #[arg(long, default_value_t = 4)]
    shadows: u32,
    /// Shadow map size per cascade in texels.
    #[arg(long, default_value_t = 2048)]
    shadow_resolution: u32,
    /// Shadows end at this distance from the camera in metres.
    #[arg(long, default_value_t = 400.0)]
    shadow_distance: f32,
    /// Animation clip to show (window: starts playing; `,`/`.` switch clips, `P` pauses).
    #[arg(long)]
    anim: Option<String>,
    /// Pose at this many seconds into the clip (the first clip without `--anim`); the window
    /// starts paused there.
    #[arg(long)]
    anim_time: Option<f64>,
}

impl Args {
    /// The sun and background the flags ask for.
    fn sun(&self) -> light::Sun {
        light::Sun::new(
            self.sun_azimuth,
            self.sun_elevation,
            !self.no_sky,
            self.exposure,
            self.sun_radius,
        )
    }

    /// The exposure control the flags ask for.
    fn exposure_settings(&self) -> ExposureSettings {
        let mut settings = if self.manual_exposure {
            ExposureSettings::MANUAL
        } else {
            ExposureSettings::AUTO
        };
        if let Some(ev) = self.exposure_comp {
            settings.compensation_ev = ev;
        }
        settings
    }

    fn shadow_settings(&self) -> ShadowSettings {
        ShadowSettings {
            cascades: self.shadows,
            resolution: self.shadow_resolution,
            distance: self.shadow_distance,
            ..ShadowSettings::default()
        }
    }
}

/// Builds the starting scene (posed as `--anim`/`--anim-time` ask) and, when data roots are
/// given, the model library used to load it (and, in window mode, to search and swap
/// models).
fn build_scene(args: &Args) -> Result<(LoadedModel, Option<ModelLibrary>)> {
    let mut library = ModelLibrary::open(args)?;
    let demo = || LoadedModel {
        scene: demo::demo_scene(),
        anim: None,
    };
    let mut loaded = match (&args.unit, library.as_mut()) {
        _ if args.demo => demo(),
        (Some(unit), Some(lib)) => lib.loader.load(unit)?,
        (Some(_), None) => bail!("no data root: pass --data <dir> or set OPENSH_DATA"),
        (None, Some(_)) if args.screenshot.is_none() => demo(),
        (None, _) => bail!("nothing to show: pass --demo or --unit <data/.../name.dat>"),
    };
    start_animation(args, &mut loaded)?;
    Ok((loaded, library))
}

/// Applies `--anim` and `--anim-time` to a freshly loaded model.
fn start_animation(args: &Args, loaded: &mut LoadedModel) -> Result<()> {
    if args.anim.is_none() && args.anim_time.is_none() {
        return Ok(());
    }
    let Some(anim) = loaded.anim.as_mut() else {
        bail!("--anim/--anim-time: the model has no animation clips");
    };
    if let Some(name) = &args.anim {
        anim.select(name)?;
    }
    match args.anim_time {
        Some(t) => anim.set_time(t),
        None => anim.playing = true,
    }
    pose(anim, &mut loaded.scene);
    Ok(())
}

/// Writes the animator's current pose into the scene before upload.
fn pose(anim: &mut Animator, scene: &mut SceneDesc) {
    anim.apply_desc(&mut scene.instances);
    println!("animation: {}", anim.describe());
}

/// Initial orbit for a scene and aspect ratio.
fn initial_orbit(args: &Args, scene: &SceneDesc, aspect: f32) -> Orbit {
    let mut orbit = Orbit::frame(
        scene.bounds(),
        args.yaw.to_radians(),
        args.pitch.to_radians(),
        DEFAULT_FOV_Y,
        aspect,
    );
    if let Some(d) = args.distance {
        orbit.distance = d;
    }
    orbit
}

fn renderer_options(args: &Args) -> RendererOptions {
    RendererOptions {
        context: ContextOptions {
            backend: args.backend,
            allow_fallback: true,
        },
        msaa_samples: args.msaa,
        shadows: args.shadow_settings(),
        bloom: BloomSettings {
            strength: args.bloom.max(0.0),
            ..BloomSettings::default()
        },
    }
}

fn save_image(path: &Path, img: &opensh_render::RgbaImage) -> Result<()> {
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
        other => bail!("unsupported screenshot extension {other:?} (use .png or .jpg)"),
    }
    .with_context(|| format!("writing {}", path.display()))
}

fn screenshot(args: &Args, out: &Path) -> Result<()> {
    let t0 = Instant::now();
    let (LoadedModel { scene: desc, anim }, _) = build_scene(args)?;
    let built = t0.elapsed();
    let mut renderer = Renderer::new(renderer_options(args))?;
    renderer.set_exposure_settings(args.exposure_settings());
    let init = t0.elapsed() - built;
    println!(
        "adapter: {} | MSAA {}x",
        renderer.adapter_summary(),
        renderer.msaa_samples()
    );
    let t1 = Instant::now();
    let scene = renderer.upload_scene(&desc)?;
    let upload = t1.elapsed();
    let aspect = args.width as f32 / args.height as f32;
    let camera = initial_orbit(args, &desc, aspect).camera(scene.bounds.radius());

    if args.show_controls {
        let mut ui = ui::Ui {
            help: true,
            model: args.unit.clone().unwrap_or_else(|| "demo scene".into()),
            anim: anim.as_ref().map(Animator::describe),
            exposure: light::describe_exposure(&renderer.exposure_settings()),
            ..ui::Ui::default()
        };
        renderer.set_overlay(Some(&ui.draw(args.width, args.height)));
    }
    let frame = FrameDesc {
        lighting: args.sun().lighting(),
        ..scene.frame(camera)
    };
    let t2 = Instant::now();
    let image = renderer.render_image(&frame, args.width, args.height)?;
    let first = t2.elapsed();
    // A second frame shows steady-state cost (targets and pipelines already exist).
    let t3 = Instant::now();
    let again = renderer.render_image(&frame, args.width, args.height)?;
    let second = t3.elapsed();
    if again != image {
        tracing::warn!("two renders of the same frame differ (non-deterministic output)");
    }
    match renderer.read_exposure() {
        Ok(Some(r)) => tracing::info!(
            "exposure after the second frame: {:.2} EV (target {:.2} EV), {}",
            r.exposure_ev,
            r.target_ev,
            light::describe_exposure(&renderer.exposure_settings())
        ),
        Ok(None) => tracing::info!(
            "exposure: {} (no metering)",
            light::describe_exposure(&renderer.exposure_settings())
        ),
        Err(e) => tracing::warn!("reading the exposure failed: {e}"),
    }
    let stats = renderer.last_frame_stats();
    save_image(out, &image)?;
    println!(
        "timing: scene build {:.1} ms, GPU init {:.1} ms, upload {:.1} ms, \
         first frame+readback {:.1} ms, second frame+readback {:.1} ms (record {:.2} ms)",
        built.as_secs_f64() * 1e3,
        init.as_secs_f64() * 1e3,
        upload.as_secs_f64() * 1e3,
        first.as_secs_f64() * 1e3,
        second.as_secs_f64() * 1e3,
        stats.cpu_micros as f64 / 1e3,
    );
    println!(
        "frame: {} draw calls, {} instances, {} triangles, {}x{}; shadows: {} cascades, {} draw calls; bloom: {} levels",
        stats.draw_calls,
        stats.instances,
        stats.triangles,
        image.width,
        image.height,
        stats.shadow_cascades,
        stats.shadow_draw_calls,
        stats.bloom_levels
    );
    println!("wrote {}", out.display());
    Ok(())
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,wgpu_core=warn,wgpu_hal=warn,naga=warn".into()),
        )
        .init();
    let args = Args::parse();
    if args.width == 0 || args.height == 0 {
        bail!("--width and --height must be positive");
    }
    match &args.screenshot {
        Some(out) => screenshot(&args, out),
        None => {
            let (loaded, library) = build_scene(&args)?;
            let mut renderer = Renderer::new(renderer_options(&args))?;
            renderer.set_exposure_settings(args.exposure_settings());
            println!("adapter: {}", renderer.adapter_summary());
            window::run(&args, renderer, loaded, library)
        }
    }
}
