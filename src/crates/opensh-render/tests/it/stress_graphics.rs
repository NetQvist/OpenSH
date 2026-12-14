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

/// Mean GPU frame time (ms) and the effects, tonemap and compose slots' (particles, motion
/// vectors, tonemap, temporal pass, compose) of `n` frames of the demo scene on a wind sea
/// (10 m/s) under the sky.
fn gpu_ms(r: &mut Renderer, settings: GraphicsSettings, n: u32) -> Option<(f32, f32)> {
    gpu_ms_at(r, settings, n, (W, H), false).map(|(t, l, _)| (t, l))
}

/// [`gpu_ms`] at a size; also the last frame's picture. With `animate` the waves run (a
/// blend of two grid sets 0.1 s apart, a new weight every frame) and an explosion's
/// particles are drawn.
fn gpu_ms_at(
    r: &mut Renderer,
    settings: GraphicsSettings,
    n: u32,
    (w, h): (u32, u32),
    animate: bool,
) -> Option<(f32, f32, opensh_render::RgbaImage)> {
    use glam::DVec2;
    use opensh_render::{OceanBlend, OceanCascade, OceanFrame, OceanSet};
    r.set_graphics(settings);
    let sea = opensh_ocean::SeaState::wind(10.0, DVec2::new(0.8, -0.6));
    let field = opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).ok()?;
    let origin = DVec2::new(1.0e6, 2.0e5);
    let uploader = r.ocean_uploader();
    let mut sets: Vec<std::sync::Arc<OceanSet>> = Vec::new();
    for t in [60.0, 60.1] {
        let grids = field.evaluate(t, 8);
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
            origin,
            sea_level: 0.0,
            wind_speed: 10.0,
        };
        let set = OceanSet::build(&ocean, &uploader, sets.last().map(|s| &**s)).ok()?;
        sets.push(std::sync::Arc::new(set));
    }
    let show = |r: &mut Renderer, i: u32| {
        let w = if animate { (i % 10) as f32 / 10.0 } else { 0.0 };
        r.set_ocean_blend(Some(OceanBlend {
            a: std::sync::Arc::clone(&sets[0]),
            b: std::sync::Arc::clone(&sets[1]),
            w,
            origin,
            sea_level: 0.0,
        }))
    };
    show(r, 0).ok()?;
    let points = [opensh_render::PointEffect {
        kind: opensh_render::PointEffectKind::Explosion,
        position: glam::Vec3::new(0.0, 6.0, -30.0),
        age: 1.0,
        strength: 1.0,
        seed: 3,
    }];
    r.set_effects(
        animate
            .then(|| opensh_render::EffectsFrame {
                time: 100.0,
                points: &points,
                ..Default::default()
            })
            .as_ref(),
    );
    let mut scene = demo::demo_scene();
    scene.lighting = Lighting::daylight(sun_direction(135.0, 40.0), SkyDesc::default());
    let up = r.upload_scene(&scene).ok()?;
    let cam = Orbit::frame(up.bounds, 0.3, 0.15, DEFAULT_FOV_Y, w as f32 / h as f32)
        .camera(up.bounds.radius());
    let frame = up.frame(cam);
    for i in 0..5 {
        show(r, i).ok()?;
        r.render_image(&frame, w, h).ok()?;
    }
    let (mut total, mut last, mut k) = (0.0, 0.0, 0);
    let mut img = None;
    for i in 0..n {
        show(r, i + 5).ok()?;
        img = Some(r.render_image(&frame, w, h).ok()?);
        if let Some(t) = r.gpu_times() {
            total += t.total;
            last += t.passes[3] + t.passes[8] + t.passes[9];
            k += 1;
        }
    }
    r.set_effects(None);
    r.release_scene(up);
    let img = img?;
    (k > 0).then(|| (total / k as f32, last / k as f32, img))
}

/// A `w`×`h` crop of `img` at (`x`, `y`), each pixel drawn 2×2 (for looking at edges).
fn crop2(
    img: &opensh_render::RgbaImage,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
) -> opensh_render::RgbaImage {
    let mut pixels = Vec::with_capacity((w * h * 16) as usize);
    for row in 0..h * 2 {
        for col in 0..w * 2 {
            pixels.extend_from_slice(&img.pixel(x + col / 2, y + row / 2));
        }
    }
    opensh_render::RgbaImage {
        width: w * 2,
        height: h * 2,
        pixels,
    }
}

#[test]
#[ignore]
fn stress_graphics_temporal_cost() {
    use opensh_render::Upscaling;
    for (w, h) in [(1920, 1080), (2560, 1440)] {
        for samples in [4, 1] {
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
            if !r.set_gpu_timing(true) {
                eprintln!("skipping: no timestamp queries");
                return;
            }
            let d = GraphicsSettings::default();
            let taa = GraphicsSettings {
                post_aa: PostAa::Taa,
                ..d
            };
            let up = |u| GraphicsSettings { upscaling: u, ..d };
            let mut cases = vec![
                ("direct", d),
                ("TAA", taa),
                (
                    "TAA+blur",
                    GraphicsSettings {
                        motion_blur: 1.0,
                        ..taa
                    },
                ),
                (
                    "blur",
                    GraphicsSettings {
                        motion_blur: 1.0,
                        ..d
                    },
                ),
            ];
            if samples == 1 {
                cases.extend([
                    (
                        "FXAA",
                        GraphicsSettings {
                            post_aa: PostAa::Fxaa,
                            ..d
                        },
                    ),
                    ("quality", up(Upscaling::Quality)),
                    ("balanced", up(Upscaling::Balanced)),
                    ("performance", up(Upscaling::Performance)),
                ]);
            }
            for (name, s) in cases {
                let mut best: Option<(f32, f32)> = None;
                for _ in 0..3 {
                    if let Some((total, last, img)) = gpu_ms_at(&mut r, s, 60, (w, h), true) {
                        if best.is_none_or(|b| total < b.0) {
                            best = Some((total, last));
                        }
                        if w == 1920 {
                            let tag = name.replace('+', "_");
                            crate::gpu_temporal::shot(
                                &format!("sea_msaa{samples}_{tag}"),
                                &crop2(&img, 760, 420, 400, 240),
                            );
                        }
                    }
                }
                if let Some((total, last)) = best {
                    eprintln!(
                        "{w}x{h} MSAA {samples}x, {name:>11}: GPU {total:.3} ms (effects+tonemap+compose {last:.3} ms)"
                    );
                }
            }
        }
    }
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
                    "{W}x{H} MSAA {samples}x, {name:>10}: GPU {total:.3} ms (effects+tonemap+compose {last:.3} ms)"
                );
            }
        }
    }
}
