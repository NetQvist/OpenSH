use super::*;
use opensh_sim::Tick;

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
    let on = hydrophone_mix(0.0, 0.5, 0.5, 1.0);
    let near = hydrophone_mix(8f64.to_radians(), 0.5, 0.5, 1.0);
    let off = hydrophone_mix(90f64.to_radians(), 0.5, 0.5, 1.0);
    assert!(
        on.gain > near.gain && near.gain > 4.0 * off.gain,
        "{on:?} {near:?} {off:?}"
    );
    assert!(on.occlusion < near.occlusion && near.occlusion < off.occlusion);
    // Nearer inside the range: louder; the volume knob scales it; faster: higher.
    assert!(hydrophone_mix(0.0, 0.9, 0.5, 1.0).gain > on.gain);
    assert!((hydrophone_mix(0.0, 0.5, 0.5, 0.5).gain - 0.5 * on.gain).abs() < 1e-6);
    assert!(hydrophone_mix(0.0, 0.5, 1.0, 1.0).pitch > on.pitch);
    // At the range's edge still faintly heard.
    assert!(hydrophone_mix(0.0, 0.0, 0.0, 1.0).gain > 0.1);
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
    let (p0, v0) = engine_curve(0.3);
    let (p1, v1) = engine_curve(1.0);
    assert!(p1 > p0 && v1 > v0 && (p1 - 1.15).abs() < 1e-6);
    assert_eq!(compression_mix(1), (1.0, 1.0));
    assert_eq!(compression_mix(32), (0.0, 0.0));
    let b = beds(Listening::Deck, 10.0, 2);
    assert_eq!(b[0].0, "Ambient.OceanSkyline");
    assert_eq!(b[2], ("Ambient.RainLocal", 1.0));
    assert_eq!(
        beds(Listening::Interior, 10.0, 2),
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

/// A stock Type VIIC-like boat: draught 4.8 m, tower top 5.7 m above the waterline,
/// diesels 480 rpm, motors 290 rpm.
fn boat(on_diesels: bool, share: f32, keel: f64) -> OwnBoat {
    let rated = if on_diesels { 480.0 } else { 290.0 };
    OwnBoat {
        submarine: true,
        on_diesels,
        shaft_share: share,
        shaft_rpm: share * rated,
        keel_depth: keel,
        surfaced_keel: 4.8,
        hull_under: 10.5,
        speed_share: share,
    }
}

/// Through the change from the diesels to the motors (the observer, 2026-12-14) the
/// note follows the shafts: falling with them to the idle floor, silent once they
/// nearly stop, rising again with the motors' revolutions.
#[test]
fn engine_note_follows_the_shafts_through_the_changeover() {
    // Shaft revolutions as the simulation gives them: 0.8 of 480 fading to nothing, then
    // the motors at 0.8 of 290.
    let diesel = [384.0f32, 250.0, 120.0, 40.0, 6.0, 2.0];
    let motors = [2.0f32, 100.0, 200.0, 232.0];
    let mix = |rpm: f32, rated: f32, on_diesels: bool| {
        let b = boat(on_diesels, rpm / rated, 0.0);
        b.mix(b.engine_loop(Listening::Interior), Listening::Interior)
    };
    let fade: Vec<_> = diesel.iter().map(|r| mix(*r, 480.0, true)).collect();
    assert!(fade.windows(2).all(|w| w[1].1 <= w[0].1), "{fade:?}");
    assert!((fade[3].1 - DEAD_SLOW_PITCH).abs() < 1e-6, "idle floor");
    assert_eq!(fade[5].0, 0.0, "silent as the shafts nearly stop");
    let rise: Vec<_> = motors.iter().map(|r| mix(*r, 290.0, false)).collect();
    assert_eq!(rise[0].0, 0.0);
    assert!(
        rise.windows(2)
            .all(|w| w[1].1 >= w[0].1 && w[1].0 >= w[0].0)
    );
    assert!((rise[3].1 - engine_pitch(0.8)).abs() < 1e-3);
}

#[test]
fn engine_pitch_and_volume_follow_the_revolutions() {
    // About 2/3 of the recorded pitch at Ahead Slow (0.40), exactly it at full.
    assert!((engine_pitch(0.40) - 0.67).abs() < 1e-4);
    assert!((engine_pitch(1.0) - 1.0).abs() < 1e-6);
    assert!(engine_pitch(0.6) > engine_pitch(0.4));
    // Past the rating it keeps climbing, to about 1.45 at twice rated, then holds.
    assert!((engine_pitch(2.0) - 1.45).abs() < 1e-6);
    assert!(engine_pitch(1.5) > 1.0 && engine_pitch(1.5) < 1.45);
    assert_eq!(engine_pitch(3.0), engine_pitch(2.0));
    // Volume barely changes: 90 % at a crawl, 98 % at full; cut out under 3 rpm.
    assert!((engine_volume(0.0, 3.0) - 0.90).abs() < 1e-6);
    assert!((engine_volume(1.0, 480.0) - 0.98).abs() < 1e-6);
    assert_eq!(engine_volume(0.004, 2.0), 0.0);
    // Motors and diesels at the same telegraph step: the same relative pitch.
    let standard = opensh_sim::physics::Telegraph::STOCK.fraction(EngineOrder::Standard);
    let d = boat(true, standard as f32, 4.8).mix(OwnLoop::DieselEx, Listening::Deck);
    let e = boat(false, standard as f32, 40.0).mix(OwnLoop::ElectricEx, Listening::Interior);
    assert_eq!(d.1, e.1);
    // Inside the hull everything at 86 %.
    let full = boat(true, 1.0, 4.8);
    assert!((full.mix(OwnLoop::DieselEx, Listening::Interior).0 - 0.86 * 0.98).abs() < 1e-6);
    assert!((full.mix(OwnLoop::DieselEx, Listening::AboveWater).0 - 0.98).abs() < 1e-6);
    // The screws share the engine's pitch and volume.
    assert_eq!(
        full.mix(OwnLoop::Propeller, Listening::Interior),
        full.mix(OwnLoop::DieselEx, Listening::Interior)
    );
    // All stop: quiet.
    let stopped = boat(true, 0.0, 4.8);
    assert_eq!(stopped.mix(OwnLoop::DieselEx, Listening::Deck).0, 0.0);
    assert_eq!(stopped.mix(OwnLoop::Propeller, Listening::Deck).0, 0.0);
}

#[test]
fn the_switch_between_diesels_and_motors_is_instant() {
    // One tick on the diesels, the next on the motors (the simulation's switch): the
    // diesel loop goes silent and the motors' loop sounds at once, at its own scale.
    let before = boat(true, 0.8, 12.0);
    let after = boat(false, 0.8, 12.0);
    let at = Listening::Interior;
    assert!(before.mix(OwnLoop::DieselEx, at).0 > 0.8);
    assert_eq!(before.mix(OwnLoop::ElectricEx, at).0, 0.0);
    assert_eq!(after.mix(OwnLoop::DieselEx, at).0, 0.0);
    assert!(after.mix(OwnLoop::ElectricEx, at).0 > 0.8);
    assert_eq!(
        before.mix(OwnLoop::DieselEx, at).1,
        after.mix(OwnLoop::ElectricEx, at).1
    );
}
