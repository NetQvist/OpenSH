//! Headless runs: the simulation stepped directly (no thread, fully deterministic) with
//! scripted orders, a final text dump and optionally a screenshot of the final state.

use std::path::Path;

use anyhow::{Context, Result, bail};
use opensh_render::{ContextOptions, FrameDesc, Renderer, RendererOptions, RgbaImage};
use opensh_sim::Snapshot;

use crate::cli::{Args, start_view};
use crate::hud::{self, HudInput};
use crate::interp::UnitPose;
use crate::script;
use crate::session::{Session, load_scenario, open_vfs};
use crate::sky::SunClock;
use crate::view::View;
use crate::world::World;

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
    let scenario = load_scenario(&vfs, args.mission.as_deref(), args.seed)?;
    let mut session = Session::new(scenario)?;
    let script = match &args.script {
        Some(s) => script::parse(s)?,
        None => Vec::new(),
    };
    let mut view = start_view(args)?;
    view.periscope_height = session.info.boat.periscope_height();
    let start = std::time::Instant::now();
    session.run(&script, ticks, |snap| view_bearing(&view, snap));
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
        let image = screenshot(args, &vfs, &session, &view)?;
        save_image(out, &image)?;
        println!("wrote {}", out.display());
    }
    Ok(())
}

/// Renders the session's current state from `view`.
fn screenshot(
    args: &Args,
    vfs: &opensh_vfs::Vfs,
    session: &Session,
    view: &View,
) -> Result<RgbaImage> {
    let mut renderer = Renderer::new(renderer_options(args))?;
    tracing::info!("adapter: {}", renderer.adapter_summary());
    let snap = Snapshot::capture(&session.state);
    let mut world = World::new(&mut renderer, session.info.date_yyyymmdd())?;
    world.prepare(&mut renderer, vfs, &snap.units);
    let poses = snapshot_poses(&snap);
    let frame = view.frame(&poses, snap.player.as_ref().map(|p| p.id));
    let mut instances = Vec::new();
    world.draw_list(&snap.units, &poses, &frame, &mut instances);
    let mut sun = SunClock::new(session.info);
    let lighting = sun.lighting(snap.tick.seconds());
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
    renderer.set_overlay(Some(&hud::draw(
        &hud,
        args.show_controls,
        args.width,
        args.height,
    )));
    let desc = FrameDesc {
        camera: frame.camera,
        lighting,
        instances: &instances,
        delta_time: None,
    };
    Ok(renderer.render_image(&desc, args.width, args.height)?)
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
