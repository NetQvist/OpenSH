//! Regression for the hull wash staying put when only the camera moves
//! (`documentation/rendering/effects.md`, "Effects", "Wakes", "Hull wash"): a fixed hull, the camera
//! orbiting it at several yaws and pitches. In every view the white water sits on the
//! hull's waterline (points just outboard of it, a little above the sea, turn white), not
//! lying out on the sea beside it, never over the hull (its deck stays dark seen from
//! above) nor far out on the sea. Once
//! the heaps were quads facing the camera about a centre lifted above the water: as the
//! view changed they swung about it, their base slid off the waterline and from above they
//! lay over the deck. A dark box stands in for the hull (as in the game, the heaps show
//! against it); the particles are measured (with the wash minus without). Skips cleanly
//! without a GPU adapter.

use glam::{DVec2, Mat4, Vec3, Vec4};
use opensh_render::camera::{Camera, DEFAULT_FOV_Y};
use opensh_render::exposure::ExposureSettings;
use opensh_render::primitives::cuboid;
use opensh_render::sky::sun_direction;
use opensh_render::{
    DrawInstance, EffectsFrame, EffectsSettings, FrameDesc, Lighting, MaterialDesc, OceanCascade,
    OceanFrame, RenderError, Renderer, RendererOptions, RgbaImage, SceneDesc, SkyDesc, Wake,
    WakeKind,
};

const WIDTH: u32 = 768;
const HEIGHT: u32 = 512;
/// A 67 m boat with a 6.2 m beam at 15 kn, centre at the origin, heading north (−Z): the
/// stem at z = −33.5 m. Its +x side faces the cameras.
const LENGTH: f32 = 67.0;
const BEAM: f32 = 6.2;
const SPEED: f32 = 7.7;
/// Deck height of the stand-in hull above the sea (m).
const FREEBOARD: f32 = 1.2;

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

/// Orbit camera round the hull's centre: `yaw` from +x towards +z, `pitch` above the sea.
fn camera(yaw: f32, pitch: f32) -> Camera {
    let (y, p) = (yaw.to_radians(), pitch.to_radians());
    let d = 55.0;
    let eye = Vec3::new(
        d * p.cos() * y.cos(),
        1.5 + d * p.sin(),
        d * p.cos() * y.sin(),
    );
    Camera::look_at(eye, Vec3::ZERO, DEFAULT_FOV_Y, 0.5, 100_000.0)
}

fn render(r: &mut Renderer, cam: Camera) -> RgbaImage {
    let lighting = Lighting::daylight(sun_direction(200.0, 40.0), SkyDesc::default());
    let mut desc = SceneDesc::default();
    desc.add_mesh(cuboid(Vec3::splat(0.5)));
    desc.add_material(MaterialDesc {
        base_color_factor: Vec4::new(0.04, 0.04, 0.045, 1.0),
        roughness: 0.8,
        ..Default::default()
    });
    let up = r.upload_scene(&desc).unwrap();
    // The hull: a dark box a beam wide from 3 m under the sea to the deck.
    let depth = 3.0;
    let hull = [DrawInstance {
        mesh: up.meshes[0],
        material: up.materials[0],
        transform: Mat4::from_translation(Vec3::Y * (0.5 * (FREEBOARD - depth)))
            * Mat4::from_scale(Vec3::new(BEAM, FREEBOARD + depth, LENGTH)),
    }];
    let frame = FrameDesc {
        camera: cam,
        lighting,
        instances: &hull,
        delta_time: None,
    };
    let img = r.render_image(&frame, WIDTH, HEIGHT).unwrap();
    r.release_scene(up);
    img
}

/// Pixel of a world point, if on screen.
fn pixel_of(cam: &Camera, p: Vec3) -> Option<(u32, u32)> {
    let clip = cam.view_projection(WIDTH as f32 / HEIGHT as f32) * p.extend(1.0);
    if clip.w <= 0.0 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    let px = (ndc.x * 0.5 + 0.5) * WIDTH as f32;
    let py = (0.5 - ndc.y * 0.5) * HEIGHT as f32;
    (px >= 1.0 && py >= 1.0 && px < WIDTH as f32 - 1.0 && py < HEIGHT as f32 - 1.0)
        .then_some((px as u32, py as u32))
}

fn luma(p: [u8; 4]) -> f32 {
    0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
}

/// Largest brightening by the wash in the 3 × 3 pixels round a world point.
fn gain(cam: &Camera, with: &RgbaImage, without: &RgbaImage, p: Vec3) -> Option<f32> {
    let (x, y) = pixel_of(cam, p)?;
    let mut g = f32::MIN;
    for j in y - 1..=y + 1 {
        for i in x - 1..=x + 1 {
            g = g.max(luma(with.pixel(i, j)) - luma(without.pixel(i, j)));
        }
    }
    Some(g)
}

/// Waterline half breadth `x` m behind the stem (as the renderer's hull wash).
fn half_breadth(x: f32) -> f32 {
    let t = ((x - 0.85 * LENGTH) / (0.15 * LENGTH)).clamp(0.0, 1.0);
    0.5 * BEAM
        * (x / (0.15 * LENGTH)).clamp(0.0, 1.0).sqrt()
        * (1.0 - 0.35 * t * t * (3.0 - 2.0 * t))
}

#[test]
fn gpu_wash_stays_on_the_waterline_as_the_camera_orbits() {
    let Some(mut r) = renderer() else { return };
    r.set_exposure_settings(ExposureSettings::MANUAL);
    // A light breeze: the sea's own height hardly moves the waterline.
    let sea = opensh_ocean::SeaState::wind(3.0, DVec2::new(0.6, 0.8));
    let field =
        opensh_ocean::WaveField::new(opensh_ocean::OceanParams::new(sea), 3).expect("field");
    let grids = field.evaluate(40.0, 4);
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
        origin: DVec2::new(1_200_000.0, -300_000.0),
        sea_level: 0.0,
        wind_speed: 3.0,
    }))
    .unwrap();
    let wakes = [Wake {
        position: Vec3::ZERO,
        heading: 0.0,
        speed: SPEED,
        beam: BEAM,
        length: LENGTH,
        kind: WakeKind::Hull,
        trail: &[],
    }];
    r.set_effects(Some(&EffectsFrame {
        time: 40.0,
        wakes: &wakes,
        ..EffectsFrame::default()
    }));
    let bow_z = -0.5 * LENGTH;
    let mut report = Vec::new();
    for (yaw, pitch) in [
        (0.0f32, 3.0f32),
        (-35.0, 12.0),
        (30.0, 25.0),
        (0.0, 50.0),
        (-40.0, 65.0),
        (25.0, 80.0),
    ] {
        let cam = camera(yaw, pitch);
        r.set_effects_settings(EffectsSettings {
            particles: false,
            ..EffectsSettings::default()
        });
        let without = render(&mut r, cam);
        r.set_effects_settings(EffectsSettings::default());
        let with = render(&mut r, cam);

        // The base: white just outboard of the facing waterline, a little above the sea
        // (right at the sea the soft fade blends it into the water), shoulder to quarter.
        // Not from nearly overhead on its own side, where the heaps are edge-on and fade.
        let stations: Vec<f32> = (0..8).map(|i| (0.25 + 0.075 * i as f32) * LENGTH).collect();
        let count = |points: &[Vec3]| -> (usize, usize) {
            let gains: Vec<f32> = points
                .iter()
                .filter_map(|&p| gain(&cam, &with, &without, p))
                .collect();
            (gains.iter().filter(|&&g| g > 15.0).count(), gains.len())
        };
        let base: Vec<Vec3> = stations
            .iter()
            .map(|&x| Vec3::new(half_breadth(x) + 0.3, 0.4, bow_z + x))
            .collect();
        let (base_hit, base_n) = count(&base);
        // Seen from above, the deck stays dark: nothing lies over the hull.
        let deck: Vec<Vec3> = stations
            .iter()
            .flat_map(|&x| {
                (0..5).map(move |k| {
                    Vec3::new(
                        (-0.8 + 0.4 * k as f32) * half_breadth(x),
                        FREEBOARD + 0.02,
                        bow_z + x,
                    )
                })
            })
            .collect();
        let (deck_hit, deck_n) = count(&deck);
        // On the sea a little outboard of the waterline: only the low outer foam (a heap
        // swinging with the view lay there, towards the camera, from above).
        let beside: Vec<Vec3> = stations
            .iter()
            .flat_map(|&x| {
                (0..3)
                    .map(move |k| Vec3::new(half_breadth(x) + 1.2 + 0.4 * k as f32, 0.0, bow_z + x))
            })
            .collect();
        let (beside_hit, beside_n) = count(&beside);
        // Far out on the sea beside the hull: untouched.
        let far: Vec<Vec3> = stations
            .iter()
            .map(|&x| Vec3::new(half_breadth(x) + 14.0, 0.0, bow_z + x))
            .collect();
        let (far_hit, far_n) = count(&far);
        report.push(format!(
            "yaw {yaw} pitch {pitch}: base {base_hit}/{base_n}, deck {deck_hit}/{deck_n}, beside {beside_hit}/{beside_n}, far {far_hit}/{far_n}"
        ));
        if pitch <= 55.0 {
            assert!(
                base_hit * 4 >= base_n * 3,
                "base off the waterline: {report:?}"
            );
        }
        if pitch >= 45.0 {
            assert!(deck_hit * 20 <= deck_n, "wash over the deck: {report:?}");
        }
        if pitch >= 10.0 {
            // Calibrated: the heaps that turned with the view covered 13–23 of 24 here,
            // the fixed ones 0–6 (the outer foam).
            assert!(beside_hit * 3 <= beside_n, "heaps off the hull: {report:?}");
            assert_eq!(far_hit, 0, "wash far out on the sea: {report:?}");
        }
    }
    eprintln!("{report:?}");
}
