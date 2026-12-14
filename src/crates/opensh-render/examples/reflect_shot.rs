//! Headless screenshots of the sea's reflections of hulls (`documentation/rendering/reflections.md`):
//! a few ship-like hulls (hull, superstructure, funnel, mast) at 120 m to 1.5 km on a sea
//! at 3 and 8 m/s, noon and low sun, eye at 3 m and 12 m, each with reflections off, low
//! and high. Writes PNGs (transient comparison images) to the given folder.
//!
//! `cd src && cargo run --release -p opensh-render --example reflect_shot -- ../tools/local/reflect`

use std::path::PathBuf;

use glam::{DVec2, Mat4, Quat, Vec3, Vec4};
use opensh_ocean::{OceanParams, SeaState, WaveField};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::primitives::cuboid;
use opensh_render::sky::sun_direction;
use opensh_render::{
    GraphicsSettings, Lighting, MaterialDesc, OceanCascade, OceanFrame, Reflections, Renderer,
    RendererOptions, SceneDesc, SkyDesc,
};

#[path = "support/png.rs"]
mod png;
use png::write_png;

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;

/// A ship-like hull of length `len` at `at` turned by `yaw`: hull (7 m above the sea, 5 m
/// below), a superstructure, a funnel and a mast.
fn ship(s: &mut SceneDesc, len: f32, at: Vec3, yaw: f32, colour: Vec4) {
    let hull_mat = s.add_material(MaterialDesc {
        base_color_factor: colour,
        roughness: 0.7,
        ..Default::default()
    });
    let white = s.add_material(MaterialDesc {
        base_color_factor: Vec4::new(0.75, 0.74, 0.7, 1.0),
        roughness: 0.6,
        ..Default::default()
    });
    let dark = s.add_material(MaterialDesc {
        base_color_factor: Vec4::new(0.08, 0.08, 0.08, 1.0),
        roughness: 0.6,
        ..Default::default()
    });
    let pose = Mat4::from_rotation_translation(Quat::from_rotation_y(yaw), at);
    let parts = [
        (
            Vec3::new(len * 0.07, 6.0, len * 0.5),
            Vec3::new(0.0, 1.0, 0.0),
            hull_mat,
        ),
        (
            Vec3::new(len * 0.05, 3.0, len * 0.1),
            Vec3::new(0.0, 10.0, 0.0),
            white,
        ),
        (
            Vec3::new(1.5, 4.0, 1.5),
            Vec3::new(0.0, 15.0, -len * 0.1),
            dark,
        ),
        (
            Vec3::new(0.3, 9.0, 0.3),
            Vec3::new(0.0, 16.0, len * 0.3),
            dark,
        ),
    ];
    for (half, offset, mat) in parts {
        let mesh = s.add_mesh(cuboid(half));
        s.add_instance(mesh, mat, pose * Mat4::from_translation(offset));
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "../tools/local/reflect".into()),
    );
    std::fs::create_dir_all(&out)?;
    let mut r = Renderer::new(RendererOptions::default())?;
    let mut desc = SceneDesc::default();
    ship(
        &mut desc,
        70.0,
        Vec3::new(-15.0, 0.0, -120.0),
        1.3,
        Vec4::new(0.3, 0.32, 0.34, 1.0),
    );
    ship(
        &mut desc,
        120.0,
        Vec3::new(140.0, 0.0, -420.0),
        0.4,
        Vec4::new(0.25, 0.12, 0.08, 1.0),
    );
    ship(
        &mut desc,
        140.0,
        Vec3::new(-300.0, 0.0, -1500.0),
        1.6,
        Vec4::new(0.2, 0.2, 0.22, 1.0),
    );
    let scene = r.upload_scene(&desc)?;
    let origin = DVec2::new(1_234_567.0, -345_678.0);
    for wind in [3.0, 8.0] {
        let field = WaveField::new(
            OceanParams::new(SeaState::wind(wind, DVec2::new(0.8, -0.6))),
            1,
        )?;
        let grids = field.evaluate(120.0, 8);
        r.set_ocean(Some(&OceanFrame {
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
        }))?;
        for (sun_name, azimuth, elevation) in [("noon", 160.0, 55.0), ("low", 200.0, 8.0)] {
            let lighting =
                Lighting::daylight(sun_direction(azimuth, elevation), SkyDesc::default());
            for height in [3.0f32, 12.0] {
                let eye = Vec3::new(0.0, height, 0.0);
                let target = Vec3::new(0.0, 2.0, -200.0);
                let camera = Camera::look_at(eye, target, DEFAULT_FOV_Y, 0.5, 100_000.0);
                for (q, name) in [
                    (Reflections::Off, "off"),
                    (Reflections::Low, "low"),
                    (Reflections::High, "high"),
                ] {
                    r.set_graphics(GraphicsSettings {
                        reflections: q,
                        ..r.graphics()
                    });
                    let mut f = scene.frame(camera);
                    f.lighting = lighting;
                    let image = r.render_image(&f, WIDTH, HEIGHT)?;
                    let file = format!("reflect_{wind}ms_{sun_name}_{height}m_{name}.png");
                    write_png(&out.join(&file), WIDTH, HEIGHT, &image.pixels)?;
                    println!("  {file}");
                }
            }
        }
    }
    Ok(())
}
