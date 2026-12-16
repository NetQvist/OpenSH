//! Procedural test scene exercising every v1 feature: textured ground, a roughness/metalness
//! sphere grid, an orientation-marked box, an alpha-masked quad, a light-mapped quad and a
//! blended pane. Deterministic (no randomness, no time).

use glam::{Mat4, Vec2, Vec3, Vec4};

use crate::primitives::{cuboid, quad, uv_sphere};
use crate::scene::{
    AlphaMode, ColorSpace, Lighting, MaterialDesc, SceneDesc, TextureData, TextureRef,
};

fn image(label: &str, size: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> TextureData {
    let mut pixels = Vec::with_capacity(size as usize * size as usize * 4);
    for y in 0..size {
        for x in 0..size {
            pixels.extend_from_slice(&f(x, y));
        }
    }
    TextureData {
        label: label.into(),
        width: size,
        height: size,
        pixels,
        color_space: ColorSpace::Srgb,
    }
}

/// Two-colour checkerboard of `cells`×`cells` squares.
pub fn checker(label: &str, size: u32, cells: u32, a: [u8; 4], b: [u8; 4]) -> TextureData {
    let cell = (size / cells.max(1)).max(1);
    image(label, size, |x, y| {
        if (x / cell + y / cell).is_multiple_of(2) {
            a
        } else {
            b
        }
    })
}

/// Checker with a red top-left and a green top-right quadrant marker, to spot flipped or
/// mirrored texture coordinates.
pub fn orientation_texture(size: u32) -> TextureData {
    let base = checker(
        "orientation",
        size,
        8,
        [235, 235, 235, 255],
        [60, 90, 160, 255],
    );
    let q = size / 4;
    let mut t = base;
    for y in 0..q {
        for x in 0..q {
            let i = ((y * size + x) * 4) as usize;
            t.pixels[i..i + 4].copy_from_slice(&[220, 30, 30, 255]);
            let i = ((y * size + (size - 1 - x)) * 4) as usize;
            t.pixels[i..i + 4].copy_from_slice(&[30, 200, 40, 255]);
        }
    }
    t
}

/// Builds the demo scene.
pub fn demo_scene() -> SceneDesc {
    let mut s = SceneDesc {
        lighting: Lighting::default(),
        ..Default::default()
    };

    add_ground_and_spheres(&mut s);
    add_box_and_mask(&mut s);
    add_light_map_and_glass(&mut s);
    s
}

/// The ground and the grid of spheres.
fn add_ground_and_spheres(s: &mut SceneDesc) {
    // Ground: 9 m × 7 m, checker repeated.
    let ground_tex = s.add_texture(checker(
        "ground checker",
        256,
        2,
        [150, 150, 145, 255],
        [95, 95, 92, 255],
    ));
    let ground_mesh = s.add_mesh(quad(Vec3::ZERO, Vec3::X * 4.5, -Vec3::Z * 3.5, 7.0));
    let ground_mat = s.add_material(MaterialDesc {
        label: "ground".into(),
        base_color_texture: Some(TextureRef::repeat(ground_tex)),
        roughness: 0.8,
        ..Default::default()
    });
    s.add_instance(ground_mesh, ground_mat, Mat4::IDENTITY);

    // Sphere grid: roughness rising to the right; back row dielectric, front row metal.
    let sphere = s.add_mesh(uv_sphere(0.4, 48, 24));
    for row in 0..2 {
        for col in 0..5 {
            let roughness = 0.1 + 0.2 * col as f32;
            let (color, metallic) = if row == 0 {
                (Vec4::new(0.70, 0.08, 0.06, 1.0), 0.0)
            } else {
                (Vec4::new(0.95, 0.72, 0.35, 1.0), 1.0)
            };
            let m = s.add_material(MaterialDesc {
                label: format!("sphere r{roughness:.1} m{metallic}"),
                base_color_factor: color,
                roughness,
                metallic,
                ..Default::default()
            });
            let pos = Vec3::new(-2.0 + col as f32, 0.4, -1.6 + row as f32 * 1.0);
            s.add_instance(sphere, m, Mat4::from_translation(pos));
        }
    }
}

/// The orientation box and the alpha-masked quad.
fn add_box_and_mask(s: &mut SceneDesc) {
    // Orientation box, rotated 30° so two faces show.
    let orient = s.add_texture(orientation_texture(128));
    let cube = s.add_mesh(cuboid(Vec3::splat(0.45)));
    let cube_mat = s.add_material(MaterialDesc {
        label: "orientation box".into(),
        base_color_texture: Some(TextureRef::clamp(orient)),
        roughness: 0.5,
        ..Default::default()
    });
    s.add_instance(
        cube,
        cube_mat,
        Mat4::from_translation(Vec3::new(-3.4, 0.45, 0.9)) * Mat4::from_rotation_y(0.5),
    );

    // Alpha-masked quad: a pattern of round holes, double-sided.
    let holes = s.add_texture(image("holes", 128, |x, y| {
        let (cx, cy) = ((x % 32) as f32 - 15.5, (y % 32) as f32 - 15.5);
        let hole = cx * cx + cy * cy < 10.0 * 10.0;

        // Transparent texels keep the leaf colour so filtering does not darken the edges.
        [70, 140, 60, if hole { 0 } else { 255 }]
    }));
    let mask_mesh = s.add_mesh(quad(Vec3::ZERO, Vec3::X * 0.7, Vec3::Y * 0.7, 1.0));
    let mask_mat = s.add_material(MaterialDesc {
        label: "alpha mask".into(),
        base_color_texture: Some(TextureRef::clamp(holes)),
        alpha_mode: AlphaMode::Mask { cutoff: 0.5 },
        double_sided: true,
        roughness: 0.7,
        ..Default::default()
    });
    s.add_instance(
        mask_mesh,
        mask_mat,
        Mat4::from_translation(Vec3::new(-1.3, 0.75, 1.1)),
    );
}

/// The light-mapped quad and the blended glass pane.
fn add_light_map_and_glass(s: &mut SceneDesc) {
    // Light-mapped quad: checker tiled 4× on uv0, a soft spot light map on uv1 (0..1).
    let mut lm_mesh = quad(Vec3::ZERO, Vec3::X * 0.7, Vec3::Y * 0.7, 4.0);
    lm_mesh.label = "light-mapped quad".into();
    lm_mesh.uv1 = Some(lm_mesh.uv0.iter().map(|uv| *uv / 4.0).collect());
    let lm_mesh = s.add_mesh(lm_mesh);
    let lm_base = s.add_texture(checker(
        "lm checker",
        64,
        2,
        [230, 230, 230, 255],
        [180, 180, 180, 255],
    ));
    let light_map = s.add_texture(image("spot light map", 64, |x, y| {
        let d = Vec2::new(x as f32 - 31.5, y as f32 - 20.0).length() / 32.0;
        let v = (1.0 - d).clamp(0.08, 1.0);
        let c = (v.powf(1.0 / 2.2) * 255.0) as u8;
        [c, (c as f32 * 0.85) as u8, (c as f32 * 0.6) as u8, 255]
    }));
    let lm_mat = s.add_material(MaterialDesc {
        label: "light-mapped".into(),
        base_color_texture: Some(TextureRef::repeat(lm_base)),
        light_map: Some(TextureRef::clamp(light_map)),
        roughness: 0.9,
        ..Default::default()
    });
    s.add_instance(
        lm_mesh,
        lm_mat,
        Mat4::from_translation(Vec3::new(1.3, 0.75, 1.1)),
    );

    // Blended glass pane between the spheres and the camera, on the right.
    let pane = s.add_mesh(quad(Vec3::ZERO, Vec3::X * 0.45, Vec3::Y * 0.6, 1.0));
    let glass = s.add_material(MaterialDesc {
        label: "blue glass".into(),
        base_color_factor: Vec4::new(0.2, 0.45, 0.9, 0.35),
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        roughness: 0.1,
        ..Default::default()
    });
    s.add_instance(
        pane,
        glass,
        Mat4::from_translation(Vec3::new(3.3, 0.6, 0.6)) * Mat4::from_rotation_y(-0.6),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_scene_is_valid() {
        let s = demo_scene();
        assert_eq!(s.validate(), Ok(()));
        assert_eq!(s.instances.len(), 15);
        let b = s.bounds();
        assert!(b.min.y >= -1e-6 && b.max.y < 2.0);
    }

    #[test]
    fn orientation_marker_corners() {
        let t = orientation_texture(64);
        assert_eq!(&t.pixels[0..4], &[220, 30, 30, 255]);
        let tr = (63 * 4) as usize;
        assert_eq!(&t.pixels[tr..tr + 4], &[30, 200, 40, 255]);
    }
}
