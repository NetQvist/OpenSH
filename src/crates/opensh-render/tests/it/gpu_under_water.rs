//! The surface from below and the sun shafts (documentation/rendering/under-water/README.md).

use crate::common::{luma, renderer_manual_no_bloom};
use glam::Vec3;
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::sky::sun_direction;
use opensh_render::{
    Lighting, OceanCascade, OceanFrame, RgbaImage, SceneDesc, SkyDesc, SunShaftSettings,
};

/// Wave grids of the default cascades (seed 1, t = 60 s).
fn ocean_grids(wind: f64) -> opensh_ocean::FieldGrids {
    let sea = opensh_ocean::SeaState::wind(wind, glam::DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).expect("field");
    field.evaluate(60.0, 4)
}

fn ocean_frame(grids: &opensh_ocean::FieldGrids, wind: f32) -> OceanFrame<'_> {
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
        origin: glam::DVec2::new(2_500_000.0, -700_000.0),
        sea_level: 0.0,
        wind_speed: wind,
    }
}

/// The sea with the sun at `elevation` (degrees) in the south, seen from `eye` looking
/// towards the sun's azimuth and `pitch` degrees up; with and without the shafts.
fn shafts_pair(elevation: f32, eye: Vec3, pitch: f32) -> Option<(RgbaImage, RgbaImage)> {
    let mut r = renderer_manual_no_bloom()?;
    let grids = ocean_grids(6.0);
    r.set_ocean(Some(&ocean_frame(&grids, 6.0))).unwrap();
    let sun = sun_direction(180.0, elevation);
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun, SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    let flat = Vec3::new(sun.x, 0.0, sun.z)
        .try_normalize()
        .unwrap_or(Vec3::NEG_Z);
    let (s, c) = pitch.to_radians().sin_cos();
    let cam = Camera::look_at(
        eye,
        eye + (flat * c + Vec3::Y * s) * 50.0,
        DEFAULT_FOV_Y,
        0.5,
        10_000.0,
    );
    let (w, h) = (160, 90);
    r.set_sun_shaft_settings(SunShaftSettings::OFF);
    let off = r.render_image(&scene.frame(cam), w, h).unwrap();
    r.set_sun_shaft_settings(SunShaftSettings::HIGH);
    let on = r.render_image(&scene.frame(cam), w, h).unwrap();
    Some((off, on))
}

/// Per pixel luma difference `on − off`.
fn differences(off: &RgbaImage, on: &RgbaImage) -> Vec<f32> {
    (0..off.height)
        .flat_map(|y| (0..off.width).map(move |x| (x, y)))
        .map(|(x, y)| luma(on.pixel(x, y)) - luma(off.pixel(x, y)))
        .collect()
}

#[test]
fn gpu_under_water_window_and_shaft_stability() {
    let Some(mut r) = renderer_manual_no_bloom() else {
        return;
    };
    let grids = ocean_grids(6.0);
    r.set_ocean(Some(&ocean_frame(&grids, 6.0))).unwrap();
    // The game's fog tables have no diffuse depth falloff.
    r.set_water_look(opensh_render::WaterLook {
        underwater: opensh_render::UnderwaterLook::from_fog(Vec3::new(0.1, 0.18, 0.25), 0.0121),
        ..Default::default()
    });
    let sun = sun_direction(180.0, 55.0);
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun, SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    let view = |depth: f32, pitch: f32| {
        let eye = -depth * Vec3::Y;
        let (s, c) = pitch.to_radians().sin_cos();
        let flat = Vec3::new(sun.x, 0.0, sun.z).normalize();
        Camera::look_at(
            eye,
            eye + (flat * c + Vec3::Y * s) * 50.0,
            DEFAULT_FOV_Y,
            0.1,
            10000.0,
        )
    };
    r.set_sun_shaft_settings(SunShaftSettings::OFF);
    let [(near, sun), (_, deep)] = [6.0, 130.0].map(|depth| {
        let im = r
            .render_image(&scene.frame(view(depth, 65.0)), 320, 180)
            .unwrap();
        let mut y: Vec<_> = (0..180)
            .flat_map(|j| (0..320).map(move |i| (i, j)))
            .map(|(i, j)| luma(im.pixel(i, j)))
            .collect();
        y.sort_unstable_by(f32::total_cmp);
        let shoulder = y[y.len() * 95 / 100];
        let peak = y[y.len() * 999 / 1000];
        eprintln!("window at {depth} m: p95 {shoulder:.1} p99.9 {peak:.1}");
        (shoulder, peak)
    });
    assert!(sun > near + 75.0, "missing or flat solar highlight");
    assert!(deep < 0.5 * sun, "solar disc persists at depth");

    // Hold the waves and camera still. Advancing only the effects clock should
    // move the shafts smoothly. Linear motion cancels in the second difference.
    r.set_sun_shaft_settings(SunShaftSettings::HIGH);
    let cam = view(15.0, 42.0);
    let mut previous = None;
    let mut deltas: Vec<f32> = Vec::new();
    let mut residual = 0.0;
    let mut count = 0;
    for tick in 0..12 {
        r.set_effects(Some(&opensh_render::EffectsFrame {
            time: 12.0 + f64::from(tick) / 60.0,
            ..Default::default()
        }));
        let im = r.render_image(&scene.frame(cam), 320, 180).unwrap();
        if let Some(last) = previous {
            let change = differences(&last, &im);
            for (a, b) in change.iter().zip(&deltas) {
                residual += f64::from((a - b).abs()) * 0.5;
                count += 1;
            }
            deltas = change;
        }
        previous = Some(im);
    }
    let flicker = residual / f64::from(count);
    eprintln!("shaft residual {flicker:.4}");
    assert!(flicker < 0.06, "shaft pattern shimmers with a fixed camera");

    // A very dark translucent upward tint used to cap even the sun
    // at 20% display brightness. Check a tiny camera turn across the
    // highlight and the rim with that tint in place.
    let dark = (Vec3::ZERO, 0.8);
    r.set_water_look(opensh_render::WaterLook {
        underwater: opensh_render::UnderwaterLook::from_fog(Vec3::new(0.1, 0.18, 0.25), 0.0121)
            .with_tint(dark, dark),
        ..Default::default()
    });
    let mut draw = |pitch| {
        r.render_image(&scene.frame(view(6.0, pitch)), 320, 180)
            .unwrap()
    };
    let a = draw(55.0);
    let b = draw(55.001);
    let brightest = a.pixels.chunks_exact(4).map(|p| p[1]).max().unwrap();
    let change = differences(&a, &b);
    let mean = change.iter().map(|d| d.abs()).sum::<f32>() / change.len() as f32;
    eprintln!("dark tint peak {brightest}, subpixel turn {mean:.4}");
    assert!(brightest > 90 && brightest < 140, "lost light or tint");
    assert!(mean < 0.5, "window jumps during a subpixel turn");
}

#[test]
fn gpu_under_water_low_sun_has_no_zenith_seam() {
    let Some(mut r) = renderer_manual_no_bloom() else {
        return;
    };
    let grids = ocean_grids(1.0);
    r.set_ocean(Some(&ocean_frame(&grids, 1.0))).unwrap();
    r.set_sun_shaft_settings(SunShaftSettings::OFF);
    r.set_water_look(opensh_render::WaterLook {
        underwater: opensh_render::UnderwaterLook::from_fog(Vec3::splat(0.35), 0.0121),
        ..Default::default()
    });
    // At depth the surface image is gone. Crossing the zenith changes
    // the azimuth by half a turn, but the glow must be continuous.
    let mut sky = Lighting::daylight(sun_direction(180.0, 8.0), SkyDesc::default());
    // Expose the dim scattering in midtones so quantization cannot hide a seam.
    sky.exposure *= 16.0;
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: sky,
            ..Default::default()
        })
        .unwrap();
    let cam = Camera::look_at(-130.0 * Vec3::Y, Vec3::ZERO, DEFAULT_FOV_Y, 0.1, 10000.0);
    let im = r.render_image(&scene.frame(cam), 480, 270).unwrap();
    let mut lo = 255.0_f32;
    let mut hi = 0.0_f32;
    for y in 133..137 {
        for x in 238..242 {
            let value = luma(im.pixel(x, y));
            lo = lo.min(value);
            hi = hi.max(value);
        }
    }
    eprintln!("zenith at dusk {lo:.1}..{hi:.1}");
    assert!(
        lo > 20.0 && hi < 230.0 && hi - lo < 4.0,
        "uneven glow at zenith"
    );
}

#[test]
fn gpu_under_water_sun_shafts_by_day_only() {
    // Daylight at periscope depth, looking up towards the sun: bright and dim columns, the
    // picture's mean nearly kept (the shafts move the water's light about).
    let Some((off, on)) = shafts_pair(55.0, Vec3::new(0.0, -12.0, 0.0), 25.0) else {
        return;
    };
    let d = differences(&off, &on);
    let brighter = d.iter().filter(|v| **v > 1.5).count();
    let darker = d.iter().filter(|v| **v < -1.5).count();
    let mean = d.iter().sum::<f32>() / d.len() as f32;
    let mean_off = (0..off.height)
        .flat_map(|y| (0..off.width).map(move |x| (x, y)))
        .map(|(x, y)| luma(off.pixel(x, y)))
        .sum::<f32>()
        / d.len() as f32;
    eprintln!(
        "shafts: {brighter} brighter, {darker} darker of {}; mean {mean:.2} on {mean_off:.1}",
        d.len()
    );
    assert!(brighter * 10 > d.len(), "too few lit columns: {brighter}");
    assert!(darker * 20 > d.len(), "too few dim gaps: {darker}");
    // (A fifth of the frame: the surface 28 m off is faded only a third into the far water
    // by the straight-line fade, so this frame is darker than the glow the shafts move
    // about; their own mean is some 3 levels, as with the exponential fog.)
    assert!(mean.abs() < 0.25 * mean_off, "the mean moved: {mean}");

    // At night nothing is drawn: the frames match byte for byte.
    let Some((off, on)) = shafts_pair(-12.0, Vec3::new(0.0, -12.0, 0.0), 25.0) else {
        return;
    };
    assert_eq!(off.pixels, on.pixels, "no shafts at night");

    // Nor above the water.
    let Some((off, on)) = shafts_pair(55.0, Vec3::new(0.0, 15.0, 0.0), -20.0) else {
        return;
    };
    assert_eq!(off.pixels, on.pixels, "no shafts above the water");
}

#[test]
fn gpu_under_water_diffuse_sun_reaches_shaded_paint() {
    use opensh_render::{MaterialDesc, UnderwaterLook, primitives::quad};

    let Some(mut r) = renderer_manual_no_bloom() else {
        return;
    };
    r.set_sun_shaft_settings(SunShaftSettings::OFF);
    let grids = ocean_grids(1.0);
    r.set_ocean(Some(&ocean_frame(&grids, 1.0))).unwrap();
    let mut look = r.water_look();
    // Keep the veil out of this check. Sun straight overhead cannot
    // directly light a vertical plate. The sky supplies no ambient light.
    look.underwater = UnderwaterLook {
        albedo: Vec3::splat(0.3),
        light_falloff: Vec3::ZERO,
        fade: glam::Vec2::new(50.0, 100.0),
        ..Default::default()
    };
    r.set_water_look(look);
    let mut s = SceneDesc::default();
    s.lighting.sky_color = Vec3::ZERO;
    s.lighting.direction_to_sun = Vec3::Y;
    s.lighting.sun_color = Vec3::splat(3.0);
    let at = Vec3::NEG_Y * 20.0;
    let plate = s.add_mesh(quad(at, Vec3::X * 5.0, Vec3::Y * 4.0, 1.0));
    let paint = s.add_material(MaterialDesc {
        roughness: 1.0,
        double_sided: true,
        ..Default::default()
    });
    s.add_instance(plate, paint, glam::Mat4::IDENTITY);
    let cam = Camera::look_at(at + Vec3::Z * 8.0, at, DEFAULT_FOV_Y, 0.5, 10_000.0);
    let mut center = |s: &SceneDesc| {
        let scene = r.upload_scene(s).unwrap();
        let image = r.render_image(&scene.frame(cam), 128, 72).unwrap();
        luma(image.pixel(64, 36))
    };
    let day = center(&s);
    s.lighting.sun_color = Vec3::ZERO;
    let dark = center(&s);
    assert!(day > dark + 12.0, "day {day}, dark {dark}");
}

#[test]
fn gpu_under_water_dark_tint_preserves_fractional_steps_and_black() {
    let Some(mut r) = renderer_manual_no_bloom() else {
        return;
    };
    let grids = ocean_grids(1.0);
    r.set_ocean(Some(&ocean_frame(&grids, 1.0))).unwrap();
    let scene = r.upload_scene(&SceneDesc::default()).unwrap();
    let eye = Vec3::new(0.0, -50.0, 0.0);
    let camera = Camera::look_at(eye, eye - Vec3::Z, DEFAULT_FOV_Y, 0.5, 10_000.0);
    let frame = scene.frame(camera);
    let mut look = r.water_look();
    let grey = (Vec3::splat(7.5 / 255.0), 1.0);
    look.underwater = look.underwater.with_tint(grey, grey);
    r.set_water_look(look);
    let image = r.render_image(&frame, 128, 72).unwrap();
    let mut high = 0;
    for p in image.pixels.chunks_exact(4) {
        assert!(matches!(p[0], 7 | 8) && p[0] == p[1] && p[0] == p[2]);
        high += usize::from(p[0] == 8);
    }
    assert!(
        (0.45..0.55).contains(&(high as f32 / (128.0 * 72.0))),
        "{high} high pixels"
    );
    assert_eq!(
        image.pixels,
        r.render_image(&frame, 128, 72).unwrap().pixels
    );

    let black = (Vec3::ZERO, 1.0);
    look.underwater = look.underwater.with_tint(black, black);
    r.set_water_look(look);
    let dark = r.render_image(&frame, 128, 72).unwrap();
    assert!(dark.pixels.chunks_exact(4).all(|p| p[..3] == [0; 3]));
}

#[test]
fn gpu_under_water_exposure_follows_the_depth() {
    // Looking straight down from 5 m and from 150 m by day: the metered water has the same
    // brightness (150 m down the light is some e^-40 of the surface's: 0 in the 16-bit
    // float targets without the frame's pre-exposure, a black picture).
    let Some(mut r) = crate::common::renderer() else {
        return;
    };
    let grids = ocean_grids(6.0);
    r.set_ocean(Some(&ocean_frame(&grids, 6.0))).unwrap();
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun_direction(180.0, 55.0), SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    let down = |depth: f32| {
        let eye = Vec3::new(0.0, -depth, 0.0);
        let to = eye + Vec3::new(0.0, -50.0, -1.0);
        Camera::look_at(eye, to, DEFAULT_FOV_Y, 0.5, 10_000.0)
    };
    let (w, h) = (160, 90);
    let shallow = r.render_image(&scene.frame(down(5.0)), w, h).unwrap();
    let at_5 = r.read_exposure().unwrap().unwrap();
    // The next frame, a sixtieth of a second later, from 150 m: no time to adapt, yet the
    // same picture (the meter's state is carried over to the frame's pre-exposure).
    let frame = opensh_render::FrameDesc {
        delta_time: Some(1.0 / 60.0),
        ..scene.frame(down(150.0))
    };
    let deep = r.render_image(&frame, w, h).unwrap();
    let at_150 = r.read_exposure().unwrap().unwrap();
    let (a, b) = (
        crate::common::mean_luma(&shallow),
        crate::common::mean_luma(&deep),
    );
    eprintln!("5 m: {a:.1} {at_5:?}; 150 m: {b:.1} {at_150:?}");
    assert!(a > 30.0, "the water 5 m down is dark: {a}");
    assert!((b - a).abs() < 0.2 * a, "5 m {a}, 150 m {b}");
    // The exposure itself rose by the daylight's fade over the 145 m.
    let k = opensh_render::UnderwaterLook::default()
        .eye_gain(1.0)
        .log2();
    let rise = at_150.exposure_ev - at_5.exposure_ev;
    assert!((rise - 145.0 * k).abs() < 1.5, "{rise} for {}", 145.0 * k);
}
