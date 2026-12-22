use super::*;
use opensh_assets::masts::{MastRaise, WaterlineMast};
use opensh_sim::Tick;

fn unit(id: u32, kind: UnitKind, speed: f64, y: f64) -> UnitView {
    UnitView {
        id: UnitId(id),
        kind,
        class: "G7e_TII".into(),
        position: DVec3::new(0.0, y, 0.0),
        speed,
        length: 60.0,
        beam: 8.0,
        ..UnitView::default()
    }
}

/// A steam class with the stock data's surface strip and an electric one without.
fn steam_and_electric() -> Vec<UnitClass> {
    use opensh_sim::weapons::{SurfaceWake, TorpedoParams};
    let class = |name: &str, surface_wake| UnitClass {
        name: name.into(),
        model: String::new(),
        params: ClassParams::Torpedo(TorpedoParams {
            surface_wake,
            ..TorpedoParams::default()
        }),
    };
    vec![
        class(
            "G7a_TI",
            Some(SurfaceWake {
                half_width: 1.5,
                time: 5.0,
                opacity: Some([2.0, 50.0]),
                depths: Some([0.0, 100.0]),
            }),
        ),
        class("G7e_TII", None),
    ]
}

#[test]
fn only_torpedo_classes_with_a_strip_in_the_data_lay_one() {
    let mut t = EffectsTracker::default();
    let steam = WakeKind::Bubbles {
        visibility: BUBBLE_TRACK,
        strip: Some(WakeStrip {
            half_width: 1.5,
            time: 5.0,
            opacity: Some([2.0, 50.0]),
        }),
    };
    let plain = WakeKind::Bubbles {
        visibility: BUBBLE_TRACK,
        strip: None,
    };
    // Before the classes are known: bubbles only.
    assert_eq!(t.torpedo_wake("G7a_TI", 3.0), plain);
    t.set_torpedo_classes(&steam_and_electric());
    assert_eq!(t.torpedo_wake("g7a_ti", 3.0), steam);
    assert_eq!(t.torpedo_wake("G7e_TII", 3.0), plain);
    // The data's depths 0 … 10 (0 to 100 m): laid at any running depth.
    assert_eq!(t.torpedo_wake("G7a_TI", 12.0), steam);
    assert_eq!(t.torpedo_wake("G7a_TI", 101.0), plain);
    // A running steam torpedo's wake carries it.
    let mut u = unit(0, UnitKind::Torpedo, 15.0, -3.0);
    u.class = "G7a_TI".into();
    let b = build(&t, std::slice::from_ref(&u), 0.0);
    assert_eq!(b.wakes[0].0.kind, steam);
}

fn snap(t: u64, units: Vec<UnitView>) -> Snapshot {
    Snapshot {
        index: Default::default(),
        removed_oil: Vec::new(),
        tick: Tick(t),
        units,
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

fn build(tracker: &EffectsTracker, units: &[UnitView], time: f64) -> EffectsBuffers {
    build_with_oil(tracker, units, &[], time)
}

/// [`build`] with the burning oil of removed units.
fn build_with_oil(
    tracker: &EffectsTracker,
    units: &[UnitView],
    removed_oil: &[opensh_sim::fire::BurningOil],
    time: f64,
) -> EffectsBuffers {
    let poses: Vec<UnitPose> = units.iter().map(UnitPose::of).collect();
    let hull = HullShape::from_half_extents(Vec3::new(4.0, 10.0, 30.0));
    let shape = |_: &UnitView| &hull;
    tracker.build(&EffectsInput {
        removed_oil,
        time,
        units,
        poses: &poses,
        origin: DVec3::ZERO,
        sea: None,
        wind: DVec2::new(3.0, 0.0),
        periscope: Some((UnitId(1), 9.0)),
        shape: &shape,
    })
}

/// A 67 m boat (beam 6.2 m: casing 1.86 m up) with its tower round z = −3 m, its rail
/// 5 m up.
fn boat_shape() -> HullShape {
    HullShape {
        watch: Some(Vec3::new(0.0, 5.2, -3.0)),
        ..HullShape::from_half_extents(Vec3::new(3.1, 5.0, 33.5))
    }
}

/// The boat at reference height `y` and `pitch` (bow down negative) under way at
/// 4 m/s; its periscope head at `head` (model space) if given.
fn dive_frame(y: f64, pitch: f64, head: Option<DVec3>) -> EffectsBuffers {
    let masts = head
        .map(|h| WaterlineMast {
            raise: MastRaise::Fixed,
            head: h.as_vec3(),
            axis: Vec3::Y,
            travel: 0.0,
            width: 0.17,
            snorkel: None,
        })
        .into_iter()
        .collect();
    masts_frame(y, pitch, masts, [0.0; 2])
}

/// [`dive_frame`] with the model's masts `masts`, the periscopes raised by `shares`.
fn masts_frame(y: f64, pitch: f64, masts: Vec<WaterlineMast>, shares: [f64; 2]) -> EffectsBuffers {
    let mut u = unit(0, UnitKind::Submarine, 4.0, y);
    u.length = 67.0;
    u.beam = 6.2;
    u.pitch = pitch;
    u.periscopes = shares;
    let units = vec![u];
    let poses: Vec<UnitPose> = units.iter().map(UnitPose::of).collect();
    let hull = HullShape {
        masts,
        ..boat_shape()
    };
    let shape = |_: &UnitView| &hull;
    EffectsTracker::default().build(&EffectsInput {
        removed_oil: &[],
        time: 10.0,
        units: &units,
        poses: &poses,
        origin: DVec3::ZERO,
        sea: None,
        wind: DVec2::ZERO,
        periscope: Some((UnitId(0), 12.0)),
        shape: &shape,
    })
}

/// The stock Type VIIC's two periscopes as its model has them (housed heads 5.26 and
/// 5.24 m up, 1.4 and 3.9 m forward of the reference point, 5 m of travel each).
fn two_scopes() -> Vec<WaterlineMast> {
    [(0, -1.4, 5.26), (1, -3.9, 5.24)]
        .into_iter()
        .map(|(i, z, y)| WaterlineMast {
            raise: MastRaise::Periscope(i),
            head: Vec3::new(0.0, y, z),
            axis: Vec3::Y,
            travel: 5.0,
            width: 0.17,
            snorkel: None,
        })
        .collect()
}

#[test]
fn every_raised_scope_leaves_its_own_feather() {
    // At periscope depth (the reference point 9 m under, the housed heads under the
    // water) under way: both scopes raised, two feathers, one behind each head.
    let feathers = |b: &EffectsBuffers| -> Vec<f64> {
        b.wakes
            .iter()
            .filter(|(w, _)| w.kind == WakeKind::Hull)
            .map(|(w, _)| {
                assert_eq!(w.beam, FEATHER_BEAM);
                assert_eq!(w.length, FEATHER_LENGTH);
                f64::from(w.position.dot(heading_vector(0.0).as_vec3())) + 0.5 * f64::from(w.length)
            })
            .collect()
    };
    let pose = UnitPose::of(&unit(0, UnitKind::Submarine, 4.0, -9.0));
    let along = |z: f32| pose_point(&pose, Vec3::new(0.0, 0.0, z)).dot(heading_vector(0.0));
    let both = feathers(&masts_frame(-9.0, 0.0, two_scopes(), [1.0, 1.0]));
    assert_eq!(both.len(), 2, "{both:?}");
    for (stem, z) in both.iter().zip([-1.4, -3.9]) {
        assert!(
            (stem - (along(z) - FEATHER_SET_BACK)).abs() < 1e-3,
            "{both:?}"
        );
    }
    // Only the observation scope up: its feather alone.
    let obs = feathers(&masts_frame(-9.0, 0.0, two_scopes(), [0.0, 1.0]));
    assert_eq!(obs.len(), 1);
    assert!((obs[0] - (along(-3.9) - FEATHER_SET_BACK)).abs() < 1e-3);
    // Both lowered under the water (housed, or half up with the heads 1.2 m under):
    // none.
    for shares in [[0.0, 0.0], [0.5, 0.5]] {
        let none = feathers(&masts_frame(-9.0, 0.0, two_scopes(), shares));
        assert!(none.is_empty(), "{shares:?}: {none:?}");
    }
}

#[test]
fn a_diving_boats_wake_starts_where_its_hull_pierces_the_sea() {
    // Bow down 4°, going under: the surface wake's stem (and the hull-water footprint's)
    // is the forward-most point of casing or tower still above the sea, retreating aft
    // as the boat goes down; once the tower is under, only the submerged wake.
    let pitch = -4f64.to_radians();
    let shape = boat_shape();
    let pose = |y: f64| UnitPose {
        position: DVec3::new(0.0, y, 0.0),
        pitch,
        ..UnitPose::of(&unit(0, UnitKind::Submarine, 4.0, y))
    };
    let fwd = heading_vector(0.0);
    let mut last = f64::INFINITY;
    let mut report = Vec::new();
    for y in [0.5, -0.5, -1.0, -1.5, -2.0, -3.0, -4.0, -5.0, -7.0] {
        // The forward-most point above the sea, sampled finely here.
        let front = (0..=670)
            .filter_map(|i| {
                let z = -33.5 + 0.1 * i as f32;
                let tower = (z - (-3.0 + 0.03 * 67.0)).abs() <= 0.07 * 67.0;
                let top = if tower { 5.0 } else { 1.86 };
                let p = pose_point(&pose(y), Vec3::new(0.0, top, z));
                (p.y > 0.0).then(|| p.dot(fwd))
            })
            .fold(f64::NEG_INFINITY, f64::max);
        let b = dive_frame(y, pitch, None);
        let hull = b
            .wakes
            .iter()
            .find(|(w, _)| w.kind == WakeKind::Hull && w.length > FEATHER_LENGTH);
        report.push(format!(
            "y {y}: front {front:.1}, wakes {:?}",
            b.wakes
                .iter()
                .map(|(w, _)| (w.kind, w.length))
                .collect::<Vec<_>>()
        ));
        if front.is_finite() {
            let (w, _) = hull.unwrap_or_else(|| panic!("no surface wake: {report:?}"));
            let stem = f64::from(w.position.dot(fwd.as_vec3())) + 0.5 * f64::from(w.length);
            assert!(
                (stem - front).abs() < 1.2,
                "stem {stem:.2} vs front {front:.2}: {report:?}"
            );
            assert!(stem <= last + 1e-6, "front moved forward: {report:?}");
            last = stem;
            let h = &b.hulls[0];
            assert!((h.length - w.length).abs() < 1e-3, "{report:?}");
        } else {
            assert!(
                hull.is_none(),
                "a surface wake with nothing out: {report:?}"
            );
            assert!(
                b.wakes
                    .iter()
                    .any(|(w, _)| matches!(w.kind, WakeKind::Submerged { .. })),
                "{report:?}"
            );
        }
    }
    // It did retreat, and went from the whole hull to none.
    assert!(last < 0.0, "{report:?}");
    let surfaced = dive_frame(0.5, 0.0, None);
    assert_eq!(surfaced.wakes[0].0.length, 67.0);
    let _ = shape;
}

#[test]
fn a_trough_baring_the_tower_gives_a_brief_tower_sized_wash() {
    // At periscope depth in a heavy sea, over a minute: the boat's reference point
    // 7.5 m under (the tower's rail 2.5 m under the mean sea), the sea relative to it
    // dropping by 3.5 m for 3 s round 20 s and by 3 m for 1 s round 45 s (a flat sea
    // and a heaving boat: the same as troughs passing). The surface wake stays the
    // scope's feather except while the tower is out and a few seconds after, then
    // grows and shrinks smoothly, never wider than the tower, its trail no older than
    // the exposure.
    let hull = boat_shape();
    let tracker = EffectsTracker::default();
    let lift = |t: f64| -> f64 {
        let bump = |c: f64, half: f64, a: f64| {
            let x = ((t - c) / half).clamp(-1.0, 1.0);
            a * 0.5 * (1.0 + (std::f64::consts::PI * x).cos())
        };
        bump(20.0, 3.0, 3.5) + bump(45.0, 1.0, 3.0)
    };
    let rail = 5.0;
    let (beam, dt) = (6.2f32, 0.05);
    let mut tracker = tracker;
    let (mut last_width, mut last_out) = (FEATHER_BEAM, f64::NEG_INFINITY);
    let (mut peak_long, mut peak_brief) = (0.0f32, 0.0f32);
    for i in 0..=1200 {
        let t = i as f64 * dt;
        let y = -7.5 + lift(t);
        let mut u = unit(0, UnitKind::Submarine, 3.0, y);
        u.length = 67.0;
        u.beam = f64::from(beam);
        if i % 100 == 0 {
            tracker.observe(&snap(i, vec![u.clone()]));
        }
        if y + rail > 0.0 {
            last_out = t;
        }
        let units = vec![u];
        let poses: Vec<UnitPose> = units.iter().map(UnitPose::of).collect();
        let b = tracker.build(&EffectsInput {
            removed_oil: &[],
            time: t,
            units: &units,
            poses: &poses,
            origin: DVec3::ZERO,
            sea: None,
            wind: DVec2::ZERO,
            periscope: Some((UnitId(0), 12.0)),
            shape: &|_: &UnitView| &hull,
        });
        let surface: Vec<&(WakeSpec, usize)> = b
            .wakes
            .iter()
            .filter(|(w, _)| w.kind == WakeKind::Hull)
            .collect();
        assert_eq!(surface.len(), 1, "t {t}: {:?}", b.wakes);
        let (w, trail) = surface[0];
        let msg = format!("t {t:.2}: beam {:.2} length {:.1}", w.beam, w.length);
        assert!(w.beam <= TOWER_BEAM * beam + 1e-3, "{msg}");
        if t - last_out > 12.0 {
            assert_eq!(w.beam, FEATHER_BEAM, "{msg}");
            assert_eq!(w.length, FEATHER_LENGTH, "{msg}");
        }
        // Smooth: no faster than the rise towards the full tower width.
        let step = TOWER_BEAM * beam * (dt / EXPOSURE_RISE) as f32 * 1.05 + 1e-3;
        assert!(
            (w.beam - last_width).abs() <= step,
            "{msg} after {last_width:.2}"
        );
        last_width = w.beam;
        // The trail of an exposure starts with it (none of the whole dive's trail).
        if w.length > FEATHER_LENGTH {
            let exposed_since = if t < 35.0 { 17.0 } else { 44.0 };
            for p in &b.trails[*trail] {
                assert!(f64::from(p.age) <= t - exposed_since + 1e-3, "{msg}: {p:?}");
            }
        }
        if t < 35.0 {
            peak_long = peak_long.max(w.beam);
        } else {
            peak_brief = peak_brief.max(w.beam);
        }
    }
    // Proportionate: the tower 1 m out for two seconds widens the wash about half way,
    // 0.5 m out for a moment less.
    assert!(peak_long > 0.4 * TOWER_BEAM * beam, "{peak_long}");
    eprintln!("peaks: {peak_long:.2} m, {peak_brief:.2} m");
    assert!(peak_brief < 0.7 * peak_long, "{peak_brief} vs {peak_long}");
}

#[test]
fn no_foam_ahead_of_the_periscope() {
    // At periscope depth, only the scope's head out (1 m above the sea): its feather's
    // stem a little behind the head, nothing of the hull's wake or footprint ahead.
    let head = DVec3::new(0.0, 12.0, 2.0);
    let b = dive_frame(-11.0, 0.0, Some(head));
    let fwd = heading_vector(0.0);
    let head_along = pose_point(
        &UnitPose::of(&unit(0, UnitKind::Submarine, 4.0, -11.0)),
        head.as_vec3(),
    )
    .dot(fwd);
    let surface: Vec<&WakeSpec> = b
        .wakes
        .iter()
        .map(|(w, _)| w)
        .filter(|w| w.kind == WakeKind::Hull)
        .collect();
    assert_eq!(surface.len(), 1, "{:?}", b.wakes);
    let w = surface[0];
    assert_eq!(w.beam, FEATHER_BEAM);
    let stem = f64::from(w.position.dot(fwd.as_vec3())) + 0.5 * f64::from(w.length);
    assert!(
        stem <= head_along && stem > head_along - 0.5,
        "stem {stem} head {head_along}"
    );
    // The scope down (head under): no feather.
    let b = dive_frame(-11.0, 0.0, Some(DVec3::new(0.0, 9.0, 2.0)));
    assert!(b.wakes.iter().all(|(w, _)| w.kind != WakeKind::Hull));
}

#[test]
fn wakes_by_kind_and_depth() {
    let units = vec![
        UnitView {
            shaft_share: 0.6,
            ..unit(0, UnitKind::Ship, 5.0, 0.0)
        },
        unit(1, UnitKind::Submarine, 2.0, -8.0),
        unit(2, UnitKind::Submarine, 2.0, -60.0),
        unit(3, UnitKind::Torpedo, 15.0, -3.0),
    ];
    let b = build(&EffectsTracker::default(), &units, 0.0);
    let kinds: Vec<WakeKind> = b.wakes.iter().map(|(w, _)| w.kind).collect();
    assert_eq!(kinds.len(), 4, "{kinds:?}");
    assert_eq!(kinds[0], WakeKind::Hull);
    assert_eq!(kinds[1], WakeKind::Submerged { depth: 8.0 });
    // The player's periscope head 1 m above the surface: a feather.
    assert_eq!(b.wakes[2].0.beam, 0.4);
    assert_eq!(
        kinds[3],
        WakeKind::Bubbles {
            visibility: BUBBLE_TRACK,
            strip: None,
        }
    );
    // The ship smokes; nothing burns.
    assert_eq!(b.smoke.len(), 1);
    assert_eq!(b.smoke[0].kind, SmokeKind::Funnel);
    assert!(steam_torpedo("G7a_TI"));
}

/// The stock Type VIIC's strips in metres: the hull's (30 s, ±9 m, laid from 4.5 m
/// above to 1.5 m below the sea, fading out over 10 s), the tower's awash one (10 s,
/// ±6 m, 1.9–5.6 m down) and a periscope's (5 s, ±1 m, 1–5 m down).
fn boat_strips() -> ClassStrips {
    let rule = |time, half_width, depths, fade| StripRule {
        strip: HullStrip {
            time,
            half_width,
            opacity: Some([0.1, 5.0]),
            foam: opensh_render::StripFoam::default(),
        },
        depths: Some(depths),
        fade: Some(fade),
    };
    ClassStrips {
        hull: Some(rule(30.0, 9.0, [-4.5, 1.5], [1.0 / 0.7, 10.0])),
        awash: Some(rule(10.0, 6.0, [1.9, 5.6], [1.0 / 0.9, 10.0])),
        mast: Some(rule(5.0, 1.0, [1.0, 5.0], [1.0 / 0.9, 1.25])),
    }
}

#[test]
fn the_data_strips_leave_no_trail_once_the_boat_is_under() {
    let mut t = EffectsTracker::default();
    let mut strips = HullStrips::default();
    strips.insert("G7e_TII", boat_strips());
    t.set_hull_strips(strips);
    // The roles by height band; the hull's laid at the surface only.
    let s = boat_strips();
    assert!(s.hull.unwrap().lays_at(0.0) && !s.hull.unwrap().lays_at(7.5));
    assert!(!s.awash.unwrap().lays_at(0.0) && s.awash.unwrap().lays_at(4.0));
    // At periscope depth (the reference 8 m down): no foam trail, only the
    // periscope's feather (its head 1 m out), which takes the mast's strip.
    // (Unit 1, the player, at index 1: a ship lying still at index 0.)
    let still = unit(0, UnitKind::Ship, 0.0, 0.0);
    let units = vec![still.clone(), unit(1, UnitKind::Submarine, 3.0, -8.0)];
    let b = build(&t, &units, 0.0);
    assert!(
        b.wakes
            .iter()
            .all(|(w, _)| !matches!(w.kind, WakeKind::Submerged { .. })),
        "{:?}",
        b.wakes
    );
    let feathers: Vec<_> = b.wakes.iter().map(|(w, _)| w).collect();
    assert_eq!(feathers.len(), 1, "{:?}", b.wakes);
    assert_eq!(feathers[0].hull_strip, s.mast.map(|r| r.strip));
    // Surfaced (first seen so; the same tracker would still be rising from the dive):
    // the hull's strip.
    let mut t = EffectsTracker::default();
    let mut strips = HullStrips::default();
    strips.insert("G7e_TII", boat_strips());
    t.set_hull_strips(strips);
    let b = build(&t, &[still, unit(1, UnitKind::Submarine, 8.0, 0.0)], 0.0);
    assert_eq!(b.wakes[0].0.hull_strip, s.hull.map(|r| r.strip));
    // Without data: the older pale band.
    let b = build(&EffectsTracker::default(), &units, 0.0);
    assert!(
        b.wakes
            .iter()
            .any(|(w, _)| matches!(w.kind, WakeKind::Submerged { .. }))
    );
}

#[test]
fn hulls_in_the_water_time_the_deck_crossing() {
    // A boat (beam 8 m: deck 2.4 m above its reference point) rising from 10 m at
    // 1 m/s: its deck breaks the surface between y = -3 and -2, the sample at 8 s.
    let mut t = EffectsTracker::default();
    let mut u = unit(1, UnitKind::Submarine, 3.0, -10.0);
    for s in 0..=10u64 {
        u.position.y = -10.0 + s as f64;
        t.observe(&snap(s * 20, vec![u.clone()]));
    }
    let ship = unit(0, UnitKind::Ship, 5.0, 0.0);
    let deep = unit(2, UnitKind::Submarine, 3.0, -60.0);
    let b = build(&t, &[ship, u, deep], 10.0);
    // The ship and the rising boat; the deep boat reaches nothing.
    assert_eq!(b.hulls.len(), 2);
    let boat = b.hulls[1];
    assert!((boat.deck - 2.4).abs() < 1e-4, "{}", boat.deck);
    assert!((boat.rise_rate - 1.0).abs() < 0.2, "{}", boat.rise_rate);
    assert!(
        (boat.crossing_age - 2.0).abs() < 1e-4,
        "{}",
        boat.crossing_age
    );
    assert!(boat.tower_height > 0.0);
    // A ship never crosses the sea level.
    assert_eq!(b.hulls[0].crossing_age, f32::INFINITY);
    assert!(b.hulls[0].deck > 0.0);
}

#[test]
fn a_boat_riding_big_waves_neither_dives_nor_surfaces() {
    // A surfaced boat (beam 8 m: deck 2.4 m up) heaving ±4 m on a storm's waves: its
    // calm-water deck stays out, so no surfacing bulge or diving wash is drawn over
    // the casing with every crest (the observer, 2026-12-13: a hump of water over the
    // whole hull in very heavy waves).
    // (Unit 0: units are looked up by their id's index in the slice.)
    let mut t = EffectsTracker::default();
    let mut u = unit(0, UnitKind::Submarine, 1.0, 0.0);
    for s in 0..=40u64 {
        u.heave = 4.0 * (s as f64 * 0.7).sin();
        u.position.y = u.heave;
        t.observe(&snap(s * 20, vec![u.clone()]));
    }
    let b = build(&t, std::slice::from_ref(&u), 40.0);
    let boat = b.hulls[0];
    assert_eq!(boat.crossing_age, f32::INFINITY);
    assert!((boat.deck - 2.4).abs() < 1e-4, "{}", boat.deck);
    assert!(boat.rise_rate.abs() < 1e-6, "{}", boat.rise_rate);
}

#[test]
fn a_boat_carries_the_mark_of_her_class_until_it_is_switched_off() {
    let mark = opensh_fxdata::surface_mark::MarkData {
        picture: "mark.tga".into(),
        size: glam::Vec2::new(4.0, 6.0),
        depth: 10.0,
    };
    let mut strips = HullStrips::default();
    strips.insert_mark("Boat", mark);
    let mut tracker = EffectsTracker::default();
    tracker.set_hull_strips(strips);
    let class = |mut u: UnitView, class: &str| {
        u.class = class.into();
        u
    };
    let mut lost = class(unit(4, UnitKind::Submarine, 0.0, -60.0), "Boat");
    lost.alive = false;
    let units = [
        class(unit(1, UnitKind::Submarine, 3.0, -20.0), "Boat"),
        class(unit(2, UnitKind::Submarine, 3.0, -20.0), "Other"),
        class(unit(3, UnitKind::Ship, 3.0, 0.0), "Boat"),
        lost,
    ];
    let b = build(&tracker, &units, 10.0);
    let [m] = b.marks[..] else {
        panic!("one mark: {:?}", b.marks)
    };
    assert_eq!((m.size, m.depth), (glam::Vec2::new(4.0, 6.0), 10.0));
    assert_eq!(m.position.y, -20.0);
    // The shape's lowest point is 10 m under its reference point.
    assert!((m.keel - 30.0).abs() < 1e-4, "{}", m.keel);
    assert!((m.velocity.length() - 3.0).abs() < 1e-4);
    tracker.set_mark_hidden(Some(UnitId(1)));
    assert!(build(&tracker, &units, 11.0).marks.is_empty());
}

#[test]
fn trails_sample_and_age() {
    let mut t = EffectsTracker::default();
    let mut u = unit(0, UnitKind::Ship, 5.0, 0.0);
    for s in 0..10u64 {
        u.position.z = -5.0 * s as f64;
        t.observe(&snap(s * 20, vec![u.clone()]));
    }
    let b = build(&t, std::slice::from_ref(&u), 10.0);
    let trail = &b.trails[b.wakes[0].1];
    // Samples at 0 and 5 s, newest first.
    let ages: Vec<f32> = trail.iter().map(|p| p.age).collect();
    assert_eq!(ages, [5.0, 10.0]);
}

#[test]
fn a_turning_unit_samples_its_trail_more_often() {
    // A torpedo's gyro turn, 25°/s, seen every 0.25 s: a sample for every 6° of it, so
    // the renderer's curve keeps the short arc; straight again, every 5 s.
    let mut t = EffectsTracker::default();
    let mut u = unit(0, UnitKind::Torpedo, 15.0, -3.0);
    let mut times = 0;
    for k in 0..12u64 {
        u.heading = (25.0 * 0.25 * k as f64).to_radians();
        t.observe(&snap(k * 5, vec![u.clone()]));
        times += 1;
    }
    let turning = t.trails[&u.id].len();
    assert!(turning >= times / 2, "{turning} samples in {times} looks");
    for k in 12..72u64 {
        t.observe(&snap(k * 5, vec![u.clone()]));
    }
    // 15 s straight on: three more.
    assert_eq!(t.trails[&u.id].len(), turning + 3);
}

#[test]
fn trails_do_not_depend_on_the_snapshot_rate() {
    // A ship on a 200 m circle at 8 m/s, seen every tick (a fast window), every few
    // ticks unevenly (a slow one) and once a second (headless): the same samples, at
    // the same simulation times, within the chord of the slowest rate.
    let pose = |tick: u64| {
        let t = tick as f64 / f64::from(opensh_sim::TICKS_PER_SECOND);
        let a = 8.0 * t / 200.0;
        let mut u = unit(0, UnitKind::Ship, 8.0, 0.0);
        u.position = DVec3::new(200.0 * a.cos(), 0.0, 200.0 * a.sin());
        u.heading = a + std::f64::consts::FRAC_PI_2;
        u
    };
    let run = |steps: &[u64]| {
        let mut t = EffectsTracker::default();
        let (mut tick, mut i) = (0u64, 0usize);
        while tick <= 2400 {
            t.observe(&snap(tick, vec![pose(tick)]));
            tick += steps[i % steps.len()];
            i += 1;
        }
        t.trails[&UnitId(0)].clone()
    };
    let every = run(&[1]);
    assert!(every.len() > 20, "{}", every.len());
    for other in [run(&[3, 1, 7, 2, 5]), run(&[20])] {
        assert_eq!(other.len(), every.len());
        for (a, b) in every.iter().zip(&other) {
            assert_eq!(a.0, b.0, "sample times");
            assert!((a.1 - b.1).length() < 0.05, "{a:?} {b:?}");
            assert!((a.2 - b.2).abs() < 1e-3, "{a:?} {b:?}");
        }
    }
}

#[test]
fn trails_run_through_the_wake_point_and_behind_it() {
    // A ship heading north at 5 m/s whose hull centre is 30 m astern of its reference
    // point (a model origin forward of its centre): the track starts at the centre and
    // every point lies astern of it. Samples of the reference point itself would have
    // started the track 30 m ahead of the wake.
    let mut t = EffectsTracker::default();
    let mut u = unit(0, UnitKind::Ship, 5.0, 0.0);
    for s in 0..11u64 {
        u.position.z = -5.0 * s as f64;
        t.observe(&snap(s * 20, vec![u.clone()]));
    }
    let units = [u];
    let poses: Vec<UnitPose> = units.iter().map(UnitPose::of).collect();
    let mut hull = HullShape::from_half_extents(Vec3::new(4.0, 10.0, 30.0));
    hull.centre = Vec3::new(0.0, 0.0, 30.0);
    let shape = |_: &UnitView| &hull;
    let b = t.build(&EffectsInput {
        removed_oil: &[],
        time: 11.0,
        units: &units,
        poses: &poses,
        origin: DVec3::ZERO,
        sea: None,
        wind: DVec2::new(3.0, 0.0),
        periscope: None,
        shape: &shape,
    });
    let (w, i) = &b.wakes[0];
    let trail = &b.trails[*i];
    assert!(!trail.is_empty());
    // The newest sample (the ship stopped sampling at 10 s, where it still is) sits on
    // the centre; the older ones 25 m apart astern (one sample every 5 s at 5 m/s).
    assert!(
        (trail[0].position.y - w.position.z).abs() < 1e-3,
        "{trail:?}"
    );
    for (i, p) in trail.iter().enumerate() {
        assert!(
            (p.position.y - (w.position.z + 25.0 * i as f32)).abs() < 1e-3,
            "{trail:?}"
        );
    }
}

#[test]
fn trails_restart_after_a_jump() {
    let mut t = EffectsTracker::default();
    let mut u = unit(0, UnitKind::Ship, 5.0, 0.0);
    for s in 0..6u64 {
        u.position.z = -5.0 * s as f64;
        t.observe(&snap(s * 20, vec![u.clone()]));
    }
    assert_eq!(t.trails[&u.id].len(), 2);
    // The slot now holds a unit 2 km away.
    u.position.x = 2000.0;
    t.observe(&snap(120, vec![u.clone()]));
    assert_eq!(t.trails[&u.id].len(), 1);
    // A restart at an earlier time.
    t.observe(&snap(0, vec![u.clone()]));
    assert_eq!(t.trails[&u.id].len(), 1);
    assert_eq!(t.trails[&u.id][0].0, 0.0);
}

#[test]
fn a_ship_lost_after_a_hit_bursts_at_the_break() {
    let hit = |t: u64, target: u32| SimEvent {
        tick: Tick(t),
        kind: SimEventKind::TorpedoHit {
            torpedo: UnitId(9),
            target: UnitId(target),
            position: DVec3::new(10.0, -3.0, 0.0),
        },
    };
    let sunk = |t: u64, unit: u32| SimEvent {
        tick: Tick(t),
        kind: SimEventKind::Sunk { unit: UnitId(unit) },
    };
    let mut t = EffectsTracker::default();
    // Unit 0 breaks 2 s after its hit; unit 1 founders long after.
    // A hit is a water column only (no fireball: the data's torpedo explosion).
    t.on_events(&[hit(0, 0), hit(0, 1)]);
    assert_eq!(t.burst_count(), 2);
    t.on_events(&[sunk(40, 0)]);
    // The break burst, its secondaries and the white-out's flash.
    let after_break = 3 + BREAK_SECONDARIES.len() + 1;
    assert_eq!(t.burst_count(), after_break);
    t.on_events(&[sunk(20 * 600, 1)]);
    assert_eq!(t.burst_count(), after_break);
    // At 3 s: the break burst and the secondaries begun by 1 s after the break (2 s).
    let b = build(&t, &[], 3.0);
    let fire = b
        .points
        .iter()
        .filter(|p| p.kind == PointEffectKind::Explosion)
        .count();
    let begun = BREAK_SECONDARIES.iter().filter(|s| s.1 <= 1.0).count();
    assert_eq!(fire, 1 + begun);
    // The white-out: 5 to 10 s after the hit (observed), not at the hit or the break.
    let flash = |at: f64| {
        build(&t, &[], at)
            .points
            .iter()
            .any(|p| p.kind == PointEffectKind::Flash)
    };
    assert!(!flash(1.0) && !flash(3.0) && !flash(5.0));
    assert!(flash(5.5) && flash(9.5));
    assert!(!flash(14.0));
}

#[test]
fn bursts_from_events_end() {
    let mut t = EffectsTracker::default();
    t.on_events(&[
        SimEvent {
            tick: Tick(0),
            kind: SimEventKind::TorpedoHit {
                torpedo: UnitId(3),
                target: UnitId(0),
                position: DVec3::new(0.0, -3.0, 0.0),
            },
        },
        SimEvent {
            tick: Tick(0),
            kind: SimEventKind::DepthChargeDetonated {
                position: DVec3::new(0.0, -100.0, 0.0),
                strength: 1.0,
                range: 10.0,
            },
        },
    ]);
    let b = build(&t, &[], 1.0);
    let kinds: Vec<_> = b.points.iter().map(|p| p.kind).collect();
    assert_eq!(
        kinds,
        [
            PointEffectKind::WaterColumn,
            PointEffectKind::UnderwaterBlast
        ]
    );
    assert_eq!(b.points[0].position.y, 0.0, "on the surface");
    t.observe(&snap(30 * 100, vec![]));
    assert_eq!(t.burst_count(), 0);
}

#[test]
fn a_bomb_hit_rings_the_sea_once_and_a_charge_burst_does_not_add_a_second() {
    let mut t = EffectsTracker::default();
    t.on_events(&[SimEvent {
        tick: Tick(0),
        kind: SimEventKind::StoreHit {
            aircraft: UnitId(1),
            target: UnitId(0),
            position: DVec3::new(4.0, 0.5, 6.0),
        },
    }]);
    let b = build(&t, &[], 0.1);
    let rings: Vec<_> = b
        .points
        .iter()
        .filter(|p| p.kind == PointEffectKind::ShockRing)
        .collect();
    assert_eq!(rings.len(), 1);
    assert_eq!(rings[0].position, Vec3::new(4.0, 0.0, 6.0));
    assert!(
        b.points
            .iter()
            .any(|p| p.kind == PointEffectKind::Explosion)
    );
    // A shallow charge (a missed bomb) rings once, a little later, from the charge alone.
    let mut t = EffectsTracker::default();
    t.on_events(&[SimEvent {
        tick: Tick(0),
        kind: SimEventKind::DepthChargeDetonated {
            position: DVec3::new(0.0, -10.0, 0.0),
            strength: 1000.0,
            range: 40.0,
        },
    }]);
    let ring_count = |at: f64| {
        build(&t, &[], at)
            .points
            .iter()
            .filter(|p| p.kind == PointEffectKind::ShockRing)
            .count()
    };
    assert_eq!(ring_count(0.05), 0);
    assert_eq!(ring_count(0.3), 1);
}

#[test]
fn a_depth_charge_bursts_at_its_depth_and_the_sea_answers_later() {
    let at = |depth: f64, time: f64| {
        let mut t = EffectsTracker::default();
        t.on_events(&[SimEvent {
            tick: Tick(0),
            kind: SimEventKind::DepthChargeDetonated {
                position: DVec3::new(5.0, -depth, 7.0),
                strength: 1000.0,
                range: 40.0,
            },
        }]);
        build(&t, &[], time).points
    };
    // At once: only the blast, at the charge's depth (no fireball, nothing on top).
    for depth in [10.0, 30.0, 100.0] {
        let now = at(depth, 0.05);
        assert_eq!(now.len(), 1, "{depth} m");
        assert_eq!(now[0].kind, PointEffectKind::UnderwaterBlast);
        assert_eq!(now[0].position, Vec3::new(5.0, -depth as f32, 7.0));
    }
    // The surface's answer: above the charge, later and lower the deeper.
    let surface = |depth: f64, kind: PointEffectKind| {
        depth_charge_bursts(depth, None)
            .into_iter()
            .find(|b| b.kind == kind)
            .inspect(|b| assert!(b.on_surface))
    };
    let (c10, c30) = (
        surface(10.0, PointEffectKind::WaterColumn).unwrap(),
        surface(30.0, PointEffectKind::WaterColumn).unwrap(),
    );
    assert!(c10.delay < c30.delay && c10.strength > c30.strength);
    let (d10, d60) = (
        surface(10.0, PointEffectKind::Dome).unwrap(),
        surface(60.0, PointEffectKind::Dome).unwrap(),
    );
    assert!(d10.delay < d60.delay && d10.strength > d60.strength);
    assert!(d10.delay < c10.delay, "the dome comes before the column");
    // Deep: a boil only, seconds later; very deep: nothing on the sea.
    let boil = surface(120.0, PointEffectKind::ShellSplash).unwrap();
    assert!(boil.delay > 5.0);
    assert!(surface(120.0, PointEffectKind::WaterColumn).is_none());
    assert!(surface(120.0, PointEffectKind::Dome).is_none());
    assert_eq!(depth_charge_bursts(500.0, None).len(), 1);
    // 10 m: the column is up 1.2 s after the blast, on the sea (flat here: y = 0).
    let later = at(10.0, c10.delay + 0.1);
    let column = later
        .iter()
        .find(|p| p.kind == PointEffectKind::WaterColumn)
        .expect("the column");
    assert_eq!(column.position, Vec3::new(5.0, 0.0, 7.0));
    assert!(
        at(10.0, c10.delay - 0.1)
            .iter()
            .all(|p| p.kind != PointEffectKind::WaterColumn)
    );
    assert!(later.iter().all(|p| p.kind != PointEffectKind::Explosion));
}

#[test]
fn a_spent_torpedo_trail_fades_and_is_freed() {
    let mut t = EffectsTracker::default();
    t.set_torpedo_classes(&steam_and_electric());
    let mut u = unit(3, UnitKind::Torpedo, 15.0, -3.0);
    u.class = "G7a_TI".into();
    for s in 0..=12u64 {
        u.position.z = -15.0 * s as f64;
        t.observe(&snap(s * 20, vec![u.clone()]));
    }
    assert_eq!(t.trail_count(), (1, 0));
    // It hits at 12 s: the trail stays on the sea, no longer behind a running torpedo.
    u.alive = false;
    u.speed = 0.0;
    t.observe(&snap(12 * 20, vec![u.clone()]));
    assert_eq!(t.trail_count(), (0, 1));
    let b = build(&t, std::slice::from_ref(&u), 20.0);
    assert_eq!(b.wakes.len(), 1);
    let (w, i) = b.wakes[0];
    assert_eq!(
        w.kind,
        WakeKind::Bubbles {
            visibility: BUBBLE_TRACK,
            strip: Some(WakeStrip {
                half_width: 1.5,
                time: 5.0,
                opacity: Some([2.0, 50.0]),
            }),
        }
    );
    assert_eq!(w.speed, 0.0);
    assert!(
        b.trails[i].iter().all(|p| p.age >= 8.0),
        "{:?}",
        b.trails[i]
    );
    assert_eq!(b.trails[i].len(), 3, "the samples at 0, 5 and 10 s");
    // Gone once its newest point has outlived the trail's life.
    let end = 12.0 + TORPEDO_TRAIL_LIFETIME + 1.0;
    t.observe(&snap((end * 20.0) as u64, vec![u.clone()]));
    assert_eq!(t.trail_count(), (0, 0));
    assert!(build(&t, std::slice::from_ref(&u), end).wakes.is_empty());
}

#[test]
fn trails_of_stopped_or_vanished_units_are_freed() {
    let mut t = EffectsTracker::default();
    let ship = unit(0, UnitKind::Ship, 5.0, 0.0);
    let still = unit(1, UnitKind::Ship, 0.0, 0.0);
    t.observe(&snap(0, vec![ship.clone(), still.clone()]));
    assert_eq!(t.trail_count(), (1, 0), "a ship at rest keeps no trail");
    // Taken out of the scenario: gone from the snapshot.
    t.observe(&snap(20, vec![still.clone()]));
    assert_eq!(t.trail_count(), (0, 0));
    t.observe(&snap(40, vec![ship]));
    t.observe(&snap(60, vec![still]));
    assert_eq!(t.trail_count(), (0, 0), "no longer reported");
}

#[test]
fn burning_oil_shows_fires_on_the_sea() {
    let mut state = opensh_sim::SimState::new(1);
    state
        .fire
        .add_burning_oil(UnitId(0), DVec3::new(100.0, 0.0, 50.0), 50.0, Tick(0));
    let mut u = unit(0, UnitKind::Ship, 0.0, -200.0);
    u.alive = false;
    u.burning_oil = state.fire.oil_of(UnitId(0));
    let b = build(&EffectsTracker::default(), std::slice::from_ref(&u), 0.0);
    assert_eq!(b.smoke.len(), 1, "a fresh 5 m patch: one fire");
    assert_eq!(b.smoke[0].kind, SmokeKind::Fire);
    assert_eq!(b.smoke[0].position, Vec3::new(100.0, 0.0, 50.0));
    // Spilled by a unit taken out of the scenario: the same fire, from the removed oil.
    let removed = build_with_oil(&EffectsTracker::default(), &[], &u.burning_oil, 0.0);
    assert_eq!(removed.smoke, b.smoke);
    let mut wide = u.burning_oil[0];
    wide.radius = 50.0;
    let fires = oil_fires(&wide, 0, 0, 0.0, |p| p.as_vec3());
    assert_eq!(fires.len(), OIL_FIRES);
    assert!(
        fires
            .iter()
            .all(|f| f.position.distance(Vec3::new(100.0, 0.0, 50.0)) <= 50.0)
    );
}

#[test]
fn burnt_out_oil_leaves_its_column_drifting_off() {
    let mut state = opensh_sim::SimState::new(1);
    state
        .fire
        .add_burning_oil(UnitId(0), DVec3::new(100.0, 0.0, 50.0), 50.0, Tick(0));
    let mut u = unit(0, UnitKind::Ship, 0.0, -200.0);
    u.alive = false;
    u.burning_oil = state.fire.oil_of(UnitId(0));
    let mut t = EffectsTracker::default();
    t.observe(&snap(0, vec![u.clone()]));
    // Put out by the simulation: the patch is gone from the snapshot.
    u.burning_oil.clear();
    let burn = opensh_sim::fire::OIL_BURN;
    let late = burn + 20.0;
    t.observe(&snap(Tick::from_seconds(late).0, vec![u.clone()]));
    let b = build(&t, std::slice::from_ref(&u), late);
    assert_eq!(b.smoke.len(), 1);
    assert!(
        (b.smoke[0].out_for - 20.0).abs() < 0.1,
        "{}",
        b.smoke[0].out_for
    );
    assert_eq!(b.smoke[0].density, 1.0);
    let gone = burn + f64::from(FIRE_SMOKE_LIFE) + 5.0;
    t.observe(&snap(Tick::from_seconds(gone).0, vec![u.clone()]));
    assert!(build(&t, std::slice::from_ref(&u), gone).smoke.is_empty());
}

#[test]
fn ships_under_way_smoke() {
    let mut u = unit(0, UnitKind::Ship, 5.0, 0.0);
    // Engines stopped, still making way: no smoke.
    let b = build(&EffectsTracker::default(), std::slice::from_ref(&u), 0.0);
    assert!(b.smoke.is_empty());
    // Engines working up from rest: smoke at once, the denser the more load.
    u.speed = 0.0;
    u.shaft_share = 0.5;
    let b = build(&EffectsTracker::default(), std::slice::from_ref(&u), 0.0);
    assert_eq!(b.smoke.len(), 1);
    assert_eq!(b.smoke[0].kind, SmokeKind::Funnel);
    assert!((b.smoke[0].density - 0.625).abs() < 1e-6);
    u.alive = false;
    let b = build(&EffectsTracker::default(), std::slice::from_ref(&u), 0.0);
    assert!(b.smoke.is_empty());
}

#[test]
fn land_sites_under_fire_smoulder_then_burn() {
    let site = |health: f64, destroyed: bool| opensh_sim::land::LandSiteView {
        site: 3,
        position: DVec3::new(10.0, 20.0, 30.0),
        health,
        destroyed,
        ..Default::default()
    };
    let mut t = EffectsTracker::default();
    let mut s = snap(0, Vec::new());
    s.land = vec![site(1.0, false)];
    t.observe(&s);
    assert!(
        build(&t, &[], 0.0).smoke.is_empty(),
        "an unhurt site: nothing"
    );
    s.land = vec![site(0.5, false)];
    t.observe(&s);
    let b = build(&t, &[], 1.0);
    assert_eq!(b.smoke.len(), 1, "a damaged site smoulders");
    assert!((b.smoke[0].density - 0.5).abs() < 1e-6);
    assert_eq!(b.smoke[0].position, Vec3::new(10.0, 22.0, 30.0));
    let mut s = snap(20, Vec::new());
    s.land = vec![site(0.0, true)];
    t.observe(&s);
    let b = build(&t, &[], 30.0);
    assert_eq!(b.smoke[0].size, SITE_FIRE_SIZE, "a destroyed site burns");
    assert_eq!(b.smoke[0].out_for, 0.0);
    let late = 20.0 + SITE_BURN + FIRE_SMOKE_LIFE as f64 + 1.0;
    assert!(
        build(&t, &[], late).smoke.is_empty(),
        "burnt out and drifted off"
    );
    // A site no longer listed is forgotten.
    t.observe(&snap(30, Vec::new()));
    assert!(build(&t, &[], 31.0).smoke.is_empty());
}

/// A 60 m boat's profile (model z −30 … 30, keel 4 m under the waterline, deck 2 m over
/// it, 3 m half breadth) and a shape carrying it.
fn profiled_shape() -> HullShape {
    use opensh_render::hullwater::{HullSlice, PROFILE_LEVELS, PROFILE_SLICES};
    let profile = opensh_render::HullProfile {
        centre_x: 0.0,
        stem: -30.0,
        stern: 30.0,
        slices: vec![
            HullSlice {
                keel: -4.0,
                deck: 2.0,
                widths: [3.0; PROFILE_LEVELS],
            };
            PROFILE_SLICES
        ],
        tower: None,
    };
    HullShape {
        profile: Some(std::sync::Arc::new(profile)),
        ..HullShape::from_half_extents(Vec3::new(3.0, 4.0, 30.0))
    }
}

/// The stations of a boat with [`profiled_shape`] rising at 0.5 m/s from 6 m down at a
/// steady `pitch` (bow up positive), built `seconds` after it started.
fn surfacing_stations(pitch: f64, seconds: u64) -> HullWater {
    let shape = profiled_shape();
    let mut t = EffectsTracker::default();
    let mut u = unit(0, UnitKind::Submarine, 1.0, -6.0);
    u.pitch = pitch;
    for s in 0..=seconds {
        u.position.y = -6.0 + 0.5 * s as f64;
        t.observe(&snap(s * 20, vec![u.clone()]));
    }
    let units = vec![u];
    let poses: Vec<UnitPose> = units.iter().map(UnitPose::of).collect();
    let shape_of = |_: &UnitView| &shape;
    let b = t.build(&EffectsInput {
        removed_oil: &[],
        time: seconds as f64,
        units: &units,
        poses: &poses,
        origin: DVec3::ZERO,
        sea: None,
        wind: DVec2::ZERO,
        periscope: None,
        shape: &shape_of,
    });
    assert!(t.last_cut(UnitId(0)).is_some_and(|c| !c.slices.is_empty()));
    b.hulls[0]
}

#[test]
fn a_level_boat_s_stations_cross_together() {
    // The deck (2 m over the reference point) breaks the surface at y = −2: 8 s in.
    let h = surfacing_stations(0.0, 12);
    let c = h.cut.expect("a cut");
    for s in &c.stations {
        assert!((s.crossing_age - 4.0).abs() < 1e-3, "{s:?}");
        assert!(
            (s.deck - 2.0).abs() < 1e-4 && (s.rise_rate - 0.5).abs() < 0.1,
            "{s:?}"
        );
        assert!((s.half_breadth - 3.0).abs() < 1e-4);
    }
    // Framed on the profile: 60 m long, centred on the model's middle.
    assert!((h.length - 60.0).abs() < 1e-4 && h.position.z.abs() < 1e-4);
}

#[test]
fn a_bow_up_boat_s_bow_crosses_first() {
    // Bow up 5°: the stem's deck stands 2.6 m higher than amidships, the stern's as much
    // lower; the stem breaks the surface first, the stern last (still under at 9 s).
    let h = surfacing_stations(5f64.to_radians(), 9);
    let c = h.cut.expect("a cut");
    let ages: Vec<f32> = c.stations.iter().map(|s| s.crossing_age).collect();
    assert!(ages[0].is_finite() && ages[0] > 5.0, "{ages:?}");
    assert!(ages[0] > ages[15], "{ages:?}");
    assert_eq!(ages[31], f32::INFINITY, "{ages:?}");
    assert!(c.stations[31].deck < 0.0 && c.stations[0].deck > 0.0);
    // The drawn plan, the steady waves on the part that pierces the sea.
    assert!(c.wet[1] > c.wet[0]);
}

fn zone_event(t: u64, unit: u32, zone: u16, name: &str, at: DVec3) -> SimEvent {
    SimEvent {
        tick: Tick(t),
        kind: SimEventKind::ZoneEffect {
            unit: UnitId(unit),
            zone,
            position: at,
            name: name.into(),
        },
    }
}

#[test]
fn a_zone_effect_rides_the_ship_and_a_higher_line_takes_over() {
    let mut tracker = EffectsTracker::default();
    tracker.set_zone_effects(vec![
        ("#dc_bubbles".into(), opensh_render::DataEffectId(0)),
        (
            "#Small_splinter_explosion".into(),
            opensh_render::DataEffectId(1),
        ),
    ]);
    let mut ship = unit(5, UnitKind::Ship, 5.0, 0.0);
    ship.heading = 0.0;
    let snap0 = snap(100, vec![ship.clone()]);
    tracker.on_events(&[
        zone_event(100, 5, 2, "#dc_bubbles", DVec3::new(0.0, 0.0, -10.0)),
        // An unknown name is skipped.
        zone_event(100, 5, 2, "#nothing_like_it", DVec3::ZERO),
    ]);
    tracker.observe(&snap0);
    assert_eq!(tracker.zone_effect_count(), 1);
    // The ship has moved 20 m on: the effect is still 10 m ahead of its centre.
    ship.position = DVec3::new(0.0, 0.0, -20.0);
    let t0 = Tick(100).seconds();
    let b = build(&tracker, &[ship.clone()], t0 + 1.0);
    assert_eq!(b.points.len(), 1);
    assert!((b.points[0].position.z + 30.0).abs() < 1e-3);
    // The same zone's higher line replaces it.
    tracker.on_events(&[zone_event(
        102,
        5,
        2,
        "#Small_splinter_explosion",
        DVec3::ZERO,
    )]);
    let b = build(&tracker, &[ship], Tick(102).seconds() + 1.0);
    assert_eq!(b.points.len(), 1);
    assert_eq!(
        b.points[0].kind,
        PointEffectKind::Data(opensh_render::DataEffectId(1))
    );
}

#[test]
fn a_zone_effect_chooses_where_it_starts_and_keeps_it_as_the_ship_heaves() {
    use opensh_render::{DataEffect, DataEffectId, DataEmitter, EffectChoice, NodeChoice};
    // The blast (0) plays its alternative (1) under the sea, as the data's splinter blasts.
    let blast = DataEffect {
        emitters: vec![DataEmitter {
            choices: vec![NodeChoice {
                node: 0,
                offset: glam::Vec3::ZERO,
                choice: EffectChoice {
                    under: true,
                    height: 0.0,
                    alternative: Some(DataEffectId(1)),
                },
            }],
            ..DataEmitter::default()
        }],
        ..DataEffect::default()
    };
    let mut tracker = EffectsTracker::default();
    tracker.set_zone_effects(vec![("#blast".into(), DataEffectId(0))]);
    tracker.set_root_choices(opensh_render::RootChoices::of(&[
        blast,
        DataEffect::default(),
    ]));
    let ship = unit(5, UnitKind::Ship, 5.0, 0.0);
    tracker.on_events(&[
        zone_event(100, 5, 1, "#blast", DVec3::new(0.0, 0.5, 0.0)),
        zone_event(100, 5, 2, "#blast", DVec3::new(0.0, -0.5, 0.0)),
    ]);
    tracker.observe(&snap(100, vec![ship.clone()]));
    let b = build(&tracker, &[ship], Tick(100).seconds() + 1.0);
    let kinds: Vec<_> = b.points.iter().map(|p| p.kind).collect();
    assert_eq!(
        kinds,
        [
            PointEffectKind::DataChosen(DataEffectId(0)),
            PointEffectKind::DataChosen(DataEffectId(1)),
        ]
    );
}

#[test]
fn a_burst_starts_the_launchers_of_the_effect_that_plays() {
    use opensh_fxdata::data_effects::{EffectLauncher, LAUNCH_FORWARD};
    use opensh_render::{
        DataEffect, DataEffectId, DataEmitter, EffectChoice, NodeChoice, ShipFireEffects,
    };
    // The blast (0) plays its alternative (1) under the sea; only the alternative launches.
    let blast = DataEffect {
        emitters: vec![DataEmitter {
            choices: vec![NodeChoice {
                node: 0,
                offset: glam::Vec3::ZERO,
                choice: EffectChoice {
                    under: true,
                    height: 0.0,
                    alternative: Some(DataEffectId(1)),
                },
            }],
            ..DataEmitter::default()
        }],
        ..DataEffect::default()
    };
    let launcher = EffectLauncher {
        delay: 1.0,
        offset: glam::Vec3::ZERO,
        direction: LAUNCH_FORWARD,
        effect: DataEffectId(2),
    };
    let started = |y: f64| {
        let mut tracker = EffectsTracker::default();
        tracker.set_zone_effects(vec![("#blast".into(), DataEffectId(0))]);
        tracker.set_root_choices(opensh_render::RootChoices::of(&[
            blast.clone(),
            DataEffect::default(),
            DataEffect::default(),
        ]));
        tracker.set_effect_launchers(
            std::collections::BTreeMap::from([(DataEffectId(1), vec![launcher])]),
            ShipFireEffects::default(),
            None,
        );
        tracker.on_events(&[SimEvent {
            tick: Tick(10),
            kind: SimEventKind::CargoExplosionEffect {
                unit: UnitId(5),
                position: DVec3::new(0.0, y, 0.0),
                effect: "#blast".into(),
                size: 8.0,
                reach: 100.0,
            },
        }]);
        tracker.pending_launcher_count()
    };
    assert_eq!(
        started(-1.0),
        1,
        "under the sea: the alternative's launcher"
    );
    assert_eq!(
        started(1.0),
        0,
        "above it: the blast itself, which launches nothing"
    );
}

#[test]
fn a_cargo_explosion_plays_its_effect_unscaled() {
    let mut tracker = EffectsTracker::default();
    tracker.set_zone_effects(vec![(
        "#Splinter_explosion".into(),
        opensh_render::DataEffectId(3),
    )]);
    let kind = |name: &str| SimEventKind::CargoExplosionEffect {
        unit: UnitId(5),
        position: DVec3::new(1.0, 2.0, 3.0),
        effect: name.into(),
        size: 8.0,
        reach: 100.0,
    };
    tracker.on_events(&[
        SimEvent {
            tick: Tick(10),
            kind: kind("#splinter_explosion"),
        },
        // An unknown name plays nothing.
        SimEvent {
            tick: Tick(10),
            kind: kind("#nothing_like_it"),
        },
    ]);
    assert_eq!(tracker.bursts.len(), 1);
    let b = &tracker.bursts[0];
    assert_eq!(
        b.kind,
        PointEffectKind::Data(opensh_render::DataEffectId(3))
    );
    assert!((b.strength - 1.0).abs() < 1e-6);
}

#[test]
fn an_explosive_object_plays_its_effect_where_it_stood() {
    let mut tracker = EffectsTracker::default();
    tracker.set_library_effects(vec![(200, opensh_render::DataEffectId(4))]);
    let at = DVec3::new(5.0, -2.0, 7.0);
    let kind = |effect: Option<u64>| SimEventKind::ExplosiveDetonated {
        key: 9,
        position: at,
        in_water: true,
        effect,
    };
    tracker.on_events(&[
        SimEvent {
            tick: Tick(10),
            kind: kind(Some(200)),
        },
        // An effect not registered, or none at all, plays nothing.
        SimEvent {
            tick: Tick(10),
            kind: kind(Some(201)),
        },
        SimEvent {
            tick: Tick(10),
            kind: kind(None),
        },
    ]);
    assert_eq!(tracker.bursts.len(), 1);
    let b = &tracker.bursts[0];
    assert_eq!(
        b.kind,
        PointEffectKind::Data(opensh_render::DataEffectId(4))
    );
    assert_eq!(b.position, at);
    assert!(!b.on_surface);
}
