use super::*;
use crate::effects::BowSpray;

fn bitmap(direction: Vec3) -> DataBitmap {
    DataBitmap {
        life: 2.0,
        rate: 500.0,
        size: 1.5,
        direction,
        speed: 9.0,
        speed_curve: vec![[0.0, 1.2], [0.25, 0.5], [0.75, 0.0], [1.0, 0.0]],
        opacity: 1.0,
        opacity_curve: vec![[0.0, 0.1], [0.15, 1.0], [0.75, 0.2], [1.0, 0.0]],
        ..DataBitmap::default()
    }
}

fn spray() -> HullSprays {
    let bow = HullEmitter {
        part: HullPart::Bow,
        position: Vec3::new(0.0, 0.0, -30.0),
        radius: 0.2,
        life: 10.0,
        speeds: Some([2.0, 5.0]),
        low: SprayScales {
            opacity: 0.2,
            ..SprayScales::default()
        },
        heights: Some([-2.5, 10.0]),
        bitmaps: vec![
            bitmap(Vec3::new(0.3, 0.0, 0.0)),
            bitmap(Vec3::new(-0.3, 0.0, 0.0)),
        ],
        ..HullEmitter::default()
    };
    let exhaust = HullEmitter {
        part: HullPart::Exhaust,
        position: Vec3::new(2.0, 1.5, 25.0),
        life: 20.0,
        speeds: Some([0.0, 10.0]),
        bitmaps: vec![DataBitmap {
            life: 6.0,
            rate: 75.0,
            size: 0.4,
            size_curve: vec![[0.0, 7.0], [1.0, 17.0]],
            direction: Vec3::new(0.15, 1.0, 0.8),
            speed: 2.75,
            opacity: 0.05,
            ..DataBitmap::default()
        }],
        ..HullEmitter::default()
    };
    HullSprays {
        sprays: vec![
            HullSpray {
                emitters: vec![bow, exhaust],
            }
            .sanitized(),
        ],
        layers: Vec::new(),
    }
}

fn hull(speed: f32, exhaust: f32, kind: WakeKind) -> OwnedWake {
    OwnedWake {
        position: Vec3::ZERO,
        heading: 0.0,
        speed,
        beam: 6.0,
        length: 67.0,
        kind,
        hull_strip: None,
        bow_spray: Some(BowSpray {
            forward: 30.0,
            life: 2.0,
            rate: 1000.0,
            speeds: None,
            low: [1.0; 3],
            spray: Some(HullSprayId(0)),
            model_ahead: 0.0,
            exhaust,
            attitude: None,
        }),
        run: 0.0,
        trail: Vec::new(),
    }
}

fn run(wakes: &[OwnedWake], time: f64, camera: Vec3) -> (Vec<Vec<Particle>>, SprayCount) {
    let mut out = ParticleGroups::default();
    let flat = |_: f32, _: f32| 0.0;
    let frame = SprayFrame {
        time,
        density: 1.0,
        tint: Vec3::ONE,
        wind: Vec3::ZERO,
        camera,
        per_px: 0.001,
        sea: true,
        surface: &flat,
    };
    let c = sprays(wakes, &spray(), frame, &mut out, &mut Vec::new());
    (out.as_slice().to_vec(), c)
}

#[test]
fn the_bow_throws_spray_in_a_calm_sea_within_its_speed_window() {
    let cam = Vec3::new(40.0, 5.0, -30.0);
    // Below the window: nothing from the bow; the exhaust only with diesels running.
    let (g, c) = run(&[hull(1.0, 0.0, WakeKind::Hull)], 50.0, cam);
    assert_eq!(c.particles, 0, "{g:?}");
    let (_, c) = run(&[hull(1.0, 1.0, WakeKind::Hull)], 50.0, cam);
    assert!(c.particles > 0);
    // At flank, a flat sea: a continuous plume at the stem, left behind as the hull runs.
    let (g, c) = run(&[hull(8.7, 0.0, WakeKind::Hull)], 50.0, cam);
    assert!(c.particles > 150, "{}", c.particles);
    let bow: Vec<&Particle> = g.iter().flatten().collect();
    let z_max = bow.iter().map(|p| p.pos.z).fold(f32::MIN, f32::max);
    let z_min = bow.iter().map(|p| p.pos.z).fold(f32::MAX, f32::min);
    assert!(z_min > -31.5 && z_max > -20.0, "{z_min} {z_max}");
    // Thrown to both sides, a few metres out, lying on or above the sea.
    assert!(bow.iter().any(|p| p.pos.x > 1.0) && bow.iter().any(|p| p.pos.x < -1.0));
    assert!(bow.iter().all(|p| p.pos.x.abs() < 8.0 && p.pos.y >= 0.0));
    // The sheet has a thin airborne edge as well as a low trailing wash.
    assert!(bow.iter().any(|p| p.pos.y > 0.35));
    assert!(bow.iter().any(|p| p.pos.y < 0.05));
    // The same input, the same particles.
    let (h, _) = run(&[hull(8.7, 0.0, WakeKind::Hull)], 50.0, cam);
    assert_eq!(
        g.iter().flatten().map(|p| p.pos).collect::<Vec<_>>(),
        h.iter().flatten().map(|p| p.pos).collect::<Vec<_>>()
    );
    // A dived boat throws nothing.
    let (_, c) = run(
        &[hull(8.7, 1.0, WakeKind::Submerged { depth: 10.0 })],
        50.0,
        cam,
    );
    assert_eq!(c.particles, 0);
}

#[test]
fn a_beam_wind_leans_the_white_water_only_a_little() {
    let mut out = ParticleGroups::default();
    let flat = |_: f32, _: f32| 0.0;
    let frame = SprayFrame {
        time: 50.0,
        density: 1.0,
        tint: Vec3::ONE,
        wind: Vec3::new(10.0, 0.0, 0.0),
        camera: Vec3::new(40.0, 5.0, -30.0),
        per_px: 0.001,
        sea: true,
        surface: &flat,
    };
    let wakes = [hull(8.7, 0.0, WakeKind::Hull)];
    sprays(&wakes, &spray(), frame, &mut out, &mut Vec::new());
    let xs: Vec<f32> = out.as_slice()[0].iter().map(|p| p.pos.x).collect();
    let (lo, hi) = xs
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
    // Both sides alike, within a metre.
    assert!(lo < -1.0 && hi > 1.0, "{lo} {hi}");
    assert!((hi + lo).abs() < 1.0, "{lo} {hi}");
}

#[test]
fn far_hulls_keep_a_few_larger_sprites() {
    let near = run(
        &[hull(8.7, 0.0, WakeKind::Hull)],
        50.0,
        Vec3::new(40.0, 5.0, -30.0),
    )
    .0;
    let far = run(
        &[hull(8.7, 0.0, WakeKind::Hull)],
        50.0,
        Vec3::new(3000.0, 400.0, -30.0),
    )
    .0;
    let count = |g: &[Vec<Particle>]| g.iter().map(Vec::len).sum::<usize>();
    let mean_size = |g: &[Vec<Particle>]| {
        g.iter().flatten().map(|p| p.size).sum::<f32>() / count(g).max(1) as f32
    };
    assert!(
        count(&far) >= 1 && count(&far) < count(&near) / 10,
        "{} {}",
        count(&far),
        count(&near)
    );
    assert!(mean_size(&far) > 3.0 * mean_size(&near));
    assert!(far.iter().flatten().any(|p| p.opacity > 0.25));
}

#[test]
fn the_lattice_thins_without_popping() {
    // Moving the camera a little changes the sprites a little: the survivors of a
    // coarser octave are the same particles.
    let a = run(
        &[hull(8.7, 0.0, WakeKind::Hull)],
        50.0,
        Vec3::new(200.0, 20.0, 0.0),
    )
    .0;
    let b = run(
        &[hull(8.7, 0.0, WakeKind::Hull)],
        50.0,
        Vec3::new(203.0, 20.0, 0.0),
    )
    .0;
    let cover = |g: &[Vec<Particle>]| {
        g.iter()
            .flatten()
            .map(|p| p.opacity * p.size * p.size)
            .sum::<f32>()
    };
    let (ca, cb) = (cover(&a), cover(&b));
    assert!((ca - cb).abs() < 0.1 * ca, "{ca} {cb}");
}

#[test]
fn a_convoy_costs_a_few_sprites_a_ship() {
    // The hull layers follow the fixed and data layers (the shader's `HULL_LAYER`).
    assert_eq!(crate::effects::sprites::HULL_LAYER, 49);
    // And the surface mark after them (the shader's `MARK_LAYER`).
    assert_eq!(crate::effects::sprites::MARK_LAYER, 73);
    // Forty ships 1–8 km off, slow, and the boat close by at flank.
    let mut wakes: Vec<OwnedWake> = (0..40)
        .map(|i| {
            let mut w = hull(3.5, 0.0, WakeKind::Hull);
            w.position = Vec3::new(1000.0 + 180.0 * i as f32, 0.0, -2000.0);
            w
        })
        .collect();
    let cam = Vec3::new(40.0, 5.0, -30.0);
    let (_, alone) = run(&[hull(8.7, 1.0, WakeKind::Hull)], 50.0, cam);
    wakes.push(hull(8.7, 1.0, WakeKind::Hull));
    let start = std::time::Instant::now();
    let (g, c) = run(&wakes, 50.0, cam);
    let spent = start.elapsed();
    let convoy = c.particles - alone.particles;
    println!(
        "boat {} particles, convoy of 40 {convoy}, {spent:?}",
        alone.particles
    );
    assert_eq!(c.hulls, 41);
    assert!((40..40 * 40).contains(&convoy), "{convoy}");
    // Every far ship keeps a visible bright spot at its stem.
    assert!(g.iter().flatten().filter(|p| p.pos.x > 900.0).count() >= 40);
}

/// The bow's spray grows over its speed window: just above the window's low end it is
/// thrown but faint, at the top full.
#[test]
fn the_bow_spray_is_faint_at_the_low_end_of_its_window_and_full_at_the_top() {
    let cam = Vec3::new(40.0, 5.0, -30.0);
    let mean_opacity = |speed: f32| {
        let (g, c) = run(&[hull(speed, 0.0, WakeKind::Hull)], 50.0, cam);
        assert!(c.particles > 0, "{speed} m/s: no spray");
        let all: Vec<&Particle> = g.iter().flatten().collect();
        all.iter().map(|p| p.opacity).sum::<f32>() / all.len() as f32
    };
    // The window is 2..5 m/s; the low end's opacity scale 0.2.
    let low = mean_opacity(2.2);
    let mid = mean_opacity(3.5);
    let top = mean_opacity(5.0);
    assert!(low < mid && mid < top, "{low} {mid} {top}");
    assert!(low < 0.5 * top, "{low} {top}");
    // Past the window's top it stays full.
    assert!((mean_opacity(8.0) - top).abs() <= 0.05 * top);
}
