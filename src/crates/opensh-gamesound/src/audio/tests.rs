use super::boat::creak_state;
use super::loops::{Loop, own_loop, unit_loop};
use super::*;

#[test]
fn creaks_only_inside_and_by_depth() {
    // A healthy stock Type VIIC: effective crush depth 346 m (the `.zon` hull's; the stress
    // is the keel depth's share of it, so the levels begin at about 115, 173 and 231 m).
    let mut p = opensh_sim::snapshot::PlayerView {
        surfaced: false,
        keel_depth: 120.0,
        crush_depth: Some(346.0),
        ..Default::default()
    };
    let creaks = HullCreaks::new(
        CreakConfig {
            reference_depth: 1.0,
            ..CreakConfig::default()
        },
        1,
    );
    let level = |s: Option<HullState>| s.map(|s| creaks.level(creaks.stress(&s)));
    // Inside: level 2 between about 115 and 173 m.
    assert_eq!(level(creak_state(&p, 1.0, 0.0, true, 1)), Some(2));
    // Outside the hull (deck, external camera) or time compressed: nothing.
    assert_eq!(creak_state(&p, 1.0, 0.0, false, 1), None);
    assert_eq!(creak_state(&p, 1.0, 0.0, true, 2), None);
    // At 240 m: the worst level.
    p.keel_depth = 240.0;
    assert_eq!(level(creak_state(&p, 1.0, 0.0, true, 1)), Some(4));
    // Half the hull gone (crush depth 10 + 336 / 2 = 178 m): 120 m now creaks at the
    // worst level too.
    p.keel_depth = 120.0;
    p.crush_depth = Some(178.0);
    assert_eq!(level(creak_state(&p, 0.5, 0.0, true, 1)), Some(4));
    // Surfaced: nothing.
    p.surfaced = true;
    assert_eq!(creak_state(&p, 1.0, 0.0, true, 1), None);
}

fn lp(name: &str) -> Loop {
    Loop {
        name: name.into(),
        kind: LoopKind::of(name),
        lod: crate::unit_sounds::Lod::Any,
        own: sound_map::OwnLoop::of(name),
        gains: ChannelGains::default(),
        table_level: 1.0,
        table_pitch: 1.0,
        radius: 1000.0,
        offset: None,
        voice: None,
        volume: 0.0,
        pitch: 1.0,
    }
}

#[test]
fn a_missing_voice_language_is_silent() {
    // German only (like OAE), with a line at the folder root.
    let all = [
        "data/Sound/Speech/1/SoM_K_Contact.ogg",
        "data/Sound/Speech/SoM_K_IncomingTorpedo.ogg",
        "data/Sound/Other/1/SoM_K_X.ogg",
    ];
    let list = |dir: &str| -> Vec<String> {
        all.iter()
            .filter(|p| p.starts_with(&format!("{dir}/")))
            .map(|p| p.to_string())
            .collect()
    };
    assert!(
        speech_index_of(list, false).is_empty(),
        "no English fallback"
    );
    let german = speech_index_of(list, true);
    assert_eq!(german.len(), 2);
    assert_eq!(german.sets(), vec![1]);
    // Both languages present: each reads its own folder.
    let both = [
        "data/Sound/Speech/1/SoM_K_Contact.ogg",
        "data/Sound/Speech_En/1/SoM_K_Contact.ogg",
        "data/Sound/Speech_En/2/SoM_K_Contact.ogg",
    ];
    let list = |dir: &str| -> Vec<String> {
        both.iter()
            .filter(|p| p.starts_with(&format!("{dir}/")))
            .map(|p| p.to_string())
            .collect()
    };
    assert_eq!(speech_index_of(list, true).sets(), vec![1]);
    assert_eq!(speech_index_of(list, false).sets(), vec![1, 2]);
}

#[test]
fn output_parsing() {
    assert_eq!(Output::parse("device").unwrap(), Output::Device);
    assert_eq!(Output::parse("null").unwrap(), Output::Null);
    assert_eq!(Output::parse("off").unwrap(), Output::Off);
    assert_eq!(
        Output::parse("offline:out/a.wav").unwrap(),
        Output::Offline {
            path: Some(PathBuf::from("out/a.wav")),
            sample_rate: 48_000
        }
    );
    assert!(Output::parse("offline:").is_err());
    assert!(Output::parse("speaker").is_err());
}

#[test]
fn own_boat_engines_follow_the_state() {
    // A stock VIIC-like boat on the diesels at Full (0.80 of 480 rpm), surfaced.
    let mut p = opensh_sim::snapshot::PlayerView {
        telegraph: opensh_sim::EngineOrder::Full,
        max_speed_surfaced: 8.0,
        max_speed_submerged: 4.0,
        on_diesels: true,
        shaft_share: 0.8,
        rated_rpm: 480.0,
        keel_depth: 4.8,
        hull_under_depth: 10.5,
        depths: opensh_sim::physics::Depths {
            keel: 4.8,
            ..p_depths()
        },
        ..Default::default()
    };
    let diesel = lp("Submarine.UB9.Engine.DieselEx");
    let electric = lp("Submarine.UB9.Engine.ElectricEx");
    let wake = lp("Submarine.Shipwake");
    let above = Listening::AboveWater;
    // (The third argument: the boat's depth, m.)
    assert!(own_loop(&diesel, Some(&p), 0.0, above).0 > 0.5);
    assert_eq!(own_loop(&electric, Some(&p), 0.0, above).0, 0.0);
    assert!(own_loop(&wake, Some(&p), 0.0, above).0 > 0.5);
    // Submerged on the motors (the simulation's switch), heard inside.
    p.surfaced = false;
    p.on_diesels = false;
    p.rated_rpm = 290.0;
    p.keel_depth = 40.0;
    let inside = Listening::Interior;
    assert_eq!(own_loop(&diesel, Some(&p), 35.0, inside).0, 0.0);
    assert!(own_loop(&electric, Some(&p), 35.0, inside).0 > 0.5);
    assert_eq!(own_loop(&wake, Some(&p), 35.0, inside).0, 0.0);
    p.shaft_share = 0.0;
    assert_eq!(own_loop(&electric, Some(&p), 35.0, inside).0, 0.0);
    // Ships: faster shafts, higher engine note and screw beat, a little louder; silent at
    // all stop. A ship rated 120 rpm recorded at half of it.
    let engine = lp("Ship.Cargo.Engine");
    let prop = lp("Ship.Cargo.Propeller");
    let ship = |share: f64| opensh_sim::snapshot::UnitView {
        kind: UnitKind::Ship,
        shaft_rpm: 120.0 * share,
        shaft_share: share,
        ..Default::default()
    };
    let deck = Listening::Deck;
    let slow = unit_loop(&engine, &ship(0.3), 0.5, false, deck);
    let fast = unit_loop(&engine, &ship(1.0), 0.5, false, deck);
    assert!(fast.1 > slow.1 && fast.0 > slow.0);
    assert!((fast.1 - 1.45).abs() < 1e-6 && (fast.0 - 1.0).abs() < 1e-6);
    let screws = unit_loop(&prop, &ship(1.0), 0.5, false, deck);
    assert!(screws.1 > unit_loop(&prop, &ship(0.3), 0.5, false, deck).1);
    assert_eq!(unit_loop(&prop, &ship(0.0), 0.5, false, deck).0, 0.0);
    // Heard inside the boat a touch lower.
    let inside = unit_loop(&engine, &ship(1.0), 0.5, false, Listening::Interior);
    assert!((inside.0 - 0.99).abs() < 1e-6);
    // Her wake: at her engine's level, a touch lower heard under the water, silent for a
    // submerged unit.
    let wake = lp("Ship.Cargo.Wake");
    assert_eq!(wake.kind, crate::unit_sounds::LoopKind::Wake);
    assert_eq!(unit_loop(&wake, &ship(1.0), 0.5, false, deck), (1.0, 1.0));
    let under = unit_loop(&wake, &ship(1.0), 0.5, false, Listening::BelowWater);
    assert!((under.0 - 0.97).abs() < 1e-6 && under.1 == 1.0);
    assert_eq!(unit_loop(&wake, &ship(1.0), 0.5, true, deck), (0.0, 1.0));
    // Aircraft: a steady cruise note on the engine, whatever the shafts say.
    let plane = opensh_sim::snapshot::UnitView {
        kind: UnitKind::Aircraft,
        ..Default::default()
    };
    let aero = lp("Plane.Engine");
    assert_eq!(aero.kind, crate::unit_sounds::LoopKind::Engine);
    assert_eq!(
        unit_loop(&aero, &plane, 0.5, false, deck),
        sound_map::AIRCRAFT_ENGINE
    );
    assert_eq!(unit_loop(&aero, &plane, 0.5, false, deck), (1.0, 1.15));
}

fn p_depths() -> opensh_sim::physics::Depths {
    opensh_sim::snapshot::PlayerView::default().depths
}

#[test]
fn random_is_seeded() {
    let mut a = 7u64;
    let mut b = 7u64;
    assert_eq!(next_random(&mut a), next_random(&mut b));
    assert_ne!(next_random(&mut a), 7);
}

#[test]
fn speech_folders_come_from_the_language_table() {
    // A set that moves the German voices elsewhere is followed; without the table or the
    // entry the usual folders.
    let cfg = b"[Speech]\r\n0=data\\Sound\\Speech_En\\\r\n1=data\\Sound\\Voices_De\\\r\n";
    assert_eq!(speech_folder(Some(cfg), true), "data/Sound/Voices_De");
    assert_eq!(speech_folder(Some(cfg), false), "data/Sound/Speech_En");
    assert_eq!(speech_folder(None, true), "data/Sound/Speech");
    assert_eq!(
        speech_folder(Some(b"[Other]\r\n"), false),
        "data/Sound/Speech_En"
    );
}

#[test]
fn the_hydrophone_mutes_the_engines_music_and_gramophone() {
    use sound_map::{MixLayer as L, heard_on_headphones};
    for muted in [
        L::OwnBoat,
        L::UnitLoop,
        L::AircraftEngine,
        L::Music,
        L::Gramophone,
    ] {
        assert!(!heard_on_headphones(muted), "{muted:?}");
    }
    for kept in [
        L::Speech,
        L::SonarPing,
        L::HydrophoneContact,
        L::Bed,
        L::Other,
    ] {
        assert!(heard_on_headphones(kept), "{kept:?}");
    }
}
