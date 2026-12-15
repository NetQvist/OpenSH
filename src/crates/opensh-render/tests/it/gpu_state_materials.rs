//! State-driven materials (`documentation/rendering/state-materials.md`): lit windows
//! (`CityLights`) glow by night and leave the day's look alone, a bulb's own colour is not
//! tinted by the room light, and a still tile offset moves the base texture.

use glam::{Mat4, Vec2, Vec3};
use opensh_assets::statetex::CityLights;
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::exposure::ExposureSettings;
use opensh_render::primitives::quad;
use opensh_render::{
    Background, BloomSettings, ColorSpace, InteriorFrame, Lighting, MaterialDesc, RenderError,
    Renderer, RendererOptions, SceneDesc, TextureData, TextureRef,
};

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

const SIZE: u32 = 128;

fn camera() -> Camera {
    Camera::look_at(
        Vec3::new(0.0, 0.0, 3.0),
        Vec3::ZERO,
        DEFAULT_FOV_Y,
        0.1,
        10.0,
    )
}

fn solid(s: &mut SceneDesc, label: &str, rgb: [u8; 3]) -> usize {
    s.add_texture(TextureData {
        label: label.into(),
        width: 2,
        height: 2,
        pixels: [rgb[0], rgb[1], rgb[2], 255].repeat(4),
        color_space: ColorSpace::Srgb,
    })
}

/// A grey wall facing the camera with a yellow light map; `city` marks the map as lit
/// windows.
fn wall(city: Option<CityLights>, sun: Vec3, lit: bool) -> SceneDesc {
    let mut s = SceneDesc {
        lighting: if lit {
            Lighting {
                direction_to_sun: sun,
                background: Background::Color(Vec3::ZERO),
                ..Lighting::default()
            }
        } else {
            Lighting {
                direction_to_sun: sun,
                sun_color: Vec3::ZERO,
                sky_color: Vec3::ZERO,
                ground_color: Vec3::ZERO,
                background: Background::Color(Vec3::ZERO),
                // The exposure a dark harbour meters to (the auto-exposure's top, 2^10).
                exposure: 1024.0,
                ..Lighting::default()
            }
        },
        ..Default::default()
    };
    let base = solid(&mut s, "grey", [180, 180, 180]);
    let windows = solid(&mut s, "windows", [255, 200, 40]);
    let mesh = s.add_mesh(quad(Vec3::ZERO, Vec3::X * 0.5, Vec3::Y * 0.5, 1.0));
    let mat = s.add_material(MaterialDesc {
        base_color_texture: Some(TextureRef::clamp(base)),
        light_map: Some(TextureRef::clamp(windows)),
        city_lights: city,
        ..Default::default()
    });
    s.add_instance(mesh, mat, Mat4::IDENTITY);
    s
}

fn centre(r: &mut Renderer, s: &SceneDesc) -> [u8; 4] {
    let scene = r.upload_scene(s).unwrap();
    let img = r.render_image(&scene.frame(camera()), SIZE, SIZE).unwrap();
    img.pixel(SIZE / 2, SIZE / 2)
}

#[test]
fn gpu_state_city_lights_by_daylight() {
    let Some(mut r) = renderer() else { return };
    r.set_bloom_settings(BloomSettings::OFF);
    r.set_exposure_settings(ExposureSettings::MANUAL);
    let city = Some(CityLights {
        night: 0.1,
        day: 0.22,
    });
    let noon = Vec3::new(0.0, 0.8, 0.6).normalize();
    let night = Vec3::new(0.0, -0.2, 1.0).normalize();
    // By day the windows' picture does not darken or tint the wall: as the wall without it
    // (an ordinary light map multiplies it yellow).
    let day_city = centre(&mut r, &wall(city, noon, true));
    let day_plain = {
        let mut s = wall(None, noon, true);
        s.materials[0].light_map = None;
        centre(&mut r, &s)
    };
    let day_mapped = centre(&mut r, &wall(None, noon, true));
    for c in 0..3 {
        assert!(
            day_city[c].abs_diff(day_plain[c]) <= 2,
            "{day_city:?} vs {day_plain:?}"
        );
    }
    assert!(day_mapped[2] + 20 < day_plain[2], "{day_mapped:?}");
    // At night with no other light the windows glow in their colour; an ordinary map is
    // dark.
    let night_city = centre(&mut r, &wall(city, night, false));
    let night_mapped = centre(&mut r, &wall(None, night, false));
    assert!(
        night_city[0] > 150 && night_city[0] > night_city[2] + 60,
        "{night_city:?}"
    );
    assert!(
        night_mapped[..3].iter().all(|&c| c < 10),
        "{night_mapped:?}"
    );
    // At dusk, between the data's two levels, half on.
    let dusk = Vec3::new(0.0, 0.16, (1.0f32 - 0.16 * 0.16).sqrt());
    let dusk_city = centre(&mut r, &wall(city, dusk, false));
    assert!(
        dusk_city[0] > 30 && dusk_city[0] < night_city[0],
        "{dusk_city:?} {night_city:?}"
    );
}

/// A green glow on a white quad in a red-lit room: tinted it is gone, untinted it shows.
#[test]
fn gpu_state_bulb_colour_is_not_tinted() {
    let Some(mut r) = renderer() else { return };
    r.set_bloom_settings(BloomSettings::OFF);
    r.set_exposure_settings(ExposureSettings::MANUAL);
    let bulb = |untinted: bool| {
        let mut s = SceneDesc {
            lighting: Lighting {
                sun_color: Vec3::ZERO,
                sky_color: Vec3::ZERO,
                ground_color: Vec3::ZERO,
                background: Background::Color(Vec3::ZERO),
                ..Lighting::default()
            },
            ..Default::default()
        };
        let white = solid(&mut s, "white", [255, 255, 255]);
        let mesh = s.add_mesh(quad(Vec3::ZERO, Vec3::X * 0.5, Vec3::Y * 0.5, 1.0));
        let mat = s.add_material(MaterialDesc {
            base_color_texture: Some(TextureRef::clamp(white)),
            emissive: Vec3::Y,
            emissive_untinted: untinted,
            ..Default::default()
        });
        s.add_instance(mesh, mat, Mat4::IDENTITY);
        s
    };
    r.set_interior(Some(&InteriorFrame {
        lamps: &[],
        glow: Vec3::X,
        fog: None,
        fill: 0.0,
        exposure: Some(1.0),
    }));
    let tinted = centre(&mut r, &bulb(false));
    let own = centre(&mut r, &bulb(true));
    assert!(tinted[1] < 10, "{tinted:?}");
    // Green (the tone curve's shoulder whitens a bright colour a little).
    assert!(own[1] > 150 && own[1] > own[0] + 120, "{own:?}");
}

/// A 2 × 2 sheet: a quarter of the quad shows, with the offset (0.5, 0.5), the tile
/// diagonally across.
#[test]
fn gpu_state_tile_offset_moves_the_texture() {
    let Some(mut r) = renderer() else { return };
    r.set_bloom_settings(BloomSettings::OFF);
    r.set_exposure_settings(ExposureSettings::MANUAL);
    let sheet = |offset: Vec2| {
        let mut s = SceneDesc {
            lighting: Lighting {
                direction_to_sun: Vec3::Z,
                ..Lighting::default()
            },
            ..Default::default()
        };
        let colours = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]];
        let mut pixels = Vec::new();
        for y in 0..8 {
            for x in 0..8 {
                let c = colours[(y / 4) * 2 + x / 4];
                pixels.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        let tex = s.add_texture(TextureData {
            label: "sheet".into(),
            width: 8,
            height: 8,
            pixels,
            color_space: ColorSpace::Srgb,
        });
        // UVs over the first tile only, as the gauge glass maps its intact disc.
        let mesh = s.add_mesh(quad(Vec3::ZERO, Vec3::X * 0.5, Vec3::Y * 0.5, 0.5));
        let mat = s.add_material(MaterialDesc {
            base_color_texture: Some(TextureRef::repeat(tex)),
            uv_offset: offset,
            ..Default::default()
        });
        s.add_instance(mesh, mat, Mat4::IDENTITY);
        s
    };
    let strongest = |p: [u8; 4]| (0..3).max_by_key(|&c| p[c]).unwrap();
    let still = centre(&mut r, &sheet(Vec2::ZERO));
    let moved = centre(&mut r, &sheet(Vec2::splat(0.5)));
    // Without the offset one tile of red, green or blue; with it the one across.
    let across = |c: usize| match c {
        0 => 3, // red <-> white
        1 => 2, // green <-> blue
        2 => 1,
        _ => 0,
    };
    let kind = |p: [u8; 4]| {
        if p[..3].iter().all(|&c| c > 100) {
            3
        } else {
            strongest(p)
        }
    };
    assert_ne!(kind(still), kind(moved), "{still:?} {moved:?}");
    assert_eq!(kind(moved), across(kind(still)), "{still:?} {moved:?}");
}
