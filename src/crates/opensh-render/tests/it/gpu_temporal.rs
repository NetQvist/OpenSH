//! Temporal anti-aliasing, upscaling, motion blur and the live MSAA count
//! (`documentation/rendering/temporal.md`, `documentation/rendering/graphics.md`) on
//! headless frames of the demo scene. Skips without a GPU adapter.

use glam::{Mat4, Vec3, Vec4};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y, Orbit};
use opensh_render::exposure::ExposureSettings;
use opensh_render::primitives::{cuboid, quad};
use opensh_render::{
    FrameDesc, GraphicsSettings, Lighting, MaterialDesc, PostAa, RenderError, Renderer,
    RendererOptions, RgbaImage, SceneDesc, SecondaryView, UploadedScene, Upscaling, demo,
};

const W: u32 = 160;
const H: u32 = 120;

fn renderer(samples: u32) -> Option<Renderer> {
    match Renderer::new(RendererOptions {
        msaa_samples: samples,
        ..Default::default()
    }) {
        Ok(mut r) => {
            r.set_exposure_settings(ExposureSettings::MANUAL);
            Some(r)
        }
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping GPU test: {why}");
            None
        }
        Err(e) => panic!("renderer setup failed: {e}"),
    }
}

/// Mean absolute channel difference (RGB) of two images.
fn mad(a: &RgbaImage, b: &RgbaImage) -> f64 {
    let (mut sum, mut n) = (0.0, 0.0);
    for (x, y) in a.pixels.chunks_exact(4).zip(b.pixels.chunks_exact(4)) {
        for c in 0..3 {
            sum += f64::from(x[c].abs_diff(y[c]));
            n += 1.0;
        }
    }
    sum / n
}

/// With `OPENSH_GFX_SHOTS` set, writes `img` as a binary PPM to `tools/local/gfx/` (local
/// only) for looking at.
pub(crate) fn shot(name: &str, img: &RgbaImage) {
    if std::env::var_os("OPENSH_GFX_SHOTS").is_none() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tools/local/gfx");
    let _ = std::fs::create_dir_all(&dir);
    let mut out = format!("P6\n{} {}\n255\n", img.width, img.height).into_bytes();
    for p in img.pixels.chunks_exact(4) {
        out.extend_from_slice(&p[..3]);
    }
    let _ = std::fs::write(dir.join(format!("{name}.ppm")), out);
}

fn mean(a: &RgbaImage) -> f64 {
    a.pixels.iter().map(|&v| f64::from(v)).sum::<f64>() / a.pixels.len() as f64
}

fn scene(r: &mut Renderer) -> (UploadedScene, Camera) {
    let scene = r.upload_scene(&demo::demo_scene()).unwrap();
    let cam = Orbit::frame(scene.bounds, 0.3, 0.5, DEFAULT_FOV_Y, W as f32 / H as f32)
        .camera(scene.bounds.radius());
    (scene, cam)
}

/// `n` frames, the last returned.
fn frames(r: &mut Renderer, frame: &FrameDesc<'_>, n: u32) -> RgbaImage {
    for _ in 1..n {
        r.render_image(frame, W, H).unwrap();
    }
    r.render_image(frame, W, H).unwrap()
}

/// Thin untextured bars at many angles over a plain ground (geometric edges only: a
/// supersampled picture at twice the size samples no finer texture levels), the camera
/// close; `shift` moves the bars sideways (metres).
fn bars(shift: f32) -> SceneDesc {
    let mut s = SceneDesc {
        lighting: Lighting::default(),
        ..Default::default()
    };
    let ground = s.add_mesh(quad(Vec3::ZERO, Vec3::X * 6.0, -Vec3::Z * 6.0, 1.0));
    let grey = s.add_material(MaterialDesc {
        label: "ground".into(),
        base_color_factor: Vec4::new(0.35, 0.35, 0.33, 1.0),
        ..Default::default()
    });
    s.add_instance(ground, grey, Mat4::IDENTITY);
    let bar = s.add_mesh(cuboid(Vec3::new(0.03, 1.2, 0.03)));
    let colours = [
        Vec4::new(0.9, 0.9, 0.85, 1.0),
        Vec4::new(0.05, 0.05, 0.06, 1.0),
        Vec4::new(0.8, 0.2, 0.1, 1.0),
    ];
    let mats: Vec<usize> = colours
        .iter()
        .map(|&c| {
            s.add_material(MaterialDesc {
                label: "bar".into(),
                base_color_factor: c,
                ..Default::default()
            })
        })
        .collect();
    for i in 0..15 {
        let t = i as f32;
        let at = Vec3::new(-2.1 + 0.3 * t + shift, 1.0, -0.5 + 0.13 * (t % 4.0));
        let tilt = Mat4::from_rotation_z(-1.2 + 0.17 * t) * Mat4::from_rotation_x(0.1 * t);
        s.add_instance(bar, mats[i % 3], Mat4::from_translation(at) * tilt);
    }
    s
}

fn bars_camera() -> Camera {
    Camera::look_at(
        Vec3::new(0.0, 1.4, 4.2),
        Vec3::new(0.0, 1.0, 0.0),
        0.8,
        0.1,
        100.0,
    )
}

#[test]
fn gpu_temporal_taa_and_upscaling_converge_to_the_supersampled_picture() {
    let Some(mut r) = renderer(1) else { return };
    let scene = r.upload_scene(&bars(0.0)).unwrap();
    let frame = scene.frame(bars_camera());
    let d = r.graphics();
    let aliased = r.render_image(&frame, W, H).unwrap();
    // The reference: 4× MSAA at twice the size per axis (16 samples per pixel).
    r.set_msaa_samples(4);
    r.set_graphics(GraphicsSettings {
        render_scale: 2.0,
        ..d
    });
    let reference = r.render_image(&frame, W, H).unwrap();
    r.set_msaa_samples(1);
    r.set_graphics(GraphicsSettings {
        post_aa: PostAa::Taa,
        ..d
    });
    let taa = frames(&mut r, &frame, 32);
    r.set_graphics(GraphicsSettings {
        upscaling: Upscaling::Quality,
        ..d
    });
    let quality = frames(&mut r, &frame, 64);
    let (e_none, e_taa, e_up) = (
        mad(&aliased, &reference),
        mad(&taa, &reference),
        mad(&quality, &reference),
    );
    eprintln!("error to the reference: none {e_none:.3}, TAA {e_taa:.3}, quality {e_up:.3}");
    for (name, img) in [
        ("aa_none", &aliased),
        ("aa_reference", &reference),
        ("aa_taa", &taa),
        ("aa_quality", &quality),
    ] {
        shot(name, img);
    }
    assert!(e_taa < 0.5 * e_none, "TAA {e_taa} vs none {e_none}");
    // Upscaled from 44 % of the pixels: no worse than drawing every pixel without AA.
    assert!(e_up < e_none, "upscaled {e_up} vs none {e_none}");
}

#[test]
fn gpu_temporal_moving_objects_do_not_ghost() {
    let Some(mut r) = renderer(1) else { return };
    let d = r.graphics();
    r.set_graphics(GraphicsSettings {
        post_aa: PostAa::Taa,
        ..d
    });
    // The bars slide 2 cm a frame for 24 frames (about a pixel a frame); the last frame
    // against the same scene drawn still for as long.
    let scene = r.upload_scene(&bars(0.0)).unwrap();
    let cam = bars_camera();
    let at = |k: u32| {
        let mut s = scene.clone();
        // The bars (every instance but the ground) slide along x.
        for inst in s.instances.iter_mut().skip(1) {
            inst.transform = Mat4::from_translation(Vec3::X * 0.02 * k as f32) * inst.transform;
        }
        s
    };
    let mut last = None;
    for k in 0..24 {
        last = Some(r.render_image(&at(k).frame(cam), W, H).unwrap());
    }
    let moving = last.unwrap();
    r.reset_temporal();
    let end = at(23);
    let still = frames(&mut r, &end.frame(cam), 24);
    r.set_graphics(d);
    let aliased = r.render_image(&end.frame(cam), W, H).unwrap();
    let (e_moving, e_none) = (mad(&moving, &still), mad(&aliased, &still));
    eprintln!("moving vs still TAA: {e_moving:.3} (no AA vs still: {e_none:.3})");
    shot("aa_moving", &moving);
    shot("aa_still", &still);
    assert!(e_moving < e_none, "ghosting: {e_moving} vs {e_none}");
}

#[test]
fn gpu_temporal_off_is_pixel_identical_and_motion_blur_follows_the_camera() {
    let Some(mut r) = renderer(4) else { return };
    let (scene, cam) = scene(&mut r);
    let frame = scene.frame(cam);
    let d = r.graphics();
    let before = r.render_image(&frame, W, H).unwrap();
    r.set_graphics(GraphicsSettings {
        post_aa: PostAa::Taa,
        motion_blur: 1.0,
        ..d
    });
    frames(&mut r, &frame, 4);
    r.set_graphics(d);
    let after = r.render_image(&frame, W, H).unwrap();
    assert!(before == after, "off is not pixel-identical");

    // Motion blur alone: a still camera blurs nothing (the compose pass's 8-bit hand-over
    // changes at most a step); a turning camera smears the picture.
    let blur = GraphicsSettings {
        motion_blur: 1.0,
        ..d
    };
    r.set_graphics(blur);
    let still = frames(&mut r, &frame, 2);
    let max = before
        .pixels
        .iter()
        .zip(&still.pixels)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0);
    assert!(max <= 3, "still camera blurs by {max}");
    let turned = |yaw: f32| {
        let mut c = cam;
        c.rotation = glam::Quat::from_rotation_y(yaw) * c.rotation;
        c
    };
    r.render_image(&scene.frame(turned(0.0)), W, H).unwrap();
    let moving = r.render_image(&scene.frame(turned(0.05)), W, H).unwrap();
    r.set_graphics(d);
    let sharp = r.render_image(&scene.frame(turned(0.05)), W, H).unwrap();
    shot("blur_turn", &moving);
    shot("blur_sharp", &sharp);
    let smear = mad(&moving, &sharp);
    eprintln!("motion blur over a 3° turn: {smear:.3}");
    assert!(smear > 0.3, "a turning camera is not blurred ({smear})");
}

#[test]
fn gpu_temporal_msaa_switches_live_with_the_secondary_view() {
    let Some(mut r) = renderer(4) else { return };
    let (scene, cam) = scene(&mut r);
    let frame = scene.frame(cam);
    let base = r.render_image(&frame, W, H).unwrap();
    let view = SecondaryView {
        camera: cam,
        width: 64,
        height: 48,
        world: None,
        blur: 0.0,
    };
    r.set_secondary_view(Some(view.clone())).unwrap();
    for n in r.msaa_supported() {
        assert_eq!(r.set_msaa_samples(n), n);
        assert_eq!(r.msaa_samples(), n);
        r.set_secondary_view(Some(view.clone())).unwrap();
        let img = r.render_image(&frame, W, H).unwrap();
        let shift = (mean(&img) - mean(&base)).abs();
        assert!(shift < 3.0, "MSAA {n}x shifts the mean by {shift}");
        let inset = r.read_secondary_view().unwrap().expect("a view is set");
        assert!(mean(&inset) > 5.0, "MSAA {n}x: the inset is blank");
    }
    // The inset keeps a history of its own under TAA.
    r.set_graphics(GraphicsSettings {
        post_aa: PostAa::Taa,
        ..r.graphics()
    });
    for _ in 0..4 {
        r.set_secondary_view(Some(view.clone())).unwrap();
        r.render_image(&frame, W, H).unwrap();
    }
    let inset = r.read_secondary_view().unwrap().expect("a view is set");
    assert!(mean(&inset) > 5.0, "the TAA inset is blank");
}

/// With `OPENSH_GFX_SHOTS` set, writes `img` as a PPM to `tools/local/mvec/` (local only).
fn shot_mvec(name: &str, img: &RgbaImage) {
    if std::env::var_os("OPENSH_GFX_SHOTS").is_none() {
        return;
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tools/local/mvec");
    let _ = std::fs::create_dir_all(&dir);
    let mut out = format!("P6\n{} {}\n255\n", img.width, img.height).into_bytes();
    for p in img.pixels.chunks_exact(4) {
        out.extend_from_slice(&p[..3]);
    }
    let _ = std::fs::write(dir.join(format!("{name}.ppm")), out);
}

const SEA_ORIGIN: glam::DVec2 = glam::DVec2::new(2_500_000.0, -700_000.0);
/// Seconds between the grid sets (the sea worker's pace) and between frames.
const SET_STEP: f64 = 0.1;
const FRAME_STEP: f64 = 1.0 / 30.0;

/// Grid sets of a 10 m/s sea every `SET_STEP` from 60 s, enough for `frames` frames.
fn sea_sets(r: &Renderer, frames: u32) -> Vec<std::sync::Arc<opensh_render::OceanSet>> {
    wind_sea_sets(r, frames, 10.0)
}

/// Grid sets of a sea under a `wind` (m/s) every `SET_STEP` from 60 s, for `frames` frames.
fn wind_sea_sets(
    r: &Renderer,
    frames: u32,
    wind: f32,
) -> Vec<std::sync::Arc<opensh_render::OceanSet>> {
    use opensh_render::{OceanCascade, OceanFrame, OceanSet};
    let sea = opensh_ocean::SeaState::wind(f64::from(wind), glam::DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).expect("field");
    let uploader = r.ocean_uploader();
    let count = (f64::from(frames) * FRAME_STEP / SET_STEP).ceil() as usize + 2;
    let mut sets: Vec<std::sync::Arc<OceanSet>> = Vec::new();
    for i in 0..count {
        let g = field.evaluate(60.0 + i as f64 * SET_STEP, 4);
        let frame = OceanFrame {
            cascades: g
                .cascades
                .iter()
                .map(|c| OceanCascade {
                    patch_size: c.patch_size,
                    resolution: c.resolution as u32,
                    displacement: &c.displacement,
                    derivatives: &c.derivatives,
                })
                .collect(),
            origin: SEA_ORIGIN,
            sea_level: 0.0,
            wind_speed: wind,
        };
        let set = OceanSet::build(&frame, &uploader, sets.last().map(|s| &**s)).unwrap();
        sets.push(std::sync::Arc::new(set));
    }
    sets
}

/// Shows the sea of frame `k` (time `k · FRAME_STEP` after the first set).
fn show_sea(r: &mut Renderer, sets: &[std::sync::Arc<opensh_render::OceanSet>], k: u32) {
    let t = f64::from(k) * FRAME_STEP / SET_STEP;
    let i = t.floor() as usize;
    r.set_ocean_blend(Some(opensh_render::OceanBlend {
        a: std::sync::Arc::clone(&sets[i]),
        b: std::sync::Arc::clone(&sets[i + 1]),
        w: (t - t.floor()) as f32,
        origin: SEA_ORIGIN,
        sea_level: 0.0,
    }))
    .unwrap();
}

/// 5 m above the sea, looking at it 40 m ahead, towards the low sun (glints).
fn sea_camera() -> Camera {
    Camera::look_at(
        Vec3::new(0.0, 5.0, 0.0),
        Vec3::new(8.0, 0.0, 40.0),
        0.8,
        0.5,
        100_000.0,
    )
}

fn sea_scene(r: &mut Renderer) -> UploadedScene {
    r.upload_scene(&SceneDesc {
        lighting: Lighting::daylight(
            opensh_render::sky::sun_direction(170.0, 20.0),
            opensh_render::SkyDesc::default(),
        ),
        ..Default::default()
    })
    .unwrap()
}

#[test]
fn gpu_temporal_moving_sea_keeps_its_sharpness() {
    let Some(mut r) = renderer(1) else { return };
    const N: u32 = 24;
    let sets = sea_sets(&r, N);
    let scene = sea_scene(&mut r);
    let frame = scene.frame(sea_camera());
    let d = r.graphics();
    let taa = GraphicsSettings {
        post_aa: PostAa::Taa,
        ..d
    };
    // The waves run for N frames under TAA; the last frame against the same sea held
    // still for as long (what TAA converges to), the same frame without anti-aliasing and
    // a supersampled one (finer texture levels and less unresolved roughness than the
    // others: shown for comparison only).
    r.set_graphics(taa);
    let mut moving = None;
    for k in 0..N {
        show_sea(&mut r, &sets, k);
        moving = Some(r.render_image(&frame, W, H).unwrap());
    }
    let moving = moving.unwrap();
    r.reset_temporal();
    let still = frames(&mut r, &frame, N);
    r.set_graphics(d);
    let aliased = r.render_image(&frame, W, H).unwrap();
    r.set_msaa_samples(4);
    r.set_graphics(GraphicsSettings {
        render_scale: 2.0,
        ..d
    });
    let reference = r.render_image(&frame, W, H).unwrap();
    let (e_moving, e_none) = (mad(&moving, &still), mad(&aliased, &still));
    let (r_moving, r_still, r_none) = (
        mad(&moving, &reference),
        mad(&still, &reference),
        mad(&aliased, &reference),
    );
    eprintln!(
        "sea: moving vs still TAA {e_moving:.3} (no AA {e_none:.3}); to the reference: \
         moving {r_moving:.3}, still {r_still:.3}, no AA {r_none:.3}"
    );
    for (name, img) in [
        ("sea_moving_taa", &moving),
        ("sea_still_taa", &still),
        ("sea_no_aa", &aliased),
        ("sea_reference", &reference),
    ] {
        shot_mvec(name, img);
    }
    // With the camera's motion alone it was 3 × the frame without AA (1.98 vs 0.66): the
    // history smeared the crests and glints.
    assert!(
        e_moving < 1.3 * e_none,
        "moving sea smears: {e_moving} vs {e_none}"
    );
}

#[test]
fn gpu_temporal_particle_burst_does_not_ghost() {
    use opensh_render::{EffectsFrame, PointEffect, PointEffectKind};
    let Some(mut r) = renderer(1) else { return };
    const N: u32 = 24;
    let sets = sea_sets(&r, 1);
    show_sea(&mut r, &sets, 0);
    let scene = sea_scene(&mut r);
    let cam = Camera::look_at(
        Vec3::new(0.0, 12.0, 0.0),
        Vec3::new(0.0, 10.0, -120.0),
        0.8,
        0.5,
        100_000.0,
    );
    let frame = scene.frame(cam);
    let burst = |r: &mut Renderer, k: u32| {
        let age = 0.4 + k as f32 * FRAME_STEP as f32;
        let points = [
            PointEffect {
                kind: PointEffectKind::Explosion,
                position: Vec3::new(-12.0, 4.0, -130.0),
                age,
                strength: 1.0,
                seed: 4,
            },
            PointEffect {
                kind: PointEffectKind::WaterColumn,
                position: Vec3::new(14.0, 0.0, -140.0),
                age: age + 0.3,
                strength: 0.6,
                seed: 5,
            },
        ];
        r.set_effects(Some(&EffectsFrame {
            time: 100.0 + f64::from(k) * FRAME_STEP,
            wind: Vec3::new(4.0, 0.0, 0.0),
            points: &points,
            ..Default::default()
        }));
    };
    let d = r.graphics();
    r.set_graphics(GraphicsSettings {
        post_aa: PostAa::Taa,
        ..d
    });
    let mut moving = None;
    for k in 0..N {
        burst(&mut r, k);
        moving = Some(r.render_image(&frame, W, H).unwrap());
    }
    let moving = moving.unwrap();
    r.reset_temporal();
    let still = frames(&mut r, &frame, N);
    r.set_graphics(d);
    let aliased = r.render_image(&frame, W, H).unwrap();
    let (e_moving, e_none) = (mad(&moving, &still), mad(&aliased, &still));
    eprintln!("burst: moving vs still TAA {e_moving:.3} (no AA vs still {e_none:.3})");
    for (name, img) in [
        ("burst_moving_taa", &moving),
        ("burst_still_taa", &still),
        ("burst_no_aa", &aliased),
    ] {
        shot_mvec(name, img);
    }
    assert!(
        e_moving < e_none,
        "the burst ghosts: {e_moving} vs {e_none}"
    );
}

#[test]
fn gpu_temporal_moving_shadow_does_not_trail() {
    let Some(mut r) = renderer(1) else { return };
    // A plain ground seen from above; a block above and behind the camera (out of view)
    // casts its shadow into the middle of the picture and slides 2 cm a frame.
    let mut s = SceneDesc {
        lighting: Lighting::default(),
        ..Default::default()
    };
    let ground = s.add_mesh(quad(Vec3::ZERO, Vec3::X * 20.0, -Vec3::Z * 20.0, 1.0));
    let grey = s.add_material(MaterialDesc {
        label: "ground".into(),
        base_color_factor: Vec4::new(0.6, 0.6, 0.55, 1.0),
        ..Default::default()
    });
    s.add_instance(ground, grey, Mat4::IDENTITY);
    let block = s.add_mesh(cuboid(Vec3::splat(0.5)));
    s.add_instance(
        block,
        grey,
        Mat4::from_translation(Vec3::new(-2.4, 4.0, 2.67)),
    );
    let scene = r.upload_scene(&s).unwrap();
    let cam = Camera::look_at(
        Vec3::new(0.0, 3.0, 0.0),
        Vec3::new(0.0, 0.0, -0.01),
        0.8,
        0.1,
        100.0,
    );
    let at = |k: u32| {
        let mut s = scene.clone();
        let t = &mut s.instances[1].transform;
        *t = Mat4::from_translation(Vec3::X * 0.02 * k as f32) * *t;
        s
    };
    let d = r.graphics();
    r.set_graphics(GraphicsSettings {
        post_aa: PostAa::Taa,
        ..d
    });
    let mut moving = None;
    for k in 0..24 {
        moving = Some(r.render_image(&at(k).frame(cam), W, H).unwrap());
    }
    let moving = moving.unwrap();
    r.reset_temporal();
    let end = at(23);
    let still = frames(&mut r, &end.frame(cam), 24);
    r.set_graphics(d);
    let aliased = r.render_image(&end.frame(cam), W, H).unwrap();
    let (e_moving, e_none) = (mad(&moving, &still), mad(&aliased, &still));
    eprintln!("shadow: moving vs still TAA {e_moving:.3} (no AA vs still {e_none:.3})");
    for (name, img) in [
        ("shadow_moving_taa", &moving),
        ("shadow_still_taa", &still),
        ("shadow_no_aa", &aliased),
    ] {
        shot_mvec(name, img);
    }
    assert!(
        e_moving < e_none,
        "the shadow trails: {e_moving} vs {e_none}"
    );
}

/// Whitecaps under TAA do not smear (documentation/rendering/temporal.md, "Quality"): a
/// 15 m/s sea seen downwind with the sun behind, its waves running for N frames under TAA,
/// against the same frame held still, over the whole sea and over its foam (the still
/// frame's brightest tenth). The sea's motion vectors follow the water; motion that
/// followed the crests under the foam changed nothing here (0.366 either way).
#[test]
fn gpu_temporal_moving_whitecaps_do_not_smear() {
    let Some(mut r) = renderer(1) else { return };
    const N: u32 = 24;
    let sets = wind_sea_sets(&r, N, 15.0);
    let scene = sea_scene(&mut r);
    let camera = Camera::look_at(
        Vec3::new(0.0, 6.0, 0.0),
        Vec3::new(-8.0, 0.0, -40.0),
        0.8,
        0.5,
        100_000.0,
    );
    let frame = scene.frame(camera);
    let d = r.graphics();
    r.set_graphics(GraphicsSettings {
        post_aa: PostAa::Taa,
        ..d
    });
    let mut moving = None;
    for k in 0..N {
        show_sea(&mut r, &sets, k);
        moving = Some(r.render_image(&frame, W, H).unwrap());
    }
    let moving = moving.unwrap();
    r.reset_temporal();
    let still = frames(&mut r, &frame, N);
    r.set_graphics(d);
    let aliased = r.render_image(&frame, W, H).unwrap();
    // The foam: the still frame's brightest tenth of the sea (the lower half of the frame).
    let luma =
        |p: &[u8]| 0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2]);
    let sea: Vec<usize> = (H as usize / 2 * W as usize..(W * H) as usize).collect();
    let mut bright: Vec<(f64, usize)> = sea
        .iter()
        .map(|&i| (luma(&still.pixels[4 * i..4 * i + 3]), i))
        .collect();
    bright.sort_by(|a, b| b.0.total_cmp(&a.0));
    let foam: Vec<usize> = bright[..bright.len() / 10].iter().map(|b| b.1).collect();
    let mad_at = |a: &RgbaImage, b: &RgbaImage, at: &[usize]| {
        let sum: u64 = at
            .iter()
            .flat_map(|&i| (0..3).map(move |c| 4 * i + c))
            .map(|j| u64::from(a.pixels[j].abs_diff(b.pixels[j])))
            .sum();
        sum as f64 / (3 * at.len()) as f64
    };
    let (e_moving, e_none) = (mad(&moving, &still), mad(&aliased, &still));
    let (f_moving, f_none) = (
        mad_at(&moving, &still, &foam),
        mad_at(&aliased, &still, &foam),
    );
    eprintln!(
        "whitecaps: moving vs still TAA {e_moving:.3} (no AA {e_none:.3}); on the foam \
         {f_moving:.3} (no AA {f_none:.3})"
    );
    shot_mvec("whitecaps_moving_taa", &moving);
    shot_mvec("whitecaps_still_taa", &still);
    assert!(
        f_moving < 1.5 * f_none,
        "the whitecaps smear: {f_moving} vs {f_none}"
    );
}
