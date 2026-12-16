use super::*;

fn launch_at(age: f32) -> LaunchVisual {
    LaunchVisual {
        mouth: Vec3::new(0.5, -2.0, -30.0),
        direction: launch_direction(Vec3::NEG_Z),
        age,
        velocity: Vec3::ZERO,
        speed: 15.4,
        length: 7.0,
        surface: Some(0.0),
        seed: 7,
        eject: None,
    }
}

fn group(age: f32) -> Vec<Particle> {
    let mut out = Vec::new();
    launch(&launch_at(age), 1.0, &mut out);
    out
}

/// A trail generator like the stock data's (one bitmap, life 2 s, rising) and a straight
/// path along −z at 15 m/s, every 0.1 s.
fn trail_at(now: f64) -> (DataEffects, LaunchState) {
    let bitmap = DataBitmap {
        max: 160,
        life: 2.0,
        rate: 50.0,
        size: 0.4,
        direction: Vec3::Y,
        speed: 0.2,
        weight: -0.1,
        opacity: 0.5,
        ..DataBitmap::default()
    };
    let effect = data_effect::DataEffect {
        emitters: vec![data_effect::DataEmitter {
            life: 0.0,
            bitmaps: vec![bitmap],
            ..data_effect::DataEmitter::default()
        }],
        under_water: true,
    };
    let data = DataEffects {
        effects: vec![effect],
        ..DataEffects::default()
    };
    let track: Vec<TrackPoint> = (0..60)
        .map(|k| TrackPoint {
            ago: k as f32 * 0.1,
            position: Vec3::new(0.0, -10.0, -15.0 * (10.0 - k as f32 * 0.1)),
        })
        .collect();
    let trails = [TrailVisual {
        effect: DataEffectId(0),
        now,
        start: 10.0,
        first: 0,
        count: track.len() as u32,
        surface: Some(0.0),
        seed: 3,
    }];
    let mut state = LaunchState::default();
    state.refill(Some(&LaunchFrame {
        launches: &[],
        trails: &trails,
        track: &track,
    }));
    (data, state)
}

#[test]
fn a_trail_lies_behind_the_screws_rises_and_stays_put() {
    let run = |now: f64| {
        let (data, state) = trail_at(now);
        particles(&state, &data, 1.0).concat()
    };
    // Nothing before the screws leave the tube.
    assert!(run(9.9).is_empty());
    let g = run(14.0);
    // The cap: at most 160 alive (× the split), about rate × life.
    let n = g.len() as u32;
    assert!(n > 200 && n <= 160 * TRAIL_SPLIT, "{n}");
    // Behind the screws (they are at z = −150 now), within the life's run, rising.
    assert!(
        g.iter()
            .all(|p| p.pos.z > -151.0 && p.pos.z < -150.0 + 15.0 * 2.1)
    );
    assert!(g.iter().all(|p| p.pos.y > -10.5 && p.pos.y < 0.0));
    let old: Vec<_> = g.iter().filter(|p| p.pos.z > -130.0).collect();
    assert!(old.iter().map(|p| p.pos.y).sum::<f32>() / old.len() as f32 > -9.9);
    // The same moment gives the same bubbles; half the density about half of them.
    let again = run(14.0);
    assert!(
        g.iter()
            .zip(&again)
            .all(|(a, b)| a.pos == b.pos && a.opacity == b.opacity)
    );
    let (data, state) = trail_at(14.0);
    let half = particles(&state, &data, 0.5).concat().len() as f32 / g.len() as f32;
    assert!((0.4..0.6).contains(&half), "{half}");
}

#[test]
fn the_torpedo_waits_then_gathers_way() {
    assert_eq!(travel(0.0, 15.0), 0.0);
    assert_eq!(travel(EJECT_DELAY, 15.0), 0.0);
    let out = travel(EJECT_DELAY + EJECT_ACCEL, 15.0);
    assert!((out - 0.5 * 15.0 * EJECT_ACCEL).abs() < 1e-4);
    // Then the running speed, continuously.
    let later = travel(EJECT_DELAY + EJECT_ACCEL + 1.0, 15.0);
    assert!((later - out - 15.0).abs() < 1e-3);
    // Observed: the whole torpedo (7 m) out by about 1.25 s.
    let at = travel(1.25, 15.4);
    assert!((5.0..12.0).contains(&at), "{at}");
    // Slanted upward, still forward.
    let d = launch_direction(Vec3::NEG_Z);
    assert!(d.y > 0.05 && d.z < -0.99, "{d}");
}

#[test]
fn a_patch_grows_into_a_burst_and_a_stream_follows() {
    let spread = |g: &[Particle]| {
        let m = launch_at(0.0).mouth;
        g.iter().map(|p| p.pos.distance(m)).fold(0.0, f32::max)
    };
    let g0 = group(0.02);
    assert!(
        !g0.is_empty() && g0.len() < 10,
        "a small patch: {}",
        g0.len()
    );
    let (g1, g2) = (group(0.25), group(0.5));
    assert!(g1.len() > g0.len() && g2.len() > g1.len());
    assert!(spread(&g2) > spread(&g1), "the burst spreads");
    // By 2 s a stream reaches well ahead of the mouth, rising.
    let g = group(2.0);
    let ahead = g
        .iter()
        .map(|p| launch_at(0.0).mouth.z - p.pos.z)
        .fold(0.0, f32::max);
    assert!(ahead > 8.0, "{ahead}");
    // Nothing above the sea; everything gone at the end.
    assert!(g.iter().all(|p| p.pos.y <= 0.0));
    assert!(group(LAUNCH_LIFE).iter().all(|p| p.opacity < 1e-3));
    // Deterministic.
    let (a, b) = (group(1.3), group(1.3));
    assert_eq!(a.len(), b.len());
    assert!(a.iter().zip(&b).all(|(x, y)| x.pos == y.pos));
}
