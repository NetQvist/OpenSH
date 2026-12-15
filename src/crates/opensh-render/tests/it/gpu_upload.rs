//! Incremental scene upload (`instructions/testing.md`, tier "gpu"): a harbour-sized scene
//! uploads in several short steps. Skips cleanly without a GPU adapter.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use glam::{Mat4, Vec3};
use opensh_render::primitives::cuboid;
use opensh_render::{
    ColorSpace, MaterialDesc, RenderError, Renderer, RendererOptions, SceneDesc, SceneUpload,
    TextureData, TextureRef,
};

/// The tests time GPU work, so they run one at a time.
static SERIAL: Mutex<()> = Mutex::new(());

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

/// About a harbour square: 4000 instances over 300 meshes, 120 textures, 200 materials.
fn harbour_sized_scene() -> SceneDesc {
    let mut s = SceneDesc::default();
    let textures: Vec<usize> = (0..120)
        .map(|i| {
            let size = if i % 4 == 0 { 512 } else { 256 };
            s.add_texture(TextureData {
                label: format!("tex{i}"),
                width: size,
                height: size,
                pixels: (0..size * size * 4).map(|b| (b * 7 + i) as u8).collect(),
                color_space: ColorSpace::Srgb,
            })
        })
        .collect();
    let meshes: Vec<usize> = (0..300)
        .map(|i| s.add_mesh(cuboid(Vec3::new(1.0 + (i % 5) as f32, 1.0, 2.0))))
        .collect();
    let materials: Vec<usize> = (0..200)
        .map(|i| {
            s.add_material(MaterialDesc {
                label: format!("mat{i}"),
                base_color_texture: Some(TextureRef::repeat(textures[i % textures.len()])),
                ..Default::default()
            })
        })
        .collect();
    for i in 0..4000 {
        s.add_instance(
            meshes[i % meshes.len()],
            materials[i % materials.len()],
            Mat4::from_translation(Vec3::new(i as f32, 0.0, 0.0)),
        );
    }
    s
}

#[test]
fn gpu_upload_large_scene_in_short_steps() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut r) = renderer() else { return };
    let desc = harbour_sized_scene();

    let t = Instant::now();
    let whole = r.upload_scene(&desc).unwrap();
    let one_shot = t.elapsed();
    r.release_scene(whole);

    let t = Instant::now();
    let mut up = SceneUpload::prepare(desc.clone()).unwrap();
    let prepare = t.elapsed();
    let budget = Duration::from_micros(1500);
    let mut steps = Vec::new();
    let scene = loop {
        assert!(!up.is_complete() || steps.is_empty());
        let (scene, step) = r.step_scene_upload(&mut up, budget).unwrap();
        steps.push(step.elapsed);
        match scene {
            Some(s) => break s,
            None => assert!(up.progress() < 1.0),
        }
    };
    let worst = steps.iter().max().copied().unwrap();
    eprintln!(
        "one-shot {one_shot:.1?}; prepare (worker) {prepare:.1?}; {} steps, worst {worst:.1?}, total {:.1?}",
        steps.len(),
        steps.iter().sum::<Duration>()
    );
    assert_eq!(scene.instances.len(), 4000);
    assert!(steps.len() > 5, "several steps, got {}", steps.len());
    r.release_scene(scene);
}

/// Timing tier (`instructions/testing.md`, "stress"): every step of a large upload stays
/// short. Run with `-- --ignored`.
#[test]
#[ignore]
fn stress_upload_steps_are_short() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut r) = renderer() else { return };
    let mut up = SceneUpload::prepare(harbour_sized_scene()).unwrap();
    let budget = Duration::from_micros(1500);
    let mut worst = Duration::ZERO;
    let scene = loop {
        let (scene, step) = r.step_scene_upload(&mut up, budget).unwrap();
        worst = worst.max(step.elapsed);
        if let Some(s) = scene {
            break s;
        }
    };
    assert!(
        worst < Duration::from_millis(4),
        "worst step {worst:?} over 4 ms"
    );
    r.release_scene(scene);
}

#[test]
fn gpu_upload_cancel_frees_partial_resources_and_matches_one_shot() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut r) = renderer() else { return };
    let desc = harbour_sized_scene();
    let mut up = SceneUpload::prepare(desc.clone()).unwrap();
    let (none, step) = r.step_scene_upload(&mut up, Duration::ZERO).unwrap();
    assert!(none.is_none());
    assert_eq!(step.items, 1, "a zero budget still makes progress");
    r.cancel_scene_upload(up);

    let mut up = SceneUpload::prepare(desc.clone()).unwrap();
    let scene = r
        .step_scene_upload(&mut up, Duration::from_secs(60))
        .unwrap()
        .0
        .expect("a huge budget finishes at once");
    let whole = r.upload_scene(&desc).unwrap();
    assert_eq!(scene.instances.len(), whole.instances.len());
    assert_eq!(scene.bounds, whole.bounds);
}

/// One material over a cube per texture.
fn textured_scene(images: &[(&str, u8)]) -> SceneDesc {
    let mut s = SceneDesc::default();
    let mesh = s.add_mesh(cuboid(Vec3::ONE));
    for &(label, value) in images {
        let texture = s.add_texture(TextureData {
            label: label.into(),
            width: 64,
            height: 64,
            pixels: vec![value; 64 * 64 * 4],
            color_space: ColorSpace::Srgb,
        });
        let material = s.add_material(MaterialDesc {
            label: label.into(),
            base_color_texture: Some(TextureRef::repeat(texture)),
            ..Default::default()
        });
        s.add_instance(mesh, material, Mat4::IDENTITY);
    }
    s
}

#[test]
fn gpu_upload_shares_an_image_between_scenes() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut r) = renderer() else { return };
    let before = r.texture_count();
    let a = r
        .upload_scene(&textured_scene(&[("hull", 10), ("deck", 20)]))
        .unwrap();
    assert_eq!(r.texture_count(), before + 2);
    // The same hull image under another name, uploaded step by step.
    let mut up = SceneUpload::prepare(textured_scene(&[("hull copy", 10)])).unwrap();
    let b = loop {
        if let (Some(scene), _) = r
            .step_scene_upload(&mut up, Duration::from_secs(1))
            .unwrap()
        {
            break scene;
        }
    };
    assert_eq!(r.texture_count(), before + 2, "the hull image is shared");
    r.release_scene(a);
    assert_eq!(
        r.texture_count(),
        before + 1,
        "the second scene still holds it"
    );
    r.release_scene(b);
    assert_eq!(r.texture_count(), before);
}

/// A scene of two cuboids (`sizes`), each mesh marked shared or not (`shared`).
fn two_meshes(sizes: [f32; 2], shared: [bool; 2]) -> SceneDesc {
    let mut s = SceneDesc::default();
    let material = s.add_material(MaterialDesc::default());
    for size in sizes {
        let mesh = s.add_mesh(cuboid(Vec3::splat(size)));
        s.add_instance(mesh, material, Mat4::IDENTITY);
    }
    s.shared_meshes = shared.to_vec();
    s
}

#[test]
fn gpu_upload_shares_equal_meshes_between_scenes() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut r) = renderer() else { return };
    let (before, _) = r.mesh_memory();
    let a = r
        .upload_scene(&two_meshes([1.0, 2.0], [true, true]))
        .unwrap();
    assert_eq!(r.mesh_memory().0, before + 2);
    // The same 1 m cuboid shared, step by step; the 2 m one is the scene's own (a morph
    // or a crew pose would write it), so it is uploaded again.
    let mut up = SceneUpload::prepare(two_meshes([1.0, 2.0], [true, false])).unwrap();
    let b = loop {
        if let (Some(scene), _) = r
            .step_scene_upload(&mut up, Duration::from_secs(1))
            .unwrap()
        {
            break scene;
        }
    };
    assert_eq!(r.mesh_memory().0, before + 3);
    assert_eq!(a.meshes[0], b.meshes[0], "the 1 m cuboid is shared");
    assert_ne!(a.meshes[1], b.meshes[1]);
    // A shared mesh is never rewritten; the scene's own one is.
    let cube = cuboid(Vec3::splat(1.0));
    assert!(!r.write_mesh(b.meshes[0], &cube));
    assert!(r.write_mesh(b.meshes[1], &cuboid(Vec3::splat(2.0))));
    r.release_scene(a);
    assert_eq!(
        r.mesh_memory().0,
        before + 2,
        "the second scene holds its two"
    );
    r.release_scene(b);
    assert_eq!(r.mesh_memory().0, before);
}

/// A scene of one cube with a material of `factor` (base colour) and `roughness`.
fn one_material(factor: f32, roughness: f32) -> SceneDesc {
    let mut s = SceneDesc::default();
    let material = s.add_material(MaterialDesc {
        label: format!("m {factor} {roughness}"),
        base_color_factor: glam::Vec4::splat(factor),
        roughness,
        ..MaterialDesc::default()
    });
    let mesh = s.add_mesh(cuboid(Vec3::ONE));
    s.add_instance(mesh, material, Mat4::IDENTITY);
    s
}

#[test]
fn gpu_upload_shares_equal_materials_between_scenes() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut r) = renderer() else { return };
    let before = r.material_count();
    let a = r.upload_scene(&one_material(0.5, 0.6)).unwrap();
    // Equal content under another label: one material (one bind group).
    let b = r.upload_scene(&one_material(0.5, 0.6)).unwrap();
    // Another roughness: a material of its own.
    let c = r.upload_scene(&one_material(0.5, 0.7)).unwrap();
    assert_eq!(a.materials[0], b.materials[0]);
    assert_ne!(a.materials[0], c.materials[0]);
    assert_eq!(r.material_count(), before + 2);
    r.release_scene(a);
    assert_eq!(
        r.material_count(),
        before + 2,
        "the second scene still holds it"
    );
    r.release_scene(b);
    assert_eq!(r.material_count(), before + 1);
    r.release_scene(c);
    assert_eq!(r.material_count(), before);
}
