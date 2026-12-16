//! Fog patches drawn (`documentation/rendering/weather.md`, "Fog patches"): two dark
//! blocks at the same distance, one seen through thicker patches and one through thinner,
//! fade differently; without patches alike; the picture does not move with the render
//! origin. Skips without a GPU adapter.

use glam::{DVec2, Mat4, Vec3, Vec4};
use opensh_core::fog_patches::{FogPatches, raw};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::exposure::ExposureSettings;
use opensh_render::primitives::cuboid;
use opensh_render::sky::sun_direction;
use opensh_render::{
    FrameDesc, Lighting, MaterialDesc, RenderError, Renderer, RendererOptions, RgbaImage,
    SceneDesc, SkyDesc, Weather, WeatherPreset, WeatherSettings,
};

fn renderer() -> Option<Renderer> {
    match Renderer::new(RendererOptions::default()) {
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

/// World x/z of the camera.
const EYE: DVec2 = DVec2::new(2_503_000.0, -701_500.0);
/// Distance of the blocks (m).
const RANGE: f64 = 3_000.0;

/// Patches whose thickest and thinnest paths to the blocks differ clearly (the first such
/// seed).
fn patches() -> FogPatches {
    let start = DVec2::new(2_500_000.0, -700_000.0);
    (0..200)
        .map(|seed| FogPatches {
            seed,
            offset: DVec2::ZERO,
            anchor: raw(seed, start),
            strength: 1.0,
        })
        .find(|p| {
            let (thick, thin) = thick_and_thin(p);
            mean_multiplier(p, thick) > 1.35 * mean_multiplier(p, thin)
        })
        .expect("a patchy enough seed")
}

/// The mean of factor(eye) / factor(p) along the line from the eye at `bearing` (radians
/// from −z towards +x) out to the blocks.
fn mean_multiplier(p: &FogPatches, bearing: f64) -> f64 {
    let dir = DVec2::new(bearing.sin(), -bearing.cos());
    (0..32)
        .map(|i| p.factor(EYE) / p.factor(EYE + dir * RANGE * (f64::from(i) + 0.5) / 32.0))
        .sum::<f64>()
        / 32.0
}

/// The bearings of the thickest and thinnest path within ±25° of −z.
fn thick_and_thin(p: &FogPatches) -> (f64, f64) {
    let bearings = (-25..=25).map(|d| f64::from(d).to_radians());
    let key = |b: &f64| (mean_multiplier(p, *b) * 1e6) as i64;
    (
        bearings.clone().max_by_key(key).unwrap(),
        bearings.min_by_key(key).unwrap(),
    )
}

/// The camera, looking along −z from the eye, in a render frame whose origin is `origin`.
fn camera(origin: DVec2) -> Camera {
    let eye = (EYE - origin).as_vec2();
    Camera::look_at(
        Vec3::new(eye.x, 10.0, eye.y),
        Vec3::new(eye.x, 30.0, eye.y - 2_500.0),
        DEFAULT_FOV_Y * 1.3,
        0.5,
        20_000.0,
    )
}

/// Render-frame position of the block at bearing `b` (its middle).
fn block(origin: DVec2, b: f64) -> Vec3 {
    let at = (EYE + DVec2::new(b.sin(), -b.cos()) * RANGE - origin).as_vec2();
    Vec3::new(at.x, 40.0, at.y)
}

/// The blocks at `bearings` in a render frame whose origin is world `origin`.
fn render(r: &mut Renderer, origin: DVec2, bearings: [f64; 2], patches: FogPatches) -> RgbaImage {
    r.set_weather(Some(&Weather {
        visibility_m: 4_000.0,
        origin,
        fog_patches: patches,
        fog_reference: EYE,
        ..Weather::preset(WeatherPreset::Fog)
    }));
    let mut s = SceneDesc {
        lighting: Lighting::daylight(sun_direction(160.0, 40.0), SkyDesc::default()),
        ..Default::default()
    };
    let mesh = s.add_mesh(cuboid(Vec3::splat(40.0)));
    let mat = s.add_material(MaterialDesc {
        base_color_factor: Vec4::new(0.03, 0.03, 0.03, 1.0),
        ..Default::default()
    });
    for b in bearings {
        s.add_instance(mesh, mat, Mat4::from_translation(block(origin, b)));
    }
    let up = r.upload_scene(&s).unwrap();
    let mut frame: FrameDesc<'_> = up.frame(camera(origin));
    frame.lighting.exposure = 4.0;
    let img = r.render_image(&frame, W, H).unwrap();
    r.release_scene(up);
    img
}

const W: u32 = 400;
const H: u32 = 200;

fn luma(p: [u8; 4]) -> f32 {
    0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
}

/// Pixel of render-frame point `p`.
fn pixel(origin: DVec2, p: Vec3) -> (u32, u32) {
    let c = camera(origin).view_projection(W as f32 / H as f32) * p.extend(1.0);
    let (x, y) = (c.x / c.w, c.y / c.w);
    (
        ((0.5 + 0.5 * x) * W as f32) as u32,
        ((0.5 - 0.5 * y) * H as f32) as u32,
    )
}

/// The block at bearing `b` against the sky just above it (luma difference).
fn contrast(img: &RgbaImage, origin: DVec2, b: f64) -> f32 {
    let mid = block(origin, b);
    let (x, y) = pixel(origin, mid);
    let (_, top) = pixel(origin, mid + Vec3::new(0.0, 60.0, 0.0));
    luma(img.pixel(x, top)) - luma(img.pixel(x, y))
}

#[test]
fn gpu_fog_patches_thicken_and_thin_the_fog_by_place() {
    let Some(mut r) = renderer() else { return };
    let p = patches();
    let (thick, thin) = thick_and_thin(&p);
    let (mt, mn) = (mean_multiplier(&p, thick), mean_multiplier(&p, thin));
    assert!(mt > 1.3 * mn, "the test field should differ: {mt} {mn}");
    let origin = DVec2::new(2_500_000.0, -700_000.0);
    // Without patches the two blocks fade alike.
    let even = render(&mut r, origin, [thick, thin], FogPatches::NONE);
    let (a, b) = (
        contrast(&even, origin, thick),
        contrast(&even, origin, thin),
    );
    assert!((a - b).abs() < 0.15 * a.max(b) + 2.0, "even fog: {a} {b}");
    // With them the block behind the thicker patches is fainter.
    let patchy = render(&mut r, origin, [thick, thin], p);
    let (a, b) = (
        contrast(&patchy, origin, thick),
        contrast(&patchy, origin, thin),
    );
    eprintln!("multipliers {mt:.2} / {mn:.2}: contrast thick {a:.1}, thin {b:.1}");
    assert!(b > a * 1.2 + 2.0, "patches not drawn: thick {a}, thin {b}");
    // Off: one fog everywhere again.
    r.set_weather_settings(WeatherSettings {
        fog_patches: false,
        ..WeatherSettings::default()
    });
    let off = render(&mut r, origin, [thick, thin], p);
    assert_eq!(off, even);
    r.set_weather_settings(WeatherSettings::default());
    // Another render origin: the same picture (the patches stay in the world).
    let moved = render(
        &mut r,
        origin + DVec2::new(3_456.5, -1_234.25),
        [thick, thin],
        p,
    );
    let mut worst = 0u8;
    for y in 0..patchy.height {
        for x in 0..patchy.width {
            let (u, v) = (patchy.pixel(x, y), moved.pixel(x, y));
            for i in 0..3 {
                worst = worst.max(u[i].abs_diff(v[i]));
            }
        }
    }
    assert!(
        worst <= 3,
        "the patches slid with the render origin: {worst}"
    );
}
