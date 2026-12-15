//! Animated material textures (`documentation/rendering/texture-animation.md`): a 2 × 2
//! sheet steps one tile a second with the material clock; still materials are not tracked.

use glam::{Mat4, Vec3};
use opensh_assets::texanim::{PlayMode, TexUnit, TextureAnimation};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::exposure::ExposureSettings;
use opensh_render::primitives::quad;
use opensh_render::{
    BloomSettings, ColorSpace, Lighting, MaterialDesc, RenderError, Renderer, RendererOptions,
    SceneDesc, TextureData, TextureRef,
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

/// A quad facing the camera showing an 8 × 8 texture of four 4 × 4 tiles: red, green
/// (top row), blue, white (bottom row); `animated` plays them at a tile a second.
fn sheet_scene(animated: bool) -> SceneDesc {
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
    let mesh = s.add_mesh(quad(Vec3::ZERO, Vec3::X * 0.5, Vec3::Y * 0.5, 1.0));
    let mat = s.add_material(MaterialDesc {
        base_color_texture: Some(TextureRef::clamp(tex)),
        animation: animated.then_some(TextureAnimation {
            tiles: [2, 2],
            frames: 4,
            speed_per_ms: 0.001,
            mode: PlayMode::Loop,
            start_delay_ms: 0.0,
            reverse_delay_ms: 0.0,
            unit: TexUnit::Base,
        }),
        ..Default::default()
    });
    s.add_instance(mesh, mat, Mat4::IDENTITY);
    s
}

/// The strongest channel of the image's centre pixel (0 red, 1 green, 2 blue; 3 = white).
fn centre_colour(r: &mut Renderer, scene: &opensh_render::UploadedScene) -> usize {
    let camera = Camera::look_at(
        Vec3::new(0.0, 0.0, 3.0),
        Vec3::ZERO,
        DEFAULT_FOV_Y,
        0.1,
        10.0,
    );
    let img = r.render_image(&scene.frame(camera), 64, 64).unwrap();
    let p = img.pixel(32, 32);
    let (lo, hi) = (p[..3].iter().min().unwrap(), p[..3].iter().max().unwrap());
    if *hi > 0 && u32::from(*lo) * 2 > u32::from(*hi) {
        return 3;
    }
    (0..3).max_by_key(|&c| p[c]).unwrap()
}

#[test]
fn gpu_texanim_sheet_steps_with_the_clock() {
    let Some(mut r) = renderer() else { return };
    r.set_bloom_settings(BloomSettings::OFF);
    r.set_exposure_settings(ExposureSettings::MANUAL);
    let scene = r.upload_scene(&sheet_scene(true)).unwrap();
    assert_eq!(r.animated_material_count(), 1);
    let mut seen = Vec::new();
    for t in [0.5, 1.5, 2.5, 3.5, 4.5, 1.5] {
        r.set_material_clock(t);
        seen.push(centre_colour(&mut r, &scene));
    }
    // Red, green, blue, white, red again; a clock set back shows its tile again.
    assert_eq!(seen, [0, 1, 2, 3, 0, 1]);
}

#[test]
fn gpu_texanim_still_materials_untracked() {
    let Some(mut r) = renderer() else { return };
    let scene = r.upload_scene(&sheet_scene(false)).unwrap();
    assert_eq!(r.animated_material_count(), 0);
    r.set_material_clock(1.5);
    r.set_exposure_settings(ExposureSettings::MANUAL);
    // The whole texture: the centre falls on the tiles' corner, never one tile's colour
    // alone. The clock changes nothing.
    let a = centre_colour(&mut r, &scene);
    r.set_material_clock(2.5);
    assert_eq!(centre_colour(&mut r, &scene), a);
}
