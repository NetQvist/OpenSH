//! GPU cost of the display quality choices (`documentation/rendering/graphics.md`, "Cost"):
//! MSAA counts, FXAA and render scales at 1920×1080 on the demo scene over a wind sea, from
//! the GPU pass timer. `#[ignore]`; run with
//! `cargo test -p opensh-render --release --test it stress_graphics -- --ignored --nocapture`.
//! Skips without a GPU adapter or timestamp queries.

use opensh_render::camera::{DEFAULT_FOV_Y, Orbit};
use opensh_render::sky::sun_direction;
use opensh_render::{
    GraphicsSettings, Lighting, PostAa, RenderError, Renderer, RendererOptions, SkyDesc, demo,
};

const W: u32 = 1920;
const H: u32 = 1080;

/// Mean GPU frame time (ms) and the tonemap slot's (tonemap + compose) of `n` frames of
/// the demo scene on a wind sea (10 m/s) under the sky.
fn gpu_ms(r: &mut Renderer, settings: GraphicsSettings, n: u32) -> Option<(f32, f32)> {
    use glam::DVec2;
    use opensh_render::{OceanCascade, OceanFrame};
    r.set_graphics(settings);
    let sea = opensh_ocean::SeaState::wind(10.0, DVec2::new(0.8, -0.6));
    let field = opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).ok()?;
    let grids = field.evaluate(60.0, 8);
    let ocean = OceanFrame {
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
        origin: DVec2::new(1.0e6, 2.0e5),
        sea_level: 0.0,
        wind_speed: 10.0,
    };
    r.set_ocean(Some(&ocean)).ok()?;
    let mut scene = demo::demo_scene();
    scene.lighting = Lighting::daylight(sun_direction(135.0, 40.0), SkyDesc::default());
    let up = r.upload_scene(&scene).ok()?;
    let cam = Orbit::frame(up.bounds, 0.3, 0.15, DEFAULT_FOV_Y, W as f32 / H as f32)
        .camera(up.bounds.radius());
    let frame = up.frame(cam);
    for _ in 0..5 {
        r.render_image(&frame, W, H).ok()?;
    }
    let (mut total, mut last, mut k) = (0.0, 0.0, 0);
    for _ in 0..n {
        r.render_image(&frame, W, H).ok()?;
        if let Some(t) = r.gpu_times() {
            total += t.total;
            last += t.passes[7];
            k += 1;
        }
    }
    (k > 0).then(|| (total / k as f32, last / k as f32))
}

#[test]
#[ignore]
fn stress_graphics_aa_and_scale_cost() {
    for samples in [1, 2, 4, 8] {
        let mut r = match Renderer::new(RendererOptions {
            msaa_samples: samples,
            ..Default::default()
        }) {
            Ok(r) => r,
            Err(RenderError::NoAdapter(why)) => {
                eprintln!("skipping: {why}");
                return;
            }
            Err(e) => panic!("{e}"),
        };
        if r.msaa_samples() != samples {
            eprintln!("MSAA {samples}x: not supported");
            continue;
        }
        if !r.set_gpu_timing(true) {
            eprintln!("skipping: no timestamp queries");
            return;
        }
        let d = GraphicsSettings::default();
        let mut cases = vec![("direct", d)];
        if samples == 1 || samples == 4 {
            cases.extend([
                (
                    "FXAA",
                    GraphicsSettings {
                        post_aa: PostAa::Fxaa,
                        ..d
                    },
                ),
                (
                    "scale 50%",
                    GraphicsSettings {
                        render_scale: 0.5,
                        ..d
                    },
                ),
                (
                    "scale 75%",
                    GraphicsSettings {
                        render_scale: 0.75,
                        ..d
                    },
                ),
                (
                    "scale 150%",
                    GraphicsSettings {
                        render_scale: 1.5,
                        ..d
                    },
                ),
                (
                    "scale 200%",
                    GraphicsSettings {
                        render_scale: 2.0,
                        ..d
                    },
                ),
            ]);
        }
        for (name, s) in cases {
            // The best of three runs (GPU clocks wander).
            let best = (0..3)
                .filter_map(|_| gpu_ms(&mut r, s, 60))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((total, last)) = best {
                eprintln!(
                    "{W}x{H} MSAA {samples}x, {name:>10}: GPU {total:.3} ms (tonemap+compose {last:.3} ms)"
                );
            }
        }
    }
}
