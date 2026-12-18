//! The sea from grid sets prepared off the render thread and blended on the GPU
//! (`documentation/rendering/ocean/grids.md`, "Upload") looks like the sea from the same grids
//! blended and prepared on the CPU (the path every frame took before).

use crate::common::renderer;
use std::sync::Arc;

use glam::{DVec2, Vec3};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::sky::sun_direction;
use opensh_render::{
    Lighting, OceanBlend, OceanCascade, OceanFrame, OceanSet, Renderer, RgbaImage, SceneDesc,
    SkyDesc,
};

const ORIGIN: DVec2 = DVec2::new(2_500_000.0, -700_000.0);
const WIND: f64 = 11.0;

fn frame(grids: &opensh_ocean::FieldGrids) -> OceanFrame<'_> {
    OceanFrame {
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
        origin: ORIGIN,
        sea_level: 0.0,
        wind_speed: WIND as f32,
    }
}

/// `a·(1 − w) + b·w` of every texel (what the window blended on the CPU each frame).
fn cpu_blend(
    a: &opensh_ocean::FieldGrids,
    b: &opensh_ocean::FieldGrids,
    w: f32,
) -> opensh_ocean::FieldGrids {
    let mut out = a.clone();
    for ((o, x), y) in out.cascades.iter_mut().zip(&a.cascades).zip(&b.cascades) {
        for (dst, (p, q)) in [
            (&mut o.displacement, (&x.displacement, &y.displacement)),
            (&mut o.derivatives, (&x.derivatives, &y.derivatives)),
        ] {
            for ((t, p), q) in dst.iter_mut().zip(p).zip(q) {
                *t = std::array::from_fn(|k| p[k] + (q[k] - p[k]) * w);
            }
        }
    }
    out
}

/// Largest channel difference and mean difference (sRGB levels).
fn compare(a: &RgbaImage, b: &RgbaImage) -> (u8, f64) {
    let (mut max, mut sum) = (0u8, 0u64);
    for y in 0..a.height {
        for x in 0..a.width {
            let (p, q) = (a.pixel(x, y), b.pixel(x, y));
            for i in 0..3 {
                let d = p[i].abs_diff(q[i]);
                max = max.max(d);
                sum += u64::from(d);
            }
        }
    }
    (max, sum as f64 / f64::from(3 * a.width * a.height))
}

#[test]
fn gpu_ocean_blend_matches_the_cpu_blend() {
    let Some(mut r) = renderer() else { return };
    let sea = opensh_ocean::SeaState::wind(WIND, DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).expect("field");
    // Two sets a frame-pacing lead apart, as the window's worker makes them.
    let (ga, gb) = (field.evaluate(60.0, 4), field.evaluate(60.12, 4));
    // Built on another thread, as the window's sea worker does.
    let uploader = r.ocean_uploader();
    let (sa, sb) = std::thread::scope(|s| {
        s.spawn(|| {
            let sa = Arc::new(OceanSet::build(&frame(&ga), &uploader, None).unwrap());
            let sb = Arc::new(OceanSet::build(&frame(&gb), &uploader, Some(&sa)).unwrap());
            (sa, sb)
        })
        .join()
        .unwrap()
    });
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun_direction(160.0, 35.0), SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    let (w, h) = (320, 180);
    let views = [(12.0f32, -25.0f32), (4.0, -4.0)];
    let render = |r: &mut Renderer| -> Vec<RgbaImage> {
        views
            .iter()
            .map(|&(eye, pitch)| {
                let (s, c) = pitch.to_radians().sin_cos();
                let cam = Camera::look_at(
                    Vec3::new(0.0, eye, 0.0),
                    Vec3::new(30.0 * c, eye + 100.0 * s, -100.0 * c),
                    DEFAULT_FOV_Y,
                    0.5,
                    100_000.0,
                );
                r.render_image(&scene.frame(cam), w, h).unwrap()
            })
            .collect()
    };
    // One set alone: byte for byte the CPU-prepared frame.
    r.set_ocean(Some(&frame(&ga))).unwrap();
    let cpu = render(&mut r);
    let first = cpu.clone();
    r.set_ocean_blend(Some(OceanBlend::single(Arc::clone(&sa), ORIGIN, 0.0)))
        .unwrap();
    assert_eq!(cpu, render(&mut r), "one set differs from the CPU path");
    // Blends: within rounding of the CPU blend (the sets' mips blended instead of the
    // blend's mips; the variances from the sets' moments).
    for weight in [0.35f32, 0.8] {
        let blended = cpu_blend(&ga, &gb, weight);
        r.set_ocean(Some(&frame(&blended))).unwrap();
        let cpu = render(&mut r);
        r.set_ocean_blend(Some(OceanBlend {
            a: Arc::clone(&sa),
            b: Arc::clone(&sb),
            w: weight,
            origin: ORIGIN,
            sea_level: 0.0,
        }))
        .unwrap();
        let gpu = render(&mut r);
        for (i, (c, g)) in cpu.iter().zip(&gpu).enumerate() {
            let (max, mean) = compare(c, g);
            eprintln!("w {weight}, view {i}: max {max}, mean {mean:.4}");
            assert!(
                max <= 1 && mean < 0.01,
                "w {weight}, view {i}: max {max} levels, mean {mean}"
            );
        }
    }
    // The buffers of dropped sets are filled again for later ones (`ocean::set::SetPool`),
    // and the upload buffers come back mapped after their copies (`ocean::set::Staging`):
    // a set built into buffers that held other grids shows exactly its own.
    let other = OceanSet::build(&frame(&gb), &uploader, None).unwrap();
    drop(other);
    let again = Arc::new(OceanSet::build(&frame(&ga), &uploader, None).unwrap());
    r.set_ocean_blend(Some(OceanBlend::single(again, ORIGIN, 0.0)))
        .unwrap();
    assert_eq!(first, render(&mut r), "a set in a reused buffer differs");
}

#[test]
fn gpu_hidden_world_draws_only_the_interface() {
    // A full-screen page over the view (a map): no 3D passes, the frame is the interface
    // over black (none here); shown again, the frame is as before.
    let Some(mut r) = renderer() else { return };
    let sea = opensh_ocean::SeaState::wind(WIND, DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).expect("field");
    let grids = field.evaluate(60.0, 4);
    r.set_ocean(Some(&frame(&grids))).unwrap();
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun_direction(160.0, 35.0), SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    let cam = Camera::look_at(
        Vec3::new(0.0, 10.0, 0.0),
        Vec3::new(0.0, 0.0, -100.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    let shown = r.render_image(&scene.frame(cam), 96, 54).unwrap();
    assert!(r.last_frame_stats().ocean_triangles > 0);
    r.set_world_hidden(true);
    let hidden = r.render_image(&scene.frame(cam), 96, 54).unwrap();
    let stats = r.last_frame_stats();
    assert_eq!((stats.draw_calls, stats.triangles), (0, 0));
    assert!(hidden.pixels.chunks_exact(4).all(|p| p[..3] == [0, 0, 0]));
    r.set_world_hidden(false);
    assert_eq!(shown, r.render_image(&scene.frame(cam), 96, 54).unwrap());
}

#[test]
fn gpu_whitecap_foam_lingers_after_the_folds() {
    // The foam history (`documentation/rendering/ocean/shading.md`, "Foam rise and fade"): its step
    // runs between frames on the effects clock; the first frame starts from the folds, so
    // it shows what the folds alone show, and later steps keep a picture.
    // The lingering foam (ours, on by default) adds its own residue; off here, it has its
    // own test below.
    let Some(mut r) = renderer() else { return };
    r.set_graphics(opensh_render::GraphicsSettings {
        lingering_foam: false,
        ..r.graphics()
    });
    let sea = opensh_ocean::SeaState::wind(WIND, DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).expect("field");
    let (ga, gb) = (field.evaluate(60.0, 4), field.evaluate(61.0, 4));
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun_direction(160.0, 35.0), SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    let cam = Camera::look_at(
        Vec3::new(0.0, 12.0, 0.0),
        Vec3::new(30.0, -30.0, -100.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    let shot = |r: &mut Renderer, grids: &opensh_ocean::FieldGrids, time: f64| {
        r.set_ocean(Some(&frame(grids))).unwrap();
        r.set_effects(Some(&opensh_render::EffectsFrame {
            time,
            ..Default::default()
        }));
        r.render_image(&scene.frame(cam), 160, 90).unwrap()
    };
    let instant = shot(&mut r, &ga, 0.0);
    r.set_whitecap_foam(opensh_render::WhitecapFoam {
        rise: 1.2,
        fall: 0.4,
        ..Default::default()
    });
    assert_eq!(
        instant,
        shot(&mut r, &ga, 1.0),
        "a fresh history adds nothing"
    );
    // A second on (stock's rates): the foam of the folds passed still shows (lighter).
    let later = shot(&mut r, &gb, 2.0);
    r.set_whitecap_foam(opensh_render::WhitecapFoam::default());
    let folds_alone = shot(&mut r, &gb, 2.0);
    // The sum of the sea's pixel values: whitecap foam is lighter than the water under it.
    let bright = |img: &RgbaImage| {
        img.pixels
            .chunks_exact(4)
            .map(|p| u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]))
            .sum::<u64>()
    };
    eprintln!(
        "brightness: lingering {}, folds alone {}",
        bright(&later),
        bright(&folds_alone)
    );
    assert!(
        bright(&later) > bright(&folds_alone),
        "{} <= {}",
        bright(&later),
        bright(&folds_alone)
    );
}

#[test]
fn gpu_lingering_foam_stays_after_a_splash() {
    // The lingering foam (`documentation/rendering/ocean/lingering-foam.md`): a water
    // column's white water stays on the sea after the effect is over, only with the
    // setting on. A light wind (few whitecaps), looking down on the splash from 25 m.
    let Some(mut r) = crate::common::renderer_manual_no_bloom() else {
        return;
    };
    let sea = opensh_ocean::SeaState::wind(4.0, DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).expect("field");
    let grids = field.evaluate(60.0, 4);
    r.set_ocean(Some(&OceanFrame {
        wind_speed: 4.0,
        ..frame(&grids)
    }))
    .unwrap();
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun_direction(160.0, 35.0), SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    let cam = Camera::look_at(
        Vec3::new(0.0, 25.0, 0.0),
        Vec3::new(0.0, 0.0, -50.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    let wind = Vec3::new(4.0, 0.0, -3.0);
    let shot = |r: &mut Renderer, time: f64, splash: bool| {
        let points = [opensh_render::PointEffect {
            kind: opensh_render::PointEffectKind::WaterColumn,
            position: Vec3::new(0.0, 0.0, -50.0),
            age: time as f32,
            strength: 1.0,
            seed: 7,
        }];
        r.set_effects(Some(&opensh_render::EffectsFrame {
            time,
            wind,
            points: if splash { &points[..] } else { &[] },
            ..Default::default()
        }));
        r.render_image(&scene.frame(cam), 160, 90).unwrap()
    };
    // Six seconds of the column, then its effect is gone: half a minute later its foam
    // stays.
    for k in 0..=12 {
        shot(&mut r, f64::from(k) * 0.5, true);
    }
    for t in 7..=36 {
        shot(&mut r, f64::from(t), false);
    }
    let lingering = shot(&mut r, 36.0, false);
    r.set_graphics(opensh_render::GraphicsSettings {
        lingering_foam: false,
        ..r.graphics()
    });
    let without = shot(&mut r, 36.0, false);
    // The patch round the splash (drifted a few metres with the wind): lighter.
    let patch = |img: &RgbaImage| crate::common::mean_luminance(img, 60, 30, 120, 60);
    let (a, b) = (patch(&lingering), patch(&without));
    eprintln!("patch luminance: lingering {a:.2}, without {b:.2}");
    assert!(a > b + 2.0, "{a} <= {b} + 2");
}
