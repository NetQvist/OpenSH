//! Real-data group `real_fixes`: one regression test per player-visible interface fault OpenSH
//! must never have (the rows naming these tests in the files that `documentation/game/fixes.md`
//! lists), each run through the game's own paths on every configured set: the contact dialog's
//! "Engage", the gun lock on an aircraft, an escort's pings, the lookouts after a load, the TDC
//! with an empty tube, the sound room's aspect word, the shallow-water look-ahead, a click
//! inside one frame, the rooms' reactions to a collision and a grounding, the dive bell of an
//! ignored crash dive and the external camera's contacts. `#[ignore]`; roots from
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` (each set skipped if unset). Run from
//! `src/` with `cargo test -p opensh --profile realtest --test it -- --ignored real_fixes
//! --nocapture`.

use std::sync::Arc;

use glam::DVec3;
use opensh::combat::CombatView;
use opensh::script;
use opensh::session::{Session, load_scenario};
use opensh::spotting::{self, GunGate, Reaction, Spotting};
use opensh::view::View;
use opensh_gamesound::events::EventLog;
use opensh_gamesound::messages::Messages;
use opensh_gamesound::sound_map::{self, CueContext, DiveState};
use opensh_gamesound::unit_sounds::Listening;
use opensh_hud::game_hud::{self, GameHud, HudContext};
use opensh_sim::guns::{GunStation, station_views};
use opensh_sim::sensors::acoustic::Aspect;
use opensh_sim::snapshot::PlayerView;
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Command, Order, SimEvent, SimEventKind, Snapshot, TICKS_PER_SECOND, UnitId, UnitKind, step,
};
use opensh_testkit::par_sets;
use opensh_ui::hud::{
    DialKind, HudCommand, SpottingAnswer, SpottingChoice, Station, Telegraph, telegraph_value,
};
use opensh_ui::screens::Input;
use opensh_vfs::Vfs;

const TPS: u64 = TICKS_PER_SECOND as u64;
/// The slice's merchant.
const MERCHANT: UnitId = UnitId(1);

/// A session of `scenario` on `vfs` with the set's messages in its log.
fn session(vfs: &Vfs, scenario: &str, seed: u64) -> Session {
    let mut s = Session::new(load_scenario(vfs, None, scenario, seed).unwrap()).unwrap();
    s.log = EventLog::new(Messages::load(vfs, "en"), Default::default());
    s.set_data(vfs.clone());
    s
}

/// Runs the session `seconds` with `script` (its times from the session's start).
fn run(s: &mut Session, script: &str, seconds: u64) {
    let entries = script::parse(script).unwrap();
    s.run(&entries, seconds * TPS, |_| 0.0);
}

/// One tick with no script; the events it made.
fn tick(s: &mut Session) -> Vec<SimEvent> {
    let from = s.events.len();
    s.run(&[], 1, |_| 0.0);
    s.events[from..].to_vec()
}

/// The player's boat.
fn boat(s: &Session) -> UnitId {
    s.state.player().expect("the player's boat")
}

/// "Engage target!" answered to the contact dialog for a sighted ship mans her station:
/// the deck gun's crew goes up, fires at will and fires on that ship.
#[test]
#[ignore]
fn real_fixes_answering_engage_to_a_sighting_mans_the_guns() {
    par_sets(|set, vfs| {
        let mut s = session(vfs, "slice", 1);
        let me = boat(&s);
        let mut spotting = Spotting::new(Default::default());
        let mut asked = None;
        for _ in 0..(120 * TPS) {
            let events = tick(&mut s);
            let snap = Snapshot::capture(&s.state);
            let gate = GunGate::of(&snap, &CombatView::capture(&s.state, &events));
            for r in spotting.on_events(&events, &snap, gate) {
                if let Reaction::Ask { unit, kind, .. } = r {
                    asked.get_or_insert((unit, kind));
                }
            }
            if asked.is_some() {
                break;
            }
        }
        let (unit, kind) = asked.unwrap_or_else(|| panic!("{set}: no contact dialog opened"));
        let answered = spotting.answer(&SpottingAnswer {
            kind,
            choice: SpottingChoice::Engage,
            set_default: false,
        });
        assert_eq!(answered, Some(unit), "{set}");
        let orders: Vec<Order> = spotting::engage_commands(kind, unit)
            .into_iter()
            .map(|g| Order {
                unit: me,
                command: Command::Guns(g),
            })
            .collect();
        assert!(!orders.is_empty(), "{set}: {kind:?} has a gun station");
        let mut events = Vec::new();
        step(&mut s.state, &orders, &mut events);
        s.events.extend(events);
        let from = s.events.len();
        run(&mut s, "", 90);
        let station = spotting::station_for(kind).unwrap();
        let view = station_views(&s.state, me)
            .into_iter()
            .find(|v| v.station == station)
            .unwrap_or_else(|| panic!("{set}: no {station:?} station"));
        let fired = s.events[from..].iter().any(|e| {
            matches!(e.kind, SimEventKind::GunFired { unit: u, target, .. }
                if u == me && target == Some(unit))
        });
        println!(
            "{set}: engaged {kind:?} {}: {station:?} manned {}, mode {:?}, fired on her {fired}",
            unit.0, view.manned, view.mode
        );
        assert!(view.manned, "{set}: the {station:?} crew did not go up");
        assert_eq!(view.mode, opensh_sim::guns::FireMode::FireAtWill, "{set}");
        assert!(fired, "{set}: the guns never fired on the contact");
    });
}

/// The compass bearing (radians) from the player's boat to `unit` in a snapshot.
fn bearing_to(snap: &Snapshot, unit: UnitId) -> f64 {
    let me = snap.player.as_ref().and_then(|p| snap.unit(p.id));
    match (me, snap.unit(unit)) {
        (Some(a), Some(b)) => {
            let d = b.position - a.position;
            opensh_core::angle::bearing_of(DVec3::new(d.x, 0.0, d.z))
        }
        _ => 0.0,
    }
}

/// The gun target lock given at the deck gun with an aircraft in view goes to no deck gun:
/// the deck gun never fires on the aircraft and the flak, manned and firing at will,
/// engages it.
#[test]
#[ignore]
fn real_fixes_a_gun_target_lock_on_an_aircraft_goes_to_the_flak_never_the_deck_gun() {
    par_sets(|set, vfs| {
        let mut s = session(vfs, "air", 1);
        let me = boat(&s);
        let plane = UnitId(s.state.units.len() as u32 - 1);
        assert_eq!(s.state.units[plane.index()].kind, UnitKind::Aircraft);
        let mut text = String::from(
            "t=0:place 1 at=player:180/60000; t=0:gun deck man; t=0:gun flak man; \
             t=1:gun flak fire",
        );
        // The lock key at the deck gun (`Lock_guns_target`: target in view, fire at will),
        // again every five seconds while the aircraft comes in.
        for t in (5..=150).step_by(5) {
            text.push_str(&format!("; t={t}:gun deck target; t={t}:gun deck fire"));
        }
        let entries = script::parse(&text).unwrap();
        s.run(&entries, 180 * TPS, |snap| bearing_to(snap, plane));
        let station_of = |mount: u8| {
            s.state
                .guns
                .mounts(me)
                .get(usize::from(mount))
                .map(|m| m.station)
        };
        let (mut deck, mut flak) = (0, 0);
        for e in &s.events {
            if let SimEventKind::GunFired {
                unit,
                mount,
                target: Some(t),
                ..
            } = e.kind
                && unit == me
                && t == plane
            {
                match station_of(mount) {
                    Some(GunStation::Deck) => deck += 1,
                    Some(GunStation::Flak) => flak += 1,
                    None => {}
                }
            }
        }
        let ordered = station_views(&s.state, me)
            .iter()
            .map(|v| (v.station, v.target))
            .collect::<Vec<_>>();
        println!(
            "{set}: rounds at the aircraft: deck {deck}, flak {flak}; ordered targets {ordered:?}"
        );
        assert_eq!(deck, 0, "{set}: the deck gun fired on the aircraft");
        assert!(flak > 0, "{set}: the flak never engaged the aircraft");
    });
}

/// An escort's sonar on the boat is heard aboard: each ping heard is the hull's ping sound,
/// from one pinging ship at a time (two escorts hunting), the one the pinging state marks.
#[test]
#[ignore]
fn real_fixes_an_escorts_ping_on_the_boat_is_heard_from_one_pinger() {
    par_sets(|set, vfs| {
        let mut s = session(vfs, "escort", 3);
        let me = boat(&s);
        let class = s.state.class_of(UnitId(2)).name.clone();
        let n = s.state.units.len();
        run(
            &mut s,
            &format!(
                "t=0:depth 40; t=0:telegraph standard; \
                 t=1:spawn {class} side=allies at=player:200/2500 heading=20 speed=10; \
                 t=2:alarm all at=player:0/0"
            ),
            3,
        );
        assert_eq!(
            s.state.units.len(),
            n + 1,
            "{set}: the second escort was not spawned"
        );
        let enemies: Vec<UnitId> = s
            .state
            .ids()
            .filter(|&u| u != me && s.state.units[u.index()].kind == UnitKind::Ship)
            .collect();
        let (mut pings, mut pingers) = (0, Vec::new());
        for _ in 0..(900 * TPS) {
            let events = tick(&mut s);
            let active: Vec<UnitId> = enemies
                .iter()
                .copied()
                .filter(|&u| s.state.sensors.acoustic.sonar_active(u))
                .collect();
            assert!(
                active.len() <= 1,
                "{set}: {active:?} pinging the boat at once"
            );
            let snap = Snapshot::capture(&s.state);
            let at = s.state.bodies[me.index()].position;
            for e in &events {
                let SimEventKind::PingHeard { by, target, .. } = e.kind else {
                    continue;
                };
                if target != me {
                    continue;
                }
                pings += 1;
                if !pingers.contains(&by) {
                    pingers.push(by);
                }
                assert_eq!(active, vec![by], "{set}: a ping from a ship not pinging");
                let ctx = CueContext {
                    player: Some((me, at)),
                    listening: Listening::Interior,
                    pick: 0,
                };
                let cues = sound_map::event_cues(e, &snap, &ctx);
                assert!(
                    cues.iter().any(|c| c.sound == "Sonar.Ping"),
                    "{set}: a ping heard without its sound: {:?}",
                    cues.iter().map(|c| c.sound).collect::<Vec<_>>()
                );
            }
        }
        println!("{set}: {pings} pings heard, from {pingers:?}");
        assert!(pings > 0, "{set}: no escort's ping was heard");
    });
}

/// The boat models of a set whose bridge carries a crew.
fn boats(vfs: &Vfs) -> Vec<String> {
    vfs.files_with_extension("dat")
        .into_iter()
        .map(|e| e.path.clone())
        .filter(|p| {
            let l = p.to_ascii_lowercase();
            l.starts_with("data/submarine/nss_uboat") && l.matches('/').count() == 3
        })
        .collect()
}

/// Right after a load (the crew built fresh at a late game time), the lookouts given a
/// contact dead ahead turn to it at their rate (fifty times their sweep, never at once,
/// never not at all), and at least one takes it.
#[test]
#[ignore]
fn real_fixes_lookouts_turn_at_their_rate_right_after_a_load_and_take_a_contact_dead_ahead() {
    use opensh_assets::crew::{self, CrewCues, Sighting, WATCH_TURN_FACTOR};
    use opensh_assets::{AssetCache, UnitOptions, load_unit};
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let mut kit = crew::CrewKit::new();
        let (mut boats_seen, mut lookouts, mut took) = (0, 0, 0);
        for path in boats(vfs) {
            let options = UnitOptions {
                date: Some(19410601),
                ..UnitOptions::default()
            };
            let Ok(m) = load_unit(vfs, &mut cache, &path, &options) else {
                continue;
            };
            if m.crew_sockets.is_empty() {
                continue;
            }
            let mut crew = kit.crew_for(vfs, &mut cache, &m, &[], |_| true);
            // The game's clock two hours in: the crew's first update is the load's.
            let loaded = 7200.0;
            crew.update(loaded, &CrewCues::default(), |_| None);
            let ahead = CrewCues {
                watched: Some(Sighting {
                    bearing: 0.0,
                    air: false,
                }),
                ..CrewCues::default()
            };
            let watch: Vec<usize> = (0..crew.figures.len())
                .filter(|&i| {
                    let r = &crew.figures[i].runner;
                    r.watch.is_some() && r.on_duty()
                })
                .collect();
            if watch.is_empty() {
                continue;
            }
            boats_seen += 1;
            let dt = 0.05;
            let mut headings: Vec<f32> = watch
                .iter()
                .map(|&i| crew.figures[i].runner.heading)
                .collect();
            let mut steps = 0;
            for k in 1..=200 {
                crew.update(loaded + f64::from(k) * dt, &ahead, |_| None);
                for (j, &i) in watch.iter().enumerate() {
                    let r = &crew.figures[i].runner;
                    let rate = WATCH_TURN_FACTOR * r.sweep_speed();
                    assert!(
                        r.sweep_speed() > 0.0,
                        "{set} {path}: lookout {i} has no sweep speed after the load"
                    );
                    // The short way round between the two headings.
                    let d = (r.heading - headings[j]).to_degrees().rem_euclid(360.0);
                    let moved = d.min(360.0 - d);
                    assert!(
                        moved <= rate * dt as f32 + 0.1,
                        "{set} {path}: lookout {i} turned {moved:.1}° in {dt} s (rate {rate}°/s)"
                    );
                    steps += usize::from(moved > 0.0);
                    headings[j] = r.heading;
                }
            }
            for &i in &watch {
                let r = &crew.figures[i].runner;
                lookouts += 1;
                if r.contact == Some(0.0) {
                    took += 1;
                    let off = r.heading.to_degrees().rem_euclid(360.0);
                    assert!(
                        off.min(360.0 - off) < 1.0,
                        "{set} {path}: lookout {i} took the contact but faces {off:.1}°"
                    );
                }
            }
            assert!(steps > 0, "{set} {path}: no lookout turned at all");
        }
        println!("{set}: {boats_seen} boats, {lookouts} lookouts, {took} took the contact ahead");
        assert!(boats_seen > 0, "{set}: no boat with a bridge watch");
        assert!(took > 0, "{set}: no lookout took a contact dead ahead");
    });
}

/// The HUD model of the session's state at `station`.
fn hud_model(s: &Session, station: Station) -> opensh_ui::hud::HudModel {
    let snap = Snapshot::capture(&s.state);
    game_hud::model(&HudContext {
        snapshot: &snap,
        info: &s.info,
        station,
        compression: 1,
        effective: 1.0,
        paused: false,
        view: &View::default(),
        fire: &s.fire,
        attack: &s.attack,
        log: &s.log,
        log_lines: &Default::default(),
        night: false,
        chronometer: 0.0,
        orders: None,
        book: &[],
        captains_log: &Default::default(),
        radio: &Default::default(),
        guns: &[],
        attack_scale: None,
        attack_target: None,
    })
}

/// With the tube just fired (empty, auto loading off) selected and a target locked, the
/// TDC's dials show no solution: no gyro angle, no run time, no torpedo speed, and every
/// dial a number.
#[test]
#[ignore]
fn real_fixes_the_tdc_dials_show_a_sensible_state_with_an_empty_tube() {
    par_sets(|set, vfs| {
        let mut s = session(vfs, "slice", 1);
        let me = boat(&s);
        run(
            &mut s,
            "t=0:torpedo auto off; t=0:tdc tube 0; t=1:tdc open; t=6:fire 0 bearing=45; \
             t=12:tdc lock",
            20,
        );
        assert!(
            s.state.weapons.loaded(me, 0).is_none(),
            "{set}: tube 0 still loaded"
        );
        let m = hud_model(&s, Station::AttackPeriscope);
        let Some(t) = m.tdc else {
            println!("{set}: no TDC shown with the empty tube");
            return;
        };
        println!(
            "{set}: empty tube: unsolved {}, gyro {}, run {:?}, torpedo speed {}, locked {}",
            t.unsolved, t.gyro_angle, t.run_time, t.torpedo_speed, t.locked
        );
        for (name, v) in [
            ("bearing", t.bearing),
            ("range", t.range),
            ("angle on bow", t.angle_on_bow),
            ("target speed", t.target_speed),
            ("gyro", t.gyro_angle),
            ("depth", t.torpedo_depth),
            ("torpedo speed", t.torpedo_speed),
            ("spread", t.spread),
        ] {
            assert!(v.is_finite(), "{set}: the {name} dial shows {v}");
        }
        assert!(t.unsolved, "{set}: a solution for an empty tube");
        assert_eq!(t.gyro_angle, 0.0, "{set}");
        assert_eq!(t.run_time, None, "{set}");
        assert_eq!(t.torpedo_speed, 0.0, "{set}");
    });
}

/// The sound room's aspect of the merchant 3 km east of the dived boat (on her beam),
/// steaming at 8 kn with `heading` (deg): (reports of her, reports "moving away", the
/// log's lines with the "moving away" word).
fn aspects(vfs: &Vfs, heading: f64) -> (usize, usize, usize) {
    let mut s = session(vfs, "slice", 1);
    let mut seen = (0, 0);
    let entries = script::parse(&format!(
        "t=0:depth 30; t=1:place 1 at=player:90/3000 heading={heading} speed=8; \
         t=1:order 1 course={heading} speed=8"
    ))
    .unwrap();
    let mut observe = |snap: &Snapshot, _: &[SimEvent], _: &mut EventLog| {
        if let Some(c) = snap
            .player
            .as_ref()
            .and_then(|p| p.sound_contacts.iter().find(|c| c.target == MERCHANT))
        {
            seen.0 += 1;
            seen.1 += usize::from(c.aspect == Aspect::MovingAway);
        }
    };
    s.run_observed(&entries, 240 * TPS, |_| 0.0, Some(&mut observe));
    let word = s
        .log
        .messages()
        .contact_aspect(Aspect::MovingAway)
        .to_string();
    let lines = s
        .log
        .recent(usize::MAX)
        .filter(|(_, l)| !word.is_empty() && l.contains(&word))
        .count();
    (seen.0, seen.1, lines)
}

/// "Moving away" is reported for a ship showing the boat her stern sector, never for one
/// showing her side.
#[test]
#[ignore]
fn real_fixes_moving_away_is_reported_only_for_a_stern_aspect() {
    par_sets(|set, vfs| {
        // East of the boat steaming north: her side towards the boat.
        let side = aspects(vfs, 0.0);
        // Steaming east, away: her stern towards the boat.
        let stern = aspects(vfs, 90.0);
        println!("{set}: side on {side:?}, stern on {stern:?} (reports, moving away, log lines)");
        assert!(side.0 > 0, "{set}: the side-on ship was never heard");
        assert_eq!(
            side.1, 0,
            "{set}: a ship showing her side reported moving away"
        );
        assert_eq!(
            side.2, 0,
            "{set}: the log said moving away for a ship side on"
        );
        assert!(
            stern.1 > 0,
            "{set}: a ship showing her stern never moving away"
        );
    });
}

/// Whether the floor along `dir` from `(x, z)` stays `clear` m below the keel from `from` to
/// `to` metres out (25 m steps).
fn clear_along(
    floor: &dyn opensh_sim::seabed::SeabedSource,
    at: (f64, f64),
    dir: (f64, f64),
    (from, to): (f64, f64),
    keel: f64,
) -> bool {
    let mut d = from;
    while d <= to + 1e-9 {
        let Some(depth) = floor.depth_at(at.0 + dir.0 * d, at.1 + dir.1 * d) else {
            return false;
        };
        if depth - keel < opensh::compression_watch::KEEL_CLEARANCE + 1.0 {
            return false;
        }
        d += 25.0;
    }
    true
}

/// The shallow-water ceiling looks along the course ahead: a boat with shoal water just
/// astern and the sea clear ahead has no land ahead; turned about, the same shoal is ahead.
/// Found on the set's own relief near a coast.
#[test]
#[ignore]
fn real_fixes_the_shallow_water_ceiling_looks_along_the_course_ahead() {
    use opensh::compression_watch::{KEEL_CLEARANCE, LOOK_AHEAD_METRES, LOOK_AHEAD_SECONDS};
    use opensh_core::coords::{GeoPos, WorldPos};
    use opensh_sim::seabed::SeabedSource;
    par_sets(|set, vfs| {
        let land = opensh::land::LandData::open(vfs).expect("terrain database");
        let mut s = session(vfs, "slice", 1);
        let me = boat(&s);
        let speed = 2.0;
        let reach = LOOK_AHEAD_METRES + LOOK_AHEAD_SECONDS * speed;
        let keel = match &s.state.class_of(me).params {
            ClassParams::Submarine(p) => p.keel_depth(&s.state.bodies[me.index()]),
            _ => s.state.bodies[me.index()].depth(),
        };
        // Coasts with a shelving bottom.
        let coasts = [(-4.15, 50.33), (-1.3, 50.7), (8.0, 54.0), (2.0, 54.8)];
        let mut found = None;
        'search: for (lon, lat) in coasts {
            let origin = WorldPos::from_geo(GeoPos::new(lon, lat, 0.0));
            let floor = opensh::seabed::WorldSeabed::new(land.db.clone(), &land.locations, origin);
            for i in -60..=60 {
                for j in -60..=60 {
                    let at = (f64::from(i) * 250.0, f64::from(j) * 250.0);
                    for k in 0..8 {
                        let h = f64::from(k) * std::f64::consts::FRAC_PI_4;
                        let dir = (h.sin(), -h.cos());
                        let back = (-dir.0, -dir.1);
                        let shoal_astern = floor
                            .depth_at(at.0 + back.0 * 100.0, at.1 + back.1 * 100.0)
                            .is_some_and(|d| d - keel < KEEL_CLEARANCE - 1.0);
                        if shoal_astern && clear_along(&floor, at, dir, (0.0, reach + 50.0), keel) {
                            found = Some((floor, at, h));
                            break 'search;
                        }
                    }
                }
            }
        }
        let (floor, at, h) = found.unwrap_or_else(|| panic!("{set}: no shoal edge found"));
        s.state.set_seabed(Some(Arc::new(floor)));
        let b = &mut s.state.bodies[me.index()];
        b.position.x = at.0;
        b.position.z = at.1;
        b.heading = h;
        b.speed = speed;
        let ahead_clear = opensh::compression_watch::land_ahead(&s.state);
        s.state.bodies[me.index()].heading = h + std::f64::consts::PI;
        let turned = opensh::compression_watch::land_ahead(&s.state);
        println!(
            "{set}: at ({:.0}, {:.0}) heading {:.0}°: land ahead {ahead_clear}; turned about {turned}",
            at.0,
            at.1,
            h.to_degrees()
        );
        assert!(!ahead_clear, "{set}: shoal water astern read as land ahead");
        assert!(
            turned,
            "{set}: the shoal ahead after turning about was missed"
        );
    });
}

/// The HUD filled from the session and drawn.
fn hud_frame(ghud: &mut GameHud, s: &Session) {
    let snap = Snapshot::capture(&s.state);
    let log_lines = ghud.log_lines.of(&s.log, &s.info).clone();
    let model = game_hud::model(&HudContext {
        snapshot: &snap,
        info: &s.info,
        station: Station::CommandRoom,
        compression: 1,
        effective: 1.0,
        paused: false,
        view: &View::default(),
        fire: &s.fire,
        attack: &s.attack,
        log: &s.log,
        log_lines: &log_lines,
        night: false,
        chronometer: 0.0,
        orders: None,
        book: &ghud.book,
        captains_log: &Default::default(),
        radio: &Default::default(),
        guns: &[],
        attack_scale: None,
        attack_target: None,
    });
    ghud.frame(model, 1920, 1080);
}

/// A click whose press and release both come between two frames (the pointer already over
/// the control) is a click: the telegraph's "ahead full" notch gives its order.
#[test]
#[ignore]
fn real_fixes_a_click_pressed_and_released_within_one_frame_is_seen() {
    par_sets(|set, vfs| {
        let s = session(vfs, "slice", 1);
        let mut ghud = GameHud::load(vfs.roots(), "en").unwrap();
        hud_frame(&mut ghud, &s);
        let needle = *ghud
            .hud
            .dial_needles(&ghud.ui, DialKind::Throttle)
            .first()
            .expect("throttle needle drawn");
        let def = ghud.hud.dial_def(needle).unwrap().clone();
        let r = ghud.hud.item_rect(&ghud.ui, needle).expect("needle drawn");
        let a = def.angle(telegraph_value(Telegraph::Full)).to_radians();
        let rad = r.w.max(r.h) * 0.35;
        let (x, y) = (
            r.x + r.w * 0.5 + a.sin() * rad,
            r.y + r.h * 0.5 - a.cos() * rad,
        );
        let _ = ghud.input(&Input::PointerMoved { x, y });
        hud_frame(&mut ghud, &s);
        // Press and release inside one frame.
        let mut got = Vec::new();
        for i in [Input::PointerDown { x, y }, Input::PointerUp { x, y }] {
            got.extend(ghud.input(&i).1);
        }
        hud_frame(&mut ghud, &s);
        println!("{set}: one-frame click: {got:?}");
        assert!(
            got.contains(&HudCommand::Telegraph(Telegraph::Full)),
            "{set}: the click was lost: {got:?}"
        );
    });
}

/// The rooms of one boat type whose effect graphs react to a jolt (`OnCollision`).
fn jolt_rooms(vfs: &Vfs) -> Vec<opensh_assets::interior::Interior> {
    use opensh_assets::interior::{Interior, boat_types, rooms_of};
    let types = boat_types(vfs);
    let ty = types
        .iter()
        .find(|t| t.as_str() == "7")
        .or(types.first())
        .cloned()
        .expect("a boat type with an interior");
    let mut cache = opensh_assets::AssetCache::new();
    rooms_of(vfs, &ty)
        .into_iter()
        .filter_map(|r| Interior::load(vfs, &mut cache, &ty, r).ok())
        .filter(|i| {
            i.reactions.graphs.iter().any(|g| {
                g.states.iter().any(|s| {
                    s.branches
                        .iter()
                        .any(|b| b.condition.iter().any(|c| c == "OnCollision"))
                })
            })
        })
        .collect()
}

/// Runs `script` for `seconds` and follows the rooms' reactions: (the first jolt counted,
/// the crew's collision cue seen, a room reaction started at or after the jolt).
fn jolted(
    vfs: &Vfs,
    rooms: &[opensh_assets::interior::Interior],
    script: &str,
    seconds: u64,
    floor: Option<f64>,
) -> (Option<f64>, bool, bool) {
    use opensh::world::crew::cues::CueTracker;
    use opensh_present::room_effects::{ReactionLog, RoomEffects};
    let mut s = session(vfs, "slice", 1);
    if let Some(depth) = floor {
        // A bottom shelving up ahead of the boat (she heads north, −z).
        s.state
            .set_seabed(Some(Arc::new(opensh_sim::seabed::SlopedSeabed {
                depth,
                gradient: glam::DVec2::new(0.0, 0.05),
            })));
    }
    let entries = script::parse(script).unwrap();
    let mut log = ReactionLog::default();
    let mut effects: Vec<RoomEffects> = rooms.iter().map(RoomEffects::of).collect();
    let mut tracker = CueTracker::new();
    let (mut jolt, mut cue, mut started) = (None, false, false);
    let mut observe = |snap: &Snapshot, events: &[SimEvent], _: &mut EventLog| {
        let Some(p) = snap.player.as_ref() else {
            return;
        };
        let time = snap.tick.seconds();
        let pos = snap.unit(p.id).map(|u| u.position);
        if log.record(time, p, events).jolt {
            jolt.get_or_insert(time);
        }
        tracker.on_events(events, pos.map(|at| (p.id, at)));
        cue |= tracker
            .frame(1.0 / TICKS_PER_SECOND as f64, snap, Vec::new())
            .collision;
        for e in &mut effects {
            e.catch_up(&log);
            if jolt.is_some() && !e.active().is_empty() {
                started = true;
            }
        }
    };
    s.run_observed(&entries, seconds * TPS, |_| 0.0, Some(&mut observe));
    (jolt, cue, started)
}

/// A collision with another hull and a damaging grounding each jolt the boat: the rooms'
/// reactions start and the crew feels it.
#[test]
#[ignore]
fn real_fixes_collisions_and_groundings_start_interior_reactions() {
    par_sets(|set, vfs| {
        let rooms = jolt_rooms(vfs);
        assert!(!rooms.is_empty(), "{set}: no room reacts to a jolt");
        // The merchant held on a course across the boat's bow, 150 m off.
        let collision = jolted(
            vfs,
            &rooms,
            "t=0:place 1 at=player:90/150 heading=270 speed=6; t=0:order 1 course=270 speed=6",
            90,
            None,
        );
        // Standard ahead onto a shelving bottom.
        let grounding = jolted(
            vfs,
            &rooms,
            "t=0:telegraph full; t=0:remove 1",
            240,
            Some(30.0),
        );
        println!(
            "{set}: {} rooms; collision {collision:?}; grounding {grounding:?} (jolt time, crew cue, room reaction)",
            rooms.len()
        );
        for (what, (jolt, cue, started)) in [("collision", collision), ("grounding", grounding)] {
            assert!(jolt.is_some(), "{set}: the {what} counted no jolt");
            assert!(cue, "{set}: the crew never felt the {what}");
            assert!(started, "{set}: no room reacted to the {what}");
        }
    });
}

/// The boat's dive state as the game's sound reads it.
fn dive_state(p: &PlayerView) -> DiveState {
    DiveState {
        surfaced: p.surfaced,
        ordered_depth: p.ordered_depth,
        surface_depth: p.depths.surface,
        crash: p.crash_diving,
        crash_allowed: opensh_sim::physics::vertical::crash_allowed(&p.depths, p.keel_depth),
    }
}

/// Runs `script` `seconds`: the sounds the crash-dive orders' answers start
/// (`order_cues` of each acknowledged crash dive with the state before it) and whether a
/// crash dive ran.
fn crash_sounds(vfs: &Vfs, script: &str, seconds: u64) -> (Vec<&'static str>, bool) {
    let mut s = session(vfs, "slice", 1);
    let entries = script::parse(script).unwrap();
    let mut before: Option<DiveState> = None;
    let (mut sounds, mut crashed) = (Vec::new(), false);
    let mut observe = |snap: &Snapshot, events: &[SimEvent], _: &mut EventLog| {
        let Some(p) = snap.player.as_ref() else {
            return;
        };
        for e in events {
            if let SimEventKind::OrderAcknowledged { unit, command } = &e.kind
                && *unit == p.id
                && matches!(command, Command::CrashDive)
                && let Some(b) = before
            {
                let at = snap.unit(p.id).map_or(DVec3::ZERO, |u| u.position);
                sounds.extend(
                    sound_map::order_cues(command, &b, at, true)
                        .iter()
                        .map(|c| c.sound),
                );
            }
        }
        crashed |= p.crash_diving;
        before = Some(dive_state(p));
    };
    s.run_observed(&entries, seconds * TPS, |_| 0.0, Some(&mut observe));
    (sounds, crashed)
}

/// A crash dive ordered below the crash depth is not carried out and rings no dive bell;
/// one ordered from periscope depth rings it.
#[test]
#[ignore]
fn real_fixes_an_ignored_crash_dive_rings_no_bell() {
    par_sets(|set, vfs| {
        let rung = crash_sounds(vfs, "t=0:depth 20; t=90:crash", 100);
        let deep = crash_sounds(vfs, "t=0:depth 150; t=420:crash", 430);
        println!("{set}: from 20 m {rung:?}; from deep {deep:?}");
        assert!(
            rung.0.contains(&"Submarine.DiveSiren"),
            "{set}: a crash dive from 20 m rang no bell: test setup"
        );
        assert!(!deep.1, "{set}: the deep crash dive was carried out");
        assert!(
            !deep.0.contains(&"Submarine.DiveSiren"),
            "{set}: the ignored crash dive rang the bell"
        );
    });
}

/// The external camera's next and previous keys step through the boat and the units her
/// own sensors hold only: a ship far beyond any sensor is never among them, a held one is.
#[test]
#[ignore]
fn real_fixes_the_external_camera_cycles_only_held_contacts() {
    par_sets(|set, vfs| {
        let mut s = session(vfs, "escort", 3);
        let me = boat(&s);
        let n = s.state.units.len();
        run(
            &mut s,
            &format!(
                "t=0:spawn {} side=allies at=player:180/60000",
                opensh_sim::mission::SLICE_MERCHANT_CLASS
            ),
            1,
        );
        assert_eq!(
            s.state.units.len(),
            n + 1,
            "{set}: the far ship was not spawned"
        );
        let far = UnitId(n as u32);
        let mut held_seen = false;
        for second in 0..180 {
            run(&mut s, "", 1);
            let snap = Snapshot::capture(&s.state);
            let held = opensh::view::own_sensor_contacts(&snap);
            let ids = opensh::view::held_units(&snap.units, Some(me), &held, |u| {
                u.kind != UnitKind::Torpedo
            });
            // Step through them all from the boat.
            let mut cur = Some(me);
            for _ in 0..ids.len() {
                cur = opensh::view::cycle(&ids, cur, true);
                let u = cur.unwrap();
                assert!(
                    u == me || held.contains(&u),
                    "{set} {second} s: the camera stepped to {} unheld",
                    u.0
                );
                assert_ne!(u, far, "{set}: the camera reached the unseen ship");
            }
            held_seen |= ids.iter().any(|&u| u != me);
        }
        println!("{set}: a held contact was in the camera's cycle: {held_seen}");
        assert!(held_seen, "{set}: no contact was ever held");
    });
}
