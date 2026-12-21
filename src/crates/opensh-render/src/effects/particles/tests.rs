use super::*;
use crate::scene::Lighting;
use crate::sky::{SkyDesc, sun_direction};

/// A slick's spots: a flat dark bitmap, 4 a second, each living 20 s, from a 10 s run.
fn slick_effects(slick: bool) -> super::super::data_effect::DataEffects {
    use super::super::data_effect::{DataBitmap, DataEffect, DataEffectId, DataEmitter};
    super::super::data_effect::DataEffects {
        effects: vec![DataEffect {
            emitters: vec![DataEmitter {
                life: 10.0,
                radius: 5.0,
                bitmaps: vec![DataBitmap {
                    flat: true,
                    max: 5,
                    life: 20.0,
                    rate: 4.0,
                    size: 40.0,
                    direction: Vec3::Y,
                    opacity: 0.8,
                    colours: vec![(0.0, Vec3::splat(0.01))],
                    wind: 1.0,
                    ..DataBitmap::default()
                }],
                ..DataEmitter::default()
            }],
            under_water: false,
        }],
        layers: Vec::new(),
        slick: slick.then_some(DataEffectId(0)),
        ship_fire: Default::default(),
    }
}

fn spots(data: &super::super::data_effect::DataEffects, age: f32, fed: f32) -> Vec<Particle> {
    let mut out = Vec::new();
    ship_particles(
        &ShipParticles::OilSpots {
            origin: Vec3::new(100.0, 0.0, 0.0),
            age,
            fed,
            drift: Vec3::new(0.1, 0.0, 0.0),
            scale: 1.0,
            seed: 7,
        },
        (0.0, data),
        1.0,
        (Vec3::ZERO, 0.0),
        1.0,
        &mut out,
    );
    out
}

#[test]
fn a_slick_lays_the_data_spots_flat_while_it_is_fed() {
    let data = slick_effects(true);
    let young = spots(&data, 5.0, f32::INFINITY);
    assert!(!young.is_empty() && young.len() <= 5, "{}", young.len());
    assert!(
        young
            .iter()
            .all(|p| p.sheet != Vec3::ZERO && p.albedo.x < 0.05)
    );
    // Fed on: a later run lays spots again; past its feeding and the last spot's life,
    // nothing.
    assert!(!spots(&data, 95.0, f32::INFINITY).is_empty());
    assert!(spots(&data, 95.0, 30.0).is_empty());
    // Without the data's slick effect only the sea's film is drawn.
    assert!(spots(&slick_effects(false), 5.0, f32::INFINITY).is_empty());
}

fn state(points: Vec<PointEffect>, smoke: Vec<SmokeEmitter>, time: f64) -> EffectsState {
    EffectsState {
        time,
        wind: Vec3::new(5.0, 0.0, 0.0),
        wakes: Vec::new(),
        points,
        smoke,
        funnel: FunnelSmokeLook::default(),
        splash: SplashLook::default(),
        data: Default::default(),
        hull: Default::default(),
    }
}

fn funnel() -> SmokeEmitter {
    SmokeEmitter {
        position: Vec3::new(0.0, 20.0, 0.0),
        velocity: Vec3::new(0.0, 0.0, -6.0),
        size: 3.0,
        density: 0.6,
        kind: SmokeKind::Funnel,
        seed: 3,
        out_for: 0.0,
    }
}

fn column(age: f32) -> PointEffect {
    PointEffect {
        kind: PointEffectKind::WaterColumn,
        position: Vec3::new(0.0, 0.0, -300.0),
        age,
        strength: 1.0,
        seed: 9,
    }
}

#[test]
fn groups_out_of_view_are_left_out_and_the_rest_drawn_as_before() {
    // A column ahead of the camera and one behind it: looking ahead, the build keeps
    // exactly the particles the full build has of the column ahead.
    let light = Lighting::daylight(sun_direction(120.0, 30.0), SkyDesc::default());
    let behind = PointEffect {
        position: Vec3::new(0.0, 0.0, 400.0),
        seed: 4,
        ..column(2.0)
    };
    let s = state(vec![column(2.0), behind], Vec::new(), 1234.5);
    let eye = Vec3::new(0.0, 10.0, 50.0);
    let camera = crate::camera::Camera::look_at(eye, Vec3::new(0.0, 10.0, -300.0), 0.8, 0.5, 1e5);
    let frustum = crate::cull::Frustum::from_matrix(camera.view_projection(16.0 / 9.0));
    let run = |view| {
        let mut buffers = ParticleBuffers::default();
        build_into(
            &mut buffers,
            &ParticleSources {
                state: &s,
                time: s.time,
                ship_smoke: &[],
                ships: &[],
                extra: &[],
                density: 1.0,
                camera: eye,
                lighting: &light,
                sea_level: None,
                view,
                lens_reach: LensSprayReach::DEFAULT,
            },
        );
        buffers.out
    };
    let (all, seen) = (run(None), run(Some(&frustum)));
    let ahead: Vec<ParticleRaw> = all
        .iter()
        .filter(|p| p.center_size[2] < 0.0)
        .copied()
        .collect();
    assert!(!ahead.is_empty() && ahead.len() < all.len());
    assert_eq!(seen, ahead);
}

#[test]
fn particles_are_deterministic_and_sorted() {
    let light = Lighting::daylight(sun_direction(120.0, 30.0), SkyDesc::default());
    let s = state(vec![column(2.0)], vec![funnel()], 1234.5);
    let a = build(
        &s,
        s.time,
        &[],
        &[],
        1.0,
        Vec3::new(0.0, 10.0, 50.0),
        &light,
    );
    let b = build(
        &s,
        s.time,
        &[],
        &[],
        1.0,
        Vec3::new(0.0, 10.0, 50.0),
        &light,
    );
    assert!(!a.is_empty());
    assert_eq!(a, b);
    let cam = Vec3::new(0.0, 10.0, 50.0);
    let d: Vec<f32> = a
        .iter()
        .map(|p| Vec3::from_slice(&p.center_size[..3]).distance(cam))
        .collect();
    assert!(d.windows(2).all(|w| w[0] >= w[1]), "back to front");
    // Fewer with a lower density.
    assert!(build(&s, s.time, &[], &[], 0.3, cam, &light).len() < a.len());
}

#[test]
fn column_rises_then_ends() {
    let light = Lighting::daylight(sun_direction(120.0, 30.0), SkyDesc::default());
    let cam = Vec3::new(0.0, 10.0, 0.0);
    let top = |age| {
        build(
            &state(vec![column(age)], vec![], 0.0),
            0.0,
            &[],
            &[],
            1.0,
            cam,
            &light,
        )
        .iter()
        .map(|p| p.center_size[1])
        .fold(0.0f32, f32::max)
    };
    assert!(top(0.5) < top(2.5), "{} {}", top(0.5), top(2.5));
    assert!(top(2.5) > 25.0 && top(2.5) < 70.0, "{}", top(2.5));
    assert!(
        build(
            &state(vec![column(30.0)], vec![], 0.0),
            0.0,
            &[],
            &[],
            1.0,
            cam,
            &light
        )
        .is_empty()
    );
}

/// The curtain's puffs of a torpedo hit (strength 2.5, the game's) at `age`.
fn curtain_at(age: f32) -> Vec<Particle> {
    let e = PointEffect {
        strength: 2.5,
        ..column(age)
    };
    let mut out = Vec::new();
    curtain(
        &e,
        45.0 * 2.5f32.cbrt(),
        147,
        Vec3::ZERO,
        &SplashLook::default(),
        &mut out,
    );
    out.retain(|p| p.opacity > 0.05);
    out
}

#[test]
fn a_torpedo_curtain_stands_tall_and_wide_then_falls_within_four_seconds() {
    // Observed: low at the hit, a fan above the masts 2 s later, a white wall hiding
    // the hull, gone 3–4 s after the hit.
    let height = 45.0 * 2.5f32.cbrt();
    let top = |age| {
        curtain_at(age)
            .iter()
            .map(|p| p.pos.y + 0.5 * p.size)
            .fold(0.0f32, f32::max)
    };
    assert!(top(0.2) < 0.6 * height, "{} at 0.2 s", top(0.2));
    assert!(top(1.0) > 0.75 * height, "{} at 1 s", top(1.0));
    assert!(top(2.0) > 0.85 * height, "{} at 2 s", top(2.0));
    // It stands as one wall from the sea up: puffs in every fifth of its height.
    let wall = curtain_at(1.5);
    for band in 0..5 {
        let (lo, hi) = (band as f32 * 0.2 * height, (band + 1) as f32 * 0.2 * height);
        assert!(
            wall.iter().any(|p| (lo..hi).contains(&p.pos.y)),
            "nothing between {lo} and {hi} m"
        );
    }
    // About 30 m across at the top (half of the three columns' 60 m observed).
    let spread = wall
        .iter()
        .map(|p| p.pos.x.abs().max((p.pos.z + 300.0).abs()))
        .fold(0.0f32, f32::max);
    assert!((12.0..30.0).contains(&spread), "{spread} m");
    // White and opaque while it stands; gone by 4 s.
    assert!(wall.iter().all(|p| p.albedo.min_element() > 0.9));
    // Jets flare out as they climb, turn vertical and visibly fall before fading.
    assert!(wall.iter().any(|p| p.streak.x.abs() > 1.0));
    assert!(top(3.0) < 0.7 * top(2.0));
    assert!(curtain_at(4.0).is_empty(), "{} left", curtain_at(4.0).len());
}

#[test]
fn a_fireball_burns_orange_for_seconds() {
    // A white core within a fraction of a second, then orange, cooling over seconds.
    assert!(fireball_heat(0.0, 1.0) > 0.99);
    let orange = fireball_heat(1.0, 1.0);
    assert!((0.2..0.45).contains(&orange), "{orange}");
    let c = fire_color(orange);
    assert!(c.y < 0.6 * c.x && c.z < 0.25, "{c:?}");
    assert!(fireball_heat(4.0, 1.0) < 0.1);
    let e = PointEffect {
        kind: PointEffectKind::Explosion,
        position: Vec3::ZERO,
        age: 2.5,
        strength: 1.2,
        seed: 3,
    };
    let mut out = Vec::new();
    explosion(&e, 1.0, Vec3::ZERO, &mut out);
    let glowing: Vec<_> = out
        .iter()
        .filter(|p| p.emissive.x > 0.3 && p.opacity > 0.3)
        .collect();
    assert!(!glowing.is_empty(), "no fire at 2.5 s");
    // A ball of a few metres to a deck house across, not one filling the optic.
    let size = glowing.iter().map(|p| p.size).fold(0.0f32, f32::max);
    assert!((4.0..15.0).contains(&size), "{size} m");
}

#[test]
fn a_flash_whites_out_an_optic_trained_on_it_not_a_wide_view() {
    let flash = |age| PointEffect {
        kind: PointEffectKind::Flash,
        position: Vec3::new(0.0, 5.0, -560.0),
        age,
        strength: 1.0,
        seed: 1,
    };
    let eye = Vec3::new(0.0, 5.0, 0.0);
    let at = Vec3::new(0.0, 5.0, -560.0);
    let optic = crate::camera::Camera::look_at(eye, at, 0.26, 1.0, 1e4);
    let bridge = crate::camera::Camera::look_at(eye, at, 1.05, 1.0, 1e4);
    let away = crate::camera::Camera::look_at(eye, Vec3::new(0.0, 5.0, 560.0), 0.26, 1.0, 1e4);
    let ev = |age, cam: &crate::camera::Camera| flash_overexposure(&[flash(age)], cam);
    // Full in the optic over its hold (observed: white at 4.5 s), then gone.
    assert!(
        ev(1.0, &optic) > 2.0 && ev(4.5, &optic) > 2.0,
        "{}",
        ev(1.0, &optic)
    );
    assert!(ev(0.0, &optic) < 0.01 && ev(FLASH_GONE, &optic) < 0.01);
    assert!(ev(1.0, &bridge) < 0.5, "{}", ev(1.0, &bridge));
    // A close external view of the break should still show the hull.
    let close = crate::camera::Camera::look_at(eye, at, 0.8, 1.0, 1e4);
    let nearby = PointEffect {
        position: Vec3::new(0.0, 5.0, -50.0),
        ..flash(2.0)
    };
    assert!(flash_overexposure(&[nearby], &close) < 0.6);
    assert!(ev(1.0, &away) == 0.0);
    // Other effects never white out the view.
    let column = [column(1.0)];
    assert_eq!(flash_overexposure(&column, &optic), 0.0);
}

#[test]
fn a_blast_under_water_stays_there_and_lights_the_sea_only_when_shallow() {
    let blast = |depth: f32, age: f32| {
        let e = PointEffect {
            kind: PointEffectKind::UnderwaterBlast,
            position: Vec3::new(10.0, 2.0 - depth, -50.0),
            age,
            strength: 0.5,
            seed: 4,
        };
        let mut out = Vec::new();
        underwater_blast(&e, 1.0, Some(2.0), &mut out);
        out
    };
    let glowing = |ps: &[Particle]| ps.iter().filter(|p| p.emissive.max_element() > 0.0).count();
    for depth in [10.0, 40.0, 120.0] {
        for age in [0.02, 0.5, 2.0, 6.0, 12.0] {
            let ps = blast(depth, age);
            // Nothing above the sea but the lit patch (a flat sheet on it), and no fire.
            for p in &ps {
                let sheet = p.sheet != Vec3::ZERO;
                assert!(
                    sheet || p.pos.y + 0.5 * p.size <= 2.0 + 1e-3,
                    "{depth} m, {age} s"
                );
                assert!(p.layer != SpriteLayer::Flame);
            }
            if age > 0.4 {
                assert_eq!(glowing(&ps), 0, "the flash is brief");
            }
        }
        // The flash: at the blast, plus a patch on the sea when shallow.
        let first = blast(depth, 0.02);
        let patch = first.iter().find(|p| p.sheet != Vec3::ZERO);
        assert_eq!(patch.is_some(), depth < BLAST_PATCH_DEPTH, "{depth} m");
        if let Some(p) = patch {
            assert!((p.pos.y - 2.5).abs() < 1e-4);
        }
    }
    // The patch dims with depth.
    let patch = |d| {
        blast(d, 0.02)
            .into_iter()
            .find(|p| p.sheet != Vec3::ZERO)
            .unwrap()
            .emissive
            .y
    };
    assert!(patch(10.0) > 3.0 * patch(40.0));
    // Bubbles have risen after a few seconds.
    let mean_y = |ps: &[Particle]| ps.iter().map(|p| p.pos.y).sum::<f32>() / ps.len() as f32;
    assert!(mean_y(&blast(40.0, 6.0)) > mean_y(&blast(40.0, 1.0)) + 3.0);
}

#[test]
fn a_dome_rises_and_slumps_on_the_sea() {
    let top = |age: f32| {
        let e = PointEffect {
            kind: PointEffectKind::Dome,
            position: Vec3::ZERO,
            age,
            strength: 0.5,
            seed: 4,
        };
        let mut out = Vec::new();
        dome(&e, 1.0, Vec3::ZERO, &mut out);
        out.iter().map(|p| p.pos.y).fold(0.0, f32::max)
    };
    assert!(top(0.6) > 6.0, "{}", top(0.6));
    assert!(top(4.0) < 3.0, "{}", top(4.0));
}

#[test]
fn smoke_trails_downwind_and_is_stable_over_time() {
    let light = Lighting::daylight(sun_direction(120.0, 30.0), SkyDesc::default());
    let cam = Vec3::new(0.0, 10.0, 200.0);
    let at = |t| {
        build(
            &state(vec![], vec![funnel()], t),
            t,
            &[],
            &[],
            1.0,
            cam,
            &light,
        )
    };
    let p = at(100.0);
    // Old puffs are downwind (+x) and behind the ship (it moves towards −z).
    let far = p
        .iter()
        .map(|p| Vec3::from_slice(&p.center_size[..3]))
        .max_by(|a, b| xz(*a).length().total_cmp(&xz(*b).length()))
        .unwrap();
    assert!(far.x > 20.0 && far.z > 20.0, "{far}");
    // A puff keeps its identity: half an interval later the plume changes only a little.
    let q = at(100.05);
    assert!(p.len().abs_diff(q.len()) <= 2, "{} {}", p.len(), q.len());
}

#[test]
fn funnel_smoke_is_a_thin_short_wisp() {
    // The data's look: faint puffs that live about 8 s (FunnelSmokeLook::default).
    let s = state(vec![], vec![funnel()], 100.0);
    let mut out = Vec::new();
    smoke(
        &s.smoke[0],
        &s.funnel,
        (s.time, f32::INFINITY),
        1.0,
        s.wind,
        &mut out,
    );
    assert!(!out.is_empty());
    let most = out.iter().map(|p| p.opacity).fold(0.0, f32::max);
    assert!(most < 0.5, "{most}");
    // Gone within the ship's and the wind's travel over a life (6 + 5 m/s × 8.4 s × 1.1).
    let reach = out
        .iter()
        .map(|p| xz(p.pos - s.smoke[0].position).length())
        .fold(0.0, f32::max);
    assert!(reach < 11.0 * 8.4 * 1.15, "{reach}");
    // Born about a funnel wide.
    let smallest = out.iter().map(|p| p.size).fold(f32::INFINITY, f32::min);
    assert!(smallest < 1.3 * s.smoke[0].size, "{smallest}");
}

#[test]
fn fire_smoke_is_a_rising_thinning_column() {
    let light = Lighting::daylight(sun_direction(120.0, 30.0), SkyDesc::default());
    let cam = Vec3::new(0.0, 10.0, 400.0);
    let fire = SmokeEmitter {
        position: Vec3::ZERO,
        velocity: Vec3::ZERO,
        size: 6.0,
        density: 1.0,
        kind: SmokeKind::Fire,
        seed: 7,
        out_for: 0.0,
    };
    let p = build(
        &state(vec![], vec![fire], 200.0),
        200.0,
        &[],
        &[],
        1.0,
        cam,
        &light,
    );
    let smoke: Vec<_> = p
        .iter()
        .filter(|p| p.albedo_opacity[0] < 0.1 && p.center_size[1] > 10.0)
        .collect();
    let top = smoke
        .iter()
        .max_by(|a, b| a.center_size[1].total_cmp(&b.center_size[1]))
        .unwrap();
    let low = smoke
        .iter()
        .min_by(|a, b| a.center_size[1].total_cmp(&b.center_size[1]))
        .unwrap();
    // Climbs far above the old 60 m ceiling, stays narrower than tall, thins as it goes.
    assert!(top.center_size[1] > 120.0, "{:?}", top.center_size);
    assert!(
        top.center_size[3] < 0.5 * top.center_size[1],
        "{:?}",
        top.center_size
    );
    assert!(top.albedo_opacity[3] < 0.2 * low.albedo_opacity[3].max(0.05));
    // Downwind (+x).
    assert!(top.center_size[0] > 100.0, "{:?}", top.center_size);
}

#[test]
fn self_shadow_darkens_the_far_side() {
    let mut a = Particle::new(Vec3::ZERO, 10.0, SpriteLayer::Puff);
    a.extinction = 1.0;
    let b = Particle {
        pos: Vec3::new(0.0, 4.0, 0.0),
        ..a
    };
    let mut l = Vec::new();
    group_light(&[a, b], Vec3::Y, &mut Occluders::default(), |s, k| {
        l.push((s, k))
    });
    assert!(l[0].0 < 0.5 && (l[1].0 - 1.0).abs() < 1e-6, "{l:?}");
}

#[test]
fn spray_near_the_eye_counts_at_the_lens() {
    let eye = Vec3::new(0.0, 5.0, 0.0);
    let at = |d: f32, layer| {
        let mut p = Particle::new(eye + Vec3::new(0.0, 0.0, -d), 0.0, layer);
        p.opacity = 1.0;
        p
    };
    let reach = (2.0, 10.0);
    // An opaque droplet at the eye counts 1, half its reach away a half.
    assert!((lens_spray(&[at(0.0, SpriteLayer::Droplets)], eye, reach, 1.0) - 1.0).abs() < 1e-6);
    assert!((lens_spray(&[at(1.0, SpriteLayer::Droplets)], eye, reach, 1.0) - 0.5).abs() < 1e-6);
    // Spray reaches farther; smoke, beyond the reach and sheets on the sea do not count.
    assert!((lens_spray(&[at(5.0, SpriteLayer::Spray)], eye, reach, 1.0) - 0.5).abs() < 1e-6);
    assert_eq!(
        lens_spray(&[at(0.0, SpriteLayer::Puff)], eye, reach, 1.0),
        0.0
    );
    assert_eq!(
        lens_spray(&[at(3.0, SpriteLayer::Droplets)], eye, reach, 1.0),
        0.0
    );
    let mut sheet = at(0.0, SpriteLayer::Spray);
    sheet.sheet = Vec3::X;
    assert_eq!(lens_spray(&[sheet], eye, reach, 1.0), 0.0);
    // Per unit of density: half the particles at half the density count the same.
    let two = [at(0.0, SpriteLayer::Spray), at(0.0, SpriteLayer::Spray)];
    assert_eq!(
        lens_spray(&two, eye, reach, 1.0),
        lens_spray(&two[..1], eye, reach, 0.5)
    );
}

#[test]
fn emitted_slots_are_unique_and_young_first_last() {
    let v: Vec<_> = emitted(10.25, 0.5, 4.0, 20).collect();
    assert!(v.iter().all(|&(_, a)| (0.0..=4.0).contains(&a)));
    assert!(v.windows(2).all(|w| w[0].1 > w[1].1 && w[0].0 < w[1].0));
    assert_eq!(v.last().unwrap().1, 0.25);
}

#[test]
fn a_shock_ring_point_effect_lays_its_ring_and_ends() {
    let light = Lighting::daylight(sun_direction(120.0, 30.0), SkyDesc::default());
    let ring = |age: f32| {
        let e = PointEffect {
            kind: PointEffectKind::ShockRing,
            position: Vec3::new(0.0, 0.0, -200.0),
            age,
            strength: 0.25,
            seed: 6,
        };
        let cam = Vec3::new(0.0, 30.0, 0.0);
        build(
            &state(vec![e], vec![], 0.0),
            0.0,
            &[],
            &[],
            1.0,
            cam,
            &light,
        )
        .len()
    };
    assert_eq!(ring(0.3), crate::combat::RING_PIECES as usize);
    assert_eq!(ring(crate::combat::RING_LIFE + 0.1), 0);
}

#[test]
fn the_packed_velocity_round_trips_to_a_sixteenth_of_a_metre_a_second() {
    assert_eq!(pack_horizontal(None), -1.0);
    assert_eq!(pack_horizontal(Some(Vec3::new(f32::NAN, 0.0, 0.0))), -1.0);
    for v in [
        Vec3::ZERO,
        Vec3::new(23.4, -9.0, -0.03),
        Vec3::new(-127.9, 4.0, 127.9),
        Vec3::new(300.0, 0.0, -300.0),
    ] {
        let packed = pack_horizontal(Some(v));
        assert!((0.0..16_777_216.0).contains(&packed));
        assert_eq!(packed, packed.floor(), "an integer, exact in an f32");
        let back = unpack_horizontal(packed).expect("known");
        let clamped = glam::Vec2::new(v.x, v.z).clamp(
            glam::Vec2::splat(-MOTION_RANGE),
            glam::Vec2::splat(MOTION_RANGE - 1.0 / 16.0),
        );
        assert!(
            (back - clamped).abs().max_element() <= 1.0 / 32.0 + 1e-5,
            "{v} {back}"
        );
    }
}

/// Each burst's particles carry the velocity their place changes by: the same particle a
/// short step later moved by its velocity × the step.
#[test]
fn burst_particles_move_by_their_velocity() {
    let at = |kind, age: f32, strength| {
        let e = PointEffect {
            kind,
            position: Vec3::new(30.0, 0.0, -200.0),
            age,
            strength,
            seed: 11,
        };
        let state = state(vec![e], Vec::new(), 0.0);
        let mut out = Vec::new();
        point_particles(
            &e,
            &state,
            (1.0, Vec3::new(5.0, 0.0, 1.0), Some(0.0)),
            &mut out,
        );
        out
    };
    let kinds = [
        (PointEffectKind::WaterColumn, 1.2, 0.6),
        (PointEffectKind::WaterColumn, 1.0, 2.5),
        (PointEffectKind::Explosion, 0.2, 1.0),
        (PointEffectKind::Explosion, 3.0, 1.0),
        (PointEffectKind::UnderwaterBlast, 0.4, 0.5),
        (PointEffectKind::Dome, 0.4, 0.5),
    ];
    let step = 1e-3;
    for (kind, age, strength) in kinds {
        let (a, b) = (at(kind, age, strength), at(kind, age + step, strength));
        assert_eq!(a.len(), b.len(), "{kind:?} at {age} s: the same particles");
        // (A path's kink within the difference's 5 ms, such as the drift setting in,
        // gives a value between the two sides: allowed for a few.)
        let (mut checked, mut off) = (0, 0);
        for (p, q) in a.iter().zip(&b) {
            let Some(v) = p.velocity else { continue };
            let moved = (q.pos - p.pos) / step;
            let error = (moved - v).length();
            assert!(
                error < 0.5 * v.length().max(5.0),
                "{kind:?} at {age} s: moved at {moved}, velocity {v}"
            );
            if error > 0.05 * v.length().max(5.0) {
                off += 1;
            }
            checked += 1;
        }
        assert!(
            checked > 10,
            "{kind:?}: {checked} particles with a velocity"
        );
        assert!(
            off * 20 <= checked,
            "{kind:?} at {age} s: {off} of {checked} off"
        );
    }
    // The fast ones are fast: a young fireball expands at tens of metres a second.
    let fastest = at(PointEffectKind::Explosion, 0.05, 1.0)
        .iter()
        .filter_map(|p| p.velocity)
        .map(Vec3::length)
        .fold(0.0, f32::max);
    assert!(fastest > 20.0, "{fastest} m/s");
}
