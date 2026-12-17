use super::*;
use glam::DVec3;
use opensh_sim::{Side, Tick, UnitId, UnitKind};

fn snap(tick: u64, x: f64, heading: f64) -> Snapshot {
    Snapshot {
        index: Default::default(),
        removed_oil: Vec::new(),
        tick: Tick(tick),
        units: vec![UnitView {
            id: UnitId(0),
            kind: UnitKind::Ship,
            side: Side::Allies,
            name: "a".into(),
            class: "c".into(),
            model: "".into(),
            position: DVec3::new(x, 0.0, 0.0),
            heading,
            pitch: 0.0,
            roll: 0.0,
            speed: 0.0,
            alive: true,
            integrity: 1.0,
            ..UnitView::default()
        }],
        player: None,
        contacts: Vec::new(),
        depth_charges: Vec::new(),
        weather: None,
        sea_scale: Default::default(),
        hazards: Default::default(),
        land: Vec::new(),
        clock_shift_s: 0,
    }
}

#[test]
fn angles_take_the_short_way() {
    let tau = std::f64::consts::TAU;
    let mid = lerp_angle(350f64.to_radians(), 10f64.to_radians(), 0.5);
    assert!((mid.rem_euclid(tau) - 0.0).abs() < 1e-9 || (mid.rem_euclid(tau) - tau).abs() < 1e-9);
}

#[test]
fn interpolates_and_adds_new_units() {
    let a = snap(0, 0.0, 0.0);
    let mut b = snap(1, 10.0, 1.0);
    let mut extra = b.units[0].clone();
    extra.id = UnitId(1);
    extra.position.x = 99.0;
    b.units.push(extra);
    let p = interpolate(&a, &b, 0.25);
    assert_eq!(p.len(), 2);
    assert!((p[0].position.x - 2.5).abs() < 1e-12);
    assert!((p[0].heading - 0.25).abs() < 1e-12);
    assert_eq!(p[1].position.x, 99.0);
}

/// A small deterministic generator (0..1).
struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Frames of a fake-clock run: the simulation publishes every 50 ms / `compression`
/// (at least 4 ms) with arrival delays of 2–32 ms and 5 % of them 80 ms later still
/// (a loaded machine), frames at `fps` ± 15 % with 3 % hitches of 30 ms. A unit moves
/// at 10 m per simulated second. Per frame after the first 3 s: (wall dt, shown time
/// step, shown time, shown x).
fn fake_run(fps: f64, compression: u32) -> Vec<(f64, f64, f64, f64)> {
    let mut rng = Rng(42);
    let t0 = Instant::now();
    let at = |s: f64| t0 + std::time::Duration::from_secs_f64(s);
    let rate = f64::from(compression);
    let batch = (0.05 / rate).max(0.004);
    let mut arrivals = Vec::new();
    let mut w = 0.0;
    while w < 20.0 {
        w += batch;
        let delay = 0.002 + 0.03 * rng.f() + if rng.f() < 0.05 { 0.08 } else { 0.0 };
        let tick = (w * rate * 20.0).floor() as u64;
        arrivals.push((w + delay, tick));
    }
    // Delivered in order (one channel).
    for i in 1..arrivals.len() {
        arrivals[i].0 = arrivals[i].0.max(arrivals[i - 1].0);
    }
    let mut interp = Interpolator::default();
    let (mut next, mut wall) = (0, 1.0);
    let mut last: Option<(f64, f64)> = None;
    let mut out = Vec::new();
    while wall < 19.0 {
        let mut dt = (0.85 + 0.3 * rng.f()) / fps;
        if rng.f() < 0.03 {
            dt += 0.03;
        }
        wall += dt;
        while next < arrivals.len() && arrivals[next].0 <= wall {
            let k = arrivals[next].1;
            interp.push(
                Arc::new(snap(k, Tick(k).seconds() * 10.0, 0.0)),
                at(wall),
                rate,
            );
            next += 1;
        }
        let t = interp.advance(at(wall));
        let x = interp.poses()[0].position.x;
        if let Some((lw, lt)) = last
            && wall > 3.0
        {
            out.push((wall - lw, t - lt, t, x));
        }
        last = Some((wall, t));
    }
    out
}

#[test]
fn display_clock_is_smooth_under_jitter() {
    for fps in [60.0, 144.0] {
        for compression in [1, 8, 64] {
            let frames = fake_run(fps, compression);
            let rate = f64::from(compression);
            let ratios: Vec<f64> = frames.iter().map(|f| f.1 / (rate * f.0)).collect();
            let n = ratios.len() as f64;
            let mean = ratios.iter().sum::<f64>() / n;
            let sd = (ratios.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / n).sqrt();
            let stalls = ratios.iter().filter(|&&r| r < 0.5).count();
            // Never backwards; each frame's step within a few per cent of the frame's
            // wall time × rate (snapshots later than the delay hold the clock in a few
            // frames; the old interpolation gave sd 0.65–2.0 here).
            assert!(frames.iter().all(|f| f.1 >= 0.0), "{fps} Hz ×{compression}");
            assert!(
                (mean - 1.0).abs() < 0.03,
                "{fps} Hz ×{compression}: mean {mean}"
            );
            assert!(sd < 0.05, "{fps} Hz ×{compression}: sd {sd}");
            assert!(
                stalls as f64 / n < 0.01,
                "{fps} Hz ×{compression}: {stalls} stalls"
            );
            // The poses follow the clock (linear motion: exact).
            for f in &frames {
                assert!((f.3 - f.2 * 10.0).abs() < 1e-6 * rate.max(1.0) * 100.0);
            }
        }
    }
}

#[test]
fn clock_holds_when_paused_and_restarts_on_a_new_state() {
    let t0 = Instant::now();
    let at = |s: f64| t0 + std::time::Duration::from_secs_f64(s);
    let mut i = Interpolator::default();
    for k in 0..100u64 {
        i.push(Arc::new(snap(100 + k, 0.0, 0.0)), at(k as f64 * 0.05), 1.0);
        i.advance(at(k as f64 * 0.05 + 0.01));
    }
    // One interval (and a margin) behind the newest.
    let behind = Tick(199).seconds() - i.time();
    assert!((0.04..0.06).contains(&behind), "{behind}");
    // Paused: the clock stays.
    i.push(Arc::new(snap(199, 0.0, 0.0)), at(5.0), 0.0);
    assert_eq!(i.advance(at(5.5)), i.advance(at(7.0)));
    // An earlier tick (a loaded state): the clock starts again there.
    i.push(Arc::new(snap(5, 0.0, 0.0)), at(7.1), 1.0);
    assert!(i.advance(at(7.12)) <= Tick(5).seconds());
}
