//! Regression for the hull's wash on the sea (`documentation/rendering/effects/wakes.md`, "Effects",
//! "Wakes"): seen from straight above in a sea with long, choppy waves, the foam band lies
//! against the hull's waterline along the whole length (no strip of open water between
//! the hull and the foam) and nothing is drawn ahead of the stem. Once the band was laid
//! on the undisplaced sea grid, so the waves' horizontal displacement moved it metres off
//! the hull (two detached sheets, and foam ahead of the bow). No hull model is drawn: the
//! sea itself is measured. Also the foam seen from under the water: the wake's fogged with
//! the distance, the whitecaps as pale patches (`documentation/rendering/under-water/shafts-and-checks.md`).
//! Skips cleanly without a GPU adapter.

use crate::common::luma;
use crate::common::renderer;
use glam::{DVec2, Vec3, Vec4};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::exposure::ExposureSettings;
use opensh_render::sky::sun_direction;
use opensh_render::{
    EffectsFrame, EffectsSettings, Lighting, OceanCascade, OceanFrame, Renderer, RgbaImage,
    SceneDesc, SkyDesc, SunShaftSettings, Wake, WakeKind,
};

const SIZE: u32 = 512;
/// The hull: a 67 m boat with a 6.2 m beam at 11 kn, centre at the origin, heading north
/// (−Z): the stem at z = −33.5 m.
const LENGTH: f32 = 67.0;
const BEAM: f32 = 6.2;
const SPEED: f32 = 5.7;

fn camera() -> Camera {
    Camera::look_at(
        Vec3::new(0.0, 150.0, -5.0),
        Vec3::new(0.0, 0.0, -5.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    )
}

fn render(r: &mut Renderer) -> RgbaImage {
    let lighting = Lighting::daylight(sun_direction(160.0, 50.0), SkyDesc::default());
    let up = r
        .upload_scene(&SceneDesc {
            lighting,
            ..Default::default()
        })
        .unwrap();
    let img = r.render_image(&up.frame(camera()), SIZE, SIZE).unwrap();
    r.release_scene(up);
    img
}

/// A 128² foam frame of smooth value noise (cells of 8 texels, two octaves), mean about
/// one half, as the data's foam frames.
fn data_like_foam() -> opensh_render::TextureData {
    const N: u32 = 128;
    let hash = |i: u32, j: u32, s: u32| {
        let mut h = (i % N).wrapping_mul(0x27d4_eb2d) ^ (j % N).wrapping_mul(0x1656_67b1) ^ s;
        h ^= h >> 15;
        h = h.wrapping_mul(0x2c1b_3c6d);
        h ^= h >> 12;
        (h & 0xffff) as f32 / 65535.0
    };
    let noise = |x: f32, y: f32, cell: u32, s: u32| {
        let (fx, fy) = (x / cell as f32, y / cell as f32);
        let (i, j) = (fx.floor() as u32, fy.floor() as u32);
        let (tx, ty) = (fx.fract(), fy.fract());
        let (tx, ty) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
        let m = N / cell;
        let h = |a: u32, b: u32| hash(a % m, b % m, s);
        let top = h(i, j) + (h(i + 1, j) - h(i, j)) * tx;
        let bottom = h(i, j + 1) + (h(i + 1, j + 1) - h(i, j + 1)) * tx;
        top + (bottom - top) * ty
    };
    let mut pixels = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            let (fx, fy) = (x as f32, y as f32);
            let v = 0.65 * noise(fx, fy, 8, 1) + 0.35 * noise(fx, fy, 4, 2);
            let g = (v * 255.0).round() as u8;
            pixels.extend_from_slice(&[g, g, g, 255]);
        }
    }
    opensh_render::TextureData {
        label: "data-like foam".into(),
        width: N,
        height: N,
        pixels,
        color_space: opensh_render::ColorSpace::Linear,
    }
}

/// Pixel of the sea-level point (x, z), if on screen.
fn pixel_of(x: f32, z: f32) -> Option<(u32, u32)> {
    let clip = camera().view_projection(1.0) * Vec4::new(x, 0.0, z, 1.0);
    let ndc = clip.truncate() / clip.w;
    let px = (ndc.x * 0.5 + 0.5) * SIZE as f32;
    let py = (0.5 - ndc.y * 0.5) * SIZE as f32;
    ((0.0..SIZE as f32).contains(&px) && (0.0..SIZE as f32).contains(&py))
        .then_some((px as u32, py as u32))
}

/// Waterline half breadth `x` m behind the stem (as the renderer's hull wash).
fn half_breadth(x: f32) -> f32 {
    let t = ((x - 0.85 * LENGTH) / (0.15 * LENGTH)).clamp(0.0, 1.0);
    0.5 * BEAM
        * (x / (0.15 * LENGTH)).clamp(0.0, 1.0).sqrt()
        * (1.0 - 0.35 * t * t * (3.0 - 2.0 * t))
}

#[test]
fn gpu_hull_wash_hugs_the_hull_in_a_choppy_sea() {
    let Some(mut r) = renderer() else { return };
    r.set_exposure_settings(ExposureSettings::MANUAL);
    // A fresh breeze: long waves with metres of horizontal displacement.
    let sea = opensh_ocean::SeaState::wind(11.0, DVec2::new(0.6, 0.8));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 3).expect("field");
    let grids = field.evaluate(40.0, 4);
    // A foam frame like the data's (smooth patches over about half the tile, mean about
    // one half): the game always draws the data's frames, and the sparser procedural
    // fallback cuts the hull's moderate foam into a few specks.
    r.set_wake_foam_texture(Some(&data_like_foam())).unwrap();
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
        origin: DVec2::new(1_200_000.0, -300_000.0),
        sea_level: 0.0,
        wind_speed: 11.0,
    }))
    .unwrap();
    // The sea alone is measured: no Kelvin slopes, no particles.
    let sea_only = EffectsSettings {
        kelvin_waves: false,
        particles: false,
        ..EffectsSettings::default()
    };
    r.set_effects_settings(EffectsSettings {
        wakes: false,
        ..sea_only
    });
    let without = render(&mut r);
    r.set_effects_settings(sea_only);
    let wakes = [Wake {
        position: Vec3::ZERO,
        heading: 0.0,
        speed: SPEED,
        beam: BEAM,
        length: LENGTH,
        kind: WakeKind::Hull,
        hull_strip: None,
        bow_spray: None,
        run: 0.0,
        trail: &[],
    }];
    r.set_effects(Some(&EffectsFrame {
        time: 40.0,
        wakes: &wakes,
        ..EffectsFrame::default()
    }));
    let with = render(&mut r);
    assert_ne!(without, with, "the wake shows");

    // Foam against the waterline on both sides from the bow shoulders to the stern: the
    // mean over a 4 m × 1 m patch just outside the waterline is clearly brighter.
    let bow_z = -0.5 * LENGTH;
    let mut report = Vec::new();
    for along in [0.15f32, 0.3, 0.5, 0.7, 0.9] {
        let x = along * LENGTH;
        let hb = half_breadth(x);
        for side in [-1.0f32, 1.0] {
            let (mut sum, mut n) = (0.0, 0);
            for i in 0..9 {
                for j in 0..5 {
                    let z = bow_z + x - 2.0 + 0.5 * i as f32;
                    let y = hb + 0.25 * j as f32;
                    if let Some((px, py)) = pixel_of(side * y, z) {
                        sum += luma(with.pixel(px, py)) - luma(without.pixel(px, py));
                        n += 1;
                    }
                }
            }
            assert!(n > 20, "test geometry: {n} samples at {along}");
            let gain = sum / n as f32;
            report.push(format!("{along}/{side}: +{gain:.0}"));
            // (30: the open sea itself is lighter since the water body follows the
            // original's grey-teal; the foam is as white as before.)
            assert!(
                gain > 30.0,
                "open water between hull and foam at {along} L, side {side}: +{gain:.1} ({report:?})"
            );
        }
    }

    eprintln!("foam gain beside the hull: {report:?}");

    // Nothing ahead of the stem: from 1.5 m ahead of it, the sea is untouched.
    let mut changed = 0;
    let mut checked = 0;
    for i in 0..40 {
        for j in 0..61 {
            let z = bow_z - 1.5 - 0.5 * i as f32;
            let x = -15.0 + 0.5 * j as f32;
            if let Some((px, py)) = pixel_of(x, z) {
                checked += 1;
                let (a, b) = (without.pixel(px, py), with.pixel(px, py));
                if (0..3).any(|c| a[c].abs_diff(b[c]) > 2) {
                    changed += 1;
                }
            }
        }
    }
    assert!(checked > 1000, "test geometry: {checked}");
    assert_eq!(
        changed, 0,
        "{changed} of {checked} sea points ahead of the stem changed"
    );
}

/// A sea under `wind` (m/s), its grids at 60 s.
fn set_wind_sea(r: &mut Renderer, wind: f32) {
    let sea = opensh_ocean::SeaState::wind(f64::from(wind), DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).expect("field");
    let grids = field.evaluate(60.0, 4);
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
        origin: DVec2::new(2_500_000.0, -700_000.0),
        sea_level: 0.0,
        wind_speed: wind,
    }))
    .unwrap();
}

/// The surface from `depth` m below, looking at the point `ahead` m off at the surface,
/// the exposure `gain` times the daylight's.
fn render_below(r: &mut Renderer, depth: f32, ahead: f32, gain: f32) -> RgbaImage {
    let camera = Camera::look_at(
        Vec3::new(0.0, -depth, 0.0),
        Vec3::new(0.0, 0.0, -ahead),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    let mut lighting = Lighting::daylight(sun_direction(160.0, 50.0), SkyDesc::default());
    lighting.exposure *= gain;
    let up = r
        .upload_scene(&SceneDesc {
            lighting,
            ..Default::default()
        })
        .unwrap();
    let img = r
        .render_image(&up.frame(camera), SIZE / 2, SIZE / 2)
        .unwrap();
    r.release_scene(up);
    img
}

/// The whitecaps seen from under the water (`documentation/rendering/under-water/surfaces-and-caustics.md`, "The
/// surface from below"): pale patches over the dark surface outside Snell's window, in the
/// foam's colour from below (the data's `ShipWakeUnderWaterColor`); none without foam.
#[test]
fn gpu_whitecaps_show_pale_from_below() {
    let Some(mut r) = renderer() else { return };
    r.set_exposure_settings(ExposureSettings::MANUAL);
    // (The sun shafts, which drift with the effects' clock, left out: the surface alone.)
    r.set_sun_shaft_settings(SunShaftSettings::OFF);
    set_wind_sea(&mut r, 15.0);
    let mut settings = r.ocean_settings();
    // 4 m down, looking up at the surface 10 m off, exposed as the game's under-water
    // metering about does (the manual daylight exposure leaves the view near black).
    let with = render_below(&mut r, 4.0, 10.0, 8.0);
    settings.foam = 0.0;
    r.set_ocean_settings(settings);
    let without = render_below(&mut r, 4.0, 10.0, 8.0);
    // The surface outside the window: the upper half of the view below its rim.
    let (mut brighter, mut darker, mut gain) = (0, 0, 0.0f32);
    let n = SIZE / 2;
    for y in n / 8..n / 2 {
        for x in 0..n {
            let d = luma(with.pixel(x, y)) - luma(without.pixel(x, y));
            if d > 0.9 {
                brighter += 1;
                gain = gain.max(luma(with.pixel(x, y)) / luma(without.pixel(x, y)).max(1.0));
            } else if d < -0.9 {
                darker += 1;
            }
        }
    }
    eprintln!("whitecaps from below: {brighter} brighter, {darker} darker, at most x{gain:.2}");
    assert!(brighter > 300, "{brighter} brighter, {darker} darker");
    assert!(
        brighter > 4 * darker,
        "{brighter} brighter, {darker} darker"
    );
}

/// The wake's foam seen from under the water fades into the water with the distance like
/// the rest of the view (`documentation/rendering/under-water/water-volume.md`): a hull 150 m ahead
/// heading away, its trail overhead from the camera on; the foam's contrast against the
/// surface beside it is lower far off (towards the stern, where the trail is densest) than
/// close overhead.
#[test]
fn gpu_wake_foam_from_below_fogs_with_distance() {
    let Some(mut r) = renderer() else { return };
    r.set_exposure_settings(ExposureSettings::MANUAL);
    // (The sun shafts, which drift with the effects' clock, left out: the surface alone.)
    r.set_sun_shaft_settings(SunShaftSettings::OFF);
    set_wind_sea(&mut r, 3.0);
    r.set_effects_settings(EffectsSettings {
        wakes: false,
        ..EffectsSettings::default()
    });
    // (Exposed as the game's under-water metering about does: at the manual daylight
    // exposure the view is near black, about 18 of 255, and the foam's sub-level
    // differences fall to the 8-bit steps.)
    let without = render_below(&mut r, 6.0, 60.0, 8.0);
    r.set_effects_settings(EffectsSettings {
        kelvin_waves: false,
        ..EffectsSettings::default()
    });
    let wakes = [Wake {
        position: Vec3::new(0.0, 0.0, -150.0),
        heading: 0.0,
        speed: 8.0,
        beam: 9.0,
        length: 90.0,
        kind: WakeKind::Hull,
        hull_strip: None,
        bow_spray: None,
        run: 0.0,
        trail: &[],
    }];
    r.set_effects(Some(&EffectsFrame {
        time: 10.0,
        wakes: &wakes,
        ..EffectsFrame::default()
    }));
    let with = render_below(&mut r, 6.0, 60.0, 8.0);
    // Per band of rows over the trail (the middle fifth), the mean brightening.
    let n = SIZE / 2;
    let band = |y0: u32, y1: u32| {
        let mut sum = 0.0;
        for y in y0..y1 {
            for x in n * 2 / 5..n * 3 / 5 {
                sum += (luma(with.pixel(x, y)) - luma(without.pixel(x, y))).abs();
            }
        }
        sum / ((y1 - y0) * n / 5) as f32
    };
    let bands: Vec<f32> = (0..8).map(|i| band(i * n / 16, (i + 1) * n / 16)).collect();
    eprintln!("wake from below, contrast by band (top = overhead): {bands:?}");
    // (About 11 overhead and over most of the trail, 8 near its end, 0.2 at the far end.)
    // The view fades by the data's under-water fog distances
    // (`documentation/rendering/under-water/water-volume.md`), the foam gone where they end: the
    // farthest band is fogged against the overhead one.
    assert!(bands[1] > 1.5, "the wake shows overhead: {bands:?}");
    assert!(
        bands[7] < 0.5 * bands[1],
        "the far wake is fogged: {bands:?}"
    );
    assert!(bands[7] < bands[6], "the far wake is fogged: {bands:?}");
}
