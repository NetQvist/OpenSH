//! Headless ocean screenshots (`documentation/rendering/ocean/README.md`, "Ocean"): the sea from the
//! wave model at 5, 10 and 15 m/s wind, noon and low sun, eye at 10 m and 50 m, with a
//! boat-sized box in view. Writes PNGs (transient comparison images) to the given folder.
//!
//! `cd src && cargo run --release -p opensh-render --example ocean_shot -- ../tools/local/ocean`

use std::path::PathBuf;
use std::time::Instant;

use glam::{DVec2, Mat4, Quat, Vec3, Vec4};
use opensh_ocean::{OceanParams, SeaState, WaveField};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::primitives::cuboid;
use opensh_render::sky::sun_direction;
use opensh_render::{
    Lighting, MaterialDesc, OceanCascade, OceanFrame, Renderer, RendererOptions, SceneDesc, SkyDesc,
};

#[path = "support/png.rs"]
mod png;
use png::write_png;

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "../tools/local/ocean".into()),
    );
    std::fs::create_dir_all(&out)?;
    let mut r = Renderer::new(RendererOptions::default())?;
    println!(
        "adapter {:?}, MSAA {}x, ocean grids {:?}",
        r.adapter_summary().name,
        r.msaa_samples(),
        r.ocean_texture_format()
    );

    // A hull-sized box (67 m × 6 m × 9 m) floating at its waterline, 150 m ahead.
    let mut desc = SceneDesc::default();
    let hull = desc.add_mesh(cuboid(Vec3::new(3.0, 4.5, 33.5)));
    let grey = desc.add_material(MaterialDesc {
        base_color_factor: Vec4::new(0.35, 0.36, 0.38, 1.0),
        roughness: 0.7,
        ..Default::default()
    });
    desc.add_instance(
        hull,
        grey,
        Mat4::from_rotation_translation(Quat::from_rotation_y(0.6), Vec3::new(25.0, 1.0, -150.0)),
    );
    let scene = r.upload_scene(&desc)?;

    // Far from the world origin, to exercise the f64 patch reduction.
    let origin = DVec2::new(1_234_567.0, -345_678.0);
    let wind_dir = DVec2::new(0.8, -0.6);
    for wind in [5.0, 10.0, 15.0] {
        let field = WaveField::new(OceanParams::new(SeaState::wind(wind, wind_dir)), 1)?;
        let t = Instant::now();
        let grids = field.evaluate(120.0, 8);
        let fft_ms = t.elapsed().as_secs_f64() * 1e3;
        let frame = OceanFrame {
            cascades: grids
                .cascades
                .iter()
                .map(|c| OceanCascade {
                    patch_size: c.patch_size,
                    resolution: c.resolution as u32,
                    displacement: &c.displacement,
                    derivatives: &c.derivatives,
                })
                .collect(),
            origin,
            sea_level: 0.0,
            wind_speed: wind as f32,
        };
        let t = Instant::now();
        r.set_ocean(Some(&frame))?;
        let upload_ms = t.elapsed().as_secs_f64() * 1e3;
        println!("{wind} m/s: field {fft_ms:.1} ms, set_ocean (mips + upload) {upload_ms:.2} ms");

        for (sun_name, azimuth, elevation) in [("noon", 160.0, 60.0), ("low", 15.0, 8.0)] {
            let lighting =
                Lighting::daylight(sun_direction(azimuth, elevation), SkyDesc::default());
            for height in [10.0f32, 50.0] {
                let eye = Vec3::new(0.0, height, 0.0);
                let ahead = Vec3::new(0.0, 0.0, -1.0);
                let pitch = -(height / 400.0).atan() - 0.02;
                let target = eye + ahead + Vec3::Y * pitch.tan();
                let camera = Camera::look_at(eye, target, DEFAULT_FOV_Y, 0.5, 100_000.0);
                let mut f = scene.frame(camera);
                f.lighting = lighting;
                let image = r.render_image(&f, WIDTH, HEIGHT)?;
                let name = format!("sea_{wind}ms_{sun_name}_{height}m.png");
                write_png(&out.join(&name), WIDTH, HEIGHT, &image.pixels)?;
                println!("  {name}");
            }
        }
    }
    Ok(())
}
