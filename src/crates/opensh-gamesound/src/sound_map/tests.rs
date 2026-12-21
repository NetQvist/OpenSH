use super::*;
use opensh_sim::{EngineOrder, Tick};

fn snap() -> Snapshot {
    Snapshot {
        index: Default::default(),
        removed_oil: Vec::new(),
        tick: Tick(0),
        units: vec![opensh_sim::snapshot::UnitView::default()],
        player: None,
        contacts: Vec::new(),
        depth_charges: Vec::new(),
        weather: None,
        hazards: Default::default(),
        land: Vec::new(),
        clock_shift_s: 0,
        sea_scale: Default::default(),
    }
}

#[test]
fn the_hydrophone_hears_best_on_its_bearing() {
    let contact = |offset_deg: f64, distance: f64| HydrophoneContact {
        offset: offset_deg.to_radians(),
        distance,
        margin: 0.5,
        engine_level: 1.0,
        pitch: 1.1,
        size: 20.0,
    };
    let on = hydrophone_mix(&contact(0.0, 5000.0), 1.0);
    let near = hydrophone_mix(&contact(8.0, 5000.0), 1.0);
    let off = hydrophone_mix(&contact(90.0, 5000.0), 1.0);
    // 1 − 0.4 × 5/40 on the bearing; 0.7 on the cone's edge; nothing outside it. At 8°:
    // (cos 8° − cos 10°) / (1 − cos 10°) = 0.359 of the way in, 0.808 of the level.
    assert!((on.level - 0.95).abs() < 1e-5, "{on:?}");
    assert!((near.level - 0.95 * 0.8078).abs() < 1e-3, "{near:?}");
    assert_eq!(off.level, 0.0);
    assert!(on.occlusion < near.occlusion && near.occlusion < off.occlusion);
    assert_eq!(on.pitch, 1.1, "the contact's own note");
    // Far out: 0.6 of the level from 40 km on; half-way 0.8.
    assert!((hydrophone_level(0.0, 80_000.0, 0.0) - 0.6).abs() < 1e-6);
    assert!((hydrophone_level(0.0, 20_000.0, 0.0) - 0.8).abs() < 1e-6);
    // Right beside the boat it is heard from any side: 0.97 → 0.70 over 100 m.
    let behind = std::f64::consts::PI;
    assert!((hydrophone_level(behind, 0.0, 0.0) - 0.97).abs() < 1e-6);
    assert!((hydrophone_level(behind, 50.0, 0.0) - 0.835).abs() < 1e-5);
    assert_eq!(hydrophone_level(behind, 150.0, 0.0), 0.0);
    // The knob turns it between 0.8 and 1 of the level; a stopped engine is silent.
    let low = hydrophone_mix(&contact(0.0, 5000.0), 0.0);
    assert!((low.level - 0.8 * on.level).abs() < 1e-5);
    let stopped = HydrophoneContact {
        engine_level: 0.0,
        ..contact(0.0, 5000.0)
    };
    assert_eq!(hydrophone_mix(&stopped, 1.0).level, 0.0);
}

#[test]
fn a_big_contact_close_by_fills_more_of_the_dial() {
    let ten = 10f64.to_radians();
    // From 1 km out the cone is its own 10°, whatever the size.
    assert_eq!(cone_half_width(1000.0, 30.0), ten);
    assert_eq!(cone_half_width(5000.0, 30.0), ten);
    assert_eq!(cone_half_width(500.0, 0.0), ten);
    // Nearer it opens by the angle the contact takes up: 20 m at 500 m, 2.29°.
    assert!((cone_half_width(500.0, 20.0) - (ten + 0.04f64.atan())).abs() < 1e-12);
    assert!(cone_half_width(200.0, 20.0) > cone_half_width(500.0, 20.0));
    // 11° off: missed at 1 km, heard at 500 m (just inside the opened edge, near 0.7).
    let eleven = 11f64.to_radians();
    assert_eq!(hydrophone_level(eleven, 1000.0, 20.0), 0.0);
    let heard = hydrophone_level(eleven, 500.0, 20.0);
    assert!(heard > 0.74 && heard < 0.77, "{heard}");
    assert_eq!(hydrophone_level(eleven, 500.0, 0.0), 0.0);
    // Never past a right angle: a contact behind is not heard by the cone.
    assert_eq!(hydrophone_level(std::f64::consts::PI, 200.0, 500.0), 0.0);
}

#[test]
fn a_sinking_hull_fades_as_she_goes_deeper() {
    // clamp(60 + 40 × (u + 20) / 18, 60, 100) with u = −depth / 10: full down to 20 m, then
    // evenly down to 60 at 200 m and below.
    for depth in [-3.0, 0.0, 12.0, 20.0] {
        assert_eq!(sinking_hull_level(depth), 1.0, "{depth}");
    }
    assert!((sinking_hull_level(65.0) - 0.9).abs() < 1e-6);
    assert!((sinking_hull_level(100.0) - (60.0 + 40.0 * 10.0 / 18.0) / 100.0).abs() < 1e-6);
    assert!((sinking_hull_level(110.0) - 0.8).abs() < 1e-6);
    assert!((sinking_hull_level(155.0) - 0.7).abs() < 1e-6);
    for depth in [200.0, 350.0, 5000.0] {
        assert!((sinking_hull_level(depth) - 0.6).abs() < 1e-6, "{depth}");
    }
    assert_eq!(sinking_hull_level(f64::NAN), 1.0);
    // Through the decibel law: 0 dB near the surface, about −37.6 dB from 200 m.
    let db = |depth: f64| 20.0 * opensh_audio::level_gain(sinking_hull_level(depth)).log10();
    assert!(db(0.0).abs() < 1e-6);
    assert!(
        (db(100.0) + 94.0 * (1.0 - 0.8222222)).abs() < 1e-3,
        "{}",
        db(100.0)
    );
    assert!((db(200.0) + 37.6).abs() < 1e-3, "{}", db(200.0));
    // As a headphone contact: her hull at that level and its own pitch, more muffled far out.
    let near = sinking_hull_contact(0.0, 2000.0, 110.0, 20.0);
    assert!((near.engine_level - 0.8).abs() < 1e-6);
    assert_eq!(near.pitch, 1.0);
    assert!((near.margin - 0.95).abs() < 1e-12);
    assert_eq!(sinking_hull_contact(0.0, 60_000.0, 0.0, 20.0).margin, 0.0);
    let deep = hydrophone_mix(&sinking_hull_contact(0.0, 2000.0, 250.0, 20.0), 1.0);
    let shallow = hydrophone_mix(&sinking_hull_contact(0.0, 2000.0, 10.0, 20.0), 1.0);
    assert!((deep.level / shallow.level - 0.6).abs() < 1e-5);
    assert_eq!(deep.pitch, 1.0);
}

#[test]
fn the_sinking_sound_starts_more_than_5_m_under() {
    for depth in [-2.0, 0.0, 4.9, 5.0] {
        assert!(!sink_starts(depth), "{depth}");
    }
    for depth in [5.01, 6.0, 300.0] {
        assert!(sink_starts(depth), "{depth}");
    }
    assert!(!sink_starts(f64::NAN));
}

#[test]
fn the_sinking_sounds_range_comes_from_her_size() {
    // A model of 70 m bounding radius: heard in full within 28 m, out to 280 m.
    let (min, max) = sink_radii(70.0).expect("radii");
    assert!((min - 28.0).abs() < 1e-4 && (max - 280.0).abs() < 1e-4);
    assert_eq!(sink_radii(0.0), None);
    assert_eq!(sink_radii(f32::NAN), None);
    // Muted on the hydrophone (her hull is heard as a contact there), heard elsewhere.
    assert!(!heard_on_headphones(MixLayer::SinkingShip));
    assert!(heard_on_headphones(MixLayer::Other));
}

#[test]
fn a_models_radius_is_its_farthest_drawn_vertex() {
    use opensh_formats::container::ObjectId;
    use opensh_formats::scene::{Mesh, Node, NodeKind, Scene};
    let mesh = |id: u64, positions: Vec<[f32; 3]>| Mesh {
        id: ObjectId(id),
        unknown8: 0,
        positions,
        faces: Vec::new(),
        uvs: Vec::new(),
        uv_channels: Vec::new(),
        normals: None,
    };
    let node = |id: u64, parent: u64, mesh: u64, translation: [f32; 3], visible: bool| Node {
        id: ObjectId(id),
        sub: 100,
        parent: ObjectId(parent),
        mesh: ObjectId(mesh),
        flags: 0,
        visible,
        translation,
        rotation: [0.0; 3],
        materials: Vec::new(),
        vertex_colors: Vec::new(),
        kind: NodeKind::Plain,
    };
    // In the data's units of 10 m: a hull 6 units (60 m) from bow to stern, a mast on a
    // child node raised 1 unit, an invisible shadow far out.
    let mut scene = Scene::default();
    scene.meshes = vec![
        mesh(10, vec![[0.0, 0.0, 3.0], [0.0, 0.0, -3.0]]),
        mesh(11, vec![[0.0, 2.0, 2.0]]),
        mesh(12, vec![[50.0, 0.0, 0.0]]),
    ];
    scene.nodes = vec![
        node(1, 0, 10, [0.0; 3], true),
        node(2, 1, 11, [0.0, 1.0, 0.0], true),
        node(3, 0, 12, [0.0; 3], false),
    ];
    // The mast top: (0, 3, 2) units, √13 × 10 m.
    let r = model_radius(&scene).expect("a radius");
    assert!((r - 13f32.sqrt() * 10.0).abs() < 1e-3, "{r}");
    assert_eq!(model_radius(&Scene::default()), None);
}

#[test]
fn enemy_pings_by_loudness_and_place() {
    // The level is the simulation's loudness on the table's scale; at the hydrophone 3 more,
    // at most full.
    assert_eq!(ping_level(100.0, false), 1.0);
    assert!((ping_level(79.0, false) - 0.79).abs() < 1e-6);
    assert!((ping_level(79.0, true) - 0.82).abs() < 1e-6);
    assert_eq!(ping_level(99.0, true), 1.0);
    assert_eq!(ping_level(-5.0, false), 0.0);
    assert_eq!(ping_level(f64::NAN, true), 0.0);
    let s = snap();
    let ping = ev(SimEventKind::PingHeard {
        by: UnitId(1),
        target: UnitId(0),
        loudness: 85.0,
    });
    // Inside the submerged boat: the ping and its echo through the hull, both at 0.85.
    let cues = event_cues(&ping, &s, &ctx(Listening::Interior));
    assert_eq!(names(&cues), ["Sonar.Ping", "Sonar.Ping_Coat"]);
    assert!(cues.iter().all(|c| (c.volume - 0.85).abs() < 1e-6));
    // On the bridge or outside: not heard.
    for at in [
        Listening::Deck,
        Listening::AboveWater,
        Listening::BelowWater,
    ] {
        assert!(event_cues(&ping, &s, &ctx(at)).is_empty(), "{at:?}");
    }
}

#[test]
fn the_boats_fittings_are_lower_from_inside() {
    let at = DVec3::ZERO;
    for name in [
        "Submarine.DiveIn",
        "Submarine.ToSurface",
        "Submarine.TorpDoor",
    ] {
        let cue = Cue::at(name, at);
        assert_eq!(cue.volume, 1.0);
        assert_eq!(cue.heard_from(Listening::Interior).volume, 0.85, "{name}");
        assert_eq!(cue.heard_from(Listening::Deck).volume, 1.0, "{name}");
        assert_eq!(cue.heard_from(Listening::AboveWater).volume, 1.0, "{name}");
    }
    // Other sounds keep their level inside; a level already set is lowered from there.
    assert_eq!(
        Cue::at("Submarine.TanksFlood", at)
            .heard_from(Listening::Interior)
            .volume,
        1.0
    );
    let half = Cue::at("Submarine.DiveIn", at).level(0.5);
    assert!((half.heard_from(Listening::Interior).volume - 0.425).abs() < 1e-6);
    assert_eq!(Cue::at("X", at).level(-1.0).volume, 0.0);
    // The tube door of a torpedo fired from inside.
    let fired = ev(SimEventKind::TorpedoFired {
        shooter: UnitId(0),
        torpedo: UnitId(5),
        tube: 0,
        aimed: None,
    });
    let cues = event_cues(&fired, &snap(), &ctx(Listening::Interior));
    assert_eq!(cues[0].volume, 0.85);
    assert_eq!(cues[1].volume, 1.0, "the launch itself is not a fitting");
    let outside = event_cues(&fired, &snap(), &ctx(Listening::AboveWater));
    assert_eq!(outside[0].volume, 1.0);
}

fn ctx(listening: Listening) -> CueContext {
    CueContext {
        player: Some((UnitId(0), DVec3::new(0.0, -40.0, 0.0))),
        listening,
        pick: 5,
    }
}

fn ev(kind: SimEventKind) -> SimEvent {
    SimEvent {
        tick: Tick(0),
        kind,
    }
}

fn sounds(c: &[Cue]) -> Vec<&'static str> {
    c.iter().map(|c| c.sound).collect()
}

fn names(c: &[Cue]) -> Vec<&str> {
    c.iter().map(|c| c.sound).collect()
}

#[test]
fn guns_shells_and_aircraft() {
    let mut s = snap();
    s.units.push(opensh_sim::snapshot::UnitView {
        id: UnitId(1),
        kind: UnitKind::Aircraft,
        ..Default::default()
    });
    s.units[0].kind = UnitKind::Submarine;
    let c = ctx(Listening::AboveWater);
    let fired = |unit, target| {
        sounds(&event_cues(
            &ev(SimEventKind::GunFired {
                unit: UnitId(unit),
                mount: 0,
                position: DVec3::ZERO,
                target,
                time: 1.0,
            }),
            &s,
            &c,
        ))
    };
    assert_eq!(fired(0, None), ["Particles.P09_$Gun_muzzle_flash"]);
    assert_eq!(
        fired(0, Some(UnitId(1))),
        ["Particles.P02_$MGun_muzzle_flash"]
    );
    assert_eq!(
        fired(1, Some(UnitId(0))),
        ["Particles.P02_$MGun_muzzle_flash"]
    );
    let burst = sounds(&event_cues(
        &ev(SimEventKind::ShellBurst {
            position: DVec3::ZERO,
            air: false,
        }),
        &s,
        &c,
    ));
    assert_eq!(burst, ["Particles.P08_&Shell_water_explosion"]);
}

#[test]
fn each_gun_has_the_report_of_its_muzzle_effect() {
    let sounds = particle_sounds([
        "Particles.P02_$MGun_muzzle_flash",
        "Particles.P02_$MGun_muzzle_flash_hyd",
        "Particles.P03_$Big_muzzle_flash",
        "Particles.P09_$Gun_muzzle_flash",
        "Particles.P08_&Shell_water_explosion",
        "Weapons.ShellNoise",
    ]);
    let report = |effect: Option<&str>, calibre: f32| GunReport {
        effect: effect.map(str::to_string),
        calibre,
    };
    // The data's link decides: light flak the machine gun, a 4-inch the gun.
    assert_eq!(
        report_sound(&report(Some("$MGun_muzzle_flash"), 0.02), &sounds),
        "Particles.P02_$MGun_muzzle_flash"
    );
    assert_eq!(
        report_sound(&report(Some("$Gun_muzzle_flash"), 0.1016), &sounds),
        "Particles.P09_$Gun_muzzle_flash"
    );
    assert_eq!(
        report_sound(&report(Some("$Big_muzzle_flash"), 0.356), &sounds),
        "Particles.P03_$Big_muzzle_flash"
    );
    // An effect without a sound (or no link): by the bore.
    assert_eq!(
        report_sound(&report(Some("$AA_Gun_muzzle_flash"), 0.02), &sounds),
        "Particles.P02_$MGun_muzzle_flash"
    );
    assert_eq!(
        report_sound(&report(None, 0.12), &sounds),
        "Particles.P09_$Gun_muzzle_flash"
    );
    assert_eq!(
        report_sound(&report(None, 0.38), &sounds),
        "Particles.P03_$Big_muzzle_flash"
    );
    assert_ne!(mount_source(UnitId(1), 2), mount_source(UnitId(2), 1));
}

#[test]
fn depth_charges_by_distance_depth_and_place() {
    let near = DVec3::new(100.0, -50.0, 0.0);
    let far = DVec3::new(900.0, -30.0, 0.0);
    let deep = DVec3::new(100.0, -120.0, 0.0);
    let inside = ctx(Listening::Interior);
    let outside = ctx(Listening::AboveWater);
    assert_eq!(
        charge_cue(near, &inside).sound,
        "Particles.P05_DepthCharge_Explosion_int"
    );
    assert!(charge_cue(near, &inside).interior);
    assert_eq!(
        charge_cue(far, &inside).sound,
        "Particles.P14_@Depthcharge_deepwater"
    );
    assert_eq!(
        charge_cue(near, &outside).sound,
        "Particles.P05_@Depthcharge_explosion"
    );
    assert_eq!(
        charge_cue(deep, &outside).sound,
        "Particles.P14_@Depthcharge_deepwater"
    );
    let e = ev(SimEventKind::DepthChargeDetonated {
        position: near,
        strength: 1.0,
        range: 50.0,
    });
    assert_eq!(event_cues(&e, &snap(), &inside).len(), 1);
}

#[test]
fn torpedo_and_damage_events() {
    let s = snap();
    let c = ctx(Listening::Interior);
    let fired = ev(SimEventKind::TorpedoFired {
        shooter: UnitId(0),
        torpedo: UnitId(5),
        tube: 0,
        aimed: None,
    });
    let cues = event_cues(&fired, &s, &c);
    assert_eq!(names(&cues), ["Submarine.TorpDoor", "Submarine.TorpPush"]);
    assert!(cues[1].delay > 0.0 && cues[0].interior);
    let hit = ev(SimEventKind::TorpedoHit {
        torpedo: UnitId(5),
        target: UnitId(1),
        position: DVec3::X,
    });
    assert_eq!(
        names(&event_cues(&hit, &s, &c)),
        ["Particles.P11_@ref_torp_great_explosion"]
    );
    let damaged = ev(SimEventKind::Damaged {
        unit: UnitId(0),
        integrity: 0.5,
    });
    let cues = event_cues(&damaged, &s, &c);
    assert_eq!(cues.len(), 2);
    assert!(
        cues.iter()
            .all(|c| c.interior && c.sound.starts_with("Interior."))
    );
    // Someone else's damage is silent here.
    let other = ev(SimEventKind::Damaged {
        unit: UnitId(1),
        integrity: 0.5,
    });
    assert!(event_cues(&other, &s, &c).is_empty());
    let ping = ev(SimEventKind::PingHeard {
        by: UnitId(1),
        target: UnitId(0),
        loudness: 90.0,
    });
    assert_eq!(
        names(&event_cues(&ping, &s, &c)),
        ["Sonar.Ping", "Sonar.Ping_Coat"]
    );
    // The report makes no sound of its own (the ping that comes with it does).
    let report = ev(SimEventKind::Pinged {
        by: UnitId(1),
        target: UnitId(0),
    });
    assert!(event_cues(&report, &s, &c).is_empty());
}

#[test]
fn places_curves_and_bands() {
    assert_eq!(listening(Vantage::Station, 8.0), Listening::Interior);
    assert_eq!(listening(Vantage::Station, -3.0), Listening::Interior);
    assert_eq!(listening(Vantage::Deck, 5.0), Listening::Deck);
    assert_eq!(listening(Vantage::Outside, 5.0), Listening::AboveWater);
    assert_eq!(listening(Vantage::Outside, -3.0), Listening::BelowWater);
    assert_eq!(environment(Listening::Interior).exterior_cutoff_hz, 800.0);
    assert_eq!(
        environment(Listening::BelowWater).rolloff,
        opensh_audio::spatial::ROLLOFF_WATER
    );
    assert_eq!(environment(Listening::Deck).rolloff, 1.0);
    assert_eq!(compression_mix(1), (1.0, 1.0));
    assert_eq!(compression_mix(32), (0.0, 0.0));
    let b = beds(Listening::Deck, 10.0, true);
    assert_eq!(b[0].0, "Ambient.OceanSkyline");
    assert!((b[0].1 - crate::ambience::sea_level(10.0)).abs() < 1e-6);
    assert_eq!(
        beds(Listening::Deck, 3.0, false)[0],
        ("Ambient.OceanSkylineLight", 1.0)
    );
    assert_eq!(b[1], ("Ambient.RainLocal", 1.0));
    assert_eq!(
        beds(Listening::AboveWater, 10.0, true)[1],
        ("Ambient.Rain", 1.0)
    );
    assert_eq!(
        beds(Listening::Interior, 10.0, true),
        [("Ambient.Interior", 1.0)]
    );
}

#[test]
fn diving_and_surfacing() {
    let surfaced = DiveState {
        surfaced: true,
        ordered_depth: 4.5,
        surface_depth: 4.5,
        crash: false,
        crash_allowed: true,
    };
    let ordered = DiveState {
        ordered_depth: 30.0,
        ..surfaced
    };
    let under = DiveState {
        surfaced: false,
        ..ordered
    };
    let at = DVec3::ZERO;
    // The bell comes with the crew's answer (`order_cues`), the tanks as they flood.
    let cues = dive_cues(surfaced, ordered, at, true, true);
    assert_eq!(names(&cues), ["Submarine.TanksFlood"]);
    assert!(cues[0].at.is_none() && cues[0].interior);
    // Heard from outside: from the boat.
    assert_eq!(
        dive_cues(surfaced, ordered, at, false, true)[0].at,
        Some(at)
    );
    // A crash dive ordered on the surface: the vents opening later floods nothing anew.
    let crashing = DiveState {
        crash: true,
        ..ordered
    };
    assert!(dive_cues(ordered, crashing, at, true, true).is_empty());
    assert_eq!(
        names(&dive_cues(ordered, under, at, true, true)),
        ["Submarine.DiveIn"]
    );
    assert!(dive_cues(ordered, under, at, true, false).is_empty());
    let blow = DiveState {
        ordered_depth: 0.0,
        ..under
    };
    assert_eq!(
        names(&dive_cues(under, blow, at, true, true)),
        ["Submarine.TanksBlow"]
    );
    assert_eq!(
        names(&dive_cues(blow, surfaced, at, false, true)),
        ["Submarine.ToSurface"]
    );
    assert!(dive_cues(under, under, at, true, true).is_empty());
}

#[test]
fn a_crash_dive_rings_the_bell_with_the_dive_sequence() {
    let surfaced = DiveState {
        surfaced: true,
        ordered_depth: 4.5,
        surface_depth: 4.5,
        crash: false,
        crash_allowed: true,
    };
    let under = DiveState {
        surfaced: false,
        ordered_depth: 40.0,
        ..surfaced
    };
    let at = DVec3::new(1.0, 2.0, 3.0);
    // A crash dive, surfaced or not: the sequence once and the bell together, with the
    // crew's answer; the bell rings on for 10 s and is cut, the sequence plays as the
    // table has it.
    for before in [surfaced, under] {
        let cues = order_cues(&Command::CrashDive, &before, at, true);
        assert_eq!(
            names(&cues),
            ["Submarine.DiveSequence", "Submarine.DiveSiren"]
        );
        assert!(cues.iter().all(|c| c.delay == 0.0));
        assert!(cues.iter().all(|c| c.interior && c.at.is_none()));
        assert_eq!(cues[0].ring, None);
        assert_eq!(cues[1].ring, Some(10.0));
    }
    // Outside: from the boat.
    assert!(
        order_cues(&Command::CrashDive, &surfaced, at, false)
            .iter()
            .all(|c| c.at == Some(at))
    );
    // A dive ordered on the surface: the sequence alone, no bell. A depth order dived,
    // or the surface depth, plays nothing; nor does any other order.
    let normal = order_cues(&Command::Depth(12.0), &surfaced, at, true);
    assert_eq!(names(&normal), ["Submarine.DiveSequence"]);
    assert_eq!(normal[0].ring, None);
    assert!(order_cues(&Command::Depth(5.0), &surfaced, at, true).is_empty());
    assert!(order_cues(&Command::Depth(60.0), &under, at, true).is_empty());
    assert!(order_cues(&Command::Telegraph(EngineOrder::Flank), &surfaced, at, true).is_empty());
}

#[test]
fn an_ignored_crash_dive_rings_no_bell() {
    // Crash depth 80 m (the depths a boat's view carries): the test the helm uses decides.
    let depths = opensh_sim::physics::Depths {
        crash: 80.0,
        ..Default::default()
    };
    let at = DVec3::ZERO;
    let dived = |keel: f64| DiveState {
        surfaced: false,
        ordered_depth: keel,
        surface_depth: depths.surface,
        crash: false,
        crash_allowed: opensh_sim::physics::vertical::crash_allowed(&depths, keel),
    };
    // From 30 m: the bell and the dive sequence.
    assert_eq!(
        names(&order_cues(&Command::CrashDive, &dived(30.0), at, true)),
        ["Submarine.DiveSequence", "Submarine.DiveSiren"]
    );
    // From 90 m, or at the crash depth itself: the order is ignored, nothing sounds.
    for keel in [90.0, 80.0] {
        assert!(!dived(keel).crash_allowed, "{keel} m");
        assert!(order_cues(&Command::CrashDive, &dived(keel), at, true).is_empty());
        assert!(order_cues(&Command::CrashDive, &dived(keel), at, false).is_empty());
    }
}

/// A boat whose shafts turn at `rpm` on the diesels or the motors, `depth` m down.
fn boat(on_diesels: bool, rpm: f32, depth: f64) -> OwnBoat {
    OwnBoat {
        submarine: true,
        on_diesels,
        shaft_rpm: rpm,
        reference_rpm: if on_diesels {
            DIESEL_REFERENCE_RPM
        } else {
            MOTOR_REFERENCE_RPM
        },
        depth,
        hull_under: depth > 8.0,
    }
}

/// Through the change from the diesels to the motors the note follows the shafts:
/// falling with them towards two thirds of the recording, silent once they nearly stop,
/// rising again with the motors' revolutions.
#[test]
fn engine_note_follows_the_shafts_through_the_changeover() {
    // Shaft revolutions as the simulation gives them: 0.8 of 480 fading to nothing, then
    // the motors at 0.8 of 290.
    let diesel = [384.0f32, 250.0, 120.0, 40.0, 6.0, 2.0];
    let motors = [2.0f32, 100.0, 200.0, 232.0];
    let mix = |rpm: f32, on_diesels: bool| {
        let b = boat(on_diesels, rpm, 0.0);
        b.mix(b.engine_loop(Listening::Interior), Listening::Interior)
    };
    let fade: Vec<_> = diesel.iter().map(|r| mix(*r, true)).collect();
    assert!(fade.windows(2).all(|w| w[1].1 <= w[0].1), "{fade:?}");
    assert!((fade[3].1 - (0.66 + 0.34 * 40.0 / 240.0)).abs() < 1e-5);
    assert_eq!(fade[5].0, 0.0, "silent as the shafts nearly stop");
    let rise: Vec<_> = motors.iter().map(|r| mix(*r, false)).collect();
    assert_eq!(rise[0].0, 0.0);
    assert!(
        rise.windows(2)
            .all(|w| w[1].1 >= w[0].1 && w[1].0 >= w[0].0)
    );
    assert!((rise[3].1 - engine_pitch(MOTOR_REFERENCE_RPM, 232.0)).abs() < 1e-6);
}

#[test]
fn engine_pitch_and_volume_follow_the_revolutions() {
    // 0.66 at rest, the recording at the reference revolutions, 1.45 at twice them and on.
    assert!((engine_pitch(240.0, 0.0) - 0.66).abs() < 1e-6);
    assert!((engine_pitch(240.0, 120.0) - 0.83).abs() < 1e-6);
    assert!((engine_pitch(240.0, 240.0) - 1.0).abs() < 1e-6);
    assert!((engine_pitch(240.0, 360.0) - 1.225).abs() < 1e-6);
    assert!((engine_pitch(240.0, 480.0) - 1.45).abs() < 1e-6);
    assert_eq!(engine_pitch(240.0, 900.0), engine_pitch(240.0, 480.0));
    assert_eq!(engine_pitch(240.0, -240.0), 1.0, "astern alike");
    // A boat diesel (rated 480 rpm) at the telegraph's steps.
    let telegraph = opensh_sim::physics::Telegraph::STOCK;
    let at = |o| engine_pitch(DIESEL_REFERENCE_RPM, 480.0 * telegraph.fraction(o) as f32);
    assert!((at(EngineOrder::Slow) - 0.932).abs() < 1e-3);
    assert!((at(EngineOrder::Flank) - 1.45).abs() < 1e-6);
    // The boat's level: 0.90 at a crawl, 0.98 at the reference, 1 at twice it; silent at
    // 4 rpm and below.
    assert!((boat(true, 4.5, 0.0).engine_level() - (0.9 + 0.08 * 4.5 / 240.0)).abs() < 1e-6);
    assert!((boat(true, 240.0, 0.0).engine_level() - 0.98).abs() < 1e-6);
    assert_eq!(boat(true, 480.0, 0.0).engine_level(), 1.0);
    assert_eq!(boat(true, 4.0, 0.0).engine_level(), 0.0);
    // Inside the hull the engine and screws at 86 %.
    let full = boat(true, 480.0, 0.0);
    assert!((full.mix(OwnLoop::DieselEx, Listening::Interior).0 - 0.86).abs() < 1e-6);
    // Outside above the water the diesels at 0.97 of the screws; under the water both in
    // full.
    assert!((full.mix(OwnLoop::DieselEx, Listening::AboveWater).0 - 0.97).abs() < 1e-6);
    assert_eq!(full.mix(OwnLoop::Propeller, Listening::AboveWater).0, 1.0);
    assert_eq!(full.mix(OwnLoop::DieselUw, Listening::BelowWater).0, 1.0);
    // Deeper, a little lower outside (to 0.97), silent once the hull is under.
    let low = boat(true, 480.0, 5.0)
        .mix(OwnLoop::Propeller, Listening::AboveWater)
        .0;
    assert!((low - 0.9775).abs() < 1e-5);
    assert_eq!(
        boat(true, 480.0, 9.0)
            .mix(OwnLoop::Propeller, Listening::AboveWater)
            .0,
        0.0
    );
    // The screws share the engine's pitch and level inside.
    assert_eq!(
        full.mix(OwnLoop::Propeller, Listening::Interior),
        full.mix(OwnLoop::DieselEx, Listening::Interior)
    );
    // All stop: quiet.
    let stopped = boat(true, 0.0, 0.0);
    assert_eq!(stopped.mix(OwnLoop::DieselEx, Listening::Deck).0, 0.0);
    assert_eq!(stopped.mix(OwnLoop::Propeller, Listening::Deck).0, 0.0);
}

#[test]
fn the_own_boat_from_the_players_view() {
    // A boat rated 480 rpm on the diesels at half revolutions: 240 rpm, the diesels'
    // reference, so the recording's own pitch.
    let mut p = opensh_sim::snapshot::PlayerView {
        on_diesels: true,
        shaft_share: 0.5,
        rated_rpm: 480.0,
        keel_depth: 4.8,
        hull_under_depth: 10.5,
        ..Default::default()
    };
    let b = OwnBoat::of(&p, 1.0);
    assert!(b.submarine && b.on_diesels && !b.hull_under);
    assert_eq!((b.shaft_rpm, b.reference_rpm, b.depth), (240.0, 240.0, 1.0));
    assert_eq!(b.pitch(), 1.0);
    // On the motors (rated 290) at full: 290 against 150.
    p.on_diesels = false;
    p.rated_rpm = 290.0;
    p.shaft_share = -1.0;
    let m = OwnBoat::of(&p, 20.0);
    assert_eq!((m.shaft_rpm, m.reference_rpm), (290.0, 150.0));
    assert!((m.pitch() - (1.0 + 0.45 * 140.0 / 150.0)).abs() < 1e-6);
    // The whole hull under.
    p.keel_depth = 11.0;
    assert!(OwnBoat::of(&p, 20.0).hull_under);
    // A ship as the player's unit: its note at half its rating, no depth.
    let ship = opensh_sim::snapshot::PlayerView {
        shaft_share: 0.5,
        rated_rpm: 120.0,
        ..Default::default()
    };
    let s = OwnBoat::of(&ship, 7.0);
    assert!(!s.submarine && !s.hull_under);
    assert_eq!((s.shaft_rpm, s.reference_rpm, s.depth), (60.0, 60.0, 0.0));
}

#[test]
fn wake_and_wave_lap_by_depth() {
    // The wake rides on the screws: full to 2 m, gone past about 5.9 m.
    let w = |depth: f64| {
        boat(true, 480.0, depth)
            .mix(OwnLoop::Wake, Listening::AboveWater)
            .0
    };
    assert_eq!(w(1.0), 1.0);
    // At 4 m: the wake's share times the screws' (a little lower outside, 1 − 2 × 0.0075).
    assert!((w(4.0) - (1.0 - 2.0 * 0.1525) * 0.985).abs() < 1e-5);
    assert!(w(5.9) > 0.39);
    assert_eq!(w(6.0), 0.0);
    // Heard from under the water a touch lower.
    let uw = boat(true, 480.0, 1.0)
        .mix(OwnLoop::Wake, Listening::BelowWater)
        .0;
    assert!((uw - 0.97).abs() < 1e-6);
    // The waves lap only lying still and shallow, for an ear above the water.
    let lap =
        |rpm: f32, depth: f64, at: Listening| boat(true, rpm, depth).mix(OwnLoop::WaveLap, at).0;
    assert_eq!(lap(0.0, 0.0, Listening::Deck), 1.0);
    assert!((lap(0.0, 4.0, Listening::AboveWater) - 0.8).abs() < 1e-6);
    assert!((lap(0.0, 5.9, Listening::AboveWater) - 0.705).abs() < 1e-6);
    assert_eq!(lap(0.0, 6.5, Listening::AboveWater), 0.0);
    assert_eq!(lap(5.0, 0.0, Listening::Deck), 0.0);
    assert_eq!(lap(0.0, 0.0, Listening::Interior), 0.0);
}

#[test]
fn ship_engines_and_screws_follow_the_shafts() {
    // A ship rated 100 rpm, recorded at half of it.
    let reference = ship_reference_rpm(100.0, DEFAULT_STANDBY_SHARE);
    assert_eq!(reference, 50.0);
    assert_eq!(ship_engine(reference, 0.0), (0.0, 0.66));
    assert_eq!(ship_engine(reference, 2.0).0, 0.0, "cut out at 2 rpm");
    let (level, pitch) = ship_engine(reference, 50.0);
    assert!((level - 0.98).abs() < 1e-6 && (pitch - 1.0).abs() < 1e-6);
    let (level, pitch) = ship_engine(reference, 100.0);
    assert!((level - 1.0).abs() < 1e-6 && (pitch - 1.45).abs() < 1e-6);
    assert!((ship_engine(reference, 25.0).0 - 0.96).abs() < 1e-6);
    // The screw beat: 0.66 up to 12 rpm, then 0.84 per 36 rpm, at most 1.5; a fast engine
    // (reference 100 rpm or more) counts a tenth.
    assert_eq!(screw_beat_pitch(50.0, 10.0), 0.66);
    assert!((screw_beat_pitch(50.0, 48.0) - 1.5).abs() < 1e-5);
    assert!((screw_beat_pitch(50.0, 30.0) - (0.66 + 18.0 * 0.84 / 36.0)).abs() < 1e-5);
    assert!((screw_beat_pitch(150.0, 300.0) - (0.66 + 18.0 * 0.84 / 36.0)).abs() < 1e-5);
    assert_eq!(
        screw_beat_pitch(99.0, 300.0),
        1.5,
        "a slow engine counts every rpm"
    );
    assert_eq!(screw_beat_pitch(150.0, 100.0), 0.66);
    assert_eq!(screw_beat_pitch(50.0, -48.0), screw_beat_pitch(50.0, 48.0));
    // Aircraft: as heard from the boat.
    assert_eq!(aircraft_heard(Listening::Deck, 0.0), 1.0);
    assert_eq!(aircraft_heard(Listening::BelowWater, 0.0), 0.0);
    assert!((aircraft_heard(Listening::Interior, 2.0) - 0.88).abs() < 1e-6);
    assert!((aircraft_heard(Listening::Interior, 10.0) - 0.44).abs() < 1e-6);
    assert_eq!(aircraft_heard(Listening::Interior, 20.0), 0.0);
}

#[test]
fn the_switch_between_diesels_and_motors_is_instant() {
    // One tick on the diesels, the next on the motors (the simulation's switch): the
    // diesel loop goes silent and the motors' loop sounds at once, at its own scale.
    // At the same share of each plant's reference revolutions: the same note.
    let before = boat(true, 0.8 * DIESEL_REFERENCE_RPM, 12.0);
    let after = boat(false, 0.8 * MOTOR_REFERENCE_RPM, 12.0);
    let at = Listening::Interior;
    assert!(before.mix(OwnLoop::DieselEx, at).0 > 0.8);
    assert_eq!(before.mix(OwnLoop::ElectricEx, at).0, 0.0);
    assert_eq!(after.mix(OwnLoop::DieselEx, at).0, 0.0);
    assert!(after.mix(OwnLoop::ElectricEx, at).0 > 0.8);
    assert!(
        (before.mix(OwnLoop::DieselEx, at).1 - after.mix(OwnLoop::ElectricEx, at).1).abs() < 1e-6
    );
}
