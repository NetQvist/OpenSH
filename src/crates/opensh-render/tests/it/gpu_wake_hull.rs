//! Regression for the hull's wash on the sea (`documentation/rendering/effects/wakes.md`, "Effects",
//! "Wakes"): seen from straight above in a sea with long, choppy waves, the foam band lies
//! against the hull's waterline along the whole length (no strip of open water between
//! the hull and the foam) and nothing is drawn ahead of the stem. Once the band was laid
//! on the undisplaced sea grid, so the waves' horizontal displacement moved it metres off
//! the hull (two detached sheets, and foam ahead of the bow). No hull model is drawn: the
//! sea itself is measured. Skips cleanly without a GPU adapter.

use glam::{DVec2, Vec3, Vec4};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::exposure::ExposureSettings;
use opensh_render::sky::sun_direction;
use opensh_render::{
    EffectsFrame, EffectsSettings, Lighting, OceanCascade, OceanFrame, RenderError, Renderer,
    RendererOptions, RgbaImage, SceneDesc, SkyDesc, Wake, WakeKind,
};

const SIZE: u32 = 512;
/// The hull: a 67 m boat with a 6.2 m beam at 11 kn, centre at the origin, heading north
/// (−Z): the stem at z = −33.5 m.
const LENGTH: f32 = 67.0;
const BEAM: f32 = 6.2;
const SPEED: f32 = 5.7;

fn renderer() -> Option<Renderer> {
    match Renderer::new(RendererOptions::default()) {
        Ok(r) => Some(r),
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping GPU test: {why}");
            None
        }
        Err(e) => panic!("renderer setup failed: {e}"),
    }
}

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

fn luma(p: [u8; 4]) -> f32 {
    0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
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
