//! Flood water in a room (`documentation/rendering/interiors.md`, "Flood water";
//! `pass::room_water`): the water hides the floor under it, mirrors a lamp, leaves the
//! walls above it as they were, and the graphics option turns it off. Skips cleanly when
//! no GPU adapter is available.

use crate::common::{mean_luminance, renderer_manual_no_bloom};
use glam::{Mat4, Vec3};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::primitives::quad;
use opensh_render::{
    Background, Drip, InteriorFrame, InteriorLamp, Lighting, MAX_DRIPS, MaterialDesc, RgbaImage,
    RoomWater, SceneDesc,
};

/// The pixel of a world point.
fn pixel(camera: &Camera, p: Vec3, (w, h): (u32, u32)) -> (u32, u32) {
    let ndc = camera
        .view_projection(w as f32 / h as f32)
        .project_point3(p);
    (
        ((ndc.x * 0.5 + 0.5) * w as f32) as u32,
        ((0.5 - ndc.y * 0.5) * h as f32) as u32,
    )
}

#[test]
fn gpu_room_water_hides_the_floor_and_mirrors_the_lamp() {
    let Some(mut r) = renderer_manual_no_bloom() else {
        return;
    };
    let grey = Vec3::splat(0.3);
    let mut scene = SceneDesc {
        lighting: Lighting {
            sun_color: Vec3::ZERO,
            sky_color: grey,
            ground_color: grey,
            background: Background::Color(Vec3::ZERO),
            ..Lighting::default()
        },
        ..Default::default()
    };
    let floor = scene.add_mesh(quad(Vec3::ZERO, Vec3::Z * 20.0, Vec3::X * 20.0, 1.0));
    let wall = scene.add_mesh(quad(Vec3::ZERO, Vec3::X * 20.0, Vec3::Y * 20.0, 1.0));
    let matte = scene.add_material(MaterialDesc {
        base_color_factor: glam::Vec4::new(0.8, 0.8, 0.8, 1.0),
        roughness: 0.9,
        ..Default::default()
    });
    scene.add_instance(floor, matte, Mat4::IDENTITY);
    scene.add_instance(
        wall,
        matte,
        Mat4::from_translation(Vec3::new(0.0, 0.0, -6.0)),
    );
    let up = r.upload_scene(&scene).unwrap();
    let eye = Vec3::new(0.0, 1.6, 2.0);
    let camera = Camera::look_at(eye, Vec3::new(0.0, 0.2, -3.0), DEFAULT_FOV_Y, 0.05, 100.0);
    let lamps = [InteriorLamp {
        position: Vec3::new(0.0, 2.4, -3.0),
        intensity: Vec3::splat(3.0),
    }];
    let water = RoomWater {
        point: Vec3::new(0.0, 0.4, 0.0),
        normal: Vec3::Y,
        wet_band: 0.15,
        clock: 0.0,
        light: grey,
        drips: [Drip::default(); MAX_DRIPS],
    };
    let size = (320, 240);
    let shot = |r: &mut opensh_render::Renderer, water: Option<RoomWater>| -> RgbaImage {
        r.set_interior(Some(&InteriorFrame {
            lamps: &lamps,
            glow: Vec3::ONE,
            fog: None,
            fill: 0.0,
            exposure: Some(1.0),
            water,
        }));
        r.render_image(&up.frame(camera), size.0, size.1).unwrap()
    };
    let dry = shot(&mut r, None);
    let wet = shot(&mut r, Some(water));
    let mean =
        |img: &RgbaImage, (x, y): (u32, u32)| mean_luminance(img, x - 2, y - 2, x + 3, y + 3);
    // The floor a metre ahead, under 0.4 m of water: the water's body hides it.
    let under = pixel(&camera, Vec3::new(0.8, 0.0, -1.0), size);
    let (a, b) = (mean(&dry, under), mean(&wet, under));
    assert!(
        (a - b).abs() > 8.0,
        "the floor under the water changes: {a} -> {b}"
    );
    // The lamp's mirror image in the water: a bright glint.
    let image = Vec3::new(0.0, 2.0 * 0.4 - 2.4, -3.0);
    let glint = eye + (image - eye) * ((eye.y - 0.4) / (eye.y - image.y));
    let at = pixel(&camera, glint, size);
    let (a, b) = (mean(&dry, at), mean(&wet, at));
    assert!(b > a + 15.0, "the lamp shines in the water: {a} -> {b}");
    // The wall high above the water is as it was.
    let high = pixel(&camera, Vec3::new(1.5, 2.0, -6.0), size);
    let (a, b) = (mean(&dry, high), mean(&wet, high));
    assert!(
        (a - b).abs() < 1.0,
        "the wall above is untouched: {a} -> {b}"
    );
    // The graphics option off: the frame is the dry one.
    r.set_room_water(false);
    let off = shot(&mut r, Some(water));
    assert_eq!(off.pixels, dry.pixels, "the option off draws no water");
}
