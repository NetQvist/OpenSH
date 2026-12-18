//! The wake model's shader paths (`documentation/rendering/effects/wake-physics.md`, "What
//! this means for OpenSH"): the calm band past the foam (with the lingering foam setting),
//! the Kelvin pattern bent onto a turn, and a churning bow wave in the hull map. Skips
//! cleanly without a GPU adapter.

use crate::common::renderer;
use glam::{DVec2, Vec2, Vec3, Vec4};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::exposure::ExposureSettings;
use opensh_render::sky::sun_direction;
use opensh_render::{
    EffectsFrame, EffectsSettings, HullWater, HullWaterFrame, Lighting, OceanCascade, OceanFrame,
    Renderer, RgbaImage, SceneDesc, SkyDesc, TrailPoint, Wake, WakeKind,
};

const SIZE: u32 = 320;

fn set_sea(r: &mut Renderer) {
    r.set_exposure_settings(ExposureSettings::MANUAL);
    r.set_sun_shaft_settings(opensh_render::SunShaftSettings::OFF);
    let sea = opensh_ocean::SeaState::wind(3.0, DVec2::new(0.8, -0.6));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 1).expect("field");
    let grids = field.evaluate(60.0, 4);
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
        origin: DVec2::new(2_500_000.0, -700_000.0),
        sea_level: 0.0,
        wind_speed: 3.0,
    }))
    .unwrap();
}

fn render(r: &mut Renderer, camera: Camera) -> RgbaImage {
    let lighting = Lighting::daylight(sun_direction(160.0, 50.0), SkyDesc::default());
    let up = r
        .upload_scene(&SceneDesc {
            lighting,
            ..Default::default()
        })
        .unwrap();
    let img = r.render_image(&up.frame(camera), SIZE, SIZE).unwrap();
    r.release_scene(up);
    img
}

fn pixel_of(camera: &Camera, x: f32, z: f32) -> Option<(u32, u32)> {
    let clip = camera.view_projection(1.0) * Vec4::new(x, 0.0, z, 1.0);
    let ndc = clip.truncate() / clip.w;
    let px = (ndc.x * 0.5 + 0.5) * SIZE as f32;
    let py = (0.5 - ndc.y * 0.5) * SIZE as f32;
    (clip.w > 0.0 && (0.0..SIZE as f32).contains(&px) && (0.0..SIZE as f32).contains(&py))
        .then_some((px as u32, py as u32))
}

/// Largest channel difference of two images at the sea point (x, z) (0 off screen).
fn diff(camera: &Camera, a: &RgbaImage, b: &RgbaImage, x: f32, z: f32) -> u8 {
    let Some((px, py)) = pixel_of(camera, x, z) else {
        return 0;
    };
    let (p, q) = (a.pixel(px, py), b.pixel(px, py));
    (0..3).map(|c| p[c].abs_diff(q[c])).max().unwrap()
}

/// Render-frame forward of `heading` (as `opensh_render::effects::heading_forward`: 0
/// towards −Z, clockwise from above).
fn forward(heading: f32) -> Vec2 {
    Vec2::new(heading.sin(), -heading.cos())
}

#[test]
fn gpu_the_calm_band_smooths_the_sea_past_the_foam() {
    let Some(mut r) = renderer() else { return };
    set_sea(&mut r);
    let camera = Camera::look_at(
        Vec3::new(0.0, 60.0, 0.0),
        Vec3::new(0.0, 0.0, -200.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    r.set_effects_settings(EffectsSettings {
        wakes: false,
        ..EffectsSettings::default()
    });
    let without = render(&mut r, camera);
    r.set_effects_settings(EffectsSettings {
        kelvin_waves: false,
        ..EffectsSettings::default()
    });
    // A hull 1.9 km out heading away at 8 m/s with ten minutes of straight track behind
    // it: the water 60–400 m from the camera was passed 190–240 s ago, long after its foam
    // (about half a minute without a data strip) and well inside the calm band's life.
    let trail: Vec<TrailPoint> = (1..=120)
        .map(|i| {
            let age = 5.0 * i as f32;
            TrailPoint {
                position: Vec2::new(0.0, -1900.0 + 8.0 * age),
                age,
                heading: 0.0,
            }
        })
        .collect();
    let wakes = [Wake {
        position: Vec3::new(0.0, 0.0, -1900.0),
        heading: 0.0,
        speed: 8.0,
        beam: 9.0,
        length: 90.0,
        kind: WakeKind::Hull,
        hull_strip: None,
        bow_spray: None,
        run: 0.0,
        trail: &trail,
    }];
    r.set_effects(Some(&EffectsFrame {
        time: 10.0,
        wakes: &wakes,
        ..EffectsFrame::default()
    }));
    let on = render(&mut r, camera);
    let graphics = r.graphics();
    r.set_graphics(opensh_render::GraphicsSettings {
        lingering_foam: false,
        ..graphics
    });
    let off = render(&mut r, camera);
    r.set_graphics(graphics);
    let (mut on_band, mut off_band, mut beside) = (0, 0, 0);
    for k in 0..30 {
        let z = -80.0 - 10.0 * k as f32;
        for j in 0..9 {
            let x = -8.0 + 2.0 * j as f32;
            on_band += usize::from(diff(&camera, &without, &on, x, z) > 2);
            off_band += usize::from(diff(&camera, &without, &off, x, z) > 2);
        }
        for x in [-45.0f32, -35.0, 35.0, 45.0] {
            beside += usize::from(diff(&camera, &without, &on, x, z) > 2);
        }
    }
    assert!(
        on_band > 40,
        "the calm band shows at {on_band} of 270 points"
    );
    assert_eq!(
        off_band, 0,
        "with the setting off nothing is left past the foam"
    );
    assert_eq!(
        beside, 0,
        "the sea beside the band changed at {beside} points"
    );
}

#[test]
fn gpu_a_turning_hulls_kelvin_waves_bend_with_it_and_stay_behind_the_bow() {
    let Some(mut r) = renderer() else { return };
    set_sea(&mut r);
    // Turning at 0.06 rad/s at 8 m/s (133 m, a hard turn), the centre of the turn on the
    // hull's starboard; a minute of track behind it.
    let (speed, rate, now) = (8.0f32, 0.06f32, 60.0f32);
    let radius = speed / rate;
    let at = |t: f32| {
        let h = rate * t;
        let f = forward(h);
        let side = Vec2::new(-f.y, f.x);
        (-side * radius, h)
    };
    let (p0, h0) = at(now);
    let shift = Vec2::new(0.0, -150.0) - p0;
    let trail: Vec<TrailPoint> = (1..=60)
        .map(|i| {
            let (p, h) = at(now - i as f32);
            TrailPoint {
                position: p + shift,
                age: i as f32,
                heading: h,
            }
        })
        .collect();
    let wakes = [Wake {
        position: Vec3::new(0.0, 0.0, -150.0),
        heading: h0,
        speed,
        beam: 9.0,
        length: 90.0,
        kind: WakeKind::Hull,
        hull_strip: None,
        bow_spray: None,
        run: 0.0,
        trail: &trail,
    }];
    let camera = Camera::look_at(
        Vec3::new(0.0, 300.0, -60.0),
        Vec3::new(0.0, 0.0, -150.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    r.set_effects(Some(&EffectsFrame {
        time: 10.0,
        wakes: &wakes,
        ..EffectsFrame::default()
    }));
    r.set_effects_settings(EffectsSettings {
        kelvin_waves: false,
        ..EffectsSettings::default()
    });
    let flat = render(&mut r, camera);
    r.set_effects_settings(EffectsSettings::default());
    let waves = render(&mut r, camera);
    let f = forward(h0);
    let side = Vec2::new(-f.y, f.x);
    let bow = Vec2::new(0.0, -150.0) + f * 45.0;
    // The same frame but for the waves: any change is theirs (they are faint, a level or
    // two at this light).
    let changed = |q: Vec2| diff(&camera, &flat, &waves, q.x, q.y) > 0;
    // Behind the bow, either side of the track bending away to starboard: the waves show,
    // over the inside of the turn as over the outside.
    let (mut inside, mut outside) = (0, 0);
    for k in 0..20 {
        let back = 20.0 + 6.0 * k as f32;
        // On the circle through the bow (radius 133 m to starboard), `back` m along it.
        let turn = back / radius;
        let on_track = bow - f * (radius * turn.sin()) + side * (radius * (1.0 - turn.cos()));
        for across in [10.0f32, 20.0, 30.0] {
            inside += usize::from(changed(on_track + side * across));
            outside += usize::from(changed(on_track - side * across));
        }
    }
    assert!(
        inside > 5 && outside > 5,
        "the Kelvin waves show at {inside} points inside the turn, {outside} outside"
    );
    // Ahead of the bow nothing (the bent frame keeps the pattern behind the bow).
    for k in 0..10 {
        for j in 0..9 {
            let ahead = 15.0 + 5.0 * k as f32;
            let q = bow + f * ahead + side * (-40.0 + 10.0 * j as f32);
            assert!(!changed(q), "the sea {ahead:.0} m ahead of the bow changed");
        }
    }
}

#[test]
fn gpu_a_churning_bow_wave_whitens_the_stem() {
    let Some(mut r) = renderer() else { return };
    set_sea(&mut r);
    let camera = Camera::look_at(
        Vec3::new(0.0, 120.0, -10.0),
        Vec3::new(0.0, 0.0, -10.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    );
    let plain = render(&mut r, camera);
    // A full-bowed coaster at 4 kn: its bow wave churns (Noblesse et al.'s criterion)
    // and stands at the speed head.
    let tub = HullWater {
        position: Vec3::ZERO,
        heading: 0.0,
        speed: 2.0,
        length: 60.0,
        beam: 14.0,
        deck: 2.5,
        rise_rate: 0.0,
        crossing_age: f32::INFINITY,
        tower: 0.0,
        tower_height: 0.0,
        seed: 3,
        wash: 0.0,
        pitch: 0.0,
        roll: 0.0,
        cut: None,
    };
    r.set_hull_water(Some(&HullWaterFrame { hulls: &[tub] }));
    let with = render(&mut r, camera);
    // Round the stem (30 m ahead of the centre) the sea changes; far ahead it does not.
    let mut stem = 0;
    for k in 0..8 {
        for x in [-8.0f32, -6.0, -4.0, 4.0, 6.0, 8.0] {
            stem += usize::from(diff(&camera, &plain, &with, x, -26.0 - k as f32) > 2);
        }
    }
    assert!(stem > 8, "the bow wave shows at {stem} of 48 points");
    for k in 0..10 {
        for x in [-20.0f32, 0.0, 20.0] {
            let z = -30.0 - 15.0 - 2.0 * k as f32;
            assert!(
                diff(&camera, &plain, &with, x, z) <= 2,
                "the sea at {z} m changed"
            );
        }
    }
}
