use super::*;

fn screw(depth: f32, rpm: f32) -> ScrewVisual {
    ScrewVisual {
        hub: Vec3::new(0.0, -depth, 0.0),
        axis: Vec3::NEG_Z,
        radius: 1.0,
        velocity: Vec3::new(0.0, 0.0, -5.0),
        rpm,
        load: 0.3,
        throttle: 0.5,
        seed: 7,
    }
}

fn state(s: ScrewVisual, time: f64) -> ScrewsState {
    ScrewsState {
        time,
        screws: vec![s],
        wash: None,
    }
}

/// A wash like the data's (two bitmaps: 20/s and 10/s, 2 s lives, growing, rising).
fn wash() -> PropWash {
    let bitmap = |rate: f32| WashBitmap {
        rate,
        life: 2.0,
        life_variation: 0.01,
        size: 0.27,
        size_variation: 0.05,
        size_curve: vec![
            Vec2::new(0.0, 1.0),
            Vec2::new(0.7, 2.5),
            Vec2::new(1.0, 1.5),
        ],
        opacity: 0.4,
        opacity_variation: 0.1,
        opacity_curve: vec![Vec2::new(0.0, 1.0), Vec2::new(1.0, 0.0)],
        colour: Vec3::new(0.4, 0.6, 0.7),
        velocity: Vec3::new(0.0, 0.2, 0.0),
        weight: -0.1,
        spin_variation: 1.0,
    };
    PropWash {
        bitmaps: vec![bitmap(20.0), bitmap(10.0)],
        fade: None,
    }
    .sanitized()
}

fn data_state(screws: Vec<ScrewVisual>, time: f64) -> ScrewsState {
    ScrewsState {
        time,
        screws,
        wash: Some(wash()),
    }
}

fn count(d: &Derived) -> usize {
    d.groups.iter().map(Vec::len).sum()
}

#[test]
fn curves_interpolate_between_keys() {
    let k = [
        Vec2::new(0.0, 1.0),
        Vec2::new(0.5, 3.0),
        Vec2::new(1.0, 2.0),
    ];
    assert_eq!(curve_at(&k, 0.25), 2.0);
    assert_eq!(curve_at(&k, 0.75), 2.5);
    assert_eq!(curve_at(&k, 2.0), 2.0);
    assert_eq!(curve_at(&k, -1.0), 1.0);
    assert_eq!(curve_at(&[], 0.5), 1.0);
}

#[test]
fn data_wash_comes_from_each_propeller_with_the_data_look() {
    // Two screws 2.4 m apart at 12 m, the ship going to −z at 2.5 m/s.
    let port = ScrewVisual {
        hub: Vec3::new(-1.2, -12.0, 0.0),
        velocity: Vec3::new(0.0, 0.0, -2.5),
        throttle: 1.0,
        ..screw(12.0, 200.0)
    };
    let starboard = ScrewVisual {
        hub: Vec3::new(1.2, -12.0, 0.0),
        seed: 8,
        ..port
    };
    let d = derive(
        &data_state(vec![port, starboard], 50.0),
        1.0,
        Vec3::ZERO,
        &flat,
    );
    assert_eq!(d.groups.len(), 2, "one group per propeller");
    for (g, hub) in d.groups.iter().zip([port.hub, starboard.hub]) {
        // At 12 m the data's wash is as dense as at the surface: about rate × life,
        // each particle drawn as WASH_SPLIT fainter sprites.
        let split = WASH_SPLIT as usize;
        assert!(g.len() > 45 * split && g.len() <= 62 * split, "{}", g.len());
        let mean = g.iter().map(|p| p.pos).sum::<Vec3>() / g.len() as f32;
        assert!((mean.x - hub.x).abs() < 1.0, "around its own hub: {mean}");
        assert!(mean.z > hub.z + 1.0, "left behind the screw: {mean}");
        assert!(
            g.iter().all(|p| p.pos.z > hub.z - 1.5),
            "none ahead of the disc"
        );
        assert!(mean.y > hub.y, "rising: {mean}");
        assert!(g.iter().all(|p| p.albedo == Vec3::new(0.4, 0.6, 0.7)));
        assert!(
            g.iter()
                .all(|p| p.opacity <= 0.5 * WASH_DATA_OPACITY / WASH_SPLIT && p.size <= 0.81)
        );
        // Together the data's particles' cover, drawn fainter (`WASH_DATA_OPACITY`).
        let cover: f32 = g.iter().map(|p| p.opacity).sum::<f32>() / WASH_DATA_OPACITY;
        assert!(cover > 45.0 * 0.4 * 0.2 && cover < 62.0 * 0.5, "{cover}");
        let layers: Vec<SpriteLayer> = g.iter().map(|p| p.layer).collect();
        assert!(layers.contains(&SpriteLayer::WashA) && layers.contains(&SpriteLayer::WashB));
    }
}

#[test]
fn data_wash_stays_close_behind_the_screw() {
    // A screw turning hard on a boat at rest: no jet push, so the cloud is the disc,
    // its widening and the bubbles' rise (the data's bitmaps carry no aft velocity).
    let s = ScrewVisual {
        velocity: Vec3::ZERO,
        throttle: 1.0,
        load: 1.0,
        ..screw(12.0, 400.0)
    };
    let d = derive(&data_state(vec![s], 30.0), 1.0, Vec3::ZERO, &flat);
    let g = &d.groups[0];
    assert!(g.len() > 40, "{}", g.len());
    for p in g {
        let off = p.pos - s.hub;
        assert!(off.z.abs() < 1e-3, "not pushed aft: {off}");
        assert!(Vec2::new(off.x, off.z).length() < 1.5 * s.radius, "{off}");
    }
    // Under way the cloud trails by the boat's speed over the life
    let moving = ScrewVisual {
        velocity: Vec3::new(0.0, 0.0, -3.5),
        ..s
    };
    let d = derive(&data_state(vec![moving], 30.0), 1.0, Vec3::ZERO, &flat);
    let far = d.groups[0].iter().map(|p| p.pos.z).fold(f32::MIN, f32::max);
    // (and as far again as the slipstream carries it at full throttle).
    assert!(
        far > 3.5 * 2.02 * 0.9 && far < 3.5 * (2.02 + 1.5 * 1.2),
        "{far}"
    );
}

#[test]
fn data_wash_follows_the_throttle_and_stops_with_the_screw() {
    let at = |throttle: f32, rpm: f32| {
        let s = ScrewVisual {
            throttle,
            ..screw(12.0, rpm)
        };
        count(&derive(&data_state(vec![s], 40.0), 1.0, Vec3::ZERO, &flat))
    };
    let (full, quarter) = (at(1.0, 200.0), at(0.25, 50.0));
    assert!(quarter > 0 && 3 * quarter < 2 * full, "{quarter} {full}");
    assert_eq!(at(0.0, 0.0), 0, "stopped: no wash");
    assert_eq!(at(1.0, 0.0), 0, "a screw not turning makes none");
    // The births stay put while the throttle changes: a thinner wash is a subset.
    let s = |throttle| ScrewVisual {
        throttle,
        ..screw(12.0, 200.0)
    };
    let thin = derive(&data_state(vec![s(0.3)], 40.0), 1.0, Vec3::ZERO, &flat);
    let thick = derive(&data_state(vec![s(0.6)], 40.0), 1.0, Vec3::ZERO, &flat);
    assert!(
        thin.groups[0]
            .iter()
            .all(|p| thick.groups[0].iter().any(|q| q.pos == p.pos))
    );
}

#[test]
fn data_wash_fades_with_the_camera_distance_and_bad_bitmaps_go() {
    let mut st = data_state(
        vec![ScrewVisual {
            throttle: 1.0,
            ..screw(12.0, 200.0)
        }],
        40.0,
    );
    if let Some(w) = st.wash.as_mut() {
        w.fade = Some(WashFade {
            near: 10.0,
            far: 35.0,
            far_share: 0.0,
        });
    }
    let near = count(&derive(&st, 1.0, Vec3::new(0.0, -12.0, 5.0), &flat));
    let far = count(&derive(&st, 1.0, Vec3::new(0.0, -12.0, 60.0), &flat));
    assert!(near > 40 && far == 0, "{near} {far}");
    let bad = PropWash {
        bitmaps: vec![
            WashBitmap {
                rate: f32::NAN,
                ..wash().bitmaps[0].clone()
            },
            WashBitmap {
                life: 0.0,
                ..wash().bitmaps[0].clone()
            },
            wash().bitmaps[0].clone(),
        ],
        fade: Some(WashFade {
            near: 5.0,
            far: 5.0,
            far_share: 0.0,
        }),
    }
    .sanitized();
    assert_eq!(bad.bitmaps.len(), 1);
    assert!(bad.fade.is_none());
}

fn flat(_: f32, _: f32) -> f32 {
    0.0
}

#[test]
fn cavitation_falls_with_depth_and_rises_with_rpm_and_load() {
    let s = screw(2.0, 150.0);
    let shallow = strength(&s, 2.0).cavitation;
    let deep = strength(&s, 40.0).cavitation;
    assert!(shallow > 3.0 * deep && deep > 0.0, "{shallow} {deep}");
    assert!(strength(&screw(2.0, 40.0), 2.0).cavitation < shallow);
    let hard = ScrewVisual { load: 1.0, ..s };
    assert!(strength(&hard, 2.0).cavitation > shallow);
    assert_eq!(strength(&screw(2.0, 5.0), 2.0).cavitation, 0.0);
    // Only a shallow screw boils the surface.
    assert!(strength(&s, 2.0).churn > 0.1 && strength(&s, 20.0).churn < 0.01);
}

#[test]
fn trail_streams_aft_rises_and_stays_under_the_sea() {
    let s = screw(3.0, 150.0);
    let d = derive(&state(s, 100.0), 1.0, Vec3::new(0.0, 5.0, 30.0), &flat);
    assert_eq!(d.groups.len(), 1);
    let g = &d.groups[0];
    assert!(g.len() > 50, "{}", g.len());
    // The ship goes to −z; the wash and the old hub positions are behind it (+z).
    let far = g.iter().map(|p| p.pos.z).fold(f32::MIN, f32::max);
    assert!(far > 10.0, "{far}");
    assert!(
        g.iter()
            .filter(|p| p.layer != SpriteLayer::Spray)
            .all(|p| p.pos.y <= 0.0),
        "no bubble above the sea"
    );
    let top = g
        .iter()
        .filter(|p| p.layer != SpriteLayer::Spray)
        .map(|p| p.pos.y)
        .fold(f32::MIN, f32::max);
    assert!(top > -2.5, "bubbles rise: {top}");
}

#[test]
fn backing_sends_the_wash_forward() {
    let back = screw(3.0, -150.0);
    let d = derive(&state(back, 50.0), 1.0, Vec3::ZERO, &flat);
    // Axis −z, backing: the wash goes towards −z; with the ship still the cloud is ahead.
    let still = ScrewVisual {
        velocity: Vec3::ZERO,
        ..back
    };
    let d2 = derive(&state(still, 50.0), 1.0, Vec3::ZERO, &flat);
    assert!(!d.groups.is_empty());
    let mean = |g: &Vec<Particle>| g.iter().map(|p| p.pos.z).sum::<f32>() / g.len() as f32;
    assert!(mean(&d2.groups[0]) < -0.5, "{}", mean(&d2.groups[0]));
}

#[test]
fn shallow_screws_boil_deep_ones_do_not_and_off_is_empty() {
    let shallow = derive(&state(screw(1.5, 150.0), 3.0), 1.0, Vec3::ZERO, &flat);
    assert_eq!(shallow.patches.len(), 1);
    assert!(shallow.patches[0].strength > 0.2);
    assert!(shallow.patches[0].axis.y > 0.9, "foam stretches aft");
    let deep = derive(&state(screw(30.0, 150.0), 3.0), 1.0, Vec3::ZERO, &flat);
    assert!(deep.patches.is_empty());
    let off = derive(&state(screw(1.5, 0.0), 3.0), 1.0, Vec3::ZERO, &flat);
    assert!(off.groups.is_empty() && off.patches.is_empty());
}

#[test]
fn deterministic_and_density_scales() {
    let st = state(screw(2.0, 120.0), 77.3);
    let a = derive(&st, 1.0, Vec3::ZERO, &flat);
    let b = derive(&st, 1.0, Vec3::ZERO, &flat);
    let n = |d: &Derived| d.groups.iter().map(Vec::len).sum::<usize>();
    assert_eq!(n(&a), n(&b));
    assert_eq!(a.groups[0][5].pos, b.groups[0][5].pos);
    assert!(n(&derive(&st, 0.3, Vec3::ZERO, &flat)) < n(&a));
}

#[test]
fn bad_input_is_dropped() {
    let bad = ScrewVisual {
        rpm: f32::NAN,
        ..screw(2.0, 100.0)
    };
    let f = ScrewsFrame {
        time: f64::NAN,
        screws: &[bad, screw(2.0, 100.0)],
    };
    let s = ScrewsState::from_frame(&f);
    assert_eq!(s.screws.len(), 1);
    assert_eq!(s.time, 0.0);
}
