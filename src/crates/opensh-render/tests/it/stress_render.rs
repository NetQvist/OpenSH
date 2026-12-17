//! Render timings (`instructions/testing.md`, tier "stress"): `#[ignore]`, run with
//! `cargo test -p opensh-render --release --test stress_render -- --ignored --nocapture`.
//! Skips without a GPU adapter.

use std::time::Instant;

use opensh_render::camera::{DEFAULT_FOV_Y, Orbit};
use opensh_render::exposure::ExposureSettings;
use opensh_render::{RenderError, Renderer, RendererOptions, demo};

/// Average frame + readback time of the demo at 1920×1080, manual vs auto exposure (the
/// difference is the cost of the histogram and reduction passes).
#[test]
#[ignore]
fn stress_render_exposure_cost() {
    let mut r = match Renderer::new(RendererOptions::default()) {
        Ok(r) => r,
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping: {why}");
            return;
        }
        Err(e) => panic!("{e}"),
    };
    let scene = r.upload_scene(&demo::demo_scene()).unwrap();
    let cam = Orbit::frame(scene.bounds, 0.3, 0.5, DEFAULT_FOV_Y, 16.0 / 9.0)
        .camera(scene.bounds.radius());
    let frame = scene.frame(cam);
    let time = |r: &mut Renderer, settings: ExposureSettings| {
        r.set_exposure_settings(settings);
        r.render_image(&frame, 1920, 1080).unwrap();
        let n = 100;
        let t = Instant::now();
        for _ in 0..n {
            r.render_image(&frame, 1920, 1080).unwrap();
        }
        t.elapsed().as_secs_f64() * 1e3 / f64::from(n)
    };
    // Interleaved rounds against drift; the best round of each counts.
    let (mut manual, mut auto) = (f64::MAX, f64::MAX);
    for _ in 0..3 {
        manual = manual.min(time(&mut r, ExposureSettings::MANUAL));
        auto = auto.min(time(&mut r, ExposureSettings::AUTO));
    }
    eprintln!(
        "1920x1080 demo, frame + readback: manual {manual:.3} ms, auto {auto:.3} ms \
         (exposure passes ≈ {:.3} ms)",
        auto - manual
    );
}

/// Ocean cost at 1920×1080: frame + readback with and without the sea (looking over it
/// from 10 m at noon), per grid quality, and the per-frame `set_ocean` cost (CPU mips,
/// foam threshold and texture upload of 3 × 256² × 2 grids).
#[test]
#[ignore]
fn stress_render_ocean_cost() {
    use glam::{DVec2, Vec3};
    use opensh_render::camera::Camera;
    use opensh_render::sky::sun_direction;
    use opensh_render::{Lighting, OceanCascade, OceanFrame, OceanSettings, SceneDesc, SkyDesc};
    let mut r = match Renderer::new(RendererOptions::default()) {
        Ok(r) => r,
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping: {why}");
            return;
        }
        Err(e) => panic!("{e}"),
    };
    let sea = opensh_ocean::SeaState::wind(10.0, DVec2::new(0.8, -0.6));
    let field = opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).unwrap();
    let grids = field.evaluate(60.0, 8);
    let frame = OceanFrame {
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
        wind_speed: 10.0,
    };
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun_direction(160.0, 60.0), SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    let cam = Camera::look_at(
        Vec3::new(0.0, 10.0, 0.0),
        Vec3::new(0.0, 8.0, -100.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    let desc = scene.frame(cam);
    let time = |r: &mut Renderer| {
        r.render_image(&desc, 1920, 1080).unwrap();
        let n = 50;
        let t = Instant::now();
        for _ in 0..n {
            r.render_image(&desc, 1920, 1080).unwrap();
        }
        t.elapsed().as_secs_f64() * 1e3 / f64::from(n)
    };
    let mut off = f64::MAX;
    let mut on = [f64::MAX; 3];
    let qualities = [256, 512, 1024];
    for _ in 0..3 {
        r.set_ocean(None).unwrap();
        off = off.min(time(&mut r));
        r.set_ocean(Some(&frame)).unwrap();
        for (i, segments) in qualities.iter().enumerate() {
            r.set_ocean_settings(OceanSettings {
                segments: *segments,
                ..Default::default()
            });
            on[i] = on[i].min(time(&mut r));
        }
    }
    let triangles = r.last_frame_stats().ocean_triangles;
    let n = 50;
    let t = Instant::now();
    for _ in 0..n {
        r.set_ocean(Some(&frame)).unwrap();
    }
    let upload = t.elapsed().as_secs_f64() * 1e3 / f64::from(n);
    eprintln!(
        "1920x1080 sea, frame + readback: no ocean {off:.3} ms; ocean 256 segments {:.3} ms, \
         512 {:.3} ms, 1024 {:.3} ms ({triangles} triangles at 1024); set_ocean {upload:.3} ms \
         ({:?})",
        on[0],
        on[1],
        on[2],
        r.ocean_texture_format()
    );
}

/// Effects cost at 1920×1080 (`documentation/rendering/effects/README.md`, "Effects"): a sea with 10
/// wakes, 3 explosions/water columns and 5 smoke columns (funnels and fires) seen from
/// 30 m; frame + readback with effects off, wakes only and everything, and the CPU record
/// time (particle generation, self-shadow, aerial perspective, sort).
#[test]
#[ignore]
fn stress_render_effects_cost() {
    use glam::{DVec2, Vec3};
    use opensh_render::camera::Camera;
    use opensh_render::sky::sun_direction;
    use opensh_render::{
        EffectsFrame, EffectsSettings, Lighting, OceanCascade, OceanFrame, PointEffect,
        PointEffectKind, SceneDesc, SkyDesc, SmokeEmitter, SmokeKind, Wake, WakeKind,
    };
    let mut r = match Renderer::new(RendererOptions::default()) {
        Ok(r) => r,
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping: {why}");
            return;
        }
        Err(e) => panic!("{e}"),
    };
    let sea = opensh_ocean::SeaState::wind(6.0, DVec2::new(0.8, -0.6));
    let grids = opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1)
        .unwrap()
        .evaluate(100.0, 8);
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
        origin: DVec2::ZERO,
        sea_level: 0.0,
        wind_speed: 6.0,
    }))
    .unwrap();
    let position = |i: usize| {
        Vec3::new(
            -400.0 + 90.0 * i as f32,
            0.0,
            -300.0 - 60.0 * (i % 4) as f32,
        )
    };
    let wakes: Vec<Wake<'_>> = (0..10)
        .map(|i| Wake {
            position: position(i),
            heading: i as f32 * 0.63,
            speed: 4.0 + i as f32 * 0.6,
            beam: 8.0 + (i % 3) as f32 * 3.0,
            length: 80.0 + (i % 4) as f32 * 20.0,
            kind: WakeKind::Hull,
            hull_strip: None,
            bow_spray: None,
            run: 0.0,
            trail: &[],
        })
        .collect();
    let points: Vec<PointEffect> = (0..3)
        .map(|i| PointEffect {
            kind: if i == 1 {
                PointEffectKind::Explosion
            } else {
                PointEffectKind::WaterColumn
            },
            position: position(2 + 3 * i),
            age: 2.0 + i as f32,
            strength: 1.0,
            seed: i as u32,
        })
        .collect();
    let smoke: Vec<SmokeEmitter> = (0..5)
        .map(|i| SmokeEmitter {
            position: position(2 * i) + Vec3::Y * 20.0,
            velocity: Vec3::new(0.0, 0.0, -6.0),
            size: 4.0 + 2.0 * (i % 2) as f32,
            density: 0.8,
            kind: if i % 2 == 0 {
                SmokeKind::Funnel
            } else {
                SmokeKind::Fire
            },
            seed: 100 + i as u32,
            out_for: 0.0,
        })
        .collect();
    r.set_effects(Some(&EffectsFrame {
        time: 1800.0,
        wind: Vec3::new(6.0, 0.0, -2.0),
        wakes: &wakes,
        points: &points,
        smoke: &smoke,
    }));
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun_direction(200.0, 45.0), SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    let cam = Camera::look_at(
        Vec3::new(0.0, 30.0, 150.0),
        Vec3::new(0.0, 20.0, -300.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    let frame = scene.frame(cam);
    let time = |r: &mut Renderer, settings: EffectsSettings| {
        r.set_effects_settings(settings);
        r.render_image(&frame, 1920, 1080).unwrap();
        let n: u32 = 50;
        let mut cpu = 0;
        let t = Instant::now();
        for _ in 0..n {
            r.render_image(&frame, 1920, 1080).unwrap();
            cpu += r.last_frame_stats().cpu_micros;
        }
        (
            t.elapsed().as_secs_f64() * 1e3 / f64::from(n),
            cpu / u64::from(n),
        )
    };
    let wakes_only = EffectsSettings {
        particles: false,
        ..Default::default()
    };
    let (mut off, mut wk, mut all) = ((f64::MAX, 0), (f64::MAX, 0), (f64::MAX, 0));
    for _ in 0..3 {
        let o = time(&mut r, EffectsSettings::OFF);
        let w = time(&mut r, wakes_only);
        let a = time(&mut r, EffectsSettings::default());
        if o.0 < off.0 {
            off = o;
        }
        if w.0 < wk.0 {
            wk = w;
        }
        if a.0 < all.0 {
            all = a;
        }
    }
    let s = r.last_frame_stats();
    eprintln!(
        "1920x1080, frame + readback (CPU record): off {:.3} ms ({} µs), wakes {:.3} ms ({} µs), \
         all {:.3} ms ({} µs); {} wakes, {} particles",
        off.0, off.1, wk.0, wk.1, all.0, all.1, s.wakes, s.effect_particles
    );
    // The same with the hulls in the water ("Hulls in the water"): the ten hulls, the
    // nearest one surfacing 2 s ago.
    let hulls: Vec<opensh_render::HullWater> = wakes
        .iter()
        .enumerate()
        .map(|(i, w)| opensh_render::HullWater {
            position: w.position,
            heading: w.heading,
            speed: w.speed,
            length: w.length,
            beam: w.beam,
            deck: if i == 4 { 1.0 } else { 4.0 },
            rise_rate: if i == 4 { 0.3 } else { 0.0 },
            crossing_age: if i == 4 { 2.0 } else { f32::INFINITY },
            tower: 0.0,
            tower_height: 0.0,
            seed: i as u32,
            wash: 0.0,
            pitch: 0.0,
            roll: 0.0,
            cut: None,
        })
        .collect();
    r.set_hull_water(Some(&opensh_render::HullWaterFrame { hulls: &hulls }));
    let mut hw = (f64::MAX, 0);
    for _ in 0..3 {
        let a = time(&mut r, EffectsSettings::default());
        if a.0 < hw.0 {
            hw = a;
        }
    }
    eprintln!(
        "with hulls in the water: all {:.3} ms ({} µs); {} particles",
        hw.0,
        hw.1,
        r.last_frame_stats().effect_particles
    );
}

/// Sinking-ship cost at 1920×1080 (`documentation/rendering/sinking.md`, "Sinking ships"): three
/// burning ships (two fires each, oil, one of them broken in two) at different stages,
/// seen from 30 m; frame + readback and CPU record time with and without the ships. The
/// hull meshes are not drawn: this is the cost of the effects (particles, sea patches,
/// lights, wet boxes).
#[test]
#[ignore]
fn stress_render_sinking_cost() {
    use glam::{DVec2, Mat4, Vec3};
    use opensh_render::camera::Camera;
    use opensh_render::sky::sun_direction;
    use opensh_render::{
        FireSpot, HullBox, Lighting, OceanCascade, OceanFrame, SceneDesc, ShipLoss, ShipVisual,
        ShipsFrame, SkyDesc,
    };
    let mut r = match Renderer::new(RendererOptions::default()) {
        Ok(r) => r,
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping: {why}");
            return;
        }
        Err(e) => panic!("{e}"),
    };
    let sea = opensh_ocean::SeaState::wind(6.0, DVec2::new(0.8, -0.6));
    let grids = opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1)
        .unwrap()
        .evaluate(100.0, 8);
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
        origin: DVec2::ZERO,
        sea_level: 0.0,
        wind_speed: 6.0,
    }))
    .unwrap();
    let fires = [
        FireSpot {
            position: Vec3::new(0.0, 6.0, -25.0),
            size: 7.0,
            intensity: 1.0,
            big: true,
        },
        FireSpot {
            position: Vec3::new(0.0, 6.0, 30.0),
            size: 5.0,
            intensity: 0.8,
            big: false,
        },
    ];
    let hull = HullBox {
        centre: Vec3::ZERO,
        length: 130.0,
        beam: 17.0,
        draught: 8.0,
        freeboard: 6.0,
    };
    let losses = [
        (ShipLoss::Founder, 120.0, -2.0),
        (ShipLoss::PlungeBow, 40.0, -6.0),
        (ShipLoss::BreakInTwo, 30.0, -3.0),
    ];
    let ships: Vec<ShipVisual<'_>> = losses
        .iter()
        .enumerate()
        .map(|(i, &(loss, t, y))| ShipVisual {
            pose: Mat4::from_translation(Vec3::new(-250.0 + 250.0 * i as f32, y, -350.0))
                * Mat4::from_rotation_y(0.4 * i as f32),
            hull,
            velocity: Vec3::ZERO,
            loss: Some(loss),
            since_loss: t,
            damaged_for: t + 200.0,
            break_z: 0.0,
            fires: &fires,
            oil: 0.6,
            seed: i as u32,
        })
        .collect();
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun_direction(200.0, 45.0), SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    let cam = Camera::look_at(
        Vec3::new(0.0, 30.0, 150.0),
        Vec3::new(0.0, 20.0, -350.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    let frame = scene.frame(cam);
    let time = |r: &mut Renderer, on: bool| {
        let ships_frame = ShipsFrame {
            time: 900.0,
            wind: Vec3::new(6.0, 0.0, -2.0),
            ships: &ships,
        };
        r.set_ships(on.then_some(&ships_frame));
        r.render_image(&frame, 1920, 1080).unwrap();
        let n: u32 = 50;
        let mut cpu = 0;
        let t = Instant::now();
        for _ in 0..n {
            r.render_image(&frame, 1920, 1080).unwrap();
            cpu += r.last_frame_stats().cpu_micros;
        }
        (
            t.elapsed().as_secs_f64() * 1e3 / f64::from(n),
            cpu / u64::from(n),
        )
    };
    let (mut off, mut on) = ((f64::MAX, 0), (f64::MAX, 0));
    for _ in 0..3 {
        let o = time(&mut r, false);
        let a = time(&mut r, true);
        if o.0 < off.0 {
            off = o;
        }
        if a.0 < on.0 {
            on = a;
        }
    }
    let s = r.last_frame_stats();
    eprintln!(
        "1920x1080, frame + readback (CPU record): no ships {:.3} ms ({} µs), 3 sinking ships \
         {:.3} ms ({} µs); {} particles",
        off.0, off.1, on.0, on.1, s.effect_particles
    );
}

/// Cost of a busy gun action (`documentation/rendering/gunfire.md`, "Gunfire and air combat"): 30
/// recent muzzle flashes, 24 tracers, 12 splashes, 12 flak bursts, a bomb stick, propeller
/// discs, a burning aircraft and a crash, 1920×1080 over the sea.
#[test]
#[ignore]
fn stress_render_combat_cost() {
    use glam::{DVec2, Vec3};
    use opensh_render::camera::Camera;
    use opensh_render::sky::sun_direction;
    use opensh_render::{
        Burst, BurstKind, CombatFrame, Crash, FallingStore, Lighting, MuzzleFlash, OceanCascade,
        OceanFrame, PropDisc, SceneDesc, ShellVisual, SkyDesc, SmokeTrail, StoreKind,
    };
    let mut r = match Renderer::new(RendererOptions::default()) {
        Ok(r) => r,
        Err(RenderError::NoAdapter(why)) => {
            eprintln!("skipping: {why}");
            return;
        }
        Err(e) => panic!("{e}"),
    };
    let sea = opensh_ocean::SeaState::wind(6.0, DVec2::new(0.8, -0.6));
    let grids = opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1)
        .unwrap()
        .evaluate(100.0, 8);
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
        origin: DVec2::ZERO,
        sea_level: 0.0,
        wind_speed: 6.0,
    }))
    .unwrap();
    let now = 500.0;
    let flashes: Vec<MuzzleFlash> = (0..30)
        .map(|i| MuzzleFlash {
            position: Vec3::new(-6.0 + 0.4 * i as f32, 5.0, -20.0),
            direction: Vec3::new(0.2, 0.15, -1.0),
            fired: now - 0.2 * i as f64,
            calibre: if i % 10 == 0 { 0.088 } else { 0.02 },
            seed: i,
            effect: None,
        })
        .collect();
    let shells: Vec<ShellVisual> = (0..24)
        .map(|i| ShellVisual {
            origin: Vec3::new(0.0, 5.0, -20.0),
            end: Vec3::new(-100.0 + 12.0 * i as f32, 120.0, -500.0),
            fired: now - 0.9 + 0.03 * i as f64,
            impact: now + 0.5 + 0.03 * i as f64,
            calibre: 0.02,
            tracer: true,
            seed: i,
            trace: None,
        })
        .collect();
    let mut bursts: Vec<Burst> = (0..12)
        .map(|i| Burst {
            kind: BurstKind::Splash,
            position: Vec3::new(-80.0 + 15.0 * i as f32, 0.0, -300.0 - 10.0 * i as f32),
            time: now - 0.5 * i as f64,
            size: if i % 3 == 0 { 0.088 } else { 0.02 },
            seed: i,
            effect: None,
        })
        .collect();
    bursts.extend((0..12).map(|i| Burst {
        kind: BurstKind::Flak,
        position: Vec3::new(-60.0 + 12.0 * i as f32, 110.0, -350.0),
        time: now - 0.7 * i as f64,
        size: 0.088,
        seed: 40 + i,
        effect: None,
    }));
    let stores: Vec<FallingStore> = (0..4)
        .map(|i| FallingStore {
            kind: StoreKind::Bomb,
            position: Vec3::new(30.0, 80.0 - 5.0 * i as f32, -200.0 - 18.0 * i as f32),
            velocity: Vec3::new(0.0, -40.0, -120.0),
            length: 2.0,
            diameter: 0.45,
        })
        .collect();
    let props: Vec<PropDisc> = (0..4)
        .map(|i| PropDisc {
            hub: Vec3::new(-100.0 + 60.0 * i as f32, 90.0, -400.0),
            axis: Vec3::NEG_Z,
            radius: 1.8,
            strength: 1.0,
        })
        .collect();
    let trails = [SmokeTrail {
        position: Vec3::new(120.0, 70.0, -400.0),
        velocity: Vec3::new(-20.0, -25.0, -60.0),
        size: 20.0,
        density: 1.0,
        burning: true,
        falling: true,
        seed: 1,
        effect: None,
    }];
    let crashes = [Crash {
        position: Vec3::new(-150.0, 0.0, -450.0),
        time: now - 6.0,
        size: 20.0,
        seed: 9,
        effect: None,
    }];
    let scene = r
        .upload_scene(&SceneDesc {
            lighting: Lighting::daylight(sun_direction(200.0, 45.0), SkyDesc::default()),
            ..Default::default()
        })
        .unwrap();
    let cam = Camera::look_at(
        Vec3::new(0.0, 12.0, 20.0),
        Vec3::new(0.0, 40.0, -350.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    let frame = scene.frame(cam);
    let time = |r: &mut Renderer, on: bool| {
        let combat = CombatFrame {
            time: now,
            wind: Vec3::new(6.0, 0.0, -2.0),
            flashes: &flashes,
            shells: &shells,
            bursts: &bursts,
            stores: &stores,
            props: &props,
            trails: &trails,
            crashes: &crashes,
            beams: &[],
            star_shells: &[],
        };
        r.set_combat(on.then_some(&combat));
        r.render_image(&frame, 1920, 1080).unwrap();
        let n: u32 = 50;
        let mut cpu = 0;
        let t = Instant::now();
        for _ in 0..n {
            r.render_image(&frame, 1920, 1080).unwrap();
            cpu += r.last_frame_stats().cpu_micros;
        }
        (
            t.elapsed().as_secs_f64() * 1e3 / f64::from(n),
            cpu / u64::from(n),
        )
    };
    let (mut off, mut on) = ((f64::MAX, 0), (f64::MAX, 0));
    for _ in 0..3 {
        let o = time(&mut r, false);
        let a = time(&mut r, true);
        if o.0 < off.0 {
            off = o;
        }
        if a.0 < on.0 {
            on = a;
        }
    }
    eprintln!(
        "1920x1080, frame + readback (CPU record): no combat {:.3} ms ({} µs), busy gun action \
         {:.3} ms ({} µs); {} particles",
        off.0,
        off.1,
        on.0,
        on.1,
        r.last_frame_stats().effect_particles
    );
}

/// Cost of many point lights (`documentation/rendering/lighting.md`, "Point lights"): the
/// convoy of `stress_cull` (48 ships) on a sea at 6 m/s at night, seen from a bridge in its
/// middle at 1920×1080, its ships burning with 0, 8, 24 and 64 fires (particles off, so only
/// the lights differ); prints the forward pass's GPU time (hulls and sea) and the whole
/// frame's, the least of alternating rounds. At dusk and by day too, where the lights reach
/// less far.
#[test]
#[ignore]
fn stress_render_many_lights_cost() {
    use glam::{DVec2, Mat4, Vec3};
    use opensh_render::{
        Background, Camera, EffectsSettings, FireSpot, HullBox, Lighting, OceanCascade, OceanFrame,
        ShipVisual, ShipsFrame,
    };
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
    r.set_effects_settings(EffectsSettings {
        particles: false,
        ..EffectsSettings::default()
    });
    let sea = opensh_ocean::SeaState::wind(6.0, DVec2::new(0.8, -0.6));
    let grids = opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1)
        .unwrap()
        .evaluate(60.0, 8);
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
    let eye = Camera::look_at(
        Vec3::new(260.0, 9.0, 40.0),
        Vec3::new(260.0, 6.0, -1000.0),
        0.75,
        0.3,
        20_000.0,
    );
    let one = [FireSpot {
        position: Vec3::new(0.0, 6.0, -20.0),
        size: 5.0,
        intensity: 1.0,
        big: true,
    }];
    let two = [
        one[0],
        FireSpot {
            position: Vec3::new(0.0, 6.0, 25.0),
            ..one[0]
        },
    ];
    // The convoy's ships, nearest the eye first.
    let mut poses: Vec<Mat4> = (0..48)
        .map(|i| {
            let (row, col) = (i / 8, i % 8);
            Mat4::from_translation(Vec3::new(
                (col as f32 - 3.5) * 500.0,
                0.0,
                (row as f32 - 2.5) * 500.0,
            ))
        })
        .collect();
    poses.sort_by(|a, b| {
        let d = |m: &Mat4| m.w_axis.truncate().distance(eye.position);
        d(a).total_cmp(&d(b))
    });
    let hull = HullBox {
        centre: Vec3::ZERO,
        length: 120.0,
        beam: 16.0,
        draught: 7.0,
        freeboard: 6.0,
    };
    // `lights` fires over the convoy: one per ship from the nearest, then a second.
    let ships_with = |lights: usize| -> Vec<ShipVisual<'_>> {
        poses
            .iter()
            .enumerate()
            .map(|(i, &pose)| {
                let n = lights / 48 + usize::from(i < lights % 48);
                ShipVisual {
                    pose,
                    hull,
                    velocity: Vec3::ZERO,
                    loss: None,
                    since_loss: 0.0,
                    damaged_for: 300.0,
                    break_z: 0.0,
                    fires: if n >= 2 {
                        &two
                    } else if n == 1 {
                        &one
                    } else {
                        &[]
                    },
                    oil: 0.0,
                    seed: i as u32,
                }
            })
            .collect()
    };
    let counts = [0usize, 8, 24, 64];
    let sets: Vec<Vec<ShipVisual<'_>>> = counts.iter().map(|&n| ships_with(n)).collect();
    let night = Lighting {
        direction_to_sun: Vec3::new(0.3, -0.5, -0.8).normalize(),
        sun_color: Vec3::ZERO,
        sky_color: Vec3::splat(0.002),
        ground_color: Vec3::splat(0.001),
        background: Background::Color(Vec3::splat(0.002)),
        ..Lighting::default()
    };
    let dusk = Lighting {
        direction_to_sun: Vec3::new(0.3, 0.05, -0.95).normalize(),
        sun_color: Vec3::new(0.6, 0.35, 0.2),
        sky_color: Vec3::new(0.05, 0.05, 0.07),
        ground_color: Vec3::splat(0.02),
        background: Background::Color(Vec3::new(0.1, 0.08, 0.1)),
        ..Lighting::default()
    };
    let day = Lighting {
        background: Background::Color(Vec3::new(0.35, 0.45, 0.6)),
        ..Lighting::default()
    };
    for (lighting, name) in [(night, "night"), (dusk, "dusk"), (day, "day")] {
        let mut scene_desc = super::stress_cull::convoy();
        scene_desc.lighting = lighting;
        let scene = r.upload_scene(&scene_desc).unwrap();
        let frame = scene.frame(eye);
        let mut best = vec![(f32::MAX, f32::MAX); counts.len()];
        for _ in 0..8 {
            for (k, ships) in sets.iter().enumerate() {
                r.set_ships(Some(&ShipsFrame {
                    time: 900.0,
                    wind: Vec3::new(6.0, 0.0, -2.0),
                    ships,
                }));
                for i in 0..12 {
                    r.render_image(&frame, 1920, 1080).unwrap();
                    if i > 3
                        && let Some(t) = r.gpu_times()
                    {
                        best[k].0 = best[k].0.min(t.passes[2]);
                        best[k].1 = best[k].1.min(t.total);
                    }
                }
            }
        }
        r.release_scene(scene);
        for (k, n) in counts.iter().enumerate() {
            eprintln!(
                "{name}, {n:>2} fires: forward {:.3} ms, frame {:.3} ms",
                best[k].0, best[k].1
            );
        }
    }
    r.set_ships(None);
}
