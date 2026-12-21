//! Real-data group `real_academy`: the academy's convoy course (stock), a peacetime exercise
//! whose escorts hunt the boat once she has hit somebody; the same convoy put at war
//! ([`wartime_course`]) as the scene of the hunts; and a sweep of the academy courses and
//! single missions for escorts that never engage. Run:
//! `OPENSH_DATA=../assets/stock cargo test -p opensh-sim --release --test real_academy --
//! --ignored --nocapture`.

use opensh_sim::asw::EscortMode;
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Command, EngineOrder, Order, Side, SimEvent, SimEventKind, SimState, UnitId, UnitKind, step,
};
use opensh_vfs::Vfs;

/// The academy's convoy course (English copy; the German copy is the same mission).
pub(crate) const CONVOY_COURSE: &str =
    "data/NavalAcademy/Convoy Attack/English/Convoy Attack/Convoy Attack.mis";

pub(crate) fn stock() -> Option<Vfs> {
    let Some(root) = opensh_testkit::data_root("OPENSH_DATA") else {
        eprintln!("skipped: set OPENSH_DATA");
        return None;
    };
    Some(Vfs::new([root]).expect("data root readable"))
}

/// The course's convoy and boat as in the war: the ships Allied, the boat Axis (stock dates
/// the course before the war, when everybody is neutral).
pub(crate) fn wartime_course(vfs: &Vfs) -> SimState {
    let mut state = opensh_sim::mission::load_mission(vfs, CONVOY_COURSE, 1)
        .expect("course loads")
        .state;
    let boat = state.player().expect("player boat");
    state.sides = None;
    for id in state.ids().collect::<Vec<_>>() {
        state.units[id.index()].side = if id == boat { Side::Axis } else { Side::Allies };
    }
    state
}

fn range(state: &SimState, a: UnitId, b: UnitId) -> f64 {
    let d = state.bodies[a.index()].position - state.bodies[b.index()].position;
    d.x.hypot(d.z)
}

fn mode(state: &SimState, id: UnitId) -> EscortMode {
    state.asw.escort(id).map_or(EscortMode::Patrol, |v| v.mode)
}

/// Live warships (`UnitType` 0..=4) of the scenario.
fn escorts(state: &SimState) -> Vec<UnitId> {
    state
        .ids()
        .filter(|&id| {
            let u = &state.units[id.index()];
            u.alive
                && u.kind == UnitKind::Ship
                && matches!(&state.class_of(id).params, ClassParams::Ship(p) if p.unit_type <= 4)
        })
        .collect()
}

fn boat_orders(boat: UnitId, depth: f64, telegraph: EngineOrder, silent: bool) -> Vec<Order> {
    let mut o = vec![
        Order {
            unit: boat,
            command: Command::Depth(depth),
        },
        Order {
            unit: boat,
            command: Command::Telegraph(telegraph),
        },
    ];
    if silent {
        o.push(Order {
            unit: boat,
            command: Command::SilentRunning(true),
        });
    }
    o
}

/// The course's whole convoy (held back by its command unit's 99-day "until spawned"
/// delay, which no event releases) is at sea from the start, escorts included. The course is
/// dated before the war: everybody, the boat too, is neutral
/// (`documentation/simulation/missions.md`, "Sides").
#[test]
#[ignore]
fn real_academy_convoy_course_units_present() {
    let Some(vfs) = stock() else { return };
    let sc = opensh_sim::mission::load_mission(&vfs, CONVOY_COURSE, 1).expect("course loads");
    let state = sc.state;
    let boat = state.player().expect("player boat");
    let script = state.mission.as_deref().expect("script");
    println!(
        "units {}, dormant entries {}, report {:?}",
        state.units.len(),
        script.dormant.len(),
        sc.report
    );
    assert!(script.dormant.is_empty(), "nothing waits for an event");
    for id in state.ids() {
        let u = &state.units[id.index()];
        assert!(u.alive && !u.removed, "{} is in play", u.name);
    }
    let esc = escorts(&state);
    assert_eq!(esc.len(), 2, "a destroyer and an armed trawler");
    for &e in &esc {
        assert_eq!(state.units[e.index()].side, Side::Neutral);
        println!(
            "escort {} at {:.0} m, charges {}",
            state.units[e.index()].name,
            range(&state, e, boat),
            state.asw.ammo(e)
        );
    }
    assert_eq!(state.units[boat.index()].side, Side::Neutral);
}

/// The course as the data dates it, before the war: the escorts keep their stations while the
/// boat shows herself on the surface; her first hit on a ship of the convoy makes her the
/// neutrals' enemy, and they hunt her and shoot. The ships she sinks count for the course.
#[test]
#[ignore]
fn real_academy_convoy_course_turns_on_the_boat_at_her_first_hit() {
    let Some(vfs) = stock() else { return };
    let mut state = opensh_sim::mission::load_mission(&vfs, CONVOY_COURSE, 1)
        .expect("course loads")
        .state;
    let boat = state.player().expect("boat");
    let esc = escorts(&state);
    let mut events = Vec::new();
    let mut orders = boat_orders(boat, 0.0, EngineOrder::Full, false);
    orders.push(Order {
        unit: boat,
        command: Command::Course(270f64.to_radians()),
    });
    step(&mut state, &orders, &mut events);
    for _ in 0..20 * 60 * 5 {
        step(&mut state, &[], &mut events);
        for &e in &esc {
            assert_eq!(mode(&state, e), EscortMode::Patrol, "at peace");
        }
    }
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::GunFired { unit, .. } if unit != boat)),
        "nobody shoots at her"
    );
    // Her shells hit the merchants; two of them go down.
    let merchants: Vec<UnitId> = state
        .ids()
        .filter(|&id| state.units[id.index()].kind == UnitKind::Ship && !esc.contains(&id))
        .collect();
    events.clear();
    for &m in &merchants[..2] {
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::ShellHit {
                shooter: boat,
                mount: 0,
                target: m,
                position: state.bodies[m.index()].position,
            },
        });
    }
    step(&mut state, &[], &mut events);
    for &m in &merchants[..2] {
        state.units[m.index()].alive = false;
    }
    let (from, mut hunting, mut shot) = (state.tick.seconds(), None, None);
    for _ in 0..20 * 60 * 5 {
        let first = events.len();
        step(&mut state, &[], &mut events);
        let t = state.tick.seconds() - from;
        if hunting.is_none() && esc.iter().any(|&e| mode(&state, e) != EscortMode::Patrol) {
            hunting = Some(t);
        }
        if shot.is_none()
            && events[first..].iter().any(|e| {
                matches!(e.kind, SimEventKind::GunFired { unit, target, .. }
                    if esc.contains(&unit) && target == Some(boat))
            })
        {
            shot = Some(t);
        }
    }
    let script = state.mission.as_deref().expect("script");
    let credited = script.kills.iter().filter(|k| k.by_player).count();
    println!(
        "after the first hit: hunting {hunting:?} s, first shot {shot:?} s; {credited} kills hers, objectives {:?}",
        script
            .objectives
            .iter()
            .map(|o| o.status)
            .collect::<Vec<_>>()
    );
    assert!(hunting.is_some_and(|t| t <= 180.0), "they hunt her");
    assert!(shot.is_some(), "they shoot at her");
    assert_eq!(credited, 2, "her kills count");
}

/// The observer's report: the boat surfaced at speed in plain view of the escorts by day,
/// calm sea; they must sight it, hunt it, shoot and close.
#[test]
#[ignore]
fn real_academy_escorts_attack_a_surfaced_boat() {
    let Some(vfs) = stock() else { return };
    let mut state = wartime_course(&vfs);
    let boat = state.player().expect("boat");
    let esc = escorts(&state);
    let mut events = Vec::new();
    let mut orders = boat_orders(boat, 0.0, EngineOrder::Full, false);
    orders.push(Order {
        unit: boat,
        command: Command::Course(270f64.to_radians()),
    });
    step(&mut state, &orders, &mut events);
    let (mut seen, mut hunting, mut fired, mut close) = (None, None, None, None);
    let mut nearest = f64::INFINITY;
    for _ in 0..20 * 60 * 15 {
        let first = events.len();
        step(&mut state, &[], &mut events);
        let t = state.tick.seconds();
        for &e in &esc {
            if seen.is_none() && state.sensors.holds(e, boat) {
                seen = Some((t, range(&state, e, boat)));
            }
            if hunting.is_none() && mode(&state, e) != EscortMode::Patrol {
                hunting = Some(t);
            }
            if state.asw.ammo(e) > 0 {
                let r = range(&state, e, boat);
                nearest = nearest.min(r);
                if close.is_none() && r < 300.0 {
                    close = Some(t);
                }
            }
        }
        for ev in &events[first..] {
            if let SimEventKind::ShellHit {
                shooter, target, ..
            } = ev.kind
                && fired.is_none()
                && target == boat
                && esc.contains(&shooter)
            {
                fired = Some(t);
            }
        }
        if !state.units[boat.index()].alive {
            break;
        }
    }
    println!(
        "seen {seen:?}, hunting {hunting:?}, first hit {fired:?}, within 300 m {close:?}, nearest {nearest:.0} m"
    );
    assert!(seen.is_some_and(|(t, _)| t <= 90.0), "sighted within 90 s");
    assert!(hunting.is_some_and(|t| t <= 180.0), "hunting within 3 min");
    assert!(
        fired.is_some_and(|t| t <= 180.0),
        "hit by gunfire within 3 min"
    );
    assert!(
        close.is_some_and(|t| t <= 900.0),
        "the destroyer closes within 15 min"
    );
}

/// Sighted on the surface, the boat dives to 60 m and creeps away rigged for silent
/// running: the escorts do not go back to their stations at once but search for it.
#[test]
#[ignore]
fn real_academy_escorts_search_for_a_silent_deep_boat() {
    let Some(vfs) = stock() else { return };
    let mut state = wartime_course(&vfs);
    let boat = state.player().expect("boat");
    let esc = escorts(&state);
    let mut events = Vec::new();
    step(
        &mut state,
        &boat_orders(boat, 0.0, EngineOrder::Standard, false),
        &mut events,
    );
    let mut dived = None;
    let mut hunting_after = 0.0;
    let mut pinging = false;
    for _ in 0..20 * 60 * 15 {
        step(&mut state, &[], &mut events);
        let t = state.tick.seconds();
        let hunting = esc.iter().any(|&e| mode(&state, e) != EscortMode::Patrol);
        match dived {
            None if hunting => {
                dived = Some(t);
                let orders = boat_orders(boat, 60.0, EngineOrder::Slow, true);
                step(&mut state, &orders, &mut events);
            }
            Some(at) if hunting && t - at <= 300.0 => {
                hunting_after = t - at;
                pinging |= esc.iter().any(|&e| state.sensors.acoustic.sonar_active(e));
            }
            _ => {}
        }
    }
    println!(
        "dived at {dived:?}; hunted for {hunting_after:.0} s of the next 300 s; pinging {pinging}"
    );
    assert!(
        dived.is_some_and(|t| t <= 180.0),
        "hunted on the surface first"
    );
    assert!(state.units[boat.index()].alive, "the boat got under");
    assert!(hunting_after >= 299.0, "still hunting 5 min after the dive");
    assert!(pinging, "searching with the sonar");
}

/// A boat that stays at 30 m at slow speed after being sighted is held and depth-charged.
#[test]
#[ignore]
fn real_academy_escorts_depth_charge_a_held_boat() {
    let Some(vfs) = stock() else { return };
    let mut state = wartime_course(&vfs);
    let boat = state.player().expect("boat");
    let esc = escorts(&state);
    let mut events = Vec::new();
    step(
        &mut state,
        &boat_orders(boat, 0.0, EngineOrder::Slow, false),
        &mut events,
    );
    let (mut dived, mut charges) = (None, None);
    for _ in 0..20 * 60 * 20 {
        let first = events.len();
        step(&mut state, &[], &mut events);
        let t = state.tick.seconds();
        if dived.is_none() && esc.iter().any(|&e| mode(&state, e) != EscortMode::Patrol) {
            dived = Some(t);
            step(
                &mut state,
                &boat_orders(boat, 30.0, EngineOrder::Slow, false),
                &mut events,
            );
        }
        for ev in &events[first..] {
            if let SimEventKind::DepthChargesInWater { escort, count } = ev.kind
                && charges.is_none()
            {
                charges = Some((t, escort, count));
            }
        }
        if charges.is_some() {
            break;
        }
    }
    println!("dived at {dived:?}; first pattern {charges:?}");
    assert!(dived.is_some(), "sighted on the surface");
    let (t, escort, count) = charges.expect("depth charges");
    assert!(esc.contains(&escort));
    // The first pass: every charge this escort rolls until she has dropped none for 60 s.
    let (mut dropped, mut last) = (0u32, t);
    let first = events.len();
    while state.tick.seconds() - last < 60.0 {
        let from = events.len();
        step(&mut state, &[], &mut events);
        for ev in &events[from..] {
            if matches!(ev.kind, SimEventKind::DepthChargeLaunched { escort: e, .. } if e == escort)
            {
                dropped += 1;
                last = state.tick.seconds();
            }
        }
    }
    let launched_at_start = events[..first]
        .iter()
        .filter(|e| matches!(e.kind, SimEventKind::DepthChargeLaunched { escort: x, .. } if x == escort))
        .count() as u32;
    let pass = dropped + launched_at_start;
    println!("announced {count}; the first pass dropped {pass}");
    // The size of one pass is random: a fixed 200 m stretch, each rack on its own random clock, the
    // first charge included; about 4.5 a rack on average for a fresh contact at 12 m/s, 4 or fewer
    // about half the time and 6 or more about three times in ten. So a spread, not a fixed
    // count: at least one charge, and no more than the racks and throwers could put in.
    assert!(count >= 1, "a pattern announced: {count}");
    assert!(
        (1..=16).contains(&pass),
        "a pass of a spread of charges: {pass}"
    );
    assert!(t - dived.unwrap() <= 900.0, "within 15 min of the dive");
}

/// Every academy course and single mission (stock): the escorts in play at the start and
/// whether any of them engages a surfaced boat placed 1500 m off the nearest one in
/// daylight, calm sea, within 10 minutes. Prints the list of missions where none does.
#[test]
#[ignore]
fn real_academy_sweep_escorts_engage() {
    let Some(vfs) = stock() else { return };
    let catalog = opensh_sim::data::UnitCatalog::build(&vfs);
    let mut paths: Vec<String> = ["data/NavalAcademy", "data/SingleMissions"]
        .iter()
        .flat_map(|root| vfs.files_in(root))
        .filter(|e| e.extension() == "mis")
        .map(|e| e.path.clone())
        .filter(|p| !p.contains("/German/"))
        .collect();
    paths.sort();
    let mut silent = Vec::new();
    for path in &paths {
        let Ok(sc) = opensh_sim::mission::load_mission_with(&vfs, &catalog, path, 1) else {
            continue;
        };
        let mut state = sc.state;
        let Some(boat) = state.player() else { continue };
        let esc: Vec<UnitId> = escorts(&state)
            .into_iter()
            .filter(|&e| opensh_sim::asw::hostile_units(&state, e, boat))
            .collect();
        let name = path.rsplit('/').next().unwrap_or(path).to_string();
        if esc.is_empty() {
            println!("{name}: no hostile escorts at the start");
            continue;
        }
        // Daylight, calm, the boat surfaced and stopped 1500 m abeam of the nearest escort.
        let e0 = *esc
            .iter()
            .min_by(|a, b| range(&state, **a, boat).total_cmp(&range(&state, **b, boat)))
            .expect("an escort");
        let eb = state.bodies[e0.index()];
        let beam = eb.heading + std::f64::consts::FRAC_PI_2;
        let b = &mut state.bodies[boat.index()];
        b.position = eb.position + glam::DVec3::new(beam.sin(), 0.0, -beam.cos()) * 1500.0;
        b.position.y = 0.0;
        b.speed = 0.0;
        b.vertical_speed = 0.0;
        state.sensors.sky = None;
        state.sensors.environment.daylight = 1.0;
        state.sensors.environment.visibility = 20_000.0;
        state.sensors.environment.sea_state = 1.0;
        let mut events = Vec::new();
        step(
            &mut state,
            &boat_orders(boat, 0.0, EngineOrder::Stop, false),
            &mut events,
        );
        let mut engaged = None;
        for _ in 0..20 * 60 * 10 {
            let first = events.len();
            step(&mut state, &[], &mut events);
            let hunt = esc.iter().any(|&e| {
                mode(&state, e) != EscortMode::Patrol
                    && state.asw.escort(e).and_then(|v| v.target) == Some(boat)
            });
            let shot = events[first..].iter().any(|ev| {
                matches!(ev.kind, SimEventKind::GunFired { unit, target, .. }
                    if esc.contains(&unit) && target == Some(boat))
            });
            if hunt || shot {
                engaged = Some(state.tick.seconds());
                break;
            }
            if !state.units[boat.index()].alive {
                break;
            }
        }
        println!("{name}: {} hostile escorts, engaged {engaged:?}", esc.len());
        if engaged.is_none() {
            silent.push(name);
        }
    }
    println!("escorts that never engaged: {silent:?}");
    assert!(silent.is_empty(), "escorts that never engage: {silent:?}");
}

/// Whether any escort pings, and whether any hostile unit holds the boat on its eyes,
/// hydrophone or sonar.
fn boat_noticed(state: &SimState, boat: UnitId, esc: &[UnitId]) -> (bool, bool) {
    let pinging = esc.iter().any(|&e| state.sensors.acoustic.sonar_active(e));
    let side = state.units[boat.index()].side;
    let held = state.ids().any(|o| {
        opensh_sim::sensors::acoustic::hostile(state.units[o.index()].side, side)
            && (state.sensors.holds(o, boat)
                || state.sensors.acoustic.hydrophone_fix(o, boat).is_some()
                || state.sensors.acoustic.sonar_fix(o, boat).is_some())
    });
    (pinging, held)
}

/// The observer's report (2026-12-13): at the start of the course the escorts ping the boat at
/// once and it is detected; in the original they do not. The boat starts at periscope
/// depth 1.2 km off the destroyer, at 3 kn towards the convoy's track. Kept on that course
/// (the mission's own start) it is neither pinged nor held by any sensor for 2 minutes (it
/// is then about 700 m off the destroyer); stopped at its start depth, not for 10 minutes
/// (the screen passes about 1 km off).
#[test]
#[ignore]
fn real_academy_escorts_do_not_ping_at_the_start() {
    let Some(vfs) = stock() else { return };
    for (stop, minutes) in [(false, 2.0), (true, 10.0)] {
        let mut state = wartime_course(&vfs);
        let boat = state.player().expect("boat");
        let esc = escorts(&state);
        let mut events = Vec::new();
        let orders = if stop {
            vec![Order {
                unit: boat,
                command: Command::Telegraph(EngineOrder::Stop),
            }]
        } else {
            Vec::new()
        };
        step(&mut state, &orders, &mut events);
        let (mut pinged, mut pinging, mut held, mut nearest) = (None, None, None, f64::INFINITY);
        while state.tick.seconds() < minutes * 60.0 {
            let first = events.len();
            step(&mut state, &[], &mut events);
            let t = state.tick.seconds();
            if pinged.is_none()
                && events[first..].iter().any(
                    |e| matches!(e.kind, SimEventKind::Pinged { target, .. } if target == boat),
                )
            {
                pinged = Some(t);
            }
            let (p, h) = boat_noticed(&state, boat, &esc);
            if p && pinging.is_none() {
                pinging = Some(t);
            }
            if h && held.is_none() {
                held = Some(t);
            }
            nearest = esc
                .iter()
                .map(|&e| range(&state, e, boat))
                .fold(nearest, f64::min);
        }
        println!(
            "stopped {stop}: {minutes} min, pinged {pinged:?}, escort pinging {pinging:?}, held {held:?}, nearest escort {nearest:.0} m, detected {}",
            opensh_sim::attention::player_detected(&state)
        );
        assert!(pinged.is_none(), "not pinged");
        assert!(pinging.is_none(), "no escort pings");
        assert!(held.is_none(), "no sensor holds the boat");
    }
}

/// A boat that closes the destroyer at periscope depth and standard speed, aiming 2 minutes
/// ahead of it, is heard, the destroyer hunts it pinging, and the sonar gains it (the
/// stock 1939 set, 1200 m, forward arc only; a green crew): the screen is quiet, not deaf.
#[test]
#[ignore]
fn real_academy_pinging_escort_finds_a_closing_boat() {
    let Some(vfs) = stock() else { return };
    let mut state = wartime_course(&vfs);
    let boat = state.player().expect("boat");
    let esc = escorts(&state);
    let dd = *esc
        .iter()
        .find(|&&e| state.asw.ammo(e) > 0)
        .expect("the destroyer");
    let mut events = Vec::new();
    step(
        &mut state,
        &boat_orders(boat, 12.0, EngineOrder::Standard, false),
        &mut events,
    );
    let (mut heard, mut pinged, mut fix) = (None, None, None);
    for i in 0..20 * 60 * 15 {
        let first = events.len();
        let mut orders = Vec::new();
        if i % 200 == 0 {
            let e = state.bodies[dd.index()];
            let ahead = e.position + e.forward() * e.speed * 120.0;
            let d = ahead - state.bodies[boat.index()].position;
            orders.push(Order {
                unit: boat,
                command: Command::Course(d.x.atan2(-d.z).rem_euclid(std::f64::consts::TAU)),
            });
        }
        step(&mut state, &orders, &mut events);
        let t = state.tick.seconds();
        let r = range(&state, dd, boat);
        if heard.is_none() && state.sensors.acoustic.hydrophone_fix(dd, boat).is_some() {
            heard = Some((t, r));
        }
        if pinged.is_none()
            && events[first..]
                .iter()
                .any(|e| matches!(e.kind, SimEventKind::Pinged { by, target } if by == dd && target == boat))
        {
            pinged = Some((t, r));
        }
        if fix.is_none() && state.sensors.acoustic.sonar_fix(dd, boat).is_some() {
            fix = Some((t, r));
            break;
        }
    }
    println!("heard {heard:?}, pinged {pinged:?}, sonar fix {fix:?} (s, m)");
    assert!(heard.is_some(), "the hydrophone hears the closing boat");
    assert!(pinged.is_some(), "the hunting destroyer pings");
    assert!(
        fix.is_some_and(|(t, _)| t <= 900.0),
        "the sonar gains it within 15 min"
    );
}
