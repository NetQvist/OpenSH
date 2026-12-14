//! Compares the 3D texture options close up on a unit's hull
//! (`documentation/rendering/ui-scaling.md`, "3D textures"): off, sharpening, surface
//! detail, both. Writes one image per case and prints the GPU time of the forward pass
//! (surface detail) and of the frame's last pass (sharpening).
//!
//! ```text
//! cargo run --release -p opensh-app --example texture_detail -- ../assets/stock \
//!     data/Submarine/<unit>/<unit>.dat ../tools/local/upscale/3d [distance_m]
//! ```

use std::path::PathBuf;

use anyhow::{Context, Result};
use glam::Vec3;
use opensh_assets::{AssetCache, UnitOptions};
use opensh_render::{Camera, GraphicsSettings, Lighting, Renderer, RendererOptions, SkyDesc};
use opensh_vfs::Vfs;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [data, unit, out, rest @ ..] = &args[..] else {
        anyhow::bail!("usage: texture_detail <data root> <unit .dat> <out dir> [distance m]");
    };
    let distance: f32 = rest.first().map_or(Ok(6.0), |d| d.parse())?;
    let out = PathBuf::from(out);
    std::fs::create_dir_all(&out)?;
    let vfs = Vfs::new([data])?;
    let mut cache = AssetCache::new();
    let loaded =
        opensh_app::scene::load_unit_scene(&vfs, &mut cache, unit, &UnitOptions::default())?;
    let mut renderer = Renderer::new(RendererOptions::default())?;
    let scene = renderer
        .upload_scene(&loaded.scene)
        .context("uploading the unit")?;
    let b = scene.bounds;
    let c = b.center();
    // Beside the hull, a little above the waterline, looking at the side forward of the
    // middle (models are built bow towards −Z).
    let target = Vec3::new(
        b.max.x * 0.6,
        c.y.max(0.5),
        c.z - (b.max.z - b.min.z) * 0.12,
    );
    let eye = target + Vec3::new(distance, distance * 0.35, distance * 0.45);
    let camera = Camera::look_at(eye, target, 50f32.to_radians(), 0.1, 5000.0);
    let sun = Vec3::new(0.6, 0.55, 0.3).normalize();
    let frame = opensh_render::FrameDesc {
        lighting: Lighting::daylight(sun, SkyDesc::default()),
        ..scene.frame(camera)
    };
    let (w, h) = (1920, 1080);
    let cases = [
        ("off", 0.0, 0.0),
        ("sharpen", 0.5, 0.0),
        ("detail", 0.0, 1.0),
        ("both", 0.5, 1.0),
    ];
    renderer.set_gpu_timing(true);
    for (name, sharpen, detail) in cases {
        renderer.set_graphics(GraphicsSettings {
            sharpen,
            surface_detail: detail,
            ..Default::default()
        });
        // Let the auto-exposure settle, then time.
        let mut forward = Vec::new();
        let mut last = Vec::new();
        let mut image = None;
        for i in 0..40 {
            let img = renderer.render_image(&frame, w, h)?;
            if let Some(t) = renderer.gpu_times().filter(|_| i >= 8) {
                forward.push(t.passes[2]);
                last.push(t.passes[8]);
            }
            image = Some(img);
        }
        forward.sort_by(f32::total_cmp);
        last.sort_by(f32::total_cmp);
        let median = |v: &[f32]| v.get(v.len() / 2).copied().unwrap_or(f32::NAN);
        println!(
            "{name:<8} forward {:.3} ms, tonemap+compose {:.3} ms (median GPU)",
            median(&forward),
            median(&last)
        );
        let path = out.join(format!("hull_{name}.png"));
        opensh_app::image_io::save_image(&path, &image.expect("rendered"))?;
    }
    Ok(())
}
