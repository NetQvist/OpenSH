//! Headless effects screenshots (`documentation/rendering/effects/README.md`, "Effects"): wakes of a fast
//! and a slow hull, a submerged hull, the bubble tracks of a steam and an electric torpedo,
//! a water column and an explosion through their lives, funnel smoke and a burning ship,
//! then the cost of a busy frame at 1920×1080. Writes PNGs (transient comparison images).
//!
//! `cd src && cargo run --release -p opensh-render --example effects_shot -- ../tools/local/effects`

use std::path::PathBuf;
use std::time::Instant;

use glam::{DVec2, Mat4, Quat, Vec2, Vec3, Vec4};
use opensh_ocean::{OceanParams, SeaState, WaveField};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::primitives::cuboid;
use opensh_render::sky::sun_direction;
use opensh_render::{
    DrawInstance, EffectsFrame, EffectsSettings, FrameDesc, Lighting, MaterialDesc, OceanCascade,
    OceanFrame, PointEffect, PointEffectKind, Renderer, RendererOptions, SceneDesc, SkyDesc,
    SmokeEmitter, SmokeKind, TrailPoint, UploadedScene, Wake, WakeKind, WakeStrip,
};

#[path = "support/png.rs"]
mod png;
use png::write_png;

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;

/// A hull (box) at a heading: centre at the waterline.
struct Hull {
    position: Vec3,
    heading: f32,
    speed: f32,
    beam: f32,
    length: f32,
}

impl Hull {
    fn forward(&self) -> Vec3 {
        Vec3::new(self.heading.sin(), 0.0, -self.heading.cos())
    }

    fn transform(&self, height: f32) -> Mat4 {
        Mat4::from_rotation_translation(
            Quat::from_rotation_y(-self.heading),
            self.position + Vec3::Y * (0.5 * height - 2.0),
        ) * Mat4::from_scale(Vec3::new(self.beam, height, self.length))
    }

    fn wake<'a>(&self, kind: WakeKind, trail: &'a [TrailPoint]) -> Wake<'a> {
        Wake {
            position: self.position,
            heading: self.heading,
            speed: self.speed,
            beam: self.beam,
            length: self.length,
            kind,
            hull_strip: None,
            bow_spray: None,
            run: 0.0,
            trail,
        }
    }
}

struct Scene {
    uploaded: UploadedScene,
}

impl Scene {
    fn new(r: &mut Renderer) -> Result<Self, Box<dyn std::error::Error>> {
        let mut desc = SceneDesc::default();
        // Unit cube, scaled per instance.
        desc.add_mesh(cuboid(Vec3::splat(0.5)));
        desc.add_material(MaterialDesc {
            base_color_factor: Vec4::new(0.33, 0.34, 0.36, 1.0),
            roughness: 0.7,
            ..Default::default()
        });
        Ok(Self {
            uploaded: r.upload_scene(&desc)?,
        })
    }

    fn boxes(&self, transforms: &[Mat4]) -> Vec<DrawInstance> {
        transforms
            .iter()
            .map(|&transform| DrawInstance {
                mesh: self.uploaded.meshes[0],
                material: self.uploaded.materials[0],
                transform,
            })
            .collect()
    }
}

fn sea(r: &mut Renderer, wind: f64, time: f64) -> Result<(), Box<dyn std::error::Error>> {
    let field = WaveField::new(
        OceanParams::new(SeaState::wind(wind, DVec2::new(0.8, -0.6))),
        1,
    )?;
    let grids = field.evaluate(time, 8);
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
        origin: DVec2::new(1_234_567.0, -345_678.0),
        sea_level: 0.0,
        wind_speed: wind as f32,
    };
    r.set_ocean(Some(&frame))?;
    Ok(())
}

fn shot(
    r: &mut Renderer,
    out: &std::path::Path,
    name: &str,
    frame: &FrameDesc<'_>,
) -> Result<(), Box<dyn std::error::Error>> {
    let image = r.render_image(frame, WIDTH, HEIGHT)?;
    write_png(&out.join(name), WIDTH, HEIGHT, &image.pixels)?;
    let s = r.last_frame_stats();
    println!(
        "  {name}: {} wakes, {} particles, cpu {} µs",
        s.wakes, s.effect_particles, s.cpu_micros
    );
    Ok(())
}

/// A curving track: hull-centre positions every 10 s while turning at `rate` rad/s.
fn turning_trail(h: &Hull, rate: f32, points: usize) -> Vec<TrailPoint> {
    (1..=points)
        .map(|i| {
            let age = 10.0 * i as f32;
            // Integrate backwards in 1 s steps.
            let mut p = Vec2::new(h.position.x, h.position.z);
            let mut heading = h.heading;
            for _ in 0..(10 * i) {
                p -= Vec2::new(heading.sin(), -heading.cos()) * h.speed;
                heading -= rate;
            }
            TrailPoint {
                position: p,
                age,
                heading,
            }
        })
        .collect()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "../tools/local/effects".into()),
    );
    std::fs::create_dir_all(&out)?;
    let mut r = Renderer::new(RendererOptions::default())?;
    println!(
        "adapter {:?}, MSAA {}x",
        r.adapter_summary().name,
        r.msaa_samples()
    );
    let scene = Scene::new(&mut r)?;
    sea(&mut r, 6.0, 100.0)?;
    let noon = Lighting::daylight(sun_direction(200.0, 45.0), SkyDesc::default());
    let low = Lighting::daylight(sun_direction(250.0, 7.0), SkyDesc::default());
    let wind = Vec3::new(6.0, 0.0, -2.0);

    // ---- wakes -----------------------------------------------------------------------
    let fast = Hull {
        position: Vec3::new(0.0, 0.0, -150.0),
        heading: 0.5,
        speed: 9.0,
        beam: 9.0,
        length: 95.0,
    };
    let slow = Hull {
        position: Vec3::new(-180.0, 0.0, -420.0),
        heading: 1.2,
        speed: 3.5,
        beam: 12.0,
        length: 120.0,
    };
    let sub = Hull {
        position: Vec3::new(90.0, 0.0, -60.0),
        heading: 2.6,
        speed: 4.0,
        beam: 6.0,
        length: 67.0,
    };
    let curve = turning_trail(&fast, 0.004, 30);
    let wakes = [
        fast.wake(WakeKind::Hull, &curve),
        slow.wake(WakeKind::Hull, &[]),
        sub.wake(WakeKind::Submerged { depth: 9.0 }, &[]),
    ];
    let boxes = scene.boxes(&[fast.transform(11.0), slow.transform(14.0)]);
    let effects = EffectsFrame {
        time: 500.0,
        wind,
        wakes: &wakes,
        ..Default::default()
    };
    println!("wakes");
    for (name, eye, target, lighting) in [
        (
            "wakes_high.png",
            Vec3::new(-160.0, 140.0, 260.0),
            Vec3::new(0.0, 0.0, -150.0),
            noon,
        ),
        (
            "wakes_low.png",
            Vec3::new(-60.0, 18.0, 160.0),
            Vec3::new(20.0, 0.0, -150.0),
            noon,
        ),
        (
            "wakes_sunset.png",
            Vec3::new(-160.0, 60.0, 260.0),
            Vec3::new(0.0, 0.0, -150.0),
            low,
        ),
        (
            "wakes_bow.png",
            Vec3::new(60.0, 25.0, -260.0),
            fast.position,
            noon,
        ),
        (
            "wakes_stern.png",
            fast.position - fast.forward() * 160.0 + Vec3::new(45.0, 22.0, 0.0),
            fast.position - fast.forward() * 60.0,
            noon,
        ),
    ] {
        let camera = Camera::look_at(eye, target, DEFAULT_FOV_Y, 0.5, 100_000.0);
        let frame = FrameDesc {
            camera,
            lighting,
            instances: &boxes,
            delta_time: None,
        };
        r.set_effects(None);
        shot(&mut r, &out, &format!("off_{name}"), &frame)?;
        r.set_effects(Some(&effects));
        shot(&mut r, &out, name, &frame)?;
    }

    // ---- torpedo tracks --------------------------------------------------------------
    let g7a = Hull {
        position: Vec3::new(-25.0, -3.0, -300.0),
        heading: -0.15,
        speed: 20.6,
        beam: 0.53,
        length: 7.2,
    };
    let g7e = Hull {
        position: Vec3::new(25.0, -3.0, -300.0),
        heading: 0.15,
        speed: 15.4,
        beam: 0.53,
        length: 7.2,
    };
    let tracks = [
        g7a.wake(
            WakeKind::Bubbles {
                visibility: 0.2,
                strip: Some(WakeStrip {
                    half_width: 1.5,
                    time: 5.0,
                    opacity: Some([2.0, 50.0]),
                }),
            },
            &[],
        ),
        g7e.wake(
            WakeKind::Bubbles {
                visibility: 0.2,
                strip: None,
            },
            &[],
        ),
    ];
    // A torpedo run lasts at most a few minutes: limit the synthesised straight track by
    // giving a short trail (launched 25 s ago from near the camera).
    let a_trail = [TrailPoint {
        position: Vec2::new(
            -25.0 + 25.0 * 20.6 * (0.15f32).sin(),
            -300.0 + 25.0 * 20.6 * 0.15f32.cos(),
        ),
        age: 25.0,
        heading: g7a.heading,
    }];
    let e_trail = [TrailPoint {
        position: Vec2::new(
            25.0 - 25.0 * 15.4 * (0.15f32).sin(),
            -300.0 + 25.0 * 15.4 * 0.15f32.cos(),
        ),
        age: 25.0,
        heading: g7e.heading,
    }];
    let tracks_short = [
        Wake {
            trail: &a_trail,
            ..tracks[0]
        },
        Wake {
            trail: &e_trail,
            ..tracks[1]
        },
    ];
    println!("torpedoes (left steam, right electric)");
    let camera = Camera::look_at(
        Vec3::new(0.0, 12.0, 120.0),
        Vec3::new(0.0, 0.0, -200.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    r.set_effects(Some(&EffectsFrame {
        time: 0.0,
        wind,
        wakes: &tracks_short,
        ..Default::default()
    }));
    shot(
        &mut r,
        &out,
        "torpedo_tracks.png",
        &FrameDesc {
            camera,
            lighting: noon,
            instances: &[],
            delta_time: None,
        },
    )?;

    // ---- water column and explosion over time ---------------------------------------
    println!("water column / explosion");
    let target = Hull {
        position: Vec3::new(0.0, 0.0, -400.0),
        heading: 1.4,
        speed: 0.0,
        beam: 10.0,
        length: 110.0,
    };
    let boxes = scene.boxes(&[target.transform(14.0)]);
    let camera = Camera::look_at(
        Vec3::new(-60.0, 10.0, -180.0),
        Vec3::new(0.0, 22.0, -400.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    let hit = target.position + target.forward() * 15.0 + Vec3::new(0.0, 0.0, 12.0);
    for age in [0.05f32, 0.4, 1.5, 3.0, 6.0, 15.0] {
        let points = [
            PointEffect {
                kind: PointEffectKind::WaterColumn,
                position: hit,
                age,
                strength: 1.0,
                seed: 17,
            },
            PointEffect {
                kind: PointEffectKind::Explosion,
                position: hit + Vec3::Y * 5.0,
                age,
                strength: 0.6,
                seed: 23,
            },
        ];
        r.set_effects(Some(&EffectsFrame {
            time: 0.0,
            wind,
            points: &points,
            ..Default::default()
        }));
        for (sun, lighting) in [("noon", noon), ("low", low)] {
            shot(
                &mut r,
                &out,
                &format!("hit_{sun}_{age:04.1}s.png"),
                &FrameDesc {
                    camera,
                    lighting,
                    instances: &boxes,
                    delta_time: None,
                },
            )?;
        }
    }

    // ---- smoke ------------------------------------------------------------------------
    println!("smoke");
    let steamer = Hull {
        position: Vec3::new(-100.0, 0.0, -500.0),
        heading: 1.3,
        speed: 5.0,
        beam: 14.0,
        length: 130.0,
    };
    let burning = Hull {
        position: Vec3::new(150.0, 0.0, -700.0),
        heading: 2.0,
        speed: 1.0,
        beam: 16.0,
        length: 140.0,
    };
    let smoke = [
        SmokeEmitter {
            position: steamer.position + Vec3::Y * 22.0,
            velocity: steamer.forward() * steamer.speed,
            size: 4.0,
            density: 0.7,
            kind: SmokeKind::Funnel,
            seed: 5,
            out_for: 0.0,
        },
        SmokeEmitter {
            position: burning.position + Vec3::Y * 8.0,
            velocity: burning.forward() * burning.speed,
            size: 10.0,
            density: 1.0,
            kind: SmokeKind::Fire,
            seed: 6,
            out_for: 0.0,
        },
    ];
    let wakes = [
        steamer.wake(WakeKind::Hull, &[]),
        burning.wake(WakeKind::Hull, &[]),
    ];
    let boxes = scene.boxes(&[steamer.transform(16.0), burning.transform(12.0)]);
    let camera = Camera::look_at(
        Vec3::new(0.0, 15.0, 0.0),
        Vec3::new(20.0, 60.0, -600.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    for (sun, lighting) in [("noon", noon), ("low", low)] {
        r.set_effects(Some(&EffectsFrame {
            time: 3600.0,
            wind,
            wakes: &wakes,
            smoke: &smoke,
            ..Default::default()
        }));
        shot(
            &mut r,
            &out,
            &format!("smoke_{sun}.png"),
            &FrameDesc {
                camera,
                lighting,
                instances: &boxes,
                delta_time: None,
            },
        )?;
    }

    // ---- cost at 1920×1080: 10 wakes, 3 explosions, 5 smoke columns --------------------
    println!("cost (1920x1080)");
    let hulls: Vec<Hull> = (0..10)
        .map(|i| {
            let a = i as f32 * 0.63;
            Hull {
                position: Vec3::new(
                    -400.0 + 90.0 * i as f32,
                    0.0,
                    -300.0 - 60.0 * (i % 4) as f32,
                ),
                heading: a,
                speed: 4.0 + i as f32 * 0.6,
                beam: 8.0 + (i % 3) as f32 * 3.0,
                length: 80.0 + (i % 4) as f32 * 20.0,
            }
        })
        .collect();
    let wakes: Vec<Wake<'_>> = hulls.iter().map(|h| h.wake(WakeKind::Hull, &[])).collect();
    let points: Vec<PointEffect> = (0..3)
        .map(|i| PointEffect {
            kind: if i == 1 {
                PointEffectKind::Explosion
            } else {
                PointEffectKind::WaterColumn
            },
            position: hulls[2 + 3 * i].position,
            age: 2.0 + i as f32,
            strength: 1.0,
            seed: i as u32,
        })
        .collect();
    let smoke: Vec<SmokeEmitter> = (0..5)
        .map(|i| SmokeEmitter {
            position: hulls[2 * i].position + Vec3::Y * 20.0,
            velocity: hulls[2 * i].forward() * hulls[2 * i].speed,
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
    let transforms: Vec<Mat4> = hulls.iter().map(|h| h.transform(12.0)).collect();
    let boxes = scene.boxes(&transforms);
    let camera = Camera::look_at(
        Vec3::new(0.0, 30.0, 150.0),
        Vec3::new(0.0, 20.0, -300.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    let frame = FrameDesc {
        camera,
        lighting: noon,
        instances: &boxes,
        delta_time: None,
    };
    let busy = EffectsFrame {
        time: 1800.0,
        wind,
        wakes: &wakes,
        points: &points,
        smoke: &smoke,
    };
    let (w, h) = (1920, 1080);
    let time_frames = |r: &mut Renderer,
                       settings: EffectsSettings|
     -> Result<(f64, u64), Box<dyn std::error::Error>> {
        r.set_effects_settings(settings);
        r.set_effects(Some(&busy));
        r.render_image(&frame, w, h)?;
        let n = 20;
        let t = Instant::now();
        let mut cpu = 0;
        for _ in 0..n {
            r.render_image(&frame, w, h)?;
            cpu += r.last_frame_stats().cpu_micros;
        }
        Ok((t.elapsed().as_secs_f64() * 1e3 / n as f64, cpu / n))
    };
    let (off, off_cpu) = time_frames(&mut r, EffectsSettings::OFF)?;
    let (wakes_only, wakes_cpu) = time_frames(
        &mut r,
        EffectsSettings {
            particles: false,
            ..Default::default()
        },
    )?;
    let (all, all_cpu) = time_frames(&mut r, EffectsSettings::default())?;
    let s = r.last_frame_stats();
    println!(
        "  frame + readback: off {off:.2} ms (cpu {off_cpu} µs), wakes {wakes_only:.2} ms (cpu {wakes_cpu} µs), all {all:.2} ms (cpu {all_cpu} µs); {} wakes, {} particles",
        s.wakes, s.effect_particles
    );
    let image = r.render_image(&frame, w, h)?;
    write_png(&out.join("busy_1080p.png"), w, h, &image.pixels)?;
    Ok(())
}
