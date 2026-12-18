//! Headless stills of the lingering foam (`documentation/rendering/ocean/lingering-foam.md`):
//! a 67 m hull runs north at 8 m/s past a camera 30 m up, two water columns go off beside
//! its track, whitecaps break at 10 m/s; a minute of frames at 10 a second, then the last
//! frame is written. `--off` turns the lingering foam off (the same frames as before it).
//! Transient comparison images (PNG) into the given folder.
//!
//! `cd src && cargo run --release -p opensh-render --example linger_shot -- ../tools/local/look [--off]`

use std::path::PathBuf;

use glam::{DVec2, Mat4, Quat, Vec2, Vec3, Vec4};
use opensh_ocean::{OceanParams, SeaState, WaveField};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::primitives::cuboid;
use opensh_render::sky::sun_direction;
use opensh_render::{
    EffectsFrame, Lighting, MaterialDesc, OceanCascade, OceanFrame, PointEffect, PointEffectKind,
    Renderer, RendererOptions, SceneDesc, SkyDesc, TrailPoint, Wake, WakeKind, WhitecapFoam,
};

#[path = "support/png.rs"]
mod png;
use png::write_png;

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const SPEED: f32 = 8.0;
const STEP: f64 = 0.1;
const SECONDS: f64 = 60.0;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "../tools/local/look".into()));
    let off = args.any(|a| a == "--off");
    std::fs::create_dir_all(&out)?;
    let mut r = Renderer::new(RendererOptions::default())?;
    if off {
        r.set_graphics(opensh_render::GraphicsSettings {
            lingering_foam: false,
            ..r.graphics()
        });
    }
    // The stock set's whitecap foam rates (`EnvSim.SeaFoam`).
    r.set_whitecap_foam(WhitecapFoam {
        rise: 1.2,
        fall: 0.4,
        ..Default::default()
    });
    let mut desc = SceneDesc::default();
    let hull = desc.add_mesh(cuboid(Vec3::new(4.5, 4.5, 33.5)));
    let grey = desc.add_material(MaterialDesc {
        base_color_factor: Vec4::new(0.35, 0.36, 0.38, 1.0),
        roughness: 0.7,
        ..Default::default()
    });
    desc.add_instance(hull, grey, Mat4::IDENTITY);
    let scene = r.upload_scene(&desc)?;
    let lighting = Lighting::daylight(sun_direction(200.0, 30.0), SkyDesc::default());
    let camera = Camera::look_at(
        Vec3::new(70.0, 30.0, -120.0),
        Vec3::new(0.0, 0.0, -150.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    let field = WaveField::new(
        OceanParams::new(SeaState::wind(10.0, DVec2::new(0.8, -0.6))),
        1,
    )?;
    let wind = Vec3::new(8.0, 0.0, -6.0);
    let mut last = None;
    let steps = (SECONDS / STEP).round() as u32;
    for k in 0..=steps {
        let t = f64::from(k) * STEP;
        let grids = field.evaluate(100.0 + t, 8);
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
            origin: DVec2::new(1_234_567.0, -345_678.0),
            sea_level: 0.0,
            wind_speed: 10.0,
        }))?;
        // The hull runs north (−Z) from 150 m south of the camera's view.
        let bow = Vec3::new(0.0, 0.0, 120.0 - SPEED * t as f32);
        let centre = bow + Vec3::new(0.0, 1.0, 33.5);
        let trail: Vec<TrailPoint> = (0..60)
            .map(|i| i as f32)
            .filter(|&a| f64::from(a) <= t)
            .map(|a| TrailPoint {
                position: Vec2::new(0.0, centre.z + SPEED * a),
                age: a,
                heading: 0.0,
            })
            .collect();
        let wakes = [Wake {
            position: bow,
            heading: 0.0,
            speed: SPEED,
            beam: 9.0,
            length: 67.0,
            kind: WakeKind::Hull,
            hull_strip: None,
            bow_spray: None,
            run: f64::from(SPEED) * t,
            trail: &trail,
        }];
        // Two columns beside the track, at 8 s and 14 s.
        let points: Vec<PointEffect> = [
            (8.0, Vec3::new(-35.0, 0.0, -140.0)),
            (14.0, Vec3::new(30.0, 0.0, -190.0)),
        ]
        .iter()
        .filter(|(at, _)| t >= *at && t - at < 26.0)
        .map(|&(at, position)| PointEffect {
            kind: PointEffectKind::WaterColumn,
            position,
            age: (t - at) as f32,
            strength: 1.0,
            seed: at as u32,
        })
        .collect();
        r.set_effects(Some(&EffectsFrame {
            time: t,
            wind,
            wakes: &wakes,
            points: &points,
            ..Default::default()
        }));
        let mut instances = scene.instances.clone();
        for i in &mut instances {
            i.transform = Mat4::from_rotation_translation(Quat::IDENTITY, centre);
        }
        let frame = opensh_render::FrameDesc {
            lighting,
            instances: &instances,
            ..scene.frame(camera)
        };
        last = Some(r.render_image(&frame, WIDTH, HEIGHT)?);
    }
    let image = last.expect("frames rendered");
    let name = if off {
        "linger_off.png"
    } else {
        "linger_on.png"
    };
    write_png(&out.join(name), WIDTH, HEIGHT, &image.pixels)?;
    println!("wrote {}", out.join(name).display());
    Ok(())
}
