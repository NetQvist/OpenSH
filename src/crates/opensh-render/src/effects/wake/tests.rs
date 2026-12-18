use super::*;
use crate::effects::TrailPoint;

#[test]
fn foam_keeps_its_coordinate_along_the_track() {
    // A parcel of water a hull passes keeps its coordinate: the hull's band reads the
    // bow's run less the distance behind the bow, the trail the stern's less the distance
    // along the curve, whatever the heading and the speed.
    let (length, behind_bow) = (60.0f32, 85.0f32);
    let at = |run: f64, moved: f32| run_coordinate(run) + 0.5 * length - (behind_bow + moved);
    assert!((at(1000.0, 0.0) - at(1012.5, 12.5)).abs() < 1e-3);
    // The wrap is whole periods of the hull's breakup.
    let d = f64::from(run_coordinate(RUN_WRAP + 3.0)) - 3.0;
    assert!(d.abs() < 1e-3);
    assert_eq!(RUN_WRAP % FLOW_PERIOD[0], 0.0);
    // Whole cells of every octave in a period (ocean.wgsl `wake_flow_streaks`, the large
    // patches and the wash's surges: 7, 2.5, 26, 13 m along; 1.6, 0.6, 7, 6 m across).
    for (period, cells) in [
        (FLOW_PERIOD[0], [7.0, 2.5, 26.0, 13.0]),
        (FLOW_PERIOD[1], [1.6, 0.6, 7.0, 6.0]),
    ] {
        for c in cells {
            let n = period / c;
            assert!((n - n.round()).abs() < 1e-9, "{period} / {c}");
        }
    }
}

/// Curvature of a hard turn's path (rad/m: a 200 m radius).
const TURN: f32 = 0.005;

#[test]
fn bow_sweep_tracks_the_turn_and_changes_sign_with_it() {
    let mut w = hull(8.0);
    assert_eq!(bow_sweep(&w), 0.0);
    for direction in [-1.0, 0.0, 1.0] {
        w.trail = (1..=8)
            .map(|i| {
                let age = i as f32 * 0.4;
                let angle = age * w.speed * TURN;
                TrailPoint {
                    position: Vec2::new(w.position.x, w.position.z)
                        + Vec2::new(direction * (1.0 - angle.cos()), angle.sin()) / TURN,
                    age,
                    heading: 0.0,
                }
            })
            .collect();
        let expected = 0.5 * w.length * TURN * direction;
        assert!((bow_sweep(&w) - expected).abs() < 0.003);
    }
}

/// The Kelvin pattern on, no calm band.
const KELVIN: WakeLook = WakeLook {
    kelvin: true,
    calm_wind: None,
};

fn hull(speed: f32) -> OwnedWake {
    OwnedWake {
        position: Vec3::new(100.0, 0.0, -50.0),
        heading: 0.0,
        speed,
        beam: 7.0,
        length: 70.0,
        kind: WakeKind::Hull,
        hull_strip: None,
        bow_spray: None,
        run: 0.0,
        trail: Vec::new(),
    }
}

/// A hull of `beam` and `length` at `knots` with the stock data's wake strip
/// (`time` s, start half width `half` and opacity speeds `opacity` in the data's 10 m
/// units).
fn data_hull(beam: f32, length: f32, knots: f32, strip: Option<(f32, f32, [f32; 2])>) -> OwnedWake {
    OwnedWake {
        beam,
        length,
        hull_strip: strip.map(|(time, half, opacity)| HullStrip {
            time,
            half_width: 10.0 * half,
            opacity: Some(opacity.map(|o| 10.0 * o)),
            foam: StripFoam::default(),
        }),
        ..hull(knots * 0.5144)
    }
}

#[test]
fn foam_band_and_trail_follow_each_ships_strip() {
    let band = |w: &OwnedWake| strip_half_width(w, w.speed) / w.beam;
    // The stock data's strips: the Type VIIC at flank, a medium merchant at 8 kn, a
    // destroyer at 25 kn: half widths from the centre line of the data's start width at
    // speed (observed in the original: the boat at flank about 1.5 beams, a beam of white
    // each side of the hull; a slow merchant's narrower).
    let boat = data_hull(6.2, 67.0, 17.0, Some((30.0, 0.9, [0.01, 0.5])));
    let merchant = data_hull(19.5, 140.5, 8.0, Some((120.0, 2.5, [0.1, 0.27])));
    let destroyer = data_hull(11.3, 119.0, 25.0, Some((60.0, 2.1, [0.01, 0.6])));
    for (w, lo, hi) in [
        (&boat, 1.35, 1.55),
        (&merchant, 0.7, 1.0),
        (&destroyer, 1.7, 2.0),
    ] {
        let b = band(w);
        assert!(b > lo && b < hi, "band {b:.2} beams, beam {}", w.beam);
        // The trail at the stern is the band (one strip), and widens slowly behind it as
        // the turbulent wake does, `(1 + x/L)^0.2` of the run its water has lain astern.
        let stern = trail_half_width(w, 0.0, 0.0, w.speed);
        assert!(
            (stern - strip_half_width(w, w.speed)).abs() < 1e-4,
            "{stern}"
        );
        let a = hull_strip_time(w, w.speed);
        let end = trail_half_width(w, a, 0.0, w.speed);
        let grown = (stern * (1.0 + w.speed * a / w.length).powf(0.2)).min(stern.max(2.0 * w.beam));
        assert!((end - grown).abs() < 1e-3, "{end} {grown}");
        assert!(end >= stern);
        // The band runs into the trail at the trail's brightness.
        let at_stern = trail_intensity(w, 0.0, w.speed, 0.0);
        assert!((bow_strength(w) - at_stern).abs() < 1e-4);
    }
    // The strip's time is the data's: its white length is speed times that.
    assert_eq!(hull_strip_time(&merchant, merchant.speed), 120.0);
    assert_eq!(hull_strip_time(&destroyer, 2.0), 60.0);
    // Full opacity from the data's speed in 10 m/s: the merchant from 2.7 m/s (5.2 kn),
    // the boat from 5 m/s (9.7 kn); the boat at 5 kn about half; at rest none.
    assert!(hull_opacity(&merchant, merchant.speed) >= 1.0);
    assert!(hull_opacity(&merchant, 2.6) < 1.0);
    assert!(hull_opacity(&boat, 10.0 * 0.5144) >= 1.0);
    assert!(hull_opacity(&boat, 9.0 * 0.5144) < 1.0);
    let slow = hull_opacity(&boat, 5.0 * 0.5144);
    assert!(slow > 0.45 && slow < 0.65, "{slow}");
    assert_eq!(hull_opacity(&boat, 0.0), 0.0);
    // The band narrows with the speed: little more than the hull at 5 kn.
    let boat_slow = OwnedWake {
        speed: 5.0 * 0.5144,
        ..boat.clone()
    };
    assert!(band(&boat_slow) < 0.5 * band(&boat));
    // Without data the size rule: within 40 % of the data's band, and a smaller share
    // of the beam on a big ship than on the boat.
    for w in [&boat, &merchant, &destroyer] {
        let plain = OwnedWake {
            hull_strip: None,
            ..w.clone()
        };
        let (a, b) = (
            strip_half_width(&plain, plain.speed),
            strip_half_width(w, w.speed),
        );
        assert!((a / b - 1.0).abs() < 0.4, "{a} {b}");
    }
    let battleship = data_hull(37.0, 250.0, 25.0, None);
    assert!(band(&battleship) < 0.85 * band(&data_hull(6.2, 67.0, 17.0, None)));
}

#[test]
fn the_pale_band_stays_a_few_beams_wide() {
    // The stock data's strips (the boat at 17 kn, a merchant at 8 kn, a destroyer at
    // 25 kn): over the whole lifetime, the calm band's ten minutes too, the band stays
    // within two beams each side, or the data's start width where wider (never the eight
    // to ten beams of a far wake spreading on). The wakes' bounds grow with it and every
    // sea pixel inside them runs the shader's trail loops: a spread in the wrong units
    // once made the bands about thirty beams wide and the forward pass ten times slower.
    for (beam, length, knots, time, half) in [
        (6.2, 67.0, 17.0, 30.0, 0.9),
        (19.5, 140.5, 8.0, 120.0, 2.5),
        (11.3, 119.0, 25.0, 60.0, 2.1),
    ] {
        let w = data_hull(beam, length, knots, Some((time, half, [0.01, 0.5])));
        let life = lifetime(&w).max(CalmBand::in_wind(0.0).kept(&w));
        let widest = (0..=100)
            .map(|i| trail_half_width(&w, life * i as f32 / 100.0, 0.0, w.speed))
            .fold(0.0f32, f32::max);
        let start = strip_half_width(&w, w.speed);
        assert!(
            widest <= start.max(2.0 * beam) + 1e-3,
            "{beam} m beam: {widest} m"
        );
    }
}

#[test]
fn the_white_trail_is_speed_times_the_strip_time() {
    // The data's strips (the boat 30 s, a destroyer 60 s, a merchant 120 s) at 8 and
    // 17 kn on a straight run: the white (intensity over half) reaches back about half
    // the strip time, so its length is the speed times the data's time.
    for time in [30.0, 60.0, 120.0] {
        for knots in [8.0, 17.0] {
            let w = data_hull(6.2, 67.0, knots, Some((time, 0.9, [0.01, 0.5])));
            let v = w.speed;
            let half = (0..=4000)
                .map(|i| i as f32 * 0.001 * time)
                .find(|a| trail_intensity(&w, *a, v, 0.0) < 0.5)
                .expect("fades");
            let length = v * half;
            assert!(
                length > 0.4 * v * time && length < 0.6 * v * time,
                "{time} s at {knots} kn: {length} m"
            );
        }
    }
}

#[test]
fn trail_widens_and_fades() {
    let w = hull(8.0);
    let t = strip_time(w.length, w.speed);
    let v = w.speed;
    assert!(trail_half_width(&w, 0.0, 0.0, v) < trail_half_width(&w, 3.0 * t, 500.0, v));
    // The band's width at the stern, widening slowly by the run its water has lain
    // astern: within 2.5 beams each side over the first five lengths of a straight run
    // (`wake-physics.md`, "What this means for OpenSH", 1), a laid point never narrowing.
    let stern = strip_half_width(&w, v);
    assert!((trail_half_width(&w, 0.0, 0.0, v) - stern).abs() < 1e-4);
    let mut last = 0.0f32;
    for i in 0..=50 {
        let x = 5.0 * w.length * i as f32 / 50.0;
        let hw = trail_half_width(&w, x / v, x, v);
        assert!(hw >= last && hw <= 2.5 * w.beam, "{x} m astern: {hw} m");
        last = hw;
    }
    // About 1.3 times its start three lengths astern.
    let three = trail_half_width(&w, 3.0 * w.length / v, 0.0, v) / stern;
    assert!(three > 1.2 && three < 1.35, "{three}");
    // White at the stern of a fast hull, fading over the strip time, then a broad pale
    // band spreading and fading out by the lifetime.
    assert!(trail_intensity(&w, 0.0, w.speed, TURN) > 1.0);
    assert!(trail_intensity(&w, 0.65 * t, w.speed, TURN) < 0.7);
    let pale = trail_intensity(&w, 1.2 * t, w.speed, TURN);
    assert!(pale > 0.2 && pale < 0.4, "{pale}");
    assert!(trail_intensity(&w, 3.0 * t, w.speed, TURN) < pale);
    assert_eq!(trail_intensity(&w, lifetime(&w), w.speed, TURN), 0.0);
    // On a straight run the pale band is faint: the white fades into the sea.
    let straight = trail_intensity(&w, 1.2 * t, w.speed, 0.0);
    assert!(straight < 0.4 * pale, "{straight}");
    assert!(trail_intensity(&w, 0.25 * t, w.speed, 0.0) > 0.4);
    // The white holds for the first 0.3 of the strip time, has half gone by 0.55 of it
    // and has faded by 0.8 (observed: an even band over most of its length, fading
    // softly at its end; the data's wake texture: full over its first part, fading out
    // over the rest).
    assert!(trail_intensity(&w, 0.3 * t, w.speed, 0.0) > 1.2);
    let full = trail_intensity(&w, 0.0, w.speed, 0.0);
    assert!(trail_intensity(&w, 0.55 * t, w.speed, 0.0) < 0.55 * full);
    // (Then the straight run's faint pale band.)
    assert!(trail_intensity(&w, 0.75 * t, w.speed, 0.0) < 0.15);
    // At most two beams each side, however old.
    assert!(trail_half_width(&w, 30.0 * t, 0.0, v) <= 2.0 * w.beam + 1e-4);
    // Slow: fainter.
    assert!(trail_intensity(&w, 0.0, 2.6, TURN) < 0.7 * trail_intensity(&w, 0.0, w.speed, TURN));
    let t = OwnedWake {
        kind: WakeKind::Bubbles {
            visibility: 1.0,
            strip: None,
        },
        ..hull(20.0)
    };
    assert_eq!(
        trail_intensity(&t, 0.0, 20.0, TURN),
        0.0,
        "bubbles still rising"
    );
    assert!(trail_intensity(&t, 10.0, 20.0, TURN) > 0.5);
    let electric = OwnedWake {
        kind: WakeKind::Bubbles {
            visibility: 0.05,
            strip: None,
        },
        ..t
    };
    assert!(trail_intensity(&electric, 10.0, 20.0, TURN) < 0.1);
}

#[test]
fn bubble_trails_fade_from_their_old_end_and_end() {
    let t = OwnedWake {
        kind: WakeKind::Bubbles {
            visibility: 1.0,
            strip: None,
        },
        ..hull(20.0)
    };
    let i = |a: f32| trail_intensity(&t, a, 20.0, TURN);
    assert!(i(10.0) > i(30.0) && i(30.0) > i(60.0) && i(60.0) > 0.0);
    assert!(i(30.0) > 0.25, "plain for about half a minute: {}", i(30.0));
    assert_eq!(i(BUBBLE_LIFETIME), 0.0);
    assert_eq!(lifetime(&t), BUBBLE_LIFETIME);
    // No samples yet (just launched): no track behind it, not a straight line of a
    // whole lifetime's run.
    assert_eq!(stern_trail(&t).len(), 1);
    // Points past the lifetime are dropped.
    let trail: Vec<TrailPoint> = (1..40)
        .map(|k| TrailPoint {
            position: Vec2::new(100.0, -50.0 + 100.0 * k as f32),
            age: 5.0 * k as f32,
            heading: 0.0,
        })
        .collect();
    let old = OwnedWake { trail, ..t.clone() };
    let s = stern_trail(&old);
    assert!(s.iter().all(|p| p.1 <= BUBBLE_LIFETIME));
    assert!((s.last().unwrap().1 - BUBBLE_LIFETIME).abs() < 1e-3);
}

#[test]
fn white_lasts_lengths_of_run_without_the_data() {
    // Without the data's strip the white lasts about two and a half hull lengths of run at
    // any speed (`wake-physics.md`, "What this means for OpenSH", 4): the boat's 67 m at
    // 11 kn gives the stock data's 30 s; twice the speed half the time, the same length.
    let boat = |knots: f32| strip_time(67.0, knots * 0.5144);
    assert!((boat(11.6) - 28.0).abs() < 1.0, "{}", boat(11.6));
    for knots in [6.0, 10.0, 17.0] {
        let length = knots * 0.5144 * strip_time(67.0, knots * 0.5144);
        assert!((length - 2.5 * 67.0).abs() < 0.5, "{knots} kn: {length} m");
    }
    // Bounded: a mast's 2 m feather at 3 m/s and a stopping hull.
    assert_eq!(strip_time(2.0, 3.0), 2.0);
    assert_eq!(strip_time(67.0, 0.2), 180.0);
    // The data's time wins at every speed.
    let data = data_hull(6.2, 67.0, 17.0, Some((30.0, 0.9, [0.01, 0.5])));
    assert_eq!(hull_strip_time(&data, 2.0), 30.0);
    assert_eq!(hull_strip_time(&data, 9.0), 30.0);
    let plain = data_hull(6.2, 67.0, 17.0, None);
    assert!((hull_strip_time(&plain, 8.0) - 2.5 * 67.0 / 8.0).abs() < 1e-3);
    assert_eq!(foam_opacity(0.0), 0.0);
    assert!(foam_opacity(2.6) > 0.4 && foam_opacity(2.6) < 0.7);
    assert!(foam_opacity(7.7) > foam_opacity(5.7));
}

#[test]
fn history_speed_lags_a_speed_change() {
    // Was at 3 m/s until now, the order just went to 8 m/s: the stern still shows 3.
    let mut w = hull(8.0);
    w.trail = (1..20)
        .map(|i| TrailPoint {
            position: Vec2::new(100.0, -50.0 + 15.0 * i as f32),
            age: 5.0 * i as f32,
            heading: 0.0,
        })
        .collect();
    let t = stern_trail(&w);
    assert!((t[0].3 - 3.0).abs() < 1e-3, "{:?}", t[0]);
    assert!(t.iter().skip(1).all(|p| (p.3 - 3.0).abs() < 1e-3));
}

#[test]
fn wash_rises_with_speed_and_is_stable() {
    let flat = |_: f32, _: f32| 0.0;
    let top = |speed: f32| {
        let g = wash_groups(&[hull(speed)], 100.0, 1.0, Vec3::ZERO, &flat);
        g.iter()
            .flatten()
            .filter(|p| p.opacity > 0.05)
            .map(|p| p.pos.y + 0.5 * p.size)
            .fold(0.0f32, f32::max)
    };
    assert!(
        top(2.6) < top(5.7) && top(5.7) < top(7.7),
        "{} {} {}",
        top(2.6),
        top(5.7),
        top(7.7)
    );
    assert!(wash_groups(&[hull(0.5)], 100.0, 1.0, Vec3::ZERO, &flat).is_empty());
    let a = wash_groups(&[hull(6.0)], 50.0, 1.0, Vec3::ZERO, &flat);
    let b = wash_groups(&[hull(6.0)], 50.0, 1.0, Vec3::ZERO, &flat);
    assert_eq!(a.len(), 1);
    assert!(
        a[0].iter()
            .zip(&b[0])
            .all(|(p, q)| p.pos == q.pos && p.size == q.size)
    );
    // Everything beside the hull, nothing far ahead of the bow.
    let w = hull(6.0);
    let bow_z = w.position.z - 0.5 * w.length;
    assert!(
        a[0].iter().all(|p| p.pos.z > bow_z - 3.0),
        "ahead of the stem"
    );
}

/// Along-hull distance behind the stem and signed lateral offset of a render-frame
/// point (x, z) for the hull `w`.
fn hull_frame(w: &OwnedWake, p: Vec2) -> (f32, f32) {
    let fwd = heading_forward(w.heading);
    let side = Vec2::new(-fwd.y, fwd.x);
    let bow = Vec2::new(w.position.x, w.position.z) + fwd * (0.5 * w.length);
    let q = p - bow;
    (-q.dot(fwd), q.dot(side))
}

#[test]
fn trail_never_starts_ahead_of_the_stern() {
    // The newest sample is ahead of the hull's centre (a frame drawn between two
    // simulation steps given the newer step's position): skipped. The strip starts on
    // the centre line at the stern, as wide as the hull at least, and runs astern.
    let mut w = hull(6.0);
    let centre = Vec2::new(w.position.x, w.position.z);
    w.trail = std::iter::once(TrailPoint {
        position: centre + Vec2::new(0.0, -3.0),
        age: 0.5,
        heading: 0.0,
    })
    .chain((1..30).map(|i| TrailPoint {
        position: centre + Vec2::new(0.0, 30.0 * i as f32),
        age: 5.0 * i as f32,
        heading: 0.0,
    }))
    .collect();
    let t = stern_trail(&w);
    let (sx, sy) = hull_frame(&w, t[0].0);
    assert!((sx - w.length).abs() < 1e-3 && sy.abs() < 1e-3);
    assert!(trail_half_width(&w, 0.0, 0.0, w.speed) > 0.5 * w.beam + 1.0);
    for p in &t[1..] {
        let (x, y) = hull_frame(&w, p.0);
        assert!(x > w.length, "a trail point {x:.1} m behind the stem");
        assert!(y.abs() < 1e-3);
    }
    let (u, n) = pack(
        std::slice::from_ref(&w),
        Vec3::ZERO,
        0.0,
        WakeLook::default(),
        &mut TrailScratch::default(),
    );
    assert_eq!(n, 1);
    let fwd = heading_forward(w.heading);
    let bow = centre + fwd * (0.5 * w.length);
    for p in &u.points[..t.len()] {
        assert!((Vec2::new(p[0], p[1]) - bow).dot(fwd) < -0.99 * w.length);
    }
}

#[test]
fn foam_drifts_by_each_wakes_speed_and_draws_its_layers() {
    // The stock strips' table: no scroll at rest, the full scroll at 15 m/s.
    let foam = StripFoam {
        shown: [true, true, false, false],
        scroll: [[0.0, 0.0], [0.5, 0.1], [15.0, 1.0], [0.0; 2]],
        rows: 3,
    };
    assert_eq!(foam.scroll_share(0.0), 0.0);
    assert!((foam.scroll_share(7.75) - 0.55).abs() < 1e-4);
    assert_eq!(foam.scroll_share(30.0), 1.0);
    assert_eq!(StripFoam::default().scroll_share(3.0), 1.0);
    assert_eq!(foam.mask(), 0b0011);
    assert_eq!(StripFoam::default().mask(), 0b1111);
    let mut w = data_hull(7.0, 70.0, 15.0, Some((60.0, 2.1, [0.01, 0.6])));
    if let Some(s) = w.hull_strip.as_mut() {
        s.foam = foam;
    }
    let (u, n) = pack(
        std::slice::from_ref(&w),
        Vec3::ZERO,
        100.0,
        WakeLook::default(),
        &mut TrailScratch::default(),
    );
    assert_eq!(n, 1);
    assert_eq!(u.reach[0][3], 3.0, "layers 1 and 2");
    // Drift = age × the share at the speed it was laid: zero at the stern, growing
    // aft along the trail at 7.7 m/s (a share of 0.5).
    let count = u.wakes[2][3] as usize;
    let drift: Vec<f32> = (0..count).map(|j| u.drift[j / 4][j % 4]).collect();
    assert!(drift[0] < 0.5, "{drift:?}");
    assert!(drift.windows(2).all(|d| d[1] >= d[0]), "{drift:?}");
    let share = foam.scroll_share(w.speed);
    assert!(*drift.last().unwrap() > 0.4 * share * 60.0, "{drift:?}");
    // Without a strip: the full scroll and every layer.
    let (u, _) = pack(
        std::slice::from_ref(&hull(7.7)),
        Vec3::ZERO,
        100.0,
        WakeLook::default(),
        &mut TrailScratch::default(),
    );
    assert_eq!(u.reach[0][3], 15.0);
    assert!(drift_at(&hull(7.7), 10.0, 7.7) == 10.0);
    assert_eq!(drift_at(&w, 10.0, 0.0), 0.0);
}

#[test]
fn kelvin_weakens_with_depth() {
    let surface = kelvin_amplitude(&hull(4.0)).0;
    let sub = kelvin_amplitude(&OwnedWake {
        kind: WakeKind::Submerged { depth: 10.0 },
        ..hull(4.0)
    })
    .0;
    assert!(surface > 0.05 && sub < 0.01 * surface, "{surface} {sub}");
    assert_eq!(kelvin_amplitude(&hull(0.1)).0, 0.0);
}

#[test]
fn straight_trail_runs_astern() {
    let w = hull(5.0);
    let t = stern_trail(&w);
    assert_eq!(t.len(), STRAIGHT_POINTS + 1);
    // Heading 0 = towards −Z: the trail runs towards +Z from the stern at z = −15.
    assert!((t[0].0 - Vec2::new(100.0, -15.0)).length() < 1e-4);
    assert!(t.windows(2).all(|p| p[1].0.y > p[0].0.y && p[1].1 > p[0].1));
    assert!((t.last().unwrap().1 - lifetime(&w)).abs() < 1e-3);
}

#[test]
fn history_trail_is_cut_at_the_lifetime() {
    let mut w = hull(5.0);
    w.trail = (1..100)
        .map(|i| TrailPoint {
            position: Vec2::new(100.0 + i as f32, -50.0 + 50.0 * i as f32),
            age: 10.0 * i as f32,
            heading: (-1.0f32).atan2(50.0),
        })
        .collect();
    let t = stern_trail(&w);
    assert!(t.len() <= MAX_TRACK_POINTS);
    assert!(t.iter().all(|p| p.1 <= lifetime(&w)));
    assert!(t.windows(2).all(|p| p[1].2 >= p[0].2));
}

#[test]
fn packed_wakes_do_not_depend_on_the_render_origin() {
    // The same hull and camera in two render frames (origins 1.5 km apart): the same
    // camera-relative trail points, the same coordinates along the trail. Before, the
    // trail's resampling ran on render-frame coordinates and its points moved by up to
    // 4.5 m with the origin.
    let at = |shift: Vec2| {
        let wake = OwnedWake {
            position: Vec3::new(-shift.x, 0.0, -120.0 - shift.y),
            heading: 0.3,
            ..hull(8.0)
        };
        let camera = Vec3::new(-shift.x, 30.0, -shift.y);
        pack(&[wake], camera, 10.0, KELVIN, &mut TrailScratch::default()).0
    };
    let (a, b) = (at(Vec2::ZERO), at(Vec2::new(-1234.5, 777.25)));
    for i in 0..MAX_WAKE_POINTS {
        let (p, q) = (a.points[i], b.points[i]);
        assert!(
            (Vec2::new(p[0], p[1]) - Vec2::new(q[0], q[1])).length() < 0.01
                && (p[2] - q[2]).abs() < 0.01
                && (p[3] - q[3]).abs() < 1e-4,
            "point {i}: {p:?} {q:?}"
        );
        assert!((a.along[i / 4][i % 4] - b.along[i / 4][i % 4]).abs() < 0.01);
    }
}

#[test]
fn trail_chunks_bound_their_segments() {
    // Hulls with long, turning trails and a torpedo with its surface strip: every
    // wake's chunks follow one another, cover its segments CHUNK_SEGMENTS at a time,
    // and each chunk's circle holds its points (so the shader's distance to the circle
    // is no more than the distance to any of its segments) and its half width is the
    // largest of theirs.
    let mut wakes: Vec<OwnedWake> = (0..6)
        .map(|i| {
            let mut w = OwnedWake {
                position: Vec3::new(200.0 * i as f32, 0.0, 0.0),
                ..hull(7.0)
            };
            w.trail = (1..120)
                .map(|k| TrailPoint {
                    position: Vec2::new(
                        200.0 * i as f32 + 300.0 * (k as f32 * 0.05).sin(),
                        7.0 * k as f32,
                    ),
                    age: k as f32,
                    heading: (-15.0 * (k as f32 * 0.05).cos()).atan2(7.0),
                })
                .collect();
            w
        })
        .collect();
    wakes.push(OwnedWake {
        position: Vec3::new(50.0, -4.0, -300.0),
        speed: 20.0,
        beam: 0.53,
        length: 7.2,
        kind: WakeKind::Bubbles {
            visibility: 0.2,
            strip: Some(WakeStrip {
                half_width: 1.5,
                time: 5.0,
                opacity: Some([2.0, 50.0]),
            }),
        },
        trail: (1..=40)
            .map(|k| TrailPoint {
                position: Vec2::new(50.0, -300.0 + 20.0 * k as f32),
                age: k as f32,
                heading: 0.0,
            })
            .collect(),
        ..hull(20.0)
    });
    let cam = Vec3::new(300.0, 20.0, 100.0);
    let (u, n) = pack(&wakes, cam, 0.0, KELVIN, &mut TrailScratch::default());
    assert_eq!(n, 8, "six hulls, the bubbles and the strip");
    let mut next = 0;
    for w in 0..n as usize {
        let first = u.wakes[4 * w + 3][0] as usize;
        let points = u.wakes[4 * w + 2][3] as usize;
        let [_, ch0, chn, _] = u.reach[w];
        assert_eq!(
            ch0 as usize, next,
            "wake {w}: its chunks follow the last wake's"
        );
        assert_eq!(
            chn as usize,
            (points - 1).div_ceil(CHUNK_SEGMENTS),
            "wake {w}"
        );
        for k in 0..chn as usize {
            let [x, z, r, hw] = u.chunks[ch0 as usize + k];
            let a = first + k * CHUNK_SEGMENTS;
            let b = (a + CHUNK_SEGMENTS).min(first + points - 1);
            for p in &u.points[a..=b] {
                assert!(Vec2::new(p[0], p[1]).distance(Vec2::new(x, z)) <= r);
                assert!(p[2] <= hw);
            }
        }
        next += chn as usize;
    }
    assert!(next <= MAX_WAKE_CHUNKS);
    // The hull terms: round the bow for the hulls, none for the strip.
    let strip = (0..n as usize)
        .find(|&w| u.wakes[4 * w + 1][3] == 3.0)
        .expect("the strip's entry");
    assert_eq!(u.reach[strip][0], 0.0);
    let hull0 = (0..n as usize)
        .find(|&w| u.wakes[4 * w + 1][3] == 0.0)
        .expect("a hull");
    assert!(u.reach[hull0][0] >= 1.5 * 70.0 * std::f32::consts::SQRT_2 * 0.999);
}

#[test]
fn the_shader_agrees_on_the_trail_chunks() {
    let src = include_str!("../../../shaders/ocean.wgsl");
    for line in [
        format!("const WAKE_CHUNK_SEGMENTS: u32 = {CHUNK_SEGMENTS}u;"),
        format!("reach: array<vec4<f32>, {MAX_WAKES}>,"),
        format!("chunks: array<vec4<f32>, {MAX_WAKE_CHUNKS}>,"),
    ] {
        assert!(src.contains(&line), "ocean.wgsl lacks `{line}`");
    }
}

#[test]
fn pack_is_camera_relative_and_bounded() {
    let wakes: Vec<_> = (0..40)
        .map(|i| OwnedWake {
            position: Vec3::new(i as f32 * 100.0, 0.0, 0.0),
            ..hull(6.0)
        })
        .collect();
    let cam = Vec3::new(1000.0, 10.0, 0.0);
    let (u, n) = pack(&wakes, cam, 0.0, KELVIN, &mut TrailScratch::default());
    assert_eq!(
        n as usize,
        (MAX_WAKE_POINTS / (STRAIGHT_POINTS + 1)).min(MAX_WAKES)
    );
    assert_eq!(u.params[0], n as f32);
    // Nearest first: the wake at x = 1000 m is the camera's own column.
    let bow = u.wakes[0];
    assert!(
        bow[0].abs() < 1e-3 && (bow[1] + 35.0).abs() < 1e-3,
        "{bow:?}"
    );
    let (_, none) = pack(&[], cam, 0.0, KELVIN, &mut TrailScratch::default());
    assert_eq!(none, 0);
    let (off, _) = pack(
        &wakes[..1],
        cam,
        0.0,
        WakeLook::default(),
        &mut TrailScratch::default(),
    );
    assert_eq!(off.wakes[2][0], 0.0, "no Kelvin amplitude when off");
}

/// A stern track sampled every `dt` seconds for `n` samples, newest first: positions
/// from `at(t)` with `t` the time before now, headings along the path (unwrapped).
fn track(
    at: impl Fn(f32) -> Vec2,
    speed: f32,
    dt: f32,
    n: usize,
) -> Vec<(Vec2, f32, f32, f32, f32)> {
    let at = &at;
    with_headings(
        (0..n).map(|i| {
            let t = i as f32 * dt;
            (at(t), t, 0.0, speed)
        }),
        at,
    )
}

/// The samples `(position, age, 0, speed)` of the path `at(age)` with the heading the
/// hull had along it there, unwrapped from the newest on.
fn with_headings(
    samples: impl Iterator<Item = (Vec2, f32, f32, f32)>,
    at: impl Fn(f32) -> Vec2,
) -> Vec<(Vec2, f32, f32, f32, f32)> {
    let mut last: Option<f32> = None;
    samples
        .map(|(p, t, d, speed)| {
            // Forward in time is towards the younger end.
            let f = (at(t - 0.01) - at(t + 0.01)).normalize();
            let h = f.x.atan2(-f.y);
            let h = last.map_or(h, |l| {
                l + (h - l + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                    - std::f32::consts::PI
            });
            last = Some(h);
            (p, t, d, speed, h)
        })
        .collect()
}

#[test]
fn a_circular_stern_path_gives_a_round_arc() {
    // The stern on a circle of 140 m at 7 m/s, sampled only every 5 s (35 m chords):
    // the curve stays on the circle between the samples, and the points are close
    // enough that no chord cuts the arc by more than a few centimetres.
    let (r, v) = (140.0f32, 7.0f32);
    let at = |t: f32| {
        let a = v * t / r;
        Vec2::new(r * a.cos(), r * a.sin())
    };
    let c = curve_trail(&track(at, v, 5.0, 20), 67.0, MAX_POINTS_PER_WAKE);
    assert!(
        c.len() <= MAX_POINTS_PER_WAKE && c.len() > 20,
        "{}",
        c.len()
    );
    let mut worst = 0.0f32;
    for p in &c {
        worst = worst.max((p.pos.length() - r).abs());
    }
    assert!(worst < 0.3, "off the circle by {worst:.2} m");
    for pair in c.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        // The chord's sagitta on this circle.
        let chord = a.pos.distance(b.pos);
        assert!(chord * chord / (8.0 * r) < 0.25, "chord {chord:.1} m");
        assert!(b.age > a.age && b.dist > a.dist);
    }
    // Ages and arc length follow the stern's motion.
    let last = c.last().unwrap();
    assert!((last.age - 95.0).abs() < 1e-3);
    assert!(
        (last.dist - v * 95.0).abs() < 0.01 * v * 95.0,
        "{}",
        last.dist
    );
    // A steady turn: the after body sweeps the inside of the stern's circle, `R −
    // √(R² − x_s²)` with `x_s` two thirds of the length; the outside not at all. (The
    // path goes back in time anticlockwise round the origin: its inside is on the left.)
    let mid = c[c.len() / 2];
    let xs = 2.0 / 3.0 * 67.0;
    let exact = r - (r * r - xs * xs).sqrt();
    assert!(
        (mid.swept[0] - exact).abs() < 0.1 * exact && mid.swept[1] == 0.0,
        "{:?} against {exact}",
        mid.swept
    );
    assert!((swept_width(67.0, 1.0 / r) - exact).abs() < 1e-3);
    // About 1.4 beams for the boat on 117 m (`wake-physics.md`, section 5).
    let boat = swept_width(67.0, 1.0 / 117.0) / 6.2;
    assert!(boat > 1.3 && boat < 1.5, "{boat}");
    // Straight: no sweep, and few points.
    let s = curve_trail(&track(|t| Vec2::new(0.0, 7.0 * t), 7.0, 5.0, 20), 67.0, 64);
    assert!(
        s.len() <= 18 && s.iter().all(|p| p.swept == [0.0; 2]),
        "{}",
        s.len()
    );
}

#[test]
fn reversing_the_rudder_lays_a_hook() {
    // 60 s hard to port, then 30 s hard to starboard (radius 140 m, 7 m/s), sampled
    // every 1.5 s: the trail runs back from the stern on the new arc and curls the
    // other way into the old one, an S whose two halves turn opposite ways; each arc is
    // swept on its inside, and where the rudder was reversed both sides are, for the after
    // body's length (the kick's patch).
    let (r, v) = (140.0f32, 7.0f32);
    let w = v / r;
    // The path going back in time from now: starboard arc for 30 s, then port.
    let at = |t: f32| -> Vec2 {
        let t1 = t.min(30.0);
        let p1 = Vec2::new(r * (1.0 - (w * t1).cos()), -r * (w * t1).sin());
        if t <= 30.0 {
            return p1;
        }
        // On along the tangent at the reversal (going back in time), curving the other
        // way (the new arc bends left going back, the old one right).
        let h = w * 30.0;
        let tangent = Vec2::new(h.sin(), -h.cos());
        let normal = Vec2::new(tangent.y, -tangent.x);
        let a = w * (t - 30.0);
        p1 + tangent * (r * a.sin()) + normal * (r * (1.0 - a.cos()))
    };
    let c = curve_trail(&track(at, v, 1.5, 61), 67.0, MAX_POINTS_PER_WAKE);
    assert!(c.len() <= MAX_POINTS_PER_WAKE);
    let turning =
        |a: &CurvePoint, b: &CurvePoint, d: &CurvePoint| (b.pos - a.pos).perp_dot(d.pos - b.pos);
    let split = c.iter().position(|p| p.age > 30.0).unwrap();
    // On each steady arc one side is swept, the inside of its bend (the side the path
    // turns to), the new arc's the other side from the old one's.
    let inside = |i: usize| {
        let a = c[i].pos - c[i - 1].pos;
        let b = c[i + 1].pos - c[i].pos;
        // Left of the curve's direction (towards the older points) where it bends left.
        usize::from(a.perp_dot(b) < 0.0)
    };
    let mut sides = Vec::new();
    for age in [15.0, 60.0] {
        let i = c.iter().position(|p| p.age >= age).unwrap();
        let k = inside(i);
        let exact = swept_width(67.0, 1.0 / r);
        assert!(
            (c[i].swept[k] - exact).abs() < 0.15 * exact && c[i].swept[1 - k] == 0.0,
            "{age} s: {:?}, {exact}",
            c[i].swept
        );
        sides.push(k);
    }
    assert_ne!(
        sides[0], sides[1],
        "the two arcs are swept on opposite sides"
    );
    let new: Vec<f32> = c[..split]
        .windows(3)
        .map(|q| turning(&q[0], &q[1], &q[2]))
        .collect();
    let old: Vec<f32> = c[split..]
        .windows(3)
        .map(|q| turning(&q[0], &q[1], &q[2]))
        .collect();
    let sign = |s: &[f32]| {
        s.iter()
            .filter(|x| x.abs() > 1e-3)
            .map(|x| x.signum())
            .sum::<f32>()
    };
    assert!(
        sign(&new) * sign(&old) < 0.0,
        "both halves turn the same way"
    );
    assert!(sign(&new).abs() >= 0.8 * new.len() as f32 - 2.0);
    // Every point on its arc within a few decimetres of the exact path.
    for p in &c {
        let exact = at(p.age);
        assert!(p.pos.distance(exact) < 0.5, "{:?} vs {exact:?}", p.pos);
    }
    // The stern swings across where the rudder was reversed: both sides swept there, on
    // the old arc's water up to the after body's length (45 m, 6.4 s) past the reversal,
    // and nowhere else.
    let both: Vec<f32> = c
        .iter()
        .filter(|p| p.swept[0] > 0.5 && p.swept[1] > 0.5)
        .map(|p| p.age)
        .collect();
    assert!(!both.is_empty(), "no patch where the rudder was reversed");
    for age in &both {
        assert!(
            (29.0..30.0 + 45.0 / v + 1.5).contains(age),
            "both sides swept at {age} s"
        );
    }
}

#[test]
fn a_torpedo_gyro_turn_keeps_its_short_arc() {
    // A 75° turn on 35 m at 15 m/s (2.9 s), sampled every 0.25 s while turning, then
    // a straight run sampled every 5 s: the curve keeps the arc (points every 6° of
    // it), then runs straight.
    let (r, v) = (35.0f32, 15.0f32);
    let turn = 75f32.to_radians();
    let t_arc = turn * r / v;
    let run = 20.0f32;
    // Forward in time from the launch at the origin heading +y, turning to +x.
    let path = |s: f32| -> Vec2 {
        if s <= t_arc {
            let a = v * s / r;
            Vec2::new(r * (1.0 - a.cos()), r * a.sin())
        } else {
            let end = Vec2::new(r * (1.0 - turn.cos()), r * turn.sin());
            end + Vec2::new(turn.sin(), turn.cos()) * v * (s - t_arc)
        }
    };
    let now = t_arc + run;
    let mut times: Vec<f32> = (0..=12).map(|k| t_arc * k as f32 / 12.0).collect();
    times.extend((1..=4).map(|k| t_arc + 5.0 * k as f32));
    let tr = with_headings(
        times.iter().rev().map(|&s| (path(s), now - s, 0.0, v)),
        |age| path(now - age),
    );
    let c = curve_trail(&tr, 7.0, MAX_POINTS_PER_WAKE);
    let on_arc = c.iter().filter(|p| now - p.age < t_arc - 0.1).count();
    assert!(on_arc >= 10, "{on_arc} points on the arc");
    for p in &c {
        // On the arc within 0.3 m; on the straight beyond it within 0.6 m (its first
        // tangent comes from the arc's last chord).
        let e = p.pos.distance(path(now - p.age));
        let tol = if now - p.age <= t_arc { 0.3 } else { 0.6 };
        assert!(e < tol, "{e:.2} m off at {:.2} s", now - p.age);
    }
}

#[test]
fn a_steam_torpedo_lays_a_thin_surface_strip() {
    // A torpedo running north at 20 m/s for 40 s, a trail point every second.
    let strip = WakeStrip {
        half_width: 1.5,
        time: 5.0,
        opacity: Some([2.0, 50.0]),
    };
    let torpedo = |strip| OwnedWake {
        position: Vec3::new(0.0, -4.0, -800.0),
        heading: 0.0,
        speed: 20.0,
        beam: 0.53,
        length: 7.2,
        kind: WakeKind::Bubbles {
            visibility: 0.2,
            strip,
        },
        hull_strip: None,
        bow_spray: None,
        run: 0.0,
        trail: (1..=40)
            .map(|k| TrailPoint {
                position: Vec2::new(0.0, -800.0 + 20.0 * k as f32),
                age: k as f32,
                heading: 0.0,
            })
            .collect(),
    };
    let cam = Vec3::new(0.0, 50.0, -700.0);
    // Steam: the bubble track and, after it, the strip's own entry.
    let (u, n) = pack(
        &[torpedo(Some(strip))],
        cam,
        0.0,
        KELVIN,
        &mut TrailScratch::default(),
    );
    assert_eq!(n, 2);
    assert_eq!(u.wakes[1][3], 2.0);
    assert_eq!(u.wakes[5][3], 3.0);
    let first = u.wakes[7][0] as usize;
    let count = u.wakes[6][3] as usize;
    let pts = &u.points[first..first + count];
    // 1.5 m each side (the data's ±0.15 in 10 m), at 20 m/s (39 kn) laid at
    // (20 − 2) / (50 − 2) = 0.375 of full white at the tail (a faint line), gone by the
    // strip time (about 100 m behind).
    assert!(pts.iter().all(|p| p[2] == 1.5));
    assert!((pts[0][3] - 0.375).abs() < 1e-5, "{}", pts[0][3]);
    assert!(pts.windows(2).all(|p| p[1][3] <= p[0][3]));
    assert_eq!(pts[count - 1][3], 0.0);
    let tail = Vec2::new(pts[0][0], pts[0][1]);
    let end = Vec2::new(pts[count - 1][0], pts[count - 1][1]);
    let reach = tail.distance(end);
    assert!((95.0..=125.0).contains(&reach), "{reach} m");
    assert!((strip_intensity(&strip, 2.5, 20.0) - 0.375 * 0.5f32.powf(1.3)).abs() < 1e-5);
    // A third to half of full white at 30 to 44 kn.
    let (slow, fast) = (
        strip_intensity(&strip, 0.0, 15.4),
        strip_intensity(&strip, 0.0, 22.6),
    );
    assert!(
        slow > 0.25 && slow < 0.34 && fast > 0.4 && fast < 0.5,
        "{slow} {fast}"
    );
    // A stopped (spent) torpedo lays none.
    assert_eq!(strip_intensity(&strip, 0.0, 0.0), 0.0);
    // Electric: the bubble track only.
    let (u, n) = pack(
        &[torpedo(None)],
        cam,
        0.0,
        KELVIN,
        &mut TrailScratch::default(),
    );
    assert_eq!(n, 1);
    assert_eq!(u.wakes[1][3], 2.0);
}

#[test]
fn the_bow_throws_spray_into_a_crest_only() {
    // A boat at flank (16 kn).
    let w = OwnedWake {
        beam: 6.2,
        length: 67.0,
        ..hull(8.5)
    };
    let fwd = heading_forward(w.heading);
    let bow = Vec2::new(w.position.x, w.position.z) + fwd * (0.5 * w.length);
    let bursts = |surface: &dyn Fn(f32, f32) -> f32, wind: Vec3| {
        let (mut ps, mut keys) = (Vec::new(), Vec::new());
        let mut track = SeaTrack::default();
        let frame = WashFrame {
            time: 100.0,
            density: 1.0,
            tint: Vec3::ONE,
            wind,
            surface,
        };
        hull_wash(&w, 0, frame, &mut ps, &mut track, Some(&mut keys));
        keys.iter()
            .zip(&ps)
            .filter(|(k, _)| **k >> 32 == 6)
            .map(|(_, p)| *p)
            .collect::<Vec<Particle>>()
    };
    // A flat sea: none.
    assert!(bursts(&|_, _| 0.0, Vec3::X * 15.0).is_empty());
    // The bow on the front face of a 1 m crest just ahead of it (the sea climbing the
    // stem), the hull's middle in the flat: spray wider than the hull, up to a few
    // metres over the sea, near the stem.
    let crest = |x: f32, z: f32| {
        let d = Vec2::new(x, z).distance(bow + fwd * 6.0);
        (1.0 - d / 15.0).max(0.0)
    };
    let ps = bursts(&crest, Vec3::ZERO);
    assert!(ps.len() > 20, "{}", ps.len());
    let top = ps.iter().map(|p| p.pos.y).fold(0.0f32, f32::max);
    assert!((1.5..=5.0).contains(&top), "{top}");
    let side = Vec2::new(-fwd.y, fwd.x);
    let spread = ps
        .iter()
        .map(|p| (Vec2::new(p.pos.x, p.pos.z) - bow).dot(side).abs())
        .fold(0.0f32, f32::max);
    assert!(spread > 0.5 * w.beam, "{spread}");
    // Streaks of droplets stretched along their flight, a little thin veil, no
    // round puffs of white.
    let streaks = ps.iter().filter(|p| p.streak.length() > 0.05).count();
    assert!(streaks > ps.len() * 8 / 10, "{streaks} of {}", ps.len());
    assert!(
        ps.iter()
            .filter(|p| p.layer == SpriteLayer::Puff)
            .all(|p| p.opacity < 0.15)
    );
    // On the back of the crest (the sea falling away ahead of the stem): no slam.
    let behind = |x: f32, z: f32| {
        let d = Vec2::new(x, z).distance(bow - fwd * 6.0);
        (1.0 - d / 15.0).max(0.0)
    };
    assert!(bursts(&behind, Vec3::ZERO).len() < ps.len() / 10);
    // Reverse the crosswind on the same crest. The mist must move farther
    // downwind than the dense fans, and the fans must also respond.
    let shift = |layer| {
        let centre = |wind| {
            let drops = bursts(&crest, Vec3::X * wind);
            let xs = drops.iter().filter(|p| p.layer == layer).map(|p| p.pos.x);
            xs.clone().sum::<f32>() / xs.count() as f32
        };
        centre(12.0) - centre(-12.0)
    };
    let fan = shift(SpriteLayer::Spray);
    assert!(fan > 0.0 && shift(SpriteLayer::Puff) > fan);
}

#[test]
fn a_class_bow_generators_set_its_bursts() {
    // A destroyer at 30 kn driving up a long slope of the sea (rising 0.08 m a metre
    // ahead, over the hull's middle): the stem slams all along its track.
    let plain = OwnedWake {
        beam: 11.0,
        length: 114.0,
        ..hull(15.0)
    };
    let fwd = heading_forward(plain.heading);
    let centre = Vec2::new(plain.position.x, plain.position.z);
    let ramp = move |x: f32, z: f32| 0.08 * (Vec2::new(x, z) - centre).dot(fwd).max(0.0);
    let bursts = |w: &OwnedWake| {
        let crest = ramp;
        let (mut ps, mut keys) = (Vec::new(), Vec::new());
        let mut track = SeaTrack::default();
        let frame = WashFrame {
            time: 100.0,
            density: 1.0,
            tint: Vec3::ONE,
            wind: Vec3::ZERO,
            surface: &crest,
        };
        hull_wash(w, 0, frame, &mut ps, &mut track, Some(&mut keys));
        keys.iter()
            .zip(ps)
            .filter(|(k, _)| **k >> 32 == 6)
            .map(|(_, p)| p)
            .collect::<Vec<Particle>>()
    };
    let with = |forward, life, rate| OwnedWake {
        bow_spray: Some(super::super::BowSpray {
            forward,
            life,
            rate,
            speeds: None,
            low: [1.0; 3],
            spray: None,
            model_ahead: 0.0,
            exhaust: 0.0,
            attitude: None,
        }),
        run: 0.0,
        ..plain.clone()
    };
    // Data equal to the defaults (the stem at half the length, 2 s, the reference
    // rate): the same burst.
    let look = |ps: Vec<Particle>| {
        ps.iter()
            .map(|p| (p.pos, p.size, p.opacity, p.streak))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        look(bursts(&with(57.0, BURST_LIFE, BURST_RATE_REF))),
        look(bursts(&plain))
    );
    // How far ahead of the hull's centre the burst's foremost and hindmost particles lie.
    let along = |ps: &[Particle], w: &OwnedWake| {
        let at = Vec2::new(w.position.x, w.position.z);
        ps.iter()
            .map(|p| (Vec2::new(p.pos.x, p.pos.z) - at).dot(fwd))
            .fold((f32::MIN, f32::MAX), |(hi, lo), d| (hi.max(d), lo.min(d)))
    };
    let ahead = |ps: &[Particle], w: &OwnedWake| along(ps, w).0;
    let behind = |ps: &[Particle], w: &OwnedWake| along(ps, w).1;
    // The stock destroyers' bow generators: 2.7 m inside the stem, 1 s, two of 1000 a
    // second. The burst starts there and is gone within the second: the particles left
    // behind the stem by the hull's run lie within about 15 m of it, against about 19 m
    // in 2 s (most fall back to the sea within 1.5 s).
    let destroyer = with(54.3, 1.0, 2000.0);
    let (old, new) = (bursts(&plain), bursts(&destroyer));
    assert!(!old.is_empty() && !new.is_empty());
    assert!(ahead(&new, &destroyer) < ahead(&old, &plain) - 1.0);
    let (trail_new, trail_old) = (54.3 - behind(&new, &destroyer), 57.0 - behind(&old, &plain));
    assert!(trail_new < 17.0, "{trail_new}");
    assert!(trail_old > trail_new + 2.0, "{trail_old} {trail_new}");
    // A merchant's slow, sparse bow spray (250 a second): far fewer particles.
    let sparse = bursts(&with(57.0, BURST_LIFE, 250.0));
    assert!(
        sparse.len() * 3 < old.len(),
        "{} {}",
        sparse.len(),
        old.len()
    );
}

#[test]
fn the_sea_along_the_track_is_the_sea() {
    // A sea with metre-long ripples on longer waves: the interpolated track stays
    // within a few millimetres of the surface it was read from.
    let sea = |x: f32, z: f32| {
        0.8 * (0.21 * x + 0.13 * z).sin()
            + 0.3 * (0.9 * x - 0.7 * z + 1.0).sin()
            + 0.05 * (6.3 * x + 2.3 * z).sin()
    };
    let (start, dir) = (Vec2::new(12.0, -40.0), heading_forward(0.7));
    let mut track = SeaTrack::default();
    track.fill(&sea, start, dir, (-SLOPE_BASE, 20.0), TRACK_STEP);
    let mut worst = 0.0f32;
    for k in 0..2000 {
        let d = -SLOPE_BASE + k as f32 * 0.0107;
        let p = start - dir * d;
        worst = worst.max((track.at(d) - sea(p.x, p.y)).abs());
    }
    assert!(worst < 0.005, "{worst} m");
}
