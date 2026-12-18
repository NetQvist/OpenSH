//! Headless effects checks (`instructions/testing.md`, tier "gpu"; `documentation/
//! documentation/rendering/effects/README.md`, "Effects"): effects off leave frames byte-identical, effects are
//! deterministic and carry no hidden state between frames, wakes and fire show up. Every
//! test skips cleanly when no GPU adapter is available.

use crate::common::mean_luminance;
use crate::common::renderer;
use glam::{DVec2, Vec3};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::exposure::ExposureSettings;
use opensh_render::sky::sun_direction;
use opensh_render::{
    EffectsFrame, EffectsSettings, Lighting, OceanCascade, OceanFrame, PointEffect,
    PointEffectKind, Renderer, RgbaImage, SceneDesc, SkyDesc, SmokeEmitter, SmokeKind, Wake,
    WakeKind,
};

fn grids() -> opensh_ocean::FieldGrids {
    let sea = opensh_ocean::SeaState::wind(6.0, DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).expect("field");
    field.evaluate(60.0, 4)
}

fn set_sea(r: &mut Renderer, grids: &opensh_ocean::FieldGrids) {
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
        origin: DVec2::new(2_500_000.0, -700_000.0),
        sea_level: 0.0,
        wind_speed: 6.0,
    };
    r.set_ocean(Some(&frame)).unwrap();
}

/// 60 m up, looking down at a hull 200 m ahead.
fn camera() -> Camera {
    Camera::look_at(
        Vec3::new(0.0, 60.0, 0.0),
        Vec3::new(0.0, 0.0, -200.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    )
}

const HULL: Wake<'static> = Wake {
    position: Vec3::new(0.0, 0.0, -250.0),
    heading: 0.0,
    speed: 9.0,
    beam: 9.0,
    length: 90.0,
    kind: WakeKind::Hull,
    hull_strip: None,
    bow_spray: None,
    run: 0.0,
    trail: &[],
};

fn points(age: f32) -> [PointEffect; 2] {
    [
        PointEffect {
            kind: PointEffectKind::Explosion,
            position: Vec3::new(-40.0, 5.0, -300.0),
            age,
            strength: 1.0,
            seed: 4,
        },
        PointEffect {
            kind: PointEffectKind::WaterColumn,
            position: Vec3::new(40.0, 0.0, -300.0),
            age: age + 1.0,
            strength: 1.0,
            seed: 5,
        },
    ]
}

const SMOKE: [SmokeEmitter; 2] = [
    SmokeEmitter {
        position: Vec3::new(0.0, 20.0, -250.0),
        velocity: Vec3::new(0.0, 0.0, -9.0),
        size: 4.0,
        density: 0.8,
        kind: SmokeKind::Funnel,
        seed: 1,
        out_for: 0.0,
    },
    SmokeEmitter {
        position: Vec3::new(80.0, 5.0, -500.0),
        velocity: Vec3::ZERO,
        size: 10.0,
        density: 1.0,
        kind: SmokeKind::Fire,
        seed: 2,
        out_for: 0.0,
    },
];

fn render(r: &mut Renderer, lighting: Lighting) -> RgbaImage {
    let scene = SceneDesc {
        lighting,
        ..Default::default()
    };
    let up = r.upload_scene(&scene).unwrap();
    let img = r.render_image(&up.frame(camera()), 192, 108).unwrap();
    r.release_scene(up);
    img
}

fn noon() -> Lighting {
    Lighting::daylight(sun_direction(160.0, 50.0), SkyDesc::default())
}

#[test]
fn gpu_effects_off_leaves_frames_unchanged() {
    let Some(mut r) = renderer() else { return };
    let g = grids();
    set_sea(&mut r, &g);
    let before = render(&mut r, noon());
    // An empty effects frame draws nothing.
    r.set_effects(Some(&EffectsFrame::default()));
    assert_eq!(before, render(&mut r, noon()), "empty effects");
    let wakes = [HULL];
    let pts = points(1.0);
    let busy = EffectsFrame {
        time: 100.0,
        wind: Vec3::new(5.0, 0.0, 0.0),
        wakes: &wakes,
        points: &pts,
        smoke: &SMOKE,
    };
    r.set_effects(Some(&busy));
    let with = render(&mut r, noon());
    assert_ne!(before, with, "effects show");
    let s = r.last_frame_stats();
    assert_eq!(s.wakes, 1);
    assert!(s.effect_particles > 50, "{}", s.effect_particles);
    // Every effect switched off by the settings: the old frame byte for byte.
    r.set_effects_settings(EffectsSettings::OFF);
    assert_eq!(before, render(&mut r, noon()), "settings off");
    assert_eq!(r.last_frame_stats().effect_particles, 0);
    r.set_effects_settings(EffectsSettings::default());
    // Cleared again: the old frame byte for byte.
    r.set_effects(None);
    assert_eq!(before, render(&mut r, noon()), "effects cleared");
}

#[test]
fn gpu_effects_deterministic_without_history() {
    let Some(mut r) = renderer() else { return };
    let g = grids();
    set_sea(&mut r, &g);
    let wakes = [HULL];
    let frame = |pts: &[PointEffect], time: f64| {
        let wakes = &wakes;
        let pts = pts.to_vec();
        move |r: &mut Renderer| {
            r.set_effects(Some(&EffectsFrame {
                time,
                wind: Vec3::new(5.0, 0.0, 0.0),
                wakes,
                points: &pts,
                smoke: &SMOKE,
            }));
        }
    };
    frame(&points(2.0), 300.0)(&mut r);
    let a = render(&mut r, noon());
    let b = render(&mut r, noon());
    assert_eq!(a, b, "two renders");
    // Another moment in between, then back: no state carried over.
    frame(&points(7.0), 412.5)(&mut r);
    let other = render(&mut r, noon());
    assert_ne!(a, other);
    frame(&points(2.0), 300.0)(&mut r);
    assert_eq!(a, render(&mut r, noon()), "same input, same frame");
    // A fresh renderer gives the same bytes.
    let Some(mut fresh) = renderer() else { return };
    set_sea(&mut fresh, &g);
    frame(&points(2.0), 300.0)(&mut fresh);
    assert_eq!(a, render(&mut fresh, noon()), "fresh renderer");
}

#[test]
fn gpu_effects_wake_foam_and_fire_brighten() {
    let Some(mut r) = renderer() else { return };
    r.set_exposure_settings(ExposureSettings::MANUAL);
    let g = grids();
    set_sea(&mut r, &g);
    let base = render(&mut r, noon());
    // The hull is 250 m ahead heading away (−Z): its wake runs towards the camera, down
    // the middle of the image below the horizon.
    let wakes = [HULL];
    r.set_effects(Some(&EffectsFrame {
        wakes: &wakes,
        ..Default::default()
    }));
    let wake = render(&mut r, noon());
    let region = (86, 70, 106, 100);
    let (b, w) = (
        mean_luminance(&base, region.0, region.1, region.2, region.3),
        mean_luminance(&wake, region.0, region.1, region.2, region.3),
    );
    eprintln!("wake region: sea {b:.1}, with wake {w:.1}");
    assert!(
        w > b + 20.0,
        "foam brightens the sea behind the hull: {b} -> {w}"
    );
    // A young fireball is far brighter than daylight on the sea.
    let pts = [PointEffect {
        kind: PointEffectKind::Explosion,
        position: Vec3::new(0.0, 10.0, -300.0),
        age: 0.3,
        strength: 1.0,
        seed: 1,
    }];
    r.set_effects(Some(&EffectsFrame {
        points: &pts,
        ..Default::default()
    }));
    let fire = render(&mut r, noon());
    let p = fire.pixel(96, 38);
    eprintln!("fireball pixel {p:?}");
    assert!(p[0] > 200 && p[0] >= p[2], "{p:?}");
}

#[test]
fn gpu_effects_wake_foam_texture_replaceable() {
    let Some(mut r) = renderer() else { return };
    let g = grids();
    set_sea(&mut r, &g);
    let wakes = [HULL];
    r.set_effects(Some(&EffectsFrame {
        wakes: &wakes,
        ..Default::default()
    }));
    let procedural = render(&mut r, noon());
    let flat = opensh_render::TextureData {
        label: "flat foam".into(),
        width: 4,
        height: 4,
        pixels: vec![255; 64],
        color_space: opensh_render::ColorSpace::Linear,
    };
    r.set_wake_foam_texture(Some(&flat)).unwrap();
    assert_ne!(procedural, render(&mut r, noon()));
    let bad = opensh_render::TextureData {
        pixels: vec![255; 3],
        ..flat
    };
    assert!(r.set_wake_foam_texture(Some(&bad)).is_err());
    r.set_wake_foam_texture(None).unwrap();
    assert_eq!(procedural, render(&mut r, noon()), "procedural restored");
}

/// The foam frames play: two frames of different patterns give different pictures a
/// fraction of a second apart, the same picture for the same time; frames of another size
/// than the first are refused.
#[test]
fn gpu_effects_wake_foam_frames_play() {
    let Some(mut r) = renderer() else { return };
    let g = grids();
    set_sea(&mut r, &g);
    let frame = |seed: u8| opensh_render::TextureData {
        label: format!("foam {seed}"),
        width: 8,
        height: 8,
        pixels: (0..64u32)
            .flat_map(|i| {
                let v = ((i * 37 + u32::from(seed) * 101) % 256) as u8;
                [v, v, v, 255]
            })
            .collect(),
        color_space: opensh_render::ColorSpace::Linear,
    };
    r.set_wake_foam_frames(&[frame(1), frame(2)]).unwrap();
    let wakes = [HULL];
    let mut at = |time: f64| {
        r.set_effects(Some(&EffectsFrame {
            time,
            wakes: &wakes,
            ..Default::default()
        }));
        render(&mut r, noon())
    };
    let a = at(10.0);
    assert_ne!(a, at(10.04), "the foam moves on");
    assert_eq!(a, at(10.0), "the same time, the same frame");
    let odd = opensh_render::TextureData {
        width: 4,
        height: 4,
        pixels: vec![255; 64],
        ..frame(3)
    };
    assert!(r.set_wake_foam_frames(&[frame(1), odd]).is_err());
    r.set_wake_foam_frames(&[]).unwrap();
}

/// A burning, sinking ship 200 m ahead: no hull drawn, the sea and particles carry it.
fn ship(t: f32, fires: &[opensh_render::FireSpot]) -> opensh_render::ShipVisual<'_> {
    use opensh_render::{HullBox, ShipLoss, ShipVisual};
    ShipVisual {
        pose: glam::Mat4::from_translation(Vec3::new(0.0, -3.0, -200.0)),
        hull: HullBox {
            centre: Vec3::ZERO,
            length: 120.0,
            beam: 16.0,
            draught: 7.0,
            freeboard: 6.0,
        },
        velocity: Vec3::ZERO,
        loss: Some(ShipLoss::Founder),
        since_loss: t,
        damaged_for: t + 200.0,
        break_z: 0.0,
        fires,
        oil: 0.8,
        seed: 7,
    }
}

const FIRES: [opensh_render::FireSpot; 1] = [opensh_render::FireSpot {
    position: Vec3::new(0.0, 6.0, -20.0),
    size: 6.0,
    intensity: 1.0,
    big: true,
}];

#[test]
fn gpu_effects_sinking_ships_show_and_clear() {
    use opensh_render::ShipsFrame;
    let Some(mut r) = renderer() else { return };
    let g = grids();
    set_sea(&mut r, &g);
    let before = render(&mut r, noon());
    // No ships: unchanged.
    r.set_ships(Some(&ShipsFrame::default()));
    assert_eq!(before, render(&mut r, noon()), "no ships");
    let set = |r: &mut Renderer, t: f32| {
        let ships = [ship(t, &FIRES)];
        r.set_ships(Some(&ShipsFrame {
            time: 500.0 + f64::from(t),
            wind: Vec3::new(5.0, 0.0, 0.0),
            ships: &ships,
        }));
    };
    set(&mut r, 30.0);
    let a = render(&mut r, noon());
    assert_ne!(before, a, "a sinking ship shows");
    assert!(r.last_frame_stats().effect_particles > 50);
    assert_eq!(a, render(&mut r, noon()), "deterministic");
    set(&mut r, 90.0);
    assert_ne!(a, render(&mut r, noon()));
    set(&mut r, 30.0);
    assert_eq!(a, render(&mut r, noon()), "no state carried over");
    r.set_ships(None);
    assert_eq!(before, render(&mut r, noon()), "cleared");
}

/// The data's oil spots on a slick: drawn flat over it where the data has them, the slick
/// as before without them, and dark either way.
#[test]
fn gpu_effects_slick_takes_the_data_spots() {
    use opensh_render::{DataBitmap, DataEffect, DataEffectId, DataEmitter, ShipsFrame};
    let Some(mut r) = renderer() else { return };
    let g = grids();
    set_sea(&mut r, &g);
    let sea = render(&mut r, noon());
    let set = |r: &mut Renderer| {
        let ships = [ship(-60.0, &[])];
        r.set_ships(Some(&ShipsFrame {
            time: 500.0,
            wind: Vec3::new(5.0, 0.0, 0.0),
            ships: &ships,
        }));
    };
    set(&mut r);
    let film = render(&mut r, noon());
    // A dark spot 60 m wide, four a second, living 60 s, from a 30 s run (no texture: the
    // procedural puff).
    let spots = DataEffect {
        emitters: vec![DataEmitter {
            life: 30.0,
            radius: 10.0,
            bitmaps: vec![DataBitmap {
                flat: true,
                max: 5,
                life: 60.0,
                rate: 4.0,
                size: 60.0,
                direction: Vec3::Y,
                opacity: 0.8,
                colours: vec![(0.0, Vec3::splat(0.005))],
                wind: 1.0,
                ..DataBitmap::default()
            }],
            ..DataEmitter::default()
        }],
        under_water: false,
    };
    r.set_data_effects(vec![spots], &[]);
    r.set_slick_effect(Some(DataEffectId(0)));
    let spotted = render(&mut r, noon());
    assert_ne!(film, spotted, "the spots show");
    // Beside the hull, downwind on the slick: darker than the open sea both ways.
    let (x0, y0, x1, y1) = (106, 48, 116, 60);
    let open = mean_luminance(&sea, x0, y0, x1, y1);
    let dark = mean_luminance(&film, x0, y0, x1, y1);
    let spot = mean_luminance(&spotted, x0, y0, x1, y1);
    assert!(dark < 0.8 * open, "the film darkens: {dark} vs {open}");
    assert!(spot < 0.8 * open, "the spots darken: {spot} vs {open}");
    r.set_slick_effect(None);
    assert_eq!(
        film,
        render(&mut r, noon()),
        "without the spots: the slick as before"
    );
}

/// Regression: the foam of a sinking ship stays near its hull. The tails of the waterline
/// patch used to be small but never zero, and any foam lets the pattern's brightest bits
/// through: white cracks over the whole sea. The sides of the frame, tens of metres from
/// the hull, must equal the sea without the ship.
#[test]
fn gpu_effects_sinking_foam_stays_near_the_hull() {
    use opensh_render::ShipsFrame;
    let Some(mut r) = renderer() else { return };
    let g = grids();
    set_sea(&mut r, &g);
    let big = |r: &mut Renderer| {
        let up = r.upload_scene(&SceneDesc {
            lighting: noon(),
            ..Default::default()
        });
        let up = up.unwrap();
        let img = r.render_image(&up.frame(camera()), 960, 540).unwrap();
        r.release_scene(up);
        img
    };
    let before = big(&mut r);
    let mut hull = ship(30.0, &[]);
    hull.oil = 0.0;
    let ships = [hull];
    r.set_ships(Some(&ShipsFrame {
        time: 530.0,
        wind: Vec3::ZERO,
        ships: &ships,
    }));
    let after = big(&mut r);
    assert_ne!(before, after, "the ship shows");
    // Exposure adapts to the frame, so compare brightness with a margin: foam is white,
    // tens of levels above the sea it covers.
    let (w, h) = (before.width, before.height);
    let mut bright = 0;
    for y in h / 2..h {
        for x in (0..w / 5).chain(w - w / 5..w) {
            let (a, b) = (before.pixel(x, y), after.pixel(x, y));
            if (0..3).any(|c| i32::from(b[c]) > i32::from(a[c]) + 24) {
                bright += 1;
            }
        }
    }
    assert_eq!(bright, 0, "foam far from the hull");
}

/// Twenty fires at night all light the ground under them (`documentation/rendering/
/// lighting.md`, "Point lights": up to 64 lights, each fragment looping over those that
/// reach it); each spot under a fire is brighter than with the same ships unlit.
#[test]
fn gpu_effects_twenty_lights_all_light_the_scene() {
    use glam::Mat4;
    use opensh_render::primitives::quad;
    use opensh_render::{
        Background, EffectsSettings, FireSpot, HullBox, MaterialDesc, ShipVisual, ShipsFrame,
    };
    let Some(mut r) = crate::common::renderer_manual_no_bloom() else {
        return;
    };
    r.set_effects_settings(EffectsSettings {
        particles: false,
        ..EffectsSettings::default()
    });
    let mut scene = SceneDesc {
        lighting: Lighting {
            direction_to_sun: Vec3::new(0.3, -0.8, 0.2).normalize(),
            sun_color: Vec3::ZERO,
            sky_color: Vec3::splat(0.001),
            ground_color: Vec3::ZERO,
            background: Background::Color(Vec3::ZERO),
            ..Lighting::default()
        },
        ..Default::default()
    };
    let ground = scene.add_mesh(quad(
        Vec3::new(80.0, 0.0, -60.0),
        Vec3::Z * 200.0,
        Vec3::X * 200.0,
        1.0,
    ));
    let paint = scene.add_material(MaterialDesc::default());
    scene.add_instance(ground, paint, Mat4::IDENTITY);
    let up = r.upload_scene(&scene).unwrap();
    let camera = Camera::look_at(
        Vec3::new(80.0, 220.0, 60.0),
        Vec3::new(80.0, 0.0, -60.0),
        DEFAULT_FOV_Y,
        1.0,
        5_000.0,
    );
    let (w, h) = (320, 240);
    let fire = [FireSpot {
        position: Vec3::new(0.0, 6.0, 0.0),
        size: 2.0,
        intensity: 1.0,
        big: false,
    }];
    let spots: Vec<Vec3> = (0..20)
        .map(|i| Vec3::new(40.0 * (i % 5) as f32, 0.0, -40.0 * (i / 5) as f32))
        .collect();
    let ships_with = |fires: &'static [FireSpot]| -> Vec<ShipVisual<'static>> {
        spots
            .iter()
            .enumerate()
            .map(|(i, &p)| ShipVisual {
                pose: Mat4::from_translation(p),
                hull: HullBox {
                    centre: Vec3::ZERO,
                    length: 6.0,
                    beam: 3.0,
                    draught: 1.0,
                    freeboard: 1.0,
                },
                velocity: Vec3::ZERO,
                loss: None,
                since_loss: 0.0,
                damaged_for: 100.0,
                break_z: 0.0,
                fires,
                oil: 0.0,
                seed: i as u32,
            })
            .collect()
    };
    let fire: &'static [FireSpot] = Box::leak(Box::new(fire));
    let mut shot = |fires: &'static [FireSpot]| {
        let ships = ships_with(fires);
        r.set_ships(Some(&ShipsFrame {
            time: 300.0,
            wind: Vec3::ZERO,
            ships: &ships,
        }));
        r.render_image(&up.frame(camera), w, h).unwrap()
    };
    let dark = shot(&[]);
    let lit = shot(fire);
    let vp = camera.view_projection(w as f32 / h as f32);
    for (i, p) in spots.iter().enumerate() {
        let ndc = vp.project_point3(*p);
        let x = ((ndc.x * 0.5 + 0.5) * w as f32) as u32;
        let y = ((0.5 - ndc.y * 0.5) * h as f32) as u32;
        assert!(
            x > 2 && x < w - 3 && y > 2 && y < h - 3,
            "spot {i} at ({x}, {y})"
        );
        let (a, b) = (
            mean_luminance(&dark, x - 2, y - 2, x + 3, y + 3),
            mean_luminance(&lit, x - 2, y - 2, x + 3, y + 3),
        );
        eprintln!("fire {i}: ground {a:.1} -> {b:.1}");
        assert!(
            b > a + 15.0,
            "fire {i} lights the ground under it: {a} -> {b}"
        );
    }
}

/// A room's forty lamps all put their highlight on a glossy floor (rooms take every lamp,
/// no grid: both words of the shader's light mask).
#[test]
fn gpu_effects_forty_lamps_all_light_a_room() {
    use glam::Mat4;
    use opensh_render::primitives::quad;
    use opensh_render::{Background, InteriorFrame, InteriorLamp, MaterialDesc};
    let Some(mut r) = crate::common::renderer_manual_no_bloom() else {
        return;
    };
    let mut scene = SceneDesc {
        lighting: Lighting {
            sun_color: Vec3::ZERO,
            sky_color: Vec3::ZERO,
            ground_color: Vec3::ZERO,
            background: Background::Color(Vec3::ZERO),
            ..Lighting::default()
        },
        ..Default::default()
    };
    let floor = scene.add_mesh(quad(Vec3::ZERO, Vec3::Z * 40.0, Vec3::X * 40.0, 1.0));
    let gloss = scene.add_material(MaterialDesc {
        roughness: 0.25,
        metallic: 1.0,
        ..Default::default()
    });
    scene.add_instance(floor, gloss, Mat4::IDENTITY);
    let up = r.upload_scene(&scene).unwrap();
    let eye = Vec3::new(7.0, 12.0, 10.0);
    let camera = Camera::look_at(eye, Vec3::new(7.0, 0.0, -4.0), DEFAULT_FOV_Y, 0.5, 200.0);
    let lamps: Vec<InteriorLamp> = (0..40)
        .map(|i| InteriorLamp {
            position: Vec3::new(2.0 * (i % 8) as f32, 2.0, -2.0 * (i / 8) as f32),
            intensity: Vec3::splat(2.0),
        })
        .collect();
    let (w, h) = (320, 240);
    let mut shot = |lamps: &[InteriorLamp]| {
        r.set_interior(Some(&InteriorFrame {
            lamps,
            glow: Vec3::ONE,
            fog: None,
            fill: 0.0,
            exposure: Some(1.0),
            water: None,
        }));
        r.render_image(&up.frame(camera), w, h).unwrap()
    };
    let dark = shot(&[]);
    let lit = shot(&lamps);
    let vp = camera.view_projection(w as f32 / h as f32);
    for (i, l) in lamps.iter().enumerate() {
        // The lamp's mirror image seen in the floor.
        let image = Vec3::new(l.position.x, -l.position.y, l.position.z);
        let p = eye + (image - eye) * (eye.y / (eye.y - image.y));
        let ndc = vp.project_point3(p);
        let x = ((ndc.x * 0.5 + 0.5) * w as f32) as u32;
        let y = ((0.5 - ndc.y * 0.5) * h as f32) as u32;
        assert!(
            x > 1 && x < w - 2 && y > 1 && y < h - 2,
            "lamp {i} at ({x}, {y})"
        );
        let (a, b) = (
            mean_luminance(&dark, x - 1, y - 1, x + 2, y + 2),
            mean_luminance(&lit, x - 1, y - 1, x + 2, y + 2),
        );
        assert!(b > a + 15.0, "lamp {i} shines in the floor: {a} -> {b}");
    }
}
