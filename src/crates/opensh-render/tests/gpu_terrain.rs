//! Headless terrain checks (`instructions/testing.md`, tier "gpu", group `gpu_terrain`).
//! Every test skips cleanly when no GPU adapter is available.

use glam::{DVec2, DVec3, Vec3};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::sky::sun_direction;
use opensh_render::{
    FrameDesc, Lighting, RenderError, Renderer, RendererOptions, SkyDesc, TerrainFrame,
    TerrainLook, TerrainTileDesc,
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

/// A round hill of `peak` metres on a 33 × 33 grid with 100 m spacing.
struct Hill {
    heights: Vec<f32>,
    normals: Vec<[f32; 3]>,
    attributes: Vec<[u8; 4]>,
}

fn hill(peak: f32) -> Hill {
    let side = 33;
    let h = |i: f32, j: f32| {
        let (x, z) = (i - 16.0, j - 16.0);
        peak * (-(x * x + z * z) / 40.0).exp()
    };
    let mut heights = Vec::new();
    let mut normals = Vec::new();
    for j in 0..side {
        for i in 0..side {
            let (fi, fj) = (i as f32, j as f32);
            heights.push(h(fi, fj));
            let dx = (h(fi + 1.0, fj) - h(fi - 1.0, fj)) / 200.0;
            let dz = (h(fi, fj + 1.0) - h(fi, fj - 1.0)) / 200.0;
            normals.push(Vec3::new(-dx, 1.0, -dz).normalize().to_array());
        }
    }
    Hill {
        heights,
        normals,
        attributes: vec![[0, 255, 0, 0]; side * side],
    }
}

/// A hill far from the world origin (f64 placement) seen from 2 km away: drawn, lit, and
/// the same picture when the local origin moves with the camera.
#[test]
fn gpu_terrain_tile_far_from_origin() {
    let Some(mut r) = renderer() else { return };
    let h = hill(300.0);
    let world = DVec2::new(2_400_000.0, -6_000_000.0);
    let desc = TerrainTileDesc {
        id: 7,
        origin: world,
        spacing: 100.0,
        side: 33,
        heights: &h.heights,
        coarse: &h.heights,
        normals: &h.normals,
        attributes: &h.attributes,
        types: [0, 0],
        morph: [1.0e6, 2.0e6],
    };
    r.add_terrain_tile(&desc).unwrap();
    r.set_terrain_look(&TerrainLook::default()).unwrap();
    assert_eq!(r.terrain_tile_count(), 1);
    let lighting = Lighting::daylight(sun_direction(200.0, 35.0), SkyDesc::default());
    let render = |r: &mut Renderer, origin: DVec3| {
        // Camera 2 km south of the hill centre, 50 m up, in the frame around `origin`.
        let eye_world = DVec3::new(world.x + 1_600.0, 50.0, world.y + 1_600.0 + 2_000.0);
        let target_world = DVec3::new(world.x + 1_600.0, 150.0, world.y + 1_600.0);
        let eye = (eye_world - origin).as_vec3();
        let target = (target_world - origin).as_vec3();
        let camera = Camera::look_at(eye, target, DEFAULT_FOV_Y, 1.0, 50_000.0);
        r.set_terrain(Some(&TerrainFrame {
            origin,
            tiles: &[7, 99],
        }));
        let frame = FrameDesc {
            camera,
            lighting,
            instances: &[],
            delta_time: None,
        };
        r.render_image(&frame, 160, 90).unwrap()
    };
    let a = render(&mut r, DVec3::new(world.x, 0.0, world.y + 3_000.0));
    let stats = r.last_frame_stats();
    assert_eq!(stats.terrain_tiles, 1);
    assert!(stats.terrain_triangles >= 32 * 32 * 2);
    // The hill (grass-tinted) covers the image centre; the sky above it is blue.
    let centre = a.pixel(80, 50);
    let sky = a.pixel(80, 3);
    assert!(
        centre[1] > centre[2] && sky[2] > sky[1],
        "hill {centre:?} vs sky {sky:?}"
    );
    // Another local origin: the same picture up to rounding.
    let b = render(&mut r, DVec3::new(world.x - 500.0, 0.0, world.y + 1_000.0));
    let diff = a
        .pixels
        .iter()
        .zip(&b.pixels)
        .filter(|(x, y)| x.abs_diff(**y) > 3)
        .count();
    assert!(diff < a.pixels.len() / 200, "{diff} differing channels");
    // Removing the tile clears it.
    assert!(r.remove_terrain_tile(7));
    let c = render(&mut r, DVec3::new(world.x, 0.0, world.y));
    assert_eq!(r.last_frame_stats().terrain_tiles, 0);
    assert_ne!(c.pixel(80, 50), centre);
}
