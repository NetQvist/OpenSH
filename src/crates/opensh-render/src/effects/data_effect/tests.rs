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
            ..DataEmitter::default()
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
            sea: 0.0,
            root_chosen: false,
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
            ..DataEmitter::default()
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
        sea: 0.0,
        root_chosen: false,
    };
    emit(&DataEffects::default(), &e, at(Some(0.0)), &mut out);
    assert!(!out.is_empty() && out.iter().all(|p| p.pos.y <= 0.0));
    let clipped = out.len();
    out.clear();
    emit(&DataEffects::default(), &e, at(None), &mut out);
    assert!(out.len() > clipped);
}

/// `run` at `origin` with the registered `effects`, the sea at `sea` and the density
/// setting `density`.
fn run_at(
    effects: &DataEffects,
    effect: &DataEffect,
    origin: Vec3,
    sea: Option<f32>,
    density: f32,
) -> Vec<Particle> {
    let mut out = Vec::new();
    emit(
        effects,
        effect,
        DataEmit {
            origin,
            age: 1.5,
            scale: 1.0,
            rotation: Quat::IDENTITY,
            seed: 7,
            density,
            wind: Vec3::ZERO,
            ceiling: sea,
            sea: sea.unwrap_or(0.0),
            root_chosen: false,
        },
        &mut out,
    );
    out
}

/// [`splash`] with a choice on its root.
fn choosing(under: bool, height: f32, alternative: Option<DataEffectId>) -> DataEffect {
    let mut e = splash();
    e.emitters[0].choices = vec![NodeChoice {
        node: 0,
        offset: Vec3::ZERO,
        choice: EffectChoice {
            under,
            height,
            alternative,
        },
    }];
    e
}

#[test]
fn the_chooser_swaps_below_or_above_its_height() {
    let alt = Some(DataEffectId(3));
    let under = EffectChoice {
        under: true,
        height: 0.0,
        alternative: alt,
    };
    assert_eq!(under.choose(-0.1), Chosen::Replace(alt));
    assert_eq!(under.choose(0.0), Chosen::Keep);
    assert_eq!(under.choose(4.0), Chosen::Keep);
    let over = EffectChoice {
        under: false,
        height: 50.0,
        alternative: None,
    };
    assert_eq!(over.choose(50.5), Chosen::Replace(None));
    assert_eq!(over.choose(10.0), Chosen::Keep);
    assert_eq!(over.choose(f32::NAN), Chosen::Keep);
    assert_eq!(under.choose(f32::NAN), Chosen::Keep);
}

#[test]
fn an_effect_below_its_height_plays_its_alternative_or_nothing() {
    // The alternative: a slow, small effect told apart by its size.
    let mut small = splash();
    small.emitters[0].bitmaps[0].size = 0.25;
    let effects = DataEffects {
        effects: vec![small.clone()],
        ..DataEffects::default()
    };
    let e = choosing(true, 0.0, Some(DataEffectId(0)));
    // Above the sea: itself.
    let above = run_at(&effects, &e, Vec3::new(0.0, 3.0, 0.0), Some(0.0), 1.0);
    assert!(!above.is_empty() && above.iter().all(|p| p.size > 0.5));
    // Under it: the alternative at the same point (the sea measured from its level).
    let below = run_at(&effects, &e, Vec3::new(0.0, 3.0, 0.0), Some(5.0), 1.0);
    assert_eq!(
        below.len(),
        run_at(&effects, &small, Vec3::Y * 3.0, None, 1.0).len()
    );
    assert!(below.iter().all(|p| p.size < 0.5));
    // An empty link plays nothing.
    let none = choosing(true, 0.0, None);
    assert!(run_at(&effects, &none, Vec3::new(0.0, -1.0, 0.0), None, 1.0).is_empty());
    // Not under: swapped above its height.
    let over = choosing(false, 50.0, None);
    assert!(run_at(&effects, &over, Vec3::new(0.0, 60.0, 0.0), None, 1.0).is_empty());
    assert!(!run_at(&effects, &over, Vec3::new(0.0, 20.0, 0.0), None, 1.0).is_empty());
    // An alternative choosing itself again stops after a few swaps.
    let looping = DataEffects {
        effects: vec![choosing(true, 0.0, Some(DataEffectId(0)))],
        ..DataEffects::default()
    };
    let e = choosing(true, 0.0, Some(DataEffectId(0)));
    assert!(run_at(&looping, &e, Vec3::new(0.0, -1.0, 0.0), None, 1.0).is_empty());
}

#[test]
fn a_root_chosen_at_the_start_is_not_chosen_again() {
    let effects = DataEffects::default();
    let e = choosing(true, 0.0, None);
    // Under the sea it would play nothing; chosen where it started, it plays.
    let mut out = Vec::new();
    let at = DataEmit {
        origin: Vec3::new(0.0, -1.0, 0.0),
        age: 1.5,
        scale: 1.0,
        rotation: Quat::IDENTITY,
        seed: 7,
        density: 1.0,
        wind: Vec3::ZERO,
        ceiling: None,
        sea: 0.0,
        root_chosen: true,
    };
    emit(&effects, &e, at, &mut out);
    assert!(!out.is_empty());
    out.clear();
    emit(
        &effects,
        &e,
        DataEmit {
            root_chosen: false,
            ..at
        },
        &mut out,
    );
    assert!(out.is_empty());
}

#[test]
fn root_choices_follow_the_alternatives_from_the_start_height() {
    let choices = RootChoices::of(&[
        choosing(true, 0.0, Some(DataEffectId(1))),
        splash(),
        choosing(true, 0.0, None),
        choosing(true, 0.0, Some(DataEffectId(3))),
    ]);
    assert_eq!(choices.choose(DataEffectId(0), 2.0), Some(DataEffectId(0)));
    assert_eq!(choices.choose(DataEffectId(0), -2.0), Some(DataEffectId(1)));
    assert_eq!(choices.choose(DataEffectId(2), -2.0), None);
    // An alternative choosing itself again stops after a few swaps: nothing plays.
    assert_eq!(choices.choose(DataEffectId(3), -2.0), None);
    // An effect the table does not know plays as it is.
    assert_eq!(choices.choose(DataEffectId(9), -2.0), Some(DataEffectId(9)));
}

#[test]
fn a_node_choice_drops_that_node_s_generators_only() {
    // A root generator and a child 40 m up whose node hides above 50 m.
    let mut e = splash();
    let mut child = e.emitters[0].clone();
    child.offset = Vec3::Y * 40.0;
    child.bitmaps[0].size = 0.25;
    child.choices = vec![NodeChoice {
        node: 1,
        offset: Vec3::Y * 40.0,
        choice: EffectChoice {
            under: false,
            height: 50.0,
            alternative: None,
        },
    }];
    e.emitters.push(child);
    let effects = DataEffects::default();
    let low = run_at(&effects, &e, Vec3::ZERO, Some(0.0), 1.0);
    let high = run_at(&effects, &e, Vec3::Y * 20.0, Some(0.0), 1.0);
    assert!(low.iter().any(|p| p.size < 0.5), "the child plays low down");
    assert!(
        high.iter().all(|p| p.size > 0.5),
        "and not above its height"
    );
    assert_eq!(
        high.len(),
        run_at(&effects, &splash(), Vec3::ZERO, None, 1.0).len()
    );
}

#[test]
fn strength_blends_a_generator_from_its_own_values_to_the_targets() {
    let mut g = splash().emitters[0].clone();
    g.radius = 1.0;
    g.scaling = Some(StrengthScaling {
        life: 2.0,
        density: 0.5,
        velocity: 8.0,
        weight: 0.0,
        size: 4.0,
        spin: 1.2,
        radius: 5.0,
        cone: 0.5,
        move_to: Vec3::Y * 3.0,
        ..StrengthScaling::default()
    });
    let own = &g.bitmaps[0];
    // No source (or the source gone): as the data has it.
    assert_eq!(g.scaled(None), g);
    let base = g.scaled(Some(0.0));
    assert_eq!(base.bitmaps, g.bitmaps);
    assert_eq!(
        (base.radius, base.cone, base.offset),
        (1.0, 0.0, Vec3::ZERO)
    );
    // Full strength: the targets.
    let full = g.scaled(Some(1.0));
    let b = &full.bitmaps[0];
    assert_eq!(b.life, own.life * 2.0);
    assert_eq!(b.rate, own.rate * 0.5);
    assert_eq!(b.speed, own.speed * 8.0);
    assert_eq!(b.weight, 0.0);
    assert_eq!(b.size, own.size * 4.0);
    assert_eq!(
        (full.radius, full.cone, full.offset),
        (5.0, 0.5, Vec3::Y * 3.0)
    );
    // Half way: half way; past full strength: held there.
    let half = g.scaled(Some(0.5));
    assert_eq!(half.bitmaps[0].size, own.size * 2.5);
    assert_eq!(half.radius, 3.0);
    assert_eq!(g.scaled(Some(7.0)), full);
    // A child generator carries its parent's record (the loader hands it down): the same.
    let mut child = splash().emitters[0].clone();
    child.offset = Vec3::Y;
    child.scaling = g.scaling;
    assert_eq!(child.scaled(Some(1.0)).bitmaps[0].size, own.size * 4.0);
    assert_eq!(child.scaled(Some(0.0)).bitmaps, child.bitmaps);
    // Without a record of its own a source changes nothing.
    let plain = splash().emitters[0].clone();
    assert_eq!(plain.scaled(Some(1.0)), plain);
}

#[test]
fn the_scale_is_the_source_times_its_factor_less_the_offset_held_to_one() {
    assert_eq!(strength_scale(0.5, 1.0, 0.0), 0.5);
    assert_eq!(strength_scale(0.5, 2.0, 0.25), 0.75);
    assert_eq!(strength_scale(0.1, 1.0, 0.5), 0.0);
    assert_eq!(strength_scale(3.0, 1.0, 0.0), 1.0);
    assert_eq!(strength_scale(f32::NAN, 1.0, 0.0), 0.0);
    // A factor of 0 (the data's other `Scale`): never grows.
    assert_eq!(strength_scale(1.0, 0.0, 0.0), 0.0);
    // A bad record is dropped with the effect's sanitizing.
    let mut e = splash();
    e.emitters[0].scaling = Some(StrengthScaling {
        size: f32::NAN,
        ..StrengthScaling::default()
    });
    assert_eq!(e.sanitized().emitters[0].scaling, None);
}

#[test]
fn the_density_setting_thins_only_the_flagged_generators() {
    let effects = DataEffects::default();
    let flagged = splash();
    let mut whole = splash();
    whole.emitters[0].bitmaps[0].full_density = true;
    let all = run_at(&effects, &flagged, Vec3::ZERO, None, 1.0).len();
    let thinned = run_at(&effects, &flagged, Vec3::ZERO, None, 0.25).len();
    assert!(thinned < all / 2, "{thinned} of {all}");
    assert_eq!(run_at(&effects, &whole, Vec3::ZERO, None, 0.25).len(), all);
    assert_eq!(whole.emitters[0].bitmaps[0].density(0.25), 1.0);
    assert_eq!(flagged.emitters[0].bitmaps[0].density(0.25), 0.25);
}

#[test]
fn a_fire_s_unflagged_generators_keep_their_density() {
    let fire = |effect: &DataEffect, density: f32| {
        let mut out = Vec::new();
        emit_fire(
            &DataEffects::default(),
            effect,
            FireEmit {
                origin: Vec3::new(0.0, 10.0, 0.0),
                velocity: Vec3::ZERO,
                spread: 8.0,
                intensity: 1.0,
                time: 300.0,
                max_age: f32::INFINITY,
                seed: 3,
                density,
                wind: Vec3::ZERO,
                out_for: 0.0,
                smoke_share: 1.0,
            },
            &mut out,
        );
        out.len()
    };
    let flagged = big_fire();
    let mut whole = big_fire();
    for b in &mut whole.emitters[0].bitmaps {
        b.full_density = true;
    }
    let all = fire(&flagged, 1.0);
    assert!(fire(&flagged, 0.2) < all / 2);
    assert_eq!(fire(&whole, 0.2), all);
}

/// A ship fire's smoke leans the way the wind blows, whichever way that is, and stands up
/// in a calm: its mean is carried along the wind, little across it.
#[test]
fn a_ship_fire_drifts_with_the_wind_whichever_way_it_blows() {
    let effect = big_fire();
    let lean = |wind: Vec3| -> Vec3 {
        let mut out = Vec::new();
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
                wind,
                out_for: 0.0,
                smoke_share: 1.0,
            },
            &mut out,
        );
        let smoke: Vec<&Particle> = out.iter().filter(|p| p.albedo != Vec3::ZERO).collect();
        assert!(!smoke.is_empty());
        let mean = smoke.iter().map(|p| p.pos).sum::<Vec3>() / smoke.len() as f32;
        Vec3::new(mean.x, 0.0, mean.z)
    };
    let calm = lean(Vec3::ZERO);
    for wind in [
        Vec3::new(4.0, 0.0, 0.0),
        Vec3::new(-4.0, 0.0, 0.0),
        Vec3::new(0.0, 0.0, 4.0),
        Vec3::new(0.0, 0.0, -4.0),
        Vec3::new(2.8, 0.0, -2.8),
    ] {
        let d = lean(wind) - calm;
        let along = d.dot(wind.normalize());
        let across = (d - wind.normalize() * along).length();
        assert!(along > 5.0, "wind {wind}: carried {along} m along it");
        assert!(across < 0.5 * along, "wind {wind}: {across} m across it");
    }
}
