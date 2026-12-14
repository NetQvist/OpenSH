//! Cost of the sea's reflections (`documentation/rendering/reflections.md`): the convoy of
//! `stress_cull` (48 ships) on a sea at 6 m/s, seen from a bridge in its middle, at
//! 1920×1080 and 2560×1440 with reflections off, low and high; prints the GPU time of the
//! reflection and forward passes and the whole frame, the CPU record time and the
//! reflection pass's draws. `#[ignore]`; run with `cargo test -p opensh-render --release
//! --test it -- stress_reflection --ignored --nocapture`.

use glam::{DVec2, Vec3};
use opensh_render::{
    Camera, GraphicsSettings, OceanCascade, OceanFrame, Reflections, RenderError, Renderer,
    RendererOptions,
};

#[test]
#[ignore]
fn stress_reflection_cost() {
    let mut r = match Renderer::new(RendererOptions::default()) {
        Ok(r) => r,
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping: {why}");
            return;
        }
        Err(e) => panic!("{e}"),
    };
    if !r.set_gpu_timing(true) {
        eprintln!("skipping: no GPU timestamps");
        return;
    }
    let sea = opensh_ocean::SeaState::wind(6.0, DVec2::new(0.8, -0.6));
    let field = opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).unwrap();
    let grids = field.evaluate(60.0, 8);
    r.set_ocean(Some(&OceanFrame {
        cascades: grids
            .cascades
            .iter()
            .map(|c| OceanCascade {
                patch_size: c.patch_size,
                resolution: c.resolution as u32,
                displacement: &c.displacement,
                derivatives: &c.derivatives,
            })
            .collect(),
        origin: DVec2::new(1.0e6, 2.0e5),
        sea_level: 0.0,
        wind_speed: 6.0,
    }))
    .unwrap();
    let scene = r.upload_scene(&super::stress_cull::convoy()).unwrap();
    let eye = Camera::look_at(
        Vec3::new(260.0, 9.0, 40.0),
        Vec3::new(260.0, 6.0, -1000.0),
        0.75,
        0.3,
        20_000.0,
    );
    let frame = scene.frame(eye);
    let modes = [
        (Reflections::Off, "off"),
        (Reflections::Low, "low"),
        (Reflections::High, "high"),
    ];
    for (w, h) in [(1920, 1080), (2560, 1440)] {
        // Rounds alternating the modes; the least time of each (the GPU is shared and its
        // clocks vary).
        let mut best = [(u64::MAX, f32::MAX, f32::MAX, f32::MAX); 3];
        let mut draws = [(0, 0); 3];
        for _ in 0..12 {
            for (k, (q, _)) in modes.iter().enumerate() {
                r.set_graphics(GraphicsSettings {
                    reflections: *q,
                    ..r.graphics()
                });
                for i in 0..16 {
                    r.render_image(&frame, w, h).unwrap();
                    let b = &mut best[k];
                    b.0 = b.0.min(r.last_frame_stats().cpu_micros);
                    if i > 3
                        && let Some(t) = r.gpu_times()
                    {
                        b.1 = b.1.min(t.passes[1]);
                        b.2 = b.2.min(t.passes[2]);
                        b.3 = b.3.min(t.total);
                    }
                }
                let st = r.last_frame_stats();
                draws[k] = (st.reflection_draw_calls, st.reflection_instances);
            }
        }
        for (k, (_, name)) in modes.iter().enumerate() {
            let (cpu, reflect, forward, total) = best[k];
            println!(
                "{w}x{h} {name:4}: gpu reflect {reflect:5.2} forward {forward:5.2} total \
                 {total:5.2} ms (+{:4.2}) | cpu {cpu:5} µs | reflection draws {:4} inst {:5}",
                total - best[0].3,
                draws[k].0,
                draws[k].1
            );
        }
    }
}
