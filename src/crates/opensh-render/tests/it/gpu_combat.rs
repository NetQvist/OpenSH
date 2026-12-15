//! Headless gunfire and air-combat checks (`instructions/testing.md`, tier "gpu";
//! `documentation/rendering/gunfire.md`, "Gunfire and air combat"): an empty or cleared frame
//! leaves the picture byte-identical, events show up, frames are deterministic with no
//! state between them, a muzzle flash lights its surroundings and expires. Every test
//! skips cleanly when no GPU adapter is available.

use glam::Vec3;
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::sky::sun_direction;
use opensh_render::{
    Burst, BurstKind, CombatFrame, EffectsSettings, Lighting, MuzzleFlash, RenderError, Renderer,
    RendererOptions, RgbaImage, SceneDesc, ShellVisual, SkyDesc,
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

fn camera() -> Camera {
    Camera::look_at(
        Vec3::new(0.0, 8.0, 0.0),
        Vec3::new(0.0, 10.0, -100.0),
        DEFAULT_FOV_Y,
        0.5,
        100_000.0,
    )
}

/// A clear, dark scene: the sky only, so every difference comes from the effects.
fn render(r: &mut Renderer, lighting: Lighting) -> RgbaImage {
    let up = r
        .upload_scene(&SceneDesc {
            lighting,
            ..Default::default()
        })
        .unwrap();
    let img = r.render_image(&up.frame(camera()), 192, 108).unwrap();
    r.release_scene(up);
    img
}

fn noon() -> Lighting {
    Lighting::daylight(sun_direction(160.0, 50.0), SkyDesc::default())
}

const MUZZLE: Vec3 = Vec3::new(0.0, 10.0, -40.0);

fn flash(fired: f64) -> MuzzleFlash {
    MuzzleFlash {
        position: MUZZLE,
        direction: Vec3::NEG_Z,
        fired,
        calibre: 0.088,
        seed: 3,
        effect: None,
    }
}

fn busy<'a>(
    time: f64,
    flashes: &'a [MuzzleFlash],
    shells: &'a [ShellVisual],
    bursts: &'a [Burst],
) -> CombatFrame<'a> {
    CombatFrame {
        time,
        wind: Vec3::new(4.0, 0.0, 0.0),
        flashes,
        shells,
        bursts,
        ..CombatFrame::default()
    }
}

fn shell(fired: f64) -> ShellVisual {
    ShellVisual {
        origin: MUZZLE,
        end: Vec3::new(10.0, 15.0, -300.0),
        fired,
        impact: fired + 1.0,
        calibre: 0.02,
        tracer: true,
        seed: 1,
        trace: None,
    }
}

fn flak(time: f64) -> Burst {
    Burst {
        kind: BurstKind::Flak,
        position: Vec3::new(-15.0, 20.0, -120.0),
        time,
        size: 0.088,
        seed: 2,
        effect: None,
    }
}

#[test]
fn gpu_combat_empty_and_off_leave_frames_unchanged() {
    let Some(mut r) = renderer() else { return };
    let before = render(&mut r, noon());
    r.set_combat(Some(&CombatFrame::default()));
    assert_eq!(before, render(&mut r, noon()), "empty combat");
    let (f, s, b) = ([flash(99.99)], [shell(99.5)], [flak(99.0)]);
    r.set_combat(Some(&busy(100.0, &f, &s, &b)));
    let with = render(&mut r, noon());
    assert_ne!(before, with, "combat shows");
    assert!(r.last_frame_stats().effect_particles > 10);
    r.set_effects_settings(EffectsSettings::OFF);
    assert_eq!(before, render(&mut r, noon()), "settings off");
    r.set_effects_settings(EffectsSettings::default());
    r.set_combat(None);
    assert_eq!(before, render(&mut r, noon()), "cleared");
}

#[test]
fn gpu_combat_is_deterministic_without_history() {
    let Some(mut r) = renderer() else { return };
    let (f, s, b) = ([flash(199.98)], [shell(199.6)], [flak(199.0)]);
    r.set_combat(Some(&busy(200.0, &f, &s, &b)));
    let a = render(&mut r, noon());
    assert_eq!(a, render(&mut r, noon()), "two renders");
    // Another moment in between, then back: no state carried over.
    let (f2, s2, b2) = ([flash(250.0)], [shell(250.2)], [flak(251.0)]);
    r.set_combat(Some(&busy(255.0, &f2, &s2, &b2)));
    assert_ne!(a, render(&mut r, noon()));
    r.set_combat(Some(&busy(200.0, &f, &s, &b)));
    assert_eq!(a, render(&mut r, noon()), "same input, same frame");
}

#[test]
fn gpu_muzzle_flash_is_bright_then_gone() {
    let Some(mut r) = renderer() else { return };
    // Night: dark sky, so the flash is the only light.
    let night = Lighting {
        sun_color: Vec3::ZERO,
        ..noon()
    };
    let before = render(&mut r, night);
    let peak = |img: &RgbaImage| {
        (0..108)
            .flat_map(|y| (0..192).map(move |x| (x, y)))
            .map(|(x, y)| u32::from(img.pixel(x, y)[0]))
            .max()
            .unwrap()
    };
    let f = [flash(10.0)];
    r.set_combat(Some(&busy(10.01, &f, &[], &[])));
    let lit = render(&mut r, night);
    assert!(
        peak(&lit) > peak(&before) + 40,
        "{} {}",
        peak(&lit),
        peak(&before)
    );
    // Long after the flash only faint smoke remains; the flash is over.
    r.set_combat(Some(&busy(10.5, &f, &[], &[])));
    let later = render(&mut r, night);
    assert!(
        peak(&later) + 40 < peak(&lit),
        "{} {}",
        peak(&later),
        peak(&lit)
    );
}

#[test]
fn gpu_data_effect_replaces_the_burst() {
    use opensh_render::{ColorSpace, TextureData};
    use opensh_render::{DataBitmap, DataEffect, DataEffectId, DataEmitter, SpriteAlpha};
    let Some(mut r) = renderer() else { return };
    // A white puff texture and one effect: a burst of white sprites thrown up.
    let puff = TextureData {
        label: "puff".into(),
        width: 4,
        height: 4,
        pixels: vec![255; 64],
        color_space: ColorSpace::Srgb,
    };
    let effect = DataEffect {
        emitters: vec![DataEmitter {
            life: 0.5,
            bitmaps: vec![DataBitmap {
                sprite: Some(0),
                max: 30,
                life: 2.0,
                rate: 60.0,
                size: 4.0,
                direction: Vec3::Y,
                speed: 8.0,
                weight: 0.5,
                opacity: 1.0,
                colours: vec![(0.0, Vec3::ONE)],
                ..DataBitmap::default()
            }],
            ..DataEmitter::default()
        }],
        under_water: false,
    };
    r.set_data_effects(vec![effect], &[(&puff, SpriteAlpha::Alpha)]);
    let own = [flak(10.0)];
    r.set_combat(Some(&busy(10.5, &[], &[], &own)));
    let procedural = render(&mut r, noon());
    let data = [Burst {
        effect: Some(DataEffectId(0)),
        ..flak(10.0)
    }];
    r.set_combat(Some(&busy(10.5, &[], &[], &data)));
    let drawn = render(&mut r, noon());
    assert_ne!(procedural, drawn, "the data's effect is drawn instead");
    assert!(r.last_frame_stats().effect_particles >= 20);
    // An unknown effect falls back to OpenSH's own burst.
    let unknown = [Burst {
        effect: Some(DataEffectId(7)),
        ..flak(10.0)
    }];
    r.set_combat(Some(&busy(10.5, &[], &[], &unknown)));
    assert_eq!(procedural, render(&mut r, noon()));
}
