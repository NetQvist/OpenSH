use super::*;

fn splash() -> DataEffect {
    DataEffect {
        emitters: vec![DataEmitter {
            offset: Vec3::ZERO,
            life: 1.0,
            radius: 0.0,
            cone: 0.0,
            bitmaps: vec![DataBitmap {
                max: 50,
                life: 2.0,
                rate: 20.0,
                size: 1.0,
                direction: Vec3::Y,
                speed: 10.0,
                weight: 1.0,
                opacity: 1.0,
                ..DataBitmap::default()
            }],
        }],
        under_water: false,
    }
    .sanitized()
}

fn run(effect: &DataEffect, age: f32) -> Vec<Particle> {
    let mut out = Vec::new();
    emit(
        &DataEffects::default(),
        effect,
        DataEmit {
            origin: Vec3::ZERO,
            age,
            scale: 1.0,
            rotation: Quat::IDENTITY,
            seed: 7,
            density: 1.0,
            wind: Vec3::ZERO,
            ceiling: None,
        },
        &mut out,
    );
    out
}

#[test]
fn a_generator_emits_its_rate_over_its_life_and_they_fly_and_fall() {
    let e = splash();
    assert_eq!(e.duration(), 3.0);
    // 20 a second for 1 s; at 0.5 s about half are out.
    let half = run(&e, 0.5);
    assert!((9..=11).contains(&half.len()), "{}", half.len());
    // Thrown up at 10 m/s against gravity: the oldest near 10·0.5 − 4.9·0.25 m.
    let top = half.iter().map(|p| p.pos.y).fold(0.0, f32::max);
    assert!((3.0..4.0).contains(&top), "{top}");
    assert_eq!(run(&e, 1.5).len(), 20);
    assert!(run(&e, 3.1).is_empty());
    // The same age gives the same particles.
    let a = run(&e, 1.2);
    let b = run(&e, 1.2);
    assert!(
        a.iter()
            .zip(&b)
            .all(|(p, q)| p.pos == q.pos && p.size == q.size)
    );
}

/// A big ship fire like the stock data's `#Fire_big`: three flame bitmaps and three
/// smoke bitmaps (sizes, lives and rates as read, ×10 m and the effect's scales).
fn big_fire() -> DataEffect {
    let flame = |size: f32, life: f32| DataBitmap {
        max: 600,
        life,
        rate: 65.0,
        size,
        direction: Vec3::Y,
        speed: 2.0,
        opacity: 0.5,
        additive: true,
        colours: vec![(0.0, Vec3::new(1.0, 0.7, 0.2)), (1.0, Vec3::ZERO)],
        ..DataBitmap::default()
    };
    let smoke = |size: f32, rate: f32| DataBitmap {
        max: 600,
        life: 12.0,
        life_variation: 1.0,
        rate,
        size,
        size_curve: vec![[0.0, 7.0], [0.5, 10.0], [1.0, 30.0]],
        direction: Vec3::Y,
        speed: 2.5,
        opacity: 0.4,
        wind: 1.0,
        colours: vec![(0.0, Vec3::splat(0.05))],
        ..DataBitmap::default()
    };
    DataEffect {
        emitters: vec![DataEmitter {
            offset: Vec3::ZERO,
            life: 10.0,
            radius: 0.0,
            cone: 0.3,
            bitmaps: vec![
                flame(0.7, 0.5),
                flame(10.0, 0.35),
                flame(0.7, 0.5),
                smoke(1.4, 6.0),
                smoke(2.0, 8.0),
                smoke(3.0, 6.0),
            ],
        }],
        under_water: false,
    }
    .sanitized()
}

#[test]
fn a_ship_fire_burns_flames_at_its_foot_and_smoke_above() {
    let effect = big_fire();
    let fire = |seed: u32, max_age: f32, out: &mut Vec<Particle>| {
        emit_fire(
            &DataEffects::default(),
            &effect,
            FireEmit {
                origin: Vec3::new(0.0, 10.0, 0.0),
                velocity: Vec3::ZERO,
                spread: 8.0,
                intensity: 1.0,
                time: 300.0,
                max_age,
                seed,
                density: 1.0,
                wind: Vec3::new(4.0, 0.0, 0.0),
                out_for: 0.0,
                smoke_share: 1.0,
            },
            out,
        )
    };
    let mut out = Vec::new();
    fire(1, f32::INFINITY, &mut out);
    let (flames, smoke): (Vec<&Particle>, Vec<&Particle>) =
        out.iter().partition(|p| p.albedo == Vec3::ZERO);
    assert!(!flames.is_empty() && !smoke.is_empty());
    // Flames low, near the deck; smoke rising and leaning downwind.
    assert!(flames.iter().all(|p| p.pos.y < 20.0));
    assert!(flames.iter().all(|p| p.streak.y > 0.0));
    let mut young = Vec::new();
    fire(1, 0.5, &mut young);
    assert!(!young.is_empty() && young.len() < out.len());
    assert!(young.iter().all(|p| p.pos.y < 25.0));
    let top = smoke.iter().map(|p| p.pos.y).fold(0.0, f32::max);
    assert!(top > 40.0, "{top}");
    let lean = smoke.iter().map(|p| p.pos.x).sum::<f32>() / smoke.len() as f32;
    assert!(lean > 5.0, "{lean}");
    // Gone out a minute ago: no flames, the smoke left thinning.
    let mut later = Vec::new();
    emit_fire(
        &DataEffects::default(),
        &effect,
        FireEmit {
            origin: Vec3::new(0.0, 10.0, 0.0),
            velocity: Vec3::ZERO,
            spread: 8.0,
            intensity: 1.0,
            time: 300.0,
            max_age: f32::INFINITY,
            seed: 1,
            density: 1.0,
            wind: Vec3::ZERO,
            out_for: 60.0,
            smoke_share: 1.0,
        },
        &mut later,
    );
    assert!(later.iter().all(|p| p.albedo != Vec3::ZERO));
    // Cost: three fires on each of three ships (printed with `--nocapture`).
    let start = std::time::Instant::now();
    let mut all = Vec::new();
    for seed in 0..9 {
        fire(seed, f32::INFINITY, &mut all);
    }
    println!(
        "one fire {} particles; nine fires {} in {:?}",
        out.len(),
        all.len(),
        start.elapsed()
    );
    assert!(all.len() < 16_384 / 2);
}

#[test]
fn curves_shape_rate_size_and_opacity() {
    let mut e = splash();
    let b = &mut e.emitters[0].bitmaps[0];
    // Only in the first fifth of the generator's life.
    b.rate_curve = vec![[0.0, 1.0], [0.2, 1.0], [0.2001, 0.0], [1.0, 0.0]];
    b.size_curve = vec![[0.0, 1.0], [1.0, 3.0]];
    b.opacity_curve = vec![[0.0, 1.0], [1.0, 0.0]];
    b.additive = true;
    let ps = run(&e, 1.9);
    assert!((3..=5).contains(&ps.len()), "{}", ps.len());
    for p in &ps {
        assert!(p.size > 2.5, "{}", p.size);
        assert_eq!(p.occlusion, 0.0);
        assert!(p.emissive.x > 0.0 && p.emissive.x < 0.2 * ADDITIVE_RADIANCE);
    }
    assert_eq!(curve_at(&[[0.0, 2.0], [1.0, 4.0]], 0.25), 2.5);
    assert_eq!(curve_at(&[], 0.25), 1.0);
}

#[test]
fn a_one_off_sprite_lies_flat_and_bad_bitmaps_go() {
    let e = DataEffect {
        emitters: vec![DataEmitter {
            life: 10.0,
            bitmaps: vec![
                DataBitmap {
                    flat: true,
                    max: 1,
                    life: 15.0,
                    rate: 0.01,
                    size: 14.0,
                    opacity: 0.5,
                    ..DataBitmap::default()
                },
                DataBitmap {
                    life: f32::NAN,
                    rate: 1.0,
                    size: 1.0,
                    ..DataBitmap::default()
                },
            ],
            ..DataEmitter::default()
        }],
        under_water: false,
    }
    .sanitized();
    assert_eq!(e.emitters[0].bitmaps.len(), 1);
    let ps = run(&e, 3.0);
    assert_eq!(ps.len(), 1);
    assert!(ps[0].sheet.length() > 6.0 && ps[0].streak.length() > 6.0);
    // It lies just above the sea and fades into it within a metre, not its breadth.
    assert!(ps[0].pos.y > 0.0 && ps[0].size <= 1.0);
}

#[test]
fn an_under_water_effect_stays_below_the_sea() {
    let mut e = splash();
    e.under_water = true;
    let mut out = Vec::new();
    let at = |ceiling| DataEmit {
        origin: Vec3::new(0.0, -2.0, 0.0),
        age: 1.0,
        scale: 1.0,
        rotation: Quat::IDENTITY,
        seed: 7,
        density: 1.0,
        wind: Vec3::ZERO,
        ceiling,
    };
    emit(&DataEffects::default(), &e, at(Some(0.0)), &mut out);
    assert!(!out.is_empty() && out.iter().all(|p| p.pos.y <= 0.0));
    let clipped = out.len();
    out.clear();
    emit(&DataEffects::default(), &e, at(None), &mut out);
    assert!(out.len() > clipped);
}
