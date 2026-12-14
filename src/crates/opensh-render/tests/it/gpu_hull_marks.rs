//! Hull damage marks (`documentation/rendering/hull-marks.md`): a mark darkens the struck
//! side where it is, not the other side, and goes when cleared.

use glam::{Mat4, Vec3, Vec4};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::exposure::ExposureSettings;
use opensh_render::primitives::cuboid;
use opensh_render::{
    BloomSettings, ColorSpace, HullMark, HullMarkSet, HullMarksFrame, Lighting, MarkStyle,
    MaterialDesc, RenderError, Renderer, RendererOptions, RgbaImage, SceneDesc, TextureData,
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

/// A black mask whose alpha falls off from the middle (like the data's), 32².
fn mask() -> TextureData {
    let n = 32u32;
    let mut pixels = Vec::new();
    for y in 0..n {
        for x in 0..n {
            let d = ((x as f32 + 0.5 - 16.0).hypot(y as f32 + 0.5 - 16.0) / 16.0).min(1.0);
            pixels.extend_from_slice(&[0, 0, 0, (255.0 * (1.0 - d)) as u8]);
        }
    }
    TextureData {
        label: "mask".into(),
        width: n,
        height: n,
        pixels,
        color_space: ColorSpace::Srgb,
    }
}

fn dirt() -> TextureData {
    TextureData {
        label: "dirt".into(),
        width: 2,
        height: 2,
        pixels: [0, 0, 0, 255].repeat(4),
        color_space: ColorSpace::Srgb,
    }
}

fn mean_luminance(img: &RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32) -> f32 {
    let mut sum = 0.0;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = img.pixel(x, y);
            sum += 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]);
        }
    }
    sum / ((x1 - x0) * (y1 - y0)) as f32
}

#[test]
fn gpu_hull_marks_darken_the_struck_side_only() {
    let Some(mut r) = renderer() else { return };
    r.set_bloom_settings(BloomSettings::OFF);
    r.set_exposure_settings(ExposureSettings::MANUAL);
    r.set_hull_mark_textures(&[mask()], &[dirt()]).unwrap();
    // A pale "hull" 10 m wide, 8 m high, 40 m long, lit from starboard.
    let mut desc = SceneDesc {
        lighting: Lighting {
            direction_to_sun: Vec3::new(1.0, 0.6, 0.2).normalize(),
            ..Lighting::default()
        },
        ..Default::default()
    };
    let mesh = desc.add_mesh(cuboid(Vec3::new(5.0, 4.0, 20.0)));
    let mat = desc.add_material(MaterialDesc {
        base_color_factor: Vec4::new(0.8, 0.8, 0.8, 1.0),
        ..Default::default()
    });
    let pose = Mat4::from_translation(Vec3::new(3.0, 0.0, -2.0));
    desc.add_instance(mesh, mat, pose);
    let scene = r.upload_scene(&desc).unwrap();
    // From starboard, square on.
    let cam = Camera::look_at(
        Vec3::new(33.0, 0.0, -2.0),
        Vec3::new(3.0, 0.0, -2.0),
        DEFAULT_FOV_Y,
        0.5,
        200.0,
    );
    let shot = |r: &mut Renderer| r.render_image(&scene.frame(cam), 96, 96).unwrap();
    let clean = shot(&mut r);
    let mark = |side: f32| HullMark {
        // Struck 1 m inside the hull: the mark is projected onto the side's surface.
        centre: Vec3::new(4.0 * side, 0.0, 0.0),
        side,
        radius: 3.0,
        alpha: 1.0,
        turn: 0.3,
    };
    let set = |marks| HullMarkSet {
        pose,
        min: Vec3::new(-6.0, -5.0, -21.0),
        max: Vec3::new(6.0, 5.0, 21.0),
        style: MarkStyle::default(),
        marks,
    };
    let port = [mark(-1.0)];
    r.set_hull_marks(Some(&HullMarksFrame {
        sets: &[set(&port)],
    }));
    assert_eq!(
        shot(&mut r),
        clean,
        "a port mark does not show on starboard"
    );
    let starboard = [mark(1.0)];
    r.set_hull_marks(Some(&HullMarksFrame {
        sets: &[set(&starboard)],
    }));
    let marked = shot(&mut r);
    let middle = |img: &RgbaImage| mean_luminance(img, 44, 44, 52, 52);
    let aside = |img: &RgbaImage| mean_luminance(img, 8, 44, 16, 52);
    assert!(
        middle(&marked) < 0.6 * middle(&clean),
        "the mark darkens the side: {} vs {}",
        middle(&marked),
        middle(&clean)
    );
    assert!(
        (aside(&marked) - aside(&clean)).abs() < 1.0,
        "away from the mark the hull is as it was"
    );
    r.set_hull_marks(None);
    assert_eq!(shot(&mut r), clean, "cleared");
}
