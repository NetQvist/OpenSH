//! Hull damage marks (`documentation/rendering/hull-marks.md`): a mark darkens the struck
//! side where it is, not the other side, and goes when cleared; a hole is black in the
//! middle with a lighter rim round it; a fire's stain darkens the hull above the fire only.

use crate::common::mean_luminance;
use crate::common::renderer;
use glam::{Mat4, Vec3, Vec4};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::exposure::ExposureSettings;
use opensh_render::hull_marks::MarkKind;
use opensh_render::primitives::cuboid;
use opensh_render::{
    BloomSettings, ColorSpace, HullMark, HullMarkSet, HullMarksFrame, Lighting, MarkStyle,
    MaterialDesc, Renderer, RgbaImage, SceneDesc, TextureData,
};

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
        kind: MarkKind::Scorch,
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

/// A pale box hull 10 m wide, `height` m high, 40 m long at the origin, lit from starboard,
/// and the camera `distance` m off its starboard side, square on.
fn pale_hull(
    r: &mut Renderer,
    height: f32,
    distance: f32,
) -> (opensh_render::UploadedScene, Camera, HullMarkSet<'static>) {
    let mut desc = SceneDesc {
        lighting: Lighting {
            direction_to_sun: Vec3::new(1.0, 0.6, 0.2).normalize(),
            ..Lighting::default()
        },
        ..Default::default()
    };
    let mesh = desc.add_mesh(cuboid(Vec3::new(5.0, 0.5 * height, 20.0)));
    let mat = desc.add_material(MaterialDesc {
        base_color_factor: Vec4::new(0.8, 0.8, 0.8, 1.0),
        ..Default::default()
    });
    desc.add_instance(mesh, mat, Mat4::IDENTITY);
    let scene = r.upload_scene(&desc).unwrap();
    let cam = Camera::look_at(
        Vec3::new(5.0 + distance, 0.0, 0.0),
        Vec3::ZERO,
        DEFAULT_FOV_Y,
        0.5,
        200.0,
    );
    let set = HullMarkSet {
        pose: Mat4::IDENTITY,
        min: Vec3::new(-6.0, -0.5 * height - 1.0, -21.0),
        max: Vec3::new(6.0, 0.5 * height + 1.0, 21.0),
        style: MarkStyle::default(),
        marks: &[],
    };
    (scene, cam, set)
}

#[test]
fn gpu_hull_marks_holes_are_black_with_a_rim() {
    let Some(mut r) = renderer() else { return };
    r.set_bloom_settings(BloomSettings::OFF);
    r.set_exposure_settings(ExposureSettings::MANUAL);
    r.set_hull_mark_textures(&[mask()], &[dirt()]).unwrap();
    let (scene, cam, set) = pale_hull(&mut r, 8.0, 15.0);
    let shot = |r: &mut Renderer| r.render_image(&scene.frame(cam), 128, 128).unwrap();
    let clean = shot(&mut r);
    // A hole 3 m in half-size on the starboard side (its open middle about 1.3 m across
    // the radius: some 11 pixels).
    let hole = [HullMark {
        centre: Vec3::new(1.0, 0.0, 0.0),
        side: 1.0,
        radius: 3.0,
        alpha: 1.0,
        turn: 0.7,
        kind: MarkKind::Hole,
    }];
    r.set_hull_marks(Some(&HullMarksFrame {
        sets: &[HullMarkSet {
            marks: &hole,
            ..set
        }],
    }));
    let holed = shot(&mut r);
    let middle = |img: &RgbaImage| mean_luminance(img, 61, 61, 67, 67);
    // The ring of rim and soot round the opening (a band of rows above it).
    let ring = |img: &RgbaImage| mean_luminance(img, 58, 46, 70, 49);
    let far = |img: &RgbaImage| mean_luminance(img, 4, 60, 12, 68);
    assert!(
        middle(&holed) < 0.12 * middle(&clean),
        "the opening is black: {} vs {}",
        middle(&holed),
        middle(&clean)
    );
    assert!(
        ring(&holed) > 2.0 * middle(&holed) && ring(&holed) < 0.95 * ring(&clean),
        "a darkened rim round it, lighter than the opening: {} (opening {}, clean {})",
        ring(&holed),
        middle(&holed),
        ring(&clean)
    );
    assert!(
        (far(&holed) - far(&clean)).abs() < 1.0,
        "nothing away from it"
    );
}

#[test]
fn gpu_hull_marks_stains_darken_above_the_fire() {
    let Some(mut r) = renderer() else { return };
    r.set_bloom_settings(BloomSettings::OFF);
    r.set_exposure_settings(ExposureSettings::MANUAL);
    r.set_hull_mark_textures(&[mask()], &[dirt()]).unwrap();
    // 12 m high, seen from 30 m: about 3.4 pixels a metre, the middle at row 48.
    let (scene, cam, set) = pale_hull(&mut r, 12.0, 30.0);
    let shot = |r: &mut Renderer| r.render_image(&scene.frame(cam), 96, 96).unwrap();
    let clean = shot(&mut r);
    // A fire on the centre line 2 m below the middle; its stain 10 m across the radius,
    // 12 m high.
    let stain = [HullMark {
        centre: Vec3::new(0.0, -2.0, 0.0),
        side: 0.0,
        radius: 10.0,
        alpha: 0.85,
        turn: 12.0,
        kind: MarkKind::Stain,
    }];
    r.set_hull_marks(Some(&HullMarksFrame {
        sets: &[HullMarkSet {
            marks: &stain,
            ..set
        }],
    }));
    let stained = shot(&mut r);
    let above = |img: &RgbaImage| mean_luminance(img, 42, 32, 54, 42);
    let below = |img: &RgbaImage| mean_luminance(img, 42, 60, 54, 66);
    let aside = |img: &RgbaImage| mean_luminance(img, 1, 46, 5, 50);
    assert!(
        above(&stained) < 0.8 * above(&clean),
        "soot above the fire: {} vs {}",
        above(&stained),
        above(&clean)
    );
    assert!(
        (below(&stained) - below(&clean)).abs() < 1.0,
        "none below it: {} vs {}",
        below(&stained),
        below(&clean)
    );
    assert!(
        (aside(&stained) - aside(&clean)).abs() < 1.0,
        "none beyond its width"
    );
}
