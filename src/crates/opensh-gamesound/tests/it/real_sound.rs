//! Real-data tests of the game's sound: the simulation's snapshot through `GameAudio` into
//! the offline mixer. Ignored by default; roots from `OPENSH_DATA`.

use glam::{DVec3, Vec3};
use opensh_gamesound::audio::{AudioFrame, AudioOptions, Ears, GameAudio, Output};
use opensh_gamesound::sound_map::{
    DIESEL_REFERENCE_RPM, MOTOR_REFERENCE_RPM, OwnLoop, engine_pitch,
};
use opensh_gamesound::unit_sounds::Listening;
use opensh_sim::data::UnitCatalog;
use opensh_sim::physics::Telegraph;
use opensh_sim::state::ClassParams;
use opensh_sim::{Body, Command, EngineOrder, Order, Side, SimState, Snapshot, UnitKind, step};

/// Audio updates per simulation second.
const UPDATES: u32 = 10;

/// The stock Type VIIC per telegraph order, surfaced (diesels, heard on the bridge) and at
/// 30 m (motors, heard inside): the own engine loop's and the screws' playback rate in the
/// mixer, 12 s after the order, equals [`engine_pitch`] of the order's revolutions.
#[test]
#[ignore]
fn real_sound_engine_pitch_follows_the_telegraph() {
    let Some(root) = opensh_testkit::stock_root() else {
        return;
    };
    let vfs = opensh_vfs::Vfs::new([root.clone()]).expect("data root");
    let class = UnitCatalog::build(&vfs)
        .load(&vfs, "SSTypeVIIC")
        .expect("VIIC");
    let ClassParams::Submarine(p) = class.params.clone() else {
        panic!("VIIC is a submarine");
    };
    let orders = [
        EngineOrder::Slow,
        EngineOrder::OneThird,
        EngineOrder::Standard,
        EngineOrder::Full,
        EngineOrder::Flank,
        EngineOrder::HalfAstern,
        EngineOrder::Slow,
    ];
    println!("| place | order | share | intended | engine | screws |");
    println!("|---|---|---:|---:|---:|---:|");
    for (keel, at, engine) in [
        (p.depths.keel, Listening::Deck, OwnLoop::DieselEx),
        (30.0, Listening::Interior, OwnLoop::ElectricEx),
    ] {
        let mut s = SimState::new(7);
        let c = s.add_class(class.clone());
        let depth = if p.depths.surfaces(keel) {
            0.0
        } else {
            p.depths.reference_depth(keel)
        };
        let id = s.spawn(
            "u",
            UnitKind::Submarine,
            Side::Axis,
            c,
            true,
            Body {
                position: DVec3::new(0.0, -depth, 0.0),
                ..Body::default()
            },
        );
        let output = Output::Offline {
            path: None,
            sample_rate: 22_050,
        };
        let options = AudioOptions {
            music: 0.0,
            ..AudioOptions::default()
        };
        let mut audio = GameAudio::open(std::slice::from_ref(&root), &output, options, 1)
            .expect("sound opens")
            .expect("sound table");
        let ticks = opensh_sim::TICKS_PER_SECOND / UPDATES;
        let mut time = 0.0;
        let mut events = Vec::new();
        for order in orders {
            let mut first = vec![Order {
                unit: id,
                command: Command::Telegraph(order),
            }];
            for _ in 0..12 * UPDATES {
                for _ in 0..ticks {
                    step(&mut s, &first, &mut events);
                    first.clear();
                    events.clear();
                }
                time += 1.0 / f64::from(UPDATES);
                let snap = Snapshot::capture(&s);
                let at_boat = snap.units[id.index()].position;
                let frame = AudioFrame {
                    snapshot: &snap,
                    poses: &[],
                    ears: Ears {
                        position: at_boat + DVec3::new(0.0, 5.0, 0.0),
                        forward: Vec3::NEG_Z,
                        up: Vec3::Y,
                        listening: at,
                    },
                    compression: 1,
                    paused: false,
                    time,
                };
                audio.update(&frame, 1.0 / UPDATES as f32);
                audio.render_until(time);
            }
            let share = Telegraph::STOCK.fraction(order).abs() as f32;
            let diesels = engine == OwnLoop::DieselEx;
            let reference = if diesels {
                DIESEL_REFERENCE_RPM
            } else {
                MOTOR_REFERENCE_RPM
            };
            let want = engine_pitch(reference, share * p.rated_rpm(diesels) as f32);
            let pitches = audio.loop_pitches(id);
            let of = |which: OwnLoop| {
                pitches
                    .iter()
                    .find(|(n, _)| OwnLoop::of(n) == which)
                    .map(|(_, v)| *v)
            };
            let (e, screws) = (of(engine), of(OwnLoop::Propeller));
            println!(
                "| {at:?} | {order:?} | {share:.2} | {want:.3} | {} | {} |",
                e.map_or("-".into(), |v| format!("{v:.3}")),
                screws.map_or("-".into(), |v| format!("{v:.3}"))
            );
            for (what, got) in [("engine", e), ("screws", screws)] {
                let got = got.unwrap_or_else(|| panic!("{at:?} {order:?}: no {what} voice"));
                assert!(
                    (got - want).abs() < 0.01,
                    "{at:?} {order:?} {what}: {got} against {want}"
                );
            }
        }
    }
}

/// The stock Type VIIC surfaced, heard inside: a crash dive rings the bell (the data's
/// `Submarine.DiveSiren`) with the dive sequence, on until about 10 s after the bell's start
/// (the table's `Delay` 2 s + `sound_map::BELL_RING`) and then cut; a dive ordered on the
/// surface rings no bell (the observer, 2026-12-14, estimated).
#[test]
#[ignore]
fn real_sound_crash_dive_rings_the_bell_for_ten_seconds() {
    let Some(root) = opensh_testkit::stock_root() else {
        return;
    };
    let vfs = opensh_vfs::Vfs::new([root.clone()]).expect("data root");
    let class = UnitCatalog::build(&vfs)
        .load(&vfs, "SSTypeVIIC")
        .expect("VIIC");
    for (command, rings) in [(Command::CrashDive, true), (Command::Depth(40.0), false)] {
        let mut s = SimState::new(7);
        let c = s.add_class(class.clone());
        let id = s.spawn(
            "u",
            UnitKind::Submarine,
            Side::Axis,
            c,
            true,
            Body::default(),
        );
        let output = Output::Offline {
            path: None,
            sample_rate: 22_050,
        };
        let options = AudioOptions {
            music: 0.0,
            ..AudioOptions::default()
        };
        let mut audio = GameAudio::open(std::slice::from_ref(&root), &output, options, 1)
            .expect("sound opens")
            .expect("sound table");
        let ticks = opensh_sim::TICKS_PER_SECOND / UPDATES;
        let mut time = 0.0;
        let mut events = Vec::new();
        let mut first = Vec::new();
        let mut rang = Vec::new();
        for n in 0..16 * UPDATES {
            if n == 1 {
                first.push(Order { unit: id, command });
            }
            for _ in 0..ticks {
                step(&mut s, &first, &mut events);
                first.clear();
            }
            time += 1.0 / f64::from(UPDATES);
            let snap = Snapshot::capture(&s);
            let frame = AudioFrame {
                snapshot: &snap,
                poses: &[],
                ears: Ears {
                    position: snap.units[id.index()].position,
                    forward: Vec3::NEG_Z,
                    up: Vec3::Y,
                    listening: Listening::Interior,
                },
                compression: 1,
                paused: false,
                time,
            };
            audio.update(&frame, 1.0 / UPDATES as f32);
            audio.on_events(&events, &snap);
            events.clear();
            audio.render_until(time);
            if audio.ringing() > 0 {
                rang.push(time);
            }
        }
        if !rings {
            assert!(rang.is_empty(), "{command:?}: no bell");
            continue;
        }
        let (from, to) = (rang[0], *rang.last().unwrap());
        println!("{command:?}: bell from {from:.1} s to {to:.1} s");
        assert!(from < 0.5, "the bell with the answer: {from}");
        assert!((to - from - 12.0).abs() < 0.5, "cut 2 + 10 s on: {to}");
    }
}
