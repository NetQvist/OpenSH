use super::*;

#[test]
fn a_beam_ends_on_the_sea_and_lights_it() {
    let st = CombatState::from_frame(&CombatFrame {
        beams: &[
            SearchBeam {
                origin: Vec3::new(0.0, 10.0, 0.0),
                direction: Vec3::new(1.0, -0.01, 0.0),
                reach: 2000.0,
                spread: 0.0,
                color: Vec3::ZERO,
            },
            SearchBeam {
                origin: Vec3::ZERO,
                direction: Vec3::ZERO,
                reach: 2000.0,
                spread: 0.0,
                color: Vec3::ZERO,
            },
        ],
        ..CombatFrame::default()
    });
    assert_eq!(st.beams.len(), 1, "the beam without a direction is dropped");
    let d = derive(&st, 1.0, &view());
    assert_eq!(d.groups.len(), 1);
    assert_eq!(d.groups[0].len(), 2 + BEAM_PIECES);
    assert_eq!(d.lights.len(), 1);
    // 10 m up, 1 % down: on the sea at 1000 m.
    assert!((d.lights[0].position.x - 1000.0).abs() < 1.0);
    // The sea 6 m below the frame's zero (the eye's height): 16 m above it, 1600 m on.
    let low = View {
        sea_level: -6.0,
        ..view()
    };
    let d = derive(&st, 1.0, &low);
    assert!((d.lights[0].position.x - 1600.0).abs() < 1.0);
}

fn view() -> View {
    View {
        camera: Vec3::new(0.0, 10.0, 200.0),
        per_px: 2.0 * (0.5f32 * 1.0).tan() / 1080.0,
        splash: Default::default(),
        data: Default::default(),
        sea_level: 0.0,
    }
}

fn flash(t: f64) -> MuzzleFlash {
    MuzzleFlash {
        position: Vec3::new(0.0, 5.0, 0.0),
        direction: Vec3::new(0.0, 0.1, -1.0),
        fired: t,
        calibre: 0.088,
        seed: 1,
        effect: None,
    }
}

fn state_with(f: impl FnOnce(&mut CombatState)) -> CombatState {
    let mut s = CombatState {
        time: 10.0,
        wind: Vec3::new(5.0, 0.0, 0.0),
        ..CombatState::default()
    };
    f(&mut s);
    s
}

fn count(d: &Derived) -> usize {
    d.groups.iter().map(Vec::len).sum()
}

#[test]
fn flash_is_brief_and_lights_only_at_first() {
    let at = |age: f64| {
        derive(
            &state_with(|s| s.flashes.push(flash(10.0 - age))),
            1.0,
            &view(),
        )
    };
    let young = at(0.01);
    assert!(!young.lights.is_empty() && count(&young) >= 2);
    let bright: f32 = young.lights[0].color.max_element();
    assert!(bright > 300.0, "{bright}");
    // After the flash only smoke is left, and no light.
    let later = at(1.0);
    assert!(later.lights.is_empty() && count(&later) >= 3);
    assert!(later.groups[0].iter().all(|p| p.streak == Vec3::ZERO));
    // Over after the smoke's life; not yet fired: nothing.
    assert_eq!(count(&at(f64::from(FLASH_LIFE) + 0.1)), 0);
    assert_eq!(count(&at(-1.0)), 0);
}

#[test]
fn flash_scales_with_the_bore() {
    let size = |c: f32| {
        let mut f = flash(10.0);
        f.calibre = c;
        derive(&state_with(|s| s.flashes.push(f)), 1.0, &view()).groups[0][0].size
    };
    assert!(size(0.088) > 2.0 * size(0.02));
}

fn tracer_shell(t: f64) -> ShellVisual {
    ShellVisual {
        origin: Vec3::new(0.0, 5.0, 0.0),
        end: Vec3::new(0.0, 0.0, -2000.0),
        fired: t,
        impact: t + 3.0,
        calibre: 0.02,
        tracer: true,
        seed: 4,
        trace: None,
    }
}

#[test]
fn tracer_follows_its_path_and_ends_at_the_impact() {
    let s = tracer_shell(10.0 - 1.5);
    let d = derive(&state_with(|st| st.shells.push(s)), 1.0, &view());
    let head = d.groups[0][0];
    assert!(head.streak.length() > 1.0);
    // The streak's centre lies between the origin and the end, near mid-flight.
    assert!(head.pos.z < -800.0 && head.pos.z > -1200.0, "{}", head.pos);
    // Once landed or without a tracer: nothing.
    assert!(
        derive(
            &state_with(|st| st.shells.push(tracer_shell(5.0))),
            1.0,
            &view()
        )
        .groups
        .is_empty()
    );
    let dark = ShellVisual { tracer: false, ..s };
    assert!(
        derive(&state_with(|st| st.shells.push(dark)), 1.0, &view())
            .groups
            .is_empty()
    );
    // Gravity bends the path through both ends.
    assert!((shell_at(&s, 0.0) - s.origin).length() < 1e-4);
    assert!((shell_at(&s, 3.0) - s.end).length() < 1e-3);
    assert!(shell_at(&s, 1.5).y > 5.0);
}

/// The stock heavy shells' trace as read: 0.02 s sprites 0.4 m wide shrinking to
/// nothing, orange to yellow, opacity 1 → 0.7 over the first fifth, then 0 rising to 1.
fn trace_effect() -> crate::effects::DataEffect {
    use crate::effects::{DataBitmap, DataEffect, DataEmitter};
    DataEffect {
        emitters: vec![DataEmitter {
            life: 1.0,
            bitmaps: vec![DataBitmap {
                additive: true,
                life: 0.02,
                rate: 5000.0,
                size: 0.4,
                size_curve: vec![[0.0, 1.0], [1.0, 0.0]],
                opacity: 1.0,
                opacity_curve: vec![[0.0, 1.0], [0.2, 0.7], [0.2001, 0.0], [1.0, 1.0]],
                colours: vec![
                    (0.0, Vec3::new(1.0, 0.2, 0.05)),
                    (0.2, Vec3::new(1.0, 1.0, 0.2)),
                ],
                ..DataBitmap::default()
            }],
            ..DataEmitter::default()
        }],
        under_water: false,
    }
}

#[test]
fn data_trace_follows_the_round_and_keeps_its_light_far_away() {
    let trace = ShellTrace::from_effect(&trace_effect()).unwrap();
    assert!((trace.span - 0.02).abs() < 1e-6);
    // Widest at the head, brightest there; the next segment is in the dark gap.
    assert!(trace.width[0] > trace.width[5] && trace.width[0] < 0.4);
    assert!(trace.radiance[0].x > 10.0 * trace.radiance[1].x);
    // Without an additive bitmap, or with nothing to see: no trace.
    let mut dark = trace_effect();
    dark.emitters[0].bitmaps[0].additive = false;
    assert_eq!(ShellTrace::from_effect(&dark), None);
    let s = ShellVisual {
        tracer: false,
        trace: Some(trace),
        calibre: 0.088,
        ..tracer_shell(10.0 - 1.5)
    };
    let d = derive(&state_with(|st| st.shells.push(s)), 1.0, &view());
    let g = &d.groups[0];
    assert_eq!(g.len(), TRACE_POINTS);
    // Head segment at the round, about 1/6 of 20 ms of flight long (667 m/s).
    let head = g[0];
    assert!(
        (head.pos - shell_at(&s, 1.5)).length() < 2.0,
        "{}",
        head.pos
    );
    assert!((head.streak.length() * 2.0 - 667.0 * 0.02 / 6.0).abs() < 0.3);
    // ~1 km off a 0.4 m streak is under a pixel: drawn a pixel wide, as bright in all.
    assert!(head.size > trace.width[0]);
    let energy = head.size * head.emissive.x;
    assert!((energy - trace.width[0] * trace.radiance[0].x).abs() < 1e-3 * energy.max(1.0));
    // Not before it leaves nor once it landed.
    for t in [12.0, 5.0] {
        let gone = ShellVisual {
            fired: t,
            impact: t + 3.0,
            ..s
        };
        assert!(
            derive(&state_with(|st| st.shells.push(gone)), 1.0, &view())
                .groups
                .is_empty()
        );
    }
}

#[test]
fn splash_grows_with_the_projectile() {
    let top = |size: f32| {
        let b = Burst {
            kind: BurstKind::Splash,
            position: Vec3::ZERO,
            time: 10.0 - 1.5,
            size,
            seed: 2,
            effect: None,
        };
        derive(&state_with(|s| s.bursts.push(b)), 1.0, &view())
            .groups
            .iter()
            .flatten()
            .map(|p| p.pos.y)
            .fold(0.0, f32::max)
    };
    let (small, deck, bomb) = (top(0.02), top(0.088), top(0.3));
    assert!(small < deck && deck < bomb, "{small} {deck} {bomb}");
    assert!((5.0..30.0).contains(&deck), "{deck}");
    assert!(splash_strength(0.3) <= 8.0);
}

#[test]
fn flak_burst_is_a_dark_cloud_with_a_flash() {
    let b = |age: f64| Burst {
        kind: BurstKind::Flak,
        position: Vec3::new(0.0, 300.0, -500.0),
        time: 10.0 - age,
        size: 0.088,
        seed: 3,
        effect: None,
    };
    let young = derive(&state_with(|s| s.bursts.push(b(0.02))), 1.0, &view());
    assert!(!young.lights.is_empty());
    let old = derive(&state_with(|s| s.bursts.push(b(3.0))), 1.0, &view());
    assert!(old.lights.is_empty());
    let dark = old.groups[0]
        .iter()
        .filter(|p| p.albedo.max_element() < 0.1 && p.opacity > 0.1)
        .count();
    assert!(dark >= 5, "{dark}");
    assert_eq!(
        count(&derive(
            &state_with(|s| s.bursts.push(b(f64::from(FLAK_LIFE) + 1.0))),
            1.0,
            &view()
        )),
        0
    );
}

#[test]
fn stores_props_and_trails_draw() {
    let st = FallingStore {
        kind: StoreKind::Bomb,
        position: Vec3::new(0.0, 200.0, -300.0),
        velocity: Vec3::new(0.0, -80.0, -60.0),
        length: 2.0,
        diameter: 0.4,
    };
    let pr = PropDisc {
        hub: Vec3::new(10.0, 100.0, -300.0),
        axis: Vec3::NEG_Z,
        radius: 1.6,
        strength: 1.0,
    };
    let tr = SmokeTrail {
        position: Vec3::new(0.0, 150.0, -300.0),
        velocity: Vec3::new(0.0, -20.0, -60.0),
        size: 20.0,
        density: 1.0,
        burning: true,
        falling: true,
        seed: 6,
        effect: None,
    };
    let d = derive(
        &state_with(|s| {
            s.stores.push(st);
            s.props.push(pr);
            s.trails.push(tr);
        }),
        1.0,
        &view(),
    );
    assert_eq!(d.groups[0].len(), 1);
    assert!(d.groups[0][0].streak.length() > 0.9);
    assert_eq!(d.groups[1].len(), PROP_WEDGES as usize);
    assert!(d.groups[2].len() > 50);
    assert!(!d.lights.is_empty(), "a burning aircraft lights the air");
    // The nose points along the velocity.
    let nose = st.pose().transform_vector3(Vec3::NEG_Z);
    assert!(nose.dot(st.velocity.normalize()) > 0.999);
    // A disc seen edge-on is a thinner line than seen face-on.
    let width = |hub: Vec3| {
        let p = PropDisc { hub, ..pr };
        derive(&state_with(|s| s.props.push(p)), 1.0, &view()).groups[0][0].size
    };
    assert!(width(Vec3::new(0.0, 10.0, 0.0)) > 2.0 * width(Vec3::new(400.0, 10.0, 200.0)));
}

#[test]
fn crash_splashes_burns_and_ends() {
    let c = Crash {
        position: Vec3::new(0.0, 0.0, -400.0),
        time: 5.0,
        size: 22.0,
        seed: 8,
        effect: None,
    };
    let at = |t: f64| {
        derive(
            &CombatState {
                time: t,
                crashes: vec![c],
                ..CombatState::default()
            },
            1.0,
            &view(),
        )
    };
    let early = at(5.5);
    assert!(count(&early) > 100 && !early.lights.is_empty());
    let mid = at(25.0);
    assert!(count(&mid) > 20, "{}", count(&mid));
    assert_eq!(count(&at(5.0 + f64::from(CRASH_LIFE) + 1.0)), 0);
    assert_eq!(count(&at(4.0)), 0);
}

#[test]
fn same_input_same_output_and_caps_hold() {
    let many: Vec<MuzzleFlash> = (0..200)
        .map(|i| MuzzleFlash {
            position: Vec3::new(i as f32, 5.0, 0.0),
            ..flash(10.0)
        })
        .collect();
    let s = state_with(|st| st.flashes = many);
    let a = derive(&s, 1.0, &view());
    let b = derive(&s, 1.0, &view());
    assert_eq!(a.groups.len(), MAX_FLASHES);
    assert_eq!(count(&a), count(&b));
    assert!(
        a.groups
            .iter()
            .flatten()
            .zip(b.groups.iter().flatten())
            .all(|(x, y)| x.pos == y.pos && x.size == y.size)
    );
    // The nearest are kept: the camera is at x = 0.
    let max_x = a
        .groups
        .iter()
        .flatten()
        .map(|p| p.pos.x)
        .fold(0.0, f32::max);
    assert!(max_x < 70.0, "{max_x}");
}

#[test]
fn bad_input_is_dropped() {
    let mut bad = flash(1.0);
    bad.position = Vec3::NAN;
    let zero_dir = MuzzleFlash {
        direction: Vec3::ZERO,
        ..flash(1.0)
    };
    let st = CombatState::from_frame(&CombatFrame {
        time: f64::NAN,
        wind: Vec3::NAN,
        flashes: &[bad, zero_dir, flash(1.0)],
        shells: &[ShellVisual {
            impact: 0.0,
            ..tracer_shell(1.0)
        }],
        ..CombatFrame::default()
    });
    assert_eq!(st.flashes.len(), 1);
    assert!(st.shells.is_empty());
    assert_eq!((st.time, st.wind), (0.0, Vec3::ZERO));
    assert!(!st.is_empty());
    assert!(CombatState::default().is_empty());
}

#[test]
fn a_shock_ring_races_out_and_fades_within_its_life() {
    assert!(ring_shape(-0.01, 1.0).is_none());
    assert!(ring_shape(RING_LIFE, 1.0).is_none());
    assert!(ring_shape(0.5, 0.0).is_none());
    assert!(ring_shape(f32::NAN, 1.0).is_none());
    assert_eq!(
        crate::effects::PointEffectKind::ShockRing.duration(),
        RING_LIFE
    );
    let at = |t: f32| ring_shape(t, 1.0).unwrap();
    // Most of its reach in the first half second, never past it.
    let ages = [0.0, 0.05, 0.1, 0.3, 0.6, 1.0, 1.19];
    for w in ages.windows(2) {
        let (a, b) = (at(w[0]), at(w[1]));
        assert!(b.radius > a.radius && b.width > a.width, "{w:?}");
    }
    assert!(at(0.5).radius > 0.75 * RING_REACH && at(1.19).radius < RING_REACH);
    // Faint at the burst, strongest early, all but gone at a second.
    assert!(at(0.0).opacity < 1e-3);
    assert!(at(0.05).opacity > 0.4);
    assert!(at(0.05).opacity > at(0.5).opacity && at(0.5).opacity > at(1.0).opacity);
    assert!(at(1.0).opacity < 0.03);
    // The band is narrow beside the radius; the scale sizes it.
    assert!(at(0.6).width < 0.2 * at(0.6).radius);
    let half = ring_shape(0.6, 0.5).unwrap();
    assert!((half.radius - 0.5 * at(0.6).radius).abs() < 1e-3);
}

#[test]
fn a_bomb_splash_lays_a_flat_ring_on_the_sea_and_a_shell_none() {
    let burst = |size: f32, age: f64| Burst {
        kind: BurstKind::Splash,
        position: Vec3::new(0.0, 0.0, -300.0),
        time: 10.0 - age,
        size,
        seed: 5,
        effect: None,
    };
    // The ring is the group of flat sheets (streak and sheet both set).
    let rings = |b: Burst| -> Vec<Vec<Particle>> {
        derive(&state_with(|s| s.bursts.push(b)), 1.0, &view())
            .groups
            .into_iter()
            .filter(|g| g.iter().all(|p| p.sheet != Vec3::ZERO))
            .collect()
    };
    let bomb = rings(burst(0.3, 0.4));
    assert_eq!(bomb.len(), 1);
    assert_eq!(bomb[0].len(), RING_PIECES as usize);
    let s = ring_shape(0.4, ring_scale(0.3)).unwrap();
    for p in &bomb[0] {
        let r = glam::Vec2::new(p.pos.x, p.pos.z + 300.0).length();
        assert!((r - s.radius).abs() < 0.05 * s.radius, "{r} {}", s.radius);
        assert!(p.pos.y > 0.0 && p.pos.y < 1.0, "lies on the sea");
        assert!(p.streak.y == 0.0 && p.sheet.y == 0.0);
        assert!(p.albedo.min_element() > 0.5 && p.opacity > 0.0);
    }
    // Pieces overlap round the ring: no gaps.
    let along: f32 = bomb[0].iter().map(|p| 2.0 * p.streak.length()).sum();
    assert!(along > std::f32::consts::TAU * s.radius);
    // A deck gun's splash throws none; the bomb's ring is gone after its life.
    assert!(rings(burst(0.088, 0.4)).is_empty());
    assert!(rings(burst(0.3, f64::from(RING_LIFE) + 0.1)).is_empty());
    // Fewer pieces at low density, never fewer than a dozen.
    let st = state_with(|s| s.bursts.push(burst(0.3, 0.4)));
    let low = derive(&st, 0.1, &view());
    assert!(
        low.groups
            .iter()
            .any(|g| g.len() == 12 && g.iter().all(|p| p.sheet != Vec3::ZERO))
    );
}
