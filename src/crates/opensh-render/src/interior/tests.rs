use super::*;
use glam::Vec2;

#[test]
fn zoom_steps_in_and_out_hold_at_the_ends() {
    let mut c = InteriorCamera::new(0);
    c.step_zoom(-1);
    assert_eq!(c.zoom, InteriorCamera::ZOOM_STEPS[0]);
    c.step_zoom(1);
    c.step_zoom(1);
    c.step_zoom(1);
    assert_eq!(c.zoom, InteriorCamera::MAX_ZOOM);
    c.zoom = 2.0;
    c.step_zoom(-1);
    assert_eq!(c.zoom, 1.75);
}

fn eye(yaw: Option<Vec2>, pitch: Option<Vec2>) -> Eye {
    Eye {
        camera: 3,
        name: "InteriorFore".into(),
        node: 0,
        transform: Mat4::from_translation(Vec3::new(0.0, 1.6, 0.0)),
        mount: Mat4::from_translation(Vec3::new(0.0, 1.6, 0.0)),
        fov_deg: 75.0,
        clip: Vec2::new(0.1, 20.0),
        free: false,
        yaw_limits: yaw,
        pitch_limits: pitch,
        links: Vec::new(),
    }
}

/// A room with two men (one at a seat the eye's camera hides, `HideObj`; both play an
/// idle loop that an order interrupts) and a hanging item.
fn crewed_room() -> (InteriorView, Vec<DrawInstance>) {
    use opensh_assets::crew::sample;
    use opensh_assets::interior::{Pendulum, Room, RoomLight};
    use opensh_assets::{Model, ModelNode};
    let node = |name: &str, at: Vec3| ModelNode {
        name: name.into(),
        parent: Some(0),
        local: Mat4::from_translation(at),
    };
    let model = Model {
        nodes: vec![
            ModelNode {
                name: "root".into(),
                parent: None,
                local: Mat4::IDENTITY,
            },
            node("DMY_Soclu1", Vec3::new(0.5, 0.0, -1.0)),
            node("DMY_Soclu2", Vec3::new(-1.5, 0.0, -3.0)),
            node("lamp", Vec3::new(0.0, 2.0, -2.0)),
        ],
        ..Model::default()
    };
    let interior = Interior {
        boat: "7".into(),
        room: Room::Command,
        model,
        origin: Vec3::ZERO,
        eyes: vec![eye(None, None)],
        dials: Vec::new(),
        pendulums: vec![Pendulum {
            node: 3,
            length_m: 0.4,
        }],
        lamps: Vec::new(),
        billboards: Vec::new(),
        light: RoomLight::default(),
        fog: None,
        flicker: Vec::new(),
        reactions: Default::default(),
        hidden: vec![(1, vec![3])],
        free_camera: None,
        clickables: Vec::new(),
        fittings: Vec::new(),
        props: Vec::new(),
        switches: Vec::new(),
    };
    let figures = (1..=2)
        .map(|n| {
            let mut f = sample::figure(None, false);
            (f.socket, f.node) = (n - 1, n);
            f
        })
        .collect();
    let (view, scene) = InteriorView::with_crew(interior, CrewSet { figures });
    let mut meshes = crate::handle::Slots::<crate::MeshKind, ()>::default();
    let mut materials = crate::handle::Slots::<crate::MaterialKind, ()>::default();
    let instances = scene
        .instances
        .iter()
        .map(|_| DrawInstance {
            mesh: meshes.insert(()),
            material: materials.insert(()),
            transform: Mat4::IDENTITY,
        })
        .collect();
    (view, instances)
}

/// A bulb part draws with the material of its state once bound: its own before, the
/// state's colour after, the first colour for an unset variable.
#[test]
fn switched_parts_draw_their_state() {
    use opensh_assets::model::{MaterialAsset, MeshAsset, Model, ModelNode, Part, Submesh};
    use opensh_assets::{MaterialSwitch, SwitchDrive};
    let mesh = std::sync::Arc::new(MeshAsset {
        positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
        normals: vec![Vec3::Z; 3],
        uv0: vec![Vec2::ZERO; 3],
        uv1: None,
        indices: vec![0, 1, 2],
        submeshes: vec![Submesh {
            material: 0,
            first_index: 0,
            index_count: 3,
        }],
        bounds: crate::bounds::Aabb::new(Vec3::ZERO, Vec3::ONE),
    });
    let model = Model {
        nodes: vec![ModelNode {
            name: "Bec_torp1".into(),
            parent: None,
            local: Mat4::IDENTITY,
        }],
        parts: vec![Part {
            name: "Bec_torp1".into(),
            node: 0,
            transform: Mat4::IDENTITY,
            mesh,
        }],
        materials: vec![MaterialAsset::fallback(); 4],
        ..Model::default()
    };
    let interior = Interior {
        boat: "7".into(),
        room: opensh_assets::Room::Command,
        model,
        origin: Vec3::ZERO,
        eyes: vec![eye(None, None)],
        dials: Vec::new(),
        pendulums: Vec::new(),
        lamps: Vec::new(),
        billboards: Vec::new(),
        light: opensh_assets::interior::RoomLight::default(),
        fog: None,
        flicker: Vec::new(),
        reactions: Default::default(),
        hidden: Vec::new(),
        free_camera: None,
        clickables: Vec::new(),
        fittings: Vec::new(),
        props: Vec::new(),
        switches: vec![MaterialSwitch {
            part: 0,
            drive: SwitchDrive::Lamp(2),
            states: vec![vec![(0, 1)], vec![(0, 2)], vec![(0, 3)]],
        }],
    };
    let (mut view, scene) = InteriorView::new(interior);
    let mut meshes = crate::handle::Slots::<crate::MeshKind, ()>::default();
    let mut slots = crate::handle::Slots::<crate::MaterialKind, ()>::default();
    let materials: Vec<_> = scene.materials.iter().map(|_| slots.insert(())).collect();
    let mut instances: Vec<DrawInstance> = scene
        .instances
        .iter()
        .map(|d| DrawInstance {
            mesh: meshes.insert(()),
            material: materials[d.material],
            transform: Mat4::IDENTITY,
        })
        .collect();
    assert_eq!(instances.len(), 1);
    let mut state = InteriorState::default();
    // Not bound yet: left alone.
    view.switch_materials(&state, &mut instances);
    assert_eq!(instances[0].material, materials[0]);
    view.bind(&crate::UploadedScene {
        meshes: Vec::new(),
        textures: Vec::new(),
        materials: materials.clone(),
        instances: instances.clone(),
        lighting: scene.lighting,
        bounds: crate::bounds::Aabb::EMPTY,
    });
    view.switch_materials(&state, &mut instances);
    assert_eq!(instances[0].material, materials[1]);
    state.lamps.insert(2, 2);
    view.switch_materials(&state, &mut instances);
    assert_eq!(instances[0].material, materials[3]);
    state.lamps.insert(2, 1);
    view.switch_materials(&state, &mut instances);
    assert_eq!(instances[0].material, materials[2]);
}

/// Frame `i` of a run: game time, the cues (the alarm from 4 s, an order at 6.4 s) and
/// the hull rolling.
fn game_at(i: usize) -> (f64, CrewCues, HullAttitude) {
    let time = 100.0 + i as f64 / 60.0;
    let mut cues = CrewCues::default();
    if i == 386 {
        cues.orders.push(opensh_assets::crew::CrewOrder {
            name: "CrashDive".into(),
            group: "AnyManeuver",
            value: None,
        });
    }
    if i >= 240 {
        cues.state = opensh_assets::crew::BoatState::Prey;
    }
    let hull = HullAttitude {
        roll: 0.15 * (time as f32 * 0.7).sin(),
        pitch: -0.05,
    };
    (time, cues, hull)
}

/// Runs a room for `frames` frames of the game; `shown(i)` gives the camera that draws
/// frame `i` (`None`: the room is not shown). Returns the room and its instances.
fn run_room(
    frames: usize,
    shown: &dyn Fn(usize) -> Option<InteriorCamera>,
) -> (InteriorView, Vec<DrawInstance>) {
    let (mut view, mut instances) = crewed_room();
    let state = InteriorState::default();
    for i in 0..frames {
        let (time, cues, hull) = game_at(i);
        view.record(time, &cues, hull);
        if let Some(c) = shown(i) {
            let input = InteriorInput {
                state: &state,
                hull,
                camera: &c,
                night: false,
                time,
                light_level: 1.0,
                flood: RoomFlood::default(),
                // The viewer attention is the camera's by design (tested in the crew).
                crew_attention: false,
            };
            view.prepare(&input, &mut instances);
        }
    }
    (view, instances)
}

/// The crew and the hanging items are a function of the game, never of the camera:
/// at the same game time a room shows every man in the same clip and pose at the same
/// place, and the hanging item at the same swing, whether it was drawn all along (from
/// a camera at rest, turned and zoomed, looking around every frame, or the free
/// camera), entered and left before, or never drawn until then. The camera only hides
/// the man at its own seat.
#[test]
fn crew_poses_and_places_do_not_follow_the_camera() {
    const FRAMES: usize = 400;
    let at_rest = |_| Some(InteriorCamera::new(0));
    let turned = |_| {
        let mut c = InteriorCamera::new(0);
        (c.yaw, c.pitch, c.zoom) = (0.7, -0.3, 3.0);
        Some(c)
    };
    let looking = |i: usize| {
        let mut c = InteriorCamera::new(0);
        c.yaw = (i as f32 * 0.1).sin();
        Some(c)
    };
    let free = |_| {
        Some(InteriorCamera::free(
            0,
            Vec3::new(0.5, 1.5, 0.3),
            Vec3::NEG_Z,
        ))
    };
    let in_and_out = |i: usize| (i < 100 || i + 1 == FRAMES).then(|| InteriorCamera::new(0));
    let never = |i: usize| (i + 1 == FRAMES).then(|| InteriorCamera::new(0));
    let runs: Vec<(InteriorView, Vec<DrawInstance>)> = [
        &at_rest as &dyn Fn(usize) -> Option<InteriorCamera>,
        &turned,
        &looking,
        &free,
        &in_and_out,
        &never,
    ]
    .iter()
    .map(|shown| run_room(FRAMES, *shown))
    .collect();
    type Shown = (Vec<(Option<String>, Vec<Mat4>)>, Mat4);
    let shown_state = |v: &InteriorView| -> Shown {
        let men = v
            .crew()
            .figures
            .iter()
            .map(|f| {
                (
                    f.playing().map(str::to_string),
                    f.part_transforms().collect(),
                )
            })
            .collect();
        (men, v.pose.world()[3])
    };
    let (first, placed) = &runs[0];
    let poses = shown_state(first);
    assert_eq!(
        poses.0[0].0.as_deref(),
        Some("dive"),
        "the order reached the men"
    );
    assert!(
        first.crew().figures[0].fading().is_some(),
        "a cross-fade is shown"
    );
    assert!(
        !poses
            .1
            .abs_diff_eq(Mat4::from_translation(Vec3::new(0.0, 2.0, -2.0)), 1e-3)
    );
    let shown = |m: &Mat4| m.x_axis.length() > 1e-6;
    for (k, (v, i)) in runs.iter().enumerate().skip(1) {
        assert_eq!(
            shown_state(v),
            poses,
            "run {k}: the men's clips and poses, the swing"
        );
        for (a, b) in placed.iter().zip(i) {
            if shown(&a.transform) && shown(&b.transform) {
                assert!(
                    a.transform.abs_diff_eq(b.transform, 1e-5),
                    "run {k}: a man or the hanging item moved with the camera"
                );
            }
        }
    }
    // Only the eye's own seat is hidden, and only from the eye: the free camera shows
    // both men.
    let hidden = |i: &[DrawInstance]| i.iter().filter(|d| !shown(&d.transform)).count();
    assert!(hidden(placed) > hidden(&runs[3].1));
}

/// A room not shown does no animation work: no crew ticks or poses, no pendulum steps;
/// shown once, it catches up.
#[test]
fn a_room_not_shown_does_no_animation_work() {
    let (view, _) = run_room(300, &|_| None);
    let (crew, steps) = view.work();
    assert_eq!((crew.ticks, crew.poses, steps), (0, 0, 0));
    let (view, _) = run_room(300, &|i| (i == 299).then(|| InteriorCamera::new(0)));
    let (crew, steps) = view.work();
    assert_eq!(crew.poses, 1);
    assert!(crew.ticks >= 49 && steps > 0, "{crew:?} {steps}");
}

#[test]
fn the_free_camera_looks_all_round_and_flies_along_the_view() {
    let limited = eye(Some(Vec2::new(-30.0, 30.0)), Some(Vec2::new(-10.0, 10.0)));
    let mut c = InteriorCamera::free(0, Vec3::new(1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0));
    assert!(c.is_free());
    // Looking along +X: yaw −90° (positive yaw turns left from −Z).
    assert!((c.yaw + std::f32::consts::FRAC_PI_2).abs() < 1e-5);
    let (fwd, right, up) = c.free_axes().unwrap();
    assert!((fwd - Vec3::X).length() < 1e-5 && (right - Vec3::Z).length() < 1e-5);
    assert_eq!(up, Vec3::Y);
    // The eye's limits do not hold for the free camera.
    c.look(2.0, 1.0, &limited);
    assert!((c.pitch - 1.0).abs() < 1e-6);
    c.switch_to(0);
    assert!(!c.is_free() && c.free_axes().is_none());
}

#[test]
fn look_is_limited_by_the_eye() {
    let e = eye(Some(Vec2::new(-30.0, 30.0)), Some(Vec2::new(-20.0, 10.0)));
    let mut c = InteriorCamera::new(0);
    c.look(1.0, 1.0, &e);
    assert!((c.yaw - 30f32.to_radians()).abs() < 1e-6);
    assert!((c.pitch - 10f32.to_radians()).abs() < 1e-6);
    // No yaw limit: wraps around.
    let free = eye(None, None);
    c.set_look(4.0, -2.0, &free);
    assert!(c.yaw.abs() <= std::f32::consts::PI);
    assert!((c.pitch + 89f32.to_radians()).abs() < 1e-6);
    c.zoom_by(10.0);
    assert_eq!(c.zoom, InteriorCamera::MAX_ZOOM);
    c.cycle_zoom();
    assert_eq!(c.zoom, 1.0);
    c.cycle_zoom();
    assert_eq!(c.zoom, InteriorCamera::ZOOM_STEPS[1]);
    c.zoom_by(0.1);
    assert_eq!(c.zoom, InteriorCamera::MIN_ZOOM);
}

#[test]
fn crew_lit_like_room_but_not_maps_or_glows() {
    use crate::scene::{MaterialDesc, TextureRef};
    let mut scene = SceneDesc::default();
    let room = scene.add_material(MaterialDesc::default());
    let man = scene.add_material(MaterialDesc::default());
    let glow = scene.add_material(MaterialDesc {
        emissive: Vec3::ONE,
        ..MaterialDesc::default()
    });
    let mapped = scene.add_material(MaterialDesc {
        light_map: Some(TextureRef::clamp(0)),
        ..MaterialDesc::default()
    });
    light_crew_like_room(&mut scene, man, &Vec3::splat(0.1));
    let f = |i: usize| scene.materials[i].base_color_factor;
    assert_eq!(f(room), glam::Vec4::ONE);
    assert!((f(man).x - 0.1 * CREW_LIGHT).abs() < 1e-5 && f(man).w == 1.0);
    assert_eq!(f(glow), glam::Vec4::ONE);
    assert_eq!(f(mapped), glam::Vec4::ONE);
}

fn lamp(glow: Vec<opensh_assets::interior::GlowSprite>) -> opensh_assets::interior::Lamp {
    opensh_assets::interior::Lamp {
        node: 0,
        position: Vec3::ZERO,
        glow,
    }
}

#[test]
fn halos_one_hidden_instance_per_lamp_without_data() {
    let mut scene = SceneDesc::default();
    assert!(add_halos(&mut scene, &[]).is_empty());
    let halos = add_halos(
        &mut scene,
        &[lamp(Vec::new()), lamp(Vec::new()), lamp(Vec::new())],
    );
    assert_eq!(halos.len(), 3);
    assert!(halos.iter().all(|h| h.width.is_none() && h.rank == 0));
    assert_eq!(scene.instances.len(), 3);
    assert_eq!(scene.materials.len(), 1);
}

#[test]
fn halos_from_the_data_share_texture_and_materials() {
    use opensh_assets::interior::GlowSprite;
    // A 2×2 texture: one bright texel, three dark.
    let texture = std::sync::Arc::new(opensh_assets::TextureAsset {
        name: "int_halo.tga".into(),
        width: 2,
        height: 2,
        rgba: vec![255, 255, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255],
        ..Default::default()
    });
    let sprite = |size_m: f32, colour: Vec3| GlowSprite {
        texture: Some(texture.clone()),
        size_m,
        colour,
        additive: true,
    };
    let glow = vec![
        sprite(1.5, Vec3::new(0.6, 0.3, 0.2)),
        sprite(0.1, Vec3::ONE),
    ];
    let mut scene = SceneDesc::default();
    let halos = add_halos(
        &mut scene,
        &[lamp(glow.clone()), lamp(glow), lamp(Vec::new())],
    );
    // Two sprites for each data lamp, one procedural glow for the other.
    assert_eq!(halos.len(), 5);
    assert_eq!(
        halos.iter().map(|h| h.width).collect::<Vec<_>>(),
        [Some(1.5), Some(0.1), Some(1.5), Some(0.1), None]
    );
    assert_eq!(
        halos.iter().map(|h| h.rank).collect::<Vec<_>>(),
        [0, 1, 0, 1, 0]
    );
    // One data texture (white, coverage = brightness) and the procedural one; one
    // material per colour plus the procedural.
    assert_eq!(scene.textures.len(), 2);
    assert_eq!(scene.materials.len(), 3);
    let t = &scene.textures[0];
    assert_eq!(&t.pixels[..8], &[255, 255, 255, 255, 255, 255, 255, 0]);
    assert_eq!(
        scene.materials[0].emissive,
        Vec3::new(0.6, 0.3, 0.2) * HALO_DATA_GAIN
    );
}

#[test]
fn nearest_lamps_kept() {
    let lamp = |x: f32| InteriorLamp {
        position: Vec3::new(x, 0.0, 0.0),
        intensity: Vec3::ONE,
    };
    let mode = InteriorMode {
        lamps: (0..MAX_INTERIOR_LAMPS + 4)
            .rev()
            .map(|i| lamp(i as f32))
            .collect(),
        ..Default::default()
    };
    let kept = mode.nearest_lamps(Vec3::ZERO);
    assert_eq!(kept.len(), MAX_INTERIOR_LAMPS);
    assert_eq!(kept[0].position.x, 0.0);
    assert!(
        kept.iter()
            .all(|l| l.position.x < MAX_INTERIOR_LAMPS as f32)
    );
}
