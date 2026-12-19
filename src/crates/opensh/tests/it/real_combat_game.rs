//! Combat in the game on the real data (`#[ignore]`, `OPENSH_DATA`; relative roots are
//! resolved against `src/`): a torpedo salvo breaks the slice's merchant in two, the `air`
//! scenario's patrol aircraft attacks the surfaced boat, and the deck gun engages the
//! merchant. Each run is checked through the session (events, loss mode) and then drawn by
//! the headless path to `tools/local/game/` for looking at.
//!
//! Run: `cd src && OPENSH_DATA=../assets/stock cargo test -p opensh --release --test
//! real_combat_game -- --ignored --nocapture --test-threads 1`.

use std::path::{Path, PathBuf};

use clap::Parser;
use opensh::cli::Args;
use opensh::script;
use opensh::session::{Session, load_scenario, open_vfs};
use opensh_sim::damage::LossMode;
use opensh_sim::{SimEventKind, TICKS_PER_SECOND, UnitId, UnitKind};
use opensh_testkit::stock_root;

/// The slice's merchant.
const MERCHANT: UnitId = UnitId(1);
/// A four-torpedo salvo along the assisted solution (the merchant is sighted after 8 s).
/// The tube doors are opened first, so the torpedoes leave with the fire order the solution
/// was made for (a closed door delays the first by 5 s and the salvo lands about 20 m
/// ahead of the aim), and the merchant is held on her course and speed by hand: left to
/// herself she notices the tracks about 20 s out, speeds up and turns away, and every
/// torpedo lands 30..60 m forward of the seam, where her back cannot break
/// (`flotation::break_odds`, within a tenth of her length of the seam).
const SALVO: &str = "t=1:order 1 course=270 speed=8; t=1:tdc salvo 0,1,2,3; t=2:tdc open; \
     t=10:tdc lock; t=10:tdc send; t=11:tdc salvo 0,1,2,3; t=12:tdc fire";
/// Deck gun on the merchant (the locked contact).
/// The fire order a second after the manning one: the crew comes up from the bow
/// quarters with the order, and a fire order to a gun not yet crewed is refused.
const DECK_GUN: &str = "t=10:tdc lock; t=11:gun deck man; t=11:gun deck target; t=12:gun deck fire";

fn out(name: &str) -> String {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../tools/local/game");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name).to_string_lossy().into_owned()
}

/// Runs `scenario` with `script` for `seconds` in a session.
fn session(root: &PathBuf, scenario: &str, seed: u64, script: &str, seconds: f64) -> Session {
    let vfs = open_vfs(std::slice::from_ref(root)).unwrap();
    let mut s = Session::new(load_scenario(&vfs, None, scenario, seed).unwrap()).unwrap();
    s.log = opensh_gamesound::events::EventLog::new(
        opensh_gamesound::messages::Messages::load(&vfs, "en"),
        Default::default(),
    );
    let ticks = (seconds * f64::from(TICKS_PER_SECOND)).round() as u64;
    s.run(&script::parse(script).unwrap(), ticks, |_| 0.0);
    s
}

/// The first time (s) an event matched.
fn first(s: &Session, f: impl Fn(&SimEventKind) -> bool) -> Option<f64> {
    s.events
        .iter()
        .find(|e| f(&e.kind))
        .map(|e| e.tick.seconds())
}

/// Draws the scenario headless after `seconds` with the extra flags.
fn still(
    root: &Path,
    name: &str,
    scenario: &str,
    seed: u64,
    script: &str,
    seconds: f64,
    view: &[&str],
) {
    let root = root.to_string_lossy().into_owned();
    let path = out(name);
    let dump = out(&name.replace(".jpg", ".txt"));
    let seed = seed.to_string();
    let seconds = format!("{seconds:.1}");
    let mut argv = vec![
        "opensh",
        "--data",
        &root,
        "--scenario",
        scenario,
        "--seed",
        &seed,
        "--script",
        script,
        "--seconds",
        &seconds,
        "--width",
        "1280",
        "--height",
        "720",
        "--screenshot",
        &path,
        "--dump",
        &dump,
    ];
    argv.extend_from_slice(view);
    let args = Args::parse_from(argv);
    opensh::headless::run(&args, args.headless_ticks().unwrap_or(0)).unwrap();
    assert!(std::fs::metadata(&path).is_ok(), "{path} not written");
}

#[test]
#[ignore]
fn real_combat_game_merchant_breaks_in_two() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    // The first seed whose salvo breaks the merchant's back. A contact hit breaks a hull
    // only on the flotation rule's draw (`break_odds`: a few in ten at best, none past a
    // tenth of her length from the seam, documentation/simulation/damage-ships.md), and
    // this salvo lays two hits near the seam, so the search runs over many seeds; the break
    // takes her 2 s after the hit (the first about 177 s), so each run stops at 240 s.
    let mut found = None;
    for seed in 0..40 {
        let s = session(&root, "slice", seed, SALVO, 240.0);
        let sunk = first(
            &s,
            |k| matches!(k, SimEventKind::Sunk { unit } if *unit == MERCHANT),
        );
        let loss = s.state.damage.loss_mode(MERCHANT);
        println!("seed {seed}: sunk at {sunk:?}, loss {loss:?}");
        if let (Some(t), Some(LossMode::Break)) = (sunk, loss) {
            found = Some((seed, t));
            break;
        }
    }
    let Some((seed, t)) = found else {
        panic!("no seed broke the merchant in two");
    };
    for (name, after, view) in [
        (
            "sink_break_early.jpg",
            15.0,
            [
                "--focus",
                "1",
                "--yaw",
                "60",
                "--pitch",
                "12",
                "--distance",
                "260",
            ],
        ),
        (
            "sink_break_late.jpg",
            70.0,
            [
                "--focus",
                "1",
                "--yaw",
                "100",
                "--pitch",
                "15",
                "--distance",
                "220",
            ],
        ),
    ] {
        still(&root, name, "slice", seed, SALVO, t + after, &view);
    }
}

#[test]
#[ignore]
fn real_combat_game_aircraft_attacks_surfaced_boat() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let s = session(&root, "air", 0, "", 150.0);
    let plane = s
        .state
        .units
        .iter()
        .position(|u| u.kind == UnitKind::Aircraft)
        .map(|i| UnitId(i as u32))
        .expect("the air scenario has an aircraft");
    let attack = first(
        &s,
        |k| matches!(k, SimEventKind::AircraftAttacking { aircraft, .. } if *aircraft == plane),
    );
    let release = first(&s, |k| matches!(k, SimEventKind::StoreReleased { .. }));
    let fired = first(
        &s,
        |k| matches!(k, SimEventKind::GunFired { unit, .. } if *unit == plane),
    );
    println!("aircraft {plane:?}: attacking {attack:?}, guns {fired:?}, stores {release:?}");
    let lines: Vec<&str> = s.log.recent(usize::MAX).map(|l| l.1.as_str()).collect();
    println!("log: {lines:#?}");
    assert!(attack.is_some(), "the aircraft did not attack");
    let release = release.expect("no stores released");
    assert!(
        lines.iter().any(|l| l.contains("aircraft")),
        "no aircraft report in the log"
    );
    let plane_id = plane.0.to_string();
    still(
        &root,
        "air_attack_close.jpg",
        "air",
        0,
        "",
        release - 1.0,
        &[
            "--focus",
            &plane_id,
            "--yaw",
            "30",
            "--pitch",
            "10",
            "--distance",
            "60",
        ],
    );
    still(
        &root,
        "air_attack_boat.jpg",
        "air",
        0,
        "",
        release + 0.5,
        &["--yaw", "0", "--pitch", "8", "--distance", "350"],
    );
    still(
        &root,
        "air_attack_blasts.jpg",
        "air",
        0,
        "",
        release + 5.0,
        &["--yaw", "200", "--pitch", "10", "--distance", "200"],
    );
}

#[test]
#[ignore]
fn real_combat_game_deck_gun_action() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let s = session(&root, "slice", 0, DECK_GUN, 240.0);
    let fired = s
        .events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::GunFired { unit, .. } if unit == UnitId(0)))
        .count();
    let hits = s
        .events
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::ShellHit { target, .. } if target == MERCHANT))
        .count();
    let lines: Vec<&str> = s.log.recent(usize::MAX).map(|l| l.1.as_str()).collect();
    println!("deck gun: {fired} rounds, {hits} hits; log {lines:#?}");
    assert!(fired > 0, "the deck gun did not fire");
    assert!(
        lines.iter().any(|l| l.contains("at will")),
        "no gunner reply in the log"
    );
    still(
        &root,
        "gun_deck_boat.jpg",
        "slice",
        0,
        DECK_GUN,
        60.0,
        &["--yaw", "200", "--pitch", "6", "--distance", "60"],
    );
    still(
        &root,
        "gun_deck_merchant.jpg",
        "slice",
        0,
        DECK_GUN,
        200.0,
        &[
            "--focus",
            "1",
            "--yaw",
            "220",
            "--pitch",
            "8",
            "--distance",
            "250",
        ],
    );
    still(
        &root,
        "gun_deck_station.jpg",
        "slice",
        0,
        DECK_GUN,
        60.0,
        &["--station", "deck-gun"],
    );
}

/// Spawned units (`spawn`, `documentation/game/script.md`) stay afloat and healthy for a
/// minute in the slice's calm with no armed enemy near: an allied ship, a boat and an
/// aircraft. (A spawned ship within gun range of an enemy warship is shot at, as any ship.)
#[test]
#[ignore]
fn real_combat_game_spawned_units_stay_healthy() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(std::slice::from_ref(&root)).unwrap();
    let mut s = Session::new(load_scenario(&vfs, None, "slice", 1).unwrap()).unwrap();
    s.set_data(vfs.clone());
    let first_new = s.state.units.len();
    let classes = {
        let c = opensh_sim::data::UnitCatalog::build(&vfs);
        let pick = |k: UnitKind| {
            c.entries()
                .iter()
                .find(|e| e.kind == k && !e.class_name.is_empty())
                .map(|e| e.class_name.clone())
                .unwrap()
        };
        [
            pick(UnitKind::Ship),
            pick(UnitKind::Submarine),
            pick(UnitKind::Aircraft),
        ]
    };
    let script = format!(
        "t=1:spawn {} side=allies at=player:90/30000 heading=270 speed=10; \
         t=1:spawn {} side=neutral at=player:270/4000 depth=40 speed=3; \
         t=1:spawn {} side=neutral at=player:0/9000 height=300 heading=180 speed=80",
        classes[0], classes[1], classes[2]
    );
    s.run(
        &script::parse(&script).unwrap(),
        61 * u64::from(TICKS_PER_SECOND),
        |_| 0.0,
    );
    assert_eq!(
        s.state.units.len(),
        first_new + 3,
        "{:?}",
        s.log.recent(8).collect::<Vec<_>>()
    );
    for i in first_new..first_new + 3 {
        let id = UnitId(i as u32);
        assert!(s.state.units[i].alive, "unit {i} sank");
        assert!(s.state.damage.integrity(id) > 0.99, "unit {i} damaged");
    }
    let ship = &s.state.bodies[first_new];
    assert!(
        ship.position.y.abs() < 3.0,
        "the ship floats: {}",
        ship.position.y
    );
}
