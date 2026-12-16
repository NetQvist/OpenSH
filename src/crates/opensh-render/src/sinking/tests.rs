use super::*;

fn hull() -> HullBox {
    HullBox {
        centre: Vec3::ZERO,
        length: 120.0,
        beam: 16.0,
        draught: 7.0,
        freeboard: 5.0,
    }
}

fn ship(loss: Option<ShipLoss>, t: f32, pose: Mat4) -> ShipVisual<'static> {
    ShipVisual {
        pose,
        hull: hull(),
        velocity: Vec3::ZERO,
        loss,
        since_loss: t,
        damaged_for: t + 60.0,
        break_z: 5.0,
        fires: &[],
        oil: 0.3,
        seed: 7,
    }
}

#[test]
fn whole_ship_parts_follow_the_pose() {
    let pose = Mat4::from_translation(Vec3::new(10.0, -2.0, 3.0));
    let s = ship(Some(ShipLoss::Founder), 30.0, pose);
    assert!(!s.is_broken());
    assert_eq!(s.part_pose(-40.0), pose);
    assert_eq!(s.half_poses().fore, pose);
}

/// Corners of a half's box in the render frame.
fn half_corners(s: &ShipVisual<'_>, half: HullHalf) -> Vec<Vec3> {
    let (bow, stern) = s.hull.ends();
    let (z0, z1) = match half {
        HullHalf::Fore => (bow, s.break_z),
        HullHalf::Aft => (s.break_z, stern),
    };
    let m = s.half_poses().of(half);
    s.hull
        .corners(z0, z1)
        .iter()
        .map(|&c| m.transform_point3(c))
        .collect()
}

/// Roll of a half's deck normal from upright about its long axis (degrees, so a trim
/// does not count as heel) and the tilt of its long axis from level (degrees).
fn heel_and_trim(s: &ShipVisual<'_>, half: HullHalf) -> (f32, f32) {
    let m = s.half_poses().of(half);
    let up = m.transform_vector3(Vec3::Y);
    let fwd = m.transform_vector3(Vec3::NEG_Z).normalize();
    // Upright for a hull along `fwd`: world up with the trim taken out.
    let upright = (Vec3::Y - fwd * fwd.y).normalize();
    (
        up.angle_between(upright).to_degrees(),
        fwd.y.clamp(-1.0, 1.0).asin().to_degrees().abs(),
    )
}

#[test]
fn broken_halves_follow_the_observed_break_up() {
    for seed in [7, 8, 11, 12] {
        let at = |t: f32| ShipVisual {
            seed,
            ..ship(Some(ShipLoss::BreakInTwo), t, Mat4::IDENTITY)
        };
        let s = at(0.0);
        assert!(s.is_broken());
        assert_eq!(s.half_of(-30.0), HullHalf::Fore);
        assert_eq!(s.half_of(30.0), HullHalf::Aft);
        // At the moment of the break the halves are still in place.
        assert!(s.half_poses().fore.abs_diff_eq(Mat4::IDENTITY, 1e-5));
        assert!(s.half_poses().aft.abs_diff_eq(Mat4::IDENTITY, 1e-5));
        let cap = s.capsizing_half();
        let steep = if cap == HullHalf::Fore {
            HullHalf::Aft
        } else {
            HullHalf::Fore
        };
        // 16 s: both lie over, rolled to opposite sides, both still afloat.
        let s = at(16.0);
        let side = |h| s.half_poses().of(h).transform_vector3(Vec3::Y).x;
        assert!(
            side(HullHalf::Fore) * side(HullHalf::Aft) < 0.0,
            "seed {seed}"
        );
        for h in [HullHalf::Fore, HullHalf::Aft] {
            let (heel, _) = heel_and_trim(&s, h);
            assert!(
                (20.0..60.0).contains(&heel),
                "seed {seed} {h:?} heel {heel}"
            );
            assert!(half_corners(&s, h).iter().any(|c| c.y > 2.0));
        }
        // 23 s: one stands steep, the other shows its underside.
        let s = at(23.0);
        let (_, trim) = heel_and_trim(&s, steep);
        let (heel, _) = heel_and_trim(&s, cap);
        assert!(trim > 30.0, "seed {seed} trim {trim}");
        assert!(heel > 100.0, "seed {seed} heel {heel}");
        // 36 s: only the overturned half shows, keel up.
        let s = at(36.0);
        assert!(
            half_corners(&s, steep).iter().all(|c| c.y < 0.0),
            "seed {seed}"
        );
        let (heel, _) = heel_and_trim(&s, cap);
        assert!(heel > 160.0, "seed {seed} heel {heel}");
        assert!(
            half_corners(&s, cap).iter().any(|c| c.y > 2.0),
            "seed {seed}"
        );
        // 40 s: it still stands high, one end well out of the water.
        let s = at(40.0);
        let top = half_corners(&s, cap)
            .iter()
            .map(|c| c.y)
            .fold(f32::MIN, f32::max);
        assert!(top > 12.0, "seed {seed} top {top}");
        // By the end of the break-up both are under.
        let s = at(breakup::GONE_TIME);
        for h in [HullHalf::Fore, HullHalf::Aft] {
            assert!(
                half_corners(&s, h).iter().all(|c| c.y < 0.0),
                "seed {seed} {h:?}"
            );
        }
        // The halves part along the hull.
        let s = at(10.0);
        let f = s
            .half_poses()
            .fore
            .transform_point3(Vec3::new(0.0, 0.0, 5.0));
        let a = s
            .half_poses()
            .aft
            .transform_point3(Vec3::new(0.0, 0.0, 5.0));
        assert!(a.z - f.z > 2.0, "{f} {a}");
    }
    // Both choices of the capsizing half occur.
    let caps: Vec<HullHalf> = (0..16)
        .map(|seed| {
            ShipVisual {
                seed,
                ..ship(Some(ShipLoss::BreakInTwo), 0.0, Mat4::IDENTITY)
            }
            .capsizing_half()
        })
        .collect();
    assert!(caps.contains(&HullHalf::Fore) && caps.contains(&HullHalf::Aft));
}

#[test]
fn footprint_of_a_level_and_a_plunging_hull() {
    let h = hull();
    let c = h.corners(-60.0, 60.0);
    let (centre, axis, hl, hw) = waterline_footprint(Mat4::IDENTITY, &c, 0.0).unwrap();
    assert!(centre.length() < 1e-3);
    assert!((axis - Vec2::new(0.0, -1.0)).length() < 1e-5);
    assert!((hl - 60.0).abs() < 1e-3 && (hw - 8.0).abs() < 1e-3);
    // Bow down 40°: only a short piece of the hull crosses the surface.
    let plunge = Mat4::from_rotation_x(-40f32.to_radians());
    let (_, _, hl, _) = waterline_footprint(plunge, &c, 0.0).unwrap();
    assert!(hl < 15.0, "{hl}");
    // Deep below: no footprint.
    let deep = Mat4::from_translation(Vec3::new(0.0, -50.0, 0.0));
    assert!(waterline_footprint(deep, &c, 0.0).is_none());
}

/// The fire sources among a frame's ship particles: (position, big).
fn fires_of(d: &Derived) -> Vec<(Vec3, bool)> {
    d.particles
        .iter()
        .filter_map(|p| match *p {
            ShipParticles::Fire { position, big, .. } => Some((position, big)),
            _ => None,
        })
        .collect()
}

#[test]
fn derived_effects_follow_the_state() {
    let fires = [FireSpot {
        position: Vec3::new(0.0, 3.0, -20.0),
        size: 6.0,
        intensity: 1.0,
        big: true,
    }];
    let afloat = ShipVisual {
        fires: &fires,
        ..ship(None, 0.0, Mat4::IDENTITY)
    };
    let st = ShipsState::from_frame(&ShipsFrame {
        time: 3.0,
        wind: Vec3::new(8.0, 0.0, 0.0),
        ships: &[afloat],
    });
    let d = derive(&st, 0.0, Vec3::new(0.0, 10.0, 200.0));
    assert_eq!(fires_of(&d).len(), 1);
    assert!(fires_of(&d)[0].1, "a big fire");
    assert!(d.smoke.is_empty());
    assert_eq!(d.lights.len(), 1);
    assert!(d.patches.iter().any(|p| p.kind == PatchKind::Oil));
    assert!(!d.patches.iter().any(|p| p.kind == PatchKind::Waterline));
    // The fire and the slick's oil spots, fed while she floats.
    assert!(matches!(
        d.particles[..],
        [ShipParticles::Fire { .. }, ShipParticles::OilSpots { fed, .. }] if fed == f32::INFINITY
    ));
    // Sinking, the fire just under: it burns on at the waterline; far under it is
    // out; foam rings the waterline.
    let sinking_at = |y: f32| {
        let s = ShipVisual {
            fires: &fires,
            ..ship(
                Some(ShipLoss::Founder),
                200.0,
                Mat4::from_translation(Vec3::Y * y),
            )
        };
        let st = ShipsState::from_frame(&ShipsFrame {
            time: 3.0,
            wind: Vec3::ZERO,
            ships: &[s],
        });
        derive(&st, 0.0, Vec3::ZERO)
    };
    let deep_fire = sinking_at(-12.0);
    assert!(fires_of(&deep_fire).is_empty() && deep_fire.lights.is_empty());
    assert!(
        fires_of(&sinking_at(-7.0)).is_empty(),
        "out a few metres under"
    );
    // A tanker's fire gone under feeds no burning oil at the hull either.
    let tanker = ShipVisual {
        fires: &fires,
        oil: 1.0,
        damaged_for: 300.0,
        ..ship(
            Some(ShipLoss::Founder),
            200.0,
            Mat4::from_translation(Vec3::Y * -12.0),
        )
    };
    let d = derive(
        &ShipsState::from_frame(&ShipsFrame {
            time: 3.0,
            wind: Vec3::ZERO,
            ships: &[tanker],
        }),
        0.0,
        Vec3::ZERO,
    );
    assert!(fires_of(&d).is_empty() && d.lights.is_empty());
    assert!(
        !d.particles
            .iter()
            .any(|p| matches!(p, ShipParticles::OilFire { .. }))
    );
    let d = sinking_at(-4.0);
    assert_eq!(fires_of(&d).len(), 1);
    assert!((fires_of(&d)[0].0.y - 0.3).abs() < 1e-4);
    assert!(d.patches.iter().any(|p| p.kind == PatchKind::Waterline));
    assert!(
        d.particles
            .iter()
            .any(|p| matches!(p, ShipParticles::Bubbles { .. }))
    );
    // Far under: a boil fading with depth.
    let deep = |y: f32| {
        let s = ship(
            Some(ShipLoss::Founder),
            300.0,
            Mat4::from_translation(Vec3::Y * y),
        );
        let st = ShipsState::from_frame(&ShipsFrame {
            time: 0.0,
            wind: Vec3::ZERO,
            ships: &[s],
        });
        derive(&st, 0.0, Vec3::ZERO)
            .patches
            .iter()
            .find(|p| p.kind == PatchKind::Boil)
            .map_or(0.0, |p| p.strength)
    };
    assert!(deep(-10.0) > deep(-30.0) && deep(-30.0) > 0.0 && deep(-200.0) == 0.0);
}

#[test]
fn debris_appears_and_drifts() {
    let s = ship(Some(ShipLoss::Founder), 300.0, Mat4::IDENTITY);
    let wind = Vec3::new(10.0, 0.0, 0.0);
    let a = s.debris(&DebrisSetup::new(12, 40, wind, 5.0, 0.0));
    assert!(a.len() > 30, "{}", a.len());
    assert!(a.iter().all(|p| p.kind < 12 && p.transform.is_finite()));
    assert_eq!(a, s.debris(&DebrisSetup::new(12, 40, wind, 5.0, 0.0)));
    let mean_x = a.iter().map(|p| p.transform.w_axis.x).sum::<f32>() / a.len() as f32;
    assert!(mean_x > 20.0, "{mean_x}");
    // Afloat and undamaged: none.
    let intact = ShipVisual {
        damaged_for: 0.0,
        ..ship(None, 0.0, Mat4::IDENTITY)
    };
    assert!(
        intact
            .debris(&DebrisSetup::new(12, 40, wind, 5.0, 0.0))
            .is_empty()
    );
    assert!(
        s.debris(&DebrisSetup::new(0, 40, wind, 5.0, 0.0))
            .is_empty()
    );
}

#[test]
fn debris_flies_lands_and_floats_at_sea_level() {
    // The render origin is a camera 60 m up: the sea is at y = −60.
    let level = -60.0;
    let pose = Mat4::from_translation(Vec3::new(0.0, level, 0.0));
    let wind = Vec3::new(5.0, 0.0, 0.0);
    let at = |since_hit: f32, since_loss: f32| {
        let s = ShipVisual {
            damaged_for: since_hit,
            since_loss,
            ..ship(Some(ShipLoss::BreakInTwo), since_loss, pose)
        };
        s.debris(&DebrisSetup::new(12, 48, wind, 3.0, level))
    };
    // Right after the hit, pieces are in the air above the deck, none below the sea.
    let early = at(1.2, 0.0);
    assert!(!early.is_empty());
    assert!(early.iter().all(|p| p.transform.w_axis.y >= level - 1e-3));
    assert!(early.iter().any(|p| p.transform.w_axis.y > level + 10.0));
    // A minute on, every piece floats low at the sea's mean level (waves are added by
    // the caller), spread out around the ship, not in a row.
    let late = at(120.0, 60.0);
    assert!(late.len() > 20, "{}", late.len());
    for p in &late {
        let y = p.transform.w_axis.y;
        assert!((y - (level - DEBRIS_FLOAT)).abs() < 0.01, "{y}");
    }
    let xs: Vec<f32> = late.iter().map(|p| p.transform.w_axis.x).collect();
    let zs: Vec<f32> = late.iter().map(|p| p.transform.w_axis.z).collect();
    let spread = |v: &[f32]| {
        let m = v.iter().sum::<f32>() / v.len() as f32;
        (v.iter().map(|x| (x - m).powi(2)).sum::<f32>() / v.len() as f32).sqrt()
    };
    assert!(
        spread(&xs) > 5.0 && spread(&zs) > 5.0,
        "{} {}",
        spread(&xs),
        spread(&zs)
    );
    // Long after, waterlogged pieces have sunk out of sight.
    assert!(at(3600.0, 3600.0).is_empty());
}

#[test]
fn debris_does_not_follow_the_render_origin_height() {
    // The same ship seen from two camera heights: the pieces move with the frame
    // exactly (their world height is the same), whatever the eye's height.
    let s = |dy: f32| {
        let pose = Mat4::from_translation(Vec3::new(0.0, -dy, 0.0));
        ship(Some(ShipLoss::Founder), 30.0, pose).debris(&DebrisSetup::new(
            12,
            40,
            Vec3::X,
            2.0,
            -dy,
        ))
    };
    let (low, high) = (s(5.0), s(400.0));
    assert_eq!(low.len(), high.len());
    for (a, b) in low.iter().zip(&high) {
        let d = a.transform.w_axis - b.transform.w_axis;
        assert!(
            (d.y - 395.0).abs() < 1e-2 && d.x.abs() < 1e-3 && d.z.abs() < 1e-3,
            "{d}"
        );
    }
}

#[test]
fn landed_debris_stays_where_it_was_released() {
    // A damaged ship steaming on and turning: the pieces thrown at the hit stay where
    // the hit was, not following (or circling with) the ship. (Seconds after the hit,
    // before pieces wash out along her waterline: those are left on her track.)
    let hit = Mat4::IDENTITY;
    let at = |pose: Mat4| {
        let s = ShipVisual {
            velocity: Vec3::new(0.0, 0.0, -4.0),
            damaged_for: 1.0,
            ..ship(None, 0.0, pose)
        };
        s.debris(&DebrisSetup {
            hit_pose: Some(hit),
            ..DebrisSetup::new(12, 40, Vec3::ZERO, 1.0, 0.0)
        })
    };
    let a = at(Mat4::from_translation(Vec3::new(0.0, 0.0, -240.0)));
    let b = at(Mat4::from_rotation_translation(
        Quat::from_rotation_y(2.0),
        Vec3::new(-150.0, 0.0, -300.0),
    ));
    assert!(!a.is_empty());
    for (p, q) in a.iter().zip(&b) {
        let d = (p.transform.w_axis - q.transform.w_axis).truncate();
        assert!(d.length() < 1e-3, "{d}");
        assert!(p.transform.w_axis.truncate().length() < 100.0);
    }
}

#[test]
fn fire_flicker_keeps_moving_after_weeks() {
    // Unchanged at small times.
    let t = 12.5f64;
    let plain = 0.85 + 0.1 * (7.3 * t as f32).sin() + 0.05 * (17.9 * t as f32 + 1.3).sin();
    let lit = fire_light(1.0, 1.0, t, 0.0);
    assert!((lit.x - FIRE_LIGHT_COLOR.x * FIRE_LIGHT * plain).abs() < 1e-4);
    // Three weeks in, every frame still flickers (a plain `f32` clock steps by 0.125 s)
    // and the wrap is a whole number of cycles.
    let weeks = 3.0 * 7.0 * 86_400.0;
    let frames: Vec<f32> = (0..8)
        .map(|i| fire_light(1.0, 1.0, weeks + f64::from(i) / 60.0, 0.3).x)
        .collect();
    assert!(frames.windows(2).all(|w| w[0] != w[1]), "{frames:?}");
    let k = (weeks / TONE_PERIOD).floor();
    let a = fire_light(1.0, 1.0, 5.0, 0.3).x;
    let b = fire_light(1.0, 1.0, 5.0 + k * TONE_PERIOD, 0.3).x;
    assert!((a - b).abs() < 1e-3 * a, "{a} {b}");
    let c = (1.3 * tone_clock(TONE_PERIOD - 1e-9)).cos();
    assert!((c - 1.0).abs() < 1e-4, "the bob's 1.3 tone wraps whole");
}

#[test]
fn bad_ships_are_dropped() {
    let mut bad = ship(None, 0.0, Mat4::IDENTITY);
    bad.hull.length = f32::NAN;
    let good = ship(None, 0.0, Mat4::IDENTITY);
    let st = ShipsState::from_frame(&ShipsFrame {
        time: f64::NAN,
        wind: Vec3::NAN,
        ships: &[bad, good],
    });
    assert_eq!(st.ships.len(), 1);
    assert_eq!(st.time, 0.0);
    assert_eq!(st.wind, Vec3::ZERO);
}
