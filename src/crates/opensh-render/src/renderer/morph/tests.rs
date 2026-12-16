use std::sync::Arc;

use glam::{Vec2, Vec3};
use opensh_assets::morph::{MeshMorph, MorphData, MorphFrame, MorphPose};
use opensh_assets::{MeshAsset, Submesh};

use super::*;
use crate::import::{morph_desc, morph_vertex_map, submesh_data};
use crate::{RenderError, RendererOptions};

/// A 3 × 3 grid of stored positions whose 2 × 2 quads are two submeshes with
/// vertices of their own (the column between them stored once, built twice), and a
/// morph that lifts and tilts it over three frames.
fn grid() -> (Arc<MeshAsset>, MeshMorph) {
    let stored: Vec<Vec3> = (0..9)
        .map(|i| Vec3::new((i % 3) as f32, (i / 3) as f32, 0.0))
        .collect();
    let mut built = MeshAsset::default();
    let mut remap = Vec::new();
    for (m, columns) in [[0u32, 1], [1, 2]].iter().enumerate() {
        let first = built.positions.len() as u32;
        for y in 0..3u32 {
            for &x in columns {
                let s = y * 3 + x;
                remap.push(s);
                built.positions.push(stored[s as usize]);
                built.normals.push(Vec3::Z);
                built.uv0.push(Vec2::new(x as f32, y as f32));
            }
        }
        let start = built.indices.len() as u32;
        for y in 0..2u32 {
            let i = first + y * 2;
            built.indices.extend([i, i + 1, i + 3, i, i + 3, i + 2]);
        }
        built.submeshes.push(Submesh {
            material: m,
            first_index: start,
            index_count: built.indices.len() as u32 - start,
        });
    }
    built.bounds = Aabb::new(Vec3::ZERO, Vec3::new(2.0, 2.0, 0.0));
    let frame = |k: f32| {
        let p: Vec<Vec3> = stored
            .iter()
            .map(|p| Vec3::new(p.x, p.y, (p.x * 3.0 + p.y) * 0.05 * k))
            .collect();
        let n: Vec<Vec3> = p
            .iter()
            .map(|_| Vec3::new(-0.15 * k, -0.05 * k, 1.0).normalize())
            .collect();
        MorphFrame::quantise(&p, &n).expect("frame")
    };
    let frames = vec![frame(0.0), frame(1.0), frame(2.0), frame(0.0)];
    let data = MorphData {
        keys: vec![(0.0, 0), (0.5, 1), (1.0, 2)],
        frames,
        bounds: Aabb::new(Vec3::ZERO, Vec3::new(2.0, 2.0, 0.7)),
        stored_frames: 3,
    };
    let morph = MeshMorph {
        name: "grid".into(),
        data: Arc::new(data),
        remap: remap.into(),
    };
    (Arc::new(built), morph)
}

/// The grid with frames that slide it along x (0, 0.4, 0.8 m).
fn sliding_grid() -> (Arc<MeshAsset>, MeshMorph) {
    let (built, morph) = grid();
    let frame = |k: f32| {
        let p: Vec<Vec3> = (0..9)
            .map(|i| Vec3::new((i % 3) as f32 + 0.4 * k, (i / 3) as f32, 0.0))
            .collect();
        MorphFrame::quantise(&p, &[Vec3::Z; 9]).expect("frame")
    };
    let data = MorphData {
        keys: vec![(0.0, 0), (0.5, 1), (1.0, 2)],
        frames: vec![frame(0.0), frame(1.0), frame(2.0)],
        bounds: Aabb::new(Vec3::ZERO, Vec3::new(2.8, 2.0, 0.0)),
        stored_frames: 3,
    };
    (
        built,
        MeshMorph {
            data: Arc::new(data),
            ..morph
        },
    )
}

/// Motion blur (from the motion vectors) follows a morph's vertices: a pose change
/// blurs, an unchanged pose (the previous positions equal the current) stays sharp.
#[test]
fn gpu_morph_motion_reaches_the_motion_vectors() {
    let mut r = match Renderer::new(RendererOptions::default()) {
        Ok(r) => r,
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping GPU test: {why}");
            return;
        }
        Err(e) => panic!("renderer setup failed: {e}"),
    };
    if !r.morphs_supported() {
        eprintln!("skipping GPU test: no compute shaders");
        return;
    }
    r.set_exposure_settings(crate::exposure::ExposureSettings::MANUAL);
    let (built, morph) = sliding_grid();
    let handle = r.add_morph(&morph_desc(&morph.data)).expect("morph");
    let material = r
        .add_material(&crate::MaterialDesc::default())
        .expect("material");
    let mut targets = Vec::new();
    let mut instances = Vec::new();
    for sub in 0..built.submeshes.len() {
        let data = submesh_data(&built, sub, "grid").expect("submesh");
        let mesh = r.add_mesh(&data).expect("mesh");
        let map = morph_vertex_map(&built, sub, &morph.remap).expect("map");
        targets.push(r.bind_morph(handle, mesh, &map).expect("target"));
        instances.push(crate::DrawInstance {
            mesh,
            material,
            transform: glam::Mat4::IDENTITY,
        });
    }
    let frame = crate::FrameDesc {
        camera: crate::camera::Camera::look_at(
            Vec3::new(1.4, 1.0, 3.0),
            Vec3::new(1.4, 1.0, 0.0),
            0.8,
            0.1,
            100.0,
        ),
        lighting: crate::Lighting::default(),
        instances: &instances,
        delta_time: None,
    };
    let shoot = |r: &mut Renderer, k: u32| {
        for &t in &targets {
            r.pose_morph(
                t,
                MorphPoseDesc {
                    a: k,
                    b: k,
                    weight: 0.0,
                },
            );
        }
        r.apply_morphs();
        r.render_image(&frame, 96, 64).expect("frame")
    };
    let mad = |a: &crate::RgbaImage, b: &crate::RgbaImage| {
        let sum: u64 = a
            .pixels
            .iter()
            .zip(&b.pixels)
            .map(|(x, y)| u64::from(x.abs_diff(*y)))
            .sum();
        sum as f64 / a.pixels.len() as f64
    };
    r.set_graphics(crate::GraphicsSettings {
        motion_blur: 1.0,
        ..Default::default()
    });
    shoot(&mut r, 0);
    let still = shoot(&mut r, 0);
    let moved = shoot(&mut r, 2);
    let settled = shoot(&mut r, 2);
    r.set_graphics(crate::GraphicsSettings::default());
    let sharp = shoot(&mut r, 2);
    // Without the morph's motion the slid frame would equal the settled one (the
    // instances did not move); the streak stays within the grid's outline, so the
    // difference is its edges.
    let blurred = mad(&moved, &settled);
    let rest = mad(&settled, &sharp);
    // `rest`: only the compose pass's rounding (its 8-bit source) against the direct
    // frame.
    assert!(blurred > 0.15, "the slide blurs: {blurred}");
    assert!(
        rest < blurred / 3.0,
        "an unchanged pose stays sharp: {rest} {blurred}"
    );
    assert!(mad(&still, &settled) > 1.0, "the poses differ");
}

#[test]
fn gpu_morph_matches_the_cpu_reference() {
    let mut r = match Renderer::new(RendererOptions::default()) {
        Ok(r) => r,
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping GPU test: {why}");
            return;
        }
        Err(e) => panic!("renderer setup failed: {e}"),
    };
    if !r.morphs_supported() {
        eprintln!("skipping GPU test: no compute shaders");
        return;
    }
    let (built, morph) = grid();
    let morph_handle = r.add_morph(&morph_desc(&morph.data)).expect("morph");
    let mut targets = Vec::new();
    for sub in 0..built.submeshes.len() {
        let data = submesh_data(&built, sub, "grid").expect("submesh");
        let mesh = r.add_mesh(&data).expect("mesh");
        let map = morph_vertex_map(&built, sub, &morph.remap).expect("map");
        assert_eq!(map.len(), data.positions.len());
        let t = r.bind_morph(morph_handle, mesh, &map).expect("target");
        targets.push((t, mesh, data));
    }
    assert!(targets.len() > 1, "two submeshes");
    let (cpu_positions, cpu_normals) = morph.sample(morph.pose_at(0.7));
    let pose = morph.pose_at(0.7);
    for &(t, _, _) in &targets {
        assert!(r.pose_morph(
            t,
            MorphPoseDesc {
                a: pose.a,
                b: pose.b,
                weight: pose.weight
            }
        ));
    }
    assert_eq!(r.apply_morphs(), targets.len());
    // The same pose again blends nothing.
    for &(t, _, _) in &targets {
        r.pose_morph(
            t,
            MorphPoseDesc {
                a: pose.a,
                b: pose.b,
                weight: pose.weight,
            },
        );
    }
    assert_eq!(r.apply_morphs(), 0);
    for (sub, (_, mesh, data)) in targets.iter().enumerate() {
        let v = r.read_mesh_vertices(*mesh).expect("readback");
        // Built vertex of each scene vertex, through the same compaction.
        let tagged = MeshAsset {
            positions: (0..built.positions.len())
                .map(|i| Vec3::new(i as f32, 0.0, 0.0))
                .collect(),
            ..(*built).clone()
        };
        let order = submesh_data(&tagged, sub, "t").expect("tagged");
        for (k, p) in order.positions.iter().enumerate() {
            let b = p.x as usize;
            let gpu_p = Vec3::new(v[k * 10], v[k * 10 + 1], v[k * 10 + 2]);
            let gpu_n = Vec3::new(v[k * 10 + 3], v[k * 10 + 4], v[k * 10 + 5]);
            assert!(
                (gpu_p - cpu_positions[b]).length() < 1e-5,
                "{gpu_p} {}",
                cpu_positions[b]
            );
            assert!(
                (gpu_n - cpu_normals[b]).length() < 1e-4,
                "{gpu_n} {}",
                cpu_normals[b]
            );
            // UVs untouched.
            assert_eq!([v[k * 10 + 6], v[k * 10 + 7]], data.uv0[k].to_array());
        }
    }
    // The rest pose puts the stored mesh back.
    for &(t, _, _) in &targets {
        let rest = morph.rest();
        r.pose_morph(
            t,
            MorphPoseDesc {
                a: rest.a,
                b: rest.b,
                weight: 0.0,
            },
        );
    }
    r.apply_morphs();
    let v = r.read_mesh_vertices(targets[0].1).expect("readback");
    for (k, p) in targets[0].2.positions.iter().enumerate() {
        let back = Vec3::new(v[k * 10], v[k * 10 + 1], v[k * 10 + 2]);
        // Within the 16-bit quantisation over the frame's 2 m.
        assert!((back - *p).length() < 1e-4, "{back} {p}");
    }
    assert_eq!(MorphPose::frame(3), morph.rest());
    assert!(r.remove_morph(morph_handle));
    assert!(!r.pose_morph(
        targets[0].0,
        MorphPoseDesc {
            a: 0,
            b: 0,
            weight: 0.0
        }
    ));
}
