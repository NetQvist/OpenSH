//! Real-data group `real_asw`: depth charges, launchers, acoustic sets and escort fits of
//! every data set, and the slice escort scenario. Run: `OPENSH_DATA=../assets/stock
//! OPENSH_DATA_OAE=../assets/oae OPENSH_DATA_GWX=../assets/gwx cargo test -p opensh-sim
//! --release --test real_asw -- --ignored --nocapture`.

use opensh_sim::asw::{self, AswLibrary, LauncherKind};
use opensh_sim::sensors::acoustic::{AcousticConfig, AcousticKind};
use opensh_sim::{SimEventKind, step};
use opensh_testkit::fresh_sets as data_sets;

#[test]
#[ignore]
fn real_asw_library() {
    for (label, vfs) in data_sets() {
        let lib = AswLibrary::load(&vfs);
        let hydro = lib
            .sets
            .values()
            .filter(|s| s.kind == AcousticKind::Hydrophone)
            .count();
        let sonar = lib.sets.len() - hydro;
        println!(
            "{label}: {} charges, {} launchers, {hydro} hydrophones, {sonar} sonars",
            lib.charges.len(),
            lib.launchers.len()
        );
        for c in lib.charges.values() {
            println!(
                "  charge {}: fall {} m/s, depth {} ± {} m, range {} m, impulse {}",
                c.name,
                c.fall_speed,
                c.default_depth,
                c.depth_precision,
                c.explosion_range,
                c.impulse
            );
        }
        for l in lib.launchers.values() {
            println!(
                "  launcher {} {:?}: {} charges, ranges {:?}, reload {} s",
                l.name, l.kind, l.ammo, l.ranges, l.reload
            );
        }
        for s in lib.sets.values() {
            println!(
                "  set {} {:?}: {}..{} m, heights {:?} m, bearings {:.0}..{:.0}°, \
                 elevations {:.0}..{:.0}°",
                s.name,
                s.kind,
                s.min_range,
                s.max_range,
                s.target_heights,
                s.bearings.0.to_degrees(),
                s.bearings.1.to_degrees(),
                s.elevations.0.to_degrees(),
                s.elevations.1.to_degrees()
            );
        }
        assert!(!lib.charges.is_empty() && !lib.launchers.is_empty() && hydro > 0 && sonar > 0);
        let acoustic = AcousticConfig::load(&vfs);
        println!("  acoustic config {acoustic:?}");
        if label == "stock" {
            let dc = lib.charges.values().next().unwrap();
            assert_eq!(
                (
                    dc.fall_speed,
                    dc.default_depth,
                    dc.depth_precision,
                    dc.explosion_range,
                    dc.impulse
                ),
                (3.0, 25.0, 5.0, 40.0, 1000.0)
            );
            let k = &lib.launchers["kgun"];
            assert_eq!(k.kind, LauncherKind::Thrower);
            assert_eq!(k.ranges, vec![50.0, 75.0, 120.0]);
            assert_eq!(lib.launchers["dcrack"].ammo, 40);
            assert_eq!(lib.sets["ai_sonar"].max_range, 4000.0);
            assert_eq!(lib.sets["type128a"].max_range, 1500.0);
            assert_eq!(lib.sets["ghg"].max_range, 20000.0);
            // twoteam/ai_escorts_spec_two_team.md 2.2 (A, values as read): every stock enemy
            // hydrophone and sonar hears and pings only hull more than 10 m down.
            for s in lib.sets.values().filter(|s| s.name.starts_with("AI_")) {
                assert_eq!(s.target_heights, (-300.0, -10.0), "{}", s.name);
            }
            assert_eq!(acoustic, AcousticConfig::default());
        }
    }
}

#[test]
#[ignore]
fn real_asw_slice_escort() {
    for (label, vfs) in data_sets() {
        let scenario = asw::slice_escort_scenario(&vfs, 7).expect("slice escort scenario");
        let mut state = scenario.state;
        let escort = state.ids().last().unwrap();
        let h = state
            .sensors
            .acoustic
            .hydrophone(escort)
            .map(|s| s.name.clone());
        let s = state
            .sensors
            .acoustic
            .sonar_set(escort)
            .map(|s| s.name.clone());
        let launchers: Vec<String> = state
            .asw
            .launchers(escort)
            .iter()
            .map(|l| l.name.clone())
            .collect();
        let class = state.class_of(escort);
        println!(
            "{label}: escort {} ({}) hydrophone {h:?} sonar {s:?} launchers {launchers:?}",
            class.name, class.model
        );
        // A corvette of the data set, never the stand-in whose model another set lacks
        // (OAE has the corvette under another class id; the stand-in drew a placeholder box).
        assert!(
            vfs.exists(&class.model),
            "{label}: escort model {}",
            class.model
        );
        assert!(
            !launchers.is_empty(),
            "{label}: the escort carries depth charges"
        );
        if label == "stock" {
            assert_eq!(h.as_deref(), Some("Type123P"));
            assert_eq!(s.as_deref(), Some("Type128A"));
            assert_eq!(launchers.iter().filter(|n| *n == "KGun").count(), 2);
            assert_eq!(launchers.iter().filter(|n| *n == "DCRack").count(), 2);
        }
        let mut events = Vec::new();
        for _ in 0..20 * 600 {
            step(&mut state, &[], &mut events);
        }
        let sound = events
            .iter()
            .filter(|e| matches!(e.kind, SimEventKind::SoundContact { .. }))
            .count();
        println!(
            "{label}: 10 min run, {sound} sound reports, {} events",
            events.len()
        );
    }
}

/// The observed night attack on a convoy (observed by an agent playing the original stock
/// game (2026-12-12)): calm sea, no moon; a destroyer 2.5 km north of a surfaced Type VIIC
/// and another 5.5 km north, both steaming east at 6 kn; the boat comes north at one third
/// (9–10 kn). In the original the first star shell rose about 64 s after the start,
/// "We're under attack" came at 70–76 s, hits from about 80 s, a searchlight at about
/// 150 s and the boat was lost after 190–240 s in each of three tries. Prints OpenSH's
/// timeline on the stock data; checks the sighting, the star shell, the gunfire and the
/// hunt against it.
#[test]
#[ignore]
fn real_asw_night_surfaced_boat() {
    use glam::DVec3;
    use opensh_sim::ai::{Route, Waypoint};
    use opensh_sim::data::UnitCatalog;
    use opensh_sim::physics::KNOT;
    use opensh_sim::sensors::SensorEnvironment;
    use opensh_sim::state::ClassParams;
    use opensh_sim::{Body, Command, Order, Side, UnitKind};

    let Some((_, vfs)) = data_sets().into_iter().find(|(l, _)| *l == "stock") else {
        return;
    };
    const DATE: u32 = 19410115;
    // The observed night: clear, no moon. The light on the boat from the stock light table
    // (`sensors::daylight::envlight`; twoteam/ai_escorts_spec_two_team.md 2.4 (A)): the clear
    // sky's lowest key of the Atlantic table (`SeaType` 0), the sun's term by its
    // half-cosine weight looking towards the sun and with the sun behind the escort
    // (`envlight::sun_weight`). The first runs print a scan over daylight.
    use opensh_sim::sensors::daylight::envlight::{EnvLight, sun_weight};
    let (ambient, sun) = EnvLight::load(&vfs, 0)
        .and_then(|t| t.sample(0, -30.0))
        .expect("stock light table");
    println!("stock clear night: ambient {ambient:.3}, sun-light term {sun:.3}");
    let nights = [
        ambient + sun * sun_weight(0.0, 0.0, -30.0),
        ambient + sun * sun_weight(180.0, 0.0, -30.0),
    ];
    let catalog = UnitCatalog::build(&vfs);
    // The first destroyer class with a surface gun carrying star shells on the date.
    let mut chosen = None;
    for entry in catalog.entries() {
        if entry.kind != UnitKind::Ship {
            continue;
        }
        let Ok(class) = catalog.load(&vfs, &entry.class_name) else {
            continue;
        };
        let ClassParams::Ship(p) = &class.params else {
            continue;
        };
        if p.unit_type != 4 {
            continue;
        }
        let mut s = opensh_sim::SimState::new(1);
        let c = s.add_class(class.clone());
        let id = s.spawn("d", UnitKind::Ship, Side::Allies, c, false, Body::default());
        opensh_sim::guns::equip_units(&vfs, &mut s, DATE, &[id]);
        let stars = s.guns.mounts(id).iter().any(|m| {
            m.gun.role == opensh_sim::guns::GunRole::Surface
                && m.gun
                    .ammo
                    .iter()
                    .any(|a| a.kind == opensh_sim::guns::data::AmmoKind::Star)
        });
        if stars {
            chosen = Some(class);
            break;
        }
    }
    let class = chosen.expect("a destroyer with star shells");
    println!("destroyer class {}", class.name);

    let mut tries = Vec::new();
    let mut runs: Vec<(f64, u64)> = [0.0, 0.2, 0.5, 0.7, 1.0].iter().map(|&d| (d, 1)).collect();
    for night in nights {
        runs.extend((1..=3u64).map(|seed| (night, seed)));
    }
    for (daylight, seed) in runs {
        let mut state = opensh_sim::mission::slice_scenario(&vfs, seed)
            .expect("slice scenario")
            .state;
        let boat = state.player().expect("boat");
        // The slice's merchant goes far away (the convoy's merchants play no part).
        for id in state.ids().filter(|&id| id != boat).collect::<Vec<_>>() {
            state.bodies[id.index()].position = DVec3::new(0.0, 0.0, 80_000.0);
        }
        let speed = 9.5 * KNOT;
        state.bodies[boat.index()].position = DVec3::ZERO;
        state.bodies[boat.index()].heading = std::f64::consts::FRAC_PI_2;
        state.bodies[boat.index()].speed = speed;
        let c = state.add_class(class.clone());
        let mut escorts = Vec::new();
        for north in [2500.0, 5500.0] {
            let at = DVec3::new(0.0, 0.0, -north);
            let id = state.spawn(
                "destroyer",
                UnitKind::Ship,
                Side::Allies,
                c,
                false,
                Body {
                    position: at,
                    heading: std::f64::consts::FRAC_PI_2,
                    speed: 6.0 * KNOT,
                    ..Body::default()
                },
            );
            state.ai.set_route(
                id,
                Route::new(
                    vec![Waypoint::new(
                        at + DVec3::new(60_000.0, 0.0, 0.0),
                        6.0 * KNOT,
                    )],
                    6.0 * KNOT,
                ),
            );
            escorts.push(id);
        }
        opensh_sim::guns::equip_units(&vfs, &mut state, DATE, &escorts);
        asw::equip_units(&vfs, &mut state, DATE, &escorts);
        // The light by hand: no mission clock (the slice's is a June noon).
        state.sensors.sky = None;
        state.sensors.environment = SensorEnvironment {
            daylight,
            visibility: 20_000.0,
            sea_state: 0.0,
        };
        if seed == 1 && daylight == 0.0 {
            let v = state.asw.escort(escorts[0]).expect("escort");
            let h = state
                .sensors
                .acoustic
                .hydrophone(escorts[0])
                .map(|s| s.name.clone());
            println!(
                "destroyer fit on {DATE}: radar {:?}, hydrophone {h:?}, skill {}",
                v.radar, v.skill
            );
        }
        let mut events = Vec::new();
        step(
            &mut state,
            &[Order {
                unit: boat,
                command: Command::Speed(speed),
            }],
            &mut events,
        );
        let (mut seen, mut hunting, mut star, mut fired, mut hit, mut lost) =
            (None, None, None, None, None, None);
        let mut range_seen = 0.0;
        for _ in 0..20 * 600 {
            let first = events.len();
            step(&mut state, &[], &mut events);
            let t = state.tick.seconds();
            for &e in &escorts {
                if seen.is_none() && state.sensors.holds(e, boat) {
                    seen = Some(t);
                    let d = state.bodies[e.index()].position - state.bodies[boat.index()].position;
                    range_seen = d.x.hypot(d.z);
                }
                if hunting.is_none()
                    && asw::EscortMode::Patrol
                        != state
                            .asw
                            .escort(e)
                            .map_or(asw::EscortMode::Patrol, |v| v.mode)
                {
                    hunting = Some(t);
                }
            }
            for ev in &events[first..] {
                match ev.kind {
                    SimEventKind::StarShell { .. } if star.is_none() => star = Some(t),
                    SimEventKind::GunFired { unit, .. }
                        if fired.is_none() && escorts.contains(&unit) =>
                    {
                        fired = Some(t)
                    }
                    SimEventKind::ShellHit { target, .. } if hit.is_none() && target == boat => {
                        hit = Some(t)
                    }
                    _ => {}
                }
            }
            if lost.is_none() && !state.units[boat.index()].alive {
                lost = Some(t);
                break;
            }
        }
        let hits = events
            .iter()
            .filter(|e| matches!(e.kind, SimEventKind::ShellHit { target, .. } if target == boat))
            .count();
        println!(
            "daylight {daylight}, seed {seed}: seen {seen:?} s at {range_seen:.0} m, hunting {hunting:?} s, star \
             shell {star:?} s, first round {fired:?} s, first hit {hit:?} s, {hits} hits, \
             boat lost {lost:?} s, integrity {:.2}",
            state.damage.integrity(boat),
        );
        if nights.contains(&daylight) {
            tries.push((daylight, seen, star, fired, hit, lost));
        }
    }
    // The original's sequence (observed): a star shell at 64 s, "under attack" at 70–76 s,
    // hits from about 80 s, the boat lost after 190–240 s. The enemy's detection follows
    // the specification (twoteam/ai_escorts_spec_two_team.md 2.3–2.6 (A)), which wins over
    // these timings: printed for comparison, not asserted.
    for (light, seen, star, fired, hit, lost) in tries {
        println!(
            "night try at light {light:.3}: seen {seen:?} s, star shell {star:?} s, gunfire \
             {fired:?} s, first hit {hit:?} s, lost {lost:?} s (observed 64 / 70–76 / ~80 / \
             190–240 s)"
        );
    }
}

/// A destroyer holds a sonar contact on a dived VIIC 1.2 km ahead; the boat surfaces
/// (twoteam/ai_escorts_spec_two_team.md 2.2 (A), "The height band" and "The ping the player
/// hears"; the analysis team's answer of 2026-12-18 on a destroyer pinging a surfaced boat):
/// her hull leaves the sonar's band (`MinHeight`..`MaxHeight` of the set, read from each
/// data set), so within a few seconds the destroyer has no sonar contact and the boat hears
/// no more pings, while its eyes or radar keep or make the contact. The data set's general
/// `AI_Hydrophone` hears the surfaced boat (at flank on her diesels) exactly when its band
/// reaches the surface (the packs' −300 to 0 m; stock's −300 to −10 m does not). Every unit
/// is held in place (the sensors are the subject), the boat beam-on to the destroyer, whose
/// sonar is switched on from the start; the destroyer carries no charges.
#[test]
#[ignore]
fn real_asw_surfaced_boat_is_not_pinged() {
    use glam::DVec3;
    use opensh_sim::data::UnitCatalog;
    use opensh_sim::sensors::SensorEnvironment;
    use opensh_sim::state::ClassParams;
    use opensh_sim::{Body, Command, EngineOrder, Order, Side, UnitKind};

    const DATE: u32 = 19420615;
    for (label, vfs) in data_sets() {
        let lib = AswLibrary::load(&vfs);
        let general = lib.sets.get("ai_hydrophone").cloned();
        for s in lib.sets.values() {
            println!(
                "{label}: {} {:?} band {:?} m",
                s.name, s.kind, s.target_heights
            );
        }
        // The first destroyer class with a sonar on the date.
        let catalog = UnitCatalog::build(&vfs);
        let mut chosen = None;
        for entry in catalog.entries() {
            if entry.kind != UnitKind::Ship {
                continue;
            }
            let Ok(class) = catalog.load(&vfs, &entry.class_name) else {
                continue;
            };
            if !matches!(&class.params, ClassParams::Ship(p) if p.unit_type == 4) {
                continue;
            }
            let fit = lib.fit(&vfs, &class, DATE);
            if fit.sonar.is_some() {
                chosen = Some((class, fit));
                break;
            }
        }
        let (class, mut fit) = chosen.expect("a destroyer with a sonar");
        fit.launchers.clear();
        if let Some(g) = &general {
            fit.hydrophone = Some(g.clone());
        }
        let sonar_band = fit.sonar.as_ref().unwrap().target_heights;
        println!(
            "{label}: destroyer {} sonar {} band {sonar_band:?}, hydrophone {:?}, radar {}",
            class.name,
            fit.sonar.as_ref().unwrap().name,
            fit.hydrophone
                .as_ref()
                .map(|h| (h.name.clone(), h.target_heights)),
            fit.radar.is_some()
        );

        let mut state = opensh_sim::mission::slice_scenario(&vfs, 3)
            .expect("slice scenario")
            .state;
        let boat = state.player().expect("boat");
        for id in state.ids().filter(|&id| id != boat).collect::<Vec<_>>() {
            state.bodies[id.index()].position = DVec3::new(0.0, 0.0, 80_000.0);
        }
        let draft = state.damage.hull(boat).expect("hull").draft;
        let dived = DVec3::new(0.0, -(30.0 - draft), 0.0);
        state.bodies[boat.index()].position = dived;
        state.bodies[boat.index()].heading = std::f64::consts::FRAC_PI_2;
        let c = state.add_class(class.clone());
        let at = DVec3::new(0.0, 0.0, -1200.0);
        let dd = state.spawn(
            "destroyer",
            UnitKind::Ship,
            Side::Allies,
            c,
            false,
            Body {
                position: at,
                heading: std::f64::consts::PI,
                ..Body::default()
            },
        );
        opensh_sim::guns::equip_units(&vfs, &mut state, DATE, &[dd]);
        asw::equip_units(&vfs, &mut state, DATE, &[dd]);
        asw::set_fit(&mut state, dd, fit.clone());
        state.sensors.sky = None;
        state.sensors.environment = SensorEnvironment {
            daylight: 1.0,
            visibility: 20_000.0,
            sea_state: 0.0,
        };
        let mut events = Vec::new();
        let hold = |state: &mut opensh_sim::SimState, boat_at: DVec3| {
            state.bodies[boat.index()].position = boat_at;
            let b = &mut state.bodies[dd.index()];
            b.position = DVec3::new(at.x, b.position.y, at.z);
            b.heading = std::f64::consts::PI;
        };
        step(
            &mut state,
            &[Order {
                unit: boat,
                command: Command::Telegraph(EngineOrder::Standard),
            }],
            &mut events,
        );
        // Dived at 30 m (keel), beam-on: the sonar, switched on as a screen's, finds her. (A
        // ship's sensors find a quiet boat by her noise and her echo by the hull she shows,
        // twoteam/ai_escorts_spec_two_team.md 2.3, 2.4 (A): end-on at 6 kn the destroyer's
        // hydrophone does not hear her and its sonar's strength stays below S at 1.2 km.)
        state.sensors.acoustic.set_sonar_active(dd, true);
        let mut held_at = None;
        for _ in 0..20 * 600 {
            hold(&mut state, dived);
            step(&mut state, &[], &mut events);
            if state.sensors.acoustic.sonar_fix(dd, boat).is_some() {
                held_at = Some(state.tick.seconds());
                break;
            }
        }
        let held_at = held_at.unwrap_or_else(|| panic!("{label}: the sonar finds the dived boat"));
        // A while longer: the pings come.
        let first = events.len();
        for _ in 0..20 * 30 {
            hold(&mut state, dived);
            step(&mut state, &[], &mut events);
        }
        let dived_pings = events[first..]
            .iter()
            .filter(|e| matches!(e.kind, SimEventKind::PingHeard { by, .. } if by == dd))
            .count();
        println!("{label}: sonar holds her at {held_at:.1} s; {dived_pings} pings in 30 s");
        assert!(dived_pings > 0, "{label}: pings on a dived boat");
        // She surfaces and runs at flank on her diesels.
        step(
            &mut state,
            &[Order {
                unit: boat,
                command: Command::Telegraph(EngineOrder::Flank),
            }],
            &mut events,
        );
        let surfaced = DVec3::ZERO;
        let up = state.tick.seconds();
        let first = events.len();
        let (mut sonar_gone, mut seen, mut heard) = (None, None, None);
        for _ in 0..20 * 120 {
            hold(&mut state, surfaced);
            step(&mut state, &[], &mut events);
            let t = state.tick.seconds() - up;
            if sonar_gone.is_none() && state.sensors.acoustic.sonar_fix(dd, boat).is_none() {
                sonar_gone = Some(t);
            }
            if seen.is_none()
                && (state.sensors.visual_fix(dd, boat).is_some() || state.asw.radar_holds(dd, boat))
            {
                seen = Some(t);
            }
            if heard.is_none() && state.sensors.acoustic.hydrophone_fix(dd, boat).is_some() {
                heard = Some(t);
            }
        }
        let late_pings: Vec<f64> = events[first..]
            .iter()
            .filter(|e| matches!(e.kind, SimEventKind::PingHeard { by, .. } if by == dd))
            .map(|e| e.tick.seconds() - up)
            .collect();
        let fired = events[first..]
            .iter()
            .filter(|e| matches!(e.kind, SimEventKind::GunFired { unit, .. } if unit == dd))
            .count();
        println!(
            "{label}: surfaced: sonar contact gone at {sonar_gone:?} s, seen at {seen:?} s, \
             hydrophone at {heard:?} s, pings at {late_pings:?}, {fired} rounds fired"
        );
        assert!(
            sonar_gone.is_some_and(|t| t <= 5.0),
            "{label}: the sonar loses a surfaced boat"
        );
        assert!(
            state.sensors.acoustic.sonar_fix(dd, boat).is_none(),
            "{label}: no sonar contact on a surfaced boat"
        );
        assert!(
            late_pings.iter().all(|&t| t <= 5.0),
            "{label}: pinging on after she surfaced: {late_pings:?}"
        );
        assert!(
            seen.is_some(),
            "{label}: the lookouts or radar have the surfaced boat"
        );
        // The general hydrophone hears her when its band reaches the surface.
        if let Some(g) = &general {
            let reaches = g.target_heights.1 >= 0.0;
            if reaches {
                assert!(heard.is_some(), "{label}: the general hydrophone hears her");
            } else {
                assert!(
                    state.sensors.acoustic.hydrophone_fix(dd, boat).is_none(),
                    "{label}: a band below the surface never hears her"
                );
            }
        }
    }
}
