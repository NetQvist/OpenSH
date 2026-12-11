//! `opensh-viewer`: renders a scene headless to an image (`--screenshot`) or in a window
//! with an orbit camera. Thin: argument parsing and wiring; logic lives in `opensh-render`.

mod window;

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use clap::Parser;
use opensh_assets::{AssetCache, UnitOptions, load_unit};
use opensh_render::camera::{DEFAULT_FOV_Y, Orbit};
use opensh_render::import::SceneImporter;
use opensh_render::{BackendChoice, ContextOptions, Renderer, RendererOptions, SceneDesc, demo};
use opensh_vfs::Vfs;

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
    /// Equipment from the unit's `.eqp` is mounted.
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
}

/// Builds the scene to show. Plug-in point for data-driven scenes: convert assets (via
/// `opensh-assets`) into a [`SceneDesc`] here.
fn build_scene(args: &Args) -> Result<SceneDesc> {
    if args.demo {
        return Ok(demo::demo_scene());
    }
    let Some(unit) = &args.unit else {
        bail!("nothing to show: pass --demo or --unit <data/.../name.dat>");
    };
    let mut roots = args.data.clone();
    if roots.is_empty() {
        match std::env::var_os("OPENSH_DATA") {
            Some(r) => roots.push(PathBuf::from(r)),
            None => bail!("no data root: pass --data <dir> or set OPENSH_DATA"),
        }
    }
    let start = Instant::now();
    let vfs = Vfs::new(roots).context("opening data roots")?;
    let mut cache = AssetCache::new();
    let options = UnitOptions {
        date: args.date,
        loadout: args.loadout.clone(),
        ..UnitOptions::default()
    };
    let model =
        load_unit(&vfs, &mut cache, unit, &options).with_context(|| format!("loading {unit}"))?;
    let missing = cache.textures.missing();
    if !missing.is_empty() {
        tracing::warn!("missing textures: {missing:?}");
    }
    let mut importer = SceneImporter::new();
    importer.add_model(&model, glam::Mat4::IDENTITY);
    let scene = importer.finish();
    eprintln!(
        "loaded {unit}: {} parts, {} triangles, {} meshes, {} textures in {:.2?}",
        model.parts.len(),
        model.triangle_count(),
        scene.meshes.len(),
        scene.textures.len(),
        start.elapsed()
    );
    Ok(scene)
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
    let desc = build_scene(args)?;
    let built = t0.elapsed();
    let mut renderer = Renderer::new(renderer_options(args))?;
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

    let t2 = Instant::now();
    let image = renderer.render_image(&scene.frame(camera), args.width, args.height)?;
    let first = t2.elapsed();
    // A second frame shows steady-state cost (targets and pipelines already exist).
    let t3 = Instant::now();
    let again = renderer.render_image(&scene.frame(camera), args.width, args.height)?;
    let second = t3.elapsed();
    if again != image {
        tracing::warn!("two renders of the same frame differ (non-deterministic output)");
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
        "frame: {} draw calls, {} instances, {} triangles, {}x{}",
        stats.draw_calls, stats.instances, stats.triangles, image.width, image.height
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
            let desc = build_scene(&args)?;
            let renderer = Renderer::new(renderer_options(&args))?;
            println!("adapter: {}", renderer.adapter_summary());
            window::run(&args, renderer, desc)
        }
    }
}
