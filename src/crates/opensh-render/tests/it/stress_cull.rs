//! Cost of instance culling (`documentation/rendering/frame.md`, "Culling"): synthetic
//! convoy, harbour and periscope scenes at 1920×1080 with shadows, drawn without culling
//! ([`CullSettings::OFF`]) and with the default culling; prints draw calls, instances,
//! triangles, shadow draws and instances, CPU record time and GPU shadow/forward time.
//! `#[ignore]`; run with `cargo test -p opensh-render --release --test it --
//! stress_cull --ignored --nocapture`.

use glam::{Mat4, Quat, Vec3, Vec4};
use opensh_render::primitives::{cuboid, uv_sphere};
use opensh_render::scene::{MaterialDesc, MeshData, SceneDesc};
use opensh_render::{Camera, CullSettings, RenderError, Renderer, RendererOptions};

/// A mesh scaled per axis (hulls from a sphere).
fn scaled(mut m: MeshData, s: Vec3) -> MeshData {
    for p in &mut m.positions {
        *p *= s;
    }
    m
}

/// `classes` ship types, each a hull, a superstructure, 4 fitting meshes (×6 each) and a
/// crew figure (×8), with materials of their own.
fn ship_meshes(s: &mut SceneDesc, classes: usize) -> Vec<Vec<(usize, usize, Vec<Mat4>)>> {
    (0..classes)
        .map(|c| {
            let len = 60.0 + 25.0 * c as f32;
            let mat = |s: &mut SceneDesc, k: f32| {
                s.add_material(MaterialDesc {
                    label: format!("ship {c} {k}"),
                    base_color_factor: Vec4::new(0.3 + 0.1 * k, 0.32, 0.35, 1.0),
                    ..Default::default()
                })
            };
            let hull = s.add_mesh(scaled(
                uv_sphere(1.0, 96, 48),
                Vec3::new(5.0, 6.0, len / 2.0),
            ));
            let sup = s.add_mesh(cuboid(Vec3::new(4.0, 4.0, len / 8.0)));
            let mut parts = vec![
                (hull, mat(s, 0.0), vec![Mat4::IDENTITY]),
                (
                    sup,
                    mat(s, 1.0),
                    vec![Mat4::from_translation(Vec3::Y * 8.0)],
                ),
            ];
            for f in 0..4 {
                let m = s.add_mesh(uv_sphere(0.6 + 0.2 * f as f32, 24, 12));
                let at = (0..6)
                    .map(|i| {
                        Mat4::from_translation(Vec3::new(
                            if i % 2 == 0 { -3.0 } else { 3.0 },
                            6.5,
                            (i as f32 - 2.5) * len / 7.0 + f as f32,
                        ))
                    })
                    .collect();
                parts.push((m, mat(s, 2.0 + f as f32), at));
            }
            let crew = s.add_mesh(scaled(uv_sphere(1.0, 16, 8), Vec3::new(0.3, 0.9, 0.3)));
            let at = (0..8)
                .map(|i| Mat4::from_translation(Vec3::new(1.0, 7.0, i as f32 * 3.0 - 12.0)))
                .collect();
            parts.push((crew, mat(s, 7.0), at));
            parts
        })
        .collect()
}

fn place(s: &mut SceneDesc, ship: &[(usize, usize, Vec<Mat4>)], pose: Mat4) {
    for (mesh, mat, at) in ship {
        for t in at {
            s.add_instance(*mesh, *mat, pose * *t);
        }
    }
}

/// The forward GPU interval includes the camera depth pass but excludes
/// the cascades. Compare their two- and four-cascade settings at equal
/// map resolution to isolate the new work in a close exterior view.
#[test]
#[ignore]
fn stress_contact_cost() {
    let Some(mut r) = crate::common::renderer() else {
        return;
    };
    if !r.set_gpu_timing(true) {
        return;
    }
    let mut scene = SceneDesc::default();
    let classes = ship_meshes(&mut scene, 1);
    place(&mut scene, &classes[0], Mat4::IDENTITY);
    let scene = r.upload_scene(&scene).unwrap();
    for distance in [18.0, 40.0] {
        let camera = Camera::look_at(
            Vec3::new(distance, 13.0, 6.0),
            Vec3::Y * 6.0,
            0.85,
            0.1,
            1000.0,
        );
        let frame = scene.frame(camera);
        for cascades in [2, 4] {
            r.set_shadow_settings(opensh_render::ShadowSettings {
                cascades,
                ..Default::default()
            });
            let mut timings = Vec::new();
            for i in 0..36 {
                r.render_image(&frame, 1920, 1080).unwrap();
                if i >= 8
                    && let Some(times) = r.gpu_times()
                {
                    timings.push(times.passes[2]);
                }
            }
            timings.sort_by(|x, y| x.total_cmp(y));
            if let Some(t) = timings.get(timings.len() / 2) {
                eprintln!("distance {distance} m, {cascades} cascades, median forward {t:.3} ms");
            }
        }
    }
}

/// 48 ships in 8 columns × 6 rows, 500 m apart, round the camera's position.
pub(crate) fn convoy() -> SceneDesc {
    let mut s = SceneDesc::default();
    let classes = ship_meshes(&mut s, 6);
    for row in 0..6 {
        for col in 0..8 {
            let pose = Mat4::from_translation(Vec3::new(
                (col as f32 - 3.5) * 500.0,
                0.0,
                (row as f32 - 2.5) * 500.0,
            ));
            place(&mut s, &classes[(row * 8 + col) % 6], pose);
        }
    }
    s
}

/// A harbour: 400 buildings and 40 cranes round the camera, 12 ships at the quays.
fn harbour() -> SceneDesc {
    let mut s = SceneDesc::default();
    let classes = ship_meshes(&mut s, 3);
    let house = s.add_mesh(cuboid(Vec3::new(8.0, 6.0, 10.0)));
    let crane = s.add_mesh(cuboid(Vec3::new(1.0, 20.0, 1.0)));
    let stone = s.add_material(MaterialDesc {
        label: "stone".into(),
        ..Default::default()
    });
    for i in 0..400 {
        let a = i as f32 * 2.399;
        let r = 60.0 + 4.0 * i as f32;
        let t = Mat4::from_rotation_translation(
            Quat::from_rotation_y(a),
            Vec3::new(a.cos() * r, 6.0, a.sin() * r),
        );
        s.add_instance(house, stone, t);
    }
    for i in 0..40 {
        let a = i as f32 * 0.157;
        s.add_instance(
            crane,
            stone,
            Mat4::from_translation(Vec3::new(a.cos() * 120.0, 20.0, a.sin() * 120.0)),
        );
    }
    for i in 0..12 {
        let a = i as f32 * std::f32::consts::FRAC_PI_6;
        let pose = Mat4::from_rotation_translation(
            Quat::from_rotation_y(a),
            Vec3::new(a.cos() * 200.0, 0.0, a.sin() * 200.0),
        );
        place(&mut s, &classes[i % 3], pose);
    }
    s
}

fn measure(r: &mut Renderer, s: &SceneDesc, cam: Camera, name: &str) {
    let up = r.upload_scene(s).unwrap();
    let frame = up.frame(cam);
    for (label, cull) in [("off", CullSettings::OFF), ("on", CullSettings::default())] {
        r.set_cull_settings(cull);
        let (mut cpu, mut shadow, mut forward) = (u64::MAX, f32::MAX, f32::MAX);
        for i in 0..40 {
            r.render_image(&frame, 1920, 1080).unwrap();
            cpu = cpu.min(r.last_frame_stats().cpu_micros);
            if i > 4
                && let Some(t) = r.gpu_times()
            {
                shadow = shadow.min(t.passes[0]);
                forward = forward.min(t.passes[2]);
            }
        }
        let st = r.last_frame_stats();
        println!(
            "{name:9} {label:3}: draws {:4} inst {:5} culled {:5} tris {:9} | shadow draws {:5} \
             inst {:6} | cpu {:6} µs | gpu shadow {:6.2} forward {:6.2} ms",
            st.draw_calls,
            st.instances,
            st.culled_instances,
            st.triangles,
            st.shadow_draw_calls,
            st.shadow_instances,
            cpu,
            shadow,
            forward
        );
    }
    r.release_scene(up);
}

#[test]
#[ignore]
fn stress_cull_cost() {
    let mut r = match Renderer::new(RendererOptions::default()) {
        Ok(r) => r,
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping: {why}");
            return;
        }
        Err(e) => panic!("{e}"),
    };
    r.set_gpu_timing(true);
    let fov = 0.75;
    // On the bridge in the convoy's middle, looking ahead: half of it behind.
    let eye = Camera::look_at(
        Vec3::new(260.0, 9.0, 40.0),
        Vec3::new(260.0, 6.0, -1000.0),
        fov,
        0.3,
        20_000.0,
    );
    measure(&mut r, &convoy(), eye, "convoy");
    // The periscope at high zoom on a ship 1.5 km ahead.
    let scope = Camera::look_at(
        Vec3::new(260.0, 5.0, 40.0),
        Vec3::new(250.0, 5.0, -1250.0),
        fov / 6.0,
        0.3,
        20_000.0,
    );
    measure(&mut r, &convoy(), scope, "periscope");
    let quay = Camera::look_at(
        Vec3::new(0.0, 12.0, 0.0),
        Vec3::new(150.0, 4.0, 100.0),
        fov,
        0.3,
        20_000.0,
    );
    measure(&mut r, &harbour(), quay, "harbour");
}
