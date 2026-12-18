//! The wake model's physics (`documentation/rendering/effects/wake-physics.md`, "What this
//! means for OpenSH"): the turn's sweep on the outside of the hull's track, the Kelvin
//! pattern's bend and arms, the calm band, the submerged band's depth and the feather's
//! spray.
use super::*;
use crate::effects::TrailPoint;

/// A hull with no data strip of the boat's size.
fn boat(speed: f32) -> OwnedWake {
    OwnedWake {
        position: Vec3::ZERO,
        heading: 0.0,
        speed,
        beam: 6.2,
        length: 67.0,
        kind: WakeKind::Hull,
        hull_strip: None,
        bow_spray: None,
        run: 0.0,
        trail: Vec::new(),
    }
}

/// `boat(speed)` on a steady circle of centre-path radius `speed / |rate|` round the
/// origin, turning at `rate` (rad/s, positive: the centre of the turn on the hull's `side`,
/// `(−forward.z, forward.x)`), with `seconds` of history sampled every second.
fn circling(speed: f32, rate: f32, seconds: u32) -> OwnedWake {
    let radius = speed / rate.abs();
    let at = |t: f32| {
        let heading = rate * t;
        let fwd = heading_forward(heading);
        let side = Vec2::new(-fwd.y, fwd.x);
        (-side * (radius * rate.signum()), heading)
    };
    let (now, heading) = at(seconds as f32);
    // (The circle runs the way the hull heads.)
    let ahead = (at(seconds as f32 + 0.01).0 - now) / 0.01;
    assert!((ahead - heading_forward(heading) * speed).length() < 0.05);
    OwnedWake {
        position: Vec3::new(now.x, 0.0, now.y),
        heading,
        trail: (1..=seconds)
            .map(|age| {
                let (p, h) = at((seconds - age) as f32);
                TrailPoint {
                    position: p,
                    age: age as f32,
                    heading: h,
                }
            })
            .collect(),
        ..boat(speed)
    }
}

#[test]
fn a_turn_sweeps_the_band_outward_from_the_hulls_track() {
    // A hard turn at standard (8 m/s on 133 m; the sim's Type VIIC turns on 127–133 m).
    // The stern, two thirds of the length behind the pivot, runs outside the pivot's
    // circle by the after body's swept width `Δ = R − √(R² − x_s²) ≈ x_s² κ / 2`: the band
    // reaches from the hull's own track's inner edge (as wide as a straight band) to Δ
    // beyond its outer one (`wake-physics.md`, section 5 and "What this means for
    // OpenSH", 2).
    for rate in [0.06f32, -0.06] {
        let w = circling(8.0, rate, 90);
        let mut scratch = TrailScratch::default();
        let (u, _) = pack(
            std::slice::from_ref(&w),
            Vec3::ZERO,
            0.0,
            WakeLook::default(),
            &mut scratch,
        );
        let radius = 8.0 / rate.abs();
        // The stern half a length astern of the centre: its circle.
        let stern = (radius * radius + 33.5 * 33.5).sqrt();
        let xs = 2.0 / 3.0 * 67.0;
        let pivot = (stern * stern - xs * xs).sqrt();
        let swept = swept_width(67.0, 1.0 / stern);
        assert!((swept - (stern - pivot)).abs() < 1e-3);
        let mut checked = 0;
        for (k, c) in scratch.curve.iter().enumerate() {
            if !(10.0..40.0).contains(&c.age) || c.dist < 0.25 * w.length {
                continue;
            }
            let p = u.points[k];
            let r = Vec2::new(p[0], p[1]).length();
            let own = trail_half_width(&w, c.age, c.dist, c.speed);
            let (inner, outer) = (r - p[2], r + p[2]);
            assert!(
                (inner - (pivot - own)).abs() < 0.1 * swept + 0.3,
                "{rate}: inner edge {inner:.1} m, the track's {:.1} m",
                pivot - own
            );
            assert!(
                (outer - (pivot + swept + own)).abs() < 0.1 * swept + 0.3,
                "{rate}: outer edge {outer:.1} m, {:.1} m expected",
                pivot + swept + own
            );
            // Within three beams each side, the sweep included.
            assert!(p[2] < 3.0 * w.beam, "{} m", p[2]);
            checked += 1;
        }
        assert!(checked > 3, "{checked} points checked");
        // The Kelvin pattern bends towards the turn's centre: positive towards `side`.
        let bend = u.kelvin[0][0];
        assert!(
            (bend * stern * rate.signum() - 1.0).abs() < 0.15,
            "{rate}: bend {bend}, 1/{stern:.0} m expected"
        );
    }
    // Straight: no sweep, no bend.
    let w = boat(8.0);
    let (u, _) = pack(
        std::slice::from_ref(&w),
        Vec3::ZERO,
        0.0,
        WakeLook::default(),
        &mut TrailScratch::default(),
    );
    assert_eq!(u.kelvin[0][0], 0.0);
}

#[test]
fn the_kelvin_arms_narrow_above_froude_0_49() {
    // The wedge's 19.47° up to `Fr` 0.49, Rabaud and Moisy's angle above: a 100 m escort
    // at 35 kn 18.2° (`wake-physics.md`, section 1), about 11° at `Fr` 1.
    let deg = |t: f32| t.atan().to_degrees();
    assert!((deg(kelvin_arm(8.0, 67.0)) - 19.47).abs() < 0.01);
    assert!((deg(kelvin_arm(35.0 * 0.5144, 100.0)) - 18.2).abs() < 0.2);
    let one = (G * 50.0).sqrt();
    assert!((deg(kelvin_arm(one, 50.0)) - 11.24).abs() < 0.1);
    let mut last = KELVIN_TAN;
    for i in 1..60 {
        let t = kelvin_arm(0.5 * i as f32, 20.0);
        assert!(t <= last + 1e-6 && t > 0.0);
        last = t;
    }
}

/// `w` with `seconds` of straight history behind it, sampled every 5 s.
fn with_history(mut w: OwnedWake, seconds: u32) -> OwnedWake {
    let back = -heading_forward(w.heading);
    let at = Vec2::new(w.position.x, w.position.z);
    w.trail = (1..=seconds / 5)
        .map(|i| {
            let age = 5.0 * i as f32;
            TrailPoint {
                position: at + back * (w.speed * age),
                age,
                heading: w.heading,
            }
        })
        .collect();
    w
}

#[test]
fn the_calm_band_outlives_the_foam_and_fades_with_the_wind() {
    // Light wind: minutes long, three times its fading time.
    let light = CalmBand::in_wind(2.0);
    assert_eq!((light.decay, light.life, light.share), (300.0, 600.0, 1.0));
    let w = boat(6.0);
    assert!(light.at(&w, 0.0, 6.0) > 0.99);
    assert!((light.at(&w, 300.0, 6.0) - (-1.0f32).exp()).abs() < 1e-3);
    assert_eq!(light.at(&w, 600.0, 6.0), 0.0);
    // Stronger wind: shorter; a rough sea (Beaufort 6 and up): none.
    let fresh = CalmBand::in_wind(8.0);
    assert!(fresh.decay < 0.5 * light.decay && fresh.life < light.life);
    assert!(fresh.at(&w, 120.0, 6.0) < light.at(&w, 120.0, 6.0));
    let rough = CalmBand::in_wind(14.0);
    assert_eq!(rough.at(&w, 10.0, 6.0), 0.0);
    assert_eq!(rough.kept(&w), 0.0);
    // A surface hull's under way only.
    assert_eq!(light.at(&w, 10.0, 0.2), 0.0);
    let sub = OwnedWake {
        kind: WakeKind::Submerged { depth: 1.0 },
        ..boat(6.0)
    };
    assert_eq!(light.at(&sub, 10.0, 6.0), 0.0);

    // Packed: the band reaches past the foam's end, in chunks marked foam-free, and is not
    // there with the band off or in a rough sea.
    let w = with_history(boat(6.0), 600);
    let foam_life = lifetime(&w);
    let packed = |calm_wind: Option<f32>| {
        let mut scratch = TrailScratch::default();
        let look = WakeLook {
            kelvin: false,
            calm_wind,
        };
        let (u, _) = pack(
            std::slice::from_ref(&w),
            Vec3::ZERO,
            0.0,
            look,
            &mut scratch,
        );
        let n = u.wakes[2][3] as usize;
        let ages: Vec<f32> = scratch.curve.iter().map(|c| c.age).collect();
        (u, n, ages)
    };
    let (u, n, ages) = packed(Some(2.0));
    let oldest = ages[n - 1];
    assert!(oldest > 500.0, "kept {oldest} s, foam {foam_life} s");
    let calm = |u: &WakeUniforms, k: usize| u.calm[k / 4][k % 4];
    // (Out over the last 30 % of its life.)
    let past = (0..n)
        .filter(|&k| ages[k] > foam_life + 10.0 && ages[k] < 0.7 * light.life)
        .collect::<Vec<_>>();
    assert!(!past.is_empty());
    for &k in &past {
        assert!(
            calm(&u, k) > 0.2 && u.points[k][3] == 0.0,
            "{} s: calm {}, foam {}",
            ages[k],
            calm(&u, k),
            u.points[k][3]
        );
    }
    let foam_free = u.chunks.iter().filter(|c| c[3] < 0.0).count();
    assert!(foam_free > 0, "no foam-free chunk");
    // The foam's points keep the foam's own budget (never fewer than with the band off).
    let (off, n_off, ages_off) = packed(None);
    assert!(ages_off[n_off - 1] <= foam_life + 1e-3);
    assert!((0..n_off).all(|k| calm(&off, k) == 0.0));
    assert!(off.chunks.iter().all(|c| c[3] >= 0.0));
    let foam_points = ages.iter().take(n).filter(|&&a| a <= foam_life).count();
    assert!(
        foam_points + 8 >= n_off,
        "{foam_points} foam points, {n_off} without the band"
    );
    let (_, n_rough, ages_rough) = packed(Some(14.0));
    assert!(ages_rough[n_rough - 1] <= foam_life + 1e-3);
}

#[test]
fn a_submerged_hull_leaves_a_band_only_near_the_surface() {
    // A hull awash or with its tower cutting the water still lays a pale band; at
    // periscope depth (the reference point some 10 m down) none: the masts' feathers alone
    // make the wake (`wake-physics.md`, section 4 and "What this means for OpenSH", 5).
    assert_eq!(submerged_share(1.0), 1.0);
    assert!((submerged_share(4.5) - 0.5).abs() < 1e-3);
    assert_eq!(submerged_share(6.0), 0.0);
    let at = |depth: f32| {
        let w = OwnedWake {
            kind: WakeKind::Submerged { depth },
            ..boat(3.0)
        };
        trail_intensity(&w, 5.0, 3.0, 0.0)
    };
    assert!(at(1.0) > 0.0);
    assert_eq!(at(10.0), 0.0);
}

#[test]
fn a_feathers_spray_rises_to_the_speed_head() {
    // A periscope's 2 m feather: the water runs up its face to `U²/2g` (0.46 m at 3 m/s,
    // 0.9 m at 4.1 m/s) and sheds as spray (`wake-physics.md`, section 4); a hull's stem
    // keeps its lower share.
    let flat = |_: f32, _: f32| 0.0;
    let top = |w: &OwnedWake| {
        wash_groups(std::slice::from_ref(w), 100.0, 1.0, Vec3::ZERO, &flat)
            .iter()
            .flatten()
            .filter(|p| p.opacity > 0.01)
            .map(|p| p.pos.y)
            .fold(0.0f32, f32::max)
    };
    for speed in [3.0f32, 4.1] {
        let feather = OwnedWake {
            length: 2.0,
            beam: 0.4,
            ..boat(speed)
        };
        let head = speed * speed / (2.0 * G);
        let high = top(&feather);
        assert!(
            high > 0.6 * head && high <= head + 1e-3,
            "{speed} m/s: {high} m, head {head} m"
        );
    }
}

#[test]
fn the_calm_band_never_costs_a_wake_its_foam() {
    // A convoy of 32 ships with ten minutes of track each: with the band every wake is
    // still packed (the band yields the point budget to the farther wakes' foam), the
    // nearest with its band.
    let wakes: Vec<OwnedWake> = (0..32)
        .map(|i| {
            let mut w = boat(6.0);
            w.position = Vec3::new(150.0 * (i % 8) as f32, 0.0, 400.0 * (i / 8) as f32);
            with_history(w, 600)
        })
        .collect();
    let packed = |calm_wind: Option<f32>| {
        let look = WakeLook {
            kelvin: true,
            calm_wind,
        };
        pack(&wakes, Vec3::ZERO, 0.0, look, &mut TrailScratch::default())
    };
    let (_, without) = packed(None);
    let (u, with) = packed(Some(2.0));
    assert_eq!((without, with), (32, 32));
    let first_n = u.wakes[2][3] as usize;
    assert!(
        (0..first_n).any(|k| u.calm[k / 4][k % 4] > 0.0),
        "the nearest has no band"
    );
    let used: usize = (0..32).map(|i| u.wakes[4 * i + 2][3] as usize).sum();
    assert!(used <= MAX_WAKE_POINTS, "{used}");
}
