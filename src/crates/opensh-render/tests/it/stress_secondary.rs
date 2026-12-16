//! Cost of the secondary view (`documentation/rendering/secondary-view.md`, "Secondary view"): frame
//! time at 1920×1080 with the sea and the demo scene, without and with an event-camera
//! sized secondary view (the layout's 228×150 at 1080 lines: 321×211). `#[ignore]`; run
//! with `cargo test -p opensh-render --release --test stress_secondary -- --ignored
//! --nocapture`.

use std::time::Instant;

use glam::{DVec2, Vec3};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::{
    OceanCascade, OceanFrame, RenderError, Renderer, RendererOptions, SecondaryView, demo,
};

#[test]
#[ignore]
fn stress_secondary_cost() {
    let mut r = match Renderer::new(RendererOptions::default()) {
        Ok(r) => r,
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping: {why}");
            return;
        }
        Err(e) => panic!("{e}"),
    };
    let sea = opensh_ocean::SeaState::wind(8.0, DVec2::new(0.8, -0.6));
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
        sea_level: -0.5,
        wind_speed: 8.0,
    }))
    .unwrap();
    let scene = r.upload_scene(&demo::demo_scene()).unwrap();
    let cam = Camera::look_at(
        Vec3::new(12.0, 6.0, 12.0),
        Vec3::ZERO,
        DEFAULT_FOV_Y,
        0.1,
        100_000.0,
    );
    let desc = scene.frame(cam);
    let time = |r: &mut Renderer| {
        r.render_image(&desc, 1920, 1080).unwrap();
        let n = 20;
        let t = Instant::now();
        for _ in 0..n {
            r.render_image(&desc, 1920, 1080).unwrap();
        }
        t.elapsed().as_secs_f64() * 1e3 / f64::from(n)
    };
    let view = SecondaryView {
        camera: Camera::look_at(
            Vec3::new(-6.0, 2.0, 4.0),
            Vec3::new(0.0, 0.0, -4.0),
            DEFAULT_FOV_Y,
            0.1,
            100_000.0,
        ),
        width: 321,
        height: 211,
        world: None,
        blur: 0.0,
    };
    let (mut off, mut on) = (f64::MAX, f64::MAX);
    let mut cpu = (0, 0);
    for _ in 0..30 {
        r.set_secondary_view(None).unwrap();
        off = off.min(time(&mut r));
        cpu.0 = r.last_frame_stats().cpu_micros;
        r.set_secondary_view(Some(view.clone())).unwrap();
        on = on.min(time(&mut r));
        cpu.1 = r.last_secondary_stats().unwrap().cpu_micros;
    }
    r.set_ocean(None).unwrap();
    let (mut off_dry, mut on_dry) = (f64::MAX, f64::MAX);
    for _ in 0..30 {
        r.set_secondary_view(None).unwrap();
        off_dry = off_dry.min(time(&mut r));
        r.set_secondary_view(Some(view.clone())).unwrap();
        on_dry = on_dry.min(time(&mut r));
    }
    println!("without the sea: {off_dry:.2} ms, with the view {on_dry:.2} ms");
    println!(
        "frame + readback at 1920x1080: without {off:.2} ms, with a 321x211 secondary view \
         {on:.2} ms (+{:.2} ms); CPU record main {} us, secondary {} us",
        on - off,
        cpu.0,
        cpu.1
    );
}
